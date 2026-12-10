//! Issue #1016（レーン C1）。入れ子のパターン（`match nodes.get(i) { Some(Node.Obj(fl)) => ... }`）で取り出したあと、
//! 元の `List` の以降の読みが壊れていた（欄の中身が借用でなく**移動**で束縛され、リストの要素が空になった）。
//! 評価器・JS 出力・Wasm 出力が同じ値になることを固定する。Node.js が要る。
//! **Node.js の成功は実ブラウザでの動作を意味しない**。

use std::path::{Path, PathBuf};
use std::process::Command;

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");

const SRC: &str = r#"module app.main
  targets browser
  trust none

enum Node {
  Obj(List<Int>),
  Num(Int),
}

fn len_nested(nodes: &List<Node>, i: Int) -> Int
  intent "入れ子パターンで欄数"
  requires none
  ensures none
  effects none
{
  let mut r = 0 - 1;
  match nodes.get(i) {
    Some(Node.Obj(fl)) => {
      r = fl.len();
    }
    _ => {}
  }
  return r;
}

fn num_at(nodes: &List<Node>, i: Int) -> Int
  intent "i 番目の数"
  requires none
  ensures none
  effects none
{
  let mut r = 0 - 1;
  match nodes.get(i) {
    Some(Node.Num(x)) => {
      r = x;
    }
    _ => {}
  }
  return r;
}

pub fn probe(n: Int) -> Int
  intent "入れ子の取り出し後に元の List を読む"
  requires none
  ensures none
  effects none
{
  let mut inner = List.new();
  inner.push(1);
  inner.push(2);
  inner.push(3);
  let mut nodes = List.new();
  nodes.push(Node.Obj(inner));
  nodes.push(Node.Num(7));
  let a = len_nested(&nodes, 0);
  let a2 = len_nested(&nodes, 0);
  let v = match nodes.get(0) {
    Some(Node.Obj(fl)) => fl.len(),
    _ => 0 - 1,
  };
  let v2 = match nodes.get(0) {
    Some(Node.Obj(fl)) => fl.len(),
    _ => 0 - 1,
  };
  let b = num_at(&nodes, 1);
  return a * 1000 + a2 * 100 + v * 10 + v2 + b * 10000 + nodes.len() + n;
}
"#;

// 3*1000 + 3*100 + 3*10 + 3 + 7*10000 + 2（取り出しを 4 回しても、リストの 0 番目が壊れない）。
const EXPECT: i64 = 73335;

fn dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "sigil_eval_nested_1016_{tag}_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("app")).unwrap();
    std::fs::write(d.join("app/main.sigil"), SRC).unwrap();
    d
}

fn sigil(d: &Path, args: &[&str]) -> (bool, String) {
    let o = Command::new(SIGIL)
        .current_dir(d)
        .args(args)
        .output()
        .unwrap();
    (
        o.status.success(),
        format!(
            "{}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        ),
    )
}

fn eval(d: &Path, n: i64) -> i64 {
    let (ok, out) = sigil(
        d,
        &[
            "run",
            "--root",
            ".",
            "app/main.sigil",
            "probe",
            &n.to_string(),
        ],
    );
    assert!(ok, "評価器: {out}");
    out.trim()
        .parse()
        .unwrap_or_else(|_| panic!("評価器の出力: {out}"))
}

fn node(d: &Path, script: &str) -> Vec<String> {
    std::fs::write(d.join("case.mjs"), script).unwrap();
    let o = Command::new("node")
        .arg("case.mjs")
        .current_dir(d)
        .output()
        .unwrap();
    assert!(
        o.status.success(),
        "node: {}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8_lossy(&o.stdout)
        .lines()
        .map(String::from)
        .collect()
}

const PRELUDE: &str = r#"
import { readFileSync } from "node:fs";
globalThis.fetch = async (u) => new Response(readFileSync(new URL(u)), { status: 200, headers: { "content-type": "application/wasm" } });
const show = (r) => JSON.stringify(r, (k, v) => (typeof v === "bigint" ? v.toString() + "n" : v));
"#;

#[test]
fn nested_pattern_extraction_leaves_the_list_readable_in_evaluator_js_and_wasm() {
    let d = dir("same");
    assert_eq!(eval(&d, 0), EXPECT, "評価器");
    let want = format!("\"value\":\"{EXPECT}n\"");
    let (ok, out) = sigil(
        &d,
        &[
            "build",
            "--emit",
            "js",
            "--root",
            ".",
            "app/main.sigil",
            "probe",
            "-o",
            "out_js.mjs",
        ],
    );
    assert!(ok, "JS の生成: {out}");
    let js = node(
        &d,
        &format!("{PRELUDE}\nconst m = await import('./out_js.mjs');\nconsole.log(show(m.invoke([0n], {{}})));\n"),
    );
    let (ok, out) = sigil(
        &d,
        &[
            "build",
            "--emit",
            "wasm",
            "--root",
            ".",
            "app/main.sigil",
            "probe",
            "-o",
            "out_wasm.mjs",
        ],
    );
    assert!(ok, "Wasm の生成: {out}");
    let wasm = node(
        &d,
        &format!("{PRELUDE}\nconst m = await import('./out_wasm.mjs');\nconst l = await m.load({{}});\nconsole.log(show(l.invoke([0n])));\n"),
    );
    for (name, got) in [("JS", &js), ("Wasm", &wasm)] {
        assert!(
            got.len() == 1 && got[0].contains(&want),
            "{name}: 期待 {want} 実際 {got:?}"
        );
    }
    let _ = std::fs::remove_dir_all(&d);
}
