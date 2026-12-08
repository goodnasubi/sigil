//! Issue #925（P2-4 後続）の試験: 非 UI の入口の境界型（構造体・列挙型・組・`Option`・`Result`・`List<T>`・`Bytes`）を、
//! JS 出力（`--emit js`）と Wasm 出力（`--emit wasm`）の `invoke` で同じ値・同じ失敗の形にする（ADR 0042 決定 1）。
//!
//! 同じソースの同じ入口を両方で作り、同じ引数で `invoke` して、結果の JSON が一致することを比べる。
//! **Node.js の成功は実ブラウザでの動作を意味しない**（ADR 0042 決定 7 の実ブラウザ確認は別）。Node.js が無い環境では失敗する。
use std::path::{Path, PathBuf};
use std::process::Command;

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");

const SRC: &str = r#"module app.main
  targets browser
  trust none

struct Pair {
  a: Int,
  b: String
}

struct Swapped {
  s: String,
  n: Int,
  f: Float,
  ok: Bool
}

enum Shape {
  Circle(Float),
  Rect(Int, Int),
  Named(String, List<Int>),
  Empty
}

enum Tree {
  Leaf,
  Node(Int, Tree, Tree)
}

fn id_pair(p: Pair) -> Pair
  intent "そのまま返す"
  requires none
  ensures none
  effects none
{
  return p;
}

fn swap(p: Pair) -> Swapped
  intent "欄を入れ替えて別の構造体にする"
  requires none
  ensures none
  effects none
{
  return Swapped { s: p.b, n: p.a, f: 1.5, ok: true };
}

fn id_shape(s: Shape) -> Shape
  intent "そのまま返す"
  requires none
  ensures none
  effects none
{
  return s;
}

fn id_tree(t: Tree) -> Tree
  intent "そのまま返す"
  requires none
  ensures none
  effects none
{
  return t;
}

fn id_tuple(t: (Int, String, Bool)) -> (Int, String, Bool)
  intent "そのまま返す"
  requires none
  ensures none
  effects none
{
  return t;
}

fn id_strs(xs: List<String>) -> List<String>
  intent "そのまま返す"
  requires none
  ensures none
  effects none
{
  return xs;
}

fn id_nested(xs: List<List<Int>>) -> List<List<Int>>
  intent "そのまま返す"
  requires none
  ensures none
  effects none
{
  return xs;
}

fn id_pairs(xs: List<Pair>) -> List<Pair>
  intent "そのまま返す"
  requires none
  ensures none
  effects none
{
  return xs;
}

fn id_bytes(b: Bytes) -> Bytes
  intent "そのまま返す"
  requires none
  ensures none
  effects none
{
  return b;
}

fn id_opt(o: Option<String>) -> Option<String>
  intent "そのまま返す"
  requires none
  ensures none
  effects none
{
  return o;
}

struct WithUnit {
  a: Int,
  u: Unit,
  b: String
}

enum UnitArm {
  Nothing(Unit),
  Both(Unit, Int, Unit),
  Plain
}

fn nop() -> Unit
  intent "何もしない"
  requires none
  ensures none
  effects none
{
}

fn unit_res(b: Bool) -> Result<Unit, String>
  intent "Unit を持つ Result"
  requires none
  ensures none
  effects none
{
  if b {
    return Ok(nop());
  }
  return Err("no");
}

fn unit_tuple(u: Unit, x: Int) -> (Unit, Int)
  intent "Unit を含む組"
  requires none
  ensures none
  effects none
{
  return (u, x);
}

fn id_with_unit(w: WithUnit) -> WithUnit
  intent "Unit の欄を持つ構造体をそのまま返す"
  requires none
  ensures none
  effects none
{
  return w;
}

fn id_unit_arm(a: UnitArm) -> UnitArm
  intent "Unit の欄を持つ列挙型をそのまま返す"
  requires none
  ensures none
  effects none
{
  return a;
}

fn id_units(xs: List<Unit>) -> List<Unit>
  intent "Unit の列をそのまま返す"
  requires none
  ensures none
  effects none
{
  return xs;
}

