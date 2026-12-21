use std::sync::OnceLock;

use crate::types::{sq_bb, sq_file, sq_rank, Color};

pub const FILE_A: u64 = 0x0101_0101_0101_0101;
pub const FILE_H: u64 = 0x8080_8080_8080_8080;
pub const RANK_1: u64 = 0x0000_0000_0000_00FF;
pub const RANK_2: u64 = 0x0000_0000_0000_FF00;
pub const RANK_4: u64 = 0x0000_0000_FF00_0000;
pub const RANK_5: u64 = 0x0000_00FF_0000_0000;
pub const RANK_7: u64 = 0x00FF_0000_0000_0000;
pub const RANK_8: u64 = 0xFF00_0000_0000_0000;

const fn build_knight_attacks() -> [u64; 64] {
    let mut table = [0u64; 64];
    let mut sq = 0usize;
    while sq < 64 {
        let r = (sq >> 3) as i32;
        let f = (sq & 7) as i32;
        let mut bb = 0u64;
        let deltas = [
            (-2, -1),
            (-2, 1),
            (-1, -2),
            (-1, 2),
            (1, -2),
            (1, 2),
            (2, -1),
            (2, 1),
        ];
        let mut i = 0;
        while i < 8 {
            let nr = r + deltas[i].0;
            let nf = f + deltas[i].1;
            if nr >= 0 && nr < 8 && nf >= 0 && nf < 8 {
                bb |= 1u64 << ((nr << 3) | nf);
            }
            i += 1;
        }
        table[sq] = bb;
        sq += 1;
    }
    table
}

const fn build_king_attacks() -> [u64; 64] {
    let mut table = [0u64; 64];
    let mut sq = 0usize;
    while sq < 64 {
        let r = (sq >> 3) as i32;
        let f = (sq & 7) as i32;
        let mut bb = 0u64;
        let mut dr = -1;
        while dr <= 1 {
            let mut df = -1;
            while df <= 1 {
                if dr != 0 || df != 0 {
                    let nr = r + dr;
                    let nf = f + df;
                    if nr >= 0 && nr < 8 && nf >= 0 && nf < 8 {
                        bb |= 1u64 << ((nr << 3) | nf);
                    }
                }
                df += 1;
            }
            dr += 1;
        }
        table[sq] = bb;
        sq += 1;
    }
    table
}

const fn build_pawn_attacks() -> [[u64; 64]; 2] {
    let mut table = [[0u64; 64]; 2];
    let mut sq = 0usize;
    while sq < 64 {
        let b = 1u64 << sq;
        table[0][sq] = ((b & !FILE_A) << 7) | ((b & !FILE_H) << 9);
        table[1][sq] = ((b & !FILE_H) >> 7) | ((b & !FILE_A) >> 9);
        sq += 1;
    }
    table
}

pub static KNIGHT_ATTACKS: [u64; 64] = build_knight_attacks();
pub static KING_ATTACKS: [u64; 64] = build_king_attacks();
pub static PAWN_ATTACKS: [[u64; 64]; 2] = build_pawn_attacks();

#[inline(always)]
pub fn knight_attacks(sq: u8) -> u64 {
    KNIGHT_ATTACKS[sq as usize]
}

#[inline(always)]
pub fn king_attacks(sq: u8) -> u64 {
    KING_ATTACKS[sq as usize]
}

#[inline(always)]
pub fn pawn_attacks(color: Color, sq: u8) -> u64 {
    PAWN_ATTACKS[color.index()][sq as usize]
}

#[derive(Copy, Clone, Default)]
struct MagicEntry {
    mask: u64,
    #[cfg(not(all(target_arch = "x86_64", target_feature = "bmi2")))]
    magic: u64,
    offset: usize,
    #[cfg(not(all(target_arch = "x86_64", target_feature = "bmi2")))]
    shift: u32,
}

struct MagicTables {
    rook_entries: [MagicEntry; 64],
    bishop_entries: [MagicEntry; 64],
    rook_table: Box<[u64]>,
    bishop_table: Box<[u64]>,
    between: Box<[[u64; 64]; 64]>,
    line: Box<[[u64; 64]; 64]>,
}

static MAGICS: OnceLock<MagicTables> = OnceLock::new();

#[inline(always)]
fn tables() -> &'static MagicTables {
    MAGICS.get_or_init(init_magic_tables)
}

pub fn init() {
    let _ = tables();
}

#[inline(always)]
pub fn rook_attacks(sq: u8, occ: u64) -> u64 {
    let t = tables();
    let e = unsafe { t.rook_entries.get_unchecked(sq as usize) };
    #[cfg(all(target_arch = "x86_64", target_feature = "bmi2"))]
    let idx = e.offset + unsafe { std::arch::x86_64::_pext_u64(occ, e.mask) } as usize;
    #[cfg(not(all(target_arch = "x86_64", target_feature = "bmi2")))]
    let idx = e.offset + (((occ & e.mask).wrapping_mul(e.magic)) >> e.shift) as usize;
    unsafe { *t.rook_table.get_unchecked(idx) }
}

