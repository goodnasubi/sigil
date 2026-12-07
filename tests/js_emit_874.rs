//! P2-1 段 6（Issue #874、ADR 0039）: JavaScript 出力の契約・篩型の実行時検査と破棄トレースの試験。
//!
//! - 同じソース・入口・引数を SIR 評価器（`trace_drops` 有効）と生成した `.mjs`（`--trace-drops`）で実行し、
//!   値・停止（種類・関数・位置・`during`）・`console.log` の記録・破棄の列の完全一致を比較する。
//!   対象は契約 `requires`／`ensures`／`result`／`old(e)`（契約式の中の停止を含む）、篩型への変換
//!   （`T.check`）と標準操作の前提（空の `List.min`）、正常復帰・分岐・ループ・`?`・異常停止・部分移動・
//!   `match`・消費する受け手・`move` クロージャ・再帰する集成値の破棄列。
//! - 入口の引数の篩型条件は入口を実行する前に検査し、不正は `failure.kind=entry` で拒否する
//!   （直接・`List`／構造体の欄／`Option` の中）。戻り値の篩型は基底型の表現で渡す。
//! - `--trace-drops` 生成物だけが `host.traceDrop` を要求する。欠落・非関数・例外・Promise・再入は
//!   `failure.kind=host` になり、通常の生成物は `traceDrop` を要求しない。
//! - 段 6 の対応集合外（契約式の中の集成値の比較・未対応の標準操作、入口の借用／関数値、集成値の比較）は
//!   生成前に拒否され、出力ファイルは作られず、既存の出力も上書きされない。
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
    let d = std::env::temp_dir().join(format!("sigil_js874_{tag}_{}", std::process::id()));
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

