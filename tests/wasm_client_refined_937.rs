//! Issue #937（P2 境界の後続）: Wasm 出力の `client.fetch`／`client.fetch_auth` の応答の篩型検査の試験。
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
    let d = std::env::temp_dir().join(format!("sigil_wasmclient937_{tag}_{}", std::process::id()));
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

const COUNT_DECL: &str = "type Count = Int where 0 <= self && self <= 100;\n\nstruct GreetReq {";

/// `GREET` の応答の `count` を篩型 `Count`（0〜100）にしたもの。
fn refined_greet() -> String {
    GREET.replacen("struct GreetReq {", COUNT_DECL, 1).replacen(
        "  greeting: String,\n  count: Int,\n}",
        "  greeting: String,\n  count: Count,\n}",
        1,
    )
}

fn raw(body: &str) -> String {
    format!(r#"{{"op":"mode","v":"raw:{}"}}"#, body.replace('"', "\\\""))
}

/// 応答の本文を順に送って（`fetch` と `fetch_auth` の両方）、記録が JS 出力と一致することを確かめる。
fn parity(tag: &str, src: &str, bodies: &[&str]) -> Vec<String> {
    let mut steps = vec![];
    for (i, b) in bodies.iter().enumerate() {
        steps.push(raw(b));
        steps.push(format!(r#"{{"op":"click","tag":"button","i":{}}}"#, i % 2));
    }
    same(tag, src, &format!("[{}]", steps.join(",")))
}

fn finish_ok(v: &[String]) {
    assert!(v.iter().any(|l| l.starts_with("ok=true")), "{v:?}");
    clean(v);
}

#[test]
fn refined_response_is_checked_for_fetch_and_fetch_auth() {
    let v = parity(
        "greet",
        &refined_greet(),
        &[
            r#"{"greeting":"a","count":50}"#,
            r#"{"greeting":"b","count":0}"#,
            r#"{"greeting":"c","count":100}"#,
            r#"{"greeting":"d","count":101}"#,
            r#"{"greeting":"e","count":-1}"#,
            r#"{"greeting":"f","count":7}"#,
        ],
    );
    finish_ok(&v);
    let doms: Vec<&String> = v.iter().filter(|l| l.starts_with("dom=")).collect();
    // 合格した応答は篩型の値として通り、違反した応答は `DecodeError`（`decode` の表示）になる。
    assert!(
        doms.iter().any(|d| d.contains("\"a\"") && d.contains("50")),
        "{v:?}"
    );
    assert!(doms.iter().any(|d| d.contains("decode")), "{v:?}");
    assert!(
        doms.iter().any(|d| d.contains("\"f\"") && d.contains('7')),
        "{v:?}"
    );
}

/// `Resp` の内側の篩型: 構造体の欄・`List` の要素・`Option`・入れ子の構造体。
const NESTED: &str = r#"module app.main
  targets browser
  trust none

type Count = Int where 0 <= self && self <= 100;

struct Inner {
  c: Count
}

struct GreetReq {
  name: String
}

struct GreetResp {
  greeting: String,
  items: List<Count>,
  maybe: Option<Count>,
  inner: Inner,
  pair: (Count, String)
}

struct Model {
  name: String,
  out: String,
  n: Int,
  token: String
}

enum Event {
  Send,
  SendAuth,
  Done(Result<GreetResp, ClientError>)
}

fn to_done(r: Result<GreetResp, ClientError>) -> Event
  intent "通信結果を UI のイベントにする"
  requires none
  ensures none
  effects none
{
  return Event.Done(r);
}

fn button(label: String, ev: Event) -> UiNode<Event>
  intent "ボタンを作る"
  requires none
  ensures none
  effects none
{
  let mut a = List.new();
  a.push(ui.on_click(ev));
  let mut k = List.new();
  k.push(ui.text(label));
  return ui.element(UiTag.Button, a, k);
}

fn view(m: &Model) -> UiNode<Event>
  intent "結果を表示する"
  requires none
  ensures none
  effects none
{
  let mut oa = List.new();
  oa.push(ui.id("out"));
  let mut ok = List.new();
  ok.push(ui.text(m.out.clone()));
  let mut top = List.new();
  top.push(button("送信", Event.Send));
  top.push(button("認証付き送信", Event.SendAuth));
  top.push(ui.element(UiTag.Span, oa, ok));
  return ui.element(UiTag.Div, List.new(), top);
}

fn update(m: &mut Model, e: Event) -> Unit
  intent "通信結果を反映する"
  requires none
  ensures none
  effects none
{
  match e {
    Event.Send => {
      m.out = "...";
    }
    Event.SendAuth => {
      m.out = "...";
    }
    Event.Done(r) => {
      match r {
        Ok(v) => {
          m.out = v.greeting;
        }
        Err(ClientError.DecodeError) => {
          m.out = "decode";
        }
        Err(ClientError.NetworkError) => {
          m.out = "network";
        }
        Err(ClientError.StatusError(c)) => {
          m.out = ui.display(&c);
        }
        Err(ClientError.InvalidToken) => {
          m.out = "token";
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
  let ep = client.endpoint("/api/greet", HttpMethod.Post);
  match e {
    Event.Send => {
      client.fetch(&ep, GreetReq { name: m.name.clone() }, to_done);
    }
    Event.SendAuth => {
      client.fetch_auth(&ep, &m.token, GreetReq { name: m.name.clone() }, to_done);
    }
    _ => {}
  }
}

fn start(root: UiRoot) -> Result<UiMount, UiError>
  intent "開始する"
  requires none
  ensures none
  effects dom
{
  return client.mount(root, Model { name: "", out: "", n: 0, token: "tok.en" }, ClientProgram { program: UiProgram { view: view, update: update }, effect: effect });
}
"#;

#[test]
fn refined_values_inside_the_response_are_checked() {
    let ok = |g: &str, items: &str, maybe: &str, inner: i64, pair: i64| {
        format!(
            r#"{{"greeting":"{g}","items":{items},"maybe":{maybe},"inner":{{"c":{inner}}},"pair":[{pair},"x"]}}"#
        )
    };
    let bodies = [
        ok("ok1", "[1,2,3]", "\"None\"", 5, 6),
        ok("ok2", "[]", r#"{"Some":[1]}"#, 5, 6),
        ok("bad_item", "[1,101,3]", "\"None\"", 5, 6),
        ok("bad_item0", "[-1]", "\"None\"", 5, 6),
        ok("bad_inner", "[1]", "null", 200, 6),
        ok("bad_pair", "[1]", "null", 5, 101),
        ok("ok3", "[100,0]", "\"None\"", 100, 0),
    ];
    let refs: Vec<&str> = bodies.iter().map(|s| s.as_str()).collect();
    let v = parity("nested", NESTED, &refs);
    finish_ok(&v);
    let doms: Vec<&String> = v.iter().filter(|l| l.starts_with("dom=")).collect();
    for g in ["ok1", "ok2", "ok3"] {
        assert!(doms.iter().any(|d| d.contains(g)), "{g}: {v:?}");
    }
    for g in ["bad_item", "bad_item0", "bad_inner", "bad_pair"] {
        assert!(!doms.iter().any(|d| d.contains(g)), "{g} は通らない: {v:?}");
    }
}

/// 検査の関数が停止する（0 で割る）応答は、JS 出力と同じ停止の失敗になる。
#[test]
fn a_stop_in_the_check_function_matches_js() {
    let src = refined_greet().replace(
        "type Count = Int where 0 <= self && self <= 100;",
        "type Count = Int where 100 / self >= 1;",
    );
    let v = parity(
        "stop",
        &src,
        &[
            r#"{"greeting":"a","count":50}"#,
            r#"{"greeting":"b","count":0}"#,
        ],
    );
    // JS と一致する（`parity` が比べる）うえで、検査の関数の停止がマウントの失敗（停止の種類つき）として報告される。
    assert!(
        v.iter().any(|l| l.starts_with("status=")
            && l.contains("failure")
            && l.contains("DivisionByZero")),
        "{v:?}"
    );
}

/// 基底が `Unit` の篩型（`null` の応答）も、Wasm 出力で内部失敗にならず JS 出力と同じに通る。
#[test]
fn unit_based_refined_response_matches_js() {
    let src = refined_greet()
        .replacen(
            "type Count = Int where 0 <= self && self <= 100;",
            "type Count = Int where 0 <= self && self <= 100;\n\ntype Nothing = Unit where true;",
            1,
        )
        .replacen(
            "  count: Count,\n}",
            "  count: Count,\n  nothing: Nothing,\n}",
            1,
        );
    let v = parity(
        "unit",
        &src,
        &[
            r#"{"greeting":"a","count":50,"nothing":null}"#,
            r#"{"greeting":"b","count":101,"nothing":null}"#,
        ],
    );
    finish_ok(&v);
    let doms: Vec<&String> = v.iter().filter(|l| l.starts_with("dom=")).collect();
    assert!(doms.iter().any(|d| d.contains("\"a\"")), "{v:?}");
    assert!(doms.iter().any(|d| d.contains("decode")), "{v:?}");
}
