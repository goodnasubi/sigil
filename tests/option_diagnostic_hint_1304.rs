//! U4-2（Issue #1304）: `Option` の中身を取り出さずに使ったときの診断が、`match` で取り出す直し方を示すことの固定。
//! 対象は `docs/style-variance-inventory.md` の V3 後者（E3034 `NoSuchMember`）と V4（E3072 `ConstraintUnsatisfied`）。
//! 診断のコード・`kind`・既存の文面の先頭は変えず、直し方を後ろに足すだけ（型規則は変えない）。

use sigil::json::{parse, Value};
use std::path::PathBuf;
use std::process::Command;

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");

fn base(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sigil_u42_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("r/app")).unwrap();
    d
}

fn program(body: &str) -> String {
    format!(
        "module app.t\n  targets server\n  trust none\n\npub fn main() -> Int\n  intent \"試験\"\n  requires none\n  ensures none\n  effects console\n{{\n{body}\n  return 0;\n}}\n"
    )
}

/// `sigil check --json` の終了コードと診断の並び。
fn check(tag: &str, body: &str) -> (Option<i32>, Vec<Value>) {
    let d = base(tag);
    std::fs::write(d.join("r/app/t.sigil"), program(body)).unwrap();
    let out = Command::new(SIGIL)
        .current_dir(d.join("r"))
        .args(["check", "--json", "--root", ".", "app/t.sigil"])
        .output()
        .unwrap();
    let v = parse(String::from_utf8_lossy(&out.stdout).trim()).unwrap();
    let _ = std::fs::remove_dir_all(&d);
    match v.get("diagnostics") {
        Some(Value::Arr(a)) => (out.status.code(), a.clone()),
        o => panic!("{o:?}"),
    }
}

/// 診断 1 件の（コード, `kind`, 文面）。
fn diag(tag: &str, body: &str) -> (String, String, String) {
    let (code, ds) = check(tag, body);
    assert_eq!(code, Some(1), "{ds:?}");
    let s = |k: &str| match ds[0].get(k) {
        Some(Value::Str(x)) => x.clone(),
        o => panic!("{k}: {o:?}"),
    };
    (s("code"), s("kind"), s("message"))
}

#[test]
fn method_of_inner_on_option_shows_match() {
    // V3 後者: `console.read_line()` の `Option` に `trim`。
    let (code, kind, msg) = diag(
        "v3",
        "  let line = console.read_line();\n  let t = line.trim();\n  console.log(&t);",
    );
    assert_eq!((code.as_str(), kind.as_str()), ("E3034", "NoSuchMember"));
    assert!(
        msg.starts_with("型 `Option` にメソッド `trim` がない。"),
        "{msg}"
    );
    for part in [
        "中身の `String` のメソッド",
        "`match` で `Option.Some(x)` の腕から",
        "`x.trim(...)`",
        "`Option.None` の腕も書く",
    ] {
        assert!(msg.contains(part), "{part} が無い: {msg}");
    }
}

#[test]
fn option_to_console_log_shows_match() {
    // V4: `console.log` に `Option` をそのまま渡す（型がその場で決まる場合）。
    let (code, kind, msg) = diag(
        "v4",
        "  let line = console.read_line();\n  console.log(&line);",
    );
    assert_eq!(
        (code.as_str(), kind.as_str()),
        ("E3072", "ConstraintUnsatisfied")
    );
    assert!(
        msg.starts_with(
            "`console.log`の型引数 `T` は `Displayable` でなければならないが、`Option<String>` は持たない。"
        ),
        "{msg}"
    );
    for part in [
        "中身の `String` を使うには",
        "`match` で `Option.Some(x)` の腕から取り出してから渡す",
        "`Option.None` の腕も書く",
    ] {
        assert!(msg.contains(part), "{part} が無い: {msg}");
    }
}

#[test]
fn option_to_console_log_deferred_shows_match() {
    // V4 の、型が後で決まる場合（本体の終わりまで繰り延べた制約）。
    let (code, kind, msg) = diag(
        "v4d",
        "  let mut x = Option.None;\n  console.log(&x);\n  x = Option.Some(\"a\");",
    );
    assert_eq!(
        (code.as_str(), kind.as_str()),
        ("E3072", "ConstraintUnsatisfied")
    );
    assert!(msg.contains("`Option<String>` は持たない。"), "{msg}");
    assert!(
        msg.contains("`match` で `Option.Some(x)` の腕から取り出してから渡す"),
        "{msg}"
    );
}

#[test]
fn unrelated_cases_keep_the_old_message() {
    // 中身の型にも無いメソッドは、従来の文面のまま。
    let (code, kind, msg) = diag(
        "nomethod",
        "  let line = console.read_line();\n  let t = line.frobnicate();",
    );
    assert_eq!((code.as_str(), kind.as_str()), ("E3034", "NoSuchMember"));
    assert_eq!(msg, "型 `Option` にメソッド `frobnicate` がない");

    // 中身の型の、受け手のない型関数（`List.new`）は、取り出しても呼べないので案内しない。
    let (code, kind, msg) = diag(
        "typefn",
        "  let o = Option.Some(List.new());\n  let t = o.new();",
    );
    assert_eq!((code.as_str(), kind.as_str()), ("E3034", "NoSuchMember"));
    assert_eq!(msg, "型 `Option` にメソッド `new` がない");

    // 既にある `unwrap` の案内は、そちらが優先される。
    let (_, kind, msg) = diag(
        "unwrap",
        "  let line = console.read_line();\n  let t = line.unwrap();",
    );
    assert_eq!(kind, "NoSuchMember");
    assert!(
        msg.starts_with("`Option` に `unwrap`・`expect` は無い"),
        "{msg}"
    );
    assert!(!msg.contains("Option.Some(x)"), "{msg}");
}

#[test]
fn fixed_program_passes() {
    // 案内どおり `match` で取り出せば通る（型規則は変えていない）。
    let (code, ds) = check(
        "fixed",
        "  match console.read_line() {\n    Option.Some(x) => {\n      console.log(&x.trim());\n    }\n    Option.None => {}\n  }",
    );
    assert_eq!(code, Some(0), "{ds:?}");
    assert!(ds.is_empty(), "{ds:?}");
}
