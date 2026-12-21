use std::io::Write;
use std::process::{Command, Stdio};

#[test]
fn uci_protocol_smoke_test() {
    let bin = env!("CARGO_BIN_EXE_phina");
    let mut child = Command::new(bin)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("failed to spawn phina binary");

    {
        let stdin = child.stdin.as_mut().expect("stdin");
        writeln!(stdin, "uci").unwrap();
        writeln!(stdin, "isready").unwrap();
        writeln!(stdin, "setoption name Hash value 16").unwrap();
        writeln!(stdin, "setoption name Threads value 1").unwrap();
        writeln!(stdin, "ucinewgame").unwrap();
        writeln!(stdin, "position startpos moves e2e4 e7e5 g1f3 b8c6").unwrap();
        writeln!(stdin, "eval").unwrap();
        writeln!(stdin, "go depth 6").unwrap();
        writeln!(stdin, "isready").unwrap();
        writeln!(stdin, "quit").unwrap();
    }

    let output = child.wait_with_output().expect("wait_with_output");
    assert!(output.status.success(), "phina exited with error");
    let stdout = String::from_utf8_lossy(&output.stdout);

    assert!(stdout.contains("id name Phina 1.0.0"), "missing id name");
    assert!(
        stdout.contains("id author Christian Ezekiel Carvajal"),
        "missing id author"
    );
    assert!(stdout.contains("uciok"), "missing uciok");
    assert!(stdout.contains("readyok"), "missing readyok");
    assert!(stdout.contains("EvalFile"), "missing EvalFile option");
    assert!(stdout.contains("Ponder"), "missing Ponder option");
    assert!(stdout.contains("MultiPV"), "missing MultiPV option");
    assert!(stdout.contains("UCI_ShowWDL"), "missing UCI_ShowWDL option");
    assert!(
        stdout.contains("NormalizeEval"),
        "missing NormalizeEval option"
    );
    assert!(
        stdout.contains("UCI_Chess960"),
        "missing UCI_Chess960 option"
    );
    assert!(stdout.contains("bestmove "), "missing bestmove");
}

#[test]
fn uci_multipv_wdl_searchmoves_and_ponder_test() {
    let bin = env!("CARGO_BIN_EXE_phina");
    let mut child = Command::new(bin)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("failed to spawn phina binary");

    {
        let stdin = child.stdin.as_mut().expect("stdin");
        writeln!(stdin, "uci").unwrap();
        writeln!(stdin, "setoption name Hash value 16").unwrap();
        writeln!(stdin, "setoption name UCI_ShowWDL value true").unwrap();
        writeln!(stdin, "setoption name NormalizeEval value true").unwrap();
        writeln!(stdin, "setoption name MultiPV value 3").unwrap();
        writeln!(stdin, "position startpos").unwrap();
        writeln!(stdin, "go depth 5").unwrap();
        writeln!(stdin, "isready").unwrap();
        // Reset MultiPV to 1 and test `go searchmoves`
        writeln!(stdin, "setoption name MultiPV value 1").unwrap();
        writeln!(stdin, "go depth 5 searchmoves a2a3 h2h3").unwrap();
        writeln!(stdin, "isready").unwrap();
        // Test `go ponder` + `ponderhit`
        writeln!(stdin, "setoption name Ponder value true").unwrap();
        writeln!(stdin, "go ponder movetime 80").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(60));
        writeln!(stdin, "ponderhit").unwrap();
        writeln!(stdin, "isready").unwrap();
        writeln!(stdin, "quit").unwrap();
    }

    let output = child.wait_with_output().expect("wait_with_output");
    assert!(output.status.success(), "phina exited with error");
    let stdout = String::from_utf8_lossy(&output.stdout);

    assert!(stdout.contains("multipv 1"), "missing multipv 1: {stdout}");
    assert!(stdout.contains("multipv 2"), "missing multipv 2: {stdout}");
    assert!(stdout.contains("multipv 3"), "missing multipv 3: {stdout}");
    assert!(stdout.contains(" wdl "), "missing wdl output: {stdout}");

    let bestmoves: Vec<&str> = stdout
        .lines()
        .filter(|l| l.starts_with("bestmove "))
        .collect();
    assert_eq!(
        bestmoves.len(),
        3,
        "expected 3 bestmove lines, got: {bestmoves:?}"
    );
    let sm_mv = bestmoves[1].split_whitespace().nth(1).unwrap_or("");
    assert!(
        sm_mv == "a2a3" || sm_mv == "h2h3",
        "searchmoves violated, got {sm_mv}"
    );
}

#[test]
fn bench_determinism_test() {
    let bin = env!("CARGO_BIN_EXE_phina");
    let out1 = Command::new(bin)
        .args(["bench", "6", "1"])
        .output()
        .expect("bench run 1");
    if !out1.status.success() {
        return; // Skip if compiled without embedded/local net
    }
    let out2 = Command::new(bin)
        .args(["bench", "6", "1"])
        .output()
        .expect("bench run 2");
    assert!(out2.status.success());

    let s1 = String::from_utf8_lossy(&out1.stdout);
    let s2 = String::from_utf8_lossy(&out2.stdout);
    let nodes1 = s1.split_whitespace().next().unwrap_or("");
    let nodes2 = s2.split_whitespace().next().unwrap_or("");
    assert!(!nodes1.is_empty());
    assert_eq!(
        nodes1, nodes2,
        "Single-thread bench node count must be deterministic: '{s1}' vs '{s2}'"
    );
}
