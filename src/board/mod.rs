pub mod attacks;
pub mod cuckoo;
pub mod movegen;
pub mod perft;
pub mod threats;
pub mod zobrist;

use crate::types::{
    make_piece, make_sq, piece_color, piece_type, pop_lsb, sq_bb, sq_file, sq_to_str, str_to_sq,
    Color, Move, PieceType, NO_PIECE, NO_SQ,
};
use attacks::{bishop_attacks, king_attacks, knight_attacks, pawn_attacks, rook_attacks};
use zobrist::ZOBRIST;

pub const STARTPOS_FEN: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

pub const CASTLE_WK: u8 = 1;
pub const CASTLE_WQ: u8 = 2;
pub const CASTLE_BK: u8 = 4;
pub const CASTLE_BQ: u8 = 8;

#[derive(Copy, Clone, Debug)]
pub struct UndoState {
    pub castling_rights: u8,
    pub ep_sq: u8,
    pub halfmove: u8,
    pub captured: u8,
    pub zobrist: u64,
    pub pawn_key: u64,
    pub non_pawn_key: [u64; 2],
    pub minor_key: u64,
    pub major_key: u64,
}

#[derive(Clone)]
pub struct Position {
    /// Zero-copy NNUE layout: 0..6 = White P,N,B,R,Q,K; 6..12 = Black P,N,B,R,Q,K.
    pub pieces: [u64; 12],
    pub occ: [u64; 2],
    pub mailbox: [u8; 64],
    pub stm: Color,
    pub castling_rights: u8,
    /// Rook square for [WK, WQ, BK, BQ]; NO_SQ if unavailable.
    pub castling_rooks: [u8; 4],
    /// Per-square castling bit clear mask (handles both standard & Chess960).
    pub castling_masks: [u8; 64],
    pub ep_sq: u8,
    pub halfmove: u8,
    pub fullmove: u16,
    pub zobrist: u64,
    pub pawn_key: u64,
    pub non_pawn_key: [u64; 2],
    pub minor_key: u64,
    pub major_key: u64,
    pub chess960: bool,
}

impl Default for Position {
    fn default() -> Self {
        Self::from_fen(STARTPOS_FEN, false).expect("valid startpos FEN")
    }
}

impl Position {
    #[inline(always)]
    pub fn all_occ(&self) -> u64 {
        self.occ[0] | self.occ[1]
    }

    #[inline(always)]
    pub fn piece_bb(&self, color: Color, pt: PieceType) -> u64 {
        self.pieces[make_piece(color, pt) as usize]
    }

    #[inline(always)]
    pub fn king_sq(&self, color: Color) -> u8 {
        self.piece_bb(color, PieceType::King).trailing_zeros() as u8
    }

    #[inline(always)]
    pub fn total_piece_count(&self) -> u32 {
        self.occ[0].count_ones() + self.occ[1].count_ones()
    }

    /// Classical material phase in `0..=62` (startpos = 62, bare kings/pawns = 0).
    #[inline(always)]
    pub fn material_phase(&self) -> i32 {
        let minors =
            (self.pieces[1] | self.pieces[7] | self.pieces[2] | self.pieces[8]).count_ones() as i32;
        let rooks = (self.pieces[3] | self.pieces[9]).count_ones() as i32;
        let queens = (self.pieces[4] | self.pieces[10]).count_ones() as i32;
        (3 * minors + 5 * rooks + 10 * queens).min(62)
    }

    #[inline(always)]
    pub fn has_non_pawn_material(&self, color: Color) -> bool {
        let base = color.index() * 6;
        (self.pieces[base + 1]
            | self.pieces[base + 2]
            | self.pieces[base + 3]
            | self.pieces[base + 4])
            != 0
    }

    #[inline(always)]
    pub fn piece_at(&self, sq: u8) -> u8 {
        self.mailbox[sq as usize]
    }

