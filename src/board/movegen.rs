use crate::board::attacks::{
    between_bb, bishop_attacks, king_attacks, knight_attacks, line_bb, pawn_attacks, queen_attacks,
    rook_attacks, FILE_A, FILE_H, RANK_2, RANK_4, RANK_5, RANK_7,
};
use crate::board::Position;
use crate::types::{
    make_piece, make_sq, piece_color, piece_type, pop_lsb, sq_bb, sq_file, sq_rank, Color, Move,
    PieceType, FLAG_CAPTURE, FLAG_CAP_PROMO_B, FLAG_CAP_PROMO_N, FLAG_CAP_PROMO_Q,
    FLAG_CAP_PROMO_R, FLAG_DOUBLE_PAWN, FLAG_EP, FLAG_KING_CASTLE, FLAG_PROMO_B, FLAG_PROMO_N,
    FLAG_PROMO_Q, FLAG_PROMO_R, FLAG_QUEEN_CASTLE, FLAG_QUIET, MAX_MOVES, NO_PIECE, NO_SQ,
};

pub struct MoveList {
    moves: [Move; MAX_MOVES],
    len: usize,
}

impl Default for MoveList {
    fn default() -> Self {
        Self::new()
    }
}

impl MoveList {
    #[inline(always)]
    pub const fn new() -> MoveList {
        MoveList {
            moves: [Move::NONE; MAX_MOVES],
            len: 0,
        }
    }

    #[inline(always)]
    pub fn push(&mut self, mv: Move) {
        debug_assert!(self.len < MAX_MOVES);
        unsafe {
            *self.moves.get_unchecked_mut(self.len) = mv;
        }
        self.len += 1;
    }

    #[inline(always)]
    pub fn len(&self) -> usize {
        self.len
    }

    #[inline(always)]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[inline(always)]
    pub fn as_slice(&self) -> &[Move] {
        &self.moves[..self.len]
    }

    #[inline(always)]
    pub fn as_mut_slice(&mut self) -> &mut [Move] {
        &mut self.moves[..self.len]
    }
}

/// Generates all strictly legal moves.
pub fn generate_legal(pos: &Position) -> MoveList {
    let mut pseudo = MoveList::new();
    generate_pseudo_legal(pos, &mut pseudo, false);
    filter_legal(pos, &pseudo)
}

/// Generates all strictly legal tactical moves (captures, en passant, and promotions).
pub fn generate_legal_tactical(pos: &Position) -> MoveList {
    let mut pseudo = MoveList::new();
    generate_pseudo_legal(pos, &mut pseudo, true);
    filter_legal(pos, &pseudo)
}

fn filter_legal(pos: &Position, pseudo: &MoveList) -> MoveList {
    let mut legal = MoveList::new();
    let us = pos.stm;
    let them = us.flip();
    let ksq = pos.king_sq(us);

    if pos.in_check() {
        for &mv in pseudo.as_slice() {
            if is_legal_move(pos, mv) {
                legal.push(mv);
            }
        }
        return legal;
    }

    // Compute pinned friendly pieces in 2 magic lookups instead of 2 per move.
    let us_occ = pos.occ[us.index()];
    let them_occ = pos.occ[them.index()];
    let them_base = them.index() * 6;
    let enemy_ortho = pos.pieces[them_base + 3] | pos.pieces[them_base + 4];
    let enemy_diag = pos.pieces[them_base + 2] | pos.pieces[them_base + 4];
    let mut snipers =
        (rook_attacks(ksq, them_occ) & enemy_ortho) | (bishop_attacks(ksq, them_occ) & enemy_diag);
    let mut pinned = 0u64;
    while snipers != 0 {
        let sq = pop_lsb(&mut snipers);
        let between = between_bb(ksq, sq) & us_occ;
        if between.count_ones() == 1 {
            pinned |= between;
        }
    }

    for &mv in pseudo.as_slice() {
        let from = mv.from_sq();
        if from == ksq || mv.is_ep() || mv.is_castle() {
            if is_legal_move(pos, mv) {
                legal.push(mv);
            }
        } else if (pinned & sq_bb(from)) == 0 || (line_bb(ksq, from) & sq_bb(mv.to_sq())) != 0 {
            legal.push(mv);
        }
    }
    legal
}

