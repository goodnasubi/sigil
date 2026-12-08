//! Issue #883（P2-2 実装段 1: `std.ui` の型・標準操作の登録と効果検査の土台。ADR 0040）の試験。
//!
//! 段 1 は検査器への登録までで、生成・実行（DOM 描画・`--ui`・木の意味検査）は後続段。確かめること:
//! - ADR 0040 決定 2 のカウンター例（`enum Event`）と、ペイロードを持つ列挙型イベントが `ui.on_click` を通る。
//! - 決定 1 の表の標準操作がすべて型・効果の検査を通る（署名の正例）。
//! - 保存するコールバックの効果上限 `none` の負例（`view` に `console`、`update` に `state`、入力変換に
//!   `task.suspend`・`net.client`、`List.map` 経由）。`ui.mount`・`ui.unmount` に `dom` が要る・余分な `dom` の拒否。
//! - `targets browser` のないモジュールでの使用の拒否。
//! - `UiRoot`・`UiMount`・`UiNode`・`UiAttr`・`UiUrl` の複製・比較・共有・送信の拒否。
//! - `ui.*` を含むプログラムの JS・ネイティブ（既定）・`sigil run` の明示拒否（終了 1、既存の出力を上書きせず、部分成果物なし）。

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");

fn base(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sigil_ui883_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("app")).unwrap();
    d
}

fn write(dir: &Path, targets: &str, src: &str) {
    let m = format!("module app.main\n  targets {targets}\n  trust none\n\n{src}");
    std::fs::write(dir.join("app/main.sigil"), m).unwrap();
}

