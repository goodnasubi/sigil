//! Issue #1052（ADR 0094 段 4 のレビュー P3）。LSP hover の契約の行（`契約の検証: ...`）について:
//! (a) 項目の同定は本文の一致ではなく、カーソルが宣言の上にあるか（`SpecItem::span` との一致）で行う。呼び出しの箇所・本文の中には付けない。
//! (b) 証明の結果は、文書の本文のダイジェストと項目名に結び付けて再利用する。同じ版への繰り返し hover で証明を再実行せず、
//!     本文を変えたあとに古い「証明済み」を出さない。
//!
//! 再実行の回数は、同じプロセスの中で `sigil::lsp::CONTRACT_PROOFS` を数えて確かめる（言語サーバーを `serve` で直接動かす）。
//! 数が混ざらないよう、言語サーバーを動かす試験は排他ロックの中で順に実行する。

use sigil::json::{obj, parse, Value};
use sigil::lsp::{path_to_uri, read_frame, serve, Frame, MAX_BODY};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn tmp(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sigil_lsp_1052_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

const PROVED: &str = "module m.c\n  targets server\n  trust none\n\npub fn inc(x: Int) -> Int\n  intent \"増やす\"\n  requires x < 1000\n  ensures result == x + 1\n  effects none\n{\n  return x + 1;\n}\n\npub fn twice(x: Int) -> Int\n  intent \"2 回\"\n  requires none\n  ensures none\n  effects none\n{\n  let a = inc(x);\n  return inc(a);\n}\n";

fn frame(v: Value) -> Vec<u8> {
    let b = v.to_json();
    format!("Content-Length: {}\r\n\r\n{b}", b.len()).into_bytes()
}

fn req(id: i64, method: &str, params: Value) -> Vec<u8> {
    frame(obj(vec![
        ("jsonrpc", "2.0".into()),
        ("id", id.into()),
        ("method", method.into()),
        ("params", params),
    ]))
}

fn note(method: &str, params: Value) -> Vec<u8> {
    frame(obj(vec![
        ("jsonrpc", "2.0".into()),
        ("method", method.into()),
        ("params", params),
    ]))
}

fn hover_req(id: i64, path: &Path, line: i64, ch: i64) -> Vec<u8> {
    let pos = obj(vec![("line", line.into()), ("character", ch.into())]);
    let doc = obj(vec![("uri", path_to_uri(path).into())]);
    req(
        id,
        "textDocument/hover",
        obj(vec![("textDocument", doc), ("position", pos)]),
    )
}

fn open(path: &Path, text: &str) -> Vec<u8> {
    let doc = obj(vec![
        ("uri", path_to_uri(path).into()),
        ("languageId", "sigil".into()),
        ("version", 1i64.into()),
        ("text", text.into()),
    ]);
    note("textDocument/didOpen", obj(vec![("textDocument", doc)]))
}

fn change(path: &Path, text: &str) -> Vec<u8> {
    let doc = obj(vec![("uri", path_to_uri(path).into())]);
    let c = obj(vec![("text", text.into())]);
    note(
        "textDocument/didChange",
        obj(vec![
            ("textDocument", doc),
            ("contentChanges", Value::Arr(vec![c])),
        ]),
    )
}

fn start(root: &Path) -> Vec<u8> {
    let mut v = req(
        1,
        "initialize",
        obj(vec![
            ("capabilities", obj(vec![("general", obj(vec![]))])),
            ("rootUri", path_to_uri(root).into()),
        ]),
    );
    v.extend(note("initialized", obj(vec![])));
    v
}

fn finish() -> Vec<u8> {
    let mut v = req(99, "shutdown", Value::Null);
    v.extend(note("exit", Value::Null));
    v
}

/// 言語サーバーを、入力の列（フレーム）で最後まで動かし、`hover` の応答（id -> 本文。`null` は `None`）を返す。
fn run(input: Vec<u8>) -> std::collections::HashMap<i64, Option<String>> {
    let mut out: Vec<u8> = vec![];
    let code = serve(Cursor::new(input), &mut out, vec![]);
    assert_eq!(code, 0);
    let mut rd = Cursor::new(out);
    let mut m = std::collections::HashMap::new();
    while let Frame::Body(b) = read_frame(&mut rd, MAX_BODY) {
        let v = parse(std::str::from_utf8(&b).unwrap()).unwrap();
        let Some(id) = v.get("id").and_then(Value::as_i64) else {
            continue;
        };
        if let Some(r) = v.get("result") {
            let s = r
                .get("contents")
                .and_then(|c| c.get("value"))
                .and_then(Value::as_str)
                .map(String::from);
            m.insert(id, s);
        }
    }
    m
}

fn contract_line(h: &Option<String>) -> Option<&str> {
    h.as_deref()?
        .lines()
        .find_map(|l| l.strip_prefix("契約の検証: "))
}

fn stage(tag: &str, text: &str) -> (PathBuf, PathBuf) {
    let root = tmp(tag);
    let p = root.join("m").join("c.sigil");
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(&p, text).unwrap();
    (root, p)
}

fn line_of(text: &str, needle: &str) -> i64 {
    text.lines().position(|l| l.contains(needle)).unwrap() as i64
}

#[test]
fn contract_line_goes_only_on_the_declaration_not_on_calls_or_bodies() {
    let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let (root, p) = stage("decl", PROVED);
    let decl = line_of(PROVED, "pub fn inc(");
    let call = line_of(PROVED, "let a = inc(x)");
    let mut input = start(&root);
    input.extend(open(&p, PROVED));
    // 宣言の名前・引数の行・契約の行には付く
    input.extend(hover_req(10, &p, decl, 7));
    input.extend(hover_req(11, &p, decl + 2, 4));
    // 呼び出しの箇所の hover は、呼び出し先の仕様の塊のままで、契約の行は付かない（同じ文の塊を返すが宣言ではない）
    input.extend(hover_req(12, &p, call, 12));
    // 契約の無い関数の宣言には付かない
    input.extend(hover_req(13, &p, line_of(PROVED, "pub fn twice("), 7));
    input.extend(finish());
    let r = run(input);
    assert_eq!(
        contract_line(&r[&10]),
        Some("証明済み（Passed）"),
        "{:?}",
        r[&10]
    );
    assert_eq!(
        contract_line(&r[&11]),
        Some("証明済み（Passed）"),
        "{:?}",
        r[&11]
    );
    let call_h = r[&12].as_deref().expect("呼び出し先の hover は返る");
    assert!(call_h.starts_with("関数 inc（公開）"), "{call_h}");
    assert!(!call_h.contains("契約の検証"), "{call_h}");
    // 呼び出し先の塊は宣言の塊と同じ文（本文の一致では同定できない例）
    assert_eq!(
        call_h,
        r[&10]
            .as_deref()
            .unwrap()
            .split("契約の検証")
            .next()
            .unwrap()
    );
    assert!(
        !r[&13].as_deref().unwrap().contains("契約の検証"),
        "{:?}",
        r[&13]
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn repeated_hover_reuses_the_proof_and_a_changed_text_never_shows_a_stale_proved() {
    let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let (root, p) = stage("cache", PROVED);
    let decl = line_of(PROVED, "pub fn inc(");
    // 本文を変えた版: 同じ関数の `ensures` を偽にする（証明済みにならない）
    let broken = PROVED.replace("ensures result == x + 1", "ensures result == x + 2");
    let before = sigil::lsp::CONTRACT_PROOFS.load(Ordering::Relaxed);
    let mut input = start(&root);
    input.extend(open(&p, PROVED));
    for id in 10..15 {
        input.extend(hover_req(id, &p, decl, 7));
    }
    // 同じ版への hover は 5 回でも、証明は 1 回だけ
    input.extend(change(&p, &broken));
    for id in 20..23 {
        input.extend(hover_req(id, &p, decl, 7));
    }
    // 元に戻した版は、本文のダイジェストが元と同じ。キーは版に結び付くので正しい結果（証明済み）になる
    input.extend(change(&p, PROVED));
    input.extend(hover_req(30, &p, decl, 7));
    input.extend(finish());
    let r = run(input);
    let proofs = sigil::lsp::CONTRACT_PROOFS.load(Ordering::Relaxed) - before;
    for id in 10..15 {
        assert_eq!(contract_line(&r[&id]), Some("証明済み（Passed）"), "{id}");
    }
    // 本文を変えたあとは、古い「証明済み」を出さない
    for id in 20..23 {
        let l = contract_line(&r[&id]).unwrap_or_else(|| panic!("{id}: {:?}", r[&id]));
        assert!(!l.contains("証明済み"), "{id}: {l}");
        assert!(
            l.starts_with("反例あり") || l.starts_with("未検証"),
            "{id}: {l}"
        );
    }
    assert_eq!(contract_line(&r[&30]), Some("証明済み（Passed）"));
    // 証明の回数は 2 回だけ: 元の版 1 回（5 回の hover で再利用）と、変えた版 1 回（未保存の編集なので反例は再現できず、
    // 未検証になり再利用される）。元に戻した版は、本文のダイジェストが元と同じなので再利用される。
    assert_eq!(proofs, 2, "証明の回数");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn results_that_depend_on_the_project_on_disk_are_not_reused_when_saved() {
    use sigil::check_status::ItemStatus::*;
    use sigil::lsp::contract_status_reusable as reusable;
    let unrep = Unverified("UnreproducedCandidate: 再現できなかった".into());
    let big = Unverified("CounterExampleTooLarge: 長すぎる".into());
    // 保存済み: 再現はディスクのプロジェクト（依存を含む）で行うので、再現の成否で決まる結果は再利用しない
    assert!(!reusable(&unrep, true));
    assert!(!reusable(&big, true));
    assert!(!reusable(&CounterExample("x=1".into()), true));
    // 未保存: 再現を試みないので本文だけで決まり、再利用してよい
    assert!(reusable(&unrep, false));
    assert!(reusable(&big, false));
    assert!(!reusable(&CounterExample("x=1".into()), false));
    // 本文だけで決まる結果は、どちらでも再利用する。時間切れはどちらでも再利用しない
    for saved in [true, false] {
        assert!(reusable(&Passed, saved));
        assert!(reusable(&Unverified("OutOfScope: 対象外".into()), saved));
        assert!(reusable(&Unverified("MayOverflow: x".into()), saved));
        assert!(reusable(&Stale("Stale: x".into()), saved));
        assert!(!reusable(&Unverified("Timeout: 上限".into()), saved));
    }
}
