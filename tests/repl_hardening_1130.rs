//! Issue #1130（PR #1129 の指摘 5 件）。対話実行の let 保持を、構造に結び付かない形で固定する。
//!
//! 1. 内部名の `$` は入力に現れない（字句解析が拒否する）。
//! 2. `let` の左辺は名前・タプル・`_` だけ（構造体・列挙型の分解は構文解析が拒否する）。入れ子のタプルも世代別になる。
//! 3. 検査（型・所有権・借用）・実行（効果の許可・契約）に落ちた入力は、その前後でセッションを変えない。
//! 5. 停止した文のあとも、式の値の名前（`$result{i}`）は食い違わず、表示と破棄の順序は停止の無い列と同じ。
use sigil::exec::{Options, Permissions};
use sigil::repl::run_session;

fn opts(console: bool) -> Options {
    Options {
        trace_drops: true,
        capture_console: true,
        permissions: Some(Permissions {
            console,
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// (終了コード, 標準出力, 標準エラー)。
fn repl_with(input: &str, o: &Options) -> (u8, String, String) {
    let (mut out, mut err) = (vec![], vec![]);
    let code = run_session(input.as_bytes(), &mut out, &mut err, o);
    (
        code,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

fn repl(input: &str) -> (u8, String, String) {
    repl_with(input, &opts(true))
}

/// 標準エラーのうち、破棄の記録（`drop: ...`）の行だけ。
fn drops(err: &str) -> Vec<&str> {
    err.lines().filter(|l| l.starts_with("drop: ")).collect()
}

fn function(sig: &str, effects: &str, requires: &str, body: &str) -> String {
    format!("fn {sig}\n  intent \"試験\"\n  requires {requires}\n  ensures none\n  effects {effects}\n{{\n  {body}\n}}\n")
}

// ---- 1. 内部名 `$` ----

#[test]
fn the_internal_name_marker_cannot_be_written_in_an_input() {
    // 字句解析が `$` を識別子に許さないので、入力から内部名（`x$`・`$result0`）を作れない。
    for bad in ["let a$ = 1;", "let $result0 = 1;", "let a = $b;"] {
        assert!(sigil::parse(&format!("{bad}\n")).is_err(), "{bad}");
        let (code, out, err) = repl(&format!("{bad}\n1 + 1\n"));
        assert_eq!((code, out.as_str()), (1, "2\n"), "{bad}: {err}");
        assert!(err.contains("字句エラー") && err.contains('$'), "{err}");
    }
    // ファイルの検査でも同じ（`$` を含む名前は書けない）。
    let file = "module m\n  targets server\n  trust none\n\npub fn main()\n  intent \"t\"\n  requires none\n  ensures none\n  effects none\n{\n  let x$ = 1;\n}\n";
    assert!(sigil::parse(file).is_err());
}

// ---- 2. let の左辺 ----

#[test]
fn let_accepts_only_names_tuples_and_wildcards() {
    // 構造体・列挙型・リテラルの分解は構文解析が拒否する。拒否された入力はセッションを変えない。
    for bad in [
        "let P { a } = 1;",
        "let Some(x) = Some(1);",
        "let None = None;",
        "let 1 = 1;",
        "let \"s\" = 1;",
        "let true = 1;",
    ] {
        let (code, out, err) = repl(&format!("let x = 5;\n{bad}\nx\n"));
        assert_eq!((code, out.as_str()), (1, "5\n"), "{bad}: {err}");
        assert!(err.contains("構文エラー"), "{bad}: {err}");
    }
}

#[test]
fn nested_tuples_are_renamed_and_their_old_values_are_released() {
    // 入れ子のタプルの再定義: 値は新しい世代、旧世代の資源は破棄される（破棄は 1 回ずつ）。
    let input = "let (a, (b, _)) = (1, (OpenOptions.new(), 3));\nlet (a, (b, c)) = (a + 1, (OpenOptions.new(), 4));\na + c\n";
    let (code, out, err) = repl(input);
    assert_eq!((code, out.as_str()), (0, "6\n"), "{err}");
    // 旧 b は再定義で 1 回、新 b は終了時に 1 回。漏れも二重も無い。
    assert_eq!(drops(&err).len(), 2, "{err}");
    // 再定義を挟まない同じ構成（1 つの世代だけ）は破棄が 1 回。
    let (_, _, err) = repl("let (a, (b, _)) = (1, (OpenOptions.new(), 3));\na\n");
    assert_eq!(drops(&err).len(), 1, "{err}");
}

// ---- 3. 検査・実行に落ちた入力 ----

/// 落ちる入力 `failing` を挟んでも、挟まない列と標準出力・破棄の記録が同じで、終了コードは落ち方に従う。
fn failure_leaves_the_session_unchanged(
    setup: &str,
    failing: &str,
    follow: &str,
    code: u8,
    o: &Options,
) {
    let with = repl_with(&format!("{setup}{failing}\n{follow}"), o);
    let without = repl_with(&format!("{setup}{follow}"), o);
    assert_eq!(without.0, 0, "{}", without.2);
    assert_eq!(with.0, code, "{failing}: {}", with.2);
    assert_eq!(with.1, without.1, "{failing}: 標準出力");
    assert_eq!(drops(&with.2), drops(&without.2), "{failing}: 破棄");
}

const SETUP: &str = "let x = OpenOptions.new();\nlet n = 5;\n";
const FOLLOW: &str = "let m = n * 2;\nm\nn + 1\n";

#[test]
fn type_errors_do_not_change_the_session() {
    for bad in ["n + true", "let n = n + true;", "let y: Bool = 1;"] {
        failure_leaves_the_session_unchanged(SETUP, bad, FOLLOW, 1, &opts(true));
    }
}

#[test]
fn ownership_and_borrow_errors_do_not_change_the_session() {
    let both = function("both(a: &mut Int, b: &Int)", "none", "none", "return;");
    let setup = format!("{both}let mut k = 2;\nlet y = OpenOptions.new();\nlet z = y;\n{SETUP}");
    // 移動後の使用、可変の借用と共有の借用の同時、移動済みの値の再移動。
    for bad in ["y", "let w = y;", "both(&mut k, &k)"] {
        failure_leaves_the_session_unchanged(&setup, bad, FOLLOW, 1, &opts(true));
    }
}

#[test]
fn a_denied_effect_does_not_change_the_session() {
    // 許可がない効果は、その入力だけが停止する（70）。値の保持は変わらない。
    for bad in ["console.log(&n)", "let t = console.log(&n);"] {
        failure_leaves_the_session_unchanged(SETUP, bad, FOLLOW, 70, &opts(false));
    }
}

#[test]
fn a_contract_stop_does_not_change_the_session() {
    let positive = function("positive(n: Int) -> Int", "none", "n > 0", "return n;");
    let setup = format!("{positive}{SETUP}");
    for bad in ["positive(0)", "let q = positive(0);"] {
        failure_leaves_the_session_unchanged(&setup, bad, FOLLOW, 70, &opts(true));
    }
    // 停止した文が束縛するはずだった名前は、後の入力で使えない。
    let (code, out, err) = repl(&format!("{setup}let q = positive(0);\nq\nn\n"));
    assert_eq!((code, out.as_str()), (70, "5\n"), "{err}");
    assert!(err.contains("名前 `q`"), "{err}");
}

// ---- 5. 停止した文のあとの続行 ----

#[test]
fn a_stopped_expression_does_not_disturb_later_expression_values() {
    // 停止した式の位置（`$result{i}`）が後の式と食い違っても、表示と破棄は停止の無い列と同じ。
    let plain = "let x = OpenOptions.new();\n1\nOpenOptions.new().write(true)\n3\n";
    let stopped = "let x = OpenOptions.new();\n1\n1 / 0\n2 / 0\nOpenOptions.new().write(true)\n3\n";
    let a = repl(plain);
    let b = repl(stopped);
    assert_eq!(a.0, 0, "{}", a.2);
    assert_eq!(b.0, 70, "{}", b.2);
    assert_eq!(a.1, b.1);
    assert_eq!(drops(&a.2), drops(&b.2));
}

#[test]
fn long_sessions_keep_every_value_and_name_correct() {
    // 多数の入力（let・式・停止・検査の失敗が混ざる）でも、値は食い違わない。
    let mut input = String::new();
    let mut expected = String::new();
    let mut sum = 0i64;
    for i in 0..40 {
        input.push_str(&format!("let v{i} = {i};\n"));
        sum += i;
        if i % 7 == 0 {
            input.push_str("1 / 0\n");
        }
        if i % 5 == 0 {
            input.push_str("v0 + true\n");
        }
        input.push_str(&format!("v{i} + 1\n"));
        expected.push_str(&format!("{}\n", i + 1));
    }
    input.push_str(&format!(
        "{}\n",
        (0..40)
            .map(|i| format!("v{i}"))
            .collect::<Vec<_>>()
            .join(" + ")
    ));
    expected.push_str(&format!("{sum}\n"));
    let (code, out, err) = repl(&input);
    assert_eq!(code, 70, "{err}");
    assert_eq!(out, expected, "{err}");
}
