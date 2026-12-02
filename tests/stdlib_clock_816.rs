//! ADR 0075 の基準 A。実 OS の分解能、サブ秒の時刻と、壁時計・単調時計の相対整合性を観測する。
//! Linux の両時計はクロックソースを共有するため、UTC に対する発振器の絶対周波数誤差は測定できない。

use sigil::exec::RunError;
use sigil::ir_eval;
use std::time::Duration;

const SOURCE: &str = r#"
module test.clock_measure
  targets server
  trust none

fn sample() -> (Int, Int, Int, Int)
  intent "OS の分解能と、連続して取得した壁時計・単調時計の時刻を返す"
  requires none
  ensures none
  effects clock
{
  let real_resolution = clock.realtime_resolution_nanos().unwrap_or(-1);
  let mono_resolution = clock.monotonic_resolution_nanos().unwrap_or(-1);
  let wall = clock.unix_nanos().unwrap_or(-1);
  let mono = clock.monotonic_nanos().unwrap_or(-1);
  return (real_resolution, mono_resolution, wall, mono);
}
"#;

struct Sample {
    resolution: i128,
    wall: i128,
    mono: i128,
}

fn sample() -> Sample {
    let outcome = ir_eval::run(SOURCE, "sample", &[]).unwrap();
    let values: Vec<i128> = outcome
        .value
        .trim_matches(['(', ')'])
        .split(',')
        .map(|value| value.trim().parse().unwrap())
        .collect();
    let [real_resolution, mono_resolution, wall, mono] = values[..] else {
        panic!("測定値の形式が不正: {}", outcome.value);
    };
    for resolution in [real_resolution, mono_resolution] {
        assert!(
            (1..=1_000_000).contains(&resolution),
            "分解能: {resolution} ns"
        );
    }
    assert!(
        wall >= 0 && mono >= 0,
        "測定値の取得に失敗: {}",
        outcome.value
    );
    Sample {
        resolution: real_resolution.max(mono_resolution),
        wall,
        mono,
    }
}

#[test]
fn real_clock_relative_consistency() {
    const NS_PER_SECOND: i128 = 1_000_000_000;
    let first = sample();
    std::thread::sleep(Duration::from_secs(5));
    let last = sample();
    assert!(
        [first.wall, last.wall]
            .iter()
            .any(|wall| wall % NS_PER_SECOND != 0),
        "壁時計の読み取りが両方とも秒単位"
    );

    let wall_dt = last.wall - first.wall;
    let mono_dt = last.mono - first.mono;
    assert!(mono_dt >= 5 * NS_PER_SECOND, "観測窓: {mono_dt} ns");
    assert!(wall_dt > 0, "壁時計が後退: {wall_dt} ns");
    // i64 で表せる時刻からの差分や積を、i128 で計算する。
    let drift_ppb = (wall_dt - mono_dt) * NS_PER_SECOND / mono_dt;
    let uncertainty_ppb =
        (first.resolution.max(last.resolution) * NS_PER_SECOND + mono_dt - 1) / mono_dt;
    assert!(
        drift_ppb.abs() + uncertainty_ppb <= 500_000,
        "時計の不連続または相対ドリフト超過: {drift_ppb} ppb ± {uncertainty_ppb} ppb"
    );
}

fn adjust_source(effects: &str, body: &str) -> String {
    format!(
        r#"
module test.clock_adjust
  targets server
  trust none

fn adjust() -> Bool
  intent "補正 API の拒否を確認する"
  requires none
  ensures none
  effects {effects}
{{
{body}
}}
"#
    )
}

fn assert_evaluator_cannot_adjust_host_clock() {
    // 許可表に誤って補正 syscall が追加された場合でも、ホスト時計を変更させない。
    const CAP_SYS_TIME: u64 = 1 << 25;
    let status = std::fs::read_to_string("/proc/thread-self/status").unwrap();
    let effective = status
        .lines()
        .find_map(|line| line.strip_prefix("CapEff:"))
        .expect("実効ケーパビリティを確認できない");
    assert_eq!(
        u64::from_str_radix(effective.trim(), 16).unwrap() & CAP_SYS_TIME,
        0,
        "CAP_SYS_TIME を持つ評価器では補正要求を試験しない"
    );
}

#[test]
fn reading_effect_does_not_authorize_clock_adjustment() {
    for call in [
        "clock.step_realtime(1700000000, 0)",
        "clock.slew_realtime(0)",
    ] {
        let source = adjust_source("clock", &format!("  {call};\n  return true;"));
        let error = sigil::check::check(&source).unwrap_err();
        assert_eq!(error.kind, sigil::ErrorKind::EffectMissing, "{error}");
    }
    let effects = sigil::effects::EffectTable::standard();
    assert!(effects.allowed_on("clock_adjust", "server"));
    assert!(!effects.allowed_on("clock_adjust", "browser"));
    assert!(!effects.allowed_on("clock_adjust", "bare"));
}

#[test]
fn adjustment_rejects_invalid_inputs_before_syscall() {
    assert_evaluator_cannot_adjust_host_clock();
    for (call, error) in [
        ("clock.step_realtime(-1, 0)", "InvalidArg"),
        ("clock.step_realtime(253402300800, 0)", "InvalidArg"),
        ("clock.step_realtime(1700000000, -1)", "InvalidArg"),
        ("clock.step_realtime(1700000000, 1000000000)", "InvalidArg"),
        ("clock.slew_realtime(500001)", "OutOfRange"),
        ("clock.slew_realtime(-500001)", "OutOfRange"),
    ] {
        let source = adjust_source(
            "clock_adjust",
            &format!(
                "  match {call} {{\n    Err(ClockAdjustError.{error}) => {{ return true; }}\n    _ => {{ return false; }}\n  }}"
            ),
        );
        assert_eq!(
            ir_eval::run(&source, "adjust", &[]).unwrap().value,
            "true",
            "{call}"
        );
    }
}

#[test]
fn evaluator_rejects_adjustment_syscalls() {
    assert_evaluator_cannot_adjust_host_clock();
    for (call, syscall) in [
        ("clock.step_realtime(1700000000, 999999999)", 227),
        ("clock.slew_realtime(500000)", 159),
        ("clock.slew_realtime(-500000)", 159),
    ] {
        let source = adjust_source("clock_adjust", &format!("  {call};\n  return true;"));
        let failure = ir_eval::run(&source, "adjust", &[]).unwrap_err();
        assert!(
            matches!(&failure.error, RunError::Stop(stop) if stop.to_string().contains(&format!("許可表にないシステムコール番号 {syscall}"))),
            "{call}: {failure:?}"
        );
    }
}
