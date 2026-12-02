//! ADR 0075 決定 3-3。補正用バイナリを CAP_SYS_TIME なしで実行する。

mod common;

use std::process::Command;

#[test]
fn native_adjustment_is_denied_without_cap_sys_time() {
    // exec での権限昇格も禁止する。root は setpriv の起動時点で境界集合から
    // 権限を取得しうるので、その場合は境界集合にも CAP_SYS_TIME がないことを確認する。
    const CAP_SYS_TIME: u64 = 1 << 25;
    let status = std::fs::read_to_string("/proc/thread-self/status").unwrap();
    let field = |name| {
        status
            .lines()
            .find_map(|line| line.strip_prefix(name))
            .unwrap_or_else(|| panic!("{name} を確認できない"))
    };
    let is_root = field("Uid:")
        .split_ascii_whitespace()
        .take(2)
        .any(|uid| uid == "0");
    let mut cap_fields = vec!["CapPrm:", "CapInh:"];
    if is_root {
        cap_fields.push("CapBnd:");
    }
    for name in cap_fields {
        let mask = u64::from_str_radix(field(name).trim(), 16).unwrap();
        assert_eq!(
            mask & CAP_SYS_TIME,
            0,
            "{name} に CAP_SYS_TIME が存在するため補正用バイナリを実行できない"
        );
    }

    let dir = common::native::scratch("clock-adjust");
    let exe = dir.join("corrector");
    common::native::try_build(
        &[r#"
module test.corrector
  targets server
  trust none

fn corrector() -> Int
  intent "有効な引数で稼働前の step と周波数 slew が権限不足になることを確認する"
  requires none
  ensures none
  effects clock_adjust
{
  match clock.step_realtime(1700000000, 0) {
    Err(ClockAdjustError.PermissionDenied) => {}
    _ => { return 1; }
  }
  match clock.slew_realtime(1000) {
    Err(ClockAdjustError.PermissionDenied) => { return 0; }
    Ok(status) => {
      if status.clock_state >= 0 && status.applied_rate_ppb == 1000 {
        return 3;
      }
      return 4;
    }
    _ => { return 2; }
  }
}
"#],
        "corrector",
        &exe,
        false,
    )
    .unwrap();

    let output = Command::new("setpriv")
        .arg("--no-new-privs")
        .arg("--")
        .arg(&exe)
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);

    assert!(output.status.success(), "{output:?}");
    // 1 は step、2〜4 は slew が PermissionDenied 以外を返したことを示す。
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "0\n");
}
