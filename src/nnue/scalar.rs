use crate::board::Position;
use crate::nnue::constants::{
    feature_index, king_bucket_and_mirror, output_bucket, EVAL_SCALE, HALF_HL, HL_SIZE, L1_CHUNKS,
    L1_DEQUANT, L1_INPUTS, L2_DUAL_SIZE, L2_SIZE, L3_SIZE, OUT_BUCKETS, PAIRWISE_SHIFT,
    PSQT_DEQUANT, QA,
};
use crate::nnue::network::NetworkData;
use crate::types::{pop_lsb, Color};

#[derive(Copy, Clone, Debug)]
pub struct DetailedEval {
    pub total_cp: i32,
    pub psqt_cp: f32,
    pub positional_cp: f32,
    pub skip_cp: f32,
    pub out_bucket: usize,
    pub white_king_bucket: usize,
    pub black_king_bucket: usize,
    pub white_mirror: bool,
    pub black_mirror: bool,
}

/// Computes both perspective accumulators and PSQT accumulators from scratch (ground truth).
pub fn refresh_accumulators_scalar(
    pos: &Position,
    net: &NetworkData,
    acc: &mut [[i16; HL_SIZE]; 2],
    psqt_acc: &mut [[i32; OUT_BUCKETS]; 2],
) {
    let ksq = [pos.king_sq(Color::White), pos.king_sq(Color::Black)];

    for persp in 0..2usize {
        acc[persp].copy_from_slice(&net.l0b);
        psqt_acc[persp] = [0; OUT_BUCKETS];
        let (bucket, mirror) = king_bucket_and_mirror(persp, ksq[persp]);

        for (p_idx, &pieces_bb) in pos.pieces.iter().enumerate() {
            let piece_color = p_idx / 6;
            let piece_type = p_idx % 6;
            let mut bb = pieces_bb;
            while bb != 0 {
                let sq = pop_lsb(&mut bb);
                let idx = feature_index(persp, bucket, mirror, piece_color, piece_type, sq);
                let w = &net.l0w[idx];
                for i in 0..HL_SIZE {
                    acc[persp][i] = acc[persp][i].wrapping_add(w[i]);
                }
                let pw = &net.psqt[idx];
                for b in 0..OUT_BUCKETS {
                    psqt_acc[persp][b] += pw[b] as i32;
                }
            }
        }
    }
}