#[inline(always)]
pub fn bishop_attacks(sq: u8, occ: u64) -> u64 {
    let t = tables();
    let e = unsafe { t.bishop_entries.get_unchecked(sq as usize) };
    #[cfg(all(target_arch = "x86_64", target_feature = "bmi2"))]
    let idx = e.offset + unsafe { std::arch::x86_64::_pext_u64(occ, e.mask) } as usize;
    #[cfg(not(all(target_arch = "x86_64", target_feature = "bmi2")))]
    let idx = e.offset + (((occ & e.mask).wrapping_mul(e.magic)) >> e.shift) as usize;
    unsafe { *t.bishop_table.get_unchecked(idx) }
}

#[inline(always)]
pub fn queen_attacks(sq: u8, occ: u64) -> u64 {
    rook_attacks(sq, occ) | bishop_attacks(sq, occ)
}

#[inline(always)]
pub fn between_bb(s1: u8, s2: u8) -> u64 {
    tables().between[s1 as usize][s2 as usize]
}

#[inline(always)]
pub fn line_bb(s1: u8, s2: u8) -> u64 {
    tables().line[s1 as usize][s2 as usize]
}

fn rook_mask(sq: u8) -> u64 {
    let r = sq_rank(sq) as i32;
    let f = sq_file(sq) as i32;
    let mut m = 0u64;
    for rr in (r + 1)..7 {
        m |= sq_bb(((rr << 3) | f) as u8);
    }
    for rr in 1..r {
        m |= sq_bb(((rr << 3) | f) as u8);
    }
    for ff in (f + 1)..7 {
        m |= sq_bb(((r << 3) | ff) as u8);
    }
    for ff in 1..f {
        m |= sq_bb(((r << 3) | ff) as u8);
    }
    m
}

fn bishop_mask(sq: u8) -> u64 {
    let r = sq_rank(sq) as i32;
    let f = sq_file(sq) as i32;
    let mut m = 0u64;
    for &(dr, df) in &[(-1, -1), (-1, 1), (1, -1), (1, 1)] {
        let mut rr = r + dr;
        let mut ff = f + df;
        while rr > 0 && rr < 7 && ff > 0 && ff < 7 {
            m |= sq_bb(((rr << 3) | ff) as u8);
            rr += dr;
            ff += df;
        }
    }
    m
}

fn slow_rook_attacks(sq: u8, occ: u64) -> u64 {
    let r = sq_rank(sq) as i32;
    let f = sq_file(sq) as i32;
    let mut att = 0u64;
    for &(dr, df) in &[(-1, 0), (1, 0), (0, -1), (0, 1)] {
        let mut rr = r + dr;
        let mut ff = f + df;
        while (0..8).contains(&rr) && (0..8).contains(&ff) {
            let b = sq_bb(((rr << 3) | ff) as u8);
            att |= b;
            if (occ & b) != 0 {
                break;
            }
            rr += dr;
            ff += df;
        }
    }
    att
}

fn slow_bishop_attacks(sq: u8, occ: u64) -> u64 {
    let r = sq_rank(sq) as i32;
    let f = sq_file(sq) as i32;
    let mut att = 0u64;
    for &(dr, df) in &[(-1, -1), (-1, 1), (1, -1), (1, 1)] {
        let mut rr = r + dr;
        let mut ff = f + df;
        while (0..8).contains(&rr) && (0..8).contains(&ff) {
            let b = sq_bb(((rr << 3) | ff) as u8);
            att |= b;
            if (occ & b) != 0 {
                break;
            }
            rr += dr;
            ff += df;
        }
    }
    att
}

#[cfg(all(target_arch = "x86_64", target_feature = "bmi2"))]
fn build_pext_entry(sq: u8, is_rook: bool, out_table: &mut Vec<u64>) -> MagicEntry {
    let mask = if is_rook {
        rook_mask(sq)
    } else {
        bishop_mask(sq)
    };
    let size = 1usize << mask.count_ones();
    let offset = out_table.len();
    out_table.resize(offset + size, 0);

    let mut sub = 0u64;
    loop {
        let pext_idx = unsafe { std::arch::x86_64::_pext_u64(sub, mask) } as usize;
        out_table[offset + pext_idx] = if is_rook {
            slow_rook_attacks(sq, sub)
        } else {
            slow_bishop_attacks(sq, sub)
        };
        sub = sub.wrapping_sub(mask) & mask;
        if sub == 0 {
            break;
        }
    }

    MagicEntry { mask, offset }
}

