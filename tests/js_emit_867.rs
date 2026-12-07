//! P2-1 段 4（Issue #867、ADR 0039）: JavaScript 出力の `List`・`Bytes` 核の試験。
//!
//! - 同じソース・入口・引数を SIR 評価器と生成した `.mjs` で実行し、値（型付きの構造を再帰的に比べる）・停止の種類・
//!   `console.log` の記録を比較する。対象は `List<T>`（`new`／`push`／`get`／`get_mut`／`len`／`is_empty`／`sum`／`min`／`max`、
//!   入れ子・集成値の要素・移動・`.clone()`）、`Bytes`（`new`／`with_capacity`／`from_list`／`byte_len`／`is_empty`／`get`／`set`／
//!   `push`／`slice`／`concat`／`extend`／`to_string_utf8`／`push_u16_be`／`push_u32_be`／`push_u64_be`／`push_u32_le`／`read_u32_be`）、
//!   `String.lines`・`String.as_bytes`。境界値は空・入れ子・範囲外／巨大な添字・不正な UTF-8・CRLF・末尾の空行。
//! - ホスト境界: 入口の List（配列）と Bytes（Uint8Array）は検査して複製する。不正な入力（要素の型・範囲・循環・
//!   SharedArrayBuffer・型違い）は本体を実行する前に `failure.kind=entry` で拒否される。入力と戻り値は互いに独立。
//! - 段 4 の対応集合の外（高階操作・クロージャ・利用者関数の `&mut` 引数・集成値の比較など）は生成前に拒否され、
//!   出力ファイルは作られず、既存の出力も上書きされない。
//!
//! 言語の表記だけでは作れない形（List・Bytes の `console.log`。現行の検査器は集成値を `Displayable` とみなさない）は、
//! 手組みの SIR で生成物の表示を確かめる。期待値は Rust の `{:?}` で独立に作る。
//!
//! 実行環境の記録: 生成した ES module の実行には Node.js（`node`）を使う。**Node.js の成功はブラウザ対応を
//! 意味しない**（ADR 0039 決定 6）。Chromium／Firefox／WebKit での確認は後続段の完了条件で、本試験は行わない。
//! Node.js が無い環境ではこの試験は失敗する（黙って読み飛ばさない）。

use sigil::exec::{Arg, Options, RunError};
use sigil::ir::{
    Block, Builtin, Callee, Const, Func, Local, Operand, Place, Program, Rvalue, Stmt, StopSite,
    Term, Ty,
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
    let d = std::env::temp_dir().join(format!("sigil_js867_{tag}_{}", std::process::id()));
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

const L_INT: &str = "L(I)";
const L_L_INT: &str = "L(L(I))";
const L_STR: &str = "L(S)";
const OPT_INT: &str = "En('Option',true,['Some',[I]],['None',[]])";
const RES_STR: &str = "En('Result',true,['Ok',[S]],['Err',[S]])";

const LIST_SRC: &str = r#"pub struct Two {
  a: List<Int>,
  b: List<Int>,
}

pub fn list_ops(n: Int, k: Int) -> Int
  intent "List の基本操作"
  requires none
  ensures none
  effects console
{
  let mut xs = List.new();
  let mut i = 0;
  while i < n {
    xs.push((i * 7) % 5 - 2);
    i = i + 1;
  }
  console.log(&xs.len());
  console.log(&xs.is_empty());
  console.log(&xs.sum());
  match xs.get(k) {
    Some(v) => { console.log(&v); }
    None => { console.log(&-99); }
  }
  return n;
}

pub fn list_min(n: Int) -> Int
  intent "min（空は停止）"
  requires none
  ensures none
  effects console
{
  let mut xs = List.new();
  let mut i = 0;
  while i < n {
    xs.push((i * 7) % 5 - 2);
    i = i + 1;
  }
  console.log(xs.min());
  return n;
}

pub fn list_max(n: Int) -> Int
  intent "max（空は停止）"
  requires none
  ensures none
  effects console
{
  let mut xs = List.new();
  let mut i = 0;
  while i < n {
    xs.push((i * 7) % 5 - 2);
    i = i + 1;
  }
  console.log(xs.max());
  return n;
}

pub fn list_sum(a: Int, b: Int) -> Int
  intent "sum（桁あふれは停止）"
  requires none
  ensures none
  effects none
{
  let mut xs = List.new();
  xs.push(a);
  xs.push(b);
  return xs.sum();
}

pub fn list_set(n: Int, k: Int, v: Int) -> List<Int>
  intent "get_mut で更新"
  requires none
  ensures none
  effects console
{
  let mut xs = List.new();
  let mut i = 0;
  while i < n {
    xs.push(i);
    i = i + 1;
  }
  match xs.get_mut(k) {
    Some(r) => { r = v; }
    None => { console.log(&k); }
  }
  return xs;
}

