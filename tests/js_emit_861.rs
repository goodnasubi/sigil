//! P2-1 段 1（Issue #861、ADR 0039）: `sigil build --emit js` の最小核の試験。
//!
//! - 同じソース・入口・引数を SIR 評価器と生成した `.mjs` で実行し、値・停止の種類（関数・行・`during`）・
//!   `console.log` の記録（回数・順序・文字列）を比較する。
//! - 段 1 の対応集合の外は生成前に拒否され、出力ファイルは作られず、既存の出力も上書きされない。
//! - 未知・矛盾した `--emit` は終了コード 1。`host.log` の欠落は実行前に拒否する。
//!
//! 実行環境の記録: 生成した ES module の実行には Node.js（`node`、ES module・BigInt）を使う。**Node.js の成功は
//! ブラウザ対応を意味しない**（ADR 0039 決定 6）。Chromium／Firefox／WebKit での確認は後続段の完了条件であり、
//! 本試験は行わない。Node.js が無い環境ではこの試験は失敗する（黙って読み飛ばさない）。

use sigil::exec::{Arg, Options, RunError};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");

/// 生成物を import して `invoke` を呼ぶ検証用の入口。結果は 1 行の JSON にして標準出力へ出す。
/// 引数: `<mjs> <モード> <引数>...`。引数は `i:123`・`b:true`・`u`・`raw:<JS 式>`。
const DRIVER: &str = r#"
import { pathToFileURL } from "node:url";
const [mjs, mode, ...rest] = process.argv.slice(2);
const mod = await import(pathToFileURL(mjs).href);
const logs = [];
let args = rest.map((a) => {
  if (a.startsWith("i:")) return BigInt(a.slice(2));
  if (a.startsWith("b:")) return a.slice(2) === "true";
  if (a === "u") return null;
  if (a.startsWith("raw:")) return eval(a.slice(4));
  throw new Error("bad arg " + a);
});
let host;
let rerun = null;
switch (mode) {
  case "ok": host = { log: (t) => { logs.push(t); } }; break;
  case "argget": host = { log: (t) => { logs.push(t); } }; args = Object.defineProperty([1n], "0", { get() { throw new Error("boom"); } }); break;
  case "argproxy": host = { log: (t) => { logs.push(t); } }; args = new Proxy([], { get() { throw new Error("boom"); } }); break;
  case "nohost": host = undefined; break;
  case "nolog": host = {}; break;
  case "getter": host = { get log() { throw new Error("boom"); } }; break;
  case "notfn": host = { log: 1 }; break;
  case "throws": host = { log: (t) => { logs.push(t); throw new Error("boom"); } }; break;
  case "throws_opaque": host = { log: (t) => { logs.push(t); throw Object.create(null); } }; break;
  case "promise": host = { log: (t) => { logs.push(t); return Promise.resolve(); } }; break;
  case "reenter": host = { log: (t) => { logs.push(t); rerun = mod.invoke(args, host); } }; break;
  default: throw new Error("bad mode " + mode);
}
const r = mod.invoke(args, host);
const show = (v) => (typeof v === "bigint" ? v.toString() : v === null ? "()" : String(v));
const out = { logs };
if (r.ok) out.ok = show(r.value);
else out.failure = r.failure;
if (rerun) out.rerun = rerun.failure ? rerun.failure.kind : "ok";
console.log(JSON.stringify(out));
"#;

fn base(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sigil_js861_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("app")).unwrap();
    std::fs::write(d.join("driver.mjs"), DRIVER).unwrap();
    d
}

fn module(body: &str, targets: &str) -> String {
    format!("module app.main\n  targets {targets}\n  trust none\n\n{body}")
}

fn write_main(dir: &Path, src: &str) -> PathBuf {
    let f = dir.join("app/main.sigil");
    std::fs::write(&f, src).unwrap();
    f
}

fn build_js(dir: &Path, func: &str, out: &Path) -> Output {
    Command::new(SIGIL)
        .current_dir(dir)
        .args(["build", "--emit", "js", "--root", "."])
        .arg("app/main.sigil")
        .arg(func)
        .arg("-o")
        .arg(out)
        .output()
        .unwrap()
}

