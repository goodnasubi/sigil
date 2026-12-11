//! Issue #1118（ADR 0097 決定 1・3・4・5、P3-2a）。`sigil repl` の入口と式の評価。
//! セッションの定義（`fn`・`let`）は持たない（P3-2b・c）。

use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");

fn repl(input: &str, args: &[&str]) -> Output {
    let mut child = Command::new(SIGIL)
        .arg("repl")
        .args(args)
        .env_remove("SIGIL_PROCESS_ALLOW")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn repl_bytes(input: &[u8], args: &[&str]) -> Output {
    let mut child = Command::new(SIGIL)
        .arg("repl")
        .args(args)
        .env_remove("SIGIL_PROCESS_ALLOW")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    child.wait_with_output().unwrap()
}

fn code(o: &Output) -> Option<i32> {
    o.status.code()
}
fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}
fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

/// 同じ式を `sigil run` で評価するための 1 ファイルの作業場。
struct Work {
    root: PathBuf,
}

impl Work {
    fn new(tag: &str) -> Self {
        let root = std::env::temp_dir().join(format!("sigil_1118_{tag}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        Self { root }
    }

    fn run_expr(&self, ret: &str, expr: &str) -> Output {
        let src = format!(
            "module m\n  targets server\n  trust none\n\npub fn main() -> {ret}\n  intent \"比較用\"\n  requires none\n  ensures none\n  effects none\n{{\n  let value = {expr};\n  return value;\n}}\n"
        );
        fs::write(self.root.join("m.sigil"), src).unwrap();
        Command::new(SIGIL)
            .current_dir(&self.root)
            .args(["run", "m.sigil", "main"])
            .output()
            .unwrap()
    }

    fn check_src(&self, src: &str) -> Output {
        fs::write(self.root.join("m.sigil"), src).unwrap();
        Command::new(SIGIL)
            .current_dir(&self.root)
            .args(["check", "m.sigil"])
            .output()
            .unwrap()
    }
}

impl Drop for Work {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn values_match_sigil_run() {
    let w = Work::new("val");
    let cases = [
        ("Int", "1 + 2 * 3"),
        ("Int", "10 - 3"),
        ("Bool", "1 < 2"),
        ("String", "\"hi\""),
        ("Float", "1.5 + 2.0"),
        ("(Int, String)", "(1, \"a\")"),
    ];
    for (ret, expr) in cases {
        let expected = out(&w.run_expr(ret, expr));
        assert!(!expected.is_empty(), "{expr}");
        let o = repl(&format!("{expr}\n"), &[]);
        assert_eq!(code(&o), Some(0), "{expr}: {}", err(&o));
        assert_eq!(out(&o), expected, "{expr}");
        assert_eq!(err(&o), "", "{expr}");
    }
    // 入力列は 1 入力ごとに出力される（順序を保つ）。
    let o = repl("1 + 1\n\"a\"\n2 * 3\n", &[]);
    assert_eq!(out(&o), "2\n\"a\"\n6\n");
    assert_eq!(code(&o), Some(0));
}

#[test]
fn unit_values_are_not_printed() {
    let o = repl("console.log(&\"x\")\n", &["--allow", "console"]);
    assert_eq!(code(&o), Some(0), "{}", err(&o));
    assert_eq!(out(&o), "x\n");
}

#[test]
fn continuation_lines_until_complete() {
    let o = repl("(1 +\n  2)\n", &[]);
    assert_eq!(out(&o), "3\n", "{}", err(&o));
    assert_eq!(code(&o), Some(0));
    let o = repl("match 3 {\n  3 => \"a\",\n  _ => \"b\",\n}\n", &[]);
    assert_eq!(out(&o), "\"a\"\n", "{}", err(&o));
    // 空行・コメントだけの行は入力にならない。
    let o = repl("\n// 注釈\n5\n", &[]);
    assert_eq!(out(&o), "5\n");
    assert_eq!(code(&o), Some(0));
}

#[test]
fn incomplete_input_at_eof_is_a_failed_input() {
    let o = repl("1 + 1\n1 +\n", &[]);
    assert_eq!(out(&o), "2\n");
    assert_eq!(code(&o), Some(1));
    assert!(err(&o).contains("未完結"), "{}", err(&o));
    let o = repl("(1 +", &[]);
    assert_eq!(code(&o), Some(1));
    assert!(err(&o).contains("未完結"), "{}", err(&o));
}

#[test]
fn syntax_error_is_reported_and_the_session_continues() {
    // 継続行を読んでも直らない誤りは、その入力で失敗する（式のあとに余りがある）。
    let o = repl("1 2\n3\n", &[]);
    assert_eq!(out(&o), "3\n");
    assert_eq!(code(&o), Some(1));
    assert!(err(&o).contains("構文エラー"), "{}", err(&o));
    // `let` や `fn` は P3-2a の範囲外で、構文の誤りとして落ちる。
    let o = repl("let x = 1\n", &[]);
    assert_eq!(code(&o), Some(1));
    assert_eq!(out(&o), "");
}

#[test]
fn check_error_goes_to_stderr_in_the_check_form() {
    let o = repl("1 + true\n", &[]);
    assert_eq!(code(&o), Some(1));
    assert_eq!(out(&o), "");
    // `sigil check` と同じ診断の文（位置の接頭辞を除いて比べる）。
    let w = Work::new("chk");
    let c = w.check_src(
        "module m\n  targets server\n  trust none\n\npub fn main() -> Int\n  intent \"x\"\n  requires none\n  ensures none\n  effects none\n{\n  let value = 1 + true;\n  return 0;\n}\n",
    );
    let tail = |s: &str| s.splitn(4, ':').nth(3).unwrap_or("").trim().to_string();
    assert_eq!(tail(&err(&o)), tail(&err(&c)), "{} / {}", err(&o), err(&c));
    assert!(err(&o).contains("型エラー"));
    // 位置は入力の行・桁（1 行目 1 入力）。
    assert!(err(&o).starts_with("<repl>:1:3:"), "{}", err(&o));
}

#[test]
fn stop_goes_to_stderr_in_the_run_form() {
    let o = repl("1 / 0\n", &[]);
    assert_eq!(code(&o), Some(70));
    assert_eq!(out(&o), "");
    let w = Work::new("stop");
    let r = w.run_expr("Int", "1 / 0");
    assert_eq!(code(&r), Some(70));
    let head = |s: &str| s.split("（関数").next().unwrap().trim().to_string();
    let msg = |s: String| s.split_once(": ").map(|x| x.1.to_string()).unwrap();
    assert_eq!(head(&msg(err(&o))), head(&msg(err(&r))));
    assert!(err(&o).contains("異常停止: 0 での除算"), "{}", err(&o));
    // 停止してもセッションは続く。
    let o = repl("1 / 0\n2 + 2\n", &[]);
    assert_eq!(out(&o), "4\n");
    assert_eq!(code(&o), Some(70));
}

#[test]
fn effects_are_denied_by_default_before_running() {
    let o = repl("console.log(&\"x\")\n", &[]);
    assert_eq!(code(&o), Some(70), "{}", err(&o));
    assert_eq!(out(&o), "");
    assert!(err(&o).contains("効果の許可がない"), "{}", err(&o));
    let o = repl("env.args()\n", &[]);
    assert_eq!(code(&o), Some(70));
    assert!(err(&o).contains("効果の許可がない"));
    // 許可があれば通る。
    let o = repl("env.args()\n", &["--allow", "env.args"]);
    assert_eq!(code(&o), Some(0), "{}", err(&o));
    assert_eq!(out(&o), "[]\n");
}

#[test]
fn use_outside_the_allowed_range_stops_when_used() {
    let read = "fs.read(&Path.new(&\"/etc/hostname\"))\n";
    let o = repl(read, &["--allow", "fs.read=/tmp"]);
    assert_eq!(code(&o), Some(70), "{}", err(&o));
    assert!(err(&o).contains("効果の許可がない"), "{}", err(&o));
    assert!(err(&o).contains("異常停止"), "{}", err(&o));
    let o = repl(read, &["--allow", "fs.read=/etc"]);
    assert_eq!(code(&o), Some(0), "{}", err(&o));
    assert!(out(&o).starts_with("Ok("), "{}", out(&o));
}

#[test]
fn permissions_cannot_be_widened_from_inside_the_session() {
    // メタコマンド・`--allow` の入力は式として解析できず、許可は広がらない。
    let o = repl(
        ":allow console\n--allow console\nconsole.log(&\"x\")\n",
        &[],
    );
    assert_eq!(code(&o), Some(1), "{}", err(&o));
    assert_eq!(out(&o), "");
    assert!(err(&o).contains("効果の許可がない"), "{}", err(&o));
    // 環境変数・`--trust-base` でも広がらない（console は --allow だけ）。
    let o = Command::new(SIGIL)
        .args(["repl", "--trust-base", "app.x"])
        .env("SIGIL_PROCESS_ALLOW", "/bin/true")
        .env("SIGIL_ALLOW", "console")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map(|mut c| {
            c.stdin
                .take()
                .unwrap()
                .write_all(b"console.log(&\"x\")\n")
                .unwrap();
            c.wait_with_output().unwrap()
        })
        .unwrap();
    assert_eq!(code(&o), Some(70));
    assert_eq!(out(&o), "");
}

#[test]
fn failed_check_is_never_evaluated() {
    // 検査に落ちる式は評価されない（副作用の出力が無い）。
    let o = repl("console.log(&\"side\") + 1\n", &["--allow", "console"]);
    assert_eq!(code(&o), Some(1), "{}", err(&o));
    assert_eq!(out(&o), "");
}

#[test]
fn exit_codes() {
    assert_eq!(code(&repl("", &[])), Some(0));
    assert_eq!(code(&repl("1 + 1\n", &[])), Some(0));
    // 最初の失敗の種別（両順序）。
    assert_eq!(code(&repl("1 + true\n1 / 0\n", &[])), Some(1));
    assert_eq!(code(&repl("1 / 0\n1 + true\n", &[])), Some(70));
    // 成功が後続しても最初の失敗のまま。
    assert_eq!(code(&repl("1 / 0\n2\n", &[])), Some(70));
    // 使い方の誤り。
    assert_eq!(code(&repl("1\n", &["--bogus"])), Some(2));
    assert_eq!(code(&repl("1\n", &["--allow"])), Some(2));
    assert_eq!(code(&repl("1\n", &["--allow", "nonsense"])), Some(2));
    // `process.exit(n)` は先行する失敗があっても、その値で即時終了する。
    let o = repl("1 / 0\nprocess.exit(7)\n99\n", &["--allow", "process.exit"]);
    assert_eq!(code(&o), Some(7), "{}", err(&o));
    assert_eq!(out(&o), "");
    let o = repl("1 + true\nprocess.exit(3)\n", &["--allow", "process.exit"]);
    assert_eq!(code(&o), Some(3), "{}", err(&o));
    // 許可がなければ `process.exit` は使えない。
    let o = repl("process.exit(3)\n", &[]);
    assert_eq!(code(&o), Some(70));
}

#[test]
fn repl_source_has_a_single_path_through_check_then_the_sir_evaluator() {
    // 呼び出し経路の確認: 評価は `run_sources_with`（検査 → SIR 評価器）だけを通り、
    // 許可の設定は引数の `Options` を読むだけで、入力処理が許可を書き換える箇所が無い。
    let src = fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/repl.rs")).unwrap();
    assert_eq!(
        src.matches("ir_eval::").count(),
        1,
        "評価の入口が 1 つでない"
    );
    assert!(src.contains("ir_eval::run_sources_with"));
    for forbidden in ["permissions =", "Permissions", "parse_allow", "std::env"] {
        assert!(!src.contains(forbidden), "{forbidden}");
    }
}

#[test]
fn unreadable_input_is_a_failure_not_a_silent_eof() {
    // 不正な UTF-8 は読み取りの失敗: 報告して失敗（1）で終わり、その後の行は評価しない。
    let o = repl_bytes(b"\xff\n1 + 1\n", &[]);
    assert_eq!(code(&o), Some(1), "{}", err(&o));
    assert_eq!(out(&o), "");
    assert!(err(&o).contains("入力を読めない"), "{}", err(&o));
    // その前の入力は評価される。
    let o = repl_bytes(b"2 + 2\n\xff\n3\n", &[]);
    assert_eq!(out(&o), "4\n");
    assert_eq!(code(&o), Some(1));
    // 先行する失敗があれば、その種別が優先される。
    let o = repl_bytes(b"1 / 0\n\xff\n", &[]);
    assert_eq!(code(&o), Some(70), "{}", err(&o));
    assert!(err(&o).contains("入力を読めない"), "{}", err(&o));
}
