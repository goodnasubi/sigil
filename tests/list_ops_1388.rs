//! List の破壊的操作（#1388）。common::run で SIR を検証し、評価器とネイティブの実行結果を比較する。

mod common;

fn program(body: &str) -> String {
    format!(
        r#"module m.a
  targets server
  trust none

fn run() -> Int
  intent "一覧の更新結果と戻り値を確認する"
  requires none
  ensures none
  effects none
{{
{body}
  return 0;
}}
"#
    )
}

fn check(body: &str) {
    check_program(&program(body));
}

fn check_program(src: &str) {
    let result = common::run(src, "run", &[]).unwrap_or_else(|e| panic!("{e}\n{src}"));
    assert_eq!(result.value, "0", "{src}");
}

#[test]
fn sort_int_ascending() {
    // 同値の Int 同士は識別できないので、重複する個数も含めて全要素を照合する。
    for input in [
        &[][..],
        &[7],
        &[-1, 0, 1, 2],
        &[5, 4, 3, 2, 1],
        &[2, -1, 2, 0, -1, i64::MAX, 3, -i64::MAX],
    ] {
        let mut body = String::from("  let mut xs = List.new();\n");
        for n in input {
            body.push_str(&format!("  xs.push({n});\n"));
        }
        body.push_str(&format!(
            "  xs.sort();\n  if xs.len() != {} {{ return 1; }}\n",
            input.len()
        ));
        let mut expected = input.to_vec();
        expected.sort();
        for (i, n) in expected.iter().enumerate() {
            body.push_str(&format!(
                "  if xs.get({i}).map(|v| v + 0).unwrap_or(99) != {n} {{ return {}; }}\n",
                i + 2
            ));
        }
        check(&body);
    }
}

#[test]
fn insert_set_and_remove_in_place() {
    check(
        r#"
  let mut xs = List.new();
  if xs.set(0, 9) || xs.remove(0).is_some() { return 1; }
  if !xs.insert(0, 2) { return 2; }
  if !xs.insert(0, 1) { return 3; }
  if !xs.insert(2, 4) { return 4; }
  if !xs.insert(2, 9) { return 5; }
  if !xs.set(2, 3) { return 6; }
  if !xs.insert(1, 5) || xs.len() != 5 { return 7; }
  if xs.remove(1).unwrap_or(0) != 5 { return 8; }
  if xs.remove(0).unwrap_or(0) != 1 { return 9; }
  if xs.remove(2).unwrap_or(0) != 4 { return 10; }
  if xs.remove(1).unwrap_or(0) != 3 { return 11; }
  if xs.remove(0).unwrap_or(0) != 2 { return 12; }
  if !xs.is_empty() { return 13; }
"#,
    );
}

#[test]
fn invalid_indices_leave_contents_unchanged() {
    check(
        r#"
  let mut xs = List.new();
  xs.push(42);
  if xs.set(-1, 0) || xs.set(1, 0) { return 1; }
  if xs.insert(-1, 0) || xs.insert(2, 0) { return 2; }
  if xs.remove(-1).is_some() || xs.remove(1).is_some() { return 3; }
  let hi = 9223372036854775807;
  let lo = 0 - hi - 1;
  if xs.set(hi, 0) || xs.insert(lo, 0) || xs.remove(hi).is_some() { return 4; }
  if xs.len() != 1 || xs.remove(0).unwrap_or(0) != 42 { return 5; }
"#,
    );
}

#[test]
fn replace_owned_strings_and_shift_bools() {
    check(
        r#"
  let mut words = List.new();
  words.push("旧");
  words.push("末尾");
  if !words.set(0, "新") || words.set(2, "余分") { return 1; }
  if words.join(&",") != "新,末尾" { return 2; }
  let mut flags = List.new();
  flags.push(false);
  if !flags.insert(0, true) { return 3; }
  if !flags.remove(0).unwrap_or(false) { return 4; }
  if flags.remove(0).unwrap_or(true) { return 5; }
"#,
    );
}

#[test]
fn reject_wrong_element_types_and_immutable_lists() {
    for body in [
        "let mut xs = List.new(); xs.push(1.0); xs.sort();",
        "let mut xs = List.new(); xs.push(1); let ok = xs.set(0, true);",
        r#"let mut xs = List.new(); xs.push("a"); let ok = xs.insert(0, "b");"#,
        r#"let mut xs = List.new(); xs.push("a"); let item = xs.remove(0);"#,
        "let mut ys = List.new(); ys.push(1); let xs = ys; xs.sort();",
        "let mut ys = List.new(); ys.push(1); let xs = ys; let ok = xs.set(0, 2);",
        "let mut ys = List.new(); ys.push(1); let xs = ys; let ok = xs.insert(0, 2);",
        "let mut ys = List.new(); ys.push(1); let xs = ys; let item = xs.remove(0);",
    ] {
        assert!(
            matches!(
                sigil::ir_eval::lower_sources(&[&program(body)], "run"),
                Err(sigil::exec::RunError::Check(_))
            ),
            "{body}"
        );
    }
}

#[test]
fn mutate_through_list_reference() {
    let src = program(
        r#"
  let mut xs = List.new();
  xs.push(1);
  if edit(&mut xs) != 1 { return 1; }
  if xs.len() != 1 || xs.sum() != 3 { return 2; }
"#,
    ) + r#"
fn edit(xs: &mut List<Int>) -> Int
  intent "可変参照を介して一覧を更新する"
  requires none
  ensures none
  effects none
{
  if !xs.insert(0, 2) { return 0; }
  if !xs.set(0, 3) { return 0; }
  xs.sort();
  return xs.remove(0).unwrap_or(0);
}
"#;
    check_program(&src);
}
