## Summary
Describe what changed and why.

## Verification Checklist
- [ ] `cargo fmt --all -- --check` passes
- [ ] `cargo clippy --all-targets -- -D warnings` passes
- [ ] `cargo test --release` passes
- [ ] `phina verify-nnue` reports `0` diffs across scalar, SIMD, perft walk, and 4T SMP audit
- [ ] Deterministic `phina bench` node count recorded below
- [ ] Fastchess SPRT / match results recorded below (for search/eval changes)

## Bench & Testing Output
```text
# Paste `phina bench` and Fastchess summary here
```
