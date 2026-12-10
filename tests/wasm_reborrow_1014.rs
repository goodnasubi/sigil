//! Issue #1014（レーン C2）。Wasm 出力で、借用の引数（`xs: &List<String>`）や `match` で束縛した参照を、別の関数へ
//! `&xs`・`&c` と渡し直すと、受け取った側で空・不正な値になった。JS 出力・評価器と Wasm 出力が同じ値になることを固定する。
//!
//! 同じソースを、評価器（`sigil run`）・JS 出力・Wasm 出力で動かし、同じ整数になることを比べる。Node.js が要る。
//! **Node.js の成功は実ブラウザでの動作を意味しない**。

use std::path::{Path, PathBuf};
use std::process::Command;

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");

const SRC: &str = r#"module app.main
  targets browser
  trust none

pub struct P {
  name: String,
  n: Int,
}

pub fn mk(name: String, n: Int) -> P
  intent "P を作る"
  requires none
  ensures none
  effects none
{
  return P { name: name, n: n };
}

fn len_of(xs: &List<String>, i: Int) -> Int
  intent "i 番目の文字列のバイト数（無ければ -1）"
  requires none
  ensures none
  effects none
{
  let mut r = 0 - 1;
  match xs.get(i) {
    Some(s) => {
      r = s.char_count();
    }
    None => {}
  }
  return r;
}

fn via_param(xs: &List<String>, i: Int) -> Int
  intent "借用の引数を、そのまま別の関数へ &xs と渡し直す"
  requires none
  ensures none
  effects none
{
  return len_of(&xs, i);
}

fn name_len(p: &P) -> Int
  intent "構造体の欄を読む"
  requires none
  ensures none
  effects none
{
  return p.name.char_count() + p.n;
}

fn via_match(ps: &List<P>) -> Int
  intent "match で束縛した参照 c を、別の関数へ &c と渡し直す"
  requires none
  ensures none
  effects none
{
  match ps.get(0) {
    Some(c) => {
      return name_len(&c);
    }
    None => {
      return 0 - 1;
    }
  }
}

fn push_zz(xs: &mut List<String>) -> Unit
  intent "末尾に足す"
  requires none
  ensures none
  effects none
{
  xs.push("zz");
}

fn via_mut(xs: &mut List<String>) -> Int
  intent "可変の借用の引数を、そのまま &mut xs と渡し直す"
  requires none
  ensures none
  effects none
{
  push_zz(&mut xs);
  return xs.len();
}

fn str_len(s: &String) -> Int
  intent "文字列のバイト数"
  requires none
  ensures none
  effects none
{
  return s.char_count();
}

fn via_str(s: &String) -> Int
  intent "借用の文字列を渡し直す"
  requires none
  ensures none
  effects none
{
  return str_len(&s);
}

fn via_two(xs: &List<String>) -> Int
  intent "渡し直しを 2 段重ねる"
  requires none
  ensures none
  effects none
{
  return via_param(&xs, 0) * 100 + via_param(&xs, 2);
}

pub fn probe(n: Int) -> Int
  intent "n 番の場合の結果（評価器・JS・Wasm で同じ整数になる）"
  requires none
  ensures none
  effects none
{
  let mut xs = List.new();
  xs.push("aa");
  xs.push("bbb");
  xs.push("c");
  let mut ps = List.new();
  ps.push(mk("hello", 7));
  if n == 0 {
    return via_param(&xs, 1);
  }
  if n == 1 {
    return via_match(&ps);
  }
  if n == 2 {
    return via_mut(&mut xs);
  }
  if n == 3 {
    return via_str(&"abcd");
  }
  if n == 4 {
    return via_two(&xs);
  }
  return 0 - 99;
}
"#;

const EXPECT: [i64; 5] = [3, 12, 4, 4, 201];

fn dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "sigil_wasm_reborrow_1014_{tag}_{}",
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
fn reborrow_gives_the_same_values_in_evaluator_js_and_wasm() {
    let d = dir("same");
    let want: Vec<String> = EXPECT.iter().map(|v| format!("{v}n")).collect();
    // 評価器
    for (n, e) in EXPECT.iter().enumerate() {
        assert_eq!(eval(&d, n as i64), *e, "評価器 n={n}");
    }
    // JS 出力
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
        &format!(
            "{PRELUDE}\nconst m = await import('./out_js.mjs');\nfor (let n = 0n; n < 5n; n++) console.log(show(m.invoke([n], {{}})));\n"
        ),
    );
    // Wasm 出力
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
        &format!(
            "{PRELUDE}\nconst m = await import('./out_wasm.mjs');\nconst l = await m.load({{}});\nfor (let n = 0n; n < 5n; n++) console.log(show(l.invoke([n])));\n"
        ),
    );
    for (name, got) in [("JS", &js), ("Wasm", &wasm)] {
        assert_eq!(got.len(), 5, "{name}: {got:?}");
        for (i, line) in got.iter().enumerate() {
            assert!(
                line.contains(&format!("\"value\":\"{}\"", want[i])),
                "{name} n={i}: 期待 {} 実際 {line}",
                want[i]
            );
        }
    }
    let _ = std::fs::remove_dir_all(&d);
}
