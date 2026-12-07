//! P2-1 段 3（Issue #865、ADR 0039）: JavaScript 出力の集成値の土台の試験。
//!
//! - 同じソース・入口・引数を SIR 評価器と生成した `.mjs` で実行し、値（型付きの構造を再帰的に比べる。Float はビット、
//!   String はスカラー列）・停止の種類・`console.log` の記録（回数・順序・文字列）を比較する。
//!   対象は組・利用者の構造体／列挙型（再帰を含む）・`Option`・`Result`・`ParseError`、構築・欄の参照と更新・`match`・`?`・
//!   移動（部分移動を含む）・`.clone()`・`to_int`／`parse_int`／`Option`／`Result` の標準操作。
//! - 入口の集成値（組は array、構造体は `{fields}`、列挙型は `{tag,fields}`）は、型記述子で検査して複製する。
//!   不正な形（個数・型・腕・循環）は本体を実行する前に `failure.kind=entry` で拒否される。
//! - 段 3 の対応集合の外（`List`／`Bytes`・クロージャ・`Option.map`・`&mut`・集成値の比較など）は生成前に拒否され、
//!   出力ファイルは作られず、既存の出力も上書きされない。
//!
//! 言語の表記だけでは作れない形（集成値の `console.log`。現行の検査器は組・構造体・列挙型・`Option` を `Displayable` と
//! みなさない）は、手組みの SIR で生成物の表示を確かめる。期待値は Rust の `{:?}` で独立に作る。
//!
//! 実行環境の記録: 生成した ES module の実行には Node.js（`node`）を使う。**Node.js の成功はブラウザ対応を
//! 意味しない**（ADR 0039 決定 6）。Chromium／Firefox／WebKit での確認は後続段の完了条件で、本試験は行わない。
//! Node.js が無い環境ではこの試験は失敗する（黙って読み飛ばさない）。

use sigil::exec::{Arg, Options, RunError};
use sigil::ir::{
    AggKind, Block, Builtin, Callee, Const, Func, Local, Operand, Place, Program, Rvalue, Stmt,
    StopSite, Term, Ty, TypeDef, TypeKind, VariantDef,
};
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
  }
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
    let d = std::env::temp_dir().join(format!("sigil_js865_{tag}_{}", std::process::id()));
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

fn run_js(
    dir: &Path,
    mjs: &Path,
    mode: &str,
    spec: &str,
    args: &[String],
) -> (Vec<String>, String) {
    run_js_many(dir, mjs, mode, spec, &[args.to_vec()]).remove(0)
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

const PT: &str = "St('Pt',['x',I],['y',I])";
const OPT_STR: &str = "En('Option',true,['Some',[S]],['None',[]])";
const OPT_INT: &str = "En('Option',true,['Some',[I]],['None',[]])";
const RES_INT: &str = "En('Result',true,['Ok',[I]],['Err',[P]])";

fn shape_spec() -> String {
    format!("En('Shape',false,['Circle',[I]],['Rect',[I,I]],['Tagged',[S,{PT}]],['Empty',[]])")
}

fn chain_spec() -> String {
    "(()=>{const CH=()=>En('Chain',false,['End',[]],['Link',[I,CH]]);return CH;})()".to_string()
}

// ---- 試験の入力 ----

const AGG_SRC: &str = r#"pub struct Pt {
  x: Int,
  y: Int,
}

pub struct Named {
  name: String,
  at: Pt,
  w: Float,
}

pub enum Shape {
  Circle(Int),
  Rect(Int, Int),
  Tagged(String, Pt),
  Empty,
}

pub enum Chain {
  End,
  Link(Int, Chain),
}

pub fn opt_ops(n: Int) -> Int
  intent "Option と Result の操作"
  requires none
  ensures none
  effects console
{
  let a = match n % 2 == 0 {
    true => Some(n),
    false => None,
  };
  console.log(&a.is_some());
  console.log(&a.is_none());
  console.log(&a.clone().unwrap_or(-1));
  let r = a.clone().ok_or("none");
  console.log(&r.is_ok());
  console.log(&r.is_err());
  let o = r.clone().ok();
  console.log(&o.unwrap_or(7));
  console.log(&r.unwrap_or(9));
  return n;
}

pub fn take_it(n: Int) -> Option<String>
  intent "Option.take は値を取り出して None を残す"
  requires none
  ensures none
  effects console
{
  let mut o = match n > 0 {
    true => Some("v"),
    false => None,
  };
  let t = o.take();
  console.log(&o.is_none());
  console.log(&t.is_some());
  return t;
}

pub fn shapes(n: Int, s: String) -> Shape
  intent "列挙型の構築と match"
  requires none
  ensures none
  effects console
{
  let sh = match n {
    0 => Shape.Empty,
    1 => Shape.Circle(n),
    2 => Shape.Rect(n, n + 1),
    _ => Shape.Tagged(s, Pt { x: n, y: 0 - n }),
  };
  let k = match &sh {
    Shape.Circle(r) => r,
    Shape.Rect(w, h) => w * h,
    Shape.Tagged(t, p) => p.x + p.y + t.char_count(),
    Shape.Empty => 0,
  };
  console.log(&k);
  return sh;
}