/// 生成 JS を実行して、1 行の JSON（文字列）を返す。
fn run_js(dir: &Path, mjs: &Path, mode: &str, args: &[&str]) -> String {
    let o = Command::new("node")
        .arg(dir.join("driver.mjs"))
        .arg(mjs)
        .arg(mode)
        .args(args)
        .output()
        .expect("node（ES module の実行環境）が必要");
    assert!(
        o.status.success(),
        "node が失敗: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8(o.stdout).unwrap().trim().to_string()
}

/// JS 側の 1 行 JSON から、比較に使う正規形（値・停止・記録）を取り出す。
fn json_field(j: &str, key: &str) -> Option<String> {
    let k = format!("\"{key}\":");
    let i = j.find(&k)? + k.len();
    let rest = &j[i..];
    if let Some(r) = rest.strip_prefix('"') {
        Some(r[..r.find('"')?].to_string())
    } else if rest.starts_with('{') || rest.starts_with('[') {
        let (open, close) = if rest.starts_with('{') {
            ('{', '}')
        } else {
            ('[', ']')
        };
        let mut depth = 0;
        let mut in_str = false;
        for (n, c) in rest.char_indices() {
            match c {
                '"' => in_str = !in_str,
                c if c == open && !in_str => depth += 1,
                c if c == close && !in_str => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(rest[..=n].to_string());
                    }
                }
                _ => {}
            }
        }
        None
    } else {
        Some(rest.split([',', '}']).next()?.to_string())
    }
}

/// 評価器の結果の正規形: `ok <値> | <ログ>` または `stop <種類> <関数> <行> <during> | <ログ>`。
fn eval_norm(dir: &Path, func: &str, args: &[Arg]) -> String {
    let root = dir;
    let entry = dir.join("app/main.sigil");
    match sigil::ir_eval::run_project_with(root, &entry, func, args, &Options::captured()) {
        Ok(o) => format!(
            "ok {} | {:?}",
            o.value,
            o.output.lines().collect::<Vec<_>>()
        ),
        Err(f) => match f.error {
            RunError::Stop(s) => format!(
                "stop {:?} {} {} {} | {:?}",
                s.kind,
                s.func,
                s.line,
                s.during
                    .as_ref()
                    .map(|(f, c)| format!("{f}/{c:?}"))
                    .unwrap_or_else(|| "-".into()),
                f.output.lines().collect::<Vec<_>>()
            ),
            e => panic!("評価器が停止以外で失敗: {e}"),
        },
    }
}

fn js_norm(j: &str) -> String {
    let logs = json_field(j, "logs").unwrap();
    let logs: Vec<String> = if logs == "[]" {
        vec![]
    } else {
        logs[1..logs.len() - 1]
            .split(',')
            .map(|s| s.trim_matches('"').to_string())
            .collect()
    };
    if let Some(v) = json_field(j, "ok") {
        format!("ok {v} | {logs:?}")
    } else {
        let f = json_field(j, "failure").unwrap();
        assert_eq!(json_field(&f, "kind").as_deref(), Some("stop"), "{j}");
        let s = json_field(&f, "stop").unwrap();
        let during = match json_field(&s, "during").as_deref() {
            Some("null") | None => "-".to_string(),
            Some(d) => {
                let inner: Vec<&str> = d[1..d.len() - 1].split(',').collect();
                format!(
                    "{}/{}",
                    inner[0].trim_matches('"'),
                    inner[1].trim_matches('"')
                )
            }
        };
        format!(
            "stop {} {} {} {during} | {logs:?}",
            json_field(&s, "kind").unwrap(),
            json_field(&s, "func").unwrap(),
            json_field(&s, "line").unwrap(),
        )
    }
}

