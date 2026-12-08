//! Issue #919（P2-4 実装段 3「UI のホスト層」、ADR 0042 決定 5・決定 1 の UI 追加分・決定 7 の小アプリ）の試験。
//!
//! 同じソースから JS 出力（`--emit js --ui`）と Wasm 出力（`codegen::wasm`）を作り、Node.js 上の試験用 DOM（fake DOM）で同じ操作
//! （クリック・入力・チェック・送信）を行って、同じ表示になることを比べる。Wasm の host 層は `codegen::wasm::ui_host_module()` が返す
//! ES module（共有部分 `ui_dom.js` は JS 出力と同じ実装）。
//!
//! **Node.js の成功は実ブラウザでの動作を意味しない**（Node.js の `WebAssembly.validate`／`instantiate` と fake DOM での確認だけ。
//! 実ブラウザ 3 エンジンでの確認は ADR 0042 決定 7 の完了条件として後続段）。Node.js が無い環境ではこの試験は失敗する。
//!
//! 試験用の窓口（記録）: `mountWasm(module, root, host)` の戻りの `debug`（生きているブロック数 `live()`・使用中のハンドル数
//! `handles()`・import 関数 `imports`）。利用者向けの API ではない。

use sigil::codegen::wasm::{generate_with, ui_host_module, Options as WOpts, WasmBuildError};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");

const VALIDATION: &str = include_str!("ui_programs_896/validation.sigil");
const LIST: &str = include_str!("ui_programs_896/list.sigil");

const FAKE_DOM: &str = r#"
export function makeDom() {
  const st = { added: 0, removed: 0, hookReplace: null, throwCreateAt: -1, creates: 0 };
  const win = {};
  class Node_ { constructor(doc) { this.ownerDocument = doc; } }
  class Element extends Node_ {
    constructor(doc, tag) {
      super(doc); this.localName = tag; this.kids = []; this.attrs = {}; this.isConnected = false; this.ls = {};
    }
    get firstChild() { return this.kids[0] ?? null; }
    setAttribute(k, v) { this.attrs[k] = v; }
    replaceChildren(...n) { this.kids = n; if (st.hookReplace) st.hookReplace(this); }
    addEventListener(t, f) { st.added++; (this.ls[t] ??= []).push(f); }
    removeEventListener(t, f) { st.removed++; this.ls[t] = (this.ls[t] ?? []).filter((x) => x !== f); }
  }
  class Text extends Node_ { constructor(doc, t) { super(doc); this.data = t; } }
  win.Element = Element;
  const doc = {
    defaultView: win,
    location: { origin: "http://localhost", href: "http://localhost/app/" },
    createElement(t) { if (st.creates++ === st.throwCreateAt) throw new Error("boom"); return new Element(doc, t); },
    createTextNode(t) { return new Text(doc, t); },
  };
  const root = new Element(doc, "div");
  root.isConnected = true;
  return { doc, root, st };
}
export function dump(n) {
  if (n.data !== undefined) return JSON.stringify(n.data);
  const at = Object.entries(n.attrs).map(([k, v]) => ` ${k}=${JSON.stringify(v)}`).join("");
  const extra = (n.value !== undefined ? ` value=${JSON.stringify(n.value)}` : "") + (n.checked !== undefined ? ` checked=${n.checked}` : "");
  return `<${n.localName}${at}${extra}>${n.kids.map(dump).join("")}</${n.localName}>`;
}
export function byId(n, id) {
  if (n.attrs && n.attrs.id === id) return n;
  for (const k of n.kids ?? []) { const r = byId(k, id); if (r) return r; }
  return null;
}
export function byTag(n, tag, i = 0) {
  const all = [];
  const walk = (x) => { if (x.localName === tag) all.push(x); for (const k of x.kids ?? []) walk(k); };
  walk(n);
  return all[i] ?? null;
}
export function live(n) {
  let c = 0;
  for (const k of Object.values(n.ls ?? {})) c += k.length;
  for (const k of n.kids ?? []) c += live(k);
  return c;
}
"#;

