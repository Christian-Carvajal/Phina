use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Instant;

use crate::board::Position;
use crate::nnue::Network;
use crate::search::tt::TranspositionTable;
use crate::search::{search_position, SearchConfig};
use crate::time::SearchLimit;

pub const DEFAULT_BENCH_DEPTH: i32 = 10;

pub const BENCH_FENS: &[&str] = &[
    "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
    "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
    "8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1",
    "r3k2r/Pppp1ppp/1b3nbN/nP6/BBP1P3/q4N2/Pp1P2PP/R2Q1RK1 w kq - 0 1",
    "rnbq1k1r/pp1Pbppp/2p5/8/2B5/8/PPP1NnPP/RNBQK2R w KQ - 1 8",
    "r4rk1/1pp1qppp/p1np1n2/2b1p1B1/2B1P1b1/P1NP1N2/1PP1QPPP/R4RK1 w - - 0 10",
    "r1bqkbnr/pppp1ppp/2n5/4p3/2B1P3/5N2/PPPP1PPP/RNBQK2R b KQkq - 3 3",
    "r1bqkb1r/pppp1ppp/2n2n2/4p3/2B1P3/2N2N2/PPPP1PPP/R1BQK2R b KQkq - 5 4",
    "r2q1rk1/ppp2ppp/2np1n2/2b1p1B1/2B1P1b1/2NP1N2/PPP2PPP/R2Q1RK1 w - - 0 8",
    "rnbqkb1r/pp2pppp/3p1n2/2p5/3PP3/2N2N2/PPP2PPP/R1BQKB1R b KQkq - 0 4",
    "r1bqk2r/pp2bppp/2n1pn2/2pp4/3P4/2PBPN2/PP1N1PPP/R1BQK2R w KQkq - 0 7",
    "r2qk2r/ppp1bppp/2n1bn2/3pp3/4P3/2PP1N2/PP1NBPPP/R1BQ1RK1 b kq - 2 7",
    "r1b2rk1/ppqnbppp/2p1pn2/3p4/2PP4/2NBPN2/PPQ2PPP/R1B2RK1 w - - 4 9",
    "r2q1rk1/1p1nbppp/p2ppn2/8/3NP3/2N1BP2/PPPQ2PP/2KR1B1R w - - 0 11",
    "r3r1k1/pp1n1ppp/2pb1n2/q2p4/3P4/2NBPN2/PPQ2PPP/R3R1K1 w - - 6 13",
    "2r2rk1/1p1bqppp/p2p1n2/4p3/4P3/1NN1B3/PPP1QPPP/2KR3R w - - 0 14",
    "r1bq1rk1/pp2ppbp/2np1np1/8/3NP3/2N1B3/PPP1BPPP/R2Q1RK1 w - - 4 9",
    "r2q1rk1/pp1bbppp/2n1pn2/2pp4/3P4/2PBPN2/PP1N1PPP/R1BQ1RK1 w - - 2 9",
    "r1b1k2r/pp1n1ppp/2pbpn2/q7/2PP4/2N2NP1/PP2PPBP/R1BQ1RK1 b kq - 2 8",
    "2rr2k1/1p2qppp/p1n1pn2/3p4/3P4/1PN1PN2/PBQ2PPP/2RR2K1 w - - 0 15",
    "r1bq1rk1/ppp2pbp/2np1np1/4p3/2P1P3/2NP2P1/PP2NPBP/R1BQ1RK1 b - - 1 8",
    "r2qkb1r/1b1n1ppp/p2ppn2/1p6/3NP3/2N1B3/PPP1BPPP/R2Q1RK1 w kq - 2 10",
    "r1b2rk1/pp2qppp/2n1pn2/2pp4/3P4/2PBPN2/PP1N1PPP/R1BQ1RK1 b - - 0 9",
    "3r2k1/pp2rppp/2p2n2/4p3/4P3/2P2N2/PP2RPPP/3R2K1 w - - 0 20",
    "8/5pk1/6p1/3p3p/3P3P/5PP1/5K2/8 w - - 0 35",
    "8/1p3pk1/p5p1/P2p3p/3P1P1P/6P1/1P3K2/8 b - - 0 38",
    "4r1k1/5ppp/p1p5/1p6/3P4/1P3P2/P1R3PP/6K1 w - - 0 28",
    "6k1/5ppp/4p3/3pP3/3P4/2N3P1/5P1P/3b2K1 w - - 0 30",
    "3r2k1/p4ppp/1p2p3/2p1P3/2P5/1P3N2/P4PPP/3R2K1 w - - 0 24",
    "2r3k1/5ppp/p3p3/1p1nP3/3P4/P4N2/1P3PPP/2R3K1 w - - 0 26",
    "8/pp3pk1/2p3p1/4P2p/2P4P/1P4P1/P4PK1/8 w - - 0 32",
    "r4rk1/pbpq1ppp/1pnp1n2/4p3/2B1P3/2NP1N1P/PPP2PP1/R1BQR1K1 w - - 0 11",
    "r1bq1rk1/1pp2ppp/p1np1n2/2b1p3/2B1P3/2PP1N2/PP3PPP/RNBQ1RK1 b - - 0 7",
    "r2qk2r/ppp2ppp/2npbn2/2b1p3/2B1P3/2NP1N2/PPP2PPP/R1BQ1RK1 w kq - 4 7",
    "r1b1k2r/ppppqppp/2n2n2/2b1p3/2B1P3/2NP1N2/PPP2PPP/R1BQK2R w KQkq - 4 6",
    "r2q1rk1/ppp1bppp/2n1bn2/3p4/3P4/2N1PN2/PP2BPPP/R1BQ1RK1 b - - 0 9",
    "r1bq1rk1/pp2nppp/2n1p3/2ppP3/3P4/2P2N2/PP1NBPPP/R1BQ1RK1 b - - 2 9",
    "r2q1rk1/1b1nbppp/p2ppn2/1p4B1/3NPP2/2N5/PPP1B1PP/R2Q1RK1 w - - 0 12",
    "r1bqk2r/pp1nbppp/2p1pn2/3p4/2PP4/2N2NP1/PP2PPBP/R1BQ1RK1 b kq - 2 7",
    "2r2rk1/pp1bqppp/2n1pn2/3p4/3P4/2NBPN2/PPQ2PPP/2R2RK1 w - - 4 13",
    "r3k2r/pp1nqppp/2pbpn2/3p4/2PP4/2N1PN2/PPQ1BPPP/R3K2R w KQkq - 4 10",
    "r1b2rk1/pp1nqppp/2pbpn2/3p4/2PP4/2NBPN2/PPQ2PPP/R3K2R w KQ - 4 10",
    "r2q1rk1/pb1nbppp/1p2pn2/2pp4/2PP4/1PN1PN2/PB2BPPP/R2Q1RK1 w - - 2 10",
    "2rq1rk1/pp1nbppp/2p1pn2/3p4/2PP4/2N1PN2/PP2BPPP/2RQ1RK1 w - - 4 11",
    "r4rk1/pp1q1ppp/2n1bn2/2bpp3/4P3/2NP1N2/PPP1BPPP/R1BQ1RK1 w - - 2 10",
    "1r3rk1/1p1bqppp/p1nppn2/8/3NP3/2N1BP2/PPPQ2PP/2KR1B1R w - - 2 12",
    "r1b1r1k1/pp1nqppp/2pb1n2/3p4/3P4/2NBPN2/PPQ2PPP/R1B2RK1 w - - 6 12",
    "3r1rk1/pp2qppp/2n1pn2/2pp4/3P4/2PBPN2/PP1N1PPP/2RQ1RK1 w - - 2 12",
    "8/3r2k1/p4pp1/1p5p/1P5P/P4PP1/3R2K1/8 w - - 0 40",
    "6k1/pp3p1p/2p3p1/8/2P5/1P4P1/P4P1P/6K1 w - - 0 34",
];

