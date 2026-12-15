//! API 索引（U2-1、Issue #1260）の鮮度と、索引にない「利用側の名前」の記録（欠けの一覧）を確かめる。
//!
//! - `docs/api-index/std-index.{json,md}` は `sigil spec --std --json` からの生成物。古ければ落ちる（`scripts/api-index.py check`）。
//! - `docs/api-index/surface-names.tsv` は、処理系の組み込み表（`src/stdlib.rs` の `FREE_FNS`・`NAMESPACED_FNS`・`IMPLS`・
//!   `OPAQUE_TYPES`）から出した「利用側が書く名前」の一覧。表が変わって古くなれば落ちる。再生成は
//!   `UPDATE_API_INDEX=1 cargo test --test api_index_1260`。
//! - `docs/api-index/gaps.md` は、その名前のうち `spec --std` の索引に無い・内部表現（`Addr`）でしか載らないものの一覧。
//!   索引とこの一覧から `scripts/api-index.py` が作る。
//!
//! 失敗は理由つきで標準エラーに出る。python3 が無い環境では、理由を出して失敗にする。

use sigil::stdlib::{FREE_FNS, IMPLS, NAMESPACED_FNS, OPAQUE_TYPES};
use std::path::PathBuf;
use std::process::Command;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn fn_name(sig: &str) -> &str {
    sig.split(['(', '<']).next().unwrap()
}

/// `kind\tname\tsignature\teffects` の行。型は `type`、自由関数は `free`、`ns.fn` は `ns`、メソッドと関連関数は `method`。
fn surface_lines() -> Vec<String> {
    let mut v = Vec::new();
    for (n, arity, _) in OPAQUE_TYPES {
        v.push(format!("type\t{n}\t{n}（型引数 {arity} 個）\t"));
    }
    for (_, sig, eff) in FREE_FNS {
        v.push(format!("free\t{}\t{sig}\t{eff}", fn_name(sig)));
    }
    for (_, ns, sig, eff) in NAMESPACED_FNS {
        v.push(format!("ns\t{ns}.{}\t{sig}\t{eff}", fn_name(sig)));
    }
    for (_, head, fns) in IMPLS {
        // `<T: Numeric> List<T>` の先頭の型引数の宣言を除き、型名だけを取る。
        let ty = if head.starts_with('<') {
            head.split_once("> ").map_or(*head, |x| x.1)
        } else {
            head
        };
        let ty = ty.trim().split('<').next().unwrap();
        for (sig, eff) in *fns {
            v.push(format!("method\t{ty}.{}\t{sig}\t{eff}", fn_name(sig)));
        }
    }
    v.sort();
    v.dedup();
    v
}

fn python(args: &[&str]) {
    let out = Command::new("python3")
        .arg(root().join("scripts/api-index.py"))
        .args(args)
        .env("SIGIL", env!("CARGO_BIN_EXE_sigil"))
        .current_dir(root())
        .output()
        .expect("python3 を起動できない（API 索引の検査には python3 が要る）");
    assert!(
        out.status.success(),
        "api-index.py {:?} が失敗:\nstdout: {}\nstderr: {}",
        args,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn surface_names_file_is_current() {
    let text = surface_lines().join("\n") + "\n";
    let path = root().join("docs/api-index/surface-names.tsv");
    if std::env::var_os("UPDATE_API_INDEX").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &text).unwrap();
        return;
    }
    let have = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        have == text,
        "docs/api-index/surface-names.tsv が処理系の組み込み表（src/stdlib.rs）と一致しない。\
         `UPDATE_API_INDEX=1 cargo test --test api_index_1260` で再生成し、続けて `python3 scripts/api-index.py gen` を実行する"
    );
}

#[test]
fn index_and_gaps_are_current() {
    python(&["check"]);
}