/// Checks legality of a pseudo-legal move without mutating `pos`.
#[inline]
pub fn is_legal_move(pos: &Position, mv: Move) -> bool {
    let us = pos.stm;
    let them = us.flip();
    let from = mv.from_sq();
    let to = mv.to_sq();
    let ksq = pos.king_sq(us);
    let occ = pos.all_occ();

    if mv.is_castle() {
        // Castling path/attack checks are already validated during generation,
        // double-check final king square safety here too (handles Chess960 pinned rook).
        let rank = if us == Color::White { 0 } else { 7 };
        let (k_dst, r_dst) = if mv.is_king_castle() {
            (make_sq(rank, 6), make_sq(rank, 5))
        } else {
            (make_sq(rank, 2), make_sq(rank, 3))
        };
        let post_occ = (occ ^ sq_bb(from) ^ sq_bb(to)) | sq_bb(k_dst) | sq_bb(r_dst);
        return !pos.is_sq_attacked_by(k_dst, them, post_occ);
    }

    if mv.is_ep() {
        let cap_sq = if us == Color::White { to - 8 } else { to + 8 };
        let post_occ = (occ ^ sq_bb(from) ^ sq_bb(cap_sq)) | sq_bb(to);
        return !is_sq_attacked_ignoring(pos, ksq, them, post_occ, sq_bb(cap_sq));
    }

    if from == ksq {
        let post_occ = (occ ^ sq_bb(from)) | sq_bb(to);
        return !is_sq_attacked_ignoring(pos, to, them, post_occ, sq_bb(to));
    }

    // Standard piece move: remove `from`, place on `to`, ignore captured piece on `to`
    let post_occ = (occ ^ sq_bb(from)) | sq_bb(to);
    !is_sq_attacked_ignoring(pos, ksq, them, post_occ, sq_bb(to))
}

#[inline(always)]
pub(crate) fn is_sq_attacked_ignoring(
    pos: &Position,
    sq: u8,
    attacker: Color,
    occ: u64,
    captured_bb: u64,
) -> bool {
    let base = attacker.index() * 6;
    let not_cap = !captured_bb;
    if (pawn_attacks(attacker.flip(), sq) & (pos.pieces[base] & not_cap)) != 0 {
        return true;
    }
    if (knight_attacks(sq) & (pos.pieces[base + 1] & not_cap)) != 0 {
        return true;
    }
    if (king_attacks(sq) & (pos.pieces[base + 5] & not_cap)) != 0 {
        return true;
    }
    let diag = (pos.pieces[base + 2] | pos.pieces[base + 4]) & not_cap;
    if diag != 0 && (bishop_attacks(sq, occ) & diag) != 0 {
        return true;
    }
    let ortho = (pos.pieces[base + 3] | pos.pieces[base + 4]) & not_cap;
    ortho != 0 && (rook_attacks(sq, occ) & ortho) != 0
}

