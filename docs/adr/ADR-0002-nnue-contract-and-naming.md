# ADR-0002: Frozen NNUE Binary Contract, Canonical `phina.nnue` Naming & Manifest Registry

- **Date:** 2026-12-20
- **Status:** Accepted
- **Author:** Christian Ezekiel Carvajal

## Context
Phina evaluates a `(768x16 -> 1536)x2 -> 16 -> 32 -> 1 + PSQT` NNUE architecture (`38,180,384` unpadded / `38,180,416` padded bytes). Using ad-hoc network filenames complicates upgrades across network generations and makes build automation and release checksums brittle.

## Decision
1. Standardize the canonical local and runtime default network filename to `networks/phina.nnue` (verified against `networks/default.sha256` and embedded at compile time via `build.rs`).
2. Introduce `networks/manifest.json` as the immutable network generation registry mapping each release (`phina-net-001`, `phina-net-002`, ...) to its versioned release asset (`phina-net-v<gen>-<8hex>.nnue`), exact SHA-256, architecture, and `eval_scale`.
3. Keep binary `.nnue` payloads gitignored while preserving `PHINA_EVALFILE` and UCI `EvalFile` hot-reloading.

## Consequences
- **Positive:** Clean user experience (`phina.nnue`), clean Git history, and deterministic network provenance across future network generations.
- **Tradeoff:** Release packaging must copy `networks/phina.nnue` to its immutable release asset name (`phina-net-v1-6b15e7f0.nnue`) and verify the checksum before upload.
