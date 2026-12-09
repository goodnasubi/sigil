//! Issue #972: 評価器の `Bytes.with_capacity(i64::MAX)` が abort しないこと。
//!
//! 容量は言語から観測できない事前確保の目安で、JS・Wasm 出力は無視する。
//! 評価器が実確保していたため、巨大な容量で `Vec::with_capacity` が
//! capacity overflow で abort し、他出力と意味が割れていた。
//! ネイティブの巨大確保は確保器の停止（終了コード 70）で、ADR 0025 補足 F-8 で
//! 許容済みの資源枯渇のため、ここでは評価器だけを直接走らせる
//! （`common::run` はネイティブと突き合わせるので使わない）。

use sigil::exec::{Arg, Options};

const SRC: &str = r#"module m.cap
  targets server
  trust none

pub fn run(cap: Int) -> Int
  intent "with_capacity(cap) の後に 1 バイト積み、長さと中身を返す"
  requires none
  ensures none
  effects none
{
  let mut b = Bytes.with_capacity(cap);
  if !b.is_empty() { return -1; }
  b.push(65);
  match b.get(0) {
    Some(x) => { return b.byte_len() * 1000 + x; }
    None => { return -2; }
  }
}
"#;

#[test]
fn huge_and_boundary_capacities_do_not_abort() {
    // 負・0・通常・境界・Int の端。どれも空の Bytes として振る舞う
    // （JS・Wasm 出力が容量を無視するのと同じ。負は従来どおり空）。
    for cap in [-1, i64::MIN, 0, 1, 64, 65536, i64::MAX - 1, i64::MAX] {
        let out = sigil::ir_eval::run_with(SRC, "run", &[Arg::Int(cap)], &Options::captured())
            .unwrap_or_else(|e| panic!("cap={cap}: {e:?}"));
        assert_eq!(out.value, "1065", "cap={cap}");
    }
}
