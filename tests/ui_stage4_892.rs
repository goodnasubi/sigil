//! Issue #892（P2-2 実装段 4、ADR 0040 決定 2・3・7）: イベント配送（`ui.on_click`／`ui.on_submit`）・
//! `update` 実行・再描画・世代管理・停止の試験。
//!
//! 生成した ES module を Node.js 上の fake DOM で動かす。**Node.js の成功は実ブラウザでの動作を意味しない**
//! （実ブラウザ試験は `tests/ui_browser_892.rs`）。Node.js が無い環境ではこの試験は失敗する。
//! 入力値の読み取り（`ui.on_input`／`ui.on_check`）は次段で、本段では未対応として拒否される。

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");

/// 最小の fake DOM。登録・解除・`replaceChildren` の呼び出しを数え、フックで例外や再入を起こせる。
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
  return `<${n.localName}>${n.kids.map(dump).join("")}</${n.localName}>`;
}
export function find(n, tag) {
  if (n.localName === tag) return n;
  for (const k of n.kids ?? []) { const r = find(k, tag); if (r) return r; }
  return null;
}
export function live(n) {
  let c = 0;
  for (const k of Object.values(n.ls ?? {})) c += k.length;
  for (const k of n.kids ?? []) c += live(k);
  return c;
}
"#;

const DRIVER: &str = r#"
import { pathToFileURL } from "node:url";
import { makeDom, dump, find, live } from "./fakedom.mjs";
const [mjs, scene, ev] = process.argv.slice(2);
const mod = await import(pathToFileURL(mjs).href);
const out = {};
// throwDrops のとき、1 件目の記録は update が消費した複製、2 件目が旧世代の保存値で、2 件目から例外にする。
const host = { log() {}, traceDrop(t) { if (globalThis.throwDrops && ++globalThis.dropN > 1) throw new Error("trace"); (out.drops ??= []).push(t); } };
const d = makeDom();
const r = mod.mount(d.root, host);
out.ok = r.ok;
out.failure = r.failure ?? null;
const tag = ev ?? "button";
const fire = (n, e) => { const ev = { pd: 0, preventDefault() { this.pd++; } }; n.ls[e ?? "click"][0](ev); return ev; };
const snap = (k) => { out[k + ".dom"] = dump(d.root); out[k + ".status"] = r.controller.status(); out[k + ".live"] = live(d.root); out[k + ".added"] = d.st.added; out[k + ".removed"] = d.st.removed; };
const E = ev === "form" ? "submit" : "click";
switch (scene) {
  case "count": {
    snap("s0");
    const oldFn = find(d.root, tag).ls[E][0];
    for (let i = 1; i <= 4; i++) { fire(find(d.root, tag), E); snap("c" + i); }
    out.added = d.st.added; out.removed = d.st.removed;
    oldFn({ preventDefault() {} }); // 古い世代（解除済みの関数をホストが保持して呼ぶ）
    snap("stale");
    const cur = find(d.root, tag);
    const lis = cur.ls[E][0];
    out.dispose1 = r.controller.dispose();
    out.dispose2 = r.controller.dispose();
    snap("after");
    lis({ preventDefault() {} });
    out.afterEvent = dump(d.root);
    out.dropsAfter = (out.drops ?? []).length;
    break;
  }
  case "submit": {
    const f = find(d.root, "form");
    const oldFn = f.ls.submit[0];
    const e1 = fire(f, "submit"); const e2 = fire(find(d.root, "form"), "submit");
    out.pd = [e1.pd, e2.pd];
    snap("c2");
    const e3 = { pd: 0, preventDefault() { this.pd++; } };
    oldFn(e3);
    out.stalePd = e3.pd;
    snap("stale");
    break;
  }
  case "fail": {
    snap("s0");
    const b = find(d.root, tag);
    const lis = b.ls[E][0];
    fire(b, E);
    snap("f1");
    out.removed = d.st.removed;
    out.kids = d.root.kids.length;
    lis({ preventDefault() {} }); // 停止後は届かない
    snap("f2");
    out.dispose = r.controller.dispose();
    snap("f3");
    out.dispose2 = r.controller.dispose();
    out.dropCount = (out.drops ?? []).length;
    break;
  }
  case "failAt2": {
    fire(find(d.root, tag), E);
    snap("c1");
    fire(find(d.root, tag), E);
    snap("f1");
    out.kids = d.root.kids.length;
    out.dispose = r.controller.dispose();
    out.dropCount = (out.drops ?? []).length;
    break;
  }
  case "reenter": {
    const b = find(d.root, tag);
    const lis = b.ls[E][0];
    let n = 0;
    d.st.hookReplace = () => { if (n++ === 0) lis({ preventDefault() {} }); };
    fire(b, E);
    snap("f1");
    out.kids = d.root.kids.length;
    out.dropCount = (out.drops ?? []).length;
    break;
  }
  case "tracethrow": {
    globalThis.throwDrops = true; globalThis.dropN = 0;
    fire(find(d.root, tag), E);
    snap("f1");
    out.kids = d.root.kids.length;
    break;
  }
  case "domthrow": {
    snap("s0");
    d.st.throwCreateAt = d.st.creates + 1;
    fire(find(d.root, tag), E);
    snap("f1");
    out.kids = d.root.kids.length;
    out.dropCount = (out.drops ?? []).length;
    fire(find(d.root, tag) ?? { ls: { click: [() => {}] } }, E);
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

/// 見本のプログラム。`event_decl`・`model_init`・`view_body`・`update_body` を差し替える。
fn prog(
    types: &str,
    model_init: &str,
    view_req: &str,
    view_body: &str,
    update_body: &str,
) -> String {
    format!(
        r#"module app.main
  targets browser
  trust none

struct Model {{
  n: Int
}}

{types}

fn view(m: &Model) -> UiNode<Event>
  intent "見本の画面"
  requires {view_req}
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
{update_body}
}}

fn start(root: UiRoot) -> Result<UiMount, UiError>
  intent "マウントする"
  requires none
  ensures none
  effects dom
{{
  return ui.mount(root, {model_init}, UiProgram {{ view: view, update: update }});
}}
"#
    )
}

