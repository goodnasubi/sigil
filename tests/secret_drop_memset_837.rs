//! Issue #837: `Secret` を作って捨てるだけの最小プログラムで、破棄時の `memset`（ゼロ化）
//! 呼び出しが CLIF ダンプ（`SIGIL_CLIF_DUMP`）上で正しく辿れ、存在することを固定する試験。

#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::PathBuf;
use std::process::Command;

static SEQ: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn build_clif_dump(tag: &str, src: &str) -> String {
    let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let dir = PathBuf::from(format!(
        "target/secret_drop_memset_837_{}_{}_{}",
        std::process::id(),
        tag,
        seq
    ));
    std::fs::create_dir_all(&dir).expect("一時置き場を作れない");
    let file = dir.join("m.sigil");
    let full = src.replace(
        "{MODULE}",
        &format!("target.{}.m", dir.file_name().unwrap().to_string_lossy()),
    );
    std::fs::write(&file, full).expect("fixture を書けない");
    let out = dir.join("prog");
    let output = Command::new(env!("CARGO_BIN_EXE_sigil"))
        .arg("build")
        .arg(&file)
        .arg("main")
        .arg("-o")
        .arg(&out)
        .env("SIGIL_CLIF_DUMP", "1")
        .output()
        .expect("sigil build を実行できない");
    let dump = String::from_utf8_lossy(&output.stderr).into_owned();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        output.status.success(),
        "sigil build が失敗: {}",
        dump.chars().take(400).collect::<String>()
    );
    dump
}

/// CLIF ダンプを関数ごとの `(u0:<id>, シグネチャ行, 本文)` に分解する。
fn parse_clif_funcs(dump: &str) -> BTreeMap<String, (String, String)> {
    let mut funcs = BTreeMap::new();
    let mut cur_id: Option<String> = None;
    let mut cur_sig = String::new();
    let mut cur_body = String::new();

    for line in dump.lines() {
        if let Some(rest) = line.strip_prefix("function ") {
            if let Some(id) = cur_id.take() {
                funcs.insert(
                    id,
                    (std::mem::take(&mut cur_sig), std::mem::take(&mut cur_body)),
                );
            }
            if let Some(paren) = rest.find('(') {
                cur_id = Some(rest[..paren].trim().to_string());
                cur_sig = line.to_string();
                cur_body.clear();
            }
        } else if cur_id.is_some() {
            cur_body.push_str(line);
            cur_body.push('\n');
        }
    }
    if let Some(id) = cur_id {
        funcs.insert(id, (cur_sig, cur_body));
    }
    funcs
}

/// 関数本文から `fn<k> = colocated u0:<n> ...` の参照先 `u0:<n>` と `fn<k>` の対応を集める。
fn colocated_refs(body: &str) -> Vec<(String, String)> {
    let mut refs = Vec::new();
    for line in body.lines() {
        let t = line.trim();
        if let Some((lhs, rhs)) = t.split_once(" = colocated ") {
            if let Some(target) = rhs.split_whitespace().next() {
                refs.push((lhs.trim().to_string(), target.to_string()));
            }
        }
    }
    refs
}

/// `memset` の本体（`(i64, i64, i64) system_v` で `istore8` を持ち、`call ` を持たない関数）を特定する。
fn find_memset_id(funcs: &BTreeMap<String, (String, String)>) -> String {
    let mut matches: Vec<String> = funcs
        .iter()
        .filter(|(_, (sig, body))| {
            sig.contains("(i64, i64, i64) system_v")
                && body.contains("istore8")
                && !body.contains("uload8")
                && !body.contains("call ")
        })
        .map(|(id, _)| id.clone())
        .collect();
    assert_eq!(
        matches.len(),
        1,
        "memset 本体の関数が一意に特定できない: {matches:?}"
    );
    matches.pop().unwrap()
}

/// 入口 `u0:0` から `colocated u0:<n>` 経由で到達可能な関数群の中に、`memset` を `call` する関数があることを検証する。
fn assert_secret_drop_calls_memset(tag: &str, src: &str) {
    let dump = build_clif_dump(tag, src);
    let funcs = parse_clif_funcs(&dump);
    let memset_id = find_memset_id(&funcs);

    // 入口関数 `main` は最初の SIR 関数として宣言されるため `u0:0`。
    assert!(
        funcs.contains_key("u0:0"),
        "CLIF ダンプに入口関数 u0:0 が見当たらない"
    );

    let mut visited = BTreeSet::new();
    let mut queue = VecDeque::new();
    visited.insert("u0:0".to_string());
    queue.push_back("u0:0".to_string());

    let mut callers_of_memset = Vec::new();
    while let Some(fid) = queue.pop_front() {
        let Some((_, body)) = funcs.get(&fid) else {
            continue;
        };
        for (fn_ref, target) in colocated_refs(body) {
            if target == memset_id && body.contains(&format!("call {fn_ref}(")) {
                callers_of_memset.push(fid.clone());
            }
            if visited.insert(target.clone()) {
                queue.push_back(target);
            }
        }
    }

    assert!(
        !callers_of_memset.is_empty(),
        "[{tag}] 入口 u0:0 から到達可能な破棄経路に memset ({memset_id}) 呼び出しが見当たらない"
    );
}

#[test]
fn secret_let_and_drop_calls_memset_in_clif() {
    let src = r#"module {MODULE}
  targets server
  trust none

fn main() -> Int
  intent "Secret を作って捨てるだけ"
  requires none
  ensures none
  effects none
{
  let s = Secret.from_bytes("abcd".as_bytes());
  return 0;
}
"#;
    assert_secret_drop_calls_memset("let_drop", src);
}

#[test]
fn secret_passed_to_fn_and_dropped_calls_memset_in_clif() {
    let src = r#"module {MODULE}
  targets server
  trust none

fn g(s: Secret) -> Int
  intent "Secret を受け取って捨てるだけ"
  requires none
  ensures none
  effects none
{
  return 0;
}

fn main() -> Int
  intent "g に Secret を渡して捨てる"
  requires none
  ensures none
  effects none
{
  return g(Secret.from_bytes("abcd".as_bytes()));
}
"#;
    assert_secret_drop_calls_memset("fn_arg_drop", src);
}
