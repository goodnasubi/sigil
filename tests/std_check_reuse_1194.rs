//! Issue #1194（ADR 0098 決定 2 の案 B・決定 3、段 R1）。埋め込み標準モジュールの検査結果の再利用。
//!
//! 再利用の有無で結果が変わらないこと（結合の結果・対話実行の各入力の結果）、前提（埋め込みモジュールが
//! 利用者のモジュールを参照しない）、鍵の各要素を変えると再利用されず検査し直されることを固定する。
//! 再利用の切り替えは試験専用の入口（`link_*_cached` と `Session::with_std_reuse`）で行う。
#![allow(clippy::field_reassign_with_default)]

use sigil::effects::{Options as COpts, Primitive, RawOp};
use sigil::exec::{Options, RunError};
use sigil::ir_eval::Session;
use sigil::project::{
    link_entry, link_entry_cached, link_sources, link_sources_cached, StdCheckCache,
};
use sigil::stdlib::embedded::{lookup, EMBEDDED};

const TAIL: &str = "  intent \"x\"\n  requires none\n  ensures none\n";

fn entry(targets: &str, body: &str, effects: &str) -> String {
    format!(
        "module app.main\n  targets {targets}\n  trust none\n\npub fn main() -> Int\n{TAIL}  effects {effects}\n{{\n{body}\n}}\n"
    )
}

fn extra_module(name: &str) -> String {
    format!(
        "module {name}\n  targets server\n  trust none\n\npub fn one() -> Int\n{TAIL}  effects none\n{{\n  return 1;\n}}\n"
    )
}

/// 結合の結果を、成否と診断・構文木の全文で比べられる文字列にする。
fn show(r: Result<sigil::ast::File, sigil::project::ProjectError>) -> String {
    format!("{r:?}")
}

/// 通る入力と、検査の種類ごとに失敗する入力（型・所有権・借用・効果・名前・予約名・未使用の `use`）。
fn programs() -> Vec<String> {
    vec![
        entry("server", "  return 7;", "none"),
        entry("server", "  console.log(&1);\n  return 7;", "console"),
        // 型の誤り
        entry("server", "  let x: Bool = 1;\n  return 7;", "none"),
        // 効果の誤り（宣言にない効果）
        entry("server", "  console.log(&1);\n  return 7;", "none"),
        // 未定義の名前
        entry("server", "  return nothing(1);", "none"),
        // 所有権: 移動のあとの使用
        format!(
            "module app.main\n  targets server\n  trust none\n\nstruct P {{\n  id: Int,\n}}\n\nfn take(p: P) -> Int\n{TAIL}  effects none\n{{\n  return p.id;\n}}\n\npub fn main() -> Int\n{TAIL}  effects none\n{{\n  let p = P {{ id: 1 }};\n  let a = take(p);\n  let b = take(p);\n  return a + b;\n}}\n"
        ),
        // 利用者のファイルでの `use std.…`（予約名）
        "module app.main\n  targets server\n  trust none\n\nuse std.os.alloc.alloc;\n\npub fn main() -> Int\n  intent \"x\"\n  requires none\n  ensures none\n  effects none\n{\n  return 1;\n}\n".to_string(),
        // 出力先が合わない（入口の `targets` と暗黙に結ぶ埋め込みモジュールの `targets` の照合）
        entry("browser", "  return 7;", "none"),
        entry("server", "  return 8;", "none"),
    ]
}

