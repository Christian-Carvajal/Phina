use phina::board::perft::perft;
use phina::board::{Position, STARTPOS_FEN};

#[test]
fn perft_startpos() {
    let mut pos = Position::from_fen(STARTPOS_FEN, false).unwrap();
    assert_eq!(perft(&mut pos, 1), 20);
    assert_eq!(perft(&mut pos, 2), 400);
    assert_eq!(perft(&mut pos, 3), 8_902);
    assert_eq!(perft(&mut pos, 4), 197_281);
    assert_eq!(perft(&mut pos, 5), 4_865_609);
}

#[test]
fn perft_kiwipete() {
    let mut pos = Position::from_fen(
        "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
        false,
    )
    .unwrap();
    assert_eq!(perft(&mut pos, 1), 48);
    assert_eq!(perft(&mut pos, 2), 2_039);
    assert_eq!(perft(&mut pos, 3), 97_862);
    assert_eq!(perft(&mut pos, 4), 4_085_603);
}

#[test]
fn perft_standard_tricky_positions() {
    // Position 3: en-passant horizontal pin & endgame
    let mut p3 = Position::from_fen("8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1", false).unwrap();
    assert_eq!(perft(&mut p3, 1), 14);
    assert_eq!(perft(&mut p3, 2), 191);
    assert_eq!(perft(&mut p3, 3), 2_812);
    assert_eq!(perft(&mut p3, 4), 43_238);
    assert_eq!(perft(&mut p3, 5), 674_624);

    // Position 4: promotions and checks
    let mut p4 = Position::from_fen(
        "r3k2r/Pppp1ppp/1b3nbN/nP6/BBP1P3/q4N2/Pp1P2PP/R2Q1RK1 w kq - 0 1",
        false,
    )
    .unwrap();
    assert_eq!(perft(&mut p4, 1), 6);
    assert_eq!(perft(&mut p4, 2), 264);
    assert_eq!(perft(&mut p4, 3), 9_467);
    assert_eq!(perft(&mut p4, 4), 422_333);

    // Position 5: Edwards tricky position
    let mut p5 = Position::from_fen(
        "rnbq1k1r/pp1Pbppp/2p5/8/2B5/8/PPP1NnPP/RNBQK2R w KQ - 1 8",
        false,
    )
    .unwrap();
    assert_eq!(perft(&mut p5, 1), 44);
    assert_eq!(perft(&mut p5, 2), 1_486);
    assert_eq!(perft(&mut p5, 3), 62_379);
    assert_eq!(perft(&mut p5, 4), 2_103_487);

    // Position 6: Steven Edwards symmetrical middlegame
    let mut p6 = Position::from_fen(
        "r4rk1/1pp1qppp/p1np1n2/2b1p1B1/2B1P1b1/P1NP1N2/1PP1QPPP/R4RK1 w - - 0 10",
        false,
    )
    .unwrap();
    assert_eq!(perft(&mut p6, 1), 46);
    assert_eq!(perft(&mut p6, 2), 2_079);
    assert_eq!(perft(&mut p6, 3), 89_890);
    assert_eq!(perft(&mut p6, 4), 3_894_594);
}

#[test]
fn perft_chess960_castling_and_edge_cases() {
    // Verified Chess960 / FRC perft test cases (pinned castling rook, overlapping king/rook moves,
    // and Reinhard Scharnagl's published FRC reference position).
    let cases = [
        // Chess960 start position #0 (BBQNNRKR)
        (
            "bbqnnrkr/pppppppp/8/8/8/8/PPPPPPPP/BBQNNRKR w HFhf - 0 1",
            1,
            20,
        ),
        (
            "bbqnnrkr/pppppppp/8/8/8/8/PPPPPPPP/BBQNNRKR w HFhf - 0 1",
            2,
            400,
        ),
        (
            "bbqnnrkr/pppppppp/8/8/8/8/PPPPPPPP/BBQNNRKR w HFhf - 0 1",
            3,
            9_006,
        ),
        // Castling rook pinned on rank (c1 rook pinned by a1 rook; O-O-O d1->c1 exposes king)
        ("4k3/8/8/8/8/8/8/r1RK4 w C - 0 1", 1, 6),
        // King already on c1, rook on b1; O-O-O moves rook b1->d1 while king stays on c1
        ("4k3/8/8/8/8/8/8/1RK5 w B - 0 1", 1, 13),
        // King on f1, rook on g1; O-O swaps king f1->g1 and rook g1->f1
        ("4k3/8/8/8/8/8/8/5KR1 w G - 0 1", 1, 13),
        // Reinhard Scharnagl published FRC reference perft (depth 1=23, 2=522, 5=7,096,972)
        (
            "r1k1r2q/p1ppp1pp/8/8/8/8/P1PPP1PP/R1K1R2Q w EAea - 0 1",
            1,
            23,
        ),
        (
            "r1k1r2q/p1ppp1pp/8/8/8/8/P1PPP1PP/R1K1R2Q w EAea - 0 1",
            2,
            522,
        ),
        (
            "r1k1r2q/p1ppp1pp/8/8/8/8/P1PPP1PP/R1K1R2Q w EAea - 0 1",
            5,
            7_096_972,
        ),
    ];

    for (fen, depth, expected) in cases {
        let mut pos = Position::from_fen(fen, true).unwrap();
        let got = perft(&mut pos, depth);
        assert_eq!(
            got, expected,
            "Chess960 perft failed for {fen} depth {depth}"
        );
    }
}