    pub fn from_fen(fen: &str, chess960: bool) -> Result<Position, String> {
        let parts: Vec<&str> = fen.split_whitespace().collect();
        if parts.len() < 4 {
            return Err(format!("FEN has fewer than 4 fields: '{fen}'"));
        }

        let mut pos = Position {
            pieces: [0; 12],
            occ: [0; 2],
            mailbox: [NO_PIECE; 64],
            stm: Color::White,
            castling_rights: 0,
            castling_rooks: [NO_SQ; 4],
            castling_masks: [0x0F; 64],
            ep_sq: NO_SQ,
            halfmove: 0,
            fullmove: 1,
            zobrist: 0,
            pawn_key: 0,
            non_pawn_key: [0; 2],
            minor_key: 0,
            major_key: 0,
            chess960,
        };

        let ranks: Vec<&str> = parts[0].split('/').collect();
        if ranks.len() != 8 {
            return Err(format!("FEN board must have 8 ranks: '{fen}'"));
        }

        for (r_idx, rank_str) in ranks.iter().enumerate() {
            let rank = (7 - r_idx) as u8;
            let mut file = 0u8;
            for ch in rank_str.chars() {
                if let Some(d) = ch.to_digit(10) {
                    file += d as u8;
                } else {
                    if file >= 8 {
                        return Err(format!("FEN rank overflow in '{fen}'"));
                    }
                    let (color, pt) = match ch {
                        'P' => (Color::White, PieceType::Pawn),
                        'N' => (Color::White, PieceType::Knight),
                        'B' => (Color::White, PieceType::Bishop),
                        'R' => (Color::White, PieceType::Rook),
                        'Q' => (Color::White, PieceType::Queen),
                        'K' => (Color::White, PieceType::King),
                        'p' => (Color::Black, PieceType::Pawn),
                        'n' => (Color::Black, PieceType::Knight),
                        'b' => (Color::Black, PieceType::Bishop),
                        'r' => (Color::Black, PieceType::Rook),
                        'q' => (Color::Black, PieceType::Queen),
                        'k' => (Color::Black, PieceType::King),
                        _ => return Err(format!("Invalid piece char '{ch}' in FEN")),
                    };
                    let sq = make_sq(rank, file);
                    pos.put_piece(make_piece(color, pt), sq);
                    file += 1;
                }
            }
            if file != 8 {
                return Err(format!("FEN rank width != 8 in '{fen}'"));
            }
        }

        if pos.piece_bb(Color::White, PieceType::King).count_ones() != 1
            || pos.piece_bb(Color::Black, PieceType::King).count_ones() != 1
        {
            return Err(format!(
                "FEN must contain exactly one king per side: '{fen}'"
            ));
        }

        pos.stm = match parts[1] {
            "w" => Color::White,
            "b" => Color::Black,
            _ => return Err(format!("Invalid side to move '{}' in FEN", parts[1])),
        };

        let w_ksq = pos.king_sq(Color::White);
        let b_ksq = pos.king_sq(Color::Black);

        if parts[2] != "-" {
            for ch in parts[2].chars() {
                match ch {
                    'K' => {
                        let rsq = pos.find_outer_rook(Color::White, true, w_ksq);
                        if rsq != NO_SQ {
                            pos.set_castle_right(0, w_ksq, rsq);
                        }
                    }
                    'Q' => {
                        let rsq = pos.find_outer_rook(Color::White, false, w_ksq);
                        if rsq != NO_SQ {
                            pos.set_castle_right(1, w_ksq, rsq);
                        }
                    }
                    'k' => {
                        let rsq = pos.find_outer_rook(Color::Black, true, b_ksq);
                        if rsq != NO_SQ {
                            pos.set_castle_right(2, b_ksq, rsq);
                        }
                    }
                    'q' => {
                        let rsq = pos.find_outer_rook(Color::Black, false, b_ksq);
                        if rsq != NO_SQ {
                            pos.set_castle_right(3, b_ksq, rsq);
                        }
                    }
                    'A'..='H' => {
                        let rf = (ch as u8) - b'A';
                        let rsq = make_sq(0, rf);
                        if sq_file(rsq) > sq_file(w_ksq) {
                            pos.set_castle_right(0, w_ksq, rsq);
                        } else {
                            pos.set_castle_right(1, w_ksq, rsq);
                        }
                    }
                    'a'..='h' => {
                        let rf = (ch as u8) - b'a';
                        let rsq = make_sq(7, rf);
                        if sq_file(rsq) > sq_file(b_ksq) {
                            pos.set_castle_right(2, b_ksq, rsq);
                        } else {
                            pos.set_castle_right(3, b_ksq, rsq);
                        }
                    }
                    _ => return Err(format!("Invalid castling char '{ch}' in FEN")),
                }
            }
        }

        if parts[3] != "-" {
            pos.ep_sq = str_to_sq(parts[3])
                .ok_or_else(|| format!("Invalid ep square '{}' in FEN", parts[3]))?;
        }

        if parts.len() >= 5 {
            pos.halfmove = parts[4].parse::<u8>().unwrap_or(0);
        }
        if parts.len() >= 6 {
            pos.fullmove = parts[5].parse::<u16>().unwrap_or(1).max(1);
        }

        if pos.ep_sq != NO_SQ && !pos.has_legal_ep(pos.ep_sq) {
            pos.ep_sq = NO_SQ;
        }
        pos.recompute_keys();
        Ok(pos)
    }

