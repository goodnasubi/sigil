//! `String` テキスト操作 8 種（Issue #1381: `split`・`contains`・`starts_with`・`ends_with`・
//! `substring`・`replace`・`to_lower`・`to_upper`）の試験。
//!
//! - 空文字列・空区切り・見つからない場合・範囲外・逆転範囲・Unicode（マルチバイト文字の途中で切れないこと、
//!   ASCII のみの大小変換と非 ASCII の保持）をすべて固定する。
//! - 評価器・ネイティブ・生成 JS・生成 Wasm の 4 つの出力先で同じ結果になる。
//! - すべて効果は `none`（`effects none` の関数から呼べる）、引数は借用で変わらない。

use sigil::json::{parse, Value};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");

const BODY: &str = r#"
  let empty = "";
  let abc = "abcdef";
  let uni = "aあ😀é";

  // 1. contains
  console.log(&abc.contains(&"bcd"));
  console.log(&abc.contains(&"xyz"));
  console.log(&abc.contains(&""));
  console.log(&empty.contains(&""));
  console.log(&empty.contains(&"a"));
  console.log(&abc.contains(&"abcdefg"));
  console.log(&uni.contains(&"あ😀"));
  console.log(&uni.contains(&"あい"));

  // 2. starts_with
  console.log(&abc.starts_with(&"abc"));
  console.log(&abc.starts_with(&"bcd"));
  console.log(&abc.starts_with(&""));
  console.log(&empty.starts_with(&""));
  console.log(&empty.starts_with(&"a"));
  console.log(&abc.starts_with(&"abcdefg"));
  console.log(&uni.starts_with(&"aあ"));
  console.log(&uni.starts_with(&"あ"));

  // 3. ends_with
  console.log(&abc.ends_with(&"def"));
  console.log(&abc.ends_with(&"cde"));
  console.log(&abc.ends_with(&""));
  console.log(&empty.ends_with(&""));
  console.log(&empty.ends_with(&"a"));
  console.log(&abc.ends_with(&"abcdefg"));
  console.log(&uni.ends_with(&"😀é"));
  console.log(&uni.ends_with(&"😀"));

  // 4. split
  let sp1 = "a,b,c".split(&",");
  console.log(&sp1.len());
  console.log(&sp1.join(&"|"));

  let sp2 = ",a,,b,".split(&",");
  console.log(&sp2.len());
  console.log(&sp2.join(&"|"));
  console.log(&sp2.join(&","));

  let sp3 = "abc".split(&",");
  console.log(&sp3.len());
  console.log(&sp3.join(&"|"));

  let sp4 = empty.split(&",");
  console.log(&sp4.len());
  console.log(&sp4.join(&"|"));

  let sp5 = "aaa".split(&"aa");
  console.log(&sp5.len());
  console.log(&sp5.join(&"|"));

  let sp6 = "あ・い・う".split(&"・");
  console.log(&sp6.len());
  console.log(&sp6.join(&"/"));

  let sp7 = uni.split(&"");
  console.log(&sp7.len());
  console.log(&sp7.join(&"|"));
  console.log(&sp7.join(&""));

  let sp8 = empty.split(&"");
  console.log(&sp8.len());

  // 5. substring
  console.log(&show_res(abc.substring(1, 4)));
  console.log(&show_res(abc.substring(0, 0)));
  console.log(&show_res(abc.substring(6, 6)));
  console.log(&show_res(empty.substring(0, 0)));
  console.log(&show_res(uni.substring(1, 3)));
  console.log(&show_res(uni.substring(0, 4)));
  console.log(&show_res(uni.substring(2, 4)));
  console.log(&show_res(empty.substring(0, 1)));
  console.log(&show_res(uni.substring(0, 5)));
  console.log(&show_res(uni.substring(5, 5)));
  console.log(&show_res(uni.substring(-1, 2)));
  console.log(&show_res(uni.substring(3, 1)));

  // 6. replace
  console.log(&"a-b-c".replace(&"-", &"::"));
  console.log(&"a-b-c".replace(&"-", &""));
  console.log(&"abc".replace(&"z", &"!"));
  console.log(&"aaa".replace(&"aa", &"b"));
  console.log(&uni.replace(&"", &"X"));
  console.log(&empty.replace(&"", &"X"));
  console.log(&empty.replace(&"a", &"b"));
  console.log(&"あいうあい".replace(&"あい", &"😀"));

  // 7. to_lower / 8. to_upper
  let mixed = "Hello, World! 123_abc-XYZ 日本語 Éé 😀";
  console.log(&mixed.to_lower());
  console.log(&mixed.to_upper());
  console.log(&empty.to_lower());
  console.log(&empty.to_upper());

  // 引数が不変であること
  console.log(&abc);
  console.log(&uni);
  console.log(&mixed);
"#;

