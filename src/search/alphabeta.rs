use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use crate::board::cuckoo::has_upcoming_repetition;
use crate::board::movegen::{generate_legal, generate_pseudo_legal, is_legal_move, MoveList};
use crate::board::Position;
use crate::nnue::{evaluate_scalar, EvaluatorState, Network};
use crate::search::history::{ContContext, HistoryTables};
use crate::search::ordering::MovePicker;
use crate::search::params::{
    lmp_limit, lmr_milliply, FUTILITY_BASE, FUTILITY_MAX_DEPTH, FUTILITY_PER_DEPTH,
    HIST_PRUNE_MARGIN, HIST_PRUNE_MAX_DEPTH, IIR_MIN_DEPTH, NMP_EVAL_DIVISOR, NMP_MIN_DEPTH,
    NMP_VERIFY_DEPTH, PROBCUT_IMPROVING_BONUS, PROBCUT_MARGIN, PROBCUT_MIN_DEPTH, QS_DELTA_BASE,
    QS_PIECE_VALUE, RAZOR_BASE, RAZOR_MAX_DEPTH, RAZOR_PER_DEPTH, RFP_IMPROVING_BONUS, RFP_MARGIN,
    RFP_MAX_DEPTH, RFP_TTPV_BONUS, SEE_NOISY_MARGIN, SEE_QUIET_MARGIN, SE_DOUBLE_MARGIN,
    SE_MARGIN_MULT, SE_MAX_DOUBLE_EXT, SE_MIN_DEPTH,
};
use crate::search::see::see_ge;
use crate::search::tt::{TTBound, TranspositionTable};
use crate::time::TimeManager;
use crate::types::{
    is_mate_score, mate_in, mated_in, piece_type, Move, PieceType, EVAL_MAX, MAX_MOVES, MAX_PLY,
    NO_PIECE, SCORE_INFINITE, SCORE_MATE_IN_MAX, SCORE_NONE,
};

pub struct SearchWorker {
    pub thread_id: usize,
    pub tt: Arc<TranspositionTable>,
    pub net: Arc<Network>,
    pub stop: Arc<AtomicBool>,
    pub global_nodes: Arc<AtomicU64>,
    pub eval_state: EvaluatorState,
    pub hist: HistoryTables,
    pub time: TimeManager,

    pub local_nodes: u64,
    pub seldepth: usize,
    pub nmp_min_ply: usize,
    pub pv_table: [[Move; MAX_PLY]; MAX_PLY],
    pub pv_len: [usize; MAX_PLY],
    pub eval_stack: [i32; MAX_PLY + 4],
    pub move_stack: [Option<(u8, u8)>; MAX_PLY + 4],
    pub excluded: [Move; MAX_PLY + 4],
    pub double_ext: [u8; MAX_PLY + 4],
    pub reduction_stack: [i32; MAX_PLY + 4],
    pub rep_stack: Vec<u64>,
    pub root_move_nodes: [u64; 4096],
    pub root_searchmoves: Vec<Move>,
    pub root_excluded: Vec<Move>,

    /// Optional audit flag: asserts incremental NNUE == fresh scalar NNUE at every evaluated node.
    pub audit_nnue_parity: bool,
    pub audit_evals: u64,
    pub audit_diffs: u64,
}

impl SearchWorker {
    #[allow(clippy::too_many_arguments)]
    pub fn with_state(
        thread_id: usize,
        tt: Arc<TranspositionTable>,
        net: Arc<Network>,
        stop: Arc<AtomicBool>,
        global_nodes: Arc<AtomicU64>,
        time: TimeManager,
        game_history: &[u64],
        eval_state: EvaluatorState,
        hist: HistoryTables,
    ) -> SearchWorker {
        let mut rep_stack = Vec::with_capacity(game_history.len() + MAX_PLY + 8);
        rep_stack.extend_from_slice(game_history);
        SearchWorker {
            thread_id,
            tt,
            net,
            stop,
            global_nodes,
            eval_state,
            hist,
            time,
            local_nodes: 0,
            seldepth: 0,
            nmp_min_ply: 0,
            pv_table: [[Move::NONE; MAX_PLY]; MAX_PLY],
            pv_len: [0; MAX_PLY],
            eval_stack: [SCORE_NONE; MAX_PLY + 4],
            move_stack: [None; MAX_PLY + 4],
            excluded: [Move::NONE; MAX_PLY + 4],
            double_ext: [0; MAX_PLY + 4],
            reduction_stack: [0; MAX_PLY + 4],
            rep_stack,
            root_move_nodes: [0; 4096],
            root_searchmoves: Vec::new(),
            root_excluded: Vec::new(),
            audit_nnue_parity: false,
            audit_evals: 0,
            audit_diffs: 0,
        }
    }

