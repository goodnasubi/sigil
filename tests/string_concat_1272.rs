//! `String.concat`（U3-3、Issue #1272、ADR 0102 決定 2）の試験。
//!
//! - 空文字列・ASCII・多バイト文字（UTF-8）・連結の連鎖で正しい連結文字列を返し、引数は変わらない。
//! - 評価器・ネイティブ・生成 JS・生成 Wasm の 4 つの出力先で同じ結果になる。
//! - 効果は `none`（`effects none` の関数から呼べる）。`Result` を返さず、失敗の腕が無い。`+`・`push_str`・`append` は無いまま。
//!
//! 生成 JS・Wasm の実行には Node.js を使う（無い環境では失敗する。黙って読み飛ばさない）。ネイティブの生成には `cc` が要る。

use sigil::json::{parse, Value};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");

const BODY: &str = r#"
  let empty = "";
  let a = "abc";
  let b = "def";
  let jp = "あい";
  let emoji = "😀é";
  let e1 = empty.concat(&empty);
  console.log(&e1);
  console.log(&e1.byte_len());
  let e2 = a.concat(&empty);
  console.log(&e2);
  let e3 = empty.concat(&b);
  console.log(&e3);
  let ab = a.concat(&b);
  console.log(&ab);
  console.log(&a);
  console.log(&b);
  console.log(&ab.byte_len());
  let m = jp.concat(&emoji);
  console.log(&m);
  console.log(&m.char_count());
  console.log(&m.byte_len());
  let mixed = a.concat(&jp);
  let chain = mixed.concat(&b).concat(&emoji).concat(&"!");
  console.log(&chain);
  console.log(&mixed);
  console.log(&jp);
  let twice = ab.concat(&ab);
  console.log(&twice);
  console.log(&ab);
  let selfcat = a.concat(&a);
  console.log(&selfcat);
  console.log(&a);
"#;

const EXPECTED: &[&str] = &[
    "",
    "0",
    "abc",
    "def",
    "abcdef",
    "abc",
    "def",
    "6",
    "あい😀é",
    "4",
    "12",
    "abcあいdef😀é!",
    "abcあい",
    "あい",
    "abcdefabcdef",
    "abcdef",
    "abcabc",
    "abc",
];

fn program(header: &str) -> String {
    format!(
        "{header}\n\npub fn main() -> Int\n  intent \"String.concat の試験\"\n  requires none\n  ensures none\n  effects console\n{{{BODY}  return 0;\n}}\n"
    )
}

fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("string-concat-1272-{tag}-{}", std::process::id()));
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
fn evaluator_concatenates_and_leaves_arguments_unchanged() {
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

#[test]
fn has_no_effect_and_no_failure_arm() {
    // `effects none` の関数から呼べ、戻り値は `String`（`Result` ではない）。
    let d = scratch("pure");
    let f = d.join("app/main.sigil");
    std::fs::write(
        &f,
        "module app.main\n  targets server\n  trust none\n\npub fn both(a: &String, b: &String) -> String\n  intent \"2 つの文字列をつなぐ\"\n  requires none\n  ensures none\n  effects none\n{\n  return a.concat(&b);\n}\n",
    )
    .unwrap();
    let out = Command::new(SIGIL)
        .args(["check", "--root"])
        .arg(&d)
        .arg(&f)
        .output()
        .unwrap();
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
        .find(|i| i.get("name").and_then(Value::as_str) == Some("concat"))
        .expect("std.core.string_text.concat が無い");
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
fn other_ways_to_join_strings_stay_rejected() {
    // `+`・`push_str`・`append` は範囲外で、無いまま。型の違う引数・余分な引数も拒否のまま。
    for (tag, body) in [
        (
            "plus",
            "  let a = \"a\";\n  let b = \"b\";\n  let t = a + b;",
        ),
        ("push_str", "  let mut a = \"a\";\n  a.push_str(&\"b\");"),
        ("append", "  let mut a = \"a\";\n  a.append(&\"b\");"),
        ("int_arg", "  let a = \"a\";\n  let t = a.concat(&1);"),
        ("no_arg", "  let a = \"a\";\n  let t = a.concat();"),
        (
            "two_args",
            "  let a = \"a\";\n  let t = a.concat(&\"b\", &\"c\");",
        ),
    ] {
        let d = scratch(tag);
        let f = d.join("app/main.sigil");
        std::fs::write(
            &f,
            format!(
                "module app.main\n  targets server\n  trust none\n\npub fn main() -> Int\n  intent \"probe\"\n  requires none\n  ensures none\n  effects none\n{{\n{body}\n  return 0;\n}}\n"
            ),
        )
        .unwrap();
        let out = Command::new(SIGIL)
            .args(["check", "--root"])
            .arg(&d)
            .arg(&f)
            .output()
            .unwrap();
        assert!(!out.status.success(), "{tag}: 通ってしまった");
    }
}
