//! Issue #1400（Kagami Sigil 化 段 0f）:
//! `examples/17-kagami-proof/proof.sigil` が `sigil check`・`sigil fmt --check` を通り、
//! 評価器（SIR 評価器）とネイティブ（Linux x86-64）の両方で期待値および両者の一致を満たすことを固定する。

mod common;

use sigil::check::check;
use sigil::fmt::format;
use std::fs;
use std::path::Path;

fn proof_src() -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/17-kagami-proof/proof.sigil");
    fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("proof.sigil の読み込みに失敗: {e}"))
        .replace("\r\n", "\n")
}

fn run_driver(imports: &[&str], body: &str) {
    let proof = proof_src();
    let mut use_lines = String::new();
    for item in imports {
        use_lines.push_str(&format!("use proof.{item};\n"));
    }
    let driver = format!(
        r#"module driver
  targets server
  trust none

{use_lines}
fn run() -> Int
  intent "proof.sigil の各関数を境界ケース込みで検証する"
  requires none
  ensures none
  effects none
{{
{body}
  return 0;
}}
"#
    );
    let r = common::run_sources(&[&driver, &proof], "run", &[])
        .unwrap_or_else(|e| panic!("実行に失敗: {e}\n{driver}"));
    assert_eq!(r.value, "0", "{driver}");
}

#[test]
fn proof_passes_check_and_canonical_fmt() {
    let src = proof_src();
    check(&src).unwrap_or_else(|e| panic!("proof.sigil の型検査に失敗: {e}"));
    let formatted = format(&src).unwrap_or_else(|e| panic!("proof.sigil の整形に失敗: {e}"));
    assert_eq!(
        src, formatted,
        "examples/17-kagami-proof/proof.sigil が sigil fmt の正規形と一致しない"
    );
}

#[test]
fn proof_verify_all_matches_eval_and_native() {
    let src = proof_src();
    let r = common::run(&src, "verify_all", &[]).unwrap_or_else(|e| panic!("verify_all 失敗: {e}"));
    assert_eq!(r.value, "0");
}

#[test]
fn spread_main_and_boundary_cases() {
    run_driver(
        &["spread", "spread_with_max"],
        r#"
  // 代表ケース: [10, 10, 10], col=0, span=3, target=40, gap=1 -> [13, 13, 12]
  let mut w1 = List.new();
  w1.push(10);
  w1.push(10);
  w1.push(10);
  let r1 = spread(w1, 0, 3, 40, 1);
  if r1.get(0).map(|v| v + 0).unwrap_or(-1) != 13 { return 1; }
  if r1.get(1).map(|v| v + 0).unwrap_or(-1) != 13 { return 2; }
  if r1.get(2).map(|v| v + 0).unwrap_or(-1) != 12 { return 3; }

  // すでに目標幅以上なら変更しない
  let mut w2 = List.new();
  w2.push(20);
  w2.push(20);
  let r2 = spread(w2, 0, 2, 35, 2);
  if r2.get(0).map(|v| v + 0).unwrap_or(-1) != 20 { return 4; }
  if r2.get(1).map(|v| v + 0).unwrap_or(-1) != 20 { return 5; }

  // 部分区間（col=1, span=2）のみ更新し先頭列は触らない
  let mut w3 = List.new();
  w3.push(5);
  w3.push(10);
  w3.push(10);
  let r3 = spread(w3, 1, 2, 26, 1);
  if r3.get(0).map(|v| v + 0).unwrap_or(-1) != 5 { return 6; }
  if r3.get(1).map(|v| v + 0).unwrap_or(-1) != 13 { return 7; }
  if r3.get(2).map(|v| v + 0).unwrap_or(-1) != 12 { return 8; }

  // 全列上限到達時は break で安全に終了する
  let mut w4 = List.new();
  w4.push(10);
  w4.push(10);
  let mut max4 = List.new();
  max4.push(11);
  max4.push(12);
  let r4 = spread_with_max(w4, max4, 0, 2, 50, 0);
  if r4.get(0).map(|v| v + 0).unwrap_or(-1) != 11 { return 9; }
  if r4.get(1).map(|v| v + 0).unwrap_or(-1) != 12 { return 10; }
"#,
    );
}