const SIMPLE_TYPES: &str = "enum Event {\n  Inc\n}";
const SIMPLE_UPDATE: &str = "  match e {\n    Event.Inc => {\n      m.n = m.n + 1;\n    }\n  }";

/// 数値と、`on_click` の付いた Button を持つ木。
fn button_view(attr: &str) -> String {
    format!(
        r#"  let mut a = List.new();
  a.push({attr});
  let mut bk = List.new();
  bk.push(ui.text("+"));
  let mut k = List.new();
  k.push(ui.text(ui.display(&m.n)));
  k.push(ui.element(UiTag.Button, a, bk));
  return ui.element(UiTag.Div, List.new(), k);"#
    )
}

fn counter() -> String {
    prog(
        SIMPLE_TYPES,
        "Model { n: 0 }",
        "none",
        &button_view("ui.on_click(Event.Inc)"),
        SIMPLE_UPDATE,
    )
}

fn base(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sigil_ui892_{tag}_{}", std::process::id()));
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
    /// 文字列値（外側の引用符を外す。内側の `\"` はそのまま）。
    fn s(&self, k: &str) -> String {
        let r = self.raw(k);
        assert!(r.starts_with('"'), "{k} は文字列でない: {r}");
        r[1..r.len() - 1].replace("\\\"", "\"")
    }
}

