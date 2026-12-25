//! `Float` の操作（Issue #1383: `floor`・`ceil`・`round`・`min`・`max`・`abs`・`to_string`、`String.parse_float`）の試験。
//!
//! - 期待値は Rust の `f64`（`floor`・`ceil`・`round`・`abs`・`str::parse`、評価器の表示 `fmt_float` と同じ書き方）から作る。
//!   `min`・`max` と範囲外の `parse_float` だけは Rust の標準と仕様が違う（ADR 0106）ので、表で決めた定義を直接書く。
//! - NaN・無限大・負のゼロ・整数の境界とその前後・2^52 の境界・非正規数・最大値・乱数のビット列、解析の空文字列・不正書式・
//!   範囲外（オーバーフロー・アンダーフロー）・`to_string` → `parse_float` の往復を固定する。
//! - 評価器・ネイティブ・生成 JS・生成 Wasm の 4 つの出力先で同じ結果になる。
//! - すべて効果は `none`、引数は変わらない。

use sigil::json::{parse, Value};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");

/// 評価器の `Float` の表示（`src/shared/text.rs` の `fmt_float` と同じ）。
fn fmt_float(f: f64) -> String {
    if f.is_nan() {
        "NaN".into()
    } else if f.is_infinite() {
        if f > 0.0 { "inf" } else { "-inf" }.into()
    } else {
        let s = format!("{f}");
        if s.contains('.') {
            s
        } else {
            format!("{s}.0")
        }
    }
}

/// 期待の `min`・`max`（ADR 0106）。どちらかが NaN なら NaN、-0 は +0 より小さい。
fn ieee_min(a: f64, b: f64) -> f64 {
    if a.is_nan() {
        return a;
    }
    if b.is_nan() {
        return b;
    }
    if a < b {
        a
    } else if b < a {
        b
    } else if a.is_sign_negative() {
        a
    } else {
        b
    }
}

fn ieee_max(a: f64, b: f64) -> f64 {
    if a.is_nan() {
        return a;
    }
    if b.is_nan() {
        return b;
    }
    if a > b {
        a
    } else if b > a {
        b
    } else if a.is_sign_positive() {
        a
    } else {
        b
    }
}

/// 期待の `parse_float`（ADR 0106）。Rust の `str::parse` と同じ書式で、有限の範囲を超える値（Rust は無限大にする）だけ失敗。
fn expected_parse(s: &str) -> String {
    match s.parse::<f64>() {
        Ok(v) if v.is_infinite() && !s.to_ascii_lowercase().contains("inf") => "Err".into(),
        Ok(v) => format!("Ok:{}", fmt_float(v)),
        Err(_) => "Err".into(),
    }
}

/// 特別な値と境界のビット列。
fn special_bits() -> Vec<u64> {
    let f = |x: f64| x.to_bits();
    let mut v: Vec<u64> = vec![
        0,
        1u64 << 63,
        f(1.0),
        f(-1.0),
        f(0.5),
        f(-0.5),
        f(1.5),
        f(-1.5),
        f(2.5),
        f(-2.5),
        f(3.5),
        f(0.49999999999999994),
        f(-0.49999999999999994),
        f(0.5000000000000001),
        f(0.9999999999999999),
        f(-0.9999999999999999),
        f(1.0000000000000002),
        f(1.9999999999999998),
        f(2.0),
        f(2.0000000000000004),
        f(-2.0),
        f(-1.9999999999999998),
        f(-2.0000000000000004),
        f(4503599627370495.5),
        f(4503599627370496.0),
        f(4503599627370497.0),
        f(-4503599627370495.5),
        f(9007199254740992.0),
        f(9007199254740994.0),
        f(1e15 + 0.5),
        f(123456789.125),
        f(-123456789.875),
        f(f64::MAX),
        f(f64::MIN),
        f(f64::MIN_POSITIVE),
        f(5e-324),
        f(-5e-324),
        0x000f_ffff_ffff_ffff,
        f(f64::INFINITY),
        f(f64::NEG_INFINITY),
        f(f64::NAN),
        0xfff8_0000_0000_0000,
        0x7ff0_0000_0000_0001,
        f(0.1),
        f(0.2),
        f(0.3),
        f(1.0 / 3.0),
        f(2.0 / 3.0),
        f(1e21),
        f(1e22),
        f(1e23),
        f(1e-7),
        f(100.0),
        f(255.0),
        f(16777216.0),
        f(0.000001),
        f(0.1 + 0.2),
        f(std::f64::consts::PI),
        f(-std::f64::consts::E),
        f(2f64.powi(-1022)),
        f(2f64.powi(-1000)),
        f(2f64.powi(1023)),
        f(2f64.powi(-1)),
        f(2f64.powi(60)),
        f(2f64.powi(-60)),
    ];
    // 2 の冪の前後（区間の幅が左右で違う境界）。
    for e in [
        -1074i32, -1073, -1022, -500, -52, -10, -1, 0, 1, 10, 52, 53, 100, 500, 1000, 1023,
    ] {
        // 2^e のビット列（powi は非正規数の冪で 0 になるので、ビットから直接作る）。
        let p = if e < -1022 {
            1u64 << (e + 1074)
        } else {
            ((e + 1023) as u64) << 52
        };
        v.extend([p - 1, p, p + 1]);
    }
    // 整数と x.5 の前後。
    for n in [
        0i64,
        1,
        2,
        3,
        7,
        10,
        100,
        1000,
        65535,
        65536,
        1 << 31,
        1 << 40,
        (1 << 52) - 1,
    ] {
        let x = n as f64;
        let b = x.to_bits();
        v.extend([b, b.wrapping_sub(1), b + 1]);
        let h = (x + 0.5).to_bits();
        v.extend([h, h.wrapping_sub(1), h + 1]);
        v.push((-x).to_bits());
        v.push((-(x + 0.5)).to_bits());
    }
    // 乱数（固定の種）。指数が一様になるビット列と、小数 2 桁の「きれいな」値。
    let mut s: u64 = 0x2545_f491_4f6c_dd1d;
    let mut next = || {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        s
    };
    for _ in 0..40 {
        v.push(next());
    }
    for _ in 0..30 {
        let n = (next() % 2_000_000) as i64 - 1_000_000;
        v.push((n as f64 / 100.0).to_bits());
    }
    v
}