#[cfg(not(all(target_arch = "x86_64", target_feature = "bmi2")))]
struct XorShift64(u64);

#[cfg(not(all(target_arch = "x86_64", target_feature = "bmi2")))]
impl XorShift64 {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn sparse(&mut self) -> u64 {
        self.next() & self.next() & self.next()
    }
}

#[cfg(not(all(target_arch = "x86_64", target_feature = "bmi2")))]
fn find_magic(sq: u8, is_rook: bool, rng: &mut XorShift64, out_table: &mut Vec<u64>) -> MagicEntry {
    let mask = if is_rook {
        rook_mask(sq)
    } else {
        bishop_mask(sq)
    };
    let bits = mask.count_ones();
    let shift = 64 - bits;
    let size = 1usize << bits;

    // Enumerate all subsets of `mask` via Carry-Rippler.
    let mut occupancies = Vec::with_capacity(size);
    let mut attacks = Vec::with_capacity(size);
    let mut sub = 0u64;
    loop {
        occupancies.push(sub);
        attacks.push(if is_rook {
            slow_rook_attacks(sq, sub)
        } else {
            slow_bishop_attacks(sq, sub)
        });
        sub = sub.wrapping_sub(mask) & mask;
        if sub == 0 {
            break;
        }
    }

    let mut used = vec![0u64; size];
    let mut epoch = vec![0u32; size];
    let mut cur_epoch = 0u32;

    loop {
        let magic = rng.sparse();
        if (mask.wrapping_mul(magic) & 0xFF00_0000_0000_0000).count_ones() < 6 {
            continue;
        }
        cur_epoch = cur_epoch.wrapping_add(1);
        if cur_epoch == 0 {
            epoch.fill(0);
            cur_epoch = 1;
        }

        let mut collision = false;
        for i in 0..size {
            let idx = ((occupancies[i].wrapping_mul(magic)) >> shift) as usize;
            if epoch[idx] != cur_epoch {
                epoch[idx] = cur_epoch;
                used[idx] = attacks[i];
            } else if used[idx] != attacks[i] {
                collision = true;
                break;
            }
        }

        if !collision {
            let offset = out_table.len();
            out_table.extend_from_slice(&used);
            return MagicEntry {
                mask,
                magic,
                offset,
                shift,
            };
        }
    }
}

fn init_magic_tables() -> MagicTables {
    #[cfg(not(all(target_arch = "x86_64", target_feature = "bmi2")))]
    let mut rng = XorShift64(0xC0FF_EE42_9182_7365);
    let mut rook_entries = [MagicEntry::default(); 64];
    let mut bishop_entries = [MagicEntry::default(); 64];
    let mut rook_table = Vec::with_capacity(102_400);
    let mut bishop_table = Vec::with_capacity(5_248);

    for sq in 0..64u8 {
        #[cfg(all(target_arch = "x86_64", target_feature = "bmi2"))]
        {
            rook_entries[sq as usize] = build_pext_entry(sq, true, &mut rook_table);
            bishop_entries[sq as usize] = build_pext_entry(sq, false, &mut bishop_table);
        }
        #[cfg(not(all(target_arch = "x86_64", target_feature = "bmi2")))]
        {
            rook_entries[sq as usize] = find_magic(sq, true, &mut rng, &mut rook_table);
            bishop_entries[sq as usize] = find_magic(sq, false, &mut rng, &mut bishop_table);
        }
    }

    let mut between = Box::new([[0u64; 64]; 64]);
    let mut line = Box::new([[0u64; 64]; 64]);

    for s1 in 0..64u8 {
        let r1 = slow_rook_attacks(s1, 0);
        let b1 = slow_bishop_attacks(s1, 0);
        for s2 in 0..64u8 {
            if s1 == s2 {
                continue;
            }
            if (r1 & sq_bb(s2)) != 0 {
                line[s1 as usize][s2 as usize] =
                    (r1 & slow_rook_attacks(s2, 0)) | sq_bb(s1) | sq_bb(s2);
                between[s1 as usize][s2 as usize] =
                    slow_rook_attacks(s1, sq_bb(s2)) & slow_rook_attacks(s2, sq_bb(s1));
            } else if (b1 & sq_bb(s2)) != 0 {
                line[s1 as usize][s2 as usize] =
                    (b1 & slow_bishop_attacks(s2, 0)) | sq_bb(s1) | sq_bb(s2);
                between[s1 as usize][s2 as usize] =
                    slow_bishop_attacks(s1, sq_bb(s2)) & slow_bishop_attacks(s2, sq_bb(s1));
            }
        }
    }

    MagicTables {
        rook_entries,
        bishop_entries,
        rook_table: rook_table.into_boxed_slice(),
        bishop_table: bishop_table.into_boxed_slice(),
        between,
        line,
    }
}