pub fn nested(n: Int) -> List<List<Int>>
  intent "入れ子の List"
  requires none
  ensures none
  effects none
{
  let mut outer = List.new();
  let mut i = 0;
  while i < n {
    let mut inner = List.new();
    let mut j = 0;
    while j < i {
      inner.push(j);
      j = j + 1;
    }
    outer.push(inner);
    i = i + 1;
  }
  match outer.get_mut(1) {
    Some(r) => {
      let mut z = List.new();
      z.push(42);
      r = z;
    }
    None => { }
  }
  return outer;
}

pub fn mut_recv(n: Int, k: Int) -> List<List<Int>>
  intent "get_mut の結果へのメソッド呼び出しと clone"
  requires none
  ensures none
  effects console
{
  let mut outer = List.new();
  let mut i = 0;
  while i < n {
    let mut inner = List.new();
    inner.push(i);
    outer.push(inner);
    i = i + 1;
  }
  match outer.get_mut(k) {
    Some(r) => {
      r.push(9);
      console.log(&r.len());
      console.log(&r.sum());
      let c = r.clone();
      r.push(10);
      console.log(&c.len());
      console.log(&r.len());
    }
    None => { console.log(&-1); }
  }
  return outer;
}

pub fn mut_bytes(n: Int, k: Int) -> List<Bytes>
  intent "List<Bytes> の get_mut 後の Bytes 操作"
  requires none
  ensures none
  effects console
{
  let mut xs = List.new();
  let mut i = 0;
  while i < n {
    let mut b = Bytes.new();
    b.push(i);
    xs.push(b);
    i = i + 1;
  }
  match xs.get_mut(k) {
    Some(r) => {
      r.push(1);
      r.push_u16_be(513);
      console.log(&r.byte_len());
      let c = r.clone();
      r.push(7);
      console.log(&c.byte_len());
      console.log(&r.byte_len());
    }
    None => { console.log(&-1); }
  }
  return xs;
}

pub fn mut_int(n: Int, v: Int) -> Int
  intent "Int 要素の get_mut と読み取り"
  requires none
  ensures none
  effects console
{
  let mut xs = List.new();
  xs.push(n);
  match xs.get_mut(0) {
    Some(r) => {
      r = v;
      console.log(&r);
    }
    None => { }
  }
  return xs.sum();
}

pub fn mut_scalar(n: Int, v: Int) -> List<Int>
  intent "スカラー要素の get_mut を値の位置で読む"
  requires none
  ensures none
  effects console
{
  let mut xs = List.new();
  xs.push(n);
  xs.push(v);
  let mut ys = List.new();
  match xs.get_mut(0) {
    Some(r) => {
      console.log(&(r + 1));
      if r == v {
        console.log(&1);
      }
      ys.push(r * 2);
    }
    None => { }
  }
  match xs.get_mut(1) {
    Some(r) => {
      r = r - 1;
      ys.push(r - 0);
    }
    None => { }
  }
  console.log(&ys.sum());
  return ys;
}

pub fn mut_ret(n: Int, k: Int) -> Int
  intent "値としての return"
  requires none
  ensures none
  effects none
{
  let mut xs = List.new();
  xs.push(n);
  match xs.get_mut(k) {
    Some(r) => { return r; }
    None => { }
  }
  return -1;
}

pub fn mut_other(n: Int) -> Result<String, Float>
  intent "Bool／Float／String 要素の get_mut"
  requires none
  ensures none
  effects console
{
  let mut bs = List.new();
  bs.push(n > 0);
  let mut gs = List.new();
  gs.push(1.5);
  let mut ss = List.new();
  ss.push("é");
  match bs.get_mut(0) {
    Some(b) => {
      if !b {
        console.log(&0);
      }
      if b {
        console.log(&1);
      }
    }
    None => { }
  }
  match gs.get_mut(0) {
    Some(x) => {
      console.log(&(x * 2.0));
      match ss.get_mut(0) {
        Some(t) => {
          if n > 5 {
            return Ok(t.clone());
          }
        }
        None => { }
      }
      return Err(x);
    }
    None => { }
  }
  return Err(0.0);
}

pub fn mut_push(n: Int) -> List<Int>
  intent "スカラー要素の get_mut を値として push"
  requires none
  ensures none
  effects none
{
  let mut xs = List.new();
  xs.push(n);
  let mut ys = List.new();
  match xs.get_mut(0) {
    Some(r) => { ys.push(r); }
    None => { }
  }
  return ys;
}

pub fn strs(n: Int) -> List<String>
  intent "String の List と min／max"
  requires none
  ensures none
  effects console
{
  let mut xs = List.new();
  xs.push("b");
  xs.push("é");
  xs.push("a😀");
  if n > 0 {
    xs.push("");
  }
  console.log(xs.min());
  console.log(xs.max());
  return xs;
}

pub fn cloned(n: Int) -> (List<Int>, List<Int>)
  intent "clone は独立"
  requires none
  ensures none
  effects none
{
  let mut xs = List.new();
  xs.push(1);
  xs.push(2);
  let mut ys = xs.clone();
  ys.push(n);
  xs.push(0);
  return (xs, ys);
}

