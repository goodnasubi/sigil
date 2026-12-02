//! Issue #818（PR #817 の P2 フォローアップ）。`std.os.clock` の型と `clock.*` の対応が、検査器・lowering の表と食い違わないことを確かめる。
//!
//! P2-5: `ClockAdjustError`・`ClockSlewStatus` は、埋め込みモジュール `std.os.clock` の宣言（実体）、検査器の登録（`check/register.rs`。
//!       `CLOCK_ADJUST_ERROR_ARMS`・`CLOCK_SLEW_STATUS_FIELDS` から作る）、前置きの型の表（`home_types`・`OPAQUE_TYPES`）に現れる。
//!       宣言と定数の食い違い、利用者による同名の型の宣言、`match` と構造体フィールドの利用が検査器の登録と合うことを検出する。
//! P2-6: `lower/expr.rs` は名前が `clock.` で始まる呼び出しをすべて `std.os.clock` の関数へ結ぶ（`core_only = false`）。
//!       表の `clock` 行のすべてに、同名の `pub fn` があることを確かめる（足し忘れは lowering で「実体が結ばれていない」になる）。

use sigil::stdlib::{
    embedded, Layer, CLOCK_ADJUST_ERROR_ARMS, CLOCK_ADJUST_ERROR_PAYLOAD_ARM,
    CLOCK_SLEW_STATUS_FIELDS, NAMESPACED_FNS,
};

fn clock_source() -> String {
    embedded::lookup("std.os.clock", &[]).unwrap().to_string()
}

/// `{` の直後から、対応する `}` の手前までの本体を取り出す。
fn body_after<'a>(src: &'a str, head: &str) -> &'a str {
    src.split(head)
        .nth(1)
        .unwrap_or_else(|| panic!("{head} が宣言にない"))
        .split('}')
        .next()
        .unwrap()
}

#[test]
fn clock_adjust_error_arms_match_the_embedded_declaration() {
    let src = clock_source();
    let body = body_after(&src, "pub enum ClockAdjustError {");
    let arms: Vec<(&str, bool)> = body
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|arm| match arm.split_once('(') {
            Some((name, payload)) => {
                assert_eq!(payload, "Int)", "{arm}");
                (name, true)
            }
            None => (arm, false),
        })
        .collect();
    let names: Vec<&str> = arms.iter().map(|(n, _)| *n).collect();
    assert_eq!(names, CLOCK_ADJUST_ERROR_ARMS);
    for (name, has_payload) in arms {
        assert_eq!(
            has_payload,
            name == CLOCK_ADJUST_ERROR_PAYLOAD_ARM,
            "{name} の Int の有無が定数と食い違う"
        );
    }
}

#[test]
fn clock_slew_status_fields_match_the_embedded_declaration() {
    let src = clock_source();
    let body = body_after(&src, "pub struct ClockSlewStatus {");
    let fields: Vec<&str> = body
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|f| {
            let (name, ty) = f.split_once(':').unwrap();
            assert_eq!(ty.trim(), "Int", "{f}");
            name.trim()
        })
        .collect();
    assert_eq!(fields, CLOCK_SLEW_STATUS_FIELDS);
}

fn app(items: &str, body: &str) -> String {
    format!(
        "module app.main\n  targets server\n  trust none\n\n{items}\npub fn main() -> Int\n  intent \"x\"\n  requires none\n  ensures none\n  effects clock_adjust\n{{\n{body}\n}}\n"
    )
}

fn check_msg(src: &str) -> String {
    match sigil::check::check(src) {
        Ok(_) => String::new(),
        Err(e) => format!("{:?} {}", e.kind, e.message),
    }
}

/// 検査器の登録は、宣言と同じ腕（`Other(Int)` を含む）とフィールドを持つ。利用者は `match` と構造体フィールドで使える。
#[test]
fn registered_types_accept_every_arm_and_field() {
    let arms = CLOCK_ADJUST_ERROR_ARMS
        .iter()
        .map(|a| {
            if *a == CLOCK_ADJUST_ERROR_PAYLOAD_ARM {
                format!("    Err(ClockAdjustError.{a}(n)) => {{ return n; }}\n")
            } else {
                format!("    Err(ClockAdjustError.{a}) => {{ return 0; }}\n")
            }
        })
        .collect::<String>();
    let fields = CLOCK_SLEW_STATUS_FIELDS
        .iter()
        .map(|f| format!("      acc = acc + status.{f};\n"))
        .collect::<String>();
    let src = app(
        "",
        &format!(
            "  match clock.slew_realtime(0) {{\n    Ok(status) => {{\n      let mut acc = 0;\n{fields}      return acc;\n    }}\n{arms}  }}"
        ),
    );
    assert_eq!(check_msg(&src), "", "{src}");

    // 宣言にない腕・フィールドは検査器が受け付けない（登録が宣言より多くを許していない）。
    let extra_arm = app(
        "",
        "  match clock.slew_realtime(0) {\n    Ok(status) => { return 1; }\n    Err(ClockAdjustError.NoSuchArm) => { return 0; }\n    Err(e) => { return 2; }\n  }",
    );
    assert_ne!(check_msg(&extra_arm), "");
    let extra_field = app(
        "",
        "  match clock.slew_realtime(0) {\n    Ok(status) => { return status.no_such_field; }\n    Err(e) => { return 2; }\n  }",
    );
    assert_ne!(check_msg(&extra_field), "");
}

/// 補正の型の名前は前置きの名前で、利用者は同じ名前の型を宣言できない（`home_types`・`OPAQUE_TYPES` の登録）。
#[test]
fn clock_type_names_are_reserved() {
    for name in ["ClockAdjustError", "ClockSlewStatus"] {
        let m = check_msg(&app(
            &format!("struct {name} {{\n  x: Int,\n}}\n"),
            "  return 1;",
        ));
        assert!(m.starts_with("DuplicateDefinition"), "{name}: {m}");
    }
}

/// 表の `clock` 行のすべてに、`std.os.clock` の同名の `pub fn` がある（`lower/expr.rs` の `starts_with("clock.")` が前提にする対応）。
#[test]
fn every_clock_row_has_an_embedded_function() {
    let src = clock_source();
    let rows: Vec<&str> = NAMESPACED_FNS
        .iter()
        .filter(|(_, ns, _, _)| *ns == "clock")
        .map(|(layer, _, sig, _)| {
            assert_eq!(*layer, Layer::Os, "{sig}");
            sig.split('(').next().unwrap()
        })
        .collect();
    assert!(!rows.is_empty());
    for name in rows {
        assert!(
            src.contains(&format!("pub fn {name}(")),
            "clock.{name} の実体が std.os.clock にない"
        );
    }
}

/// 表にない `clock.*` の名前は、検査で止まる（前置き `clock.` に合う未登録の名前が、黙って埋め込みの関数に結ばれない）。
#[test]
fn unknown_clock_names_are_rejected() {
    let m = check_msg(&app("", "  let t = clock.no_such_function();\n  return 1;"));
    assert_ne!(m, "", "未登録の clock.* が検査を通った");
}
