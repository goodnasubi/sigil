//! P2-4 段 1（Issue #915、ADR 0042）: Wasm 出力器の骨格と最小核の試験。
//!
//! - 同じソース・入口・引数を SIR 評価器と、生成した Wasm（Node.js の `WebAssembly.validate`／`instantiate`）で実行し、
//!   値と停止の種類・関数・行を比較する。検査算術の失敗（オーバーフロー・0 除算など）は engine の trap ではなく
//!   大域 `stop` 経由の停止として現れ、engine の trap（スタックの枯渇）と区別できる。
//! - 段 1 の対応集合の外は生成前に拒否され、診断に出力先 wasm・位置・関数が入る。
//! - 同じ入力は同じバイト列で、import が無く、`memory`／`table` を export しない。
//!
//! 実行環境の記録: Wasm の検証と実行には Node.js（`node`、`WebAssembly`）を使う。**Node.js の成功はブラウザ対応を
//! 意味しない**（ADR 0042 決定 7）。Chromium／Firefox／WebKit での確認は後続段の完了条件であり、本試験は行わない。
//! Node.js が無い環境ではこの試験は失敗する（黙って読み飛ばさない）。

use sigil::codegen::wasm::{generate, WasmBuildError};
use sigil::exec::{Arg, RunError};
use std::path::PathBuf;
use std::process::Command;

/// `<wasm> <戻りの型 i|f|b|u> <引数>...` を受け、1 行の JSON を出す。引数は `i:`・`f:`・`b:`。
const DRIVER: &str = r#"
import { readFileSync } from "node:fs";
const [file, ret, ...rest] = process.argv.slice(2);
const bytes = readFileSync(file);
const valid = WebAssembly.validate(bytes);
const mod = new WebAssembly.Module(bytes);
const imports = WebAssembly.Module.imports(mod).length;
const exports = WebAssembly.Module.exports(mod).map((e) => e.name + ":" + e.kind).join(",");
const cases = [[]];
for (const a of rest) { if (a === "--") cases.push([]); else cases[cases.length - 1].push(a); }
for (const c of cases) {
  const out = { valid, imports, exports };
  const inst = new WebAssembly.Instance(mod, {});
  const args = c.filter((a) => a !== "u").map((a) => {
    if (a.startsWith("i:")) return BigInt(a.slice(2));
    if (a.startsWith("f:")) return Number(a.slice(2));
    if (a.startsWith("b:")) return a.slice(2) === "true" ? 1 : 0;
    throw new Error("bad arg " + a);
  });
  try {
    const v = inst.exports.entry(...args);
    const s = inst.exports.stop.value;
    if (s !== 0) out.stop = s - 1;
    else out.ok = ret === "i" ? v.toString() : ret === "f" ? String(v) : ret === "b" ? String(v !== 0) : "()";
  } catch (e) {
    out.trap = String(e && e.constructor && e.constructor.name);
  }
  console.log(JSON.stringify(out));
}
"#;

fn base(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sigil_wasm915_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("driver.mjs"), DRIVER).unwrap();
    d
}

fn module(body: &str) -> String {
    format!("module app.main\n  targets browser\n  trust none\n\n{body}")
}