    fn find_outer_rook(&self, color: Color, kingside: bool, ksq: u8) -> u8 {
        let rank = if color == Color::White { 0 } else { 7 };
        let kfile = sq_file(ksq);
        let rooks = self.piece_bb(color, PieceType::Rook);
        if kingside {
            for f in (kfile + 1..8).rev() {
                let sq = make_sq(rank, f);
                if (rooks & sq_bb(sq)) != 0 {
                    return sq;
                }
            }
        } else {
            for f in 0..kfile {
                let sq = make_sq(rank, f);
                if (rooks & sq_bb(sq)) != 0 {
                    return sq;
                }
            }
        }
        NO_SQ
    }

    fn set_castle_right(&mut self, idx: usize, ksq: u8, rsq: u8) {
        let bit = 1u8 << idx;
        self.castling_rights |= bit;
        self.castling_rooks[idx] = rsq;
        self.castling_masks[ksq as usize] &= !bit;
        self.castling_masks[rsq as usize] &= !bit;
    }

    pub fn to_fen(&self) -> String {
        let mut s = String::with_capacity(80);
        for r in (0..8u8).rev() {
            let mut empty = 0u8;
            for f in 0..8u8 {
                let p = self.mailbox[make_sq(r, f) as usize];
                if p == NO_PIECE {
                    empty += 1;
                } else {
                    if empty > 0 {
                        s.push((b'0' + empty) as char);
                        empty = 0;
                    }
                    let ch = match p {
                        0 => 'P',
                        1 => 'N',
                        2 => 'B',
                        3 => 'R',
                        4 => 'Q',
                        5 => 'K',
                        6 => 'p',
                        7 => 'n',
                        8 => 'b',
                        9 => 'r',
                        10 => 'q',
                        11 => 'k',
                        _ => '?',
                    };
                    s.push(ch);
                }
            }
            if empty > 0 {
                s.push((b'0' + empty) as char);
            }
            if r > 0 {
                s.push('/');
            }
        }

        s.push(' ');
        s.push(if self.stm == Color::White { 'w' } else { 'b' });
        s.push(' ');

        if self.castling_rights == 0 {
            s.push('-');
        } else if self.chess960 {
            for (idx, upper) in [(0, true), (1, true), (2, false), (3, false)] {
                if (self.castling_rights & (1 << idx)) != 0 {
                    let f = sq_file(self.castling_rooks[idx]);
                    let base = if upper { b'A' } else { b'a' };
                    s.push((base + f) as char);
                }
            }
        } else {
            if (self.castling_rights & CASTLE_WK) != 0 {
                s.push('K');
            }
            if (self.castling_rights & CASTLE_WQ) != 0 {
                s.push('Q');
            }
            if (self.castling_rights & CASTLE_BK) != 0 {
                s.push('k');
            }
            if (self.castling_rights & CASTLE_BQ) != 0 {
                s.push('q');
            }
        }

        s.push(' ');
        if self.ep_sq == NO_SQ {
            s.push('-');
        } else {
            s.push_str(&sq_to_str(self.ep_sq));
        }

        s.push_str(&format!(" {} {}", self.halfmove, self.fullmove));
        s
    }

