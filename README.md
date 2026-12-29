<div align="center">

  <img src="assets/phina.png" alt="Phina Chess Engine Logo" width="240">

  <h1>Phina Chess Engine</h1>

  <p>
    <strong>Zero-dependency Rust UCI chess engine with bit-exact AVX-512+VNNI / AVX2+BMI2 / NEON <code>(768x16 -> 1536)x2 -> 16 -> 32 -> 1 + PSQT</code> NNUE evaluation, full Chess960 / DFRC support, and Lazy SMP search.</strong><br>
    Created and maintained by <strong>Christian Ezekiel Carvajal</strong>.
  </p>

  <p>
    <a href="https://github.com/Christian-Carvajal/Phina/releases/latest"><img src="https://img.shields.io/github/v/release/Christian-Carvajal/Phina?style=flat-square&color=2563eb" alt="Latest Release"></a>
    <a href="#strength--calibration"><img src="https://img.shields.io/badge/CCRL_Blitz_2%2B1_Calibrated-3%2C581_%C2%B1_8_Elo-15803d?style=flat-square" alt="Calibrated Strength: 3,581 +/- 8 Elo"></a>
    <a href="https://github.com/Christian-Carvajal/Phina/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/Christian-Carvajal/Phina/ci.yml?style=flat-square&label=CI" alt="CI Status"></a>
    <img src="https://img.shields.io/badge/rust-zero--dependencies-ea580c?style=flat-square" alt="Zero-Dependency Rust">
    <img src="https://img.shields.io/badge/variants-Standard%20%7C%20Chess960%20%7C%20DFRC-16a34a?style=flat-square" alt="Standard, Chess960, DFRC">
    <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--only-475569?style=flat-square" alt="License: GPL-3.0-only"></a>
  </p>

  <p>
    <a href="https://christian-carvajal.github.io/Phina/">Website</a> ·
    <a href="https://github.com/Christian-Carvajal/Phina/releases/latest">Download</a> ·
    <a href="#strength--calibration">Strength</a> ·
    <a href="#quick-start">Quick Start</a> ·
    <a href="#architecture-highlights">Architecture</a> ·
    <a href="#building-from-source">Build</a> ·
    <a href="CHANGELOG.md">Changelog</a>
  </p>

</div>

---

## Overview

Phina is a clean-room, open-source Rust chess engine engineered from first principles for **Standard Chess**, **Chess960 (Fischer Random Chess / FRC)**, and **Double Fischer Random Chess (DFRC)**. It pairs a zero-dependency standard-library Rust core (`std` + `std::arch` only) with a high-throughput quantized NNUE evaluator (`phina-net-002`, `networks/phina.nnue`), governed by a Shift-Left verification discipline where every search and SIMD change must pass bit-exact parity (`0` cp max diff), single-thread node determinism, and Fastchess SPRT testing.

## Strength & Calibration

**`Phina 1.1.0`** (`phina-net-002`, LLVM PGO) is calibrated at **`3,581 (+8 / -8) Elo`** on the official CCRL Blitz (`2+1`, 1CPU) rating scale, scoring **`50.31%`** (`1,563W - 1,532L - 1,905D`) across **5,000 games** (`500` games per opponent, `8+0.08`, `Hash=64 MB`, `Threads=1`, `8moves_v3.epd`) against 10 official CCRL Blitz engines within `+/- 120 Elo`, rated with Remi Coulom's **Bayesian Elo (`bayeselo.exe`)** anchored via least-squares offset across all 10 published ratings.

| Version | Network | Calibrated CCRL Blitz (`2+1`, 1CPU) | Games (`8+0.08`, `1T`) | Score (`W-L-D`) | Stability (`Errors / Forfeits / Crashes`) |
| :---: | :---: | :---: | :---: | :---: | :---: |
| **`1.1.0`** | **`phina-net-002`** | **`3,581 (+8 / -8) Elo`** (`+13` vs `1.0.0`) | `5,000` (`500` x 10 engines) | **`50.31%`** (`1,563 - 1,532 - 1,905`) | **`0 / 0 / 0`** |
| `1.0.0` | `phina-net-001` | `3,568 (+8 / -8) Elo` | `5,000` (`500` x 10 engines) | `48.4%` (`1,488 - 1,649 - 1,863`) | `0 / 0 / 0` |

