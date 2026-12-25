//! Issue #1396 / ADR 0108: `while` ループの `break;` / `continue;` 文の試験。

mod common;

use sigil::check::check;
use sigil::error::{ErrorKind, Phase};
use sigil::exec::Arg;
use sigil::fmt::format;

fn module_src(body: &str) -> String {
    format!("module m\n  targets server\n  trust none\n\n{body}")
}

fn browser_src(body: &str) -> String {
    format!("module m\n  targets browser\n  trust none\n\n{body}")
}

#[test]
fn break_and_continue_eval_and_native() {
    let src = module_src(
        r#"fn sum_until_break(limit: Int) -> Int
  intent "0 から順に足し、limit に達したら break で抜ける"
  requires none
  ensures none
  effects none
{
  let mut i = 0;
  let mut acc = 0;
  while i < 100 {
    if i == limit {
      break;
    }
    acc = acc + i;
    i = i + 1;
  }
  return acc;
}

fn sum_odd_with_continue(n: Int) -> Int
  intent "0 から n 未満の奇数だけを continue でスキップしつつ足す"
  requires none
  ensures none
  effects none
{
  let mut i = 0;
  let mut acc = 0;
  while i < n {
    i = i + 1;
    if i % 2 == 0 {
      continue;
    }
    acc = acc + i;
  }
  return acc;
}

fn combined(n: Int) -> Int
  intent "continue と break を併用して計算する"
  requires none
  ensures none
  effects none
{
  let mut i = 0;
  let mut acc = 0;
  while i < n {
    i = i + 1;
    if i % 3 == 0 {
      continue;
    }
    if i > 10 {
      break;
    }
    acc = acc + i;
  }
  return acc;
}
"#,
    );

    check(&src).unwrap();
    let r1 = common::run(&src, "sum_until_break", &[Arg::Int(5)]).unwrap();
    assert_eq!(r1.value, "10");

    let r2 = common::run(&src, "sum_odd_with_continue", &[Arg::Int(10)]).unwrap();
    assert_eq!(r2.value, "25");

    // 1 + 2 + 4 + 5 + 7 + 8 + 10 = 37
    let r3 = common::run(&src, "combined", &[Arg::Int(50)]).unwrap();
    assert_eq!(r3.value, "37");
}

#[test]
fn nested_while_only_affects_inner_loop() {
    let src = module_src(
        r#"fn nested() -> Int
  intent "入れ子 while で内側の break / continue が外側へ波及しない"
  requires none
  ensures none
  effects none
{
  let mut outer = 0;
  let mut total = 0;
  while outer < 4 {
    outer = outer + 1;
    let mut inner = 0;
    while inner < 10 {
      inner = inner + 1;
      if inner == 2 {
        continue;
      }
      if inner == 5 {
        break;
      }
      total = total + inner;
    }
    // 各外周で inner = 1, 3, 4 の合計 8 が足される
    total = total + 100;
  }
  return total;
}
"#,
    );

    check(&src).unwrap();
    // 4 * (8 + 100) = 432
    let r = common::run(&src, "nested", &[]).unwrap();
    assert_eq!(r.value, "432");
}

#[test]
fn break_and_continue_outside_loop_and_across_closure_are_check_errors() {
    let outside_break = module_src(
        r#"fn f() -> Int
  intent "ループ外の break"
  requires none
  ensures none
  effects none
{
  break;
  return 0;
}
"#,
    );
    let err = check(&outside_break).unwrap_err();
    assert_eq!(err.kind, ErrorKind::BreakOutsideLoop);
    assert_eq!(err.kind.phase(), Phase::Check);

    let outside_continue = module_src(
        r#"fn f() -> Int
  intent "ループ外の continue"
  requires none
  ensures none
  effects none
{
  continue;
  return 0;
}
"#,
    );
    let err = check(&outside_continue).unwrap_err();
    assert_eq!(err.kind, ErrorKind::ContinueOutsideLoop);
    assert_eq!(err.kind.phase(), Phase::Check);

    let closure_break = module_src(
        r#"fn f() -> Int
  intent "ループ内クロージャからの break（関数境界越え）"
  requires none
  ensures none
  effects none
{
  let mut i = 0;
  while i < 3 {
    let g = move || {
      break;
    };
    g();
    i = i + 1;
  }
  return i;
}
"#,
    );
    let err = check(&closure_break).unwrap_err();
    assert_eq!(err.kind, ErrorKind::BreakOutsideLoop);
    assert_eq!(err.kind.phase(), Phase::Check);

    let closure_continue = module_src(
        r#"fn f() -> Int
  intent "ループ内クロージャからの continue（関数境界越え）"
  requires none
  ensures none
  effects none
{
  let mut i = 0;
  while i < 3 {
    let g = move || {
      continue;
    };
    g();
    i = i + 1;
  }
  return i;
}
"#,
    );
    let err = check(&closure_continue).unwrap_err();
    assert_eq!(err.kind, ErrorKind::ContinueOutsideLoop);
    assert_eq!(err.kind.phase(), Phase::Check);

    // 値付き break は構文エラー（セミコロン必須・値なし）
    let value_break = module_src(
        r#"fn f() -> Int
  intent "値付き break は不可"
  requires none
  ensures none
  effects none
{
  while true {
    break 1;
  }
  return 0;
}
"#,
    );
    let err = check(&value_break).unwrap_err();
    assert_eq!(err.kind.phase(), Phase::Syntax);
}