fn clone_units(p: (Unit, Int, String)) -> Int
  intent "Unit を含む組を複製してから読む"
  requires none
  ensures none
  effects none
{
  let q = p.clone();
  let (u, n, s) = q;
  let (u2, n2, s2) = p;
  return n + n2;
}

struct Fail {
  n: Int,
  e: ParseError,
  s: String
}

fn parse(s: String) -> Result<Int, ParseError>
  intent "ParseError を戻り値に出す"
  requires none
  ensures none
  effects none
{
  return s.parse_int();
}

fn perr_res(r: Result<Int, ParseError>) -> Result<Int, ParseError>
  intent "ParseError を持つ Result をそのまま返す"
  requires none
  ensures none
  effects none
{
  return r;
}

fn perr_struct(f: Fail) -> Fail
  intent "ParseError の欄を持つ構造体をそのまま返す"
  requires none
  ensures none
  effects none
{
  return f;
}

fn perr_list(xs: List<ParseError>) -> List<ParseError>
  intent "ParseError の列をそのまま返す"
  requires none
  ensures none
  effects none
{
  return xs;
}

fn perr_pair(p: (ParseError, Int)) -> (ParseError, Int)
  intent "ParseError を含む組をそのまま返す"
  requires none
  ensures none
  effects none
{
  return p;
}

fn perr_only(e: ParseError) -> ParseError
  intent "ParseError そのものを引数と戻り値にする"
  requires none
  ensures none
  effects none
{
  return e;
}

fn some_if(n: Int) -> Option<Int>
  intent "正なら Some"
  requires none
  ensures none
  effects none
{
  if n > 0 {
    return Some(n);
  }
  return None;
}

fn safe_div(a: Int, b: Int) -> Result<Int, String>
  intent "0 で割らない"
  requires none
  ensures none
  effects none
{
  if b == 0 {
    return Err("div");
  }
  return Ok(a / b);
}

fn id_res(r: Result<Pair, List<Int>>) -> Result<Pair, List<Int>>
  intent "そのまま返す"
  requires none
  ensures none
  effects none
{
  return r;
}
"#;

const PRELUDE: &str = r#"
import { readFileSync } from "node:fs";
import { pathToFileURL } from "node:url";
import { resolve } from "node:path";
globalThis.fetch = async (u) => new Response(readFileSync(new URL(u)), { status: 200, headers: { "content-type": "application/wasm" } });
globalThis.J = (v) => JSON.stringify(v, (k, x) => (typeof x === "bigint" ? x.toString() + "n" : x instanceof Uint8Array ? "u8:" + Array.from(x).join(",") : typeof x === "number" && !Number.isFinite(x) ? "num:" + String(x) : Object.is(x, -0) ? "num:-0" : x));
globalThis.imp = (p) => import(pathToFileURL(resolve(p)).href);
globalThis.st = (fields) => ({ fields });
globalThis.en = (tag, ...fields) => ({ tag, fields });
"#;

fn dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sigil_wasmbd925_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("app")).unwrap();
    std::fs::create_dir_all(d.join("js")).unwrap();
    std::fs::create_dir_all(d.join("wasm")).unwrap();
    std::fs::write(d.join("app/main.sigil"), SRC).unwrap();
    std::fs::write(d.join("prelude.mjs"), PRELUDE).unwrap();
    d
}

