//! P2-1 段 2（Issue #863、ADR 0039）: JavaScript 出力の Float・String スカラー核の試験。
//!
//! - 同じソース・入口・引数を SIR 評価器と生成した `.mjs` で実行し、値（Float はビット一致・NaN は NaN 同士、
//!   String はスカラー列）・停止の種類・`console.log` の記録（回数・順序・文字列）を比較する。
//! - 段 2 の対応集合の外（`lines`／`parse_int`／`as_bytes`／`to_int`・集成値・クロージャ）は生成前に拒否され、
//!   出力ファイルは作られず、既存の出力も上書きされない。
//! - 入口の Float／String の型不正と孤立サロゲートの文字列は、実行前に `failure.kind=entry` で拒否される。
//!
//! 実行環境の記録: 生成した ES module の実行には Node.js（`node`）を使う。**Node.js の成功はブラウザ対応を
//! 意味しない**（ADR 0039 決定 6）。Chromium／Firefox／WebKit での確認は後続段の完了条件で、本試験は行わない。
//! Node.js が無い環境ではこの試験は失敗する（黙って読み飛ばさない）。

use sigil::exec::{Arg, Options, RunError};
use sigil::ir::{
    Block, Const, Func, Local, Operand, Place, Program, Rvalue, Stmt, StopSite, Term, Ty,
};
use sigil::shared_text::fmt_float;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");

/// 生成物を import して `invoke` を呼ぶ検証用の入口。文字列と Float は 16 進で出し、1 行 2 組（`logs=`・結果）にする。
/// 引数: `<mjs> <モード> <引数>...`。引数は `i:<10進>`・`f:<ビット 16 桁>`・`s:<UTF-8 の 16 進>`・
/// `u16:<コード単位の 10 進,...>`・`b:true`・`u`・`raw:<JS 式>`。
const DRIVER: &str = r#"
import { pathToFileURL } from "node:url";
import { readFileSync } from "node:fs";
const [mjs, casesFile] = process.argv.slice(2);
const mod = await import(pathToFileURL(mjs).href);
const hex = (s) => Buffer.from(s, "utf8").toString("hex");
const bits = (x) => { const b = Buffer.alloc(8); b.writeDoubleBE(x); return b.toString("hex"); };
const decode = (a) => {
  if (a.startsWith("i:")) return BigInt(a.slice(2));
  if (a.startsWith("f:")) return Buffer.from(a.slice(2), "hex").readDoubleBE();
  if (a.startsWith("s:")) return Buffer.from(a.slice(2), "hex").toString("utf8");
  if (a.startsWith("u16:")) return String.fromCharCode(...a.slice(4).split(",").filter(Boolean).map(Number));
  if (a.startsWith("b:")) return a.slice(2) === "true";
  if (a === "u") return null;
  if (a.startsWith("raw:")) return eval(a.slice(4));
  throw new Error("bad arg " + a);
};
const out = [];
for (const c of JSON.parse(readFileSync(casesFile, "utf8"))) {
  const logs = [];
  const host = c.mode === "ok" ? { log: (t) => { logs.push(t); } } : undefined;
  const r = mod.invoke(c.args.map(decode), host);
  out.push("logs=" + logs.map(hex).join(","));
  if (r.ok) {
    const v = r.value;
    const t = typeof v;
    out.push("ok=" + (t === "bigint" ? "i:" + v.toString() : t === "number" ? "f:" + bits(v) : t === "string" ? "s:" + hex(v) : t === "boolean" ? "b:" + v : "u"));
  } else if (r.failure.kind === "stop") {
    const s = r.failure.stop;
    out.push("fail=stop:" + s.kind + ":" + s.func + ":" + s.line + ":" + (s.during ? s.during.join("/") : "-"));
  } else {
    out.push("fail=" + r.failure.kind);
  }
}
console.log(out.join("\n"));
"#;

fn base(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sigil_js863_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("app")).unwrap();
    std::fs::write(d.join("driver.mjs"), DRIVER).unwrap();
    d
}

fn module(body: &str) -> String {
    format!("module app.main\n  targets browser\n  trust none\n\n{body}")
}

fn write_main(dir: &Path, src: &str) {
    std::fs::write(dir.join("app/main.sigil"), module(src)).unwrap();
}

