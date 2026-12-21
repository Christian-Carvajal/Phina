use std::alloc::{alloc_zeroed, handle_alloc_error, Layout};

use crate::board::threats::Threats;
use crate::board::Position;
use crate::search::params::{CORR_HIST_MAX, CORR_HIST_SCALE, HIST_MAX};
use crate::types::{piece_type, Move, PieceType, MAX_PLY};

const CORR_SIZE: usize = 16_384;
const CORR_MASK: usize = CORR_SIZE - 1;
const PAWN_HIST_SIZE: usize = 256;
const PAWN_HIST_MASK: usize = PAWN_HIST_SIZE - 1;

#[derive(Copy, Clone, Default)]
pub struct ContContext {
    pub prev1: Option<(u8, u8)>,
    pub prev2: Option<(u8, u8)>,
    pub prev4: Option<(u8, u8)>,
    pub prev6: Option<(u8, u8)>,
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

#[inline(always)]
fn gravity_update(entry: &mut i16, bonus: i32, limit: i32) {
    let clamped = bonus.clamp(-limit, limit);
    let cur = *entry as i32;
    let next = cur + clamped - (cur * clamped.abs()) / limit;
    *entry = next.clamp(-limit, limit) as i16;
}

type ThreatQuietTable = [[[[[i16; 2]; 2]; 64]; 64]; 2];
type ContTable = [[[[i16; 64]; 12]; 64]; 12];

pub struct HistoryTables {
    /// Threat-indexed butterfly quiet history: [color][from][to][from_threat][to_threat]
    pub quiet: Box<ThreatQuietTable>,
    /// Pawn-structure quiet history: [pawn_key & 511][moved_piece][to]
    pub pawn_hist: Box<[[[i16; 64]; 12]; PAWN_HIST_SIZE]>,
    /// Capture history: [moved_piece][to][captured_pt]
    pub capture: Box<[[[i16; 6]; 64]; 12]>,
    /// Continuation history (1, 2, 4, 6-ply): [prev_piece][prev_to][cur_piece][cur_to]
    pub cont: Box<ContTable>,
    /// Killer moves per ply
    pub killers: [[Move; 2]; MAX_PLY + 4],
    /// Countermove: [prev_piece][prev_to]
    pub countermoves: Box<[[Move; 64]; 12]>,
    /// 5-Way static evaluation correction histories (cache-compact):
    pub pawn_corr: Box<[[i16; CORR_SIZE]; 2]>,
    pub non_pawn_corr: Box<[[[i16; CORR_SIZE]; 2]; 2]>,
    pub minor_corr: Box<[[i16; CORR_SIZE]; 2]>,
    pub major_corr: Box<[[i16; CORR_SIZE]; 2]>,
    pub cont_corr: Box<[[[i16; 64]; 12]; 2]>,
}

impl Default for HistoryTables {
    fn default() -> Self {
        Self::new()
    }
}

impl HistoryTables {
    pub fn new() -> HistoryTables {
        HistoryTables {
            quiet: alloc_boxed_zeroed(),
            pawn_hist: alloc_boxed_zeroed(),
            capture: alloc_boxed_zeroed(),
            cont: alloc_boxed_zeroed(),
            killers: [[Move::NONE; 2]; MAX_PLY + 4],
            countermoves: alloc_boxed_zeroed(),
            pawn_corr: alloc_boxed_zeroed(),
            non_pawn_corr: alloc_boxed_zeroed(),
            minor_corr: alloc_boxed_zeroed(),
            major_corr: alloc_boxed_zeroed(),
            cont_corr: alloc_boxed_zeroed(),
        }
    }

