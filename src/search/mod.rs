pub mod alphabeta;
pub mod history;
pub mod ordering;
pub mod params;
pub mod see;
pub mod tt;

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread;

use crate::board::movegen::{generate_legal, is_legal_move};
use crate::board::Position;
use crate::nnue::{EvaluatorState, Network};
use crate::search::alphabeta::SearchWorker;
use crate::search::history::HistoryTables;
use crate::search::params::{ASP_INITIAL_DELTA, ASP_MIN_DEPTH};
use crate::search::tt::TranspositionTable;
use crate::time::{SearchLimit, TimeManager};
use crate::types::{is_mate_score, Move, SCORE_INFINITE, SCORE_MATE, SCORE_MATE_IN_MAX};
use crate::wdl::{normalize_eval_cp, score_to_wdl};

/// Per-thread persistent search state retained across moves (warm Finny tables + learned histories).
pub struct PersistentWorkerState {
    pub eval_state: EvaluatorState,
    pub hist: HistoryTables,
}

impl Default for PersistentWorkerState {
    fn default() -> Self {
        Self::new()
    }
}

impl PersistentWorkerState {
    pub fn new() -> PersistentWorkerState {
        PersistentWorkerState {
            eval_state: EvaluatorState::new(),
            hist: HistoryTables::new(),
        }
    }

    pub fn clear(&mut self) {
        self.eval_state.clear_stack();
        self.hist.clear();
    }

    pub fn prepare_for_search(&mut self) {
        self.eval_state.clear_stack();
        self.hist.age_for_new_search();
    }
}

pub struct WorkerPool {
    states: Vec<PersistentWorkerState>,
}

impl Default for WorkerPool {
    fn default() -> Self {
        Self::new(1)
    }
}

impl WorkerPool {
    pub fn new(threads: usize) -> WorkerPool {
        let n = threads.clamp(1, 256);
        let mut states = Vec::with_capacity(n);
        for _ in 0..n {
            states.push(PersistentWorkerState::new());
        }
        WorkerPool { states }
    }

    pub fn resize(&mut self, threads: usize) {
        let n = threads.clamp(1, 256);
        self.states.resize_with(n, PersistentWorkerState::new);
    }

    pub fn clear(&mut self) {
        for s in self.states.iter_mut() {
            s.clear();
        }
    }
}

#[derive(Clone, Debug)]
struct ThreadVote {
    thread_id: usize,
    best_move: Move,
    pv: Vec<Move>,
    score: i32,
    depth: i32,
    seldepth: usize,
}

#[derive(Clone, Debug)]
pub struct SearchResult {
    pub best_move: Move,
    pub ponder_move: Move,
    pub score: i32,
    pub depth: i32,
    pub seldepth: usize,
    pub nodes: u64,
    pub elapsed_ms: u64,
    pub pv: Vec<Move>,
    pub audit_evals: u64,
    pub audit_diffs: u64,
}

pub struct SearchConfig {
    pub threads: usize,
    pub move_overhead_ms: u64,
    pub report_uci: bool,
    pub audit_nnue_parity: bool,
    pub multipv: usize,
    pub show_wdl: bool,
    pub normalize_eval: bool,
    pub searchmoves: Vec<Move>,
    pub pondering: Arc<AtomicBool>,
    pub ponder_offset_ms: Arc<AtomicU64>,
}

impl Default for SearchConfig {
    fn default() -> Self {
        SearchConfig {
            threads: 1,
            move_overhead_ms: 25,
            report_uci: true,
            audit_nnue_parity: false,
            multipv: 1,
            show_wdl: false,
            normalize_eval: false,
            searchmoves: Vec::new(),
            pondering: Arc::new(AtomicBool::new(false)),
            ponder_offset_ms: Arc::new(AtomicU64::new(0)),
        }
    }
}

pub fn search_position(
    pos: &Position,
    game_history: &[u64],
    limit: &SearchLimit,
    tt: Arc<TranspositionTable>,
    net: Arc<Network>,
    stop: Arc<AtomicBool>,
    cfg: &SearchConfig,
) -> SearchResult {
    let mut pool = WorkerPool::new(cfg.threads);
    search_position_with_pool(pos, game_history, limit, tt, net, stop, cfg, &mut pool)
}