/// 同じ入口・引数を評価器と生成 JS で実行して一致を確かめ、評価器側の正規形を返す。
fn compare(tag: &str, src: &str, func: &str, cases: &[(Vec<Arg>, Vec<&str>)]) -> Vec<String> {
    let dir = base(tag);
    write_main(&dir, &module(src, "browser"));
    let mjs = dir.join("out.mjs");
    let b = build_js(&dir, func, &mjs);
    assert!(
        b.status.success(),
        "生成に失敗: {}",
        String::from_utf8_lossy(&b.stderr)
    );
    let mut all = vec![];
    for (a, js_args) in cases {
        let want = eval_norm(&dir, func, a);
        let got = js_norm(&run_js(&dir, &mjs, "ok", js_args));
        assert_eq!(got, want, "{tag}: 引数 {a:?}");
        all.push(want);
    }
    let _ = std::fs::remove_dir_all(&dir);
    all
}

fn int_case(n: i64) -> (Vec<Arg>, Vec<&'static str>) {
    // &'static str にするため文字列を漏らす（試験だけの用途）。
    let s: &'static str = Box::leak(format!("i:{n}").into_boxed_str());
    (vec![Arg::Int(n)], vec![s])
}

fn int2_case(a: i64, b: i64) -> (Vec<Arg>, Vec<&'static str>) {
    let x: &'static str = Box::leak(format!("i:{a}").into_boxed_str());
    let y: &'static str = Box::leak(format!("i:{b}").into_boxed_str());
    (vec![Arg::Int(a), Arg::Int(b)], vec![x, y])
}

const LOOP_SRC: &str = r#"pub fn add(a: Int, b: Int) -> Int
  intent "加算"
  requires none
  ensures none
  effects none
{
  return a + b;
}

pub fn main(n: Int) -> Int
  intent "和を表示して返す"
  requires none
  ensures none
  effects console
{
  let mut i = 0;
  let mut s = 0;
  while i < n {
    s = add(s, i * 2);
    i = i + 1;
  }
  console.log(&s);
  if s > 10 && n != 3 {
    return s;
  } else {
    return 0 - s;
  }
}
"#;

#[test]
fn loop_call_and_log_match_evaluator() {
    let cases: Vec<_> = [0, 1, 3, 5, 100].into_iter().map(int_case).collect();
    let r = compare("loop", LOOP_SRC, "main", &cases);
    assert_eq!(r[3], "ok 20 | [\"20\"]");
}

const ARITH_SRC: &str = r#"pub fn calc(a: Int, b: Int) -> Int
  intent "四則"
  requires none
  ensures none
  effects none
{
  return a * b - a / b + a % b;
}

pub fn bits(a: Int, b: Int) -> Int
  intent "ビット演算"
  requires none
  ensures none
  effects none
{
  return (a & b) | (a ^ b);
}

pub fn shl(a: Int, b: Int) -> Int
  intent "左シフト"
  requires none
  ensures none
  effects none
{
  return a << b;
}

pub fn shr(a: Int, b: Int) -> Int
  intent "論理右シフト"
  requires none
  ensures none
  effects none
{
  return a >> b;
}

pub fn neg(a: Int) -> Int
  intent "符号反転"
  requires none
  ensures none
  effects none
{
  return 0 - a;
}

pub fn compl(a: Int) -> Int
  intent "ビット反転"
  requires none
  ensures none
  effects none
{
  return ~a;
}

pub fn cmp(a: Int, b: Int) -> Bool
  intent "比較"
  requires none
  ensures none
  effects none
{
  return a < b || (a == b && a != 0) || a >= 100;
}
"#;

const MAX: i64 = i64::MAX;
const MIN: i64 = i64::MIN;

#[test]
fn checked_arithmetic_matches_evaluator() {
    let pairs = [
        (7, 3),
        (-7, 3),
        (7, -3),
        (-7, -3),
        (0, 5),
        (5, 0),
        (MAX, 1),
        (MAX, -1),
        (MIN, -1),
        (MIN, 1),
        (MAX, MAX),
        (MIN, MIN),
        (1 << 53, (1 << 53) + 1),
        ((1 << 53) + 1, 3),
        (3037000500, 3037000500),
        (-3037000500, 3037000500),
    ];
    let cases: Vec<_> = pairs.iter().map(|&(a, b)| int2_case(a, b)).collect();
    let r = compare("arith", ARITH_SRC, "calc", &cases);
    assert!(r.iter().any(|x| x.starts_with("stop Overflow")));
    assert!(r.iter().any(|x| x.starts_with("stop DivisionByZero")));
    assert!(r.iter().any(|x| x.starts_with("ok ")));
    compare("bits", ARITH_SRC, "bits", &cases);
    compare("cmp", ARITH_SRC, "cmp", &cases);
}

