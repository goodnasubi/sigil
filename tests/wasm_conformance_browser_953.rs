//! Issue #953（P2-1・P2-4 後続、ADR 0039 決定 6・ADR 0042 決定 7）: 共通の適合例を Wasm 出力で実ブラウザ実行する試験。
//!
//! 同じソース・入口・引数から JS 出力（`--emit js --trace-drops`）と Wasm 出力（`--emit wasm --trace-drops`）を生成し、
//! 実ブラウザ（Chromium／Firefox／WebKit）の ES module として読み込んで実行する。ページ内で JS 版と Wasm 版の結果を取り、
//! SIR 評価器（`trace_drops` 有効）の結果と **値・契約／算術／篩型の停止（種類・関数・行・`during`）・破棄の列** の完全一致を比べる。
//! 事例は `tests/js_browser_879.rs` の共通事例（算術・集成値・List／Bytes・契約・篩型）を Wasm の対応集合に合わせて写したもの。
//!
//! **外部作用（`console.log`）**（Issue #955・#957）: Wasm 出力は非 UI の入口で `console.log`（Int・Float・Bool・String）を host の
//! `log(text)` へ渡せる。Float の最短表記は Wasm の中だけで作る（host の助けなし。ADR 0042 確認事項 4）。
//! JS 出力の `host.log` と同じく、評価器の出力と **出力の列（回数・順序・文字列）** の完全一致を実ブラウザで比べる。
//! `console.log` の引数は `Displayable`（Int・Float・Bool・Unit・String）だけで、集成値は検査器が実行前に拒否する（Wasm 固有の制限ではない）。
//! Unit の `console.log`（Issue #961。`&Unit` の借用を含む）も、評価器・JS 出力と同じ `()` で実行できる。
//! UI／フルスタックでは言語規則上 `console.log` を実行できないため対象外（ライブラリ直呼びの防御的な拒否は `tests/wasm_ui_919.rs` で確認。Issue #963）。`String.trim`／`lines`（Issue #965）は Wasm でも実行でき、事例に含める。`Bytes` の操作（Issue #969）は Wasm でも実行でき、事例に含める。`List.map`／クロージャ（Issue #971）も Wasm でも実行でき、事例に含める。`List.min`／`max`／`find`／`max_by`／`min_by`／`sum`（Float）（Issue #975）も Wasm でも実行でき、事例に含める。`Option`／`Result` の `unwrap_or`／`map`／`ok_or`／`ok`／`map_err`（Issue #978）も Wasm でも実行でき、事例に含める。`Int` の回転・`ashr`（Issue #980）も Wasm でも実行でき、事例に含める。`ct_eq`・`Shared<Cell<T>>`（`T` は Int・Float・Bool・String。Issue #983）も Wasm でも実行でき、事例に含める。`Float.to_bits`／`from_bits` は JS 出力が未対応なので、`wasm_only_` の事例として評価器と Wasm だけで比べる（JS が生成を拒否することも確かめる）。まだ Wasm で未対応の操作を使う事例は含めない。
//!
//! 根拠にするのは実ブラウザで観測した結果だけ。Node.js の成功（`tests/wasm_boundary_925.rs` 等）はブラウザ対応の根拠にしない。
//! ブラウザの発見・起動・必須指定は `tests/js_browser_879.rs` と同じ（`SIGIL_BROWSER_*`、`SIGIL_REQUIRE_BROWSERS`。
//! 必須のエンジンが見つからなければ失敗する）。実測した版は `--nocapture` の User-Agent に記録する。

#![allow(clippy::type_complexity)]

use sigil::exec::{Arg, Options, RunError};
use sigil::shared_text::fmt_float;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");

// ---------------------------------------------------------------- 事例

struct CaseModule {
    tag: &'static str,
    src: &'static str,
    spec: &'static str,
    cases: Vec<Vec<Arg>>,
}

fn i(n: i64) -> Arg {
    Arg::Int(n)
}

/// 2 つ足すと `Int` が桁あふれする値（2^62）。
const B: i64 = 1 << 62;

