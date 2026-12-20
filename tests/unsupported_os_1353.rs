//! Issue #1353（Mac・Windows対応 A1 の 3/4）: 未対応の明示化。
//! Linux x86_64 では従来どおり動き、それ以外の OS では `std.os.*` を使う run が黙って失敗せず「未対応」で止まる。

use sigil::exec::{Options, RunError};

const CLOCK_PROGRAM: &str = r#"
module test.unsupported_os
  targets server
  trust none

fn real_clock_ok() -> Bool
  intent "OS の壁時計（std.os の syscall）を取得し妥当な Unix 秒であることを確認する"
  requires none
  ensures none
  effects clock
{
  match clock.unix_seconds() {
    Some(sec) => {
      return sec >= 1700000000;
    }
    None => {
      return false;
    }
  }
}
"#;

#[test]
fn std_os_run_is_explicit_on_unsupported_os() {
    let result =
        sigil::ir_eval::run_with(CLOCK_PROGRAM, "real_clock_ok", &[], &Options::captured());
    if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        assert_eq!(result.unwrap().value, "true");
    } else {
        match result {
            Err(failure) => match failure.error {
                RunError::Unsupported(message) => {
                    assert!(message.contains("未対応"), "{message}");
                    assert!(message.contains("std.os"), "{message}");
                }
                other => panic!("未対応の明示エラーでなく {other:?} で止まった"),
            },
            Ok(outcome) => panic!("黙って成功した: {}", outcome.value),
        }
    }
}

#[test]
fn unsupported_messages_are_os_specific_and_honest() {
    for (os, name) in [("macos", "macOS"), ("windows", "Windows")] {
        let native = sigil::native::native_unsupported_message(os, "aarch64");
        assert!(native.contains("Linux x86_64"), "{native}");
        assert!(native.contains(name), "{native}");
        assert!(native.contains("--emit js"), "{native}");
    }
    let linux_arm = sigil::native::native_unsupported_message("linux", "aarch64");
    assert!(linux_arm.contains("aarch64"), "{linux_arm}");
}

/// 取り残し・誤分類の回帰: 未対応の OS の停止は停止自身の印で `Unsupported` になり、別の停止は `Stop` のまま。
#[test]
fn only_unsupported_origin_stops_become_unsupported() {
    // 同じスレッドで未対応の停止（非 Linux の場合）→ 通常の停止の順に動かしても、後の停止が化けない。
    let _ = sigil::ir_eval::run_with(CLOCK_PROGRAM, "real_clock_ok", &[], &Options::captured());
    let src = r#"
module test.plain_stop
  targets server
  trust none

fn boom() -> Int
  intent "0 除算で異常停止する"
  requires none
  ensures none
  effects none
{
  let d = 0;
  return 10 / d;
}
"#;
    match sigil::ir_eval::run_with(src, "boom", &[], &Options::captured()) {
        Err(failure) => assert!(
            matches!(failure.error, RunError::Stop(_)),
            "通常の停止が別物に化けた: {:?}",
            failure.error
        ),
        Ok(o) => panic!("停止しなかった: {}", o.value),
    }
}
