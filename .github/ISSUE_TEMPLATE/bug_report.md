---
name: Bug Report
about: Report a search, UCI protocol, NNUE, or build issue in Phina
title: "bug: "
labels: bug
---

## Environment
- **Phina version / commit:** (output of `uci` or `git rev-parse --short HEAD`)
- **OS & CPU architecture:** (e.g., Windows 11 x86-64 AVX2, Ubuntu 24.04 x86-64 AVX-512, macOS ARM64)
- **NNUE file:** (e.g., `<embedded>` or custom `EvalFile` SHA-256)
- **GUI / runner:** (e.g., Fastchess, Cutechess, BanksiaGUI, Arena)

## Steps to Reproduce
Provide the exact FEN, move sequence, UCI options (`Hash`, `Threads`, `UCI_Chess960`, `MultiPV`), and `go` command.

```text
position fen ...
go ...
```

## Expected vs Actual Behavior
Describe what Phina should have done and paste the actual output or error log.
