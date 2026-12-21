# Contributing to Phina

Phina follows a clean, testable workflow modeled after competitive CCRL and OpenBench chess engines.

## Branching Model

- `main`: Always-green, tagged release snapshots ready for CCRL testing (`v1.0.0`, `v1.1.0`, etc.). Never commit directly to `main`.
- `dev`: Primary integration branch. All feature, search, and NNUE patches merge here first after passing local gates.
- Topic branches (cut from `dev`):
  - `feat/<name>`: New features, UCI options, or board/protocol improvements.
  - `search/<name>`: Search heuristics, pruning, extensions, move ordering, or parameter tuning.
  - `nnue/<name>`: SIMD kernel optimizations, accumulator improvements, or network updates.
  - `fix/<name>`: Bug fixes and edge-case corrections.
  - `docs/<name>`: Documentation and workflow updates.

## Commit Conventions

Use Conventional Commits and include the deterministic `bench` node count whenever a commit changes search or evaluation behavior:

```text
search(lmr): adjust improving reduction scale

Bench: 1234567
```

Non-functional commits (docs, formatting, refactoring with identical search tree) should verify that the `bench` node count stays unchanged and note `No functional change` in the commit body.

## Required Local Gates

Run all four checks before opening a pull request or merging into `dev`:

1. `cargo fmt --check`
2. `cargo clippy --all-targets -- -D warnings`
3. `cargo test --release`
4. `./target/release/phina verify-nnue` and `./target/release/phina bench`