#[allow(clippy::too_many_arguments)]
pub fn search_position_with_pool(
    pos: &Position,
    game_history: &[u64],
    limit: &SearchLimit,
    tt: Arc<TranspositionTable>,
    net: Arc<Network>,
    stop: Arc<AtomicBool>,
    cfg: &SearchConfig,
    pool: &mut WorkerPool,
) -> SearchResult {
    let legal = generate_legal(pos);
    if legal.is_empty() {
        return SearchResult {
            best_move: Move::NONE,
            ponder_move: Move::NONE,
            score: if pos.in_check() { -SCORE_MATE } else { 0 },
            depth: 0,
            seldepth: 0,
            nodes: 0,
            elapsed_ms: 0,
            pv: Vec::new(),
            audit_evals: 0,
            audit_diffs: 0,
        };
    }

    stop.store(false, Ordering::Relaxed);
    tt.new_search();

    let global_nodes = Arc::new(AtomicU64::new(0));
    let time = TimeManager::new_with_ponder(
        limit,
        pos.stm,
        cfg.move_overhead_ms,
        Arc::clone(&cfg.pondering),
        Arc::clone(&cfg.ponder_offset_ms),
    );
    let threads = cfg.threads.clamp(1, 256);
    pool.resize(threads);

    let root_filter: Vec<Move> = cfg
        .searchmoves
        .iter()
        .copied()
        .filter(|m| legal.as_slice().contains(m))
        .collect();
    let candidate_count = if root_filter.is_empty() {
        legal.len()
    } else {
        root_filter.len()
    };
    let multipv = cfg.multipv.clamp(1, candidate_count.max(1));
    let material_phase = pos.material_phase();

    let fallback_mv = if !root_filter.is_empty() {
        root_filter[0]
    } else {
        legal.as_slice()[0]
    };

    let mut result = SearchResult {
        best_move: fallback_mv,
        ponder_move: Move::NONE,
        score: 0,
        depth: 0,
        seldepth: 0,
        nodes: 0,
        elapsed_ms: 0,
        pv: vec![fallback_mv],
        audit_evals: 0,
        audit_diffs: 0,
    };

    let mut drained: Vec<PersistentWorkerState> = std::mem::take(&mut pool.states);
    let mut main_state = drained.remove(0);
    main_state.prepare_for_search();

    let mut returned_states: Vec<PersistentWorkerState> = Vec::with_capacity(threads);
    let mut votes: Vec<ThreadVote> = Vec::with_capacity(threads);

    thread::scope(|s| {
        // Spawn Lazy SMP helper threads with diversified depth staggering & aspiration windows
        let mut helpers = Vec::with_capacity(drained.len());
        for (idx, mut h_state) in drained.into_iter().enumerate() {
            let tid = idx + 1;
            h_state.prepare_for_search();
            let mut h_pos = pos.clone();
            let h_tt = Arc::clone(&tt);
            let h_net = Arc::clone(&net);
            let h_stop = Arc::clone(&stop);
            let h_nodes = Arc::clone(&global_nodes);
            let h_time = time.clone();
            let h_hist = game_history.to_vec();
            let h_searchmoves = root_filter.clone();
            let audit = cfg.audit_nnue_parity;
            let asp_offset = ((tid % 4) as i32) * 8;

            helpers.push(s.spawn(move || {
                let mut worker = SearchWorker::with_state(
                    tid,
                    h_tt,
                    h_net,
                    h_stop,
                    h_nodes,
                    h_time,
                    &h_hist,
                    h_state.eval_state,
                    h_state.hist,
                );
                worker.audit_nnue_parity = audit;
                worker.root_searchmoves = h_searchmoves;

                let max_depth = worker.time.max_depth;
                let mut prev_score = 0i32;
                let mut best_vote = ThreadVote {
                    thread_id: tid,
                    best_move: Move::NONE,
                    pv: Vec::new(),
                    score: 0,
                    depth: 0,
                    seldepth: 0,
                };

                for depth in 1..=max_depth {
                    if worker.stop.load(Ordering::Relaxed) {
                        break;
                    }
                    let d = if (tid + depth as usize).is_multiple_of(2) && depth > 2 {
                        (depth + 1).min(max_depth)
                    } else {
                        depth
                    };
                    worker.seldepth = 0;
                    let score = run_aspiration(&mut worker, &mut h_pos, d, prev_score, asp_offset);
                    if !worker.stop.load(Ordering::Relaxed) {
                        prev_score = score;
                        let pv_len = worker.pv_len[0];
                        if pv_len > 0 && !worker.pv_table[0][0].is_none() {
                            best_vote = ThreadVote {
                                thread_id: tid,
                                best_move: worker.pv_table[0][0],
                                pv: worker.pv_table[0][..pv_len].to_vec(),
                                score,
                                depth: d,
                                seldepth: worker.seldepth,
                            };
                        }
                    }
                }
                worker.flush_nodes();
                let ae = worker.audit_evals;
                let ad = worker.audit_diffs;
                let (eval_state, hist) = worker.into_state();
                (
                    PersistentWorkerState { eval_state, hist },
                    best_vote,
                    ae,
                    ad,
                )
            }));
        }

        // Main thread (tid = 0)
        let mut main_pos = pos.clone();
        let mut main_worker = SearchWorker::with_state(
            0,
            Arc::clone(&tt),
            Arc::clone(&net),
            Arc::clone(&stop),
            Arc::clone(&global_nodes),
            time.clone(),
            game_history,
            main_state.eval_state,
            main_state.hist,
        );
        main_worker.audit_nnue_parity = cfg.audit_nnue_parity;
        main_worker.root_searchmoves = root_filter.clone();

        let mut prev_score = 0i32;
        let mut prev_best = Move::NONE;
        let mut stability = 0u32;

        for depth in 1..=time.max_depth {
            if multipv == 1 {
                main_worker.seldepth = 0;
                let score = run_aspiration(&mut main_worker, &mut main_pos, depth, prev_score, 0);

                if main_worker.stop.load(Ordering::Relaxed) && depth > 1 {
                    break;
                }

                let pv_len = main_worker.pv_len[0];
                if pv_len > 0 && !main_worker.pv_table[0][0].is_none() {
                    result.best_move = main_worker.pv_table[0][0];
                    result.pv = main_worker.pv_table[0][..pv_len].to_vec();
                }
                result.score = score;
                result.depth = depth;
                result.seldepth = main_worker.seldepth;

                let total_nodes =
                    global_nodes.load(Ordering::Relaxed) + (main_worker.local_nodes & 1023);
                let elapsed_ms = time.elapsed_ms();
                let nps = (total_nodes * 1000) / elapsed_ms.max(1);

                if cfg.report_uci {
                    print_uci_info(
                        depth,
                        result.seldepth,
                        None,
                        score,
                        material_phase,
                        cfg.normalize_eval,
                        cfg.show_wdl,
                        total_nodes,
                        nps,
                        tt.hashfull(),
                        elapsed_ms,
                        &result.pv,
                        pos.chess960,
                    );
                }
            } else {
                // MultiPV iterative deepening: sequentially exclude prior PV root moves.
                main_worker.root_excluded.clear();
                let mut lines: Vec<(i32, usize, Move, Vec<Move>)> = Vec::with_capacity(multipv);
                let mut aborted = false;

                for pv_idx in 0..multipv {
                    main_worker.seldepth = 0;
                    let score = if pv_idx == 0 {
                        run_aspiration(&mut main_worker, &mut main_pos, depth, prev_score, 0)
                    } else {
                        main_worker.alphabeta(
                            &mut main_pos,
                            depth,
                            -SCORE_INFINITE,
                            SCORE_INFINITE,
                            0,
                            0,
                            true,
                            false,
                        )
                    };

                    if main_worker.stop.load(Ordering::Relaxed) && depth > 1 {
                        aborted = true;
                        break;
                    }

                    let pv_len = main_worker.pv_len[0];
                    if pv_len == 0 || main_worker.pv_table[0][0].is_none() {
                        break;
                    }
                    let mv = main_worker.pv_table[0][0];
                    let pv = main_worker.pv_table[0][..pv_len].to_vec();
                    main_worker.root_excluded.push(mv);
                    lines.push((score, main_worker.seldepth, mv, pv));
                }
                main_worker.root_excluded.clear();

                if aborted && depth > 1 {
                    break;
                }
                if lines.is_empty() {
                    break;
                }
                lines.sort_by_key(|a| std::cmp::Reverse(a.0));

                result.score = lines[0].0;
                result.seldepth = lines[0].1;
                result.best_move = lines[0].2;
                result.pv = lines[0].3.clone();
                result.depth = depth;

                let total_nodes =
                    global_nodes.load(Ordering::Relaxed) + (main_worker.local_nodes & 1023);
                let elapsed_ms = time.elapsed_ms();
                let nps = (total_nodes * 1000) / elapsed_ms.max(1);

                if cfg.report_uci {
                    for (idx, (sc, sd, _, pv)) in lines.iter().enumerate() {
                        print_uci_info(
                            depth,
                            *sd,
                            Some(idx + 1),
                            *sc,
                            material_phase,
                            cfg.normalize_eval,
                            cfg.show_wdl,
                            total_nodes,
                            nps,
                            tt.hashfull(),
                            elapsed_ms,
                            pv,
                            pos.chess960,
                        );
                    }
                }
            }

            let score = result.score;
            let total_nodes =
                global_nodes.load(Ordering::Relaxed) + (main_worker.local_nodes & 1023);

            if let Some(mate_moves) = time.target_mate {
                if is_mate_score(score) {
                    let plies = (SCORE_MATE - score.abs()) as u32;
                    if plies.div_ceil(2) <= mate_moves {
                        break;
                    }
                }
            }

            if result.best_move == prev_best {
                stability += 1;
            } else {
                prev_best = result.best_move;
                stability = 0;
            }
            let score_delta = score - prev_score;
            prev_score = score;

            if candidate_count == 1
                && time.is_clock
                && !time.pondering.load(Ordering::Acquire)
                && depth >= 4
            {
                break;
            }

            let best_idx = (result.best_move.raw() & 0x0FFF) as usize;
            let frac = if main_worker.local_nodes > 0 {
                (main_worker.root_move_nodes[best_idx] as f64) / (main_worker.local_nodes as f64)
            } else {
                0.5
            };

            if time.should_stop_soft(depth, frac, stability, score_delta) {
                break;
            }
            if time.max_nodes != u64::MAX && total_nodes >= time.max_nodes {
                break;
            }
        }

        // If pondering is still active after max_depth, wait for ponderhit or stop.
        while time.pondering.load(Ordering::Relaxed) && !stop.load(Ordering::Relaxed) {
            thread::sleep(std::time::Duration::from_millis(2));
        }

        stop.store(true, Ordering::Relaxed);
        main_worker.flush_nodes();
        result.audit_evals += main_worker.audit_evals;
        result.audit_diffs += main_worker.audit_diffs;

        votes.push(ThreadVote {
            thread_id: 0,
            best_move: result.best_move,
            pv: result.pv.clone(),
            score: result.score,
            depth: result.depth,
            seldepth: result.seldepth,
        });

        let (m_eval, m_hist) = main_worker.into_state();
        returned_states.push(PersistentWorkerState {
            eval_state: m_eval,
            hist: m_hist,
        });

        for h in helpers {
            if let Ok((h_st, h_vote, ae, ad)) = h.join() {
                result.audit_evals += ae;
                result.audit_diffs += ad;
                if h_vote.depth > 0 && !h_vote.best_move.is_none() {
                    votes.push(h_vote);
                }
                returned_states.push(h_st);
            }
        }
    });

    // Lazy SMP consensus voting across worker threads when threads > 1 and MultiPV == 1.
    if votes.len() > 1 && multipv == 1 {
        if let Some(winner) = select_best_thread(&votes) {
            if winner.thread_id != 0 {
                result.best_move = winner.best_move;
                result.pv = winner.pv.clone();
                result.score = winner.score;
                result.depth = winner.depth;
                result.seldepth = winner.seldepth;
                if cfg.report_uci {
                    let total_nodes = global_nodes.load(Ordering::Relaxed);
                    let elapsed_ms = time.elapsed_ms();
                    let nps = (total_nodes * 1000) / elapsed_ms.max(1);
                    print_uci_info(
                        result.depth,
                        result.seldepth,
                        None,
                        result.score,
                        material_phase,
                        cfg.normalize_eval,
                        cfg.show_wdl,
                        total_nodes,
                        nps,
                        tt.hashfull(),
                        elapsed_ms,
                        &result.pv,
                        pos.chess960,
                    );
                }
            }
        }
    }

    // Validate ponder move legality before reporting it to UCI GUIs.
    if result.pv.len() >= 2 && !result.best_move.is_none() {
        let mut after = pos.clone();
        if is_legal_move(&after, result.best_move) {
            after.make_move(result.best_move);
            let candidate_ponder = result.pv[1];
            if is_legal_move(&after, candidate_ponder) {
                result.ponder_move = candidate_ponder;
            }
        }
    }

    pool.states = returned_states;
    result.nodes = global_nodes.load(Ordering::Relaxed);
    result.elapsed_ms = time.elapsed_ms();
    result
}

