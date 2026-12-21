use std::sync::atomic::{AtomicU64, AtomicU8, Ordering};
use std::thread;

use crate::types::{Move, SCORE_MATE_IN_MAX, SCORE_NONE};

const CLUSTER_SIZE: usize = 4;

#[derive(Copy, Clone, Eq, PartialEq, Debug)]
#[repr(u8)]
pub enum TTBound {
    None = 0,
    Upper = 1,
    Lower = 2,
    Exact = 3,
}

impl TTBound {
    #[inline(always)]
    const fn from_u8(v: u8) -> TTBound {
        match v & 3 {
            1 => TTBound::Upper,
            2 => TTBound::Lower,
            3 => TTBound::Exact,
            _ => TTBound::None,
        }
    }
}

#[derive(Copy, Clone, Debug)]
pub struct TTProbe {
    pub mv: Move,
    pub score: i32,
    pub static_eval: i32,
    pub depth: i32,
    pub bound: TTBound,
    pub was_pv: bool,
}

struct AtomicTTEntry {
    key_xor: AtomicU64,
    data: AtomicU64,
}

/// 4-entry, 64-byte cache-line-aligned lockless Transposition Table cluster.
#[repr(C, align(64))]
struct TTCluster {
    entries: [AtomicTTEntry; CLUSTER_SIZE],
}

pub struct TranspositionTable {
    clusters: Box<[TTCluster]>,
    generation: AtomicU8,
}

#[inline(always)]
fn pack_data(
    mv: Move,
    score: i16,
    static_eval: i16,
    depth: u8,
    age: u8,
    was_pv: bool,
    bound: TTBound,
) -> u64 {
    let meta = ((age & 0x1F) << 3) | (u8::from(was_pv) << 2) | (bound as u8 & 0x03);
    (mv.raw() as u64)
        | (((score as u16) as u64) << 16)
        | (((static_eval as u16) as u64) << 32)
        | ((depth as u64) << 48)
        | ((meta as u64) << 56)
}

#[inline(always)]
fn unpack_data(raw: u64) -> (Move, i16, i16, u8, u8, bool, TTBound) {
    let mv = Move((raw & 0xFFFF) as u16);
    let score = ((raw >> 16) & 0xFFFF) as u16 as i16;
    let static_eval = ((raw >> 32) & 0xFFFF) as u16 as i16;
    let depth = ((raw >> 48) & 0xFF) as u8;
    let meta = ((raw >> 56) & 0xFF) as u8;
    let age = (meta >> 3) & 0x1F;
    let was_pv = ((meta >> 2) & 1) != 0;
    let bound = TTBound::from_u8(meta & 0x03);
    (mv, score, static_eval, depth, age, was_pv, bound)
}

#[inline(always)]
fn age_distance(cur_age: u8, entry_age: u8) -> i32 {
    cur_age.wrapping_sub(entry_age) as i32 & 0x1F
}

#[inline(always)]
pub fn score_to_tt(score: i32, ply: usize) -> i16 {
    if score >= SCORE_MATE_IN_MAX {
        (score + ply as i32) as i16
    } else if score <= -SCORE_MATE_IN_MAX {
        (score - ply as i32) as i16
    } else {
        score as i16
    }
}

#[inline(always)]
pub fn score_from_tt(score: i16, ply: usize) -> i32 {
    let s = score as i32;
    if s >= SCORE_MATE_IN_MAX {
        s - ply as i32
    } else if s <= -SCORE_MATE_IN_MAX {
        s + ply as i32
    } else {
        s
    }
}

impl TranspositionTable {
    pub fn new(mb: usize) -> TranspositionTable {
        let mb = mb.clamp(1, 65_536);
        let bytes = mb * 1024 * 1024;
        let count = (bytes / std::mem::size_of::<TTCluster>()).max(256);
        let mut vec = Vec::with_capacity(count);
        for _ in 0..count {
            vec.push(TTCluster {
                entries: [
                    AtomicTTEntry {
                        key_xor: AtomicU64::new(0),
                        data: AtomicU64::new(0),
                    },
                    AtomicTTEntry {
                        key_xor: AtomicU64::new(0),
                        data: AtomicU64::new(0),
                    },
                    AtomicTTEntry {
                        key_xor: AtomicU64::new(0),
                        data: AtomicU64::new(0),
                    },
                    AtomicTTEntry {
                        key_xor: AtomicU64::new(0),
                        data: AtomicU64::new(0),
                    },
                ],
            });
        }
        TranspositionTable {
            clusters: vec.into_boxed_slice(),
            generation: AtomicU8::new(1),
        }
    }

