//! Issue #872: `Int.ashr` の量が 0..=63 の外のときは、`<<`／`>>` と同じく算術停止（`Overflow`）にする（ADR 0023 決定 4）。
//!
//! 以前は評価器が Rust のシフトあふれで内部エラー、ネイティブ（Cranelift の `sshr`）と生成 JS は量を下位 6 ビットに丸めており、
//! 実行経路で意味が割れていた。lowering が量の範囲検査を入れるので、どの経路にも範囲外の量は届かない。
//! 実行環境の記録: ネイティブは `cc` が要る。JS の実行は Node.js（ブラウザ対応の確認ではない。ADR 0039 決定 6）。

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");

const SRC: &str = r#"module app.main
  targets bare, browser, server
  trust none

pub fn sh(x: Int, n: Int) -> Int
  intent "x.ashr(n)"
  requires none
  ensures none
  effects none
{
  return x.ashr(n);
}

pub fn shl(x: Int, n: Int) -> Int
  intent "x << n（同じ規則の対照）"
  requires none
  ensures none
  effects none
{
  return x << n;
}

pub fn rot(x: Int, n: Int) -> Int
  intent "x.rotl(n, 64)（量は丸める。本 Issue の範囲外の対照）"
  requires none
  ensures none
  effects none
{
  return x.rotl(n, 64);
}
"#;

const DRIVER: &str = r#"
import { pathToFileURL } from "node:url";
const [mjs, ...args] = process.argv.slice(2);
const mod = await import(pathToFileURL(mjs).href);
const r = mod.invoke(args.map((a) => BigInt(a)));
console.log(r.ok ? "ok=" + String(r.value) : r.failure.kind === "stop" ? "stop=" + r.failure.stop.kind : "fail=" + r.failure.kind);
"#;

fn base(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sigil_ashr872_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("app")).unwrap();
    std::fs::write(d.join("app/main.sigil"), SRC).unwrap();
    std::fs::write(d.join("driver.mjs"), DRIVER).unwrap();
    d
}

fn sigil(dir: &Path, args: &[&str]) -> Output {
    Command::new(SIGIL)
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

/// 評価器: 値、または停止（終了コード 70 と「桁あふれ」）。
fn eval(dir: &Path, f: &str, x: i64, n: i64) -> String {
    let o = sigil(
        dir,
        &[
            "run",
            "--root",
            ".",
            "app/main.sigil",
            f,
            &x.to_string(),
            &n.to_string(),
        ],
    );
    classify(&o)
}

fn classify(o: &Output) -> String {
    let out = String::from_utf8_lossy(&o.stdout);
    let err = String::from_utf8_lossy(&o.stderr);
    if o.status.success() {
        format!("ok={}", out.trim())
    } else {
        assert_eq!(o.status.code(), Some(70), "停止の終了コード: {err}");
        assert!(
            err.contains("桁あふれ"),
            "Overflow の停止のはず: {err}{out}"
        );
        "stop=Overflow".to_string()
    }
}

const XS: [i64; 5] = [0, -100, 1, i64::MIN, i64::MAX];
const NS: [i64; 11] = [i64::MIN, -64, -1, 0, 1, 62, 63, 64, 65, 127, i64::MAX];

fn expect(x: i64, n: i64) -> String {
    if (0..64).contains(&n) {
        format!("ok={}", x >> n)
    } else {
        "stop=Overflow".to_string()
    }
}

#[test]
fn evaluator_stops_outside_0_to_63() {
    let d = base("eval");
    for &x in &XS[..3] {
        for &n in &NS {
            assert_eq!(eval(&d, "sh", x, n), expect(x, n), "ashr({x}, {n})");
        }
    }
    // 対照: `<<` も同じ範囲で止まる。`rotl` の量は丸める（範囲外ではない）。
    assert_eq!(eval(&d, "shl", 1, 64), "stop=Overflow");
    assert_eq!(eval(&d, "shl", 1, -1), "stop=Overflow");
    assert_eq!(eval(&d, "rot", 1, 65), "ok=2");
    assert_eq!(eval(&d, "rot", 1, -1), format!("ok={}", i64::MIN));
}

#[test]
fn native_matches_evaluator() {
    let d = base("native");
    let bin = d.join("sh.bin");
    let b = sigil(
        &d,
        &[
            "build",
            "--root",
            ".",
            "app/main.sigil",
            "sh",
            "-o",
            bin.to_str().unwrap(),
        ],
    );
    assert!(b.status.success(), "{}", String::from_utf8_lossy(&b.stderr));
    for &x in &XS {
        for &n in &NS {
            let o = Command::new(&bin)
                .args([x.to_string(), n.to_string()])
                .output()
                .unwrap();
            assert_eq!(classify(&o), expect(x, n), "native ashr({x}, {n})");
        }
    }
}

#[test]
fn generated_js_matches_evaluator() {
    let d = base("js");
    let out = d.join("sh.mjs");
    let b = sigil(
        &d,
        &[
            "build",
            "--emit",
            "js",
            "--root",
            ".",
            "app/main.sigil",
            "sh",
            "-o",
            out.to_str().unwrap(),
        ],
    );
    assert!(b.status.success(), "{}", String::from_utf8_lossy(&b.stderr));
    for &x in &XS {
        for &n in &NS {
            let r = Command::new("node")
                .arg(d.join("driver.mjs"))
                .arg(&out)
                .arg(x.to_string())
                .arg(n.to_string())
                .output()
                .unwrap();
            assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
            assert_eq!(
                String::from_utf8_lossy(&r.stdout).trim(),
                expect(x, n),
                "JS ashr({x}, {n})"
            );
        }
    }
}
