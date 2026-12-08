//! Issue #921（P2-4 実装段 4「通信」、ADR 0042 決定 5・決定 1 の通信追加分・決定 7 の小アプリ）の試験。
//!
//! P2-3 の型付き要求応答の小アプリ（`tests/client_programs_901/greet.sigil` ほか）を、同じソースから JS 出力（`--emit js --ui`）と
//! Wasm 出力（`codegen::wasm`）の両方で作り、Node.js 上の fake DOM とモックの `host.fetch` で同じ操作をして、同じ表示・同じ通信
//! （URL・メソッド・ヘッダ・本文）・同じ拒否になることを比べる。通信の発行と JSON の規則は JS 出力と共有の実装（`ui_client.js`）。
//!
//! **Node.js の成功は実ブラウザでの動作を意味しない**（Node.js の `WebAssembly.validate`／`instantiate` と fake DOM・モックの
//! `fetch` での確認だけ。実ブラウザ 3 エンジンでの確認は ADR 0042 決定 7 の完了条件として後続段）。Node.js が無い環境ではこの試験は失敗する。

use sigil::codegen::wasm::{generate_with, ui_host_module, Options as WOpts, WasmBuildError};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");
const GREET: &str = include_str!("client_programs_901/greet.sigil");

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
    else if (s.op === "input") { n.value = s.v; fire(n, "input"); }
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
    let d = std::env::temp_dir().join(format!("sigil_wasmclient921_{tag}_{}", std::process::id()));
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