/// Fast validation that `mv` (e.g. from TT, killers, or countermove) is pseudo-legal in `pos`.
#[inline]
pub fn is_pseudo_legal(pos: &Position, mv: Move) -> bool {
    if mv.is_none() {
        return false;
    }
    let us = pos.stm;
    let them = us.flip();
    let from = mv.from_sq();
    let to = mv.to_sq();
    let moved = pos.piece_at(from);
    if moved == NO_PIECE || piece_color(moved) != us {
        return false;
    }
    let pt = piece_type(moved);

    if mv.is_castle() {
        if pt != PieceType::King {
            return false;
        }
        let base_idx = if us == Color::White { 0 } else { 2 };
        let idx = if mv.is_king_castle() {
            base_idx
        } else {
            base_idx + 1
        };
        if (pos.castling_rights & (1 << idx)) == 0 || pos.castling_rooks[idx] != to {
            return false;
        }
        if pos.piece_at(to) != make_piece(us, PieceType::Rook) {
            return false;
        }
        let rank = if us == Color::White { 0 } else { 7 };
        let (k_dst, r_dst) = if mv.is_king_castle() {
            (make_sq(rank, 6), make_sq(rank, 5))
        } else {
            (make_sq(rank, 2), make_sq(rank, 3))
        };
        let all_occ = pos.all_occ();
        let path = between_bb(from, k_dst) | between_bb(to, r_dst) | sq_bb(k_dst) | sq_bb(r_dst);
        if ((path & !(sq_bb(from) | sq_bb(to))) & all_occ) != 0 {
            return false;
        }
        let kf = sq_file(from);
        let dst_f = sq_file(k_dst);
        let (lo, hi) = if kf <= dst_f {
            (kf, dst_f)
        } else {
            (dst_f, kf)
        };
        for f in lo..=hi {
            if pos.is_sq_attacked_by(make_sq(rank, f), them, all_occ) {
                return false;
            }
        }
        return true;
    }

    if mv.is_ep() {
        return pt == PieceType::Pawn
            && pos.ep_sq != NO_SQ
            && to == pos.ep_sq
            && (pawn_attacks(them, to) & sq_bb(from)) != 0;
    }

    let dst = pos.piece_at(to);
    if mv.is_capture() {
        if dst == NO_PIECE || piece_color(dst) != them || piece_type(dst) == PieceType::King {
            return false;
        }
    } else if dst != NO_PIECE {
        return false;
    }

    if pt == PieceType::Pawn {
        let promo_rank = if us == Color::White { 7 } else { 0 };
        if mv.is_promo() != (sq_rank(to) == promo_rank) {
            return false;
        }
        if mv.is_capture() {
            return (pawn_attacks(us, from) & sq_bb(to)) != 0;
        }
        if mv.is_double_pawn() {
            if mv.is_promo() {
                return false;
            }
            return if us == Color::White {
                sq_rank(from) == 1 && to == from + 16 && pos.piece_at(from + 8) == NO_PIECE
            } else {
                sq_rank(from) == 6 && to == from - 16 && pos.piece_at(from - 8) == NO_PIECE
            };
        }
        return if us == Color::White {
            to == from + 8
        } else {
            to + 8 == from
        };
    }

    if mv.is_promo() || mv.is_double_pawn() {
        return false;
    }

    let occ = pos.all_occ();
    let att = match pt {
        PieceType::Knight => knight_attacks(from),
        PieceType::Bishop => bishop_attacks(from, occ),
        PieceType::Rook => rook_attacks(from, occ),
        PieceType::Queen => queen_attacks(from, occ),
        PieceType::King => king_attacks(from),
        PieceType::Pawn => 0,
    };
    (att & sq_bb(to)) != 0
}

/// Generates quiet pseudo-legal moves only (excluding captures, en passant, and promotions).
pub fn generate_quiet_pseudo_legal(pos: &Position, list: &mut MoveList) {
    let us = pos.stm;
    let all_occ = pos.all_occ();
    let empty = !all_occ;

    let pawns = pos.piece_bb(us, PieceType::Pawn);
    if pawns != 0 {
        if us == Color::White {
            let normal = pawns & !RANK_7;
            let mut single = (normal << 8) & empty;
            let mut double = ((single << 8) & empty) & RANK_4;
            while single != 0 {
                let to = pop_lsb(&mut single);
                list.push(Move::new(to - 8, to, FLAG_QUIET));
            }
            while double != 0 {
                let to = pop_lsb(&mut double);
                list.push(Move::new(to - 16, to, FLAG_DOUBLE_PAWN));
            }
        } else {
            let normal = pawns & !RANK_2;
            let mut single = (normal >> 8) & empty;
            let mut double = ((single >> 8) & empty) & RANK_5;
            while single != 0 {
                let to = pop_lsb(&mut single);
                list.push(Move::new(to + 8, to, FLAG_QUIET));
            }
            while double != 0 {
                let to = pop_lsb(&mut double);
                list.push(Move::new(to + 16, to, FLAG_DOUBLE_PAWN));
            }
        }
    }

    let mut bb = pos.piece_bb(us, PieceType::Knight);
    while bb != 0 {
        let from = pop_lsb(&mut bb);
        let mut att = knight_attacks(from) & empty;
        while att != 0 {
            list.push(Move::new(from, pop_lsb(&mut att), FLAG_QUIET));
        }
    }

    let mut bb = pos.piece_bb(us, PieceType::Bishop);
    while bb != 0 {
        let from = pop_lsb(&mut bb);
        let mut att = bishop_attacks(from, all_occ) & empty;
        while att != 0 {
            list.push(Move::new(from, pop_lsb(&mut att), FLAG_QUIET));
        }
    }

    let mut bb = pos.piece_bb(us, PieceType::Rook);
    while bb != 0 {
        let from = pop_lsb(&mut bb);
        let mut att = rook_attacks(from, all_occ) & empty;
        while att != 0 {
            list.push(Move::new(from, pop_lsb(&mut att), FLAG_QUIET));
        }
    }

    let mut bb = pos.piece_bb(us, PieceType::Queen);
    while bb != 0 {
        let from = pop_lsb(&mut bb);
        let mut att = queen_attacks(from, all_occ) & empty;
        while att != 0 {
            list.push(Move::new(from, pop_lsb(&mut att), FLAG_QUIET));
        }
    }

    let ksq = pos.king_sq(us);
    let mut att = king_attacks(ksq) & empty;
    while att != 0 {
        list.push(Move::new(ksq, pop_lsb(&mut att), FLAG_QUIET));
    }

    generate_castling(pos, us, ksq, all_occ, list);
}

