//! 診断メッセージの文面の統一（診断監査）。呼び出し・フィールドの誤りの文面は、名前の後ろに空白を置いて
//! 「`名前` の…」「`名前` は…」と書く（ほかの診断と同じ。`名前`の…と詰めない）。
use std::process::Command;

fn message(tag: &str, body: &str) -> String {
    let dir = std::env::temp_dir().join(format!("sigil_diag_wording_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("app")).unwrap();
    let src = format!("module app.main\n  targets server\n  trust none\n\n{body}");
    std::fs::write(dir.join("app/main.sigil"), src).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_sigil"))
        .current_dir(&dir)
        .args(["check", "app/main.sigil"])
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(out.status.code(), Some(1));
    String::from_utf8(out.stderr).unwrap()
}

const CALLEE: &str = "fn h(a: Int) -> Int\n  intent \"x\"\n  requires none\n  ensures none\n  effects none\n{\n  return a;\n}\n\n";

fn caller(call: &str) -> String {
    format!("{CALLEE}fn g() -> Int\n  intent \"x\"\n  requires none\n  ensures none\n  effects none\n{{\n  return {call};\n}}\n")
}

#[test]
fn call_diagnostics_put_a_space_after_the_name() {
    let m = message("argc", &caller("h(1, 2)"));
    assert!(m.contains("`h` の引数は 1 個だが、2 個渡している"), "{m}");
    let m = message("argty", &caller("h(true)"));
    assert!(
        m.contains("`h` の第 1 引数は `Int` でなければならないが"),
        "{m}"
    );
}

#[test]
fn field_diagnostics_put_a_space_after_the_name() {
    let src = "struct P {\n  x: Int\n}\n\nfn g() -> P\n  intent \"x\"\n  requires none\n  ensures none\n  effects none\n{\n  return P { x: true };\n}\n";
    let m = message("field", src);
    assert!(
        m.contains("フィールド `x` は `Int` でなければならないが"),
        "{m}"
    );
}
