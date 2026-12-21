# ADR-0005: Shift-Left Verification Gates, Branch Governance & Clean-Room Originality

- **Date:** 2026-12-20
- **Status:** Accepted
- **Author:** Christian Ezekiel Carvajal

## Context
As a chess engine grows in complexity, subtle bugs (off-by-one repetition checks, SIMD rounding drift, illegal ponder moves, or time-forfeit regressions) can slip into releases unless automated verification runs early in the developer loop. CCRL also enforces strict originality and licensing integrity.

## Decision
1. Enforce a tiered Shift-Left pipeline (`scripts/shift-left.ps1` + GitHub Actions CI):
   - **Quick (Pre-Commit):** `cargo fmt`, zero-dependency check, `networks/phina.nnue` SHA-256 check, secret scan, native `cargo clippy --all-targets -- -D warnings`.
   - **Full (Pre-Merge to `dev`):** Adds `x86-64-v4` AVX-512 clippy check, full `cargo test --release`, `phina verify-nnue` (`0` diffs), and 2x `phina bench 10 1` determinism check.
   - **Release (Pre-Tag on `release/vX.Y.Z`):** Adds 4-stage LLVM PGO build and 4T SMP bench validation.
2. Gate search/eval/NNUE merges into `dev` on Fastchess SPRT or multi-game testing recorded in `docs/ELO_LEDGER.md`.
3. Maintain strict clean-room Rust authorship under `GPL-3.0-only`, keeping zero third-party engine files or copied source code anywhere in the repository.

## Consequences
- **Positive:** Defective commits fail locally in seconds rather than corrupting tournaments or public releases, and every Elo gain is backed by reproducible evidence.
