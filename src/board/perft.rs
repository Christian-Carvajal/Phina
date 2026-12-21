use crate::board::movegen::generate_legal;
use crate::board::Position;

pub fn perft(pos: &mut Position, depth: u32) -> u64 {
    if depth == 0 {
        return 1;
    }
    let moves = generate_legal(pos);
    if depth == 1 {
        return moves.len() as u64;
    }
    let mut nodes = 0u64;
    for &mv in moves.as_slice() {
        let undo = pos.make_move(mv);
        nodes += perft(pos, depth - 1);
        pos.unmake_move(mv, &undo);
    }
    nodes
}

pub fn divide(pos: &mut Position, depth: u32) -> (u64, Vec<(String, u64)>) {
    let moves = generate_legal(pos);
    let mut total = 0u64;
    let mut lines = Vec::with_capacity(moves.len());
    for &mv in moves.as_slice() {
        let count = if depth <= 1 {
            1
        } else {
            let undo = pos.make_move(mv);
            let n = perft(pos, depth - 1);
            pos.unmake_move(mv, &undo);
            n
        };
        total += count;
        lines.push((mv.to_uci(pos.chess960), count));
    }
    (total, lines)
}
