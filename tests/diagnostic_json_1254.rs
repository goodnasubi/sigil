//! 改善ロードマップ U1-2（Issue #1254）: `sigil check --json` の診断に足した欄の固定。
//! 範囲の終端・関連位置・期待と実際・効果の差分・安定した診断コード。既存の欄は変えない（後方互換）。

use sigil::json::{parse, Value};
use std::path::{Path, PathBuf};
use std::process::Command;

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");
const HEAD: &str = "  intent \"試験\"\n  requires none\n  ensures none\n";

fn base(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sigil_u12_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("r/app")).unwrap();
    d
}

fn module(items: &str) -> String {
    format!("module app.t\n  targets server\n  trust none\n\n{items}")
}

fn func(sig: &str, effects: &str, body: &str) -> String {
    format!("{sig}\n{HEAD}  effects {effects}\n{{\n{body}\n}}\n")
}

/// 診断 1 件を返す（`check --json` の `diagnostics[0]`）。
fn diag(tag: &str, src: &str) -> Value {
    let d = base(tag);
    std::fs::write(d.join("r/app/t.sigil"), src).unwrap();
    let out = Command::new(SIGIL)
        .current_dir(d.join("r"))
        .args(["check", "--json", "--root", ".", "app/t.sigil"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let v = parse(String::from_utf8_lossy(&out.stdout).trim()).unwrap();
    let _ = std::fs::remove_dir_all(&d);
    match v.get("diagnostics") {
        Some(Value::Arr(a)) => a[0].clone(),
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
fn arr<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    match v.get(k) {
        Some(Value::Arr(x)) => x,
        o => panic!("{k}: {o:?}"),
    }
}
fn strs(v: &Value, k: &str) -> Vec<String> {
    arr(v, k)
        .iter()
        .map(|x| match x {
            Value::Str(t) => t.clone(),
            o => panic!("{o:?}"),
        })
        .collect()
}

/// どの診断も、新しい欄を（値が無いときも）持つ。
fn has_all_fields(d: &Value) {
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
        assert!(d.get(k).is_some(), "欄 {k} が無い: {d:?}");
    }
    // 既存の欄はそのまま
    for k in ["file", "kind", "phase", "line", "col", "message"] {
        assert!(d.get(k).is_some(), "既存の欄 {k} が無い");
    }
}

#[test]
fn effect_missing_has_range_effects_and_declaration() {
    let src = module(&func(
        "pub fn main() -> Int",
        "none",
        "  console.log(&\"hi\");\n  return 1;",
    ));
    let d = diag("eff", &src);
    has_all_fields(&d);
    assert_eq!(s(&d, "kind"), "EffectMissing");
    assert_eq!(
        s(&d, "code"),
        sigil::diag::code(&sigil::error::ErrorKind::EffectMissing)
    );
    let line = src.lines().position(|l| l.contains("console.log")).unwrap() as i64 + 1;
    assert_eq!((n(&d, "line"), n(&d, "col")), (line, 3));
    // 範囲は `console`（7 文字）。半開区間 [3, 10)
    assert_eq!((n(&d, "endLine"), n(&d, "endCol")), (line, 10));
    assert_eq!(strs(&d, "missingEffects"), vec!["console"]);
    assert!(arr(&d, "missingEffects").len() == 1 && strs(&d, "extraEffects").is_empty());
    // 型と同じ向き: 期待 = 本体が要求する効果、実際 = `effects` 節に書かれた効果
    assert_eq!(s(&d, "expected"), "console");
    assert_eq!(s(&d, "actual"), "none");
    let rel = arr(&d, "related");
    assert_eq!(rel.len(), 1);
    assert_eq!(s(&rel[0], "file"), s(&d, "file"));
    assert!(s(&rel[0], "message").contains("main"));
    // U1-1 の文面はそのまま
    assert!(s(&d, "message").contains("効果 `console` を起こすが"));
}

#[test]
fn effect_extra_lists_the_extra_effects() {
    let src = module(&func("pub fn main() -> Int", "console", "  return 1;"));
    let d = diag("extra", &src);
    assert_eq!(s(&d, "kind"), "EffectExtra");
    assert_eq!(strs(&d, "extraEffects"), vec!["console"]);
    assert!(strs(&d, "missingEffects").is_empty());
    assert_eq!(s(&d, "expected"), "none");
    assert_eq!(s(&d, "actual"), "console");
}

#[test]
fn duplicate_function_has_the_first_declaration_as_related() {
    let one = func("fn f() -> Int", "none", "  return 1;");
    let two = func("fn f() -> Int", "none", "  return 2;");
    let src = module(&format!("{one}\n{two}"));
    let d = diag("dup", &src);
    has_all_fields(&d);
    assert_eq!(s(&d, "kind"), "DuplicateDefinition");
    let rel = arr(&d, "related");
    assert_eq!(rel.len(), 1);
    let first = src.lines().position(|l| l.starts_with("fn f")).unwrap() as i64 + 1;
    assert_eq!((n(&rel[0], "line"), n(&rel[0], "col")), (first, 1));
    assert_eq!(s(&rel[0], "message"), "最初の宣言");
    // 文面の併記も残す（互換）
    assert!(s(&d, "message").contains(&format!("最初の宣言は {first}:1")));
    // 範囲は `fn`（2 文字）か宣言の先頭の字句。始まりと同じ行に収まる
    assert_eq!(n(&d, "endLine"), n(&d, "line"));
    assert!(n(&d, "endCol") > n(&d, "col"));
}

#[test]
fn type_mismatch_has_expected_and_actual() {
    let src = module(&func(
        "pub fn main() -> Int",
        "none",
        "  let x: Int = \"a\";\n  return x;",
    ));
    let d = diag("ty", &src);
    assert_eq!(s(&d, "kind"), "TypeMismatch");
    assert_eq!(s(&d, "expected"), "Int");
    assert_eq!(s(&d, "actual"), "String");
    assert!(arr(&d, "related").is_empty());
}

#[test]
fn lex_and_syntax_errors_have_codes_and_empty_extras() {
    let d = diag("lex", "module app.t\n\ttargets server\n");
    has_all_fields(&d);
    assert_eq!(s(&d, "phase"), "lex");
    assert!(s(&d, "code").starts_with("E1"), "{d:?}");
    assert!(arr(&d, "related").is_empty() && d.get("expected") == Some(&Value::Null));
    let d = diag(
        "syn",
        "module app.t\n  targets server\n  trust none\n\nfn (\n",
    );
    assert_eq!(s(&d, "phase"), "syntax");
    assert!(s(&d, "code").starts_with("E2"), "{d:?}");
}

#[test]
fn read_error_has_the_new_fields_with_no_values() {
    let d = base("read");
    let out = Command::new(SIGIL)
        .current_dir(d.join("r"))
        .args(["check", "--json", "--root", ".", "app/none.sigil"])
        .output()
        .unwrap();
    let v = parse(String::from_utf8_lossy(&out.stdout).trim()).unwrap();
    let Some(Value::Arr(a)) = v.get("diagnostics") else {
        panic!("{v:?}")
    };
    has_all_fields(&a[0]);
    assert_eq!(s(&a[0], "kind"), "ReadError");
    assert_eq!(s(&a[0], "code"), sigil::diag::READ_ERROR_CODE);
    assert_eq!(a[0].get("endLine"), Some(&Value::Null));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn stable_codes_are_unique_and_listed_in_the_doc() {
    let doc = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/diagnostic-codes.md"),
    )
    .unwrap();
    let rows: Vec<(String, String)> = doc
        .lines()
        .filter_map(|l| {
            let c: Vec<&str> = l.split('|').map(str::trim).collect();
            (c.len() >= 3 && c[1].starts_with('E') && c[1].len() == 5)
                .then(|| (c[1].to_string(), c[2].trim_matches('`').to_string()))
        })
        .collect();
    let mut codes: Vec<&String> = rows.iter().map(|r| &r.0).collect();
    codes.sort();
    codes.dedup();
    assert_eq!(codes.len(), rows.len(), "コードが重複している");
    // 変種の数と一覧の行数（`ReadError` の 1 行を除く）が合う（変種を足したら一覧にも足す）
    let err = include_str!("../src/error.rs");
    let body = &err[err.find("pub enum ErrorKind").unwrap()..];
    let body = &body[..body.find("\n}").unwrap()];
    let variants = body
        .lines()
        .filter(|l| {
            l.starts_with("    ")
                && !l.starts_with("     ")
                && l.trim_end().ends_with(',')
                && l.trim_start()
                    .chars()
                    .next()
                    .is_some_and(char::is_uppercase)
        })
        .count();
    assert_eq!(
        rows.len() - 1,
        variants,
        "docs/diagnostic-codes.md と ErrorKind の変種の数が違う"
    );
    // 全件: `src/diag.rs` の割り当て（`変種 => "コード"`）と一覧が一致する
    let diag_src = include_str!("../src/diag.rs");
    let mut assigned: Vec<(String, String)> = diag_src
        .lines()
        .filter_map(|l| {
            let (k, c) = l.trim().split_once(" => \"E")?;
            let c = c.strip_suffix("\",")?;
            (c.len() == 4 && !k.contains(' ')).then(|| (format!("E{c}"), k.to_string()))
        })
        .collect();
    assigned.sort();
    let mut listed: Vec<(String, String)> =
        rows.iter().filter(|r| r.0 != "E0001").cloned().collect();
    listed.sort();
    assert_eq!(
        assigned, listed,
        "src/diag.rs の割り当てと docs/diagnostic-codes.md が違う"
    );
    // 代表のコードが、一覧と `code()` で同じ
    use sigil::error::ErrorKind as K;
    for (k, name) in [
        (K::Tab, "Tab"),
        (K::Unexpected, "Unexpected"),
        (K::TypeMismatch, "TypeMismatch"),
        (K::EffectMissing, "EffectMissing"),
        (K::DuplicateDefinition, "DuplicateDefinition"),
        (K::FmtVerify, "FmtVerify"),
    ] {
        let listed = rows.iter().find(|r| r.1 == name).unwrap();
        assert_eq!(listed.0, sigil::diag::code(&k), "{name}");
    }
}

#[test]
fn token_end_covers_names_strings_and_symbols() {
    use sigil::diag::token_end;
    use sigil::error::Span;
    let sp = |line, col| Span { line, col };
    let src = "let abc_1 = \"a\\\"b\";\n+ x";
    assert_eq!(token_end(src, sp(1, 5)), Some(sp(1, 10)));
    assert_eq!(token_end(src, sp(1, 13)), Some(sp(1, 19)));
    assert_eq!(token_end(src, sp(2, 1)), Some(sp(2, 2)));
    assert_eq!(token_end(src, sp(9, 1)), None);
    assert_eq!(token_end(src, sp(0, 0)), None);
}

/// `use` で辿った別のモジュールの診断も、そのファイルの本文から範囲の終端を求める。
#[test]
fn dependency_module_diagnostic_has_its_range_and_related() {
    let d = base("dep");
    let bad = module(&func(
        "pub fn g() -> Int",
        "none",
        "  console.log(&\"x\");\n  return 1;",
    ))
    .replace("module app.t", "module app.dep");
    std::fs::write(d.join("r/app/dep.sigil"), bad).unwrap();
    let main = module(&format!(
        "{}\n",
        func("pub fn main() -> Int", "none", "  return g();")
    ))
    .replace("trust none\n", "trust none\nuse app.dep.g;\n");
    std::fs::write(d.join("r/app/t.sigil"), main).unwrap();
    let out = Command::new(SIGIL)
        .current_dir(d.join("r"))
        .args(["check", "--json", "--root", ".", "app/t.sigil"])
        .output()
        .unwrap();
    let v = parse(String::from_utf8_lossy(&out.stdout).trim()).unwrap();
    let Some(Value::Arr(a)) = v.get("diagnostics") else {
        panic!("{v:?}")
    };
    assert!(s(&a[0], "file").ends_with("app/dep.sigil"), "{:?}", a[0]);
    assert_eq!(s(&a[0], "kind"), "EffectMissing");
    assert_eq!(n(&a[0], "endCol") - n(&a[0], "col"), 7, "{:?}", a[0]);
    assert_eq!(s(&arr(&a[0], "related")[0], "file"), s(&a[0], "file"));
    let _ = std::fs::remove_dir_all(&d);
}