    pub fn clear(&mut self) {
        self.quiet.iter_mut().for_each(|c| {
            c.iter_mut().for_each(|f| {
                f.iter_mut()
                    .for_each(|t| t.iter_mut().for_each(|r| r.fill(0)))
            });
        });
        self.pawn_hist.iter_mut().for_each(|p| {
            p.iter_mut().for_each(|pc| pc.fill(0));
        });
        self.capture.iter_mut().for_each(|p| {
            p.iter_mut().for_each(|t| t.fill(0));
        });
        self.cont.iter_mut().for_each(|p1| {
            p1.iter_mut().for_each(|s1| {
                s1.iter_mut().for_each(|p2| p2.fill(0));
            });
        });
        self.killers.fill([Move::NONE; 2]);
        self.countermoves
            .iter_mut()
            .for_each(|p| p.fill(Move::NONE));
        self.pawn_corr.iter_mut().for_each(|c| c.fill(0));
        self.non_pawn_corr.iter_mut().for_each(|s| {
            s.iter_mut().for_each(|c| c.fill(0));
        });
        self.minor_corr.iter_mut().for_each(|c| c.fill(0));
        self.major_corr.iter_mut().for_each(|c| c.fill(0));
        self.cont_corr.iter_mut().for_each(|s| {
            s.iter_mut().for_each(|p| p.fill(0));
        });
    }

    pub fn age_for_new_search(&mut self) {
        self.killers.fill([Move::NONE; 2]);
        for c in self.quiet.iter_mut() {
            for from in c.iter_mut() {
                for to in from.iter_mut() {
                    for ft in to.iter_mut() {
                        for v in ft.iter_mut() {
                            *v -= *v / 4;
                        }
                    }
                }
            }
        }
    }

    #[inline(always)]
    pub fn add_killer(&mut self, ply: usize, mv: Move) {
        if ply < MAX_PLY && self.killers[ply][0] != mv {
            self.killers[ply][1] = self.killers[ply][0];
            self.killers[ply][0] = mv;
        }
    }

    #[inline(always)]
    pub fn update_quiet(
        &mut self,
        pos: &Position,
        mv: Move,
        moved_piece: u8,
        threats: &Threats,
        ctx: &ContContext,
        bonus: i32,
    ) {
        let from = mv.from_sq();
        let to = mv.to_sq();
        let (ft, tt) = threats.move_threat_bits(piece_type(moved_piece), from, to);
        gravity_update(
            &mut self.quiet[pos.stm.index()][from as usize][to as usize][ft][tt],
            bonus,
            HIST_MAX,
        );

        if moved_piece < 12 {
            let p_idx = (pos.pawn_key as usize) & PAWN_HIST_MASK;
            gravity_update(
                &mut self.pawn_hist[p_idx][moved_piece as usize][to as usize],
                bonus / 2,
                HIST_MAX,
            );

            let entries = [
                (ctx.prev1, bonus),
                (ctx.prev2, (bonus * 3) / 4),
                (ctx.prev4, bonus / 2),
                (ctx.prev6, bonus / 3),
            ];
            for (prev, w_bonus) in entries {
                if let Some((pp, pt)) = prev {
                    if pp < 12 {
                        gravity_update(
                            &mut self.cont[pp as usize][pt as usize][moved_piece as usize]
                                [to as usize],
                            w_bonus,
                            HIST_MAX,
                        );
                    }
                }
            }
        }
    }

    #[inline(always)]
    pub fn update_capture(&mut self, moved_piece: u8, to: u8, cap_pt: PieceType, bonus: i32) {
        if moved_piece < 12 {
            gravity_update(
                &mut self.capture[moved_piece as usize][to as usize][cap_pt.index()],
                bonus,
                HIST_MAX,
            );
        }
    }

    #[inline(always)]
    pub fn quiet_score(
        &self,
        pos: &Position,
        mv: Move,
        moved_piece: u8,
        threats: &Threats,
        ctx: &ContContext,
    ) -> i32 {
        let from = mv.from_sq();
        let to = mv.to_sq();
        let (ft, tt) = threats.move_threat_bits(piece_type(moved_piece), from, to);
        let mut s = self.quiet[pos.stm.index()][from as usize][to as usize][ft][tt] as i32;

        if moved_piece < 12 {
            let p_idx = (pos.pawn_key as usize) & PAWN_HIST_MASK;
            s += self.pawn_hist[p_idx][moved_piece as usize][to as usize] as i32;

            if let Some((pp, pt)) = ctx.prev1 {
                if pp < 12 {
                    s += self.cont[pp as usize][pt as usize][moved_piece as usize][to as usize]
                        as i32;
                }
            }
            if let Some((pp, pt)) = ctx.prev2 {
                if pp < 12 {
                    s += (self.cont[pp as usize][pt as usize][moved_piece as usize][to as usize]
                        as i32
                        * 3)
                        / 4;
                }
            }
            if let Some((pp, pt)) = ctx.prev4 {
                if pp < 12 {
                    s += (self.cont[pp as usize][pt as usize][moved_piece as usize][to as usize]
                        as i32)
                        / 2;
                }
            }
            if let Some((pp, pt)) = ctx.prev6 {
                if pp < 12 {
                    s += (self.cont[pp as usize][pt as usize][moved_piece as usize][to as usize]
                        as i32)
                        / 3;
                }
            }
        }
        s
    }