fn build_js(dir: &Path, func: &str, out: &Path) -> Output {
    Command::new(SIGIL)
        .current_dir(dir)
        .args(["build", "--emit", "js", "--root", "."])
        .arg("app/main.sigil")
        .arg(func)
        .arg("-o")
        .arg(out)
        .output()
        .unwrap()
}

fn unhex(h: &str) -> String {
    let b: Vec<u8> = (0..h.len() / 2)
        .map(|i| u8::from_str_radix(&h[2 * i..2 * i + 2], 16).unwrap())
        .collect();
    String::from_utf8(b).unwrap()
}

fn hex(s: &str) -> String {
    s.bytes().map(|b| format!("{b:02x}")).collect()
}

/// JS 側の結果の並び: 各ケースの (ログ, 結果の正規形)。ケース全部を 1 回の node 実行で流す。
fn run_js_many(
    dir: &Path,
    mjs: &Path,
    mode: &str,
    cases: &[Vec<String>],
) -> Vec<(Vec<String>, String)> {
    let json = cases
        .iter()
        .map(|a| {
            let args: Vec<String> = a.iter().map(|x| format!("{x:?}")).collect();
            format!("{{\"mode\":\"{mode}\",\"args\":[{}]}}", args.join(","))
        })
        .collect::<Vec<_>>()
        .join(",");
    let file = dir.join("cases.json");
    std::fs::write(&file, format!("[{json}]")).unwrap();
    let o = Command::new("node")
        .arg(dir.join("driver.mjs"))
        .arg(mjs)
        .arg(&file)
        .output()
        .expect("node（ES module の実行環境）が必要");
    assert!(
        o.status.success(),
        "node が失敗: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    let out = String::from_utf8(o.stdout).unwrap();
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), cases.len() * 2, "{out}");
    lines
        .chunks(2)
        .map(|c| {
            let logs = c[0].strip_prefix("logs=").unwrap();
            let logs = if logs.is_empty() {
                vec![]
            } else {
                logs.split(',').map(unhex).collect()
            };
            (logs, c[1].to_string())
        })
        .collect()
}

fn run_js(dir: &Path, mjs: &Path, mode: &str, args: &[String]) -> (Vec<String>, String) {
    run_js_many(dir, mjs, mode, &[args.to_vec()]).remove(0)
}

/// JS の結果を評価器の `Outcome.value` と同じ表記にする（Float はビットから `fmt_float`、String は Debug）。
fn js_value_display(res: &str) -> String {
    if let Some(v) = res.strip_prefix("ok=") {
        let (k, p) = v.split_once(':').unwrap_or((v, ""));
        let shown = match k {
            "i" => p.to_string(),
            "b" => p.to_string(),
            "f" => fmt_float(f64::from_bits(u64::from_str_radix(p, 16).unwrap())),
            "s" => format!("{:?}", unhex(p)),
            _ => "()".to_string(),
        };
        format!("ok {shown}")
    } else {
        let f = res
            .strip_prefix("fail=stop:")
            .unwrap_or_else(|| panic!("{res}"));
        let p: Vec<&str> = f.split(':').collect();
        format!("stop {} {} {} {}", p[0], p[1], p[2], p[3])
    }
}

fn eval_norm(dir: &Path, func: &str, args: &[Arg]) -> (String, String) {
    let entry = dir.join("app/main.sigil");
    match sigil::ir_eval::run_project_with(dir, &entry, func, args, &Options::captured()) {
        Ok(o) => (o.output, format!("ok {}", o.value)),
        Err(f) => match f.error {
            RunError::Stop(s) => (
                f.output,
                format!(
                    "stop {:?} {} {} {}",
                    s.kind,
                    s.func,
                    s.line,
                    s.during
                        .as_ref()
                        .map(|(f, c)| format!("{f}/{c:?}"))
                        .unwrap_or_else(|| "-".into())
                ),
            ),
            e => panic!("評価器が停止以外で失敗: {e}"),
        },
    }
}

fn js_arg(a: &Arg) -> String {
    match a {
        Arg::Int(n) => format!("i:{n}"),
        Arg::Float(x) => format!("f:{:016x}", x.to_bits()),
        Arg::Str(s) => format!("s:{}", hex(s)),
        Arg::Bool(b) => format!("b:{b}"),
        other => panic!("{other:?}"),
    }
}

