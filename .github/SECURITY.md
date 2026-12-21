# Security Policy

## Supported Versions

| Version | Supported |
| :--- | :---: |
| `1.0.x` | Yes |

## Reporting a Vulnerability or Integrity Issue

Phina is a local, offline UCI chess engine with zero external crate dependencies and zero network I/O. Security-relevant reports include:

- Memory-safety bugs in unsafe SIMD kernels (`src/nnue/simd.rs`) or aligned allocator paths (`src/nnue/network.rs`)
- Malformed FEN, UCI input, or `.nnue` file handling that triggers crashes or out-of-bounds reads
- Release artifact or SHA-256 checksum discrepancies (`SHA256SUMS.txt`, `networks/default.sha256`)

To report an issue privately before public disclosure, open a [GitHub Security Advisory](https://github.com/Christian-Carvajal/Phina/security/advisories) or contact the maintainer, **Christian Ezekiel Carvajal**, directly with a minimal reproducer (FEN, UCI log, or binary hash).
