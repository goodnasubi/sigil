//! Issue #1120（ADR 0097 決定 2・5、P3-2b）。`sigil repl` の `fn` の定義と、失敗した入力でセッションが変わらないこと。

use sigil::exec::{Options, Permissions};
use sigil::repl::{Session, Step};
use std::io::Write;
use std::process::{Command, Stdio};

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");

fn fn_src(
    name: &str,
    params: &str,
    ret: &str,
    effects: &str,
    requires: &str,
    body: &str,
) -> String {
    format!(
        "fn {name}({params}) -> {ret}\n  intent \"試験\"\n  requires {requires}\n  ensures none\n  effects {effects}\n{{\n{body}\n}}\n"
    )
}

fn simple(name: &str, expr: &str) -> String {
    fn_src(
        name,
        "x: Int",
        "Int",
        "none",
        "none",
        &format!("  return {expr};"),
    )
}

fn repl(input: &str) -> (Option<i32>, String, String) {
    let mut child = Command::new(SIGIL)
        .arg("repl")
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
    let o = child.wait_with_output().unwrap();
    (
        o.status.code(),
        String::from_utf8_lossy(&o.stdout).into_owned(),
        String::from_utf8_lossy(&o.stderr).into_owned(),
    )
}

fn opts() -> Options {
    Options {
        capture_console: true,
        stdin_bytes: Some(Vec::new()),
        permissions: Some(Permissions::default()),
        ..Default::default()
    }
}

