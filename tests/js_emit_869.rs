//! P2-1 段 5（Issue #869、ADR 0039）: JavaScript 出力のクロージャ・高階核と Int の残り操作の試験。
//!
//! - 同じソース・入口・引数を SIR 評価器と生成した `.mjs` で実行し、値（型付きの構造を再帰的に比べる）・停止の種類・
//!   `console.log` の記録を比較する。対象は関数値（名前つき関数・クロージャ・`move` 取り込み・関数値の返却と再呼び出し・
//!   構造体の欄や `List` に入れた関数）、高階操作（`List.map`／`find`／`max_by`／`min_by`、`Option.map`、`Result.map`／`map_err`。
//!   空・境界・高階操作の中の停止を含む）、`Int.min_value`／`rotl`／`rotr`／`rotr32`／`ashr`（幅・回転量・最小値の境界）。
//! - 高階操作の中で呼ぶ関数値も論理スタック上の枠で動くため、入れ子が深くても JS の呼び出し深さを使い切らない。
//!   論理スタックの上限に達すると `StackExhausted` の停止になる（深い入れ子でも内部エラーにならない）。
//! - 段 5 の対応集合の外（クロージャによる外側の変数の更新などの借用一般形・利用者関数の `&mut` 引数・集成値の比較・
//!   入口の引数や戻り値の関数値）は生成前に拒否され、出力ファイルは作られず、既存の出力も上書きされない。
//!
//! 実行環境の記録: 生成した ES module の実行には Node.js（`node`）を使う。**Node.js の成功はブラウザ対応を
//! 意味しない**（ADR 0039 決定 6）。Chromium／Firefox／WebKit での確認は後続段の完了条件で、本試験は行わない。
//! Node.js が無い環境ではこの試験は失敗する（黙って読み飛ばさない）。

use sigil::exec::{Arg, Options, RunError};
use sigil::shared_text::fmt_float;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");

