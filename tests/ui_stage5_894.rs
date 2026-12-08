//! Issue #894（P2-2 実装段 5、ADR 0040 決定 1・3・5・6）: 入力取り込み（`ui.on_input`／`ui.on_check`）・
//! focus／選択範囲の復元・IME composition の試験。
//!
//! 生成した ES module を Node.js 上の fake DOM で動かす。**Node.js の成功は実ブラウザでの動作を意味しない**
//! （実ブラウザ試験は `tests/ui_browser_894.rs`）。Node.js が無い環境ではこの試験は失敗する。
//! 入力検証・一覧更新の例・3 ブラウザでの完了確認・origin 基準の URL 解決は P2-2 の完了段（段 6）で、本段の範囲外。

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");

/// 最小の fake DOM。入力値・checked・focus・選択範囲・composition 用のイベントを持ち、呼び出しを数える。
const FAKE_DOM: &str = r#"
export function makeDom() {
  const st = { added: 0, removed: 0, focusCalls: 0, selCalls: 0, throwFocus: false };
  const win = {};
  class Node_ { constructor(doc) { this.ownerDocument = doc; } }
  class Element extends Node_ {
    constructor(doc, tag) {
      super(doc); this.localName = tag; this.kids = []; this.attrs = {}; this.isConnected = false; this.ls = {};
      this.value = ""; this.checked = false; this.selectionStart = 0; this.selectionEnd = 0; this.selectionDirection = "none";
    }
    get firstChild() { return this.kids[0] ?? null; }
    setAttribute(k, v) { this.attrs[k] = v; }
    replaceChildren(...n) { this.kids = n; }
    addEventListener(t, f) { st.added++; (this.ls[t] ??= []).push(f); }
    removeEventListener(t, f) { st.removed++; this.ls[t] = (this.ls[t] ?? []).filter((x) => x !== f); }
    focus() { st.focusCalls++; if (st.throwFocus) throw new Error("focus"); this.ownerDocument.activeElement = this; }
    setSelectionRange(a, b, d) { st.selCalls++; this.selectionStart = a; this.selectionEnd = b; this.selectionDirection = d; }
  }
  class Text extends Node_ { constructor(doc, t) { super(doc); this.data = t; } }
  win.Element = Element;
  const doc = {
    defaultView: win, activeElement: null,
    createElement(t) { return new Element(doc, t); },
    createTextNode(t) { return new Text(doc, t); },
  };
  const root = new Element(doc, "div");
  root.isConnected = true;
  const outside = new Element(doc, "input");
  return { doc, root, st, outside };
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
export function live(n) {
  let c = 0;
  for (const k of Object.values(n.ls ?? {})) c += k.length;
  for (const k of n.kids ?? []) c += live(k);
  return c;
}
export function fire(el, type, extra) {
  const ev = Object.assign({ type, isComposing: false, preventDefault() {} }, extra ?? {});
  for (const f of [...(el.ls[type] ?? [])]) f(ev);
}
"#;

const DRIVER: &str = r#"
import { pathToFileURL } from "node:url";
import { makeDom, dump, byId, live, fire } from "./fakedom.mjs";
const [mjs, scene] = process.argv.slice(2);
const mod = await import(pathToFileURL(mjs).href);
const out = {};
const host = { log() {}, traceDrop(t) { (out.drops ??= []).push(t); } };
const d = makeDom();
const r = mod.mount(d.root, host);
out.ok = r.ok;
out.failure = r.failure ?? null;
const snap = (k) => { out[k + ".dom"] = dump(d.root); out[k + ".status"] = r.controller.status(); out[k + ".live"] = live(d.root); };
const type = (el, v, sel) => { el.value = v; if (sel) { el.selectionStart = sel[0]; el.selectionEnd = sel[1]; el.selectionDirection = sel[2] ?? "none"; } fire(el, "input"); };
switch (scene) {
  case "mountfail": break;
  case "typing": {
    snap("s0");
    const names = ["h", "he", "hel"];
    for (let i = 0; i < 3; i++) { type(byId(d.root, "name"), names[i]); out["t" + i + ".value"] = byId(d.root, "name").value; snap("t" + i); }
    const el = byId(d.root, "name");
    el.value = "x"; // DOM 側だけの変更は model に反映されない（次の再描画で model の値に戻る）
    out.removedAfter = d.st.removed;
    out.dispose = r.controller.dispose();
    snap("after");
    out.dropCount = (out.drops ?? []).length;
    break;
  }
  case "check": {
    const c = byId(d.root, "ok");
    c.checked = true; fire(c, "change"); snap("c1"); out["c1.checked"] = byId(d.root, "ok").checked;
    const c2 = byId(d.root, "ok");
    c2.checked = false; fire(c2, "change"); snap("c2"); out["c2.checked"] = byId(d.root, "ok").checked;
    const c3 = byId(d.root, "ok");
    c3.checked = true; fire(c3, "change"); snap("c3"); out["c3.checked"] = byId(d.root, "ok").checked;
    break;
  }
  case "stale": {
    const el = byId(d.root, "name");
    const oldInput = el.ls.input[0];
    type(el, "a");
    snap("t1");
    oldInput({ type: "input", isComposing: false, preventDefault() {} }); // 古い世代
    snap("stale");
    const cur = byId(d.root, "name").ls.input[0];
    out.dispose = r.controller.dispose();
    cur({ type: "input", isComposing: false, preventDefault() {} });
    snap("dead");
    break;
  }
  case "focus": {
    const el = byId(d.root, "name");
    el.focus();
    d.st.focusCalls = 0;
    type(el, "hello", [2, 4, "forward"]);
    const n = byId(d.root, "name");
    out["f1.same"] = n === el;
    out["f1.focused"] = d.doc.activeElement === n;
    out["f1.sel"] = [n.selectionStart, n.selectionEnd, n.selectionDirection];
    out["f1.value"] = n.value;
    // id が変わる（"hello" の長さ 5 以上で id が "name2" になる）と復元しない。
    type(n, "hello!", [1, 3, "backward"]);
    const m2 = byId(d.root, "name2");
    out["f2.found"] = m2 !== null;
    out["f2.focused"] = m2 !== null && d.doc.activeElement === m2;
    out["f2.sel"] = m2 === null ? null : [m2.selectionStart, m2.selectionEnd];
    out.selCalls = d.st.selCalls;
    break;
  }
  case "focusoutside": {
    d.outside.focus();
    d.st.focusCalls = 0;
    const el = byId(d.root, "name");
    type(el, "hi");
    out.focusCalls = d.st.focusCalls;
    out.selCalls = d.st.selCalls;
    out.activeIsOutside = d.doc.activeElement === d.outside;
    break;
  }
  case "focuskind": {
    const el = byId(d.root, "name");
    el.focus();
    d.st.focusCalls = 0;
    type(el, "abc", [1, 1]); // 入力型が Text から Password に変わる
    out.focusCalls = d.st.focusCalls;
    out.focusedOld = d.doc.activeElement === el;
    break;
  }
  case "focusthrow": {
    const el = byId(d.root, "name");
    el.focus();
    d.st.throwFocus = true;
    type(el, "ab");
    snap("f1");
    out.kids = d.root.kids.length;
    break;
  }
  case "ime": {
    const el = byId(d.root, "name");
    fire(el, "compositionstart");
    el.value = "に"; fire(el, "input", { isComposing: true });
    el.value = "にほ"; fire(el, "input", { isComposing: true });
    out["mid.same"] = byId(d.root, "name") === el;
    out["mid.value"] = el.value;
    snap("mid");
    el.value = "日本"; fire(el, "compositionend");
    snap("end");
    out["end.value"] = byId(d.root, "name").value;
    // 同じ確定に続く input は二重配送されない（古い世代の関数が呼ばれても model に届かない）。
    fire(el, "input", { isComposing: false });
    snap("dup");
    // composition の外では通常どおり配送する。
    const n = byId(d.root, "name");
    type(n, "日本語");
    snap("after");
    break;
  }
  case "imeflag": {
    // compositionstart が来なくても isComposing=true の input は配送しない。
    const el = byId(d.root, "name");
    el.value = "x"; fire(el, "input", { isComposing: true });
    snap("flag");
    break;
  }
  case "badinput": {
    const el = byId(d.root, "name");
    type(el, "ok");
    snap("ok");
    const el2 = byId(d.root, "name");
    const lis = el2.ls.input[0];
    type(el2, "a\ud800b");
    snap("bad");
    out.kids = d.root.kids.length;
    out.removed = d.st.removed;
    out.added = d.st.added;
    lis({ type: "input", isComposing: false, preventDefault() {} });
    snap("after");
    out.dispose = r.controller.dispose();
    out.dropCount = (out.drops ?? []).length;
    break;
  }
  case "bigtext": {
    const el = byId(d.root, "name");
    type(el, "a".repeat(1048576)); // ちょうど上限は通る
    snap("max");
    out["max.len"] = byId(d.root, "name").value.length;
    type(byId(d.root, "name"), "a".repeat(1048577));
    snap("over");
    out.kids = d.root.kids.length;
    out.removed = d.st.removed;
    out.added = d.st.added;
    break;
  }
  case "mapperstop": {
    type(byId(d.root, "name"), "abc");
    snap("ok");
    type(byId(d.root, "name"), "abcdef");
    snap("stop");
    out.kids = d.root.kids.length;
    out.removed = d.st.removed;
    out.added = d.st.added;
    out.dispose = r.controller.dispose();
    out.dropCount = (out.drops ?? []).length;
    break;
  }
  default: throw new Error("bad scene " + scene);
}
const flat = (o, pre = "") => {
  for (const [k, v] of Object.entries(o)) {
    if (v !== null && typeof v === "object" && !Array.isArray(v)) flat(v, pre + k + ".");
    else console.log(pre + k + "\t" + JSON.stringify(v));
  }
};
flat(out);
"#;

/// 見本のプログラム。`input_decl`（要素の組み立て）と `extra` の関数を差し替える。
fn prog(view_body: &str, mappers: &str) -> String {
    format!(
        r#"module app.main
  targets browser
  trust none

struct Model {{
  text: String,
  flag: Bool,
  n: Int
}}

enum Event {{
  Typed(String),
  Checked(Bool),
  Bump
}}

{mappers}

fn view(m: &Model) -> UiNode<Event>
  intent "見本の画面"
  requires none
  ensures none
  effects none
{{
{view_body}
}}

fn update(m: &mut Model, e: Event) -> Unit
  intent "イベントに応じて更新する"
  requires none
  ensures none
  effects none
{{
  match e {{
    Event.Typed(s) => {{
      m.text = s;
      m.n = m.n + 1;
    }}
    Event.Checked(b) => {{
      m.flag = b;
      m.n = m.n + 1;
    }}
    Event.Bump => {{
      m.n = m.n + 1;
    }}
  }}
}}

fn start(root: UiRoot) -> Result<UiMount, UiError>
  intent "マウントする"
  requires none
  ensures none
  effects dom
{{
  return ui.mount(root, Model {{ text: "", flag: false, n: 0 }}, UiProgram {{ view: view, update: update }});
}}
"#
    )
}

const MAPPERS: &str = r#"fn on_text(s: String) -> Event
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
}"#;

