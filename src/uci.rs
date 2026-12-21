use std::io::{self, BufRead, Write};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Instant;

use crate::bench::{run_bench, DEFAULT_BENCH_DEPTH};
use crate::board::perft::{divide, perft};
use crate::board::{Position, STARTPOS_FEN};
use crate::nnue::{active_backend_name, evaluate_scalar_detailed, EvaluatorState, Network};
use crate::search::tt::TranspositionTable;
use crate::search::{search_position_with_pool, SearchConfig, WorkerPool};
use crate::time::SearchLimit;
use crate::verify::run_full_verification;

pub const ENGINE_NAME: &str = "Phina 1.0.0";
pub const ENGINE_AUTHOR: &str = "Christian Ezekiel Carvajal";

pub struct UciEngine {
    pos: Position,
    game_history: Vec<u64>,
    tt: Arc<TranspositionTable>,
    pool: Arc<Mutex<WorkerPool>>,
    net: Option<Arc<Network>>,
    stop: Arc<AtomicBool>,
    pondering: Arc<AtomicBool>,
    ponder_offset_ms: Arc<AtomicU64>,
    go_start: Option<Instant>,
    search_handle: Option<JoinHandle<()>>,

    hash_mb: usize,
    threads: usize,
    move_overhead_ms: u64,
    ponder_enabled: bool,
    multipv: usize,
    chess960: bool,
    show_wdl: bool,
    normalize_eval: bool,
    eval_file: String,
}

impl Default for UciEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl UciEngine {
    pub fn new() -> UciEngine {
        crate::board::attacks::init();
        crate::board::cuckoo::init();
        let net = Network::load_default().ok().map(Arc::new);
        let eval_file = net
            .as_ref()
            .map_or_else(|| "<none>".to_string(), |n| n.source.clone());
        let pos = Position::default();
        let hist = vec![pos.zobrist];
        UciEngine {
            pos,
            game_history: hist,
            tt: Arc::new(TranspositionTable::new(64)),
            pool: Arc::new(Mutex::new(WorkerPool::new(1))),
            net,
            stop: Arc::new(AtomicBool::new(false)),
            pondering: Arc::new(AtomicBool::new(false)),
            ponder_offset_ms: Arc::new(AtomicU64::new(0)),
            go_start: None,
            search_handle: None,
            hash_mb: 64,
            threads: 1,
            move_overhead_ms: 25,
            ponder_enabled: false,
            multipv: 1,
            chess960: false,
            show_wdl: false,
            normalize_eval: false,
            eval_file,
        }
    }

    fn stop_search(&mut self) {
        self.pondering.store(false, Ordering::Release);
        self.stop.store(true, Ordering::Release);
        if let Some(handle) = self.search_handle.take() {
            let _ = handle.join();
        }
        self.go_start = None;
    }

    pub fn run_loop(&mut self) {
        let stdin = io::stdin();
        let mut stdout = io::stdout();

        for line in stdin.lock().lines() {
            let Ok(line) = line else { break };
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let tokens: Vec<&str> = trimmed.split_whitespace().collect();
            match tokens[0] {
                "uci" => self.cmd_uci(),
                "isready" => {
                    println!("readyok");
                    let _ = stdout.flush();
                }
                "setoption" => self.cmd_setoption(trimmed),
                "ucinewgame" => {
                    self.stop_search();
                    self.tt.clear();
                    if let Ok(mut p) = self.pool.lock() {
                        p.clear();
                    }
                }
                "position" => self.cmd_position(&tokens),
                "go" => self.cmd_go(&tokens),
                "ponderhit" => {
                    if let Some(start) = self.go_start {
                        self.ponder_offset_ms
                            .store(start.elapsed().as_millis() as u64, Ordering::Release);
                    }
                    self.pondering.store(false, Ordering::Release);
                }
                "stop" => self.stop_search(),
                "d" => print!("{}", self.pos.ascii()),
                "eval" => self.cmd_eval(),
                "bench" => {
                    let depth = tokens
                        .get(1)
                        .and_then(|s| s.parse::<i32>().ok())
                        .unwrap_or(DEFAULT_BENCH_DEPTH);
                    self.cmd_bench(depth);
                }
                "perft" => {
                    let depth = tokens
                        .get(1)
                        .and_then(|s| s.parse::<u32>().ok())
                        .unwrap_or(4);
                    self.cmd_perft(depth);
                }
                "verify-nnue" => self.cmd_verify_nnue(),
                "quit" => {
                    self.stop_search();
                    break;
                }
                _ => {}
            }
            let _ = stdout.flush();
        }
        self.stop_search();
    }