/// Wasm の対応集合（未対応の操作を含まない）に合わせた共通事例。
fn case_modules() -> Vec<CaseModule> {
    vec![
        // 検査算術・ビット演算・ループ。停止: 桁あふれ（i64 最大）・ゼロ除算。
        CaseModule {
            tag: "arith",
            spec: "I",
            src: r#"
pub fn main(n: Int, k: Int) -> Int
  intent "検査算術・ビット演算・ループ"
  requires none
  ensures none
  effects none
{
  let mut s = 0;
  let mut i = 0;
  while i < 5 {
    s = s + i * n;
    i = i + 1;
  }
  let bits = (n << 3) | (k & 7) ^ ~n;
  return s / k + n % 3 + (bits >> 60) + (n >> 1);
}
"#,
            cases: vec![
                vec![i(10), i(3)],
                vec![i(-7), i(2)],
                vec![i(i64::MAX), i(1)],
                vec![i(5), i(0)],
            ],
        },
        // Float・String（char_count・parse_int）。NaN・負のゼロ・補助平面の文字・結合文字。失敗値: parse_int の Err。
        CaseModule {
            tag: "float_string",
            spec: "T(F,S,I)",
            src: r#"
pub fn main(x: Float, t: String) -> (Float, String, Int)
  intent "Float と String の操作"
  requires none
  ensures none
  effects none
{
  let parsed = match t.parse_int() {
    Ok(v) => v,
    Err(_) => -1,
  };
  let n = t.char_count();
  return (x * 2.0 + 0.5, t, n + parsed);
}
"#,
            cases: vec![
                vec![Arg::Float(1.5), Arg::Str("42".into())],
                vec![Arg::Float(-0.0), Arg::Str("héllo🌍e\u{301}".into())],
                vec![Arg::Float(f64::NAN), Arg::Str("+3".into())],
                vec![
                    Arg::Float(f64::INFINITY),
                    Arg::Str("-9223372036854775808".into()),
                ],
            ],
        },
        // 構造体・列挙型・Option／Result・match・?・集成値の比較・破棄。停止: requires 違反（during 付き）。
        CaseModule {
            tag: "aggregates",
            spec:
                "T(En('Shape',false,['Dot',[]],['Seg',[I]],['Box',[St('Pt',['x',I],['y',I])]]),B)",
            src: r#"
pub struct Probe {
  id: Int,
}

pub struct Pt {
  x: Int,
  y: Int,
}

pub enum Shape {
  Dot,
  Seg(Int),
  Box(Pt),
}

fn classify(n: Int) -> Result<Shape, String>
  intent "分類"
  requires n >= 0
  ensures none
  effects none
{
  if n == 0 {
    return Ok(Shape.Dot);
  }
  if n == 1 {
    return Err("one");
  }
  return Ok(Shape.Box(Pt { x: n, y: n * 2 }));
}

fn wrap(n: Int) -> Result<Shape, String>
  intent "? で伝播する"
  requires none
  ensures none
  effects none
{
  let s = classify(n)?;
  return Ok(s);
}

pub fn main(n: Int) -> (Shape, Bool)
  intent "集成値・match・?・比較"
  requires none
  ensures none
  effects none
{
  let probe = Probe { id: n };
  let mut shape = Shape.Dot;
  match wrap(n) {
    Ok(s) => { shape = s; }
    Err(_) => {
      shape = Shape.Seg(probe.id - 2);
    }
  }
  let same = shape == Shape.Dot;
  return (shape, same);
}
"#,
            cases: vec![vec![i(0)], vec![i(1)], vec![i(2)], vec![i(-1)]],
        },
        // List（new・push・sum・len）・Bytes（new・push・byte_len）。`List.map`・move クロージャは `list_map`、`Bytes` の他の操作は `bytes_ops`。
        CaseModule {
            tag: "list_bytes",
            spec: "L(I)",
            src: r#"
pub fn main(n: Int) -> List<Int>
  intent "List と Bytes"
  requires none
  ensures none
  effects none
{
  let mut xs = List.new();
  let mut i = 0;
  while i < n {
    xs.push(i * i + n);
    i = i + 1;
  }
  let mut b = Bytes.new();
  b.push(255);
  b.push(7);
  let total = xs.sum();
  let m = xs.len() + b.byte_len();
  xs.push(total + m);
  return xs;
}
"#,
            cases: vec![vec![i(0)], vec![i(4)], vec![i(-1)]],
        },
        // 契約（requires・ensures・result・old）・篩型変換・&mut 借用・破棄列。篩型変換の None（範囲外）。
        CaseModule {
            tag: "contracts",
            spec: "I",
            src: r#"
pub type Port = Int where 1 <= self && self <= 65535;

pub struct Probe {
  id: Int,
}

fn bump(n: &mut Int)
  intent "1 増やす"
  requires none
  ensures none
  effects none
{
  n = n + 1;
}

fn inc(x: Int) -> Int
  intent "old を使う契約"
  requires none
  ensures result == old(x) + 1
  effects none
{
  return x + 1;
}

fn checked(p: Port) -> Int
  intent "篩型を受ける"
  requires p > 0
  ensures result > 0
  effects none
{
  return p;
}

pub fn main(n: Int) -> Int
  intent "契約・篩型・借用・破棄"
  requires none
  ensures none
  effects none
{
  let probe = Probe { id: n };
  let mut m = probe.id;
  bump(&mut m);
  m = inc(m);
  match Port.check(m) {
    Some(p) => { return checked(p); }
    None => { return 0 - 1; }
  }
}
"#,
            cases: vec![vec![i(80)], vec![i(0)], vec![i(70000)]],
        },
        // 契約違反の停止（requires と ensures）。評価器と同じ種類・関数・行で止まること。
        CaseModule {
            tag: "stops",
            spec: "I",
            src: r#"
pub struct Probe {
  id: Int,
}

fn need_pos(n: Int) -> Int
  intent "requires で止まる"
  requires n > 0
  ensures none
  effects none
{
  return n;
}

fn bad_post(n: Int) -> Int
  intent "ensures で止まる"
  requires none
  ensures result > 100
  effects none
{
  return n;
}

pub fn main(n: Int, which: Int) -> Int
  intent "契約違反の停止と破棄"
  requires none
  ensures none
  effects none
{
  let probe = Probe { id: n };
  if which == 0 {
    return need_pos(n) + probe.id;
  }
  return bad_post(n) + probe.id;
}
"#,
            cases: vec![
                vec![i(5), i(0)],
                vec![i(-5), i(0)],
                vec![i(5), i(1)],
                vec![i(500), i(1)],
            ],
        },
        // 外部作用（`console.log`: Int・String・Bool）と破棄・停止の混在。出力の列が評価器・JS・Wasm で一致すること。
        // 停止例: i64 最大で `n + 1` の桁あふれ（出力と破棄の記録は停止の前までが残る）。
        CaseModule {
            tag: "console",
            spec: "I",
            src: r#"
pub struct Probe {
  id: Int,
}

pub fn main(n: Int, s: String, ok: Bool) -> Int
  intent "外部作用の出力"
  requires none
  ensures none
  effects console
{
  let probe = Probe { id: n };
  console.log(&probe.id);
  console.log(&s);
  console.log(&ok);
  console.log(&"fixed");
  return n + 1;
}
"#,
            cases: vec![
                vec![i(7), Arg::Str("hello".into()), Arg::Bool(true)],
                vec![
                    i(i64::MAX),
                    Arg::Str("héllo🌍\n行".into()),
                    Arg::Bool(false),
                ],
                vec![i(-3), Arg::Str("".into()), Arg::Bool(true)],
            ],
        },
        // 外部作用（`console.log`: Float）。Wasm の中だけで作る最短表記（NaN・inf・-inf・負のゼロ・非正規化数・最大値・
        // ちょうど半分になる桁・整数に見える値の `.0`・指数なしの長い表記）が、評価器・JS 出力と同じ文字列になること。
        // 停止例: i64 最大で `n + 1` の桁あふれ（出力と破棄の記録は停止の前までが残る）。
        CaseModule {
            tag: "console_float",
            spec: "I",
            src: r#"
pub struct Probe {
  id: Int,
  w: Float,
}

pub struct Series {
  vals: List<Float>,
}

pub fn main(x: Float, y: Float, n: Int) -> Int
  intent "Float の出力"
  requires none
  ensures none
  effects console
{
  let probe = Probe { id: n, w: x };
  let mut xs = List.new();
  xs.push(x);
  xs.push(y);
  let series = Series { vals: xs };
  console.log(&x);
  console.log(&y);
  let sum = x + y;
  console.log(&sum);
  let third = x / 3.0;
  console.log(&third);
  let big = x * 1000000.0;
  console.log(&big);
  console.log(&probe.id);
  console.log(&probe.w);
  return n + 1;
}
"#,
            cases: vec![
                vec![Arg::Float(1.5), Arg::Float(0.1), i(3)],
                vec![Arg::Float(-0.0), Arg::Float(0.0), i(0)],
                vec![Arg::Float(f64::NAN), Arg::Float(f64::INFINITY), i(1)],
                vec![Arg::Float(f64::NEG_INFINITY), Arg::Float(-2.5e-10), i(-1)],
                vec![
                    Arg::Float(5e-324),
                    Arg::Float(2.2250738585072014e-308),
                    i(2),
                ],
                vec![Arg::Float(f64::MAX), Arg::Float(f64::MIN_POSITIVE), i(4)],
                vec![Arg::Float(1e21), Arg::Float(1e-7), i(5)],
                vec![Arg::Float(245010723912258.0 + 0.125), Arg::Float(0.3), i(6)],
                vec![
                    Arg::Float(2.9802322387695312e-8),
                    Arg::Float(9.999999999999998),
                    i(7),
                ],
                vec![
                    Arg::Float(9007199254740993.0),
                    Arg::Float(123456789.12345679),
                    i(8),
                ],
                vec![Arg::Float(0.1), Arg::Float(0.2), i(i64::MAX)],
            ],
        },
        // 外部作用（`console.log`: Unit）。評価器・JS 出力と同じ `()`。Unit の値は借用で渡す（`&Unit`）。Int・Float と混ぜた出力の列、
        // 停止例（i64 最大で `n + 1` の桁あふれ。出力と破棄の記録は停止の前までが残る）を含む。
        CaseModule {
            tag: "console_unit",
            spec: "I",
            src: r#"
pub struct Probe {
  id: Int,
}

fn noop(n: Int)
  intent "何もしない"
  requires none
  ensures none
  effects none
{
  return;
}

pub fn main(n: Int, x: Float) -> Int
  intent "Unit の出力"
  requires none
  ensures none
  effects console
{
  let probe = Probe { id: n };
  let u = noop(n);
  console.log(&u);
  console.log(&probe.id);
  console.log(&u);
  console.log(&x);
  return n + 1;
}
"#,
            cases: vec![
                vec![i(7), Arg::Float(1.5)],
                vec![i(0), Arg::Float(f64::NAN)],
                vec![i(-3), Arg::Float(-0.0)],
                vec![i(i64::MAX), Arg::Float(0.1)],
            ],
        },
        // `String.trim`／`String.lines`（Issue #965）。空白の判定は評価器の `char::is_whitespace`、行の分割は `\n` で分け、最後の空の行は
        // 落とし、行末の `\r` を 1 つ外す。境界: 空・空白のみ・改行のみ・末尾改行あり／なし・`\r\n`・`\r` だけ・Unicode 空白
        // （U+0085・U+00A0・U+1680・U+2000–200A・U+2028・U+2029・U+202F・U+205F・U+3000）・空白でない近傍（U+200B・U+FEFF・U+180E）・
        // 結合文字・絵文字。`List<String>` の破棄の列（`--trace-drops`）も比較する。
        CaseModule {
            tag: "str_trim_lines",
            spec: "T(S,L(S),I)",
            src: r#"
pub fn main(t: String, k: Int) -> (String, List<String>, Int)
  intent "String.trim と String.lines"
  requires none
  ensures none
  effects none
{
  let tr = t.trim();
  let ls = t.lines();
  let n = ls.len() * 1000 + tr.char_count();
  if k == 1 {
    return (tr, ls, n + 7 / (k - 1));
  }
  return (tr, ls, n);
}
"#,
            cases: vec![
                vec![Arg::Str("".into()), i(0)],
                vec![Arg::Str("   ".into()), i(0)],
                vec![Arg::Str("\n".into()), i(0)],
                vec![Arg::Str("\n\n\n".into()), i(0)],
                vec![Arg::Str("\r".into()), i(0)],
                vec![Arg::Str("\r\n".into()), i(0)],
                vec![Arg::Str("a".into()), i(0)],
                vec![Arg::Str("  a b  ".into()), i(0)],
                vec![Arg::Str("a\nb".into()), i(0)],
                vec![Arg::Str("a\nb\n".into()), i(0)],
                vec![Arg::Str("a\n\nb\n\n".into()), i(0)],
                vec![Arg::Str("a\r\nb\r\n".into()), i(0)],
                vec![Arg::Str("a\r\r\nb\r".into()), i(0)],
                vec![Arg::Str("\t\u{b}\u{c} x \n\r ".into()), i(0)],
                vec![
                    Arg::Str(
                        "\u{85}\u{a0}\u{1680}\u{2000}\u{2005}\u{200a}\u{2028}\u{2029}\u{202f}\u{205f}\u{3000}héllo🌍e\u{301}\u{3000}\u{205f}\u{202f}\u{2029}\u{2028}\u{200a}\u{2000}\u{1680}\u{a0}\u{85}"
                            .into(),
                    ),
                    i(0),
                ],
                vec![Arg::Str("\u{a0}x\u{200b}\u{a0}".into()), i(0)],
                vec![Arg::Str(" y\u{feff}z \u{feff}".into()), i(0)],
                vec![Arg::Str("z\u{180e}".into()), i(0)],
                vec![Arg::Str("\u{2001}\u{2002}".into()), i(0)],
                vec![Arg::Str("行1\n 行2 \r\n🌍\u{3000}\n".into()), i(0)],
                // 停止（ゼロ除算）の直前に `List<String>` が生きている。破棄の列が一致する。
                vec![Arg::Str(" a\nb \n".into()), i(1)],
            ],
        },
        // 先頭が U+FEFF（BOM と同じ符号位置）の文字列（Issue #967）。入口の引数・戻り値・`console.log`・`List<String>` を境界で往復しても、
        // 先頭の U+FEFF を失わない（評価器・JS 出力と一致）。U+FEFF は空白ではないので `trim` でも残る。
        CaseModule {
            tag: "feff_boundary",
            spec: "T(S,L(S),I)",
            src: r#"
pub fn main(t: String, k: Int) -> (String, List<String>, Int)
  intent "先頭が U+FEFF の文字列の往復"
  requires none
  ensures none
  effects console
{
  console.log(&t);
  let tr = t.trim();
  console.log(&tr);
  let ls = t.lines();
  return (t, ls, tr.char_count() + k);
}
"#,
            cases: vec![
                vec![Arg::Str("\u{feff}".into()), i(0)],
                vec![Arg::Str("\u{feff}abc".into()), i(1)],
                vec![Arg::Str("\u{feff}\u{feff}x\n\u{feff}y\r\n".into()), i(2)],
                vec![Arg::Str(" \u{feff} y \u{feff}".into()), i(3)],
                vec![Arg::Str("\u{feff}héllo🌍".into()), i(4)],
                vec![Arg::Str("a\u{feff}".into()), i(5)],
                vec![Arg::Str("\u{feff}".into()), i(i64::MAX)],
            ],
        },
        // `Bytes` の操作（Issue #969）: `String.as_bytes`・`push_u16_be`／`u32_be`／`u64_be`／`u32_le`・`set`・`slice`・`concat`・`extend`・
        // `from_list`・`with_capacity`・`read_u32_be`・`to_string_utf8`。境界（空・端・範囲外・負・`Int` の端）、失敗の文言、
        // 停止（`k + 1` の桁あふれ）の直前に `Bytes` が生きている場合の破棄の列を含む。
        CaseModule {
            tag: "bytes_ops",
            spec: "T(Y,Y,S,I)",
            src: r#"
pub fn main(t: String, n: Int, k: Int) -> (Bytes, Bytes, String, Int)
  intent "Bytes の操作"
  requires none
  ensures none
  effects none
{
  let mut b = t.as_bytes();
  b.push_u16_be(n);
  b.push_u32_be(n);
  b.push_u64_be(n);
  b.push_u32_le(n);
  let mut msg = "";
  let mut tag = 0;
  match b.set(k, n) {
    Ok(u) => {
      tag = tag + 1;
    }
    Err(e) => {
      msg = e;
    }
  }
  let mut sl = Bytes.with_capacity(4);
  match b.slice(k, n) {
    Ok(x) => {
      sl = x;
      tag = tag + 2;
    }
    Err(e) => {
      msg = e;
    }
  }
  let mut xs = List.new();
  xs.push(k);
  xs.push(n);
  match Bytes.from_list(&xs) {
    Ok(x) => {
      sl.extend(&x);
      tag = tag + 4;
    }
    Err(e) => {
      msg = e;
    }
  }
  match b.read_u32_be(k) {
    Some(x) => {
      tag = tag + 8 + x;
    }
    None => {}
  }
  let c = b.concat(&sl);
  match c.to_string_utf8() {
    Ok(s) => {
      msg = s;
    }
    Err(e) => {
      msg = e;
    }
  }
  return (c, sl, msg, tag + k + 1);
}
"#,
            cases: vec![
                vec![Arg::Str("".into()), i(0), i(0)],
                vec![Arg::Str("abc".into()), i(65), i(1)],
                vec![Arg::Str("héllo🌍".into()), i(0x1234_5678_9abc), i(3)],
                vec![Arg::Str("x".into()), i(-1), i(0)],
                vec![Arg::Str("x".into()), i(255), i(-1)],
                vec![Arg::Str("x".into()), i(256), i(2)],
                vec![Arg::Str("abcdefghijklmnopqrstuvwxyz".into()), i(0xC3), i(20)],
                vec![Arg::Str("abc".into()), i(i64::MAX), i(4)],
                vec![Arg::Str("abc".into()), i(i64::MIN), i(30)],
                vec![Arg::Str("é".into()), i(0), i(100)],
                // 停止（`k + 1` の桁あふれ）。`Bytes` が生きたまま停止し、破棄の列が一致する。
                vec![Arg::Str("abc".into()), i(7), i(i64::MAX)],
            ],
        },
        // `Bytes.to_string_utf8` の成功と失敗の文言（Rust の `from_utf8` と同じ。途中で切れた・不正な列の長さ 1〜3・有効な範囲の終わりの位置）。
        CaseModule {
            tag: "bytes_utf8",
            spec: "T(S,I)",
            src: r#"
pub fn main(a: Int, b: Int, c: Int, d: Int) -> (String, Int)
  intent "to_string_utf8"
  requires none
  ensures none
  effects none
{
  let mut x = Bytes.new();
  if a >= 0 {
    x.push(a);
  }
  if b >= 0 {
    x.push(b);
  }
  if c >= 0 {
    x.push(c);
  }
  if d >= 0 {
    x.push(d);
  }
  let mut m = "";
  match x.to_string_utf8() {
    Ok(s) => {
      m = s;
    }
    Err(e) => {
      m = e;
    }
  }
  return (m, x.byte_len());
}
"#,
            cases: vec![
                vec![i(-1), i(-1), i(-1), i(-1)],
                vec![i(0x61), i(0x62), i(-1), i(-1)],
                vec![i(0xC3), i(0xA9), i(-1), i(-1)],
                vec![i(0xE2), i(0x82), i(0xAC), i(-1)],
                vec![i(0xF0), i(0x9F), i(0x98), i(0x80)],
                vec![i(0xC3), i(-1), i(-1), i(-1)],
                vec![i(0xE2), i(0x82), i(-1), i(-1)],
                vec![i(0xE2), i(-1), i(-1), i(-1)],
                vec![i(0xF0), i(0x9F), i(0x98), i(-1)],
                vec![i(0xF0), i(0x9F), i(-1), i(-1)],
                vec![i(0xF0), i(-1), i(-1), i(-1)],
                vec![i(0xFF), i(-1), i(-1), i(-1)],
                vec![i(0x80), i(-1), i(-1), i(-1)],
                vec![i(0xC0), i(0xAF), i(-1), i(-1)],
                vec![i(0xC1), i(0xBF), i(-1), i(-1)],
                vec![i(0xC3), i(0x28), i(-1), i(-1)],
                vec![i(0xE0), i(0x80), i(0x80), i(-1)],
                vec![i(0xE0), i(0xA0), i(0x28), i(-1)],
                vec![i(0xED), i(0xA0), i(0x80), i(-1)],
                vec![i(0xED), i(0x9F), i(0xBF), i(-1)],
                vec![i(0xEE), i(0x80), i(0x80), i(-1)],
                vec![i(0xE2), i(0x82), i(0x28), i(-1)],
                vec![i(0xF0), i(0x80), i(0x80), i(0x80)],
                vec![i(0xF0), i(0x90), i(0x80), i(0x28)],
                vec![i(0xF4), i(0x90), i(0x80), i(0x80)],
                vec![i(0xF4), i(0x8F), i(0xBF), i(0xBF)],
                vec![i(0xF5), i(0x80), i(0x80), i(0x80)],
                vec![i(0x61), i(0xC3), i(0x28), i(-1)],
                vec![i(0x61), i(0x62), i(0xE2), i(0x82)],
                vec![i(0x61), i(0x62), i(0x63), i(0xF0)],
                vec![i(0x61), i(0xFE), i(-1), i(-1)],
            ],
        },
        // `List.map`／クロージャ（Issue #971）: 捕捉あり（`Int`・構造体・`String`）・捕捉なし・名前つきの関数・`String` を返す関数の
        // 結果、空の一覧。停止（関数の中の桁あふれ）は、結果の列の途中・捕捉した構造体の破棄の列とともに一致する。
        CaseModule {
            tag: "list_map",
            spec: "T(L(I),L(I),L(I),L(S),I)",
            src: r#"
pub struct Probe {
  id: Int,
}

fn double(v: Int) -> Int
  intent "2 倍"
  requires none
  ensures none
  effects none
{
  return v * 2;
}

pub fn main(n: Int, k: Int, t: String) -> (List<Int>, List<Int>, List<Int>, List<String>, Int)
  intent "List.map とクロージャ"
  requires none
  ensures none
  effects none
{
  let mut xs = List.new();
  let mut i = 0;
  while i < n {
    xs.push(i * k);
    i = i + 1;
  }
  let p = Probe { id: n };
  let a = xs.map(move |v| v + p.id + t.char_count());
  let b = xs.map(move |v| v + 1);
  let c = xs.map(double);
  let d = xs.map(move |v| "s");
  let total = a.len() + b.len();
  return (a, b, c, d, total);
}
"#,
            cases: vec![
                vec![i(0), i(1), Arg::Str("".into())],
                vec![i(4), i(3), Arg::Str("héllo".into())],
                vec![i(5), i(-2), Arg::Str("x".into())],
                // 関数 `double` の中の桁あふれ（先に作った 2 つの一覧が生きている）。
                vec![i(2), i(1 << 62), Arg::Str("ab".into())],
                // 捕捉した構造体と `String` を持つクロージャの中の桁あふれ。
                vec![i(2), i(i64::MAX), Arg::Str("ab".into())],
            ],
        },
        // `List.min`／`max`／`find`／`max_by`／`min_by`／`sum`（Float）（Issue #975）: 空・複数要素・`String` 要素・捕捉あり／なし・名前つきの関数。
        CaseModule {
            tag: "list_agg",
            spec: "T(I,I,I,I,I,I,F,F,S,S)",
            src: r#"
pub struct Probe {
  id: Int,
}

fn weight(v: &Int) -> Int
  intent "重み"
  requires none
  ensures none
  effects none
{
  return 10 - v;
}

pub fn main(n: Int, k: Int, t: String) -> (Int, Int, Int, Int, Int, Int, Float, Float, String, String)
  intent "List の集計"
  requires none
  ensures none
  effects none
{
  let mut xs = List.new();
  let mut flo = List.new();
  let mut words = List.new();
  let mut i = 0;
  while i < n {
    xs.push((i * 7 + k) % 5 - 2);
    flo.push(to_float(i) * 0.5 - 0.25);
    words.push(t.clone());
    words.push("m");
    i = i + 1;
  }
  let p = Probe { id: k };
  let q = Probe { id: k + 1 };
  let mut lo = 0;
  let mut hi = 0;
  if n > 0 {
    lo = xs.min();
    hi = xs.max();
  }
  let mut found = 0 - 1;
  match xs.find(move |v| v > p.id) {
    Some(v) => { found = v; }
    None => { found = 100; }
  }
  let mut heavy = 0 - 1;
  match xs.max_by(weight) {
    Some(v) => { heavy = v; }
    None => { heavy = 100; }
  }
  let mut light = 0 - 1;
  match xs.min_by(move |v| v + q.id) {
    Some(v) => { light = v; }
    None => { light = 100; }
  }
  let total = flo.sum();
  let mut wm = "";
  let mut wx = "";
  if n > 0 {
    wm = words.min().clone();
    wx = words.max().clone();
  }
  return (lo, hi, found, heavy, light, xs.len(), total, total * 2.0, wm, wx);
}
"#,
            cases: vec![
                vec![i(5), i(1), Arg::Str("abc".into())],
                vec![i(0), i(0), Arg::Str("x".into())],
                vec![i(3), i(4), Arg::Str("zz".into())],
                vec![i(7), i(-3), Arg::Str("héllo🌍".into())],
            ],
        },
        // 鍵つきの `max_by`／`min_by`（`String`・`Float`（NaN を含む）の鍵）、`-0.0` の `sum`、空の一覧の `min`／`max`（`StdRequiresViolated`）。
        CaseModule {
            tag: "list_agg_key",
            spec: "T(I,I,S,F,I,F,F)",
            src: r#"
pub struct Probe {
  id: Int,
}

pub fn main(n: Int, m: Int, t: String) -> (Int, Int, String, Float, Int, Float, Float)
  intent "鍵つきの集計と空の一覧"
  requires none
  ensures none
  effects none
{
  let mut xs = List.new();
  let mut i = 0;
  while i < n {
    xs.push(i * 3 - 4);
    i = i + 1;
  }
  let mut ws = List.new();
  ws.push(t.clone());
  ws.push("b");
  ws.push("");
  let zero = to_float(n - n);
  let nan = zero / zero;
  let mut flo = List.new();
  flo.push(to_float(m));
  flo.push(nan);
  flo.push(to_float(m) - 1.0);
  let neg = zero * (0.0 - 1.0);
  let mut only = List.new();
  only.push(neg);
  let mut pick = 0 - 1;
  match xs.max_by(move |v| v * v) {
    Some(v) => { pick = v; }
    None => { pick = 99; }
  }
  let mut wk = "";
  match ws.max_by(move |w| w.clone()) {
    Some(w) => { wk = w.clone(); }
    None => { wk = "none"; }
  }
  let mut fk = 0.0;
  match flo.min_by(move |f| f) {
    Some(f) => { fk = f; }
    None => { fk = 0.5; }
  }
  let mut fm = 0.0;
  match flo.max_by(move |f| f + 1.0) {
    Some(f) => { fm = f; }
    None => { fm = 0.5; }
  }
  let mut bad = 0;
  if m == 0 {
    bad = xs.min();
  } else {
    if m == 1 {
      bad = xs.max();
    }
  }
  return (pick, bad, wk, fk, ws.len(), only.sum(), fm);
}
"#,
            cases: vec![
                vec![i(4), i(2), Arg::Str("abc".into())],
                vec![i(0), i(2), Arg::Str("x".into())],
                vec![i(3), i(0), Arg::Str("q".into())],
                vec![i(2), i(5), Arg::Str("zz".into())],
                vec![i(0), i(0), Arg::Str("x".into())],
                vec![i(0), i(1), Arg::Str("x".into())],
            ],
        },
        // 関数の中の停止（桁あふれ）。捕捉した構造体・`String` の鍵・鍵の置き場の破棄の列も評価器と一致する。
        CaseModule {
            tag: "list_agg_stop",
            spec: "T(I,I,I,I,S)",
            src: r#"
pub struct Probe {
  id: Int,
}

fn shift(v: &Int) -> Int
  intent "桁あふれしうる関数"
  requires none
  ensures none
  effects none
{
  return v + 4611686018427387904;
}

pub fn main(n: Int, k: Int, j: Int, t: String) -> (Int, Int, Int, Int, String)
  intent "クロージャの中の停止"
  requires none
  ensures none
  effects none
{
  let mut xs = List.new();
  let mut i = 0;
  while i < n {
    xs.push(i * j);
    i = i + 1;
  }
  let mut ws = List.new();
  ws.push("");
  ws.push(t.clone());
  ws.push("bb");
  let p = Probe { id: k };
  let q = Probe { id: k };
  let r = Probe { id: k };
  let mut a = 0 - 1;
  match xs.find(move |v| v - p.id > 3) {
    Some(v) => { a = v; }
    None => { a = 100; }
  }
  let mut b = 0 - 1;
  match xs.max_by(shift) {
    Some(v) => { b = v; }
    None => { b = 100; }
  }
  let mut c = 0 - 1;
  match xs.min_by(move |v| v - q.id) {
    Some(v) => { c = v; }
    None => { c = 100; }
  }
  let mut d = 0 - 1;
  let s = t.clone();
  match ws.max_by(move |w| { let z = w.char_count() + r.id; return w.clone(); }) {
    Some(w) => { d = w.char_count(); }
    None => { d = 100; }
  }
  return (a, b, c, d, s);
}
"#,
            cases: vec![
                vec![i(3), i(0), i(1), Arg::Str("abc".into())],
                vec![i(0), i(0), i(1), Arg::Str("x".into())],
                vec![i(3), i(i64::MAX), i(1), Arg::Str("q".into())],
                vec![i(3), i(i64::MIN), i(1), Arg::Str("q".into())],
                vec![i(3), i(-i64::MAX), i(1), Arg::Str("q".into())],
                vec![i(3), i(5), i(1 << 61), Arg::Str("q".into())],
                vec![i(2), i(1), i(4), Arg::Str("zz".into())],
            ],
        },
        // `List.sum`（Int）の桁あふれ（Issue #974）: 停止の種類は評価器・JS と同じ `Overflow`（呼び出しの地点の `StackExhausted` ではない）。
        // `main` の中で直接呼ぶ場合、別の関数の中、契約（`requires`）の式の中（`during`）を比べる。
        CaseModule {
            tag: "list_sum_overflow",
            spec: "T(I,I,I)",
            src: r#"
fn total(n: Int, k: Int) -> Int
  intent "i*k の和"
  requires none
  ensures none
  effects none
{
  let mut xs = List.new();
  let mut i = 0;
  while i < n {
    xs.push(i * k);
    i = i + 1;
  }
  return xs.sum();
}

fn guarded(n: Int, k: Int) -> Int
  intent "契約の中の和"
  requires total(n, k) >= 0
  ensures none
  effects none
{
  return n;
}

pub fn main(n: Int, k: Int, m: Int) -> (Int, Int, Int)
  intent "List.sum（Int）の桁あふれ"
  requires none
  ensures none
  effects none
{
  let mut xs = List.new();
  let mut i = 0;
  while i < n {
    xs.push(i * k);
    i = i + 1;
  }
  let direct = xs.sum();
  let mut other = 0;
  if m == 1 {
    other = total(n, k + k);
  }
  if m == 2 {
    other = guarded(n, k + k);
  }
  return (direct, other, n);
}
"#,
            cases: vec![
                vec![i(4), i(2_000_000_000_000_000_000), i(0)],
                vec![i(3), i(1_600_000_000_000_000_000), i(0)],
                vec![i(3), i(1_600_000_000_000_000_000), i(1)],
                vec![i(3), i(1_600_000_000_000_000_000), i(2)],
                vec![i(3), i(5), i(2)],
                vec![i(0), i(0), i(1)],
            ],
        },
        // 同じ行に `List.sum`（Int）と `List.min`／`max` がある場合（呼び出しの停止地点を共有する）: 桁あふれは `Overflow`、空の一覧は
        // `StdRequiresViolated` のまま、どちらの順序でも評価器・JS と種類が一致する。
        CaseModule {
            tag: "list_sum_min_same_line",
            spec: "I",
            src: r#"
pub fn main(a: Int, e: Int, m: Int) -> Int
  intent "同じ行の sum と min／max"
  requires none
  ensures none
  effects none
{
  let mut xs = List.new();
  xs.push(a);
  xs.push(a);
  let mut ys = List.new();
  if e == 1 {
    ys.push(3);
    ys.push(4);
  }
  if m == 0 { return xs.sum() + ys.min(); }
  if m == 1 { return ys.min() + xs.sum(); }
  if m == 2 { return xs.sum() + ys.max(); }
  return ys.max() + xs.sum();
}
"#,
            cases: vec![
                vec![i(1), i(1), i(0)],
                vec![i(B), i(1), i(0)],
                vec![i(1), i(0), i(0)],
                vec![i(B), i(0), i(0)],
                vec![i(B), i(1), i(1)],
                vec![i(1), i(0), i(1)],
                vec![i(B), i(0), i(1)],
                vec![i(B), i(1), i(2)],
                vec![i(1), i(0), i(2)],
                vec![i(B), i(0), i(3)],
                vec![i(1), i(0), i(3)],
            ],
        },
        // `Option`／`Result` の `unwrap_or`／`map`／`ok_or`／`ok`／`map_err`（Issue #978）: `Some`／`None`・`Ok`／`Err`、`String` の中身、
        // 捕捉あり・なし・名前つきの関数、捕捉した構造体の破棄の列。
        CaseModule {
            tag: "opt_res",
            spec: "T(I,I,I,I,S,S,I,I,I,I)",
            src: r#"
pub struct Probe {
  id: Int,
}

fn twice(v: Int) -> Int
  intent "2 倍"
  requires none
  ensures none
  effects none
{
  return v * 2;
}

fn width(s: String) -> Int
  intent "文字数"
  requires none
  ensures none
  effects none
{
  return s.char_count();
}

pub fn main(n: Int, k: Int, t: String) -> (Int, Int, Int, Int, String, String, Int, Int, Int, Int)
  intent "Option／Result の unwrap_or・map・ok_or・ok・map_err"
  requires none
  ensures none
  effects none
{
  let n1 = None;
  let n2 = None;
  let n3 = None;
  let a = Some(n).unwrap_or(k);
  let b = n1.unwrap_or(k);
  let p = Probe { id: k };
  let q = Probe { id: n };
  let c = Some(n).map(move |v| v + p.id).unwrap_or(0 - 1);
  let d = n2.map(move |v| v + q.id).unwrap_or(0 - 2);
  let so = Some(t.clone());
  let sn = None;
  let e = so.unwrap_or("dflt");
  let f = sn.unwrap_or(t.clone());
  let parsed = t.parse_int();
  let g = parsed.unwrap_or(0 - 1);
  let h = t.parse_int().map(twice).unwrap_or(0 - 3);
  let i = t.parse_int().map_err(|x| 7).unwrap_or(0 - 4);
  let j = Some(n).ok_or(t.clone()).map(twice).unwrap_or(0 - 5);
  let l = n3.ok_or(t.clone()).map_err(width).ok().unwrap_or(0 - 6);
  return (a + b, c, d, g, e, f, h, i, j, l);
}
"#,
            cases: vec![
                vec![i(3), i(4), Arg::Str("12".into())],
                vec![i(0), i(9), Arg::Str("abc".into())],
                vec![i(5), i(1), Arg::Str("héllo".into())],
                // クロージャ（捕捉した構造体を持つ）の中の桁あふれ。
                vec![i(i64::MAX), i(i64::MAX), Arg::Str("5".into())],
            ],
        },
        // 構造体の中身（既定値・`Err` の中身の破棄）と、`map`／`map_err` の関数の中の停止（捕捉した構造体・名前つきの関数）。
        CaseModule {
            tag: "opt_res_heap_stop",
            spec: "T(I,I,I,S,I)",
            src: r#"
pub struct Probe {
  id: Int,
}

fn shift(v: Int) -> Int
  intent "桁あふれしうる"
  requires none
  ensures none
  effects none
{
  return v + 4611686018427387904;
}

fn boxed(v: Int) -> Probe
  intent "構造体を返す"
  requires none
  ensures none
  effects none
{
  return Probe { id: v };
}

pub fn main(n: Int, k: Int, m: Int, t: String) -> (Int, Int, Int, String, Int)
  intent "構造体の中身・クロージャの中の停止"
  requires none
  ensures none
  effects none
{
  let p1 = Probe { id: n };
  let p2 = Probe { id: k };
  let a = Some(p1).unwrap_or(p2).id;
  let q1 = Probe { id: n + 1 };
  let q2 = Probe { id: k + 1 };
  let none_p = None;
  let b = none_p.unwrap_or(q1).id + q2.id;
  let r1: Result<Probe, String> = Err(t.clone());
  let c = r1.ok().map(|p| p.id).unwrap_or(0 - 1);
  let r2 = Err(Probe { id: k });
  let d = r2.ok().unwrap_or(0 - 2);
  let r3 = Err(Probe { id: n });
  let e = r3.map_err(|p| p.id + 1).unwrap_or(0 - 3);
  let mut s = "x";
  let g: Result<Int, String> = Ok(n);
  match g.map(boxed).map(|p| p.id) {
    Ok(v) => { s = "ok"; }
    Err(z) => { s = "err"; }
  }
  let mut last = 0 - 1;
  if m == 1 {
    let guard = Probe { id: m };
    last = Some(n).map(move |v| v + k + guard.id).unwrap_or(0);
  }
  if m == 2 {
    last = Some(n).map(shift).map(shift).unwrap_or(0);
  }
  if m == 3 {
    let guard = Probe { id: m };
    let ok: Result<Int, String> = Ok(n);
    last = ok.map(move |v| v + k + guard.id).unwrap_or(0);
  }
  if m == 4 {
    let guard = Probe { id: m };
    let er = Err(n);
    last = er.map_err(move |v| v + k + guard.id).unwrap_or(0);
  }
  return (a, b, c + d + e, s, last);
}
"#,
            cases: vec![
                vec![i(3), i(4), i(0), Arg::Str("abc".into())],
                vec![i(3), i(i64::MAX - 1), i(1), Arg::Str("q".into())],
                vec![i(3), i(5), i(2), Arg::Str("q".into())],
                vec![i(3), i(i64::MAX - 1), i(3), Arg::Str("q".into())],
                vec![i(3), i(i64::MAX - 1), i(4), Arg::Str("q".into())],
                vec![i(2), i(1), i(0), Arg::Str("zz".into())],
            ],
        },
        // `List.map` の要素が `String`（複製して渡し、関数が受け取って返す）。`List<List<Int>>` の要素も複製して渡す。
        CaseModule {
            tag: "list_map_heap",
            spec: "T(L(I),L(S),L(I),I)",
            src: r#"
pub fn main(t: String, n: Int) -> (List<Int>, List<String>, List<Int>, Int)
  intent "要素が String・List の List.map"
  requires none
  ensures none
  effects none
{
  let mut xs = List.new();
  xs.push(t.clone());
  xs.push("ab");
  xs.push("");
  let lens = xs.map(move |s| s.char_count());
  let same = xs.map(move |s| s);
  let mut rows = List.new();
  let mut row = List.new();
  row.push(n);
  row.push(n + 1);
  rows.push(row);
  rows.push(List.new());
  let sums = rows.map(move |r| r.len() + n);
  let total = lens.len() + same.len();
  return (lens, same, sums, total);
}
"#,
            cases: vec![
                vec![Arg::Str("héllo🌍".into()), i(3)],
                vec![Arg::Str("".into()), i(i64::MAX - 1)],
                vec![Arg::Str("ab".into()), i(i64::MAX - 2)],
                // `r.len() + n` の桁あふれ（`map` の中の停止。結果の列の途中）。
                vec![Arg::Str("x".into()), i(i64::MAX)],
            ],
        },
        // `Int` の回転（幅 32／64・量の下位ビット・負の量）と `ashr`（境界）。JS・Wasm・評価器で一致（Issue #980）。
        CaseModule {
            tag: "int_bits",
            spec: "T(I,I,I,I)",
            src: r#"
pub fn main(x: Int, n: Int, w: Int) -> (Int, Int, Int, Int)
  intent "rotl・rotr・rotr32・ashr"
  requires none
  ensures none
  effects none
{
  return (x.rotl(n, w), x.rotr(n, w), x.rotr32(n), x.ashr(n & 63));
}
"#,
            cases: vec![
                vec![i(0), i(0), i(32)],
                vec![i(1), i(1), i(32)],
                vec![i(1), i(31), i(32)],
                vec![i(1), i(32), i(32)],
                vec![i(1), i(33), i(32)],
                vec![i(1), i(-1), i(32)],
                vec![i(1), i(-33), i(32)],
                vec![i(-1), i(5), i(32)],
                vec![i(4294967295), i(4), i(32)],
                vec![i(2147483648), i(1), i(32)],
                vec![i(4294967297), i(1), i(32)],
                vec![i(1), i(1), i(64)],
                vec![i(1), i(63), i(64)],
                vec![i(1), i(64), i(64)],
                vec![i(1), i(65), i(64)],
                vec![i(1), i(-1), i(64)],
                vec![i(-1), i(17), i(64)],
                vec![i(i64::MIN), i(1), i(64)],
                vec![i(i64::MAX), i(1), i(64)],
                vec![i(i64::MIN), i(-1), i(64)],
                vec![i(i64::MAX), i(i64::MAX), i(64)],
                vec![i(i64::MIN), i(i64::MIN), i(64)],
                vec![i(15302363380911), i(13), i(64)],
                vec![i(15302363380911), i(13), i(0)],
                vec![i(15302363380911), i(13), i(31)],
                vec![i(15302363380911), i(13), i(33)],
                vec![i(15302363380911), i(13), i(-32)],
                vec![i(-2), i(63), i(64)],
                vec![i(305419896), i(36), i(32)],
                vec![i(-305419896), i(36), i(32)],
            ],
        },
        // `Int.ashr` の量が 0..64 の外なら算術停止（Overflow）。Wasm でも評価器と同じ停止の種類・行。
        CaseModule {
            tag: "int_ashr_range",
            spec: "I",
            src: r#"
pub fn main(x: Int, n: Int) -> Int
  intent "ashr（量の範囲外は停止）"
  requires none
  ensures none
  effects none
{
  return x.ashr(n);
}
"#,
            cases: vec![
                vec![i(0), i(0)],
                vec![i(1), i(0)],
                vec![i(-1), i(1)],
                vec![i(-1), i(63)],
                vec![i(i64::MIN), i(63)],
                vec![i(i64::MIN), i(1)],
                vec![i(i64::MAX), i(62)],
                vec![i(15302363380911), i(13)],
                vec![i(-8), i(2)],
                vec![i(5), i(64)],
                vec![i(5), i(-1)],
                vec![i(-5), i(65)],
                vec![i(7), i(0)],
            ],
        },
        // `Float.to_bits`／`from_bits`（ADR 0025 補足 C-3）。JS 出力は未対応なので、評価器と Wasm だけで比べる
        // （NaN・±inf・-0.0・非正規化数・最大／最小・符号ビットを含む）。
        CaseModule {
            tag: "wasm_only_float_bits",
            spec: "T(I,F,I)",
            src: r#"
pub fn main(x: Float, b: Int) -> (Int, Float, Int)
  intent "Float のビット列変換"
  requires none
  ensures none
  effects none
{
  let from = Float.from_bits(b);
  return (Float.to_bits(x), from, Float.to_bits(from));
}
"#,
            cases: vec![
                vec![Arg::Float(1.5), i(0x3ff8000000000000)],
                vec![Arg::Float(-0.0), i(0)],
                vec![Arg::Float(0.0), i(i64::MIN)],
                vec![Arg::Float(f64::INFINITY), i(0x7ff0000000000000)],
                vec![Arg::Float(f64::NEG_INFINITY), i(0xfff0000000000000u64 as i64)],
                vec![Arg::Float(f64::NAN), i(0x7ff8000000000000)],
                vec![Arg::Float(f64::MIN_POSITIVE), i(1)],
                vec![Arg::Float(5e-324), i(0x000fffffffffffff)],
                vec![Arg::Float(f64::MAX), i(0x7fefffffffffffff)],
                vec![Arg::Float(f64::MIN), i(-1)],
                vec![Arg::Float(0.1), i(0x7ff0000000000001)],
                vec![Arg::Float(-123.456), i(0x4000000000000000)],
            ],
        },
        // `ct_eq`（Bytes の定数時間比較。長さ違いは false、同じ長さは全バイトを見る）。JS・Wasm・評価器で一致（Issue #983）。
        CaseModule {
            tag: "ct_eq",
            spec: "T(B,B,B,B)",
            src: r#"
pub fn main(a: String, b: String) -> (Bool, Bool, Bool, Bool)
  intent "ct_eq"
  requires none
  ensures none
  effects none
{
  let x = a.as_bytes();
  let y = b.as_bytes();
  let z = a.as_bytes();
  let e = ct_eq(&x, &y);
  let f = ct_eq(&y, &x);
  let s = ct_eq(&x, &z);
  let t = ct_eq(&y, &y);
  return (e, f, s, t);
}
"#,
            cases: vec![
                vec![Arg::Str("abc".into()), Arg::Str("abc".into())],
                vec![Arg::Str("abc".into()), Arg::Str("abd".into())],
                vec![Arg::Str("abc".into()), Arg::Str("xbc".into())],
                vec![Arg::Str("abc".into()), Arg::Str("ab".into())],
                vec![Arg::Str("ab".into()), Arg::Str("abc".into())],
                vec![Arg::Str("".into()), Arg::Str("".into())],
                vec![Arg::Str("".into()), Arg::Str("a".into())],
                vec![Arg::Str("héllo🌍".into()), Arg::Str("héllo🌍".into())],
                vec![Arg::Str("héllo🌍".into()), Arg::Str("héllo🌎".into())],
                vec![Arg::Str("a\u{0}b".into()), Arg::Str("a\u{0}c".into())],
            ],
        },
        // `Shared<Cell<T>>`・`Cell<T>`・`Shared<T>`（`T` は Int・Float・Bool・String）: `new`・`get`・`set`・`clone`。`Shared` の複製は同じ実体を指し（片方の `set` がもう片方の
        // `get` に見える）、最後の持ち主の破棄で中身（`String`）を解放する。`Cell` の複製は独立した別の入れ物。借用で渡した先の `set`、桁あふれの停止（持ち主が複数のまま cleanup）を含む（Issue #983）。
        CaseModule {
            tag: "shared_cell",
            spec: "T(I,I,F,B,B,I)",
            src: r#"
fn make(n: Int) -> Shared<Cell<Int>>
  intent "作る"
  requires none
  ensures none
  effects none
{
  return Shared.new(Cell.new(n));
}

fn bump(c: &Shared<Cell<Int>>) -> Int
  intent "足す"
  requires none
  ensures none
  effects state
{
  c.set(c.get() + 1);
  return c.get();
}

pub fn main(n: Int, s: String, f: Float, b: Bool) -> (Int, Int, Float, Bool, Bool, Int)
  intent "Shared と Cell"
  requires none
  ensures none
  effects state
{
  let c = make(n);
  let d = c.clone();
  d.set(c.get() + 1);
  let t = Shared.new(Cell.new(s));
  t.set("replaced");
  let t2 = t.clone();
  t2.set("again");
  let fc = Shared.new(Cell.new(f));
  fc.set(fc.get() * 2.0);
  let bc = Shared.new(Cell.new(b));
  bc.set(!bc.get());
  let u = Cell.new(n);
  let u2 = u.clone();
  let w = Shared.new(n);
  let w2 = w.clone();
  let r = bump(&c);
  return (c.get(), d.get(), fc.get(), bc.get(), c.get() == d.get(), r);
}
"#,
            cases: vec![
                vec![i(1), Arg::Str("a".into()), Arg::Float(1.5), Arg::Bool(true)],
                vec![i(-5), Arg::Str("héllo🌍".into()), Arg::Float(-0.0), Arg::Bool(false)],
                vec![i(0), Arg::Str("".into()), Arg::Float(f64::NAN), Arg::Bool(true)],
                vec![i(i64::MAX - 2), Arg::Str("x".into()), Arg::Float(2.5), Arg::Bool(false)],
                vec![i(i64::MAX - 1), Arg::Str("y".into()), Arg::Float(-1.0), Arg::Bool(true)],
                vec![i(i64::MAX), Arg::Str("z".into()), Arg::Float(0.0), Arg::Bool(false)],
                vec![i(i64::MIN), Arg::Str("w".into()), Arg::Float(f64::INFINITY), Arg::Bool(true)],
            ],
        },
        // `Shared`／`Cell` の中身が構造体・列挙型・一覧（局所の値として）。複製・`set`（古い中身の破棄）・最後の持ち主の破棄での中身の破棄の列を `--trace-drops` で評価器と比較する（Issue #983・第 3 段）。
        CaseModule {
            tag: "shared_cell_aggregate",
            spec: "I",
            src: r#"
pub struct Probe {
  id: Int,
}

pub enum Slot {
  Empty,
  Held(Probe),
}

fn swap(c: &Shared<Cell<Probe>>, n: Int) -> Int
  intent "入れ替える"
  requires none
  ensures none
  effects state
{
  c.set(Probe { id: n + 7 });
  return n;
}

pub fn main(n: Int) -> Int
  intent "Shared と Cell の構造体"
  requires none
  ensures none
  effects state
{
  let a = Shared.new(Cell.new(Probe { id: n }));
  let b = a.clone();
  b.set(Probe { id: n + 1 });
  let r = swap(&a, n);
  let u = Cell.new(Probe { id: n + 2 });
  let u2 = u.clone();
  let e = Shared.new(Cell.new(Slot.Held(Probe { id: n + 3 })));
  e.set(Slot.Empty);
  let mut xs = List.new();
  xs.push(Probe { id: n + 6 });
  xs.push(Probe { id: n + 7 });
  let l = Shared.new(Cell.new(xs));
  let l2 = l.clone();
  l2.set(List.new());
  let w = Shared.new(Probe { id: n + 4 });
  let w2 = w.clone();
  let m = Cell.new(Slot.Held(Probe { id: n + 5 }));
  return r;
}
"#,
            cases: vec![vec![i(1)], vec![i(-5)], vec![i(i64::MAX - 8)], vec![i(i64::MIN)]],
        },
        // `Shared`／`Cell` を構造体の欄・列挙型の腕・一覧の要素に持つ形と、クロージャの捕捉（Issue #983・第 4 段）。複製・借用先の `set`・最後の持ち主の破棄の列を `--trace-drops` で評価器と比較する。
        CaseModule {
            tag: "shared_cell_fields",
            spec: "I",
            src: r#"
pub struct Probe {
  id: Int,
}

pub struct Holder {
  c: Shared<Cell<Int>>,
  p: Probe,
  q: Shared<Cell<Probe>>,
}

pub enum Slot {
  Empty,
  Held(Shared<Cell<Int>>),
}

fn bump(h: &Holder) -> Int
  intent "足す"
  requires none
  ensures none
  effects state
{
  h.c.set(h.c.get() + 1);
  h.q.set(Probe { id: h.c.get() });
  return h.c.get();
}

fn peek(s: &Slot) -> Int
  intent "腕の中身を読む"
  requires none
  ensures none
  effects state
{
  match s {
    Slot.Empty => {
      return 0;
    }
    Slot.Held(c) => {
      return c.get();
    }
  }
}

pub fn main(n: Int) -> Int
  intent "欄・腕・要素・捕捉"
  requires none
  ensures none
  effects state
{
  let c = Shared.new(Cell.new(n));
  let h = Holder { c: c.clone(), p: Probe { id: n }, q: Shared.new(Cell.new(Probe { id: n + 1 })) };
  let r = bump(&h);
  let h2 = Holder { c: c.clone(), p: Probe { id: n + 2 }, q: h.q.clone() };
  let r2 = bump(&h2);
  let s = Slot.Held(c.clone());
  let e = Slot.Empty;
  let mut xs = List.new();
  xs.push(c.clone());
  xs.push(c.clone());
  let mut ys = List.new();
  ys.push(Holder { c: c.clone(), p: Probe { id: n + 3 }, q: Shared.new(Cell.new(Probe { id: n + 4 })) });
  let f = move |x| c.get() + x;
  let g = f(1) + f(2);
  return r + r2 + g + peek(&s) + peek(&e);
}
"#,
            cases: vec![vec![i(1)], vec![i(-5)], vec![i(i64::MAX - 12)], vec![i(i64::MIN)]],
        },
        // `Shared`／`Cell` の入れ子（ADR 0084 決定 1）。`Shared<Shared<Cell<…>>>`・`Cell<Shared<…>>`（複製は内側の `Shared` を共有）・`Cell<Cell<…>>`（複製は両段とも独立）・
        // `Shared<Cell<Shared<…>>>` の `set` による内側の破棄を、`--trace-drops` の破棄の列で評価器と比較する（Issue #988）。
        CaseModule {
            tag: "shared_cell_nested",
            spec: "I",
            src: r#"
pub struct Probe {
  id: Int,
}

fn replace(c: &Shared<Cell<Shared<Cell<Probe>>>>, n: Int) -> Int
  intent "内側の Shared を入れ替える"
  requires none
  ensures none
  effects state
{
  c.set(Shared.new(Cell.new(Probe { id: n + 9 })));
  return n;
}

pub fn main(n: Int) -> Int
  intent "入れ子の Shared と Cell"
  requires none
  ensures none
  effects state
{
  let a = Shared.new(Shared.new(Cell.new(Probe { id: n })));
  let b = a.clone();
  let c = Cell.new(Shared.new(Cell.new(Probe { id: n + 1 })));
  let c2 = c.clone();
  let d = Cell.new(Cell.new(Probe { id: n + 2 }));
  let d2 = d.clone();
  let e = Shared.new(Cell.new(Shared.new(Cell.new(Probe { id: n + 3 }))));
  let e2 = e.clone();
  let r = replace(&e, n);
  let f = Shared.new(Cell.new(Cell.new(Probe { id: n + 4 })));
  f.set(Cell.new(Probe { id: n + 5 }));
  return r;
}
"#,
            cases: vec![vec![i(1)], vec![i(-5)], vec![i(i64::MAX - 12)], vec![i(i64::MIN)]],
        },
        // 循環（再帰する列挙型を介して箱が自分を指す形）を含む構造体の破棄。循環は漏れて（箱の中身は破棄されず記録も出ない）、
        // 構造体の破棄の記録だけが出る。その表示は箱の入れ子 16 段で打ち切られ、評価器・JS・Wasm で同じ文字列になる
        // （ADR 0084 補足・Issue #990。以前は評価器が表示で終わらず、JS・Wasm は内部エラーになった）。
        CaseModule {
            tag: "shared_cell_cycle",
            spec: "I",
            src: r#"
pub struct Probe {
  id: Int,
}

pub enum Link {
  End,
  Next(Shared<Cell<Link>>),
}

pub struct Node {
  p: Probe,
  l: Shared<Cell<Link>>,
}

pub fn main(n: Int) -> Int
  intent "循環を含む構造体の破棄"
  requires none
  ensures none
  effects state
{
  let a = Shared.new(Cell.new(Link.End));
  a.set(Link.Next(a.clone()));
  let h = Node { p: Probe { id: n }, l: a.clone() };
  return n;
}
"#,
            cases: vec![vec![i(1)], vec![i(-5)], vec![i(i64::MAX)], vec![i(i64::MIN)]],
        },
    ]
}