#[test]
fn ownership_and_borrow_with_break_and_continue() {
    // 1. ループ内で外側所有値を move して continue -> MovedInLoop
    let move_continue = module_src(
        r#"fn consume(s: String) -> Int
  intent "消費する"
  requires none
  ensures none
  effects none
{
  return s.byte_len();
}

fn bad_continue(s: String) -> Int
  intent "move して continue"
  requires none
  ensures none
  effects none
{
  let mut i = 0;
  while i < 3 {
    i = i + 1;
    if i == 1 {
      let n = consume(s);
      continue;
    }
  }
  return i;
}
"#,
    );
    let err = check(&move_continue).unwrap_err();
    assert_eq!(err.kind, ErrorKind::MovedInLoop);

    // 2. ループ内で外側所有値を move して break -> ループ後に使うと UseAfterMove
    let move_break_use_after = module_src(
        r#"fn consume(s: String) -> Int
  intent "消費する"
  requires none
  ensures none
  effects none
{
  return s.byte_len();
}

fn bad_break_use(s: String) -> Int
  intent "move して break した後に使う"
  requires none
  ensures none
  effects none
{
  let mut i = 0;
  while i < 3 {
    if i == 0 {
      let n = consume(s);
      break;
    }
    i = i + 1;
  }
  return s.byte_len();
}
"#,
    );
    let err = check(&move_break_use_after).unwrap_err();
    assert_eq!(err.kind, ErrorKind::UseAfterMove);

    // 3. ループ内で外側所有値を move して break -> ループ後に使わなければ OK かつ実行一致
    let move_break_ok = module_src(
        r#"fn consume(s: String) -> Int
  intent "消費する"
  requires none
  ensures none
  effects none
{
  return s.byte_len();
}

fn good_break(s: String) -> Int
  intent "move して break し、ループ後に使わない"
  requires none
  ensures none
  effects none
{
  let mut i = 0;
  let mut out = 0;
  while i < 3 {
    if i == 0 {
      out = consume(s);
      break;
    }
    i = i + 1;
  }
  return out;
}
"#,
    );
    check(&move_break_ok).unwrap();
    let r = common::run(&move_break_ok, "good_break", &[Arg::Str("hello".into())]).unwrap();
    assert_eq!(r.value, "5");

    // 4. ループ内で借用元へ再代入して continue -> ループ後に参照を使うと BorrowConflict
    let borrow_invalidate_continue = module_src(
        r#"fn pick(s: &String) -> &String
  intent "参照をそのまま返す"
  requires none
  ensures none
  effects none
{
  return s;
}

fn bad_borrow_continue(n: Int) -> Int
  intent "借用元を書き換えて continue し、ループ後に無効化された参照を使う"
  requires none
  ensures none
  effects none
{
  let mut s = "old";
  let r = pick(&s);
  let mut i = 0;
  while i < n {
    i = i + 1;
    s = "new";
    continue;
  }
  return r.byte_len();
}
"#,
    );
    let err = check(&borrow_invalidate_continue).unwrap_err();
    assert_eq!(err.kind, ErrorKind::BorrowConflict);
}

#[test]
fn uimount_implicit_drop_on_break_and_continue_requires_dom() {
    let ui_prelude = r#"struct Model {
  s: String,
}

enum Event {
  Tick,
}

fn view(m: &Model) -> UiNode<Event>
  intent "表示"
  requires none
  ensures none
  effects none
{
  return ui.text("a");
}