#[test]
fn shifts_match_evaluator_for_all_widths() {
    let mut cases = vec![];
    for sh in [-1, 0, 1, 31, 32, 62, 63, 64, 65] {
        for v in [1, -1, MAX, MIN, 0x1234_5678_9abc_def0] {
            cases.push(int2_case(v, sh));
        }
    }
    let l = compare("shl", ARITH_SRC, "shl", &cases);
    let r = compare("shr", ARITH_SRC, "shr", &cases);
    assert!(l.iter().any(|x| x.starts_with("stop ")) && l.iter().any(|x| x.starts_with("ok ")));
    assert!(r.iter().any(|x| x.starts_with("stop ")) && r.iter().any(|x| x.starts_with("ok ")));
}

#[test]
fn negation_and_complement_match_evaluator() {
    let cases: Vec<_> = [0, 1, -1, MAX, MIN, MIN + 1]
        .into_iter()
        .map(int_case)
        .collect();
    compare("neg", ARITH_SRC, "neg", &cases);
    compare("compl", ARITH_SRC, "compl", &cases);
}

const CONTRACT_SRC: &str = r#"pub fn half(n: Int) -> Int
  intent "偶数の半分"
  requires n >= 0
  ensures result * 2 <= n
  effects none
{
  return n / 2;
}

pub fn wrong(n: Int) -> Int
  intent "ensures を破る"
  requires none
  ensures result == n
  effects none
{
  return n + 1;
}

pub fn use_half(n: Int) -> Int
  intent "呼び出し側"
  requires none
  ensures none
  effects none
{
  return half(n) + wrong(0);
}

pub fn only_half(n: Int) -> Int
  intent "requires 違反の試験"
  requires none
  ensures none
  effects none
{
  return half(n);
}
"#;

#[test]
fn contract_stops_match_evaluator() {
    let cases: Vec<_> = [4, 0, -1].into_iter().map(int_case).collect();
    let r = compare("contract_half", CONTRACT_SRC, "only_half", &cases);
    assert!(r[0].starts_with("ok 2"));
    assert!(r[2].starts_with("stop RequiresViolated"));
    let r = compare("contract_wrong", CONTRACT_SRC, "use_half", &cases);
    assert!(r[0].starts_with("stop EnsuresViolated"));
}

const LOG_SRC: &str = r#"pub fn yes(n: Int) -> Bool
  intent "表示して真を返す"
  requires none
  ensures none
  effects console
{
  console.log(&n);
  return true;
}

pub fn no(n: Int) -> Bool
  intent "表示して偽を返す"
  requires none
  ensures none
  effects console
{
  console.log(&n);
  return false;
}

pub fn nothing(n: Int)
  intent "Unit を返す"
  requires none
  ensures none
  effects console
{
  console.log(&n);
}

pub fn main(a: Bool, b: Int) -> Bool
  intent "短絡と記録の順序"
  requires none
  ensures none
  effects console
{
  console.log(&a);
  let u = nothing(b);
  console.log(&u);
  let x = no(1) && yes(2);
  let y = yes(3) || no(4);
  let z = no(5) || yes(6);
  console.log(&!x);
  if y && z && a {
    return !x;
  }
  return false;
}
"#;

#[test]
fn short_circuit_bool_unit_and_log_order_match_evaluator() {
    let cases = [
        (vec![Arg::Bool(true), Arg::Int(9)], vec!["b:true", "i:9"]),
        (
            vec![Arg::Bool(false), Arg::Int(-9)],
            vec!["b:false", "i:-9"],
        ),
    ];
    let r = compare("log", LOG_SRC, "main", &cases);
    assert_eq!(
        r[0],
        "ok true | [\"true\", \"9\", \"()\", \"1\", \"3\", \"5\", \"6\", \"true\"]"
    );
}