/// 1 つの操作列（`steps`）を、JS 出力（`kind = js`）または Wasm 出力（`kind = wasm`）で実行して、各段の DOM を出す。
const DRIVER: &str = r#"
import { pathToFileURL } from "node:url";
import { readFileSync } from "node:fs";
import { makeDom, dump, byId, byTag, live } from "./fakedom.mjs";
const [kind, file, stepsJson, hostMjs] = process.argv.slice(2);
const steps = JSON.parse(stepsJson);
const out = [];
const d = makeDom();
const drops = [];
const host = { log() {}, traceDrop(t) { drops.push(t); } };
let r;
let hostMod = null;
if (kind === "js") {
  const mod = await import(pathToFileURL(file).href);
  r = mod.mount(d.root, host);
} else {
  hostMod = await import(pathToFileURL(hostMjs).href);
  const bytes = readFileSync(file);
  r = hostMod.mountWasm(new WebAssembly.Module(bytes), d.root, host);
}
out.push("ok=" + r.ok + (r.ok ? "" : " " + JSON.stringify(r.failure)));
if (r.ok) out.push("dom=" + dump(d.root));
const fire = (n, t, ev) => { const e = Object.assign({ pd: 0, preventDefault() { this.pd++; }, isComposing: false }, ev ?? {}); n.ls[t][0](e); return e; };
if (r.ok) {
  for (const s of steps) {
    const n = s.id ? byId(d.root, s.id) : byTag(d.root, s.tag, s.i ?? 0);
    if (s.op === "reenter") {
      const b = byId(d.root, s.id);
      const lis = b.ls.click[0];
      let n = 0;
      d.st.hookReplace = () => { if (n++ === 0) lis({ preventDefault() {} }); };
      fire(b, "click");
      out.push("dom=" + dump(d.root));
      continue;
    }
    if (s.op === "throwcreate") {
      d.st.throwCreateAt = d.st.creates + 1;
      fire(byId(d.root, s.id), "click");
      out.push("dom=" + dump(d.root));
      continue;
    }
    if (s.op === "stale") {
      if (kind !== "wasm") continue;
      const im = r.debug.imports;
      const h = im.attr_bool(0, 1);
      im.release(h);
      let msg = "no error";
      try { im.release(h); } catch (e) { msg = (e instanceof hostMod.HostFailure ? "HostFailure: " : "other: ") + e.message; }
      out.push("stale=" + msg);
      continue;
    }
    if (s.op === "dump") { out.push("dom=" + dump(d.root)); continue; }
    if (s.op === "status") { out.push("status=" + JSON.stringify(r.controller.status())); continue; }
    if (s.op === "dispose") { out.push("dispose=" + JSON.stringify(r.controller.dispose())); out.push("dom=" + dump(d.root)); out.push("listeners=" + live(d.root)); continue; }
    if (!n) { out.push("missing " + JSON.stringify(s)); continue; }
    if (s.op === "click") fire(n, "click");
    else if (s.op === "submit") { const e = fire(n, "submit"); out.push("pd=" + e.pd); }
    else if (s.op === "input") { n.value = s.v; fire(n, "input"); }
    else if (s.op === "check") { n.checked = s.v; fire(n, "change"); }
    out.push("dom=" + dump(d.root));
  }
  out.push("status=" + JSON.stringify(r.controller.status()));
  out.push("dispose=" + JSON.stringify(r.controller.dispose()));
  out.push("dom=" + dump(d.root));
  out.push("listeners=" + live(d.root));
  if (kind === "wasm") {
    out.push("live_blocks=" + r.debug.live());
    out.push("handles=" + r.debug.handles());
  }
}
for (const l of out) console.log(l);
"#;

fn base(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sigil_wasmui919_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("app")).unwrap();
    std::fs::write(d.join("fakedom.mjs"), FAKE_DOM).unwrap();
    std::fs::write(d.join("driver.mjs"), DRIVER).unwrap();
    std::fs::write(d.join("host.mjs"), ui_host_module()).unwrap();
    d
}

