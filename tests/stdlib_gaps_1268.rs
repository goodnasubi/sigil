//! 標準ライブラリの穴の棚卸し（U3-1、Issue #1268）の事実を固定する。
//!
//! `docs/stdlib-gaps-inventory.md` が「標準に無い」と書いた名前は、実際に `sigil check` で落ちる。部品が入ったら（U3-2 以降）
//! この試験が落ち、棚卸し・gaps.md・レシピの更新を促す。あわせて、棚卸しの各項目が文書に書かれ、
//! 決定済みの ADR（0013・0055）と矛盾しないことを確かめる。

use sigil::json::{parse, Value};
use std::path::PathBuf;
use std::process::Command;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// `main` の本体に置く文。`console` を使うので、効果の宣言と一致させる。
fn program(body: &str) -> String {
    format!(
        "module main\n  targets server\n  trust none\n\npub fn main() -> Int\n  intent \"probe\"\n  requires none\n  ensures none\n  effects console\n{{\n  console.log(&1);\n{body}\n  return 0;\n}}\n"
    )
}

/// 診断の `kind` と `message` を返す（通れば None）。
fn first_diagnostic(tag: &str, body: &str) -> Option<(String, String)> {
    let dir = std::env::temp_dir().join(format!("stdlib-gaps-1268-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("main.sigil");
    std::fs::write(&file, program(body)).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_sigil"))
        .args(["check", "--json", "--root"])
        .arg(&dir)
        .arg(&file)
        .output()
        .unwrap();
    let v = parse(&String::from_utf8(out.stdout).unwrap()).expect("check --json が JSON でない");
    let d = v.get("diagnostics").and_then(Value::as_array).unwrap();
    let first = d.first()?;
    Some((
        first
            .get("kind")
            .and_then(Value::as_str)
            .unwrap()
            .to_string(),
        first
            .get("message")
            .and_then(Value::as_str)
            .unwrap()
            .to_string(),
    ))
}

#[test]
fn names_the_inventory_calls_absent_are_rejected() {
    // (名前, 本体, 期待する kind)
    let absent: [(&str, &str, &str); 11] = [
        (
            "string_plus",
            "  let a = \"a\";\n  let b = \"b\";\n  let t = a + b;",
            "OperandTypes",
        ),
        // U3-5（Issue #1276）の再測定で名前が出た候補。確定扱いせず、今も落ちることだけを固定する。
        ("string_new", "  let s = String.new();", "NoSuchMember"),
        (
            "console_read_all",
            "  let s = console.read_all();",
            "NoSuchMember",
        ),
        (
            "option_unwrap",
            "  let o = Option.Some(1);\n  let t = o.unwrap();",
            "NoSuchMember",
        ),
        (
            "result_unwrap",
            "  let r = Result.Ok(1);\n  let t = r.unwrap();",
            "NoSuchMember",
        ),
        (
            "string_len",
            "  let s = \"a\";\n  let t = s.len();",
            "NoSuchMember",
        ),
        (
            "list_first",
            "  let mut l = List.new();\n  l.push(1);\n  let t = l.first();",
            "NoSuchMember",
        ),
        (
            "path_from",
            "  let a = \"a\";\n  let t = Path.from(&a);",
            "NoSuchMember",
        ),
        (
            "option_expect",
            "  let o = Option.Some(1);\n  let t = o.expect(&\"x\");",
            "NoSuchMember",
        ),
        (
            "result_expect",
            "  let r = Result.Ok(1);\n  let t = r.expect(&\"x\");",
            "NoSuchMember",
        ),
        (
            "float_to_string",
            "  let f = 1.5;\n  let t = f.to_string();",
            "NoSuchMember",
        ),
    ];
    for (tag, body, kind) in absent {
        let (k, msg) = first_diagnostic(tag, body).unwrap_or_else(|| {
            panic!("{tag}: 通ってしまった。部品が入ったなら棚卸し・gaps.md・レシピを更新する")
        });
        assert_eq!(k, kind, "{tag}: {msg}");
    }
}

#[test]
fn existing_ways_the_inventory_relies_on_still_work() {
    // 棚卸しが「回避策・寄せ先」とした既存の書き方が通る（`String.len` の診断は `char_count`・`byte_len` を示す）。
    assert!(first_diagnostic(
        "char_count",
        "  let s = \"ab\";\n  let t = s.char_count() + s.byte_len();"
    )
    .is_none());
    // U3-2（Issue #1270）で入った `Int.to_string`。無いことの固定から、在ることの固定に変えた（意味は `int_to_string_1270` が確かめる）。
    assert!(first_diagnostic("int_to_string", "  let n = 5;\n  let t = n.to_string();").is_none());
    // U3-4（Issue #1274）で入った `List<String>.join`。意味は `list_join_1274` が確かめる。
    assert!(first_diagnostic(
        "list_join",
        "  let mut l = List.new();\n  l.push(\"a\");\n  let t = l.join(&\",\");"
    )
    .is_none());
    // U3-3（Issue #1272）で入った `String.concat`。意味は `string_concat_1272` が確かめる。
    assert!(first_diagnostic(
        "string_concat",
        "  let a = \"a\";\n  let t = a.concat(&\"b\");"
    )
    .is_none());
    // Kagami 段 0a（Issue #1381、ADR 0105）で入った `String` 操作 8 種。無いことの固定から、在ることの固定に変えた（意味は `string_ops_1381` が確かめる）。
    for (tag, body) in [
        (
            "string_contains",
            "  let s = \"ab\";\n  let t = s.contains(&\"a\");",
        ),
        (
            "string_split",
            "  let s = \"ab\";\n  let t = s.split(&\"b\");",
        ),
        (
            "string_starts_with",
            "  let s = \"ab\";\n  let t = s.starts_with(&\"a\");",
        ),
        (
            "string_ends_with",
            "  let s = \"ab\";\n  let t = s.ends_with(&\"b\");",
        ),
        (
            "string_replace",
            "  let s = \"ab\";\n  let t = s.replace(&\"a\", &\"b\");",
        ),
        (
            "string_to_lower",
            "  let s = \"AB\";\n  let t = s.to_lower();",
        ),
        (
            "string_to_upper",
            "  let s = \"ab\";\n  let t = s.to_upper();",
        ),
        (
            "string_substring",
            "  let s = \"ab\";\n  let t = s.substring(0, 1);",
        ),
    ] {
        assert!(first_diagnostic(tag, body).is_none(), "{tag}");
    }
    assert!(first_diagnostic(
        "unwrap_or",
        "  let o = Option.Some(1);\n  let t = o.unwrap_or(0);"
    )
    .is_none());
    assert!(first_diagnostic(
        "get0",
        "  let mut l = List.new();\n  l.push(1);\n  let t = l.get(0);"
    )
    .is_none());
    assert!(first_diagnostic(
        "bytes_concat",
        "  let a = Bytes.new();\n  let b = Bytes.new();\n  let t = a.concat(&b);"
    )
    .is_none());
    let (_, msg) = first_diagnostic("len_hint", "  let s = \"a\";\n  let t = s.len();").unwrap();
    assert!(
        msg.contains("char_count") && msg.contains("byte_len"),
        "{msg}"
    );
}

#[test]
fn inventory_ranks_every_confirmed_gap_and_links_the_adr() {
    let inv = std::fs::read_to_string(root().join("docs/stdlib-gaps-inventory.md")).unwrap();
    for needle in [
        "`Int.to_string`",
        "`String.concat`",
        "`Option.unwrap`",
        "`String.len`",
        "U3-2",
        "U3-3",
        "U3-4",
        "U3-5",
        "候補（記録なし。確定扱いしない）",
        "decisions/0102-stdlib-gaps-first-parts.md",
        "decisions/0105-string-ops-stage0a.md",
    ] {
        assert!(inv.contains(needle), "棚卸しに {needle} が無い");
    }
    // 順位表の行が 1〜6 の順に並ぶ。
    let ranks: Vec<usize> = inv
        .lines()
        .filter_map(|l| {
            l.strip_prefix("| ")
                .and_then(|r| r.split(" |").next())
                .and_then(|c| c.parse().ok())
        })
        .collect();
    assert_eq!(ranks, vec![1, 2, 3, 4, 5, 6], "順位表の並び");
    let adr =
        std::fs::read_to_string(root().join("docs/decisions/0102-stdlib-gaps-first-parts.md"))
            .unwrap();
    assert!(
        adr.contains("ADR 0013")
            && adr.contains("0055")
            && adr.contains("typesafe-u3-1-stdlib-gaps-20261215-input.json")
    );
    assert!(root()
        .join("docs/decisions/records/typesafe-u3-1-stdlib-gaps-20261215-input.json")
        .is_file());
    // 索引の導線（gaps.md は生成物。生成経路が棚卸しへ結ぶ）。
    let gaps = std::fs::read_to_string(root().join("docs/api-index/gaps.md")).unwrap();
    assert!(gaps.contains("stdlib-gaps-inventory.md"));
}
