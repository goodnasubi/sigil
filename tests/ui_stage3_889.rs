//! Issue #889（P2-2 実装段 3、ADR 0040 決定 2〜4・6）: `sigil build --emit js --ui` の試験。
//!
//! 生成した ES module を Node.js 上の fake DOM で動かし、`mount(rootElement, host)` の root 検査・初期描画・
//! 閉じた DOM アダプター・cleanup・初期化失敗を確かめる。**Node.js の成功は実ブラウザでの動作を意味しない**
//! （実ブラウザ試験は P2-2 の完了段。本段は生成コードの試験まで）。Node.js が無い環境ではこの試験は失敗する。

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");

/// 最小の fake DOM。呼び出しを記録し、`firstChild`・`isConnected`・`ownerDocument.defaultView.Element` を持つ。
const FAKE_DOM: &str = r#"
export function makeDom() {
  const calls = [];
  const win = {};
  class Node_ { constructor(doc) { this.ownerDocument = doc; } }
  class Element extends Node_ {
    constructor(doc, tag) {
      super(doc); this.localName = tag; this.kids = []; this.attrs = {}; this.isConnected = false;
      this.value = undefined; this.checked = undefined;
    }
    get firstChild() { return this.kids[0] ?? null; }
    setAttribute(k, v) { calls.push("setAttribute"); this.attrs[k] = v; }
    replaceChildren(...n) { calls.push("replaceChildren"); this.kids = n; }
  }
  class Text extends Node_ { constructor(doc, t) { super(doc); this.data = t; } }
  win.Element = Element;
  const doc = {
    defaultView: win,
    createElement(t) { calls.push("createElement"); return new Element(doc, t); },
    createTextNode(t) { calls.push("createTextNode"); return new Text(doc, t); },
  };
  const root = new Element(doc, "div");
  root.isConnected = true;
  return { doc, root, calls, win, Element, mk: (tag) => { const e = new Element(doc, tag); e.isConnected = true; return e; } };
}
export function dump(n) {
  if (n.data !== undefined) return JSON.stringify(n.data);
  const a = Object.entries(n.attrs).map(([k, v]) => `${k}=${JSON.stringify(v)}`).join(" ");
  const extra = (n.value !== undefined ? ` value=${JSON.stringify(n.value)}` : "") + (n.checked !== undefined ? ` checked=${n.checked}` : "");
  return `<${n.localName}${a ? " " + a : ""}${extra}>${n.kids.map(dump).join("")}</${n.localName}>`;
}
"#;