fn text(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

fn build_js(dir: &Path, src: &str) -> PathBuf {
    std::fs::write(dir.join("app/main.sigil"), src).unwrap();
    let o = Command::new(SIGIL)
        .current_dir(dir)
        .args([
            "build",
            "--emit",
            "js",
            "--ui",
            "--root",
            ".",
            "app/main.sigil",
            "start",
            "-o",
            "out.mjs",
        ])
        .output()
        .unwrap();
    assert!(o.status.success(), "JS のビルドに失敗: {}", text(&o));
    dir.join("out.mjs")
}

/// Wasm を作る（`--emit wasm` の CLI は最終段なので、ここでは library を直接使う）。
fn build_wasm(dir: &Path, src: &str, opts: &WOpts) -> Result<Vec<u8>, WasmBuildError> {
    std::fs::write(dir.join("app/main.sigil"), src).unwrap();
    let eopts = sigil::effects::Options::default();
    let file = sigil::project::link_project(dir, &dir.join("app/main.sigil"), &eopts)
        .unwrap_or_else(|e| panic!("結合に失敗: {e:?}"));
    let typed =
        sigil::check::typed_with(&file, &eopts).unwrap_or_else(|e| panic!("検査に失敗: {e:?}"));
    let p = sigil::lower::lower_ui(&typed, "start")
        .unwrap_or_else(|e| panic!("lowering に失敗: {}", e.0));
    sigil::verify::verify(&p).unwrap_or_else(|e| panic!("SIR の検証に失敗: {e:?}"));
    generate_with(&p, opts)
}

fn run(dir: &Path, kind: &str, file: &Path, steps: &str) -> Vec<String> {
    let o = Command::new("node")
        .current_dir(dir)
        .arg("driver.mjs")
        .arg(kind)
        .arg(file)
        .arg(steps)
        .arg(dir.join("host.mjs"))
        .output()
        .expect("node（ES module の実行環境）が必要");
    assert!(o.status.success(), "node が失敗（{kind}）: {}", text(&o));
    String::from_utf8(o.stdout)
        .unwrap()
        .lines()
        .map(String::from)
        .collect()
}

/// JS と Wasm の両方で `steps` を実行し、DOM の列が一致することを確かめる。Wasm 側の記録（生きているブロック数・ハンドル数）を返す。
fn same(tag: &str, src: &str, steps: &str) -> (Vec<String>, Vec<String>) {
    let dir = base(tag);
    let js = build_js(&dir, src);
    let wasm_bytes = build_wasm(&dir, src, &WOpts::default()).expect("Wasm を生成できる");
    let wasm = dir.join("out.wasm");
    std::fs::write(&wasm, &wasm_bytes).unwrap();
    let a = run(&dir, "js", &js, steps);
    let b = run(&dir, "wasm", &wasm, steps);
    let strip = |v: &[String]| -> Vec<String> {
        v.iter()
            .filter(|l| {
                !l.starts_with("live_blocks=")
                    && !l.starts_with("handles=")
                    && !l.starts_with("stale=")
            })
            .cloned()
            .collect()
    };
    assert_eq!(strip(&a), strip(&b), "{tag}: JS と Wasm の表示が違う");
    let _ = std::fs::remove_dir_all(&dir);
    (a, b)
}

fn tail(v: &[String], k: &str) -> String {
    v.iter()
        .rev()
        .find_map(|l| l.strip_prefix(&format!("{k}=")).map(String::from))
        .unwrap_or_default()
}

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

#[test]
fn counter_matches_js_and_releases_everything() {
    let steps =
        r#"[{"op":"click","id":"inc"},{"op":"click","id":"inc"},{"op":"click","id":"inc"}]"#;
    let (js, wasm) = same("counter", COUNTER, steps);
    assert_eq!(tail(&js, "ok"), "true");
    assert_eq!(
        tail(&wasm, "dom"),
        "<div></div>",
        "dispose 後は空: {wasm:?}"
    );
    let doms: Vec<_> = wasm.iter().filter(|l| l.starts_with("dom=")).collect();
    assert!(doms[0].contains("\"0\""), "初期表示: {doms:?}");
    assert!(doms[3].contains("\"3\""), "3 回のクリックで 3: {doms:?}");
    assert_eq!(
        tail(&wasm, "live_blocks"),
        "0",
        "dispose 後に生きているブロックは 0: {wasm:?}"
    );
    assert_eq!(
        tail(&wasm, "handles"),
        "0",
        "ハンドルが解放される: {wasm:?}"
    );
    assert_eq!(tail(&wasm, "listeners"), "0");
}

#[test]
fn validation_form_matches_js() {
    let steps = r#"[
      {"op":"input","id":"age","v":"abc"},
      {"op":"input","id":"age","v":"151"},
      {"op":"input","id":"age","v":"42"},
      {"op":"submit","id":"form"},
      {"op":"check","id":"agree","v":true},
      {"op":"submit","id":"form"},
      {"op":"input","id":"age","v":"-1"},
      {"op":"submit","id":"form"}
    ]"#;
    let (_js, wasm) = same("validation", VALIDATION, steps);
    assert_eq!(tail(&wasm, "live_blocks"), "0", "{wasm:?}");
    assert_eq!(tail(&wasm, "handles"), "0");
}