    /// Mirrors colors, flips ranks, and flips side to move (for NNUE symmetry tests).
    pub fn mirror_colors(&self) -> Position {
        let mut p = Position {
            pieces: [0; 12],
            occ: [0; 2],
            mailbox: [NO_PIECE; 64],
            stm: self.stm.flip(),
            castling_rights: ((self.castling_rights & 0x03) << 2)
                | ((self.castling_rights & 0x0C) >> 2),
            castling_rooks: [NO_SQ; 4],
            castling_masks: [0x0F; 64],
            ep_sq: if self.ep_sq == NO_SQ {
                NO_SQ
            } else {
                self.ep_sq ^ 56
            },
            halfmove: self.halfmove,
            fullmove: self.fullmove,
            zobrist: 0,
            pawn_key: 0,
            non_pawn_key: [0; 2],
            minor_key: 0,
            major_key: 0,
            chess960: self.chess960,
        };

        for sq in 0..64u8 {
            let piece = self.mailbox[sq as usize];
            if piece != NO_PIECE {
                let c = piece_color(piece).flip();
                let pt = piece_type(piece);
                p.put_piece(make_piece(c, pt), sq ^ 56);
            }
        }

        let w_ksq = p.king_sq(Color::White);
        let b_ksq = p.king_sq(Color::Black);
        let mapping = [(0, 2, b_ksq), (1, 3, b_ksq), (2, 0, w_ksq), (3, 1, w_ksq)];
        p.castling_rights = 0;
        for (old_idx, new_idx, ksq) in mapping {
            if (self.castling_rights & (1 << old_idx)) != 0 && self.castling_rooks[old_idx] != NO_SQ
            {
                p.set_castle_right(new_idx, ksq, self.castling_rooks[old_idx] ^ 56);
            }
        }

        p.recompute_keys();
        p
    }

    #[inline(always)]
    fn put_piece(&mut self, piece: u8, sq: u8) {
        let bb = sq_bb(sq);
        let color = piece_color(piece).index();
        self.pieces[piece as usize] |= bb;
        self.occ[color] |= bb;
        self.mailbox[sq as usize] = piece;
    }

    #[inline(always)]
    fn remove_piece(&mut self, piece: u8, sq: u8) {
        let bb = sq_bb(sq);
        let color = piece_color(piece).index();
        self.pieces[piece as usize] ^= bb;
        self.occ[color] ^= bb;
        self.mailbox[sq as usize] = NO_PIECE;
    }

    #[inline(always)]
    fn xor_piece_keys(&mut self, piece: u8, sq: u8) {
        let key = ZOBRIST.piece[piece as usize][sq as usize];
        self.zobrist ^= key;
        match piece_type(piece) {
            PieceType::Pawn => self.pawn_key ^= key,
            PieceType::Knight | PieceType::Bishop => {
                self.non_pawn_key[piece_color(piece).index()] ^= key;
                self.minor_key ^= key;
            }
            PieceType::Rook | PieceType::Queen => {
                self.non_pawn_key[piece_color(piece).index()] ^= key;
                self.major_key ^= key;
            }
            PieceType::King => {
                self.minor_key ^= key;
                self.major_key ^= key;
            }
        }
    }

    /// Returns true if the side to move has at least one strictly legal en passant capture on `ep`.
    pub fn has_legal_ep(&self, ep: u8) -> bool {
        let us = self.stm;
        let them = us.flip();
        let candidates = pawn_attacks(them, ep) & self.piece_bb(us, PieceType::Pawn);
        if candidates == 0 {
            return false;
        }
        let cap_sq = if us == Color::White { ep - 8 } else { ep + 8 };
        let ksq = self.king_sq(us);
        let mut bb = candidates;
        while bb != 0 {
            let from = pop_lsb(&mut bb);
            let post_occ = (self.all_occ() ^ sq_bb(from) ^ sq_bb(cap_sq)) | sq_bb(ep);
            if !movegen::is_sq_attacked_ignoring(self, ksq, them, post_occ, sq_bb(cap_sq)) {
                return true;
            }
        }
        false
    }