pub struct BenchSummary {
    pub positions: usize,
    pub depth: i32,
    pub total_nodes: u64,
    pub elapsed_ms: u64,
    pub nps: u64,
}

pub fn run_bench(depth: i32, threads: usize, net: Arc<Network>) -> BenchSummary {
    let tt = Arc::new(TranspositionTable::new(16));
    let stop = Arc::new(AtomicBool::new(false));
    let cfg = SearchConfig {
        threads,
        move_overhead_ms: 25,
        report_uci: false,
        ..SearchConfig::default()
    };

    let start = Instant::now();
    let mut total_nodes = 0u64;

    for fen in BENCH_FENS {
        tt.clear();
        let pos = Position::from_fen(fen, false).expect("valid bench FEN");
        let hist = vec![pos.zobrist];
        let res = search_position(
            &pos,
            &hist,
            &SearchLimit::Depth(depth),
            Arc::clone(&tt),
            Arc::clone(&net),
            Arc::clone(&stop),
            &cfg,
        );
        total_nodes += res.nodes;
    }

    let elapsed_ms = start.elapsed().as_millis().max(1) as u64;
    let nps = (total_nodes * 1000) / elapsed_ms;

    BenchSummary {
        positions: BENCH_FENS.len(),
        depth,
        total_nodes,
        elapsed_ms,
        nps,
    }
}