/// `--trace-drops` では生成前に拒否される `List.map`（要素が構造体。写しの破棄の記録が評価器と食い違う）。
const MAP_STRUCT_SRC: &str = r#"
pub struct Probe {
  id: Int,
}

pub fn main(n: Int) -> Int
  intent "構造体の一覧の map"
  requires none
  ensures none
  effects none
{
  let mut xs = List.new();
  xs.push(Probe { id: n });
  let ys = xs.map(move |p| p.id + 1);
  return ys.sum();
}
"#;

/// 入れ子の構造体（`List<List<Probe>>`・`Option<Probe>`・組）も、`--trace-drops` では生成前に拒否される。
fn map_nested_src(body: &str) -> String {
    format!(
        r#"
pub struct Probe {{
  id: Int,
}}

pub fn main(n: Int) -> Int
  intent "入れ子の構造体の一覧の map"
  requires none
  ensures none
  effects none
{{
  let mut xs = List.new();
  {body}
  let ys = xs.map(move |p| 1);
  return ys.sum();
}}
"#
    )
}

// ---------------------------------------------------------------- 共通の道具

fn base(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sigil_wasm953_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("app")).unwrap();
    d
}

fn write_main(dir: &Path, src: &str) {
    let module = format!("module app.main\n  targets browser\n  trust none\n{src}");
    std::fs::write(dir.join("app/main.sigil"), module).unwrap();
}

