//! `List<String>` の `join`（U3-4、Issue #1274、ADR 0102 決定 3）の試験。
//!
//! - 空の一覧は空文字列、要素 1 つは区切りなし、複数要素は区切りでつなぐ。空の区切り・空の要素・多バイト文字（UTF-8）も正しい。
//! - 引数（一覧・区切り）は変わらない。何度呼んでも同じ結果になる。
//! - 評価器・ネイティブ・生成 JS・生成 Wasm の 4 つの出力先で同じ結果になる。
//! - 効果は `none`。`Result` を返さず、失敗の腕が無い。`List<String>` 以外の一覧には付かない。
//!
//! 生成 JS・Wasm の実行には Node.js を使う（無い環境では失敗する。黙って読み飛ばさない）。ネイティブの生成には `cc` が要る。

use sigil::json::{parse, Value};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");

const BODY: &str = r#"
  let mut l = List.new();
  console.log(&l.join(&", "));
  console.log(&l.join(&"").byte_len());
  l.push("abc");
  console.log(&l.join(&", "));
  l.push("def");
  l.push("ghi");
  console.log(&l.join(&", "));
  console.log(&l.join(&""));
  console.log(&l.join(&"→"));
  console.log(&l.len());
  console.log(&l.join(&", "));
  let mut m = List.new();
  m.push("");
  console.log(&m.join(&"-").byte_len());
  m.push("");
  console.log(&m.join(&"-"));
  m.push("x");
  console.log(&m.join(&"-"));
  let mut j = List.new();
  j.push("あい");
  j.push("😀é");
  j.push("u");
  console.log(&j.join(&"・"));
  console.log(&j.join(&"・").char_count());
  console.log(&j.join(&"・").byte_len());
  let sep = "/";
  let path = j.join(&sep);
  console.log(&path);
  console.log(&sep);
  let mut one = List.new();
  one.push("only");
  console.log(&one.join(&"SEP"));
"#;

const EXPECTED: &[&str] = &[
    "",
    "0",
    "abc",
    "abc, def, ghi",
    "abcdefghi",
    "abc→def→ghi",
    "3",
    "abc, def, ghi",
    "0",
    "-",
    "--x",
    "あい・😀é・u",
    "7",
    "19",
    "あい/😀é/u",
    "/",
    "only",
];

fn program(header: &str) -> String {
    format!(
        "{header}\n\npub fn main() -> Int\n  intent \"List<String>.join の試験\"\n  requires none\n  ensures none\n  effects console\n{{{BODY}  return 0;\n}}\n"
    )
}

fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("list-join-1274-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(d.join("app")).unwrap();
    d
}

