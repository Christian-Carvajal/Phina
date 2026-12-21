# ADR-0003: Inlined AVX2 L1 Kernel Over Split AVX-VNNI on Consumer Intel Hybrid Cores

- **Date:** 2026-12-20
- **Status:** Accepted
- **Author:** Christian Ezekiel Carvajal

## Context
During `v1.0.0` SIMD development, Phina tested replacing the 256-bit AVX2 sparse L1 dot product (`vpmaddubsw` + `vpmaddwd` + `vpaddd`) with a separate `#[target_feature(enable = "avx2,avxvnni")]` helper calling `_mm256_dpbusd_epi32` on a consumer Intel hybrid-core processor (Meteor Lake).

## Empirical Evidence
Running deterministic `phina bench 10 1` (`1,736,182` nodes) on the exact same machine and PGO pipeline:
- **Split AVX-VNNI helper (`_mm256_dpbusd_epi32`):** `6,611 ms` (`262,620 nps` 1T, `936,258 nps` 4T).
- **Inlined 4x-unrolled AVX2 (`vpmaddubsw + vpmaddwd + vpaddd`):** `3,955 ms` (`438,984 nps` 1T, `1,328,428 nps` 4T), yielding **`+67.2%` faster 1T NPS** and **`+41.9%` faster 4T NPS**, translating to **`+42 Elo`** in 100-game `10+0.1` testing.

## Decision
Keep the 4x-unrolled, dual-accumulator `vpmaddubsw + vpmaddwd + vpaddd` L1 loop directly inlined inside `avx2::forward_avx2` for all 256-bit `x86-64-v3` and `native` AVX2 builds. Retain `_mm512_dpbusd_epi32` exclusively in the 512-bit `avx512` module (`x86-64-v4`), where all 16 L1 outputs fit into a single ZMM register per chunk.

## Consequences
- **Positive:** Maximum throughput on consumer Intel/AMD AVX2 hardware while preserving full 512-bit VNNI acceleration on AVX-512 server/Zen 4+ CPUs, with `0` cp difference verified against `scalar.rs`.
- **Rule:** Never introduce a SIMD change without measuring both `verify-nnue` (`0` diff) and `bench 10 1` wall-clock NPS.
