# Phina Chess Engine: Strategic Roadmap & Competitive KPIs

Created by **Christian Ezekiel Carvajal**. This roadmap aligns Phina's low-level Rust systems engineering with measurable global rating-list and open-source portfolio goals.

## North Star Mission

Build **Phina** into a respected, transparent, original, top-tier open-source Rust chess engine on the global **CCRL Blitz**, **CCRL 40/15**, and **CCRL FRC** leaderboards, serving as a flagship demonstration of systems performance, Shift-Left quality engineering, and reproducible machine-learning evaluation.

## Competitive & Engineering KPIs

| Dimension | Metric | `v1.0.0` Target | `v2.0.0` Target |
| :--- | :--- | :---: | :---: |
| **Correctness** | Scalar vs SIMD / Incremental / Symmetry max diff | `0` cp | `0` cp |
| **Reliability** | Tournament crash, illegal-move, and time-forfeit rate | `0.00%` | `0.00%` |
| **Determinism** | Single-thread `bench` node repeatability | `100%` | `100%` |
| **Dependencies** | Core engine external crates in `Cargo.toml` | `0` | `0` (optional features gated) |
| **Release Hygiene** | Multi-ISA binaries (`AVX-512`, `AVX2`, `POPCNT`, `NEON`) + `SHA256SUMS` | Automated CI | Automated CI + PGO |
| **Discoverability** | Full attribution (`Christian Ezekiel Carvajal`), `CITATION.cff`, CCRL listing | Ready | Listed & Indexed |

## Release Ladder

### `v1.0.0`: Flagship Breakthrough Debut (Released)
- Zero-dependency Rust core (`std` + `std::arch`), bit-exact `(768x16 -> 1536)x2 -> 16 -> 32 -> 1 + PSQT` NNUE (`networks/phina.nnue`), multi-ISA SIMD (`AVX-512+VNNI`, inlined `AVX2+BMI2`, `NEON`), LLVM PGO pipeline.
- Modern search stack: 64-byte 4-entry clustered TT, BMI2 PEXT sliders, 6-stage lazy `MovePicker`, milliply LMR, ProbCut, Double/Negative/Multi-Cut Singular Extensions, NMP verification, threat/pawn/continuation/5-way correction histories, Cuckoo repetition detection, multi-signal time manager, and Lazy SMP thread voting.
- Full CCRL UCI protocol (`Ponder`/`ponderhit`, `MultiPV`, `go searchmoves`, `go mate`, `UCI_Chess960`, `UCI_ShowWDL`, `NormalizeEval`), Shift-Left hooks/CI, ADRs, and Elo Ledger (`3,568 (+8 / -8)` CCRL 2+1 BayesElo).

### `v1.1.0`: Original `phina-net-002` Network Generation (Released)
- Replaced `phina-net-001` with Phina's original `phina-net-002` network (`phina-net-v2-bcd882c3.nnue`), registered immutably in `networks/manifest.json` with `0` cp parity diff across all SIMD backends.
- Verified at **`3,581 (+8 / -8)` CCRL 2+1 Bayesian Elo** over 5,000 games (`+13 Elo` over `v1.0.0`, `50.31%`, `0` errors).

### `v1.2.0`: SPSA Search Mastery & OpenBench Readiness
- Expose tunable search constants in `src/search/params.rs` behind a zero-overhead compile-time Cargo feature (`--features tune`) for automated SPSA tuning (Weather Factory / OpenBench) calibrated directly to `phina-net-002`.
- Add OpenBench compliance checks (`bench` output contract, deterministic `Threads`/`Hash` scaling, non-regression STC/LTC SPRT bounds `[0, 5]`).
- Evaluate optional Syzygy WDL/DTZ endgame tablebase probing behind an opt-in Cargo feature (`--features syzygy`) while keeping the default build zero-dependency.
- **Strength Goal:** `+50` to `+100` Elo over `v1.1.0` (`3,630+` to `3,680+` CCRL Elo).

### `v1.3.0`: Built-in Self-Play Data Generation (`datagen`)
- Implement `phina datagen` subcommand generating high-quality, adjudicated, random-ply opening self-play positions (filtering in-check, tactical captures, and extreme scores) written directly to compact Bullet/Viriformat shards in an out-of-tree data directory.
- Add dataset validation tools (score distribution histograms, duplicate-position checks, game-length verification).

### `v2.0.0`: Next-Generation NNUE Architecture (`phina-net-003+`)
- Train next-generation NNUE weights on expanded Phina self-play data, verify `0` cp parity across all SIMD backends, and validate with multi-thousand-game STC + LTC SPRT gauntlets.
- **Strength Goal:** Break into the upper CCRL Rust engine tier with expanded self-play datasets and refined network architecture.
