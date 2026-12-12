//! Issue #1135（ADR 0097 決定 6、P3-2d）。対話実行の速さの測定スクリプトが動くこと（小さな設定で実行して、
//! 各基準の行が出ること）と、測定の手順と結果の文書が残っていることを確かめる。速さそのものは試験しない
//! （数値の閾値を決めない、決定 6）。

use std::process::Command;

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");

#[test]
fn the_measurement_script_runs_and_reports_every_criterion() {
    let o = Command::new("bash")
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .env("RUNS", "1")
        .env("DEFS", "0 2")
        .env("LETS", "2")
        .env("N", "10")
        .args(["examples/16-repl-bench/measure.sh", SIGIL])
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&o.stdout);
    assert_eq!(
        o.status.code(),
        Some(0),
        "{out}{}",
        String::from_utf8_lossy(&o.stderr)
    );
    // 基準 1・2（定義 0 個と 2 個の行）、基準 3（`spin(1)` と `spin(N)`）、`sigil check` の列。
    for needle in [
        "| 0 | ",
        "| 2 | ",
        "`sigil check`",
        "`spin(1)`",
        "`spin(10)`",
        "反復の実行の分",
    ] {
        assert!(out.contains(needle), "{needle}\n{out}");
    }
}

#[test]
fn measurement_script_and_record_are_in_the_repository() {
    let root = env!("CARGO_MANIFEST_DIR");
    let script =
        std::fs::read_to_string(format!("{root}/examples/16-repl-bench/measure.sh")).unwrap();
    let doc = std::fs::read_to_string(format!("{root}/docs/repl-speed-measurement.md")).unwrap();
    // 測定環境・実行コマンド・中央値・`sigil check` の別記録・別 ADR の扱いが文書にある。
    for needle in [
        "測定環境",
        "bash examples/16-repl-bench/measure.sh",
        "中央値",
        "sigil check",
        "別 ADR",
    ] {
        assert!(doc.contains(needle), "{needle}");
    }
    // 検査を省く経路・別の実行器を使わない（測定は `sigil` の公開の呼び出しだけ）。
    assert!(!script.contains("--no-check") && !script.contains("--skip"));
}