/// 同じ入口・引数を評価器と生成 JS で実行して一致を確かめ、評価器側の正規形を返す。
fn compare(tag: &str, src: &str, func: &str, cases: &[Vec<Arg>]) -> Vec<String> {
    let dir = base(tag);
    write_main(&dir, src);
    let mjs = dir.join("out.mjs");
    let b = build_js(&dir, func, &mjs);
    assert!(
        b.status.success(),
        "生成に失敗: {}",
        String::from_utf8_lossy(&b.stderr)
    );
    let js_cases: Vec<Vec<String>> = cases
        .iter()
        .map(|a| a.iter().map(js_arg).collect())
        .collect();
    let got = run_js_many(&dir, &mjs, "ok", &js_cases);
    let mut all = vec![];
    for (a, (gl, gr)) in cases.iter().zip(got) {
        let (wl, wv) = eval_norm(&dir, func, a);
        // 評価器の出力は各記録の後ろに LF。記録の中の改行と区別しないよう、連結した文字列で比べる。
        let joined: String = gl.iter().map(|l| format!("{l}\n")).collect();
        assert_eq!(joined, wl, "{tag}: 引数 {a:?} の console.log");
        assert_eq!(js_value_display(&gr), wv, "{tag}: 引数 {a:?} の値");
        all.push(wv);
    }
    let _ = std::fs::remove_dir_all(&dir);
    all
}

fn fl(x: f64) -> Arg {
    Arg::Float(x)
}

fn st(s: &str) -> Arg {
    Arg::Str(s.to_string())
}

const FLOAT_SRC: &str = r#"pub fn arith(a: Float, b: Float) -> Float
  intent "四則と符号反転"
  requires none
  ensures none
  effects console
{
  console.log(&(a + b));
  console.log(&(a - b));
  console.log(&(a * b));
  console.log(&(a / b));
  console.log(&(-a));
  return (a * b - a / b) + -b;
}

pub fn show(a: Float) -> Float
  intent "表示して返す"
  requires none
  ensures none
  effects console
{
  console.log(&a);
  console.log(&(a * 3.0));
  return a;
}

pub fn cmp(a: Float, b: Float) -> Bool
  intent "比較の記録"
  requires none
  ensures none
  effects console
{
  console.log(&(a < b));
  console.log(&(a <= b));
  console.log(&(a > b));
  console.log(&(a >= b));
  console.log(&(a == b));
  console.log(&(a != b));
  return a == b;
}

pub fn conv(n: Int) -> Float
  intent "Int から Float への変換"
  requires none
  ensures none
  effects console
{
  let x = to_float(n);
  console.log(&x);
  return x;
}

pub fn lits(n: Int) -> Float
  intent "Float のリテラルの表示"
  requires none
  ensures none
  effects console
{
  console.log(&0.1);
  console.log(&1.5);
  console.log(&100.0);
  console.log(&1000000000000000000000.0);
  console.log(&0.0000001);
  console.log(&123456789.125);
  console.log(&(0.1 + 0.2));
  console.log(&(to_float(n) * 0.0));
  return 2.5;
}
"#;

/// 表示・単項の確認に使う Float（境界値）。
fn float_samples() -> Vec<f64> {
    vec![
        0.0,
        -0.0,
        1.0,
        -1.0,
        0.1,
        0.2,
        1.5,
        -2.75,
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::MAX,
        f64::MIN_POSITIVE,
        5e-324,
        1e21,
        1e-7,
        9007199254740993.0,
        900719925474099.0 + 0.25,
        900719925474099.0 + 0.75,
    ]
}

/// 二項演算の組み合わせに使う Float（評価器の実行が重いので絞る）。
fn float_pair_samples() -> Vec<f64> {
    vec![
        0.0,
        -0.0,
        0.1,
        -2.75,
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::MAX,
        5e-324,
    ]
}

#[test]
fn float_arithmetic_matches_evaluator() {
    let xs = float_pair_samples();
    let mut cases = vec![];
    for &a in &xs {
        for &b in &xs {
            cases.push(vec![fl(a), fl(b)]);
        }
    }
    let r = compare("float_arith", FLOAT_SRC, "arith", &cases);
    assert!(r.iter().any(|v| v == "ok NaN"));
    assert!(r.iter().any(|v| v == "ok inf"));
    assert!(r.iter().any(|v| v == "ok -inf"));
}

#[test]
fn float_comparisons_match_evaluator() {
    let xs = [0.0, -0.0, 0.1, f64::NAN, f64::INFINITY, f64::NEG_INFINITY];
    let mut cases = vec![];
    for &a in &xs {
        for &b in &xs {
            cases.push(vec![fl(a), fl(b)]);
        }
    }
    let r = compare("float_cmp", FLOAT_SRC, "cmp", &cases);
    assert!(r.iter().any(|v| v == "ok true") && r.iter().any(|v| v == "ok false"));
}