fn hex(s: &str) -> String {
    s.bytes().map(|b| format!("{b:02x}")).collect()
}

fn unhex(h: &str) -> String {
    let b: Vec<u8> = (0..h.len() / 2)
        .map(|i| u8::from_str_radix(&h[2 * i..2 * i + 2], 16).unwrap())
        .collect();
    String::from_utf8(b).unwrap()
}

fn js_arg(a: &Arg) -> String {
    match a {
        Arg::Int(n) => format!("i:{n}"),
        Arg::Float(x) => format!("f:{:016x}", x.to_bits()),
        Arg::Str(s) => format!("s:{}", hex(s)),
        Arg::Bool(b) => format!("b:{b}"),
        Arg::List(xs) => {
            let inner: Vec<String> = xs
                .iter()
                .map(|x| match x {
                    Arg::Int(n) => format!("{n}n"),
                    other => panic!("{other:?}"),
                })
                .collect();
            format!("raw:[{}]", inner.join(","))
        }
    }
}

fn eval_norm(dir: &Path, func: &str, args: &[Arg]) -> (String, String, Vec<String>) {
    let entry = dir.join("app/main.sigil");
    let opts = Options {
        trace_drops: true,
        ..Options::captured()
    };
    match sigil::ir_eval::run_project_with(dir, &entry, func, args, &opts) {
        Ok(o) => (o.output, format!("ok {}", o.value), o.drops),
        Err(f) => match f.error {
            RunError::Stop(s) => (
                f.output,
                format!(
                    "stop {:?} {} {} {}",
                    s.kind,
                    s.func,
                    s.line,
                    s.during
                        .as_ref()
                        .map(|(f, c)| format!("{f}/{c:?}"))
                        .unwrap_or_else(|| "-".into())
                ),
                f.drops.into_vec(),
            ),
            e => panic!("評価器が停止以外で失敗: {e}"),
        },
    }
}