const EXPECTED: &[&str] = &[
    // contains
    "true",
    "false",
    "true",
    "true",
    "false",
    "false",
    "true",
    "false",
    // starts_with
    "true",
    "false",
    "true",
    "true",
    "false",
    "false",
    "true",
    "false",
    // ends_with
    "true",
    "false",
    "true",
    "true",
    "false",
    "false",
    "true",
    "false",
    // split
    "3",
    "a|b|c",
    "5",
    "|a||b|",
    ",a,,b,",
    "1",
    "abc",
    "1",
    "",
    "2",
    "|a",
    "3",
    "あ/い/う",
    "4",
    "a|あ|😀|é",
    "aあ😀é",
    "0",
    // substring
    "Ok:bcd",
    "Ok:",
    "Ok:",
    "Ok:",
    "Ok:あ😀",
    "Ok:aあ😀é",
    "Ok:😀é",
    "Err:範囲外",
    "Err:範囲外",
    "Err:範囲外",
    "Err:範囲不正",
    "Err:範囲不正",
    // replace
    "a::b::c",
    "abc",
    "abc",
    "ba",
    "aあ😀é",
    "",
    "",
    "😀う😀",
    // to_lower / to_upper
    "hello, world! 123_abc-xyz 日本語 Éé 😀",
    "HELLO, WORLD! 123_ABC-XYZ 日本語 Éé 😀",
    "",
    "",
    // unchanged
    "abcdef",
    "aあ😀é",
    "Hello, World! 123_abc-XYZ 日本語 Éé 😀",
];

fn program(header: &str) -> String {
    format!(
        r#"{header}

fn show_res(r: Result<String, String>) -> String
  intent "Result<String, String> を比較用の文字列にする"
  requires none
  ensures none
  effects none
{{
  return match r {{
    Result.Ok(s) => "Ok:".concat(&s),
    Result.Err(e) => "Err:".concat(&e),
  }};
}}

pub fn main() -> Int
  intent "String 8操作の試験"
  requires none
  ensures none
  effects console
{{{BODY}  return 0;
}}
"#
    )
}

fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("string-ops-1381-{tag}-{}", std::process::id()));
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
fn evaluator_runs_all_string_ops_and_boundaries() {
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
fn pure_effects_and_spec_std_entries() {
    let d = scratch("pure");
    let f = d.join("app/main.sigil");
    std::fs::write(
        &f,
        r#"module app.main
  targets server
  trust none

pub fn probe(s: &String) -> String
  intent "8操作すべてを effects none から呼ぶ"
  requires none
  ensures none
  effects none
{
  let parts = s.split(&",");
  let joined = parts.join(&"-");
  let hit = joined.contains(&"-") && joined.starts_with(&"a") && joined.ends_with(&"z");
  let sub = joined.substring(0, 1).unwrap_or("");
  let rep = joined.replace(&"-", &"_");
  if hit {
    return rep.to_lower().concat(&sub.to_upper());
  }
  return rep.to_upper();
}
"#,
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
    let items = m.get("items").and_then(Value::as_array).unwrap();
    for (name, ret, params) in [
        ("split", "List<String>", 2usize),
        ("contains", "Bool", 2),
        ("starts_with", "Bool", 2),
        ("ends_with", "Bool", 2),
        ("substring", "Result<String, String>", 3),
        ("replace", "String", 3),
        ("to_lower", "String", 1),
        ("to_upper", "String", 1),
    ] {
        let item = items
            .iter()
            .find(|i| i.get("name").and_then(Value::as_str) == Some(name))
            .unwrap_or_else(|| panic!("std.core.string_text.{name} が無い"));
        assert_eq!(
            item.get("returns").and_then(Value::as_str),
            Some(ret),
            "{name} の戻り値型が違う"
        );
        assert!(
            item.get("effects")
                .and_then(Value::as_array)
                .unwrap()
                .is_empty(),
            "{name} に効果が付いている"
        );
        assert_eq!(
            item.get("params").and_then(Value::as_array).unwrap().len(),
            params,
            "{name} の引数数が違う"
        );
    }
}

#[test]
fn invalid_argument_types_and_arity_are_rejected() {
    for (tag, body) in [
        ("split_int", r#"  let s = "a"; let r = s.split(&1);"#),
        ("contains_no_arg", r#"  let s = "a"; let r = s.contains();"#),
        (
            "starts_with_two",
            r#"  let s = "a"; let r = s.starts_with(&"a", &"b");"#,
        ),
        (
            "ends_with_int",
            r#"  let s = "a"; let r = s.ends_with(&1);"#,
        ),
        (
            "substring_one_arg",
            r#"  let s = "a"; let r = s.substring(0);"#,
        ),
        (
            "substring_str_arg",
            r#"  let s = "a"; let r = s.substring(&"0", 1);"#,
        ),
        (
            "replace_two_args",
            r#"  let s = "a"; let r = s.replace(&"a");"#,
        ),
        (
            "to_lower_with_arg",
            r#"  let s = "a"; let r = s.to_lower(&"x");"#,
        ),
        (
            "to_upper_with_arg",
            r#"  let s = "a"; let r = s.to_upper(&"x");"#,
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