pub fn generate_pseudo_legal(pos: &Position, list: &mut MoveList, tactical_only: bool) {
    let us = pos.stm;
    let them = us.flip();
    let us_occ = pos.occ[us.index()];
    let them_occ = pos.occ[them.index()];
    let all_occ = us_occ | them_occ;
    let empty = !all_occ;

    generate_pawns(pos, us, them_occ, empty, list, tactical_only);

    let targets = if tactical_only { them_occ } else { !us_occ };

    // Knights
    let mut bb = pos.piece_bb(us, PieceType::Knight);
    while bb != 0 {
        let from = pop_lsb(&mut bb);
        let mut att = knight_attacks(from) & targets;
        while att != 0 {
            let to = pop_lsb(&mut att);
            let flag = if (them_occ & sq_bb(to)) != 0 {
                FLAG_CAPTURE
            } else {
                FLAG_QUIET
            };
            list.push(Move::new(from, to, flag));
        }
    }

    // Bishops
    let mut bb = pos.piece_bb(us, PieceType::Bishop);
    while bb != 0 {
        let from = pop_lsb(&mut bb);
        let mut att = bishop_attacks(from, all_occ) & targets;
        while att != 0 {
            let to = pop_lsb(&mut att);
            let flag = if (them_occ & sq_bb(to)) != 0 {
                FLAG_CAPTURE
            } else {
                FLAG_QUIET
            };
            list.push(Move::new(from, to, flag));
        }
    }

    // Rooks
    let mut bb = pos.piece_bb(us, PieceType::Rook);
    while bb != 0 {
        let from = pop_lsb(&mut bb);
        let mut att = rook_attacks(from, all_occ) & targets;
        while att != 0 {
            let to = pop_lsb(&mut att);
            let flag = if (them_occ & sq_bb(to)) != 0 {
                FLAG_CAPTURE
            } else {
                FLAG_QUIET
            };
            list.push(Move::new(from, to, flag));
        }
    }

    // Queens
    let mut bb = pos.piece_bb(us, PieceType::Queen);
    while bb != 0 {
        let from = pop_lsb(&mut bb);
        let mut att = queen_attacks(from, all_occ) & targets;
        while att != 0 {
            let to = pop_lsb(&mut att);
            let flag = if (them_occ & sq_bb(to)) != 0 {
                FLAG_CAPTURE
            } else {
                FLAG_QUIET
            };
            list.push(Move::new(from, to, flag));
        }
    }

    // King
    let ksq = pos.king_sq(us);
    let mut att = king_attacks(ksq) & targets;
    while att != 0 {
        let to = pop_lsb(&mut att);
        let flag = if (them_occ & sq_bb(to)) != 0 {
            FLAG_CAPTURE
        } else {
            FLAG_QUIET
        };
        list.push(Move::new(ksq, to, flag));
    }

    if !tactical_only {
        generate_castling(pos, us, ksq, all_occ, list);
    }
}

