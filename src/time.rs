use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;

use crate::types::Color;

#[derive(Clone, Debug)]
pub enum SearchLimit {
    Infinite,
    Depth(i32),
    Nodes(u64),
    MoveTime(u64),
    Mate(u32),
    Clock {
        wtime: u64,
        btime: u64,
        winc: u64,
        binc: u64,
        movestogo: Option<u32>,
    },
}

#[derive(Clone, Debug)]
pub struct TimeManager {
    pub start: Instant,
    pub max_depth: i32,
    pub max_nodes: u64,
    pub soft_limit_ms: u64,
    pub hard_limit_ms: u64,
    pub is_clock: bool,
    pub target_mate: Option<u32>,
    pub pondering: Arc<AtomicBool>,
    pub ponder_offset_ms: Arc<AtomicU64>,
}

impl TimeManager {
    pub fn new(limit: &SearchLimit, stm: Color, move_overhead_ms: u64) -> TimeManager {
        Self::new_with_ponder(
            limit,
            stm,
            move_overhead_ms,
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicU64::new(0)),
        )
    }

    pub fn new_with_ponder(
        limit: &SearchLimit,
        stm: Color,
        move_overhead_ms: u64,
        pondering: Arc<AtomicBool>,
        ponder_offset_ms: Arc<AtomicU64>,
    ) -> TimeManager {
        let start = Instant::now();
        match *limit {
            SearchLimit::Infinite => TimeManager {
                start,
                max_depth: 120,
                max_nodes: u64::MAX,
                soft_limit_ms: u64::MAX,
                hard_limit_ms: u64::MAX,
                is_clock: false,
                target_mate: None,
                pondering,
                ponder_offset_ms,
            },
            SearchLimit::Depth(d) => TimeManager {
                start,
                max_depth: d.clamp(1, 120),
                max_nodes: u64::MAX,
                soft_limit_ms: u64::MAX,
                hard_limit_ms: u64::MAX,
                is_clock: false,
                target_mate: None,
                pondering,
                ponder_offset_ms,
            },
            SearchLimit::Nodes(n) => TimeManager {
                start,
                max_depth: 120,
                max_nodes: n.max(1),
                soft_limit_ms: u64::MAX,
                hard_limit_ms: u64::MAX,
                is_clock: false,
                target_mate: None,
                pondering,
                ponder_offset_ms,
            },
            SearchLimit::Mate(m) => TimeManager {
                start,
                max_depth: 120,
                max_nodes: u64::MAX,
                soft_limit_ms: u64::MAX,
                hard_limit_ms: u64::MAX,
                is_clock: false,
                target_mate: Some(m.max(1)),
                pondering,
                ponder_offset_ms,
            },
            SearchLimit::MoveTime(ms) => {
                let hard = ms.saturating_sub(move_overhead_ms.min(ms / 2)).max(1);
                TimeManager {
                    start,
                    max_depth: 120,
                    max_nodes: u64::MAX,
                    soft_limit_ms: hard,
                    hard_limit_ms: hard,
                    is_clock: false,
                    target_mate: None,
                    pondering,
                    ponder_offset_ms,
                }
            }
            SearchLimit::Clock {
                wtime,
                btime,
                winc,
                binc,
                movestogo,
            } => {
                let (our_time, our_inc) = if stm == Color::White {
                    (wtime, winc)
                } else {
                    (btime, binc)
                };
                let safe_overhead = move_overhead_ms.max(15);
                let usable = our_time.saturating_sub(safe_overhead).max(1);
                let (soft, mut hard) = if let Some(mtg) = movestogo {
                    let mtg = (mtg as u64).max(1);
                    let base = usable / (mtg + 1) + (our_inc * 3) / 4;
                    let soft = base.min(usable / 2).max(1);
                    let hard = (base * 3).min((usable * 7) / 10).max(soft);
                    (soft, hard)
                } else {
                    let base = usable / 26 + (our_inc * 3) / 4;
                    let soft = base.min(usable / 3).max(1);
                    let hard = (base * 4).min((usable * 3) / 5).max(soft);
                    (soft, hard)
                };
                // Tight low-time safety buffer to eliminate flag overruns under concurrency.
                if usable < 600 {
                    hard = hard.min((usable * 3) / 5).max(1);
                }
                let soft = soft.min(hard);
                TimeManager {
                    start,
                    max_depth: 120,
                    max_nodes: u64::MAX,
                    soft_limit_ms: soft,
                    hard_limit_ms: hard,
                    is_clock: true,
                    target_mate: None,
                    pondering,
                    ponder_offset_ms,
                }
            }
        }
    }

    #[inline(always)]
    pub fn elapsed_ms(&self) -> u64 {
        self.start.elapsed().as_millis() as u64
    }

    /// Elapsed milliseconds since search start or since `ponderhit` released the clock.
    #[inline(always)]
    pub fn clock_elapsed_ms(&self) -> u64 {
        self.elapsed_ms()
            .saturating_sub(self.ponder_offset_ms.load(Ordering::Acquire))
    }

    #[inline(always)]
    pub fn hard_expired(&self) -> bool {
        if self.pondering.load(Ordering::Acquire) {
            return false;
        }
        self.hard_limit_ms != u64::MAX && self.clock_elapsed_ms() >= self.hard_limit_ms
    }

    /// Multi-signal soft time controller (node fraction, stability streak, score trend, easy-move).
    pub fn should_stop_soft(
        &self,
        depth: i32,
        best_move_nodes_fraction: f64,
        best_move_stability: u32,
        score_delta: i32,
    ) -> bool {
        if self.pondering.load(Ordering::Acquire) || self.soft_limit_ms == u64::MAX {
            return false;
        }
        let elapsed = self.clock_elapsed_ms();
        if elapsed >= self.hard_limit_ms {
            return true;
        }
        if !self.is_clock || depth < 5 {
            return elapsed >= self.soft_limit_ms;
        }

        let mut scale = 1.0f64;

        // Concentrate less time when one move dominates root nodes; invest more when contested.
        let node_factor = (1.55 - best_move_nodes_fraction) * 1.35;
        scale *= node_factor.clamp(0.50, 1.75);

        // Best-move stability across consecutive iterations.
        let stab_factor = match best_move_stability {
            0..=1 => 1.22,
            2 => 1.05,
            3..=4 => 0.90,
            5..=7 => 0.78,
            _ => 0.68,
        };
        scale *= stab_factor;

        // React to score drops (verify tactics) and sudden score spikes (confirm winning lines).
        if score_delta < -160 {
            scale *= 1.50;
        } else if score_delta < -75 {
            scale *= 1.22;
        } else if score_delta > 160 {
            scale *= 1.12;
        }

        // Easy-move fast exit when one move absorbs >90% of nodes and has been stable.
        if depth >= 8 && best_move_nodes_fraction > 0.90 && best_move_stability >= 4 {
            scale *= 0.80;
        }

        let adjusted = ((self.soft_limit_ms as f64) * scale.clamp(0.45, 1.85)) as u64;
        elapsed >= adjusted.min(self.hard_limit_ms)
    }
}