/// Exact scalar reference forward pass from precomputed accumulators.
pub fn forward_scalar(
    acc: &[[i16; HL_SIZE]; 2],
    psqt_acc: &[[i32; OUT_BUCKETS]; 2],
    stm: usize,
    out_bucket: usize,
    net: &NetworkData,
) -> (i32, f32, f32, f32) {
    let nstm = stm ^ 1;

    // Step 2: CReLU + PairwiseMul (1536x2 -> 1536 uint8 in [0..127])
    let mut ft_out = [0u8; L1_INPUTS];
    for i in 0..HALF_HL {
        let s0 = (acc[stm][i] as i32).clamp(0, QA) as u32;
        let s1 = (acc[stm][i + HALF_HL] as i32).clamp(0, QA) as u32;
        ft_out[i] = ((s0 * s1) >> PAIRWISE_SHIFT) as u8;

        let n0 = (acc[nstm][i] as i32).clamp(0, QA) as u32;
        let n1 = (acc[nstm][i + HALF_HL] as i32).clamp(0, QA) as u32;
        ft_out[HALF_HL + i] = ((n0 * n1) >> PAIRWISE_SHIFT) as u8;
    }

    // Step 3: L1 (1536 -> 16, sparse int8 dot product -> float32 + residual skip)
    let mut acc1 = [0i32; L2_SIZE];
    let l1w_b = &net.l1w[out_bucket];
    for (c, wc) in l1w_b.iter().enumerate().take(L1_CHUNKS) {
        let base = 4 * c;
        let x0 = ft_out[base] as i32;
        let x1 = ft_out[base + 1] as i32;
        let x2 = ft_out[base + 2] as i32;
        let x3 = ft_out[base + 3] as i32;
        if (x0 | x1 | x2 | x3) == 0 {
            continue;
        }
        for j in 0..L2_SIZE {
            acc1[j] += x0 * (wc[j][0] as i32)
                + x1 * (wc[j][1] as i32)
                + x2 * (wc[j][2] as i32)
                + x3 * (wc[j][3] as i32);
        }
    }

    let mut l1_out = [0.0f32; L2_SIZE];
    for j in 0..L2_SIZE {
        l1_out[j] = (acc1[j] as f32) * L1_DEQUANT + net.l1b[out_bucket][j];
    }
    let skip_val = l1_out[0];

    // Step 4: Dual Activation (16 -> 32 float32)
    let mut hl2 = [0.0f32; L2_DUAL_SIZE];
    for j in 0..L2_SIZE {
        let c = l1_out[j].clamp(0.0, 1.0);
        hl2[j] = c;
        hl2[L2_SIZE + j] = c * c;
    }

    // Step 5: L2 (32 -> 32 float32)
    let mut l2_out = net.l2b[out_bucket];
    let l2w_b = &net.l2w[out_bucket];
    for i in 0..L2_DUAL_SIZE {
        let h = hl2[i];
        if h == 0.0 {
            continue;
        }
        let row = &l2w_b[i];
        for j in 0..L3_SIZE {
            l2_out[j] += h * row[j];
        }
    }

    // Step 6: L3 (32 -> 1 float32) + Skip + PSQT + Final Score
    let mut l3_out = net.l3b[out_bucket];
    let l3w_b = &net.l3w[out_bucket];
    for i in 0..L3_SIZE {
        let c = l2_out[i].clamp(0.0, 1.0);
        l3_out += (c * c) * l3w_b[i];
    }

    let psqt_val = ((psqt_acc[stm][out_bucket] - psqt_acc[nstm][out_bucket]) as f32) * PSQT_DEQUANT;
    let total_cp = ((l3_out + skip_val + psqt_val) * (EVAL_SCALE as f32)).round() as i32;
    (
        total_cp,
        psqt_val * (EVAL_SCALE as f32),
        l3_out * (EVAL_SCALE as f32),
        skip_val * (EVAL_SCALE as f32),
    )
}

/// Full from-scratch scalar reference evaluation (returns raw unclamped STM centipawns).
pub fn evaluate_scalar(pos: &Position, net: &NetworkData) -> i32 {
    let mut acc = [[0i16; HL_SIZE]; 2];
    let mut psqt_acc = [[0i32; OUT_BUCKETS]; 2];
    refresh_accumulators_scalar(pos, net, &mut acc, &mut psqt_acc);
    let out_bucket = output_bucket(pos.total_piece_count());
    let (cp, _, _, _) = forward_scalar(&acc, &psqt_acc, pos.stm.index(), out_bucket, net);
    cp
}

pub fn evaluate_scalar_detailed(pos: &Position, net: &NetworkData) -> DetailedEval {
    let mut acc = [[0i16; HL_SIZE]; 2];
    let mut psqt_acc = [[0i32; OUT_BUCKETS]; 2];
    refresh_accumulators_scalar(pos, net, &mut acc, &mut psqt_acc);
    let out_bucket = output_bucket(pos.total_piece_count());
    let (total_cp, psqt_cp, positional_cp, skip_cp) =
        forward_scalar(&acc, &psqt_acc, pos.stm.index(), out_bucket, net);
    let (wb, wm) = king_bucket_and_mirror(0, pos.king_sq(Color::White));
    let (bb, bm) = king_bucket_and_mirror(1, pos.king_sq(Color::Black));
    DetailedEval {
        total_cp,
        psqt_cp,
        positional_cp,
        skip_cp,
        out_bucket,
        white_king_bucket: wb,
        black_king_bucket: bb,
        white_mirror: wm != 0,
        black_mirror: bm != 0,
    }
}
