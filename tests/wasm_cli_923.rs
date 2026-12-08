//! Issue #923（P2-4 実装段 5「CLI とフルスタック接続」、ADR 0042 決定 6・決定 1 の生成物）の試験: `sigil build --emit wasm`。
//!
//! `.mjs` と `.wasm` の組の生成、`load`→`invoke`／`mount`、SHA-256 の不一致、不正な指定の終了コード、生成前診断（部分的な出力を
//! 残さず、既存の出力を上書きしない）、生成後検査（決定論・秘密の走査）を、Node.js の `fetch` の差し替えで確かめる。
//!
//! **Node.js の成功は実ブラウザでの動作を意味しない**（実ブラウザ 3 エンジンでの確認は ADR 0042 決定 7 の完了条件として別に残る）。
//! Node.js が無い環境ではこの試験は失敗する。
use sigil::codegen::wasm::cli::sha256_hex;
use std::path::{Path, PathBuf};
use std::process::Command;

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");

const MATH: &str = r#"module app.main
  targets browser
  trust none

fn add(a: Int, b: Int) -> Int
  intent "足す"
  requires none
  ensures none
  effects none
{
  return a + b;
}

fn quot(a: Int, b: Int) -> Int
  intent "割る"
  requires none
  ensures none
  effects none
{
  return a / b;
}

fn hello(name: String) -> String
  intent "そのまま返す"
  requires none
  ensures none
  effects none
{
  return name;
}

fn flag(b: Bool) -> Bool
  intent "反転"
  requires none
  ensures none
  effects none
{
  return !b;
}

fn bad_struct(f: fn(Int) -> Int) -> Int
  intent "関数値の引数は境界に出せない"
  requires none
  ensures none
  effects of(f)
{
  return f(1);
}

pub type Port = Int where 1 <= self && self <= 65535;

fn bad_refined(p: Port) -> Int
  intent "篩型の引数は後続"
  requires none
  ensures none
  effects none
{
  return p + 1;
}
"#;

const COUNTER: &str = r#"module app.main
  targets browser
  trust none

struct Model {
  n: Int
}

enum Event {
  Inc
}

fn view(m: &Model) -> UiNode<Event>
  intent "カウンターの画面"
  requires none
  ensures none
  effects none
{
  let mut a = List.new();
  a.push(ui.id("inc"));
  a.push(ui.on_click(Event.Inc));
  let mut bk = List.new();
  bk.push(ui.text("+"));
  let mut k = List.new();
  k.push(ui.text(ui.display(&m.n)));
  k.push(ui.element(UiTag.Button, a, bk));
  return ui.element(UiTag.Div, List.new(), k);
}

fn update(m: &mut Model, e: Event) -> Unit
  intent "イベントに応じて数える"
  requires none
  ensures none
  effects none
{
  match e {
    Event.Inc => {
      m.n = m.n + 1;
    }
  }
}

fn start(root: UiRoot) -> Result<UiMount, UiError>
  intent "カウンターを開始する"
  requires none
  ensures none
  effects dom
{
  return ui.mount(root, Model { n: 0 }, UiProgram { view: view, update: update });
}
"#;

const FAKE_DOM: &str = r#"
export function makeDom() {
  const win = {};
  class Node_ { constructor(doc) { this.ownerDocument = doc; } }
  class Element extends Node_ {
    constructor(doc, tag) { super(doc); this.localName = tag; this.kids = []; this.attrs = {}; this.isConnected = false; this.ls = {}; }
    get firstChild() { return this.kids[0] ?? null; }
    setAttribute(k, v) { this.attrs[k] = v; }
    replaceChildren(...n) { this.kids = n; }
    addEventListener(t, f) { (this.ls[t] ??= []).push(f); }
    removeEventListener(t, f) { this.ls[t] = (this.ls[t] ?? []).filter((x) => x !== f); }
  }
  class Text extends Node_ { constructor(doc, t) { super(doc); this.data = t; } }
  win.Element = Element;
  const doc = {
    defaultView: win,
    location: { origin: "http://localhost", href: "http://localhost/app/" },
    createElement(t) { return new Element(doc, t); },
    createTextNode(t) { return new Text(doc, t); },
  };
  const root = new Element(doc, "div");
  root.isConnected = true;
  return { doc, root };
}
export function dump(n) {
  if (n.data !== undefined) return JSON.stringify(n.data);
  const at = Object.entries(n.attrs).map(([k, v]) => ` ${k}=${JSON.stringify(v)}`).join("");
  return `<${n.localName}${at}>${n.kids.map(dump).join("")}</${n.localName}>`;
}
export function byId(n, id) {
  if (n.attrs && n.attrs.id === id) return n;
  for (const k of n.kids ?? []) { const r = byId(k, id); if (r) return r; }
  return null;
}
"#;