fn update(m: &mut Model, e: Event) -> Unit
  intent "更新"
  requires none
  ensures none
  effects none
{
}
"#;

    // ループ内で UiMount を保持したまま break -> dom なしは EffectMissing、dom ありは OK
    let break_mount = |eff: &str| {
        browser_src(&format!(
            "{ui_prelude}\nfn drop_on_break(m: UiMount) -> Unit\n  intent \"break 時に暗黙破棄\"\n  requires none\n  ensures none\n  effects {eff}\n{{\n  let mut done = false;\n  while !done {{\n    let local_m = m;\n    done = true;\n    break;\n  }}\n}}\n"
        ))
    };
    let err = check(&break_mount("none")).unwrap_err();
    assert_eq!(err.kind, ErrorKind::EffectMissing);
    check(&break_mount("dom")).unwrap();

    // ループ内で UiMount を保持したまま continue -> dom なしは EffectMissing、dom ありは OK
    let continue_mount_pure = |eff: &str| {
        browser_src(&format!(
            "{ui_prelude}\nenum MaybeMount {{\n  One(UiMount),\n  Empty,\n}}\n\nfn drop_on_continue_pure(m: UiMount) -> Unit\n  intent \"continue 時にループ内 UiMount を暗黙破棄\"\n  requires none\n  ensures none\n  effects {eff}\n{{\n  let mut slot = MaybeMount.One(m);\n  let mut done = false;\n  while !done {{\n    let cur = slot;\n    slot = MaybeMount.Empty;\n    match cur {{\n      MaybeMount.One(local_m) => {{\n        continue;\n      }}\n      MaybeMount.Empty => {{\n        done = true;\n      }}\n    }}\n  }}\n}}\n"
        ))
    };
    let err = check(&continue_mount_pure("none")).unwrap_err();
    assert_eq!(err.kind, ErrorKind::EffectMissing);
    check(&continue_mount_pure("dom")).unwrap();

    // ループ外の UiMount は break / continue で破棄されないため、そのまま返せば effects none で通る
    let outer_mount_untouched = browser_src(&format!(
        "{ui_prelude}\nfn keep_outer(m: UiMount) -> UiMount\n  intent \"ループ外の UiMount は break で破棄されない\"\n  requires none\n  ensures none\n  effects none\n{{\n  let mut i = 0;\n  while i < 5 {{\n    i = i + 1;\n    if i == 2 {{\n      continue;\n    }}\n    if i == 4 {{\n      break;\n    }}\n  }}\n  return m;\n}}\n"
    ));
    check(&outer_mount_untouched).unwrap();
}

#[test]
fn fmt_break_and_continue_is_idempotent() {
    let messy = "module m\n  targets server\n  trust none\n\nfn f(n: Int) -> Int\n  intent \"整形\"\n  requires none\n  ensures none\n  effects none\n{\n  let mut i = 0;\n  while i < n {\n    i = i + 1;\n    if i == 2 { continue; }\n    if i == 5 { break; }\n  }\n  return i;\n}\n";
    let formatted = format(messy).unwrap();
    assert!(formatted.contains("      continue;\n"), "{formatted}");
    assert!(formatted.contains("      break;\n"), "{formatted}");
    let again = format(&formatted).unwrap();
    assert_eq!(formatted, again);
    check(&formatted).unwrap();
}

#[test]
fn js_and_wasm_emit_succeed_with_break_and_continue() {
    let src = module_src(
        r#"fn main() -> Int
  intent "JS / Wasm 出力の検証"
  requires none
  ensures none
  effects none
{
  let mut i = 0;
  let mut acc = 0;
  while i < 10 {
    i = i + 1;
    if i % 2 == 0 {
      continue;
    }
    if i > 7 {
      break;
    }
    acc = acc + i;
  }
  return acc;
}
"#,
    );

    sigil::verify::verify_sources(&[&src], "main").unwrap();
    let program = sigil::ir_eval::lower_sources(&[&src], "main").unwrap();
    let js = sigil::codegen::js::generate(&program).unwrap();
    assert!(!js.is_empty());
    let wasm = sigil::codegen::wasm::generate(&program).unwrap();
    assert!(wasm.starts_with(b"\0asm"));
}

#[test]
fn local_non_copy_drops_on_break_and_continue() {
    let src = module_src(
        r#"fn drop_nested() -> Int
  intent "ネストブロック内の String を束縛した後に break / continue しても正しく破棄される"
  requires none
  ensures none
  effects none
{
  let outer = "outer-alive";
  let mut i = 0;
  let mut acc = 0;
  while i < 6 {
    i = i + 1;
    let loop_s = "loop-string";
    if i % 2 == 0 {
      let inner_c = "continue-string";
      acc = acc + inner_c.byte_len();
      continue;
    }
    if i == 5 {
      let inner_b = "break-string";
      acc = acc + inner_b.byte_len() + loop_s.byte_len();
      break;
    }
    acc = acc + loop_s.byte_len();
  }
  return acc + outer.byte_len();
}
"#,
    );

    check(&src).unwrap();
    // i=1: +11(loop_s)
    // i=2: +15(inner_c) -> continue
    // i=3: +11(loop_s)
    // i=4: +15(inner_c) -> continue
    // i=5: +12(inner_b) + 11(loop_s) -> break
    // + 11(outer) = 86
    let r = common::run(&src, "drop_nested", &[]).unwrap();
    assert_eq!(r.value, "86");
}