/// 場面ごとの検証用の入口。結果は 1 行の JSON にして標準出力へ出す。引数: `<mjs> <場面>`。
const DRIVER: &str = r#"
import { pathToFileURL } from "node:url";
import { makeDom, dump } from "./fakedom.mjs";
const [mjs, scene] = process.argv.slice(2);
const mod = await import(pathToFileURL(mjs).href);
const out = { exports: Object.keys(mod).sort() };
const host = { log() {}, traceDrop(t) { (out.drops ??= []).push(t); } };
switch (scene) {
  case "render": {
    const d = makeDom();
    const r = mod.mount(d.root, host);
    out.ok = r.ok;
    out.failure = r.failure ?? null;
    out.dom = dump(d.root);
    out.calls = [...new Set(d.calls)].sort();
    out.keys = r.ok ? Object.keys(r.controller).sort() : [];
    out.frozen = r.ok ? Object.isFrozen(r.controller) : null;
    out.status1 = r.ok ? r.controller.status() : null;
    if (r.ok) {
      out.dispose1 = r.controller.dispose();
      out.dispose2 = r.controller.dispose();
      out.status2 = r.controller.status();
      out.after = dump(d.root);
      out.afterKids = d.root.kids.length;
      const again = mod.mount(d.root, host);
      out.remountOk = again.ok;
    }
    break;
  }
  case "fail": {
    const d = makeDom();
    const r = mod.mount(d.root, host);
    out.ok = r.ok;
    out.failure = r.failure ?? null;
    out.kids = d.root.kids.length;
    out.dom = dump(d.root);
    const again = mod.mount(d.root, host);
    out.again = { ok: again.ok, failure: again.failure ?? null };
    break;
  }
  case "domthrow": {
    const d = makeDom();
    let n = 0;
    const orig = d.doc.createElement;
    d.doc.createElement = (t) => { if (n++ === 1) throw new Error("boom"); return orig(t); };
    const r = mod.mount(d.root, host);
    out.ok = r.ok;
    out.failure = r.failure ?? null;
    out.kids = d.root.kids.length;
    n = -100;
    const again = mod.mount(d.root, host);
    out.again = { ok: again.ok };
    break;
  }
  case "roots": {
    const res = {};
    const msg = (r) => (r.ok ? "ok" : r.failure.kind + ":" + r.failure.message);
    { const d = makeDom(); res.nonObject = msg(mod.mount(null, host)); res.plain = msg(mod.mount({}, host)); }
    { const d = makeDom(); d.root.kids.push({}); res.nonEmpty = msg(mod.mount(d.root, host)); }
    { const d = makeDom(); d.root.isConnected = false; res.detached = msg(mod.mount(d.root, host)); }
    for (const t of ["html", "head", "body"]) { const d = makeDom(); const e = d.mk(t); res[t] = msg(mod.mount(e, host)); }
    { const a = makeDom(); const b = makeDom(); const foreign = b.mk("div"); foreign.ownerDocument = a.doc; res.otherRealm = msg(mod.mount(foreign, host)); }
    { const d = makeDom(); const r1 = mod.mount(d.root, host); res.first = msg(r1); res.dup = msg(mod.mount(d.root, host));
      r1.controller.dispose(); res.afterDispose = msg(mod.mount(d.root, host)); }
    out.res = res;
    break;
  }
  case "trace": {
    const d = makeDom();
    const r = mod.mount(d.root, host);
    out.ok = r.ok;
    out.before = (out.drops ?? []).length;
    r.controller.dispose();
    out.afterFirst = (out.drops ?? []).slice();
    r.controller.dispose();
    out.afterSecond = (out.drops ?? []).length;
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

const RICH_VIEW: &str = r#"  let mut kids = List.new();
  kids.push(ui.text("<script>alert(1)</script> & <img src=x onerror=alert(1)> \"'"));
  kids.push(ui.text(ui.display(&m.n)));
  let mut la = List.new();
  la.push(ui.label_for("name"));
  let mut lk = List.new();
  lk.push(ui.text("Name"));
  kids.push(ui.element(UiTag.Label, la, lk));
  let mut ia = List.new();
  ia.push(ui.id("name"));
  ia.push(ui.name("nm"));
  ia.push(ui.placeholder("p"));
  ia.push(ui.required(true));
  ia.push(ui.value("v&<"));
  kids.push(ui.element(UiTag.Input, ia, List.new()));
  let mut ca = List.new();
  ca.push(ui.input_kind(UiInputKind.Checkbox));
  ca.push(ui.checked(true));
  ca.push(ui.disabled(true));
  kids.push(ui.element(UiTag.Input, ca, List.new()));
  let mut ta = List.new();
  ta.push(ui.value("area text"));
  kids.push(ui.element(UiTag.Textarea, ta, List.new()));
  let mut bk = List.new();
  bk.push(ui.text("Go"));
  kids.push(ui.element(UiTag.Button, List.new(), bk));
  let mut aa = List.new();
  match ui.url("/docs?a=1#top") {
    Ok(u) => {
      aa.push(ui.href(u));
    }
    Err(e) => {
    }
  }
  let mut ak = List.new();
  ak.push(ui.text("docs"));
  kids.push(ui.element(UiTag.A, aa, ak));
  let mut fk = List.new();
  fk.push(ui.element(UiTag.Span, List.new(), List.new()));
  kids.push(ui.fragment(fk));
  let mut da = List.new();
  da.push(ui.id("root-div"));
  da.push(ui.class_name("c1 c2"));
  da.push(ui.title("t"));
  return ui.element(UiTag.Div, da, kids);"#;

const MOUNT_START: &str =
    "  return ui.mount(root, Model { n: 42 }, UiProgram { view: view, update: update });";

/// 見本のプログラム全体。`view_body`・`start_body` を差し替える。
fn prog(view_body: &str, start_body: &str) -> String {
    format!(
        r#"module app.main
  targets browser
  trust none

struct Model {{
  n: Int
}}

enum Event {{
  Go
}}

fn view(m: &Model) -> UiNode<Event>
  intent "見本の画面"
  requires none
  ensures none
  effects none
{{
{view_body}
}}

fn update(m: &mut Model, e: Event) -> Unit
  intent "何もしない"
  requires none
  ensures none
  effects none
{{
}}

fn start(root: UiRoot) -> Result<UiMount, UiError>
  intent "マウントする"
  requires none
  ensures none
  effects dom
{{
{start_body}
}}
"#
    )
}

fn simple_view() -> &'static str {
    "  return ui.text(\"hi\");"
}

fn base(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sigil_ui889s3_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("app")).unwrap();
    std::fs::write(d.join("fakedom.mjs"), FAKE_DOM).unwrap();
    std::fs::write(d.join("driver.mjs"), DRIVER).unwrap();
    d
}