#[test]
fn list_update_matches_js() {
    let steps = r#"[
      {"op":"click","tag":"button","i":0},
      {"op":"click","tag":"button","i":0},
      {"op":"click","tag":"button","i":0},
      {"op":"click","tag":"button","i":1},
      {"op":"click","tag":"button","i":5},
      {"op":"click","tag":"button","i":4},
      {"op":"click","tag":"button","i":1}
    ]"#;
    let (_js, wasm) = same("list", LIST, steps);
    assert_eq!(tail(&wasm, "live_blocks"), "0", "{wasm:?}");
    assert_eq!(tail(&wasm, "handles"), "0");
}

/// 属性・断片・URL の見本（`ui.url` が拒否したものは "bad" の文字にする）。
const ATTRS: &str = r##"module app.main
  targets browser
  trust none

struct Model {
  n: Int
}

enum Event {
  Bump
}

fn link(url_text: String) -> UiNode<Event>
  intent "許可された URL だけリンクにする"
  requires none
  ensures none
  effects none
{
  match ui.url(url_text.clone()) {
    Ok(u) => {
      let mut a = List.new();
      a.push(ui.href(u));
      a.push(ui.title("t"));
      let mut k = List.new();
      k.push(ui.text(url_text));
      return ui.element(UiTag.A, a, k);
    }
    Err(e) => {
      return ui.text("bad");
    }
  }
}

fn view(m: &Model) -> UiNode<Event>
  intent "属性・断片・リンクを表示する"
  requires none
  ensures none
  effects none
{
  let mut ia = List.new();
  ia.push(ui.id("name"));
  ia.push(ui.class_name("c"));
  ia.push(ui.placeholder("p"));
  ia.push(ui.name("n"));
  ia.push(ui.required(true));
  ia.push(ui.disabled(false));
  ia.push(ui.input_kind(UiInputKind.Password));
  ia.push(ui.value("v"));
  let mut fr = List.new();
  fr.push(ui.text("a"));
  fr.push(ui.text(ui.display(&m.n)));
  fr.push(ui.text(ui.display(&true)));
  let mut k = List.new();
  k.push(ui.element(UiTag.Input, ia, List.new()));
  k.push(ui.fragment(fr));
  k.push(link("/docs?a=1#top"));
  k.push(link("javascript:alert(1)"));
  k.push(link("//evil.example/x"));
  let mut ba = List.new();
  ba.push(ui.id("go"));
  ba.push(ui.on_click(Event.Bump));
  k.push(ui.element(UiTag.Button, ba, List.new()));
  return ui.element(UiTag.Div, List.new(), k);
}