fn resolve_marks(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(i) = rest.find('\u{1}') {
        out.push_str(&rest[..i]);
        let j = rest[i..].find('\u{2}').unwrap() + i;
        let mark = &rest[i + 1..j];
        let (k, p) = mark.split_once(':').unwrap();
        match k {
            "f" => out.push_str(&fmt_float(f64::from_bits(
                u64::from_str_radix(p, 16).unwrap(),
            ))),
            _ => out.push_str(&format!("{:?}", unhex(p))),
        }
        rest = &rest[j + 1..];
    }
    out.push_str(rest);
    out
}

fn js_norm(res: &str) -> String {
    if let Some(v) = res.strip_prefix("ok=") {
        format!("ok {}", resolve_marks(v))
    } else if let Some(f) = res.strip_prefix("fail=stop:") {
        let p: Vec<&str> = f.split(':').collect();
        format!("stop {} {} {} {}", p[0], p[1], p[2], p[3])
    } else {
        res.to_string()
    }
}

// ---------------------------------------------------------------- ブラウザ実行

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Chromium,
    Firefox,
    WebKit,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Kind::Chromium => "chromium",
            Kind::Firefox => "firefox",
            Kind::WebKit => "webkit",
        }
    }
    fn env_var(self) -> &'static str {
        match self {
            Kind::Chromium => "SIGIL_BROWSER_CHROMIUM",
            Kind::Firefox => "SIGIL_BROWSER_FIREFOX",
            Kind::WebKit => "SIGIL_BROWSER_WEBKIT",
        }
    }
}