    fn cmd_uci(&self) {
        println!("id name {ENGINE_NAME}");
        println!("id author {ENGINE_AUTHOR}");
        println!("option name Hash type spin default 64 min 1 max 65536");
        println!("option name Threads type spin default 1 min 1 max 256");
        println!("option name Move Overhead type spin default 25 min 0 max 5000");
        println!("option name Ponder type check default false");
        println!("option name MultiPV type spin default 1 min 1 max 256");
        println!("option name UCI_Chess960 type check default false");
        println!("option name UCI_ShowWDL type check default false");
        println!("option name NormalizeEval type check default false");
        println!(
            "option name EvalFile type string default {}",
            self.eval_file
        );
        println!("option name Clear Hash type button");
        println!("uciok");
    }

    fn cmd_setoption(&mut self, line: &str) {
        self.stop_search();
        // Parse `setoption name <NAME> [value <VALUE>]`
        let lower = line.to_ascii_lowercase();
        let Some(name_pos) = lower.find("name ") else {
            return;
        };
        let after_name = &line[name_pos + 5..];
        let after_lower = &lower[name_pos + 5..];
        let (name_raw, value_raw) = if let Some(val_pos) = after_lower.find(" value ") {
            (
                after_name[..val_pos].trim(),
                Some(after_name[val_pos + 7..].trim()),
            )
        } else {
            (after_name.trim(), None)
        };

        match name_raw.to_ascii_lowercase().as_str() {
            "hash" => {
                if let Some(v) = value_raw.and_then(|s| s.parse::<usize>().ok()) {
                    self.hash_mb = v.clamp(1, 65_536);
                    self.tt = Arc::new(TranspositionTable::new(self.hash_mb));
                }
            }
            "threads" => {
                if let Some(v) = value_raw.and_then(|s| s.parse::<usize>().ok()) {
                    self.threads = v.clamp(1, 256);
                    if let Ok(mut p) = self.pool.lock() {
                        p.resize(self.threads);
                    }
                }
            }
            "move overhead" => {
                if let Some(v) = value_raw.and_then(|s| s.parse::<u64>().ok()) {
                    self.move_overhead_ms = v.clamp(0, 5000);
                }
            }
            "ponder" => {
                if let Some(v) = value_raw {
                    self.ponder_enabled = v.eq_ignore_ascii_case("true");
                }
            }
            "multipv" => {
                if let Some(v) = value_raw.and_then(|s| s.parse::<usize>().ok()) {
                    self.multipv = v.clamp(1, 256);
                }
            }
            "uci_chess960" => {
                if let Some(v) = value_raw {
                    self.chess960 = v.eq_ignore_ascii_case("true");
                    self.pos.chess960 = self.chess960;
                }
            }
            "uci_showwdl" => {
                if let Some(v) = value_raw {
                    self.show_wdl = v.eq_ignore_ascii_case("true");
                }
            }
            "normalizeeval" => {
                if let Some(v) = value_raw {
                    self.normalize_eval = v.eq_ignore_ascii_case("true");
                }
            }
            "evalfile" => {
                if let Some(path) = value_raw {
                    if path == "<embedded>" {
                        match Network::load_default() {
                            Ok(n) => {
                                self.eval_file = n.source.clone();
                                self.net = Some(Arc::new(n));
                                println!("info string Loaded NNUE network: {}", self.eval_file);
                            }
                            Err(e) => println!("info string Failed to load default NNUE: {e}"),
                        }
                    } else {
                        match Network::from_file(path) {
                            Ok(n) => {
                                self.eval_file = path.to_string();
                                self.net = Some(Arc::new(n));
                                println!("info string Loaded NNUE network: {path}");
                            }
                            Err(e) => println!("info string Failed to load NNUE: {e}"),
                        }
                    }
                }
            }
            "clear hash" => {
                self.tt.clear();
            }
            _ => {}
        }
    }

