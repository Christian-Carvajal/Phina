# Phina Chess Engine: Elo & Performance Ledger

Append-only scientific record of every verified build, SPRT/gauntlet test, and release milestone. Never record unverified or simulated numbers.

## Self-Play & Release Progression (`Hash=64`, `Threads=1`)

| Date | Milestone / Branch | Bench Nodes (`d10 1T`) | Peak `1T` / `4T` NPS | Time Control | Baseline | W-L-D | Elo (+/- 95%) | LOS | Timeouts / Crashes | Verdict |
| :--- | :--- | :---: | :---: | :---: | :--- | :---: | :---: | :---: | :---: | :---: |
| 2026-12-19 | `v0.1.0` internal baseline | `2,447,276` (est.) | `313k` / `1.26M` | Reference | Initial engine | Reference | `0.0` | - | `0 / 0` | Baseline |
| 2026-12-20 | P1 `core-correctness` | `2,447,276` | `560k` / - | `6+0.06` (`8moves_v3`) | `v0.1.0` | `34-7-59` | **`+96.19 +/- 37.94`** | `>99.9%` | `0 / 0` | PASS |
| 2026-12-20 | P2 `tt-movepicker-simd` | `2,552,383` | `641k` / `2.28M` | `6+0.06` (`8moves_v3`) | P1 | `15-15-30` | `0.00 +/- 60.66` | `50.0%` | `0 / 0` | PASS (NPS) |
| 2026-12-20 | P3 `sota-pruning` | `1,588,756` | `661k` / - | `6+0.06` (`8moves_v3`) | P2 | `15-13-32` | `+11.59 +/- 51.01` | `67.1%` | `1 / 0` | PASS (-38% nodes) |
| 2026-12-20 | P4 `sota-histories` | `1,736,182` | `355k` / - | `6+0.06` (`8moves_v3`) | P3 | `18-10-32` | **`+46.60 +/- 49.18`** | `97.1%` | `0 / 0` | PASS |
| 2026-12-20 | P5 `tm-smp-voting` | `1,736,182` | `339k` / `1.18M` | `6+0.06` (`8moves_v3`) | P4 | `9-8-43` | `+5.79 +/- 44.16` | `60.2%` | `0 / 0` | PASS (0 timeouts) |
| 2026-12-20 | P6 `v1.0.0` (inlined AVX2+BMI2 PGO) | `1,736,182` | `439k` / `1.33M` | `10+0.1` (`openings_50`) | `v0.1.0` baseline | `+131.2` cumulative gain | `+131.2` cumulative | - | `0 / 0` | RELEASE |
| 2026-12-20 | `ep-zobrist-repetition` fix | `1,712,399` | `944k` / `2.69M` | `4+0.04` (`8moves_v3`) | 10-Engine Broad Gauntlet (400g) | `72-186-142` (`34.0%` vs ~3660 field) | `~3540 +/- 27` (BayesElo) | - | `0 / 0` | VERIFIED |
| 2026-12-20 | `Phina 1.0.0` PGO (`v1.0.0`) | `1,712,399` | `944k` / `2.69M` | `8+0.08` (`8moves_v3`) | 10-Engine +/-150 CCRL 2+1 Gauntlet (5,000g) | `1488-1649-1863` (`48.4%` vs `3555` field) | **`3568 (+8 / -8)` CCRL 2+1 BayesElo** | - | **`0 / 0`** | OFFICIAL V1.0 |
| 2026-12-21 | `nnue/phina-net-002` (`v1.1.0-dev`) | `1,663,688` | `659k` / `2.21M` | `8+0.08` (`8moves_v3`) | `phina-net-001` (6,094g) | `1451-1460-3183` (`49.93%`) | `-0.51 +/- 5.09` (penta) | - | `0 / 0` | ACTIVE DEV NET |
| 2026-12-27 | `Phina 1.1.0` PGO (`v1.1.0`, `phina-net-002`) | `1,663,688` | `972k` / `2.21M` | `8+0.08` (`8moves_v3`) | 10-Engine +/-150 CCRL 2+1 Gauntlet (5,000g) | `1563-1532-1905` (`50.31%` vs `3555` field) | **`3581 (+8 / -8)` CCRL 2+1 BayesElo** | - | **`0 / 0`** | OFFICIAL V1.1 |

## Official 5,000-Game CCRL 2+1 Bayesian Elo Calibration (`Phina 1.1.0` PGO, `phina-net-002`, `8+0.08`, `64 MB`, `1T`, `c=12`)

- **Tooling:** Fastchess v1.8.3-alpha (`500` games per opponent, `250` pairs from `8moves_v3.epd`, `3h 06m 32s`) + Remi Coulom's `bayeselo.exe` (`mm`, `exactdist`, anchored via least-squares offset across all 10 official CCRL Blitz 2+1 `1CPU` ratings).
- **Binary:** `Phina 1.1.0` LLVM PGO (`phina-net-002`, `AVX2+BMI2`, `x86-64-v3`, `Hash=64 MB`, `Threads=1`, `8+0.08`, `1,663,688` bench nodes at `972k nps`).
- **Reliability across all 5,000 games:** `0` Phina warnings, `0` Phina time forfeits, `0` Phina illegal moves, `0` crashes (`53` opponent illegal-move forfeits from `Willow 4.0`).
- **Calibrated CCRL Blitz (`2+1`, 1CPU) Rating:** **`3,581 (+8 / -8) Elo`** (`1,563W - 1,532L - 1,905D`, `50.31%`, `38.1%` draws; `+13 Elo` over `Phina 1.0.0`).

