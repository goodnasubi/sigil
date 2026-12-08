//! Issue #935（P2-4 後続）の試験: `memory.grow` の失敗を、内部 trap ではなく資源枯渇の停止（`ResourceExhausted`。種類・関数・行つき）として
//! 報告し、生きているブロックの cleanup（破棄）へ入る（ADR 0042「`memory.grow` 失敗の扱い」の改訂）。
//!
//! 生成物は `sigil build --emit wasm --trace-drops`（非 UI の入口の境界）。メモリは試験の host が小さい最大ページ数で作って渡す
//! （`sigil.memory` の最大より小さくできる）ので、数ページで枯渇する。確かめること: 停止の種類・関数・行、cleanup の破棄記録、
//! 停止後の `live_blocks` が 0（解放漏れなし）。メモリが足りる入力では停止しない。
//! SIR 評価器・JS 出力にはメモリの上限がないので、同じ入力は（枯渇せず）成功する。これは Wasm 出力だけの資源の制限であり、意味の差分として
//! ADR 0042 に記録した。**Node.js の成功はブラウザ対応を意味しない**。Node.js が無い環境では失敗する。
use std::path::{Path, PathBuf};
use std::process::Command;

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");

const SRC: &str = r#"module app.main
  targets browser
  trust none

struct Tracked {
  id: Int,
  name: String
}

fn fill(n: Int) -> Int
  intent "整数を n 個列へ足す。メモリが尽きたら資源枯渇で止まる"
  requires none
  ensures none
  effects none
{
  let t = Tracked { id: 7, name: "guard" };
  let mut xs = List.new();
  let mut i = 0;
  while i < n {
    xs.push(i);
    i = i + 1;
  }
  return xs.len() + t.id;
}

fn bytes_fill(n: Int) -> Int
  intent "バイトを n 個足す。メモリが尽きたら資源枯渇で止まる"
  requires none
  ensures none
  effects none
{
  let t = Tracked { id: 1, name: "owner" };
  let mut b = Bytes.new();
  let mut i = 0;
  while i < n {
    b.push(i);
    i = i + 1;
  }
  return b.byte_len() + t.id;
}

fn own_fill(n: Int) -> Int
  intent "所有する構造体を n 個列へ足す。足せなかった要素も破棄される"
  requires none
  ensures none
  effects none
{
  let mut xs = List.new();
  let mut i = 0;
  while i < n {
    xs.push(Tracked { id: i, name: "e" });
    i = i + 1;
  }
  return xs.len();
}

fn helper(xs: &mut List<Int>, n: Int) -> Int
  intent "呼ばれた側で列を伸ばす"
  requires none
  ensures none
  effects none
{
  let mut i = 0;
  while i < n {
    xs.push(i);
    i = i + 1;
  }
  return i;
}

fn outer(n: Int) -> Int
  intent "呼び出し側が所有物を持ったまま、呼ばれた側が枯渇する"
  requires none
  ensures none
  effects none
{
  let t = Tracked { id: 9, name: "outer" };
  let mut xs = List.new();
  let k = helper(&mut xs, n);
  return k + t.id;
}
"#;

