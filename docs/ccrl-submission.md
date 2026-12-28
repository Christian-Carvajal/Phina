# CCRL Submission Checklist

This document summarizes all technical requirements and metadata for submitting **Phina** to the CCRL (Computer Chess Rating Lists) Blitz, 40/15, and FRC leaderboards.

## Engine Identity
- **Name:** `Phina 1.1.0`
- **Author:** `Christian Ezekiel Carvajal`
- **Language:** Pure Rust (zero external crate dependencies, `std` + `std::arch` only)
- **License:** GNU General Public License v3.0 (`GPL-3.0-only`)
- **Protocol:** UCI (Standard Chess + `UCI_Chess960` / FRC / DFRC)
- **Evaluator:** `(768x16 -> 1536)x2 -> 16 -> 32 -> 1 + PSQT` NNUE (`networks/phina.nnue`, `phina-net-002`, `38,180,416` bytes, SHA-256 `bcd882c354f414cff0c3b79af10c1c37d44aff01f9b41d40bed7ea3356aaa1fe`)
- **Estimated Strength:** **`3,581 (+8 / -8) Elo`** CCRL Blitz (`2+1`, 1CPU) Bayesian Elo (`5,000` games against 10 CCRL anchor engines, `50.31%` score, `0` errors)

## Recommended Release Binaries
- `phina-1.1.0-windows-x86-64-avx2-bmi2-pgo.exe` (`x86-64-v3`, portable LLVM PGO AVX2 + BMI2)
- `phina-windows-x86-64-avx512-vnni.exe` (`x86-64-v4 + avx512vnni`, modern Intel/AMD Zen 4+)
- `phina-windows-x86-64-avx2-bmi2.exe` (`x86-64-v3`, portable inlined AVX2 + BMI2)
- `phina-windows-x86-64-avx2.exe` (`x86-64-v3 -bmi2`, Zen 1/2 / non-BMI2 AVX2)
- `phina-windows-x86-64-popcnt.exe` (`x86-64-v2`, legacy x86-64 compatibility)
- `phina-linux-x86-64-avx512-vnni`, `phina-linux-x86-64-avx2-bmi2`, `phina-linux-x86-64-avx2`, `phina-linux-x86-64-popcnt`, `phina-linux-aarch64-neon`
- `phina-macos-aarch64-neon`, `phina-macos-x86-64-avx2`, `phina-macos-x86-64-popcnt`

All release binaries embed `networks/phina.nnue` (`phina-net-002`) at compile time and also support runtime loading via `setoption name EvalFile value <path>`.

## Pre-Submission Verification Gates
1. **Formatting & Lints:** `cargo fmt --all -- --check` and `cargo clippy --all-targets -- -D warnings`.
2. **Test Suite:** `cargo test --release` (`20/20` passed: Perft standard + FRC + asymmetric DFRC, NNUE DFRC/parity, repetition/EP/50-move correctness, UCI smoke + MultiPV + WDL + searchmoves + Ponder/ponderhit).
3. **NNUE Bit-Exactness:** `phina verify-nnue` reports `0` max diff across scalar vs SIMD, color symmetry, perft walk, and 4T SMP search audit.
4. **Determinism:** Two consecutive `phina bench 10 1` runs return identical single-thread node counts (`1,663,688`).
5. **Tournament Stability & Calibration:** **`3,581 (+8 / -8) Elo`** CCRL 2+1 Bayesian Elo over **5,000 games** (`500` games each vs 10 CCRL engines at `8+0.08`, `Hash=64 MB`, `Threads=1`, `1,563W - 1,532L - 1,905D`, `50.31%`) with **`0` crashes, `0` illegal moves, `0` warnings, and `0` time forfeits**.
6. **Originality:** Clean-room Rust implementation and original `phina-net-002` NNUE weights written and trained by Christian Ezekiel Carvajal under `GPL-3.0-only`.