fn generate_pawns(
    pos: &Position,
    us: Color,
    them_occ: u64,
    empty: u64,
    list: &mut MoveList,
    tactical_only: bool,
) {
    let pawns = pos.piece_bb(us, PieceType::Pawn);
    if pawns == 0 {
        return;
    }

    if us == Color::White {
        let promo_pawns = pawns & RANK_7;
        let normal_pawns = pawns & !RANK_7;

        // Quiet pushes
        if !tactical_only {
            let mut single = (normal_pawns << 8) & empty;
            let mut double = ((single << 8) & empty) & RANK_4;
            while single != 0 {
                let to = pop_lsb(&mut single);
                list.push(Move::new(to - 8, to, FLAG_QUIET));
            }
            while double != 0 {
                let to = pop_lsb(&mut double);
                list.push(Move::new(to - 16, to, FLAG_DOUBLE_PAWN));
            }
        }

        // Normal captures
        let mut cap_l = ((normal_pawns & !FILE_A) << 7) & them_occ;
        let mut cap_r = ((normal_pawns & !FILE_H) << 9) & them_occ;
        while cap_l != 0 {
            let to = pop_lsb(&mut cap_l);
            list.push(Move::new(to - 7, to, FLAG_CAPTURE));
        }
        while cap_r != 0 {
            let to = pop_lsb(&mut cap_r);
            list.push(Move::new(to - 9, to, FLAG_CAPTURE));
        }

        // Promotions (quiet + capture)
        if promo_pawns != 0 {
            let mut push_p = (promo_pawns << 8) & empty;
            while push_p != 0 {
                let to = pop_lsb(&mut push_p);
                let from = to - 8;
                list.push(Move::new(from, to, FLAG_PROMO_Q));
                list.push(Move::new(from, to, FLAG_PROMO_R));
                list.push(Move::new(from, to, FLAG_PROMO_B));
                list.push(Move::new(from, to, FLAG_PROMO_N));
            }
            let mut cap_pl = ((promo_pawns & !FILE_A) << 7) & them_occ;
            while cap_pl != 0 {
                let to = pop_lsb(&mut cap_pl);
                let from = to - 7;
                list.push(Move::new(from, to, FLAG_CAP_PROMO_Q));
                list.push(Move::new(from, to, FLAG_CAP_PROMO_R));
                list.push(Move::new(from, to, FLAG_CAP_PROMO_B));
                list.push(Move::new(from, to, FLAG_CAP_PROMO_N));
            }
            let mut cap_pr = ((promo_pawns & !FILE_H) << 9) & them_occ;
            while cap_pr != 0 {
                let to = pop_lsb(&mut cap_pr);
                let from = to - 9;
                list.push(Move::new(from, to, FLAG_CAP_PROMO_Q));
                list.push(Move::new(from, to, FLAG_CAP_PROMO_R));
                list.push(Move::new(from, to, FLAG_CAP_PROMO_B));
                list.push(Move::new(from, to, FLAG_CAP_PROMO_N));
            }
        }

        // En passant
        if pos.ep_sq != NO_SQ {
            let mut ep_att = pawn_attacks(Color::Black, pos.ep_sq) & normal_pawns;
            while ep_att != 0 {
                let from = pop_lsb(&mut ep_att);
                list.push(Move::new(from, pos.ep_sq, FLAG_EP));
            }
        }
    } else {
        let promo_pawns = pawns & RANK_2;
        let normal_pawns = pawns & !RANK_2;

        if !tactical_only {
            let mut single = (normal_pawns >> 8) & empty;
            let mut double = ((single >> 8) & empty) & RANK_5;
            while single != 0 {
                let to = pop_lsb(&mut single);
                list.push(Move::new(to + 8, to, FLAG_QUIET));
            }
            while double != 0 {
                let to = pop_lsb(&mut double);
                list.push(Move::new(to + 16, to, FLAG_DOUBLE_PAWN));
            }
        }

        let mut cap_l = ((normal_pawns & !FILE_H) >> 7) & them_occ;
        let mut cap_r = ((normal_pawns & !FILE_A) >> 9) & them_occ;
        while cap_l != 0 {
            let to = pop_lsb(&mut cap_l);
            list.push(Move::new(to + 7, to, FLAG_CAPTURE));
        }
        while cap_r != 0 {
            let to = pop_lsb(&mut cap_r);
            list.push(Move::new(to + 9, to, FLAG_CAPTURE));
        }

        if promo_pawns != 0 {
            let mut push_p = (promo_pawns >> 8) & empty;
            while push_p != 0 {
                let to = pop_lsb(&mut push_p);
                let from = to + 8;
                list.push(Move::new(from, to, FLAG_PROMO_Q));
                list.push(Move::new(from, to, FLAG_PROMO_R));
                list.push(Move::new(from, to, FLAG_PROMO_B));
                list.push(Move::new(from, to, FLAG_PROMO_N));
            }
            let mut cap_pl = ((promo_pawns & !FILE_H) >> 7) & them_occ;
            while cap_pl != 0 {
                let to = pop_lsb(&mut cap_pl);
                let from = to + 7;
                list.push(Move::new(from, to, FLAG_CAP_PROMO_Q));
                list.push(Move::new(from, to, FLAG_CAP_PROMO_R));
                list.push(Move::new(from, to, FLAG_CAP_PROMO_B));
                list.push(Move::new(from, to, FLAG_CAP_PROMO_N));
            }
            let mut cap_pr = ((promo_pawns & !FILE_A) >> 9) & them_occ;
            while cap_pr != 0 {
                let to = pop_lsb(&mut cap_pr);
                let from = to + 9;
                list.push(Move::new(from, to, FLAG_CAP_PROMO_Q));
                list.push(Move::new(from, to, FLAG_CAP_PROMO_R));
                list.push(Move::new(from, to, FLAG_CAP_PROMO_B));
                list.push(Move::new(from, to, FLAG_CAP_PROMO_N));
            }
        }

        if pos.ep_sq != NO_SQ {
            let mut ep_att = pawn_attacks(Color::White, pos.ep_sq) & normal_pawns;
            while ep_att != 0 {
                let from = pop_lsb(&mut ep_att);
                list.push(Move::new(from, pos.ep_sq, FLAG_EP));
            }
        }
    }
}