fn built(tag: &str, src: &str, func: &str, trace: bool) -> (PathBuf, PathBuf) {
    let dir = base(tag);
    write_main(&dir, src);
    let mjs = dir.join("out.mjs");
    let b = build_js(&dir, func, &mjs, trace);
    assert!(
        b.status.success(),
        "{tag}: {}",
        String::from_utf8_lossy(&b.stderr)
    );
    (dir, mjs)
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
fn contracts_requires_ensures_old() {
    let src = format!(
        r#"{PROBE}
fn inc(x: Int) -> Int
  intent "1 増やす"
  requires x >= 0
  ensures result == old(x) + 1
  effects none
{{
  return x + 1;
}}

pub fn main(x: Int) -> Int
  intent "契約の入口"
  requires x >= -10
  ensures result >= 0
  effects console
{{
  let p = Probe {{ id: x }};
  console.log(&p.id);
  if x < 0 {{
    return inc(x);
  }}
  return inc(x);
}}
"#
    );
    // x < 0 は inc の requires 違反（cleanup で Probe が破棄される）。x >= 0 は正常。
    compare("contracts", &src, "main", "I", &ints(&[-1, 0, 5]));
}

#[test]
fn ensures_violation_and_old_stop() {
    let src = format!(
        r#"{PROBE}
fn step(x: Int) -> Int
  intent "増えるはず"
  requires none
  ensures result > old(x)
  effects none
{{
  if x > 0 {{
    return x + 1;
  }}
  return x;
}}

pub fn main(x: Int) -> Int
  intent "ensures 違反"
  requires none
  ensures none
  effects console
{{
  let p = Probe {{ id: x }};
  console.log(&p.id);
  return step(x);
}}
"#
    );
    compare("ensures", &src, "main", "I", &ints(&[3, 0, -2]));

    // 契約式の中の停止は during を保つ（requires の中の除算、old の中の除算）。
    let src = r#"
pub fn main(x: Int) -> Int
  intent "契約式の中の停止"
  requires 100 / x > 1
  ensures result == old(100 / x)
  effects none
{
  return 100 / x;
}
"#;
    let got = compare("during", src, "main", "I", &ints(&[4, 0, 200]));
    assert!(got[1].contains("DivisionByZero"), "{got:?}");
    assert!(got[1].contains("Requires"), "{got:?}");
}

#[test]
fn refined_conversion_and_std_precondition() {
    let src = format!(
        r#"{PROBE}
pub type Port = Int where 1 <= self && self <= 65535;

pub fn main(x: Int) -> Int
  intent "篩型変換と標準前提"
  requires none
  ensures none
  effects console
{{
  let p = Probe {{ id: x }};
  match Port.check(x) {{
    Some(port) => {{ console.log(&port); }}
    None => {{ console.log(&-1); }}
  }}
  let mut xs = List.new();
  if x > 0 {{
    xs.push(x);
    xs.push(x + 10);
  }}
  return xs.min();
}}
"#
    );
    // x <= 0 は空の List.min の前提違反（StdRequiresViolated）で、Probe の破棄を通る。
    let got = compare("refined_std", &src, "main", "I", &ints(&[80, 0, 70000]));
    assert!(got[1].contains("StdRequiresViolated"), "{got:?}");
}

#[test]
fn entry_refined_direct_and_return() {
    let src = r#"
pub type Port = Int where 1 <= self && self <= 65535;

pub fn main(p: Port) -> Port
  intent "入口の篩型"
  requires none
  ensures none
  effects console
{
  console.log(&p);
  return p;
}
"#;
    // 正常な引数は評価器と一致する（戻り値の篩型は基底型の表現で渡る）。
    compare("entry_port_ok", src, "main", "I", &ints(&[1, 65535]));
    // 不正な引数は入口を実行する前に entry で拒否され、ログも破棄も出ない。
    let (dir, mjs) = built("entry_port_ng", src, "main", true);
    let got = run_js_many(
        &dir,
        &mjs,
        "trace",
        "I",
        &[vec!["i:0".into()], vec!["i:65536".into()]],
    );
    for (logs, drops, res) in &got {
        assert_eq!(res, "fail=entry");
        assert!(logs.is_empty() && drops.is_empty(), "{logs:?} {drops:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn entry_refined_nested() {
    // List<Port> の中身も入口で検査する。
    let src = r#"
pub type Port = Int where 1 <= self && self <= 65535;

pub fn main(xs: List<Port>) -> Int
  intent "入れ子の篩型"
  requires none
  ensures none
  effects console
{
  console.log(&xs.len());
  return xs.len();
}
"#;
    compare(
        "entry_list_port_ok",
        src,
        "main",
        "I",
        &[vec![Arg::List(vec![i(80), i(443)])]],
    );
    let (dir, mjs) = built("entry_list_port_ng", src, "main", true);
    let got = run_js_many(&dir, &mjs, "trace", "I", &[vec!["raw:[80n, 0n]".into()]]);
    assert_eq!(got[0].2, "fail=entry");
    assert!(got[0].0.is_empty());
    let _ = std::fs::remove_dir_all(&dir);

    // 構造体の欄・Option の中の篩型も入口で検査する（評価器は構造体引数を渡せないため JS 側だけ）。
    let src = r#"
pub type Port = Int where 1 <= self && self <= 65535;

pub struct Server {
  port: Port,
  backup: Option<Port>,
}

pub fn main(s: Server) -> Int
  intent "欄の篩型"
  requires none
  ensures none
  effects console
{
  console.log(&s.port);
  return s.port;
}
"#;
    let (dir, mjs) = built("entry_struct_port", src, "main", true);
    let got = run_js_many(
        &dir,
        &mjs,
        "trace",
        "I",
        &[
            vec!["raw:({fields:[80n,{tag:0,fields:[443n]}]})".into()],
            vec!["raw:({fields:[0n,{tag:1,fields:[]}]})".into()],
            vec!["raw:({fields:[80n,{tag:0,fields:[70000n]}]})".into()],
        ],
    );
    assert_eq!(got[0].2, "ok=80");
    assert_eq!(got[1].2, "fail=entry");
    assert_eq!(got[2].2, "fail=entry");
    assert!(got[1].0.is_empty() && got[2].0.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn entry_refined_tuple_generic_struct_base() {
    // 組・総称型の型引数・構造体を基底とする篩型も入口で検査する。
    let src = r#"
pub type Port = Int where 1 <= self && self <= 65535;

pub struct Box<T> {
  value: T,
}

pub fn main(pair: (Box<Port>, Int)) -> Int
  intent "組と総称の篩型"
  requires none
  ensures none
  effects console
{
  let (boxed, n) = pair;
  console.log(&boxed.value);
  return boxed.value + n;
}
"#;
    let (dir, mjs) = built("entry_tuple_generic", src, "main", true);
    let got = run_js_many(
        &dir,
        &mjs,
        "trace",
        "I",
        &[
            vec!["raw:[{fields:[80n]},1n]".into()],
            vec!["raw:[{fields:[0n]},1n]".into()],
        ],
    );
    assert_eq!(got[0].2, "ok=81");
    assert_eq!(got[1].2, "fail=entry");
    let _ = std::fs::remove_dir_all(&dir);

    let src = format!(
        r#"{PROBE}
pub type Positive = Probe where self.id > 0;

pub fn main(p: Positive) -> Int
  intent "構造体基底の篩型"
  requires none
  ensures none
  effects console
{{
  console.log(&p.id);
  return p.id;
}}
"#
    );
    let (dir, mjs) = built("entry_struct_base", &src, "main", true);
    let got = run_js_many(
        &dir,
        &mjs,
        "trace",
        "I",
        &[
            vec!["raw:({fields:[3n]})".into()],
            vec!["raw:({fields:[-3n]})".into()],
        ],
    );
    assert_eq!(got[0].2, "ok=3");
    // 入口検査の影写しは破棄を記録せず、入口の値そのものは通常どおり 1 回だけ記録される。
    assert_eq!(got[0].1, vec!["Probe { id: 3 }".to_string()]);
    assert_eq!(got[1].2, "fail=entry");
    assert!(got[1].0.is_empty() && got[1].1.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn drop_sequences_scopes_and_stops() {
    // 正常復帰・分岐・ループ・異常停止（ゼロ除算）の破棄列。
    let src = format!(
        r#"{PROBE}
pub fn main(x: Int) -> Int
  intent "破棄列"
  requires none
  ensures none
  effects console
{{
  let a = Probe {{ id: 1 }};
  let mut i = 0;
  let mut total = 0;
  while i < x {{
    let p = Probe {{ id: i }};
    total = total + p.id;
    i = i + 1;
  }}
  if x > 2 {{
    let b = Probe {{ id: 2 }};
    total = total + b.id;
  }} else {{
    let c = Probe {{ id: 3 }};
    total = total + c.id;
  }}
  console.log(&total);
  return total / (x - 2) + a.id;
}}
"#
    );
    compare("drops_scopes", &src, "main", "I", &ints(&[0, 1, 3, 5, 2]));
}

#[test]
fn drop_sequences_try_match_partial_move() {
    // `?` の早期復帰、match での移動、部分移動。
    let src = format!(
        r#"{PROBE}
struct Outer {{
  inner: Probe,
  id: Int,
}}

enum Wrap {{
  One(Probe),
  Num(Int),
}}

fn may(x: Int) -> Result<Int, String>
  intent "失敗しうる"
  requires none
  ensures none
  effects none
{{
  let p = Probe {{ id: x }};
  if x < 0 {{
    return Err("neg");
  }}
  return Ok(p.id);
}}

fn run(x: Int) -> Result<Int, String>
  intent "? を使う"
  requires none
  ensures none
  effects none
{{
  let q = Probe {{ id: 9 }};
  let v = may(x)?;
  return Ok(v + q.id);
}}

pub fn main(x: Int) -> Int
  intent "破棄列 2"
  requires none
  ensures none
  effects console
{{
  let o = Outer {{ inner: Probe {{ id: 7 }}, id: 8 }};
  let inner = o.inner;
  let w = match x > 0 {{ true => Wrap.One(Probe {{ id: x }}), false => Wrap.Num(x) }};
  let got = match w {{
    Wrap.One(p) => p.id,
    Wrap.Num(n) => n,
  }};
  let r = match run(x) {{
    Ok(v) => v,
    Err(e) => -1,
  }};
  console.log(&got);
  return inner.id + o.id + got + r;
}}
"#
    );
    compare("drops_try", &src, "main", "I", &ints(&[4, -3, 0]));
}

#[test]
fn drop_sequences_consuming_closure_recursive() {
    // 消費する受け手（Option.unwrap_or と所有権を取る関数）、move クロージャ、再帰する集成値。
    let src = format!(
        r#"{PROBE}
enum Tree {{
  Leaf(Probe),
  Node(List<Tree>),
}}

fn close(p: Probe) -> Int
  intent "消費する"
  requires none
  ensures none
  effects none
{{
  return p.id;
}}

pub fn main(x: Int) -> Int
  intent "破棄列 3"
  requires none
  ensures none
  effects console
{{
  let opt = match x > 0 {{ true => Some(Probe {{ id: x }}), false => None }};
  let taken = opt.unwrap_or(Probe {{ id: -1 }});
  let captured = Probe {{ id: 10 }};
  let f = move |y| y + captured.id;
  let mut kids = List.new();
  kids.push(Tree.Leaf(Probe {{ id: 1 }}));
  kids.push(Tree.Leaf(Probe {{ id: 2 }}));
  let tree = Tree.Node(kids);
  let via = match tree {{
    Tree.Leaf(p) => p.id,
    Tree.Node(ts) => ts.len(),
  }};
  console.log(&via);
  return close(taken) + f(1) + via;
}}
"#
    );
    compare("drops_consume", &src, "main", "I", &ints(&[5, -5]));
}

#[test]
fn drop_sequences_overwrite_clone_return() {
    // 代入の上書き（古い値の破棄）、clone、戻り値の破棄、影写し（List.get の借用）は記録しない。
    let src = format!(
        r#"{PROBE}
pub fn main(x: Int) -> Probe
  intent "破棄列 4"
  requires none
  ensures none
  effects console
{{
  let mut p = Probe {{ id: 1 }};
  p = Probe {{ id: 2 }};
  let q = p.clone();
  let mut xs = List.new();
  xs.push(Probe {{ id: 3 }});
  xs.push(Probe {{ id: 4 }});
  match xs.get(0) {{
    Some(r) => {{ console.log(&r.id); }}
    None => {{ console.log(&-1); }}
  }}
  console.log(&(p.id + q.id + x));
  return Probe {{ id: x }};
}}
"#
    );
    compare(
        "drops_overwrite",
        &src,
        "main",
        "St('Probe',['id',I])",
        &ints(&[6]),
    );
}

#[test]
fn drop_sequences_hof() {
    // 高階操作: map の結果の列、move クロージャの環境、停止時の途中結果。
    let src = format!(
        r#"{PROBE}
pub fn main(x: Int) -> Int
  intent "高階操作の破棄"
  requires none
  ensures none
  effects console
{{
  let base = Probe {{ id: 100 }};
  let mut xs = List.new();
  xs.push(1);
  xs.push(2);
  xs.push(x);
  let ys = xs.map(move |v| Probe {{ id: v + base.id }});
  console.log(&ys.len());
  return ys.len();
}}
"#
    );
    compare("drops_hof", &src, "main", "I", &ints(&[3]));
}

#[test]
fn trace_drop_host_failures() {
    let src = format!(
        r#"{PROBE}
pub fn main(x: Int) -> Int
  intent "ホスト失敗"
  requires none
  ensures none
  effects console
{{
  let p = Probe {{ id: x }};
  console.log(&p.id);
  return x;
}}
"#
    );
    let (dir, mjs) = built("host_fail", &src, "main", true);
    for mode in [
        "notrace",
        "badtrace",
        "throwtrace",
        "promisetrace",
        "reenter",
    ] {
        let got = run_js_many(&dir, &mjs, mode, "I", &[vec!["i:5".into()]]);
        assert_eq!(got[0].2, "fail=host", "{mode}");
    }
    let _ = std::fs::remove_dir_all(&dir);

    // 言語上の停止が先に立っている場合、cleanup 中の traceDrop の例外で停止を上書きしない。
    let src = format!(
        r#"{PROBE}
fn boom(x: Int) -> Int
  intent "止まる"
  requires x > 0
  ensures none
  effects none
{{
  return x;
}}

pub fn main(x: Int) -> Int
  intent "停止が先"
  requires none
  ensures none
  effects console
{{
  let p = Probe {{ id: x }};
  console.log(&p.id);
  return boom(x);
}}
"#
    );
    let (dir, mjs) = built("host_fail_stop", &src, "main", true);
    let got = run_js_many(&dir, &mjs, "throwtrace", "I", &[vec!["i:-1".into()]]);
    assert!(
        got[0].2.starts_with("fail=stop:RequiresViolated:boom:"),
        "{got:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn unsupported_rejected_before_output() {
    // 契約式の中の集成値の比較（依存閉包に契約式を含む）。
    let src = format!(
        r#"{PROBE}
pub fn main(x: Int) -> Int
  intent "契約内の未対応"
  requires none
  ensures Probe {{ id: result }} == Probe {{ id: x }}
  effects none
{{
  return x;
}}
"#
    );
    reject("reject_contract_agg", &src, "main");

    // 契約式の中の未対応の標準操作。
    let src = r#"
pub fn main(x: Float) -> Int
  intent "契約内の未対応 2"
  requires x.to_bits() > 0
  ensures none
  effects none
{
  return 1;
}
"#;
    reject("reject_contract_builtin", src, "main");

    // 篩型の条件の中の未対応（入口の篩型で check 関数が閉包に入る）。
    let src = format!(
        r#"{PROBE}
pub type Weird = Int where Probe {{ id: self }} == Probe {{ id: 1 }};

pub fn main(x: Weird) -> Int
  intent "篩型条件の未対応"
  requires none
  ensures none
  effects none
{{
  return x;
}}
"#
    );
    reject("reject_refined_cond", &src, "main");

    // 入口の引数の借用・関数値、集成値の比較は従来どおり拒否する。
    let src = format!(
        r#"{PROBE}
pub fn main(p: &Probe) -> Int
  intent "入口の借用"
  requires none
  ensures none
  effects none
{{
  return p.id;
}}
"#
    );
    reject("reject_entry_ref", &src, "main");

    let src = format!(
        r#"{PROBE}
pub fn main(x: Int) -> Bool
  intent "集成値の比較"
  requires none
  ensures none
  effects none
{{
  return Probe {{ id: x }} == Probe {{ id: 1 }};
}}
"#
    );
    reject("reject_agg_cmp", &src, "main");
}
