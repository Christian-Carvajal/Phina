# ADR-0004: `EVAL_SCALE = 400` Search Margin Calibration & Phase-Aware WDL Model

- **Date:** 2026-12-20
- **Status:** Accepted
- **Author:** Christian Ezekiel Carvajal

## Context
Phina's NNUE network outputs WDL-trained centipawns scaled by `EVAL_SCALE = 400`, roughly `2.5x` larger than classical `100 cp = 1 pawn` values (an extra pawn evaluates around `250-350 cp`). Reusing classical `100 cp` pruning margins causes over-pruning and tactical blindness.

## Decision
1. Centralize all search pruning, reduction, aspiration, and SEE margins in `src/search/params.rs`, explicitly calibrated for `EVAL_SCALE = 400`.
2. Implement a phase-aware logistic WDL model in `src/wdl.rs` where the 50% win-probability inflection point `a(phase)` runs from ~`275 cp` in opening/middlegame down to ~`218 cp` in low-material endgames.
3. Keep raw `EVAL_SCALE = 400` output as the default (`NormalizeEval = false`) so `go` matches `eval` exactly, while allowing GUIs and users to toggle `NormalizeEval = true` (mapping `a(phase)` to `+100 cp`) and `UCI_ShowWDL = true` (`wdl <w> <d> <l>` summing to `1000`).

## Consequences
- **Positive:** Consistent tactical stability across opening, middlegame, and endgame, plus mathematically coherent WDL and normalized centipawn reporting for CCRL GUIs.
- **Future Work:** Expose `src/search/params.rs` for automated SPSA tuning in `v1.1.0`.
