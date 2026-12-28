# Changelog

All notable changes to Phina are documented in this file.

## [1.1.0] - 2026-12-28

### Verified Strength (`3,581 (+8 / -8)` CCRL 2+1 Bayesian Elo, `+13 Elo` over `v1.0.0`)
- **Official 5,000-Game Calibration:** Rated **`3,581 (+8 / -8) Elo`** via Remi Coulom's `bayeselo.exe` across 5,000 Fastchess games (`500` games per engine against 10 CCRL Blitz 2+1 engines within `+/- 120 Elo`, `8+0.08`, `Hash=64 MB`, `Threads=1`, `8moves_v3.epd`, `1,563W - 1,532L - 1,905D`, **`50.31%`**, `38.1%` draws, `0` Phina warnings, `0` time forfeits, `0` illegal moves, `0` crashes).

### Changed
- **Original Default NNUE Network (`phina-net-002`):** Replaced `phina-net-001` with Phina's original `(768x16 -> 1536)x2 -> 16 -> 32 -> 1 + PSQT` network `phina-net-002` (`phina-net-v2-bcd882c3.nnue`, `38,180,416` bytes, SHA-256 `bcd882c354f414cff0c3b79af10c1c37d44aff01f9b41d40bed7ea3356aaa1fe`), embedded at compile time across all release binaries.
- **Verification & Bench Signature:** Verified `0` max cp diff across scalar, AVX2+BMI2, AVX-512+VNNI, ARM64 NEON, color symmetry, perft walk, and 4T SMP audit (`verify-nnue`), `20 / 20` passing release tests, and deterministic `bench 10 1` signature of `1,663,688` nodes (`972k nps` PGO `x86-64-v3`).
- **Release Infrastructure:** Updated `networks/manifest.json`, `networks/default.sha256`, CI/Release workflows, and CCRL submission documentation for `v1.1.0`.

## [1.0.0] - 2026-12-20

### Flagship Debut (`3,568 (+8 / -8)` CCRL 2+1 Bayesian Elo)
- **Official 5,000-Game Calibration:** Rated **`3,568 (+8 / -8) Elo`** via Remi Coulom's `bayeselo.exe` across 5,000 Fastchess games (`500` games per engine against 10 CCRL Blitz 2+1 engines within `+/- 120 Elo`, `8+0.08`, `Hash=64 MB`, `Threads=1`, `8moves_v3.epd`, `1,488W - 1,649L - 1,863D`, `48.4%`, `0` warnings, `0` time forfeits, `0` illegal moves, `0` crashes).

### Added
- **Engine Core & Variants:** Zero-dependency Rust (`std` + `std::arch` only) UCI chess engine with contiguous `[u64; 12]` bitboards, hardware BMI2 PEXT slider attacks (with magic bitboard fallback), full Standard Chess, Chess960 (FRC), and Double Fischer Random Chess (DFRC) X-FEN / Shredder-FEN support, strict legal en-passant Zobrist hashing, Marcel van Kervinck Cuckoo table upcoming-repetition detection, and 50-move rule checkmate priority.
- **NNUE Evaluator (`phina-net-001`, `networks/phina.nnue`):** Exact `(768x16 -> 1536)x2 -> 16 -> 32 -> 1 + PSQT` loader (`38,180,384` and `38,180,416` bytes), independent per-perspective 16-king-bucket encoding with horizontal mirroring natively supporting FRC and DFRC, versioned `networks/manifest.json` registry, compile-time embedding via `build.rs`, live `EvalFile` hot-reloading, Lazy Accumulator Stack with 1-ply `DirtyMove` fast path, `[2][2][16]` Finny Table king-bucket cache, and bit-exact (`0` cp max diff) AVX-512+VNNI, inlined AVX2+BMI2, ARM64 NEON, and scalar backends.
- **Search Architecture:** PVS + QSearch, 4-entry 64-byte clustered Transposition Table with parallel `clear()`, 6-stage lazy `MovePicker`, milliply LMR (quiets + non-PV noisy, deeper/shallower re-search, hindsight reduction), ProbCut, Double/Negative/Multi-Cut Singular Extensions, NMP with high-depth verification, History Leaf Pruning, IIR, and `EVAL_SCALE = 400` calibrated pruning margins.
- **Histories & Eval Calibration:** Lazy per-node threat maps, threat-indexed butterfly history, pawn-structure quiet history, 1/2/4/6-ply continuation history, 5-way correction history (pawn, white/black non-pawn, minor/major piece keys, continuation correction), smooth material phase scaling, and draw-score randomization.
- **Time Management & Lazy SMP:** Persistent `WorkerPool` across moves, multi-signal soft time controller (node fraction, stability streak, score drop/spike, easy-move exit), hardened low-time cap, helper thread depth/aspiration diversity, and Lazy SMP consensus thread voting.
- **Full CCRL UCI Protocol & Tooling:** `Ponder` / `ponderhit`, `MultiPV`, `go searchmoves`, `go mate`, calibrated `UCI_ShowWDL` and `NormalizeEval`, Shift-Left verification scripts (`scripts/shift-left.ps1`), LLVM PGO build pipeline (`scripts/build-pgo.ps1`), Fastchess SPRT and gauntlet harnesses (`scripts/sprt.ps1`, `scripts/gauntlet.ps1`, `scripts/bayeselo-ccrl.ps1`), multi-ISA CI/release GitHub Actions workflows, ADRs, and CCRL submission documentation.