/// 検査・lowering が通らない入力は panic せずに `Internal` で返す版。
fn build_wasm(dir: &Path, src: &str) -> Result<Vec<u8>, WasmBuildError> {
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

/// 型の幅（Int・Float・Bool・String・List・Option・列挙型・組）を往復する小アプリ。モックの `echo` は要求をそのまま返す。
const ECHO: &str = r#"module app.main
  targets browser
  trust none

enum Kind {
  A,
  B(Int)
}

struct Pay {
  a: Int,
  f: Float,
  b: Bool,
  s: String,
  xs: List<Int>,
  o: Option<String>,
  k: Kind,
  t: (Int, Bool)
}

struct Model {
  s: String,
  a: Int,
  n: Int,
  last: Int,
  k: Int,
  o: String,
  b: String,
  err: String
}

enum Event {
  Go,
  GoGet,
  Done(Result<Pay, ClientError>)
}

fn to_done(r: Result<Pay, ClientError>) -> Event
  intent "通信結果を UI のイベントにする"
  requires none
  ensures none
  effects none
{
  return Event.Done(r);
}

fn make(n: Int) -> Pay
  intent "送る値を作る"
  requires none
  ensures none
  effects none
{
  let mut xs = List.new();
  xs.push(n);
  xs.push(9007199254740991);
  xs.push(0 - 5);
  return Pay { a: n, f: 1.5, b: true, s: "héllo \"q\" 日本", xs: xs, o: Some("x"), k: Kind.B(7), t: (3, false) };
}

fn view(m: &Model) -> UiNode<Event>
  intent "結果を表示する"
  requires none
  ensures none
  effects none
{
  let mut top = List.new();
  let mut b1 = List.new();
  b1.push(ui.on_click(Event.Go));
  let mut k1 = List.new();
  k1.push(ui.text("go"));
  top.push(ui.element(UiTag.Button, b1, k1));
  let mut b2 = List.new();
  b2.push(ui.on_click(Event.GoGet));
  let mut k2 = List.new();
  k2.push(ui.text("get"));
  top.push(ui.element(UiTag.Button, b2, k2));
  let mut sk = List.new();
  sk.push(ui.text(m.s.clone()));
  top.push(ui.element(UiTag.Span, List.new(), sk));
  let mut nk = List.new();
  nk.push(ui.text(ui.display(&m.a)));
  top.push(ui.element(UiTag.Span, List.new(), nk));
  let mut xk = List.new();
  xk.push(ui.text(ui.display(&m.n)));
  top.push(ui.element(UiTag.Span, List.new(), xk));
  let mut lk = List.new();
  lk.push(ui.text(ui.display(&m.last)));
  top.push(ui.element(UiTag.Span, List.new(), lk));
  let mut kk = List.new();
  kk.push(ui.text(ui.display(&m.k)));
  top.push(ui.element(UiTag.Span, List.new(), kk));
  let mut ok = List.new();
  ok.push(ui.text(m.o.clone()));
  top.push(ui.element(UiTag.Span, List.new(), ok));
  let mut bk = List.new();
  bk.push(ui.text(m.b.clone()));
  top.push(ui.element(UiTag.Span, List.new(), bk));
  let mut ek = List.new();
  ek.push(ui.text(m.err.clone()));
  top.push(ui.element(UiTag.Span, List.new(), ek));
  return ui.element(UiTag.Div, List.new(), top);
}

fn update(m: &mut Model, e: Event) -> Unit
  intent "通信結果を反映する"
  requires none
  ensures none
  effects none
{
  match e {
    Event.Go => {
      m.err = "";
    }
    Event.GoGet => {
      m.err = "";
    }
    Event.Done(r) => {
      match r {
        Ok(p) => {
          m.s = p.s;
          m.a = p.a;
          m.n = p.xs.len();
          m.last = p.xs.sum();
          if p.b {
            m.b = "yes";
          } else {
            m.b = "no";
          }
          match p.k {
            Kind.A => {
              m.k = 0;
            }
            Kind.B(i) => {
              m.k = i;
            }
          }
          match p.o {
            Some(x) => {
              m.o = x;
            }
            None => {
              m.o = "-";
            }
          }
        }
        Err(ClientError.NetworkError) => {
          m.err = "network";
        }
        Err(ClientError.StatusError(c)) => {
          m.err = ui.display(&c);
        }
        Err(ClientError.DecodeError) => {
          m.err = "decode";
        }
        Err(ClientError.InvalidToken) => {
          m.err = "token";
        }
      }
    }
  }
}

fn effect(m: &Model, e: Event) -> Unit
  intent "送信イベントで型付き要求を発行する"
  requires none
  ensures none
  effects net.client
{
  let post = client.endpoint("/api/echo", HttpMethod.Post);
  let get = client.endpoint("/api/echo", HttpMethod.Get);
  match e {
    Event.Go => {
      client.fetch(&post, make(41), to_done);
    }
    Event.GoGet => {
      client.fetch(&get, make(5), to_done);
    }
    _ => {}
  }
}

fn start(root: UiRoot) -> Result<UiMount, UiError>
  intent "往復の例を開始する"
  requires none
  ensures none
  effects dom
{
  return client.mount(root, Model { s: "", a: 0, n: 0, last: 0, k: 0, o: "", b: "", err: "" }, ClientProgram { program: UiProgram { view: view, update: update }, effect: effect });
}
"#;

#[test]
fn rich_wire_types_round_trip_post_and_get_like_js() {
    let v = same(
        "echo",
        ECHO,
        r#"[{"op":"mode","v":"echo"},{"op":"click","tag":"button","i":0},{"op":"click","tag":"button","i":1},{"op":"mode","v":"echo_extra"},{"op":"click","tag":"button","i":0}]"#,
    );
    let all = v.join("\n");
    // 往復した値が表示に届く（Int・String・List・Option・列挙型・Bool）。
    assert!(all.contains("héllo"), "{all}");
    assert!(
        all.contains("\"7\"") && all.contains("\"yes\"") && all.contains("\"x\""),
        "{all}"
    );
    assert!(all.contains("9007199254741027"), "{all}");
    // GET は `?req=` に JSON を載せる。余計な欄のある応答は `DecodeError`。
    assert!(all.contains("/api/echo?req="), "{all}");
    assert!(all.contains("decode"), "{all}");
    clean(&v);
}

#[test]
fn greet_fetch_and_fetch_auth_match_js() {
    let v = same(
        "greet",
        GREET,
        r#"[{"op":"input","id":"name","v":"Ann"},{"op":"click","tag":"button","i":0},{"op":"click","tag":"button","i":1}]"#,
    );
    let all = v.join("\n");
    assert!(all.contains("\"method\":\"POST\""), "{all}");
    assert!(
        all.contains("\"body\":\"{\\\"name\\\":\\\"Ann\\\"}\""),
        "{all}"
    );
    assert!(all.contains("\"auth\":\"Bearer tok.en\""), "{all}");
    assert!(
        all.contains("\"cred\":\"same-origin\"") && all.contains("\"redirect\":\"error\""),
        "{all}"
    );
    assert!(all.contains("hello 2"), "完了が表示に届く: {all}");
    clean(&v);
}

#[test]
fn error_paths_match_js() {
    // 状態（503）・本文の不正・形の不正・桁あふれの Int・ネットワーク失敗・同期の例外は、それぞれ `ClientError` に写る。
    for (tag, mode) in [
        ("status", "status"),
        ("badjson", "badjson"),
        ("badshape", "badshape"),
        ("bigint", "bigint"),
        ("reject", "reject"),
        ("throw", "throw"),
    ] {
        let steps = format!(
            r#"[{{"op":"mode","v":"{mode}"}},{{"op":"click","tag":"button","i":0}},{{"op":"click","tag":"button","i":1}}]"#
        );
        let v = same(tag, GREET, &steps);
        clean(&v);
    }
}

#[test]
fn invalid_token_is_rejected_before_any_request_like_js() {
    let src = GREET.replace("token: \"tok.en\"", "token: \"bad token\"");
    let v = same("badtoken", &src, r#"[{"op":"click","tag":"button","i":1}]"#);
    assert_eq!(
        tail(&v, "calls"),
        "0",
        "不正なトークンでは発行しない: {v:?}"
    );
    assert!(v.join("\n").contains("token"), "{v:?}");
    clean(&v);
}

#[test]
fn completion_after_dispose_is_dropped_and_everything_is_released() {
    // 完了前に dispose しても、関数値・要求の入れ物は破棄され、遅れて届いた完了は配送されない（JS と同じ表示）。
    let v = same(
        "late",
        GREET,
        r#"[{"op":"mode","v":"hang"},{"op":"click","tag":"button","i":0},{"op":"dispose"},{"op":"release"}]"#,
    );
    assert!(
        !v.join("\n").contains("late"),
        "dispose 後の完了は届かない: {v:?}"
    );
    clean(&v);
}

#[test]
fn reentry_from_host_fetch_is_a_host_failure_like_js() {
    let v = same(
        "reenter",
        GREET,
        r#"[{"op":"clickInFetch","tag":"button","i":1},{"op":"click","tag":"button","i":0},{"op":"status"}]"#,
    );
    assert!(v.join("\n").contains("再入"), "再入は host failure: {v:?}");
    clean(&v);
}

#[test]
fn fetch_outside_the_effect_hook_is_not_possible_and_unused_imports_are_absent() {
    // 通信を使わない UI は `fetch`／`client_mount` を import しない（使わない能力は生成しない）。
    let dir = base("imports");
    let bytes = build_wasm(&dir, GREET).unwrap();
    std::fs::write(dir.join("a.wasm"), &bytes).unwrap();
    let o = Command::new("node")
        .current_dir(&dir)
        .arg("-e")
        .arg("const m=new WebAssembly.Module(require('fs').readFileSync('a.wasm'));console.log(JSON.stringify([WebAssembly.validate(require('fs').readFileSync('a.wasm')),WebAssembly.Module.imports(m).map(i=>i.module+'.'+i.name+':'+i.kind),WebAssembly.Module.exports(m).map(e=>e.name+':'+e.kind)]))")
        .output()
        .unwrap();
    let t = text(&o);
    assert!(t.starts_with("[true,"), "{t}");
    for need in ["client_mount", "fetch", "memory"] {
        assert!(t.contains(&format!("sigil_host.{need}")), "{need}: {t}");
    }
    for unused in [
        "sigil_host.mount:",
        "attr_bool",
        "attr_kind",
        "url_check",
        "frag_end",
    ] {
        assert!(!t.contains(unused), "{unused} は生成しない: {t}");
    }
    assert!(
        !t.contains(":memory\"") || t.contains("sigil_host.memory:memory"),
        "{t}"
    );
    assert!(
        !t.contains("\"memory:memory\"") && !t.contains("table"),
        "memory・table を export しない: {t}"
    );
    assert!(t.contains("ui_alloc"), "{t}");
    let again = build_wasm(&dir, GREET).unwrap();
    assert_eq!(bytes, again, "同じ入力から同じバイト列");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn refined_response_and_out_of_scope_ops_are_rejected_before_any_bytes() {
    let dir = base("neg");
    let refined = GREET
        .replacen(
            "struct GreetReq {",
            "type Count = Int where 0 <= self && self <= 100;\n\nstruct GreetReq {",
            1,
        )
        .replacen(
            "  greeting: String,\n  count: Int\n}",
            "  greeting: String,\n  count: Count\n}",
            1,
        );
    // 通信を含むプログラムでも、段 4 の外（Float の文字列化は後続段）は拒否される。
    let float_view = GREET.replace("ui.display(&m.n)", "ui.display(&1.5)");
    for (tag, src, needle) in [
        ("refined", refined, "篩型"),
        ("float", float_view, "ui.display"),
    ] {
        match build_wasm(&dir, &src) {
            Err(WasmBuildError::Unsupported(d)) => {
                let all = d.join("\n");
                assert!(all.contains("wasm"), "{tag}: 出力先: {all}");
                assert!(all.contains("関数 `"), "{tag}: 関数名: {all}");
                assert!(all.contains(needle), "{tag}: {needle}: {all}");
            }
            other => panic!("{tag}: 拒否されるはず: {other:?}"),
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}