fn update(m: &mut Model, e: Event) -> Unit
  intent "数える"
  requires none
  ensures none
  effects none
{
  match e {
    Event.Bump => {
      m.n = m.n - 100;
    }
  }
}

fn start(root: UiRoot) -> Result<UiMount, UiError>
  intent "開始する"
  requires none
  ensures none
  effects dom
{
  return ui.mount(root, Model { n: 0 }, UiProgram { view: view, update: update });
}
"##;

#[test]
fn attributes_fragments_urls_and_display_match_js() {
    let steps = r#"[{"op":"click","id":"go"},{"op":"click","id":"go"}]"#;
    let (_js, wasm) = same("attrs", ATTRS, steps);
    let first = wasm.iter().find(|l| l.starts_with("dom=")).unwrap();
    assert!(
        first.contains("bad") && first.contains("http://localhost/docs"),
        "{first}"
    );
    assert_eq!(tail(&wasm, "live_blocks"), "0", "{wasm:?}");
    assert_eq!(tail(&wasm, "handles"), "0");
}

/// `update` が検査算術で停止する（種類・関数・行が JS 出力と同じ）。停止後もブロックとハンドルは解放される。
fn overflow_counter() -> String {
    COUNTER
        .replace("m.n = m.n + 1;", "m.n = m.n * 3000000000;")
        .replace("Model { n: 0 }", "Model { n: 3 }")
}

#[test]
fn stop_in_update_is_reported_like_js_and_everything_is_released() {
    let steps = r#"[{"op":"click","id":"inc"},{"op":"click","id":"inc"},{"op":"click","id":"inc"},{"op":"status"},{"op":"click","id":"inc"}]"#;
    let (js, wasm) = same("stop", &overflow_counter(), steps);
    assert!(
        js.iter()
            .any(|l| l.starts_with("status=") && l.contains("Overflow")),
        "停止が報告される: {js:?}"
    );
    assert_eq!(tail(&wasm, "live_blocks"), "0", "{wasm:?}");
    assert_eq!(tail(&wasm, "handles"), "0");
}

#[test]
fn reentry_and_host_exceptions_are_host_failures_like_js() {
    let reenter = r#"[{"op":"reenter","id":"inc"},{"op":"status"}]"#;
    let (js, wasm) = same("reenter", COUNTER, reenter);
    assert!(js.iter().any(|l| l.contains("\"kind\":\"host\"")), "{js:?}");
    assert_eq!(tail(&wasm, "live_blocks"), "0", "{wasm:?}");
    assert_eq!(tail(&wasm, "handles"), "0");
    let thrown = r#"[{"op":"throwcreate","id":"inc"},{"op":"status"}]"#;
    let (js, wasm) = same("domthrow", COUNTER, thrown);
    assert!(js.iter().any(|l| l.contains("\"kind\":\"host\"")), "{js:?}");
    assert_eq!(tail(&wasm, "live_blocks"), "0", "{wasm:?}");
    assert_eq!(tail(&wasm, "handles"), "0");
}

#[test]
fn stale_generation_handles_are_host_failures() {
    let dir = base("stale");
    let bytes = build_wasm(&dir, COUNTER, &WOpts::default()).expect("Wasm を生成できる");
    let wasm = dir.join("out.wasm");
    std::fs::write(&wasm, &bytes).unwrap();
    let out = run(
        &dir,
        "wasm",
        &wasm,
        r#"[{"op":"stale"},{"op":"click","id":"inc"}]"#,
    );
    let st = tail(&out, "stale");
    assert!(
        st.starts_with("HostFailure: "),
        "古い世代の使用は host failure: {out:?}"
    );
    assert_eq!(tail(&out, "live_blocks"), "0");
    assert_eq!(tail(&out, "handles"), "0");
    let _ = std::fs::remove_dir_all(&dir);
}

