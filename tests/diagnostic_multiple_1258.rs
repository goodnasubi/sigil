//! 改善ロードマップ U1-4（Issue #1258）: 独立な宣言の誤りを、宣言ごとに最大 1 件、範囲を限って複数返す。
//! 方針は ADR 0019 の追記「複数の診断（U1-4）」。検査は緩めない（誤りのある入力は、これまでどおり拒否される）。

use sigil::json::{parse, Value};
use std::path::{Path, PathBuf};
use std::process::Command;

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");
const HEAD: &str = "  intent \"試験\"\n  requires none\n  ensures none\n";

fn base(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sigil_u14_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("r/app")).unwrap();
    d
}

fn module(items: &str) -> String {
    format!("module app.t\n  targets server\n  trust none\n\n{items}")
}

fn func(name: &str, effects: &str, body: &str) -> String {
    format!("fn {name}() -> Int\n{HEAD}  effects {effects}\n{{\n{body}\n}}\n")
}

const OK_BODY: &str = "  return 1;";
const TYPE_BAD: &str = "  let x: Int = \"s\";\n  return x;";
const EFFECT_BAD: &str = "  console.log(&\"hi\");\n  return 1;";

fn run(dir: &Path, json: bool) -> (i32, String, String) {
    let mut a = vec!["check"];
    if json {
        a.push("--json");
    }
    a.extend(["--root", ".", "app/t.sigil"]);
    let o = Command::new(SIGIL)
        .current_dir(dir.join("r"))
        .args(&a)
        .output()
        .unwrap();
    (
        o.status.code().unwrap(),
        String::from_utf8_lossy(&o.stdout).into_owned(),
        String::from_utf8_lossy(&o.stderr).into_owned(),
    )
}

fn check_json(tag: &str, src: &str) -> (i32, Value) {
    let d = base(tag);
    std::fs::write(d.join("r/app/t.sigil"), src).unwrap();
    let (c, out, _) = run(&d, true);
    let _ = std::fs::remove_dir_all(&d);
    (c, parse(out.trim()).unwrap())
}

fn diags(v: &Value) -> Vec<Value> {
    match v.get("diagnostics") {
        Some(Value::Arr(a)) => a.clone(),
        o => panic!("{o:?}"),
    }
}

fn s(v: &Value, k: &str) -> String {
    match v.get(k) {
        Some(Value::Str(x)) => x.clone(),
        o => panic!("{k}: {o:?}"),
    }
}

fn n(v: &Value, k: &str) -> i64 {
    match v.get(k) {
        Some(Value::Int(x)) => *x,
        o => panic!("{k}: {o:?}"),
    }
}

fn line_of(src: &str, needle: &str) -> i64 {
    src.lines().position(|l| l.contains(needle)).unwrap() as i64 + 1
}

#[test]
fn independent_declaration_errors_are_returned_together_in_order() {
    let src = module(&format!(
        "{}\n{}\n{}\n{}",
        func("a", "none", EFFECT_BAD),
        func("b", "none", TYPE_BAD),
        func("c", "none", OK_BODY),
        func("d", "none", "  return unknown_name;"),
    ));
    let (c, v) = check_json("multi", &src);
    assert_eq!(c, 1);
    assert_eq!(v.get("ok"), Some(&Value::Bool(false)));
    let ds = diags(&v);
    assert_eq!(ds.len(), 3, "a・b・d の 3 件（c は誤りなし）: {ds:?}");
    // 宣言の順
    let kinds: Vec<String> = ds.iter().map(|d| s(d, "kind")).collect();
    assert_eq!(kinds, ["EffectMissing", "TypeMismatch", "UnknownName"]);
    assert_eq!(n(&ds[0], "line"), line_of(&src, "console.log"));
    assert_eq!(n(&ds[1], "line"), line_of(&src, "let x: Int"));
    assert_eq!(n(&ds[2], "line"), line_of(&src, "unknown_name"));
    // U1-2・U1-3 の欄は、各件にも付く
    for d in &ds {
        for k in [
            "code",
            "endLine",
            "endCol",
            "related",
            "suggestions",
            "expected",
            "actual",
            "missingEffects",
            "extraEffects",
        ] {
            assert!(d.get(k).is_some(), "欄 {k}: {d:?}");
        }
        assert_eq!(s(d, "file"), "app/t.sigil");
    }
    assert_eq!(
        s(&ds[0], "code"),
        sigil::diag::code(&sigil::error::ErrorKind::EffectMissing)
    );
    let sug = match ds[0].get("suggestions") {
        Some(Value::Arr(a)) => a.clone(),
        o => panic!("{o:?}"),
    };
    assert_eq!(sug.len(), 1, "効果の書き漏れの修正候補は各件に付く");
    assert_eq!(s(&ds[1], "expected"), "Int");
    // `checks` は、型の誤りと効果の誤りの両方を失敗として結ぶ（添字は `diagnostics` の位置）
    let Some(Value::Arr(cs)) = v.get("checks") else {
        panic!()
    };
    let by = |k: &str| cs.iter().find(|c| s(c, "kind") == k).unwrap().clone();
    assert_eq!(s(&by("TypeCheck"), "status"), "Failed");
    assert_eq!(n(&by("TypeCheck"), "diagnostic"), 1, "型の誤りの最初");
    assert_eq!(s(&by("EffectCheck"), "status"), "Failed");
    assert_eq!(n(&by("EffectCheck"), "diagnostic"), 0, "効果の誤りの最初");
}