<details>
<summary><strong>Full 10-Engine 5,000-Game CCRL 2+1 Bayesian Elo Breakdown (Phina 1.1.0)</strong></summary>

| Opponent | Official CCRL 2+1 (`1CPU`) | BayesElo Fit | Phina W-L-D | Phina Score | Fastchess Elo (`Phina - Opp`) |
| :--- | :---: | :---: | :---: | :---: | :---: |
| `Clover 6.2` | `3659` | `3710` | `49 - 251 - 200` | `29.8%` | `-148.9 +/- 21.4` |
| `Berserk 10` | `3630` | `3696` | `68 - 243 - 189` | `32.5%` | `-127.0 +/- 21.8` |
| `Koivisto 9.0` | `3632` | `3686` | `69 - 233 - 198` | `33.6%` | `-118.3 +/- 19.2` |
| `Velvet 8.1.1` | `3648` | `3667` | `74 - 211 - 215` | `36.3%` | `-97.7 +/- 20.9` |
| `Viridithas 12.0.0` | `3601` | `3607` | `128 - 169 - 203` | `45.9%` | `-28.6 +/- 20.7` |
| **`Phina 1.1.0`** | **Calibrated** | **`3581 (+8/-8)`** | **`1563 - 1532 - 1905`** | **`50.31%`** | **Reference (`5,000` games)** |
| `Stormphrax 4.1.0` | `3580` | `3562` | `163 - 133 - 204` | **`53.0%`** | **`+20.9 +/- 21.0`** |
| `akimbo 1.0.0` | `3568` | `3559` | `152 - 116 - 232` | **`53.6%`** | **`+25.1 +/- 18.8`** |
| `Renegade 1.0.0` | `3457` | `3438` | `272 - 61 - 167` | **`71.1%`** | **`+156.4 +/- 23.5`** |
| `Willow 4.0` | `3532` | `3425` | `287 - 63 - 150` | **`72.4%`** | **`+167.5 +/- 23.5`** |
| `Integral 4` | `3447` | `3405` | `301 - 52 - 147` | **`74.9%`** | **`+189.9 +/- 25.2`** |

</details>

See [docs/ELO_LEDGER.md](docs/ELO_LEDGER.md), [scripts/gauntlet.ps1](scripts/gauntlet.ps1), and [scripts/bayeselo-ccrl.ps1](scripts/bayeselo-ccrl.ps1) for full progression logs and reproducible calibration tooling.

## Quick Start

