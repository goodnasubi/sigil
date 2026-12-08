//! Issue #901（P2-3 実装段 2、ADR 0041 決定 2・5）: クライアント側（`ClientProgram`・`client.mount`・`client.fetch`・
//! `client.fetch_auth`）の試験（Node.js の fake DOM とモックの `host.fetch`）。実サーバーとの疎通は後段。
//!
//! **Node.js の成功は実ブラウザでの動作を意味しない。** Node.js が無い環境ではこの試験は失敗する。

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");

const GREET: &str = include_str!("client_programs_901/greet.sigil");

/// `GREET` の応答の `count` を篩型 `Count`（0〜100）にしたもの。
fn refined_greet() -> String {
    let s = GREET.replacen(
        "struct GreetReq {",
        "type Count = Int where 0 <= self && self <= 100;\n\nstruct GreetReq {",
        1,
    );
    let s = s.replacen(
        "  greeting: String,\n  count: Int\n}",
        "  greeting: String,\n  count: Count\n}",
        1,
    );
    assert!(s.contains("count: Count"));
    s
}

const FAKE_DOM: &str = r#"
export function makeDom() {
  const st = { added: 0, removed: 0, creates: 0, sets: 0, focusCalls: 0 };
  const win = {};
  class Node_ { constructor(doc) { this.ownerDocument = doc; } }
  class Element extends Node_ {
    constructor(doc, tag) {
      super(doc); this.localName = tag; this.kids = []; this.attrs = {}; this.isConnected = false; this.ls = {};
      this.value = ""; this.checked = false; this.selectionStart = 0; this.selectionEnd = 0; this.selectionDirection = "none";
    }
    get firstChild() { return this.kids[0] ?? null; }
    setAttribute(k, v) { st.sets++; this.attrs[k] = v; }
    replaceChildren(...n) { this.kids = n; }
    addEventListener(t, f) { st.added++; (this.ls[t] ??= []).push(f); }
    removeEventListener(t, f) { st.removed++; this.ls[t] = (this.ls[t] ?? []).filter((x) => x !== f); }
    focus() { st.focusCalls++; this.ownerDocument.activeElement = this; }
    setSelectionRange(a, b, d) { this.selectionStart = a; this.selectionEnd = b; this.selectionDirection = d; }
  }
  class Text extends Node_ { constructor(doc, t) { super(doc); this.data = t; } }
  win.Element = Element;
  const doc = {
    defaultView: win, activeElement: null,
    location: { origin: "http://127.0.0.1:8080", href: "http://127.0.0.1:8080/app/index.html" },
    baseURI: "http://127.0.0.1:8080/app/index.html",
    createElement(t) { st.creates++; return new Element(doc, t); },
    createTextNode(t) { return new Text(doc, t); },
  };
  const root = new Element(doc, "div");
  root.isConnected = true;
  return { doc, win, root, st };
}
export function dump(n) {
  if (n.data !== undefined) return n.data;
  return `<${n.localName}>${n.kids.map(dump).join("")}</${n.localName}>`;
}
export function byId(n, id) {
  if (n.attrs && n.attrs.id === id) return n;
  for (const k of n.kids ?? []) { const r = byId(k, id); if (r) return r; }
  return null;
}
export function all(n, tag, acc = []) {
  if (n.localName === tag) acc.push(n);
  for (const k of n.kids ?? []) all(k, tag, acc);
  return acc;
}
export function live(n) {
  let c = 0;
  for (const k of Object.values(n.ls ?? {})) c += k.length;
  for (const k of n.kids ?? []) c += live(k);
  return c;
}
export function fire(el, type, extra) {
  const ev = Object.assign({ type, isComposing: false, preventDefault() { this.pd = (this.pd ?? 0) + 1; } }, extra ?? {});
  for (const f of [...(el.ls[type] ?? [])]) f(ev);
  return ev;
}
"#;

