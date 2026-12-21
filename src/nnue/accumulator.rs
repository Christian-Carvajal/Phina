use std::alloc::{alloc_zeroed, handle_alloc_error, Layout};

use crate::board::Position;
use crate::nnue::constants::{
    feature_index, king_bucket_and_mirror, output_bucket, HL_SIZE, NUM_BUCKETS, OUT_BUCKETS,
};
use crate::nnue::network::{Network, NetworkData};
use crate::nnue::simd;
use crate::types::{piece_color, piece_type, pop_lsb, Color, Move, EVAL_MAX, MAX_PLY, NO_PIECE};

const STACK_LEN: usize = MAX_PLY + 8;
const MAX_INCREMENTAL_DELTA: usize = 12;

#[derive(Copy, Clone, Default)]
pub struct DirtyMove {
    pub mv: Move,
    pub moved_piece: u8,
    pub captured_piece: u8,
}

#[repr(C, align(64))]
pub struct AccFrame {
    pub acc: [[i16; HL_SIZE]; 2],
    pub psqt: [[i32; OUT_BUCKETS]; 2],
    pub bb: [u64; 12],
    pub dirty: DirtyMove,
    pub bucket: [u8; 2],
    pub mirror: [u8; 2],
    pub computed: [bool; 2],
}

#[repr(C, align(64))]
pub struct FinnyEntry {
    pub acc: [i16; HL_SIZE],
    pub psqt: [i32; OUT_BUCKETS],
    pub bb: [u64; 12],
}

#[repr(C, align(64))]
pub struct EvaluatorState {
    stack: Box<[AccFrame; STACK_LEN]>,
    finny: Box<[[[FinnyEntry; NUM_BUCKETS]; 2]; 2]>,
    generation: u64,
}

fn alloc_boxed_zeroed<T>() -> Box<T> {
    let layout = Layout::new::<T>();
    unsafe {
        let ptr = alloc_zeroed(layout) as *mut T;
        if ptr.is_null() {
            handle_alloc_error(layout);
        }
        Box::from_raw(ptr)
    }
}

impl Default for EvaluatorState {
    fn default() -> Self {
        Self::new()
    }
}

impl EvaluatorState {
    pub fn new() -> EvaluatorState {
        EvaluatorState {
            stack: alloc_boxed_zeroed(),
            finny: alloc_boxed_zeroed(),
            generation: 0,
        }
    }

    pub fn reset_for_network(&mut self, net: &Network) {
        self.generation = net.generation;
        for frame in self.stack.iter_mut() {
            frame.computed = [false, false];
            frame.dirty = DirtyMove::default();
        }
        for persp_table in self.finny.iter_mut() {
            for mirror_table in persp_table.iter_mut() {
                for entry in mirror_table.iter_mut() {
                    entry.acc.copy_from_slice(&net.data.l0b);
                    entry.psqt = [0; OUT_BUCKETS];
                    entry.bb = [0; 12];
                }
            }
        }
    }

    /// Call at the start of a new search root (`ply = 0`) to ensure stale ancestor frames are cleared.
    #[inline(always)]
    pub fn clear_stack(&mut self) {
        self.stack[0].computed = [false, false];
        self.stack[0].dirty = DirtyMove::default();
    }

    /// Lazy push inside `make_move`: marks `ply + 1` uncomputed (zero FT work).
    #[inline(always)]
    pub fn push_ply(&mut self, ply: usize) {
        if ply + 1 < STACK_LEN {
            self.stack[ply + 1].computed = [false, false];
            self.stack[ply + 1].dirty = DirtyMove::default();
        }
    }

    /// Lazy push with direct move delta metadata so 1-ply updates skip bitboard XOR scanning.
    #[inline(always)]
    pub fn push_move(&mut self, ply: usize, mv: Move, moved_piece: u8, captured_piece: u8) {
        if ply + 1 < STACK_LEN {
            let f = &mut self.stack[ply + 1];
            f.computed = [false, false];
            f.dirty = DirtyMove {
                mv,
                moved_piece,
                captured_piece,
            };
        }
    }