struct Browser {
    kind: Kind,
    cmd: Vec<String>,
}

fn in_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|d| d.join(name))
        .find(|p| p.is_file())
}

/// Playwright のキャッシュから一番新しい版の実行ファイルを取り出す。
fn playwright_cache(kind: Kind) -> Option<Vec<String>> {
    let home = std::env::var_os("HOME")?;
    let root = PathBuf::from(home).join(".cache/ms-playwright");
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(&root)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .collect();
    dirs.sort();
    let find = |prefix: &str, rel: &str| -> Option<PathBuf> {
        dirs.iter()
            .rev()
            .filter(|d| {
                d.file_name()
                    .map(|n| n.to_string_lossy().starts_with(prefix))
                    .unwrap_or(false)
            })
            .map(|d| d.join(rel))
            .find(|p| p.is_file())
    };
    match kind {
        Kind::Chromium => find(
            "chromium_headless_shell-",
            "chrome-headless-shell-linux64/chrome-headless-shell",
        )
        .or_else(|| find("chromium-", "chrome-linux64/chrome"))
        .map(|p| vec![p.to_string_lossy().into_owned()]),
        Kind::Firefox => {
            find("firefox-", "firefox/firefox").map(|p| vec![p.to_string_lossy().into_owned()])
        }
        Kind::WebKit => find("webkit-", "pw_run.sh")
            .map(|p| vec![p.to_string_lossy().into_owned(), "--headless".into()]),
    }
}

fn discover(kind: Kind) -> Option<Browser> {
    if let Ok(v) = std::env::var(kind.env_var()) {
        let cmd: Vec<String> = v.split_whitespace().map(|s| s.to_string()).collect();
        if !cmd.is_empty() {
            return Some(Browser { kind, cmd });
        }
    }
    // CI の全量 test ジョブ等で、明示指定なしにランナー標準のブラウザを
    // 起動しない。CI で実ブラウザを回すのは browser ジョブ（明示指定＋必須指定）。
    if std::env::var_os("CI").is_some() && std::env::var_os("SIGIL_REQUIRE_BROWSERS").is_none() {
        return None;
    }
    if let Some(cmd) = playwright_cache(kind) {
        return Some(Browser { kind, cmd });
    }
    let names: &[&str] = match kind {
        Kind::Chromium => &[
            "google-chrome",
            "google-chrome-stable",
            "chromium",
            "chromium-browser",
            "chrome",
        ],
        Kind::Firefox => &["firefox"],
        Kind::WebKit => &["MiniBrowser"],
    };
    names.iter().find_map(|n| in_path(n)).map(|p| Browser {
        kind,
        cmd: vec![p.to_string_lossy().into_owned()],
    })
}

/// 静的ファイル配信と結果 POST の受け取り（127.0.0.1 のみ）。
fn serve(files: HashMap<String, (String, Vec<u8>)>) -> (u16, Arc<Mutex<Option<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let result: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let files = Arc::new(files);
    let slot = result.clone();
    std::thread::spawn(move || {
        listener.set_nonblocking(true).unwrap();
        let deadline = Instant::now() + Duration::from_secs(180);
        while Instant::now() < deadline && slot.lock().unwrap().is_none() {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    let files = files.clone();
                    let slot = slot.clone();
                    std::thread::spawn(move || {
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
                        let mut buf = Vec::new();
                        let mut chunk = [0u8; 8192];
                        let header_end = loop {
                            match stream.read(&mut chunk) {
                                Ok(0) => return,
                                Ok(n) => {
                                    buf.extend_from_slice(&chunk[..n]);
                                    if let Some(p) =
                                        buf.windows(4).position(|w| w == b"\r\n\r\n").map(|p| p + 4)
                                    {
                                        break p;
                                    }
                                    if buf.len() > 65536 {
                                        return;
                                    }
                                }
                                Err(_) => return,
                            }
                        };
                        let head = String::from_utf8_lossy(&buf[..header_end]).into_owned();
                        let mut parts = head.split_whitespace();
                        let method = parts.next().unwrap_or("");
                        let path = parts.next().unwrap_or("/").to_string();
                        let content_length: usize = head
                            .lines()
                            .find_map(|l| {
                                let (k, v) = l.split_once(':')?;
                                (k.eq_ignore_ascii_case("content-length"))
                                    .then(|| v.trim().parse().ok())?
                            })
                            .unwrap_or(0);
                        let mut body = buf[header_end..].to_vec();
                        while body.len() < content_length {
                            match stream.read(&mut chunk) {
                                Ok(0) => break,
                                Ok(n) => body.extend_from_slice(&chunk[..n]),
                                Err(_) => break,
                            }
                        }
                        let (status, ctype, payload): (&str, &str, Vec<u8>) =
                            if method == "POST" && path == "/result" {
                                *slot.lock().unwrap() =
                                    Some(String::from_utf8_lossy(&body).into_owned());
                                ("200 OK", "text/plain", b"ok".to_vec())
                            } else if let Some((ct, data)) = files.get(&path) {
                                ("200 OK", ct.as_str(), data.clone())
                            } else {
                                ("404 Not Found", "text/plain", b"not found".to_vec())
                            };
                        let resp = format!(
                            "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            payload.len()
                        );
                        let _ = stream.write_all(resp.as_bytes());
                        let _ = stream.write_all(&payload);
                    });
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(20));
                }
                Err(_) => break,
            }
        }
    });
    (port, result)
}