const RUN: &str = r#"
import { readFileSync } from "node:fs";
const [file, n, maxPages, n2] = process.argv.slice(2);
const bytes = readFileSync(file);
const mod = new WebAssembly.Module(bytes);
const mm = JSON.parse(new TextDecoder().decode(WebAssembly.Module.customSections(mod, "sigil.memory")[0]));
const stops = JSON.parse(new TextDecoder().decode(WebAssembly.Module.customSections(mod, "sigil.stops")[0]));
const mem = new WebAssembly.Memory({ initial: mm.initial, maximum: Number(maxPages) });
const drops = []; let cur = [];
const x = new WebAssembly.Instance(mod, {
  sigil_host: { memory: mem },
  sigil_debug: { trace_byte: (b) => cur.push(b), trace_end: () => { drops.push(new TextDecoder().decode(Uint8Array.from(cur))); cur = []; } },
}).exports;
let res = null, trap = null;
try { res = String(x.entry(BigInt(n))); } catch (e) { trap = String(e); }
const s = x.stop.value;
const st = s === 0 ? null : stops.find((t) => t.id === s - 1);
console.log("res=" + res);
console.log("trap=" + trap);
console.log("stop=" + (st === null ? "none" : st.kind + " " + st.func + " " + st.line));
console.log("drops=" + drops.length + " " + drops.filter((d) => d.startsWith("Tracked")).length);
console.log("live=" + x.live_blocks());
if (n2 !== undefined) {
  let r2 = null, t2 = null;
  try { r2 = String(x.entry(BigInt(n2))); } catch (e) { t2 = String(e); }
  console.log("res2=" + r2);
  console.log("trap2=" + t2);
  console.log("stop2=" + (x.stop.value === 0 ? "none" : "some"));
}
"#;

struct Out {
    res: String,
    trap: String,
    stop: String,
    drops: (usize, usize),
    live: i64,
}

fn setup(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sigil_wasmex935_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("app")).unwrap();
    std::fs::write(d.join("app/main.sigil"), SRC).unwrap();
    std::fs::write(d.join("run.mjs"), RUN).unwrap();
    d
}

