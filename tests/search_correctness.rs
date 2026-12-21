use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use phina::board::cuckoo::has_upcoming_repetition;
use phina::board::Position;
use phina::nnue::Network;
use phina::search::tt::TranspositionTable;
use phina::search::{search_position, SearchConfig};
use phina::time::SearchLimit;
use phina::types::is_mate_score;

#[test]
fn winning_side_avoids_threefold_repetition() {
    let Ok(net) = Network::load_default() else {
        return;
    };
    let net = Arc::new(net);
    let tt = Arc::new(TranspositionTable::new(16));
    let stop = Arc::new(AtomicBool::new(false));
    let cfg = SearchConfig {
        threads: 1,
        move_overhead_ms: 25,
        report_uci: false,
        ..SearchConfig::default()
    };

    // White is up a full queen; a reversible 4-ply loop already occurred in history.
    let mut pos = Position::from_fen("7k/3Q4/6K1/8/8/8/8/8 w - - 4 40", false).unwrap();
    let mut hist = vec![pos.zobrist];
    for uci in ["d7e7", "h8g8", "e7d7", "g8h8"] {
        let mv = pos.parse_uci_move(uci).unwrap();
        pos.make_move(mv);
        hist.push(pos.zobrist);
    }

    let res = search_position(&pos, &hist, &SearchLimit::Depth(6), tt, net, stop, &cfg);
    assert!(
        res.score > 1000,
        "Winning side blundered into draw/low score: {} (bestmove {:?})",
        res.score,
        res.best_move
    );
}

#[test]
fn losing_side_finds_perpetual_check_repetition() {
    let Ok(net) = Network::load_default() else {
        return;
    };
    let net = Arc::new(net);
    let tt = Arc::new(TranspositionTable::new(16));
    let stop = Arc::new(AtomicBool::new(false));
    let cfg = SearchConfig {
        threads: 1,
        move_overhead_ms: 25,
        report_uci: false,
        ..SearchConfig::default()
    };

    // Black threatens Rc1+ mate and is up two rooks + two pawns; White forces Qg5+-Kh8-Qf6+-Kg8 perpetual.
    let perp = Position::from_fen("5rk1/5p1p/8/Q7/8/8/1rr5/7K w - - 0 40", false).unwrap();
    let hist = vec![perp.zobrist];

    let res = search_position(&perp, &hist, &SearchLimit::Depth(8), tt, net, stop, &cfg);
    assert!(
        res.score.abs() < 200,
        "Losing side missed perpetual check draw: score={} best={:?}",
        res.score,
        res.best_move
    );
}

#[test]
fn fifty_move_rule_prioritizes_checkmate() {
    let Ok(net) = Network::load_default() else {
        return;
    };
    let net = Arc::new(net);
    let tt = Arc::new(TranspositionTable::new(16));
    let stop = Arc::new(AtomicBool::new(false));
    let cfg = SearchConfig {
        threads: 1,
        move_overhead_ms: 25,
        report_uci: false,
        ..SearchConfig::default()
    };

    // White plays Qg7# on halfmove clock 99 -> resulting position has halfmove = 100 AND is checkmate!
    let pos = Position::from_fen("6k1/8/5QK1/8/8/8/8/8 w - - 99 90", false).unwrap();
    let hist = vec![pos.zobrist];
    let res = search_position(&pos, &hist, &SearchLimit::Depth(4), tt, net, stop, &cfg);
    assert!(
        is_mate_score(res.score) && res.score > 0,
        "Mate on move 50 (halfmove=100) must score as mate, got {}",
        res.score
    );
}

#[test]
fn cuckoo_detects_upcoming_reversible_repetition() {
    let mut pos = Position::from_fen("4k3/8/8/8/8/8/8/4K1N1 w - - 0 1", false).unwrap();
    let mut hist = vec![pos.zobrist];
    for uci in ["g1f3", "e8e7", "f3g1"] {
        let mv = pos.parse_uci_move(uci).unwrap();
        pos.make_move(mv);
        hist.push(pos.zobrist);
    }
    assert!(has_upcoming_repetition(&pos, &hist, 3));
}

#[test]
fn threefold_repetition_after_double_pawn_push_without_legal_ep() {
    // Regression test: double pawn push (g7g5) with no legal EP capture must NOT
    // pollute the Zobrist key, so a 4-ply loop returning to the post-g7g5 board
    // matches identically for 3-fold repetition detection.
    let mut pos = Position::from_fen(
        "r3r3/pppk2p1/2np3p/n4b2/P2Pp2P/2P5/B4PP1/R1B1R1K1 b - - 0 20",
        false,
    )
    .unwrap();
    let mv_g5 = pos.parse_uci_move("g7g5").unwrap();
    pos.make_move(mv_g5);
    assert_eq!(
        pos.ep_sq,
        phina::types::NO_SQ,
        "pseudo-EP square without legal capture must stay cleared"
    );
    let key_after_g5 = pos.zobrist;

    for uci in ["c1d2", "f5g6", "d2c1", "g6f5"] {
        let mv = pos.parse_uci_move(uci).unwrap();
        pos.make_move(mv);
    }
    assert_eq!(
        pos.zobrist, key_after_g5,
        "Zobrist key after reversible 4-ply loop must match position right after g7g5"
    );
}
