//! Issue #926（P2-4 後続）の試験: 非 UI の入口の引数の篩型（`type X = … where …`）を、入口の実行前に `check` 関数で検査し、
//! JS 出力（`--emit js`）と Wasm 出力（`--emit wasm`）の `invoke` で同じ値・同じ失敗の形にする（ADR 0039 決定 4）。
//! **Node.js の成功は実ブラウザでの動作を意味しない**。Node.js が無い環境では失敗する。
use std::path::{Path, PathBuf};
use std::process::Command;

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");

const SRC: &str = r#"module app.main
  targets browser
  trust none

pub type Port = Int where 1 <= self && self <= 65535;
fn slen(s: String) -> Int
  intent "文字列の長さ（篩型の条件から呼ぶ関数が依存閉包に入ることも確かめる）"
  requires none
  ensures none
  effects none
{
  return s.char_count();
}

pub type Short = String where slen(self) < 10;
pub type Div = Int where 100 / self > 1;

struct Conn {
  host: Short,
  port: Port
}

enum Target {
  Local(Port),
  Remote(Short, Port),
  Nowhere
}

fn port_plus(p: Port) -> Int
  intent "篩型の引数を使う"
  requires none
  ensures none
  effects none
{
  return p + 1;
}

fn conn_port(c: Conn) -> Int
  intent "構造体の欄の篩型"
  requires none
  ensures none
  effects none
{
  return c.port;
}

fn count_ports(ps: List<Port>) -> Int
  intent "リストの要素の篩型"
  requires none
  ensures none
  effects none
{
  return ps.len();
}

fn id_opt(o: Option<Port>) -> Option<Port>
  intent "Option の中の篩型"
  requires none
  ensures none
  effects none
{
  return o;
}

fn id_target(t: Target) -> Target
  intent "列挙型の腕の篩型"
  requires none
  ensures none
  effects none
{
  return t;
}

fn pair_ports(t: (Port, String, Short)) -> Int
  intent "組の中の篩型"
  requires none
  ensures none
  effects none
{
  let (p, s, h) = t;
  return p;
}

fn div_guard(d: Div) -> Int
  intent "条件式の中で停止しうる篩型"
  requires none
  ensures none
  effects none
{
  return d;
}

fn two(a: Port, b: Short) -> Int
  intent "複数の引数の検査の順序"
  requires none
  ensures none
  effects none
{
  return a;
}
"#;

const PRELUDE: &str = r#"
import { readFileSync } from "node:fs";
import { pathToFileURL } from "node:url";
import { resolve } from "node:path";
globalThis.fetch = async (u) => new Response(readFileSync(new URL(u)), { status: 200, headers: { "content-type": "application/wasm" } });
globalThis.J = (v) => JSON.stringify(v, (k, x) => (typeof x === "bigint" ? x.toString() + "n" : x instanceof Uint8Array ? "u8:" + Array.from(x).join(",") : typeof x === "number" && !Number.isFinite(x) ? "num:" + String(x) : Object.is(x, -0) ? "num:-0" : x));
globalThis.imp = (p) => import(pathToFileURL(resolve(p)).href);
globalThis.st = (fields) => ({ fields });
globalThis.en = (tag, ...fields) => ({ tag, fields });
"#;

fn dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sigil_wasmrf926_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("app")).unwrap();
    std::fs::create_dir_all(d.join("js")).unwrap();
    std::fs::create_dir_all(d.join("wasm")).unwrap();
    std::fs::write(d.join("app/main.sigil"), SRC).unwrap();
    std::fs::write(d.join("prelude.mjs"), PRELUDE).unwrap();
    d
}

