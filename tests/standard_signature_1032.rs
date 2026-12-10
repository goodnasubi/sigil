//! 標準署名の型引数と利用者の型名の衝突（Issue #1032）。

use sigil::check::check;
use sigil::error::ErrorKind;

const USER_TYPE: &str = "module m.a
  targets server
  trust none

enum E {
  Failed,
}

";

#[test]
fn standard_generics_do_not_shadow_a_user_type() {
    let src = format!(
        "{USER_TYPE}{}",
        r#"fn use_result(value: Option<Int>, err: E) -> Int
  intent "利用者の型と組み込みメソッドを使う"
  requires none
  ensures none
  effects none
{
  let result_with_text = value.ok_or("failed");
  let result_with_e = Some(2).ok_or(err);
  return result_with_text.unwrap_or(result_with_e.unwrap_or(0));
}
"#
    );
    check(&src).unwrap();
}

#[test]
fn user_generics_still_cannot_shadow_e() {
    let src = format!(
        "{USER_TYPE}{}",
        r#"fn f<E>(value: E) -> E
  intent "引数を返す"
  requires none
  ensures none
  effects none
{
  return value;
}
"#
    );
    let err = check(&src).unwrap_err();
    assert_eq!(err.kind, ErrorKind::DuplicateDefinition);
    assert_eq!(err.message, "型引数 `E` が同じ名前の型を隠している");
    assert_eq!(err.span.line, 9);
}
