# Phina Chess Engine: Live Engineering Status

Single-source-of-truth snapshot for **Phina Chess Engine**, created and maintained by **Christian Ezekiel Carvajal**. Updated on every milestone, verified SPRT merge, and release.

## Current Release Snapshot
- **Version:** `v1.0.0`
- **Active Network:** `phina-net-001` (`networks/phina.nnue`, `38,180,416` bytes, SHA-256 `6b15e7f0d49b38a5c81af753c8eed675cd6778e9e3c8ce028169a2dbcf7668dc`)
- **Dependencies:** `0` external crates (`std` + `std::arch` only)
- **Deterministic Bench (`bench 10 1`, PGO `AVX2+BMI2`):** `1,712,399` nodes
- **4-Thread SMP Bench (`bench 10 4`, PGO `AVX2+BMI2`):** `5,079,866` nodes
- **NNUE Parity Gate (`verify-nnue`):** `0` max diff (`126` FENs, `16,237` perft walk evals, `12,059` 4T SMP audit evals)
- **Automated Test Suite (`cargo test --release`):** `20 / 20` passed (Standard, FRC, asymmetric DFRC perft + NNUE parity, search rules, UCI)
- **Official 5,000-Game CCRL 2+1 Bayesian Elo Calibration (`8+0.08`, 10 engines within `+/- 120` Elo):** **`3,568 (+8 / -8) Elo`** via `bayeselo.exe` (`1,488W - 1,649L - 1,863D`, `48.4%`, `0` Phina warnings/forfeits/illegal moves/crashes; see [ELO_LEDGER.md](ELO_LEDGER.md))

## Completed Foundation Pillars (`v0.1.0` -> `v1.0.0`)
1. `fix/core-correctness`: Fixed repetition off-by-one bug, added Cuckoo upcoming-repetition detection, 50-move mate priority, draw-score randomization, and persistent `WorkerPool` (`+96.2 Elo` vs `v0.1.0`).
2. `perf/tt-movepicker-simd`: 4-entry 64-byte `TTCluster`, BMI2 PEXT slider attacks, 6-stage lazy `MovePicker`, and 1-ply `DirtyMove` NNUE fast path (`+14.5%` 1T NPS, `+81%` 4T NPS).
3. `search/sota-pruning`: Milliply LMR, ProbCut, Double/Negative/Multi-Cut Singular Extensions, NMP verification, History Leaf Pruning, and IIR (`-38%` bench nodes).
4. `search/sota-histories`: Lazy per-node threat maps, threat-indexed butterfly history, pawn history, 1/2/4/6-ply continuation history, 5-way correction history, and smooth material phase scaling (`+46.6 Elo`, `LOS 97.1%`).
5. `search/tm-smp-voting`: Multi-signal soft time controller, low-time flag protection, helper thread diversity, and Lazy SMP `select_best_thread()` consensus voting (`0` timeouts).
6. `feat/ccrl-v1-release`: Full CCRL UCI (`Ponder`/`ponderhit`, `MultiPV`, `go searchmoves`, `go mate`, calibrated `UCI_ShowWDL` and `NormalizeEval`), AVX-512+VNNI / inlined AVX2+BMI2 / ARM64 NEON SIMD, and LLVM PGO pipeline (`+67%` 1T NPS over split VNNI).
7. Release engineering & documentation: Canonical `networks/phina.nnue` + `manifest.json` registry, full **Christian Ezekiel Carvajal** attribution ([CITATION.cff](../CITATION.cff), [SECURITY.md](../.github/SECURITY.md), [CODE_OF_CONDUCT.md](../.github/CODE_OF_CONDUCT.md)), Shift-Left verification gates, ADRs, Elo Ledger, and Roadmap.

## Next Priority Queue
1. CCRL Blitz, 40/15, and FRC submission of `Phina 1.0.0` (see [ccrl-submission.md](ccrl-submission.md)).
2. `v1.1.0`: Isolated one-change-at-a-time SPRT search improvements and SPSA tuning on `src/search/params.rs` calibrated to `EVAL_SCALE = 400`.
3. `v1.2.0` and `v2.0.0`: Optional Syzygy tablebase probing, built-in self-play data generation, and next-generation `phina-net-002` NNUE training.
