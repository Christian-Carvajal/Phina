# Branching, SemVer, and CCRL Release Protocol

## Branch Topology

- `main`: Protected production release branch. Every merge commit on `main` is tagged (`vX.Y.Z`) and passes every Shift-Left release gate.
- `dev`: Active integration branch. All search, evaluation, NNUE, and protocol work integrates here through verified topic branches.
- `release/vX.Y.Z`: Short-lived release staging branch cut from `dev` for version freezes, PGO multi-ISA packaging, and final CCRL QA before merging into `main`.
- Topic branches cut from `dev`:
  - `feat/<slug>`: Protocol, UCI, board, Shift-Left, or tooling capabilities.
  - `search/<slug>`: Search heuristics, pruning, move ordering, and SMP upgrades.
  - `nnue/<slug>`: SIMD kernels, accumulator caching, or network generations.
  - `tune/<slug>`: SPSA search parameter tuning and time-management calibration.
  - `perf/<slug>`: Throughput, cache layout, and NPS optimizations (`0` Elo regression allowed).
  - `fix/<slug>`: Correctness and safety fixes.
  - `chore/<slug>` / `docs/<slug>`: Attribution, manifests, ADRs, and documentation.

## Chess-Engine Semantic Versioning (`vMAJOR.MINOR.PATCH`)

- **`PATCH` (`v1.0.x`):** Bug fixes, UCI edge cases, build/CI fixes, or non-functional cleanups (`0` Elo regression allowed).
- **`MINOR` (`v1.x.0`):** SPRT-proven search, SMP, time-management, tuning, or tablebase strength improvements on the same NNUE architecture.
- **`MAJOR` (`vX.0.0`):** New NNUE architecture, new network generation, or major platform milestone.

## Shift-Left Release Checklist (`release/vX.Y.Z` -> `main`)

1. Cut `release/vX.Y.Z` from verified `dev`.
2. Update `Cargo.toml`, `src/uci.rs`, `CITATION.cff`, `CHANGELOG.md`, `docs/STATUS.md`, and `docs/ELO_LEDGER.md`.
3. Run the full Shift-Left release gate:
   ```powershell
   powershell -ExecutionPolicy Bypass -File .\scripts\shift-left.ps1 -Stage release
   ```
4. Verify `networks/phina.nnue` matches `networks/default.sha256` and `networks/manifest.json`.
5. Confirm multi-ISA release artifacts (`avx512-vnni`, `avx2-bmi2`, `popcnt`, `aarch64-neon`), `SHA256SUMS.txt`, and the versioned network asset (`phina-net-v<gen>-<8hex>.nnue`) are packaged cleanly.
6. Merge `release/vX.Y.Z` into `main` with `--no-ff`, create annotated tag `vX.Y.Z`, and merge/fast-forward `dev`.