#[test]
fn float_display_matches_evaluator_for_boundary_values() {
    // 最短桁の選び方（ちょうど中間のときは切り上げ）・指数を使わない表記・負のゼロ・NaN・無限大。
    let cases: Vec<Vec<Arg>> = float_samples().into_iter().map(|x| vec![fl(x)]).collect();
    let r = compare("float_show", FLOAT_SRC, "show", &cases);
    assert_eq!(r[0], "ok 0.0");
    assert_eq!(r[1], "ok -0.0");
}

#[test]
fn float_literals_and_negative_zero_match_evaluator() {
    let cases: Vec<Vec<Arg>> = [0i64, 1, -1, i64::MAX]
        .iter()
        .map(|&n| vec![Arg::Int(n)])
        .collect();
    compare("float_lits", FLOAT_SRC, "lits", &cases);
    // 返す値のビット（負のゼロ）も評価器と一致する。
    let src = "pub fn nz(a: Float) -> Float\n  intent \"負のゼロ\"\n  requires none\n  ensures none\n  effects none\n{\n  return -a;\n}\n";
    let r = compare(
        "neg_zero",
        src,
        "nz",
        &[vec![fl(0.0)], vec![fl(-0.0)], vec![fl(f64::NAN)]],
    );
    assert_eq!(r[0], "ok -0.0");
    assert_eq!(r[1], "ok 0.0");
}

#[test]
fn to_float_rounding_boundaries_match_evaluator() {
    let ns = [
        0,
        1,
        -1,
        (1i64 << 53) - 1,
        1 << 53,
        (1 << 53) + 1,
        (1 << 53) + 2,
        (1 << 53) + 3,
        i64::MAX,
        i64::MIN,
        i64::MIN + 1,
        9_223_372_036_854_775_295,
        9_223_372_036_854_775_296,
        9_223_372_036_854_775_297,
    ];
    let cases: Vec<Vec<Arg>> = ns.iter().map(|&n| vec![Arg::Int(n)]).collect();
    let r = compare("to_float", FLOAT_SRC, "conv", &cases);
    assert_eq!(r[5], "ok 9007199254740992.0");
    assert_eq!(r[6], "ok 9007199254740994.0");
}

const STRING_SRC: &str = r#"pub fn probe(s: String) -> String
  intent "String の操作の記録"
  requires none
  ensures none
  effects console
{
  let t = s.trim();
  console.log(&s);
  console.log(&t);
  console.log(&s.char_count());
  console.log(&t.char_count());
  console.log(&s.is_empty());
  console.log(&t.is_empty());
  let c = t.clone();
  console.log(&(c == t));
  return c;
}

pub fn order(a: String, b: String) -> Bool
  intent "辞書順の比較の記録"
  requires none
  ensures none
  effects console
{
  console.log(&(a < b));
  console.log(&(a <= b));
  console.log(&(a > b));
  console.log(&(a >= b));
  console.log(&(a == b));
  console.log(&(a != b));
  return a < b;
}

pub fn lit(n: Int) -> String
  intent "文字列リテラル"
  requires none
  ensures none
  effects console
{
  let s = "こんにちは😀 é\r\n\t\"\\";
  console.log(&s);
  console.log(&s.char_count());
  return s;
}
"#;

fn string_samples() -> Vec<&'static str> {
    vec![
        "",
        " ",
        "abc",
        "  abc \t\n",
        "abd",
        "ab",
        "ABC",
        "é",
        "e\u{301}",
        "\u{e000}",
        "\u{ffff}",
        "😀",
        "😀😀",
        "\u{10000}",
        "\u{10ffff}",
        "a\u{1F600}b",
        "こんにちは",
        "\u{85}x\u{85}",
        "\u{a0}x\u{a0}",
        "\u{2003}x\u{3000}",
        "\u{feff}x",
        "\u{200b}x",
        "\u{180e}x",
        "line1\r\nline2\r\n",
        "\u{2028}x\u{2029}",
    ]
}

#[test]
fn string_operations_match_evaluator() {
    let cases: Vec<Vec<Arg>> = string_samples().iter().map(|s| vec![st(s)]).collect();
    let r = compare("string_probe", STRING_SRC, "probe", &cases);
    assert_eq!(r[3], "ok \"abc\"");
}

