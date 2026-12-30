//! クロージャの本体の検査がエラーで終わるとき、外側のループの記録が戻ること。
//!
//! 定期 Fuzz（`fuzz_parse`、種 20261228）で見つかった panic（`check/stmt.rs` の `loop ctx`）の回帰試験。
//! `while` の中の式本体のクロージャで、戻り値の検査がエラーになると `loop_stack` が戻らなかった。

use sigil::check::check;
use sigil::error::ErrorKind;

fn module_src(body: &str) -> String {
    format!(
        "module m\n  targets server\n  trust none\n\n\
         fn f(x: Int, xs: &List<Int>) -> Int\n  intent \"f\"\n  requires x > 0\n  \
         ensures none\n  effects none\n{{\n{body}\n  return x;\n}}\n"
    )
}

fn kind_of(body: &str) -> ErrorKind {
    check(&module_src(body)).expect_err("型エラーになる").kind
}

/// 戻り値の移動の検査（`consume`）がエラーになる形。
#[test]
fn closure_returning_reference_param_in_while() {
    let in_while = kind_of("  while x > 0 {\n    let g = move || xs;\n  }");
    let in_if = kind_of("  if x > 0 {\n    let g = move || xs;\n  }");
    assert_eq!(in_while, in_if);
}

/// ループが二重でも、外側のループまで正しく戻る。
#[test]
fn closure_error_in_nested_while() {
    let nested = kind_of(
        "  while x > 0 {\n    while x > 1 {\n      let g = move || xs;\n    }\n    break;\n  }",
    );
    assert_eq!(nested, kind_of("  let g = move || xs;"));
}

/// Fuzz で出た形（`return` で返すクロージャ）。
#[test]
fn returned_closure_in_while() {
    let kind = kind_of("  while x > 0 {\n    return move |a, b| xs;\n  }");
    assert_eq!(kind, kind_of("  return move |a, b| xs;"));
}