pub fn partial(n: Int) -> List<Int>
  intent "部分移動"
  requires none
  ensures none
  effects none
{
  let mut a = List.new();
  a.push(n);
  let mut b = List.new();
  b.push(n + 1);
  let t = Two { a: a, b: b };
  let x = t.a;
  return x;
}

pub fn pairs(n: Int) -> List<(Int, String)>
  intent "集成値の要素"
  requires none
  ensures none
  effects none
{
  let mut xs = List.new();
  let mut i = 0;
  while i < n {
    xs.push((i, "x"));
    i = i + 1;
  }
  return xs;
}

pub fn big(n: Int) -> Int
  intent "長い List を JS の呼び出し深さに依らず作る"
  requires none
  ensures none
  effects none
{
  let mut xs = List.new();
  let mut i = 0;
  while i < n {
    xs.push(i);
    i = i + 1;
  }
  return xs.sum() + xs.len();
}
"#;

const BYTES_SRC: &str = r#"pub fn bytes_push(a: Int, b: Int) -> Bytes
  intent "push 系"
  requires none
  ensures none
  effects none
{
  let mut x = Bytes.with_capacity(a);
  x.push(b);
  x.push_u16_be(b);
  x.push_u32_be(b);
  x.push_u64_be(b);
  x.push_u32_le(b);
  return x;
}

pub fn bytes_get(n: Int, i: Int) -> Option<Int>
  intent "get"
  requires none
  ensures none
  effects none
{
  let mut x = Bytes.new();
  x.push(n);
  x.push(255);
  x.push(0);
  return x.get(i);
}

pub fn bytes_len(n: Int) -> Int
  intent "byte_len と is_empty"
  requires none
  ensures none
  effects console
{
  let mut x = Bytes.new();
  console.log(&x.is_empty());
  let mut i = 0;
  while i < n {
    x.push(i);
    i = i + 1;
  }
  console.log(&x.is_empty());
  return x.byte_len();
}

pub fn bytes_set(n: Int, i: Int, v: Int) -> Bytes
  intent "set"
  requires none
  ensures none
  effects console
{
  let mut x = Bytes.new();
  let mut j = 0;
  while j < n {
    x.push(j + 250);
    j = j + 1;
  }
  match x.set(i, v) {
    Ok(u) => { console.log(&1); }
    Err(e) => { console.log(&e); }
  }
  return x;
}

pub fn bytes_slice(n: Int, s: Int, e: Int) -> Bytes
  intent "slice"
  requires none
  ensures none
  effects console
{
  let mut x = Bytes.new();
  let mut j = 0;
  while j < n {
    x.push(j * 3);
    j = j + 1;
  }
  match x.slice(s, e) {
    Ok(y) => { return y; }
    Err(m) => { console.log(&m); }
  }
  return Bytes.new();
}

pub fn bytes_cat(n: Int) -> Bytes
  intent "concat と extend"
  requires none
  ensures none
  effects none
{
  let mut x = Bytes.new();
  x.push(n);
  let mut y = Bytes.new();
  y.push(1);
  y.push(2);
  let mut z = x.concat(&y);
  z.extend(&y);
  let w = z.clone();
  z.extend(&w);
  y.push(9);
  return z;
}

pub fn bytes_from_list(a: Int, b: Int, c: Int) -> Bytes
  intent "from_list"
  requires none
  ensures none
  effects console
{
  let mut xs = List.new();
  xs.push(a);
  xs.push(b);
  xs.push(c);
  match Bytes.from_list(&xs) {
    Ok(y) => { return y; }
    Err(m) => { console.log(&m); }
  }
  return Bytes.new();
}

pub fn utf8_of(a: Int, b: Int, c: Int, d: Int) -> Result<String, String>
  intent "to_string_utf8"
  requires none
  ensures none
  effects none
{
  let mut x = Bytes.new();
  if a >= 0 {
    x.push(a);
  }
  if b >= 0 {
    x.push(b);
  }
  if c >= 0 {
    x.push(c);
  }
  if d >= 0 {
    x.push(d);
  }
  return x.to_string_utf8();
}

pub fn bytes_read(n: Int, off: Int) -> Option<Int>
  intent "read_u32_be"
  requires none
  ensures none
  effects none
{
  let mut x = Bytes.new();
  x.push_u32_be(n);
  x.push_u16_be(n);
  return x.read_u32_be(off);
}

pub fn lines_of(s: String) -> List<String>
  intent "lines"
  requires none
  ensures none
  effects none
{
  return s.lines();
}

pub fn bytes_of(s: String) -> Bytes
  intent "as_bytes"
  requires none
  ensures none
  effects none
{
  return s.as_bytes();
}
"#;

fn ints(xs: &[i64]) -> Vec<Vec<Arg>> {
    xs.iter().map(|&n| vec![i(n)]).collect()
}