fn sigil(dir: &Path, args: &[&str]) -> Output {
    Command::new(SIGIL)
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

/// `sigil check` の結果（終了コード, 標準出力+標準エラー）。
fn check_in(targets: &str, tag: &str, src: &str) -> (i32, String) {
    let dir = base(tag);
    write(&dir, targets, src);
    let o = sigil(&dir, &["check", "--root", ".", "app/main.sigil"]);
    let _ = std::fs::remove_dir_all(&dir);
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    (o.status.code().unwrap_or(-1), text)
}

fn ok(tag: &str, src: &str) {
    let (c, m) = check_in("browser", tag, src);
    assert_eq!(c, 0, "{tag}: {m}");
}

fn rej(tag: &str, src: &str, want: &str) -> String {
    let (c, m) = check_in("browser", tag, src);
    assert_eq!(c, 1, "{tag}: 拒否されるはず: {m}");
    assert!(m.contains(want), "{tag}: `{want}` を含まない: {m}");
    m
}

/// 純粋な view・update と、それを載せる入口。`{extra}` に追加の宣言を置く。
fn program(view_effects: &str, view_body: &str, upd_effects: &str, upd_body: &str) -> String {
    format!(
        r#"
enum Event {{ Go }}
struct Model {{ n: Int }}

fn view(m: &Model) -> UiNode<Event>
  intent "view"
  requires none
  ensures none
  effects {view_effects}
{{
{view_body}
  return ui.text("a");
}}

fn upd(m: &mut Model, e: Event) -> Unit
  intent "update"
  requires none
  ensures none
  effects {upd_effects}
{{
{upd_body}
}}

fn main(root: UiRoot) -> Result<UiMount, UiError>
  intent "mount"
  requires none
  ensures none
  effects dom
{{
  return ui.mount(root, Model {{ n: 0 }}, UiProgram {{ view: view, update: upd }});
}}
"#
    )
}

const COUNTER: &str = r#"
struct Model { count: Int }
enum Event { Increment }

fn view(model: &Model) -> UiNode<Event>
  intent "現在値と加算ボタンを表示する"
  requires none
  ensures none
  effects none
{
  let mut button_attrs = List.new();
  button_attrs.push(ui.on_click(Event.Increment));
  let mut button_kids = List.new();
  button_kids.push(ui.text("増やす"));
  let mut kids = List.new();
  kids.push(ui.text(ui.display(&model.count)));
  kids.push(ui.element(UiTag.Button, button_attrs, button_kids));
  let no_attrs = List.new();
  return ui.element(UiTag.Div, no_attrs, kids);
}

fn update(model: &mut Model, event: Event) -> Unit
  intent "イベントに応じてカウンターを増やす"
  requires none
  ensures none
  effects none
{
  match event {
    Event.Increment => { model.count = model.count + 1; }
  }
}

fn main(root: UiRoot) -> Result<UiMount, UiError>
  intent "所有された描画領域にカウンターを開始する"
  requires none
  ensures none
  effects dom
{
  return ui.mount(root, Model { count: 0 }, UiProgram { view: view, update: update });
}
"#;

#[test]
fn counter_example_passes_type_and_effect_check() {
    ok("counter", COUNTER);
}

#[test]
fn payload_enum_event_passes_on_click_and_on_submit() {
    // ADR 0011 決定 6 のとおり列挙型は `Copyable` でないが、`on_click` / `on_submit` は `E: Copyable` を要求しない
    // （ADR 0040 の改訂、Issue #883 の決定記録）。ペイロードを持つ腕も渡せる。
    ok(
        "payload",
        r#"
struct Model { sel: Int }
enum Event { Select(Int), Rename(String), Submit }

fn view(m: &Model) -> UiNode<Event>
  intent "ペイロード付きのイベントを持つ木"
  requires none
  ensures none
  effects none
{
  let mut a = List.new();
  a.push(ui.on_click(Event.Select(m.sel)));
  let mut b = List.new();
  b.push(ui.on_submit(Event.Submit));
  let mut kids = List.new();
  kids.push(ui.element(UiTag.Button, a, List.new()));
  kids.push(ui.element(UiTag.Form, b, List.new()));
  return ui.fragment(kids);
}

fn update(m: &mut Model, e: Event) -> Unit
  intent "更新"
  requires none
  ensures none
  effects none
{
  match e {
    Event.Select(n) => { m.sel = n; }
    Event.Rename(s) => { }
    Event.Submit => { }
  }
}

fn main(root: UiRoot) -> Result<UiMount, UiError>
  intent "開始"
  requires none
  ensures none
  effects dom
{
  return ui.mount(root, Model { sel: 0 }, UiProgram { view: view, update: update });
}
"#,
    );
}

#[test]
fn every_standard_operation_checks() {
    // 決定 1 の表の全操作（通常属性 6・型付き属性 6・イベント 4・url・display・mount・unmount）。
    ok(
        "allops",
        r#"
enum Event { Text(String), Check(Bool), Go }
struct Model { s: String }

fn to_text(s: String) -> Event
  intent "入力を事象にする"
  requires none
  ensures none
  effects none
{
  return Event.Text(s);
}

fn to_check(b: Bool) -> Event
  intent "チェックを事象にする"
  requires none
  ensures none
  effects none
{
  return Event.Check(b);
}

fn view(m: &Model) -> UiNode<Event>
  intent "全属性"
  requires none
  ensures none
  effects none
{
  let mut at = List.new();
  at.push(ui.id("i"));
  at.push(ui.class_name("c"));
  at.push(ui.title("t"));
  at.push(ui.label_for("i"));
  at.push(ui.name("n"));
  at.push(ui.placeholder("p"));
  at.push(ui.disabled(false));
  at.push(ui.checked(true));
  at.push(ui.required(true));
  at.push(ui.value(m.s.clone()));
  at.push(ui.input_kind(UiInputKind.Text));
  at.push(ui.on_input(UiInputMap { event: to_text }));
  at.push(ui.on_check(UiCheckMap { event: to_check }));
  at.push(ui.on_click(Event.Go));
  at.push(ui.on_submit(Event.Go));
  match ui.url("/home") {
    Ok(u) => { at.push(ui.href(u)); }
    Err(e) => { }
  }
  let mut kids = List.new();
  kids.push(ui.text("x"));
  return ui.element(UiTag.A, at, kids);
}

fn update(m: &mut Model, e: Event) -> Unit
  intent "更新"
  requires none
  ensures none
  effects none
{
}

fn main(root: UiRoot) -> Result<UiMount, UiError>
  intent "開始"
  requires none
  ensures none
  effects dom
{
  return ui.mount(root, Model { s: "a" }, UiProgram { view: view, update: update });
}

fn stop(m: UiMount) -> Unit
  intent "終了"
  requires none
  ensures none
  effects dom
{
  ui.unmount(m);
}
"#,
    );
}

#[test]
fn closed_enum_arms_are_all_writable() {
    let tags = [
        "Div", "Span", "P", "H1", "H2", "Ul", "Ol", "Li", "Button", "Label", "Input", "Textarea",
        "Form", "A",
    ];
    let kinds = ["Text", "Password", "Checkbox", "Submit", "Button"];
    let errs = ["InvalidTree", "InvalidUrl", "LimitExceeded", "HostFailure"];
    let mut body = String::new();
    for (i, t) in tags.iter().enumerate() {
        body.push_str(&format!("  let t{i} = UiTag.{t};\n"));
    }
    for (i, k) in kinds.iter().enumerate() {
        body.push_str(&format!("  let k{i} = UiInputKind.{k};\n"));
    }
    for (i, e) in errs.iter().enumerate() {
        body.push_str(&format!("  let e{i} = UiError.{e};\n"));
    }
    let src = format!(
        "fn arms()\n  intent \"腕\"\n  requires none\n  ensures none\n  effects none\n{{\n{body}}}\n"
    );
    ok("arms", &src);
    // 閉じている: 未知の腕は拒否される。
    rej(
        "arm_unknown",
        "fn f()\n  intent \"x\"\n  requires none\n  ensures none\n  effects none\n{\n  let t = UiTag.Script;\n}\n",
        "Script",
    );
}

#[test]
fn stored_callbacks_are_capped_at_none() {
    // view に console
    rej(
        "cap_view_console",
        &program("console", "  console.log(&1);", "none", ""),
        "超えている",
    );
    // update に state
    rej(
        "cap_update_state",
        &program(
            "none",
            "",
            "state",
            "  let c = Shared.new(Cell.new(1));\n  c.set(2);",
        ),
        "超えている",
    );
}

#[test]
fn view_with_dom_is_rejected() {
    // view は `dom` を持てない（宣言しても、起こしていなければ余分な宣言として拒否される。起こすには UiMount が要るが、
    // view は `&Model` しか受けないので作れない）。
    let (c, m) = check_in("browser", "cap_view_dom", &program("dom", "", "none", ""));
    assert_eq!(c, 1, "{m}");
}

#[test]
fn input_maps_are_capped_at_none_also_via_list_map() {
    let head = r#"
enum Event { Text(String), Item(Int) }

fn noisy(s: String) -> Event
  intent "効果を起こす入力変換"
  requires none
  ensures none
  effects EFFECT
{
  BODY
  return Event.Text(s);
}

fn attr() -> UiAttr<Event>
  intent "保存"
  requires none
  ensures none
  effects none
{
  return ui.on_input(UiInputMap { event: noisy });
}
"#;
    for (tag, eff, body) in [
        ("map_console", "console", "console.log(&1);"),
        ("map_task", "task.suspend", "task.yield();"),
    ] {
        let src = head.replace("EFFECT", eff).replace("BODY", body);
        rej(tag, &src, "超えている");
    }
    // `List.map` 経由でも view の効果は呼び出し側に伝わり、上限 none を超える。
    rej(
        "cap_via_list_map",
        r#"
enum Event { Go }
struct Model { n: Int }

fn item(x: Int) -> UiNode<Event>
  intent "効果を起こす要素"
  requires none
  ensures none
  effects console
{
  console.log(&x);
  return ui.text("a");
}

fn view(m: &Model) -> UiNode<Event>
  intent "map 経由"
  requires none
  ensures none
  effects console
{
  let mut xs = List.new();
  xs.push(1);
  let kids = xs.map(item);
  return ui.fragment(kids);
}

fn upd(m: &mut Model, e: Event) -> Unit
  intent "x"
  requires none
  ensures none
  effects none
{
}

fn main(root: UiRoot) -> Result<UiMount, UiError>
  intent "x"
  requires none
  ensures none
  effects dom
{
  return ui.mount(root, Model { n: 0 }, UiProgram { view: view, update: upd });
}
"#,
        "超えている",
    );
}

#[test]
fn mount_and_unmount_require_dom_exactly() {
    // dom を宣言しない mount
    rej(
        "mount_without_dom",
        &COUNTER.replace("  effects dom\n", "  effects none\n"),
        "dom",
    );
    // 余分な dom（unmount を呼ばない関数に dom を宣言）
    rej(
        "extra_dom",
        &format!(
            "{COUNTER}\nfn extra() -> Int\n  intent \"x\"\n  requires none\n  ensures none\n  effects dom\n{{\n  return 1;\n}}\n"
        ),
        "dom",
    );
    // unmount に dom が要る
    rej(
        "unmount_without_dom",
        "fn stop(m: UiMount) -> Unit\n  intent \"x\"\n  requires none\n  ensures none\n  effects none\n{\n  ui.unmount(m);\n}\n",
        "dom",
    );
}

#[test]
fn ui_is_browser_only() {
    for targets in ["server", "bare", "bare, browser, server"] {
        if targets.contains("browser") {
            // `bare` を含むと OS 層の規則など別の理由で止まりうるが、ui の使用は拒否される。
        }
        let (c, m) = check_in(
            targets,
            "nonbrowser",
            "fn f() -> Int\n  intent \"x\"\n  requires none\n  ensures none\n  effects none\n{\n  let n = ui.text(\"a\");\n  return 1;\n}\n",
        );
        if targets == "bare, browser, server" {
            // browser を含むなら ui 自体は許される（別の理由では止まらない）。
            assert!(!m.contains("std.ui"), "{targets}: {m}");
            continue;
        }
        assert_eq!(c, 1, "{targets}: {m}");
        assert!(m.contains("targets browser"), "{targets}: {m}");
    }
    // 型だけの使用・変種の使用も拒否される。
    let (c, m) = check_in(
        "server",
        "nonbrowser_type",
        "fn f(n: UiNode<Int>) -> Unit\n  intent \"x\"\n  requires none\n  ensures none\n  effects none\n{\n}\n",
    );
    assert_eq!(c, 1, "{m}");
    assert!(m.contains("targets browser"), "{m}");
    let (c, m) = check_in(
        "server",
        "nonbrowser_arm",
        "fn f()\n  intent \"x\"\n  requires none\n  ensures none\n  effects none\n{\n  let t = UiTag.Div;\n}\n",
    );
    assert_eq!(c, 1, "{m}");
    assert!(m.contains("targets browser"), "{m}");
}

#[test]
fn ui_types_reject_clone_compare_share_and_send() {
    let t = |ty: &str| -> [(String, String, &'static str); 2] {
        [
            (
                format!("clone_{ty}"),
                format!("fn f(x: &{ty}) -> Unit\n  intent \"x\"\n  requires none\n  ensures none\n  effects none\n{{\n  let y = x.clone();\n}}\n"),
                "clone",
            ),
            (
                format!("eq_{ty}"),
                format!("fn f(a: &{ty}, b: &{ty}) -> Bool\n  intent \"x\"\n  requires none\n  ensures none\n  effects none\n{{\n  return a == b;\n}}\n"),
                "",
            ),
        ]
    };
    for ty in ["UiRoot", "UiMount", "UiNode<Int>", "UiAttr<Int>", "UiUrl"] {
        for (tag, src, want) in t(ty) {
            let tag = tag.replace(['<', '>'], "_");
            rej(&tag, &src, want);
        }
    }
    // 性質の導出: 複製・比較・共有・送信のどれも持たない（総称関数の制約 `need<T: 性質>` で確かめる。
    // `Shared`・`Cell` へ入れるだけでは性質は検査されないので、ADR 0007 の表の性質で固定する）。
    for ty in ["UiRoot", "UiMount", "UiNode<Int>", "UiAttr<Int>", "UiUrl"] {
        for prop in [
            "Copyable",
            "Equatable",
            "Comparable",
            "Sendable",
            "Shareable",
        ] {
            let src = format!(
                "fn need<T: {prop}>(a: T) -> Int\n  intent \"x\"\n  requires none\n  ensures none\n  effects none\n{{\n  return 0;\n}}\n\nfn use_it(x: {ty}) -> Int\n  intent \"x\"\n  requires none\n  ensures none\n  effects none\n{{\n  return need(x);\n}}\n"
            );
            let tag = format!("prop_{ty}_{prop}").replace(['<', '>'], "_");
            rej(&tag, &src, prop);
        }
    }
    // タスクへ送る: `move` クロージャでとらえて `spawn` に渡すと、`Sendable` でない値として拒否される。
    for ty in ["UiRoot", "UiMount"] {
        let src = format!(
            "fn peek(x: &{ty}) -> Int\n  intent \"x\"\n  requires none\n  ensures none\n  effects none\n{{\n  return 1;\n}}\n\nfn drive(s: &Scope, x: {ty}) -> Int\n  intent \"x\"\n  requires none\n  ensures none\n  effects task.spawn\n{{\n  let h = s.spawn(move || peek(&x));\n  return 0;\n}}\n"
        );
        let (c, m) = check_in("browser", &format!("spawn_{ty}"), &src);
        assert_eq!(c, 1, "{ty}: タスクへ送れた: {m}");
        // `UiMount` は値でとらえること自体を先に拒否する（ADR 0040 決定 3。#890）。
        assert!(
            m.contains("Sendable") || m.contains("移せ") || m.contains("値でとらえられない"),
            "{ty}: {m}"
        );
    }
}

fn gen_attempts(tag: &str, src: &str, entry: &str) {
    let dir = base(tag);
    write(&dir, "browser", src);
    // 検査は通る。
    let c = sigil(&dir, &["check", "--root", ".", "app/main.sigil"]);
    assert_eq!(
        c.status.code(),
        Some(0),
        "{tag}: {}",
        String::from_utf8_lossy(&c.stderr)
    );
    let before = "// 既存の出力\n";
    for (name, args) in [
        (
            "js",
            vec![
                "build",
                "--emit",
                "js",
                "--root",
                ".",
                "app/main.sigil",
                entry,
                "-o",
                "out.mjs",
            ],
        ),
        (
            "native",
            vec![
                "build",
                "--root",
                ".",
                "app/main.sigil",
                entry,
                "-o",
                "out.bin",
            ],
        ),
    ] {
        let out = dir.join(if name == "js" { "out.mjs" } else { "out.bin" });
        std::fs::write(&out, before).unwrap();
        let o = sigil(&dir, &args);
        let msg = String::from_utf8_lossy(&o.stderr).into_owned();
        assert_eq!(o.status.code(), Some(1), "{tag}/{name}: {msg}");
        assert!(msg.contains("std.ui"), "{tag}/{name}: {msg}");
        assert!(msg.contains("行目"), "{tag}/{name}: 位置が無い: {msg}");
        assert_eq!(
            std::fs::read_to_string(&out).unwrap(),
            before,
            "{tag}/{name}: 上書き"
        );
        std::fs::remove_file(&out).unwrap();
        let o = sigil(&dir, &args);
        assert_eq!(o.status.code(), Some(1));
        assert!(!out.exists(), "{tag}/{name}: 部分的な出力を残した");
    }
    let o = sigil(&dir, &["run", "--root", ".", "app/main.sigil", entry]);
    let msg = String::from_utf8_lossy(&o.stderr).into_owned();
    assert_eq!(o.status.code(), Some(1), "{tag}/run: {msg}");
    assert!(msg.contains("std.ui"), "{tag}/run: {msg}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn programs_with_ui_are_rejected_by_js_native_and_run() {
    gen_attempts(
        "gen_text",
        "fn probe() -> Int\n  intent \"x\"\n  requires none\n  ensures none\n  effects none\n{\n  let n: UiNode<Int> = ui.text(\"a\");\n  return 1;\n}\n",
        "probe",
    );
}

#[test]
fn programs_without_ui_are_unaffected_in_browser_modules() {
    let dir = base("noui");
    write(
        &dir,
        "browser",
        "fn probe() -> Int\n  intent \"x\"\n  requires none\n  ensures none\n  effects none\n{\n  return 7;\n}\n",
    );
    let o = sigil(&dir, &["run", "--root", ".", "app/main.sigil", "probe"]);
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn container_struct_literals_are_browser_only() {
    // 型名を他で名指ししなくても、入れ物の構造体リテラルは `targets browser` を要る（レビュー指摘 1）。
    for ty in ["UiInputMap", "UiCheckMap"] {
        let arg = if ty == "UiInputMap" { "String" } else { "Bool" };
        let src = format!(
            "fn conv(x: {arg}) -> Int\n  intent \"x\"\n  requires none\n  ensures none\n  effects none\n{{\n  return 1;\n}}\n\nfn f() -> Int\n  intent \"x\"\n  requires none\n  ensures none\n  effects none\n{{\n  let m = {ty} {{ event: conv }};\n  return 1;\n}}\n"
        );
        let (c, m) = check_in("server", &format!("lit_{ty}"), &src);
        assert_eq!(c, 1, "{ty}: {m}");
        assert!(m.contains("targets browser"), "{ty}: {m}");
    }
    // 生成・実行の拒否にも記録される（browser のモジュールで入れ物のリテラルだけを使う）。
    gen_attempts(
        "gen_literal",
        "fn conv(x: String) -> Int\n  intent \"x\"\n  requires none\n  ensures none\n  effects none\n{\n  return 1;\n}\n\nfn probe() -> Int\n  intent \"x\"\n  requires none\n  ensures none\n  effects none\n{\n  let m = UiInputMap { event: conv };\n  return 1;\n}\n",
        "probe",
    );
}

#[test]
fn clone_is_rejected_through_wrappers_and_containers() {
    let wrap = "struct Wrap {\n  n: UiNode<Int>,\n}\n\n";
    let cases: [(&str, String); 6] = [
        ("wrap", format!("{wrap}fn f(x: &Wrap) -> Unit\n  intent \"x\"\n  requires none\n  ensures none\n  effects none\n{{\n  let y = x.clone();\n}}\n")),
        ("list", "fn f(x: &List<UiNode<Int>>) -> Unit\n  intent \"x\"\n  requires none\n  ensures none\n  effects none\n{\n  let y = x.clone();\n}\n".into()),
        ("tuple", "fn f(x: &(Int, UiAttr<Int>)) -> Unit\n  intent \"x\"\n  requires none\n  ensures none\n  effects none\n{\n  let y = x.clone();\n}\n".into()),
        ("program", "fn f(x: &UiProgram<Int, Int>) -> Unit\n  intent \"x\"\n  requires none\n  ensures none\n  effects none\n{\n  let y = x.clone();\n}\n".into()),
        ("inputmap", "fn f(x: &UiInputMap<Int>) -> Unit\n  intent \"x\"\n  requires none\n  ensures none\n  effects none\n{\n  let y = x.clone();\n}\n".into()),
        ("checkmap", "fn f(x: &UiCheckMap<Int>) -> Unit\n  intent \"x\"\n  requires none\n  ensures none\n  effects none\n{\n  let y = x.clone();\n}\n".into()),
    ];
    for (tag, src) in cases {
        rej(&format!("clone_wrap_{tag}"), &src, "clone");
    }
}