#[test]
fn legacy_width_main_and_boundary_cases() {
    run_driver(
        &["legacy_width"],
        r#"
  // 代表ケース: "30.5%" -> Some(30.5, true)
  let c1 = match legacy_width(&"30.5%") {
    Option.Some(w) => w.value == 30.5 && w.percent,
    Option.None => false,
  };
  if !c1 { return 1; }

  // 代表ケース: 不正な "abc" -> None
  if legacy_width(&"abc").is_some() { return 2; }

  // 整数ピクセル値と前後空白
  let c3 = match legacy_width(&"  120  ") {
    Option.Some(w) => w.value == 120.0 && !w.percent,
    Option.None => false,
  };
  if !c3 { return 3; }

  // 上限 16384.0 の丸め（Float.min）
  let c4 = match legacy_width(&"99999.5%") {
    Option.Some(w) => w.value == 16384.0 && w.percent,
    Option.None => false,
  };
  if !c4 { return 4; }

  // 不正な境界ケース群はすべて None
  if legacy_width(&"").is_some() { return 5; }
  if legacy_width(&"%").is_some() { return 6; }
  if legacy_width(&"-10").is_some() { return 7; }
  if legacy_width(&"1e3").is_some() { return 8; }
  if legacy_width(&".5").is_some() { return 9; }
  if legacy_width(&"12.").is_some() { return 10; }
  if legacy_width(&"12.3.4").is_some() { return 11; }
  if legacy_width(&"NaN").is_some() { return 12; }
"#,
    );
}

#[test]
fn wrap_lines_and_aggregate_cases() {
    run_driver(
        &["aggregate_span_targets", "wrap_lines"],
        r#"
  // 代表ケース: 幅 16.0 の文字 5 つを room=40.0 で折り返すと 3 行
  let mut g1 = List.new();
  g1.push(16.0);
  g1.push(16.0);
  g1.push(16.0);
  g1.push(16.0);
  g1.push(16.0);
  if wrap_lines(&g1, 40.0, 0) != 3 { return 1; }
  if wrap_lines(&g1, 40.0, 2) != 2 { return 2; }

  // 空・room<=0 は 0 行
  let empty = List.new();
  if wrap_lines(&empty, 40.0, 0) != 0 { return 3; }
  if wrap_lines(&g1, 0.0, 0) != 0 { return 4; }

  // 幅 0 以下は continue でスキップ、room 超えの単一文字は 1 行に収める
  let mut g2 = List.new();
  g2.push(0.0);
  g2.push(-2.0);
  g2.push(50.0);
  g2.push(10.0);
  if wrap_lines(&g2, 40.0, 0) != 2 { return 5; }

  // Map 集約の境界（不正項目は無視、重複キーは最大値）
  let m = aggregate_span_targets(&"0:2=15, bad, bad=25, =30, :2=30, 1:=30, 1:2:3=30, -1:2=30, 1:0=30, 0:2=22, 0:2=18, 1:3=40");
  if m.len() != 2 { return 6; }
  if m.get(&"0:2").unwrap_or(0) != 22 { return 7; }
  if m.get(&"1:3").unwrap_or(0) != 40 { return 8; }

  // 初出の target=0 も保持する（未登録の既定値 0 と区別する）
  let z = aggregate_span_targets(&"0:2=0");
  if z.len() != 1 { return 9; }
  match z.get(&"0:2") {
    Option.Some(v) => { if v != 0 { return 10; } }
    Option.None => { return 11; }
  }
  // 0 が重複しても 1 件、後続のより大きい値には更新される、大きい値の後の 0 では下がらない
  let z2 = aggregate_span_targets(&"0:2=0, 0:2=0, 3:1=0, 3:1=7, 4:1=9, 4:1=0, 5:1=0, bad=0, 1:0=0");
  if z2.len() != 4 { return 12; }
  if z2.get(&"3:1").unwrap_or(-1) != 7 { return 13; }
  if z2.get(&"4:1").unwrap_or(-1) != 9 { return 14; }
  match z2.get(&"0:2") {
    Option.Some(v) => { if v != 0 { return 15; } }
    Option.None => { return 16; }
  }
  match z2.get(&"5:1") {
    Option.Some(v) => { if v != 0 { return 17; } }
    Option.None => { return 18; }
  }
  if z2.contains_key(&"bad") || z2.contains_key(&"1:0") { return 19; }

  // 整数に変換できない target（NaN・inf・Int 範囲外・桁あふれ）は 0 に丸めず不正項目として除外する
  let z3 = aggregate_span_targets(&"0:2=NaN, 0:3=inf, 0:4=-inf, 0:5=9223372036854775808, 0:6=1e30, 0:7=1e3, 0:8=2.5, 0:9=0");
  if z3.len() != 3 { return 20; }
  if z3.contains_key(&"0:2") || z3.contains_key(&"0:3") || z3.contains_key(&"0:4") { return 21; }
  if z3.contains_key(&"0:5") || z3.contains_key(&"0:6") { return 22; }
  if z3.get(&"0:7").unwrap_or(-1) != 1000 { return 23; }
  if z3.get(&"0:8").unwrap_or(-1) != 3 { return 24; }
  match z3.get(&"0:9") {
    Option.Some(v) => { if v != 0 { return 25; } }
    Option.None => { return 26; }
  }
"#,
    );
}