    fn cmd_position(&mut self, tokens: &[&str]) {
        self.stop_search();
        if tokens.len() < 2 {
            return;
        }
        let mut idx = 1usize;
        if tokens[idx] == "startpos" {
            self.pos = Position::from_fen(STARTPOS_FEN, self.chess960).expect("valid startpos");
            idx += 1;
        } else if tokens[idx] == "fen" {
            idx += 1;
            let mut fen_parts = Vec::new();
            while idx < tokens.len() && tokens[idx] != "moves" {
                fen_parts.push(tokens[idx]);
                idx += 1;
            }
            let fen = fen_parts.join(" ");
            match Position::from_fen(&fen, self.chess960) {
                Ok(p) => self.pos = p,
                Err(e) => {
                    println!("info string Invalid FEN: {e}");
                    return;
                }
            }
        } else {
            return;
        }

        self.game_history.clear();
        self.game_history.push(self.pos.zobrist);

        if idx < tokens.len() && tokens[idx] == "moves" {
            idx += 1;
            while idx < tokens.len() {
                if let Some(mv) = self.pos.parse_uci_move(tokens[idx]) {
                    self.pos.make_move(mv);
                    self.game_history.push(self.pos.zobrist);
                } else {
                    println!("info string Illegal or unknown move: {}", tokens[idx]);
                    break;
                }
                idx += 1;
            }
        }
    }

    fn cmd_go(&mut self, tokens: &[&str]) {
        self.stop_search();

        // Check `go perft <depth>`
        if tokens.len() >= 3 && tokens[1] == "perft" {
            if let Ok(d) = tokens[2].parse::<u32>() {
                self.cmd_perft(d);
            }
            return;
        }

        let Some(net) = self.net.as_ref().map(Arc::clone) else {
            println!(
                "info string No NNUE network loaded; use setoption name EvalFile value <path>"
            );
            println!("bestmove 0000");
            return;
        };

        let mut wtime: Option<u64> = None;
        let mut btime: Option<u64> = None;
        let mut winc: u64 = 0;
        let mut binc: u64 = 0;
        let mut movestogo: Option<u32> = None;
        let mut depth: Option<i32> = None;
        let mut nodes: Option<u64> = None;
        let mut movetime: Option<u64> = None;
        let mut mate: Option<u32> = None;
        let mut infinite = false;
        let mut ponder = false;
        let mut searchmoves = Vec::new();

        let mut i = 1usize;
        while i < tokens.len() {
            match tokens[i] {
                "wtime" if i + 1 < tokens.len() => {
                    wtime = tokens[i + 1].parse().ok();
                    i += 2;
                }
                "btime" if i + 1 < tokens.len() => {
                    btime = tokens[i + 1].parse().ok();
                    i += 2;
                }
                "winc" if i + 1 < tokens.len() => {
                    winc = tokens[i + 1].parse().unwrap_or(0);
                    i += 2;
                }
                "binc" if i + 1 < tokens.len() => {
                    binc = tokens[i + 1].parse().unwrap_or(0);
                    i += 2;
                }
                "movestogo" if i + 1 < tokens.len() => {
                    movestogo = tokens[i + 1].parse().ok();
                    i += 2;
                }
                "depth" if i + 1 < tokens.len() => {
                    depth = tokens[i + 1].parse().ok();
                    i += 2;
                }
                "nodes" if i + 1 < tokens.len() => {
                    nodes = tokens[i + 1].parse().ok();
                    i += 2;
                }
                "movetime" if i + 1 < tokens.len() => {
                    movetime = tokens[i + 1].parse().ok();
                    i += 2;
                }
                "mate" if i + 1 < tokens.len() => {
                    mate = tokens[i + 1].parse().ok();
                    i += 2;
                }
                "infinite" => {
                    infinite = true;
                    i += 1;
                }
                "ponder" => {
                    ponder = true;
                    i += 1;
                }
                "searchmoves" => {
                    i += 1;
                    while i < tokens.len() {
                        if let Some(mv) = self.pos.parse_uci_move(tokens[i]) {
                            searchmoves.push(mv);
                            i += 1;
                        } else {
                            break;
                        }
                    }
                }
                _ => i += 1,
            }
        }

        let limit = if infinite {
            SearchLimit::Infinite
        } else if let Some(m) = mate {
            SearchLimit::Mate(m)
        } else if let Some(d) = depth {
            SearchLimit::Depth(d)
        } else if let Some(n) = nodes {
            SearchLimit::Nodes(n)
        } else if let Some(mt) = movetime {
            SearchLimit::MoveTime(mt)
        } else if wtime.is_some() || btime.is_some() {
            SearchLimit::Clock {
                wtime: wtime.unwrap_or(10_000),
                btime: btime.unwrap_or(10_000),
                winc,
                binc,
                movestogo,
            }
        } else {
            SearchLimit::Depth(12)
        };

        self.ponder_offset_ms.store(0, Ordering::Release);
        self.pondering.store(ponder, Ordering::Release);
        self.go_start = Some(Instant::now());

        let pos = self.pos.clone();
        let hist = self.game_history.clone();
        let tt = Arc::clone(&self.tt);
        let pool = Arc::clone(&self.pool);
        let stop = Arc::clone(&self.stop);
        let cfg = SearchConfig {
            threads: self.threads,
            move_overhead_ms: self.move_overhead_ms,
            report_uci: true,
            audit_nnue_parity: false,
            multipv: self.multipv,
            show_wdl: self.show_wdl,
            normalize_eval: self.normalize_eval,
            searchmoves,
            pondering: Arc::clone(&self.pondering),
            ponder_offset_ms: Arc::clone(&self.ponder_offset_ms),
        };
        let chess960 = self.chess960;
        let emit_ponder = self.ponder_enabled || ponder;

        self.search_handle = Some(thread::spawn(move || {
            let mut guard = pool.lock().expect("worker pool lock");
            let res =
                search_position_with_pool(&pos, &hist, &limit, tt, net, stop, &cfg, &mut guard);
            if emit_ponder && !res.ponder_move.is_none() {
                println!(
                    "bestmove {} ponder {}",
                    res.best_move.to_uci(chess960),
                    res.ponder_move.to_uci(chess960)
                );
            } else {
                println!("bestmove {}", res.best_move.to_uci(chess960));
            }
            let _ = io::stdout().flush();
        }));
    }