fn write_src(dir: &Path, src: &str) {
    std::fs::write(dir.join("app/main.sigil"), src).unwrap();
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

/// `sigil build --emit js --ui` で `out.mjs` を作る（成功を要求する）。
fn build_ui(dir: &Path, src: &str, extra: &[&str]) -> PathBuf {
    write_src(dir, src);
    let mut args = vec!["build", "--emit", "js", "--ui", "--root", "."];
    args.extend_from_slice(extra);
    args.extend_from_slice(&["app/main.sigil", "start", "-o", "out.mjs"]);
    let o = cli(dir, &args);
    assert!(o.status.success(), "ビルドに失敗: {}", text(&o));
    dir.join("out.mjs")
}

/// 場面の結果（`キー<TAB>JSON` の行。入れ子のキーは `.` でつなぐ）。
struct Scene(std::collections::HashMap<String, String>);

impl Scene {
    /// キーの JSON 値（文字列は引用符つき）。
    fn raw(&self, k: &str) -> &str {
        self.0
            .get(k)
            .unwrap_or_else(|| panic!("キー {k} がない: {:?}", self.0))
    }
    /// 文字列の値（引用符と脱出を外す）。
    fn s(&self, k: &str) -> String {
        let r = self.raw(k);
        assert!(r.starts_with('"'), "{k} は文字列でない: {r}");
        unescape(&r[1..r.len() - 1])
    }
    fn eq(&self, k: &str, want: &str) {
        assert_eq!(self.raw(k), want, "{k}: {:?}", self.0);
    }
}

fn unescape(s: &str) -> String {
    let mut o = String::new();
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            o.push(c);
            continue;
        }
        match it.next() {
            Some('n') => o.push('\n'),
            Some('t') => o.push('\t'),
            Some('"') => o.push('"'),
            Some('\\') => o.push('\\'),
            Some('/') => o.push('/'),
            Some('u') => {
                let h: String = it.by_ref().take(4).collect();
                o.push(char::from_u32(u32::from_str_radix(&h, 16).unwrap()).unwrap());
            }
            Some(x) => o.push(x),
            None => {}
        }
    }
    o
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

#[test]
fn entry_checks_before_generation() {
    let dir = base("entry");
    // 正常な入口は通る。
    build_ui(&dir, &prog(simple_view(), MOUNT_START), &[]);
    // 不正な入口は生成前に終了 1 で拒否され、出力は作られず、既存の出力も上書きされない。
    let good = prog(simple_view(), MOUNT_START);
    let cases = [
        (
            "引数が UiRoot でない",
            good.replace("start(root: UiRoot)", "start(root: Int)"),
        ),
        (
            "引数が 2 つ",
            good.replace("start(root: UiRoot)", "start(root: UiRoot, n: Int)"),
        ),
        (
            "戻り値が違う",
            good.replace(
                "-> Result<UiMount, UiError>\n  intent \"マウントする\"",
                "-> Int\n  intent \"マウントする\"",
            ),
        ),
        ("効果が none", good.replace("effects dom", "effects none")),
        (
            "効果が dom 以外も含む",
            good.replace("effects dom", "effects dom, console"),
        ),
    ];
    for (name, src) in cases {
        let _ = std::fs::remove_file(dir.join("out.mjs"));
        write_src(&dir, &src);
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
        assert_eq!(
            std::fs::read_to_string(dir.join("out.mjs")).unwrap(),
            "SENTINEL",
            "{name}: 既存の出力を上書きした"
        );
    }
    // 存在しない入口。
    write_src(&dir, &good);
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
            "nope",
            "-o",
            "out2.mjs",
        ],
    );
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    assert!(!dir.join("out2.mjs").exists());
}

