//! Issue #939（P2 後続）: Wasm 出力の UI 経路で、入口（`ui_call`）が古い `G_PRESSURE`（`memory.grow` 失敗の記録）を引き継がない試験。
//!
//! 同じソースを JS 出力と Wasm 出力（`sigil build --emit wasm --ui`）の両方で作り、同じ操作の記録（DOM・通信・状態）が一致することを比べる。
//! 基盤は Issue #921 の試験（`wasm_client_921.rs`）と同じ。
//!
//! P2-3 の型付き要求応答の小アプリ（`tests/client_programs_901/greet.sigil` ほか）を、同じソースから JS 出力（`--emit js --ui`）と
//! Wasm 出力（`codegen::wasm`）の両方で作り、Node.js 上の fake DOM とモックの `host.fetch` で同じ操作をして、同じ表示・同じ通信
//! （URL・メソッド・ヘッダ・本文）・同じ拒否になることを比べる。通信の発行と JSON の規則は JS 出力と共有の実装（`ui_client.js`）。
//!
//! **Node.js の成功は実ブラウザでの動作を意味しない**（Node.js の `WebAssembly.validate`／`instantiate` と fake DOM・モックの
//! `fetch` での確認だけ。実ブラウザ 3 エンジンでの確認は ADR 0042 決定 7 の完了条件として後続段）。Node.js が無い環境ではこの試験は失敗する。

use sigil::codegen::wasm::{cli::generate_pair, ui_host_module};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");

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