#[test]
fn string_order_is_scalar_order_not_utf16_order() {
    // 全組み合わせは評価器の実行が重いので、順序が分かれる代表だけを組み合わせる。
    let xs: Vec<&str> = vec![
        "",
        "abc",
        "abd",
        "ab",
        "é",
        "e\u{301}",
        "\u{e000}",
        "\u{ffff}",
        "😀",
        "😀😀",
        "\u{10000}",
        "\u{10ffff}",
        "a\u{1F600}b",
        "こんにちは",
    ];
    let mut cases = vec![];
    for a in &xs {
        for b in &xs {
            cases.push(vec![st(a), st(b)]);
        }
    }
    let r = compare("string_order", STRING_SRC, "order", &cases);
    assert!(r.iter().any(|v| v == "ok true") && r.iter().any(|v| v == "ok false"));
    // 補助平面の文字（UTF-16 では D800 台）は U+E000〜U+FFFF より大きい。
    let r = compare(
        "string_order_bmp",
        STRING_SRC,
        "order",
        &[vec![st("\u{ffff}"), st("\u{10000}")]],
    );
    assert_eq!(r[0], "ok true");
}

#[test]
fn string_literals_and_char_count_match_evaluator() {
    compare("string_lit", STRING_SRC, "lit", &[vec![Arg::Int(0)]]);
}

const STR_FLOAT_MIX_SRC: &str = r#"pub fn pick(flag: Bool, a: Float, s: String) -> String
  intent "分岐・ループと Float・String の局所変数"
  requires none
  ensures none
  effects console
{
  let mut x = a;
  let mut out = s.trim();
  let mut i = 0;
  while i < 3 {
    x = x * 2.0;
    console.log(&x);
    i = i + 1;
  }
  if flag && x > 0.0 {
    out = "big";
  }
  console.log(&out);
  return out;
}

pub fn contract(x: Float) -> Float
  intent "Float の契約"
  requires x > 0.0
  ensures result >= x
  effects none
{
  return x * 2.0;
}

pub fn through(x: Float) -> Float
  intent "契約違反の伝播"
  requires none
  ensures none
  effects none
{
  return contract(x) + 1.0;
}
"#;

#[test]
fn locals_loops_and_contracts_with_float_and_string_match_evaluator() {
    let cases = vec![
        vec![Arg::Bool(true), fl(1.5), st("  x ")],
        vec![Arg::Bool(false), fl(1.5), st("  x ")],
        vec![Arg::Bool(true), fl(-1.0), st("y")],
        vec![Arg::Bool(true), fl(f64::NAN), st("")],
    ];
    compare("mix", STR_FLOAT_MIX_SRC, "pick", &cases);
    let cases: Vec<Vec<Arg>> = [1.0, 0.0, -1.0, f64::NAN, f64::INFINITY]
        .iter()
        .map(|&x| vec![fl(x)])
        .collect();
    let r = compare("float_contract", STR_FLOAT_MIX_SRC, "through", &cases);
    assert!(r.iter().any(|v| v.starts_with("stop RequiresViolated")));
}

// ---- ホスト境界（入口の引数） ----

fn built(tag: &str, src: &str, func: &str) -> (PathBuf, PathBuf) {
    let dir = base(tag);
    write_main(&dir, src);
    let mjs = dir.join("out.mjs");
    let b = build_js(&dir, func, &mjs);
    assert!(b.status.success(), "{}", String::from_utf8_lossy(&b.stderr));
    (dir, mjs)
}

