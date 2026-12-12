//! Issue #1128。再開できる実行: 1 行の本体の行末コメントに `}` があっても、本体の終端を取り違えない。
//!
//! 完了した文の署名は、本体の閉じ波括弧の位置を字句から求める（文字で探すとコメント内の `}` を拾う）。

use sigil::exec::Options;
use sigil::ir_eval::Session;

const HEAD: &str = r#"module s
targets server
trust none

struct Probe {
  id: Int,
}

struct Outer {
  p: Probe,
}

fn make(id: Int) -> Probe
  intent "試験"
  requires none
  ensures none
  effects none
{
  return Probe { id: id };
}

fn take(p: Probe) -> Int
  intent "試験"
  requires none
  ensures none
  effects none
{
  return p.id;
}

fn peek(p: &Probe) -> Int
  intent "試験"
  requires none
  ensures none
  effects none
{
  return p.id;
}

"#;

/// 入口の関数 `main` に最上位の文を並べた全体のソース。
fn src(stmts: &[&str]) -> String {
    let mut s = HEAD.to_string();
    // 効果の宣言は本体と一致させる（過不足は検査の誤り）。
    let eff = if stmts.iter().any(|x| x.contains("console.")) {
        "console"
    } else {
        "none"
    };
    s.push_str(&format!(
        "pub fn main()\n  intent \"試験\"\n  requires none\n  ensures none\n  effects {eff}\n{{\n"
    ));
    for st in stmts {
        s.push_str("  ");
        s.push_str(st);
        s.push('\n');
    }
    s.push_str("}\n");
    s
}

fn opts() -> Options {
    Options {
        trace_drops: true,
        capture_console: true,
        ..Options::default()
    }
}

/// 1 行の本体 `{ <文...> } <末尾>` を持つソース。
fn one_line(stmts: &[&str], tail: &str) -> String {
    let s = src(stmts);
    let head = &s[..s.rfind("\n{\n").expect("本体の開き") + 1];
    format!("{head}{{ {} }}{tail}\n", stmts.join(" "))
}

#[test]
fn a_brace_in_a_trailing_comment_is_not_the_end_of_the_body() {
    let mut s = Session::new(opts(), "main");
    let o = s.step(&one_line(&["let a = make(1);"], " // }"));
    assert!(o.error.is_none(), "{:?}", o.error);
    let o = s.step(&one_line(
        &["let a = make(1);", "console.log(&peek(&a));"],
        " // }",
    ));
    assert!(o.error.is_none(), "{:?}", o.error);
    assert_eq!((o.ran, o.done, o.output.as_str()), (1, 2, "1\n"));
    s.finish();
}

#[test]
fn a_brace_in_a_string_of_the_last_statement_is_not_the_end_of_the_body() {
    let mut s = Session::new(opts(), "main");
    let o = s.step(&one_line(&["console.log(&\"}\");"], ""));
    assert!(o.error.is_none(), "{:?}", o.error);
    let o = s.step(&one_line(
        &["console.log(&\"}\");", "console.log(&\"{\");"],
        "",
    ));
    assert!(o.error.is_none(), "{:?}", o.error);
    assert_eq!((o.ran, o.done, o.output.as_str()), (1, 2, "{\n"));
    s.finish();
}

#[test]
fn a_completed_statement_with_its_own_braces_in_a_one_line_body_can_be_extended() {
    let mut s = Session::new(opts(), "main");
    let a = "if true { console.log(&\"x\"); }";
    let o = s.step(&one_line(&[a], " // } {"));
    assert!(o.error.is_none(), "{:?}", o.error);
    let o = s.step(&one_line(&[a, "console.log(&\"y\");"], " // } {"));
    assert!(o.error.is_none(), "{:?}", o.error);
    assert_eq!((o.ran, o.done, o.output.as_str()), (1, 2, "y\n"));
    s.finish();
}

#[test]
fn a_changed_completed_statement_is_still_rejected_in_a_one_line_body() {
    let mut s = Session::new(opts(), "main");
    let o = s.step(&one_line(&["let a = make(1);"], " // }"));
    assert!(o.error.is_none(), "{:?}", o.error);
    let o = s.step(&one_line(&["let a = make(2);", "let b = 3;"], " // }"));
    assert!(o.error.is_some());
    assert_eq!(o.ran, 0);
}
