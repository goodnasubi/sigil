//! Issue #880（PR #878 レビュー P2 任意 4 件の堅牢化）の試験。
//!
//! - 参照捕捉（非 `move` クロージャが外側の変数を更新する）の判定を、lowering が作る一時の局所（`_t`）が
//!   ちょうど 1 回 `Rvalue::Ref` で代入されている形だけに絞った（利用者の借用の束縛・再代入される局所を取り違えない）。
//!   参照捕捉の複数・ループ・借用の束縛の捕捉を、SIR 評価器と生成した `.mjs` で比べる。
//! - 型のパスに対応する宣言が決められない（末尾が一致する宣言が 2 件以上）ときは、黙って入口の検査を外さず、
//!   生成前に拒否する（`decl_find` の単体試験は `src/codegen/js.rs`）。
//! - `eqv` が未知の型記述子に当たったとき `false` ではなく `InternalError` を投げる（生成物の本文で確かめる）。
//! - 順序比較・集成値の等価比較の境界と、段 7 の対応集合の外の拒否の負例。
//!
//! 実行環境の記録: 生成した ES module の実行には Node.js（`node`）を使う。**Node.js の成功はブラウザ対応を
//! 意味しない**（ADR 0039 決定 6）。Node.js が無い環境ではこの試験は失敗する（黙って読み飛ばさない）。

use sigil::exec::{Arg, Options, RunError};
use sigil::shared_text::fmt_float;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");