#[test]
fn zobrist_make_unmake_integrity() {
    let mut pos = Position::from_fen(
        "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
        false,
    )
    .unwrap();
    let orig_z = pos.zobrist;
    let orig_p = pos.pawn_key;
    let orig_np = pos.non_pawn_key;
    let orig_fen = pos.to_fen();

    let moves = phina::board::movegen::generate_legal(&pos);
    for &mv in moves.as_slice() {
        let undo = pos.make_move(mv);
        let inc_z = pos.zobrist;
        let inc_p = pos.pawn_key;
        let inc_np = pos.non_pawn_key;
        pos.recompute_keys();
        assert_eq!(inc_z, pos.zobrist, "Zobrist mismatch after {:?}", mv);
        assert_eq!(inc_p, pos.pawn_key, "Pawn key mismatch after {:?}", mv);
        assert_eq!(
            inc_np, pos.non_pawn_key,
            "Non-pawn key mismatch after {:?}",
            mv
        );
        pos.unmake_move(mv, &undo);
        assert_eq!(pos.zobrist, orig_z);
        assert_eq!(pos.pawn_key, orig_p);
        assert_eq!(pos.non_pawn_key, orig_np);
        assert_eq!(pos.to_fen(), orig_fen);
    }
}

#[test]
fn perft_dfrc_asymmetric_positions_and_zobrist() {
    // Double Fischer Random Chess (DFRC): White and Black have independent back-rank setups
    // and Shredder-FEN castling files.
    let mut start_dfrc = Position::from_fen(
        "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/BBQNNRKR w FHah - 0 1",
        true,
    )
    .expect("valid DFRC startpos");
    assert_eq!(perft(&mut start_dfrc, 1), 20);
    assert_eq!(perft(&mut start_dfrc, 2), 400);

    // Asymmetric DFRC castling overlap + check-path test:
    // White: King b1, Rooks a1/f1 (AF). Black: King g8, Rooks c8/h8 (ch), pawn on c7 shielding c1.
    let mut pos = Position::from_fen("2r3kr/2p5/8/8/8/8/8/RK3R2 w AFch - 0 1", true)
        .expect("valid asymmetric DFRC FEN");
    let orig_z = pos.zobrist;
    let orig_p = pos.pawn_key;
    let orig_np = pos.non_pawn_key;
    let orig_fen = pos.to_fen();

    let legal = phina::board::movegen::generate_legal(&pos);
    let uci_moves: Vec<String> = legal.as_slice().iter().map(|m| m.to_uci(true)).collect();
    assert!(
        uci_moves.iter().any(|m| m == "b1f1"),
        "expected DFRC White O-O (b1f1) in {uci_moves:?}"
    );
    assert!(
        uci_moves.iter().any(|m| m == "b1a1"),
        "expected DFRC White O-O-O (b1a1) in {uci_moves:?}"
    );

    // Verify Zobrist/pawn/non-pawn make-unmake integrity on every legal move including DFRC castles
    for &mv in legal.as_slice() {
        let undo = pos.make_move(mv);
        let inc_z = pos.zobrist;
        let inc_p = pos.pawn_key;
        let inc_np = pos.non_pawn_key;
        pos.recompute_keys();
        assert_eq!(inc_z, pos.zobrist, "DFRC Zobrist mismatch after {:?}", mv);
        assert_eq!(inc_p, pos.pawn_key, "DFRC pawn key mismatch after {:?}", mv);
        assert_eq!(
            inc_np, pos.non_pawn_key,
            "DFRC non-pawn key mismatch after {:?}",
            mv
        );

        // After White O-O-O (b1a1 -> Kb1->c1, Ra1->d1), d1 rook attacks d8 so Black O-O-O (g8c8)
        // is blocked while Black O-O (g8h8, king stays on g8 and rook h8->f8) stays legal.
        if mv.to_uci(true) == "b1a1" {
            let reply = phina::board::movegen::generate_legal(&pos);
            let reply_uci: Vec<String> = reply.as_slice().iter().map(|m| m.to_uci(true)).collect();
            assert!(
                reply_uci.iter().any(|m| m == "g8h8"),
                "expected DFRC Black O-O (g8h8) after b1a1, got {reply_uci:?}"
            );
            assert!(
                !reply_uci.iter().any(|m| m == "g8c8"),
                "DFRC Black O-O-O (g8c8) must be illegal when White rook controls d8"
            );
        }

        pos.unmake_move(mv, &undo);
        assert_eq!(pos.zobrist, orig_z);
        assert_eq!(pos.pawn_key, orig_p);
        assert_eq!(pos.non_pawn_key, orig_np);
        assert_eq!(pos.to_fen(), orig_fen);
    }
}