pub fn named(n: Int, s: String) -> Named
  intent "構造体の構築と欄の更新"
  requires none
  ensures none
  effects console
{
  let mut v = Named { name: s, at: Pt { x: n, y: n }, w: 1.5 };
  v.at.x = v.at.x + 10;
  v.w = v.w * 2.0;
  console.log(&v.at.x);
  return v;
}

pub fn build(n: Int) -> Chain
  intent "再帰する列挙型"
  requires none
  ensures none
  effects none
{
  let mut c = Chain.End;
  let mut i = 0;
  while i < n {
    c = Chain.Link(i, c);
    i = i + 1;
  }
  return c;
}

pub fn pair(n: Int, s: String) -> (Int, String, Float)
  intent "組"
  requires none
  ensures none
  effects none
{
  let t = (n, s, 1.5);
  return t;
}

pub fn unpack(n: Int, s: String) -> Int
  intent "組の分解"
  requires none
  ensures none
  effects console
{
  let t = (n, s, 2.5);
  let (a, b, c) = t;
  console.log(&b);
  console.log(&c);
  return a + b.char_count();
}
"#;

const NUM_SRC: &str = r#"pub fn to_i(x: Float) -> Option<Int>
  intent "Float から Int へ（有限で切り捨て後が i64 に収まるときだけ）"
  requires none
  ensures none
  effects none
{
  return to_int(x);
}

pub fn parse(s: String) -> Result<Int, ParseError>
  intent "String から Int へ"
  requires none
  ensures none
  effects none
{
  return s.parse_int();
}

pub fn parse_sum(a: String, b: String) -> Result<Int, ParseError>
  intent "? で早期に戻る。足し算の桁あふれは停止"
  requires none
  ensures none
  effects console
{
  let x = a.parse_int()?;
  console.log(&x);
  let y = b.parse_int()?;
  console.log(&y);
  return Ok(x + y);
}

pub fn half(n: Int) -> Option<Int>
  intent "偶数なら半分"
  requires none
  ensures none
  effects none
{
  if n % 2 == 0 {
    return Some(n / 2);
  }
  return None;
}

pub fn quarter(n: Int) -> Option<Int>
  intent "二度半分にする。途中で None なら早期に戻る"
  requires none
  ensures none
  effects none
{
  let h = half(n)?;
  let q = half(h)?;
  return Some(q);
}
"#;

const MOVE_SRC: &str = r#"pub struct Pt {
  x: Int,
  y: Int,
}

pub struct Named {
  name: String,
  at: Pt,
  w: Float,
}

pub fn partial(n: Int, s: String) -> String
  intent "欄を移動したあとも、残りの欄は読める"
  requires none
  ensures none
  effects console
{
  let v = Named { name: s, at: Pt { x: n, y: n + 1 }, w: 0.5 };
  let nm = v.name;
  console.log(&v.at.y);
  return nm;
}

pub fn consume(n: Int) -> Int
  intent "match が Option を消費する"
  requires none
  ensures none
  effects none
{
  let o = match n > 2 {
    true => Some("big"),
    false => None,
  };
  return match o {
    Some(s) => s.char_count(),
    None => 0 - 1,
  };
}

pub fn independent(n: Int, s: String) -> Named
  intent "clone は元と独立している"
  requires none
  ensures none
  effects console
{
  let mut a = Named { name: s, at: Pt { x: n, y: 1 }, w: 0.25 };
  let b = a.clone();
  a.at.x = a.at.x + 100;
  a.name = "changed";
  console.log(&b.at.x);
  console.log(&b.name);
  console.log(&a.at.x);
  return b;
}

pub fn grow(n: Int) -> Pt
  intent "集成値が生きている間の算術停止"
  requires none
  ensures none
  effects none
{
  let p = Pt { x: n, y: n };
  let q = Pt { x: p.x * p.x * p.x * p.x, y: 0 };
  return q;
}
"#;

const ENTRY_SRC: &str = r#"pub struct Pt {
  x: Int,
  y: Int,
}

pub enum Chain {
  End,
  Link(Int, Chain),
}

pub fn echo_opt(o: Option<Int>) -> Option<Int>
  intent "Option をそのまま返す"
  requires none
  ensures none
  effects console
{
  console.log(&0);
  return o;
}

pub fn echo_pt(p: Pt, t: (String, Float)) -> (Pt, (String, Float))
  intent "構造体と組をそのまま返す"
  requires none
  ensures none
  effects console
{
  console.log(&0);
  return (p, t);
}

pub fn echo_res(r: Result<Int, ParseError>) -> Result<Int, ParseError>
  intent "Result をそのまま返す"
  requires none
  ensures none
  effects console
{
  console.log(&0);
  return r;
}