/// 操作列を JS 出力（`kind = js`）または Wasm 出力（`kind = wasm`）で実行する。通信はモックの `host.fetch` で、`mode` で応答を切り替える
/// （ok／status／badjson／badshape／reject／throw／hang／echo）。`await` は、完了（マイクロタスク）が配送されるまで待つ。
const DRIVER: &str = r#"
import { pathToFileURL } from "node:url";
import { readFileSync } from "node:fs";
import { makeDom, dump, byId, byTag, live } from "./fakedom.mjs";
const [kind, file, stepsJson, hostMjs] = process.argv.slice(2);
const steps = JSON.parse(stepsJson);
const out = [];
const d = makeDom();
const drops = [];
let mode = "ok";
let calls = 0;
const hung = [];
let clickAgain = null;
const respond = (body, status = 200) => ({ status, text: async () => body });
const host = {
  log() {},
  traceDrop(t) { drops.push(t); },
  fetch(url, init) {
    calls++;
    out.push("fetch=" + JSON.stringify({ url: url.replace("http://localhost", ""), method: init.method, auth: init.headers.Authorization ?? null, ct: init.headers["Content-Type"] ?? null, body: init.body ?? null, cred: init.credentials, redirect: init.redirect }));
    if (clickAgain) { const f = clickAgain; clickAgain = null; f(); }
    if (mode.startsWith("raw:")) return Promise.resolve(respond(mode.slice(4)));
    switch (mode) {
      case "ok": return Promise.resolve(respond(JSON.stringify({ greeting: "hello " + calls, count: calls })));
      case "status": return Promise.resolve(respond("x", 503));
      case "badjson": return Promise.resolve(respond("{"));
      case "badshape": return Promise.resolve(respond(JSON.stringify({ greeting: "g" })));
      case "bigint": return Promise.resolve(respond('{"greeting":"g","count":9007199254740993}'));
      case "reject": return Promise.reject(new Error("net"));
      case "throw": throw new Error("sync");
      case "hang": return new Promise((res) => hung.push(() => res(respond(JSON.stringify({ greeting: "late", count: 99 })))));
      case "echo": return Promise.resolve(respond(init.method === "POST" ? init.body : decodeURIComponent(url.split("?req=")[1])));
      case "echo_extra": return Promise.resolve(respond(JSON.stringify({ ...JSON.parse(init.body), extra: 1 })));
    }
  },
};
let r;
let hostMod = null;
if (kind === "js") {
  const mod = await import(pathToFileURL(file).href);
  r = mod.mount(d.root, host);
} else {
  hostMod = await import(pathToFileURL(hostMjs).href);
  // メモリの最大を「初期ページ数 + EXTRA」に絞る（`memory.grow` が失敗する状況を作る）。
  const RealMem = WebAssembly.Memory;
  WebAssembly.Memory = function (d) { return new RealMem({ ...d, maximum: d.initial + Number(process.env.EXTRA ?? "16384") }); };
  const bytes = readFileSync(file);
  r = hostMod.mountWasm(new WebAssembly.Module(bytes), d.root, host);
}
out.push("ok=" + r.ok + (r.ok ? "" : " " + JSON.stringify(r.failure)));
if (r.ok) out.push("dom=" + dump(d.root));
const fire = (n, t, ev) => { const e = Object.assign({ pd: 0, preventDefault() { this.pd++; }, isComposing: false }, ev ?? {}); n.ls[t][0](e); return e; };
const settle = () => new Promise((res) => setTimeout(res, 5));
if (r.ok) {
  for (const s of steps) {
    const n = s.id ? byId(d.root, s.id) : byTag(d.root, s.tag, s.i ?? 0);
    if (s.op === "mode") { mode = s.v; continue; }
    if (s.op === "release") { for (const f of hung.splice(0)) f(); await settle(); out.push("dom=" + dump(d.root)); continue; }
    if (s.op === "clickInFetch") { clickAgain = () => byTag(d.root, s.tag, s.i ?? 0).ls.click[0]({ preventDefault() {} }); continue; }
    if (s.op === "dump") { out.push("dom=" + dump(d.root)); continue; }
    if (s.op === "status") { out.push("status=" + JSON.stringify(r.controller.status())); continue; }
    if (s.op === "dispose") { out.push("dispose=" + JSON.stringify(r.controller.dispose())); out.push("dom=" + dump(d.root)); out.push("listeners=" + live(d.root)); continue; }
    if (!n) { out.push("missing " + JSON.stringify(s)); continue; }
    if (s.op === "click") fire(n, "click");
    else if (s.op === "input") { n.value = s.rep !== undefined ? s.rep.repeat(s.n) : s.v; fire(n, "input"); }
    await settle();
    out.push("dom=" + dump(d.root));
  }
  out.push("status=" + JSON.stringify(r.controller.status()));
  out.push("dispose=" + JSON.stringify(r.controller.dispose()));
  await settle();
  out.push("dom=" + dump(d.root));
  out.push("listeners=" + live(d.root));
  out.push("calls=" + calls);
  if (kind === "wasm") {
    out.push("live_blocks=" + r.debug.live());
    out.push("handles=" + r.debug.handles());
  }
}
for (const l of out) console.log(l);
"#;