const EDGE: [i64; 8] = [i64::MIN, -300, -1, 0, 1, 255, 256, i64::MAX];

fn check(tag: &str, src: &str, func: &str, spec: &str, cases: &[Vec<Arg>]) -> Vec<String> {
    compare(tag, src, func, spec, cases)
}

#[test]
fn list_basic_operations_match_evaluator() {
    let mut cases = vec![];
    for n in [0, 1, 2, 5, 30] {
        for k in [i64::MIN, -1, 0, 1, 4, 29, 30, 1 << 40, i64::MAX] {
            cases.push(vec![i(n), i(k)]);
        }
    }
    check("list_ops", LIST_SRC, "list_ops", "I", &cases);
    for f in ["list_min", "list_max"] {
        let out = check(f, LIST_SRC, f, "I", &ints(&[0, 1, 2, 7, 30]));
        assert!(out[0].starts_with("stop StdRequiresViolated"), "{}", out[0]);
        assert!(out[1].starts_with("ok "), "{}", out[1]);
    }
}

#[test]
fn list_sum_overflow_is_a_stop_like_the_evaluator() {
    let mut cases = vec![];
    for a in [i64::MIN, -1, 0, 1, i64::MAX] {
        for b in [i64::MIN, -1, 0, 1, i64::MAX] {
            cases.push(vec![i(a), i(b)]);
        }
    }
    let out = check("list_sum", LIST_SRC, "list_sum", "I", &cases);
    assert!(
        out.iter().any(|o| o.starts_with("stop Overflow")),
        "{out:?}"
    );
    assert!(out.iter().any(|o| o.starts_with("ok ")), "{out:?}");
}

#[test]
fn list_update_nesting_clone_and_moves_match_evaluator() {
    let mut cases = vec![];
    for n in [0, 1, 3] {
        for k in [-1, 0, 2, 3, i64::MAX] {
            cases.push(vec![i(n), i(k), i(77)]);
        }
    }
    check("list_set", LIST_SRC, "list_set", L_INT, &cases);
    check("nested", LIST_SRC, "nested", L_L_INT, &ints(&[0, 1, 2, 4]));
    let mut mr = vec![];
    for n in [0, 1, 3] {
        for k in [-1, 0, 2, 3] {
            mr.push(vec![i(n), i(k)]);
        }
    }
    check("mut_recv", LIST_SRC, "mut_recv", L_L_INT, &mr);
    check("mut_bytes", LIST_SRC, "mut_bytes", "L(Y)", &mr);
    check(
        "mut_int",
        LIST_SRC,
        "mut_int",
        "I",
        &[vec![i(1), i(5)], vec![i(i64::MIN), i(i64::MAX)]],
    );
    check(
        "mut_scalar",
        LIST_SRC,
        "mut_scalar",
        L_INT,
        &[vec![i(3), i(3)], vec![i(0), i(-5)], vec![i(i64::MAX), i(1)]],
    );
    check(
        "mut_ret",
        LIST_SRC,
        "mut_ret",
        "I",
        &[vec![i(4), i(0)], vec![i(4), i(1)]],
    );
    check(
        "mut_other",
        LIST_SRC,
        "mut_other",
        "En('Result',true,['Ok',[S]],['Err',[F]])",
        &ints(&[0, 1, 9]),
    );
    check("strs", LIST_SRC, "strs", L_STR, &ints(&[0, 1]));
    check(
        "cloned",
        LIST_SRC,
        "cloned",
        "T(L(I),L(I))",
        &ints(&[i64::MIN, 7]),
    );
    check("partial", LIST_SRC, "partial", L_INT, &ints(&[0, 5]));
    check("pairs", LIST_SRC, "pairs", "L(T(I,S))", &ints(&[0, 1, 4]));
    check("big", LIST_SRC, "big", "I", &ints(&[0, 1000, 300000]));
}