fn run_node(dir: &std::path::Path, wasm: &[u8], ret: &str, args: &[String]) -> String {
    let f = dir.join("m.wasm");
    std::fs::write(&f, wasm).unwrap();
    let o = Command::new("node")
        .arg(dir.join("driver.mjs"))
        .arg(&f)
        .arg(ret)
        .args(args)
        .output()
        .expect("node（WebAssembly の実行環境）が必要");
    assert!(
        o.status.success(),
        "node が失敗: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8(o.stdout).unwrap().trim().to_string()
}

/// 複数の引数の組を 1 回の node で実行する（組ごとに 1 行の JSON）。
fn run_node_many(
    dir: &std::path::Path,
    wasm: &[u8],
    ret: &str,
    cases: &[Vec<String>],
) -> Vec<String> {
    let mut args: Vec<String> = vec![];
    for (i, c) in cases.iter().enumerate() {
        if i > 0 {
            args.push("--".into());
        }
        args.extend(c.iter().cloned());
    }
    run_node(dir, wasm, ret, &args)
        .lines()
        .map(|l| l.to_string())
        .collect()
}

fn field(j: &str, key: &str) -> Option<String> {
    let k = format!("\"{key}\":");
    let i = j.find(&k)? + k.len();
    let rest = &j[i..];
    if let Some(r) = rest.strip_prefix('"') {
        Some(r[..r.find('"')?].to_string())
    } else {
        Some(rest.split([',', '}']).next()?.to_string())
    }
}

fn arg_text(a: &Arg) -> String {
    match a {
        Arg::Int(n) => format!("i:{n}"),
        Arg::Float(x) => format!("f:{x:?}"),
        Arg::Bool(b) => format!("b:{b}"),
        _ => panic!("段 1 の引数ではない"),
    }
}

/// 評価器の結果の正規形（`ok <値>` または `stop <種類> <関数> <行>`）。
fn eval_norm(src: &str, args: &[Arg]) -> String {
    match sigil::ir_eval::run_sources(&[src], "main", args) {
        Ok(o) => format!("ok {}", o.value),
        Err(f) => match f.error {
            RunError::Stop(s) => format!("stop {:?} {} {}", s.kind, s.func, s.line),
            e => panic!("評価器が停止以外で失敗: {e}"),
        },
    }
}

/// 生成した Wasm の結果の正規形（引数の組ごと）。停止は停止地点の表から評価器と同じ形にする。
fn wasm_norms(dir: &std::path::Path, src: &str, ret: &str, cases: &[Vec<Arg>]) -> Vec<String> {
    let p = sigil::ir_eval::lower_sources(&[src], "main").expect("SIR にできる");
    sigil::verify::verify(&p).expect("SIR の検証");
    let bytes = generate(&p).expect("Wasm を生成できる");
    let texts: Vec<Vec<String>> = cases
        .iter()
        .map(|a| a.iter().map(arg_text).collect())
        .collect();
    let lines = run_node_many(dir, &bytes, ret, &texts);
    assert_eq!(lines.len(), cases.len());
    lines
        .iter()
        .map(|j| {
            assert_eq!(field(j, "valid").as_deref(), Some("true"), "{j}");
            if let Some(id) = field(j, "stop") {
                let s = &p.stop_sites[id.parse::<usize>().unwrap()];
                format!("stop {:?} {} {}", s.kind, s.func, s.line)
            } else if let Some(v) = field(j, "ok") {
                format!("ok {v}")
            } else {
                panic!("trap（停止ではない）: {j}")
            }
        })
        .collect()
}

/// 値の比較。Float は文字列化の差（段 1 の対象外）を避けるため数値として比べる。
fn same(want: &str, got: &str, float: bool) -> bool {
    if float {
        if let (Some(a), Some(b)) = (want.strip_prefix("ok "), got.strip_prefix("ok ")) {
            return a.parse::<f64>().unwrap().to_bits() == b.parse::<f64>().unwrap().to_bits();
        }
    }
    want == got
}

fn check(tag: &str, body: &str, ret: &str, cases: &[Vec<Arg>]) -> Vec<String> {
    let dir = base(tag);
    let src = module(body);
    let got = wasm_norms(&dir, &src, ret, cases);
    let mut all = vec![];
    for (a, got) in cases.iter().zip(&got) {
        let want = eval_norm(&src, a);
        assert!(
            same(&want, got, ret == "f"),
            "{tag}: 引数 {a:?}: 評価器 {want} / Wasm {got}"
        );
        all.push(want);
    }
    let _ = std::fs::remove_dir_all(&dir);
    all
}

fn ints(v: &[i64]) -> Vec<Arg> {
    v.iter().map(|n| Arg::Int(*n)).collect()
}

const HDR: &str = "  intent \"試験\"\n  requires none\n  ensures none\n  effects none\n";

#[test]
fn core_int_loop_and_calls() {
    let body = format!(
        "pub fn add(a: Int, b: Int) -> Int\n{HDR}{{\n  return a + b;\n}}\n\npub fn main(n: Int) -> Int\n{HDR}{{\n  let mut i = 0;\n  let mut s = 0;\n  while i < n {{\n    s = add(s, i * 2);\n    i = i + 1;\n  }}\n  if s > 10 && n != 3 {{\n    return s;\n  }} else {{\n    return 0 - s;\n  }}\n}}\n"
    );
    let r = check(
        "loop",
        &body,
        "i",
        &[
            ints(&[0]),
            ints(&[3]),
            ints(&[4]),
            ints(&[100]),
            ints(&[-5]),
        ],
    );
    assert!(r.contains(&"ok 9900".to_string()), "{r:?}");
}

#[test]
fn core_bool_float_unit() {
    let body = format!(
        "pub fn main(a: Float, b: Float) -> Float\n{HDR}{{\n  let c = a * b + 0.5;\n  if c > 2.0 || a == b {{\n    return c / 2.0 - a;\n  }}\n  return 0.0 - c;\n}}\n"
    );
    check(
        "float",
        &body,
        "f",
        &[
            vec![Arg::Float(1.5), Arg::Float(2.0)],
            vec![Arg::Float(0.25), Arg::Float(0.5)],
            vec![Arg::Float(2.0), Arg::Float(2.0)],
        ],
    );
    let body = format!(
        "pub fn main(x: Bool, y: Bool) -> Bool\n{HDR}{{\n  return (!x && y) || (x == y);\n}}\n"
    );
    let mut cases = vec![];
    for x in [false, true] {
        for y in [false, true] {
            cases.push(vec![Arg::Bool(x), Arg::Bool(y)]);
        }
    }
    check("bool", &body, "b", &cases);
    let body = format!(
        "fn noop(x: Int) -> Unit\n{HDR}{{\n  let y = x + 1;\n}}\n\npub fn main(n: Int) -> Unit\n{HDR}{{\n  noop(n);\n}}\n"
    );
    check("unit", &body, "u", &[ints(&[1]), ints(&[i64::MAX])]);
}

/// 検査算術 1 種の全組を評価器と比べる（演算ごとに別の試験にして並列に走らせる）。
fn checked_op(tag: &str, op: &str, avals: &[i64], bvals: &[i64]) {
    let body = format!("pub fn main(a: Int, b: Int) -> Int\n{HDR}{{\n  return a {op} b;\n}}\n");
    let mut cases = vec![];
    for a in avals {
        for b in bvals {
            cases.push(ints(&[*a, *b]));
        }
    }
    let r = check(tag, &body, "i", &cases);
    // 停止の経路を実際に通っている（全部が成功では試験にならない）。
    assert!(
        r.iter().any(|s| s.starts_with("stop ")),
        "{tag}: 停止の例がない"
    );
    assert!(
        r.iter().any(|s| s.starts_with("ok ")),
        "{tag}: 成功の例がない"
    );
}

const WIDE: [i64; 6] = [0, 1, -1, i64::MAX, i64::MIN, 3037000500];
const DIVS: [i64; 5] = [0, 1, -1, i64::MAX, i64::MIN];

#[test]
fn checked_add() {
    checked_op("add", "+", &WIDE, &WIDE);
}
#[test]
fn checked_sub() {
    checked_op("sub", "-", &WIDE, &WIDE);
}
#[test]
fn checked_mul() {
    checked_op("mul", "*", &WIDE, &WIDE);
}
#[test]
fn checked_div() {
    checked_op("div", "/", &DIVS, &DIVS);
}
#[test]
fn checked_rem() {
    checked_op("rem", "%", &DIVS, &DIVS);
}
#[test]
fn checked_shl() {
    checked_op(
        "shl",
        "<<",
        &[1, -1, i64::MAX, i64::MIN],
        &[0, 1, 63, 64, -1],
    );
}
#[test]
fn checked_shr() {
    checked_op(
        "shr",
        ">>",
        &[1, -1, i64::MAX, i64::MIN],
        &[0, 1, 63, 64, -1],
    );
}

#[test]
fn stop_kinds_are_distinguished() {
    let n = i64::MIN;
    let div = format!("pub fn main(a: Int, b: Int) -> Int\n{HDR}{{\n  return a / b;\n}}\n");
    let r = check("divkind", &div, "i", &[ints(&[1, 0]), ints(&[n, -1])]);
    assert!(r[0].starts_with("stop DivisionByZero"), "{r:?}");
    let add = format!("pub fn main(a: Int, b: Int) -> Int\n{HDR}{{\n  return a + b;\n}}\n");
    let r = check("addkind", &add, "i", &[ints(&[i64::MAX, 1])]);
    assert!(r[0].starts_with("stop Overflow"), "{r:?}");
}

#[test]
fn stop_propagates_through_calls() {
    let body = format!(
        "fn inner(a: Int) -> Int\n{HDR}{{\n  return a * 3;\n}}\n\nfn mid(a: Int) -> Int\n{HDR}{{\n  let x = inner(a) + 1;\n  return x;\n}}\n\npub fn main(a: Int) -> Int\n{HDR}{{\n  return mid(a) + mid(a);\n}}\n"
    );
    let r = check(
        "prop",
        &body,
        "i",
        &[ints(&[2]), ints(&[i64::MAX / 3 + 1]), ints(&[i64::MAX / 6])],
    );
    assert!(r.iter().any(|s| s.starts_with("stop ")), "{r:?}");
}

#[test]
fn engine_trap_is_not_a_stop() {
    // 深すぎる再帰は engine のスタック枯渇（RangeError）になり、`stop` を経由した停止とは区別できる。
    let body = format!(
        "pub fn main(n: Int) -> Int\n{HDR}{{\n  if n < 0 {{\n    return 0;\n  }}\n  return main(n + 1) + 1;\n}}\n"
    );
    let dir = base("trap");
    let src = module(&body);
    let p = sigil::ir_eval::lower_sources(&[&src], "main").unwrap();
    let bytes = generate(&p).unwrap();
    let j = run_node(&dir, &bytes, "i", &["i:0".to_string()]);
    assert!(field(&j, "trap").is_some(), "trap として現れる: {j}");
    assert!(
        field(&j, "stop").is_none() && field(&j, "ok").is_none(),
        "{j}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

fn rejected(tag: &str, body: &str) -> Vec<String> {
    let src = module(body);
    let p = sigil::ir_eval::lower_sources(&[&src], "main").expect("SIR にできる");
    match generate(&p) {
        Err(WasmBuildError::Unsupported(d)) => d,
        other => panic!("{tag}: 拒否されるはず: {other:?}"),
    }
}

#[test]
fn unsupported_is_rejected_before_any_bytes() {
    let cases = [
        (
            "string",
            format!("pub fn main(n: Int) -> String\n{HDR}{{\n  return \"a\";\n}}\n"),
        ),
        (
            "list",
            format!("pub fn main(n: Int) -> Int\n{HDR}{{\n  let xs: List<Int> = List.new();\n  return n;\n}}\n"),
        ),
        (
            "struct",
            format!("struct P {{ x: Int }}\n\npub fn main(n: Int) -> Int\n{HDR}{{\n  let p = P {{ x: n }};\n  return p.x;\n}}\n"),
        ),
        (
            "closure",
            format!("pub fn main(n: Int) -> Int\n{HDR}{{\n  let f = move |x| x + n;\n  return f(1);\n}}\n"),
        ),
        (
            "builtin",
            "pub fn main(n: Int) -> Int\n  intent \"試験\"\n  requires none\n  ensures none\n  effects console\n{\n  console.log(&n);\n  return n;\n}\n".to_string(),
        ),
    ];
    for (tag, body) in cases {
        let d = rejected(tag, &body);
        let all = d.join("\n");
        assert!(all.contains("wasm"), "{tag}: 出力先が出る: {all}");
        assert!(all.contains("main"), "{tag}: 関数名が出る: {all}");
        assert!(
            all.contains("基本ブロック") || all.contains("局所") || all.contains("戻り値"),
            "{tag}: 位置が出る: {all}"
        );
    }
    // 呼ばれる関数の中の未対応は、呼び出し元の関数名つきで拒否される。
    let d = rejected(
        "callee",
        &format!("fn helper(n: Int) -> String\n{HDR}{{\n  return \"x\";\n}}\n\npub fn main(n: Int) -> Int\n{HDR}{{\n  let s = helper(n);\n  return n;\n}}\n"),
    )
    .join("\n");
    assert!(
        d.contains("helper") && d.contains("`main` から呼ばれる"),
        "{d}"
    );
}

#[test]
fn deterministic_no_imports_no_memory_or_table_export() {
    let body = format!(
        "fn f(a: Int) -> Int\n{HDR}{{\n  return a + 1;\n}}\n\npub fn main(n: Int) -> Int\n{HDR}{{\n  return f(n) * 2;\n}}\n"
    );
    let src = module(&body);
    let p = sigil::ir_eval::lower_sources(&[&src], "main").unwrap();
    let a = generate(&p).unwrap();
    let b = generate(&p).unwrap();
    let p2 = sigil::ir_eval::lower_sources(&[&src], "main").unwrap();
    let c = generate(&p2).unwrap();
    assert_eq!(a, b);
    assert_eq!(a, c);
    assert_eq!(&a[..8], b"\0asm\x01\0\0\0");
    let dir = base("det");
    let j = run_node(&dir, &a, "i", &["i:4".to_string()]);
    assert_eq!(field(&j, "valid").as_deref(), Some("true"));
    assert_eq!(
        field(&j, "imports").as_deref(),
        Some("0"),
        "import なし: {j}"
    );
    let ex = field(&j, "exports").unwrap();
    assert_eq!(
        ex, "entry:function,stop:global",
        "memory／table を export しない: {j}"
    );
    assert_eq!(field(&j, "ok").as_deref(), Some("10"));
    let _ = std::fs::remove_dir_all(&dir);
}
