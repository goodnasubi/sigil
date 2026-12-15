//! Issue #1290: Option と Result の型名付きの腕を値として使える。
mod common;

#[test]
fn return_qualified_none() {
    let src = r#"module app.main
  targets server
  trust none

fn tax_rate() -> Option<Int>
  intent "税率がない場合を返す"
  requires none
  ensures none
  effects none
{
  return Option.None;
}
"#;
    assert_eq!(common::run(src, "tax_rate", &[]).unwrap().value, "None");
}

#[test]
fn bind_qualified_result_constructor() {
    let src = r#"module app.main
  targets server
  trust none

fn rate() -> Result<Int, Int>
  intent "構築子を関数値として使う"
  requires none
  ensures none
  effects none
{
  let make = Result.Ok;
  return make(3);
}
"#;
    assert_eq!(common::run(src, "rate", &[]).unwrap().value, "Ok(3)");
}
