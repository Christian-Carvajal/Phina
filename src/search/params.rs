use std::sync::OnceLock;

// Search parameters calibrated for Phina's EVAL_SCALE = 400 (~2.5x classical centipawns).
pub const ASP_MIN_DEPTH: i32 = 4;
pub const ASP_INITIAL_DELTA: i32 = 30;

pub const RFP_MAX_DEPTH: i32 = 8;
pub const RFP_MARGIN: i32 = 155;
pub const RFP_IMPROVING_BONUS: i32 = 65;
pub const RFP_TTPV_BONUS: i32 = 40;

pub const RAZOR_MAX_DEPTH: i32 = 3;
pub const RAZOR_BASE: i32 = 380;
pub const RAZOR_PER_DEPTH: i32 = 220;

pub const FUTILITY_MAX_DEPTH: i32 = 7;
pub const FUTILITY_BASE: i32 = 180;
pub const FUTILITY_PER_DEPTH: i32 = 145;

pub const NMP_MIN_DEPTH: i32 = 3;
pub const NMP_VERIFY_DEPTH: i32 = 14;
pub const NMP_EVAL_DIVISOR: i32 = 320;

pub const PROBCUT_MIN_DEPTH: i32 = 5;
pub const PROBCUT_MARGIN: i32 = 420;
pub const PROBCUT_IMPROVING_BONUS: i32 = 100;

pub const IIR_MIN_DEPTH: i32 = 4;

pub const SE_MIN_DEPTH: i32 = 7;
pub const SE_MARGIN_MULT: i32 = 3;
pub const SE_DOUBLE_MARGIN: i32 = 55;
pub const SE_MAX_DOUBLE_EXT: u8 = 6;

pub const HIST_PRUNE_MAX_DEPTH: i32 = 4;
pub const HIST_PRUNE_MARGIN: i32 = -2000;

pub const QS_DELTA_BASE: i32 = 420;
pub const QS_PIECE_VALUE: [i32; 6] = [250, 800, 825, 1250, 2400, 0];

// Classical material values for Static Exchange Evaluation (independent of NNUE scale).
pub const SEE_VALUE: [i32; 6] = [100, 320, 330, 500, 950, 20_000];
pub const SEE_QUIET_MARGIN: i32 = -55;
pub const SEE_NOISY_MARGIN: i32 = -20;

pub const HIST_MAX: i32 = 16_384;
pub const CORR_HIST_MAX: i32 = 1024;
pub const CORR_HIST_SCALE: i32 = 256;

/// Milliply (1024 = 1.0 ply) base LMR table.
static LMR_MILLIPLY: OnceLock<[[i32; 64]; 64]> = OnceLock::new();

#[inline(always)]
pub fn lmr_milliply(depth: i32, move_count: usize) -> i32 {
    let table = LMR_MILLIPLY.get_or_init(|| {
        let mut t = [[0i32; 64]; 64];
        for (d, row) in t.iter_mut().enumerate().skip(1) {
            for (m, cell) in row.iter_mut().enumerate().skip(1) {
                let r = 0.80 + (d as f64).ln() * (m as f64).ln() / 2.05;
                *cell = (r * 1024.0) as i32;
            }
        }
        t
    });
    table[(depth as usize).min(63)][move_count.min(63)]
}

#[inline(always)]
pub const fn lmp_limit(depth: i32, improving: bool) -> usize {
    let d = depth as usize;
    if improving {
        3 + d * d
    } else {
        (3 + d * d) / 2
    }
}
