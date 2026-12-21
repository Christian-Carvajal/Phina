use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use crate::bench::BENCH_FENS;
use crate::board::movegen::generate_legal;
use crate::board::Position;
use crate::nnue::{evaluate_scalar, EvaluatorState, Network};
use crate::search::tt::TranspositionTable;
use crate::search::{search_position, SearchConfig};
use crate::time::SearchLimit;

/// Extra diverse FENs covering promotions, en passant, castling, Chess960, all 16 king buckets,
/// mirror flips, and all 8 output buckets (2..32 pieces).
pub const EXTRA_PARITY_FENS: &[(&str, bool)] = &[
    // All 8 output buckets & king positions across ranks 1..8 and files a..h
    ("4k3/8/8/8/8/8/8/4K3 w - - 0 1", false),
    ("7k/8/8/8/8/8/8/K7 b - - 0 1", false),
    ("k7/8/8/8/8/8/P7/7K w - - 0 1", false),
    ("8/8/3k4/8/8/3K4/4P3/8 w - - 0 1", false),
    ("8/4k3/8/3pP3/8/8/4K3/8 w - d6 0 1", false),
    ("8/2P5/8/8/4k3/8/2p5/4K3 w - - 0 1", false),
    ("8/1k6/8/2pP4/8/6K1/8/8 w - c6 0 1", false),
    ("6k1/5p1p/6p1/8/8/1B3N2/5PPP/6K1 w - - 0 1", false),
    ("1k6/1p6/1P6/8/4r3/8/5R2/6K1 b - - 0 1", false),
    ("8/8/1p2k3/1P2p3/4K3/8/8/8 w - - 0 1", false),
    ("2k5/p7/8/1P6/8/8/6P1/5K2 b - - 0 1", false),
    ("8/6k1/5p2/4p3/3P4/2K5/8/8 w - - 0 1", false),
    ("8/3k4/8/2K5/8/8/1Q6/7q w - - 0 1", false),
    ("4r1k1/pp3ppp/8/8/8/8/PP3PPP/3R2K1 w - - 0 1", false),
    (
        "2r3k1/1b3ppp/p3p3/1p6/8/1P2P3/PB3PPP/2R3K1 b - - 0 1",
        false,
    ),
    ("r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1", false),
    ("r3k2r/8/8/8/8/8/8/R3K2R b KQkq - 0 1", false),
    ("1r2k2r/pppppppp/8/8/8/8/PPPPPPPP/1R2K2R w KQkq - 0 1", true),
    // King on ranks 3, 4, 5, 6, 7, 8 (testing all 16 king buckets + left/right mirror flips)
    ("8/8/8/3k4/8/2K5/4P3/8 w - - 0 1", false),
    ("8/8/8/5k2/8/5K2/4P3/8 b - - 0 1", false),
    ("8/8/2k5/8/2K5/8/4P3/8 w - - 0 1", false),
    ("8/8/5k2/8/6K1/8/4P3/8 w - - 0 1", false),
    ("8/3k4/8/2K5/8/8/4P3/8 w - - 0 1", false),
    ("8/5k2/8/6K1/8/8/4P3/8 b - - 0 1", false),
    ("8/8/2K5/8/8/2k5/4p3/8 w - - 0 1", false),
    ("8/8/6K1/8/8/6k1/4p3/8 b - - 0 1", false),
    ("8/2K5/8/8/8/8/2k5/8 w - - 0 1", false),
    ("8/6K1/8/8/8/8/6k1/8 b - - 0 1", false),
    ("2K5/8/8/8/8/8/8/2k5 w - - 0 1", false),
    ("6K1/8/8/8/8/8/8/6k1 b - - 0 1", false),
    ("3k4/8/8/8/8/8/1K6/8 w - - 0 1", false),
    ("5k2/8/8/8/8/8/6K1/8 w - - 0 1", false),
    ("1k6/8/8/8/8/8/3K4/8 b - - 0 1", false),
    ("7k/8/8/8/8/8/4K3/8 w - - 0 1", false),
    ("8/1k6/8/8/4K3/8/8/8 w - - 0 1", false),
    ("8/6k1/8/8/1K6/8/8/8 b - - 0 1", false),
    // Promotions, discovered checks, crowded middlegames, opposite-side castling
    ("n1n5/PPPk4/8/8/8/8/4Kppp/5N1N b - - 0 1", false),
    ("n1n5/PPPk4/8/8/8/8/4Kppp/5N1N w - - 0 1", false),
    (
        "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R b KQkq - 0 1",
        false,
    ),
    (
        "rnbq1k1r/pp1Pbppp/2p5/8/2B5/8/PPP1NnPP/RNBQK2R b KQ - 1 8",
        false,
    ),
    (
        "r1bq1rk1/ppp2ppp/2n5/3pP3/1b1P4/2N2N2/PPP2PPP/R1BQKB1R w KQ d6 0 7",
        false,
    ),
    (
        "r2q1rk1/ppp2ppp/2n1bn2/3pp3/1b1P4/2NBPN2/PPP2PPP/R1BQK2R w KQ - 2 7",
        false,
    ),
    (
        "2kr3r/ppp2ppp/2n1bn2/3q4/3P4/2N1BN2/PPP2PPP/2KR3R w - - 0 11",
        false,
    ),
    (
        "2kr3r/ppp2ppp/2n1bn2/3q4/3P4/2N1BN2/PPP2PPP/R2Q1RK1 b - - 0 11",
        false,
    ),
    (
        "r1bq1rk1/pppp1ppp/2n2n2/2b1p3/4P3/2NP1N2/PPP2PPP/R1BQKB1R w KQ - 2 5",
        false,
    ),
    (
        "r2qkb1r/pp1npppp/2p2n2/3p4/2PP4/2N2N2/PP2PPPP/R1BQKB1R w KQkq - 0 5",
        false,
    ),
    (
        "r3kb1r/pp1n1ppp/2p1pn2/q2p4/2PP4/2N1PN2/PP3PPP/R1BQKB1R w KQkq - 0 7",
        false,
    ),
    (
        "r1b1kb1r/ppq2ppp/2nppn2/8/2BNP3/2N5/PPP2PPP/R1BQK2R w KQkq - 0 7",
        false,
    ),
    // Chess960 / FRC castling positions (Shredder FEN + standard letters)
    (
        "rkqbnrnb/pppppppp/8/8/8/8/PPPPPPPP/RKQBNRNB w AFaf - 0 1",
        true,
    ),
    (
        "bbqnnrkr/pppppppp/8/8/8/8/PPPPPPPP/BBQNNRKR w HFhf - 0 1",
        true,
    ),
    (
        "rnbkqbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBKQBNR w HAha - 0 1",
        true,
    ),
    (
        "qnbrkrbn/pppppppp/8/8/8/8/PPPPPPPP/QNBRKRBN w FDfd - 0 1",
        true,
    ),
    (
        "brkqnnrb/pppppppp/8/8/8/8/PPPPPPPP/BRKQNNRB w GBgb - 0 1",
        true,
    ),
    (
        "nrkqrbbn/pppppppp/8/8/8/8/PPPPPPPP/NRKQRBBN w EBeb - 0 1",
        true,
    ),
    (
        "rnqkrbbn/pppppppp/8/8/8/8/PPPPPPPP/RNQKRBBN w EAea - 0 1",
        true,
    ),
    (
        "bbrnkrqn/pppppppp/8/8/8/8/PPPPPPPP/BBRNKRQN w FCfc - 0 1",
        true,
    ),
    (
        "r1k1r3/pp1n1ppp/2p1pn2/3p4/3P4/2N1PN2/PP3PPP/R1K1R3 w AEae - 0 12",
        true,
    ),
    (
        "1rk2r2/pp1n1ppp/2p1pn2/3p4/3P4/2N1PN2/PP3PPP/1RK2R2 b FBfb - 0 12",
        true,
    ),
    (
        "2kr1r2/pp2qppp/2n1pn2/3p4/3P4/2N1PN2/PPQ2PPP/2KR1R2 w FDfd - 0 14",
        true,
    ),
    (
        "3rkr2/ppp2ppp/2n1bn2/3p4/3P4/2N1BN2/PPP2PPP/3RKR2 w FDfd - 0 10",
        true,
    ),
    // Extra tactical & endgame edge cases (pushing total well over 120 FENs)
    (
        "r1bqk2r/pppp1Npp/2n2n2/2b1p3/2B1P3/8/PPPP1PPP/RNBQK2R b KQkq - 0 5",
        false,
    ),
    (
        "r1b1k2r/ppppnppp/2n2q2/2b5/3NP3/2P1B3/PP3PPP/RN1QKB1R w KQkq - 1 7",
        false,
    ),
    (
        "r2q1rk1/ppp1bppp/2n5/3pPb2/3Pn3/2N2N2/PPP1BPPP/R1BQ1RK1 w - - 5 9",
        false,
    ),
    (
        "r3r1k1/pppb1ppp/2n2q2/3p4/3P4/2PB1N2/PP3PPP/R1BQR1K1 b - - 0 12",
        false,
    ),
    (
        "2rr2k1/pp3ppp/2n1p3/2bp4/4P3/2P2N2/PP1B1PPP/2RR2K1 w - - 0 16",
        false,
    ),
    (
        "4rrk1/pp3ppp/2p2q2/3p4/3P4/2PB1Q2/PP3PPP/4RRK1 w - - 0 18",
        false,
    ),
    ("6k1/5p1p/p2p2p1/1p1P4/1P2P3/P4P2/6PP/6K1 b - - 0 32", false),
    ("8/p4pk1/1p4p1/2p4p/2P4P/1P4P1/P4PK1/8 b - - 0 36", false),
    ("8/2k5/3p4/2pP1p2/2P2P2/3K4/8/8 w - - 0 42", false),
    ("8/8/4kpp1/3p3p/3P3P/4KPP1/8/8 b - - 0 45", false),
    (
        "4k3/2r2p2/p3p1p1/1p5p/1P5P/P3P1P1/2R2P2/4K3 w - - 0 30",
        false,
    ),
    ("1k6/1pp5/p7/8/8/P7/1PP5/1K6 w - - 0 38", false),
    ("7k/5Q2/6K1/8/8/8/8/8 b - - 0 50", false),
    ("7k/5R2/6K1/8/8/8/8/8 b - - 0 50", false),
    ("6k1/4B3/5NK1/8/8/8/8/8 b - - 0 50", false),
    (
        "r1bqkbnr/pppp1ppp/2n5/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R w KQkq - 2 3",
        false,
    ),
];