#[test]
fn invalid_float_and_string_entry_arguments_are_rejected_before_running() {
    let (dir, mjs) = built("entry_args", STRING_SRC, "probe");
    let bad: Vec<Vec<String>> = vec![
        vec!["raw:5n".into()],
        vec!["raw:5".into()],
        vec!["raw:null".into()],
        vec!["raw:true".into()],
        vec!["raw:new String(\"x\")".into()],
        vec!["raw:[\"x\"]".into()],
        vec!["u16:55357".into()],       // 孤立した上位サロゲート
        vec!["u16:56832".into()],       // 孤立した下位サロゲート
        vec!["u16:97,55357,98".into()], // 上位サロゲートの後が通常文字
        vec!["u16:56832,55357".into()], // 順序が逆
        vec!["u16:55357,55357,56832".into()],
        vec!["u16:97,56832".into()],
    ];
    for a in bad {
        let (logs, res) = run_js(&dir, &mjs, "ok", &a);
        assert!(logs.is_empty(), "{a:?}: 本体が実行された");
        assert_eq!(res, "fail=entry", "{a:?}");
    }
    // 対になったサロゲートと空文字列は受け付ける。
    for a in [vec!["u16:55357,56832".to_string()], vec!["s:".to_string()]] {
        let (_, res) = run_js(&dir, &mjs, "ok", &a);
        assert!(res.starts_with("ok="), "{a:?}: {res}");
    }
    let _ = std::fs::remove_dir_all(&dir);

    let (dir, mjs) = built("entry_float", FLOAT_SRC, "arith");
    for a in [
        vec!["raw:1n", "raw:2"],
        vec!["raw:\"1\"", "raw:2"],
        vec!["raw:1", "raw:null"],
        vec!["raw:1"],
        vec!["raw:1", "raw:2", "raw:3"],
        vec!["raw:new Number(1)", "raw:2"],
    ] {
        let a: Vec<String> = a.into_iter().map(String::from).collect();
        let (logs, res) = run_js(&dir, &mjs, "ok", &a);
        assert!(logs.is_empty(), "{a:?}: 本体が実行された");
        assert_eq!(res, "fail=entry", "{a:?}");
    }
    // NaN・無限大・負のゼロは Float として受け付ける。
    for a in ["raw:NaN", "raw:Infinity", "raw:-Infinity", "raw:-0"] {
        let (_, res) = run_js(&dir, &mjs, "ok", &[a.to_string(), "raw:1".to_string()]);
        assert!(res.starts_with("ok="), "{a}: {res}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

// ---- 生成前診断（負例） ----

fn reject(tag: &str, src: &str, func: &str) -> String {
    let dir = base(tag);
    write_main(&dir, src);
    let out = dir.join("out.mjs");
    let before = "// 既存の出力\n";
    std::fs::write(&out, before).unwrap();
    let b = build_js(&dir, func, &out);
    let msg = String::from_utf8_lossy(&b.stderr).into_owned();
    assert_eq!(b.status.code(), Some(1), "{tag}: {msg}");
    assert_eq!(
        std::fs::read_to_string(&out).unwrap(),
        before,
        "{tag}: 既存の出力を上書きした"
    );
    let fresh = dir.join("fresh.mjs");
    assert_eq!(build_js(&dir, func, &fresh).status.code(), Some(1));
    assert!(!fresh.exists(), "{tag}: 部分的な出力を残した");
    let _ = std::fs::remove_dir_all(&dir);
    msg
}

/// 実行時には通らない分岐にある未対応でも、閉包内にあれば拒否する。
fn dead_branch(body: &str, extra_fn: &str) -> String {
    format!(
        "{extra_fn}pub fn main(n: Int) -> Int\n  intent \"未対応を含む\"\n  requires none\n  ensures none\n  effects console\n{{\n  if n == 123456 {{\n{body}\n  }}\n  return n;\n}}\n"
    )
}

#[test]
fn operations_outside_stage2_are_rejected_before_writing() {
    let cases: Vec<(&str, String)> = vec![
        (
            "lines",
            dead_branch(
                "    let ls = \"a\\nb\".lines();\n    console.log(&ls.len());",
                "",
            ),
        ),
        (
            "parse_int",
            dead_branch(
                "    let r = \"12\".parse_int();\n    console.log(&r.is_ok());",
                "",
            ),
        ),
        (
            "as_bytes",
            dead_branch(
                "    let b = \"ab\".as_bytes();\n    console.log(&b.byte_len());",
                "",
            ),
        ),
        (
            "to_int",
            dead_branch(
                "    let o = to_int(1.5);\n    console.log(&o.is_some());",
                "",
            ),
        ),
        (
            "list",
            dead_branch(
                "    let mut xs = List.new();\n    xs.push(1);\n    console.log(&xs.len());",
                "",
            ),
        ),
        (
            "tuple",
            dead_branch("    let (a, b) = (1, 2);\n    console.log(&(a + b));", ""),
        ),
        (
            "struct",
            dead_branch(
                "    let p = P { x: 1 };\n    console.log(&p.x);",
                "struct P {\n  x: Int,\n}\n\n",
            ),
        ),
        (
            "closure",
            dead_branch("    let f = move |y| y + n;\n    console.log(&f(1));", ""),
        ),
        (
            "byte_len",
            dead_branch("    console.log(&\"abc\".byte_len());", ""),
        ),
    ];
    let mut bad = vec![];
    for (tag, src) in cases {
        let msg = reject(&format!("rej_{tag}"), &src, "main");
        if !msg.contains("出力未対応（出力先 js）") {
            bad.push(format!("{tag}: {msg}"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn unsupported_helper_is_reported_with_the_call_chain() {
    let src = r#"pub fn helper(s: String) -> Int
  intent "lines を使う補助"
  requires none
  ensures none
  effects none
{
  let ls = s.lines();
  return 1;
}

pub fn main(n: Int) -> Int
  intent "入口"
  requires none
  ensures none
  effects none
{
  if n == 99 {
    return helper("a");
  }
  return n;
}
"#;
    let msg = reject("chain", src, "main");
    assert!(msg.contains("出力未対応（出力先 js）"), "{msg}");
    assert!(msg.contains("main → helper"), "{msg}");
    assert!(msg.contains("Lines"), "{msg}");
}

#[test]
fn entry_with_unsupported_types_is_still_rejected() {
    let s = "pub fn main(xs: List<Int>) -> Int\n  intent \"一覧の引数\"\n  requires none\n  ensures none\n  effects none\n{\n  return 1;\n}\n";
    let msg = reject("entry_list", s, "main");
    assert!(msg.contains("入口の引数"), "{msg}");
    let s = "pub fn main(n: Int) -> List<Int>\n  intent \"一覧の戻り値\"\n  requires none\n  ensures none\n  effects none\n{\n  return List.new();\n}\n";
    let msg = reject("entry_ret_list", s, "main");
    assert!(msg.contains("入口の戻り値"), "{msg}");
}

// ---- 手組みの SIR（言語に表記がない String の連結。ADR 0039 の許可一覧の演算） ----

fn local(name: &str, ty: Ty) -> Local {
    Local {
        name: name.into(),
        ty,
    }
}

/// `fn main() -> String { a + b }` を表す SIR を作る（`+` の String は現行の検査器が拒否するため、SIR を直接作る）。
fn concat_program(a: &str, b: &str) -> Program {
    let main = Func {
        name: "main".into(),
        params: vec![],
        ret: Ty::Str,
        locals: vec![local("_ret", Ty::Str)],
        blocks: vec![Block {
            stmts: vec![Stmt::Assign(
                Place::local(0),
                Rvalue::Binary(
                    sigil::ir::BinOp::Add,
                    Operand::Const(Const::Str(0)),
                    Operand::Const(Const::Str(1)),
                ),
            )],
            term: Term::Return,
        }],
    };
    Program {
        funcs: vec![main],
        types: vec![],
        strings: vec![a.into(), b.into()],
        stop_sites: Vec::<StopSite>::new(),
        globals: vec![],
        entry: 0,
        core_only: true,
        exit_line: 0,
    }
}

#[test]
fn string_concatenation_in_sir_keeps_scalars_intact() {
    let dir = base("concat");
    for (a, b) in [
        ("é", "😀"),
        ("", ""),
        ("a", "\u{301}"),
        ("\u{1F600}", "\u{1F600}"),
    ] {
        let js = sigil::codegen::js::generate(&concat_program(a, b)).unwrap();
        let mjs = dir.join("concat.mjs");
        std::fs::write(&mjs, js).unwrap();
        let (_, res) = run_js(&dir, &mjs, "ok", &[]);
        assert_eq!(res, format!("ok=s:{}", hex(&format!("{a}{b}"))));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn generated_module_stays_self_contained() {
    let (dir, mjs) = built("self_contained", STRING_SRC, "probe");
    let text = std::fs::read_to_string(&mjs).unwrap();
    for banned in [
        "import ",
        "require(",
        "eval(",
        "Function(",
        "process.",
        "console.",
        "WebAssembly",
        "await ",
    ] {
        assert!(!text.contains(banned), "生成物が {banned} を含む");
    }
    // 非 ASCII は \u エスケープで書く（ファイルの文字コードに依存しない）。
    let (dir2, mjs2) = built("ascii", STRING_SRC, "lit");
    let text2 = std::fs::read_to_string(&mjs2).unwrap();
    assert!(
        !text2.contains("こんにちは") && !text2.contains('😀'),
        "非 ASCII の文字列をそのまま書いた"
    );
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&dir2);
}