    pub fn into_state(self) -> (EvaluatorState, HistoryTables) {
        (self.eval_state, self.hist)
    }

    pub fn new(
        thread_id: usize,
        tt: Arc<TranspositionTable>,
        net: Arc<Network>,
        stop: Arc<AtomicBool>,
        global_nodes: Arc<AtomicU64>,
        time: TimeManager,
        game_history: &[u64],
    ) -> SearchWorker {
        Self::with_state(
            thread_id,
            tt,
            net,
            stop,
            global_nodes,
            time,
            game_history,
            EvaluatorState::new(),
            HistoryTables::new(),
        )
    }

    #[inline(always)]
    fn should_stop(&mut self) -> bool {
        if (self.local_nodes & 1023) == 0 {
            if self.stop.load(Ordering::Relaxed) {
                return true;
            }
            if self.thread_id == 0 {
                if self.time.hard_expired() {
                    self.stop.store(true, Ordering::Relaxed);
                    return true;
                }
                if self.time.max_nodes != u64::MAX
                    && self.global_nodes.load(Ordering::Relaxed) >= self.time.max_nodes
                {
                    self.stop.store(true, Ordering::Relaxed);
                    return true;
                }
            }
        }
        false
    }

    #[inline(always)]
    fn bump_node(&mut self) {
        self.local_nodes += 1;
        if (self.local_nodes & 1023) == 0 {
            self.global_nodes.fetch_add(1024, Ordering::Relaxed);
        }
    }

    pub fn flush_nodes(&mut self) {
        let rem = self.local_nodes & 1023;
        if rem > 0 {
            self.global_nodes.fetch_add(rem, Ordering::Relaxed);
        }
    }

    #[inline(always)]
    fn draw_score(&self) -> i32 {
        1 - ((self.local_nodes & 2) as i32)
    }

    #[inline(always)]
    fn evaluate_pos(&mut self, pos: &Position, acc_ply: usize) -> i32 {
        let raw = self.eval_state.evaluate_raw(pos, acc_ply, &self.net);
        if self.audit_nnue_parity {
            self.audit_evals += 1;
            let fresh = evaluate_scalar(pos, &self.net.data);
            if raw != fresh {
                self.audit_diffs += 1;
            }
        }
        // Smooth material phase scaling + 50-move rule damping
        let phase_scaled = (raw * (820 + 4 * pos.material_phase())) / 1024;
        let scaled = if pos.halfmove > 20 {
            (phase_scaled * (200 - pos.halfmove as i32)) / 200
        } else {
            phase_scaled
        };
        scaled.clamp(-EVAL_MAX, EVAL_MAX)
    }

    fn is_repetition(&self, pos: &Position, ply: usize) -> bool {
        let len = self.rep_stack.len();
        let max_dist = (pos.halfmove as usize).min(len.saturating_sub(1));
        if max_dist < 4 {
            return false;
        }
        let target = pos.zobrist;
        let mut count = 0;
        let mut dist = 2usize;
        while dist <= max_dist {
            if self.rep_stack[len - 1 - dist] == target {
                if dist <= ply {
                    return true;
                }
                count += 1;
                if count >= 2 {
                    return true;
                }
            }
            dist += 2;
        }
        false
    }

