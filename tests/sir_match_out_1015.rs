//! Issue #1015（レーン C1）。ループの中で `let part = match xs.get(j) { Some(s) => s.clone(), None => "" };` を作り、
//! 条件つきで可変変数へ `out = part;` と代入する関数が、SIR の検証で「すでに破棄したかもしれない値をもう一度破棄している」と
//! 内部エラーになり、JS・Wasm 出力が得られなかった。検証器は、移動済みの値の破棄（何もしない）のあとを「破棄済み」とみなして
//! いたため、ループの次の周回の先頭の後始末の破棄を誤って拒否していた。
//! 評価器・JS 出力・Wasm 出力が同じ値になることを固定する。Node.js が要る。
//! **Node.js の成功は実ブラウザでの動作を意味しない**。

use std::path::{Path, PathBuf};
use std::process::Command;

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");

const SRC: &str = r#"module app.main
  targets browser
  trust none

fn pick(xs: &List<String>, i: Int) -> String
  intent "i 番目だけを取り出す（ループの中で値を選ぶ match の結果を、条件つきで可変変数へ代入する）"
  requires none
  ensures none
  effects none
{
  let mut out = "";
  let mut j = 0;
  while j < xs.len() {
    let part = match xs.get(j) {
      Some(s) => s.clone(),
      None => "",
    };
    if j == i {
      out = part;
    }
    j = j + 1;
  }
  return out;
}

fn pick_always(xs: &List<String>) -> String
  intent "最後の要素（毎回代入する）"
  requires none
  ensures none
  effects none
{
  let mut out = "";
  let mut j = 0;
  while j < xs.len() {
    let part = match xs.get(j) {
      Some(s) => s.clone(),
      None => "",
    };
    out = part;
    j = j + 1;
  }
  return out;
}

fn pick_once(xs: &List<String>, i: Int) -> String
  intent "ループなしで同じ形"
  requires none
  ensures none
  effects none
{
  let mut out = "";
  let part = match xs.get(i) {
    Some(s) => s.clone(),
    None => "",
  };
  out = part;
  return out;
}

pub fn probe(n: Int) -> Int
  intent "文字数で結果を確かめる"
  requires none
  ensures none
  effects none
{
  let mut xs = List.new();
  xs.push("ab");
  xs.push("cde");
  xs.push("fghi");
  if n < 3 {
    return pick(&xs, n).char_count();
  }
  if n == 3 {
    return pick(&xs, 9).char_count();
  }
  if n == 4 {
    return pick_always(&xs).char_count();
  }
  return pick_once(&xs, n - 5).char_count();
}
"#;

const EXPECT: [i64; 8] = [2, 3, 4, 0, 4, 2, 3, 4];

fn dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "sigil_sir_match_out_1015_{tag}_{}",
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
fn match_result_moved_inside_a_loop_builds_and_agrees_in_evaluator_js_and_wasm() {
    let d = dir("same");
    for (n, e) in EXPECT.iter().enumerate() {
        assert_eq!(eval(&d, n as i64), *e, "評価器 n={n}");
    }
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
        &format!("{PRELUDE}\nconst m = await import('./out_js.mjs');\nfor (let n = 0n; n < 8n; n++) console.log(show(m.invoke([n], {{}})));\n"),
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
        &format!("{PRELUDE}\nconst m = await import('./out_wasm.mjs');\nconst l = await m.load({{}});\nfor (let n = 0n; n < 8n; n++) console.log(show(l.invoke([n])));\n"),
    );
    for (name, got) in [("JS", &js), ("Wasm", &wasm)] {
        assert_eq!(got.len(), EXPECT.len(), "{name}: {got:?}");
        for (i, line) in got.iter().enumerate() {
            let want = format!("\"value\":\"{}n\"", EXPECT[i]);
            assert!(
                line.contains(&want),
                "{name} n={i}: 期待 {want} 実際 {line}"
            );
        }
    }
    let _ = std::fs::remove_dir_all(&d);
}
