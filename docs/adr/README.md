# Architecture Decision Records (ADRs)

Concise records of major architectural and performance decisions in **Phina Chess Engine**. Every consequential design choice or hardware benchmark discovery receives a numbered ADR so future contributors and reviewers understand the exact engineering rationale.

| ID | Decision | Status |
| :--- | :--- | :---: |
| [ADR-0001](ADR-0001-zero-dependency-rust-core.md) | Zero-Dependency Rust Core (`std` + `std::arch` Only) | Accepted |
| [ADR-0002](ADR-0002-nnue-contract-and-naming.md) | Frozen NNUE Binary Contract, Canonical `phina.nnue` Naming & Manifest Registry | Accepted |
| [ADR-0003](ADR-0003-inlined-avx2-vs-avxvnni-meteor-lake.md) | Inlined AVX2 L1 Kernel Over Split AVX-VNNI on Consumer Intel Hybrid Cores | Accepted |
| [ADR-0004](ADR-0004-eval-scale-400-wdl-calibration.md) | `EVAL_SCALE = 400` Search Margin Calibration & Phase-Aware WDL Model | Accepted |
| [ADR-0005](ADR-0005-shift-left-sprt-governance.md) | Shift-Left Verification Gates, Branch Governance & Clean-Room Originality | Accepted |