fn build(d: &Path, emit: &str, func: &str) -> (i32, String) {
    let out = format!("{emit}/{func}.mjs");
    let o = Command::new(SIGIL)
        .current_dir(d)
        .args([
            "build",
            "--emit",
            emit,
            "--root",
            ".",
            "app/main.sigil",
            func,
            "-o",
            &out,
        ])
        .output()
        .unwrap();
    (
        o.status.code().unwrap_or(-1),
        format!(
            "{}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        ),
    )
}

/// `cases` は `[入口名, 引数列の JS 式]`。JS 出力と Wasm 出力の結果を 1 行ずつ返す（`js ...`／`wasm ...`）。
fn compare(d: &Path, cases: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut names: Vec<&str> = cases.iter().map(|c| c.0).collect();
    names.sort();
    names.dedup();
    for n in &names {
        for emit in ["js", "wasm"] {
            let (c, m) = build(d, emit, n);
            assert_eq!(c, 0, "{emit} {n}: {m}");
        }
    }
    let mut script = String::from("import \"./prelude.mjs\";\n");
    for (i, (n, args)) in cases.iter().enumerate() {
        script.push_str(&format!(
            "{{ const j = await imp(\"js/{n}.mjs\"); const w = await (await imp(\"wasm/{n}.mjs\")).load({{}});\n  const a = {args};\n  console.log(\"{i} js \" + J(j.invoke(a, {{}})));\n  console.log(\"{i} wasm \" + J(w.invoke(a)));\n}}\n"
        ));
    }
    std::fs::write(d.join("case.mjs"), script).unwrap();
    let o = Command::new("node")
        .arg("case.mjs")
        .current_dir(d)
        .output()
        .unwrap();
    assert!(
        o.status.success(),
        "node: {}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    let lines: Vec<String> = String::from_utf8_lossy(&o.stdout)
        .lines()
        .map(String::from)
        .collect();
    let mut out = vec![];
    for i in 0..cases.len() {
        let js = lines
            .iter()
            .find_map(|l| l.strip_prefix(&format!("{i} js ")))
            .unwrap()
            .to_string();
        let wasm = lines
            .iter()
            .find_map(|l| l.strip_prefix(&format!("{i} wasm ")))
            .unwrap()
            .to_string();
        out.push((js, wasm));
    }
    out
}

fn same(d: &Path, cases: &[(&str, &str)]) -> Vec<String> {
    let r = compare(d, cases);
    for (i, (js, wasm)) in r.iter().enumerate() {
        assert_eq!(js, wasm, "{} {}", cases[i].0, cases[i].1);
    }
    r.into_iter().map(|x| x.0).collect()
}

#[test]
fn structs_enums_tuples_match_js() {
    let d = dir("agg");
    let r = same(
        &d,
        &[
            ("id_pair", r#"[st([5n, "héllo 世界"])]"#),
            ("id_pair", r#"[st([-9223372036854775808n, ""])]"#),
            ("swap", r#"[st([7n, "x"])]"#),
            ("id_shape", r#"[en(0, 2.5)]"#),
            ("id_shape", r#"[en(1, 3n, -4n)]"#),
            ("id_shape", r#"[en(2, "名", [1n, 2n, 3n])]"#),
            ("id_shape", r#"[en(3)]"#),
            ("id_tuple", r#"[[1n, "t", true]]"#),
            (
                "id_tree",
                r#"[en(1, 1n, en(1, 2n, en(0), en(0)), en(1, 3n, en(0), en(0)))]"#,
            ),
        ],
    );
    assert!(
        r[2].contains("\"fields\":[\"x\",\"7n\",1.5,true]"),
        "{}",
        r[2]
    );
    assert!(r[0].contains("héllo 世界"), "{}", r[0]);
}

#[test]
fn lists_bytes_option_result_match_js() {
    let d = dir("coll");
    let r = same(
        &d,
        &[
            ("id_strs", r#"[["a", "", "世界"]]"#),
            ("id_strs", r#"[[]]"#),
            ("id_nested", r#"[[[1n, 2n], [], [3n]]]"#),
            ("id_pairs", r#"[[st([1n, "a"]), st([2n, "b"])]]"#),
            ("id_bytes", r#"[new Uint8Array([0, 1, 255])]"#),
            ("id_bytes", r#"[new Uint8Array(0)]"#),
            ("id_opt", r#"[en(0, "s")]"#),
            ("id_opt", r#"[en(1)]"#),
            ("some_if", r#"[5n]"#),
            ("some_if", r#"[-5n]"#),
            ("safe_div", r#"[9n, 2n]"#),
            ("safe_div", r#"[9n, 0n]"#),
            ("id_res", r#"[en(0, st([1n, "ok"]))]"#),
            ("id_res", r#"[en(1, [4n, 5n])]"#),
        ],
    );
    assert!(r[3].contains("\"fields\""), "{}", r[3]);
}

#[test]
fn argument_validation_matches_js_messages() {
    let d = dir("bad");
    let r = same(
        &d,
        &[
            ("id_pair", r#"[{ fields: [1n] }]"#),
            ("id_pair", r#"[st(["x", "y"])]"#),
            ("id_pair", r#"[5]"#),
            ("id_shape", r#"[en(9)]"#),
            ("id_shape", r#"[en(1, 3n)]"#),
            ("id_shape", r#"[{ tag: 0 }]"#),
            ("id_tuple", r#"[[1n, "t"]]"#),
            ("id_strs", r#"[["a", 1]]"#),
            ("id_strs", r#"["a"]"#),
            ("id_bytes", r#"[[1, 2]]"#),
            ("id_opt", r#"[en(0, "\ud800")]"#),
            (
                "id_strs",
                r#"[(() => { const a = []; a.push(a); return a; })()]"#,
            ),
        ],
    );
    for (i, x) in r.iter().enumerate() {
        assert!(x.contains("\"kind\":\"entry\""), "{i}: {x}");
    }
}

#[test]
fn stops_and_repeated_calls_keep_values_intact() {
    let d = dir("stop");
    same(
        &d,
        &[
            ("safe_div", r#"[9223372036854775807n, 1n]"#),
            ("safe_div", r#"[-9223372036854775808n, -1n]"#),
        ],
    );
    // 同じ生成物を続けて呼んでも（呼び出しごとに新しいインスタンス）、前の値は残らない。
    let (c, m) = build(&d, "wasm", "id_shape");
    assert_eq!(c, 0, "{m}");
    let script = r#"import "./prelude.mjs";
const w = await (await imp("wasm/id_shape.mjs")).load({});
for (let i = 0; i < 50; i++) {
  const big = en(2, "n" + i, Array.from({ length: 2000 }, (_, k) => BigInt(k + i)));
  const r = w.invoke([big]);
  if (!r.ok || r.value.fields[1].length !== 2000 || r.value.fields[1][1999] !== BigInt(1999 + i)) throw new Error("mismatch " + i);
}
console.log("ok");
"#;
    std::fs::write(d.join("case2.mjs"), script).unwrap();
    let o = Command::new("node")
        .arg("case2.mjs")
        .current_dir(&d)
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&o.stdout).trim(),
        "ok",
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
}

#[test]
fn unsupported_boundary_types_are_rejected_before_writing() {
    let d = dir("rej");
    std::fs::write(
        d.join("app/main.sigil"),
        r#"module app.main
  targets browser
  trust none

fn borrowed(x: &Int) -> Int
  intent "借用の引数は両出力とも境界に出せない"
  requires none
  ensures none
  effects none
{
  return x;
}

fn takes_fn(f: fn(Int) -> Int) -> Int
  intent "関数値は境界に出せない"
  requires none
  ensures none
  effects of(f)
{
  return f(1);
}
"#,
    )
    .unwrap();
    // 借用の引数は JS 出力も受けない（Issue #930 の確認。差分ではない）。
    let (c, m) = build(&d, "js", "borrowed");
    assert_eq!(c, 1, "js borrowed: {m}");
    for f in ["takes_fn", "borrowed"] {
        let (c, m) = build(&d, "wasm", f);
        assert_eq!(c, 1, "{f}: {m}");
        assert!(
            m.contains("wasm") && m.contains("JS へは切り替えない"),
            "{m}"
        );
        assert!(!d.join(format!("wasm/{f}.mjs")).exists());
        assert!(!d.join(format!("wasm/{f}.wasm")).exists());
    }
}

#[test]
fn unit_inside_aggregates_matches_js() {
    let d = dir("unit");
    let r = same(
        &d,
        &[
            ("unit_res", r#"[true]"#),
            ("unit_res", r#"[false]"#),
            ("unit_tuple", r#"[null, 4n]"#),
            ("id_with_unit", r#"[st([1n, null, "s"])]"#),
            ("id_unit_arm", r#"[en(0, null)]"#),
            ("id_unit_arm", r#"[en(1, null, 7n, null)]"#),
            ("id_unit_arm", r#"[en(2)]"#),
            ("id_units", r#"[[null, null, null]]"#),
            ("id_units", r#"[[]]"#),
            ("clone_units", r#"[[null, 5n, "x"]]"#),
        ],
    );
    assert_eq!(r[0], r#"{"ok":true,"value":{"tag":0,"fields":[null]}}"#);
    assert_eq!(r[2], r#"{"ok":true,"value":[null,"4n"]}"#);
    assert_eq!(r[9], r#"{"ok":true,"value":"10n"}"#);
}

/// Issue #929: getter／Proxy で読みのたびに値が変わる入力でも、検査した値だけを線形メモリへ書く（検査と書き込みの二重読みをしない）。
#[test]
fn getter_and_proxy_inputs_are_read_once() {
    let d = dir("getter");
    for (emit, n) in [
        ("js", "id_pair"),
        ("wasm", "id_pair"),
        ("js", "id_shape"),
        ("wasm", "id_shape"),
        ("js", "id_strs"),
        ("wasm", "id_strs"),
    ] {
        let (c, m) = build(&d, emit, n);
        assert_eq!(c, 0, "{emit} {n}: {m}");
    }
    let script = r#"import "./prelude.mjs";
const R = (f) => { try { return J(f()); } catch (e) { return "throw " + String(e && e.message); } };
const both = async (n, mk) => {
  const j = await imp("js/" + n + ".mjs");
  const w = await (await imp("wasm/" + n + ".mjs")).load({});
  return [R(() => j.invoke(mk(), {})), R(() => w.invoke(mk()))];
};
const out = {};
// 1) String 欄の getter が 1 回目は文字列、以後は数値: どちらの出力も 1 回目の文字列で受理する。
out.str = await both("id_pair", () => { let n = 0; const f = [3n]; Object.defineProperty(f, 1, { get() { return n++ === 0 ? "first" : 42; } }); return [{ fields: f }]; });
// 2) 列挙型の tag が常に範囲外: どちらも入口の失敗（kind: entry）。
out.tagbad = await both("id_shape", () => [{ get tag() { return 99; }, fields: [] }]);
// 3) 列挙型の tag が 2 回目以降だけ範囲外: Wasm は内部失敗にならず、検査した値（1 回目の tag）で成功するか入口の失敗になる。
out.tagflip = await both("id_shape", () => { let n = 0; return [{ get tag() { return n++ === 0 ? 3 : 99; }, fields: [] }]; });
// 4) getter が例外を投げる: どちらも入口の失敗（kind: entry）に丸める。
out.thrown = await both("id_pair", () => [{ get fields() { throw new Error("boom"); } }]);
// 5) List の要素が読みのたびに違う文字列: 1 つの読みの値だけが入る。
out.elem = await both("id_strs", () => { let n = 0; const a = ["x"]; Object.defineProperty(a, 0, { get() { return "v" + n++; } }); return [a]; });
for (const k of Object.keys(out)) { console.log(k + " js " + out[k][0]); console.log(k + " wasm " + out[k][1]); }
"#;
    std::fs::write(d.join("getter.mjs"), script).unwrap();
    let o = Command::new("node")
        .arg("getter.mjs")
        .current_dir(&d)
        .output()
        .unwrap();
    assert!(
        o.status.success(),
        "node: {}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    let out = String::from_utf8_lossy(&o.stdout).to_string();
    let pair = |k: &str| {
        let get = |side: &str| {
            out.lines()
                .find_map(|l| l.strip_prefix(&format!("{k} {side} ")))
                .unwrap_or_else(|| panic!("{k} {side}: {out}"))
                .to_string()
        };
        (get("js"), get("wasm"))
    };
    for k in ["str", "tagbad", "thrown"] {
        let (j, w) = pair(k);
        assert_eq!(j, w, "{k}");
    }
    let (_, w) = pair("str");
    assert!(w.contains("\"first\""), "{w}");
    let (_, w) = pair("tagbad");
    assert!(w.contains("\"kind\":\"entry\""), "{w}");
    let (_, w) = pair("thrown");
    assert!(w.contains("\"kind\":\"entry\""), "{w}");
    let (_, w) = pair("tagflip");
    assert!(!w.contains("\"kind\":\"internal\""), "{w}");
    let (_, w) = pair("elem");
    assert!(w.contains("\"ok\":true") && w.contains("\"v0\""), "{w}");
}

/// Issue #937: JS 出力の入口の検査（`conv(…, 0)`）は、host の値の `tag`・`fields`・`length` を各 1 回だけ読む（Proxy で読み回数を数える。
/// Wasm 出力側の Issue #929 と同型）。構造体・列挙型・組・List のそれぞれで、検査した値だけが使われる。
#[test]
fn js_entry_check_reads_each_property_once() {
    let d = dir("reads");
    for n in ["id_pair", "id_shape", "id_tuple", "id_strs"] {
        let (c, m) = build(&d, "js", n);
        assert_eq!(c, 0, "{n}: {m}");
    }
    let script = r#"import "./prelude.mjs";
const reads = {};
const spy = (name, o) => new Proxy(o, {
  get(t, k, r) {
    if (k === "tag" || k === "fields" || k === "length") reads[name + "." + String(k)] = (reads[name + "." + String(k)] ?? 0) + 1;
    return Reflect.get(t, k, r);
  },
});
const run = async (n, v) => {
  for (const k of Object.keys(reads)) delete reads[k];
  const j = await imp("js/" + n + ".mjs");
  const r = j.invoke([v], {});
  console.log(n + " ok=" + r.ok + " reads=" + JSON.stringify(Object.keys(reads).sort().map((k) => k + ":" + reads[k])));
};
await run("id_pair", spy("o", { fields: spy("f", [3n, "s"]) }));
await run("id_shape", spy("o", { tag: 1, fields: spy("f", [2n, 3n]) }));
await run("id_tuple", spy("t", [4n, "s", true]));
await run("id_strs", spy("l", ["a", "b"]));
"#;
    std::fs::write(d.join("reads.mjs"), script).unwrap();
    let o = Command::new("node")
        .arg("reads.mjs")
        .current_dir(&d)
        .output()
        .unwrap();
    assert!(
        o.status.success(),
        "node: {}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    let out = String::from_utf8_lossy(&o.stdout).to_string();
    let line = |n: &str| {
        out.lines()
            .find(|l| l.starts_with(&format!("{n} ")))
            .unwrap_or_else(|| panic!("{n}: {out}"))
            .to_string()
    };
    assert_eq!(
        line("id_pair"),
        r#"id_pair ok=true reads=["f.length:1","o.fields:1"]"#
    );
    assert_eq!(
        line("id_shape"),
        r#"id_shape ok=true reads=["f.length:1","o.fields:1","o.tag:1"]"#
    );
    assert_eq!(line("id_tuple"), r#"id_tuple ok=true reads=["t.length:1"]"#);
    assert_eq!(line("id_strs"), r#"id_strs ok=true reads=["l.length:1"]"#);
}

/// Issue #930: `ParseError` を入口の引数・戻り値に出せる。値の表現は JS 出力と同じ `null`（中身を持たない）。
#[test]
fn parse_error_matches_js() {
    let d = dir("perr");
    let r = same(
        &d,
        &[
            ("parse", r#"["42"]"#),
            ("parse", r#"["x"]"#),
            ("parse", r#"[""]"#),
            ("perr_res", r#"[en(0, 7n)]"#),
            ("perr_res", r#"[en(1, null)]"#),
            ("perr_struct", r#"[st([3n, null, "s"])]"#),
            ("perr_list", r#"[[null, null]]"#),
            ("perr_list", r#"[[]]"#),
            ("perr_pair", r#"[[null, 9n]]"#),
            ("perr_only", r#"[null]"#),
        ],
    );
    assert_eq!(r[0], r#"{"ok":true,"value":{"tag":0,"fields":["42n"]}}"#);
    assert_eq!(r[1], r#"{"ok":true,"value":{"tag":1,"fields":[null]}}"#);
    assert_eq!(r[9], r#"{"ok":true,"value":null}"#);
    // null 以外は入口の失敗（JS 出力と同じ文言）。
    let bad = same(
        &d,
        &[
            ("perr_only", r#"[0]"#),
            ("perr_res", r#"[en(1, "e")]"#),
            ("perr_list", r#"[[null, 1n]]"#),
        ],
    );
    for x in bad {
        assert!(
            x.contains("\"kind\":\"entry\"") && x.contains("ParseError"),
            "{x}"
        );
    }
}