/// 生成物を import して `invoke` を呼ぶ検証用の入口。結果の値は型の仕様（`spec`）で文字列にする。
/// Float と String は評価器の表示に合わせられるよう、ビット／16 進の印（`\u{1}f:..\u{2}`・`\u{1}s:..\u{2}`）で出し、
/// Rust 側で `fmt_float`／`{:?}` に直す。引数は `i:<10進>`・`f:<ビット 16 桁>`・`s:<UTF-8 の 16 進>`・`b:true`・`u`・`raw:<JS 式>`。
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
  if (a.startsWith("b:")) return a.slice(2) === "true";
  if (a === "u") return null;
  if (a.startsWith("raw:")) return eval(a.slice(4));
  throw new Error("bad arg " + a);
};
const I = "int", F = "float", B = "bool", U = "unit", S = "str", P = "perr";
const T = (...e) => ({ k: "tuple", e });
const L = (e) => ({ k: "list", e });
const Y = "bytes";
const St = (n, ...fs) => ({ k: "struct", n, fs });
const En = (n, opt, ...vs) => ({ k: "enum", n, opt, vs });
const sp = (x) => (typeof x === "function" ? x() : x);
const render = (spec0, v) => {
  const spec = sp(spec0);
  switch (spec) {
    case I: return String(v);
    case F: return "\u0001f:" + bits(v) + "\u0002";
    case B: return String(v);
    case U: return "()";
    case S: return "\u0001s:" + hex(v) + "\u0002";
    case P: return "ParseError";
    case Y: return "Bytes([" + Array.from(v).join(", ") + "])";
  }
  if (spec.k === "list") return "[" + v.map((x) => render(spec.e, x)).join(", ") + "]";
  if (spec.k === "tuple") return "(" + spec.e.map((s, i) => render(s, v[i])).join(", ") + ")";
  if (spec.k === "struct") return spec.n + " { " + spec.fs.map(([f, s], i) => f + ": " + render(s, v.fields[i])).join(", ") + " }";
  const [vn, ss] = spec.vs[v.tag];
  const head = spec.opt ? vn : spec.n + "." + vn;
  return ss.length === 0 ? head : head + "(" + ss.map((s, i) => render(s, v.fields[i])).join(", ") + ")";
};
const out = [];
for (const c of JSON.parse(readFileSync(casesFile, "utf8"))) {
  const logs = [];
  const host = c.mode === "ok" ? { log: (t) => { logs.push(t); } } : undefined;
  const spec = eval(c.spec);
  const r = mod.invoke(c.args.map(decode), host);
  out.push("logs=" + logs.map(hex).join(","));
  if (r.ok) {
    out.push("ok=" + render(spec, r.value));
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
    let d = std::env::temp_dir().join(format!("sigil_js869_{tag}_{}", std::process::id()));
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
    spec: &str,
    cases: &[Vec<String>],
) -> Vec<(Vec<String>, String)> {
    let json = cases
        .iter()
        .map(|a| {
            let args: Vec<String> = a.iter().map(|x| format!("{x:?}")).collect();
            format!(
                "{{\"mode\":\"{mode}\",\"spec\":{spec:?},\"args\":[{}]}}",
                args.join(",")
            )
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

/// 印（`\u{1}f:..\u{2}`・`\u{1}s:..\u{2}`）を評価器と同じ表記（`fmt_float`・`{:?}`）に直す。
fn resolve_marks(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(i) = rest.find('\u{1}') {
        out.push_str(&rest[..i]);
        let j = rest[i..].find('\u{2}').unwrap() + i;
        let mark = &rest[i + 1..j];
        let (k, p) = mark.split_once(':').unwrap();
        match k {
            "f" => out.push_str(&fmt_float(f64::from_bits(
                u64::from_str_radix(p, 16).unwrap(),
            ))),
            _ => out.push_str(&format!("{:?}", unhex(p))),
        }
        rest = &rest[j + 1..];
    }
    out.push_str(rest);
    out
}

/// JS の結果を評価器の `Outcome.value` と同じ表記にする。
fn js_value_display(res: &str) -> String {
    if let Some(v) = res.strip_prefix("ok=") {
        format!("ok {}", resolve_marks(v))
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
fn compare(tag: &str, src: &str, func: &str, spec: &str, cases: &[Vec<Arg>]) -> Vec<String> {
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
    let got = run_js_many(&dir, &mjs, "ok", spec, &js_cases);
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

fn i(n: i64) -> Arg {
    Arg::Int(n)
}

fn st(s: &str) -> Arg {
    Arg::Str(s.to_string())
}

fn built(tag: &str, src: &str, func: &str) -> (PathBuf, PathBuf) {
    let dir = base(tag);
    write_main(&dir, src);
    let mjs = dir.join("out.mjs");
    let b = build_js(&dir, func, &mjs);
    assert!(b.status.success(), "{}", String::from_utf8_lossy(&b.stderr));
    (dir, mjs)
}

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
// ---- 型の仕様（ドライバの `render` へ渡す） ----

fn check(tag: &str, src: &str, func: &str, spec: &str, cases: &[Vec<Arg>]) -> Vec<String> {
    compare(tag, src, func, spec, cases)
}

const L_INT: &str = "L(I)";
const L_STR: &str = "L(S)";
const OPT_INT: &str = "En('Option',true,['Some',[I]],['None',[]])";
const OPT_STR: &str = "En('Option',true,['Some',[S]],['None',[]])";
const RES_INT_STR: &str = "En('Result',true,['Ok',[I]],['Err',[S]])";
const RES_INT_INT: &str = "En('Result',true,['Ok',[I]],['Err',[I]])";

fn ints(xs: &[i64]) -> Vec<Vec<Arg>> {
    xs.iter().map(|&n| vec![i(n)]).collect()
}

fn pairs(xs: &[i64], ys: &[i64]) -> Vec<Vec<Arg>> {
    let mut v = vec![];
    for &a in xs {
        for &b in ys {
            v.push(vec![i(a), i(b)]);
        }
    }
    v
}

const EDGE: [i64; 8] = [i64::MIN, -3, -1, 0, 1, 7, i64::MAX - 1, i64::MAX];

// ---- 関数値・クロージャ ----

const CLOSURE_SRC: &str = r#"pub struct Pair {
  a: Int,
  b: String,
}

pub struct Holder {
  f: fn(Int) -> Int effects none,
  tag: Int,
}

fn twice(x: Int) -> Int
  intent "2 倍"
  requires none
  ensures none
  effects none
{
  return x * 2;
}

fn apply(f: fn(Int) -> Int, x: Int) -> Int
  intent "2 回適用する"
  requires none
  ensures none
  effects of(f)
{
  return f(f(x));
}

fn make_adder(k: Int) -> fn(Int) -> Int effects none
  intent "クロージャを返す"
  requires none
  ensures none
  effects none
{
  return move |y| y + k;
}

fn make_scaler(p: Pair) -> fn(Int) -> Int effects none
  intent "集成値を捕捉して返す"
  requires none
  ensures none
  effects none
{
  return move |x| x * p.a + p.b.char_count();
}

pub fn c_basic(n: Int) -> Int
  intent "名前つき関数・クロージャ・返却"
  requires none
  ensures none
  effects none
{
  let add = make_adder(n);
  let g = twice;
  return add(1) + add(2) + apply(add, 3) + g(n) + apply(twice, n) + apply(|z| z - 1, n);
}

pub fn c_agg(n: Int) -> Int
  intent "集成値の捕捉と再呼び出し"
  requires none
  ensures none
  effects console
{
  let p = Pair { a: n, b: "héllo" };
  let mut xs = List.new();
  xs.push(n);
  xs.push(7);
  let f = move |d| d + p.a + p.b.char_count() + xs.len();
  console.log(&f(1));
  console.log(&f(2));
  return f(3);
}

pub fn c_state(n: Int) -> Int
  intent "状態を持つ move クロージャ（呼ぶたびに更新）"
  requires none
  ensures none
  effects none
{
  let mut count = n;
  let step = move || { count = count + 1; return count; };
  let a = step();
  let b = step();
  return a * 100 + b;
}

pub fn c_scaler(n: Int) -> Int
  intent "集成値を捕捉して返したクロージャ"
  requires none
  ensures none
  effects none
{
  let s = make_scaler(Pair { a: n, b: "日本語" });
  return s(2) + s(3);
}

pub fn c_field(n: Int) -> Int
  intent "構造体の欄の関数"
  requires none
  ensures none
  effects none
{
  let k = n;
  let h = Holder { f: move |x| x + k, tag: 5 };
  return h.f(10) + h.tag;
}

pub fn c_list(n: Int) -> Int
  intent "関数の List"
  requires none
  ensures none
  effects none
{
  let mut gs = List.new();
  gs.push(twice);
  let k = n;
  gs.push(move |x| x + k);
  let a = gs.map(|f| f(5));
  return a.sum();
}

pub fn c_move_into_map(n: Int) -> List<Int>
  intent "クロージャを map へ移す"
  requires none
  ensures none
  effects none
{
  let mut xs = List.new();
  xs.push(n);
  xs.push(2);
  let mut ys = List.new();
  ys.push(100);
  let f = move |x| x + ys.len();
  return xs.map(f);
}

pub fn c_stop(n: Int) -> Int
  intent "クロージャの中の停止"
  requires none
  ensures none
  effects console
{
  let f = move |x| { console.log(&x); return 100 / x; };
  console.log(&f(n));
  return f(0);
}

pub fn c_nested(n: Int) -> Int
  intent "クロージャの中のクロージャ"
  requires none
  ensures none
  effects none
{
  let f = move |x| {
    let g = move |y| x + y + n;
    return g(1) + g(2);
  };
  return f(10) + f(20);
}

pub fn c_ref_capture(n: Int) -> List<Int>
  intent "引数位置のクロージャが外側の List を借りて読む"
  requires none
  ensures none
  effects none
{
  let mut base = List.new();
  base.push(n);
  base.push(2);
  let mut xs = List.new();
  xs.push(1);
  xs.push(n);
  return xs.map(|x| x + base.len() + base.sum());
}

fn depth(n: Int) -> Int
  intent "map を経由する再帰"
  requires none
  ensures none
  effects none
{
  if n == 0 {
    return 0;
  }
  let mut xs = List.new();
  xs.push(n);
  let ys = xs.map(|k| depth(k - 1) + 1);
  return ys.sum();
}

pub fn c_depth(n: Int) -> Int
  intent "入れ子の高階操作の深さ"
  requires none
  ensures none
  effects none
{
  return depth(n);
}
"#;

#[test]
fn closures_and_function_values_match_evaluator() {
    check("c_basic", CLOSURE_SRC, "c_basic", "I", &ints(&EDGE[..7]));
    check("c_agg", CLOSURE_SRC, "c_agg", "I", &ints(&[-5, 0, 3]));
    check("c_state", CLOSURE_SRC, "c_state", "I", &ints(&[0, 5, -3]));
    check(
        "c_scaler",
        CLOSURE_SRC,
        "c_scaler",
        "I",
        &ints(&[0, 4, -2, i64::MAX]),
    );
    check(
        "c_field",
        CLOSURE_SRC,
        "c_field",
        "I",
        &ints(&[0, 9, i64::MAX]),
    );
    check(
        "c_list",
        CLOSURE_SRC,
        "c_list",
        "I",
        &ints(&[0, 4, i64::MAX]),
    );
    check(
        "c_move_into_map",
        CLOSURE_SRC,
        "c_move_into_map",
        L_INT,
        &ints(&[0, 3]),
    );
    let out = check("c_stop", CLOSURE_SRC, "c_stop", "I", &ints(&[0, 1, 4, -5]));
    assert!(
        out.iter().all(|o| o.starts_with("stop DivisionByZero")),
        "{out:?}"
    );
    check(
        "c_depth",
        CLOSURE_SRC,
        "c_depth",
        "I",
        &ints(&[0, 1, 5, 60]),
    );
}

// ---- 高階操作 ----

const HOF_SRC: &str = r#"fn mk(n: Int) -> Option<Int>
  intent "n が正なら Some(n)"
  requires none
  ensures none
  effects none
{
  if n > 0 {
    return Some(n);
  }
  return None;
}

fn ints(n: Int, k: Int) -> List<Int>
  intent "i * 3 - k の並び"
  requires none
  ensures none
  effects none
{
  let mut xs = List.new();
  let mut i = 0;
  while i < n {
    xs.push(i * 3 - k);
    i = i + 1;
  }
  return xs;
}

pub fn map_ints(n: Int, k: Int) -> List<Int>
  intent "map（空・捕捉）"
  requires none
  ensures none
  effects none
{
  return ints(n, 4).map(|x| x * 2 + k);
}

pub fn map_ovf(n: Int) -> List<Int>
  intent "map の中の桁あふれ"
  requires none
  ensures none
  effects none
{
  let mut xs = List.new();
  xs.push(1);
  xs.push(n);
  return xs.map(|x| x * x);
}

pub fn map_log(n: Int) -> List<Int>
  intent "map の中の console.log と停止"
  requires none
  ensures none
  effects console
{
  return ints(n, 0).map(|x| { console.log(&x); return 6 / (x - 6); });
}

pub fn map_str(n: Int) -> List<String>
  intent "String の map"
  requires none
  ensures none
  effects none
{
  let mut xs = List.new();
  let mut i = 0;
  while i < n {
    xs.push("  é😀 ");
    i = i + 1;
  }
  return xs.map(|s| s.trim());
}

pub fn map_tuple(n: Int) -> List<Int>
  intent "組の要素の map（要素の写しを渡す）"
  requires none
  ensures none
  effects none
{
  let mut xs = List.new();
  let mut i = 0;
  while i < n {
    xs.push((i, "ab"));
    i = i + 1;
  }
  return xs.map(|p| { let (a, b) = p; return a + b.char_count(); });
}

pub fn map_nested(n: Int) -> List<Int>
  intent "入れ子の List の map"
  requires none
  ensures none
  effects none
{
  let mut xs = List.new();
  let mut i = 0;
  while i < n {
    xs.push(ints(i, 0));
    i = i + 1;
  }
  return xs.map(|v| v.len());
}

pub fn map_map(n: Int) -> List<List<Int>>
  intent "map の中の map"
  requires none
  ensures none
  effects none
{
  return ints(n, 1).map(|x| ints(x, 0).map(|y| y + x));
}

pub fn find_it(n: Int, t: Int) -> Int
  intent "find"
  requires none
  ensures none
  effects console
{
  let xs = ints(n, 0);
  match xs.find(|x| x > t) {
    Some(v) => { console.log(&v); return v + 0; }
    None => { console.log(&-1); }
  }
  return -7;
}

pub fn best_int(n: Int, m: Int) -> Int
  intent "max_by／min_by（同点は最初）"
  requires none
  ensures none
  effects console
{
  let xs = ints(n, 0);
  match xs.max_by(|x| x % m) {
    Some(v) => { console.log(&v); }
    None => { console.log(&-1); }
  }
  match xs.min_by(|x| x % m) {
    Some(v) => { return v + 0; }
    None => { return -2; }
  }
}

pub fn best_float(n: Int, m: Int) -> Int
  intent "Float の鍵（NaN は比べられない）"
  requires none
  ensures none
  effects console
{
  let xs = ints(n, 0);
  match xs.max_by(|x| to_float(x) / to_float(m)) {
    Some(v) => { console.log(&v); }
    None => { console.log(&-1); }
  }
  match xs.min_by(|x| to_float(x) / to_float(m)) {
    Some(v) => { return v + 0; }
    None => { return -2; }
  }
}

pub fn best_sq(n: Int) -> Int
  intent "計算した鍵"
  requires none
  ensures none
  effects none
{
  let xs = ints(n, 0);
  match xs.max_by(|x| (x * x) % 5) {
    Some(v) => { return v + 0; }
    None => { return -2; }
  }
}

pub fn best_str(n: Int) -> Int
  intent "文字数の鍵"
  requires none
  ensures none
  effects none
{
  let mut xs = List.new();
  xs.push("ab");
  xs.push("é😀x");
  xs.push("zz");
  if n > 0 {
    xs.push("");
  }
  match xs.max_by(|s| s.char_count()) {
    Some(v) => { return v.char_count(); }
    None => { return -2; }
  }
}

pub fn opt_map(n: Int) -> Option<Int>
  intent "Option.map"
  requires none
  ensures none
  effects none
{
  return mk(n).map(|x| x + 1).map(|y| y * 2);
}

pub fn opt_map_str(n: Int) -> Option<String>
  intent "Option.map で型を変える"
  requires none
  ensures none
  effects none
{
  return mk(n).map(|x| "é");
}

pub fn opt_map_ovf(n: Int) -> Option<Int>
  intent "Option.map の中の桁あふれ"
  requires none
  ensures none
  effects none
{
  return mk(n).map(|x| x * x);
}

pub fn res_map(s: String) -> Result<Int, String>
  intent "Result.map と map_err"
  requires none
  ensures none
  effects none
{
  return s.parse_int().map(|x| x * 2).map_err(|e| "bad");
}

pub fn res_map_err(s: String) -> Result<Int, Int>
  intent "Result.map_err の値の型の変更"
  requires none
  ensures none
  effects none
{
  return s.parse_int().map_err(|e| 0 - 1);
}

pub fn res_map_ovf(s: String) -> Result<Int, String>
  intent "Result.map の中の桁あふれ"
  requires none
  ensures none
  effects none
{
  return s.parse_int().map(|x| x * x).map_err(|e| "bad");
}
"#;

#[test]
fn list_higher_order_operations_match_evaluator() {
    check(
        "map_ints",
        HOF_SRC,
        "map_ints",
        L_INT,
        &pairs(&[0, 1, 5], &[-2, 0, 9]),
    );
    let out = check(
        "map_ovf",
        HOF_SRC,
        "map_ovf",
        L_INT,
        &ints(&[0, 3, 1 << 32, 3037000500]),
    );
    assert!(
        out.iter().any(|o| o.starts_with("stop Overflow")),
        "{out:?}"
    );
    assert!(out.iter().any(|o| o.starts_with("ok ")), "{out:?}");
    let out = check(
        "map_log",
        HOF_SRC,
        "map_log",
        L_INT,
        &ints(&[0, 3, 6, 7, 9]),
    );
    assert!(
        out.iter().any(|o| o.starts_with("stop DivisionByZero")),
        "{out:?}"
    );
    check("map_str", HOF_SRC, "map_str", L_STR, &ints(&[0, 2]));
    check("map_tuple", HOF_SRC, "map_tuple", L_INT, &ints(&[0, 1, 4]));
    check(
        "map_nested",
        HOF_SRC,
        "map_nested",
        L_INT,
        &ints(&[0, 1, 4]),
    );
    check("map_map", HOF_SRC, "map_map", "L(L(I))", &ints(&[0, 1, 4]));
    check(
        "find_it",
        HOF_SRC,
        "find_it",
        "I",
        &pairs(&[0, 1, 6], &[-5, 0, 3, 100]),
    );
}

#[test]
fn max_by_and_min_by_match_evaluator() {
    check(
        "best_int",
        HOF_SRC,
        "best_int",
        "I",
        &pairs(&[0, 1, 2, 7], &[1, 2, 3, -2]),
    );
    let out = check(
        "best_float",
        HOF_SRC,
        "best_float",
        "I",
        &pairs(&[0, 1, 5], &[0, 2, -3]),
    );
    assert!(out.iter().any(|o| o.starts_with("ok ")), "{out:?}");
    check("best_sq", HOF_SRC, "best_sq", "I", &ints(&[0, 1, 2, 8]));
    check("best_str", HOF_SRC, "best_str", "I", &ints(&[0, 1]));
}

#[test]
fn option_and_result_higher_order_operations_match_evaluator() {
    check(
        "opt_map",
        HOF_SRC,
        "opt_map",
        OPT_INT,
        &ints(&[i64::MIN, -1, 0, 1, 5, 1 << 62]),
    );
    check(
        "opt_map_str",
        HOF_SRC,
        "opt_map_str",
        OPT_STR,
        &ints(&[-1, 0, 1]),
    );
    let out = check(
        "opt_map_ovf",
        HOF_SRC,
        "opt_map_ovf",
        OPT_INT,
        &ints(&[0, 3, 3037000500, i64::MAX]),
    );
    assert!(
        out.iter().any(|o| o.starts_with("stop Overflow")),
        "{out:?}"
    );
    let strs: Vec<Vec<Arg>> = [
        "",
        "0",
        "12",
        "-7",
        " 1",
        "1x",
        "9223372036854775807",
        "9223372036854775808",
        "-9223372036854775808",
        "3037000500",
        "é",
    ]
    .iter()
    .map(|s| vec![st(s)])
    .collect();
    check("res_map", HOF_SRC, "res_map", RES_INT_STR, &strs);
    check("res_map_err", HOF_SRC, "res_map_err", RES_INT_INT, &strs);
    let out = check("res_map_ovf", HOF_SRC, "res_map_ovf", RES_INT_STR, &strs);
    assert!(
        out.iter().any(|o| o.starts_with("stop Overflow")),
        "{out:?}"
    );
}

// ---- Int の残り操作 ----

const INT_SRC: &str = r#"pub fn int_ops(x: Int, n: Int, w: Int) -> (Int, Int, Int, Int, Int)
  intent "min_value・回転・算術右シフト"
  requires none
  ensures none
  effects none
{
  return (x.rotl(n, w), x.rotr(n, w), x.rotr32(n), x.ashr(n & 63), Int.min_value());
}

pub fn ashr_raw(x: Int, n: Int) -> Int
  intent "ashr（量の範囲外は評価器が止まるので JS だけで試す）"
  requires none
  ensures none
  effects none
{
  return x.ashr(n);
}
"#;

const XS: [i64; 7] = [0, 1, -1, i64::MIN, i64::MAX, 0x1234_5678, 0x0dea_dbee_fcaf];
const NS: [i64; 13] = [
    i64::MIN,
    -65,
    -33,
    -1,
    0,
    1,
    31,
    32,
    33,
    63,
    64,
    65,
    i64::MAX,
];

#[test]
fn int_rotations_and_arithmetic_shift_match_evaluator() {
    let mut cases = vec![];
    for &x in &XS {
        for &n in &NS {
            for w in [32, 64] {
                cases.push(vec![i(x), i(n), i(w)]);
            }
        }
    }
    // 幅は 32 のときだけ 32 ビット、それ以外はすべて 64 ビットとして扱う。
    for &x in &XS[..5] {
        for n in [0, 1, 33] {
            for w in [i64::MIN, -32, 0, 31, 33, i64::MAX] {
                cases.push(vec![i(x), i(n), i(w)]);
            }
        }
    }
    let out = check("int_ops", INT_SRC, "int_ops", "T(I,I,I,I,I)", &cases);
    assert!(out.iter().all(|o| o.starts_with("ok ")), "{out:?}");
    // 最小値の定義も固定する。
    assert!(
        out[0].ends_with(&format!("{})", i64::MIN)),
        "min_value: {}",
        out[0]
    );
}

#[test]
fn arithmetic_shift_masks_the_amount_like_native() {
    // 評価器は 0..=63 の外で内部エラーになるため比べない。ネイティブ（Cranelift の sshr）と同じく量を下位 6 ビットに丸める。
    let (dir, mjs) = built("ashr_raw", INT_SRC, "ashr_raw");
    let mut cases = vec![];
    let mut want = vec![];
    for x in [0_i64, 1, -1, i64::MIN, i64::MAX, -12345] {
        for n in [-64_i64, -1, 0, 1, 63, 64, 65, 127, i64::MIN, i64::MAX] {
            cases.push(vec![format!("i:{x}"), format!("i:{n}")]);
            want.push(format!("ok={}", x >> (n & 63)));
        }
    }
    let got = run_js_many(&dir, &mjs, "ok", "I", &cases);
    for (g, w) in got.iter().zip(&want) {
        assert_eq!(&g.1, w);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

// ---- 深い入れ子と論理スタック ----

#[test]
fn deep_higher_order_nesting_uses_the_logical_stack_not_the_js_stack() {
    let (dir, mjs) = built("deep_hof", CLOSURE_SRC, "c_depth");
    let js = r#"
import { pathToFileURL } from "node:url";
const m = await import(pathToFileURL(process.argv[2]).href);
const out = [];
for (const n of [1000n, 100000n, 100000000n]) {
  const r = m.invoke([n], { log() {} });
  out.push(r.ok ? "ok " + r.value : r.failure.kind + ":" + (r.failure.stop ? r.failure.stop.kind + ":" + r.failure.stop.func : r.failure.message));
}
console.log(out.join("\n"));
"#;
    let o = node(&dir, "deep.mjs", js, &[&mjs]);
    let lines: Vec<&str> = o.lines().collect();
    assert_eq!(lines[0], "ok 1000", "{o}");
    assert_eq!(lines[1], "ok 100000", "{o}");
    assert_eq!(lines[2], "stop:StackExhausted:depth", "{o}");
    let _ = std::fs::remove_dir_all(&dir);
}

fn node(dir: &Path, name: &str, js: &str, args: &[&Path]) -> String {
    let file = dir.join(name);
    std::fs::write(&file, js).unwrap();
    let o = Command::new("node")
        .arg(&file)
        .args(args)
        .output()
        .expect("node（ES module の実行環境）が必要");
    assert!(
        o.status.success(),
        "node が失敗: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8(o.stdout).unwrap()
}

// ---- 生成前の拒否 ----

#[test]
fn operations_outside_stage5_are_rejected_before_writing() {
    let mut_capture = "    let mut c = 0;\n    let mut xs = List.new();\n    xs.push(1);\n    let ys = xs.map(|d| { c = c + d; return d; });\n    console.log(&(c + ys.len()));";
    let cases = [
        ("closure_mut_capture", dead_branch(mut_capture, "")),
        (
            "tuple_equality",
            dead_branch(
                "    let a = (1, 2);\n    let b = (1, 2);\n    if a == b {\n      console.log(&1);\n    }",
                "",
            ),
        ),
        (
            "mut_borrow",
            dead_branch(
                "    let mut p = P { x: 1 };\n    let k = bump(&mut p);\n    console.log(&k);",
                "struct P {\n  x: Int,\n}\n\nfn bump(p: &mut P) -> Int\n  intent \"欄を増やす\"\n  requires none\n  ensures none\n  effects none\n{\n  p.x = p.x + 1;\n  return p.x;\n}\n\n",
            ),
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
fn entry_with_function_values_is_still_rejected() {
    for (tag, sig, what) in [
        ("fn_param", "f: fn(Int) -> Int) -> Int", "入口の引数"),
        (
            "fn_ret",
            "n: Int) -> fn(Int) -> Int effects none",
            "入口の戻り値",
        ),
        ("holder_param", "h: Holder) -> Int", "入口の引数"),
        ("ref_param", "p: &Holder) -> Int", "入口の引数"),
    ] {
        let body = if sig.contains("-> fn") {
            "  return move |y| y + n;"
        } else {
            "  return 1;"
        };
        let src = format!(
            "pub struct Holder {{\n  f: fn(Int) -> Int effects none,\n  tag: Int,\n}}\n\npub fn main({sig}\n  intent \"関数値を持つ入口\"\n  requires none\n  ensures none\n  effects none\n{{\n{body}\n}}\n"
        );
        let msg = reject(&format!("entry_{tag}"), &src, "main");
        assert!(msg.contains(what), "{tag}: {msg}");
    }
}

#[test]
fn unsupported_helper_is_reported_with_the_call_chain() {
    let src = r#"pub fn helper(n: Int) -> Int
  intent "クロージャで外側の変数を更新する補助"
  requires none
  ensures none
  effects none
{
  let mut xs = List.new();
  xs.push(n);
  let mut c = 0;
  let ys = xs.map(|d| { c = c + d; return d; });
  return ys.len();
}

pub fn main(n: Int) -> Int
  intent "入口"
  requires none
  ensures none
  effects none
{
  if n == 99 {
    return helper(n);
  }
  return n;
}
"#;
    let msg = reject("chain", src, "main");
    assert!(msg.contains("出力未対応（出力先 js）"), "{msg}");
    assert!(msg.contains("main → helper"), "{msg}");
    assert!(msg.contains("共有借用を通る"), "{msg}");
}

#[test]
fn generated_module_stays_self_contained() {
    let (dir, mjs) = built("self_contained", HOF_SRC, "map_map");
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
    let _ = std::fs::remove_dir_all(&dir);
}

// ---- 要素の写し（影写し）と `.clone()` の複製（PR #871 レビュー）----
// 評価器の `shadow`・ネイティブの `copy_val` は `Bytes` を共有する。`List.map` の要素の写しへの更新は元の要素に届く。
// `.clone()` は深い複製なので届かない。構造体・組・入れ子の `List` の欄にある `Bytes` も同じ。

const SHADOW_SRC: &str = r#"
pub struct Pack {
  data: Bytes,
  tag: Int,
}

pub fn bytes_elem(n: Int) -> Int
  intent "List<Bytes> の map で要素の写しへ push すると元に届く"
  requires none
  ensures none
  effects none
{
  let mut bs = List.new();
  let mut b = Bytes.new();
  b.push(65);
  bs.push(b);
  let ys = bs.map(|e| { let mut c = e; c.push(66); return c.byte_len(); });
  match bs.get(0) {
    Some(v) => { return v.byte_len() * 100 + ys.sum(); }
    None => { return 0 - 1; }
  }
}

pub fn bytes_elem_clone(n: Int) -> Int
  intent "要素の .clone() への push は元に届かない"
  requires none
  ensures none
  effects none
{
  let mut bs = List.new();
  let mut b = Bytes.new();
  b.push(65);
  bs.push(b);
  let ys = bs.map(|e| { let mut c = e.clone(); c.push(66); return c.byte_len(); });
  match bs.get(0) {
    Some(v) => { return v.byte_len() * 100 + ys.sum(); }
    None => { return 0 - 1; }
  }
}

pub fn struct_elem(n: Int) -> Int
  intent "Bytes を欄に持つ構造体の要素"
  requires none
  ensures none
  effects none
{
  let mut ps = List.new();
  let mut b = Bytes.new();
  b.push(1);
  ps.push(Pack { data: b, tag: n });
  let ys = ps.map(|e| { let mut c = e; c.data.push(2); return c.data.byte_len() + c.tag; });
  match ps.get(0) {
    Some(v) => { return v.data.byte_len() * 100 + ys.sum(); }
    None => { return 0 - 1; }
  }
}

pub fn tuple_elem(n: Int) -> Int
  intent "Bytes を持つ組の要素"
  requires none
  ensures none
  effects none
{
  let mut ps = List.new();
  let mut b = Bytes.new();
  b.push(1);
  ps.push((b, n));
  let ys = ps.map(|e| { let (d0, k) = e; let mut d = d0; d.push(2); return d.byte_len() + k; });
  match ps.get(0) {
    Some((d, k)) => { return d.byte_len() * 100 + ys.sum() + k; }
    None => { return 0 - 1; }
  }
}

pub fn nested_list_elem(n: Int) -> Int
  intent "入れ子の List<Bytes> の要素"
  requires none
  ensures none
  effects none
{
  let mut inner = List.new();
  let mut b = Bytes.new();
  b.push(1);
  inner.push(b);
  let mut outer = List.new();
  outer.push(inner);
  let ys = outer.map(|e| { let mut c = e; match c.get_mut(0) { Some(x) => { x.push(2); } None => { } } return c.len(); });
  match outer.get(0) {
    Some(l) => {
      match l.get(0) {
        Some(x) => { return x.byte_len() * 100 + ys.sum() + n; }
        None => { return 0 - 1; }
      }
    }
    None => { return 0 - 2; }
  }
}
"#;

#[test]
fn map_element_shadow_shares_bytes_like_evaluator() {
    for f in [
        "bytes_elem",
        "bytes_elem_clone",
        "struct_elem",
        "tuple_elem",
        "nested_list_elem",
    ] {
        check(f, SHADOW_SRC, f, "I", &ints(&[0, 3]));
    }
    // 値そのものも固定する（評価器との一致だけでなく、共有と複製の意味が逆転していないこと）。
    let out = check("bytes_elem", SHADOW_SRC, "bytes_elem", "I", &ints(&[0]));
    assert_eq!(out, vec!["ok 202".to_string()], "{out:?}");
    let out = check(
        "bytes_elem_clone",
        SHADOW_SRC,
        "bytes_elem_clone",
        "I",
        &ints(&[0]),
    );
    assert_eq!(out, vec!["ok 102".to_string()], "{out:?}");
}