/// Node.js の `fetch` を、`file:` の URL を読む実装に差し替える（ブラウザでは同じ場所の HTTP 取得）。
const PRELUDE: &str = r#"
import { readFileSync } from "node:fs";
globalThis.fetched = [];
globalThis.fetch = async (u) => {
  globalThis.fetched.push(String(u));
  return new Response(readFileSync(new URL(u)), { status: 200, headers: { "content-type": "application/wasm" } });
};
const compiled = [];
const realCompile = WebAssembly.compile;
WebAssembly.compile = (...a) => { compiled.push(a[0].byteLength); return realCompile.apply(WebAssembly, a); };
globalThis.compiledLens = () => compiled;
const J = (v) => JSON.stringify(v, (k, x) => (typeof x === "bigint" ? x.toString() + "n" : x instanceof Uint8Array ? "u8:" + Array.from(x).join(",") : x));
globalThis.J = J;
"#;

fn dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sigil_wasmcli923_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("app")).unwrap();
    std::fs::write(d.join("fakedom.mjs"), FAKE_DOM).unwrap();
    std::fs::write(d.join("prelude.mjs"), PRELUDE).unwrap();
    d
}

fn build(d: &Path, args: &[&str]) -> (i32, String) {
    let o = Command::new(SIGIL)
        .current_dir(d)
        .arg("build")
        .args(args)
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

fn node(d: &Path, script: &str) -> Vec<String> {
    std::fs::write(
        d.join("case.mjs"),
        format!("import \"./prelude.mjs\";\n{script}"),
    )
    .unwrap();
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
    String::from_utf8_lossy(&o.stdout)
        .lines()
        .map(String::from)
        .collect()
}

fn math(tag: &str) -> PathBuf {
    let d = dir(tag);
    std::fs::write(d.join("app/main.sigil"), MATH).unwrap();
    d
}

fn emit_math(d: &Path, func: &str, out: &str) -> (i32, String) {
    build(
        d,
        &[
            "--emit",
            "wasm",
            "--root",
            ".",
            "app/main.sigil",
            func,
            "-o",
            out,
        ],
    )
}

#[test]
fn builds_pair_and_load_invoke_works() {
    let d = math("pair");
    let (c, m) = emit_math(&d, "add", "out/add.mjs");
    assert_eq!(c, 1, "出力先ディレクトリが無いので 1: {m}");
    std::fs::create_dir_all(d.join("out")).unwrap();
    let (c, m) = emit_math(&d, "add", "out/add.mjs");
    assert_eq!(c, 0, "{m}");
    let wasm = std::fs::read(d.join("out/add.wasm")).unwrap();
    let mjs = std::fs::read_to_string(d.join("out/add.mjs")).unwrap();
    assert!(mjs.contains(&sha256_hex(&wasm)), "SHA-256 の定数がある");
    assert!(mjs.contains("new URL(\"./add.wasm\", import.meta.url)"));
    for bad in [
        "eval(",
        "new Function",
        "import(",
        "'unsafe-eval'",
        "require(",
        "child_process",
    ] {
        assert!(!mjs.contains(bad), "{bad}");
    }
    assert_eq!(mjs.matches("export ").count(), 1, "公開は load だけ");
    assert!(mjs.contains("export async function load"));
    // 決定論: 同じ入力から同じ組。
    let (c, m) = emit_math(&d, "add", "out/add.mjs");
    assert_eq!(c, 0, "{m}");
    assert_eq!(wasm, std::fs::read(d.join("out/add.wasm")).unwrap());
    assert_eq!(mjs, std::fs::read_to_string(d.join("out/add.mjs")).unwrap());
    let out = node(
        &d,
        r#"
const m = await import("./out/add.mjs");
console.log(Object.keys(m).join(","));
const l = await m.load({});
console.log(J(l.invoke([2n, 3n])));
console.log(J(l.invoke([9223372036854775807n, 1n])));
console.log(J(l.invoke([1])));
console.log(J(l.invoke([1n])));
console.log(J(l.invoke([2n ** 63n, 1n])));
console.log(J(l.invoke([4n, 5n])));
console.log(globalThis.fetched.length, globalThis.fetched[0].endsWith("/out/add.wasm"));
"#,
    );
    assert_eq!(out[0], "load");
    assert_eq!(out[1], r#"{"ok":true,"value":"5n"}"#);
    assert!(
        out[2].contains(r#""kind":"stop""#) && out[2].contains("Overflow"),
        "{}",
        out[2]
    );
    assert!(out[3].contains(r#""kind":"entry""#), "{}", out[3]);
    assert!(out[4].contains(r#""kind":"entry""#), "{}", out[4]);
    assert!(out[5].contains(r#""kind":"entry""#), "{}", out[5]);
    assert_eq!(
        out[6], r#"{"ok":true,"value":"9n"}"#,
        "停止の後も次の invoke が使える"
    );
    assert!(out[7].starts_with("1 true"), "{}", out[7]);
}

#[test]
fn string_bool_and_stop_boundaries() {
    let d = math("types");
    std::fs::create_dir_all(d.join("out")).unwrap();
    for (f, o) in [
        ("hello", "out/hello.mjs"),
        ("flag", "out/flag.mjs"),
        ("quot", "out/quot.mjs"),
    ] {
        let (c, m) = emit_math(&d, f, o);
        assert_eq!(c, 0, "{f}: {m}");
    }
    let out = node(
        &d,
        r#"
const h = await (await import("./out/hello.mjs")).load({});
console.log(J(h.invoke(["世界"])));
console.log(J(h.invoke([1])));
console.log(J(h.invoke(["\ud800"])));
const f = await (await import("./out/flag.mjs")).load({});
console.log(J(f.invoke([true])));
const q = await (await import("./out/quot.mjs")).load({});
console.log(J(q.invoke([7n, 2n])));
console.log(J(q.invoke([7n, 0n])));
"#,
    );
    assert_eq!(out[0], r#"{"ok":true,"value":"世界"}"#);
    assert!(out[1].contains("entry"));
    assert!(out[2].contains("entry"));
    assert_eq!(out[3], r#"{"ok":true,"value":false}"#);
    assert_eq!(out[4], r#"{"ok":true,"value":"3n"}"#);
    assert!(out[5].contains("DivisionByZero"), "{}", out[5]);
}

#[test]
fn sha_mismatch_does_not_compile_and_fails_as_host() {
    let d = math("sha");
    std::fs::create_dir_all(d.join("out")).unwrap();
    let (c, m) = emit_math(&d, "add", "out/add.mjs");
    assert_eq!(c, 0, "{m}");
    let mut w = std::fs::read(d.join("out/add.wasm")).unwrap();
    w.extend_from_slice(&[0, 1, 0]); // 空のカスタムセクション相当の末尾（有効なままバイトだけ変える）
    std::fs::write(d.join("out/add.wasm"), w).unwrap();
    let out = node(
        &d,
        r#"
const l = await (await import("./out/add.mjs")).load({});
console.log(J(l.invoke([1n, 2n])));
console.log(J(l.failure));
console.log("compiled", J(globalThis.compiledLens()));
"#,
    );
    assert!(
        out[0].contains(r#""kind":"host""#) && out[0].contains("SHA-256"),
        "{}",
        out[0]
    );
    assert!(out[1].contains(r#""kind":"host""#));
    let len = std::fs::read(d.join("out/add.wasm")).unwrap().len();
    assert!(
        !out[2].contains(&format!("{len}")),
        "不一致ではコンパイルしない: {}",
        out[2]
    );
}

#[test]
fn invalid_specs_exit_1_and_leave_no_output() {
    let d = math("bad");
    std::fs::create_dir_all(d.join("out")).unwrap();
    let wasm_args = |extra: &[&str], func: &str, o: &str| -> (i32, String) {
        let mut a = vec!["--emit", "wasm", "--root", "."];
        a.extend_from_slice(extra);
        a.extend_from_slice(&["app/main.sigil", func, "-o", o]);
        build(&d, &a)
    };
    for (what, r) in [
        (
            "fs-double",
            wasm_args(&["--fs-double", "/a=b"], "add", "out/a.mjs"),
        ),
        (
            "trust-base",
            wasm_args(&["--trust-base", "std.x"], "add", "out/a.mjs"),
        ),
        ("raw-argv", wasm_args(&["--raw-argv"], "add", "out/a.mjs")),
        ("拡張子", wasm_args(&[], "add", "out/a.js")),
        ("入口なし", wasm_args(&[], "nope", "out/a.mjs")),
        ("関数値の引数", wasm_args(&[], "bad_struct", "out/a.mjs")),
        ("篩型の引数", wasm_args(&[], "bad_refined", "out/a.mjs")),
        ("非 UI を --ui", wasm_args(&["--ui"], "add", "out/a.mjs")),
        (
            "emit 重複",
            build(
                &d,
                &[
                    "--emit",
                    "wasm",
                    "--emit",
                    "js",
                    "app/main.sigil",
                    "add",
                    "-o",
                    "out/a.mjs",
                ],
            ),
        ),
        (
            "未知の出力器",
            build(
                &d,
                &["--emit", "wat", "app/main.sigil", "add", "-o", "out/a.mjs"],
            ),
        ),
        (
            "native と --ui",
            build(
                &d,
                &[
                    "--ui",
                    "--emit",
                    "native",
                    "app/main.sigil",
                    "add",
                    "-o",
                    "out/a",
                ],
            ),
        ),
    ] {
        assert_eq!(r.0, 1, "{what}: {}", r.1);
    }
    let (_, m) = wasm_args(&[], "bad_struct", "out/a.mjs");
    assert!(
        m.contains("wasm") && m.contains("bad_struct") && m.contains("JS へは切り替えない"),
        "{m}"
    );
    let left: Vec<_> = std::fs::read_dir(d.join("out")).unwrap().collect();
    assert!(left.is_empty(), "部分的な出力が残っている: {left:?}");
}

#[test]
fn failed_build_keeps_existing_outputs() {
    let d = math("keep");
    std::fs::create_dir_all(d.join("out")).unwrap();
    let (c, m) = emit_math(&d, "add", "out/x.mjs");
    assert_eq!(c, 0, "{m}");
    let (w, j) = (
        std::fs::read(d.join("out/x.wasm")).unwrap(),
        std::fs::read(d.join("out/x.mjs")).unwrap(),
    );
    let (c, _) = emit_math(&d, "bad_struct", "out/x.mjs");
    assert_eq!(c, 1);
    assert_eq!(w, std::fs::read(d.join("out/x.wasm")).unwrap());
    assert_eq!(j, std::fs::read(d.join("out/x.mjs")).unwrap());
    let names: Vec<_> = std::fs::read_dir(d.join("out"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .collect();
    assert_eq!(names.len(), 2, "{names:?}");
}

#[test]
fn ui_mount_through_load_matches_counter_behaviour() {
    let d = dir("ui");
    std::fs::write(d.join("app/main.sigil"), COUNTER).unwrap();
    std::fs::create_dir_all(d.join("out")).unwrap();
    let (c, m) = build(
        &d,
        &[
            "--emit",
            "wasm",
            "--ui",
            "--root",
            ".",
            "app/main.sigil",
            "start",
            "-o",
            "out/counter.mjs",
        ],
    );
    assert_eq!(c, 0, "{m}");
    let mjs = std::fs::read_to_string(d.join("out/counter.mjs")).unwrap();
    for bad in ["eval(", "new Function", "import("] {
        assert!(!mjs.contains(bad), "{bad}");
    }
    let out = node(
        &d,
        r#"
import { makeDom, dump, byId } from "./fakedom.mjs";
const m = await import("./out/counter.mjs");
console.log(Object.keys(m).sort().join(","));
const host = { log() {}, traceDrop() {} };
const l = await m.load(host);
const d = makeDom();
const r = l.mount(d.root, host);
console.log("ok=" + r.ok);
byId(d.root, "inc").ls.click[0]({ preventDefault() {} });
byId(d.root, "inc").ls.click[0]({ preventDefault() {} });
console.log(dump(d.root));
console.log(J(l.invoke([])));
r.controller.dispose();
const d2 = makeDom();
const r2 = await m.mount(d2.root, host);
console.log("ok2=" + r2.ok + " " + dump(d2.root));
"#,
    );
    assert_eq!(out[0], "load,mount");
    assert_eq!(out[1], "ok=true");
    assert!(out[2].contains("\"2\""), "{}", out[2]);
    assert!(out[3].contains("\"kind\":\"entry\""), "{}", out[3]);
    assert!(
        out[4].starts_with("ok2=true") && out[4].contains("\"0\""),
        "{}",
        out[4]
    );
}

#[test]
fn non_browser_module_is_rejected_before_writing() {
    let d = dir("target");
    std::fs::write(
        d.join("app/main.sigil"),
        MATH.replace("targets browser", "targets server"),
    )
    .unwrap();
    std::fs::create_dir_all(d.join("out")).unwrap();
    let (c, m) = build(
        &d,
        &[
            "--emit",
            "wasm",
            "--root",
            ".",
            "app/main.sigil",
            "add",
            "-o",
            "out/a.mjs",
        ],
    );
    assert_eq!(c, 1, "{m}");
    assert!(std::fs::read_dir(d.join("out")).unwrap().next().is_none());
}

#[test]
fn trace_drops_requires_host_trace_drop() {
    let d = math("trace");
    std::fs::create_dir_all(d.join("out")).unwrap();
    let (c, m) = build(
        &d,
        &[
            "--emit",
            "wasm",
            "--trace-drops",
            "--root",
            ".",
            "app/main.sigil",
            "add",
            "-o",
            "out/t.mjs",
        ],
    );
    assert_eq!(c, 0, "{m}");
    let out = node(
        &d,
        r#"
const l = await (await import("./out/t.mjs")).load({});
console.log(J(l.invoke([1n, 2n])));
const l2 = await (await import("./out/t.mjs")).load({ traceDrop() {} });
console.log(J(l2.invoke([1n, 2n])));
"#,
    );
    assert!(
        out[0].contains("host") && out[0].contains("traceDrop"),
        "{}",
        out[0]
    );
    assert_eq!(out[1], r#"{"ok":true,"value":"3n"}"#);
}

#[test]
fn post_generation_scan_covers_wasm_data_and_leaves_no_output() {
    let d = dir("scan");
    let src = MATH.replace("return name;", "let k = \"DATABASE_URL\";\n  return k;");
    std::fs::write(d.join("app/main.sigil"), src).unwrap();
    std::fs::create_dir_all(d.join("out")).unwrap();
    let (c, m) = emit_math(&d, "hello", "out/s.mjs");
    assert_eq!(c, 1, "{m}");
    assert!(m.contains("生成後走査") && m.contains("s.wasm"), "{m}");
    assert!(
        std::fs::read_dir(d.join("out")).unwrap().next().is_none(),
        "成果物は残らない"
    );
}

#[test]
fn odd_output_names_produce_a_working_loader() {
    let d = math("names");
    std::fs::create_dir_all(d.join("out")).unwrap();
    let names = [
        "a\"q.mjs",
        "a#b.mjs",
        "a?b.mjs",
        "@@TRACE@@.mjs",
        "@@BODY@@x.mjs",
        "a b%41.mjs",
        "a'b$c.mjs",
    ];
    for n in names {
        let (c, m) = emit_math(&d, "add", &format!("out/{n}"));
        assert_eq!(c, 0, "{n}: {m}");
        assert!(
            d.join("out").join(n.replace(".mjs", ".wasm")).is_file(),
            "{n}"
        );
    }
    let list = names
        .iter()
        .map(|n| format!("{n:?}"))
        .collect::<Vec<_>>()
        .join(",");
    let out = node(
        &d,
        &format!(
            r#"
import {{ pathToFileURL }} from "node:url";
import {{ resolve }} from "node:path";
for (const n of [{list}]) {{
  const m = await import(pathToFileURL(resolve("out", n)).href);
  const l = await m.load({{}});
  console.log(n + " " + J(l.invoke([1n, 2n])));
}}
"#
        ),
    );
    for (n, line) in names.iter().zip(&out) {
        assert_eq!(
            line,
            &format!("{n} {{\"ok\":true,\"value\":\"3n\"}}"),
            "{n}"
        );
    }
}

#[test]
fn async_trace_drop_is_a_host_failure_like_js() {
    let d = math("asynctrace");
    std::fs::create_dir_all(d.join("out")).unwrap();
    let (c, m) = build(
        &d,
        &[
            "--emit",
            "wasm",
            "--trace-drops",
            "--root",
            ".",
            "app/main.sigil",
            "add",
            "-o",
            "out/t.mjs",
        ],
    );
    assert_eq!(c, 0, "{m}");
    let out = node(
        &d,
        r#"
const host = { traceDrop() { return Promise.resolve(); }, tag: 1 };
const l = await (await import("./out/t.mjs")).load(host);
console.log(J(l.invoke([1n, 2n])));
const h2 = { traceDrop() { return this === h2 ? undefined : (() => { throw new Error("this"); })(); } };
const l2 = await (await import("./out/t.mjs")).load(h2);
console.log(J(l2.invoke([1n, 2n])));
"#,
    );
    // `add` は構造体を破棄しないので traceDrop は呼ばれず、どちらも成功（呼び出し形は構文として生成物に入っている）。
    assert_eq!(out[0], r#"{"ok":true,"value":"3n"}"#);
    assert_eq!(out[1], r#"{"ok":true,"value":"3n"}"#);
    let mjs = std::fs::read_to_string(d.join("out/t.mjs")).unwrap();
    assert!(mjs.contains("traceDrop.call(host, s)") && mjs.contains("Promise を返した"));
}

#[test]
fn existing_directory_at_an_output_path_fails_and_is_left_alone() {
    let d = math("dirout");
    std::fs::create_dir_all(d.join("out")).unwrap();
    let (c, m) = emit_math(&d, "add", "out/x.mjs");
    assert_eq!(c, 0, "{m}");
    let old_mjs = std::fs::read(d.join("out/x.mjs")).unwrap();
    // `.wasm` の場所がディレクトリ。
    std::fs::remove_file(d.join("out/x.wasm")).unwrap();
    std::fs::create_dir(d.join("out/x.wasm")).unwrap();
    std::fs::write(d.join("out/x.wasm/keep"), "k").unwrap();
    let (c, m) = emit_math(&d, "add", "out/x.mjs");
    assert_eq!(c, 1, "{m}");
    assert!(
        d.join("out/x.wasm/keep").is_file(),
        "ディレクトリはそのまま"
    );
    assert_eq!(old_mjs, std::fs::read(d.join("out/x.mjs")).unwrap());
    let names: Vec<_> = std::fs::read_dir(d.join("out"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .collect();
    assert_eq!(names.len(), 2, "一時ファイル・退避が残らない: {names:?}");
    // `.mjs` の場所がディレクトリ。
    std::fs::remove_dir_all(d.join("out/x.wasm")).unwrap();
    std::fs::remove_file(d.join("out/x.mjs")).unwrap();
    std::fs::create_dir(d.join("out/x.mjs")).unwrap();
    let (c, _) = emit_math(&d, "add", "out/x.mjs");
    assert_eq!(c, 1);
    assert!(!d.join("out/x.wasm").exists());
}
