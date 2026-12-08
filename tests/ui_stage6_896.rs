//! Issue #896（P2-2 実装段 6、ADR 0040 決定 4・5・7）: 入力検証例・一覧更新例・origin 基準の URL 解決・checkbox の
//! 境界・composition 直後の `input` の二重配送防止の試験（Node.js の fake DOM）。
//!
//! 実ブラウザでの三例（カウンター・入力検証・一覧更新）の確認は `tests/ui_browser_892.rs`・`tests/ui_browser_896.rs`。
//! **Node.js の成功は実ブラウザでの動作を意味しない。** Node.js が無い環境ではこの試験は失敗する。

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");

const VALIDATION: &str = include_str!("ui_programs_896/validation.sigil");
const LIST: &str = include_str!("ui_programs_896/list.sigil");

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
    let d = std::env::temp_dir().join(format!("sigil_ui896_{tag}_{}", std::process::id()));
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
    fn s(&self, k: &str) -> String {
        let r = self.raw(k);
        assert!(r.starts_with('"'), "{k} は文字列でない: {r}");
        r[1..r.len() - 1].replace("\\\"", "\"")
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

// ---------------------------------------------------------------- 入力検証の例

#[test]
fn validation_example_reports_errors_in_the_model() {
    let dir = base("validation");
    let mjs = build_ui(&dir, VALIDATION, &[]);
    let v = run(
        &dir,
        &mjs,
        r#"
export default async ({ mod, d, host, out, byId, fire, dump }) => {
  const r = mod.mount(d.root, host);
  out.ok = r.ok;
  const err = () => byId(d.root, "error").kids[0].data;
  const saved = () => byId(d.root, "saved").kids[0].data;
  const type = (s) => { const el = byId(d.root, "age"); el.value = s; fire(el, "input"); };
  const cases = ["", "abc", "-1", "0", "150", "151", "42", " 42 ", "4 2", "99999999999999999999", "9223372036854775807", "9223372036854775808", "-9223372036854775808", "-9223372036854775809", "０"];
  out.cases = [];
  for (const c of cases) { type(c); out.cases.push(JSON.stringify(c) + "=>" + err() + ":" + byId(d.root, "age").value); }
  // 同意なしの送信は保存せずエラー、同意ありで有効なら保存。submit は常に preventDefault（暗黙の通信・遷移なし）。
  type("42");
  let f = byId(d.root, "form");
  let e1 = fire(f, "submit");
  out.noConsent = err() + ":" + saved() + ":pd=" + e1.pd;
  const c = byId(d.root, "agree"); c.checked = true; fire(c, "change");
  out.checked = byId(d.root, "agree").checked;
  f = byId(d.root, "form");
  const e2 = fire(f, "submit");
  out.consent = "[" + err() + "]:" + saved() + ":pd=" + e2.pd;
  type("200");
  out.invalidSubmit = err();
  const e3 = fire(byId(d.root, "form"), "submit");
  out.invalidSubmit2 = err() + ":" + saved() + ":pd=" + e3.pd;
  // チェック状態は再描画しても保たれる。
  out.stillChecked = byId(d.root, "agree").checked;
  // focus と選択範囲: 入力中に保たれる。
  const el = byId(d.root, "age");
  el.focus();
  el.value = "123"; el.selectionStart = 1; el.selectionEnd = 2; el.selectionDirection = "forward"; fire(el, "input");
  const n = byId(d.root, "age");
  out.focus = (d.doc.activeElement === n) + ":" + n.selectionStart + "-" + n.selectionEnd + ":" + n.selectionDirection;
  // IME: 確定値で検証される。中間 input は検証しない（エラー欄は変わらない）。
  const ime = byId(d.root, "age");
  const before = err();
  fire(ime, "compositionstart");
  ime.value = "9"; fire(ime, "input", { isComposing: true });
  out.imeMid = (err() === before);
  ime.value = "99"; fire(ime, "compositionend");
  out.imeEnd = "[" + err() + "]:" + byId(d.root, "age").value;
};
"#,
    );
    v.eq("ok", "true");
    let cases = v.raw("cases").to_string();
    for want in [
        "\"\"=>数値でない:",
        "\"abc\"=>数値でない:abc",
        "\"-1\"=>範囲外:-1",
        "\"0\"=>:0",
        "\"150\"=>:150",
        "\"151\"=>範囲外:151",
        "\"42\"=>:42",
        // 空白つき・途中に空白・全角は `parse_int` が失敗する（検証は update 側。UI の type 表示は根拠にしない）。
        "\" 42 \"=>数値でない: 42 ",
        "\"4 2\"=>数値でない:4 2",
        // i64 を超える数字文字列は `parse_int` の失敗（置換や丸めをしない）。
        "\"99999999999999999999\"=>数値でない:99999999999999999999",
        "\"9223372036854775807\"=>範囲外:9223372036854775807",
        "\"9223372036854775808\"=>数値でない:9223372036854775808",
        "\"-9223372036854775808\"=>範囲外:-9223372036854775808",
        "\"-9223372036854775809\"=>数値でない:-9223372036854775809",
        "\"０\"=>数値でない:０",
    ] {
        assert!(
            cases.contains(&want.replace('"', "\\\"")),
            "{want} が結果にない: {cases}"
        );
    }
    v.eq("noConsent", "\"同意が必要:0:pd=1\"");
    v.eq("checked", "true");
    v.eq("consent", "\"[]:1:pd=1\"");
    v.eq("invalidSubmit", "\"範囲外\"");
    v.eq("invalidSubmit2", "\"範囲外:1:pd=1\"");
    v.eq("stillChecked", "true");
    v.eq("focus", "\"true:1-2:forward\"");
    v.eq("imeMid", "true");
    v.eq("imeEnd", "\"[範囲外]:99\"".replace("範囲外", "").as_str());
}

// ---------------------------------------------------------------- 一覧更新の例

#[test]
fn list_example_adds_removes_reorders_and_ignores_stale_elements() {
    let dir = base("list");
    let mjs = build_ui(&dir, LIST, &[]);
    let v = run(
        &dir,
        &mjs,
        r#"
export default async ({ mod, d, host, out, all, fire, live }) => {
  const r = mod.mount(d.root, host);
  out.ok = r.ok;
  const rows = () => all(d.root, "li").map((li) => li.kids[0].data).join(",");
  const btn = (name) => all(d.root, "button").find((b) => b.kids[0].data === name);
  const rowBtn = (i, name) => all(d.root, "li")[i].kids.find((k) => k.localName === "button" && k.kids[0].data === name);
  fire(btn("追加"), "click"); fire(btn("追加"), "click"); fire(btn("追加"), "click"); fire(btn("追加"), "click");
  out.added = rows();
  // 古い要素（再描画で置き換わった「追加」ボタン）の通知は届かない。
  const stale = btn("追加");
  const staleFn = stale.ls.click[0];
  fire(btn("追加"), "click");
  out.added5 = rows();
  staleFn({ type: "click", preventDefault() {} });
  out.afterStale = rows();
  // 削除（2 番目）→ 新しい要素だけが反応する。
  const oldRemove = rowBtn(1, "削除").ls.click[0];
  fire(rowBtn(1, "削除"), "click");
  out.removed = rows();
  oldRemove({ type: "click", preventDefault() {} });
  out.removedStale = rows();
  // 先頭へ（末尾の項目）。
  const last = all(d.root, "li").length - 1;
  fire(rowBtn(last, "先頭へ"), "click");
  out.first = rows();
  fire(btn("逆順"), "click");
  out.reversed = rows();
  fire(btn("逆順"), "click");
  out.reversed2 = rows();
  // 全部消す。
  while (all(d.root, "li").length > 0) fire(rowBtn(0, "削除"), "click");
  out.empty = rows() + "|" + all(d.root, "li").length;
  out.live = live(d.root);
  out.status = r.controller.status().state;
};
"#,
    );
    v.eq("ok", "true");
    v.eq("added", "\"1,2,3,4\"");
    v.eq("added5", "\"1,2,3,4,5\"");
    v.eq("afterStale", "\"1,2,3,4,5\"");
    v.eq("removed", "\"1,3,4,5\"");
    v.eq("removedStale", "\"1,3,4,5\"");
    v.eq("first", "\"5,1,3,4\"");
    v.eq("reversed", "\"4,3,1,5\"");
    v.eq("reversed2", "\"5,1,3,4\"");
    v.eq("empty", "\"|0\"");
    // 残る登録は「追加」「逆順」の 2 件だけ。
    v.eq("live", "2");
    v.eq("status", "\"running\"");
}

// ---------------------------------------------------------------- origin 基準の URL 解決

/// 与えた生の URL 文字列をリンクにする（`ui.url` が拒否したものは "bad" の文字にする）木。
const LINKS: &str = r##"module app.main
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
  intent "リンクの一覧を表示する"
  requires none
  ensures none
  effects none
{
  let mut k = List.new();
  k.push(link("/docs?a=1#top"));
  k.push(link("#frag"));
  k.push(link("javascript:alert(1)"));
  k.push(link("data:text/html,x"));
  k.push(link("https://evil.example/x"));
  k.push(link("//evil.example/x"));
  k.push(link("/\\evil.example"));
  let mut ba = List.new();
  ba.push(ui.on_click(Event.Bump));
  k.push(ui.element(UiTag.Button, ba, List.new()));
  return ui.element(UiTag.Div, List.new(), k);
}

fn update(m: &mut Model, e: Event) -> Unit
  intent "何もしない"
  requires none
  ensures none
  effects none
{
  m.n = m.n + 1;
}

fn start(root: UiRoot) -> Result<UiMount, UiError>
  intent "マウントする"
  requires none
  ensures none
  effects dom
{
  return ui.mount(root, Model { n: 0 }, UiProgram { view: view, update: update });
}
"##;

#[test]
fn hrefs_resolve_against_the_document_origin_and_ignore_the_base_url() {
    let dir = base("links");
    let mjs = build_ui(&dir, LINKS, &[]);
    let v = run(
        &dir,
        &mjs,
        r#"
export default async ({ mod, d, host, out, all, dump }) => {
  // <base href> に相当する baseURI が別 origin でも、解決先は document の location を基準にする。
  d.doc.baseURI = "https://evil.example/other/";
  const r = mod.mount(d.root, host);
  out.ok = r.ok;
  out.hrefs = all(d.root, "a").map((a) => a.attrs.href).join(" ");
  out.dom = dump(d.root);
};
"#,
    );
    v.eq("ok", "true");
    // 許可された二件だけがリンクになり、document の origin とパスで絶対化される（base URL には依存しない）。
    v.eq(
        "hrefs",
        "\"http://127.0.0.1:8080/docs?a=1#top http://127.0.0.1:8080/app/index.html#frag\"",
    );
    // `javascript:`・`data:`・外部 origin・`//`・バックスラッシュは `ui.url` が拒否し、リンクにならない。
    assert_eq!(v.s("dom").matches("bad").count(), 5, "{:?}", v.0);
}

#[test]
fn unresolvable_or_cross_origin_hrefs_are_rejected_before_any_dom_update() {
    let dir = base("linksfail");
    let mjs = build_ui(&dir, LINKS, &[]);
    let v = run(
        &dir,
        &mjs,
        r#"
export default async ({ mod, d, host, out, all, dump }) => {
  // 1) 解決の結果が別 origin になる（URL の実装が外部 origin を返す）→ 描画前に InvalidUrl。
  const win = d.win;
  const Real = URL;
  win.URL = class { constructor(v, base) { return v === d.doc.location.href ? new Real(v) : new Real("https://evil.example/x"); } };
  const r1 = mod.mount(d.root, host);
  out.cross = r1.ok + ":" + (r1.ok ? "" : r1.failure.error);
  out.crossCreates = d.st.creates + ":" + d.st.sets;
  // 2) document の origin が opaque（"null"。file:// など）→ 同じく InvalidUrl。
  delete win.URL;
  d.doc.location = { origin: "null", href: "file:///app/index.html" };
  const r2 = mod.mount(d.root, host);
  out.opaque = r2.ok + ":" + (r2.ok ? "" : r2.failure.error);
  out.opaqueCreates = d.st.creates + ":" + d.st.sets;
  out.kids = d.root.kids.length;
};
"#,
    );
    v.eq("cross", "\"false:InvalidUrl\"");
    v.eq("crossCreates", "\"0:0\"");
    v.eq("opaque", "\"false:InvalidUrl\"");
    v.eq("opaqueCreates", "\"0:0\"");
    v.eq("kids", "0");
}

// ---------------------------------------------------------------- checkbox の境界・composition 直後の input

const FORM: &str = r#"module app.main
  targets browser
  trust none

struct Model {
  text: String,
  flag: Bool,
  n: Int
}

enum Event {
  Typed(String),
  Checked(Bool)
}

fn on_text(s: String) -> Event
  intent "入力文字列から Event を作る"
  requires none
  ensures none
  effects none
{
  return Event.Typed(s);
}

fn on_flag(b: Bool) -> Event
  intent "真偽から Event を作る"
  requires none
  ensures none
  effects none
{
  return Event.Checked(b);
}

fn view(m: &Model) -> UiNode<Event>
  intent "入力欄とチェックボックスと配送回数を表示する"
  requires none
  ensures none
  effects none
{
  let mut ia = List.new();
  ia.push(ui.id("name"));
  ia.push(ui.value(m.text.clone()));
  ia.push(ui.on_input(UiInputMap { event: on_text }));
  let mut ca = List.new();
  ca.push(ui.id("ok"));
  ca.push(ui.input_kind(UiInputKind.Checkbox));
  ca.push(ui.checked(m.flag));
  ca.push(ui.on_check(UiCheckMap { event: on_flag }));
  let mut sa = List.new();
  sa.push(ui.id("out"));
  let mut sk = List.new();
  sk.push(ui.text(ui.display(&m.n)));
  sk.push(ui.text("|"));
  sk.push(ui.text(m.text.clone()));
  let mut k = List.new();
  k.push(ui.element(UiTag.Span, sa, sk));
  k.push(ui.element(UiTag.Input, ia, List.new()));
  k.push(ui.element(UiTag.Input, ca, List.new()));
  return ui.element(UiTag.Div, List.new(), k);
}

fn update(m: &mut Model, e: Event) -> Unit
  intent "配送のたびに回数を数える"
  requires none
  ensures none
  effects none
{
  match e {
    Event.Typed(s) => {
      m.text = s;
      m.n = m.n + 1;
    }
    Event.Checked(b) => {
      m.flag = b;
      m.n = m.n + 1;
    }
  }
}

fn start(root: UiRoot) -> Result<UiMount, UiError>
  intent "マウントする"
  requires none
  ensures none
  effects dom
{
  return ui.mount(root, Model { text: "", flag: false, n: 0 }, UiProgram { view: view, update: update });
}
"#;

#[test]
fn non_boolean_checked_values_are_boundary_failures() {
    let dir = base("checked");
    let mjs = build_ui(&dir, FORM, &["--trace-drops"]);
    for (name, js) in [
        ("文字列", "\"yes\""),
        ("数値", "1"),
        ("undefined", "undefined"),
    ] {
        let v = run(
            &dir,
            &mjs,
            &format!(
                r#"
export default async ({{ mod, d, host, out, byId, fire, live, dump }}) => {{
  const r = mod.mount(d.root, host);
  const c = byId(d.root, "ok");
  c.checked = {js};
  fire(c, "change");
  const st = r.controller.status();
  out.state = st.state;
  out.kind = st.failure.kind;
  out.live = live(d.root);
  out.kids = d.root.kids.length;
  out.removed = d.st.removed === d.st.added;
  out.drops = (out.drops ?? []).length;
}};
"#
            ),
        );
        v.eq("state", "\"failed\"");
        v.eq("kind", "\"host\"");
        v.eq("live", "0");
        v.eq("kids", "0");
        v.eq("removed", "true");
        let _ = name;
    }
    // 真偽値なら通常どおり（丸めなし）。
    let v = run(
        &dir,
        &mjs,
        r#"
export default async ({ mod, d, host, out, byId, fire, dump }) => {
  const r = mod.mount(d.root, host);
  const c = byId(d.root, "ok"); c.checked = true; fire(c, "change");
  out.dom = byId(d.root, "out").kids.map((k) => k.data).join("");
  out.checked = byId(d.root, "ok").checked;
};
"#,
    );
    v.eq("dom", "\"1|\"");
    v.eq("checked", "true");
}

#[test]
fn input_right_after_compositionend_is_not_delivered_twice() {
    let dir = base("ime");
    let mjs = build_ui(&dir, FORM, &[]);
    let v = run(
        &dir,
        &mjs,
        r#"
export default async ({ mod, d, host, out, byId, fire }) => {
  const r = mod.mount(d.root, host);
  const n = () => byId(d.root, "out").kids.map((k) => k.data).join("");
  // compositionstart → 中間 input → compositionend → 後続 input（旧要素・新要素のどちらへ届いても一回だけ配送）。
  let el = byId(d.root, "name");
  el.focus();
  fire(el, "compositionstart");
  el.value = "に"; fire(el, "input", { isComposing: true });
  el.value = "にほ"; fire(el, "input", { isComposing: true });
  out.mid = n();
  el.value = "日本"; fire(el, "compositionend");
  out.end = n();
  fire(el, "input", { isComposing: false }); // 旧要素（旧世代）への後続 input
  out.oldTrailing = n();
  let fresh = byId(d.root, "name");
  out.sameEl = fresh === el;
  fire(fresh, "input", { isComposing: false }); // focus 復元先の新要素への後続 input（値は確定値のまま）
  out.freshTrailing = n();
  // 次の本物の入力は配送される。
  fresh = byId(d.root, "name");
  fresh.value = "日本語"; fire(fresh, "input");
  out.next = n();
  // 確定の後に値が変わっていない input を一回無視した後は、同じ値の input でも通常どおり配送される。
  fresh = byId(d.root, "name");
  fire(fresh, "input");
  out.again = n();
  // 別の確定: compositionend の後に値が変わった input は配送される（ユーザーの続きの入力）。
  fresh = byId(d.root, "name");
  fire(fresh, "compositionstart");
  fresh.value = "日本語あ"; fire(fresh, "compositionend");
  out.commit2 = n();
  fresh = byId(d.root, "name");
  fresh.value = "日本語あい"; fire(fresh, "input");
  out.typed = n();
};
"#,
    );
    v.eq("mid", "\"0|\"");
    v.eq("end", "\"1|日本\"");
    v.eq("oldTrailing", "\"1|日本\"");
    v.eq("sameEl", "false");
    v.eq("freshTrailing", "\"1|日本\"");
    v.eq("next", "\"2|日本語\"");
    v.eq("again", "\"3|日本語\"");
    v.eq("commit2", "\"4|日本語あ\"");
    v.eq("typed", "\"5|日本語あい\"");
}

// ---------------------------------------------------------------- 拒否の維持・生成コードの検査

#[test]
fn ui_examples_are_rejected_outside_ui_mode_without_touching_outputs() {
    let dir = base("outside");
    for (name, src) in [("validation", VALIDATION), ("list", LIST)] {
        std::fs::write(dir.join("app/main.sigil"), src).unwrap();
        std::fs::write(dir.join("out.mjs"), "SENTINEL").unwrap();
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
        assert_eq!(o.status.code(), Some(1), "{name}: {}", text(&o));
        assert!(text(&o).contains("std.ui"), "{name}: {}", text(&o));
        assert_eq!(
            std::fs::read_to_string(dir.join("out.mjs")).unwrap(),
            "SENTINEL",
            "{name}"
        );
    }
}

#[test]
fn generated_code_has_no_html_or_eval_entry_points() {
    let dir = base("strings");
    for (name, src) in [("validation", VALIDATION), ("list", LIST), ("links", LINKS)] {
        let mjs = build_ui(&dir, src, &[]);
        let code = std::fs::read_to_string(mjs).unwrap();
        for bad in [
            "innerHTML",
            "outerHTML",
            "insertAdjacentHTML",
            "eval(",
            "Function(",
            "new Function",
            "document.write",
        ] {
            assert!(!code.contains(bad), "{name}: 生成コードに {bad} がある");
        }
        // URL の解決は document の location を基準にし、`baseURI`・`document.URL` には依存しない。
        assert!(!code.contains("baseURI"), "{name}");
    }
}

// ---------------------------------------------------------------- composition の取り消し（Issue #899、ADR 0040 段 7 のメモ）

#[test]
fn composition_cancel_is_not_delivered_but_commit_and_later_input_are() {
    let dir = base("imecancel");
    let mjs = build_ui(&dir, FORM, &[]);
    let v = run(
        &dir,
        &mjs,
        r#"
export default async ({ mod, d, host, out, byId, fire }) => {
  const r = mod.mount(d.root, host);
  const n = () => byId(d.root, "out").kids.map((k) => k.data).join("");
  // 最初の入力 "ab"（配送 1 回）。
  let el = byId(d.root, "name");
  el.value = "ab"; fire(el, "input");
  out.typed = n();
  // 取り消し: 開始時の値 "ab" のまま compositionend（data は空）。配送されず、再描画もされない。
  el = byId(d.root, "name");
  fire(el, "compositionstart");
  el.value = "abx"; fire(el, "input", { isComposing: true });
  el.value = "ab"; fire(el, "input", { isComposing: true });
  fire(el, "compositionend", { data: "" });
  out.cancel = n();
  out.sameEl = byId(d.root, "name") === el;
  // 取り消しの直後に届く、値が同じ input も配送しない（一回だけ）。
  fire(el, "input", { isComposing: false });
  out.cancelTrailing = n();
  // 次の本物の入力は配送される。
  el.value = "abc"; fire(el, "input");
  out.next = n();
  // 値を変えない composition（開始値と同じ確定）も配送しない。
  el = byId(d.root, "name");
  fire(el, "compositionstart");
  fire(el, "compositionend", { data: "abc" });
  out.noop = n();
  // 取り消しの後の確定は配送される（確定は一回だけ）。
  el = byId(d.root, "name");
  fire(el, "compositionstart");
  el.value = "abcに"; fire(el, "input", { isComposing: true });
  el.value = "abc"; fire(el, "compositionend", { data: "" });
  fire(byId(d.root, "name"), "compositionstart");
  const e2 = byId(d.root, "name");
  e2.value = "abc日本"; fire(e2, "compositionend", { data: "日本" });
  out.commit = n();
  fire(byId(d.root, "name"), "input", { isComposing: false });
  out.commitTrailing = n();
  // 空の値から始めた取り消しも配送しない。
  e2.value = "";
  el = byId(d.root, "name");
  el.value = ""; fire(el, "input");
  const before = n();
  el = byId(d.root, "name");
  fire(el, "compositionstart");
  el.value = "あ"; fire(el, "input", { isComposing: true });
  el.value = ""; fire(el, "compositionend", { data: "" });
  out.emptyStart = (n() === before) + ":" + (byId(d.root, "name") === el);
  out.status = r.controller.status().state;
};
"#,
    );
    v.eq("typed", "\"1|ab\"");
    v.eq("cancel", "\"1|ab\"");
    v.eq("sameEl", "true");
    v.eq("cancelTrailing", "\"1|ab\"");
    v.eq("next", "\"2|abc\"");
    v.eq("noop", "\"2|abc\"");
    v.eq("commit", "\"3|abc日本\"");
    v.eq("commitTrailing", "\"3|abc日本\"");
    v.eq("emptyStart", "\"true:true\"");
    v.eq("status", "\"running\"");
}

// ---------------------------------------------------------------- PR #902 レビュー P2 のフォローアップ（Issue #903）

#[test]
fn stale_generation_compositionend_does_not_swallow_the_next_input() {
    let dir = base("imestale");
    let mjs = build_ui(&dir, FORM, &[]);
    let v = run(
        &dir,
        &mjs,
        r#"
export default async ({ mod, d, host, out, byId, fire }) => {
  const r = mod.mount(d.root, host);
  const n = () => byId(d.root, "out").kids.map((k) => k.data).join("");
  let el = byId(d.root, "name");
  el.value = "ab"; fire(el, "input");
  const old = byId(d.root, "name");
  // composition を始めた後、別のイベント（チェック）で再描画され、要素が置き換わる。
  fire(old, "compositionstart");
  // 再描画で登録は解除されるが、ホストが保持していた旧要素の通知（関数）が後から届く場合を再現する。
  const staleEnd = old.ls.compositionend[0];
  const staleInput = old.ls.input[0];
  const c = byId(d.root, "ok"); c.checked = true; fire(c, "change");
  const fresh = byId(d.root, "name");
  out.replaced = fresh !== old;
  const before = n();
  // 旧要素へ、値の変わらない compositionend と、続く input が届く（旧世代の通知）。
  staleEnd({ type: "compositionend", data: "", preventDefault() {} });
  staleInput({ type: "input", isComposing: false, preventDefault() {} });
  out.staleIgnored = n() === before;
  // 新要素への次の本物の入力は（値が同じでも）一回目から配送される。
  fire(fresh, "input");
  out.next = n();
  out.status = r.controller.status().state;
};
"#,
    );
    v.eq("replaced", "true");
    v.eq("staleIgnored", "true");
    v.eq("next", "\"3|ab\"");
    v.eq("status", "\"running\"");
}

#[test]
fn stale_generation_compositionstart_does_not_clear_the_commit_guard() {
    let dir = base("imestart");
    let mjs = build_ui(&dir, FORM, &[]);
    let v = run(
        &dir,
        &mjs,
        r#"
export default async ({ mod, d, host, out, byId, fire }) => {
  const r = mod.mount(d.root, host);
  const n = () => byId(d.root, "out").kids.map((k) => k.data).join("");
  let el = byId(d.root, "name");
  el.value = "ab"; fire(el, "input");
  const old = byId(d.root, "name");
  // 旧要素の compositionstart の通知（関数）をホストが保持している。
  const staleStart = old.ls.compositionstart[0];
  // 現行世代で確定する（値が変わる）: 一回配送され、再描画で要素が置き換わる。
  fire(old, "compositionstart");
  old.value = "ab日本"; fire(old, "compositionend", { data: "日本" });
  const afterCommit = n();
  out.replaced = byId(d.root, "name") !== old;
  // 旧世代の compositionstart が遅れて届いても、確定側の見張りは消えない。
  staleStart({ type: "compositionstart", data: "", preventDefault() {} });
  // 確定直後の同じ値の input は一回無視される。
  fire(byId(d.root, "name"), "input", { isComposing: false });
  out.trailingIgnored = n() === afterCommit;
  out.status = r.controller.status().state;
};
"#,
    );
    v.eq("replaced", "true");
    v.eq("trailingIgnored", "true");
    v.eq("status", "\"running\"");
}

#[test]
fn composition_cancel_is_guarded_per_registration_even_without_an_id() {
    let dir = base("imenoid");
    let src = FORM.replace("  ia.push(ui.id(\"name\"));\n", "");
    assert!(!src.contains("ui.id(\"name\")"));
    let mjs = build_ui(&dir, &src, &[]);
    let v = run(
        &dir,
        &mjs,
        r#"
export default async ({ mod, d, host, out, byId, all, fire }) => {
  const r = mod.mount(d.root, host);
  const n = () => byId(d.root, "out").kids.map((k) => k.data).join("");
  const inp = () => all(d.root, "input")[0];
  let el = inp();
  el.value = "ab"; fire(el, "input");
  out.typed = n();
  // 取り消し（id の無い入力要素）: 配送されず、直後の同じ値の input も一回だけ無視される。
  el = inp();
  fire(el, "compositionstart");
  el.value = "abx"; fire(el, "input", { isComposing: true });
  el.value = "ab"; fire(el, "compositionend", { data: "" });
  out.cancel = n();
  fire(el, "input", { isComposing: false });
  out.trailing = n();
  // 次の本物の入力は配送される（一回だけ無視した後は通常どおり）。
  el.value = "abc"; fire(el, "input");
  out.next = n();
  // 無視は一回だけ: 同じ値の input がもう一度届けば配送される（再描画で要素が置き換わるので取り直す）。
  fire(inp(), "input");
  out.again = n();
  // 取り消しの後に値が変わった input は、無視されずに配送される。
  el = inp();
  fire(el, "compositionstart");
  fire(el, "compositionend", { data: "" });
  el.value = "abcd"; fire(el, "input");
  out.changed = n();
  out.status = r.controller.status().state;
};
"#,
    );
    v.eq("typed", "\"1|ab\"");
    v.eq("cancel", "\"1|ab\"");
    v.eq("trailing", "\"1|ab\"");
    v.eq("next", "\"2|abc\"");
    v.eq("again", "\"3|abc\"");
    v.eq("changed", "\"4|abcd\"");
    v.eq("status", "\"running\"");
}
