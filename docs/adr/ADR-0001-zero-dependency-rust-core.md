# ADR-0001: Zero-Dependency Rust Core (`std` + `std::arch` Only)

- **Date:** 2026-12-20
- **Status:** Accepted
- **Author:** Christian Ezekiel Carvajal

## Context
Competitive chess engines require deterministic builds, tiny attack surfaces, instant compilation across Windows/Linux/macOS, and full control over memory alignment, bitboards, SIMD intrinsics, and threading.

## Decision
Keep `Cargo.toml` `[dependencies]` completely empty for the core `v1.0.0` engine. Rely strictly on Rust `std` and `std::arch` intrinsics (`x86_64` AVX-512/AVX2/BMI2 and `aarch64` NEON). Future optional integrations (such as Syzygy FFI or SPSA CLI helpers) must sit behind opt-in Cargo features without polluting the default build.

## Consequences
- **Positive:** Zero supply-chain risk, trivial CCRL/CI reproducibility, fast clean builds, and complete ownership of every line of chess logic.
- **Tradeoff:** Custom implementations of UCI parsing, aligned network allocation, bitboard tables, and WDL math are maintained in-tree, enforced by unit and integration tests.
