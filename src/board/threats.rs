use crate::board::attacks::{
    bishop_attacks, king_attacks, knight_attacks, queen_attacks, rook_attacks, FILE_A, FILE_H,
};
use crate::board::Position;
use crate::types::{pop_lsb, sq_bb, Color, PieceType};

/// Opponent threat attack maps computed once per search node.
#[derive(Copy, Clone, Default)]
pub struct Threats {
    pub by_pawn: u64,
    pub by_minor: u64,
    pub by_rook: u64,
    pub all: u64,
}

impl Threats {
    #[inline]
    pub fn compute(pos: &Position) -> Threats {
        let them = pos.stm.flip();
        let base = them.index() * 6;
        let occ = pos.all_occ();

        let pawns = pos.pieces[base];
        let by_pawn = if them == Color::White {
            ((pawns & !FILE_A) << 7) | ((pawns & !FILE_H) << 9)
        } else {
            ((pawns & !FILE_H) >> 7) | ((pawns & !FILE_A) >> 9)
        };

        let mut by_minor = by_pawn;
        let mut bb = pos.pieces[base + 1];
        while bb != 0 {
            by_minor |= knight_attacks(pop_lsb(&mut bb));
        }
        let mut bb = pos.pieces[base + 2];
        while bb != 0 {
            by_minor |= bishop_attacks(pop_lsb(&mut bb), occ);
        }

        let mut by_rook = by_minor;
        let mut bb = pos.pieces[base + 3];
        while bb != 0 {
            by_rook |= rook_attacks(pop_lsb(&mut bb), occ);
        }

        let mut all = by_rook;
        let mut bb = pos.pieces[base + 4];
        while bb != 0 {
            all |= queen_attacks(pop_lsb(&mut bb), occ);
        }
        all |= king_attacks(pos.king_sq(them));

        Threats {
            by_pawn,
            by_minor,
            by_rook,
            all,
        }
    }

    /// Returns `(from_threatened, to_threatened)` as `0 | 1` indices for threat-aware history.
    #[inline(always)]
    pub fn move_threat_bits(&self, pt: PieceType, from: u8, to: u8) -> (usize, usize) {
        let mask = match pt {
            PieceType::Pawn => self.all,
            PieceType::Knight | PieceType::Bishop => self.by_pawn,
            PieceType::Rook => self.by_minor,
            PieceType::Queen => self.by_rook,
            PieceType::King => self.all,
        };
        let ft = usize::from((mask & sq_bb(from)) != 0);
        let tt = usize::from((mask & sq_bb(to)) != 0);
        (ft, tt)
    }
}
