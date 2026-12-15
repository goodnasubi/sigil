//! 無い関数・メソッドの診断が、直し方を示すことを固定する（Issue #1278。`String.len` の案内と同じ形）。
//!
//! 部品や別名は足さない（`Path.from`・`List.first`・`Option.unwrap` は引き続き無い）。診断の文面だけを確かめる。

use sigil::json::{parse, Value};
use std::process::Command;

fn program(body: &str) -> String {
    format!(
        "module main\n  targets server\n  trust none\n\npub fn main() -> Int\n  intent \"probe\"\n  requires none\n  ensures none\n  effects console\n{{\n  console.log(&1);\n{body}\n  return 0;\n}}\n"
    )
}

fn first_diagnostic(tag: &str, body: &str) -> (String, String) {
    let dir = std::env::temp_dir().join(format!("diag-hints-1278-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("main.sigil");
    std::fs::write(&file, program(body)).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_sigil"))
        .args(["check", "--json", "--root"])
        .arg(&dir)
        .arg(&file)
        .output()
        .unwrap();
    let v = parse(&String::from_utf8(out.stdout).unwrap()).expect("JSON でない");
    let d = v.get("diagnostics").and_then(Value::as_array).unwrap();
    let first = d.first().unwrap_or_else(|| panic!("{tag}: 診断が出ない"));
    let s = |k: &str| first.get(k).and_then(Value::as_str).unwrap().to_string();
    let _ = std::fs::remove_file(&file);
    (s("kind"), s("message"))
}

fn check(tag: &str, body: &str, kind: &str, needles: &[&str]) {
    let (k, m) = first_diagnostic(tag, body);
    assert_eq!(k, kind, "{tag}: {m}");
    for n in needles {
        assert!(m.contains(n), "{tag}: 診断に `{n}` が無い: {m}");
    }
}

#[test]
fn path_from_shows_path_new() {
    check(
        "path_from",
        "  let a = \"a\";\n  let t = Path.from(&a);",
        "NoSuchMember",
        &["`Path` に `from` は無い", "Path.new(&s)"],
    );
}

#[test]
fn list_first_shows_get_zero() {
    check(
        "list_first",
        "  let mut l = List.new();\n  l.push(1);\n  let t = l.first();",
        "NoSuchMember",
        &["`List` に `first` は無い", "get(0)", "Option<&T>"],
    );
}

#[test]
fn option_unwrap_and_expect_show_match_and_unwrap_or() {
    for (tag, m) in [("opt_unwrap", "unwrap()"), ("opt_expect", "expect(\"x\")")] {
        check(
            tag,
            &format!("  let o = Option.Some(1);\n  let t = o.{m};"),
            "NoSuchMember",
            &["`Option` に", "match", "unwrap_or"],
        );
    }
}

#[test]
fn result_unwrap_and_expect_show_match_and_unwrap_or() {
    for (tag, m) in [("res_unwrap", "unwrap()"), ("res_expect", "expect(\"x\")")] {
        check(
            tag,
            &format!("  let r: Result<Int, String> = Result.Ok(1);\n  let t = r.{m};"),
            "NoSuchMember",
            &["`Result` に", "match", "unwrap_or"],
        );
    }
}

#[test]
fn missing_namespace_member_names_the_member_not_the_namespace() {
    let (k, m) = first_diagnostic("console_read_all", "  let s = console.read_all();");
    assert_eq!(k, "NoSuchMember", "{m}");
    assert!(
        m.contains("名前空間 `console` に関数 `read_all` は無い"),
        "{m}"
    );
    assert!(m.contains("`console.read_line`"), "{m}");
    assert!(!m.contains("が見つからない"), "{m}");
}

#[test]
fn unknown_plain_name_is_unchanged() {
    check(
        "nosuch",
        "  let t = nosuch;",
        "UnknownName",
        &["名前 `nosuch` が見つからない"],
    );
}

// ---- Issue #1280: 残件 ----

#[test]
fn string_new_shows_empty_string_literal() {
    check(
        "string_new",
        "  let s = String.new();",
        "NoSuchMember",
        &["`String` に `new` は無い", "\"\""],
    );
}

#[test]
fn namespace_member_as_value_names_the_member() {
    let (k, m) = first_diagnostic("console_read_all_value", "  let f = console.read_all;");
    assert_eq!(k, "NoSuchMember", "{m}");
    assert!(
        m.contains("名前空間 `console` に関数 `read_all` は無い"),
        "{m}"
    );
    assert!(!m.contains("が見つからない"), "{m}");
}

#[test]
fn local_variable_named_like_a_namespace_is_not_hijacked() {
    // 同名の変数があるときは、従来どおりフィールド・メソッドの解決に進む（名前空間の案内にならない）。
    let (_, m) = first_diagnostic(
        "shadow_ns",
        "  let console = 1;\n  let t = console.read_all();",
    );
    assert!(!m.contains("名前空間"), "{m}");
}

#[test]
fn existing_namespace_member_as_value_is_not_reported_as_missing() {
    let (_, m) = first_diagnostic("console_log_value", "  let f = console.log;");
    assert!(!m.contains("は無い"), "{m}");
}
