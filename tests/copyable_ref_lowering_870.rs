//! Issue #870: `Copyable` な値への参照が値の位置に来るとき、lowering が指す先の値を実体化する。
//!
//! 検査器は `&mut Int` などを `Int` の位置で受理する（ADR 0011 決定 4。受理範囲は変えない）。以前は lowering が複写を作らず、
//! - `List<Int>.push(r)` が評価器で参照のまま格納され、表示が `()` になる（`sum` は参照を辿るので合って見える）、
//! - `(r, Some(r))` の組の要素型が `MutRef(Int)` のまま残り、SIR 検証が「代入の型が合わない」で内部エラーになる、
//!
//! という食い違いがあった。評価器の結果と、検証を通る JS 出力の結果（Node.js）の両方で確かめる。
//! 実行環境の記録: JS 側の実行には Node.js（`node`）を使う。ブラウザ対応の確認ではない（ADR 0039 決定 6）。

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");

const SRC: &str = r#"module app.main
  targets browser
  trust none

pub fn push_ref(n: Int) -> List<Int>
  intent "push に &mut Int"
  requires none
  ensures none
  effects none
{
  let mut xs = List.new();
  xs.push(n);
  let mut ys = List.new();
  match xs.get_mut(0) {
    Some(r) => { ys.push(r); }
    None => { }
  }
  return ys;
}

pub fn push_ref_sum(n: Int) -> Int
  intent "push した値の sum と要素の読みが一致する"
  requires none
  ensures none
  effects none
{
  let mut xs = List.new();
  xs.push(n);
  let mut ys = List.new();
  match xs.get_mut(0) {
    Some(r) => { ys.push(r); ys.push(r); }
    None => { }
  }
  let mut first = 0;
  match ys.get(0) {
    Some(v) => { first = v; }
    None => { }
  }
  return ys.sum() * 100 + first * 10 + ys.len();
}

pub fn pair_some(n: Int) -> (Int, Option<Int>)
  intent "(r, Some(r))"
  requires none
  ensures none
  effects none
{
  let mut xs = List.new();
  xs.push(n);
  match xs.get_mut(0) {
    Some(r) => { return (r, Some(r)); }
    None => { }
  }
  return (0, None);
}

pub fn shared_pair(n: Int) -> (Int, Option<Int>)
  intent "共有参照の組"
  requires none
  ensures none
  effects none
{
  let mut xs = List.new();
  xs.push(n);
  match xs.get(0) {
    Some(r) => { return (r, Some(r)); }
    None => { }
  }
  return (0, None);
}

pub fn mixed_pair(n: Int) -> (Int, Int)
  intent "借用の束縛と値の要素が混ざる組"
  requires none
  ensures none
  effects none
{
  let mut xs = List.new();
  xs.push(n);
  match xs.get_mut(0) {
    Some(r) => { return (r, 3); }
    None => { }
  }
  return (0, 0);
}

pub fn write_through(n: Int) -> Int
  intent "借用の書き込みは従来どおり元の一覧へ届く"
  requires none
  ensures none
  effects none
{
  let mut xs = List.new();
  xs.push(n);
  match xs.get_mut(0) {
    Some(r) => { r = 7; }
    None => { }
  }
  return xs.sum();
}

pub fn borrow_tuple(n: Int) -> Int
  intent "借用同士の組は参照のまま（実体化しない）"
  requires none
  ensures none
  effects none
{
  let mut xs = List.new();
  xs.push(n);
  let mut ys = List.new();
  ys.push(n + 1);
  match xs.get_mut(0) {
    Some(a) => {
      match ys.get_mut(0) {
        Some(b) => {
          let t = (a, b);
          a = 40;
          return xs.sum() + ys.sum();
        }
        None => { }
      }
    }
    None => { }
  }
  return 0;
}
pub enum Wrap {
  Pair((Int, Int)),
  None2,
}