#[test]
fn unit_entry_matches_evaluator() {
    let cases = [int_case(7)];
    let r = compare("unit_entry", LOG_SRC, "nothing", &cases);
    assert_eq!(r[0], "ok () | [\"7\"]");
}

const REC_SRC: &str = r#"pub fn fact(n: Int) -> Int
  intent "階乗（Int を越えると停止）"
  requires n >= 0
  ensures none
  effects none
{
  if n <= 1 {
    return 1;
  }
  return n * fact(n - 1);
}

pub fn depth(n: Int) -> Int
  intent "深い再帰（JS の呼び出しスタックに依存しない）"
  requires n >= 0
  ensures none
  effects none
{
  if n == 0 {
    return 0;
  }
  return 1 + depth(n - 1);
}

pub fn forever(n: Int) -> Int
  intent "止まらない再帰"
  requires none
  ensures none
  effects none
{
  return forever(n + 1) + 1;
}
"#;

#[test]
fn recursion_matches_evaluator() {
    let cases: Vec<_> = [0, 1, 5, 20, 21, 25].into_iter().map(int_case).collect();
    let r = compare("fact", REC_SRC, "fact", &cases);
    assert_eq!(r[3], "ok 2432902008176640000 | []");
    assert!(r[4].starts_with("stop Overflow"));
    // JS の呼び出しスタック（約 1 万段）を越える深さでも、枠の積み山なので動く。
    let r = compare("depth", REC_SRC, "depth", &[int_case(50_000)]);
    assert_eq!(r[0], "ok 50000 | []");
}

#[test]
fn stack_exhaustion_is_a_stop_with_the_same_kind_and_function() {
    let dir = base("forever");
    write_main(&dir, &module(REC_SRC, "browser"));
    let mjs = dir.join("out.mjs");
    assert!(build_js(&dir, "forever", &mjs).status.success());
    let got = js_norm(&run_js(&dir, &mjs, "ok", &["i:0"]));
    let want = eval_norm(&dir, "forever", &[Arg::Int(0)]);
    // 止まる再帰の深さは比較しない（ADR 0039 決定 3）。種類・関数・行は同じ。
    assert!(want.starts_with("stop StackExhausted forever"), "{want}");
    assert_eq!(got, want);
    let _ = std::fs::remove_dir_all(&dir);
}

// ---- 生成前診断（負例） ----

fn reject(tag: &str, src: &str, targets: &str, func: &str) -> String {
    let dir = base(tag);
    write_main(&dir, &module(src, targets));
    let out = dir.join("out.mjs");
    let before = "// 既存の出力\n";
    std::fs::write(&out, before).unwrap();
    let b = build_js(&dir, func, &out);
    assert_eq!(
        b.status.code(),
        Some(1),
        "{tag}: {}",
        String::from_utf8_lossy(&b.stderr)
    );
    assert_eq!(
        std::fs::read_to_string(&out).unwrap(),
        before,
        "{tag}: 既存の出力を上書きした"
    );
    let leftovers: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".tmp"))
        .collect();
    assert!(
        leftovers.is_empty(),
        "{tag}: 一時ファイルが残った {leftovers:?}"
    );
    // 新規の出力先なら作られない。
    let fresh = dir.join("fresh.mjs");
    let b2 = build_js(&dir, func, &fresh);
    assert_eq!(b2.status.code(), Some(1));
    assert!(!fresh.exists(), "{tag}: 部分的な出力を残した");
    let msg = String::from_utf8_lossy(&b.stderr).into_owned();
    let _ = std::fs::remove_dir_all(&dir);
    msg
}

/// 実行時には通らない分岐（`if false`）にある未対応でも、閉包内にあれば拒否する。
fn dead_branch(body: &str, effects: &str, extra_fn: &str) -> String {
    format!(
        "{extra_fn}pub fn main(n: Int) -> Int\n  intent \"未対応を含む\"\n  requires none\n  ensures none\n  effects {effects}\n{{\n  if n == 123456 {{\n{body}\n  }}\n  return n;\n}}\n"
    )
}

