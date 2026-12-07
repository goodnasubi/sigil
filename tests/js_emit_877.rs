//! P2-1 段 7（Issue #877、ADR 0039）: JavaScript 出力の借用一般形と集成値の比較演算の試験。
//!
//! - 同じソース・入口・引数を SIR 評価器（`trace_drops` 有効）と生成した `.mjs`（`--trace-drops`）で実行し、
//!   値・停止（種類・関数・位置・`during`）・`console.log` の記録・破棄の列の完全一致を比較する。
//!   対象は `&mut` 引数・戻り値・再借用、集成値への借用、借用経由の欄アクセス・`match`・メソッド呼び出し、
//!   クロージャによる外側の変数の更新、組・構造体・列挙型・`Option`／`Result`・`List`・`Bytes` の
//!   `==`／`!=`（浮動小数の NaN を含む）と型検査が許す順序比較（`Bytes`・借用）。
//! - PR #876 レビュー指摘1（別モジュールの同名型の入口検査）と指摘2（高階操作の停止時の破棄、
//!   `min_by`／`max_by` の鍵の破棄、`ok_or`／`Result.ok` の破棄引数、クロージャ複写の共有環境）の回帰を含む。
//! - 段 7 の対応集合外（入口の借用、未対応の標準操作）は生成前に拒否され、出力ファイルは作られず、
//!   既存の出力も上書きされない。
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
    let d = std::env::temp_dir().join(format!("sigil_js877_{tag}_{}", std::process::id()));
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
fn mut_borrow_params_return_and_reborrow() {
    let src = format!(
        r#"{PROBE}
pub struct Pt {{
  x: Int,
  y: Int,
}}

fn bump(n: &mut Int)
  intent "1 増やす"
  requires none
  ensures none
  effects none
{{
  n = n + 1;
}}

fn pick_mut(p: &mut Pt) -> &mut Pt
  intent "そのまま返す"
  requires none
  ensures none
  effects none
{{
  return p;
}}

fn read(n: &Int) -> Int
  intent "読む"
  requires none
  ensures none
  effects none
{{
  return n;
}}

pub fn main(x: Int) -> Int
  intent "排他借用の一般形"
  requires none
  ensures none
  effects console
{{
  let probe = Probe {{ id: x }};
  console.log(&probe.id);
  let mut a = x;
  bump(&mut a);
  let mut p = Pt {{ x: a, y: x }};
  let m = pick_mut(&mut p);
  m.x = m.x + 10;
  bump(&mut m.y);
  console.log(&read(&a));
  console.log(&p.x);
  return p.x + p.y + a;
}}
"#
    );
    compare("mut_borrow", &src, "main", "I", &ints(&[0, 5, -3]));
}

#[test]
fn shared_borrow_aggregate_match_method_and_closure_update() {
    let src = format!(
        r#"{PROBE}
pub struct Pt {{
  x: Int,
}}

impl Pt {{
  fn get(self: &Pt) -> Int
    intent "欄を読む"
    requires none
    ensures none
    effects none
  {{
    return self.x;
  }}
  fn set(self: &mut Pt, v: Int)
    intent "欄を書く"
    requires none
    ensures none
    effects none
  {{
    self.x = v;
  }}
}}

fn pick(p: &Pt) -> &Pt
  intent "そのまま返す"
  requires none
  ensures none
  effects none
{{
  return p;
}}


pub fn main(x: Int) -> Int
  intent "共有借用と捕捉の更新"
  requires none
  ensures none
  effects console
{{
  let probe = Probe {{ id: x }};
  console.log(&probe.id);
  let mut p = Pt {{ x: x }};
  p.set(x + 1);
  let q = pick(&p);
  console.log(&q.x);
  console.log(&q.get());
  let o = Some(p.x);
  match &o {{
    Some(v) => {{ console.log(&v); }}
    None => {{ console.log(&0); }}
  }}
  let mut nums = List.new();
  nums.push(p.x);
  match nums.get_mut(0) {{
    Some(v) => {{ v = v + 100; }}
    None => {{ console.log(&0); }}
  }}
  match nums.get(0) {{ Some(v) => {{ console.log(&v); }} None => {{ console.log(&0); }} }}
  let mut total = 0;
  let mut xs = List.new();
  xs.push(1);
  xs.push(2);
  xs.push(3);
  let ys = xs.map(|v| {{ total = total + v; return v * 2; }});
  console.log(&total);
  return p.x + total + ys.len();
}}
"#
    );
    compare("shared_borrow", &src, "main", "I", &ints(&[0, 5]));
}