/// 表示（n と text）と、text 入力（id は `id_expr`、種類は `kind`）と checkbox を持つ木。
fn input_view(id_expr: &str, kind_attr: &str) -> String {
    format!(
        r#"  let mut ia = List.new();
  ia.push(ui.id({id_expr}));
  {kind_attr}
  ia.push(ui.value(m.text.clone()));
  ia.push(ui.on_input(UiInputMap {{ event: on_text }}));
  let mut ca = List.new();
  ca.push(ui.id("ok"));
  ca.push(ui.input_kind(UiInputKind.Checkbox));
  ca.push(ui.checked(m.flag));
  ca.push(ui.on_check(UiCheckMap {{ event: on_flag }}));
  let mut k = List.new();
  k.push(ui.text(ui.display(&m.n)));
  k.push(ui.text("|"));
  k.push(ui.text(m.text.clone()));
  k.push(ui.text("|"));
  k.push(ui.text(ui.display(&m.flag)));
  k.push(ui.element(UiTag.Input, ia, List.new()));
  k.push(ui.element(UiTag.Input, ca, List.new()));
  return ui.element(UiTag.Div, List.new(), k);"#
    )
}

fn plain_view() -> String {
    input_view("\"name\"", "")
}

fn base(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sigil_ui894_{tag}_{}", std::process::id()));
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
    /// 文字列値（外側の引用符を外す）。
    fn s(&self, k: &str) -> String {
        let r = self.raw(k);
        assert!(r.starts_with('"'), "{k} は文字列でない: {r}");
        r[1..r.len() - 1].replace("\\\"", "\"")
    }
}