const INSPECT: &str = r#"
import { readFileSync } from "node:fs";
const b = readFileSync(process.argv[2]);
const m = new WebAssembly.Module(b);
const o = { valid: WebAssembly.validate(b) };
o.imports = WebAssembly.Module.imports(m).map((i) => i.module + "." + i.name + ":" + i.kind);
o.exports = WebAssembly.Module.exports(m).map((e) => e.name + ":" + e.kind);
console.log(JSON.stringify(o));
"#;

fn inspect(dir: &Path, bytes: &[u8]) -> (Vec<String>, Vec<String>) {
    std::fs::write(dir.join("out.wasm"), bytes).unwrap();
    std::fs::write(dir.join("inspect.mjs"), INSPECT).unwrap();
    let o = Command::new("node")
        .current_dir(dir)
        .arg("inspect.mjs")
        .arg(dir.join("out.wasm"))
        .output()
        .expect("node が必要");
    assert!(o.status.success(), "{}", text(&o));
    let line = String::from_utf8(o.stdout).unwrap();
    assert!(line.contains("\"valid\":true"), "{line}");
    let grab = |key: &str| -> Vec<String> {
        let a = line.find(&format!("\"{key}\":[")).unwrap() + key.len() + 4;
        let b = line[a..].find(']').unwrap() + a;
        line[a..b]
            .split(',')
            .filter(|x| !x.is_empty())
            .map(|x| x.trim_matches('"').to_string())
            .collect()
    };
    (grab("imports"), grab("exports"))
}