fn build(d: &Path, func: &str) {
    let o = Command::new(SIGIL)
        .current_dir(d)
        .args([
            "build",
            "--emit",
            "wasm",
            "--trace-drops",
            "--root",
            ".",
            "app/main.sigil",
            func,
            "-o",
            &format!("{func}.mjs"),
        ])
        .output()
        .unwrap();
    assert!(
        o.status.success(),
        "{func}: {}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
}

fn run(d: &Path, func: &str, n: i64, pages: u32) -> Out {
    run_raw(d, func, n, pages, None).0
}

/// `again` を指定すると、同じインスタンスで入口をもう一度呼び、(res2, trap2, stop2) も返す。
fn run_raw(d: &Path, func: &str, n: i64, pages: u32, again: Option<i64>) -> (Out, Vec<String>) {
    let mut args = vec![
        "run.mjs".to_string(),
        format!("{func}.wasm"),
        n.to_string(),
        pages.to_string(),
    ];
    if let Some(a) = again {
        args.push(a.to_string());
    }
    let o = Command::new("node")
        .args(&args)
        .current_dir(d)
        .output()
        .unwrap();
    assert!(
        o.status.success(),
        "node: {}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    let text = String::from_utf8_lossy(&o.stdout).to_string();
    let get = |k: &str| -> String {
        text.lines()
            .find_map(|l| l.strip_prefix(&format!("{k}=")))
            .unwrap_or_else(|| panic!("{k}: {text}"))
            .to_string()
    };
    let dr = get("drops");
    let mut it = dr.split(' ').map(|x| x.parse::<usize>().unwrap());
    let second = if again.is_some() {
        vec![get("res2"), get("trap2"), get("stop2")]
    } else {
        vec![]
    };
    (
        Out {
            res: get("res"),
            trap: get("trap"),
            stop: get("stop"),
            drops: (it.next().unwrap(), it.next().unwrap()),
            live: get("live").parse().unwrap(),
        },
        second,
    )
}

/// 数ページしか使えないメモリでも、足りる入力は停止しない。
#[test]
fn enough_memory_does_not_stop() {
    let d = setup("ok");
    build(&d, "fill");
    let r = run(&d, "fill", 100, 64);
    assert_eq!(r.res, "107");
    assert_eq!(r.stop, "none", "{}", r.stop);
    assert_eq!(r.trap, "null");
    assert_eq!(r.drops, (1, 1));
    assert_eq!(r.live, 0);
}

/// 列（`List`）の伸長が `memory.grow` の失敗に当たる: 資源枯渇の停止（関数・行つき）で cleanup へ入り、所有物が破棄される。
#[test]
fn list_growth_failure_is_resource_exhaustion_with_cleanup() {
    let d = setup("list");
    build(&d, "fill");
    let r = run(&d, "fill", 100_000_000, 64);
    assert_eq!(r.trap, "null", "内部 trap ではなく停止として報告される");
    assert_eq!(r.stop, "ResourceExhausted fill 20", "{}", r.stop);
    assert_eq!(r.drops.1, 1, "`Tracked` の破棄が 1 回記録される（cleanup）");
    assert_eq!(r.live, 0, "停止後に生きているブロックが残らない");
}

/// `Bytes` の伸長も同じ。
#[test]
fn bytes_growth_failure_is_resource_exhaustion_with_cleanup() {
    let d = setup("bytes");
    build(&d, "bytes_fill");
    let r = run(&d, "bytes_fill", 100_000_000, 64);
    assert_eq!(r.trap, "null");
    assert!(
        r.stop.starts_with("ResourceExhausted bytes_fill "),
        "{}",
        r.stop
    );
    assert_eq!(r.drops.1, 1);
    assert_eq!(r.live, 0);
}

/// 要素が所有する値のとき、足せなかった要素も、列に入っている要素も、すべて破棄される。
#[test]
fn owned_elements_are_all_dropped() {
    let d = setup("own");
    build(&d, "own_fill");
    let r = run(&d, "own_fill", 100_000_000, 64);
    assert_eq!(r.trap, "null");
    assert!(
        r.stop.starts_with("ResourceExhausted own_fill "),
        "{}",
        r.stop
    );
    assert!(r.drops.1 > 100, "入っていた要素の破棄: {:?}", r.drops);
    assert_eq!(r.live, 0, "足せなかった要素も含め、解放漏れがない");
}

/// 呼ばれた側で枯渇しても、停止は呼ばれた側の位置で報告され、呼び出し側の所有物も cleanup される。
#[test]
fn exhaustion_in_a_callee_unwinds_the_caller() {
    let d = setup("call");
    build(&d, "outer");
    let r = run(&d, "outer", 100_000_000, 64);
    assert_eq!(r.trap, "null");
    assert!(
        r.stop.starts_with("ResourceExhausted helper "),
        "{}",
        r.stop
    );
    assert_eq!(r.drops.1, 1, "呼び出し側の `Tracked` が破棄される");
    assert_eq!(r.live, 0);
}

/// 枯渇を経験したインスタンスでも、次の入口の呼び出しは前回の枯渇に引きずられない（`G_PRESSURE` は入口で戻る）。
#[test]
fn instance_is_reusable_after_exhaustion() {
    let d = setup("reuse");
    build(&d, "fill");
    let (first, second) = run_raw(&d, "fill", 100_000_000, 64, Some(100));
    assert_eq!(first.stop, "ResourceExhausted fill 20");
    assert_eq!(second, vec!["107", "null", "none"], "{second:?}");
}

/// 初期メモリに収まる小さなプログラムは、最大ページ数が初期ページ数に近くても停止しない（予備は初期メモリに含まれる）。
#[test]
fn small_program_fits_in_initial_memory() {
    let d = setup("initfit");
    build(&d, "fill");
    let init = {
        let o = Command::new("node")
            .args(["-e", "const m=require('fs').readFileSync('fill.wasm');const mod=new WebAssembly.Module(m);console.log(JSON.parse(new TextDecoder().decode(WebAssembly.Module.customSections(mod,'sigil.memory')[0])).initial)"])
            .current_dir(&d)
            .output()
            .unwrap();
        String::from_utf8_lossy(&o.stdout)
            .trim()
            .parse::<u32>()
            .unwrap()
    };
    let r = run(&d, "fill", 100, init + 1);
    assert_eq!(r.stop, "none", "{}", r.stop);
    assert_eq!(r.res, "107");
}