#[test]
fn ui_option_checks() {
    let dir = base("opts");
    write_src(&dir, &prog(simple_view(), MOUNT_START));
    let run = |args: &[&str]| -> i32 {
        let _ = std::fs::remove_file(dir.join("o.mjs"));
        let mut a = vec!["build"];
        a.extend_from_slice(args);
        a.extend_from_slice(&["--root", ".", "app/main.sigil", "start", "-o", "o.mjs"]);
        let o = cli(&dir, &a);
        let code = o.status.code().unwrap();
        if code != 0 {
            assert!(
                !dir.join("o.mjs").exists(),
                "{args:?}: 部分的な出力が残った"
            );
        }
        code
    };
    assert_eq!(run(&["--emit", "js", "--ui"]), 0);
    assert_eq!(run(&["--emit", "js", "--ui", "--trace-drops"]), 0);
    // native の `--ui`、`--emit` なしの `--ui`、重複・未知・矛盾した指定は終了 1。
    assert_eq!(run(&["--emit", "native", "--ui"]), 1);
    assert_eq!(run(&["--ui"]), 1);
    assert_eq!(run(&["--emit", "js", "--ui", "--ui"]), 1);
    assert_eq!(run(&["--emit", "js", "--emit", "js", "--ui"]), 1);
    assert_eq!(run(&["--emit", "js", "--uii"]), 1);
    assert_eq!(run(&["--emit", "js", "--ui", "--raw-argv"]), 1);
    assert_eq!(run(&["--emit", "js", "--ui", "--trust-base", "x"]), 1);
}