fn variants() -> Vec<(&'static str, COpts)> {
    let base = COpts::default();
    let mut v: Vec<(&'static str, COpts)> = vec![];
    let mut o = base.clone();
    o.trust_base = vec!["app".into()];
    v.push(("trust_base", o));
    let mut o = base.clone();
    o.copy_override = vec![("P".into(), true)];
    v.push(("copy_override", o));
    let mut o = base.clone();
    o.primitives = vec![Primitive {
        signature: "emit(x: Int) -> Int".into(),
        effects: vec!["console".into()],
    }];
    v.push(("primitives", o));
    let mut o = base.clone();
    o.raw_ops = vec![RawOp {
        layer: sigil::stdlib::Layer::Os,
        signature: "alloc(size: Int, align: Int) -> Addr".into(),
        effects: "state".into(),
        requires: "none".into(),
        premise: "試験".into(),
    }];
    v.push(("raw_ops", o));
    let mut o = base.clone();
    o.embedded_extra = vec![("std.os.x".into(), extra_module("std.os.x"))];
    v.push(("embedded_extra", o));
    let mut o = base.clone();
    o.embedded_extra = vec![("std.os.x".into(), extra_module("std.os.x"))];
    o.embedded_roots = vec!["std.os.x".into()];
    v.push(("embedded_roots", o));
    v
}

// ---- 前提: 埋め込みモジュールは利用者のモジュールを参照しない ----

#[test]
fn embedded_modules_use_only_embedded_modules() {
    assert!(!EMBEDDED.is_empty());
    for (name, src) in EMBEDDED {
        let file = sigil::parser::parse_std(src).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        assert_eq!(file.module.name.join("."), *name, "登録名と宣言が違う");
        for u in &file.uses {
            let target = u.path[..u.path.len() - 1].join(".");
            assert!(
                lookup(&target, &[]).is_some(),
                "埋め込みモジュール `{name}` が、レジストリにない `{target}` を `use` している（利用者のモジュールを参照しうる）"
            );
        }
    }
}

// ---- 決定 3: 再利用の有無で結果が同じ ----

#[test]
fn link_sources_result_is_the_same_with_and_without_reuse() {
    let opts = COpts::default();
    let mut cache = StdCheckCache::new();
    let progs = programs();
    // 同じ入力列を 2 周する（1 周目の最初が検査し直し、以降が再利用）。失敗した入力のあとも結果は変わらない。
    for round in 0..2 {
        for (i, p) in progs.iter().enumerate() {
            let want = show(link_sources(&[p], &opts));
            let got = show(link_sources_cached(&[p], &opts, &mut cache));
            assert_eq!(got, want, "周 {round}・入力 {i}");
        }
    }
    assert_eq!(
        cache.misses(),
        1,
        "鍵が同じなら検査し直すのは最初の 1 回だけ"
    );
    assert_eq!(cache.hits(), 2 * progs.len() - 1);
    // 失敗する入力が含まれていること（失敗がこの比較から外れていないこと）。
    let failures = progs
        .iter()
        .filter(|p| link_sources(&[p], &opts).is_err())
        .count();
    assert!(failures >= 5, "失敗する入力が少ない: {failures}");
}

#[test]
fn link_entry_result_is_the_same_with_and_without_reuse() {
    let opts = COpts::default();
    let mut cache = StdCheckCache::new();
    for p in programs() {
        let Ok(file) = sigil::parse(&p) else { continue };
        let want = show(link_entry(file.clone(), &opts));
        let got = show(link_entry_cached(file, &opts, &mut cache));
        assert_eq!(got, want);
    }
    assert!(cache.hits() > 0);
}

#[test]
fn entry_targets_are_checked_on_every_call_even_when_reused() {
    // 出力先が合う入口と合わない入口を、同じ置き場で交互に結ぶ。合わない入口は、再利用のときも同じ診断になる。
    let mut o = COpts::default();
    o.embedded_extra = vec![("std.os.x".into(), extra_module("std.os.x"))];
    o.embedded_roots = vec!["std.os.x".into()];
    let mut cache = StdCheckCache::new();
    for _ in 0..3 {
        for t in ["server", "browser"] {
            let p = entry(t, "  return 1;", "none");
            let want = show(link_sources(&[&p], &o));
            let got = show(link_sources_cached(&[&p], &o, &mut cache));
            assert_eq!(got, want, "targets {t}");
            assert_eq!(got.contains("TargetMismatch"), t == "browser", "{got}");
        }
    }
    assert!(cache.hits() >= 5);
}

#[test]
fn failures_in_embedded_modules_are_not_stored() {
    let bad = "module std.os.bad\n  targets server\n  trust none\n\npub fn f() -> Int\n  intent \"x\"\n  requires none\n  ensures none\n  effects none\n{\n  return nothing();\n}\n";
    let mut o = COpts::default();
    o.embedded_extra = vec![("std.os.bad".into(), bad.into())];
    o.embedded_roots = vec!["std.os.bad".into()];
    let p = entry("server", "  return 1;", "none");
    let mut cache = StdCheckCache::new();
    let want = show(link_sources(&[&p], &o));
    assert!(want.contains("Err"), "{want}");
    for _ in 0..3 {
        assert_eq!(show(link_sources_cached(&[&p], &o, &mut cache)), want);
    }
    assert_eq!(cache.hits(), 0, "失敗は保存しない");
    assert_eq!(cache.misses(), 3);
}

// ---- 決定 3: 鍵の各要素を変えると、再利用されず検査し直される ----

#[test]
fn changing_any_key_element_forces_a_recheck() {
    let p = entry("server", "  return 7;", "none");
    let base = COpts::default();
    for (name, v) in variants() {
        let mut cache = StdCheckCache::new();
        // 基準の鍵で 2 回（1 回目は検査し直し、2 回目は再利用）。
        let _ = link_sources_cached(&[&p], &base, &mut cache);
        let _ = link_sources_cached(&[&p], &base, &mut cache);
        assert_eq!((cache.misses(), cache.hits()), (1, 1), "{name}: 基準");
        // 1 欄だけ変えると、再利用されず検査し直す。結果は再利用なしと同じ。
        let got = show(link_sources_cached(&[&p], &v, &mut cache));
        assert_eq!((cache.misses(), cache.hits()), (2, 1), "{name}: 変えた鍵");
        assert_eq!(got, show(link_sources(&[&p], &v)), "{name}");
        // 元の鍵に戻すと、置き場は新しい鍵のものなので、また検査し直す（古い結果を誤って返さない）。
        let back = show(link_sources_cached(&[&p], &base, &mut cache));
        assert_eq!((cache.misses(), cache.hits()), (3, 1), "{name}: 戻した鍵");
        assert_eq!(back, show(link_sources(&[&p], &base)), "{name}");
    }
}

#[test]
fn changing_root_or_allow_scope_forces_a_recheck() {
    // ADR 0098 決定 2・3: `--root`・`--allow` は鍵の最低限の要素。1 つずつ変えると再利用されず検査し直す。
    let p = entry("server", "  return 7;", "none");
    let o = COpts::default();
    for (name, a, b) in [
        ("root", "allow=None|root=/a", "allow=None|root=/b"),
        ("allow", "allow=None|root=/a", "allow=Some(console)|root=/a"),
    ] {
        let mut cache = StdCheckCache::with_scope(a);
        let want = show(link_sources(&[&p], &o));
        assert_eq!(show(link_sources_cached(&[&p], &o, &mut cache)), want);
        assert_eq!(show(link_sources_cached(&[&p], &o, &mut cache)), want);
        assert_eq!((cache.misses(), cache.hits()), (1, 1), "{name}: 基準");
        cache.set_scope(b);
        assert_eq!(show(link_sources_cached(&[&p], &o, &mut cache)), want);
        assert_eq!((cache.misses(), cache.hits()), (2, 1), "{name}: 変えた鍵");
    }
}

// ---- 対話実行（Session）の各入力の結果が、再利用の有無で完全に一致する ----

const HEAD: &str = r#"module s
targets server
trust none

struct Probe {
  id: Int,
}

fn make(id: Int) -> Probe
  intent "試験"
  requires none
  ensures none
  effects none
{
  return Probe { id: id };
}

fn take(p: Probe) -> Int
  intent "試験"
  requires none
  ensures none
  effects none
{
  return p.id;
}

fn peek(p: &Probe) -> Int
  intent "試験"
  requires none
  ensures none
  effects none
{
  return p.id;
}

"#;

fn src(stmts: &[&str]) -> String {
    let eff = if stmts.iter().any(|x| x.contains("console.")) {
        "console"
    } else {
        "none"
    };
    let mut s = HEAD.to_string();
    s.push_str(&format!(
        "pub fn main()\n  intent \"試験\"\n  requires none\n  ensures none\n  effects {eff}\n{{\n"
    ));
    for st in stmts {
        s.push_str(&format!("  {st}\n"));
    }
    s.push_str("}\n");
    s
}

fn opts() -> Options {
    Options {
        trace_drops: true,
        capture_console: true,
        ..Options::default()
    }
}

fn run(reuse: bool, inputs: &[Vec<&str>]) -> Vec<String> {
    let mut s = Session::with_std_reuse(opts(), "main", reuse);
    let mut log = vec![];
    for stmts in inputs {
        let o = s.step(&src(stmts));
        // 診断（種類・位置・メッセージ）・評価結果・停止・破棄の順序を全文で残す。
        log.push(format!("{o:?}"));
    }
    let f = s.finish();
    log.push(format!("{f:?}"));
    log
}

#[test]
fn session_steps_are_identical_with_and_without_reuse() {
    // 成功・型の誤り・所有権（移動のあとの使用）・借用・効果の拒否・再定義に当たる文の変更・停止・
    // 失敗のあとの次の入力、を含める。各入力は、それまでの文の全体（`Session::step` の規約）。
    let inputs: Vec<Vec<&str>> = vec![
        vec!["let a = make(1);"],
        vec!["let a = make(1);", "let b = make(2);"],
        // 型の誤り（失敗。セッションは続く）
        vec!["let a = make(1);", "let b = make(2);", "let c: Bool = 1;"],
        // 効果の誤り（宣言なしの console）は src() が宣言を足すので、移動のあとの使用で所有権の誤りを作る
        vec![
            "let a = make(1);",
            "let b = make(2);",
            "let n = take(a);",
            "let m = take(a);",
        ],
        // 借用
        vec![
            "let a = make(1);",
            "let b = make(2);",
            "console.log(&peek(&a));",
        ],
        // 完了した文を変える（失敗）
        vec![
            "let a = make(9);",
            "let b = make(2);",
            "console.log(&peek(&a));",
        ],
        // 失敗のあとの続き
        vec![
            "let a = make(1);",
            "let b = make(2);",
            "console.log(&peek(&a));",
            "let n = take(a);",
            "console.log(&n);",
        ],
        // 存在しない関数
        vec![
            "let a = make(1);",
            "let b = make(2);",
            "console.log(&peek(&a));",
            "let n = take(a);",
            "console.log(&n);",
            "console.log(&missing(1));",
        ],
    ];
    let without = run(false, &inputs);
    let with = run(true, &inputs);
    assert_eq!(with, without);
    // 失敗する入力と成功する入力の両方が含まれていること。
    let errors = without.iter().filter(|l| l.contains("error: Some")).count();
    assert!(errors >= 3 && errors < without.len() - 1, "{errors}");
}

#[test]
fn session_reuse_does_not_change_after_stop() {
    // 停止（スタックの枯渇ではなく、効果の拒否に当たる入力）のあとも、再利用の有無で次の入力の結果が変わらない。
    let inputs: Vec<Vec<&str>> = vec![
        vec!["console.log(&1);"],
        vec!["console.log(&1);", "let x: Bool = 1;"],
        vec!["console.log(&1);", "console.log(&2);"],
    ];
    assert_eq!(run(true, &inputs), run(false, &inputs));
}

#[allow(dead_code)]
fn _uses(_: RunError) {}