    #[inline(always)]
    pub fn capture_score(&self, moved_piece: u8, to: u8, cap_pt: PieceType) -> i32 {
        if moved_piece < 12 {
            self.capture[moved_piece as usize][to as usize][cap_pt.index()] as i32
        } else {
            0
        }
    }

    #[inline(always)]
    pub fn set_countermove(&mut self, prev1: Option<(u8, u8)>, mv: Move) {
        if let Some((pp, pt)) = prev1 {
            if pp < 12 {
                self.countermoves[pp as usize][pt as usize] = mv;
            }
        }
    }

    #[inline(always)]
    pub fn get_countermove(&self, prev1: Option<(u8, u8)>) -> Move {
        if let Some((pp, pt)) = prev1 {
            if pp < 12 {
                return self.countermoves[pp as usize][pt as usize];
            }
        }
        Move::NONE
    }

    /// 5-way blended static eval correction (pawn, white/black non-pawn, minor, major, continuation).
    #[inline(always)]
    pub fn eval_correction(&self, pos: &Position, ctx: &ContContext) -> i32 {
        let s = pos.stm.index();
        let p_corr = self.pawn_corr[s][(pos.pawn_key as usize) & CORR_MASK] as i32;
        let np_w = self.non_pawn_corr[s][0][(pos.non_pawn_key[0] as usize) & CORR_MASK] as i32;
        let np_b = self.non_pawn_corr[s][1][(pos.non_pawn_key[1] as usize) & CORR_MASK] as i32;
        let min_c = self.minor_corr[s][(pos.minor_key as usize) & CORR_MASK] as i32;
        let maj_c = self.major_corr[s][(pos.major_key as usize) & CORR_MASK] as i32;

        let mut c_corr = 0i32;
        if let Some((p1, t1)) = ctx.prev1 {
            if p1 < 12 {
                c_corr = self.cont_corr[s][p1 as usize][t1 as usize] as i32;
            }
        }

        let blended =
            (p_corr * 30 + (np_w + np_b) * 20 + min_c * 18 + maj_c * 18 + c_corr * 22) / 128;
        blended.clamp(-750, 750)
    }

    #[inline(always)]
    pub fn update_correction(&mut self, pos: &Position, ctx: &ContContext, diff: i32, depth: i32) {
        let weight = (depth * depth + 2 * depth + 1).min(128);
        let scaled_diff = (diff * CORR_HIST_SCALE) / 256;
        let s = pos.stm.index();

        let update_slot = |entry: &mut i16, w: i32| {
            let val = ((*entry as i32) * (256 - w) + scaled_diff * w) / 256;
            *entry = val.clamp(-CORR_HIST_MAX, CORR_HIST_MAX) as i16;
        };

        update_slot(
            &mut self.pawn_corr[s][(pos.pawn_key as usize) & CORR_MASK],
            weight,
        );
        update_slot(
            &mut self.non_pawn_corr[s][0][(pos.non_pawn_key[0] as usize) & CORR_MASK],
            weight,
        );
        update_slot(
            &mut self.non_pawn_corr[s][1][(pos.non_pawn_key[1] as usize) & CORR_MASK],
            weight,
        );
        update_slot(
            &mut self.minor_corr[s][(pos.minor_key as usize) & CORR_MASK],
            (weight * 3) / 4,
        );
        update_slot(
            &mut self.major_corr[s][(pos.major_key as usize) & CORR_MASK],
            (weight * 3) / 4,
        );

        if let Some((p1, t1)) = ctx.prev1 {
            if p1 < 12 {
                update_slot(
                    &mut self.cont_corr[s][p1 as usize][t1 as usize],
                    (weight * 3) / 4,
                );
            }
        }
    }
}