/// 場面のスクリプト（`default` で async 関数を export する）を実行し、`out` を `キー<TAB>JSON` で出す。
const DRIVER: &str = r#"
import { pathToFileURL } from "node:url";
import * as dom from "./fakedom.mjs";
const [mjs, sceneFile] = process.argv.slice(2);
const mod = await import(pathToFileURL(mjs).href);
const scene = (await import(pathToFileURL(sceneFile).href)).default;
const out = {};
const host = { log() {}, traceDrop(t) { (out.drops ??= []).push(t); } };
const d = dom.makeDom();
await scene({ mod, d, host, out, ...dom });
const flat = (o, pre = "") => {
  for (const [k, v] of Object.entries(o)) {
    if (v !== null && typeof v === "object" && !Array.isArray(v)) flat(v, pre + k + ".");
    else console.log(pre + k + "\t" + JSON.stringify(v));
  }
};
flat(out);
"#;

fn base(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sigil_client901_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("app")).unwrap();
    std::fs::write(d.join("fakedom.mjs"), FAKE_DOM).unwrap();
    std::fs::write(d.join("driver.mjs"), DRIVER).unwrap();
    d
}

fn cli(dir: &Path, args: &[&str]) -> Output {
    Command::new(SIGIL)
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

fn text(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

fn build_ui(dir: &Path, src: &str, extra: &[&str]) -> PathBuf {
    std::fs::write(dir.join("app/main.sigil"), src).unwrap();
    let mut args = vec!["build", "--emit", "js", "--ui", "--root", "."];
    args.extend_from_slice(extra);
    args.extend_from_slice(&["app/main.sigil", "start", "-o", "out.mjs"]);
    let o = cli(dir, &args);
    assert!(o.status.success(), "ビルドに失敗: {}", text(&o));
    dir.join("out.mjs")
}

struct Scene(std::collections::HashMap<String, String>);

impl Scene {
    fn raw(&self, k: &str) -> &str {
        self.0
            .get(k)
            .unwrap_or_else(|| panic!("キー {k} がない: {:?}", self.0))
    }
    fn eq(&self, k: &str, want: &str) {
        assert_eq!(self.raw(k), want, "{k}: {:?}", self.0);
    }
}

fn run(dir: &Path, mjs: &Path, scene_js: &str) -> Scene {
    std::fs::write(dir.join("scene.mjs"), scene_js).unwrap();
    let o = Command::new("node")
        .current_dir(dir)
        .arg("driver.mjs")
        .arg(mjs)
        .arg("scene.mjs")
        .output()
        .expect("node（ES module の実行環境）が必要");
    assert!(
        o.status.success(),
        "node が失敗: {}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    let mut m = std::collections::HashMap::new();
    for line in String::from_utf8(o.stdout).unwrap().lines() {
        let (k, v) = line.split_once('\t').unwrap();
        m.insert(k.to_string(), v.to_string());
    }
    Scene(m)
}

/// 共通の場面の道具: 名前を入れて「送信」を押し、通信の完了を待つ。
const PRELUDE: &str = r#"
const tick = () => new Promise((r) => setTimeout(r, 0));
const txt = (d, byId, id) => byId(d.root, id).kids[0].data;
const all2 = (d, all, tag) => all(d.root, tag);
"#;

fn scene(body: &str) -> String {
    format!("{PRELUDE}\nexport default async ({{ mod, d, host, out, byId, all, fire }}) => {{\n{body}\n}};\n")
}

#[test]
fn fetch_success_reduces_into_the_ui() {
    let dir = base("ok");
    let mjs = build_ui(&dir, GREET, &[]);
    let v = run(
        &dir,
        &mjs,
        &scene(
            r#"
  const calls = [];
  host.fetch = async (url, init) => {
    calls.push({ url, method: init.method, body: init.body ?? null, auth: init.headers["Authorization"] ?? null, ct: init.headers["Content-Type"] ?? null, cred: init.credentials, redirect: init.redirect });
    return { status: 200, text: async () => '{"greeting":"hi ' + JSON.parse(init.body).name + '","count":3}' };
  };
  const r = mod.mount(d.root, host);
  out.ok = r.ok;
  let el = byId(d.root, "name"); el.value = "ann"; fire(el, "input");
  fire(all(d.root, "button")[0], "click");
  out.pending = txt(d, byId, "out");
  await tick();
  out.after = txt(d, byId, "out");
  out.count = txt(d, byId, "n");
  out.call = calls[0];
  out.ncalls = calls.length;
  out.status = r.controller.status().state;
"#,
        ),
    );
    v.eq("ok", "true");
    v.eq("pending", "\"...\"");
    v.eq("after", "\"hi ann\"");
    v.eq("count", "\"3\"");
    v.eq("ncalls", "1");
    v.eq("call.url", "\"http://127.0.0.1:8080/api/greet\"");
    v.eq("call.method", "\"POST\"");
    v.eq("call.body", "\"{\\\"name\\\":\\\"ann\\\"}\"");
    v.eq("call.auth", "null");
    v.eq("call.ct", "\"application/json\"");
    v.eq("call.cred", "\"same-origin\"");
    v.eq("call.redirect", "\"error\"");
    v.eq("status", "\"running\"");
}

#[test]
fn fetch_auth_adds_the_bearer_header() {
    let dir = base("auth");
    let mjs = build_ui(&dir, GREET, &[]);
    let v = run(
        &dir,
        &mjs,
        &scene(
            r#"
  const calls = [];
  host.fetch = async (url, init) => {
    calls.push(init.headers["Authorization"] ?? null);
    return { status: 200, text: async () => '{"greeting":"ok","count":1}' };
  };
  mod.mount(d.root, host);
  fire(all(d.root, "button")[1], "click");
  await tick();
  out.auth = calls[0];
  out.after = txt(d, byId, "out");
"#,
        ),
    );
    v.eq("auth", "\"Bearer tok.en\"");
    v.eq("after", "\"ok\"");
}

#[test]
fn invalid_token_is_reduced_before_any_request() {
    for (tag, tok) in [
        ("empty", ""),
        ("space", "bad token"),
        ("ctl", "a\\nb"),
        ("nonascii", "ｔｏｋ"),
    ] {
        let dir = base(&format!("tok-{tag}"));
        let src = GREET.replace("token: \"tok.en\"", &format!("token: \"{tok}\""));
        assert_ne!(src, GREET);
        let mjs = build_ui(&dir, &src, &[]);
        let v = run(
            &dir,
            &mjs,
            &scene(
                r#"
  let n = 0;
  host.fetch = async () => { n++; return { status: 200, text: async () => "{}" }; };
  const r = mod.mount(d.root, host);
  fire(all(d.root, "button")[1], "click");
  await tick();
  out.after = txt(d, byId, "out");
  out.n = n;
  out.status = r.controller.status().state;
"#,
            ),
        );
        v.eq("after", "\"token\"");
        v.eq("n", "0");
        v.eq("status", "\"running\"");
    }
}

#[test]
fn network_status_and_decode_errors_are_reduced() {
    let dir = base("errs");
    let mjs = build_ui(&dir, GREET, &[]);
    let v = run(
        &dir,
        &mjs,
        &scene(
            r#"
  const r = mod.mount(d.root, host);
  const send = async (impl) => {
    host.fetch = impl;
    fire(all(d.root, "button")[0], "click");
    await tick();
    return txt(d, byId, "out");
  };
  const okBody = (t) => async () => ({ status: 200, text: async () => t });
  out.network = await send(async () => { throw new Error("down"); });
  out.rejected = await send(() => Promise.reject(new Error("x")));
  out.s500 = await send(async () => ({ status: 500, text: async () => "boom" }));
  out.s404 = await send(async () => ({ status: 404, text: async () => "" }));
  out.s204 = await send(async () => ({ status: 204, text: async () => "" }));
  out.badjson = await send(okBody("not json"));
  out.missing = await send(okBody('{"greeting":"a"}'));
  out.extra = await send(okBody('{"greeting":"a","count":1,"x":2}'));
  out.wrongType = await send(okBody('{"greeting":1,"count":1}'));
  out.floatInt = await send(okBody('{"greeting":"a","count":1.5}'));
  out.bigInt = await send(okBody('{"greeting":"a","count":9007199254740993}'));
  out.strInt = await send(okBody('{"greeting":"a","count":"1"}'));
  out.array = await send(okBody('[]'));
  out.nul = await send(okBody('null'));
  out.huge = await send(okBody('{"greeting":"' + "a".repeat(1048577) + '","count":1}'));
  out.recovered = await send(okBody('{"greeting":"fine","count":2}'));
  out.status = r.controller.status().state;
"#,
        ),
    );
    v.eq("network", "\"network\"");
    v.eq("rejected", "\"network\"");
    v.eq("s500", "\"500\"");
    v.eq("s404", "\"404\"");
    v.eq("s204", "\"204\"");
    for k in [
        "badjson",
        "missing",
        "extra",
        "wrongType",
        "floatInt",
        "bigInt",
        "strInt",
        "array",
        "nul",
        "huge",
    ] {
        v.eq(k, "\"decode\"");
    }
    v.eq("recovered", "\"fine\"");
    v.eq("status", "\"running\"");
}

#[test]
fn completion_after_dispose_is_dropped_silently() {
    let dir = base("dispose");
    let mjs = build_ui(&dir, GREET, &[]);
    let v = run(
        &dir,
        &mjs,
        &scene(
            r#"
  let release;
  host.fetch = () => new Promise((res) => { release = res; });
  const r = mod.mount(d.root, host);
  fire(all(d.root, "button")[0], "click");
  const d1 = r.controller.dispose();
  out.disposed = d1.ok;
  release({ status: 200, text: async () => '{"greeting":"late","count":1}' });
  await tick();
  out.status = r.controller.status().state;
  out.failure = r.controller.status().failure ?? null;
  out.kids = d.root.kids.length;
"#,
        ),
    );
    v.eq("disposed", "true");
    v.eq("status", "\"disposed\"");
    v.eq("failure", "null");
    v.eq("kids", "0");
}

#[test]
fn client_programs_are_rejected_outside_the_ui_build() {
    let dir = base("noui");
    std::fs::write(dir.join("app/main.sigil"), GREET).unwrap();
    let o = cli(
        &dir,
        &[
            "build",
            "--emit",
            "js",
            "--root",
            ".",
            "app/main.sigil",
            "start",
            "-o",
            "out.mjs",
        ],
    );
    assert!(!o.status.success(), "{}", text(&o));
    assert!(!dir.join("out.mjs").exists());
}

#[test]
fn refined_response_values_are_checked_and_violations_are_rejected() {
    let dir = base("refined");
    let mjs = build_ui(&dir, &refined_greet(), &[]);
    let v = run(
        &dir,
        &mjs,
        &scene(
            r#"
  const r = mod.mount(d.root, host);
  const send = async (t) => {
    host.fetch = async () => ({ status: 200, text: async () => t });
    fire(all(d.root, "button")[0], "click");
    await tick();
    return txt(d, byId, "out") + ":" + txt(d, byId, "n");
  };
  out.ok = await send('{"greeting":"a","count":50}');
  out.low = await send('{"greeting":"b","count":0}');
  out.high = await send('{"greeting":"c","count":100}');
  out.over = await send('{"greeting":"d","count":101}');
  out.neg = await send('{"greeting":"e","count":-1}');
  out.after = await send('{"greeting":"f","count":7}');
  out.status = r.controller.status().state;
"#,
        ),
    );
    v.eq("ok", "\"a:50\"");
    v.eq("low", "\"b:0\"");
    v.eq("high", "\"c:100\"");
    // 違反した応答は `DecodeError` として還元され、model は直前の値（`decode` の表示）に変わる。
    v.eq("over", "\"decode:100\"");
    v.eq("neg", "\"decode:100\"");
    v.eq("after", "\"f:7\"");
    v.eq("status", "\"running\"");
}

const SHAPES: &str = r#"module app.main
  targets browser
  trust none

enum Shape {
  Dot,
  Circle(Int),
  Pair(Int, String)
}

struct Inner {
  tag: String
}

struct Out {
  name: Option<String>,
  items: List<Int>,
  shape: Shape,
  pair: (Int, Bool),
  inner: Inner,
  unit: Unit,
  ratio: Float
}

struct Model {
  shown: String
}

enum Event {
  Go,
  Got(Result<Out, ClientError>)
}

fn to_got(r: Result<Out, ClientError>) -> Event
  intent "結果をイベントにする"
  requires none
  ensures none
  effects none
{
  return Event.Got(r);
}

fn view(m: &Model) -> UiNode<Event>
  intent "表示する"
  requires none
  ensures none
  effects none
{
  let mut a = List.new();
  a.push(ui.id("out"));
  let mut k = List.new();
  k.push(ui.text(m.shown.clone()));
  let mut b = List.new();
  b.push(ui.on_click(Event.Go));
  let mut bk = List.new();
  bk.push(ui.text("go"));
  let mut top = List.new();
  top.push(ui.element(UiTag.Button, b, bk));
  top.push(ui.element(UiTag.Span, a, k));
  return ui.element(UiTag.Div, List.new(), top);
}

fn update(m: &mut Model, e: Event) -> Unit
  intent "結果を表示に反映する"
  requires none
  ensures none
  effects none
{
  match e {
    Event.Go => {}
    Event.Got(r) => {
      match r {
        Ok(o) => {
          match o.shape {
            Shape.Dot => {
              m.shown = "dot";
            }
            Shape.Circle(rad) => {
              m.shown = "circle";
            }
            Shape.Pair(num, word) => {
              m.shown = word;
            }
          }
        }
        Err(ClientError.DecodeError) => {
          m.shown = "decode";
        }
        Err(_) => {
          m.shown = "other";
        }
      }
    }
  }
}

fn effect(m: &Model, e: Event) -> Unit
  intent "要求を発行する"
  requires none
  ensures none
  effects net.client
{
  match e {
    Event.Go => {
      let ep = client.endpoint("/api/shapes", HttpMethod.Get);
      client.fetch(&ep, Shape.Pair(7, "x"), to_got);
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
  return client.mount(root, Model { shown: "" }, ClientProgram { program: UiProgram { view: view, update: update }, effect: effect });
}
"#;

#[test]
fn json_shapes_round_trip_and_get_sends_the_request_in_the_query() {
    let dir = base("shapes");
    let mjs = build_ui(&dir, SHAPES, &[]);
    let v = run(
        &dir,
        &mjs,
        &scene(
            r#"
  const calls = [];
  const r = mod.mount(d.root, host);
  const send = async (t) => {
    host.fetch = async (url, init) => { calls.push({ url, method: init.method, body: init.body ?? null }); return { status: 200, text: async () => t }; };
    fire(all(d.root, "button")[0], "click");
    await tick();
    return txt(d, byId, "out");
  };
  const good = { name: { Some: ["n"] }, items: [1, 2], shape: { Pair: [5, "y"] }, pair: [3, true], inner: { tag: "t" }, unit: null, ratio: 0.5 };
  out.good = await send(JSON.stringify(good));
  out.dot = await send(JSON.stringify({ ...good, name: "None", shape: "Dot" }));
  out.circle = await send(JSON.stringify({ ...good, shape: { Circle: [9] } }));
  out.call = calls[0];
  out.badArm = await send(JSON.stringify({ ...good, shape: "Square" }));
  out.badArity = await send(JSON.stringify({ ...good, shape: { Circle: [1, 2] } }));
  out.twoArms = await send(JSON.stringify({ ...good, shape: { Circle: [1], Dot: [] } }));
  out.unitArmAsObject = await send(JSON.stringify({ ...good, shape: { Dot: [] } }));
  out.tuple = await send(JSON.stringify({ ...good, pair: [3] }));
  out.unit = await send(JSON.stringify({ ...good, unit: 0 }));
  out.inf = await send(JSON.stringify(good).replace('"ratio":0.5', '"ratio":1e999'));
  out.ninf = await send(JSON.stringify(good).replace('"ratio":0.5', '"ratio":-1e999'));
  out.status = r.controller.status().state;
"#,
        ),
    );
    v.eq("call.method", "\"GET\"");
    let q = v.raw("call.url").to_string();
    assert!(
        q.starts_with("\"http://127.0.0.1:8080/api/shapes?req="),
        "{q}"
    );
    assert!(
        q.contains(&"%7B%22Pair%22%3A%5B7%2C%22x%22%5D%7D".to_string()),
        "{q}"
    );
    v.eq("call.body", "null");
    v.eq("good", "\"y\"");
    v.eq("dot", "\"dot\"");
    v.eq("circle", "\"circle\"");
    for k in [
        "badArm",
        "badArity",
        "twoArms",
        "unitArmAsObject",
        "tuple",
        "unit",
    ] {
        v.eq(k, "\"decode\"");
    }
    v.eq("status", "\"running\"");
}

#[test]
fn server_side_operations_and_the_fullstack_cli_are_explicitly_unsupported() {
    // サーバー側（`server.*`）と `sigil build --target fullstack` は後段。代替実行せず、未対応として拒否する。
    let dir = base("later");
    std::fs::write(
        dir.join("app/main.sigil"),
        "module app.main\n  targets server\n  trust none\n\nfn start() -> Int\n  intent \"x\"\n  requires none\n  ensures none\n  effects none\n{\n  let mut r = server.router();\n  return 1;\n}\n",
    )
    .unwrap();
    let o = cli(&dir, &["check", "--root", ".", "app/main.sigil"]);
    assert!(!o.status.success(), "{}", text(&o));
    assert!(text(&o).contains("server"), "{}", text(&o));
    let o = cli(
        &dir,
        &[
            "build",
            "--target",
            "fullstack",
            "--root",
            ".",
            "app/main.sigil",
        ],
    );
    assert!(!o.status.success(), "{}", text(&o));
    assert!(!dir.join("dist").exists());
}

#[test]
fn event_type_of_to_event_must_match_the_mount_event_type() {
    // `to_event` が `Int` を返す（マウントの `E` は `Event`）形は、生成前に拒否する（レビュー P1-1）。
    let dir = base("emismatch");
    let src = GREET
        .replacen(
            "fn name_event(",
            "fn bad_event(r: Result<GreetResp, ClientError>) -> Int\n  intent \"取り違えた型\"\n  requires none\n  ensures none\n  effects none\n{\n  return 1;\n}\n\nfn name_event(",
            1,
        )
        .replacen("client.fetch(&ep, GreetReq { name: m.name.clone() }, to_done)", "client.fetch(&ep, GreetReq { name: m.name.clone() }, bad_event)", 1);
    assert!(src.contains("bad_event)"));
    std::fs::write(dir.join("app/main.sigil"), src).unwrap();
    let o = cli(
        &dir,
        &[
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
        ],
    );
    assert!(!o.status.success(), "{}", text(&o));
    assert!(text(&o).contains("一致しない"), "{}", text(&o));
    assert!(!dir.join("out.mjs").exists());
}

#[test]
fn bare_refined_response_types_are_rejected_not_silently_unchecked() {
    // 応答の型が篩型そのもの・容器に包まれた篩型だと検査を付けられない。黙って外さず拒否する（レビュー P1-2）。
    for (tag, resp) in [
        ("direct", "Count"),
        ("list", "List<Count>"),
        ("option", "Option<Count>"),
        ("tuple", "(Count, Bool)"),
    ] {
        let dir = base(&format!("bare-{tag}"));
        let a = SHAPES.find("        Ok(o) => {").unwrap();
        let b = SHAPES.find("        Err(ClientError.DecodeError)").unwrap();
        let mut src = String::new();
        src.push_str(&SHAPES[..a]);
        src.push_str("        Ok(o) => {\n          m.shown = \"ok\";\n        }\n");
        src.push_str(&SHAPES[b..]);
        let src = src
            .replace(
                "Result<Out, ClientError>",
                &format!("Result<{resp}, ClientError>"),
            )
            .replacen(
                "enum Shape {",
                "type Count = Int where 0 <= self && self <= 100;\n\nenum Shape {",
                1,
            );
        std::fs::write(dir.join("app/main.sigil"), &src).unwrap();
        let o = cli(
            &dir,
            &[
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
            ],
        );
        assert!(!o.status.success(), "{tag}: {}", text(&o));
        assert!(text(&o).contains("応答の型に篩型"), "{tag}: {}", text(&o));
        assert!(!dir.join("out.mjs").exists(), "{tag}");
    }
}

#[test]
fn urls_are_origin_based_and_paths_with_query_or_fragment_never_leave() {
    let dir = base("origin");
    let src = GREET.replacen("\"/api/greet\"", "\"/api/g#x\"", 1);
    assert!(src.contains("g#x"));
    let mjs = build_ui(&dir, &src, &[]);
    let v = run(
        &dir,
        &mjs,
        &scene(
            r#"
  let n = 0;
  host.fetch = async () => { n++; return { status: 200, text: async () => "{}" }; };
  mod.mount(d.root, host);
  fire(all(d.root, "button")[1], "click");
  await tick();
  out.after = txt(d, byId, "out");
  out.n = n;
"#,
        ),
    );
    v.eq("after", "\"network\"");
    v.eq("n", "0");
}

#[test]
fn programs_with_two_different_mount_event_types_are_rejected() {
    // `E` の違うマウントが複数あると、結果イベントの配送先を型で結べない（レビュー P1-1 残存）。
    let dir = base("twomounts");
    let src = GREET.to_string()
        + "\nenum Other {\n  Nop\n}\n\nfn view2(m: &Model) -> UiNode<Other>\n  intent \"別のマウントの view\"\n  requires none\n  ensures none\n  effects none\n{\n  return ui.text(m.out.clone());\n}\n\nfn update2(m: &mut Model, e: Other) -> Unit\n  intent \"何もしない\"\n  requires none\n  ensures none\n  effects none\n{\n}\n\nfn effect2(m: &Model, e: Other) -> Unit\n  intent \"何もしない\"\n  requires none\n  ensures none\n  effects none\n{\n}\n\nfn start2(root: UiRoot) -> Result<UiMount, UiError>\n  intent \"別のマウント\"\n  requires none\n  ensures none\n  effects dom\n{\n  return client.mount(root, Model { name: \"\", out: \"\", n: 0, token: \"t\" }, ClientProgram { program: UiProgram { view: view2, update: update2 }, effect: effect2 });\n}\n\nfn both(root: UiRoot) -> Result<UiMount, UiError>\n  intent \"どちらかをマウントする\"\n  requires none\n  ensures none\n  effects dom\n{\n  if 1 == 2 {\n    return start(root);\n  }\n  return start2(root);\n}\n";
    std::fs::write(dir.join("app/main.sigil"), &src).unwrap();
    let o = cli(
        &dir,
        &[
            "build",
            "--emit",
            "js",
            "--ui",
            "--root",
            ".",
            "app/main.sigil",
            "both",
            "-o",
            "out.mjs",
        ],
    );
    assert!(!o.status.success(), "{}", text(&o));
    assert!(text(&o).contains("異なるマウント"), "{}", text(&o));
    assert!(!dir.join("out.mjs").exists());
}
