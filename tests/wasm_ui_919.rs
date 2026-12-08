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
            .filter(|l| !l.starts_with("live_blocks=") && !l.starts_with("handles="))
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
