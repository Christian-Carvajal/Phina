# Frozen NNUE Contract (`phina-net-001` / `phina-net-002`)

Single source of truth for Phina's `(768x16 -> 1536)x2 -> 16 -> 32 -> 1 + PSQT` network.

## 1. Binary Layout (Raw Little-Endian, No Header)
- Unpadded size: `38,180,384` bytes
- Padded size on disk: `38,180,416` bytes (`32` trailing zero bytes for 64-byte alignment)
- Loader accepts both sizes and rejects any other length.

| # | Tensor | Row-Major Shape | Dtype | Bytes |
|---|---|---|---|---:|
| 1 | `l0w` | `[12288][1536]` | `i16` | `37,748,736` |
| 2 | `l0b` | `[1536]` | `i16` | `3,072` |
| 3 | `psqt` | `[12288][8]` | `i16` | `196,608` |
| 4 | `l1w` | `[8][384][16][4]` | `i8` | `196,608` |
| 5 | `l1b` | `[8][16]` | `f32` | `512` |
| 6 | `l2w` | `[8][32][32]` | `f32` | `32,768` |
| 7 | `l2b` | `[8][32]` | `f32` | `1,024` |
| 8 | `l3w` | `[8][32]` | `f32` | `1,024` |
| 9 | `l3b` | `[8]` | `f32` | `32` |

## 2. Input & Output Buckets
- Squares: `0..63` (`a1 = 0`, `h1 = 7`, `a8 = 56`, `h8 = 63`).
- Colors: `White = 0`, `Black = 1`.
- Piece types: `Pawn = 0, Knight = 1, Bishop = 2, Rook = 3, Queen = 4, King = 5` (kings included).
- Perspective king square: `rel_ksq = if persp == 1 { ksq ^ 56 } else { ksq }`.
- Horizontal mirror: `mirror = if (rel_ksq & 7) > 3 { 7 } else { 0 }`.
- King bucket: `BUCKET_LAYOUT_32[(rel_ksq >> 3) * 4 + FILE_MAP[rel_ksq & 7]]`.
- Feature index: `bucket * 768 + (piece_color ^ persp) * 384 + piece_type * 64 + ((if persp == 1 { sq ^ 56 } else { sq }) ^ mirror)`.
- Output bucket: `((total_piece_count - 2) / 4).clamp(0, 7)`.

## 3. Quantization & Scaling Constants
- `QA = 255`, `QL1 = 64`, `Q_PSQT = 256`, `PAIRWISE_SHIFT = 9`, `EVAL_SCALE = 400`.
- `L1_DEQUANT = 512.0 / (255.0 * 255.0 * 64.0)`.
- `PSQT_DEQUANT = 0.5 / 256.0`.
- Rounding: `((l3_out + skip_val + psqt_val) * 400.0).round() as i32` (half away from zero, matching `std::lround`).
- Scale note: `EVAL_SCALE = 400` yields ~2.5x classical centipawn values.