    #[allow(clippy::too_many_arguments)]
    pub fn alphabeta(
        &mut self,
        pos: &mut Position,
        mut depth: i32,
        mut alpha: i32,
        beta: i32,
        ply: usize,
        acc_ply: usize,
        is_pv: bool,
        cut_node: bool,
    ) -> i32 {
        if ply < MAX_PLY {
            self.pv_len[ply] = 0;
        }
        if ply > self.seldepth {
            self.seldepth = ply;
        }

        let is_root = ply == 0;
        if !is_root && self.should_stop() {
            return 0;
        }

        let in_check = pos.in_check();
        if in_check && ply < MAX_PLY - 2 {
            depth += 1;
        }

        if depth <= 0 {
            return self.qsearch(pos, alpha, beta, ply, acc_ply, is_pv);
        }

        self.bump_node();

        if !is_root {
            if pos.halfmove >= 100 {
                if in_check && generate_legal(pos).is_empty() {
                    return mated_in(ply);
                }
                return self.draw_score();
            }
            if pos.is_insufficient_material() || self.is_repetition(pos, ply) {
                return self.draw_score();
            }
            if ply >= MAX_PLY - 1 {
                return self.evaluate_pos(pos, acc_ply);
            }

            // Mate distance pruning
            let r_alpha = alpha.max(mated_in(ply));
            let r_beta = beta.min(mate_in(ply + 1));
            if r_alpha >= r_beta {
                return r_alpha;
            }

            // Upcoming repetition detection (Cuckoo table)
            if alpha < 0 && has_upcoming_repetition(pos, &self.rep_stack, ply) {
                alpha = self.draw_score();
                if alpha >= beta {
                    return alpha;
                }
            }
        }

        let excluded_mv = self.excluded[ply];
        let tt_hit = if excluded_mv.is_none() {
            self.tt.probe(pos.zobrist, ply)
        } else {
            None
        };

        let tt_move = tt_hit.map_or(Move::NONE, |e| e.mv);
        let tt_pv = is_pv || tt_hit.is_some_and(|e| e.was_pv);
        let tt_capture = !tt_move.is_none() && tt_move.is_tactical();

        if let Some(hit) = tt_hit {
            if !is_pv && hit.depth >= depth && hit.score != SCORE_NONE {
                match hit.bound {
                    TTBound::Exact => return hit.score,
                    TTBound::Lower if hit.score >= beta => return hit.score,
                    TTBound::Upper if hit.score <= alpha => return hit.score,
                    _ => {}
                }
            }
        }

        // Static evaluation + correction history
        let raw_eval = if in_check {
            SCORE_NONE
        } else if let Some(hit) = tt_hit {
            if hit.static_eval != SCORE_NONE {
                hit.static_eval
            } else {
                self.evaluate_pos(pos, acc_ply)
            }
        } else {
            self.evaluate_pos(pos, acc_ply)
        };

        let ctx = ContContext {
            prev1: self.move_stack[ply],
            prev2: if ply >= 1 {
                self.move_stack[ply - 1]
            } else {
                None
            },
            prev4: if ply >= 3 {
                self.move_stack[ply - 3]
            } else {
                None
            },
            prev6: if ply >= 5 {
                self.move_stack[ply - 5]
            } else {
                None
            },
        };

        let static_eval = if raw_eval == SCORE_NONE {
            SCORE_NONE
        } else {
            (raw_eval + self.hist.eval_correction(pos, &ctx)).clamp(-EVAL_MAX, EVAL_MAX)
        };

        let mut eval = static_eval;
        if let Some(hit) = tt_hit {
            if static_eval != SCORE_NONE && hit.score != SCORE_NONE {
                let use_tt = match hit.bound {
                    TTBound::Exact => true,
                    TTBound::Lower => hit.score > eval,
                    TTBound::Upper => hit.score < eval,
                    TTBound::None => false,
                };
                if use_tt {
                    eval = hit.score;
                }
            }
        }

        self.eval_stack[ply] = static_eval;
        let improving = if in_check {
            false
        } else if ply >= 2 && self.eval_stack[ply - 2] != SCORE_NONE {
            static_eval > self.eval_stack[ply - 2]
        } else if ply >= 4 && self.eval_stack[ply - 4] != SCORE_NONE {
            static_eval > self.eval_stack[ply - 4]
        } else {
            false
        };

        // Hindsight reduction adjustment when parent was heavily reduced and static eval stays poor
        if !is_root
            && !is_pv
            && !in_check
            && ply >= 1
            && self.reduction_stack[ply - 1] >= 3
            && self.eval_stack[ply - 1] != SCORE_NONE
            && static_eval + self.eval_stack[ply - 1] > 180
        {
            depth -= 1;
            if depth <= 0 {
                return self.qsearch(pos, alpha, beta, ply, acc_ply, is_pv);
            }
        }

        // Whole-node pruning (non-PV, not in check, not in singular search)
        if !is_pv && !in_check && excluded_mv.is_none() {
            // Reverse Futility Pruning
            if depth <= RFP_MAX_DEPTH {
                let margin = RFP_MARGIN * depth - if improving { RFP_IMPROVING_BONUS } else { 0 }
                    + if tt_pv { RFP_TTPV_BONUS } else { 0 };
                if eval - margin >= beta && !is_mate_score(eval) {
                    return eval;
                }
            }

            // Razoring
            if depth <= RAZOR_MAX_DEPTH
                && static_eval + RAZOR_BASE + RAZOR_PER_DEPTH * depth <= alpha
            {
                let q = self.qsearch(pos, alpha, alpha + 1, ply, acc_ply, false);
                if q <= alpha {
                    return q;
                }
            }

            // Null Move Pruning with high-depth verification search
            if depth >= NMP_MIN_DEPTH
                && ply >= self.nmp_min_ply
                && eval >= beta
                && static_eval >= beta
                && pos.has_non_pawn_material(pos.stm)
                && self.move_stack[ply].is_some()
            {
                let r = 3 + depth / 3 + ((eval - beta) / NMP_EVAL_DIVISOR).clamp(0, 3);
                let (old_ep, old_z) = pos.make_null_move();
                self.tt.prefetch(pos.zobrist);
                self.move_stack[ply + 1] = None;
                self.reduction_stack[ply] = 0;
                self.rep_stack.push(pos.zobrist);
                let score = -self.alphabeta(
                    pos,
                    depth - 1 - r,
                    -beta,
                    -beta + 1,
                    ply + 1,
                    acc_ply,
                    false,
                    !cut_node,
                );
                self.rep_stack.pop();
                pos.unmake_null_move(old_ep, old_z);

                if self.stop.load(Ordering::Relaxed) {
                    return 0;
                }
                if score >= beta {
                    let verified_score = if is_mate_score(score) { beta } else { score };
                    if depth < NMP_VERIFY_DEPTH || self.nmp_min_ply > 0 {
                        return verified_score;
                    }
                    // High-depth verification search to guard against endgame zugzwang
                    let v_depth = (depth - 1 - r).max(1);
                    self.nmp_min_ply = ply + (3 * v_depth as usize) / 4;
                    let v_score =
                        self.alphabeta(pos, v_depth, beta - 1, beta, ply, acc_ply, false, false);
                    self.nmp_min_ply = 0;
                    if self.stop.load(Ordering::Relaxed) {
                        return 0;
                    }
                    if v_score >= beta {
                        return verified_score;
                    }
                }
            }

            // ProbCut: reduced-depth tactical cutoff
            if depth >= PROBCUT_MIN_DEPTH && !is_mate_score(beta) {
                let pb_beta = (beta + PROBCUT_MARGIN
                    - if improving {
                        PROBCUT_IMPROVING_BONUS
                    } else {
                        0
                    })
                .min(SCORE_MATE_IN_MAX - 1);
                let pb_depth = depth - 4;

                if let Some(hit) = tt_hit {
                    if hit.depth >= pb_depth
                        && hit.score >= pb_beta
                        && matches!(hit.bound, TTBound::Lower | TTBound::Exact)
                    {
                        return hit.score;
                    }
                }

                let see_thresh = ((pb_beta - static_eval) * 100 / 260).max(0);
                let mut noisy = MoveList::new();
                generate_pseudo_legal(pos, &mut noisy, true);
                for &mv in noisy.as_slice() {
                    if !is_legal_move(pos, mv) || !see_ge(pos, mv, see_thresh) {
                        continue;
                    }
                    let moved_piece = pos.piece_at(mv.from_sq());
                    let undo = pos.make_move(mv);
                    self.tt.prefetch(pos.zobrist);
                    self.eval_state
                        .push_move(acc_ply, mv, moved_piece, undo.captured);
                    self.move_stack[ply + 1] = Some((moved_piece, mv.to_sq()));
                    self.reduction_stack[ply] = 0;
                    self.rep_stack.push(pos.zobrist);

                    let mut pb_score =
                        -self.qsearch(pos, -pb_beta, -pb_beta + 1, ply + 1, acc_ply + 1, false);
                    if pb_score >= pb_beta && pb_depth > 0 {
                        pb_score = -self.alphabeta(
                            pos,
                            pb_depth,
                            -pb_beta,
                            -pb_beta + 1,
                            ply + 1,
                            acc_ply + 1,
                            false,
                            !cut_node,
                        );
                    }

                    self.rep_stack.pop();
                    pos.unmake_move(mv, &undo);

                    if self.stop.load(Ordering::Relaxed) {
                        return 0;
                    }
                    if pb_score >= pb_beta {
                        self.tt.store(
                            pos.zobrist,
                            mv,
                            pb_score,
                            raw_eval,
                            pb_depth + 1,
                            TTBound::Lower,
                            tt_pv,
                            ply,
                        );
                        return pb_score;
                    }
                }
            }
        }

        // Internal Iterative Reduction (missing or very shallow TT move)
        if excluded_mv.is_none()
            && ((depth >= IIR_MIN_DEPTH && tt_move.is_none())
                || (depth >= 7 && tt_hit.is_some_and(|h| h.depth < depth - 3)))
        {
            depth -= 1;
        }

        let killers = self.hist.killers[ply];
        let countermove = self.hist.get_countermove(ctx.prev1);
        let mut picker = MovePicker::new(tt_move, killers, countermove, ctx);

        let orig_alpha = alpha;
        let mut best_score = -SCORE_INFINITE;
        let mut best_move = Move::NONE;
        let mut legal_moves_seen = 0usize;
        let mut moves_searched = 0usize;

        let mut quiets_tried = [(Move::NONE, 0u8); MAX_MOVES];
        let mut n_quiets = 0usize;
        let mut caps_tried = [(Move::NONE, 0u8, PieceType::Pawn); MAX_MOVES];
        let mut n_caps = 0usize;

        while let Some((mv, move_score)) = picker.pick_next(pos, &self.hist) {
            legal_moves_seen += 1;
            if mv == excluded_mv {
                continue;
            }
            if is_root {
                if !self.root_searchmoves.is_empty() && !self.root_searchmoves.contains(&mv) {
                    continue;
                }
                if !self.root_excluded.is_empty() && self.root_excluded.contains(&mv) {
                    continue;
                }
            }

            let is_quiet = !mv.is_tactical();
            let moved_piece = pos.piece_at(mv.from_sq());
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
            let is_killer_or_cm = is_quiet && move_score >= 800_000;
            let quiet_hist = if is_quiet {
                if is_killer_or_cm {
                    let th = picker.get_threats(pos);
                    self.hist.quiet_score(pos, mv, moved_piece, &th, &ctx)
                } else {
                    move_score
                }
            } else {
                0
            };

            // Move-loop pruning (non-root, non-losing)
            if !is_root && best_score > -SCORE_INFINITE + 2000 {
                if is_quiet {
                    // Late Move Pruning
                    if !is_pv
                        && !in_check
                        && depth <= 6
                        && moves_searched >= lmp_limit(depth, improving)
                    {
                        continue;
                    }
                    // History Leaf Pruning
                    if !is_pv
                        && !in_check
                        && !is_killer_or_cm
                        && depth <= HIST_PRUNE_MAX_DEPTH
                        && moves_searched >= 2
                        && quiet_hist < HIST_PRUNE_MARGIN * depth
                    {
                        continue;
                    }
                    // Futility Pruning
                    if !is_pv
                        && !in_check
                        && depth <= FUTILITY_MAX_DEPTH
                        && static_eval + FUTILITY_BASE + FUTILITY_PER_DEPTH * depth <= alpha
                    {
                        continue;
                    }
                    // Quiet SEE pruning
                    if depth <= 6 && !see_ge(pos, mv, SEE_QUIET_MARGIN * depth) {
                        continue;
                    }
                } else if depth <= 5
                    && moves_searched > 0
                    && !see_ge(pos, mv, SEE_NOISY_MARGIN * depth * depth)
                {
                    continue;
                }
            }

            // Singular, Double, Multi-Cut & Negative Extensions
            let mut extension = 0i32;
            if !is_root
                && depth >= SE_MIN_DEPTH
                && mv == tt_move
                && excluded_mv.is_none()
                && ply * 2 < MAX_PLY
            {
                if let Some(hit) = tt_hit {
                    if hit.depth >= depth - 3
                        && matches!(hit.bound, TTBound::Lower | TTBound::Exact)
                        && !is_mate_score(hit.score)
                    {
                        let s_beta = (hit.score - SE_MARGIN_MULT * depth).max(-EVAL_MAX);
                        let s_depth = (depth - 1) / 2;
                        self.excluded[ply] = mv;
                        let s_score = self.alphabeta(
                            pos,
                            s_depth,
                            s_beta - 1,
                            s_beta,
                            ply,
                            acc_ply,
                            false,
                            cut_node,
                        );
                        self.excluded[ply] = Move::NONE;
                        if s_score < s_beta {
                            extension = 1;
                            if !is_pv
                                && s_score < s_beta - SE_DOUBLE_MARGIN
                                && self.double_ext[ply] < SE_MAX_DOUBLE_EXT
                            {
                                extension = 2;
                            }
                        } else if s_beta >= beta {
                            return s_beta; // Multi-cut
                        } else if hit.score >= beta || cut_node {
                            extension = -1; // Negative extension
                        }
                    }
                }
            }

            self.double_ext[ply + 1] = self.double_ext[ply] + u8::from(extension == 2);

            let nodes_before = self.local_nodes;
            let undo = pos.make_move(mv);
            self.tt.prefetch(pos.zobrist);
            self.eval_state
                .push_move(acc_ply, mv, moved_piece, undo.captured);
            self.move_stack[ply + 1] = Some((moved_piece, mv.to_sq()));
            self.rep_stack.push(pos.zobrist);

            let new_depth = (depth - 1 + extension).max(0);

            let mut score;
            if moves_searched == 0 {
                self.reduction_stack[ply] = 0;
                score = -self.alphabeta(
                    pos,
                    new_depth,
                    -beta,
                    -alpha,
                    ply + 1,
                    acc_ply + 1,
                    is_pv,
                    false,
                );
            } else {
                // Milliply (1024-scale) Late Move Reductions (quiets + non-PV noisy moves)
                let mut r_plies = 0i32;
                let can_lmr =
                    depth >= 2 && (moves_searched >= 2 || (!is_pv && moves_searched >= 1));
                if can_lmr && (is_quiet || !tt_pv) {
                    let mut r = lmr_milliply(depth, moves_searched);
                    if !tt_pv {
                        r += 1024;
                    }
                    if cut_node {
                        r += 1024;
                    }
                    if !improving {
                        r += 900;
                    }
                    if tt_capture {
                        r += 900;
                    }
                    if in_check {
                        r -= 1024;
                    }
                    if pos.in_check() {
                        r -= 950;
                    }
                    if is_quiet {
                        if is_killer_or_cm {
                            r -= 1024;
                        } else {
                            r -= ((quiet_hist * 1024) / 6144).clamp(-2048, 2048);
                        }
                    } else {
                        let ch = self.hist.capture_score(moved_piece, mv.to_sq(), cap_pt);
                        r = (r / 2) - ((ch * 1024) / 8192).clamp(-1536, 1536);
                    }
                    r_plies = (r / 1024).clamp(0, (new_depth - 1).max(0));
                }

                // Reduced zero-window search
                self.reduction_stack[ply] = r_plies;
                score = -self.alphabeta(
                    pos,
                    new_depth - r_plies,
                    -alpha - 1,
                    -alpha,
                    ply + 1,
                    acc_ply + 1,
                    false,
                    true,
                );

                // Deeper / shallower LMR full re-search if reduced search beat alpha
                if score > alpha && r_plies > 0 {
                    let do_deeper = score > best_score + 80 + 4 * new_depth;
                    let do_shallower = score < best_score + new_depth;
                    let research_depth =
                        (new_depth + i32::from(do_deeper) - i32::from(do_shallower)).max(0);
                    self.reduction_stack[ply] = 0;
                    score = -self.alphabeta(
                        pos,
                        research_depth,
                        -alpha - 1,
                        -alpha,
                        ply + 1,
                        acc_ply + 1,
                        false,
                        !cut_node,
                    );
                }

                // Full PV re-search if zero-window beat alpha inside PV node
                if score > alpha && is_pv {
                    self.reduction_stack[ply] = 0;
                    score = -self.alphabeta(
                        pos,
                        new_depth,
                        -beta,
                        -alpha,
                        ply + 1,
                        acc_ply + 1,
                        true,
                        false,
                    );
                }
            }

            self.rep_stack.pop();
            pos.unmake_move(mv, &undo);

            if is_root {
                let idx = (mv.raw() & 0x0FFF) as usize;
                self.root_move_nodes[idx] += self.local_nodes - nodes_before;
            }

            if self.stop.load(Ordering::Relaxed) {
                return 0;
            }

            moves_searched += 1;

            if score > best_score {
                best_score = score;
                best_move = mv;

                if score > alpha {
                    alpha = score;
                    if is_pv && ply < MAX_PLY {
                        self.pv_table[ply][0] = mv;
                        let child_len = if ply + 1 < MAX_PLY {
                            self.pv_len[ply + 1].min(MAX_PLY - ply - 1)
                        } else {
                            0
                        };
                        for k in 0..child_len {
                            self.pv_table[ply][k + 1] = self.pv_table[ply + 1][k];
                        }
                        self.pv_len[ply] = child_len + 1;
                    }

                    if score >= beta {
                        let bonus = (16 * depth * depth + 32 * depth).min(2400);
                        if is_quiet {
                            let th = picker.get_threats(pos);
                            self.hist.add_killer(ply, mv);
                            self.hist.set_countermove(ctx.prev1, mv);
                            self.hist
                                .update_quiet(pos, mv, moved_piece, &th, &ctx, bonus);
                            for &(qm, qp) in &quiets_tried[..n_quiets] {
                                self.hist.update_quiet(pos, qm, qp, &th, &ctx, -bonus);
                            }
                        } else {
                            self.hist
                                .update_capture(moved_piece, mv.to_sq(), cap_pt, bonus);
                        }
                        for &(cm, cp, cpt) in &caps_tried[..n_caps] {
                            self.hist.update_capture(cp, cm.to_sq(), cpt, -bonus);
                        }
                        break;
                    }
                }
            }

            if is_quiet {
                if n_quiets < MAX_MOVES {
                    quiets_tried[n_quiets] = (mv, moved_piece);
                    n_quiets += 1;
                }
            } else if n_caps < MAX_MOVES {
                caps_tried[n_caps] = (mv, moved_piece, cap_pt);
                n_caps += 1;
            }
        }

        if legal_moves_seen == 0 {
            return if !excluded_mv.is_none() {
                alpha
            } else if in_check {
                mated_in(ply)
            } else {
                0
            };
        }
        if moves_searched == 0 && !excluded_mv.is_none() {
            return alpha;
        }

        if excluded_mv.is_none() {
            let bound = if best_score >= beta {
                TTBound::Lower
            } else if best_score > orig_alpha {
                TTBound::Exact
            } else {
                TTBound::Upper
            };

            if !in_check
                && !is_mate_score(best_score)
                && (best_move.is_none() || !best_move.is_tactical())
                && static_eval != SCORE_NONE
                && ((bound == TTBound::Exact)
                    || (bound == TTBound::Lower && best_score > static_eval)
                    || (bound == TTBound::Upper && best_score < static_eval))
            {
                let diff = (best_score - static_eval).clamp(-512, 512);
                self.hist.update_correction(pos, &ctx, diff, depth);
            }

            self.tt.store(
                pos.zobrist,
                best_move,
                best_score,
                raw_eval,
                depth,
                bound,
                tt_pv,
                ply,
            );
        }

        best_score
    }