fn generate_castling(pos: &Position, us: Color, ksq: u8, all_occ: u64, list: &mut MoveList) {
    let them = us.flip();
    let base_idx = if us == Color::White { 0 } else { 2 };
    let rank = if us == Color::White { 0 } else { 7 };

    let configs = [
        (
            base_idx,
            make_sq(rank, 6),
            make_sq(rank, 5),
            FLAG_KING_CASTLE,
        ),
        (
            base_idx + 1,
            make_sq(rank, 2),
            make_sq(rank, 3),
            FLAG_QUEEN_CASTLE,
        ),
    ];

    for (idx, k_dst, r_dst, flag) in configs {
        if (pos.castling_rights & (1 << idx)) == 0 {
            continue;
        }
        let rsq = pos.castling_rooks[idx];
        if rsq == NO_SQ {
            continue;
        }

        // All squares crossed or landed on by king or rook (excluding ksq and rsq) must be empty.
        let path = between_bb(ksq, k_dst) | between_bb(rsq, r_dst) | sq_bb(k_dst) | sq_bb(r_dst);
        let blockers = (path & !(sq_bb(ksq) | sq_bb(rsq))) & all_occ;
        if blockers != 0 {
            continue;
        }

        // King must not start in check, pass through check, or land in check.
        let kf = sq_file(ksq);
        let dst_f = sq_file(k_dst);
        let (lo, hi) = if kf <= dst_f {
            (kf, dst_f)
        } else {
            (dst_f, kf)
        };
        let mut attacked = false;
        for f in lo..=hi {
            let sq = make_sq(rank, f);
            if pos.is_sq_attacked_by(sq, them, all_occ) {
                attacked = true;
                break;
            }
        }
        if attacked {
            continue;
        }

        list.push(Move::new(ksq, rsq, flag));
    }
}