/// Consensus voting across Lazy SMP threads (prefers proven winning mates, else weighted depth*score votes).
fn select_best_thread(votes: &[ThreadVote]) -> Option<&ThreadVote> {
    if votes.is_empty() {
        return None;
    }
    let min_score = votes.iter().map(|v| v.score).min().unwrap_or(0);

    // If any thread found a forced winning mate, pick the shortest winning mate.
    let mut best_mate: Option<&ThreadVote> = None;
    for v in votes {
        if v.score >= SCORE_MATE_IN_MAX && best_mate.is_none_or(|bm| v.score > bm.score) {
            best_mate = Some(v);
        }
    }
    if best_mate.is_some() {
        return best_mate;
    }

    // Aggregate weighted votes per move: weight = (score - min_score + 14) * depth.
    let mut move_votes: Vec<(Move, i64)> = Vec::with_capacity(votes.len());
    for v in votes {
        let w = ((v.score - min_score + 14) as i64) * (v.depth.max(1) as i64);
        if let Some(entry) = move_votes.iter_mut().find(|(m, _)| *m == v.best_move) {
            entry.1 += w;
        } else {
            move_votes.push((v.best_move, w));
        }
    }

    let mut best = &votes[0];
    let mut best_vote = move_votes
        .iter()
        .find(|(m, _)| *m == best.best_move)
        .map_or(0, |(_, w)| *w);

    for v in votes.iter().skip(1) {
        let vw = move_votes
            .iter()
            .find(|(m, _)| *m == v.best_move)
            .map_or(0, |(_, w)| *w);
        if vw > best_vote || (vw == best_vote && (v.depth, v.score) > (best.depth, best.score)) {
            best = v;
            best_vote = vw;
        }
    }
    Some(best)
}