fn base(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sigil_wasmui939_{tag}_{}", std::process::id()));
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

/// Wasm 出力（CLI の生成経路。篩型の宣言をここで渡す）。
fn build_wasm(dir: &Path, src: &str) -> Result<Vec<u8>, String> {
    std::fs::write(dir.join("app/main.sigil"), src).unwrap();
    generate_pair(
        dir,
        &dir.join("app/main.sigil"),
        "start",
        &dir.join("out.wasm"),
        false,
        true,
    )
    .map(|(b, _)| b)
    .map_err(|e| format!("{e:?}"))
}

fn run(dir: &Path, kind: &str, file: &Path, steps: &str) -> Vec<String> {
    let o = Command::new("node")
        .current_dir(dir)
        .arg("driver.mjs")
        .arg(kind)
        .arg(file)
        .arg(steps)
        .arg(dir.join("host.mjs"))
        .env("EXTRA", "0")
        .output()
        .expect("node（ES module の実行環境）が必要");
    assert!(o.status.success(), "node が失敗（{kind}）: {}", text(&o));
    String::from_utf8(o.stdout)
        .unwrap()
        .lines()
        .map(String::from)
        .collect()
}

/// JS と Wasm の両方で `steps` を実行し、記録（DOM・通信・状態）の列が一致することを確かめる。Wasm 側の記録を返す。
fn same(tag: &str, src: &str, steps: &str) -> Vec<String> {
    let dir = base(tag);
    let js = build_js(&dir, src);
    let wasm_bytes = build_wasm(&dir, src).expect("Wasm を生成できる");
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
    assert_eq!(strip(&a), strip(&b), "{tag}: JS と Wasm の記録が違う");
    let _ = std::fs::remove_dir_all(&dir);
    b
}

fn tail(v: &[String], k: &str) -> String {
    v.iter()
        .rev()
        .find_map(|l| l.strip_prefix(&format!("{k}=")).map(String::from))
        .unwrap_or_default()
}

fn clean(v: &[String]) {
    assert_eq!(
        tail(v, "live_blocks"),
        "0",
        "dispose 後に生きているブロックがない: {v:?}"
    );
    assert_eq!(tail(v, "handles"), "0", "dispose 後にハンドルがない: {v:?}");
    assert_eq!(tail(v, "listeners"), "0", "{v:?}");
}

/// 入力の文字列の長さを `Int` で表示する小アプリ。更新は利用者の関数（`Term::Call`）を呼ぶ。
const APP: &str = r#"module app.main
  targets browser
  trust none

struct Model {
  name: String,
  n: Int
}

enum Event {
  Name(String)
}

fn name_event(s: String) -> Event
  intent "入力をイベントにする"
  requires none
  ensures none
  effects none
{
  return Event.Name(s);
}

fn len_of(s: &String) -> Int
  intent "文字数を返す"
  requires none
  ensures none
  effects none
{
  return s.char_count();
}

fn view(m: &Model) -> UiNode<Event>
  intent "入力と文字数を表示する"
  requires none
  ensures none
  effects none
{
  let mut ia = List.new();
  ia.push(ui.id("name"));
  ia.push(ui.on_input(UiInputMap { event: name_event }));
  let mut na = List.new();
  na.push(ui.id("n"));
  let mut nk = List.new();
  nk.push(ui.text(ui.display(&m.n)));
  let mut top = List.new();
  top.push(ui.element(UiTag.Input, ia, List.new()));
  top.push(ui.element(UiTag.Span, na, nk));
  return ui.element(UiTag.Div, List.new(), top);
}

fn update(m: &mut Model, e: Event) -> Unit
  intent "文字数を反映する"
  requires none
  ensures none
  effects none
{
  match e {
    Event.Name(s) => {
      m.n = len_of(&s);
      m.name = s;
    }
  }
}

fn start(root: UiRoot) -> Result<UiMount, UiError>
  intent "開始する"
  requires none
  ensures none
  effects dom
{
  return ui.mount(root, Model { name: "", n: 0 }, UiProgram { view: view, update: update });
}
"#;

/// 入力の文字列の確保で `memory.grow` が失敗して（予備から取れて）圧力が立っても、次の `ui_call` は古い圧力で停止しない。
/// メモリの最大を初期ページ数に絞った Wasm 出力と、メモリの上限のない JS 出力で、記録が一致する。
#[test]
fn stale_pressure_does_not_stop_the_next_event() {
    let big = r#"{"op":"input","id":"name","rep":"x","n":60000}"#;
    // 1 回目の確保は余裕に収まり、2 回目の確保（host の `ui_str_alloc`）で `memory.grow` が失敗して圧力が立つ（予備から取れる）。
    // その `ui_call` の中では新しい確保が要らない（1 回目の値の解放で空いた分で足りる）ので、停止してはならない。
    let steps = format!("[{big},{big}]");
    let v = same("stale", APP, &steps);
    assert!(v.iter().any(|l| l.starts_with("ok=true")), "{v:?}");
    // どの入力も停止せず、最後は 60000 文字。
    assert!(
        !v.iter().any(|l| l.contains("failure")),
        "古い圧力で停止していない: {v:?}"
    );
    assert!(
        v.iter()
            .any(|l| l.starts_with("dom=") && l.contains("\"60000\"")),
        "{v:?}"
    );
    clean(&v);
}