fn int_literal(bits: u64) -> String {
    let n = bits as i64;
    if n == i64::MIN {
        "Int.min_value()".into()
    } else {
        n.to_string()
    }
}

/// 解析の入力（空文字列・不正書式・範囲外・境界・往復しない書き方）。
const PARSE_FIXED: &[&str] = &[
    "",
    " ",
    "0",
    "-0",
    "+0",
    "0.0",
    "-0.0",
    "1",
    "-1",
    "+1",
    "1.5",
    "-1.5",
    "1.",
    ".5",
    "-.5",
    "+.5",
    "00012.50",
    "3.14159",
    "0.1",
    "0.30000000000000004",
    "123456789012345678901234567890",
    "1e3",
    "1E3",
    "1e+3",
    "1e-3",
    "1.5e2",
    "1.e2",
    "-2.5E-3",
    "1e0",
    "0e999",
    "0e-999",
    "5e-324",
    "4.9406564584124654e-324",
    "2.4703282292062327e-324",
    "2.4703282292062328e-324",
    "1e-400",
    "-1e-400",
    "1e-99999999999",
    "2.2250738585072014e-308",
    "2.2250738585072011e-308",
    "1.7976931348623157e308",
    "1.7976931348623158e308",
    "1.7976931348623159e308",
    "1e309",
    "-1e309",
    "1e400",
    "1e99999999999",
    "9007199254740993",
    "9007199254740992.5",
    "4503599627370496.5",
    "nan",
    "NaN",
    "NAN",
    "-nan",
    "inf",
    "Inf",
    "INFINITY",
    "-inf",
    "+infinity",
    "infinit",
    "in",
    "nan1",
    "abc",
    "1a",
    "a1",
    "1 ",
    " 1",
    "1 2",
    "1,5",
    "1_000",
    "0x10",
    "0b1",
    "--1",
    "+-1",
    "-",
    "+",
    ".",
    "-.",
    "e5",
    ".e5",
    "1e",
    "1e+",
    "1e-",
    "1e5.5",
    "1.2.3",
    "1..2",
    "１",
];

/// 固定の入力に、仮数の桁数が指数の頭打ちより長い入力を足す（桁数を考えずに指数を切り詰めると結果が変わる）。
/// 期待値は手で決める（Rust の `str::parse` はこの長さと指数の組で誤る）。
fn parse_inputs() -> Vec<(String, String)> {
    // (Sigil の式, 期待する表示)。長い入力は、16 進文字の長い並びを秘密と誤認する生成後の走査を避けるため、
    // 文字列リテラルでなく実行時に組み立てる（`long`）。
    let mut v: Vec<(String, String)> = PARSE_FIXED
        .iter()
        .map(|s| (format!("\"{s}\""), expected_parse(s)))
        .collect();
    v.push((
        "long(&\"1\", &\"e-100200\")".into(), // 実値は 1e-100
        format!("Ok:{}", fmt_float(1e-100)),
    ));
    v.push(("long(&\"1\", &\"e-1000000\")".into(), "Ok:0.0".into())); // 実値は 1e-899900
    v.push(("long(&\"0.\", &\"1e1000000\")".into(), "Err".into())); // 実値は 1e899899（範囲外）
    v
}