pub fn echo_chain(c: Chain) -> Chain
  intent "再帰する列挙型をそのまま返す"
  requires none
  ensures none
  effects console
{
  console.log(&0);
  return c;
}

pub fn build(n: Int) -> Chain
  intent "再帰する列挙型を作る"
  requires none
  ensures none
  effects none
{
  let mut c = Chain.End;
  let mut i = 0;
  while i < n {
    c = Chain.Link(i, c);
    i = i + 1;
  }
  return c;
}
"#;

// ---- 評価器との比較 ----

#[test]
fn option_and_result_operations_match_evaluator() {
    let cases: Vec<Vec<Arg>> = [0, 1, 2, 3, 4, -1, -2, i64::MAX, i64::MIN]
        .into_iter()
        .map(|n| vec![i(n)])
        .collect();
    compare("opt_ops", AGG_SRC, "opt_ops", "I", &cases);
    let cases: Vec<Vec<Arg>> = [-3, 0, 1, 5].into_iter().map(|n| vec![i(n)]).collect();
    let r = compare("take", AGG_SRC, "take_it", OPT_STR, &cases);
    assert_eq!(r[0], "ok None");
    assert_eq!(r[2], "ok Some(\"v\")");
}

#[test]
fn tuples_structs_and_enums_match_evaluator() {
    let strs = [
        "",
        "abc",
        "é😀",
        "a\"b\\c",
        "tab\tnl\n",
        "\u{7f}\u{0}\u{301}x",
    ];
    let mut cases: Vec<Vec<Arg>> = vec![];
    for n in [0, 1, 2, 3, -5] {
        for s in strs {
            cases.push(vec![i(n), st(s)]);
        }
    }
    let r = compare("shapes", AGG_SRC, "shapes", &shape_spec(), &cases);
    assert!(r.contains(&"ok Shape.Empty".to_string()));
    assert!(r.contains(&"ok Shape.Tagged(\"abc\", Pt { x: 3, y: -3 })".to_string()));

    let named_spec = format!("St('Named',['name',S],['at',{PT}],['w',F])");
    let cases: Vec<Vec<Arg>> = strs.iter().map(|s| vec![i(2), st(s)]).collect();
    let r = compare("named", AGG_SRC, "named", &named_spec, &cases);
    assert_eq!(
        r[1],
        "ok Named { name: \"abc\", at: Pt { x: 12, y: 2 }, w: 3.0 }"
    );

    let cases: Vec<Vec<Arg>> = strs.iter().map(|s| vec![i(7), st(s)]).collect();
    let r = compare("pair", AGG_SRC, "pair", "T(I,S,F)", &cases);
    assert_eq!(r[1], "ok (7, \"abc\", 1.5)");
    compare("unpack", AGG_SRC, "unpack", "I", &cases);
}

#[test]
fn recursive_aggregates_match_evaluator() {
    let cases: Vec<Vec<Arg>> = [0, 1, 2, 5, 40, 300]
        .into_iter()
        .map(|n| vec![i(n)])
        .collect();
    let r = compare("chain", AGG_SRC, "build", &chain_spec(), &cases);
    assert_eq!(r[0], "ok Chain.End");
    assert_eq!(r[2], "ok Chain.Link(1, Chain.Link(0, Chain.End))");
}

#[test]
fn to_int_and_parse_int_boundaries_match_evaluator() {
    let floats = [
        0.0,
        -0.0,
        0.5,
        -0.5,
        0.9999999999999999,
        1.0,
        -1.0,
        123.456,
        -123.456,
        4503599627370496.5,
        9007199254740993.0,
        9223372036854774784.0,  // i64 に収まる最大の Float
        9223372036854775808.0,  // 2^63（範囲外）
        -9223372036854775808.0, // -2^63（収まる）
        -9223372036854777856.0, // -2^63 の次に小さい Float（範囲外）
        1e300,
        -1e300,
        f64::MAX,
        f64::MIN,
        f64::MIN_POSITIVE,
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
    ];
    let cases: Vec<Vec<Arg>> = floats.iter().map(|x| vec![Arg::Float(*x)]).collect();
    let r = compare("to_int", NUM_SRC, "to_i", OPT_INT, &cases);
    assert_eq!(r[0], "ok Some(0)");
    assert_eq!(r[11], "ok Some(9223372036854774784)");
    assert_eq!(r[12], "ok None");
    assert_eq!(r[13], "ok Some(-9223372036854775808)");
    assert_eq!(r[14], "ok None");
    assert_eq!(r[20], "ok None");

    let strs = [
        "",
        "-",
        "0",
        "-0",
        "007",
        "-007",
        "+1",
        " 1",
        "1 ",
        "1\n",
        "1_000",
        "1,000",
        "0x10",
        "1e3",
        "--1",
        "１２",
        "١٢",
        "9223372036854775807",
        "9223372036854775808",
        "-9223372036854775808",
        "-9223372036854775809",
        "99999999999999999999999",
        "-99999999999999999999999",
        "12abc",
    ];
    let cases: Vec<Vec<Arg>> = strs.iter().map(|s| vec![st(s)]).collect();
    let r = compare("parse_int", NUM_SRC, "parse", RES_INT, &cases);
    assert_eq!(r[2], "ok Ok(0)");
    assert_eq!(r[4], "ok Ok(7)");
    assert_eq!(r[6], "ok Err(ParseError)");
    assert_eq!(r[17], "ok Ok(9223372036854775807)");
    assert_eq!(r[18], "ok Err(ParseError)");
    assert_eq!(r[19], "ok Ok(-9223372036854775808)");
}