#[test]
fn initial_render_uses_only_the_closed_adapter() {
    let dir = base("render");
    let mjs = build_ui(&dir, &prog(RICH_VIEW, MOUNT_START), &[]);
    let v = run_scene(&dir, &mjs, "render");
    v.eq("exports", r#"["mount"]"#);
    v.eq("ok", "true");
    let dom = v.s("dom");
    // `<script>` や `<img onerror>` を含むテキストは文字として表示される（マークアップにならない）。
    assert!(
        dom.contains(r#""<script>alert(1)</script> & <img src=x onerror=alert(1)> \"'""#),
        "{dom}"
    );
    assert!(dom.contains(r#""42""#), "{dom}");
    // 要素・属性・value・checked。Button は type=button、Input は type を持つ。
    assert!(
        dom.contains(r#"<div id="root-div" class="c1 c2" title="t">"#),
        "{dom}"
    );
    assert!(dom.contains(r#"<label for="name">"Name"</label>"#), "{dom}");
    assert!(
        dom.contains(r#"<input type="text" id="name" name="nm" placeholder="p" required="" value="v&<"></input>"#),
        "{dom}"
    );
    assert!(
        dom.contains(r#"<input type="checkbox" disabled="" checked=true></input>"#),
        "{dom}"
    );
    assert!(
        dom.contains(r#"<textarea value="area text"></textarea>"#),
        "{dom}"
    );
    assert!(
        dom.contains(r#"<button type="button">"Go"</button>"#),
        "{dom}"
    );
    assert!(
        dom.contains(r#"<a href="/docs?a=1#top">"docs"</a>"#),
        "{dom}"
    );
    assert!(dom.contains("<span></span>"), "{dom}");
    // DOM への呼び出しは閉じた集合だけ。
    v.eq(
        "calls",
        r#"["createElement","createTextNode","replaceChildren","setAttribute"]"#,
    );
    // controller は dispose と status だけ。dispose は冪等で、root は空になり、解放される。
    v.eq("keys", r#"["dispose","status"]"#);
    v.eq("frozen", "true");
    v.eq("status1.state", "\"running\"");
    v.eq("dispose1.ok", "true");
    v.eq("dispose2.ok", "true");
    v.eq("status2.state", "\"disposed\"");
    v.eq("afterKids", "0");
    v.eq("remountOk", "true"); // dispose 後に同じ root へ再マウントできる
                               // 生成物に任意 JS・HTML の入口が含まれない。
    let js = std::fs::read_to_string(&mjs).unwrap();
    for bad in [
        "innerHTML",
        "outerHTML",
        "insertAdjacentHTML",
        "eval(",
        "Function(",
        "document.",
        "globalThis.document",
        "import(",
        "setAttributeNS",
        "setHTML",
        "createContextualFragment",
        "DOMParser",
        "write(",
    ] {
        assert!(!js.contains(bad), "生成物に {bad} が含まれる");
    }
}

#[test]
fn root_checks_and_duplicate_mounts() {
    let dir = base("roots");
    // 何も描画しない view（描画した子が root を空でなくする前に、重複マウントの検査に当たるようにする）。
    let mjs = build_ui(
        &dir,
        &prog("  return ui.fragment(List.new());", MOUNT_START),
        &[],
    );
    let v = run_scene(&dir, &mjs, "roots");
    let r = format!("{:?}", v.0);
    let s = |k: &str| v.s(&format!("res.{k}"));
    assert!(s("nonObject").starts_with("entry:"), "{r}");
    assert!(s("plain").starts_with("entry:"), "{r}");
    assert!(s("nonEmpty").contains("空でない"), "{r}");
    assert!(s("detached").contains("接続"), "{r}");
    for t in ["html", "head", "body"] {
        assert!(s(t).contains("html・head・body"), "{t}: {r}");
    }
    assert!(s("otherRealm").contains("realm"), "{r}");
    assert_eq!(s("first"), "ok", "{r}");
    assert!(s("dup").contains("既にマウント"), "{r}");
    assert_eq!(s("afterDispose"), "ok", "{r}");
}

#[test]
fn init_failures_return_err_and_leave_root_empty() {
    let dir = base("fail");
    let dup_view = r#"  let mut a1 = List.new();
  a1.push(ui.id("a"));
  let mut a2 = List.new();
  a2.push(ui.id("a"));
  let mut kids = List.new();
  kids.push(ui.element(UiTag.Span, a1, List.new()));
  kids.push(ui.element(UiTag.Span, a2, List.new()));
  return ui.fragment(kids);"#;
    let big_view = r#"  let mut kids = List.new();
  let mut i = 0;
  while i < 10001 {
    kids.push(ui.text("x"));
    i = i + 1;
  }
  return ui.fragment(kids);"#;
    let input_kids = r#"  let mut kids = List.new();
  kids.push(ui.text("child"));
  return ui.element(UiTag.Input, List.new(), kids);"#;
    let cases = [
        ("重複 id", dup_view, "InvalidTree"),
        ("上限超過", big_view, "LimitExceeded"),
        ("Input に子", input_kids, "InvalidTree"),
    ];
    for (_name, view, want) in cases {
        let mjs = build_ui(&dir, &prog(view, MOUNT_START), &[]);
        let v = run_scene(&dir, &mjs, "fail");
        let q = format!("\"{want}\"");
        v.eq("ok", "false");
        v.eq("failure.kind", "\"entry\"");
        v.eq("failure.error", &q);
        v.eq("kids", "0"); // root が空のまま
                           // root は解放されていて、再度マウントを試みても「既にマウント」にはならない。
        v.eq("again.failure.error", &q);
    }
}

#[test]
fn entry_err_and_unmount_clean_up_the_root() {
    let dir = base("unmount");
    let unmount_then_err = r#"  match ui.mount(root, Model { n: 1 }, UiProgram { view: view, update: update }) {
    Ok(m) => {
      ui.unmount(m);
      return Err(UiError.HostFailure);
    }
    Err(e) => {
      return Err(e);
    }
  }"#;
    let implicit_drop_then_err = r#"  match ui.mount(root, Model { n: 1 }, UiProgram { view: view, update: update }) {
    Ok(m) => {
      return Err(UiError.LimitExceeded);
    }
    Err(e) => {
      return Err(e);
    }
  }"#;
    for (_name, start, want) in [
        ("unmount", unmount_then_err, "HostFailure"),
        ("暗黙の破棄", implicit_drop_then_err, "LimitExceeded"),
    ] {
        let mjs = build_ui(&dir, &prog(RICH_VIEW, start), &[]);
        let v = run_scene(&dir, &mjs, "fail");
        let q = format!("\"{want}\"");
        v.eq("ok", "false");
        v.eq("failure.kind", "\"entry\"");
        v.eq("failure.error", &q);
        v.eq("kids", "0"); // DOM が切り離されている
        v.eq("again.failure.error", &q); // root が解放されている
    }
}

#[test]
fn url_rules_in_generated_code() {
    let dir = base("url");
    let start = |u: &str| {
        format!(
            r#"  match ui.url("{u}") {{
    Ok(u) => {{
      return ui.mount(root, Model {{ n: 1 }}, UiProgram {{ view: view, update: update }});
    }}
    Err(e) => {{
      return Err(e);
    }}
  }}"#
        )
    };
    let long = format!("/{}", "a".repeat(4096));
    let cases: Vec<(&str, Option<&str>)> = vec![
        ("/a?b=1#c", None),
        ("#x", None),
        ("/%41", None),
        ("//evil", Some("InvalidUrl")),
        ("https://x", Some("InvalidUrl")),
        ("a", Some("InvalidUrl")),
        ("/a b", Some("InvalidUrl")),
        ("/%zz", Some("InvalidUrl")),
        ("/%2f%2f", Some("InvalidUrl")),
        ("/a\\\\b", Some("InvalidUrl")),
        ("/%0a", Some("InvalidUrl")),
        (long.as_str(), Some("LimitExceeded")),
    ];
    for (u, want) in cases {
        let mjs = build_ui(&dir, &prog(simple_view(), &start(u)), &[]);
        let v = run_scene(&dir, &mjs, "fail");
        match want {
            None => v.eq("ok", "true"),
            Some(w) => {
                v.eq("ok", "false");
                v.eq("failure.error", &format!("\"{w}\""));
            }
        }
    }
}

#[test]
fn dispose_drops_owned_values_exactly_once() {
    let dir = base("trace");
    let mjs = build_ui(&dir, &prog(simple_view(), MOUNT_START), &["--trace-drops"]);
    let v = run_scene(&dir, &mjs, "trace");
    v.eq("ok", "true");
    v.eq("before", "0"); // マウント中に model を破棄しない
    assert!(
        v.raw("afterFirst").starts_with("[\"") && v.raw("afterFirst").contains("Model"),
        "{:?}",
        v.0
    );
    assert_eq!(v.raw("afterFirst").matches("Model").count(), 1, "{:?}", v.0);
    v.eq("afterSecond", "1"); // 二重 dispose で破棄が二重に実行されない
}

#[test]
fn event_attributes_are_rejected_with_a_location() {
    let dir = base("events");
    let cases = [
        ("on_click", "ui.on_click(Event.Go)", "UiTag.Button"),
        ("on_submit", "ui.on_submit(Event.Go)", "UiTag.Form"),
    ];
    for (name, attr, tag) in cases {
        let view = format!(
            "  let mut a = List.new();\n  a.push({attr});\n  return ui.element({tag}, a, List.new());"
        );
        write_src(&dir, &prog(&view, MOUNT_START));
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
        assert!(t.contains("行付近"), "{name}: 位置がない: {t}");
        assert!(t.contains("view"), "{name}: 依存元がない: {t}");
        assert_eq!(
            std::fs::read_to_string(dir.join("out.mjs")).unwrap(),
            "SENTINEL",
            "{name}: 既存の出力を上書きした"
        );
    }
}

#[test]
fn ui_programs_are_still_rejected_outside_the_ui_build() {
    let dir = base("outside");
    let probe = r#"
fn probe() -> Int
  intent "view を呼ぶだけ"
  requires none
  ensures none
  effects none
{
  let n = view(&Model { n: 1 });
  return 0;
}
"#;
    write_src(
        &dir,
        &format!("{}{probe}", prog(simple_view(), MOUNT_START)),
    );
    for (name, args) in [
        (
            "emit js",
            vec![
                "build",
                "--emit",
                "js",
                "--root",
                ".",
                "app/main.sigil",
                "start",
                "-o",
                "o.mjs",
            ],
        ),
        (
            "native",
            vec![
                "build",
                "--root",
                ".",
                "app/main.sigil",
                "start",
                "-o",
                "o.bin",
            ],
        ),
        ("run", vec!["run", "--root", ".", "app/main.sigil", "probe"]),
    ] {
        let o = cli(&dir, &args);
        assert!(!o.status.success(), "{name}: {}", text(&o));
        assert!(text(&o).contains("std.ui"), "{name}: {}", text(&o));
        assert!(
            !dir.join("o.mjs").exists() && !dir.join("o.bin").exists(),
            "{name}"
        );
    }
}

#[test]
fn dom_exception_and_view_stop_leave_the_root_empty() {
    let dir = base("domthrow");
    // 描画中の DOM 例外は `Err(HostFailure)`（root は空、権利は解放される）。
    let two = r#"  let mut kids = List.new();
  kids.push(ui.element(UiTag.Span, List.new(), List.new()));
  kids.push(ui.element(UiTag.Span, List.new(), List.new()));
  return ui.fragment(kids);"#;
    let mjs = build_ui(&dir, &prog(two, MOUNT_START), &[]);
    let v = run_scene(&dir, &mjs, "domthrow");
    v.eq("ok", "false");
    v.eq("failure.kind", "\"entry\"");
    v.eq("failure.error", "\"HostFailure\"");
    v.eq("kids", "0");
    v.eq("again.ok", "true");
    // `view` の中の停止（ゼロ除算）は `failure.kind=stop`。root は空のまま解放される。
    let stop = "  let z = m.n - m.n;\n  let q = 1 / z;\n  return ui.text(\"x\");";
    let mjs = build_ui(&dir, &prog(stop, MOUNT_START), &[]);
    let v = run_scene(&dir, &mjs, "fail");
    v.eq("ok", "false");
    v.eq("failure.kind", "\"stop\"");
    v.eq("kids", "0");
    // 二度目も「既にマウント」ではなく同じ停止になる（root が解放されている）。
    v.eq("again.failure.kind", "\"stop\"");
}

/// `move` クロージャの `view` が捕捉した構造体は、マウントが所有し、cleanup でちょうど一度だけ破棄される。
#[test]
fn captured_values_of_view_are_owned_by_the_mount() {
    let dir = base("captured");
    let src = |view_body: &str| {
        let p = prog("  return ui.text(\"x\");", "");
        let start = format!(
            r#"  let cfg = Cfg {{ n: 7 }};
  return ui.mount(root, Model {{ n: 1 }}, UiProgram {{ view: move |m| {{
{view_body}
  }}, update: update }});"#
        );
        let p = p.replace("{\n\n}\n", "{\n}\n"); // 見本の `start` は後で差し替える
        let head = p.split("fn start").next().unwrap().to_string();
        format!(
            "{head}struct Cfg {{\n  n: Int\n}}\n\nfn start(root: UiRoot) -> Result<UiMount, UiError>\n  intent \"マウントする\"\n  requires none\n  ensures none\n  effects dom\n{{\n{start}\n}}\n"
        )
    };
    let ok_view = "    return ui.text(ui.display(&cfg.n));";
    let mjs = build_ui(&dir, &src(ok_view), &["--trace-drops"]);
    let v = run_scene(&dir, &mjs, "trace");
    v.eq("ok", "true");
    // マウント中は何も破棄されず、dispose で `Cfg` と `Model` がそれぞれ一度だけ破棄される（捕捉値 → model の順）。
    v.eq("before", "0");
    let first = v.raw("afterFirst");
    assert_eq!(first.matches("Cfg").count(), 1, "{:?}", v.0);
    assert_eq!(first.matches("Model").count(), 1, "{:?}", v.0);
    assert!(
        first.find("Cfg").unwrap() < first.find("Model").unwrap(),
        "{first}"
    );
    v.eq("afterSecond", "2");
    // 木の検査の失敗でも、捕捉値は一度だけ破棄される。
    let dup = "    let mut a1 = List.new();\n    a1.push(ui.id(\"a\"));\n    let mut a2 = List.new();\n    a2.push(ui.id(\"a\"));\n    let mut kids = List.new();\n    kids.push(ui.element(UiTag.Span, a1, List.new()));\n    kids.push(ui.element(UiTag.Span, a2, List.new()));\n    return ui.fragment(kids);";
    let mjs = build_ui(&dir, &src(dup), &["--trace-drops"]);
    let v = run_scene(&dir, &mjs, "fail");
    v.eq("failure.error", "\"InvalidTree\"");
    let d = v.raw("drops");
    assert_eq!(d.matches("Cfg").count(), 2, "{:?}", v.0); // 2 回の mount 試行で 1 回ずつ
    assert_eq!(d.matches("Model").count(), 2, "{:?}", v.0);
    // `view` の中の停止でも同じ。
    let stop = "    let z = cfg.n - cfg.n;\n    let q = 1 / z;\n    return ui.text(\"x\");";
    let mjs = build_ui(&dir, &src(stop), &["--trace-drops"]);
    let v = run_scene(&dir, &mjs, "fail");
    v.eq("failure.kind", "\"stop\"");
    let d = v.raw("drops");
    assert_eq!(d.matches("Model").count(), 2, "{:?}", v.0);
}
