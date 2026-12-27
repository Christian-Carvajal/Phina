# Phina NNUE Networks

Phina uses raw little-endian `(768x16 -> 1536)x2 -> 16 -> 32 -> 1 + PSQT` NNUE files (`38,180,384` bytes unpadded, `38,180,416` bytes padded to 64-byte alignment).

## Active Default Network (`phina-net-002`)

- **Canonical Filename:** `phina.nnue`
- **Immutable Release Asset:** `phina-net-v2-bcd882c3.nnue`
- **Target Version:** `v1.1.0-dev` (unreleased)
- **Size:** `38,180,416` bytes
- **SHA-256:** `bcd882c354f414cff0c3b79af10c1c37d44aff01f9b41d40bed7ea3356aaa1fe` (verified by `default.sha256` and tracked in `manifest.json`)
- **Author:** Christian Ezekiel Carvajal

## Previous Network (`phina-net-001`, Superseded)

- **Immutable Release Asset:** `phina-net-v1-6b15e7f0.nnue`
- **Size:** `38,180,416` bytes
- **SHA-256:** `6b15e7f0d49b38a5c81af753c8eed675cd6778e9e3c8ce028169a2dbcf7668dc`

## Versioning Convention

- `networks/phina.nnue` is always the active default network embedded by `build.rs` and discovered by `Network::load_default()`.
- Every published generation is logged immutably in `networks/manifest.json` with a versioned release asset name (`phina-net-v<gen>-<8hex>.nnue`), exact SHA-256 checksum, architecture string, and release tag.

## Usage

Network binaries are excluded from Git history (`.gitignore`) to keep repository clones lightweight. Download the active release asset and save it as `networks/phina.nnue` before running `cargo build --release` to embed it directly into the binary, or load any compatible network at runtime via UCI:

```text
setoption name EvalFile value networks/phina.nnue
```