#[test]
fn question_mark_early_return_and_arithmetic_stop_match_evaluator() {
    let pairs = [
        ("1", "2"),
        ("x", "2"),
        ("1", "y"),
        ("", ""),
        ("9223372036854775807", "1"),
        ("-9223372036854775808", "-1"),
        ("9223372036854775806", "1"),
        ("-9223372036854775809", "1"),
    ];
    let cases: Vec<Vec<Arg>> = pairs.iter().map(|(a, b)| vec![st(a), st(b)]).collect();
    let r = compare("parse_sum", NUM_SRC, "parse_sum", RES_INT, &cases);
    assert_eq!(r[0], "ok Ok(3)");
    assert_eq!(r[1], "ok Err(ParseError)");
    assert!(r[4].starts_with("stop "), "{}", r[4]);

    let cases: Vec<Vec<Arg>> = [0, 1, 2, 3, 4, 8, 12, -4, -6, i64::MIN]
        .into_iter()
        .map(|n| vec![i(n)])
        .collect();
    let r = compare("quarter", NUM_SRC, "quarter", OPT_INT, &cases);
    assert_eq!(r[0], "ok Some(0)");
    assert_eq!(r[1], "ok None");
    assert_eq!(r[4], "ok Some(1)");
}

#[test]
fn moves_clones_and_stops_with_live_aggregates_match_evaluator() {
    let cases: Vec<Vec<Arg>> = ["", "abc", "é😀"]
        .iter()
        .map(|s| vec![i(4), st(s)])
        .collect();
    let r = compare("partial", MOVE_SRC, "partial", "S", &cases);
    assert_eq!(r[1], "ok \"abc\"");

    let cases: Vec<Vec<Arg>> = [0, 2, 3, 100].into_iter().map(|n| vec![i(n)]).collect();
    let r = compare("consume", MOVE_SRC, "consume", "I", &cases);
    assert_eq!(r[0], "ok -1");
    assert_eq!(r[2], "ok 3");

    let named_spec = format!("St('Named',['name',S],['at',{PT}],['w',F])");
    let cases: Vec<Vec<Arg>> = ["", "abc"].iter().map(|s| vec![i(5), st(s)]).collect();
    let r = compare("independent", MOVE_SRC, "independent", &named_spec, &cases);
    assert_eq!(
        r[1],
        "ok Named { name: \"abc\", at: Pt { x: 5, y: 1 }, w: 0.25 }"
    );

    let cases: Vec<Vec<Arg>> = [0, 1, 2, 1000, 55108, 55109, -55109, i64::MAX]
        .into_iter()
        .map(|n| vec![i(n)])
        .collect();
    let r = compare("grow", MOVE_SRC, "grow", PT, &cases);
    assert!(r.iter().any(|x| x.starts_with("stop ")), "{r:?}");
    assert!(r.iter().any(|x| x.starts_with("ok ")), "{r:?}");
}

// ---- ホスト境界 ----