fn build(d: &Path, emit: &str, func: &str) -> (i32, String) {
    let out = format!("{emit}/{func}.mjs");
    let o = Command::new(SIGIL)
        .current_dir(d)
        .args([
            "build",
            "--emit",
            emit,
            "--root",
            ".",
            "app/main.sigil",
            func,
            "-o",
            &out,
        ])
        .output()
        .unwrap();
    (
        o.status.code().unwrap_or(-1),
        format!(
            "{}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        ),
    )
}

/// `cases` は `[入口名, 引数列の JS 式]`。JS 出力と Wasm 出力の結果を 1 行ずつ返す（`js ...`／`wasm ...`）。
fn compare(d: &Path, cases: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut names: Vec<&str> = cases.iter().map(|c| c.0).collect();
    names.sort();
    names.dedup();
    for n in &names {
        for emit in ["js", "wasm"] {
            let (c, m) = build(d, emit, n);
            assert_eq!(c, 0, "{emit} {n}: {m}");
        }
    }
    let mut script = String::from("import \"./prelude.mjs\";\n");
    for (i, (n, args)) in cases.iter().enumerate() {
        script.push_str(&format!(
            "{{ const j = await imp(\"js/{n}.mjs\"); const w = await (await imp(\"wasm/{n}.mjs\")).load({{}});\n  const a = {args};\n  console.log(\"{i} js \" + J(j.invoke(a, {{}})));\n  console.log(\"{i} wasm \" + J(w.invoke(a)));\n}}\n"
        ));
    }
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
    let lines: Vec<String> = String::from_utf8_lossy(&o.stdout)
        .lines()
        .map(String::from)
        .collect();
    let mut out = vec![];
    for i in 0..cases.len() {
        let js = lines
            .iter()
            .find_map(|l| l.strip_prefix(&format!("{i} js ")))
            .unwrap()
            .to_string();
        let wasm = lines
            .iter()
            .find_map(|l| l.strip_prefix(&format!("{i} wasm ")))
            .unwrap()
            .to_string();
        out.push((js, wasm));
    }
    out
}

fn same(d: &Path, cases: &[(&str, &str)]) -> Vec<String> {
    let r = compare(d, cases);
    for (i, (js, wasm)) in r.iter().enumerate() {
        assert_eq!(js, wasm, "{} {}", cases[i].0, cases[i].1);
    }
    r.into_iter().map(|x| x.0).collect()
}

#[test]
fn refined_arguments_match_js() {
    let d = dir("ok");
    let r = same(
        &d,
        &[
            ("port_plus", r#"[8080n]"#),
            ("port_plus", r#"[1n]"#),
            ("port_plus", r#"[65535n]"#),
            ("conn_port", r#"[st(["localhost", 80n])]"#),
            ("count_ports", r#"[[1n, 2n, 65535n]]"#),
            ("count_ports", r#"[[]]"#),
            ("id_opt", r#"[en(0, 443n)]"#),
            ("id_opt", r#"[en(1)]"#),
            ("id_target", r#"[en(0, 22n)]"#),
            ("id_target", r#"[en(1, "host", 22n)]"#),
            ("id_target", r#"[en(2)]"#),
            ("pair_ports", r#"[[7n, "free", "short"]]"#),
            ("div_guard", r#"[5n]"#),
            ("two", r#"[1n, "x"]"#),
        ],
    );
    assert!(r[0].contains("8081n"), "{}", r[0]);
}

#[test]
fn refined_violations_match_js_failures() {
    let d = dir("ng");
    let r = same(
        &d,
        &[
            ("port_plus", r#"[0n]"#),
            ("port_plus", r#"[65536n]"#),
            ("port_plus", r#"[-5n]"#),
            ("conn_port", r#"[st(["a very long host name", 80n])]"#),
            ("conn_port", r#"[st(["ok", 0n])]"#),
            ("count_ports", r#"[[1n, 70000n, 2n]]"#),
            ("id_opt", r#"[en(0, 0n)]"#),
            ("id_target", r#"[en(1, "this host name is too long", 22n)]"#),
            ("id_target", r#"[en(0, 70000n)]"#),
            ("pair_ports", r#"[[0n, "free", "short"]]"#),
            ("pair_ports", r#"[[7n, "free", "much too long a name"]]"#),
            ("two", r#"[0n, "x"]"#),
            ("two", r#"[1n, "this one is too long"]"#),
            ("two", r#"[0n, "this one is too long"]"#),
        ],
    );
    for (i, x) in r.iter().enumerate() {
        assert!(
            x.contains("\"kind\":\"entry\"") && x.contains("の条件を満たしていない"),
            "{i}: {x}"
        );
    }
    // 先に宣言された引数の違反が先に報告される（JS 出力と同じ順序）。
    assert!(r[11].contains("Port"), "{}", r[11]);
    assert!(r[13].contains("Port"), "{}", r[13]);
    assert!(r[12].contains("Short"), "{}", r[12]);
}

#[test]
fn stop_inside_a_refined_condition_matches_js() {
    let d = dir("stop");
    let r = same(&d, &[("div_guard", r#"[0n]"#), ("div_guard", r#"[100n]"#)]);
    assert!(r[0].contains("\"kind\":\"stop\""), "{}", r[0]);
    assert!(r[1].contains("条件を満たしていない"), "{}", r[1]);
}