fn run_scene(dir: &Path, mjs: &Path, scene: &str) -> Scene {
    let o = Command::new("node")
        .current_dir(dir)
        .arg("driver.mjs")
        .arg(mjs)
        .arg(scene)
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

fn build_plain(tag: &str, extra: &[&str]) -> (PathBuf, PathBuf) {
    let dir = base(tag);
    let mjs = build_ui(&dir, &prog(&plain_view(), MAPPERS), extra);
    (dir, mjs)
}

fn dom(n: i32, t: &str, flag: bool) -> String {
    format!("<div><div>{n}|{t}|{flag}<input></input><input></input></div></div>")
}

#[test]
fn typing_delivers_validated_strings_through_the_mapper() {
    let (dir, mjs) = build_plain("typing", &["--trace-drops"]);
    let v = run_scene(&dir, &mjs, "typing");
    v.eq("ok", "true");
    assert_eq!(v.s("s0.dom"), dom(0, "", false));
    // 入力のたびに model（変換関数 → Event.Typed → update）と表示が一致し、value は model から毎回設定される。
    for (i, t) in ["h", "he", "hel"].iter().enumerate() {
        assert_eq!(
            v.s(&format!("t{i}.dom")),
            dom(i as i32 + 1, t, false),
            "{:?}",
            v.0
        );
        v.eq(&format!("t{i}.value"), &format!("\"{t}\""));
        v.eq(&format!("t{i}.status.state"), "\"running\"");
        // 生きている登録は text 入力の 3（input・compositionstart・compositionend）と checkbox の 1。
        v.eq(&format!("t{i}.live"), "4");
    }
    v.eq("dispose.ok", "true");
    assert_eq!(v.s("after.dom"), "<div></div>");
    v.eq("after.live", "0");
    // 破棄の記録: Model が一度だけ（変換関数は構造体でないので記録されない）。
    v.eq("dropCount", "1");
}

#[test]
fn checkbox_delivers_a_bool() {
    let (dir, mjs) = build_plain("check", &[]);
    let v = run_scene(&dir, &mjs, "check");
    v.eq("ok", "true");
    assert_eq!(v.s("c1.dom"), dom(1, "", true));
    v.eq("c1.checked", "true");
    assert_eq!(v.s("c2.dom"), dom(2, "", false));
    v.eq("c2.checked", "false");
    assert_eq!(v.s("c3.dom"), dom(3, "", true));
    v.eq("c3.checked", "true");
}

#[test]
fn stale_and_disposed_input_events_do_not_reach_the_model() {
    let (dir, mjs) = build_plain("stale", &[]);
    let v = run_scene(&dir, &mjs, "stale");
    assert_eq!(v.s("t1.dom"), dom(1, "a", false));
    assert_eq!(v.s("stale.dom"), dom(1, "a", false));
    v.eq("dispose.ok", "true");
    assert_eq!(v.s("dead.dom"), "<div></div>");
    v.eq("dead.status.state", "\"disposed\"");
}

#[test]
fn focus_and_selection_are_restored_only_for_a_matching_id_and_kind() {
    // id が model で変わる木（長さ 6 以上で "name2"）。
    let dir = base("focus");
    let view = input_view("pick_id(&m)", "");
    let helper = format!(
        "{MAPPERS}\n\nfn pick_id(m: &Model) -> String\n  intent \"長さで id を変える\"\n  requires none\n  ensures none\n  effects none\n{{\n  if m.text.char_count() >= 6 {{\n    return \"name2\";\n  }}\n  return \"name\";\n}}"
    );
    let mjs = build_ui(&dir, &prog(&view, &helper), &[]);
    let v = run_scene(&dir, &mjs, "focus");
    v.eq("ok", "true");
    // 再描画で要素は置き換わるが、同じ id・同じ型なので focus と選択範囲が戻る。
    v.eq("f1.same", "false");
    v.eq("f1.focused", "true");
    v.eq("f1.sel", "[2,4,\"forward\"]");
    v.eq("f1.value", "\"hello\"");
    // id が変わると復元しない（新しい要素に focus も選択も与えない）。
    v.eq("f2.found", "true");
    v.eq("f2.focused", "false");
    v.eq("f2.sel", "[0,0]");
    v.eq("selCalls", "1");
}

#[test]
fn focus_outside_the_tree_is_not_touched() {
    let (dir, mjs) = build_plain("focusout", &[]);
    let v = run_scene(&dir, &mjs, "focusoutside");
    v.eq("ok", "true");
    v.eq("focusCalls", "0");
    v.eq("selCalls", "0");
    v.eq("activeIsOutside", "true");
}

#[test]
fn focus_is_not_restored_when_the_input_kind_changes() {
    let dir = base("focuskind");
    let view = input_view(
        "\"name\"",
        "if m.n >= 1 { ia.push(ui.input_kind(UiInputKind.Password)); }",
    );
    let mjs = build_ui(&dir, &prog(&view, MAPPERS), &[]);
    let v = run_scene(&dir, &mjs, "focuskind");
    v.eq("ok", "true");
    v.eq("focusCalls", "0");
    v.eq("focusedOld", "true");
}

#[test]
fn dom_exception_while_restoring_focus_stops_the_mount() {
    let (dir, mjs) = build_plain("focusthrow", &["--trace-drops"]);
    let v = run_scene(&dir, &mjs, "focusthrow");
    v.eq("f1.status.state", "\"failed\"");
    v.eq("f1.status.failure.kind", "\"host\"");
    v.eq("f1.live", "0");
    v.eq("kids", "0");
}

#[test]
fn ime_composition_delivers_the_committed_value_once() {
    let (dir, mjs) = build_plain("ime", &[]);
    let v = run_scene(&dir, &mjs, "ime");
    v.eq("ok", "true");
    // composition 中の中間 input は配送せず、model も DOM（要素・値）も変わらない。
    v.eq("mid.same", "true");
    v.eq("mid.value", "\"にほ\"");
    assert_eq!(v.s("mid.dom"), dom(0, "", false));
    // compositionend の確定値が一回だけ配送される。
    assert_eq!(v.s("end.dom"), dom(1, "日本", false));
    v.eq("end.value", "\"日本\"");
    // 同じ確定に続く input は二重配送されない。
    assert_eq!(v.s("dup.dom"), dom(1, "日本", false));
    // composition の外では通常どおり配送する。
    assert_eq!(v.s("after.dom"), dom(2, "日本語", false));
}

#[test]
fn is_composing_input_is_not_delivered_even_without_compositionstart() {
    let (dir, mjs) = build_plain("imeflag", &[]);
    let v = run_scene(&dir, &mjs, "imeflag");
    assert_eq!(v.s("flag.dom"), dom(0, "", false));
}

#[test]
fn lone_surrogates_and_oversize_values_are_boundary_failures() {
    let (dir, mjs) = build_plain("badinput", &["--trace-drops"]);
    let v = run_scene(&dir, &mjs, "badinput");
    assert_eq!(v.s("ok.dom"), dom(1, "ok", false));
    // 孤立サロゲートは置換せず境界失敗（host）。登録解除・root の空化・破棄が一度だけ。
    v.eq("bad.status.state", "\"failed\"");
    v.eq("bad.status.failure.kind", "\"host\"");
    v.eq("bad.live", "0");
    v.eq("kids", "0");
    assert_eq!(
        v.raw("added"),
        v.raw("removed"),
        "登録した数だけ解除する: {:?}",
        v.0
    );
    // 停止後の入力は届かない。dispose は無害で、Model の破棄は一度だけ。
    v.eq("after.status.state", "\"failed\"");
    v.eq("dispose.ok", "true");
    v.eq("dropCount", "1");

    let (dir, mjs) = build_plain("bigtext", &[]);
    let v = run_scene(&dir, &mjs, "bigtext");
    // 上限ちょうど（1 MiB）は通り、超えると割り当て前に拒否して停止する。
    v.eq("max.status.state", "\"running\"");
    v.eq("max.len", "1048576");
    v.eq("over.status.state", "\"failed\"");
    v.eq("over.status.failure.kind", "\"stop\"");
    v.eq("over.status.failure.error", "\"LimitExceeded\"");
    v.eq("kids", "0");
    assert_eq!(v.raw("added"), v.raw("removed"), "{:?}", v.0);
}

#[test]
fn mapper_function_stop_is_a_stop_and_releases_everything_once() {
    let dir = base("mapperstop");
    let mappers = MAPPERS.replace(
        "fn on_text(s: String) -> Event\n  intent \"入力文字列から Event を作る\"\n  requires none",
        "fn on_text(s: String) -> Event\n  intent \"入力文字列から Event を作る\"\n  requires s.char_count() < 5",
    );
    assert_ne!(mappers, MAPPERS);
    let mjs = build_ui(&dir, &prog(&plain_view(), &mappers), &["--trace-drops"]);
    let v = run_scene(&dir, &mjs, "mapperstop");
    assert_eq!(v.s("ok.dom"), dom(1, "abc", false));
    v.eq("stop.status.state", "\"failed\"");
    v.eq("stop.status.failure.kind", "\"stop\"");
    v.eq("stop.live", "0");
    v.eq("kids", "0");
    assert_eq!(v.raw("added"), v.raw("removed"), "{:?}", v.0);
    v.eq("dispose.ok", "true");
    v.eq("dropCount", "1");
}

#[test]
fn inputs_on_unsuitable_elements_are_rejected_before_rendering() {
    let dir = base("unsuitable");
    let cases = [
        // on_input は Input(Text/Password)／Textarea だけ。
        (
            "on_input を Button",
            "ui.on_input(UiInputMap { event: on_text })",
            "UiTag.Button",
            "",
        ),
        (
            "on_input を Checkbox",
            "ui.on_input(UiInputMap { event: on_text })",
            "UiTag.Input",
            "a.push(ui.input_kind(UiInputKind.Checkbox));",
        ),
        // on_check は Input(Checkbox) だけ。
        (
            "on_check を Text",
            "ui.on_check(UiCheckMap { event: on_flag })",
            "UiTag.Input",
            "",
        ),
        (
            "on_check を Textarea",
            "ui.on_check(UiCheckMap { event: on_flag })",
            "UiTag.Textarea",
            "",
        ),
    ];
    for (name, attr, tag, pre) in cases {
        let view = format!(
            "  let mut a = List.new();\n  {pre}\n  a.push({attr});\n  return ui.element({tag}, a, List.new());"
        );
        let mjs = build_ui(&dir, &prog(&view, MAPPERS), &[]);
        let v = run_scene(&dir, &mjs, "mountfail");
        v.eq("ok", "false");
        v.eq("failure.error", "\"InvalidTree\"");
        let _ = name;
    }
}

#[test]
fn ui_programs_are_still_rejected_outside_ui_mode() {
    let dir = base("outside");
    std::fs::write(dir.join("app/main.sigil"), prog(&plain_view(), MAPPERS)).unwrap();
    std::fs::write(dir.join("out.mjs"), "SENTINEL").unwrap();
    {
        let emit = "js";
        let o = cli(
            &dir,
            &[
                "build",
                "--emit",
                emit,
                "--root",
                ".",
                "app/main.sigil",
                "start",
                "-o",
                "out.mjs",
            ],
        );
        assert_eq!(o.status.code(), Some(1), "{}", text(&o));
        assert!(text(&o).contains("std.ui"), "{}", text(&o));
        assert_eq!(
            std::fs::read_to_string(dir.join("out.mjs")).unwrap(),
            "SENTINEL"
        );
    }
}

#[test]
fn generated_code_has_no_html_or_eval_entry_points() {
    let (_dir, mjs) = build_plain("strings", &[]);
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
        assert!(!code.contains(bad), "生成コードに {bad} がある");
    }
    // 閉じたアダプター: 入力の読み取りは value／checked、focus／選択範囲の読み書きだけ。
    assert!(code.contains("setSelectionRange") && code.contains("activeElement"));
    assert!(!code.contains("dispatchEvent"));
}