#[test]
fn aggregate_entry_values_are_validated_and_copied() {
    let (dir, mjs) = built("entry_ok", ENTRY_SRC, "echo_pt");
    let spec = format!("T({PT},T(S,F))");
    let (logs, res) = run_js(
        &dir,
        &mjs,
        "ok",
        &spec,
        &["raw:({fields:[1n,-2n]})".into(), "raw:[\"é😀\",-0]".into()],
    );
    assert_eq!(logs, vec!["0"]);
    assert_eq!(
        js_value_display(&res),
        format!(
            "ok (Pt {{ x: 1, y: -2 }}, ({:?}, {}))",
            "é😀",
            fmt_float(-0.0)
        )
    );
    let _ = std::fs::remove_dir_all(&dir);

    let (dir, mjs) = built("entry_opt", ENTRY_SRC, "echo_opt");
    for (arg, want) in [
        ("raw:({tag:0,fields:[5n]})", "ok Some(5)"),
        ("raw:({tag:1,fields:[]})", "ok None"),
    ] {
        let (_, res) = run_js(&dir, &mjs, "ok", OPT_INT, &[arg.into()]);
        assert_eq!(js_value_display(&res), want);
    }
    let _ = std::fs::remove_dir_all(&dir);

    let (dir, mjs) = built("entry_res", ENTRY_SRC, "echo_res");
    for (arg, want) in [
        ("raw:({tag:0,fields:[-7n]})", "ok Ok(-7)"),
        ("raw:({tag:1,fields:[null]})", "ok Err(ParseError)"),
    ] {
        let (_, res) = run_js(&dir, &mjs, "ok", RES_INT, &[arg.into()]);
        assert_eq!(js_value_display(&res), want);
    }
    let _ = std::fs::remove_dir_all(&dir);

    let (dir, mjs) = built("entry_chain", ENTRY_SRC, "echo_chain");
    let arg = "raw:({tag:1,fields:[1n,{tag:1,fields:[0n,{tag:0,fields:[]}]}]})";
    let (_, res) = run_js(&dir, &mjs, "ok", &chain_spec(), &[arg.into()]);
    assert_eq!(
        js_value_display(&res),
        "ok Chain.Link(1, Chain.Link(0, Chain.End))"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn invalid_aggregate_entry_values_are_rejected_before_running() {
    let one =
        |xs: &[&'static str]| -> Vec<Vec<&'static str>> { xs.iter().map(|x| vec![*x]).collect() };
    let pt = |a: &'static str, b: &'static str| vec![a, b];
    let ok_pt = "raw:({fields:[1n,2n]})";
    let ok_t = "raw:[\"a\",1]";
    let bad: Vec<(&str, &str, Vec<Vec<&str>>)> = vec![
        (
            "echo_opt",
            OPT_INT,
            one(&[
                "raw:null",
                "raw:5n",
                "raw:[]",
                "raw:({})",
                "raw:({tag:0})",
                "raw:({tag:0,fields:[]})", // 腕の欄の個数
                "raw:({tag:0,fields:[1n,2n]})",
                "raw:({tag:1,fields:[1n]})",
                "raw:({tag:2,fields:[]})", // 腕番号の範囲外
                "raw:({tag:-1,fields:[]})",
                "raw:({tag:0.5,fields:[1n]})",
                "raw:({tag:\"0\",fields:[1n]})",
                "raw:({tag:0n,fields:[1n]})", // 腕番号は number
                "raw:({tag:0,fields:[1]})",   // 欄の型（bigint でなく number）
                "raw:({tag:0,fields:[\"1\"]})",
                "raw:({tag:0,fields:[9223372036854775808n]})", // i64 の範囲外
                "raw:({tag:0,fields:{0:1n,length:1}})",        // array でない
            ]),
        ),
        (
            "echo_pt",
            "T(I)",
            vec![
                pt("raw:({fields:[1n]})", ok_t), // 構造体の欄の個数
                pt("raw:({fields:[1n,2n,3n]})", ok_t),
                pt("raw:[1n,2n]", ok_t), // 構造体は { fields }
                pt(ok_pt, "raw:[\"a\"]"), // 組の要素数
                pt(ok_pt, "raw:[\"a\",1,2]"),
                pt(ok_pt, "raw:({0:\"a\",1:1,length:2})"), // array でない
                pt(ok_pt, "raw:[1,1]"),                       // 要素の型
                pt(ok_pt, "raw:[\"a\",\"1\"]"),
                pt(ok_pt, "raw:[\"\\ud800\",1]"), // 孤立サロゲート
                pt(ok_pt, "raw:[\"a\",1n]"),
                vec![ok_pt], // 引数の個数
            ],
        ),
        (
            "echo_res",
            RES_INT,
            one(&[
                "raw:({tag:1,fields:[0]})", // ParseError は null
                "raw:({tag:1,fields:[]})",
                "raw:({tag:0,fields:[null]})",
                "raw:({tag:1,fields:[{}]})",
            ]),
        ),
        (
            "echo_chain",
            "En('Chain',false,['End',[]],['Link',[I,null]])",
            one(&[
                "raw:({tag:1,fields:[1n,{tag:2,fields:[]}]})", // 入れ子の腕番号
                "raw:({tag:1,fields:[1n,{tag:1,fields:[2n]}]})", // 入れ子の欄の個数
                "raw:({tag:1,fields:[1n,{tag:1,fields:[2n,{tag:0}]}]})",
                "raw:(()=>{const c={tag:1,fields:[1n,null]};c.fields[1]=c;return c;})()", // 循環
                "raw:(()=>{const a={tag:1,fields:[1n,null]};const b={tag:1,fields:[2n,a]};a.fields[1]=b;return a;})()",
            ]),
        ),
    ];
    for (func, spec, cases) in bad {
        let (dir, mjs) = built(&format!("bad_{func}"), ENTRY_SRC, func);
        for args in cases {
            let args: Vec<String> = args.iter().map(|x| x.to_string()).collect();
            let (logs, res) = run_js(&dir, &mjs, "ok", spec, &args);
            assert!(logs.is_empty(), "{func} {args:?}: 本体が実行された");
            assert_eq!(res, "fail=entry", "{func} {args:?}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn entry_values_are_isolated_and_deep_values_do_not_use_the_js_stack() {
    let (dir, mjs) = built("isolate", ENTRY_SRC, "echo_pt");
    let js = r#"
import { pathToFileURL } from "node:url";
const mod = await import(pathToFileURL(process.argv[2]).href);
const p = { fields: [1n, 2n] };
const t = ["a", 1.5];
const r = mod.invoke([p, t], { log() {} });
if (!r.ok) throw new Error("失敗");
if (r.value[0] === p || r.value[0].fields === p.fields || r.value[1] === t) throw new Error("入力と同じ参照を返した");
p.fields[0] = 99n; t[0] = "z";
if (r.value[0].fields[0] !== 1n || r.value[1][0] !== "a") throw new Error("入力の変更が戻り値に届いた");
const r2 = mod.invoke([p, t], { log() {} });
if (r2.value[0].fields[0] !== 99n || r2.value[1][0] !== "z") throw new Error("2 回目の取り込みが古い値");
r.value[0].fields[1] = 5n;
if (p.fields[1] !== 2n) throw new Error("戻り値の変更が入力に届いた");
console.log("OK");
"#;
    let f = dir.join("iso.mjs");
    std::fs::write(&f, js).unwrap();
    let o = Command::new("node").arg(&f).arg(&mjs).output().unwrap();
    assert!(
        o.status.success(),
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&o.stdout).trim(), "OK");
    let _ = std::fs::remove_dir_all(&dir);

    // 深い再帰型の作成・戻り値・入口の取り込みは、JS の呼び出しスタックの深さに依存しない。
    let (dir, mjs) = built("deep", ENTRY_SRC, "build");
    let (dir2, mjs2) = built("deep_echo", ENTRY_SRC, "echo_chain");
    let js = r#"
import { pathToFileURL } from "node:url";
const build = await import(pathToFileURL(process.argv[2]).href);
const echo = await import(pathToFileURL(process.argv[3]).href);
const N = 200000;
const r = build.invoke([BigInt(N)], undefined);
if (!r.ok) throw new Error("build が失敗: " + JSON.stringify(r, (k, v) => typeof v === "bigint" ? String(v) : v));
let v = r.value, n = 0;
while (v.tag === 1) { v = v.fields[1]; n++; }
if (n !== N) throw new Error("段数が違う: " + n);
const r2 = echo.invoke([r.value], { log() {} });
if (!r2.ok) throw new Error("echo が失敗: " + JSON.stringify(r2.failure));
let w = r2.value, m = 0;
while (w.tag === 1) { w = w.fields[1]; m++; }
if (m !== N) throw new Error("echo の段数が違う: " + m);
console.log("OK");
"#;
    let f = dir.join("deep.mjs");
    std::fs::write(&f, js).unwrap();
    let o = Command::new("node")
        .arg(&f)
        .arg(&mjs)
        .arg(&mjs2)
        .output()
        .unwrap();
    assert!(
        o.status.success(),
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&o.stdout).trim(), "OK");
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&dir2);
}

// ---- 生成前の拒否 ----

#[test]
fn operations_outside_stage3_are_rejected_before_writing() {
    let cases: Vec<(&str, String)> = vec![
        (
            "lines",
            dead_branch(
                "    let ls = \"a\\nb\".lines();\n    console.log(&ls.len());",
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
            "list",
            dead_branch(
                "    let mut xs = List.new();\n    xs.push(1);\n    console.log(&xs.len());",
                "",
            ),
        ),
        (
            "option_of_list",
            dead_branch(
                "    let mut xs = List.new();\n    xs.push(1);\n    let o = Some(xs);\n    console.log(&o.is_some());",
                "",
            ),
        ),
        (
            "closure",
            dead_branch("    let f = move |y| y + n;\n    console.log(&f(1));", ""),
        ),
        (
            "option_map",
            dead_branch(
                "    let o = Some(1).map(|x| x + 1);\n    console.log(&o.is_some());",
                "",
            ),
        ),
        (
            "result_map",
            dead_branch(
                "    let r = \"1\".parse_int().map(|x| x + 1);\n    console.log(&r.is_ok());",
                "",
            ),
        ),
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
fn entry_with_unsupported_types_is_still_rejected() {
    for (tag, sig, what) in [
        ("list_param", "xs: List<Int>) -> Int", "入口の引数"),
        ("list_ret", "n: Int) -> List<Int>", "入口の戻り値"),
        ("bytes_param", "b: Bytes) -> Int", "入口の引数"),
        (
            "opt_list_param",
            "o: Option<List<Int>>) -> Int",
            "入口の引数",
        ),
        ("ref_param", "p: &Pt) -> Int", "入口の引数"),
        ("fn_param", "f: fn(Int) -> Int) -> Int", "入口の引数"),
    ] {
        let body = if sig.contains("List<Int>>") || sig.starts_with("xs") {
            "  return 1;"
        } else if sig.contains("-> List") {
            "  return List.new();"
        } else {
            "  return 1;"
        };
        let src = format!(
            "pub struct Pt {{\n  x: Int,\n}}\n\npub fn main({sig}\n  intent \"対応外の型を持つ入口\"\n  requires none\n  ensures none\n  effects none\n{{\n{body}\n}}\n"
        );
        let msg = reject(&format!("entry_{tag}"), &src, "main");
        assert!(msg.contains(what), "{tag}: {msg}");
    }
}

#[test]
fn unsupported_helper_is_reported_with_the_call_chain() {
    let src = r#"pub fn helper(s: String) -> Option<Int>
  intent "lines を使う補助"
  requires none
  ensures none
  effects none
{
  let ls = s.lines();
  return Some(1);
}

pub fn main(n: Int) -> Int
  intent "入口"
  requires none
  ensures none
  effects none
{
  if n == 99 {
    let o = helper("a");
    return 0;
  }
  return n;
}
"#;
    let msg = reject("chain", src, "main");
    assert!(msg.contains("出力未対応（出力先 js）"), "{msg}");
    assert!(msg.contains("main → helper"), "{msg}");
    assert!(msg.contains("Lines"), "{msg}");
}

// ---- 手組みの SIR（言語に表記がない集成値の `console.log`） ----

fn local(name: &str, ty: Ty) -> Local {
    Local {
        name: name.into(),
        ty,
    }
}

fn adt_types() -> Vec<TypeDef> {
    vec![
        // 0: struct Pt { name: String, x: Int }
        TypeDef {
            name: "Pt".into(),
            kind: TypeKind::Struct {
                fields: vec![("name".into(), Ty::Str), ("x".into(), Ty::Int)],
            },
            secret: false,
        },
        // 1: enum Shape { Circle(Float), Tagged(String, Pt), Unit }
        TypeDef {
            name: "Shape".into(),
            kind: TypeKind::Enum {
                variants: vec![
                    VariantDef {
                        name: "Circle".into(),
                        fields: vec![Ty::Float],
                        indirect: false,
                    },
                    VariantDef {
                        name: "Tagged".into(),
                        fields: vec![Ty::Str, Ty::Adt(0)],
                        indirect: false,
                    },
                    VariantDef {
                        name: "Unit".into(),
                        fields: vec![],
                        indirect: false,
                    },
                ],
            },
            secret: false,
        },
        // 2: Option<String>（標準の `Option` は腕名だけで表示する）
        TypeDef {
            name: "Option".into(),
            kind: TypeKind::Enum {
                variants: vec![
                    VariantDef {
                        name: "Some".into(),
                        fields: vec![Ty::Str],
                        indirect: false,
                    },
                    VariantDef {
                        name: "None".into(),
                        fields: vec![],
                        indirect: false,
                    },
                ],
            },
            secret: false,
        },
    ]
}

/// `console.log(&v)` を `values` の各値について呼ぶ `fn main() -> Unit` の SIR。値は文字列表から作る。
fn display_program(strs: &[&str]) -> Program {
    // 局所: 0 戻り値, 1 Unit の置き先, 2..: 値と参照
    let mut locals = vec![local("_ret", Ty::Unit), local("_u", Ty::Unit)];
    let mut stmts = vec![];
    let mut shown: Vec<usize> = vec![];
    let mut add = |locals: &mut Vec<Local>, stmts: &mut Vec<Stmt>, ty: Ty, rv: Rvalue| -> usize {
        let id = locals.len();
        locals.push(local(&format!("v{id}"), ty.clone()));
        stmts.push(Stmt::Assign(Place::local(id), rv));
        let r = locals.len();
        locals.push(local(&format!("r{r}"), Ty::Ref(Box::new(ty))));
        stmts.push(Stmt::Assign(Place::local(r), Rvalue::Ref(Place::local(id))));
        shown.push(r);
        id
    };
    let c = |k: Const| Operand::Const(k);
    for (n, s) in strs.iter().enumerate() {
        let sid = n; // strings[n]
                     // 組 (String, Int, Float, Bool, Unit)
        add(
            &mut locals,
            &mut stmts,
            Ty::Tuple(vec![Ty::Str, Ty::Int, Ty::Float, Ty::Bool, Ty::Unit]),
            Rvalue::Aggregate(
                AggKind::Tuple,
                vec![
                    c(Const::Str(sid)),
                    c(Const::Int(-7)),
                    c(Const::Float(-0.0)),
                    c(Const::Bool(true)),
                    c(Const::Unit),
                ],
            ),
        );
        let _ = s;
        // 構造体 Pt
        let pt = add(
            &mut locals,
            &mut stmts,
            Ty::Adt(0),
            Rvalue::Aggregate(
                AggKind::Struct(0),
                vec![c(Const::Str(sid)), c(Const::Int(3))],
            ),
        );
        let _ = pt;
        // 列挙型 Shape.Tagged(String, Pt)
        let ptc = locals.len();
        locals.push(local("pt2", Ty::Adt(0)));
        stmts.push(Stmt::Assign(
            Place::local(ptc),
            Rvalue::Aggregate(
                AggKind::Struct(0),
                vec![c(Const::Str(sid)), c(Const::Int(i64::MIN))],
            ),
        ));
        add(
            &mut locals,
            &mut stmts,
            Ty::Adt(1),
            Rvalue::Aggregate(
                AggKind::Variant(1, 1),
                vec![c(Const::Str(sid)), Operand::Move(Place::local(ptc))],
            ),
        );
        // Option の Some(String)
        add(
            &mut locals,
            &mut stmts,
            Ty::Adt(2),
            Rvalue::Aggregate(AggKind::Variant(2, 0), vec![c(Const::Str(sid))]),
        );
    }
    add(
        &mut locals,
        &mut stmts,
        Ty::Adt(1),
        Rvalue::Aggregate(AggKind::Variant(1, 0), vec![c(Const::Float(1.5))]),
    );
    add(
        &mut locals,
        &mut stmts,
        Ty::Adt(1),
        Rvalue::Aggregate(AggKind::Variant(1, 2), vec![]),
    );
    add(
        &mut locals,
        &mut stmts,
        Ty::Adt(2),
        Rvalue::Aggregate(AggKind::Variant(2, 1), vec![]),
    );
    // 値ごとに `console.log` の呼び出しの基本ブロックを並べる。0 番から順に、最後が Return、cleanup は Resume。
    let n = shown.len();
    let cleanup = n + 1;
    let mut blocks = vec![];
    for (k, r) in shown.iter().enumerate() {
        blocks.push(Block {
            stmts: if k == 0 {
                std::mem::take(&mut stmts)
            } else {
                vec![]
            },
            term: Term::Call {
                func: Callee::Builtin(Builtin::ConsoleLog),
                args: vec![Operand::Copy(Place::local(*r))],
                dest: Place::local(1),
                next: k + 1,
                cleanup,
                stop: 0,
            },
        });
    }
    blocks.push(Block {
        stmts: vec![Stmt::Assign(Place::local(0), Rvalue::Use(c(Const::Unit)))],
        term: Term::Return,
    });
    blocks.push(Block {
        stmts: vec![],
        term: Term::Resume,
    });
    let main = Func {
        name: "main".into(),
        params: vec![],
        ret: Ty::Unit,
        locals,
        blocks,
    };
    Program {
        funcs: vec![main],
        types: adt_types(),
        strings: strs.iter().map(|s| s.to_string()).collect(),
        stop_sites: vec![StopSite {
            kind: sigil::exec::StopKind::StackExhausted,
            func: "main".into(),
            line: 1,
            during: None,
            detail: String::new(),
        }],
        globals: vec![],
        entry: 0,
        core_only: false,
        exit_line: 0,
    }
}

#[test]
fn console_log_of_aggregates_matches_the_evaluator_format() {
    // Rust の `{:?}` が脱出する文字（制御文字・結合文字・書式文字・私用領域・未割り当て・非文字）と、そうでない文字。
    let strs = [
        "",
        "plain",
        "a\"b\\c",
        "line\nbreak\r\ttab",
        "\u{0}\u{1}\u{1f}\u{7f}\u{80}\u{9f}\u{a0}\u{ad}",
        "é😀日本語",
        "e\u{301}\u{200d}\u{200b}\u{feff}\u{2028}\u{2029}",
        "\u{e000}\u{f8ff}\u{fffd}\u{fffe}\u{ffff}\u{10ffff}\u{1f1e6}",
        "\u{378}\u{5c5}\u{1ffff}\u{e0001}\u{e0100}",
        "'single' and \"double\"",
    ];
    let program = display_program(&strs);
    let js = sigil::codegen::js::generate(&program).unwrap();
    let dir = base("display");
    let mjs = dir.join("display.mjs");
    std::fs::write(&mjs, js).unwrap();
    let (logs, res) = run_js(&dir, &mjs, "ok", "U", &[]);
    assert_eq!(res, "ok=()");
    let mut want: Vec<String> = vec![];
    for s in strs {
        want.push(format!("({s:?}, -7, {}, true, ())", fmt_float(-0.0)));
        want.push(format!("Pt {{ name: {s:?}, x: 3 }}"));
        want.push(format!(
            "Shape.Tagged({s:?}, Pt {{ name: {s:?}, x: {} }})",
            i64::MIN
        ));
        want.push(format!("Some({s:?})"));
    }
    want.push("Shape.Circle(1.5)".into());
    want.push("Shape.Unit".into());
    want.push("None".into());
    assert_eq!(logs.len(), want.len());
    for (k, (g, w)) in logs.iter().zip(&want).enumerate() {
        assert_eq!(g, w, "{k} 番目の表示");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn generated_module_stays_self_contained() {
    let (dir, mjs) = built("self_contained", AGG_SRC, "shapes");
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
