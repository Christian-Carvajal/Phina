use std::fmt;

pub const MAX_PLY: usize = 128;
pub const MAX_MOVES: usize = 256;

// Score bounds calibrated for EVAL_SCALE = 400 (~2.5x classical centipawns).
pub const SCORE_INFINITE: i32 = 32_000;
pub const SCORE_MATE: i32 = 31_000;
pub const SCORE_MATE_IN_MAX: i32 = SCORE_MATE - MAX_PLY as i32;
pub const SCORE_TB_WIN: i32 = 29_000;
pub const EVAL_MAX: i32 = 28_000;
pub const SCORE_NONE: i32 = 32_002;

#[inline(always)]
pub const fn mate_in(ply: usize) -> i32 {
    SCORE_MATE - ply as i32
}

#[inline(always)]
pub const fn mated_in(ply: usize) -> i32 {
    -SCORE_MATE + ply as i32
}

#[inline(always)]
pub const fn is_mate_score(score: i32) -> bool {
    score.abs() >= SCORE_MATE_IN_MAX
}

#[derive(Copy, Clone, Eq, PartialEq, Debug, Hash)]
#[repr(u8)]
pub enum Color {
    White = 0,
    Black = 1,
}

impl Color {
    pub const ALL: [Color; 2] = [Color::White, Color::Black];

    #[inline(always)]
    pub const fn flip(self) -> Color {
        match self {
            Color::White => Color::Black,
            Color::Black => Color::White,
        }
    }

    #[inline(always)]
    pub const fn index(self) -> usize {
        self as usize
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Debug, Hash)]
#[repr(u8)]
pub enum PieceType {
    Pawn = 0,
    Knight = 1,
    Bishop = 2,
    Rook = 3,
    Queen = 4,
    King = 5,
}

impl PieceType {
    pub const ALL: [PieceType; 6] = [
        PieceType::Pawn,
        PieceType::Knight,
        PieceType::Bishop,
        PieceType::Rook,
        PieceType::Queen,
        PieceType::King,
    ];

    #[inline(always)]
    pub const fn index(self) -> usize {
        self as usize
    }

    #[inline(always)]
    pub const fn from_u8(v: u8) -> PieceType {
        match v {
            0 => PieceType::Pawn,
            1 => PieceType::Knight,
            2 => PieceType::Bishop,
            3 => PieceType::Rook,
            4 => PieceType::Queen,
            _ => PieceType::King,
        }
    }

    #[inline(always)]
    pub const fn promo_char(self) -> char {
        match self {
            PieceType::Knight => 'n',
            PieceType::Bishop => 'b',
            PieceType::Rook => 'r',
            PieceType::Queen => 'q',
            _ => '?',
        }
    }
}

pub const NO_PIECE: u8 = 12;
pub const NO_SQ: u8 = 64;

#[inline(always)]
pub const fn make_piece(color: Color, pt: PieceType) -> u8 {
    (color as u8) * 6 + (pt as u8)
}

#[inline(always)]
pub const fn piece_color(piece: u8) -> Color {
    if piece < 6 {
        Color::White
    } else {
        Color::Black
    }
}

#[inline(always)]
pub const fn piece_type(piece: u8) -> PieceType {
    PieceType::from_u8(if piece < 6 { piece } else { piece - 6 })
}

#[inline(always)]
pub const fn make_sq(rank: u8, file: u8) -> u8 {
    (rank << 3) | file
}

#[inline(always)]
pub const fn sq_rank(sq: u8) -> u8 {
    sq >> 3
}

#[inline(always)]
pub const fn sq_file(sq: u8) -> u8 {
    sq & 7
}

#[inline(always)]
pub const fn sq_bb(sq: u8) -> u64 {
    1u64 << sq
}

#[inline(always)]
pub fn pop_lsb(bb: &mut u64) -> u8 {
    let sq = bb.trailing_zeros() as u8;
    *bb &= *bb - 1;
    sq
}

pub fn sq_to_str(sq: u8) -> String {
    let file = (b'a' + sq_file(sq)) as char;
    let rank = (b'1' + sq_rank(sq)) as char;
    format!("{file}{rank}")
}