#[test]
fn aggregate_equality() {
    let src = format!(
        r#"{PROBE}
pub struct Pt {{
  x: Int,
  f: Float,
  s: String,
}}

pub enum En {{
  A(Int),
  B,
}}

fn mk_ok(x: Int) -> Result<Int, String>
  intent "Ok を作る"
  requires none
  ensures none
  effects none
{{
  return Ok(x);
}}

pub fn main(x: Int) -> Int
  intent "集成値の等しさ"
  requires none
  ensures none
  effects console
{{
  let probe = Probe {{ id: x }};
  console.log(&probe.id);
  let mut score = 0;
  let nan = 0.0 / 0.0;
  if (Pt {{ x: x, f: 1.5, s: "a" }}) == (Pt {{ x: x, f: 1.5, s: "a" }}) {{ score = score + 1; }}
  if (Pt {{ x: x, f: nan, s: "a" }}) == (Pt {{ x: x, f: nan, s: "a" }}) {{ score = score + 2; }}
  if (Pt {{ x: x, f: nan, s: "a" }}) != (Pt {{ x: x, f: nan, s: "a" }}) {{ score = score + 4; }}
  if (x, "a", true) == (x, "a", true) {{ score = score + 8; }}
  if En.A(x) == En.A(x) {{ score = score + 16; }}
  if En.A(x) != En.B {{ score = score + 32; }}
  if Some(x) == Some(x) {{ score = score + 64; }}
  let r1 = mk_ok(x);
  let r2 = mk_ok(x);
  if r1 == r2 {{ score = score + 128; }}
  let mut xs = List.new();
  xs.push(x);
  xs.push(2);
  let mut ys = List.new();
  ys.push(x);
  ys.push(2);
  if xs == ys {{ score = score + 256; }}
  ys.push(3);
  if xs != ys {{ score = score + 512; }}
  let b1 = "ab".as_bytes();
  let b2 = "ab".as_bytes();
  if b1 == b2 {{ score = score + 1024; }}
  if b1 != "ac".as_bytes() {{ score = score + 2048; }}
  console.log(&score);
  return score;
}}
"#
    );
    let got = compare("agg_eq", &src, "main", "I", &ints(&[0, 7]));
    // NaN の欄を持つ構造体同士は等しくない（+2 は付かず +4 が付く）。
    assert!(got.iter().all(|v| v == "ok 4093"), "{got:?}");
}

#[test]
fn order_comparison_borrows() {
    let src = r#"
pub fn main(x: Int) -> Int
  intent "順序比較"
  requires none
  ensures none
  effects console
{
  let mut score = 0;
  let a = x;
  let b = x + 1;
  if a < b { score = score + 16; }
  console.log(&score);
  return score;
}
"#;
    compare("order_cmp", src, "main", "I", &ints(&[0, 3]));

    // 借用同士の比較（&Int・&String・&Pt）。
    let src = r#"
pub struct Pt {
  x: Int,
}

fn lt_pt(a: &Pt, b: &Pt) -> Bool
  intent "借用の等しさ"
  requires none
  ensures none
  effects none
{
  return a == b;
}

fn lt_int(a: &Int, b: &Int) -> Bool
  intent "借用の大小"
  requires none
  ensures none
  effects none
{
  return a < b;
}

fn lt_str(a: &String, b: &String) -> Bool
  intent "借用の大小"
  requires none
  ensures none
  effects none
{
  return a <= b;
}

pub fn main(x: Int) -> Int
  intent "借用の比較"
  requires none
  ensures none
  effects console
{
  let mut score = 0;
  let p = Pt { x: x };
  let q = Pt { x: x };
  if lt_pt(&p, &q) { score = score + 1; }
  if lt_int(&x, &(x + 1)) { score = score + 2; }
  if lt_str(&"a", &"b") { score = score + 4; }
  console.log(&score);
  return score;
}
"#;
    compare("borrow_cmp", src, "main", "I", &ints(&[0, 3]));
}