/// 生成物を import して `invoke` を呼ぶ検証用の入口。結果の値は型の仕様（`spec`）で文字列にする。
/// 引数は `i:<10進>`・`s:<UTF-8 の 16 進>`・`b:true`・`u`・`raw:<JS 式>`。
/// mode は `trace`（log と traceDrop を記録）・`plain`（log だけ）・`notrace`・`badtrace`・
/// `throwtrace`・`promisetrace`・`reenter`。
const DRIVER: &str = r#"
import { pathToFileURL } from "node:url";
import { readFileSync } from "node:fs";
const [mjs, casesFile] = process.argv.slice(2);
const mod = await import(pathToFileURL(mjs).href);
const hex = (s) => Buffer.from(s, "utf8").toString("hex");
const bits = (x) => { const b = Buffer.alloc(8); b.writeDoubleBE(x); return b.toString("hex"); };
const decode = (a) => {
  if (a.startsWith("i:")) return BigInt(a.slice(2));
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
  const drops = [];
  const host = { log: (t) => { logs.push(t); } };
  if (c.mode === "trace") host.traceDrop = (t) => { drops.push(t); };
  else if (c.mode === "badtrace") host.traceDrop = 1;
  else if (c.mode === "throwtrace") host.traceDrop = () => { throw new Error("trace boom"); };
  else if (c.mode === "promisetrace") host.traceDrop = () => Promise.resolve();
  else if (c.mode === "reenter") host.traceDrop = () => { mod.invoke(c.args.map(decode), host); };
  const spec = eval(c.spec);
  const r = mod.invoke(c.args.map(decode), host);
  out.push("logs=" + logs.map(hex).join(","));
  out.push("drops=" + drops.map(hex).join(","));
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
    let d = std::env::temp_dir().join(format!("sigil_js880_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("app")).unwrap();
    std::fs::write(d.join("driver.mjs"), DRIVER).unwrap();
    d
}

fn write_main(dir: &Path, src: &str) {
    let module = format!("module app.main\n  targets browser\n  trust none\n\n{src}");
    std::fs::write(dir.join("app/main.sigil"), module).unwrap();
}

fn build_js(dir: &Path, func: &str, out: &Path, trace: bool) -> Output {
    let mut cmd = Command::new(SIGIL);
    cmd.current_dir(dir).args(["build", "--emit", "js"]);
    if trace {
        cmd.arg("--trace-drops");
    }
    cmd.args(["--root", "."])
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

/// JS 側の結果の並び: 各ケースの (ログ, 破棄の列, 結果の正規形)。
fn run_js_many(
    dir: &Path,
    mjs: &Path,
    mode: &str,
    spec: &str,
    cases: &[Vec<String>],
) -> Vec<(Vec<String>, Vec<String>, String)> {
    let json = cases
        .iter()
        .map(|a| {
            let args: Vec<String> = a.iter().map(|x| format!("{x:?}")).collect();
            format!(
                "{{\"mode\":{mode:?},\"spec\":{spec:?},\"args\":[{}]}}",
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
    assert_eq!(lines.len(), cases.len() * 3, "{out}");
    lines
        .chunks(3)
        .map(|c| {
            let parse = |l: &str, pre: &str| {
                let v = l.strip_prefix(pre).unwrap();
                if v.is_empty() {
                    vec![]
                } else {
                    v.split(',').map(unhex).collect()
                }
            };
            (
                parse(c[0], "logs="),
                parse(c[1], "drops="),
                c[2].to_string(),
            )
        })
        .collect()
}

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

fn js_norm(res: &str) -> String {
    if let Some(v) = res.strip_prefix("ok=") {
        format!("ok {}", resolve_marks(v))
    } else if let Some(f) = res.strip_prefix("fail=stop:") {
        let p: Vec<&str> = f.split(':').collect();
        format!("stop {} {} {} {}", p[0], p[1], p[2], p[3])
    } else {
        res.to_string()
    }
}

/// 評価器側の正規形: (出力, 値または停止, 破棄の列)。
fn eval_norm(dir: &Path, func: &str, args: &[Arg]) -> (String, String, Vec<String>) {
    let entry = dir.join("app/main.sigil");
    let opts = Options {
        trace_drops: true,
        ..Options::captured()
    };
    match sigil::ir_eval::run_project_with(dir, &entry, func, args, &opts) {
        Ok(o) => (o.output, format!("ok {}", o.value), o.drops),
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
                f.drops.into_vec(),
            ),
            e => panic!("評価器が停止以外で失敗: {e}"),
        },
    }
}

fn js_arg(a: &Arg) -> String {
    match a {
        Arg::Int(n) => format!("i:{n}"),
        Arg::Str(s) => format!("s:{}", hex(s)),
        Arg::Bool(b) => format!("b:{b}"),
        Arg::List(xs) => {
            let inner: Vec<String> = xs
                .iter()
                .map(|x| match x {
                    Arg::Int(n) => format!("{n}n"),
                    other => panic!("{other:?}"),
                })
                .collect();
            format!("raw:[{}]", inner.join(","))
        }
        other => panic!("{other:?}"),
    }
}

/// 同じ入口・引数を評価器と生成 JS（トレース有り・無しの両方）で実行して一致を確かめる。
fn compare(tag: &str, src: &str, func: &str, spec: &str, cases: &[Vec<Arg>]) -> Vec<String> {
    let dir = base(tag);
    write_main(&dir, src);
    let mjs = dir.join("out.mjs");
    let b = build_js(&dir, func, &mjs, true);
    assert!(
        b.status.success(),
        "{tag}: 生成に失敗: {}",
        String::from_utf8_lossy(&b.stderr)
    );
    let plain = dir.join("plain.mjs");
    let b = build_js(&dir, func, &plain, false);
    assert!(
        b.status.success(),
        "{tag}: 通常生成に失敗: {}",
        String::from_utf8_lossy(&b.stderr)
    );
    let js_cases: Vec<Vec<String>> = cases
        .iter()
        .map(|a| a.iter().map(js_arg).collect())
        .collect();
    let got = run_js_many(&dir, &mjs, "trace", spec, &js_cases);
    // 通常の生成物は traceDrop を要求しない（host に無くても同じ結果になる）。
    let got_plain = run_js_many(&dir, &plain, "plain", spec, &js_cases);
    let mut all = vec![];
    for (idx, a) in cases.iter().enumerate() {
        let (wl, wv, wd) = eval_norm(&dir, func, a);
        let (gl, gd, gr) = &got[idx];
        let joined: String = gl.iter().map(|l| format!("{l}\n")).collect();
        assert_eq!(joined, wl, "{tag}: 引数 {a:?} の console.log");
        assert_eq!(js_norm(gr), wv, "{tag}: 引数 {a:?} の値・停止");
        assert_eq!(*gd, wd, "{tag}: 引数 {a:?} の破棄の列");
        let (pl, pd, pr) = &got_plain[idx];
        assert_eq!(pl, gl, "{tag}: 引数 {a:?} の通常生成物のログ");
        assert!(pd.is_empty(), "{tag}: 通常生成物が traceDrop を呼んだ");
        assert_eq!(js_norm(pr), wv, "{tag}: 引数 {a:?} の通常生成物の値・停止");
        all.push(wv);
    }
    let _ = std::fs::remove_dir_all(&dir);
    all
}

fn i(n: i64) -> Arg {
    Arg::Int(n)
}

fn ints(xs: &[i64]) -> Vec<Vec<Arg>> {
    xs.iter().map(|&n| vec![i(n)]).collect()
}

fn reject(tag: &str, src: &str, func: &str) -> String {
    let dir = base(tag);
    write_main(&dir, src);
    let out = dir.join("out.mjs");
    let before = "// 既存の出力\n";
    std::fs::write(&out, before).unwrap();
    let b = build_js(&dir, func, &out, true);
    let msg = String::from_utf8_lossy(&b.stderr).into_owned();
    assert_eq!(b.status.code(), Some(1), "{tag}: {msg}");
    assert_eq!(
        std::fs::read_to_string(&out).unwrap(),
        before,
        "{tag}: 既存の出力を上書きした"
    );
    let fresh = dir.join("fresh.mjs");
    assert_eq!(build_js(&dir, func, &fresh, false).status.code(), Some(1));
    assert!(!fresh.exists(), "{tag}: 部分的な出力を残した");
    let _ = std::fs::remove_dir_all(&dir);
    msg
}

const PROBE: &str = r#"
pub struct Probe {
  id: Int,
}
"#;

#[test]
fn reference_capture_shapes_match_evaluator() {
    let src = r#"
pub fn cap_write(n: Int) -> Int
  intent "引数位置のクロージャが外側の変数を更新する"
  requires none
  ensures none
  effects none
{
  let mut xs = List.new();
  xs.push(n);
  xs.push(n + 1);
  let mut total = 0;
  let ys = xs.map(|e| { total = total + e; return e; });
  return total + ys.len();
}

pub fn cap_two(n: Int) -> Int
  intent "同じ変数を 2 つのクロージャが参照捕捉する"
  requires none
  ensures none
  effects none
{
  let mut xs = List.new();
  xs.push(n);
  let mut total = 0;
  let a = xs.map(|e| { total = total + e; return e; });
  let b = xs.map(|e| { total = total + e * 10; return e; });
  return total + a.len() + b.len();
}

pub fn cap_loop(n: Int) -> Int
  intent "ループの中で作るクロージャの参照捕捉"
  requires none
  ensures none
  effects none
{
  let mut xs = List.new();
  xs.push(1);
  let mut total = 0;
  let mut i = 0;
  while i < n {
    let ys = xs.map(|e| { total = total + e + i; return e; });
    i = i + 1;
  }
  return total;
}

pub fn cap_borrow(n: Int) -> Int
  intent "借用の束縛を非 move クロージャが捕捉する（参照捕捉の欄にしない）"
  requires none
  ensures none
  effects none
{
  let mut xs = List.new();
  xs.push(n);
  let mut zs = List.new();
  zs.push(1);
  zs.push(2);
  match xs.get(0) {
    Some(r) => {
      let ys = zs.map(|e| e + r);
      return ys.sum();
    }
    None => { }
  }
  return 0;
}
"#;
    for f in ["cap_write", "cap_two", "cap_loop", "cap_borrow"] {
        compare(f, src, f, "I", &ints(&[0, 1, 3, -2]));
    }
}

#[test]
fn eqv_does_not_treat_unknown_descriptors_as_unequal() {
    let src = r#"
pub fn main(x: Int) -> Bool
  intent "集成値の等価比較（eqv を使う）"
  requires none
  ensures none
  effects none
{
  let a = (x, x + 1);
  let b = (x, x + 1);
  return a == b;
}
"#;
    compare("eqv_ok", src, "main", "B", &ints(&[0, 5]));
    let dir = base("eqv_text");
    write_main(&dir, src);
    let mjs = dir.join("out.mjs");
    let b = build_js(&dir, "main", &mjs, false);
    assert!(b.status.success(), "{}", String::from_utf8_lossy(&b.stderr));
    let js = std::fs::read_to_string(&mjs).unwrap();
    let body = js.split("function eqv(").nth(1).expect("eqv がある");
    let body = body.split("\nfunction ").next().unwrap();
    assert!(
        body.contains("throw new InternalError(\"eqv: 未知の型記述子"),
        "未知の型記述子は InternalError: {body}"
    );
    assert!(
        !body.contains("default:\n        return false"),
        "未知の型記述子を false で通さない"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn order_comparison_boundaries() {
    let src = r#"
fn lt_str(a: &String, b: &String) -> Bool
  intent "借用の String の順序比較"
  requires none
  ensures none
  effects none
{
  return a < b;
}

fn le_str(a: &String, b: &String) -> Bool
  intent "借用の String の順序比較（以下）"
  requires none
  ensures none
  effects none
{
  return a <= b;
}

pub fn main(x: Int) -> Int
  intent "String の順序比較の境界（空・接頭辞・同一・長さ違い・サロゲート対）"
  requires none
  ensures none
  effects none
{
  let e = "";
  let a = "a";
  let ab = "ab";
  let hi = "\u{1F600}";
  let bmp = "\u{FF5E}";
  let mut score = 0;
  if lt_str(&e, &a) { score = score + 1; }
  if lt_str(&a, &e) { score = score + 2; }
  if lt_str(&a, &ab) { score = score + 4; }
  if le_str(&a, &a) { score = score + 8; }
  if lt_str(&a, &a) { score = score + 16; }
  if lt_str(&bmp, &hi) { score = score + 32; }
  if lt_str(&hi, &bmp) { score = score + 64; }
  return score + x;
}
"#;
    compare("order_bounds", src, "main", "I", &ints(&[0, 1]));
}

#[test]
fn unsupported_forms_stay_rejected_before_output() {
    // 入口の引数の借用（共有借用）も、出力を作らずに拒否する。
    let src = format!(
        r#"{PROBE}
pub fn main(p: &Probe, q: &Probe) -> Bool
  intent "入口の共有借用 2 つ"
  requires none
  ensures none
  effects none
{{
  return p.id < q.id;
}}
"#
    );
    reject("reject_two_refs", &src, "main");
    // 未対応の標準操作を使う契約（`requires`）。
    let src = r#"
pub fn main(x: Float) -> Int
  intent "未対応の標準操作を契約で使う"
  requires x.to_bits() >= 0
  ensures none
  effects none
{
  return 1;
}
"#;
    reject("reject_contract_builtin", src, "main");
}