fn kill_tree(child: &mut Child) {
    #[cfg(unix)]
    {
        let pid = child.id();
        let _ = Command::new("kill")
            .args(["-TERM", &format!("-{pid}")])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// ブラウザを起動して試験ページを開き、POST された結果本文を返す。
fn run_browser(
    browser: &Browser,
    files: HashMap<String, (String, Vec<u8>)>,
    work: &Path,
) -> String {
    let (port, slot) = serve(files);
    let url = format!("http://127.0.0.1:{port}/");
    let profile = work.join(format!("profile-{}", browser.kind.name()));
    std::fs::create_dir_all(&profile).unwrap();
    let mut cmd = Command::new(&browser.cmd[0]);
    cmd.args(&browser.cmd[1..]);
    match browser.kind {
        Kind::Chromium => {
            cmd.args([
                "--headless=new",
                "--no-sandbox",
                "--disable-gpu",
                "--disable-dev-shm-usage",
                "--no-proxy-server",
                "--no-first-run",
            ])
            .arg(format!("--user-data-dir={}", profile.display()));
        }
        Kind::Firefox => {
            std::fs::write(
                profile.join("user.js"),
                "user_pref(\"browser.shell.checkDefaultBrowser\", false);\n\
                 user_pref(\"datareporting.policy.dataSubmissionEnabled\", false);\n\
                 user_pref(\"toolkit.telemetry.enabled\", false);\n\
                 user_pref(\"browser.startup.homepage\", \"about:blank\");\n",
            )
            .unwrap();
            cmd.args(["--headless", "--no-remote", "--profile"])
                .arg(&profile)
                .env("MOZ_DISABLE_CONTENT_SANDBOX", "1");
        }
        Kind::WebKit => {}
    }
    let log =
        std::fs::File::create(work.join(format!("browser-{}.log", browser.kind.name()))).unwrap();
    let log_err = log.try_clone().unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let mut child = cmd
        .arg(&url)
        .env("NO_PROXY", "127.0.0.1,localhost")
        .env("no_proxy", "127.0.0.1,localhost")
        .stdout(Stdio::from(log))
        .stderr(Stdio::from(log_err))
        .spawn()
        .unwrap_or_else(|e| {
            panic!(
                "{} を起動できない（{:?}）: {e}",
                browser.kind.name(),
                browser.cmd
            )
        });
    let deadline = Instant::now() + Duration::from_secs(90);
    let body = loop {
        if let Some(b) = slot.lock().unwrap().clone() {
            break b;
        }
        if Instant::now() > deadline {
            let log_text =
                std::fs::read_to_string(work.join(format!("browser-{}.log", browser.kind.name())))
                    .unwrap_or_default();
            kill_tree(&mut child);
            panic!(
                "{}: 90 秒以内に結果が返らなかった。ログ末尾:\n{}",
                browser.kind.name(),
                log_text
                    .chars()
                    .rev()
                    .take(2000)
                    .collect::<String>()
                    .chars()
                    .rev()
                    .collect::<String>()
            );
        }
        if let Ok(Some(status)) = child.try_wait() {
            // 結果 POST の直後に終了するブラウザもあるため、少し待ってから判定する。
            std::thread::sleep(Duration::from_millis(500));
            if let Some(b) = slot.lock().unwrap().clone() {
                break b;
            }
            let log_text =
                std::fs::read_to_string(work.join(format!("browser-{}.log", browser.kind.name())))
                    .unwrap_or_default();
            panic!(
                "{}: 結果を返さずに終了した（{status}）。ログ末尾:\n{}",
                browser.kind.name(),
                log_text
                    .chars()
                    .rev()
                    .take(2000)
                    .collect::<String>()
                    .chars()
                    .rev()
                    .collect::<String>()
            );
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    kill_tree(&mut child);
    body
}

/// 試験ページ。各モジュールの JS 版と Wasm 版を import し、同じ引数で `invoke` して結果を /result へ POST する。
/// 事例ごとに 6 行: `jl`（JS の host.log）・`jd`（JS の破棄列）・`jr`（JS の結果）・`wl`・`wd`・`wr`（Wasm の出力・破棄列・結果）。
const HARNESS: &str = r#"<!doctype html>
<meta charset="utf-8">
<script type="module">
const manifest = __MANIFEST__;
const enc = new TextEncoder();
const hex = (s) => Array.from(enc.encode(s)).map((b) => b.toString(16).padStart(2, "0")).join("");
const bits = (x) => {
  const b = new ArrayBuffer(8);
  new DataView(b).setFloat64(0, x, false);
  return Array.from(new Uint8Array(b)).map((v) => v.toString(16).padStart(2, "0")).join("");
};
const decode = (a) => {
  if (a.startsWith("i:")) return BigInt(a.slice(2));
  if (a.startsWith("f:")) {
    const b = new ArrayBuffer(8);
    new DataView(b).setBigUint64(0, BigInt("0x" + a.slice(2)), false);
    return new DataView(b).getFloat64(0, false);
  }
  if (a.startsWith("s:")) {
    const bytes = new Uint8Array((a.slice(2).match(/../g) || []).map((h) => parseInt(h, 16)));
    return new TextDecoder("utf-8", { ignoreBOM: true }).decode(bytes);
  }
  if (a.startsWith("b:")) return a.slice(2) === "true";
  throw new Error("bad arg " + a);
};
const I = "int", F = "float", B = "bool", U = "unit", S = "str", P = "perr";
const T = (...e) => ({ k: "tuple", e });
const L = (e) => ({ k: "list", e });
const Y = "bytes";
const St = (n, ...fs) => ({ k: "struct", n, fs });
const En = (n, opt, ...vs) => ({ k: "enum", n, opt, vs });
const sp = (x) => (typeof x === "function" ? x() : x);
const render = (spec0, v) => {
  const spec = sp(spec0);
  switch (spec) {
    case I: return String(v);
    case F: return "\u0001f:" + bits(v) + "\u0002";
    case B: return String(v);
    case U: return "()";
    case S: return "\u0001s:" + hex(v) + "\u0002";
    case P: return "ParseError";
    case Y: return "Bytes([" + Array.from(v).join(", ") + "])";
  }
  if (spec.k === "list") return "[" + v.map((x) => render(spec.e, x)).join(", ") + "]";
  if (spec.k === "tuple") return "(" + spec.e.map((s, i) => render(s, v[i])).join(", ") + ")";
  if (spec.k === "struct") return spec.n + " { " + spec.fs.map(([f, s], i) => f + ": " + render(s, v.fields[i])).join(", ") + " }";
  const [vn, ss] = spec.vs[v.tag];
  const head = spec.opt ? vn : spec.n + "." + vn;
  return ss.length === 0 ? head : head + "(" + ss.map((s, i) => render(s, v.fields[i])).join(", ") + ")";
};
const show = (spec, r) => {
  if (r.ok) return "ok=" + render(spec, r.value);
  if (r.failure.kind === "stop") {
    const s = r.failure.stop;
    return "fail=stop:" + s.kind + ":" + s.func + ":" + s.line + ":" + (s.during ? s.during.join("/") : "-");
  }
  return "fail=" + r.failure.kind;
};
const out = ["ua=" + navigator.userAgent];
try {
  for (const m of manifest) {
    const jmod = m.js ? await import("./js" + m.i + ".mjs") : null;
    const spec = eval(m.spec);
    let cur = { logs: [], drops: [] };
    const jhost = { log: (t) => { cur.logs.push(t); }, traceDrop: (t) => { cur.drops.push(t); } };
    let w = null;
    if (m.wasm) {
      const wmod = await import("./wasm" + m.i + ".mjs");
      w = await wmod.load({ log: (t) => { cur.logs.push(t); }, traceDrop: (t) => { cur.drops.push(t); } });
    }
    for (const c of m.cases) {
      const args = () => c.map(decode);
      cur = { logs: [], drops: [] };
      const jr = jmod === null ? "" : show(spec, jmod.invoke(args(), jhost));
      out.push("jl=" + cur.logs.map(hex).join(","));
      out.push("jd=" + cur.drops.map(hex).join(","));
      out.push("jr=" + jr);
      cur = { logs: [], drops: [] };
      if (w !== null) {
        const wr = show(spec, w.invoke(args()));
        out.push("wl=" + cur.logs.map(hex).join(","));
        out.push("wd=" + cur.drops.map(hex).join(","));
        out.push("wr=" + wr);
      }
    }
  }
  // ホスト境界の失敗（型不正な引数は実行前の検査で entry）。JS 版と Wasm 版で比べる。
  const first = manifest[0];
  const jfirst = await import("./js" + first.i + ".mjs");
  const wfirst = await (await import("./wasm" + first.i + ".mjs")).load({ log: () => {}, traceDrop: () => {} });
  const kinds = (inv) => [() => inv([1, 2n]), () => inv("nope"), () => inv([1n])]
    .map((f) => { const r = f(); return r.ok ? "ok" : r.failure.kind; }).join(",");
  out.push("rawjs=" + kinds((a) => jfirst.invoke(a, { log: () => {}, traceDrop: () => {} })));
  out.push("rawwasm=" + kinds((a) => wfirst.invoke(a)));
  // host.log の失敗（例外・Promise・getter の例外・欠落）。JS 版と Wasm 版で失敗の種類・出力・破棄の列が一致すること。
  // 言語上の停止（i64 最大の桁あふれ）が後に控えていても、host の失敗が優先される（失敗した時点で cleanup へ進む）。
  const cm = manifest.find((m) => m.console);
  const jc = await import("./js" + cm.i + ".mjs");
  const wcmod = await import("./wasm" + cm.i + ".mjs");
  const scen = {
    throw_first: (r) => ({ log: (t) => { r.logs.push(t); throw new Error("boom"); }, traceDrop: (t) => { r.drops.push(t); } }),
    throw_second: (r) => ({ log: (t) => { r.logs.push(t); if (r.logs.length >= 2) throw new Error("boom2"); }, traceDrop: (t) => { r.drops.push(t); } }),
    promise: (r) => ({ log: (t) => { r.logs.push(t); return Promise.resolve(); }, traceDrop: (t) => { r.drops.push(t); } }),
    getter: (r) => ({ get log() { throw new Error("getter"); }, traceDrop: (t) => { r.drops.push(t); } }),
    missing: (r) => ({ traceDrop: (t) => { r.drops.push(t); } }),
  };
  const kindOf = (r) => (r.ok ? "ok" : r.failure.kind === "stop" ? "stop:" + r.failure.stop.kind : r.failure.kind);
  for (const [name, mk] of Object.entries(scen)) {
    for (const [an, a] of [["normal", [7n, "s", true]], ["overflow", [9223372036854775807n, "s", true]]]) {
      const jr = { logs: [], drops: [] };
      const jres = jc.invoke(a, mk(jr));
      const wr = { logs: [], drops: [] };
      const wl = await wcmod.load(mk(wr));
      const wres = wl.invoke(a);
      const f = (x, r) => kindOf(x) + "|" + r.logs.map(hex).join(",") + "|" + r.drops.map(hex).join(",");
      out.push("hf=" + name + ":" + an + "=" + f(jres, jr) + "=" + f(wres, wr));
    }
  }
  // Wasm 固有: .wasm を差し替える（1 バイト足す）と読み込みが拒否される。
  let tamper;
  try {
    const t = await (await import("./tamper/wasm" + first.i + ".mjs")).load({ log: () => {}, traceDrop: () => {} });
    tamper = t && t.ok === false ? "rejected" : "loaded";
  } catch (e) {
    tamper = "rejected";
  }
  out.push("tamper=" + tamper);
} catch (e) {
  out.push("error=" + hex(String(e && e.stack ? e.stack : e)));
}
await fetch("/result", { method: "POST", body: out.join("\n") });
</script>
"#;

fn build(dir: &Path, emit: &str, src_rel: &str, func: &str, out: &Path) -> Output {
    let mut cmd = Command::new(SIGIL);
    cmd.current_dir(dir).args(["build", "--emit", emit]);
    if emit != "native" {
        cmd.arg("--trace-drops");
    }
    cmd.args(["--root", "."])
        .arg(src_rel)
        .arg(func)
        .arg("-o")
        .arg(out)
        .output()
        .unwrap()
}

// ---------------------------------------------------------------- 試験

#[test]
fn common_conformance_cases_match_evaluator_in_js_and_wasm_in_real_browsers() {
    let modules = case_modules();
    let work = base("browser");
    let mut files: HashMap<String, (String, Vec<u8>)> = HashMap::new();
    let mut manifest = String::from("[");
    let mut expected: Vec<(String, String, Vec<String>)> = vec![];
    let mut js_off: Vec<bool> = vec![];
    for (mi, m) in modules.iter().enumerate() {
        let dir = work.join(m.tag);
        std::fs::create_dir_all(dir.join("app")).unwrap();
        write_main(&dir, m.src);
        let jsout = dir.join(format!("js{mi}.mjs"));
        let b = build(&dir, "js", "app/main.sigil", "main", &jsout);
        // `wasm_only_` の事例は JS 出力が未対応の操作（`Float.to_bits`／`from_bits`）を使う。JS が生成を拒否することを確かめ、
        // 評価器と Wasm だけで比べる。JS が対応したら、この印を外して JS も比べる。
        let js_on = !m.tag.starts_with("wasm_only_");
        if js_on {
            assert!(
                b.status.success(),
                "{}: JS の生成に失敗: {}",
                m.tag,
                String::from_utf8_lossy(&b.stderr)
            );
            files.insert(
                format!("/js{mi}.mjs"),
                ("text/javascript".into(), std::fs::read(&jsout).unwrap()),
            );
        } else {
            assert_eq!(
                b.status.code(),
                Some(1),
                "{}: JS は未対応のはず（対応したら wasm_only_ の印を外す）",
                m.tag
            );
        }
        js_off.extend(m.cases.iter().map(|_| !js_on));
        let wasm_ok = true;
        if wasm_ok {
            let wout = dir.join(format!("wasm{mi}.mjs"));
            let b = build(&dir, "wasm", "app/main.sigil", "main", &wout);
            assert!(
                b.status.success(),
                "{}: Wasm の生成に失敗: {}",
                m.tag,
                String::from_utf8_lossy(&b.stderr)
            );
            let mjs = std::fs::read(&wout).unwrap();
            let wasm = std::fs::read(dir.join(format!("wasm{mi}.wasm"))).unwrap();
            files.insert(
                format!("/wasm{mi}.mjs"),
                ("text/javascript".into(), mjs.clone()),
            );
            files.insert(
                format!("/wasm{mi}.wasm"),
                ("application/wasm".into(), wasm.clone()),
            );
            if mi == 0 {
                let mut bad = wasm;
                bad.push(0);
                files.insert(
                    format!("/tamper/wasm{mi}.mjs"),
                    ("text/javascript".into(), mjs),
                );
                files.insert(
                    format!("/tamper/wasm{mi}.wasm"),
                    ("application/wasm".into(), bad),
                );
            }
        }
        if mi > 0 {
            manifest.push(',');
        }
        let cases_json: Vec<String> = m
            .cases
            .iter()
            .map(|a| {
                let args: Vec<String> = a.iter().map(|x| format!("{:?}", js_arg(x))).collect();
                format!("[{}]", args.join(","))
            })
            .collect();
        manifest.push_str(&format!(
            "{{\"i\":{mi},\"js\":{js_on},\"wasm\":{wasm_ok},\"console\":{},\"spec\":{:?},\"cases\":[{}]}}",
            m.tag == "console",
            m.spec,
            cases_json.join(",")
        ));
        for a in &m.cases {
            expected.push(eval_norm(&dir, "main", a));
        }
    }
    manifest.push(']');
    files.insert(
        "/".into(),
        (
            "text/html".into(),
            HARNESS.replace("__MANIFEST__", &manifest).into_bytes(),
        ),
    );
    // 事例の網羅の確認: 停止・破棄の記録・出力が評価器側に実際にあること。
    let stops = expected.iter().filter(|e| e.1.starts_with("stop ")).count();
    let drops = expected.iter().filter(|e| !e.2.is_empty()).count();
    let outputs = expected.iter().filter(|e| !e.0.is_empty()).count();
    assert!(stops >= 6, "停止の事例が少ない: {stops}");
    assert!(drops >= 6, "破棄の記録のある事例が少ない: {drops}");
    assert!(
        outputs >= 3,
        "console.log の出力のある事例が少ない: {outputs}"
    );

    let required: Vec<String> = std::env::var("SIGIL_REQUIRE_BROWSERS")
        .unwrap_or_default()
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let mut ran = 0;
    for kind in [Kind::Chromium, Kind::Firefox, Kind::WebKit] {
        let Some(browser) = discover(kind) else {
            assert!(
                !required.iter().any(|r| r == kind.name()),
                "{}: SIGIL_REQUIRE_BROWSERS で必須だが見つからない（{} を設定する）",
                kind.name(),
                kind.env_var()
            );
            eprintln!("{}: 見つからないため読み飛ばす", kind.name());
            continue;
        };
        let body = run_browser(&browser, files.clone(), &work);
        ran += 1;
        let lines: Vec<&str> = body.lines().collect();
        assert!(!lines.is_empty(), "{}: 空の結果", kind.name());
        let ua = lines[0].strip_prefix("ua=").unwrap_or("");
        eprintln!("{}: 実測 User-Agent: {ua}", kind.name());
        match kind {
            Kind::Chromium => assert!(ua.contains("Chrome/"), "{ua}"),
            Kind::Firefox => assert!(ua.contains("Firefox/"), "{ua}"),
            Kind::WebKit => {
                assert!(
                    ua.contains("AppleWebKit/") && !ua.contains("Chrome/"),
                    "{ua}"
                )
            }
        }
        if let Some(err) = lines.iter().find_map(|l| l.strip_prefix("error=")) {
            panic!("{}: 試験ページで例外: {}", kind.name(), unhex(err));
        }
        let parse = |l: &str, pre: &str| -> Vec<String> {
            let v = l
                .strip_prefix(pre)
                .unwrap_or_else(|| panic!("{l:?} に {pre}"));
            if v.is_empty() {
                vec![]
            } else {
                v.split(',').map(unhex).collect()
            }
        };
        let case_lines = &lines[1..1 + expected.len() * 6];
        for (idx, (el, ev, ed)) in expected.iter().enumerate() {
            let k = idx * 6;
            let join = |ls: &[String]| -> String { ls.iter().map(|l| format!("{l}\n")).collect() };
            let jl = parse(case_lines[k], "jl=");
            let jd = parse(case_lines[k + 1], "jd=");
            let jr = if js_off[idx] {
                String::new()
            } else {
                js_norm(case_lines[k + 2].strip_prefix("jr=").unwrap())
            };
            if !js_off[idx] {
                assert_eq!(join(&jl), *el, "{}: 事例 {idx} の JS の出力", kind.name());
                assert_eq!(jr, *ev, "{}: 事例 {idx} の JS の値・停止", kind.name());
                assert_eq!(jd, *ed, "{}: 事例 {idx} の JS の破棄の列", kind.name());
            }
            let wl = parse(case_lines[k + 3], "wl=");
            let wd = parse(case_lines[k + 4], "wd=");
            let wr = js_norm(case_lines[k + 5].strip_prefix("wr=").unwrap());
            assert_eq!(join(&wl), *el, "{}: 事例 {idx} の Wasm の出力", kind.name());
            assert_eq!(wr, *ev, "{}: 事例 {idx} の Wasm の値・停止", kind.name());
            assert_eq!(wd, *ed, "{}: 事例 {idx} の Wasm の破棄の列", kind.name());
        }
        let rest = &lines[1 + expected.len() * 6..];
        let rawjs = rest[0].strip_prefix("rawjs=").unwrap();
        let rawwasm = rest[1].strip_prefix("rawwasm=").unwrap();
        assert_eq!(rawjs, "entry,entry,entry", "{}: JS の境界", kind.name());
        assert_eq!(
            rawwasm,
            rawjs,
            "{}: Wasm の境界は JS と同じ失敗",
            kind.name()
        );
        // host.log の失敗: JS と Wasm で種類・出力・破棄の列が一致し、期待した種類であること。
        let hf: Vec<&&str> = rest.iter().filter(|l| l.starts_with("hf=")).collect();
        assert_eq!(hf.len(), 10, "{}: host 失敗の場面の数", kind.name());
        for l in hf {
            let body = l.strip_prefix("hf=").unwrap();
            let parts: Vec<&str> = body.split('=').collect();
            assert_eq!(parts.len(), 3, "{}: {l}", kind.name());
            assert_eq!(
                parts[1],
                parts[2],
                "{}: JS と Wasm の host 失敗が違う: {l}",
                kind.name()
            );
            let name = parts[0].split(':').next().unwrap();
            let want = match name {
                "throw_first" | "throw_second" | "promise" => "host|",
                _ => "entry|",
            };
            assert!(parts[1].starts_with(want), "{}: {l}", kind.name());
        }
        assert!(
            rest.contains(&"tamper=rejected"),
            "{}: 改ざんした .wasm",
            kind.name()
        );
    }
    if ran == 0 {
        eprintln!(
            "実ブラウザが 1 つも見つからないため比較を読み飛ばした。\
             SIGIL_BROWSER_CHROMIUM 等で指定するか、CI の browser ジョブで確認する"
        );
    }
    let _ = std::fs::remove_dir_all(&work);
}

/// Wasm 出力が拒否する形（`--trace-drops` の `List.map` 要素が構造体など）は、生成が終了コード 1 で失敗し、出力ファイルを残さない（JS へは切り替えない）。
#[test]
fn wasm_rejects_console_and_unsupported_operations_without_leaving_output() {
    reject_case("list_map_struct", MAP_STRUCT_SRC, "List.map");
    for (tag, body) in [
        (
            "list_map_nested_list",
            "let mut inner = List.new(); inner.push(Probe { id: n }); xs.push(inner);",
        ),
        ("list_map_option", "xs.push(Some(Probe { id: n }));"),
        ("list_map_tuple", "xs.push((n, Probe { id: n }));"),
    ] {
        reject_case(tag, &map_nested_src(body), "List.map");
    }
}

/// 生成前に終了コード 1 で拒否し、出力を残さない形（Issue #983）。`Path` は型検査が `targets browser` で拒否する（ADR 0041 決定 1: OS 層の型。`bare` も OS 層として拒否されるため、
/// ブラウザの入口から届く経路がない）。`Shared`／`Cell` は、中身が所有値（構造体）のもの・構造体の欄・閉包の捕捉を、JS・Wasm とも生成前に拒否する（理由は
/// docs/p2-completion-check.md。最後の持ち主の破棄の順を評価器と合わせる設計が要るため後続段）。
#[test]
fn path_and_unsupported_shared_cell_shapes_stay_rejected_before_generation() {
    for (tag, pre, effects, body, needle) in [
        (
            "path",
            "",
            "none",
            "let s = \"a/b\";\n  let p = Path.new(&s);\n  if p.is_empty() {\n    return 1;\n  }\n  return 0;",
            "Path",
        ),
        (
            "shared_string_get",
            "",
            "state",
            "let t = Shared.new(Cell.new(\"a\"));\n  let g = t.get();\n  return n;",
            "Copyable",
        ),
    ] {
        let dir = base(&format!("reject_{tag}"));
        let src = format!(
            "\n{pre}pub fn main(n: Int) -> Int\n  intent \"未対応の形\"\n  requires none\n  ensures none\n  effects {effects}\n{{\n  {body}\n}}\n"
        );
        write_main(&dir, &src);
        for emit in ["js", "wasm"] {
            let out = dir.join(format!("out_{emit}.mjs"));
            let o = build(&dir, emit, "app/main.sigil", "main", &out);
            assert_eq!(o.status.code(), Some(1), "{tag} {emit}");
            let err = String::from_utf8_lossy(&o.stderr);
            assert!(err.contains(needle), "{tag} {emit}: {err}");
            assert!(!out.exists(), "{tag} {emit}: 失敗時に .mjs を残さない");
            assert!(
                !dir.join(format!("out_{emit}.wasm")).exists(),
                "{tag} {emit}: 失敗時に .wasm を残さない"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
    // 入口の引数・戻り値が `Shared`／`Cell` の形は、JS・Wasm とも生成前に拒否する（実行時まで持ち越さない）。
    for (tag, pre, sig, effects, body) in [
        (
            "entry_ret_shared",
            "",
            "(n: Int) -> Shared<Cell<Int>>",
            "none",
            "return Shared.new(Cell.new(n));",
        ),
        (
            "entry_ret_cell",
            "",
            "(n: Int) -> Cell<Int>",
            "none",
            "return Cell.new(n);",
        ),
        (
            "entry_arg_shared",
            "",
            "(c: Shared<Cell<Int>>) -> Int",
            "state",
            "return c.get();",
        ),
        (
            "entry_ret_holder",
            "pub struct Holder {\n  c: Shared<Cell<Int>>,\n}\n\n",
            "(n: Int) -> Holder",
            "none",
            "return Holder { c: Shared.new(Cell.new(n)) };",
        ),
        (
            "entry_arg_list",
            "",
            "(xs: List<Shared<Cell<Int>>>) -> Int",
            "none",
            "return 0;",
        ),
        (
            "entry_arg_cell",
            "",
            "(c: Cell<Int>) -> Int",
            "none",
            "return 0;",
        ),
    ] {
        let dir = base(&format!("reject_{tag}"));
        let src = format!(
            "\n{pre}pub fn main{sig}\n  intent \"未対応の境界\"\n  requires none\n  ensures none\n  effects {effects}\n{{\n  {body}\n}}\n"
        );
        write_main(&dir, &src);
        for emit in ["js", "wasm"] {
            let out = dir.join(format!("out_{emit}.mjs"));
            let o = build(&dir, emit, "app/main.sigil", "main", &out);
            assert_eq!(o.status.code(), Some(1), "{tag} {emit}");
            assert!(!out.exists(), "{tag} {emit}: 失敗時に .mjs を残さない");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// `--trace-drops` なしなら、要素が構造体の一覧の `List.map` も Wasm 出力を生成できる（拒否は記録の食い違いだけが理由）。
#[test]
fn wasm_builds_list_map_over_structs_without_trace_drops() {
    let dir = base("map_struct_no_trace");
    write_main(&dir, MAP_STRUCT_SRC);
    let out = dir.join("out.mjs");
    let w = Command::new(SIGIL)
        .current_dir(&dir)
        .args([
            "build",
            "--emit",
            "wasm",
            "--root",
            ".",
            "app/main.sigil",
            "main",
            "-o",
        ])
        .arg(&out)
        .output()
        .unwrap();
    assert!(w.status.success(), "{}", String::from_utf8_lossy(&w.stderr));
    assert!(out.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

fn reject_case(tag: &str, src: &str, needle: &str) {
    {
        let dir = base(&format!("reject_{tag}"));
        write_main(&dir, src);
        let out = dir.join("out.mjs");
        // 同じソースが JS 出力では生成できる（拒否は Wasm 固有）。
        let js = build(
            &dir,
            "js",
            "app/main.sigil",
            "main",
            &dir.join("out_js.mjs"),
        );
        assert!(js.status.success(), "{tag}: JS は生成できるはず");
        let w = build(&dir, "wasm", "app/main.sigil", "main", &out);
        assert_eq!(w.status.code(), Some(1), "{tag}");
        let err = String::from_utf8_lossy(&w.stderr);
        assert!(
            err.contains(needle) && err.contains("JS へは切り替えない"),
            "{tag}: {err}"
        );
        assert!(!out.exists(), "{tag}: 失敗時に .mjs を残さない");
        assert!(
            !dir.join("out.wasm").exists(),
            "{tag}: 失敗時に .wasm を残さない"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
