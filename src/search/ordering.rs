use crate::board::movegen::{
    generate_pseudo_legal, generate_quiet_pseudo_legal, is_legal_move, is_pseudo_legal, MoveList,
};
use crate::board::threats::Threats;
use crate::board::Position;
use crate::search::history::{ContContext, HistoryTables};
use crate::search::params::SEE_VALUE;
use crate::search::see::see_ge;
use crate::types::{piece_type, Move, PieceType, MAX_MOVES, NO_PIECE};

#[derive(Copy, Clone, Eq, PartialEq)]
enum Stage {
    TtMove,
    GenNoisy,
    GoodNoisy,
    Killer1,
    Killer2,
    Countermove,
    GenQuiets,
    Quiets,
    BadNoisy,
    Done,
}

/// 6-stage lazy move picker: tries TT move before generating moves, scores captures lazily with
/// on-demand SEE, tries killers/countermove before generating quiets, and defers losing captures.
pub struct MovePicker {
    stage: Stage,
    tt_move: Move,
    killers: [Move; 2],
    countermove: Move,
    ctx: ContContext,
    threats: Option<Threats>,
    tactical_only: bool,

    moves: [Move; MAX_MOVES],
    scores: [i32; MAX_MOVES],
    len: usize,
    cursor: usize,

    bad_noisy: [Move; 64],
    bad_len: usize,
    bad_cursor: usize,
}

impl MovePicker {
    pub fn new(
        tt_move: Move,
        killers: [Move; 2],
        countermove: Move,
        ctx: ContContext,
    ) -> MovePicker {
        MovePicker {
            stage: if tt_move.is_none() {
                Stage::GenNoisy
            } else {
                Stage::TtMove
            },
            tt_move,
            killers,
            countermove,
            ctx,
            threats: None,
            tactical_only: false,
            moves: [Move::NONE; MAX_MOVES],
            scores: [0; MAX_MOVES],
            len: 0,
            cursor: 0,
            bad_noisy: [Move::NONE; 64],
            bad_len: 0,
            bad_cursor: 0,
        }
    }

    pub fn new_qsearch(tt_move: Move, in_check: bool) -> MovePicker {
        let valid_tt = !tt_move.is_none() && (in_check || tt_move.is_tactical());
        MovePicker {
            stage: if valid_tt {
                Stage::TtMove
            } else {
                Stage::GenNoisy
            },
            tt_move: if valid_tt { tt_move } else { Move::NONE },
            killers: [Move::NONE; 2],
            countermove: Move::NONE,
            ctx: ContContext::default(),
            threats: None,
            tactical_only: !in_check,
            moves: [Move::NONE; MAX_MOVES],
            scores: [0; MAX_MOVES],
            len: 0,
            cursor: 0,
            bad_noisy: [Move::NONE; 64],
            bad_len: 0,
            bad_cursor: 0,
        }
    }

    #[inline(always)]
    pub fn get_threats(&mut self, pos: &Position) -> Threats {
        *self.threats.get_or_insert_with(|| Threats::compute(pos))
    }

    #[inline(always)]
    fn pop_best(&mut self) -> Option<(Move, i32)> {
        if self.cursor >= self.len {
            return None;
        }
        let mut best_idx = self.cursor;
        let mut best_score = self.scores[best_idx];
        for (i, &sc) in self
            .scores
            .iter()
            .enumerate()
            .take(self.len)
            .skip(self.cursor + 1)
        {
            if sc > best_score {
                best_score = sc;
                best_idx = i;
            }
        }
        if best_idx != self.cursor {
            self.moves.swap(self.cursor, best_idx);
            self.scores.swap(self.cursor, best_idx);
        }
        let res = (self.moves[self.cursor], self.scores[self.cursor]);
        self.cursor += 1;
        Some(res)
    }