fn run_aspiration(
    worker: &mut SearchWorker,
    pos: &mut Position,
    depth: i32,
    prev_score: i32,
    delta_offset: i32,
) -> i32 {
    if depth < ASP_MIN_DEPTH || is_mate_score(prev_score) {
        return worker.alphabeta(
            pos,
            depth,
            -SCORE_INFINITE,
            SCORE_INFINITE,
            0,
            0,
            true,
            false,
        );
    }

    let mut delta = ASP_INITIAL_DELTA + delta_offset;
    let mut alpha = (prev_score - delta).max(-SCORE_INFINITE);
    let mut beta = (prev_score + delta).min(SCORE_INFINITE);

    loop {
        let score = worker.alphabeta(pos, depth, alpha, beta, 0, 0, true, false);
        if worker.stop.load(Ordering::Relaxed) {
            return score;
        }
        if score <= alpha {
            beta = (alpha + beta) / 2;
            alpha = (score - delta).max(-SCORE_INFINITE);
        } else if score >= beta {
            beta = (score + delta).min(SCORE_INFINITE);
        } else {
            return score;
        }
        delta = (delta * 3) / 2 + 15;
        if delta > 4000 {
            alpha = -SCORE_INFINITE;
            beta = SCORE_INFINITE;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn print_uci_info(
    depth: i32,
    seldepth: usize,
    multipv: Option<usize>,
    score: i32,
    material_phase: i32,
    normalize_eval: bool,
    show_wdl: bool,
    nodes: u64,
    nps: u64,
    hashfull: u32,
    time_ms: u64,
    pv: &[Move],
    chess960: bool,
) {
    let score_str = format_uci_score(score, material_phase, normalize_eval);
    let pv_str: Vec<String> = pv.iter().map(|m| m.to_uci(chess960)).collect();
    let mpv_part = match multipv {
        Some(k) => format!(" multipv {k}"),
        None => String::new(),
    };
    let wdl_part = if show_wdl {
        let (w, d, l) = score_to_wdl(score, material_phase);
        format!(" wdl {w} {d} {l}")
    } else {
        String::new()
    };
    println!(
        "info depth {depth} seldepth {seldepth}{mpv_part} score {score_str}{wdl_part} nodes {nodes} nps {nps} hashfull {hashfull} time {time_ms} pv {}",
        pv_str.join(" ")
    );
}

pub fn format_uci_score(score: i32, material_phase: i32, normalize_eval: bool) -> String {
    if is_mate_score(score) {
        let plies = SCORE_MATE - score.abs();
        let moves = (plies + 1) / 2;
        if score > 0 {
            format!("mate {moves}")
        } else {
            format!("mate -{moves}")
        }
    } else {
        let cp = if normalize_eval {
            normalize_eval_cp(score, material_phase)
        } else {
            score
        };
        format!("cp {cp}")
    }
}