fn run_scene(dir: &Path, mjs: &Path, scene: &str, tag: &str) -> Scene {
    let o = Command::new("node")
        .current_dir(dir)
        .arg("driver.mjs")
        .arg(mjs)
        .arg(scene)
        .arg(tag)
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

#[test]
fn clicks_deliver_events_and_rerender_in_sync() {
    let dir = base("count");
    let mjs = build_ui(&dir, &counter(), &["--trace-drops"]);
    let v = run_scene(&dir, &mjs, "count", "button");
    v.eq("ok", "true");
    // 3 回以上クリックして状態と表示が一致する。
    assert_eq!(
        v.s("s0.dom"),
        "<div><div>\"0\"<button>\"+\"</button></div></div>"
    );
    for i in 1..=4 {
        assert_eq!(
            v.s(&format!("c{i}.dom")),
            format!("<div><div>\"{i}\"<button>\"+\"</button></div></div>"),
            "{:?}",
            v.0
        );
        v.eq(&format!("c{i}.status.state"), "\"running\"");
        // 古い登録は解除され、生きている登録は常に 1 件だけ。
        v.eq(&format!("c{i}.live"), "1");
    }
    // 初回 1 + 再描画 4 = 追加 5、解除は 4（現行の 1 件だけが残る）。
    v.eq("added", "5");
    v.eq("removed", "4");
    // 解除済み・古い世代のイベントは model に届かない。
    assert_eq!(v.s("stale.dom"), v.s("c4.dom"));
    // dispose 後は登録解除・root の空化・イベント無効化。二重 dispose は無害。
    v.eq("dispose1.ok", "true");
    v.eq("dispose2.ok", "true");
    v.eq("after.status.state", "\"disposed\"");
    v.eq("after.live", "0");
    assert_eq!(v.s("afterEvent"), "<div></div>");
    // Model の破棄は dispose の一度だけ。
    let drops = v.raw("dropsAfter");
    assert_eq!(drops, "1", "{:?}", v.0);
}

#[test]
fn submit_always_prevents_default_and_delivers() {
    let dir = base("submit");
    let view = r#"  let mut a = List.new();
  a.push(ui.on_submit(Event.Inc));
  let mut k = List.new();
  k.push(ui.text(ui.display(&m.n)));
  return ui.element(UiTag.Form, a, k);"#;
    let src = prog(SIMPLE_TYPES, "Model { n: 0 }", "none", view, SIMPLE_UPDATE);
    let mjs = build_ui(&dir, &src, &[]);
    let v = run_scene(&dir, &mjs, "submit", "form");
    v.eq("ok", "true");
    v.eq("pd", "[1,1]");
    assert_eq!(v.s("c2.dom"), "<div><form>\"2\"</form></div>");
    // 古い世代の form からの submit も preventDefault し、model には届かない。
    v.eq("stalePd", "1");
    assert_eq!(v.s("stale.dom"), v.s("c2.dom"));
}

#[test]
fn payload_events_are_cloned_for_each_delivery() {
    let dir = base("payload");
    let types = "struct Step {\n  by: Int\n}\n\nenum Event {\n  Add(Step),\n  Reset\n}";
    let update = "  match e {\n    Event.Add(s) => {\n      m.n = m.n + s.by;\n    }\n    Event.Reset => {\n      m.n = 0;\n    }\n  }";
    let src = prog(
        types,
        "Model { n: 0 }",
        "none",
        &button_view("ui.on_click(Event.Add(Step { by: 5 }))"),
        update,
    );
    let mjs = build_ui(&dir, &src, &["--trace-drops"]);
    let v = run_scene(&dir, &mjs, "count", "button");
    v.eq("ok", "true");
    // 同じ保存値から毎回複製して配送するので、5 ずつ増え続ける。
    for i in 1..=4 {
        assert_eq!(
            v.s(&format!("c{i}.dom")),
            format!("<div><div>\"{}\"<button>\"+\"</button></div></div>", 5 * i),
            "{:?}",
            v.0
        );
    }
    // Step の破棄: 配送ごとの複製（update が消費）4 回 + 世代ごとの保存値 5 回（再描画 4 回の旧世代と dispose の現行）。
    // Model は最後に一度だけ。複製を破棄しなければ数が合わない。
    v.eq(
        "drops",
        &format!(
            "[{},\"Model {{ n: 20 }}\"]",
            ["\"Step { by: 5 }\""; 9].join(",")
        ),
    );
}

#[test]
fn invalid_tree_after_update_stops_and_is_recorded() {
    let dir = base("invalid");
    // n が 1 以上になると重複 id を出す。
    let view = r#"  let mut a = List.new();
  a.push(ui.on_click(Event.Inc));
  let mut bk = List.new();
  bk.push(ui.text("+"));
  let mut k = List.new();
  k.push(ui.element(UiTag.Button, a, bk));
  if m.n >= 1 {
    let mut i1 = List.new();
    i1.push(ui.id("dup"));
    k.push(ui.element(UiTag.Span, i1, List.new()));
    let mut i2 = List.new();
    i2.push(ui.id("dup"));
    k.push(ui.element(UiTag.Span, i2, List.new()));
  }
  return ui.element(UiTag.Div, List.new(), k);"#;
    let src = prog(SIMPLE_TYPES, "Model { n: 0 }", "none", view, SIMPLE_UPDATE);
    let mjs = build_ui(&dir, &src, &["--trace-drops"]);
    let v = run_scene(&dir, &mjs, "fail", "button");
    v.eq("ok", "true");
    v.eq("s0.status.state", "\"running\"");
    v.eq("f1.status.state", "\"failed\"");
    v.eq("f1.status.failure.error", "\"InvalidTree\"");
    v.eq("f1.status.failure.kind", "\"stop\"");
    v.eq("f1.live", "0"); // 登録はすべて解除
    assert_eq!(
        v.raw("f1.added"),
        v.raw("f1.removed"),
        "登録した数だけ解除する: {:?}",
        v.0
    );
    v.eq("kids", "0"); // root は空
                       // 停止後のイベントは届かない（状態は変わらない）。
    v.eq("f2.status.failure.error", "\"InvalidTree\"");
    assert_eq!(v.s("f2.dom"), "<div></div>");
    // 失敗後の dispose は無害で、破棄は一度だけ。
    v.eq("dispose.ok", "true");
    v.eq("dispose2.ok", "true");
    v.eq("f3.status.state", "\"disposed\"");
    v.eq("dropCount", "1");
}

#[test]
fn update_overflow_stops_and_releases_everything_once() {
    let dir = base("overflow");
    let src = prog(
        SIMPLE_TYPES,
        "Model { n: 9223372036854775806 }",
        "none",
        &button_view("ui.on_click(Event.Inc)"),
        SIMPLE_UPDATE,
    );
    let mjs = build_ui(&dir, &src, &["--trace-drops"]);
    let v = run_scene(&dir, &mjs, "failAt2", "button");
    v.eq("ok", "true");
    v.eq("c1.status.state", "\"running\"");
    v.eq("f1.status.state", "\"failed\"");
    v.eq("f1.status.failure.kind", "\"stop\"");
    // 言語上の停止は種類・関数・位置を持つ（算術の桁あふれ）。
    assert!(v.0.contains_key("f1.status.failure.stop.func"), "{:?}", v.0);
    v.eq("f1.live", "0");
    assert_eq!(
        v.raw("f1.added"),
        v.raw("f1.removed"),
        "登録した数だけ解除する: {:?}",
        v.0
    );
    v.eq("kids", "0");
    v.eq("dispose.ok", "true");
    v.eq("dropCount", "1"); // Model の破棄は一度だけ
}

#[test]
fn view_contract_violation_stops_the_mount() {
    let dir = base("viewstop");
    let src = prog(
        SIMPLE_TYPES,
        "Model { n: 0 }",
        "m.n < 1",
        &button_view("ui.on_click(Event.Inc)"),
        SIMPLE_UPDATE,
    );
    let mjs = build_ui(&dir, &src, &["--trace-drops"]);
    let v = run_scene(&dir, &mjs, "fail", "button");
    v.eq("ok", "true");
    v.eq("f1.status.state", "\"failed\"");
    v.eq("f1.status.failure.kind", "\"stop\"");
    v.eq("f1.live", "0");
    assert_eq!(
        v.raw("f1.added"),
        v.raw("f1.removed"),
        "登録した数だけ解除する: {:?}",
        v.0
    );
    v.eq("kids", "0");
    v.eq("dropCount", "1");
}

#[test]
fn synchronous_reentry_is_a_host_failure() {
    let dir = base("reenter");
    let mjs = build_ui(&dir, &counter(), &["--trace-drops"]);
    let v = run_scene(&dir, &mjs, "reenter", "button");
    v.eq("f1.status.state", "\"failed\"");
    v.eq("f1.status.failure.kind", "\"host\"");
    v.eq("f1.live", "0");
    assert_eq!(
        v.raw("f1.added"),
        v.raw("f1.removed"),
        "登録した数だけ解除する: {:?}",
        v.0
    );
    v.eq("kids", "0");
    v.eq("dropCount", "1");
}

#[test]
fn dom_exception_during_rerender_stops_and_clears() {
    let dir = base("domthrow");
    let mjs = build_ui(&dir, &counter(), &["--trace-drops"]);
    let v = run_scene(&dir, &mjs, "domthrow", "button");
    v.eq("s0.status.state", "\"running\"");
    v.eq("f1.status.state", "\"failed\"");
    v.eq("f1.status.failure.kind", "\"host\"");
    v.eq("f1.live", "0");
    assert_eq!(
        v.raw("f1.added"),
        v.raw("f1.removed"),
        "登録した数だけ解除する: {:?}",
        v.0
    );
    v.eq("kids", "0");
    v.eq("dropCount", "1");
}

#[test]
fn input_events_are_rejected_with_a_location() {
    let dir = base("inputs");
    let cases = [
        (
            "on_input",
            "ui.on_input(UiInputMap { event: on_text })",
            "UiTag.Input",
        ),
        (
            "on_check",
            "ui.on_check(UiCheckMap { event: on_flag })",
            "UiTag.Input",
        ),
    ];
    for (name, attr, tag) in cases {
        let view = format!(
            "  let mut a = List.new();\n  a.push({attr});\n  return ui.element({tag}, a, List.new());"
        );
        let types = "enum Event {\n  Inc\n}\n\nfn on_text(s: String) -> Event\n  intent \"文字列から Event を作る\"\n  requires none\n  ensures none\n  effects none\n{\n  return Event.Inc;\n}\n\nfn on_flag(b: Bool) -> Event\n  intent \"真偽から Event を作る\"\n  requires none\n  ensures none\n  effects none\n{\n  return Event.Inc;\n}";
        std::fs::write(
            dir.join("app/main.sigil"),
            prog(types, "Model { n: 0 }", "none", &view, SIMPLE_UPDATE),
        )
        .unwrap();
        std::fs::write(dir.join("out.mjs"), "SENTINEL").unwrap();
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
        assert_eq!(o.status.code(), Some(1), "{name}: {}", text(&o));
        let t = text(&o);
        assert!(t.contains(&format!("ui.{name}")), "{name}: {t}");
        assert!(t.contains("未対応"), "{name}: {t}");
        assert!(t.contains("行付近"), "{name}: 位置がない: {t}");
        assert_eq!(
            std::fs::read_to_string(dir.join("out.mjs")).unwrap(),
            "SENTINEL",
            "{name}: 既存の出力を上書きした"
        );
    }
}

#[test]
fn ui_programs_are_still_rejected_outside_ui_mode() {
    let dir = base("outside");
    std::fs::write(dir.join("app/main.sigil"), counter()).unwrap();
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
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    assert!(text(&o).contains("std.ui"), "{}", text(&o));
    assert_eq!(
        std::fs::read_to_string(dir.join("out.mjs")).unwrap(),
        "SENTINEL"
    );
}

#[test]
fn generated_code_has_no_html_or_eval_entry_points() {
    let dir = base("strings");
    let mjs = build_ui(&dir, &counter(), &[]);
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
    // 閉じたアダプター: イベント登録は addEventListener／removeEventListener だけで、dispatchEvent 等は使わない。
    assert!(code.contains("addEventListener") && code.contains("removeEventListener"));
    assert!(!code.contains("dispatchEvent"));
}

#[test]
fn event_types_with_ui_values_or_functions_are_rejected() {
    let dir = base("etype");
    let helper = "fn dbl(x: Int) -> Int\n  intent \"二倍\"\n  requires none\n  ensures none\n  effects none\n{\n  return x + x;\n}";
    let cases: [(&str, String, &str, &str); 3] = [
        (
            "UiNode",
            "enum Event {\n  Go(UiNode<Int>)\n}".to_string(),
            "ui.on_click(Event.Go(ui.text(\"x\")))",
            "std.ui",
        ),
        (
            "関数",
            format!("{helper}\n\nenum Event {{\n  Go(fn(Int) -> Int effects none)\n}}"),
            "ui.on_click(Event.Go(dbl))",
            "関数値",
        ),
        (
            "入れ子の組",
            "struct Wrap {\n  items: List<UiNode<Int>>\n}\n\nenum Event {\n  Go(Wrap)\n}"
                .to_string(),
            "ui.on_click(Event.Go(Wrap { items: List.new() }))",
            "std.ui",
        ),
    ];
    for (name, types, attr, want) in cases {
        let update = "  match e {\n    Event.Go(x) => {\n      m.n = m.n + 1;\n    }\n  }";
        let src = prog(
            types.as_str(),
            "Model { n: 0 }",
            "none",
            &button_view(attr),
            update,
        );
        std::fs::write(dir.join("app/main.sigil"), src).unwrap();
        std::fs::write(dir.join("out.mjs"), "SENTINEL").unwrap();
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
        let t = text(&o);
        assert_eq!(o.status.code(), Some(1), "{name}: {t}");
        assert!(t.contains("イベントの型"), "{name}: {t}");
        assert!(t.contains(want), "{name}: {t}");
        assert!(t.contains("行付近"), "{name}: 位置がない: {t}");
        assert_eq!(
            std::fs::read_to_string(dir.join("out.mjs")).unwrap(),
            "SENTINEL",
            "{name}: 既存の出力を上書きした"
        );
    }
}

#[test]
fn host_failure_while_dropping_the_old_generation_stops_the_mount() {
    let dir = base("tracethrow");
    let types = "struct Step {\n  by: Int\n}\n\nenum Event {\n  Add(Step)\n}";
    let update = "  match e {\n    Event.Add(s) => {\n      m.n = m.n + s.by;\n    }\n  }";
    let src = prog(
        types,
        "Model { n: 0 }",
        "none",
        &button_view("ui.on_click(Event.Add(Step { by: 1 }))"),
        update,
    );
    let mjs = build_ui(&dir, &src, &["--trace-drops"]);
    let v = run_scene(&dir, &mjs, "tracethrow", "button");
    v.eq("f1.status.state", "\"failed\"");
    v.eq("f1.status.failure.kind", "\"host\"");
    v.eq("kids", "0");
}
