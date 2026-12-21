pub const UNPADDED_NET_SIZE: usize = 38_180_384;
pub const PADDED_NET_SIZE: usize = 38_180_416;

pub const NUM_BUCKETS: usize = 16;
pub const INPUT_SIZE: usize = 768;
pub const TOTAL_FEATURES: usize = NUM_BUCKETS * INPUT_SIZE; // 12,288

pub const HL_SIZE: usize = 1536;
pub const HALF_HL: usize = 768;
pub const L1_INPUTS: usize = 1536;
pub const L1_CHUNKS: usize = 384;
pub const L2_SIZE: usize = 16;
pub const L2_DUAL_SIZE: usize = 32;
pub const L3_SIZE: usize = 32;
pub const OUT_BUCKETS: usize = 8;

pub const QA: i32 = 255;
pub const QL1: i32 = 64;
pub const Q_PSQT: i32 = 256;
pub const PAIRWISE_SHIFT: u32 = 9;
pub const EVAL_SCALE: i32 = 400;

pub const L1_DEQUANT: f32 = 512.0 / (255.0 * 255.0 * 64.0);
pub const PSQT_DEQUANT: f32 = 0.5 / 256.0;

pub const FILE_MAP: [usize; 8] = [0, 1, 2, 3, 3, 2, 1, 0];

pub const BUCKET_LAYOUT_32: [usize; 32] = [
    0, 1, 2, 3, // rank 1 (a1..d1)
    4, 5, 6, 7, // rank 2
    8, 8, 9, 9, // rank 3
    10, 10, 11, 11, // rank 4
    12, 12, 13, 13, // rank 5
    14, 14, 14, 14, // rank 6
    15, 15, 15, 15, // rank 7
    15, 15, 15, 15, // rank 8
];

#[inline(always)]
pub const fn king_bucket_and_mirror(persp: usize, ksq: u8) -> (usize, usize) {
    let rel_ksq = if persp != 0 {
        (ksq ^ 56) as usize
    } else {
        ksq as usize
    };
    let mirror = if (rel_ksq & 7) > 3 { 7 } else { 0 };
    let bucket = BUCKET_LAYOUT_32[(rel_ksq >> 3) * 4 + FILE_MAP[rel_ksq & 7]];
    (bucket, mirror)
}

#[inline(always)]
pub const fn feature_index(
    persp: usize,
    bucket: usize,
    mirror: usize,
    piece_color: usize,
    piece_type: usize,
    sq: u8,
) -> usize {
    let rel_color = piece_color ^ persp;
    let rel_sq = (if persp != 0 {
        (sq ^ 56) as usize
    } else {
        sq as usize
    }) ^ mirror;
    bucket * 768 + rel_color * 384 + piece_type * 64 + rel_sq
}

#[inline(always)]
pub const fn output_bucket(total_piece_count: u32) -> usize {
    let b = (total_piece_count as i32 - 2) / 4;
    if b < 0 {
        0
    } else if b > 7 {
        7
    } else {
        b as usize
    }
}

const fn build_nnz_lut() -> [[u16; 8]; 256] {
    let mut lut = [[0u16; 8]; 256];
    let mut mask = 0usize;
    while mask < 256 {
        let mut idx = 0usize;
        let mut bit = 0usize;
        while bit < 8 {
            if (mask & (1 << bit)) != 0 {
                lut[mask][idx] = bit as u16;
                idx += 1;
            }
            bit += 1;
        }
        mask += 1;
    }
    lut
}

#[repr(C, align(64))]
pub struct AlignedNnzLut(pub [[u16; 8]; 256]);

pub static NNZ_LUT: AlignedNnzLut = AlignedNnzLut(build_nnz_lut());