    fn cmd_eval(&self) {
        let Some(net) = self.net.as_ref() else {
            println!("info string No NNUE network loaded.");
            return;
        };
        let det = evaluate_scalar_detailed(&self.pos, &net.data);
        let mut state = EvaluatorState::new();
        let simd_cp = state.evaluate_raw(&self.pos, 0, net);
        println!("Backend:        {}", active_backend_name());
        println!("Network:        {}", net.source);
        println!("Output bucket:  {}", det.out_bucket);
        println!(
            "King buckets:   W={} (mirror={})  B={} (mirror={})",
            det.white_king_bucket, det.white_mirror, det.black_king_bucket, det.black_mirror
        );
        println!(
            "Components cp:  PSQT={:+.1}  Positional={:+.1}  Skip={:+.1}",
            det.psqt_cp, det.positional_cp, det.skip_cp
        );
        println!("Scalar eval:    {:+} cp (STM)", det.total_cp);
        println!(
            "SIMD eval:      {:+} cp (diff = {})",
            simd_cp,
            (det.total_cp - simd_cp).abs()
        );
    }

    fn cmd_bench(&self, depth: i32) {
        let Some(net) = self.net.as_ref().map(Arc::clone) else {
            println!("info string No NNUE network loaded.");
            return;
        };
        let summary = run_bench(depth, self.threads, net);
        println!(
            "{} nodes {} nps ({} positions, depth {}, {} ms, backend {})",
            summary.total_nodes,
            summary.nps,
            summary.positions,
            summary.depth,
            summary.elapsed_ms,
            active_backend_name()
        );
    }

    fn cmd_perft(&mut self, depth: u32) {
        let start = std::time::Instant::now();
        let (total, lines) = divide(&mut self.pos, depth);
        let elapsed_ms = start.elapsed().as_millis().max(1) as u64;
        for (mv, count) in lines {
            println!("{mv}: {count}");
        }
        println!(
            "\nNodes searched: {total} ({elapsed_ms} ms, {} nps)",
            (total * 1000) / elapsed_ms
        );
    }

    fn cmd_verify_nnue(&self) {
        let Some(net) = self.net.as_ref().map(Arc::clone) else {
            println!("FAIL: No NNUE network loaded.");
            return;
        };
        let rep = run_full_verification(net);
        println!("Backend:             {}", active_backend_name());
        println!("FENs tested:         {}", rep.fens_tested);
        println!("Scalar vs SIMD diff: {}", rep.scalar_vs_simd_max_diff);
        println!("Color symmetry diff: {}", rep.symmetry_max_diff);
        println!(
            "Perft walk parity:   {} evals, {} diffs",
            rep.perft_walk_nodes, rep.perft_walk_diffs
        );
        println!(
            "SMP 4T search audit: {} evals, {} diffs",
            rep.smp_audit_evals, rep.smp_audit_diffs
        );
        if rep.passed() {
            println!("VERIFICATION PASSED (0 diffs)");
        } else {
            println!("VERIFICATION FAILED");
        }
    }

    pub fn run_cli_perft(&mut self, depth: u32) -> u64 {
        perft(&mut self.pos, depth)
    }
}