    /// Yields the next strictly legal move and its heuristic ordering score.
    pub fn pick_next(&mut self, pos: &Position, hist: &HistoryTables) -> Option<(Move, i32)> {
        loop {
            match self.stage {
                Stage::TtMove => {
                    self.stage = Stage::GenNoisy;
                    let mv = self.tt_move;
                    if is_pseudo_legal(pos, mv) && is_legal_move(pos, mv) {
                        return Some((mv, 10_000_000));
                    }
                }

                Stage::GenNoisy => {
                    let mut list = MoveList::new();
                    generate_pseudo_legal(pos, &mut list, true);
                    self.len = 0;
                    self.cursor = 0;
                    for &mv in list.as_slice() {
                        if mv == self.tt_move {
                            continue;
                        }
                        let moved = pos.piece_at(mv.from_sq());
                        let cap_pt = if mv.is_ep() {
                            PieceType::Pawn
                        } else {
                            let c = pos.piece_at(mv.to_sq());
                            if c == NO_PIECE {
                                PieceType::Pawn
                            } else {
                                piece_type(c)
                            }
                        };
                        let mvv = SEE_VALUE[cap_pt.index()] * 16
                            - SEE_VALUE[piece_type(moved).index()]
                            + if mv.is_promo() {
                                SEE_VALUE[mv.promo_type().index()] * 8
                            } else {
                                0
                            };
                        let ch = hist.capture_score(moved, mv.to_sq(), cap_pt);
                        self.moves[self.len] = mv;
                        self.scores[self.len] = mvv + ch;
                        self.len += 1;
                    }
                    self.stage = Stage::GoodNoisy;
                }

                Stage::GoodNoisy => {
                    while let Some((mv, sc)) = self.pop_best() {
                        if !is_legal_move(pos, mv) {
                            continue;
                        }
                        if self.tactical_only {
                            return Some((mv, sc));
                        }
                        if see_ge(pos, mv, 0) {
                            return Some((mv, 2_000_000 + sc));
                        } else if self.bad_len < self.bad_noisy.len() {
                            self.bad_noisy[self.bad_len] = mv;
                            self.bad_len += 1;
                        }
                    }
                    self.stage = if self.tactical_only {
                        Stage::Done
                    } else {
                        Stage::Killer1
                    };
                }

                Stage::Killer1 => {
                    self.stage = Stage::Killer2;
                    let mv = self.killers[0];
                    if !mv.is_none()
                        && mv != self.tt_move
                        && !mv.is_tactical()
                        && is_pseudo_legal(pos, mv)
                        && is_legal_move(pos, mv)
                    {
                        return Some((mv, 1_000_000));
                    }
                }

                Stage::Killer2 => {
                    self.stage = Stage::Countermove;
                    let mv = self.killers[1];
                    if !mv.is_none()
                        && mv != self.tt_move
                        && mv != self.killers[0]
                        && !mv.is_tactical()
                        && is_pseudo_legal(pos, mv)
                        && is_legal_move(pos, mv)
                    {
                        return Some((mv, 900_000));
                    }
                }

                Stage::Countermove => {
                    self.stage = Stage::GenQuiets;
                    let mv = self.countermove;
                    if !mv.is_none()
                        && mv != self.tt_move
                        && mv != self.killers[0]
                        && mv != self.killers[1]
                        && !mv.is_tactical()
                        && is_pseudo_legal(pos, mv)
                        && is_legal_move(pos, mv)
                    {
                        return Some((mv, 800_000));
                    }
                }

                Stage::GenQuiets => {
                    let threats = *self.threats.get_or_insert_with(|| Threats::compute(pos));
                    let mut list = MoveList::new();
                    generate_quiet_pseudo_legal(pos, &mut list);
                    self.len = 0;
                    self.cursor = 0;
                    for &mv in list.as_slice() {
                        if mv == self.tt_move
                            || mv == self.killers[0]
                            || mv == self.killers[1]
                            || mv == self.countermove
                        {
                            continue;
                        }
                        let moved = pos.piece_at(mv.from_sq());
                        let sc = hist.quiet_score(pos, mv, moved, &threats, &self.ctx);
                        self.moves[self.len] = mv;
                        self.scores[self.len] = sc;
                        self.len += 1;
                    }
                    self.stage = Stage::Quiets;
                }

                Stage::Quiets => {
                    while let Some((mv, sc)) = self.pop_best() {
                        if is_legal_move(pos, mv) {
                            return Some((mv, sc));
                        }
                    }
                    self.stage = Stage::BadNoisy;
                }

                Stage::BadNoisy => {
                    if self.bad_cursor < self.bad_len {
                        let mv = self.bad_noisy[self.bad_cursor];
                        self.bad_cursor += 1;
                        return Some((mv, -2_000_000));
                    }
                    self.stage = Stage::Done;
                }

                Stage::Done => return None,
            }
        }
    }
}