#[test]
fn unsupported_types_and_operations_are_rejected_before_writing() {
    let cases: Vec<(&str, String)> = vec![
        (
            "closure_mut_capture",
            dead_branch("    let mut c = 0;\n    let mut xs = List.new();\n    xs.push(1);\n    let ys = xs.map(|d| { c = c + d; return d; });\n    console.log(&(c + ys.len()));", "console", ""),
        ),
        (
            "mut_borrow",
            dead_branch("    let mut c = 1;\n    bump(&mut c);", "none", "pub fn bump(c: &mut Int)\n  intent \"何もしない\"\n  requires none\n  ensures none\n  effects none\n{\n  return;\n}\n\n"),
        ),
        (
            "task_effect",
            dead_branch("    task.yield();", "task.suspend", ""),
        ),
    ];
    let mut bad = vec![];
    for (tag, src) in cases {
        let msg = reject(&format!("rej_{tag}"), &src, "browser", "main");
        // 検査エラー（型エラー）ではなく、出力未対応として拒否されること。
        if !msg.contains("出力未対応（出力先 js）") {
            bad.push(format!("{tag}: {msg}"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn server_only_effects_are_rejected_before_writing() {
    // `browser` の入口は通常の targets 検査が `fs`・`env` を拒否する。`server` だけの入口は JS を作れない。
    let fs = dead_branch(
        "    let p = Path.new(\"a\");\n    let r = fs.read(&p);",
        "fs.read(p)",
        "",
    );
    let env = dead_branch("    let v = env.get(&\"HOME\");", "env", "");
    for (tag, src, targets) in [
        ("fs_browser", &fs, "browser"),
        ("env_browser", &env, "browser"),
        ("fs_server", &fs, "server"),
        ("env_server", &env, "server"),
    ] {
        let msg = reject(tag, src, targets, "main");
        assert!(!msg.is_empty(), "{tag}");
    }
}

#[test]
fn unsupported_diagnostic_names_function_chain_and_target() {
    let src = r#"pub fn helper(n: Int) -> Int
  intent "文字列を使う補助"
  requires none
  ensures none
  effects none
{
  let mut xs = List.new();
  xs.push(1);
  let mut c = 0;
  let ys = xs.map(|d| { c = c + d; return d; });
  return n + ys.len();
}

pub fn main(n: Int) -> Int
  intent "入口"
  requires none
  ensures none
  effects none
{
  if n == 99 {
    return helper(n);
  }
  return n;
}
"#;
    let msg = reject("diag", src, "browser", "main");
    assert!(msg.contains("出力未対応（出力先 js）"), "{msg}");
    assert!(msg.contains("`helper`"), "{msg}");
    assert!(msg.contains("main → helper"), "{msg}");
}

#[test]
fn unsupported_entry_signature_is_rejected() {
    let s = "pub fn main(xs: &List<Int>) -> Int\n  intent \"一覧の引数\"\n  requires none\n  ensures none\n  effects none\n{\n  return 1;\n}\n";
    let msg = reject("entry_list", s, "browser", "main");
    assert!(msg.contains("入口の引数"), "{msg}");
    let s = "pub fn main(f: fn(Int) -> Int) -> Int\n  intent \"関数値の引数\"\n  requires none\n  ensures none\n  effects none\n{\n  return 1;\n}\n";
    let msg = reject("entry_fn", s, "browser", "main");
    assert!(msg.contains("入口の引数"), "{msg}");
}

#[test]
fn refined_entry_signature_is_checked() {
    // 段 6（Issue #874）で入口の篩型は対応済み: 引数は入口実行前に検査され、戻り値は基底型の表現で渡る。
    let head = "pub type Positive = Int where self > 0;\n\n";
    let f = |sig: &str| {
        format!("{head}pub fn main{sig}\n  intent \"篩型の入口\"\n  requires none\n  ensures none\n  effects none\n{{\n  return 1;\n}}\n")
    };
    let dir = base("refined_param");
    write_main(&dir, &module(&f("(n: Positive) -> Int"), "browser"));
    let out = dir.join("o.mjs");
    let r = build_js(&dir, "main", &out);
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    assert!(run_js(&dir, &out, "ok", &["i:5"]).contains("\"ok\":\"1\""));
    assert!(run_js(&dir, &out, "ok", &["i:0"]).contains("\"kind\":\"entry\""));
    let _ = std::fs::remove_dir_all(&dir);

    let dir = base("refined_ret");
    write_main(&dir, &module(&f("(n: Int) -> Positive"), "browser"));
    let out = dir.join("o.mjs");
    let r = build_js(&dir, "main", &out);
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn entry_without_browser_target_is_rejected() {
    let s = "pub fn main(n: Int) -> Int\n  intent \"サーバー専用\"\n  requires none\n  ensures none\n  effects none\n{\n  return n;\n}\n";
    let msg = reject("server_only", s, "server", "main");
    assert!(msg.contains("browser"), "{msg}");
}

#[test]
fn missing_entry_and_syntax_errors_exit_1_without_output() {
    let msg = reject("no_entry", LOOP_SRC, "browser", "nothing_here");
    assert!(msg.contains("nothing_here"), "{msg}");
    let msg = reject("syntax", "pub fn main( {", "browser", "main");
    assert!(!msg.is_empty());
}

// ---- CLI ----

fn cli(dir: &Path, args: &[&str]) -> Output {
    Command::new(SIGIL)
        .current_dir(dir)
        .arg("build")
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn emit_option_errors_exit_1() {
    let dir = base("cli");
    write_main(&dir, &module(LOOP_SRC, "browser"));
    let out = dir.join("o.mjs");
    let o = out.to_str().unwrap();
    let cases: Vec<Vec<&str>> = vec![
        vec!["--emit", "wasm", "app/main.sigil", "main", "-o", o],
        vec!["--emit", "", "app/main.sigil", "main", "-o", o],
        vec![
            "--emit",
            "js",
            "--emit",
            "native",
            "app/main.sigil",
            "main",
            "-o",
            o,
        ],
        vec![
            "--emit",
            "js",
            "--emit",
            "js",
            "app/main.sigil",
            "main",
            "-o",
            o,
        ],
        vec![
            "--emit",
            "native",
            "--emit",
            "js",
            "app/main.sigil",
            "main",
            "-o",
            o,
        ],
        vec![
            "--emit",
            "js",
            "--raw-argv",
            "app/main.sigil",
            "main",
            "-o",
            o,
        ],
        vec![
            "--emit",
            "js",
            "--trust-base",
            "x.y",
            "app/main.sigil",
            "main",
            "-o",
            o,
        ],
    ];
    for c in cases {
        let r = cli(&dir, &c);
        assert_eq!(
            r.status.code(),
            Some(1),
            "{c:?}: {}",
            String::from_utf8_lossy(&r.stderr)
        );
        assert!(!out.exists(), "{c:?}: 出力ができた");
    }
    // 正常系
    let r = cli(
        &dir,
        &[
            "--emit",
            "js",
            "--root",
            ".",
            "app/main.sigil",
            "main",
            "-o",
            o,
        ],
    );
    assert_eq!(
        r.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&r.stderr)
    );
    assert!(out.exists());
    // 段 6（Issue #874）で `--emit js --trace-drops` は受け付ける。
    let r = cli(
        &dir,
        &[
            "--emit",
            "js",
            "--trace-drops",
            "--root",
            ".",
            "app/main.sigil",
            "main",
            "-o",
            o,
        ],
    );
    assert_eq!(
        r.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&r.stderr)
    );
    assert!(out.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn emit_native_is_explicit_default() {
    let dir = base("native");
    write_main(&dir, &module(LOOP_SRC, "browser"));
    let a = dir.join("a.out");
    let b = dir.join("b.out");
    let ra = cli(
        &dir,
        &[
            "--root",
            ".",
            "app/main.sigil",
            "main",
            "-o",
            a.to_str().unwrap(),
        ],
    );
    let rb = cli(
        &dir,
        &[
            "--emit",
            "native",
            "--root",
            ".",
            "app/main.sigil",
            "main",
            "-o",
            b.to_str().unwrap(),
        ],
    );
    assert_eq!(
        ra.status.code(),
        rb.status.code(),
        "{}",
        String::from_utf8_lossy(&rb.stderr)
    );
    assert_eq!(a.exists(), b.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

// ---- ホスト境界 ----

fn built(tag: &str, src: &str, func: &str) -> (PathBuf, PathBuf) {
    let dir = base(tag);
    write_main(&dir, &module(src, "browser"));
    let mjs = dir.join("out.mjs");
    let b = build_js(&dir, func, &mjs);
    assert!(b.status.success(), "{}", String::from_utf8_lossy(&b.stderr));
    (dir, mjs)
}

#[test]
fn missing_or_invalid_host_log_is_rejected_before_running() {
    let (dir, mjs) = built("host_missing", LOOP_SRC, "main");
    for mode in ["nohost", "nolog", "notfn", "getter", "argget", "argproxy"] {
        let j = run_js(&dir, &mjs, mode, &["i:5"]);
        assert_eq!(json_field(&j, "logs").as_deref(), Some("[]"), "{mode}: {j}");
        let f = json_field(&j, "failure").unwrap();
        assert_eq!(
            json_field(&f, "kind").as_deref(),
            Some("entry"),
            "{mode}: {j}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn host_log_that_throws_returns_promise_or_reenters_is_a_host_failure() {
    let (dir, mjs) = built("host_fail", LOOP_SRC, "main");
    for mode in ["throws", "throws_opaque", "promise", "reenter"] {
        let j = run_js(&dir, &mjs, mode, &["i:5"]);
        let f = json_field(&j, "failure").unwrap_or_else(|| panic!("{mode}: {j}"));
        assert_eq!(
            json_field(&f, "kind").as_deref(),
            Some("host"),
            "{mode}: {j}"
        );
        assert_eq!(
            json_field(&j, "logs").as_deref(),
            Some("[\"20\"]"),
            "{mode}: {j}"
        );
    }
    let j = run_js(&dir, &mjs, "reenter", &["i:5"]);
    assert_eq!(json_field(&j, "rerun").as_deref(), Some("host"), "{j}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn invalid_entry_arguments_are_rejected_before_running() {
    let (dir, mjs) = built("bad_args", LOOP_SRC, "main");
    let cases: Vec<Vec<&str>> = vec![
        vec![],
        vec!["i:1", "i:2"],
        vec!["b:true"],
        vec!["u"],
        vec!["raw:5"],
        vec!["raw:5.5"],
        vec!["raw:2n ** 63n"],
        vec!["raw:-(2n ** 63n) - 1n"],
    ];
    for c in cases {
        let j = run_js(&dir, &mjs, "ok", &c);
        let f = json_field(&j, "failure").unwrap_or_else(|| panic!("{c:?}: {j}"));
        assert_eq!(
            json_field(&f, "kind").as_deref(),
            Some("entry"),
            "{c:?}: {j}"
        );
        assert_eq!(json_field(&j, "logs").as_deref(), Some("[]"), "{c:?}: {j}");
    }
    // 範囲の端は受け付ける。
    let j = run_js(&dir, &mjs, "ok", &["raw:-(2n ** 63n)"]);
    assert!(json_field(&j, "ok").is_some(), "{j}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn generated_module_is_self_contained() {
    let (dir, mjs) = built("self_contained", LOOP_SRC, "main");
    let text = std::fs::read_to_string(&mjs).unwrap();
    for banned in [
        "import ",
        "require(",
        "eval(",
        "Function(",
        "process.",
        "console.",
        "WebAssembly",
        "await ",
    ] {
        assert!(!text.contains(banned), "生成物が {banned} を含む");
    }
    assert!(text.contains("export function invoke(args, host)"));
    let _ = std::fs::remove_dir_all(&dir);
}
