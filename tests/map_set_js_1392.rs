//! `Map<V>`・`Set`（#1392、ADR 0107）の JavaScript 出力。
//! 同じ関数を評価器とネイティブ（common::run）と、`sigil build --emit js` の生成物（Node.js）で実行し、結果の一致を確かめる。
//! Node.js の成功はブラウザ対応を意味しない（ADR 0039 決定 6）。Node.js が無い環境では失敗する（読み飛ばさない）。

mod common;

use std::path::PathBuf;
use std::process::Command;

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");

const SRC: &str = r#"module app.main
  targets browser
  trust none

fn run() -> Int
  intent "対応表と集合の結果を 1 つの Int にまとめる"
  requires none
  ensures none
  effects none
{
  let mut m = Map.new();
  let a = m.insert("a", 1);
  let b = m.insert("b", 2);
  let c = m.insert("c", 3);
  let again = m.insert("b", 20);
  let gone = m.remove(&"a");
  let got = m.get(&"b");
  let mut total = 0;
  if a && b && c && !again { total = total + 1; }
  if gone.is_some() && !m.contains_key(&"a") { total = total + 10; }
  if got.is_some() { total = total + 100; }
  let vals = m.values();
  total = total + vals.len() * 1000;
  let mut s = Set.new();
  let x1 = s.add("x");
  let y1 = s.add("y");
  let x2 = s.add("x");
  let dropped = s.remove(&"x");
  if x1 && y1 && !x2 && dropped && s.contains(&"y") && !s.contains(&"x") {
    total = total + 10000;
  }
  total = total + s.len() * 100000;
  return total + m.len() * 1000000;
}
"#;

fn temp_dir() -> PathBuf {
    let d = std::env::temp_dir().join(format!("sigil_mapset_js1392_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("app")).unwrap();
    d
}

#[test]
fn map_and_set_emit_js_and_match_the_evaluator() {
    let expected = common::run(SRC, "run", &[])
        .unwrap_or_else(|e| panic!("{e}"))
        .value;
    let d = temp_dir();
    std::fs::write(d.join("app/main.sigil"), SRC).unwrap();
    let out = d.join("out.mjs");
    let built = Command::new(SIGIL)
        .current_dir(&d)
        .args([
            "build",
            "--emit",
            "js",
            "--root",
            ".",
            "app/main.sigil",
            "run",
            "-o",
        ])
        .arg(&out)
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "JS 出力に失敗: {}",
        String::from_utf8_lossy(&built.stderr)
    );
    let driver = r#"
import { pathToFileURL } from "node:url";
const mod = await import(pathToFileURL(process.argv[1]).href);
const r = mod.invoke([], {});
console.log(r.ok ? String(r.value) : "FAIL " + JSON.stringify(r.failure));
"#;
    let ran = Command::new("node")
        .args(["--input-type=module", "-e", driver])
        .arg(&out)
        .output()
        .expect("node（ES module の実行環境）が必要");
    assert!(
        ran.status.success(),
        "node が失敗: {}",
        String::from_utf8_lossy(&ran.stderr)
    );
    let got = String::from_utf8_lossy(&ran.stdout).trim().to_string();
    assert_eq!(got, expected, "JS の結果が評価器と一致しない");
    let _ = std::fs::remove_dir_all(&d);
}