fn program(header: &str) -> String {
    let mut push_bits = String::new();
    for b in special_bits() {
        push_bits.push_str(&format!("  xs.push({});\n", int_literal(b)));
    }
    let mut push_pairs = String::new();
    for b in pair_bits() {
        push_pairs.push_str(&format!("  ps.push({});\n", int_literal(b)));
    }
    let mut push_strs = String::new();
    for (expr, _) in parse_inputs() {
        push_strs.push_str(&format!("  ss.push({expr});\n"));
    }
    format!(
        r#"{header}

fn show_parse(s: &String) -> String
  intent "parse_float の結果を比較用の文字列にする"
  requires none
  ensures none
  effects none
{{
  return match s.parse_float() {{
    Result.Ok(f) => "Ok:".concat(&f.to_string()),
    Result.Err(_) => "Err",
  }};
}}

fn refs_ops(x: &Float, y: &Float) -> Float
  intent "参照の Float を受け手・引数にして 7 操作を組み合わせる"
  requires none
  ensures none
  effects none
{{
  return x.floor().max(y.ceil()).min(x.abs()).max(y.round());
}}

fn refs_str(x: &Float) -> String
  intent "参照の Float の to_string"
  requires none
  ensures none
  effects none
{{
  return x.to_string();
}}

fn long(head: &String, tail: &String) -> String
  intent "head の後ろに 0 を 100100 個並べ、さらに tail を続けた文字列"
  requires none
  ensures none
  effects none
{{
  let mut b = head.as_bytes();
  let mut n = 0;
  while n < 100100 {{
    b.push(48);
    n = n + 1;
  }}
  b.extend(&tail.as_bytes());
  return match b.to_string_utf8() {{
    Result.Ok(s) => s,
    Result.Err(_) => "",
  }};
}}

fn at(xs: &List<Int>, i: Int) -> Int
  intent "i 番目の Int（範囲外は 0）"
  requires none
  ensures none
  effects none
{{
  return match xs.get(i) {{
    Option.Some(v) => v,
    Option.None => 0,
  }};
}}

fn round_trips(x: Float, t: &String) -> Bool
  intent "to_string の結果 t を parse_float で読み戻すと同じ値（NaN は NaN）に戻るか"
  requires none
  ensures none
  effects none
{{
  return match t.parse_float() {{
    Result.Ok(y) => Float.to_bits(y) == Float.to_bits(x) || (x != x && y != y),
    Result.Err(_) => false,
  }};
}}

pub fn main() -> Int
  intent "Float 操作の試験"
  requires none
  ensures none
  effects console
{{
  let mut xs = List.new();
{push_bits}  let mut i = 0;
  while i < xs.len() {{
    let x = Float.from_bits(at(&xs, i));
    let t = x.to_string();
    console.log(&t);
    console.log(&x);
    console.log(&x.floor());
    console.log(&x.ceil());
    console.log(&x.round());
    console.log(&x.abs());
    console.log(&round_trips(x, &t));
    i = i + 1;
  }}
  let mut ps = List.new();
{push_pairs}  let mut a = 0;
  while a < ps.len() {{
    let mut b = 0;
    while b < ps.len() {{
      let x = Float.from_bits(at(&ps, a));
      let y = Float.from_bits(at(&ps, b));
      console.log(&x.min(y));
      console.log(&x.max(y));
      console.log(&refs_ops(&x, &y));
      b = b + 1;
    }}
    a = a + 1;
  }}
  let mut r = 0;
  while r < ps.len() {{
    let x = Float.from_bits(at(&ps, r));
    console.log(&refs_str(&x));
    r = r + 1;
  }}
  let mut ss = List.new();
{push_strs}  let mut k = 0;
  while k < ss.len() {{
    match ss.get(k) {{
      Option.Some(s) => {{
        console.log(&show_parse(&s));
      }}
      Option.None => {{
        console.log(&"none");
      }}
    }}
    k = k + 1;
  }}
  return 0;
}}
"#
    )
}