    pub fn clear(&self) {
        let n_threads = thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1)
            .min(8);
        if self.clusters.len() < 65_536 || n_threads <= 1 {
            for c in self.clusters.iter() {
                for e in c.entries.iter() {
                    e.key_xor.store(0, Ordering::Relaxed);
                    e.data.store(0, Ordering::Relaxed);
                }
            }
        } else {
            let chunk_size = self.clusters.len().div_ceil(n_threads);
            thread::scope(|s| {
                for chunk in self.clusters.chunks(chunk_size) {
                    s.spawn(move || {
                        for c in chunk {
                            for e in c.entries.iter() {
                                e.key_xor.store(0, Ordering::Relaxed);
                                e.data.store(0, Ordering::Relaxed);
                            }
                        }
                    });
                }
            });
        }
        self.generation.store(1, Ordering::Relaxed);
    }

    pub fn new_search(&self) {
        let prev = self.generation.load(Ordering::Relaxed);
        let next = (prev.wrapping_add(1)) & 0x1F;
        self.generation
            .store(if next == 0 { 1 } else { next }, Ordering::Relaxed);
    }

    #[inline(always)]
    fn cluster_index(&self, key: u64) -> usize {
        (((key as u128) * (self.clusters.len() as u128)) >> 64) as usize
    }

    #[inline(always)]
    pub fn prefetch(&self, key: u64) {
        #[cfg(target_arch = "x86_64")]
        unsafe {
            let idx = self.cluster_index(key);
            let ptr = self.clusters.as_ptr().add(idx) as *const i8;
            std::arch::x86_64::_mm_prefetch(ptr, std::arch::x86_64::_MM_HINT_T0);
        }
    }

    #[inline]
    pub fn probe(&self, key: u64, ply: usize) -> Option<TTProbe> {
        let idx = self.cluster_index(key);
        let cluster = unsafe { self.clusters.get_unchecked(idx) };
        for entry in cluster.entries.iter() {
            let data = entry.data.load(Ordering::Relaxed);
            if data == 0 {
                continue;
            }
            let kx = entry.key_xor.load(Ordering::Relaxed);
            if (kx ^ data) != key {
                continue;
            }
            let (mv, score_raw, eval_raw, depth, _age, was_pv, bound) = unpack_data(data);
            if bound == TTBound::None {
                continue;
            }
            let score = if score_raw == SCORE_NONE as i16 {
                SCORE_NONE
            } else {
                score_from_tt(score_raw, ply)
            };
            let static_eval = if eval_raw == SCORE_NONE as i16 {
                SCORE_NONE
            } else {
                eval_raw as i32
            };
            return Some(TTProbe {
                mv,
                score,
                static_eval,
                depth: depth as i32,
                bound,
                was_pv,
            });
        }
        None
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub fn store(
        &self,
        key: u64,
        mv: Move,
        score: i32,
        static_eval: i32,
        depth: i32,
        bound: TTBound,
        was_pv: bool,
        ply: usize,
    ) {
        let idx = self.cluster_index(key);
        let cluster = unsafe { self.clusters.get_unchecked(idx) };
        let cur_age = self.generation.load(Ordering::Relaxed);
        let depth_u8 = depth.clamp(0, 255) as u8;

        let mut replace_idx = 0usize;
        let mut worst_quality = i32::MAX;
        let mut matched_same_key = false;
        let mut preserved_mv = Move::NONE;

        for (slot, entry) in cluster.entries.iter().enumerate() {
            let existing_data = entry.data.load(Ordering::Relaxed);
            if existing_data == 0 {
                replace_idx = slot;
                break;
            }
            let existing_kx = entry.key_xor.load(Ordering::Relaxed);
            let (old_mv, _, _, old_depth, old_age, _, old_bound) = unpack_data(existing_data);
            if (existing_kx ^ existing_data) == key {
                // Same position already in cluster: respect depth/exact replacement guard.
                if old_bound != TTBound::None
                    && bound != TTBound::Exact
                    && old_age == cur_age
                    && depth_u8.saturating_add(3) < old_depth
                {
                    return;
                }
                replace_idx = slot;
                matched_same_key = true;
                preserved_mv = old_mv;
                break;
            }
            let quality = (old_depth as i32) - 8 * age_distance(cur_age, old_age);
            if quality < worst_quality {
                worst_quality = quality;
                replace_idx = slot;
            }
        }

        let stored_mv = if mv.is_none() && matched_same_key {
            preserved_mv
        } else {
            mv
        };
        let score_i16 = if score == SCORE_NONE {
            SCORE_NONE as i16
        } else {
            score_to_tt(score, ply)
        };
        let eval_i16 = if static_eval == SCORE_NONE {
            SCORE_NONE as i16
        } else {
            static_eval.clamp(-30_000, 30_000) as i16
        };

        let packed = pack_data(
            stored_mv, score_i16, eval_i16, depth_u8, cur_age, was_pv, bound,
        );
        let target = unsafe { cluster.entries.get_unchecked(replace_idx) };
        target.key_xor.store(key ^ packed, Ordering::Relaxed);
        target.data.store(packed, Ordering::Relaxed);
    }

    pub fn hashfull(&self) -> u32 {
        let cur_age = self.generation.load(Ordering::Relaxed);
        let sample_clusters = self.clusters.len().min(1000 / CLUSTER_SIZE);
        let mut used = 0u32;
        for c in &self.clusters[..sample_clusters] {
            for e in c.entries.iter() {
                let data = e.data.load(Ordering::Relaxed);
                if data != 0 {
                    let (_, _, _, _, age, _, bound) = unpack_data(data);
                    if bound != TTBound::None && age == cur_age {
                        used += 1;
                    }
                }
            }
        }
        used
    }
}
