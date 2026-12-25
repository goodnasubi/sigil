//! `Int.to_string`（U3-2、Issue #1270、ADR 0102 決定 1）の試験。
//!
//! - 0・正数・負数・桁の境目・`i64::MAX`・`Int.min_value()`・その隣で、10 進の正しい文字列（Rust の `i64::to_string` と同じ）を返す。
//! - `console.log(&n)` が出す表記と同じ文字列である（`Displayable`、ADR 0012）。
//! - 評価器・ネイティブ・生成 JS・生成 Wasm の 4 つの出力先で同じ結果になる。
//! - 効果は `none`（`effects none` の関数から呼べる）。`Result` を返さず、失敗の腕が無い。
//!
//! 生成 JS・Wasm の実行には Node.js を使う（無い環境では失敗する。黙って読み飛ばさない）。ネイティブの生成には `cc` が要る。

use sigil::json::{parse, Value};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");

/// (Sigil の式, 期待する文字列)。リテラルの `-` と最小値は式で作る（`0 - n`・`Int.min_value()`）。
fn cases() -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = Vec::new();
    for n in [
        0i64,
        1,
        9,
        10,
        11,
        99,
        100,
        101,
        12345,
        1_000_000_007,
        999_999_999_999,
        1_000_000_000_000_000_000,
        i64::MAX - 1,
        i64::MAX,
    ] {
        v.push((n.to_string(), n.to_string()));
        if n != 0 {
            v.push((format!("0 - {n}"), (-n).to_string()));
        }
    }
    v.push(("Int.min_value()".into(), i64::MIN.to_string()));
    v.push(("Int.min_value() + 1".into(), (i64::MIN + 1).to_string()));
    v.push(("Int.min_value() + 9".into(), (i64::MIN + 9).to_string()));
    v
}

/// 各ケースの `to_string()` の結果と、同じ値の `console.log(&n)` を交互に出す入口。
fn program(header: &str) -> String {
    let mut body = String::new();
    for (i, (expr, _)) in cases().iter().enumerate() {
        body.push_str(&format!(
            "  let n{i} = {expr};\n  console.log(&n{i}.to_string());\n  console.log(&n{i});\n"
        ));
    }
    format!(
        "{header}\n\npub fn main() -> Int\n  intent \"Int.to_string の試験\"\n  requires none\n  ensures none\n  effects console\n{{\n{body}  return 0;\n}}\n"
    )
}

fn expected_lines() -> Vec<String> {
    cases()
        .into_iter()
        .flat_map(|(_, s)| [s.clone(), s])
        .collect()
}

fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("int-to-string-1270-{tag}-{}", std::process::id()));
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
fn evaluator_matches_decimal_and_console_log() {
    let d = scratch("eval");
    let f = server_file(&d);
    let out = Command::new(SIGIL)
        .args(["--allow", "console", "--root"])
        .arg(&d)
        .arg(&f)
        .output()
        .unwrap();
    ok(&out, "評価器の実行");
    assert_eq!(lines(&out), expected_lines());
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
    assert_eq!(got, expected_lines());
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

fn browser_run(tag: &str, emit: &str, ext: &str, driver: &str) -> Vec<String> {
    let d = scratch(tag);
    let f = d.join("app/main.sigil");
    std::fs::write(
        &f,
        program("module app.main\n  targets browser\n  trust none"),
    )
    .unwrap();
    let out_file = d.join(format!("out.{ext}"));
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
    assert_eq!(browser_run("js", "js", "mjs", JS_DRIVER), expected_lines());
}

#[test]
fn generated_wasm_matches_the_evaluator() {
    assert_eq!(
        browser_run("wasm", "wasm", "mjs", WASM_DRIVER),
        expected_lines()
    );
}

#[test]
fn has_no_effect_and_no_failure_arm() {
    // `effects none` の関数から呼べ、戻り値は `String`（`Result` ではない）。
    let d = scratch("pure");
    let f = d.join("app/main.sigil");
    std::fs::write(
        &f,
        "module app.main\n  targets server\n  trust none\n\npub fn label(n: Int) -> String\n  intent \"整数を文字列にする\"\n  requires none\n  ensures none\n  effects none\n{\n  return n.to_string();\n}\n",
    )
    .unwrap();
    let out = Command::new(SIGIL)
        .args(["check", "--root"])
        .arg(&d)
        .arg(&f)
        .output()
        .unwrap();
    ok(&out, "effects none の関数からの呼び出し");

    // 実装の仕様（`spec --std --json`）でも、効果なし・戻り値 `String`・引数は `Int` だけ。
    let spec = Command::new(SIGIL)
        .args(["spec", "--std", "--json"])
        .output()
        .unwrap();
    ok(&spec, "spec --std --json");
    let v = parse(&String::from_utf8(spec.stdout).unwrap()).unwrap();
    let int = v
        .get("std")
        .and_then(Value::as_array)
        .unwrap()
        .iter()
        .find(|m| {
            m.get("module")
                .and_then(|x| x.get("name"))
                .and_then(Value::as_str)
                == Some("std.core.int_text")
        })
        .expect("std.core.int_text が無い");
    let item = int
        .get("items")
        .and_then(Value::as_array)
        .unwrap()
        .iter()
        .find(|i| i.get("name").and_then(Value::as_str) == Some("to_string"))
        .expect("std.core.int_text.to_string が無い");
    assert_eq!(item.get("returns").and_then(Value::as_str), Some("String"));
    assert!(item
        .get("effects")
        .and_then(Value::as_array)
        .unwrap()
        .is_empty());
    assert_eq!(
        item.get("params").and_then(Value::as_array).unwrap().len(),
        1
    );
}

#[test]
fn type_mismatches_stay_rejected() {
    // `Int` 以外で文字列化メソッドを持たない型・誤った引数には使えない（検査は緩めない）。
    // `Float.to_string` は #1383（ADR 0106）で追加済みのため、ここでは試さない（`float_ops_1383` が担う）。
    for (tag, body) in [
        ("bool", "  let b = true;\n  let t = b.to_string();"),
        ("arg", "  let n = 1;\n  let t = n.to_string(2);"),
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
