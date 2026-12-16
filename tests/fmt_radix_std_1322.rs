//! 整形器の 16 進・2 進リテラルの保持と、標準ライブラリ用の読み方（ADR 0103 D-4 次段、Issue #1322）。
//!
//! - ADR 0023 決定 3: 整形器は 16 進・2 進の基数を保ち、小文字 `0x...`・`0b...` に統一する（利用者コードを含む）。
//! - typesafe-ai 判定 `StdlibReading` = `library_entry_only`: 予約名を許す読み方は `sigil::fmt::format_std`
//!   としてだけ足し、CLI（`sigil fmt`）と言語サーバーからは使わない。

use sigil::error::ErrorKind;
use sigil::fmt::{check, format, format_std};

const HEAD: &str = "module m.a\n  targets server\n  trust none\n\n";
const STD_HEAD: &str = "module std.t\n  targets server\n  trust base\n\n";

fn func(head: &str, name: &str, body: &str) -> String {
    format!(
        "{head}fn {name}(x: Int) -> Int\n  intent \"x\"\n  requires none\n  ensures none\n  effects none\n{{\n{body}}}\n"
    )
}

fn body(stmts: &str) -> String {
    func(HEAD, "f", stmts)
}

fn fmt(src: &str) -> String {
    format(src).unwrap_or_else(|e| panic!("{e}\n{src}"))
}

fn fmt_std(src: &str) -> String {
    format_std(src).unwrap_or_else(|e| panic!("{e}\n{src}"))
}

/// 整形結果が `want` に一致し、冪等で、`want` 自体は違反なし。
fn expect(src: &str, want: &str) {
    let got = fmt(src);
    assert_eq!(got, want, "入力:\n{src}");
    assert_eq!(fmt(&got), got, "冪等でない");
    assert!(check(&got).unwrap().is_none());
}

#[test]
fn hex_and_bin_keep_radix_in_lowercase() {
    expect(
        &body("  return 0XFF & 0B1010 | x;\n"),
        &body("  return 0xff & 0b1010 | x;\n"),
    );
    // 正規形の 16 進・2 進はそのまま（以前は 10 進に直していた）。
    let s = body("  return 0x6a09e667 ^ 0b101010 ^ x;\n");
    assert_eq!(fmt(&s), s);
    assert!(check(&s).unwrap().is_none());
}

#[test]
fn hex_digits_lowercase_and_leading_zeros_and_underscores_kept() {
    expect(
        &body("  return 0x0000_00AB + 0B0001 + x;\n"),
        &body("  return 0x0000_00ab + 0b0001 + x;\n"),
    );
}

#[test]
fn decimal_and_hex_of_same_value_keep_their_own_spelling() {
    let s = body("  let a = 255 + 0xff;\n  let b = 0xff + 255;\n  return a + b + x;\n");
    assert_eq!(fmt(&s), s);
}

#[test]
fn hex_in_patterns_kept() {
    expect(
        &body("  let y = match x {\n    0X1F => 0b1,\n    -0x2 => 2,\n    _ => 3\n  };\n  return y;\n"),
        &body("  let y = match x {\n    0x1f => 0b1,\n    -0x2 => 2,\n    _ => 3,\n  };\n  return y;\n"),
    );
}

#[test]
fn hex_survives_other_rewrites() {
    // 文の match を return match 式に寄せる書き換えでも、リテラルの綴りは保つ。
    expect(
        &body("  match x {\n    0x1 => { return 0xA; }\n    _ => { return 0b11; }\n  }\n"),
        &body("  return match x {\n    0x1 => 0xa,\n    _ => 0b11,\n  };\n"),
    );
}

#[test]
fn user_code_still_rejects_reserved_names() {
    let src = func(HEAD, "state", "  return x;\n");
    let e = format(&src).expect_err("利用者コードでは予約名を拒否する");
    assert_ne!(e.kind, ErrorKind::FmtVerify, "{e}");
    assert!(check(&src).is_err());
}