    /// Evaluates `pos` at `ply`, returning unclamped raw STM centipawns (for bit-exact parity tests).
    #[inline]
    pub fn evaluate_raw(&mut self, pos: &Position, ply: usize, net: &Network) -> i32 {
        if self.generation != net.generation {
            self.reset_for_network(net);
        }

        let ply = ply.min(STACK_LEN - 1);
        self.ensure_perspective(0, pos, ply, &net.data);
        self.ensure_perspective(1, pos, ply, &net.data);

        let out_bucket = output_bucket(pos.total_piece_count());
        let frame = &self.stack[ply];
        simd::forward_simd(
            &frame.acc,
            &frame.psqt,
            pos.stm.index(),
            out_bucket,
            &net.data,
        )
    }

    /// Evaluates `pos` at `ply`, clamped to `[-EVAL_MAX, EVAL_MAX]` for search safety.
    #[inline]
    pub fn evaluate(&mut self, pos: &Position, ply: usize, net: &Network) -> i32 {
        self.evaluate_raw(pos, ply, net).clamp(-EVAL_MAX, EVAL_MAX)
    }

    fn ensure_perspective(&mut self, persp: usize, pos: &Position, ply: usize, net: &NetworkData) {
        let ksq = pos.king_sq(if persp == 0 {
            Color::White
        } else {
            Color::Black
        });
        let (bucket, mirror) = king_bucket_and_mirror(persp, ksq);

        if self.stack[ply].computed[persp]
            && self.stack[ply].bucket[persp] as usize == bucket
            && self.stack[ply].mirror[persp] as usize == mirror
            && self.stack[ply].bb == pos.pieces
        {
            return;
        }

        // Direct 1-ply DirtyMove fast path (skips 12-bitboard XOR scan on ~90% of search evals).
        if ply > 0 {
            let parent = &self.stack[ply - 1];
            let dirty = self.stack[ply].dirty;
            if parent.computed[persp]
                && parent.bucket[persp] as usize == bucket
                && parent.mirror[persp] as usize == mirror
                && !dirty.mv.is_none()
                && !dirty.mv.is_castle()
                && !dirty.mv.is_ep()
                && !dirty.mv.is_promo()
                && dirty.moved_piece < 12
            {
                let mc = piece_color(dirty.moved_piece).index();
                let mpt = piece_type(dirty.moved_piece).index();
                let add_idx = feature_index(persp, bucket, mirror, mc, mpt, dirty.mv.to_sq());
                let sub_idx = feature_index(persp, bucket, mirror, mc, mpt, dirty.mv.from_sq());

                let (left, right) = self.stack.split_at_mut(ply);
                let src = &left[ply - 1];
                let dst = &mut right[0];

                if dirty.captured_piece == NO_PIECE {
                    simd::ft_copy_add1_sub1(
                        &src.acc[persp],
                        &mut dst.acc[persp],
                        &src.psqt[persp],
                        &mut dst.psqt[persp],
                        add_idx,
                        sub_idx,
                        net,
                    );
                } else {
                    let cc = piece_color(dirty.captured_piece).index();
                    let cpt = piece_type(dirty.captured_piece).index();
                    let cap_idx = feature_index(persp, bucket, mirror, cc, cpt, dirty.mv.to_sq());
                    simd::ft_copy_add1_sub2(
                        &src.acc[persp],
                        &mut dst.acc[persp],
                        &src.psqt[persp],
                        &mut dst.psqt[persp],
                        add_idx,
                        sub_idx,
                        cap_idx,
                        net,
                    );
                }
                dst.bb = pos.pieces;
                dst.bucket[persp] = bucket as u8;
                dst.mirror[persp] = mirror as u8;
                dst.computed[persp] = true;
                return;
            }
        }

        // Walk backward to nearest computed ancestor with matching (bucket, mirror).
        let mut anc_ply = None;
        let mut p = ply;
        while p > 0 {
            p -= 1;
            let f = &self.stack[p];
            if f.computed[persp] {
                if f.bucket[persp] as usize == bucket && f.mirror[persp] as usize == mirror {
                    anc_ply = Some(p);
                }
                break;
            }
        }

        if let Some(ap) = anc_ply {
            let mut adds = [0usize; 32];
            let mut subs = [0usize; 32];
            let mut n_add = 0usize;
            let mut n_sub = 0usize;
            let mut too_many = false;

            let anc_bb = self.stack[ap].bb;
            for piece_idx in 0..12usize {
                let diff = pos.pieces[piece_idx] ^ anc_bb[piece_idx];
                if diff == 0 {
                    continue;
                }
                let piece_color = piece_idx / 6;
                let piece_type = piece_idx % 6;

                let mut added = diff & pos.pieces[piece_idx];
                while added != 0 {
                    if n_add + n_sub >= MAX_INCREMENTAL_DELTA {
                        too_many = true;
                        break;
                    }
                    let sq = pop_lsb(&mut added);
                    adds[n_add] = feature_index(persp, bucket, mirror, piece_color, piece_type, sq);
                    n_add += 1;
                }
                if too_many {
                    break;
                }

                let mut removed = diff & anc_bb[piece_idx];
                while removed != 0 {
                    if n_add + n_sub >= MAX_INCREMENTAL_DELTA {
                        too_many = true;
                        break;
                    }
                    let sq = pop_lsb(&mut removed);
                    subs[n_sub] = feature_index(persp, bucket, mirror, piece_color, piece_type, sq);
                    n_sub += 1;
                }
                if too_many {
                    break;
                }
            }

            if !too_many {
                let (left, right) = self.stack.split_at_mut(ply);
                let src = &left[ap];
                let dst = &mut right[0];

                match (n_add, n_sub) {
                    (0, 0) => {
                        dst.acc[persp].copy_from_slice(&src.acc[persp]);
                        dst.psqt[persp] = src.psqt[persp];
                    }
                    (1, 1) => {
                        simd::ft_copy_add1_sub1(
                            &src.acc[persp],
                            &mut dst.acc[persp],
                            &src.psqt[persp],
                            &mut dst.psqt[persp],
                            adds[0],
                            subs[0],
                            net,
                        );
                    }
                    (1, 2) => {
                        simd::ft_copy_add1_sub2(
                            &src.acc[persp],
                            &mut dst.acc[persp],
                            &src.psqt[persp],
                            &mut dst.psqt[persp],
                            adds[0],
                            subs[0],
                            subs[1],
                            net,
                        );
                    }
                    _ => {
                        simd::ft_copy_delta(
                            &src.acc[persp],
                            &mut dst.acc[persp],
                            &src.psqt[persp],
                            &mut dst.psqt[persp],
                            &adds[..n_add],
                            &subs[..n_sub],
                            net,
                        );
                    }
                }

                dst.bb = pos.pieces;
                dst.bucket[persp] = bucket as u8;
                dst.mirror[persp] = mirror as u8;
                dst.computed[persp] = true;
                return;
            }
        }

        // Finny Table single-pass refresh & store
        let m_idx = usize::from(mirror != 0);
        let entry = &mut self.finny[persp][m_idx][bucket];
        let mut adds = [0usize; 32];
        let mut subs = [0usize; 32];
        let mut n_add = 0usize;
        let mut n_sub = 0usize;

        for piece_idx in 0..12usize {
            let diff = pos.pieces[piece_idx] ^ entry.bb[piece_idx];
            if diff == 0 {
                continue;
            }
            let piece_color = piece_idx / 6;
            let piece_type = piece_idx % 6;

            let mut added = diff & pos.pieces[piece_idx];
            while added != 0 {
                let sq = pop_lsb(&mut added);
                adds[n_add] = feature_index(persp, bucket, mirror, piece_color, piece_type, sq);
                n_add += 1;
            }

            let mut removed = diff & entry.bb[piece_idx];
            while removed != 0 {
                let sq = pop_lsb(&mut removed);
                subs[n_sub] = feature_index(persp, bucket, mirror, piece_color, piece_type, sq);
                n_sub += 1;
            }
        }

        let dst = &mut self.stack[ply];
        simd::ft_update_finny_and_copy(
            &mut entry.acc,
            &mut dst.acc[persp],
            &mut entry.psqt,
            &mut dst.psqt[persp],
            &adds[..n_add],
            &subs[..n_sub],
            net,
        );
        entry.bb = pos.pieces;
        dst.bb = pos.pieces;
        dst.bucket[persp] = bucket as u8;
        dst.mirror[persp] = mirror as u8;
        dst.computed[persp] = true;
    }
}
