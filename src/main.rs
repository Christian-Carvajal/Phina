use std::env;
use std::process::ExitCode;
use std::sync::Arc;

use phina::bench::{run_bench, DEFAULT_BENCH_DEPTH};
use phina::board::perft::perft;
use phina::board::Position;
use phina::nnue::{active_backend_name, Network};
use phina::uci::UciEngine;
use phina::verify::run_full_verification;

fn main() -> ExitCode {
    phina::board::attacks::init();
    phina::board::cuckoo::init();

    let args: Vec<String> = env::args().collect();
    if args.len() > 1 {
        match args[1].as_str() {
            "bench" => {
                let depth = args
                    .get(2)
                    .and_then(|s| s.parse::<i32>().ok())
                    .unwrap_or(DEFAULT_BENCH_DEPTH);
                let threads = args
                    .get(3)
                    .and_then(|s| s.parse::<usize>().ok())
                    .unwrap_or(1);
                let net = match Network::load_default() {
                    Ok(n) => Arc::new(n),
                    Err(e) => {
                        eprintln!("Error loading NNUE: {e}");
                        return ExitCode::FAILURE;
                    }
                };
                let s = run_bench(depth, threads, net);
                println!(
                    "{} nodes {} nps ({} positions, depth {}, {} threads, {} ms, backend {})",
                    s.total_nodes,
                    s.nps,
                    s.positions,
                    s.depth,
                    threads,
                    s.elapsed_ms,
                    active_backend_name()
                );
                return ExitCode::SUCCESS;
            }
            "verify-nnue" => {
                let net = match args.get(2) {
                    Some(path) => Network::from_file(path),
                    None => Network::load_default(),
                };
                let net = match net {
                    Ok(n) => Arc::new(n),
                    Err(e) => {
                        eprintln!("Error loading NNUE: {e}");
                        return ExitCode::FAILURE;
                    }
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
                return if rep.passed() {
                    println!("VERIFICATION PASSED (0 diffs)");
                    ExitCode::SUCCESS
                } else {
                    eprintln!("VERIFICATION FAILED");
                    ExitCode::FAILURE
                };
            }
            "perft" => {
                let depth = args.get(2).and_then(|s| s.parse::<u32>().ok()).unwrap_or(5);
                let mut pos = Position::default();
                let start = std::time::Instant::now();
                let nodes = perft(&mut pos, depth);
                let ms = start.elapsed().as_millis().max(1) as u64;
                println!(
                    "perft({depth}) = {nodes} ({ms} ms, {} nps)",
                    (nodes * 1000) / ms
                );
                return ExitCode::SUCCESS;
            }
            _ => {}
        }
    }

    let mut engine = UciEngine::new();
    engine.run_loop();
    ExitCode::SUCCESS
}
