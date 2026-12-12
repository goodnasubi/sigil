//! Issue #1114（ADR 0096 決定 5・6、P3-1d）。速さの測定に使う基準のスクリプト 3 種が、スクリプトとして
//! 直接実行できること（`sigil <ファイル>`、必要な `--allow` を明示）、`sigil check` を通ること、
//! 測定の手順と結果の文書が残っていることを確かめる。速さそのものは試験しない（閾値を決めない、決定 6）。

use std::io::Write;
use std::process::{Command, Stdio};

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");
const DIR: &str = "examples/15-script-bench";

fn base() -> Command {
    let mut c = Command::new(SIGIL);
    c.current_dir(env!("CARGO_MANIFEST_DIR"))
        .env_remove("SIGIL_PROCESS_ALLOW");
    c
}

fn path(name: &str) -> String {
    format!("{DIR}/{name}.sigil")
}

#[test]
fn args_counts_the_arguments() {
    let o = base()
        .args([
            "--root",
            DIR,
            "--raw-argv",
            "--allow",
            "console",
            "--allow",
            "env.args",
        ])
        .arg(path("args"))
        .args(["a", "b", "c"])
        .output()
        .unwrap();
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    assert_eq!(o.stdout, b"3\n");
}

#[test]
fn stdin_count_counts_lines_and_bytes() {
    let mut child = base()
        .args(["--root", DIR, "--allow", "console"])
        .arg(path("stdin_count"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(b"ab\ncde\n").unwrap();
    let o = child.wait_with_output().unwrap();
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    // 行数 2、バイト数は改行を除いた 2 + 3。
    assert_eq!(o.stdout, b"2\n5\n");
}

#[test]
fn int_loop_sums_the_squares() {
    let o = base()
        .args(["--root", DIR, "--allow", "console", "--allow", "env.args"])
        .arg(path("int_loop"))
        .arg("10")
        .output()
        .unwrap();
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    // 0..10 の平方の和は 285。
    assert_eq!(o.stdout, b"285\n");
}

#[test]
fn benchmarks_are_denied_without_their_flags_and_pass_the_check() {
    // 許可の旗が無ければ実行前に止まる（P3-1c）。検査を省く経路は無く、`sigil check` は通る。
    for name in ["args", "stdin_count", "int_loop"] {
        let o = base()
            .args(["--root", DIR])
            .arg(path(name))
            .output()
            .unwrap();
        assert_eq!(o.status.code(), Some(70), "{name}");
        let c = base()
            .args(["check", "--root", DIR])
            .arg(path(name))
            .output()
            .unwrap();
        assert_eq!(
            c.status.code(),
            Some(0),
            "{name}: {}",
            String::from_utf8_lossy(&c.stderr)
        );
    }
}

#[test]
fn measurement_script_and_record_are_in_the_repository() {
    let root = env!("CARGO_MANIFEST_DIR");
    let script = std::fs::read_to_string(format!("{root}/{DIR}/measure.sh")).unwrap();
    let doc = std::fs::read_to_string(format!("{root}/docs/script-speed-measurement.md")).unwrap();
    for name in ["args", "stdin_count", "int_loop"] {
        assert!(script.contains(&format!("run_row {name} ")), "{name}");
        assert!(doc.contains(&format!("{name}.sigil")), "{name}");
    }
    // 測定環境・実行コマンド・中央値・`sigil check` の別記録が文書にある。
    for needle in [
        "測定環境",
        "bash examples/15-script-bench/measure.sh",
        "中央値",
        "sigil check",
        "別 ADR",
    ] {
        assert!(doc.contains(needle), "{needle}");
    }
    // 検査を省く経路・別の実行器を加えていない（測定は `sigil` の公開の呼び出しだけ）。
    assert!(!script.contains("--no-check") && !script.contains("--skip"));
}