#[test]
fn std_reading_accepts_reserved_names_and_keeps_hex() {
    let src = func(STD_HEAD, "state", "  return 0XFF & (x >> 0b1);\n");
    let want = func(STD_HEAD, "state", "  return 0xff & x >> 0b1;\n");
    let got = fmt_std(&src);
    assert_eq!(got, want);
    assert_eq!(fmt_std(&got), got, "冪等でない");
    // 利用者コードの入口では読めないまま。
    assert!(format(&src).is_err());
}

#[test]
fn std_reading_fragment_with_comments_is_idempotent() {
    let src = format!(
        "{STD_HEAD}// 先頭のコメント\npub enum Json {{\n  Null,\n  Bool(Bool),\n}}\n\nfn clock(state: Int) -> Int\n  intent \"予約名の関数と引数\"\n  requires none\n  ensures none\n  effects none\n{{\n  let mask = 0xFFFF_FFFF; // 32 ビット\n  return state & mask;\n}}\n"
    );
    let got = fmt_std(&src);
    assert!(
        got.contains("let mask = 0xffff_ffff;  // 32 ビット\n"),
        "{got}"
    );
    assert!(got.contains("// 先頭のコメント\n"), "{got}");
    assert_eq!(fmt_std(&got), got, "冪等でない");
}

/// 字句として 16 進・2 進のリテラルの綴り（小文字にしたもの）を出現順に集める。
fn radix_literals(src: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in src.lines() {
        let code = match line.find("//") {
            Some(i) => &line[..i],
            None => line,
        };
        let cs: Vec<char> = code.chars().collect();
        let mut in_str = false;
        let mut i = 0;
        while i < cs.len() {
            let c = cs[i];
            if c == '"' && (i == 0 || cs[i - 1] != '\\') {
                in_str = !in_str;
            } else if !in_str
                && c == '0'
                && (i == 0 || !(cs[i - 1].is_ascii_alphanumeric() || cs[i - 1] == '_'))
                && matches!(cs.get(i + 1), Some('x' | 'X' | 'b' | 'B'))
            {
                let mut j = i + 2;
                while j < cs.len() && (cs[j].is_ascii_alphanumeric() || cs[j] == '_') {
                    j += 1;
                }
                out.push(cs[i..j].iter().collect::<String>().to_ascii_lowercase());
                i = j;
                continue;
            }
            i += 1;
        }
    }
    out
}

/// 標準ライブラリのファイルを `format_std` で読めて、16 進・2 進の綴りを保ち、冪等であること。
/// ファイル自体は整形しない（標準ライブラリへの正規形の適用は次段。`http_limits.sigil` は読むだけ）。
#[test]
fn stdlib_files_format_with_std_reading_keeping_radix() {
    let mut paths: Vec<_> = std::fs::read_dir("src/stdlib")
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "sigil"))
        .collect();
    paths.sort();
    assert!(!paths.is_empty());
    let mut hex_files = 0;
    for p in &paths {
        let src = std::fs::read_to_string(p).unwrap();
        let got = format_std(&src).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
        let want = radix_literals(&src);
        if !want.is_empty() {
            hex_files += 1;
        }
        assert_eq!(
            radix_literals(&got),
            want,
            "{}: 16 進・2 進の綴り",
            p.display()
        );
        assert_eq!(
            format_std(&got).unwrap(),
            got,
            "{}: 冪等でない",
            p.display()
        );
    }
    assert!(hex_files > 0, "16 進・2 進を含む標準ライブラリが無い");
}

/// 標準ライブラリ用の入口は CLI と言語サーバーから使わない（library_entry_only）。
#[test]
fn std_entry_not_used_by_cli_or_language_server() {
    let mut files = vec![std::path::PathBuf::from("src/main.rs"), "src/lsp.rs".into()];
    for e in std::fs::read_dir("src/lsp").unwrap() {
        files.push(e.unwrap().path());
    }
    for f in files {
        let s = std::fs::read_to_string(&f).unwrap();
        assert!(
            !s.contains("format_std"),
            "{} が format_std を使っている",
            f.display()
        );
    }
}