/// ライブラリの `Session` に 1 入力を渡し、結果と標準出力・標準エラーを返す。
fn feed(s: &mut Session, text: &str, o: &Options) -> (Option<Step>, String, String) {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let step = s.input(text, &mut out, &mut err, o);
    (
        step,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

#[test]
fn defined_fn_can_be_called_from_later_expressions() {
    let input = format!(
        "{}double(21)\n{}double(double(5))\n",
        simple("double", "x * 2"),
        ""
    );
    let (code, out, err) = repl(&input);
    assert_eq!((code, out.as_str()), (Some(0), "42\n20\n"), "{err}");
    // 定義の入力は何も出さない。
    let (code, out, err) = repl(&simple("f", "x + 1"));
    assert_eq!((code, out.as_str(), err.as_str()), (Some(0), "", ""));
}

#[test]
fn fns_can_call_earlier_fns_and_use_multiple_lines() {
    let input = format!(
        "{}{}g(1)\n",
        simple("f", "x + 1"),
        fn_src(
            "g",
            "x: Int",
            "Int",
            "none",
            "none",
            "  let y = f(x);\n  return f(y);"
        )
    );
    let (code, out, err) = repl(&input);
    assert_eq!((code, out.as_str()), (Some(0), "3\n"), "{err}");
}

#[test]
fn incomplete_fn_at_eof_is_a_failed_input() {
    let (code, out, err) = repl("fn f(x: Int) -> Int\n  intent \"x\"\n");
    assert_eq!(code, Some(1));
    assert_eq!(out, "");
    assert!(err.contains("未完結"), "{err}");
    // 未完結の定義のあとに別の入力は続かない（継続行として読まれる）が、それ以前の定義は有効。
    let input = format!("{}f(1)\n1 +\n", simple("f", "x + 1"));
    let (code, out, err) = repl(&input);
    assert_eq!(code, Some(1), "{err}");
    assert_eq!(out, "2\n");
}

#[test]
fn check_errors_in_a_definition_are_reported_in_input_lines() {
    let (code, out, err) = repl(&simple("f", "x + true"));
    assert_eq!(code, Some(1));
    assert_eq!(out, "");
    assert!(err.starts_with("<repl>:7:3: 型エラー"), "{err}");
    // 実行時の停止も、定義の中の行（入力の行）で報告される。
    let (code, _, err) = repl(&format!("{}f(1)\n", simple("f", "x / 0")));
    assert_eq!(code, Some(70));
    assert!(err.contains("関数 f、7 行目"), "{err}");
}

#[test]
fn main_is_reserved_for_the_entry() {
    let (code, out, err) = repl(&simple("main", "x"));
    assert_eq!(code, Some(1));
    assert_eq!(out, "");
    assert!(err.contains("`main`"), "{err}");
}

/// 検査に落ちる定義（型・所有権・効果・契約の負例）。
fn failing_definitions() -> Vec<(&'static str, String)> {
    vec![
        ("型", simple("bad", "x + true")),
        (
            "所有権",
            fn_src(
                "bad",
                "s: String",
                "String",
                "none",
                "none",
                "  let a = s;\n  return s;",
            ),
        ),
        (
            "効果",
            fn_src(
                "bad",
                "x: Int",
                "Int",
                "none",
                "none",
                "  console.log(&x);\n  return x;",
            ),
        ),
        (
            "契約",
            fn_src("bad", "x: Int", "Int", "none", "x + 1", "  return x;"),
        ),
    ]
}

#[test]
fn failed_definitions_leave_the_session_unchanged() {
    let o = opts();
    let good = simple("f", "x + 1");
    let follow = ["f(n)", "f(f(2))", "moved", "held"];
    let init = ["let n = 1;", "let moved = \"ok\";", "let held = moved;"];
    // 失敗した入力を挟まないセッションの、定義の一覧と後続の結果。
    let mut base = Session::default();
    assert_eq!(feed(&mut base, &good, &o).0, Some(Step::Ok));
    for stmt in init {
        assert_eq!(feed(&mut base, stmt, &o).0, Some(Step::Ok));
    }
    let base_defs: Vec<String> = base.definitions().iter().map(|s| s.to_string()).collect();
    let base_out: Vec<_> = follow
        .iter()
        .map(|e| feed(&mut base, &format!("{e}\n"), &o))
        .collect();
    for (kind, bad) in failing_definitions() {
        let mut s = Session::default();
        assert_eq!(feed(&mut s, &good, &o).0, Some(Step::Ok));
        for stmt in init {
            assert_eq!(feed(&mut s, stmt, &o).0, Some(Step::Ok));
        }
        let (step, out, err) = feed(&mut s, &bad, &o);
        assert_eq!(step, Some(Step::Failed(1)), "{kind}: {err}");
        assert_eq!(out, "", "{kind}");
        // 定義の一覧は前後で同じ。
        assert_eq!(s.definitions(), base_defs, "{kind}");
        // 後続の入力の結果（値・出力・報告）が、失敗した入力のないセッションと一致する。
        let after: Vec<_> = follow
            .iter()
            .map(|e| feed(&mut s, &format!("{e}\n"), &o))
            .collect();
        assert_eq!(after, base_out, "{kind}");
        // 失敗した定義の名前は使えない。
        let (step, _, _) = feed(&mut s, "bad(1)\n", &o);
        assert_eq!(step, Some(Step::Failed(1)), "{kind}");
    }
}

#[test]
fn redefinition_replaces_only_when_the_whole_session_rechecks() {
    let o = opts();
    let mut s = Session::default();
    feed(&mut s, &simple("f", "x + 1"), &o);
    feed(
        &mut s,
        &fn_src("g", "x: Int", "Int", "none", "none", "  return f(x);"),
        &o,
    );
    assert_eq!(feed(&mut s, "g(1)\n", &o).1, "2\n");
    // 妥当な再定義は置き換わる（呼び出し元の g も新しい f を使う）。
    let (step, out, _) = feed(&mut s, &simple("f", "x + 10"), &o);
    assert_eq!((step, out.as_str()), (Some(Step::Ok), ""));
    assert_eq!(s.definitions().len(), 2);
    assert_eq!(feed(&mut s, "g(1)\n", &o).1, "11\n");
    // 再定義自体は妥当でも、既存の呼び出し元 g が型検査に落ちる再定義は受け付けず、従来の f が使える。
    let before: Vec<String> = s.definitions().iter().map(|d| d.to_string()).collect();
    let breaking = fn_src("f", "x: Int", "Bool", "none", "none", "  return true;");
    let (step, out, err) = feed(&mut s, &breaking, &o);
    assert_eq!(step, Some(Step::Failed(1)), "{err}");
    assert_eq!(out, "");
    assert!(err.contains("定義済みの関数 `g`"), "{err}");
    assert_eq!(s.definitions(), before);
    assert_eq!(feed(&mut s, "g(1)\n", &o).1, "11\n");
    assert_eq!(feed(&mut s, "f(1)\n", &o).1, "11\n");
}

#[test]
fn effects_of_defined_fns_are_still_gated_by_allow() {
    let con = fn_src(
        "say",
        "x: Int",
        "Int",
        "console",
        "none",
        "  console.log(&x);\n  return x;",
    );
    let input = format!("{con}say(7)\n");
    // 定義は通るが、既定の全拒否では呼べない（実行前の拒否、70）。
    let (code, out, err) = repl(&input);
    assert_eq!(code, Some(70), "{err}");
    assert_eq!(out, "");
    assert!(err.contains("効果の許可がない"), "{err}");
    let mut child = Command::new(SIGIL)
        .args(["repl", "--allow", "console"])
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
    let o = child.wait_with_output().unwrap();
    assert_eq!(o.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&o.stdout), "7\n7\n");
}

#[test]
fn exit_codes_follow_the_first_failure_with_definitions() {
    // 定義の失敗（検査）→ 停止、停止 → 定義の失敗の両順序で、最初の失敗の種別。
    let bad = simple("bad", "x + true");
    let stop = simple("z", "x / 0");
    assert_eq!(repl(&format!("{bad}{stop}z(1)\n")).0, Some(1));
    assert_eq!(repl(&format!("{stop}z(1)\n{bad}")).0, Some(70));
}

#[test]
fn definitions_are_checked_before_anything_is_evaluated() {
    // 検査に落ちた入力は評価されない（呼び出しも、副作用も起きない）。
    let o = Options {
        permissions: Some(Permissions {
            console: true,
            ..Default::default()
        }),
        ..opts()
    };
    let mut s = Session::default();
    let bad = fn_src(
        "bad",
        "x: Int",
        "Int",
        "console",
        "none",
        "  console.log(&x);\n  return x + true;",
    );
    let (step, out, _) = feed(&mut s, &bad, &o);
    assert_eq!(step, Some(Step::Failed(1)));
    assert_eq!(out, "");
    assert!(s.definitions().is_empty());
    // 呼び出し経路の確認: 定義も式も候補を `typed_with` で検査し、評価は SIR の Session だけを通る。
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/repl.rs")).unwrap();
    assert_eq!(src.matches("ir_eval::").count(), 1);
    assert!(src.contains("check::typed_with"));
}
