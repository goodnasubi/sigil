//! ADR 0101 段 2-4: `sigil spec` / `sigil spec --json` の opaque 表示。
//! 印のある構造体と印のない構造体の両方で、決め打ちの期待値と一致する。
//! 印のない構造体の既存の出力（テキスト）が変わらないことも確かめる。

use sigil::spec::{extract, spec};

const SRC: &str = "module m.a\n  targets server\n  trust none\n\n\
pub opaque struct Vault {\n  handle: Int,\n}\n\n\
pub struct Plain {\n  x: Int,\n  y: String,\n}\n\n\
struct Hidden<T> {\n  v: T,\n}\n";

/// 同じ内容で `opaque` の印だけ外したもの。
const SRC_NO_MARK: &str = "module m.a\n  targets server\n  trust none\n\n\
pub struct Vault {\n  handle: Int,\n}\n\n\
pub struct Plain {\n  x: Int,\n  y: String,\n}\n\n\
struct Hidden<T> {\n  v: T,\n}\n";

#[test]
fn text_shows_the_mark_only_on_the_opaque_struct() {
    let out = spec(SRC).unwrap();
    let want = "\
モジュール m.a
  出力先: サーバー
  信頼基盤: いいえ

構造体 Vault（公開）
  フィールド: handle（Int）
  閉じている: 欄は定義モジュールの外から読み書き・構築できない（opaque）

構造体 Plain（公開）
  フィールド: x（Int）、y（String）

構造体 Hidden<T>（非公開）
  フィールド: v（T）
";
    assert_eq!(out, want);
}

#[test]
fn text_of_unmarked_structs_is_unchanged() {
    // 印を外した版との差は、印のある構造体に足される 1 行だけ。ほかの塊は 1 文字も変わらない。
    let marked = spec(SRC).unwrap();
    let plain = spec(SRC_NO_MARK).unwrap();
    let line = "  閉じている: 欄は定義モジュールの外から読み書き・構築できない（opaque）\n";
    assert_eq!(marked.replace(line, ""), plain);
    assert!(!plain.contains("閉じている"));
}

#[test]
fn json_has_opaque_on_every_struct() {
    let v = extract(SRC).unwrap().to_json();
    let json = v.to_string();
    assert_eq!(v.get("format").unwrap().as_i64(), Some(1));
    let items = v.get("items").unwrap().as_array().unwrap();
    let got: Vec<(String, bool)> = items
        .iter()
        .map(|i| {
            assert_eq!(i.get("kind").unwrap().as_str(), Some("struct"));
            (
                i.get("name").unwrap().as_str().unwrap().to_string(),
                i.get("opaque").unwrap().as_bool().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        got,
        vec![
            ("Vault".to_string(), true),
            ("Plain".to_string(), false),
            ("Hidden".to_string(), false),
        ]
    );
    // 決め打ち: 印のある構造体の JSON の形（欄の並びも固定）。
    assert!(json.contains(
        "\"visibility\":\"pub\",\"generics\":[],\"opaque\":true,\"fields\":[{\"name\":\"handle\",\"type\":\"Int\"}]"
    ), "{json}");
    assert!(
        json.contains(
            "\"visibility\":\"pub\",\"generics\":[],\"opaque\":false,\"fields\":[{\"name\":\"x\""
        ),
        "{json}"
    );
}

#[test]
fn json_text_field_matches_the_text_output() {
    // `text` の連結の規則（ADR 0019）は変わらない: JSON の `text` は `sigil spec` の塊と同じ。
    let v = extract(SRC).unwrap().to_json();
    let vault = &v.get("items").unwrap().as_array().unwrap()[0];
    let text = vault.get("text").unwrap().as_str().unwrap();
    assert!(text.contains("閉じている: 欄は定義モジュールの外から読み書き・構築できない（opaque）"));
    assert!(spec(SRC).unwrap().contains(text.trim_end()));
}