fn idpair(p: (Int, Int)) -> (Int, Int)
  intent "組をそのまま返す"
  requires none
  ensures none
  effects none
{
  return p;
}

pub fn match_arm_tuple(n: Int) -> (Int, Int)
  intent "match 式のアームの組"
  requires none
  ensures none
  effects none
{
  let mut xs = List.new();
  xs.push(n);
  let y = match xs.get_mut(0) {
    Some(r) => (r, 3),
    None => (0, 0),
  };
  return y;
}

pub fn call_arg_tuple(n: Int) -> (Int, Int)
  intent "利用者定義関数の引数の組"
  requires none
  ensures none
  effects none
{
  let mut xs = List.new();
  xs.push(n);
  match xs.get_mut(0) {
    Some(r) => { return idpair((r, 3)); }
    None => { }
  }
  return (0, 0);
}

pub fn variant_arg_tuple(n: Int) -> Wrap
  intent "利用者定義の列挙子の引数の組"
  requires none
  ensures none
  effects none
{
  let mut xs = List.new();
  xs.push(n);
  match xs.get_mut(0) {
    Some(r) => { return Wrap.Pair((r, 3)); }
    None => { }
  }
  return Wrap.None2;
}
pub fn local_call(n: Int) -> (Int, Int)
  intent "局所の関数値の引数の組"
  requires none
  ensures none
  effects none
{
  let mut xs = List.new();
  xs.push(n);
  let g = move |p| p;
  match xs.get_mut(0) {
    Some(r) => { return g((r, 3)); }
    None => { }
  }
  return (0, 0);
}

pub fn cell_new(n: Int) -> (Int, Int)
  intent "Cell.new の引数の組"
  requires none
  ensures none
  effects state
{
  let mut xs = List.new();
  xs.push(n);
  match xs.get_mut(0) {
    Some(r) => {
      let c = Shared.new(Cell.new((r, 3)));
      return c.get();
    }
    None => { }
  }
  return (0, 0);
}

pub fn cell_set(n: Int) -> (Int, Int)
  intent "Cell.set の引数の組"
  requires none
  ensures none
  effects state
{
  let mut xs = List.new();
  xs.push(n);
  let c = Shared.new(Cell.new((0, 0)));
  match xs.get_mut(0) {
    Some(r) => { c.set((r, 3)); }
    None => { }
  }
  return c.get();
}
"#;

const DRIVER: &str = r#"
import { pathToFileURL } from "node:url";
const [mjs, ...args] = process.argv.slice(2);
const mod = await import(pathToFileURL(mjs).href);
const show = (v) => Array.isArray(v) ? "[" + v.map(show).join(", ") + "]" : (typeof v === "object" && v !== null && "tag" in v ? (v.tag === 0 ? "Some(" + v.fields.map(show).join(", ") + ")" : "None") : String(v));
const r = mod.invoke(args.map((a) => BigInt(a)));
console.log(r.ok ? "ok=" + show(r.value) : "fail=" + JSON.stringify(r.failure));
"#;

fn base(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sigil_ref870_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("app")).unwrap();
    std::fs::write(d.join("app/main.sigil"), SRC).unwrap();
    std::fs::write(d.join("driver.mjs"), DRIVER).unwrap();
    d
}

