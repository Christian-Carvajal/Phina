# Phina Chess Engine: Live Engineering Status

Single-source-of-truth snapshot for **Phina Chess Engine**, created and maintained by **Christian Ezekiel Carvajal**. Updated on every milestone, verified SPRT merge, and release.

## Current Snapshot (`v1.1.0-dev` / `dev`)
- **Latest Public Release:** `v1.0.0` (`phina-net-001`, calibrated at `3,568 (+8 / -8) Elo` CCRL 2+1 BayesElo over `5,000` games)
- **Active Development Network:** `phina-net-002` (`networks/phina.nnue`, release asset `phina-net-v2-bcd882c3.nnue`, `38,180,416` bytes, SHA-256 `bcd882c354f414cff0c3b79af10c1c37d44aff01f9b41d40bed7ea3356aaa1fe`)
- **Dependencies:** `0` external crates (`std` + `std::arch` only)
- **Deterministic Bench (`bench 10 1`, PGO `AVX2+BMI2`, `phina-net-002`):** `1,663,688` nodes (`972k` nps)
- **4-Thread SMP Bench (`bench 10 4`, native `AVX2+BMI2`, `phina-net-002`):** `4,620,684` nodes (`2.21M` nps)
- **NNUE Parity Gate (`verify-nnue`, `phina-net-002`):** `0` max diff (`126` FENs, `16,237` perft walk evals, `13,574` 4T SMP audit evals on PGO)
- **Automated Test Suite (`cargo test --release`):** `20 / 20` passed (Standard, FRC, asymmetric DFRC perft + NNUE parity, search rules, UCI)
- **5,000-Game CCRL 2+1 Bayesian Elo Calibration (`Phina-net-002` PGO, `8+0.08`, 10 engines within `+/- 120` Elo):** **`3,581 (+8 / -8) Elo`** via `bayeselo.exe` (`1,563W - 1,532L - 1,905D`, `50.31%`, `0` Phina warnings/forfeits/illegal moves/crashes; `+13 Elo` over `v1.0.0`; see [ELO_LEDGER.md](ELO_LEDGER.md))
- **Head-to-Head Parity Check (`phina-net-002` vs `phina-net-001`, `8+0.08`, `6,094` games):** `1,451W - 1,460L - 3,183D` (`49.93%`, `-0.51 +/- 5.09` pentinomial Elo, `0` timeouts/crashes; see [ELO_LEDGER.md](ELO_LEDGER.md))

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