1. Download the binary matching your CPU from the [Releases page](https://github.com/Christian-Carvajal/Phina/releases/latest).
2. Every published executable embeds `phina.nnue` (`phina-net-002`) at compile time and runs standalone without external files.
3. Add the executable as a UCI engine in your chess GUI (CuteChess, BanksiaGUI, En Croissant, Arena, Nibbler, or Fastchess).

To verify directly from a terminal:

```text
uci
isready
position startpos
go movetime 1000
quit
```

### Choose the Right Binary (Direct Downloads)

Every executable embeds `phina.nnue` (`phina-net-002`) and runs standalone. Verify checksums against [`SHA256SUMS.txt`](https://github.com/Christian-Carvajal/Phina/releases/latest/download/SHA256SUMS.txt).

| Platform | Direct Download | Best Fit |
| :--- | :--- | :--- |
| Windows (PGO) | [`phina-1.1.0-windows-x86-64-avx2-bmi2-pgo.exe`](https://github.com/Christian-Carvajal/Phina/releases/download/v1.1.0/phina-1.1.0-windows-x86-64-avx2-bmi2-pgo.exe) | **Recommended for Windows** (modern Intel / AMD Zen 3+, LLVM PGO build) |
| Windows (x86-64) | [`avx512-vnni`](https://github.com/Christian-Carvajal/Phina/releases/latest/download/phina-windows-x86-64-avx512-vnni.exe) · [`avx2-bmi2`](https://github.com/Christian-Carvajal/Phina/releases/latest/download/phina-windows-x86-64-avx2-bmi2.exe) · [`avx2`](https://github.com/Christian-Carvajal/Phina/releases/latest/download/phina-windows-x86-64-avx2.exe) · [`popcnt`](https://github.com/Christian-Carvajal/Phina/releases/latest/download/phina-windows-x86-64-popcnt.exe) | AVX-512 VNNI (Intel 11th+/Zen 4+), BMI2, Zen 1/2 (`avx2`), or legacy `popcnt` |
| Linux (x86-64) | [`avx512-vnni`](https://github.com/Christian-Carvajal/Phina/releases/latest/download/phina-linux-x86-64-avx512-vnni) · [`avx2-bmi2`](https://github.com/Christian-Carvajal/Phina/releases/latest/download/phina-linux-x86-64-avx2-bmi2) · [`avx2`](https://github.com/Christian-Carvajal/Phina/releases/latest/download/phina-linux-x86-64-avx2) · [`popcnt`](https://github.com/Christian-Carvajal/Phina/releases/latest/download/phina-linux-x86-64-popcnt) | Native multi-ISA Linux x86-64 builds |
| Linux (ARM64) | [`phina-linux-aarch64-neon`](https://github.com/Christian-Carvajal/Phina/releases/latest/download/phina-linux-aarch64-neon) | ARMv8 / ARM64 Linux servers, Raspberry Pi 4/5, Graviton, Ampere (NEON) |
| macOS (Apple Silicon) | [`phina-macos-aarch64-neon`](https://github.com/Christian-Carvajal/Phina/releases/latest/download/phina-macos-aarch64-neon) | Apple M1 / M2 / M3 / M4 processors (ARM64 NEON) |
| macOS (Intel) | [`phina-macos-x86-64-avx2`](https://github.com/Christian-Carvajal/Phina/releases/latest/download/phina-macos-x86-64-avx2) · [`phina-macos-x86-64-popcnt`](https://github.com/Christian-Carvajal/Phina/releases/latest/download/phina-macos-x86-64-popcnt) | Intel-based Macs (`x86_64-apple-darwin`) |
| Standalone Network | [`phina-net-v2-bcd882c3.nnue`](https://github.com/Christian-Carvajal/Phina/releases/download/v1.1.0/phina-net-v2-bcd882c3.nnue) | Optional external `EvalFile` / source-build network (`38.18 MB`) |

## Architecture Highlights

- **NNUE Evaluation (`phina-net-002`, `(768x16 -> 1536)x2 -> 16 -> 32 -> 1 + PSQT`):**
  - **Native Standard, Chess960 (FRC), and Double Fischer Random Chess (DFRC) Architecture:** Independent White and Black 16-king-bucket perspectives with horizontal mirroring (`12,288` features per perspective) and a per-thread `[2][2][16]` Finny Table evaluate arbitrary asymmetric DFRC back ranks and king-bucket castling transitions natively.
  - CReLU + bit-exact PairwiseMul feature transformer (`1536x2 -> 1536` `uint8` in `[0..127]`).
  - Sparse `int8` L1 with branchless NNZ extraction and pre-activation residual skip, dual `CReLU || SCReLU` L2, SCReLU L3, and 8-bucket incremental PSQT.
  - Lazy per-thread accumulator stack with 1-ply direct `DirtyMove` fast paths.
  - Multi-ISA SIMD backends: AVX-512+VNNI (`x86-64-v4`), inlined AVX2+BMI2 (`x86-64-v3`), ARM64 NEON (`aarch64`), and portable scalar reference, all verified to `0` cp max difference.
  - Versioned network registry ([networks/manifest.json](networks/manifest.json)) supporting clean upgrades across network generations (`phina-net-002+`).
- **Search & Evaluation Calibration:**
  - Iterative deepening with aspiration windows, Principal Variation Search (PVS), and Quiescence Search.
  - 4-entry 64-byte cache-line clustered Transposition Table with parallel `clear()` and age/depth replacement.
  - Hardware BMI2 PEXT slider attacks (with magic bitboard fallback) and 6-stage lazy `MovePicker`.
  - Milliply LMR (quiets + non-PV noisy moves, TT-capture bonus, deeper/shallower re-search, hindsight reduction), ProbCut, Double/Negative/Multi-Cut Singular Extensions, high-depth NMP verification, History Leaf Pruning, IIR, and `EVAL_SCALE = 400` calibrated RFP/Futility/Razoring.
  - Lazy per-node threat maps, threat-indexed butterfly history, pawn-structure quiet history, 1/2/4/6-ply continuation history, 5-way correction history (pawn, white/black non-pawn, minor/major piece keys, continuation correction), and smooth material phase scaling.
  - Marcel van Kervinck Cuckoo table upcoming-repetition detection, strict legal en-passant Zobrist hashing, 50-move checkmate priority, multi-signal soft time controller, and Lazy SMP multi-threading (`Threads` up to 256) with consensus thread voting.
- **Full UCI & Variant Protocol:**
  - Supports Standard Chess, Chess960 (FRC), and Double Fischer Random Chess (DFRC) via `UCI_Chess960` with full X-FEN and Shredder-FEN castling parsing.
  - Full CCRL UCI suite: `Ponder` / `ponderhit`, `MultiPV`, `go searchmoves`, `go mate`, `UCI_ShowWDL`, `NormalizeEval`, `EvalFile` hot-reloading, `Hash`, `Threads`, `Move Overhead`, and `Clear Hash`.
  - Built-in CLI verification commands: `phina bench`, `phina perft <depth>`, and `phina verify-nnue`.

## Verification & Proofs (`v1.1.0`)

| Gate | Verified Result | What It Proves |
| :--- | :--- | :--- |
| `phina verify-nnue` | `0` max diff (`126` FENs, `16,237` perft evals, `13,574` 4T SMP evals) | Bit-exact scalar vs SIMD, color symmetry, incremental + SMP parity |
| `phina bench 10 1` | `1,663,688` nodes (deterministic, `972k` nps PGO) | 100% repeatable single-thread search signature across runs |
| `cargo test --release` | `20 / 20` passed | Perft (standard, FRC, asymmetric DFRC), NNUE DFRC/parity, repetition/EP rules, UCI |
| `cargo clippy` (`v3` & `v4`) | `0` warnings | Strict `-D warnings` clean across both AVX2+BMI2 and AVX-512+VNNI |
| `5,000`-game CCRL Gauntlet | `3,581 (+8 / -8)` BayesElo (`50.31%`), `0` errors | Zero warnings, zero time forfeits, zero illegal moves, zero crashes |

## Building from Source

Requires Rust 1.78+ (`cargo`). Phina has zero external crate dependencies (`std` + `std::arch` only).

1. Download [`phina-net-v2-bcd882c3.nnue`](https://github.com/Christian-Carvajal/Phina/releases/download/v1.1.0/phina-net-v2-bcd882c3.nnue) to `networks/phina.nnue` (verify against [networks/default.sha256](networks/default.sha256) and [networks/manifest.json](networks/manifest.json)), or set `PHINA_EVALFILE`.
2. Build with native CPU optimizations:

```bash
# Linux / macOS
RUSTFLAGS="-C target-cpu=native" cargo build --release

# Windows PowerShell
$env:RUSTFLAGS="-C target-cpu=native"; cargo build --release
```

For portable CCRL x86-64 AVX2+BMI2 binaries:

```bash
RUSTFLAGS="-C target-cpu=x86-64-v3" cargo build --release
```

For LLVM Profile-Guided Optimization (PGO) on Windows (requires `rustup component add llvm-tools-preview`):

```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\build-pgo.ps1 -TargetCpu x86-64-v3
```

When `networks/phina.nnue` is present during compilation, `build.rs` embeds it directly into the binary. You can also hot-swap any compatible network at runtime via:

```text
setoption name EvalFile value /path/to/phina.nnue
```

## UCI Options

| Option | Type | Default | Range / Notes |
| :--- | :--- | :--- | :--- |
| `Hash` | spin | `64` | `1` to `65536` MB |
| `Threads` | spin | `1` | `1` to `256` (Lazy SMP with consensus thread voting) |
| `Move Overhead` | spin | `25` | `0` to `5000` ms safety buffer |
| `Ponder` | check | `false` | Enables pondering and `bestmove ... ponder ...` output |
| `MultiPV` | spin | `1` | `1` to `256` principal variations |
| `UCI_Chess960` | check | `false` | Enables Chess960 / FRC / DFRC castling rules and UCI notation |
| `UCI_ShowWDL` | check | `false` | Emits calibrated `wdl <win> <draw> <loss>` permille probabilities |
| `NormalizeEval` | check | `false` | Scales raw `EVAL_SCALE = 400` cp so `+100 cp` matches 50% win probability |
| `EvalFile` | string | `<embedded>` | Path to a compatible `38,180,384` / `38,180,416` byte `.nnue` file |
| `Clear Hash` | button | | Clears the transposition table |

## Shift-Left Verification & Engineering Docs

Run the tiered Shift-Left verification gate locally before committing or merging:

```powershell
# Fast pre-commit gate (fmt, clippy, SHA-256, zero-dep check)
powershell -ExecutionPolicy Bypass -File .\scripts\shift-left.ps1 -Stage quick

# Full pre-merge gate (+ AVX-512 check, 20 tests, verify-nnue, 2x bench determinism)
powershell -ExecutionPolicy Bypass -File .\scripts\shift-left.ps1 -Stage full
```

Key engineering documents:
- [docs/STATUS.md](docs/STATUS.md): Live release status, bench signature, and active priorities.
- [docs/ELO_LEDGER.md](docs/ELO_LEDGER.md): Scientific Elo and performance progression log.
- [docs/ROADMAP.md](docs/ROADMAP.md): Multi-release engineering and CCRL leaderboard roadmap.
- [docs/adr/README.md](docs/adr/README.md): Architecture Decision Records (`ADR-0001` through `ADR-0005`).
- [docs/nnue-contract.md](docs/nnue-contract.md): Frozen binary format and quantization math contract.
- [docs/branching-and-releases.md](docs/branching-and-releases.md) & [docs/ccrl-submission.md](docs/ccrl-submission.md): Branch governance and CCRL submission checklist.

## Branding & Assets

Official Phina logos live in `assets/`:

- [assets/phina.png](assets/phina.png) (`1024x1024` transparent PNG logo for README, chess GUIs, tournament runners, and CCRL listings)
- [assets/phina.svg](assets/phina.svg) (scalable vector version)

## Network Provenance

Phina's Rust engine (`src/`) is written from scratch under `GPL-3.0-only`. The active default NNUE network (`phina-net-002`, `networks/phina.nnue`) is Phina's original `(768x16 -> 1536)x2 -> 16 -> 32 -> 1 + PSQT` network trained by **Christian Ezekiel Carvajal** (checksum tracked in [networks/default.sha256](networks/default.sha256) and [networks/manifest.json](networks/manifest.json)).

## Author & License

Created and maintained by **Christian Ezekiel Carvajal** ([CITATION.cff](CITATION.cff)).  
Phina is licensed under the GNU General Public License v3.0 (`GPL-3.0-only`). See [LICENSE](LICENSE).