fn pair_bits() -> Vec<u64> {
    let f = |x: f64| x.to_bits();
    vec![
        0,
        1u64 << 63,
        f(1.0),
        f(-1.0),
        f(2.5),
        f(-2.5),
        f(f64::NAN),
        0xfff8_0000_0000_0000,
        f(f64::INFINITY),
        f(f64::NEG_INFINITY),
        f(f64::MAX),
        f(5e-324),
        f(-5e-324),
        f(0.1),
    ]
}

fn expected() -> Vec<String> {
    let mut out = Vec::new();
    for b in special_bits() {
        let x = f64::from_bits(b);
        out.push(fmt_float(x));
        out.push(fmt_float(x));
        for v in [x.floor(), x.ceil(), x.round(), x.abs()] {
            out.push(fmt_float(v));
        }
        out.push("true".into());
    }
    for a in pair_bits() {
        for b in pair_bits() {
            let (x, y) = (f64::from_bits(a), f64::from_bits(b));
            out.push(fmt_float(ieee_min(x, y)));
            out.push(fmt_float(ieee_max(x, y)));
            // 参照経由（`refs_ops`）: x.floor().max(y.ceil()).min(x.abs()).max(y.round())
            let v = ieee_max(ieee_min(ieee_max(x.floor(), y.ceil()), x.abs()), y.round());
            out.push(fmt_float(v));
        }
    }
    for a in pair_bits() {
        out.push(fmt_float(f64::from_bits(a)));
    }
    for (_, want) in parse_inputs() {
        out.push(want);
    }
    out
}

fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("float-ops-1383-{tag}-{}", std::process::id()));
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

fn assert_same(got: &[String], want: &[String]) {
    assert_eq!(got.len(), want.len(), "行数が違う");
    for (i, (g, w)) in got.iter().zip(want).enumerate() {
        assert_eq!(g, w, "{i} 行目が違う");
    }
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
fn evaluator_runs_all_float_ops_and_boundaries() {
    let d = scratch("eval");
    let f = server_file(&d);
    let out = Command::new(SIGIL)
        .args(["--allow", "console", "--root"])
        .arg(&d)
        .arg(&f)
        .output()
        .unwrap();
    ok(&out, "評価器の実行");
    assert_same(&lines(&out), &expected());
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
    assert_same(&got, &expected());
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
    assert_same(&browser_run("js", "js", JS_DRIVER), &expected());
}

#[test]
fn generated_wasm_matches_the_evaluator() {
    assert_same(&browser_run("wasm", "wasm", WASM_DRIVER), &expected());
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
  let x = match s.parse_float() {
    Result.Ok(v) => v,
    Result.Err(_) => 0.0,
  };
  let y = x.floor().min(x.ceil()).max(x.round()).abs();
  return y.to_string();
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
                == Some("std.core.float_ops")
        })
        .expect("std.core.float_ops が無い");
    let items = m.get("items").and_then(Value::as_array).unwrap();
    for (name, ret, params) in [
        ("floor", "Float", 1usize),
        ("ceil", "Float", 1),
        ("round", "Float", 1),
        ("min", "Float", 2),
        ("max", "Float", 2),
        ("abs", "Float", 1),
        ("to_string", "String", 1),
        ("parse_float", "Result<Float, ParseError>", 1),
    ] {
        let item = items
            .iter()
            .find(|i| i.get("name").and_then(Value::as_str) == Some(name))
            .unwrap_or_else(|| panic!("std.core.float_ops.{name} が無い"));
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
        ("floor_with_arg", "  let x = 1.5; let r = x.floor(2.0);"),
        ("ceil_with_arg", "  let x = 1.5; let r = x.ceil(1);"),
        ("round_with_arg", "  let x = 1.5; let r = x.round(1.0);"),
        ("abs_with_arg", "  let x = 1.5; let r = x.abs(1.0);"),
        ("min_no_arg", "  let x = 1.5; let r = x.min();"),
        ("min_int_arg", "  let x = 1.5; let r = x.min(1);"),
        ("max_two_args", "  let x = 1.5; let r = x.max(1.0, 2.0);"),
        (
            "to_string_with_arg",
            "  let x = 1.5; let r = x.to_string(2);",
        ),
        ("int_floor", "  let n = 1; let r = n.floor();"),
        ("int_abs", "  let n = 1; let r = n.abs();"),
        (
            "parse_float_with_arg",
            r#"  let s = "1"; let r = s.parse_float(&"2");"#,
        ),
        (
            "parse_float_on_float",
            "  let x = 1.5; let r = x.parse_float();",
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
