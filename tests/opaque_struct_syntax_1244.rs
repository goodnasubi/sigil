//! ADR 0101 段 2-1: `pub opaque struct` の構文（予約・解析・整形）。期待値は決め打ち（種類と行・桁）。

use sigil::ast::Item;
use sigil::{fmt, parse, ErrorKind};

fn module(items: &str) -> String {
    format!("module a.b\n  targets server\n  trust none\n\n{items}")
}

fn err_at(src: &str) -> (ErrorKind, u32, u32) {
    match parse(src) {
        Ok(_) => panic!("エラーになるはずが成功した:\n{src}"),
        Err(e) => (e.kind, e.span.line, e.span.col),
    }
}

const OPAQUE: &str = "pub opaque struct Vault {\n  handle: Int,\n}\n";

#[test]
fn pub_opaque_struct_parses_with_mark() {
    let m = parse(&module(OPAQUE)).expect("解析できる");
    let s = m
        .items
        .iter()
        .find_map(|i| {
            if let Item::Struct(s) = i {
                Some(s)
            } else {
                None
            }
        })
        .expect("struct");
    assert!(s.is_pub && s.is_opaque && s.name == "Vault");
    let plain = parse(&module("pub struct V {\n  h: Int,\n}\n")).unwrap();
    assert!(plain
        .items
        .iter()
        .all(|i| !matches!(i, Item::Struct(s) if s.is_opaque)));
}

#[test]
fn opaque_without_pub_is_error() {
    let src = module("opaque struct V {\n  h: Int,\n}\n");
    assert_eq!(err_at(&src), (ErrorKind::PubTarget, 5, 1));
}

#[test]
fn opaque_on_non_struct_is_error() {
    for (body, col) in [
        ("pub opaque enum E {\n  A,\n}\n", 5),
        ("pub opaque type T = Int where self > 0;\n", 5),
        ("pub opaque trait Tr {\n}\n", 5),
    ] {
        let src = module(body);
        assert_eq!(err_at(&src), (ErrorKind::PubTarget, 5, col), "{body}");
    }
}

#[test]
fn opaque_is_reserved() {
    let src = module("pub fn f(opaque: Int) -> Int\n  intent \"x\"\n  requires none\n  ensures none\n  effects none\n{\n  return opaque;\n}\n");
    assert!(parse(&src).is_err());
}

#[test]
fn fmt_keeps_opaque_and_is_idempotent() {
    let messy = module("pub   opaque struct Vault{handle:Int}\n");
    let out = fmt::format(&messy).unwrap();
    assert!(
        out.contains("pub opaque struct Vault {\n  handle: Int,\n}\n"),
        "{out}"
    );
    assert_eq!(fmt::format(&out).unwrap(), out);
}