fn ok(out: &Output, what: &str) {
    assert!(
        out.status.success(),
        "{what} が失敗:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

fn lines(out: &Output) -> Vec<String> {
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(String::from)
        .collect()
}

fn expected() -> Vec<String> {
    EXPECTED.iter().map(|s| s.to_string()).collect()
}

fn server_file(dir: &Path) -> PathBuf {
    let f = dir.join("app/main.sigil");
    std::fs::write(
        &f,
        program("module app.main\n  targets server\n  trust none"),
    )
    .unwrap();
    f
}

#[test]
fn evaluator_joins_and_leaves_arguments_unchanged() {
    let d = scratch("eval");
    let f = server_file(&d);
    let out = Command::new(SIGIL)
        .args(["--allow", "console", "--root"])
        .arg(&d)
        .arg(&f)
        .output()
        .unwrap();
    ok(&out, "評価器の実行");
    assert_eq!(lines(&out), expected());
}

#[test]
fn native_matches_the_evaluator() {
    let d = scratch("native");
    let f = server_file(&d);
    let exe = d.join("prog");
    let b = Command::new(SIGIL)
        .args(["build", "--root"])
        .arg(&d)
        .arg(&f)
        .args(["main", "-o"])
        .arg(&exe)
        .output()
        .unwrap();
    ok(&b, "ネイティブの生成");
    let out = Command::new(&exe).output().unwrap();
    ok(&out, "ネイティブの実行");
    // ネイティブの実行ファイルは、`console.log` の後に入口の戻り値（0）を 1 行出す。
    let mut got = lines(&out);
    assert_eq!(got.pop().as_deref(), Some("0"));
    assert_eq!(got, expected());
}

const JS_DRIVER: &str = r#"
import { pathToFileURL } from "node:url";
const mod = await import(pathToFileURL(process.argv[2]).href);
const logs = [];
const r = mod.invoke([], { log: (t) => { logs.push(t); } });
if (!r.ok) throw new Error("invoke failed: " + JSON.stringify(r, (k, v) => typeof v === "bigint" ? v.toString() : v));
console.log(logs.join("\n"));
"#;

const WASM_DRIVER: &str = r#"
import { pathToFileURL } from "node:url";
import { readFileSync } from "node:fs";
globalThis.fetch = async (u) => ({ ok: true, arrayBuffer: async () => readFileSync(new URL(u).pathname), headers: { get: () => null } });
const m = await import(pathToFileURL(process.argv[2]).href);
const logs = [];
const l = await m.load({ log: (t) => { logs.push(t); } });
const r = l.invoke([]);
if (!r.ok) throw new Error("invoke failed: " + JSON.stringify(r, (k, v) => typeof v === "bigint" ? v.toString() : v));
console.log(logs.join("\n"));
"#;

fn browser_run(tag: &str, emit: &str, driver: &str) -> Vec<String> {
    let d = scratch(tag);
    let f = d.join("app/main.sigil");
    std::fs::write(
        &f,
        program("module app.main\n  targets browser\n  trust none"),
    )
    .unwrap();
    let out_file = d.join("out.mjs");
    let b = Command::new(SIGIL)
        .args(["build", "--emit", emit, "--root"])
        .arg(&d)
        .arg(&f)
        .args(["main", "-o"])
        .arg(&out_file)
        .output()
        .unwrap();
    ok(&b, &format!("--emit {emit} の生成"));
    let drv = d.join("driver.mjs");
    std::fs::write(&drv, driver).unwrap();
    let out = Command::new("node")
        .arg(&drv)
        .arg(&out_file)
        .output()
        .expect("node を起動できない（生成物の実行には Node.js が要る）");
    ok(&out, &format!("--emit {emit} の実行"));
    lines(&out)
}

#[test]
fn generated_js_matches_the_evaluator() {
    assert_eq!(browser_run("js", "js", JS_DRIVER), expected());
}

#[test]
fn generated_wasm_matches_the_evaluator() {
    assert_eq!(browser_run("wasm", "wasm", WASM_DRIVER), expected());
}

fn check_source(tag: &str, src: &str) -> Output {
    let d = scratch(tag);
    let f = d.join("app/main.sigil");
    std::fs::write(&f, src).unwrap();
    Command::new(SIGIL)
        .args(["check", "--root"])
        .arg(&d)
        .arg(&f)
        .output()
        .unwrap()
}

#[test]
fn has_no_effect_and_no_failure_arm() {
    // `effects none` の関数から呼べ、戻り値は `String`（`Result` ではない）。
    let out = check_source(
        "pure",
        "module app.main\n  targets server\n  trust none\n\npub fn both(items: &List<String>, sep: &String) -> String\n  intent \"一覧を区切りでつなぐ\"\n  requires none\n  ensures none\n  effects none\n{\n  return items.join(&sep);\n}\n",
    );
    ok(&out, "effects none の関数からの呼び出し");

    let spec = Command::new(SIGIL)
        .args(["spec", "--std", "--json"])
        .output()
        .unwrap();
    ok(&spec, "spec --std --json");
    let v = parse(&String::from_utf8(spec.stdout).unwrap()).unwrap();
    let m = v
        .get("std")
        .and_then(Value::as_array)
        .unwrap()
        .iter()
        .find(|m| {
            m.get("module")
                .and_then(|x| x.get("name"))
                .and_then(Value::as_str)
                == Some("std.core.string_text")
        })
        .expect("std.core.string_text が無い");
    let item = m
        .get("items")
        .and_then(Value::as_array)
        .unwrap()
        .iter()
        .find(|i| i.get("name").and_then(Value::as_str) == Some("join"))
        .expect("std.core.string_text.join が無い");
    assert_eq!(item.get("returns").and_then(Value::as_str), Some("String"));
    assert!(item
        .get("effects")
        .and_then(Value::as_array)
        .unwrap()
        .is_empty());
    assert_eq!(
        item.get("params").and_then(Value::as_array).unwrap().len(),
        2
    );
}

#[test]
fn only_a_list_of_strings_can_join() {
    // `List<String>` だけに付く（検査は緩めない）。他の要素型・型違いの区切り・引数の数違いは拒否のまま。
    for (tag, body) in [
        (
            "ints",
            "  let mut l = List.new();\n  l.push(1);\n  let t = l.join(&\",\");",
        ),
        (
            "int_sep",
            "  let mut l = List.new();\n  l.push(\"a\");\n  let t = l.join(&1);",
        ),
        (
            "no_sep",
            "  let mut l = List.new();\n  l.push(\"a\");\n  let t = l.join();",
        ),
        (
            "two_seps",
            "  let mut l = List.new();\n  l.push(\"a\");\n  let t = l.join(&\",\", &\";\");",
        ),
    ] {
        let out = check_source(
            tag,
            &format!(
                "module app.main\n  targets server\n  trust none\n\npub fn main() -> Int\n  intent \"probe\"\n  requires none\n  ensures none\n  effects none\n{{\n{body}\n  return 0;\n}}\n"
            ),
        );
        assert!(!out.status.success(), "{tag}: 通ってしまった");
    }
}