pub struct VerificationReport {
    pub fens_tested: usize,
    pub scalar_vs_simd_max_diff: i32,
    pub symmetry_max_diff: i32,
    pub perft_walk_nodes: u64,
    pub perft_walk_diffs: u64,
    pub smp_audit_evals: u64,
    pub smp_audit_diffs: u64,
}

impl VerificationReport {
    pub fn passed(&self) -> bool {
        self.scalar_vs_simd_max_diff == 0
            && self.symmetry_max_diff == 0
            && self.perft_walk_diffs == 0
            && self.smp_audit_diffs == 0
    }
}

pub fn run_full_verification(net: Arc<Network>) -> VerificationReport {
    let mut fens: Vec<(&str, bool)> = BENCH_FENS.iter().map(|&f| (f, false)).collect();
    fens.extend_from_slice(EXTRA_PARITY_FENS);

    let mut eval_state = EvaluatorState::new();
    let mut scalar_vs_simd_max_diff = 0i32;
    let mut symmetry_max_diff = 0i32;

    for &(fen, frc) in &fens {
        let pos = Position::from_fen(fen, frc).expect("valid parity FEN");
        let s_eval = evaluate_scalar(&pos, &net.data);

        eval_state.clear_stack();
        let simd_eval = eval_state.evaluate_raw(&pos, 0, &net);
        let diff = (s_eval - simd_eval).abs();
        if diff > scalar_vs_simd_max_diff {
            scalar_vs_simd_max_diff = diff;
        }

        // Color symmetry check
        let mirrored = pos.mirror_colors();
        let m_eval = evaluate_scalar(&mirrored, &net.data);
        let sym_diff = (s_eval - m_eval).abs();
        if sym_diff > symmetry_max_diff {
            symmetry_max_diff = sym_diff;
        }
    }

    // Incremental vs Fresh walk across deep perft trees (standard, Kiwipete, promo/EP, Chess960)
    let walk_roots = [
        (
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
            false,
            3,
        ),
        (
            "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
            false,
            2,
        ),
        ("8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1", false, 3),
        ("n1n5/PPPk4/8/8/8/8/4Kppp/5N1N b - - 0 1", false, 2),
        (
            "rkqbnrnb/pppppppp/8/8/8/8/PPPPPPPP/RKQBNRNB w AFaf - 0 1",
            true,
            2,
        ),
        (
            "r1k1r3/pp1n1ppp/2p1pn2/3p4/3P4/2N1PN2/PP3PPP/R1K1R3 w AEae - 0 12",
            true,
            2,
        ),
    ];

    let mut perft_walk_nodes = 0u64;
    let mut perft_walk_diffs = 0u64;

    for &(fen, frc, depth) in &walk_roots {
        let mut pos = Position::from_fen(fen, frc).expect("valid walk FEN");
        eval_state.clear_stack();
        walk_and_verify(
            &mut pos,
            0,
            depth,
            &mut eval_state,
            &net,
            &mut perft_walk_nodes,
            &mut perft_walk_diffs,
        );
    }

    // Multi-threaded Lazy SMP incremental parity audit (4 threads)
    let tt = Arc::new(TranspositionTable::new(16));
    let stop = Arc::new(AtomicBool::new(false));
    let smp_pos = Position::from_fen(
        "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
        false,
    )
    .expect("valid Kiwipete");
    let hist = vec![smp_pos.zobrist];
    let smp_cfg = SearchConfig {
        threads: 4,
        move_overhead_ms: 25,
        report_uci: false,
        audit_nnue_parity: true,
        ..SearchConfig::default()
    };
    let smp_res = search_position(
        &smp_pos,
        &hist,
        &SearchLimit::Depth(7),
        tt,
        net,
        stop,
        &smp_cfg,
    );

    VerificationReport {
        fens_tested: fens.len(),
        scalar_vs_simd_max_diff,
        symmetry_max_diff,
        perft_walk_nodes,
        perft_walk_diffs,
        smp_audit_evals: smp_res.audit_evals,
        smp_audit_diffs: smp_res.audit_diffs,
    }
}

fn walk_and_verify(
    pos: &mut Position,
    ply: usize,
    depth: u32,
    eval_state: &mut EvaluatorState,
    net: &Network,
    nodes: &mut u64,
    diffs: &mut u64,
) {
    // Deliberately skip evaluating some intermediate plies (ply % 2 == 1 when depth > 0)
    // to exercise lazy multi-ply ancestor diffing and Finny table refreshes!
    if depth == 0 || ply.is_multiple_of(2) {
        let inc = eval_state.evaluate_raw(pos, ply, net);
        let fresh = evaluate_scalar(pos, &net.data);
        *nodes += 1;
        if inc != fresh {
            *diffs += 1;
        }
    }

    if depth == 0 {
        return;
    }

    let moves = generate_legal(pos);
    for &mv in moves.as_slice() {
        let undo = pos.make_move(mv);
        eval_state.push_ply(ply);
        walk_and_verify(pos, ply + 1, depth - 1, eval_state, net, nodes, diffs);
        pos.unmake_move(mv, &undo);
    }
}