    pub fn recompute_keys(&mut self) {
        self.zobrist = 0;
        self.pawn_key = 0;
        self.non_pawn_key = [0; 2];
        self.minor_key = 0;
        self.major_key = 0;
        for piece in 0..12u8 {
            let mut bb = self.pieces[piece as usize];
            while bb != 0 {
                let sq = pop_lsb(&mut bb);
                self.xor_piece_keys(piece, sq);
            }
        }
        self.zobrist ^= ZOBRIST.castling[self.castling_rights as usize];
        if self.ep_sq != NO_SQ {
            self.zobrist ^= ZOBRIST.ep_file[sq_file(self.ep_sq) as usize];
        }
        if self.stm == Color::Black {
            self.zobrist ^= ZOBRIST.side;
        }
    }

    #[inline(always)]
    pub fn attackers_to(&self, sq: u8, occ: u64) -> u64 {
        let w_pawns = self.pieces[0];
        let b_pawns = self.pieces[6];
        let knights = self.pieces[1] | self.pieces[7];
        let bishops = self.pieces[2] | self.pieces[8] | self.pieces[4] | self.pieces[10];
        let rooks = self.pieces[3] | self.pieces[9] | self.pieces[4] | self.pieces[10];
        let kings = self.pieces[5] | self.pieces[11];

        (pawn_attacks(Color::Black, sq) & w_pawns)
            | (pawn_attacks(Color::White, sq) & b_pawns)
            | (knight_attacks(sq) & knights)
            | (bishop_attacks(sq, occ) & bishops)
            | (rook_attacks(sq, occ) & rooks)
            | (king_attacks(sq) & kings)
    }

    #[inline(always)]
    pub fn is_sq_attacked_by(&self, sq: u8, attacker: Color, occ: u64) -> bool {
        let base = attacker.index() * 6;
        if (pawn_attacks(attacker.flip(), sq) & self.pieces[base]) != 0 {
            return true;
        }
        if (knight_attacks(sq) & self.pieces[base + 1]) != 0 {
            return true;
        }
        if (king_attacks(sq) & self.pieces[base + 5]) != 0 {
            return true;
        }
        let diag = self.pieces[base + 2] | self.pieces[base + 4];
        if diag != 0 && (bishop_attacks(sq, occ) & diag) != 0 {
            return true;
        }
        let ortho = self.pieces[base + 3] | self.pieces[base + 4];
        ortho != 0 && (rook_attacks(sq, occ) & ortho) != 0
    }

    #[inline(always)]
    pub fn in_check(&self) -> bool {
        self.is_sq_attacked_by(self.king_sq(self.stm), self.stm.flip(), self.all_occ())
    }