#[test]
fn one_error_is_still_one_diagnostic_with_the_old_checks_shape() {
    let src = module(&format!(
        "{}\n{}",
        func("a", "none", OK_BODY),
        func("b", "none", TYPE_BAD)
    ));
    let (c, v) = check_json("one", &src);
    assert_eq!(c, 1);
    assert_eq!(diags(&v).len(), 1);
    let Some(Value::Arr(cs)) = v.get("checks") else {
        panic!()
    };
    let eff = cs.iter().find(|c| s(c, "kind") == "EffectCheck").unwrap();
    assert_eq!(s(eff, "status"), "Unverified");
    // 従来の理由の文面のまま
    assert!(s(eff, "reason").contains("最初の誤りで検査が止まった"));
}

#[test]
fn passing_input_has_no_diagnostics() {
    let src = module(&format!(
        "{}\n{}",
        func("a", "none", OK_BODY),
        func("b", "none", OK_BODY)
    ));
    let (c, v) = check_json("pass", &src);
    assert_eq!(c, 0);
    assert!(diags(&v).is_empty());
}

#[test]
fn a_broken_callee_does_not_make_the_caller_fail() {
    // `a` の本体が誤りでも、`a` を呼ぶ `b` は `a` の宣言（シグネチャ）だけを読むので、連鎖の診断は出ない。
    let b = "fn b() -> Int\n  intent \"試験\"\n  requires none\n  ensures none\n  effects none\n{\n  return a();\n}\n";
    let src = module(&format!("{}\n{b}", func("a", "none", TYPE_BAD)));
    let (_, v) = check_json("casc", &src);
    let ds = diags(&v);
    assert_eq!(ds.len(), 1, "{ds:?}");
    assert_eq!(s(&ds[0], "kind"), "TypeMismatch");
}

#[test]
fn a_signature_error_stops_at_the_first_error() {
    // 宣言の登録（シグネチャ・型）の誤りは、本体の検査より前にあり、1 件で止まる。
    // 本体の誤りは返さない（シグネチャが決まらないと、本体の診断が連鎖で見当違いになりうる）。
    let bad_sig = "fn s(x: NoSuchType) -> Int\n  intent \"試験\"\n  requires none\n  ensures none\n  effects none\n{\n  return 1;\n}\n";
    let src = module(&format!("{bad_sig}\n{}", func("b", "none", TYPE_BAD)));
    let (_, v) = check_json("sig", &src);
    let ds = diags(&v);
    assert_eq!(ds.len(), 1, "{ds:?}");
    assert_eq!(s(&ds[0], "kind"), "UnknownType");
}

#[test]
fn at_most_one_diagnostic_per_declaration() {
    // 1 つの関数に誤りが 2 つあっても、その関数の診断は最初の 1 件だけ。
    let two = "  let x: Int = \"s\";\n  let y: Int = \"t\";\n  return x;";
    let src = module(&format!(
        "{}\n{}",
        func("a", "none", two),
        func("b", "none", TYPE_BAD)
    ));
    let (_, v) = check_json("per", &src);
    let ds = diags(&v);
    assert_eq!(ds.len(), 2, "{ds:?}");
    assert_eq!(n(&ds[0], "line"), line_of(&src, "let x: Int"));
}

#[test]
fn the_number_of_diagnostics_is_capped() {
    let many: String = (0..14)
        .map(|i| func(&format!("f{i}"), "none", TYPE_BAD))
        .collect::<Vec<_>>()
        .join("\n");
    let (_, v) = check_json("cap", &module(&many));
    assert_eq!(diags(&v).len(), 10, "上限は 10 件");
}

#[test]
fn methods_of_one_impl_are_independent_declarations() {
    let src = "module app.t\n  targets server\n  trust none\n\nstruct P { n: Int }\n\nimpl P {\n  fn one(self: &P) -> Int\n    intent \"試験\"\n    requires none\n    ensures none\n    effects none\n  {\n    let x: Int = \"s\";\n    return x;\n  }\n\n  fn two(self: &P) -> Int\n    intent \"試験\"\n    requires none\n    ensures none\n    effects none\n  {\n    let y: Int = \"t\";\n    return y;\n  }\n}\n";
    let (_, v) = check_json("impl", src);
    let ds = diags(&v);
    assert_eq!(ds.len(), 2, "{ds:?}");
    assert_eq!(n(&ds[0], "line"), line_of(src, "let x: Int"));
    assert_eq!(n(&ds[1], "line"), line_of(src, "let y: Int"));
}

#[test]
fn human_output_lists_each_diagnostic_on_its_own_line_in_order() {
    let src = module(&format!(
        "{}\n{}",
        func("a", "none", EFFECT_BAD),
        func("b", "none", TYPE_BAD)
    ));
    let d = base("human");
    std::fs::write(d.join("r/app/t.sigil"), &src).unwrap();
    let (c, out, err) = run(&d, false);
    let _ = std::fs::remove_dir_all(&d);
    assert_eq!(c, 1);
    let text = format!("{out}{err}");
    let lines: Vec<&str> = text.trim().lines().collect();
    assert_eq!(lines.len(), 2, "{text}");
    assert!(lines[0].starts_with(&format!("app/t.sigil:{}:", line_of(&src, "console.log"))));
    assert!(lines[1].starts_with(&format!("app/t.sigil:{}:", line_of(&src, "let x: Int"))));
}

#[test]
fn the_library_still_stops_at_the_first_error() {
    // 検査器の既定（`run`・`build`・LSP など）は、従来どおり最初の誤りで止まる。まとめて返すのは `sigil check` だけ。
    let src = module(&format!(
        "{}\n{}",
        func("a", "none", TYPE_BAD),
        func("b", "none", TYPE_BAD)
    ));
    let e = sigil::check::check(&src).unwrap_err();
    assert!(e.all().len() == 1, "{e:?}");
}