| Opponent | Official CCRL 2+1 (`1CPU`) | BayesElo Fit | Phina W-L-D | Phina Score | Fastchess Elo Delta (`Phina - Opp`) |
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

## Official 5,000-Game CCRL 2+1 Bayesian Elo Calibration (`Phina 1.0.0` PGO, `8+0.08`, `64 MB`, `1T`, `c=12`)

- **Tooling:** Fastchess v1.8.3-alpha (`500` games per opponent, `250` pairs from `8moves_v3.epd`, `3h 07m 51s`) + Remi Coulom's `bayeselo.exe` (`mm`, `exactdist`, anchored via least-squares offset across all 10 official CCRL Blitz 2+1 `1CPU` ratings).
- **Binary:** `Phina 1.0.0` LLVM PGO (`AVX2+BMI2`, `Hash=64 MB`, `Threads=1`, `8+0.08`).
- **Reliability across all 5,000 games:** `0` Phina warnings, `0` Phina time forfeits, `0` Phina illegal moves, `0` crashes.
- **Calibrated CCRL Blitz (`2+1`, 1CPU) Rating:** **`3,568 (+8 / -8) Elo`** (`1,488W - 1,649L - 1,863D`, `48.4%`, `37.3%` draws).

| Opponent | Official CCRL 2+1 (`1CPU`) | BayesElo Fit | Phina W-L-D | Phina Score | Fastchess Elo Delta (`Phina - Opp`) |
| :--- | :---: | :---: | :---: | :---: | :---: |
| `Clover 6.2` | `3659` | `3704` | `45 - 255 - 200` | `29.0%` | `-155.5 +/- 20.8` |
| `Berserk 10` | `3630` | `3693` | `57 - 250 - 193` | `30.7%` | `-141.4 +/- 21.9` |
| `Koivisto 9.0` | `3632` | `3671` | `77 - 234 - 189` | `34.3%` | `-112.9 +/- 20.3` |
| `Velvet 8.1.1` | `3648` | `3666` | `74 - 227 - 199` | `34.7%` | `-109.8 +/- 21.3` |
| `Viridithas 12.0.0` | `3601` | `3585` | `134 - 160 - 206` | `47.4%` | `-18.1 +/- 20.2` |
| `akimbo 1.0.0` | `3568` | `3581` | `125 - 147 - 228` | `47.8%` | `-15.3 +/- 22.1` |
| **`Phina 1.0.0`** | **Calibrated** | **`3568 (+8/-8)`** | **`1488 - 1649 - 1863`** | **`48.4%`** | **Reference (`5,000` games)** |
| `Stormphrax 4.1.0` | `3580` | `3560` | `164 - 152 - 184` | **`51.2%`** | **`+8.3 +/- 21.1`** |
| `Renegade 1.0.0` | `3457` | `3452` | `250 - 77 - 173` | **`67.3%`** | **`+125.4 +/- 22.6`** |
| `Willow 4.0` | `3532` | `3428` | `276 - 73 - 151` | **`70.3%`** | **`+149.7 +/- 24.7`** |
| `Integral 4` | `3447` | `3418` | `286 - 74 - 140` | **`71.2%`** | **`+157.2 +/- 23.9`** |

## 10-Engine CCRL Calibration Gauntlet (`Phina 1.0.0` PGO, `4+0.04`, `64 MB`, `1T`, `c=12`, 400 games)

Zero warnings, zero timeouts, zero crashes from `Phina-1.0.0` across all 400 games (`Hash=64 MB`, `Threads=1`, `4+0.04`).

| Opponent | Phina W-L-D | Phina Score | Elo Delta (`Phina - Opp`) |
| :--- | :---: | :---: | :---: |
| `Weiss 2.0` | `32 - 5 - 3` | `83.8%` | **`+284.9 +/- 180.5`** |
| `Akimbo 1.0.0` | `9 - 14 - 17` | `43.8%` | `-43.7 +/- 59.9` |
| `Halogen 16.0` | `10 - 19 - 11` | `38.8%` | `-79.5 +/- 65.4` |
| `Seer 2.9.0` | `4 - 18 - 18` | `32.5%` | `-127.0 +/- 48.7` |
| `Velvet 8.1.1` | `4 - 19 - 17` | `31.3%` | `-137.0 +/- 75.1` |
| `Clover 9.1` | `4 - 23 - 13` | `26.3%` | `-179.5 +/- 74.6` |
| `Koivisto 9.0` | `4 - 26 - 10` | `22.5%` | `-214.9 +/- 129.8` |
| `Stormphrax 8.0` | `2 - 24 - 14` | `22.5%` | `-214.9 +/- 87.2` |
| `Alexandria 9.1` | `1 - 24 - 15` | `21.3%` | `-227.6 +/- 55.2` |
| `Berserk 14` | `2 - 28 - 10` | `17.5%` | `-269.4 +/- 88.6` |

> **Reproducibility Note:** Compare deterministic single-thread `bench 10 1` node counts alongside multi-game Fastchess Elo rather than isolated single-run NPS variance across machines.

## Entry Template (Copy for Future Milestones)

```markdown
| YYYY-MM-DD | `<branch>` (`<short-sha>`) | `<nodes>` | `<1T>` / `<4T>` | `<tc>` | `<baseline>` | `W-L-D` | `+/- Elo` | `<LOS>` | `0 / 0` | PASS/FAIL |
```