#[test]
fn contract_aggregate_equality() {
    let src = format!(
        r#"{PROBE}
pub fn main(x: Int) -> Int
  intent "契約内の集成値比較"
  requires none
  ensures Probe {{ id: result }} == Probe {{ id: x }}
  effects console
{{
  console.log(&x);
  return x;
}}
"#
    );
    compare("contract_agg_eq", &src, "main", "I", &ints(&[0, 3]));
}

#[test]
fn same_name_types_in_other_modules_entry_check() {
    // 別モジュールの同名の篩型・構造体があっても、入口検査は正しい宣言に当たる。
    let dir = base("same_name");
    std::fs::write(
        dir.join("app/a.sigil"),
        "module app.a\n  targets browser\n  trust none\n\npub type Port = Int where 1 <= self && self <= 10;\n\npub struct Wrap {\n  p: Port,\n}\n\npub fn fa(n: Int) -> Int\n  intent \"x\"\n  requires none\n  ensures none\n  effects none\n{\n  return n;\n}\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("app/b.sigil"),
        "module app.b\n  targets browser\n  trust none\n\npub type Port = Int where 100 <= self && self <= 200;\n\npub struct Wrap {\n  p: Port,\n}\n",
    )
    .unwrap();
    write_main(
        &dir,
        "use app.a.fa;\nuse app.b.Wrap;\n\npub fn main(w: Wrap) -> Int\n  intent \"同名型の入口検査\"\n  requires none\n  ensures none\n  effects console\n{\n  console.log(&w.p);\n  return fa(w.p);\n}\n",
    );
    let mjs = dir.join("out.mjs");
    let b = build_js(&dir, "main", &mjs, true);
    assert!(
        b.status.success(),
        "生成に失敗: {}",
        String::from_utf8_lossy(&b.stderr)
    );
    // app.b.Port（100..=200）が正で、app.a.Port（1..=10）ではない。
    let got = run_js_many(
        &dir,
        &mjs,
        "trace",
        "I",
        &[
            vec!["raw:({fields:[5n]})".into()],
            vec!["raw:({fields:[150n]})".into()],
            vec!["raw:({fields:[250n]})".into()],
        ],
    );
    assert_eq!(got[0].2, "fail=entry", "{got:?}");
    assert_eq!(js_norm(&got[1].2), "ok 150", "{got:?}");
    assert_eq!(got[2].2, "fail=entry", "{got:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn hof_drop_paths() {
    // map の途中停止時の破棄（要素・結果の途中・捕捉）。
    let src = format!(
        r#"{PROBE}
pub fn main(x: Int) -> Int
  intent "map の途中停止"
  requires none
  ensures none
  effects console
{{
  let probe = Probe {{ id: x }};
  console.log(&probe.id);
  let mut xs = List.new();
  xs.push(Probe {{ id: 1 }});
  xs.push(Probe {{ id: 2 }});
  xs.push(Probe {{ id: 3 }});
  let ys = xs.map(|p| {{ console.log(&p.id); return 6 / (p.id - x); }});
  return ys.len();
}}
"#
    );
    compare("map_stop_drop", &src, "main", "I", &ints(&[2, 9]));

    // min_by／max_by の鍵の破棄と要素の破棄。
    let src = format!(
        r#"{PROBE}
pub fn main(x: Int) -> Int
  intent "鍵の破棄"
  requires none
  ensures none
  effects console
{{
  let probe = Probe {{ id: x }};
  console.log(&probe.id);
  let mut xs = List.new();
  xs.push(Probe {{ id: 3 }});
  xs.push(Probe {{ id: 1 }});
  xs.push(Probe {{ id: 2 }});
  let mut total = 0;
  match xs.min_by(|p| to_float(p.id)) {{
    Some(p) => {{ total = total + p.id; }}
    None => {{ total = total + 100; }}
  }}
  match xs.max_by(|p| to_float(p.id)) {{
    Some(p) => {{ total = total + p.id; }}
    None => {{ total = total + 100; }}
  }}
  console.log(&total);
  return total;
}}
"#
    );
    compare("minmax_key_drop", &src, "main", "I", &ints(&[0]));

    // ok_or／Result.ok の破棄引数（使われない側の構造体）。
    let src = format!(
        r#"{PROBE}
fn mk_ok_probe(x: Int) -> Result<Int, Probe>
  intent "Ok を作る"
  requires none
  ensures none
  effects none
{{
  return Ok(x);
}}

pub fn main(x: Int) -> Int
  intent "破棄引数"
  requires none
  ensures none
  effects console
{{
  let probe = Probe {{ id: x }};
  console.log(&probe.id);
  let mut total = 0;
  let o1 = Some(x);
  match o1.ok_or(Probe {{ id: 11 }}) {{
    Ok(v) => {{ total = total + v; }}
    Err(e) => {{ total = total + e.id; }}
  }}
  let o2 = None;
  match o2.ok_or(Probe {{ id: 12 }}) {{
    Ok(v) => {{ total = total + v; }}
    Err(e) => {{ total = total + e.id; }}
  }}
  let r1 = mk_ok_probe(x);
  match r1.ok() {{
    Some(v) => {{ total = total + v; }}
    None => {{ total = total + 100; }}
  }}
  let r2 = Err(Probe {{ id: 13 }});
  match r2.ok() {{
    Some(v) => {{ total = total + v; }}
    None => {{ total = total + 100; }}
  }}
  console.log(&total);
  return total;
}}
"#
    );
    compare("ok_or_drop", &src, "main", "I", &ints(&[5]));

    // 同じクロージャを複写して共有環境の参照数が 2 以上になる場合。
    let src = format!(
        r#"{PROBE}
fn apply(f: fn(Int) -> Int, v: Int) -> Int
  intent "関数値を呼ぶ"
  requires none
  ensures none
  effects of(f)
{{
  return f(v);
}}

pub fn main(x: Int) -> Int
  intent "クロージャの複写"
  requires none
  ensures none
  effects console
{{
  let cap = Probe {{ id: x }};
  let f = move |v| v + cap.id;
  console.log(&apply(f, 1));
  console.log(&apply(f, 2));
  return apply(f, 3) + f(4);
}}
"#
    );
    compare("closure_copy_env", &src, "main", "I", &ints(&[10]));
}

#[test]
fn unsupported_rejected_before_output() {
    // 入口の引数の借用は従来どおり拒否する。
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

    // 入口の戻り値の借用も拒否する。
    let src = format!(
        r#"{PROBE}
pub fn main(x: Int) -> &Probe
  intent "入口の戻り値の借用"
  requires none
  ensures none
  effects none
{{
  let p = Probe {{ id: x }};
  return &p;
}}
"#
    );
    reject("reject_entry_ret_ref", &src, "main");

    // 未対応の標準操作は生成前に拒否する。
    let src = r#"
pub fn main(x: Float) -> Int
  intent "未対応の標準操作"
  requires x.to_bits() > 0
  ensures none
  effects none
{
  return 1;
}
"#;
    reject("reject_builtin", src, "main");
}