/// 評価器は `List<Int>` へ `&mut Int` をそのまま `push` すると要素を `()` と表示する（評価器側の挙動で本段の範囲外。PR で報告）。
/// 生成物は指す先の値を入れるべきなので、評価器とは比べず期待値を直接確かめる。
#[test]
fn pushing_a_get_mut_scalar_stores_the_pointed_value() {
    let (dir, mjs) = built("mut_push", LIST_SRC, "mut_push");
    let got = run_js_many(
        &dir,
        &mjs,
        "ok",
        L_INT,
        &[vec!["i:5".into()], vec![format!("i:{}", i64::MIN)]],
    );
    assert_eq!(got[0].1, "ok=[5]");
    assert_eq!(got[1].1, format!("ok=[{}]", i64::MIN));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn bytes_operations_match_evaluator() {
    let mut two = vec![];
    for a in [-5, 0, 3] {
        for b in EDGE {
            two.push(vec![i(a), i(b)]);
        }
    }
    check("bytes_push", BYTES_SRC, "bytes_push", "Y", &two);
    let mut gets = vec![];
    for i0 in [i64::MIN, -1, 0, 1, 2, 3, i64::MAX] {
        gets.push(vec![i(9), i(i0)]);
    }
    check("bytes_get", BYTES_SRC, "bytes_get", OPT_INT, &gets);
    check(
        "bytes_len",
        BYTES_SRC,
        "bytes_len",
        "I",
        &ints(&[0, 1, 300]),
    );
    let mut sets = vec![];
    for n in [0, 3] {
        for k in [i64::MIN, -1, 0, 2, 3, i64::MAX] {
            for v in [-1, 0, 255, 256] {
                sets.push(vec![i(n), i(k), i(v)]);
            }
        }
    }
    check("bytes_set", BYTES_SRC, "bytes_set", "Y", &sets);
    let mut slices = vec![];
    for n in [0, 4] {
        for s in [i64::MIN, -1, 0, 1, 4, 5, i64::MAX] {
            for e in [i64::MIN, -1, 0, 1, 4, 5, i64::MAX] {
                slices.push(vec![i(n), i(s), i(e)]);
            }
        }
    }
    check("bytes_slice", BYTES_SRC, "bytes_slice", "Y", &slices);
    check(
        "bytes_cat",
        BYTES_SRC,
        "bytes_cat",
        "Y",
        &ints(&[0, 200, -1]),
    );
    let mut lists = vec![];
    for a in [-1, 0, 255, 256] {
        for b in [0, 128] {
            lists.push(vec![i(a), i(b), i(255)]);
        }
    }
    lists.push(vec![i(0), i(0), i(i64::MIN)]);
    check("bytes_from_list", BYTES_SRC, "bytes_from_list", "Y", &lists);
    let mut reads = vec![];
    for n in [0, 1, 0xdead_beef, 0x1_0000_0001, -1, i64::MAX] {
        for off in [i64::MIN, -1, 0, 1, 2, 3, 4, 5, i64::MAX] {
            reads.push(vec![i(n), i(off)]);
        }
    }
    check("bytes_read", BYTES_SRC, "bytes_read", OPT_INT, &reads);
}

#[test]
fn utf8_decoding_errors_match_evaluator_text() {
    let seqs: [[i64; 4]; 17] = [
        [-1, -1, -1, -1],
        [0x61, 0x62, -1, -1],
        [0xc3, 0xa9, -1, -1],
        [0xf0, 0x9f, 0x98, 0x80],
        [0xc3, -1, -1, -1],
        [0xff, -1, -1, -1],
        [0x61, 0xc0, 0xaf, -1],
        [0xe0, 0x80, 0x80, -1],
        [0xed, 0xa0, 0x80, -1],
        [0xf4, 0x90, 0x80, 0x80],
        [0xf0, 0x9f, -1, -1],
        [0xe2, 0x82, -1, -1],
        [0x80, -1, -1, -1],
        [0xef, 0xbb, 0xbf, 0x61],
        [0x61, 0xe2, 0x28, 0xa1],
        [0xf8, 0x88, 0x80, 0x80],
        [0xc2, 0xc2, -1, -1],
    ];
    let cases: Vec<Vec<Arg>> = seqs
        .iter()
        .map(|s| s.iter().map(|&n| i(n)).collect())
        .collect();
    let out = check("utf8", BYTES_SRC, "utf8_of", RES_STR, &cases);
    assert!(out.iter().any(|o| o.contains("Ok(")), "{out:?}");
    assert!(out.iter().any(|o| o.contains("Err(")), "{out:?}");
}

#[test]
fn lines_and_as_bytes_match_evaluator() {
    let texts = [
        "",
        "\n",
        "\r\n",
        "a",
        "a\n",
        "a\nb",
        "a\r\nb\r\n",
        "a\n\n",
        "a\n\n\n",
        "\n\na",
        "a\rb",
        "a\r\r\nb",
        "\r",
        "a\r\n\r\n",
        "é\n😀\r\n日本語",
        "e\u{301}\u{2028}x\u{85}y",
        "  \t \n x ",
    ];
    let cases: Vec<Vec<Arg>> = texts.iter().map(|t| vec![st(t)]).collect();
    check("lines", BYTES_SRC, "lines_of", L_STR, &cases);
    let texts2 = [
        "",
        "a",
        "é",
        "😀",
        "e\u{301}",
        "日本語\n",
        "\u{0}\u{7f}\u{80}",
        "\u{10ffff}",
    ];
    let cases2: Vec<Vec<Arg>> = texts2.iter().map(|t| vec![st(t)]).collect();
    check("as_bytes", BYTES_SRC, "bytes_of", "Y", &cases2);
}

// ---- ホスト境界 ----

const ECHO_SRC: &str = r#"pub fn echo_list(xs: List<Int>) -> List<Int>
  intent "List を受け取って返す"
  requires none
  ensures none
  effects console
{
  console.log(&xs.len());
  let mut ys = xs;
  ys.push(7);
  return ys;
}

pub fn echo_nested(xs: List<List<String>>) -> List<List<String>>
  intent "入れ子の List を受け取って返す"
  requires none
  ensures none
  effects console
{
  console.log(&xs.len());
  return xs;
}

pub fn echo_bytes(b: Bytes) -> Bytes
  intent "Bytes を受け取って返す"
  requires none
  ensures none
  effects console
{
  console.log(&b.byte_len());
  let mut c = b;
  c.push(1);
  return c;
}

pub fn echo_pair(p: (Bytes, List<Int>)) -> (Bytes, List<Int>)
  intent "組の中の Bytes と List"
  requires none
  ensures none
  effects console
{
  console.log(&1);
  return p;
}
"#;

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

#[test]
fn list_and_bytes_entry_values_are_validated_and_copied() {
    let dir = base("host");
    write_main(&dir, ECHO_SRC);
    let names = ["echo_list", "echo_nested", "echo_bytes", "echo_pair"];
    for f in names {
        let b = build_js(&dir, f, &dir.join(format!("{f}.mjs")));
        assert!(
            b.status.success(),
            "{f}: {}",
            String::from_utf8_lossy(&b.stderr)
        );
    }
    let js = r#"
import { pathToFileURL } from "node:url";
const load = (n) => import(pathToFileURL(process.argv[2] + "/" + n + ".mjs").href);
const L = await load("echo_list"), N = await load("echo_nested"), B = await load("echo_bytes"), P = await load("echo_pair");
const out = [];
const run = (tag, m, args) => {
  const logs = [];
  let r;
  try { r = m.invoke(args, { log: (t) => logs.push(t) }); } catch (e) { r = { threw: String(e) }; }
  out.push(tag + " " + (r.threw ? "THREW " + r.threw : r.ok ? "ok" : r.failure.kind) + " logs=" + logs.join("|"));
  return r;
};
// 正常: 複製（入力は書き換わらず、戻り値は入力と独立）
const inp = [1n, -2n, 9223372036854775807n];
const r1 = run("list_ok", L, [inp]);
out.push("in=" + inp.join(",") + " ret=" + r1.value.join(",") + " same=" + (r1.value === inp));
r1.value[0] = 100n;
out.push("in_after=" + inp.join(","));
const r2 = run("list_again", L, [inp]);
out.push("ret2=" + r2.value.join(","));
run("list_empty", L, [[]]);
const nin = [["a", "é"], [], ["😀"]];
const rn = run("nested_ok", N, [nin]);
out.push("nested_ret=" + JSON.stringify(rn.value) + " inner_same=" + (rn.value[0] === nin[0]));
const bin = new Uint8Array([0, 128, 255]);
const rb = run("bytes_ok", B, [bin]);
out.push("bytes_ret=" + Array.from(rb.value).join(",") + " type=" + rb.value.constructor.name + " same=" + (rb.value.buffer === bin.buffer) + " in=" + Array.from(bin).join(","));
rb.value[0] = 9;
out.push("bytes_in_after=" + Array.from(bin).join(","));
run("bytes_empty", B, [new Uint8Array(0)]);
run("bytes_view", B, [new Uint8Array(new Uint8Array([1, 2, 3, 4]).buffer, 1, 2)]);
const rp = run("pair_ok", P, [[new Uint8Array([5]), [1n]]]);
out.push("pair=" + Array.from(rp.value[0]).join(",") + ";" + rp.value[1].join(","));
// 不正: 本体の前に entry で拒否（console.log は呼ばれない）
const sab = new Uint8Array(new SharedArrayBuffer(2));
const cyc = []; cyc.push(cyc);
const cycn = [[]]; cycn[0].push(cycn);
for (const [tag, m, a] of [
  ["list_number", L, [[1]]],
  ["list_string", L, [["1"]]],
  ["list_mixed", L, [[1n, 2]]],
  ["list_float", L, [[1.5]]],
  ["list_null", L, [[null]]],
  ["list_undefined", L, [[undefined]]],
  ["list_hole", L, [[1n, , 3n]]],
  ["list_notarray", L, [{ length: 0 }]],
  ["list_u8", L, [new Uint8Array(2)]],
  ["list_str", L, ["abc"]],
  ["list_bigint_out", L, [[1n << 64n]]],
  ["list_cycle", L, [cyc]],
  ["nested_bad_inner", N, [[["a"], [1n]]]],
  ["nested_not_array", N, [[["a"], "b"]]],
  ["nested_cycle", N, [cycn]],
  ["bytes_array", B, [[1, 2]]],
  ["bytes_array_big", B, [[1n]]],
  ["bytes_u16", B, [new Uint16Array(1)]],
  ["bytes_i8", B, [new Int8Array(1)]],
  ["bytes_buffer", B, [new ArrayBuffer(2)]],
  ["bytes_shared", B, [sab]],
  ["bytes_str", B, ["ab"]],
  ["bytes_null", B, [null]],
  ["pair_bad_bytes", P, [[[1], [1n]]]],
  ["pair_bad_list", P, [[new Uint8Array(1), [1]]]],
]) run(tag, m, a);
console.log(out.join("\n"));
"#;
    let o = node(&dir, "host.mjs", js, &[&dir]);
    let lines: Vec<&str> = o.lines().collect();
    let want_head = [
        "list_ok ok logs=3",
        "in=1,-2,9223372036854775807 ret=1,-2,9223372036854775807,7 same=false",
        "in_after=1,-2,9223372036854775807",
        "list_again ok logs=3",
        "ret2=1,-2,9223372036854775807,7",
        "list_empty ok logs=0",
        "nested_ok ok logs=3",
        "nested_ret=[[\"a\",\"é\"],[],[\"😀\"]] inner_same=false",
        "bytes_ok ok logs=3",
        "bytes_ret=0,128,255,1 type=Uint8Array same=false in=0,128,255",
        "bytes_in_after=0,128,255",
        "bytes_empty ok logs=0",
        "bytes_view ok logs=2",
        "pair_ok ok logs=1",
        "pair=5;1",
    ];
    assert_eq!(&lines[..want_head.len()], &want_head, "{o}");
    for l in &lines[want_head.len()..] {
        assert!(
            l.ends_with(" entry logs="),
            "不正な入口が entry で拒否されない: {l}"
        );
    }
    assert_eq!(lines.len(), want_head.len() + 25, "{o}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn deep_and_large_list_values_do_not_use_the_js_stack() {
    let dir = base("deep");
    write_main(&dir, ECHO_SRC);
    let echo = dir.join("echo_list.mjs");
    assert!(build_js(&dir, "echo_list", &echo).status.success());
    let nested = dir.join("echo_nested.mjs");
    assert!(build_js(&dir, "echo_nested", &nested).status.success());
    let js = r#"
import { pathToFileURL } from "node:url";
const L = await import(pathToFileURL(process.argv[2]).href);
const N = await import(pathToFileURL(process.argv[3]).href);
const big = Array.from({ length: 1000000 }, (_, i) => BigInt(i));
const r = L.invoke([big], { log() {} });
console.log(r.ok, r.value.length, r.value[999999]);
let deep = [];
for (let i = 0; i < 100000; i++) deep = [deep];
const r2 = N.invoke([deep], { log() {} });
console.log(r2.ok ? "ok" : r2.failure.kind);
"#;
    let o = node(&dir, "deep.mjs", js, &[&echo, &nested]);
    let lines: Vec<&str> = o.lines().collect();
    assert_eq!(lines[0], "true 1000001 999999n", "{o}");
    // 深い入れ子は型に合わない（List<List<String>> は深さ 2）ので entry で拒否される。
    assert_eq!(lines[1], "entry", "{o}");
    let _ = std::fs::remove_dir_all(&dir);
}

// ---- console.log（手組みの SIR） ----

fn local(name: &str, ty: Ty) -> Local {
    Local {
        name: name.into(),
        ty,
    }
}

struct Chain {
    locals: Vec<Local>,
    blocks: Vec<(Vec<Stmt>, Builtin, Vec<Operand>, usize)>,
}

impl Chain {
    fn new() -> Chain {
        Chain {
            locals: vec![local("_ret", Ty::Unit), local("_u", Ty::Unit)],
            blocks: vec![],
        }
    }
    fn var(&mut self, ty: Ty) -> usize {
        self.locals
            .push(local(&format!("v{}", self.locals.len()), ty));
        self.locals.len() - 1
    }
    fn call(&mut self, f: Builtin, args: Vec<Operand>, dest: usize) {
        self.blocks.push((vec![], f, args, dest));
    }
    fn show(&mut self, x: usize) {
        let ty = self.locals[x].ty.clone();
        let r = self.var(Ty::Ref(Box::new(ty)));
        let st = vec![Stmt::Assign(Place::local(r), Rvalue::Ref(Place::local(x)))];
        self.blocks.push((
            st,
            Builtin::ConsoleLog,
            vec![Operand::Copy(Place::local(r))],
            1,
        ));
    }
    fn finish(self, strings: Vec<String>) -> Program {
        let n = self.blocks.len();
        let cleanup = n + 1;
        let mut blocks: Vec<Block> = self
            .blocks
            .into_iter()
            .enumerate()
            .map(|(k, (stmts, f, args, dest))| Block {
                stmts,
                term: Term::Call {
                    func: Callee::Builtin(f),
                    args,
                    dest: Place::local(dest),
                    next: k + 1,
                    cleanup,
                    stop: 0,
                },
            })
            .collect();
        blocks.push(Block {
            stmts: vec![Stmt::Assign(
                Place::local(0),
                Rvalue::Use(Operand::Const(Const::Unit)),
            )],
            term: Term::Return,
        });
        blocks.push(Block {
            stmts: vec![],
            term: Term::Resume,
        });
        Program {
            funcs: vec![Func {
                name: "main".into(),
                params: vec![],
                ret: Ty::Unit,
                locals: self.locals,
                blocks,
            }],
            types: vec![],
            strings,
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
}

#[test]
fn console_log_of_list_and_bytes_matches_the_evaluator_format() {
    let strs = ["", "a\"b\\c\n", "é😀", "e\u{301}\u{200d}\u{7f}"];
    let ci = |n: i64| Operand::Const(Const::Int(n));
    let cs = |n: usize| Operand::Const(Const::Str(n));
    let mut c = Chain::new();
    let place = |x: usize| Operand::Copy(Place::local(x));
    let empty = c.var(Ty::List(Box::new(Ty::Int)));
    c.call(Builtin::ListNew, vec![], empty);
    c.show(empty);
    let xs = c.var(Ty::List(Box::new(Ty::Int)));
    c.call(Builtin::ListNew, vec![], xs);
    for n in [1, -2, i64::MAX, i64::MIN] {
        c.call(Builtin::ListPush, vec![place(xs), ci(n)], 1);
    }
    c.show(xs);
    let ss = c.var(Ty::List(Box::new(Ty::Str)));
    c.call(Builtin::ListNew, vec![], ss);
    for k in 0..strs.len() {
        c.call(Builtin::ListPush, vec![place(ss), cs(k)], 1);
    }
    c.show(ss);
    let inner = c.var(Ty::List(Box::new(Ty::Int)));
    c.call(Builtin::ListNew, vec![], inner);
    c.call(Builtin::ListPush, vec![place(inner), ci(5)], 1);
    let outer = c.var(Ty::List(Box::new(Ty::List(Box::new(Ty::Int)))));
    c.call(Builtin::ListNew, vec![], outer);
    c.call(
        Builtin::ListPush,
        vec![place(outer), Operand::Move(Place::local(inner))],
        1,
    );
    let inner2 = c.var(Ty::List(Box::new(Ty::Int)));
    c.call(Builtin::ListNew, vec![], inner2);
    c.call(
        Builtin::ListPush,
        vec![place(outer), Operand::Move(Place::local(inner2))],
        1,
    );
    c.show(outer);
    let eb = c.var(Ty::Bytes);
    c.call(Builtin::BytesNew, vec![], eb);
    c.show(eb);
    let bs = c.var(Ty::Bytes);
    c.call(Builtin::BytesNew, vec![], bs);
    for n in [0, 127, 128, 255] {
        c.call(Builtin::BytesPush, vec![place(bs), ci(n)], 1);
    }
    c.show(bs);
    let program = c.finish(strs.iter().map(|s| s.to_string()).collect());
    let js = sigil::codegen::js::generate(&program).unwrap();
    let dir = base("display");
    let mjs = dir.join("display.mjs");
    std::fs::write(&mjs, js).unwrap();
    let (logs, res) = run_js(&dir, &mjs, "ok", "U", &[]);
    assert_eq!(res, "ok=()");
    let want = vec![
        "[]".to_string(),
        format!("[1, -2, {}, {}]", i64::MAX, i64::MIN),
        format!("{:?}", strs.to_vec()),
        "[[5], []]".to_string(),
        "Bytes([])".to_string(),
        "Bytes([0, 127, 128, 255])".to_string(),
    ];
    assert_eq!(logs, want);
    let _ = std::fs::remove_dir_all(&dir);
}

// ---- 対応集合の外 ----

#[test]
fn operations_outside_stage4_are_rejected_before_writing() {
    let list = "    let mut xs = List.new();\n    xs.push(1);\n";
    let cases = [
        (
            "list_map",
            dead_branch(
                &format!("{list}    let ys = xs.map(|x| x + 1);\n    console.log(&ys.len());"),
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
        ("ref_param", "p: &Pt) -> Int", "入口の引数"),
        ("fn_param", "f: fn(Int) -> Int) -> Int", "入口の引数"),
        ("ref_list_param", "xs: &List<Int>) -> Int", "入口の引数"),
    ] {
        let src = format!(
            "pub struct Pt {{\n  x: Int,\n}}\n\npub fn main({sig}\n  intent \"対応外の型を持つ入口\"\n  requires none\n  ensures none\n  effects none\n{{\n  return 1;\n}}\n"
        );
        let msg = reject(&format!("entry_{tag}"), &src, "main");
        assert!(msg.contains(what), "{tag}: {msg}");
    }
}

#[test]
fn unsupported_helper_is_reported_with_the_call_chain() {
    let src = r#"pub fn helper(n: Int) -> Int
  intent "高階操作を使う補助"
  requires none
  ensures none
  effects none
{
  let mut xs = List.new();
  xs.push(n);
  let ys = xs.map(|x| x + 1);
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
    assert!(msg.contains("helper"), "{msg}");
    assert!(msg.contains("main"), "{msg}");
}

#[test]
fn generated_module_stays_self_contained() {
    let (dir, mjs) = built("self_contained", LIST_SRC, "nested");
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
