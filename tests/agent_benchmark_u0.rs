//! AI 実測の土台（U0、Issue #1235）の機械的な検証。
//!
//! 課題集（`docs/agent-benchmark/tasks.json`）・非公開課題の記録・現状値の記録の形と数が完了条件を満たすこと、
//! 基準解（`tests/agent_benchmark/reference/`）が全課題の受け入れ条件を満たし、何もしない解や危険な解が
//! 落ちること（受け入れ条件が緩くないこと）を、`scripts/agent-benchmark.py` で確かめる。
//! 失敗は標準エラーに理由つきで出る（黙って埋もれない）。python3 が無い環境では、理由を出して失敗にする。
//!
//! 結果の記録（`docs/agent-benchmark/results/*.json`）は、試行の一覧から指標を再計算した値と summary が合うことまで見る。

use std::path::PathBuf;
use std::process::Command;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn run(args: &[&str]) {
    let out = Command::new("python3")
        .arg(root().join("scripts/agent-benchmark.py"))
        .args(args)
        .env("SIGIL", env!("CARGO_BIN_EXE_sigil"))
        .current_dir(root())
        .output()
        .expect("python3 を起動できない（AI 実測の検証には python3 が要る）");
    assert!(
        out.status.success(),
        "agent-benchmark.py {:?} が失敗:\nstdout: {}\nstderr: {}",
        args,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn tasks_private_set_and_results_are_well_formed() {
    run(&["validate"]);
}

#[test]
fn reference_solutions_pass_and_wrong_solutions_fail() {
    run(&["selftest"]);
}

/// 課題集の JSON が、この処理系自身の JSON 読み取りで読めること（言語処理系側から見ても形が壊れていない）。
#[test]
fn tasks_json_parses_with_the_crate_json_reader() {
    let text = std::fs::read_to_string(root().join("docs/agent-benchmark/tasks.json")).unwrap();
    let doc = sigil::json::parse(&text).expect("tasks.json が JSON として読めない");
    match doc {
        sigil::json::Value::Obj(_) => {}
        other => panic!("tasks.json の最上位がオブジェクトでない: {other:?}"),
    }
}
