use crate::board::attacks::{bishop_attacks, rook_attacks};
use crate::board::Position;
use crate::search::params::SEE_VALUE;
use crate::types::{piece_type, sq_bb, Color, Move, PieceType, NO_PIECE};

/// Static Exchange Evaluation: returns `true` if the static exchange on `mv` is `>= threshold`.
pub fn see_ge(pos: &Position, mv: Move, threshold: i32) -> bool {
    if mv.is_castle() {
        return threshold <= 0;
    }

    let from = mv.from_sq();
    let to = mv.to_sq();

    let mut next_victim = if mv.is_promo() {
        mv.promo_type()
    } else {
        piece_type(pos.piece_at(from))
    };

    let mut balance = if mv.is_ep() {
        SEE_VALUE[PieceType::Pawn.index()]
    } else {
        let cap = pos.piece_at(to);
        if cap == NO_PIECE {
            0
        } else {
            SEE_VALUE[piece_type(cap).index()]
        }
    };

    if mv.is_promo() {
        balance += SEE_VALUE[mv.promo_type().index()] - SEE_VALUE[PieceType::Pawn.index()];
    }

    balance -= threshold;
    if balance < 0 {
        return false;
    }

    balance -= SEE_VALUE[next_victim.index()];
    if balance >= 0 {
        return true;
    }

    let diag = pos.pieces[2] | pos.pieces[8] | pos.pieces[4] | pos.pieces[10];
    let ortho = pos.pieces[3] | pos.pieces[9] | pos.pieces[4] | pos.pieces[10];

    let mut occ = pos.all_occ() ^ sq_bb(from) ^ sq_bb(to);
    if mv.is_ep() {
        let cap_sq = if pos.stm == Color::White {
            to - 8
        } else {
            to + 8
        };
        occ ^= sq_bb(cap_sq);
    }

    let mut attackers = pos.attackers_to(to, occ) & occ;
    let mut stm = pos.stm.flip();

    loop {
        let our_att = attackers & pos.occ[stm.index()];
        if our_att == 0 {
            break;
        }

        // Pick least valuable attacker
        let base = stm.index() * 6;
        let mut lva_bb = 0u64;
        for pt in 0..6usize {
            let bb = our_att & pos.pieces[base + pt];
            if bb != 0 {
                lva_bb = bb.isolate_lowest_one();
                next_victim = PieceType::from_u8(pt as u8);
                break;
            }
        }

        occ ^= lva_bb;
        if matches!(
            next_victim,
            PieceType::Pawn | PieceType::Bishop | PieceType::Queen
        ) {
            attackers |= bishop_attacks(to, occ) & diag;
        }
        if matches!(next_victim, PieceType::Rook | PieceType::Queen) {
            attackers |= rook_attacks(to, occ) & ortho;
        }
        attackers &= occ;

        stm = stm.flip();
        balance = -balance - 1 - SEE_VALUE[next_victim.index()];
        if balance >= 0 {
            // If the king captured and opponent still has an attacker, king capture is illegal.
            if next_victim == PieceType::King && (attackers & pos.occ[stm.index()]) != 0 {
                stm = stm.flip();
            }
            break;
        }
    }

    stm != pos.stm
}