    pub fn make_move(&mut self, mv: Move) -> UndoState {
        let undo = UndoState {
            castling_rights: self.castling_rights,
            ep_sq: self.ep_sq,
            halfmove: self.halfmove,
            captured: NO_PIECE,
            zobrist: self.zobrist,
            pawn_key: self.pawn_key,
            non_pawn_key: self.non_pawn_key,
            minor_key: self.minor_key,
            major_key: self.major_key,
        };
        let mut undo = undo;

        let us = self.stm;
        let them = us.flip();
        let from = mv.from_sq();
        let to = mv.to_sq();

        // Remove old ep and castling from Zobrist
        if self.ep_sq != NO_SQ {
            self.zobrist ^= ZOBRIST.ep_file[sq_file(self.ep_sq) as usize];
            self.ep_sq = NO_SQ;
        }
        self.zobrist ^= ZOBRIST.castling[self.castling_rights as usize];

        self.halfmove = self.halfmove.saturating_add(1);
        if us == Color::Black {
            self.fullmove += 1;
        }

        if mv.is_castle() {
            let k_piece = make_piece(us, PieceType::King);
            let r_piece = make_piece(us, PieceType::Rook);
            let rank = if us == Color::White { 0 } else { 7 };
            let (k_dst, r_dst) = if mv.is_king_castle() {
                (make_sq(rank, 6), make_sq(rank, 5))
            } else {
                (make_sq(rank, 2), make_sq(rank, 3))
            };

            // Remove both first so Chess960 overlapping squares (e.g. king stays or swaps with rook) work cleanly.
            self.remove_piece(k_piece, from);
            self.xor_piece_keys(k_piece, from);
            self.remove_piece(r_piece, to);
            self.xor_piece_keys(r_piece, to);

            self.put_piece(k_piece, k_dst);
            self.xor_piece_keys(k_piece, k_dst);
            self.put_piece(r_piece, r_dst);
            self.xor_piece_keys(r_piece, r_dst);

            self.castling_rights &=
                self.castling_masks[from as usize] & self.castling_masks[to as usize];
            self.zobrist ^= ZOBRIST.castling[self.castling_rights as usize];
            self.zobrist ^= ZOBRIST.side;
            self.stm = them;
            return undo;
        }

        let moved = self.mailbox[from as usize];
        let moved_pt = piece_type(moved);

        if mv.is_ep() {
            let cap_sq = if us == Color::White { to - 8 } else { to + 8 };
            let cap_piece = make_piece(them, PieceType::Pawn);
            undo.captured = cap_piece;
            self.remove_piece(cap_piece, cap_sq);
            self.xor_piece_keys(cap_piece, cap_sq);
            self.halfmove = 0;
        } else if mv.is_capture() {
            let cap_piece = self.mailbox[to as usize];
            undo.captured = cap_piece;
            self.remove_piece(cap_piece, to);
            self.xor_piece_keys(cap_piece, to);
            self.halfmove = 0;
        }

        self.remove_piece(moved, from);
        self.xor_piece_keys(moved, from);

        let placed = if mv.is_promo() {
            make_piece(us, mv.promo_type())
        } else {
            moved
        };
        self.put_piece(placed, to);
        self.xor_piece_keys(placed, to);

        let double_push_ep = if moved_pt == PieceType::Pawn {
            self.halfmove = 0;
            if mv.is_double_pawn() {
                if us == Color::White {
                    from + 8
                } else {
                    from - 8
                }
            } else {
                NO_SQ
            }
        } else {
            NO_SQ
        };

        self.castling_rights &=
            self.castling_masks[from as usize] & self.castling_masks[to as usize];
        self.zobrist ^= ZOBRIST.castling[self.castling_rights as usize];
        self.zobrist ^= ZOBRIST.side;
        self.stm = them;

        if double_push_ep != NO_SQ && self.has_legal_ep(double_push_ep) {
            self.ep_sq = double_push_ep;
            self.zobrist ^= ZOBRIST.ep_file[sq_file(double_push_ep) as usize];
        }
        undo
    }

    pub fn unmake_move(&mut self, mv: Move, undo: &UndoState) {
        let us = self.stm.flip();
        let them = self.stm;
        self.stm = us;
        if us == Color::Black {
            self.fullmove -= 1;
        }
        self.castling_rights = undo.castling_rights;
        self.ep_sq = undo.ep_sq;
        self.halfmove = undo.halfmove;
        self.zobrist = undo.zobrist;
        self.pawn_key = undo.pawn_key;
        self.non_pawn_key = undo.non_pawn_key;
        self.minor_key = undo.minor_key;
        self.major_key = undo.major_key;

        let from = mv.from_sq();
        let to = mv.to_sq();

        if mv.is_castle() {
            let k_piece = make_piece(us, PieceType::King);
            let r_piece = make_piece(us, PieceType::Rook);
            let rank = if us == Color::White { 0 } else { 7 };
            let (k_dst, r_dst) = if mv.is_king_castle() {
                (make_sq(rank, 6), make_sq(rank, 5))
            } else {
                (make_sq(rank, 2), make_sq(rank, 3))
            };
            self.remove_piece(k_piece, k_dst);
            self.remove_piece(r_piece, r_dst);
            self.put_piece(k_piece, from);
            self.put_piece(r_piece, to);
            return;
        }

        let placed = self.mailbox[to as usize];
        self.remove_piece(placed, to);
        let original = if mv.is_promo() {
            make_piece(us, PieceType::Pawn)
        } else {
            placed
        };
        self.put_piece(original, from);

        if mv.is_ep() {
            let cap_sq = if us == Color::White { to - 8 } else { to + 8 };
            self.put_piece(make_piece(them, PieceType::Pawn), cap_sq);
        } else if undo.captured != NO_PIECE {
            self.put_piece(undo.captured, to);
        }
    }

