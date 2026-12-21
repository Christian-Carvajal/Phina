use crate::types::{is_mate_score, SCORE_MATE_IN_MAX};

/// Computes `(win, draw, loss)` probabilities in permille (`0..=1000`, summing to `1000`)
/// calibrated for Phina's `EVAL_SCALE = 400` WDL centipawn scale and material phase (`0..=62`).
pub fn score_to_wdl(score: i32, material_phase: i32) -> (i32, i32, i32) {
    if score >= SCORE_MATE_IN_MAX {
        return (1000, 0, 0);
    }
    if score <= -SCORE_MATE_IN_MAX {
        return (0, 0, 1000);
    }

    let (a, b) = wdl_params(material_phase);
    let s = (score as f64).clamp(-4000.0, 4000.0);

    let win_prob = 1.0 / (1.0 + ((a - s) / b).exp());
    let loss_prob = 1.0 / (1.0 + ((a + s) / b).exp());

    let w = (win_prob * 1000.0).round().clamp(0.0, 1000.0) as i32;
    let l = (loss_prob * 1000.0).round().clamp(0.0, (1000 - w) as f64) as i32;
    let d = 1000 - w - l;
    (w, d, l)
}

/// Normalizes Phina's internal `EVAL_SCALE = 400` centipawns so that `+100 cp` matches
/// the 50% win-rate inflection point `a(material_phase)` of the WDL model.
pub fn normalize_eval_cp(score: i32, material_phase: i32) -> i32 {
    if is_mate_score(score) {
        return score;
    }
    let (a, _) = wdl_params(material_phase);
    ((score as f64) * 100.0 / a).round() as i32
}

#[inline]
fn wdl_params(material_phase: i32) -> (f64, f64) {
    let m = (material_phase.clamp(8, 62) as f64) / 62.0;
    // Inflection point `a` (50% win probability in raw cp): ~275 cp in opening/middlegame,
    // tapering smoothly to ~218 cp in low-material endgames.
    let a = 210.0 + 65.0 * m;
    // Logistic spread `b`: wider draw band in opening, sharper conversion in endgame.
    let b = 72.0 + 28.0 * m;
    (a, b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wdl_sums_to_1000_and_is_symmetric() {
        for phase in [0, 16, 32, 62] {
            for score in [-1200, -400, -250, 0, 250, 400, 1200] {
                let (w, d, l) = score_to_wdl(score, phase);
                assert_eq!(w + d + l, 1000);
                assert!(w >= 0 && d >= 0 && l >= 0);

                let (w_neg, d_neg, l_neg) = score_to_wdl(-score, phase);
                assert_eq!(w, l_neg);
                assert_eq!(l, w_neg);
                assert_eq!(d, d_neg);
            }
        }
        assert_eq!(score_to_wdl(SCORE_MATE_IN_MAX + 5, 40), (1000, 0, 0));
        assert_eq!(score_to_wdl(-SCORE_MATE_IN_MAX - 5, 40), (0, 0, 1000));
    }

    #[test]
    fn normalize_maps_inflection_to_100_cp() {
        let norm = normalize_eval_cp(275, 62);
        assert_eq!(norm, 100);
        assert_eq!(normalize_eval_cp(0, 62), 0);
        assert_eq!(normalize_eval_cp(-275, 62), -100);
    }
}
