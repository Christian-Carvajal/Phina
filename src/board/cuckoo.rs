use std::sync::OnceLock;

use crate::board::attacks::{
    between_bb, bishop_attacks, king_attacks, knight_attacks, rook_attacks,
};
use crate::board::movegen::is_legal_move;
use crate::board::zobrist::ZOBRIST;
use crate::board::Position;
use crate::types::{make_piece, sq_bb, Color, Move, PieceType, FLAG_QUIET};

const TABLE_SIZE: usize = 8192;
const TABLE_MASK: usize = TABLE_SIZE - 1;

struct CuckooTable {
    keys: [u64; TABLE_SIZE],
    /// Packed (from: u8, to: u8) for the reversible move; (0, 0) means empty.
    moves: [(u8, u8); TABLE_SIZE],
}

static CUCKOO: OnceLock<Box<CuckooTable>> = OnceLock::new();

#[inline(always)]
fn h1(key: u64) -> usize {
    (key & (TABLE_MASK as u64)) as usize
}

#[inline(always)]
fn h2(key: u64) -> usize {
    ((key >> 16) & (TABLE_MASK as u64)) as usize
}

fn table() -> &'static CuckooTable {
    CUCKOO.get_or_init(build_cuckoo_table)
}

pub fn init() {
    let _ = table();
}

fn build_cuckoo_table() -> Box<CuckooTable> {
    let mut keys = [0u64; TABLE_SIZE];
    let mut moves = [(0u8, 0u8); TABLE_SIZE];

    for color in Color::ALL {
        for pt in [
            PieceType::Knight,
            PieceType::Bishop,
            PieceType::Rook,
            PieceType::Queen,
            PieceType::King,
        ] {
            let piece = make_piece(color, pt) as usize;
            for s1 in 0..64u8 {
                let att = match pt {
                    PieceType::Knight => knight_attacks(s1),
                    PieceType::Bishop => bishop_attacks(s1, 0),
                    PieceType::Rook => rook_attacks(s1, 0),
                    PieceType::Queen => rook_attacks(s1, 0) | bishop_attacks(s1, 0),
                    PieceType::King => king_attacks(s1),
                    PieceType::Pawn => 0,
                };
                for s2 in (s1 + 1)..64u8 {
                    if (att & sq_bb(s2)) == 0 {
                        continue;
                    }
                    let mut key = ZOBRIST.piece[piece][s1 as usize]
                        ^ ZOBRIST.piece[piece][s2 as usize]
                        ^ ZOBRIST.side;
                    let mut mv = (s1, s2);
                    let mut slot = h1(key);
                    loop {
                        std::mem::swap(&mut keys[slot], &mut key);
                        std::mem::swap(&mut moves[slot], &mut mv);
                        if key == 0 {
                            break;
                        }
                        slot = if slot == h1(key) { h2(key) } else { h1(key) };
                    }
                }
            }
        }
    }

    Box::new(CuckooTable { keys, moves })
}

/// Checks if the side to move has a reversible move leading directly to a prior position
/// within the current search tree or game history (Marcel van Kervinck cuckoo method).
#[inline]
pub fn has_upcoming_repetition(pos: &Position, rep_stack: &[u64], ply: usize) -> bool {
    let len = rep_stack.len();
    let max_dist = (pos.halfmove as usize).min(len.saturating_sub(1));
    if max_dist < 3 {
        return false;
    }

    let tbl = table();
    let occ = pos.all_occ();
    let cur_key = pos.zobrist;
    let us_occ = pos.occ[pos.stm.index()];

    let mut dist = 3usize;
    while dist <= max_dist {
        let past_key = unsafe { *rep_stack.get_unchecked(len - 1 - dist) };
        let diff = cur_key ^ past_key;

        let mut slot = h1(diff);
        let hit = if unsafe { *tbl.keys.get_unchecked(slot) } == diff {
            true
        } else {
            slot = h2(diff);
            unsafe { *tbl.keys.get_unchecked(slot) == diff }
        };

        if hit {
            let (s1, s2) = unsafe { *tbl.moves.get_unchecked(slot) };
            // Path between s1 and s2 must be empty, one endpoint must hold our piece while the
            // other is empty, and the resulting move must be strictly legal (not pinned / into check).
            if (between_bb(s1, s2) & occ) == 0 {
                let endpoints = sq_bb(s1) | sq_bb(s2);
                if (occ & endpoints).count_ones() == 1 && (us_occ & endpoints) != 0 {
                    let (from, to) = if (us_occ & sq_bb(s1)) != 0 {
                        (s1, s2)
                    } else {
                        (s2, s1)
                    };
                    if is_legal_move(pos, Move::new(from, to, FLAG_QUIET)) {
                        if dist <= ply {
                            return true;
                        }
                        // Earlier than search root: check if that past key already repeated earlier.
                        let mut earlier = dist + 2;
                        while earlier <= max_dist {
                            if unsafe { *rep_stack.get_unchecked(len - 1 - earlier) } == past_key {
                                return true;
                            }
                            earlier += 2;
                        }
                    }
                }
            }
        }
        dist += 2;
    }

    false
}