    pub fn make_null_move(&mut self) -> (u8, u64) {
        let old_ep = self.ep_sq;
        let old_zobrist = self.zobrist;
        if self.ep_sq != NO_SQ {
            self.zobrist ^= ZOBRIST.ep_file[sq_file(self.ep_sq) as usize];
            self.ep_sq = NO_SQ;
        }
        self.zobrist ^= ZOBRIST.side;
        self.stm = self.stm.flip();
        (old_ep, old_zobrist)
    }

    pub fn unmake_null_move(&mut self, old_ep: u8, old_zobrist: u64) {
        self.stm = self.stm.flip();
        self.ep_sq = old_ep;
        self.zobrist = old_zobrist;
    }

    pub fn is_insufficient_material(&self) -> bool {
        let total = self.total_piece_count();
        if total > 4 {
            return false;
        }
        if total == 2 {
            return true; // K vs K
        }
        let pawns_rooks_queens = self.pieces[0]
            | self.pieces[6]
            | self.pieces[3]
            | self.pieces[9]
            | self.pieces[4]
            | self.pieces[10];
        if pawns_rooks_queens != 0 {
            return false;
        }
        if total == 3 {
            return true; // K+B vs K or K+N vs K
        }
        // total == 4 with only kings + minor pieces: draw if K+B vs K+B on same-colored squares
        let wb = self.pieces[2];
        let bb = self.pieces[8];
        if wb.count_ones() == 1 && bb.count_ones() == 1 {
            const LIGHT_SQUARES: u64 = 0x55AA_55AA_55AA_55AA;
            let w_light = (wb & LIGHT_SQUARES) != 0;
            let b_light = (bb & LIGHT_SQUARES) != 0;
            return w_light == b_light;
        }
        false
    }

    /// Parses a UCI move string (both standard and Chess960 castling formats) against legal moves.
    pub fn parse_uci_move(&self, s: &str) -> Option<Move> {
        let moves = movegen::generate_legal(self);
        for &mv in moves.as_slice() {
            if mv.to_uci(self.chess960) == s {
                return Some(mv);
            }
            // Accept both standard e1g1 and FRC e1h1 when unambiguous
            if mv.is_castle() && mv.to_uci(!self.chess960) == s {
                return Some(mv);
            }
        }
        None
    }

    pub fn ascii(&self) -> String {
        let mut out = String::new();
        out.push_str("+---+---+---+---+---+---+---+---+\n");
        for r in (0..8u8).rev() {
            out.push('|');
            for f in 0..8u8 {
                let ch = match self.mailbox[make_sq(r, f) as usize] {
                    0 => 'P',
                    1 => 'N',
                    2 => 'B',
                    3 => 'R',
                    4 => 'Q',
                    5 => 'K',
                    6 => 'p',
                    7 => 'n',
                    8 => 'b',
                    9 => 'r',
                    10 => 'q',
                    11 => 'k',
                    _ => ' ',
                };
                out.push_str(&format!(" {ch} |"));
            }
            out.push_str(&format!(" {}\n+---+---+---+---+---+---+---+---+\n", r + 1));
        }
        out.push_str("  a   b   c   d   e   f   g   h\n");
        out.push_str(&format!("FEN: {}\n", self.to_fen()));
        out.push_str(&format!("Key: {:016x}\n", self.zobrist));
        out
    }
}
