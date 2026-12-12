//! llms.txt（AI 検索・LLM 向けの概要）の整合を確かめる。
//! ルートの `llms.txt` と Pages 用の写し `docs/llms.txt` が同じ内容であること、
//! リポジトリ内を指すリンクの先が実在することを検査する。

use std::fs;
use std::path::Path;

const PREFIXES: [&str; 2] = [
    "https://github.com/goodnasubi/sigil/blob/main/",
    "https://github.com/goodnasubi/sigil/tree/main/",
];

fn read(rel: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(rel);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("{rel} を読めない: {e}"))
}

#[test]
fn llms_txt_copies_match() {
    assert_eq!(
        read("llms.txt"),
        read("docs/llms.txt"),
        "docs/llms.txt はルートの llms.txt と同じ内容にする"
    );
}

#[test]
fn llms_txt_links_exist() {
    let text = read("llms.txt");
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut checked = 0;
    for part in text.split("](").skip(1) {
        let url = part.split(')').next().unwrap_or("");
        for prefix in PREFIXES {
            if let Some(rel) = url.strip_prefix(prefix) {
                assert!(root.join(rel).exists(), "llms.txt のリンク先が無い: {rel}");
                checked += 1;
            }
        }
    }
    assert!(checked > 0, "リポジトリ内へのリンクが 1 件も無い");
}