pub fn str_to_sq(s: &str) -> Option<u8> {
    let b = s.as_bytes();
    if b.len() != 2 {
        return None;
    }
    let f = b[0].wrapping_sub(b'a');
    let r = b[1].wrapping_sub(b'1');
    if f < 8 && r < 8 {
        Some(make_sq(r, f))
    } else {
        None
    }
}

// Move flags (4 bits)
pub const FLAG_QUIET: u16 = 0;
pub const FLAG_DOUBLE_PAWN: u16 = 1;
pub const FLAG_KING_CASTLE: u16 = 2;
pub const FLAG_QUEEN_CASTLE: u16 = 3;
pub const FLAG_CAPTURE: u16 = 4;
pub const FLAG_EP: u16 = 5;
pub const FLAG_PROMO_N: u16 = 8;
pub const FLAG_PROMO_B: u16 = 9;
pub const FLAG_PROMO_R: u16 = 10;
pub const FLAG_PROMO_Q: u16 = 11;
pub const FLAG_CAP_PROMO_N: u16 = 12;
pub const FLAG_CAP_PROMO_B: u16 = 13;
pub const FLAG_CAP_PROMO_R: u16 = 14;
pub const FLAG_CAP_PROMO_Q: u16 = 15;

/// Compact 16-bit chess move.
/// Castling is encoded internally as `from = king_sq`, `to = rook_sq` for unified standard/Chess960 support.
#[derive(Copy, Clone, Eq, PartialEq, Default, Hash)]
pub struct Move(pub u16);

impl Move {
    pub const NONE: Move = Move(0);

    #[inline(always)]
    pub const fn new(from: u8, to: u8, flags: u16) -> Move {
        Move((from as u16) | ((to as u16) << 6) | (flags << 12))
    }

    #[inline(always)]
    pub const fn raw(self) -> u16 {
        self.0
    }

    #[inline(always)]
    pub const fn is_none(self) -> bool {
        self.0 == 0
    }

    #[inline(always)]
    pub const fn from_sq(self) -> u8 {
        (self.0 & 0x3F) as u8
    }

    #[inline(always)]
    pub const fn to_sq(self) -> u8 {
        ((self.0 >> 6) & 0x3F) as u8
    }

    #[inline(always)]
    pub const fn flags(self) -> u16 {
        self.0 >> 12
    }

    #[inline(always)]
    pub const fn is_capture(self) -> bool {
        (self.flags() & 4) != 0
    }

    #[inline(always)]
    pub const fn is_promo(self) -> bool {
        (self.flags() & 8) != 0
    }

    #[inline(always)]
    pub const fn is_tactical(self) -> bool {
        (self.flags() & 12) != 0
    }

    #[inline(always)]
    pub const fn is_ep(self) -> bool {
        self.flags() == FLAG_EP
    }

    #[inline(always)]
    pub const fn is_double_pawn(self) -> bool {
        self.flags() == FLAG_DOUBLE_PAWN
    }

    #[inline(always)]
    pub const fn is_castle(self) -> bool {
        let f = self.flags();
        f == FLAG_KING_CASTLE || f == FLAG_QUEEN_CASTLE
    }

    #[inline(always)]
    pub const fn is_king_castle(self) -> bool {
        self.flags() == FLAG_KING_CASTLE
    }

    #[inline(always)]
    pub const fn promo_type(self) -> PieceType {
        PieceType::from_u8(((self.flags() & 3) + 1) as u8)
    }

    pub fn to_uci(self, chess960: bool) -> String {
        if self.is_none() {
            return "0000".to_string();
        }
        let from = self.from_sq();
        let to = if self.is_castle() && !chess960 {
            let rank = sq_rank(from);
            if self.is_king_castle() {
                make_sq(rank, 6) // g1 / g8
            } else {
                make_sq(rank, 2) // c1 / c8
            }
        } else {
            self.to_sq()
        };
        let mut s = format!("{}{}", sq_to_str(from), sq_to_str(to));
        if self.is_promo() {
            s.push(self.promo_type().promo_char());
        }
        s
    }
}

impl fmt::Debug for Move {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.to_uci(false))
    }
}