#[test]
fn imports_are_a_closed_subset_of_the_dependency_closure() {
    let dir = base("imports");
    // カウンターは、使う操作の import だけを持つ（bool 属性・input_kind・変換関数・url・fragment の import はない）。
    let bytes = build_wasm(&dir, COUNTER, &WOpts::default()).unwrap();
    let (imports, exports) = inspect(&dir, &bytes);
    let allowed_counter = [
        "node_text",
        "el_attr",
        "el_child",
        "el_end",
        "attr_str",
        "attr_event",
        "mount",
        "abort",
        "release",
        "unmount",
        "pending_pop",
        "pending_ptr",
    ];
    let mut want: Vec<String> = allowed_counter
        .iter()
        .map(|n| format!("sigil_host.{n}:function"))
        .collect();
    want.push("sigil_host.memory:memory".into());
    let mut got = imports.clone();
    got.sort();
    want.sort();
    assert_eq!(got, want, "import は依存閉包の使う操作だけ: {imports:?}");
    for unused in ["attr_bool", "attr_kind", "attr_fn", "url_check", "frag_end"] {
        assert!(
            !imports.iter().any(|i| i.contains(unused)),
            "{unused} は生成しない: {imports:?}"
        );
    }
    assert!(
        !exports
            .iter()
            .any(|e| e.ends_with(":memory") || e.ends_with(":table")),
        "memory・table を export しない: {exports:?}"
    );
    // 入力・属性・断片・URL を使う例では、その分の import が増えるが、一覧（`sigil_host`）の部分集合のまま。
    let b2 = build_wasm(&dir, VALIDATION, &WOpts::default()).unwrap();
    let (i2, e2) = inspect(&dir, &b2);
    assert!(i2.iter().all(|i| i.starts_with("sigil_host.")), "{i2:?}");
    assert!(i2.iter().any(|i| i.contains("attr_fn")) && i2.iter().any(|i| i.contains("attr_kind")));
    assert!(
        !e2.iter()
            .any(|e| e.ends_with(":memory") || e.ends_with(":table")),
        "{e2:?}"
    );
    // UI を使わない生成物は host の import を持たない（段 1・2 と同じ）。
    let plain = "module app.main\n  targets browser\n  trust none\n\nfn main(n: Int) -> Int\n  intent \"加算\"\n  requires none\n  ensures none\n  effects none\n{\n  return n + 1;\n}\n";
    let p = sigil::ir_eval::lower_sources(&[plain], "main").unwrap();
    let b3 = generate_with(&p, &WOpts::default()).unwrap();
    let (i3, _) = inspect(&dir, &b3);
    assert!(i3.is_empty(), "UI を使わなければ import なし: {i3:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn display_only_programs_are_valid_and_import_nothing() {
    let dir = base("dispOnly");
    for (ty, arg, name) in [("Int", "n", "int"), ("Bool", "n", "bool")] {
        let src = format!(
            "module app.main\n  targets browser\n  trust none\n\nfn start(n: {ty}) -> String\n  intent \"表示だけ\"\n  requires none\n  ensures none\n  effects none\n{{\n  return ui.display(&{arg});\n}}\n"
        );
        let b = build_wasm_checked(&dir, &src).unwrap();
        // `inspect` は `WebAssembly.validate` が通ることも確かめる。
        let (imports, _) = inspect(&dir, &b);
        assert!(
            imports.is_empty(),
            "{name}: display だけなら import なし: {imports:?}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn same_input_gives_same_bytes() {
    let dir = base("det");
    let a = build_wasm(&dir, VALIDATION, &WOpts::default()).unwrap();
    let b = build_wasm(&dir, VALIDATION, &WOpts::default()).unwrap();
    assert_eq!(a, b, "同じ入力から同じバイト列");
    assert_eq!(&a[..8], b"\0asm\x01\0\0\0");
    let _ = std::fs::remove_dir_all(&dir);
}

/// 検査・lowering が通らない入力は panic せずに `Internal` で返す版（負例用）。
fn build_wasm_checked(dir: &Path, src: &str) -> Result<Vec<u8>, WasmBuildError> {
    std::fs::write(dir.join("app/main.sigil"), src).unwrap();
    let eopts = sigil::effects::Options::default();
    let file = sigil::project::link_project(dir, &dir.join("app/main.sigil"), &eopts)
        .map_err(|e| WasmBuildError::Internal(format!("結合: {e:?}")))?;
    let typed = sigil::check::typed_with(&file, &eopts)
        .map_err(|e| WasmBuildError::Internal(format!("検査: {e:?}")))?;
    let p = sigil::lower::lower_ui(&typed, "start")
        .map_err(|e| WasmBuildError::Internal(format!("lowering: {}", e.0)))?;
    sigil::verify::verify(&p).map_err(|e| WasmBuildError::Internal(format!("検証: {e:?}")))?;
    generate_with(&p, &WOpts::default())
}

#[test]
fn out_of_scope_ui_inputs_are_rejected_before_any_bytes() {
    let dir = base("neg");
    // Float の表示（Float の文字列化は後続段）。
    let float_view = COUNTER.replace("ui.display(&m.n)", "ui.display(&1.5)");
    // 通信（`client.mount`）は後続段。
    let client = COUNTER
        .replace(
            "return ui.mount(root, Model { n: 0 }, UiProgram { view: view, update: update });",
            "return client.mount(root, Model { n: 0 }, ClientProgram { program: UiProgram { view: view, update: update }, effect: effect });",
        )
        .replace(
            "fn start(",
            "fn effect(m: &Model, e: Event) -> Unit\n  intent \"何もしない\"\n  requires none\n  ensures none\n  effects none\n{\n}\n\nfn start(",
        );
    for (tag, src, needle) in [
        ("float", float_view, "ui.display"),
        ("client", client, "ClientMount"),
    ] {
        match build_wasm_checked(&dir, &src) {
            Err(WasmBuildError::Unsupported(d)) => {
                let all = d.join("\n");
                assert!(all.contains("wasm"), "{tag}: 出力先: {all}");
                assert!(
                    all.contains("基本ブロック") || all.contains("局所") || all.contains("引数"),
                    "{tag}: 位置: {all}"
                );
                assert!(all.contains("関数 `"), "{tag}: 関数名: {all}");
                assert!(all.contains(needle), "{tag}: {needle} が診断にある: {all}");
            }
            other => panic!("{tag}: 拒否されるはず: {other:?}"),
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}