    pub fn qsearch(
        &mut self,
        pos: &mut Position,
        mut alpha: i32,
        beta: i32,
        ply: usize,
        acc_ply: usize,
        is_pv: bool,
    ) -> i32 {
        if ply > self.seldepth {
            self.seldepth = ply;
        }
        if self.should_stop() {
            return 0;
        }
        self.bump_node();

        let in_check = pos.in_check();
        if pos.halfmove >= 100 {
            if in_check && generate_legal(pos).is_empty() {
                return mated_in(ply);
            }
            return self.draw_score();
        }
        if pos.is_insufficient_material() || self.is_repetition(pos, ply) {
            return self.draw_score();
        }
        if ply >= MAX_PLY - 1 {
            return if in_check {
                0
            } else {
                self.evaluate_pos(pos, acc_ply)
            };
        }

        let tt_hit = self.tt.probe(pos.zobrist, ply);
        let tt_move = tt_hit.map_or(Move::NONE, |e| e.mv);
        let tt_pv = is_pv || tt_hit.is_some_and(|e| e.was_pv);

        if let Some(hit) = tt_hit {
            if !is_pv && hit.score != SCORE_NONE {
                match hit.bound {
                    TTBound::Exact => return hit.score,
                    TTBound::Lower if hit.score >= beta => return hit.score,
                    TTBound::Upper if hit.score <= alpha => return hit.score,
                    _ => {}
                }
            }
        }

        let mut best_score;
        let mut raw_eval = SCORE_NONE;

        if in_check {
            best_score = -SCORE_INFINITE;
        } else {
            raw_eval = if let Some(hit) = tt_hit {
                if hit.static_eval != SCORE_NONE {
                    hit.static_eval
                } else {
                    self.evaluate_pos(pos, acc_ply)
                }
            } else {
                self.evaluate_pos(pos, acc_ply)
            };

            let q_ctx = ContContext {
                prev1: self.move_stack[ply],
                prev2: if ply >= 1 {
                    self.move_stack[ply - 1]
                } else {
                    None
                },
                prev4: None,
                prev6: None,
            };
            let stand_pat =
                (raw_eval + self.hist.eval_correction(pos, &q_ctx)).clamp(-EVAL_MAX, EVAL_MAX);
            best_score = stand_pat;
            if stand_pat >= beta {
                return stand_pat;
            }
            if stand_pat > alpha {
                alpha = stand_pat;
            }
        }

        let mut picker = MovePicker::new_qsearch(tt_move, in_check);
        let orig_alpha = alpha;
        let mut best_move = Move::NONE;
        let mut legal_moves_seen = 0usize;

        while let Some((mv, _)) = picker.pick_next(pos, &self.hist) {
            legal_moves_seen += 1;
            if !in_check {
                let gain = if mv.is_ep() {
                    QS_PIECE_VALUE[PieceType::Pawn.index()]
                } else {
                    let c = pos.piece_at(mv.to_sq());
                    if c == NO_PIECE {
                        0
                    } else {
                        QS_PIECE_VALUE[piece_type(c).index()]
                    }
                } + if mv.is_promo() {
                    QS_PIECE_VALUE[mv.promo_type().index()]
                } else {
                    0
                };
                if best_score + gain + QS_DELTA_BASE < alpha && !mv.is_promo() {
                    continue;
                }

                if !see_ge(pos, mv, 0) {
                    continue;
                }
            }

            let moved_piece = pos.piece_at(mv.from_sq());
            let undo = pos.make_move(mv);
            self.tt.prefetch(pos.zobrist);
            self.eval_state
                .push_move(acc_ply, mv, moved_piece, undo.captured);
            self.rep_stack.push(pos.zobrist);

            let score = -self.qsearch(pos, -beta, -alpha, ply + 1, acc_ply + 1, is_pv);

            self.rep_stack.pop();
            pos.unmake_move(mv, &undo);

            if self.stop.load(Ordering::Relaxed) {
                return 0;
            }

            if score > best_score {
                best_score = score;
                best_move = mv;
                if score > alpha {
                    alpha = score;
                    if score >= beta {
                        break;
                    }
                }
            }
        }

        if in_check && legal_moves_seen == 0 {
            return mated_in(ply);
        }

        let bound = if best_score >= beta {
            TTBound::Lower
        } else if best_score > orig_alpha {
            TTBound::Exact
        } else {
            TTBound::Upper
        };
        self.tt.store(
            pos.zobrist,
            best_move,
            best_score,
            raw_eval,
            0,
            bound,
            tt_pv,
            ply,
        );

        best_score
    }
}