fn sigil(dir: &Path, args: &[&str]) -> Output {
    Command::new(SIGIL)
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

/// 評価器の結果（標準出力の最後の行）。
fn eval(dir: &Path, func: &str, arg: &str) -> String {
    let o = sigil(dir, &["run", "--root", ".", "app/main.sigil", func, arg]);
    assert!(
        o.status.success(),
        "{func}: {}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8_lossy(&o.stdout)
        .lines()
        .last()
        .unwrap_or("")
        .to_string()
}

/// JS 出力（SIR 検証を通らないと作れない）を Node.js で実行した結果。
fn js(dir: &Path, func: &str, arg: &str) -> String {
    let out = dir.join(format!("{func}.mjs"));
    let b = sigil(
        dir,
        &[
            "build",
            "--emit",
            "js",
            "--root",
            ".",
            "app/main.sigil",
            func,
            "-o",
            out.to_str().unwrap(),
        ],
    );
    assert!(
        b.status.success(),
        "{func}: JS 出力の生成に失敗: {}{}",
        String::from_utf8_lossy(&b.stdout),
        String::from_utf8_lossy(&b.stderr)
    );
    let r = Command::new("node")
        .arg(dir.join("driver.mjs"))
        .arg(&out)
        .arg(arg)
        .output()
        .unwrap();
    assert!(
        r.status.success(),
        "{func}: {}",
        String::from_utf8_lossy(&r.stderr)
    );
    String::from_utf8_lossy(&r.stdout).trim().to_string()
}

fn both(tag: &str, cases: &[(&str, &str, &str, &str)]) {
    let d = base(tag);
    for (func, arg, want_eval, want_js) in cases {
        assert_eq!(eval(&d, func, arg), *want_eval, "評価器 {func}({arg})");
        assert_eq!(js(&d, func, arg), *want_js, "JS {func}({arg})");
    }
}

#[test]
fn push_of_mut_ref_stores_the_value() {
    both(
        "push",
        &[
            ("push_ref", "5", "[5]", "ok=[5]"),
            ("push_ref", "-3", "[-3]", "ok=[-3]"),
            // sum・先頭の要素・len が一致する: 2 要素の和 10、先頭 5、長さ 2。
            ("push_ref_sum", "5", "1052", "ok=1052"),
        ],
    );
}

#[test]
fn ref_in_tuple_and_some_passes_verification() {
    both(
        "pair",
        &[
            ("pair_some", "5", "(5, Some(5))", "ok=[5, Some(5)]"),
            ("shared_pair", "9", "(9, Some(9))", "ok=[9, Some(9)]"),
        ],
    );
}

#[test]
fn other_value_positions_materialize_too() {
    both(
        "positions",
        &[
            ("match_arm_tuple", "5", "(5, 3)", "ok=[5, 3]"),
            ("call_arg_tuple", "5", "(5, 3)", "ok=[5, 3]"),
        ],
    );
    // 利用者定義の列挙子（評価器の表示。JS 側の列挙型の表示は driver が扱わないので、生成と実行の成功だけ確かめる）。
    let d = base("variant");
    assert_eq!(eval(&d, "variant_arg_tuple", "5"), "Wrap.Pair((5, 3))");
    let r = js(&d, "variant_arg_tuple", "5");
    assert!(r.starts_with("ok="), "{r}");
}

#[test]
fn aggregate_literals_materialize_in_any_value_position() {
    // 局所の関数値（クロージャ）の呼び出し引数と組み込みの引数（`Cell.new`・`Cell.set`）。
    // この枝の JS 出力はクロージャ・`Shared` が対象外なので、評価器だけで確かめる（JS 側の検証は組リテラルの型が揃うことで通る）。
    let d = base("cells");
    assert_eq!(eval(&d, "local_call", "5"), "(5, 3)");
    assert_eq!(eval(&d, "cell_new", "5"), "(5, 3)");
    assert_eq!(eval(&d, "cell_set", "5"), "(5, 3)");
}

#[test]
fn mixed_borrow_and_value_aggregates_copy_only_the_value_slot() {
    both("mixed", &[("mixed_pair", "5", "(5, 3)", "ok=[5, 3]")]);
}

#[test]
fn existing_borrow_semantics_are_unchanged() {
    both(
        "borrow",
        &[
            // 書き込みは元の一覧へ届く。
            ("write_through", "1", "7", "ok=7"),
            // 借用同士の組は参照のまま: a への書き込み 40 と ys の 6。
            ("borrow_tuple", "5", "46", "ok=46"),
        ],
    );
}
