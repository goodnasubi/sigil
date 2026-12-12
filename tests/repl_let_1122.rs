//! ADR 0097 決定 2・5。比較用のファイルでは再定義を世代別にし、旧世代を直後に消費する。
//! 連続する _ は BadNameForm になるため、世代名には x_2、f_2 を使う。
//! 停止後の続行と検査失敗を含む列はファイルでは実行が終わるため、直接期待値を検査する。
use sigil::exec::{Options, Permissions, RunError};
use sigil::ir_eval::run_sources_with;
use sigil::repl::run_session;

fn opts() -> Options {
    Options {
        trace_drops: true,
        capture_console: true,
        permissions: Some(Permissions {
            console: true,
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn repl(input: &str) -> (u8, String, String) {
    let (mut out, mut err) = (vec![], vec![]);
    let code = run_session(input.as_bytes(), &mut out, &mut err, &opts());
    (
        code,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

fn function(sig: &str, effects: &str, body: &str) -> String {
    format!("fn {sig}\n  intent \"試験\"\n  requires none\n  ensures none\n  effects {effects}\n{{\n  {body}\n}}\n")
}

fn file(items: &str, main: &str) -> String {
    format!("module repl\n  targets server\n  trust none\n\n{items}pub {main}")
}

#[test]
fn generations_match_file_without_replaying_effects() {
    let f = function("f() -> Int", "none", "return 2;");
    let new = function("f() -> Int", "none", "return 7;");
    let input = format!("{f}let x =\n f();\nconsole.log(&x)\n{new}let x = x + f();\nx\n");
    let items = format!("{f}{}", new.replace("f()", "f_2()"));
    let main = function(
        "main() -> Int",
        "console",
        "let x = f();\n  console.log(&x);\n  let x_2 = x + f_2();\n  let _ = x;\n  return x_2;",
    );
    let o = run_sources_with(&[&file(&items, &main)], "main", &[], &opts()).unwrap();
    assert_eq!(
        repl(&input),
        (0, format!("{}{}\n", o.output, o.value), String::new())
    );
}

#[test]
fn moves_borrows_and_destructuring() {
    let both = function("both(a: &mut Int, b: &Int)", "none", "return;");
    let input=format!("{both}let mut x = 2;\nlet (y, s) = (3, \"ok\");\nboth(&mut x, &y)\nboth(&mut x, &x)\nx + y\nlet t = s;\ns\nt\n");
    let (code, out, err) = repl(&input);
    assert_eq!((code, out.as_str()), (1, "5\n\"ok\"\n"), "{err}");
    assert!(err.contains("借用") && err.contains("移動"), "{err}");
}

#[test]
fn stopped_statement_consumes_only_the_moved_value() {
    let take = function(
        "take(s: String) -> Int",
        "console",
        "console.log(&s);\n  return 1;",
    );
    let body = "let s = \"used\";\n  let keep = 4;\n  let bad = take(s) / 0;";
    let main = function("main()", "console", body);
    let failure = run_sources_with(&[&file(&take, &main)], "main", &[], &opts()).unwrap_err();
    let RunError::Stop(stop) = failure.error else {
        panic!()
    };
    let (code, out, err) = repl(&format!("{take}{body}\nbad\ns\nlet keep = 2 / 0;\nkeep\n"));
    assert_eq!((code, out), (70, format!("{}4\n", failure.output)), "{err}");
    // 停止の報告は、ファイルの実行と同じ種別・詳細を、入力の中の行（1 行目）で示す。行番号の書き換えには頼らない。
    let mut in_input = stop;
    in_input.line = 1;
    assert!(err.contains(&format!("<repl>: {in_input}")), "{err}");
    assert!(err.contains("移動済み") && err.contains("bad"), "{err}");
}

#[test]
fn rejected_initializer_has_no_effect_and_fn_cannot_capture_a_let() {
    let capture = function("read() -> Int", "none", "return x;");
    let (code, out, err) = repl(&format!(
        "let x = 8;\n{capture}let x = console.log(&x) + 1;\nx\n"
    ));
    assert_eq!((code, out.as_str()), (1, "8\n"), "{err}");
    assert!(err.contains("名前 `x`"), "{err}");
}

#[test]
fn redefinition_invalidates_a_borrow_of_the_old_generation() {
    let (code, out, err) =
        repl("let x = 1;\nlet r = Some(&x);\nr.is_some()\nlet x = 2;\nr.is_some()\nx\n");
    assert_eq!((code, out.as_str()), (1, "true\n2\n"), "{err}");
    assert!(
        err.contains("再定義") && err.contains("借りている"),
        "{err}"
    );
}

#[test]
fn drops_match_file_at_replacement_expression_and_eof() {
    let discard = function("discard(x: OpenOptions)", "none", "return;");
    let first = "let x = OpenOptions.new();\nlet y = OpenOptions.new().write(true);";
    let second = "OpenOptions.new().create(true)";
    let main = function(
        "main()",
        "none",
        &format!("{first}\nlet x_2 = {second};\ndiscard(x);\ndiscard(OpenOptions.new());"),
    );
    let o = run_sources_with(&[&file(&discard, &main)], "main", &[], &opts()).unwrap();
    let input = format!("{first}\nlet x = {second};\nOpenOptions.new()\n");
    let (code, out, err) = repl(&input);
    assert_eq!(code, 0, "{err}");
    let drops: Vec<_> = err
        .lines()
        .map(|s| s.strip_prefix("drop: ").unwrap())
        .collect();
    assert_eq!(drops, o.drops);
    assert!(drops.len() >= 4);
    let last = &drops[drops.len() - 4..];
    assert_eq!(last[0], last[1]); // 旧 x、式の値
    assert_eq!(out.trim(), last[1]);
    assert!(last[2].contains("opt_create: true")); // 新 x
    assert!(last[3].contains("opt_write: true")); // y
}

#[test]
fn failed_redefinition_keeps_the_old_value_until_eof() {
    // 停止でファイルの実行は終わるため、停止の報告と破棄の前後関係を直接見る。
    let (code, out, err) = repl(
        "let x = OpenOptions.new();\nlet x = 1 / 0;\nlet y = OpenOptions.new().write(true);\n",
    );
    assert_eq!((code, out.as_str()), (70, ""), "{err}");
    assert!(err.starts_with("<repl>:"), "{err}");
    let mut lines = err.lines().rev();
    assert!(lines.next().unwrap().contains("opt_write: false"), "{err}");
    assert!(lines.next().unwrap().contains("opt_write: true"), "{err}");
}

#[test]
fn cli_traces_eof_after_contract_stop() {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let positive = function("positive(n: Int) -> Int", "none", "return n;")
        .replace("requires none", "requires n > 0");
    let mut child = Command::new(env!("CARGO_BIN_EXE_sigil"))
        .args(["repl", "--trace-drops"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(
        child.stdin.take().unwrap(),
        "{positive}let x = OpenOptions.new();\nlet n = positive(0);\npositive(3)"
    )
    .unwrap();
    let result = child.wait_with_output().unwrap();
    let err = String::from_utf8(result.stderr).unwrap();
    assert_eq!(result.status.code(), Some(70), "{err}");
    assert_eq!(result.stdout, b"3\n");
    assert!(
        err.contains("positive")
            && err
                .lines()
                .last()
                .unwrap()
                .starts_with("drop: std.os.fs.OpenOptions"),
        "{err}"
    );
}
