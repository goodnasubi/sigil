//! P2-4 段 2（Issue #917、ADR 0042 決定 3・4）: 値と破棄の試験。
//!
//! - 同じソース・入口・引数を SIR 評価器と生成 Wasm（Node.js の `WebAssembly.validate`／`instantiate`）で実行し、
//!   値・停止（種類・関数・行・`during`）・破棄記録の列を比較する。各適合例の終了時に、割り当て器の「生きているブロック数」
//!   （export `live_blocks`）が 0 であることを確かめる（停止して cleanup を通った例も含む。解放の完全性）。
//! - 値の窓口: 試験は生成 Wasm の `win_*` の export（`Options::window`）で文字列・`Bytes`・`List<Int>` の値を渡し・読む。
//!   `memory` は export しない（窓口の形は実装者の選択で、PR に記録する）。
//! - 段 2 の外（組み込み・`Path`・`Cell` など）は生成前に拒否される。同じ入力は同じバイト列で、`memory`／`table` を export しない。
//!
//! 実行環境の記録: Wasm の検証と実行には Node.js を使う。**Node.js の成功はブラウザ対応を意味しない**（ADR 0042 決定 7）。
//! Chromium／Firefox／WebKit での確認は後続段の完了条件であり、本試験は行わない。Node.js が無い環境ではこの試験は失敗する。

use sigil::codegen::wasm::{generate_with, Options as WOpts};
use sigil::exec::{Arg, Options, RunError};
use std::path::PathBuf;
use std::process::Command;

/// `<wasm> <戻りの型> <引数>...`（`--` で複数の組）。引数: `i:` `f:` `b:` `s:<hex>` `y:<hex>` `l:<整数,…>` `u`。
/// 戻りの型: `i f b u s y l`。1 組ごとに 1 行の JSON を出す。
const DRIVER: &str = r#"
import { readFileSync } from "node:fs";
const [file, ret, ...rest] = process.argv.slice(2);
const bytes = readFileSync(file);
const valid = WebAssembly.validate(bytes);
const mod = new WebAssembly.Module(bytes);
const imports = WebAssembly.Module.imports(mod).map((i) => i.module + "." + i.name).join(",");
const exps = WebAssembly.Module.exports(mod).map((e) => e.name + ":" + e.kind).join(",");
const stopsRaw = WebAssembly.Module.customSections(mod, "sigil.stops")[0];
const stops = stopsRaw ? JSON.parse(new TextDecoder().decode(stopsRaw)) : [];
const hex = (u) => Array.from(u).map((b) => b.toString(16).padStart(2, "0")).join("");
const unhex = (h) => Uint8Array.from(h.match(/../g) || [], (x) => parseInt(x, 16));
const cases = [[]];
for (const a of rest) { if (a === "--") cases.push([]); else cases[cases.length - 1].push(a); }
for (const c of cases) {
  const out = { valid, imports, exports: exps };
  const drops = [];
  let cur = [];
  const env = { sigil_debug: {
    trace_byte: (b) => cur.push(b),
    trace_end: () => { drops.push(new TextDecoder().decode(Uint8Array.from(cur))); cur = []; },
  } };
  try {
    const inst = new WebAssembly.Instance(mod, imports ? env : {});
    const x = inst.exports;
    const args = c.filter((a) => a !== "u").map((a) => {
      if (a.startsWith("i:")) return BigInt(a.slice(2));
      if (a.startsWith("f:")) return Number(a.slice(2));
      if (a.startsWith("b:")) return a.slice(2) === "true" ? 1 : 0;
      if (a.startsWith("s:")) { const u = unhex(a.slice(2)); const p = x.win_str_new(u.length); u.forEach((b, i) => x.win_str_set(p, i, b)); return p; }
      if (a.startsWith("y:")) { const u = unhex(a.slice(2)); const p = x.win_vec_new(); u.forEach((b) => x.win_bytes_push(p, b)); return p; }
      if (a.startsWith("l:")) { const p = x.win_vec_new(); a.slice(2).split(",").filter((s) => s !== "").forEach((s) => x.win_list_push_int(p, BigInt(s))); return p; }
      throw new Error("bad arg " + a);
    });
    const v = x.entry(...args);
    const s = x.stop.value;
    if (s !== 0) {
      const site = stops.find((t) => t.id === s - 1);
      out.stop = site;
    } else if (ret === "i") out.ok = v.toString();
    else if (ret === "f") out.ok = Object.is(v, -0) ? "-0" : String(v);
    else if (ret === "b") out.ok = String(v !== 0);
    else if (ret === "u") out.ok = "()";
    else if (ret === "s") { const n = x.win_len(v); const u = new Uint8Array(n); for (let i = 0; i < n; i++) u[i] = x.win_str_get(v, i); out.ok = hex(u); x.win_free_str(v); }
    else if (ret === "y") { const n = x.win_len(v); const u = new Uint8Array(n); for (let i = 0; i < n; i++) u[i] = x.win_bytes_get(v, i); out.ok = hex(u); x.win_free_vec(v); }
    else if (ret === "l") { const n = x.win_len(v); const r = []; for (let i = 0; i < n; i++) r.push(x.win_list_get_int(v, i).toString()); out.ok = r.join(","); x.win_free_vec(v); }
    out.live = x.live_blocks();
    out.drops = drops;
  } catch (e) {
    out.trap = String((e && e.constructor && e.constructor.name) || e);
  }
  console.log(JSON.stringify(out));
}
"#;

fn base(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sigil_wasm917_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("driver.mjs"), DRIVER).unwrap();
    d
}

fn module(body: &str) -> String {
    format!("module app.main\n  targets browser\n  trust none\n\n{body}")
}

const HDR: &str = "  intent \"試験\"\n  requires none\n  ensures none\n  effects none\n";

fn hex(s: &str) -> String {
    s.bytes().map(|b| format!("{b:02x}")).collect()
}

fn arg_text(a: &Arg) -> String {
    match a {
        Arg::Int(n) => format!("i:{n}"),
        Arg::Float(x) => format!("f:{x:?}"),
        Arg::Bool(b) => format!("b:{b}"),
        Arg::Str(s) => format!("s:{}", hex(s)),
        Arg::List(xs) => format!(
            "l:{}",
            xs.iter()
                .map(|x| match x {
                    Arg::Int(n) => n.to_string(),
                    _ => panic!("窓口は List<Int> だけ"),
                })
                .collect::<Vec<_>>()
                .join(",")
        ),
    }
}

fn run_node(dir: &std::path::Path, wasm: &[u8], ret: &str, cases: &[Vec<String>]) -> Vec<String> {
    let f = dir.join("m.wasm");
    std::fs::write(&f, wasm).unwrap();
    let mut args: Vec<String> = vec![];
    for (i, c) in cases.iter().enumerate() {
        if i > 0 {
            args.push("--".into());
        }
        args.extend(c.iter().cloned());
    }
    let o = Command::new("node")
        .arg(dir.join("driver.mjs"))
        .arg(&f)
        .arg(ret)
        .args(&args)
        .output()
        .expect("node（WebAssembly の実行環境）が必要");
    assert!(
        o.status.success(),
        "node が失敗: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8(o.stdout)
        .unwrap()
        .lines()
        .map(|l| l.to_string())
        .collect()
}

/// 最上位のキーの値（文字列は引用符を外す。オブジェクト・配列は JSON のまま）。
fn field(j: &str, key: &str) -> Option<String> {
    let k = format!("\"{key}\":");
    let i = j.find(&k)? + k.len();
    let rest = &j[i..];
    let first = rest.chars().next()?;
    match first {
        '"' => {
            let mut esc = false;
            for (n, c) in rest.char_indices().skip(1) {
                if esc {
                    esc = false;
                } else if c == '\\' {
                    esc = true;
                } else if c == '"' {
                    return Some(rest[1..n].to_string());
                }
            }
            None
        }
        '{' | '[' => {
            let (o, c) = if first == '{' { ('{', '}') } else { ('[', ']') };
            let (mut d, mut in_s, mut esc) = (0, false, false);
            for (n, ch) in rest.char_indices() {
                if in_s {
                    if esc {
                        esc = false;
                    } else if ch == '\\' {
                        esc = true;
                    } else if ch == '"' {
                        in_s = false;
                    }
                } else if ch == '"' {
                    in_s = true;
                } else if ch == o {
                    d += 1;
                } else if ch == c {
                    d -= 1;
                    if d == 0 {
                        return Some(rest[..=n].to_string());
                    }
                }
            }
            None
        }
        _ => Some(rest.split([',', '}']).next()?.to_string()),
    }
}

fn eval_opts() -> Options {
    let mut o = Options::captured();
    o.trace_drops = true;
    o
}

/// 評価器の結果の正規形: `ok <値>` または `stop <種類> <関数> <行> <during>`。破棄記録は別に返す。
fn eval_norm(src: &str, args: &[Arg]) -> (String, Vec<String>) {
    match sigil::ir_eval::run_sources_with(&[src], "main", args, &eval_opts()) {
        Ok(o) => (format!("ok {}", o.value), o.drops),
        Err(f) => match f.error {
            RunError::Stop(s) => (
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
                f.drops.to_vec(),
            ),
            e => panic!("評価器が停止以外で失敗: {e}"),
        },
    }
}

struct Got {
    norm: String,
    drops: Vec<String>,
    live: String,
}

fn wasm_norms(
    dir: &std::path::Path,
    src: &str,
    ret: &str,
    cases: &[Vec<Arg>],
    trace: bool,
) -> Vec<Got> {
    let p = sigil::ir_eval::lower_sources(&[src], "main").expect("SIR にできる");
    sigil::verify::verify(&p).expect("SIR の検証");
    let bytes = generate_with(
        &p,
        &WOpts {
            trace_drops: trace,
            window: true,
            ..Default::default()
        },
    )
    .expect("Wasm を生成できる");
    let texts: Vec<Vec<String>> = cases
        .iter()
        .map(|a| a.iter().map(arg_text).collect())
        .collect();
    let lines = run_node(dir, &bytes, ret, &texts);
    assert_eq!(lines.len(), cases.len());
    lines
        .iter()
        .map(|j| {
            assert_eq!(field(j, "valid").as_deref(), Some("true"), "{j}");
            assert!(
                field(j, "trap").is_none(),
                "trap（停止でも成功でもない）: {j}"
            );
            let drops: Vec<String> = {
                let raw = field(j, "drops").unwrap();
                parse_str_array(&raw)
            };
            let norm = if let Some(site) = field(j, "stop") {
                let during = match field(&site, "during").as_deref() {
                    Some("null") | None => "-".to_string(),
                    Some(d) => {
                        let inner: Vec<String> = d[1..d.len() - 1]
                            .split(',')
                            .map(|s| s.trim_matches('"').to_string())
                            .collect();
                        format!("{}/{}", inner[0], inner[1])
                    }
                };
                format!(
                    "stop {} {} {} {during}",
                    field(&site, "kind").unwrap(),
                    field(&site, "func").unwrap(),
                    field(&site, "line").unwrap()
                )
            } else {
                format!("ok {}", field(j, "ok").unwrap())
            };
            Got {
                norm,
                drops,
                live: field(j, "live").unwrap(),
            }
        })
        .collect()
}

fn parse_str_array(raw: &str) -> Vec<String> {
    // `["a","b"]`（JSON 文字列の中の `\"`・`\\`・`\n` を戻す）。
    let inner = &raw[1..raw.len() - 1];
    let mut out = vec![];
    let mut cur = String::new();
    let (mut in_s, mut esc) = (false, false);
    let mut chars = inner.chars().peekable();
    while let Some(c) = chars.next() {
        if !in_s {
            if c == '"' {
                in_s = true;
                cur.clear();
            }
            continue;
        }
        if esc {
            esc = false;
            match c {
                'n' => cur.push('\n'),
                't' => cur.push('\t'),
                'r' => cur.push('\r'),
                'u' => {
                    let h: String = (0..4).filter_map(|_| chars.next()).collect();
                    cur.push(char::from_u32(u32::from_str_radix(&h, 16).unwrap()).unwrap());
                }
                c => cur.push(c),
            }
        } else if c == '\\' {
            esc = true;
        } else if c == '"' {
            in_s = false;
            out.push(cur.clone());
        } else {
            cur.push(c);
        }
    }
    out
}

/// 評価器の値の表示を、窓口で読んだ値の形（`s`＝文字列は hex、`l`＝整数の列、`y`＝バイト列は hex）に合わせる。
fn norm_eval_value(want: &str, ret: &str) -> String {
    let Some(v) = want.strip_prefix("ok ") else {
        return want.to_string();
    };
    match ret {
        "s" => format!(
            "ok {}",
            hex(v
                .strip_prefix('"')
                .and_then(|x| x.strip_suffix('"'))
                .unwrap_or(v))
        ),
        "l" => format!("ok {}", v.trim_matches(['[', ']']).replace(' ', "")),
        "y" => {
            let inner = v
                .trim_start_matches("Bytes(")
                .trim_end_matches(')')
                .trim_matches(['[', ']']);
            let bs: Vec<u8> = inner
                .split(',')
                .filter(|s| !s.trim().is_empty())
                .map(|s| s.trim().parse().unwrap())
                .collect();
            format!(
                "ok {}",
                bs.iter().map(|b| format!("{b:02x}")).collect::<String>()
            )
        }
        _ => want.to_string(),
    }
}

fn same_value(want: &str, got: &str, ret: &str) -> bool {
    if ret == "f" {
        if let (Some(a), Some(b)) = (want.strip_prefix("ok "), got.strip_prefix("ok ")) {
            let pa = a.parse::<f64>();
            let pb = b.parse::<f64>();
            if let (Ok(x), Ok(y)) = (pa, pb) {
                return x.to_bits() == y.to_bits() || (x.is_nan() && y.is_nan());
            }
        }
    }
    want == got
}

/// 1 つの適合例: 評価器と Wasm の値・停止・破棄記録が一致し、終了時の生きているブロック数が 0。返り値は評価器の正規形。
fn check(tag: &str, body: &str, ret: &str, cases: &[Vec<Arg>]) -> Vec<String> {
    check_drops(tag, body, ret, cases)
        .into_iter()
        .map(|(n, _)| n)
        .collect()
}

fn check_drops(tag: &str, body: &str, ret: &str, cases: &[Vec<Arg>]) -> Vec<(String, Vec<String>)> {
    let dir = base(tag);
    let src = module(body);
    let got = wasm_norms(&dir, &src, ret, cases, true);
    let mut all = vec![];
    for (a, g) in cases.iter().zip(&got) {
        let (want, want_drops) = eval_norm(&src, a);
        let want_n = norm_eval_value(&want, ret);
        assert!(
            same_value(&want_n, &g.norm, ret),
            "{tag}: 引数 {a:?}: 評価器 {want_n} / Wasm {}",
            g.norm
        );
        assert_eq!(want_drops, g.drops, "{tag}: 引数 {a:?}: 破棄記録の列");
        assert_eq!(
            g.live, "0",
            "{tag}: 引数 {a:?}: 終了時に生きているブロックが残っている"
        );
        all.push((want, want_drops));
    }
    let _ = std::fs::remove_dir_all(&dir);
    all
}

fn ints(v: &[i64]) -> Vec<Arg> {
    v.iter().map(|n| Arg::Int(*n)).collect()
}

#[test]
fn struct_string_and_drop_trace() {
    let body = format!(
        "struct P {{ name: String, n: Int }}\n\npub fn main(k: Int) -> Int\n{HDR}{{\n  let p = P {{ name: \"hi\", n: k }};\n  return p.n + p.name.char_count();\n}}\n"
    );
    let r = check_drops("struct", &body, "i", &[ints(&[3]), ints(&[0]), ints(&[-7])]);
    assert_eq!(r[0].0, "ok 5");
    assert_eq!(
        r[0].1,
        vec!["P { name: \"hi\", n: 3 }".to_string()],
        "構造体の破棄が記録される"
    );
}

#[test]
fn enum_match_and_partial_move() {
    let body = format!(
        "struct P {{ name: String, n: Int }}\n\nenum Sh {{ A(String), B(Int), C }}\n\nfn mk(k: Int) -> Sh\n{HDR}{{\n  if k > 0 {{\n    return Sh.A(\"abc\");\n  }}\n  if k < 0 {{\n    return Sh.B(k);\n  }}\n  return Sh.C;\n}}\n\npub fn main(k: Int) -> Int\n{HDR}{{\n  let p = P {{ name: \"hi\", n: k }};\n  let e = Sh.A(p.name);\n  let f = mk(k);\n  match f {{\n    Sh.A(s) => {{ return s.char_count() + p.n; }}\n    Sh.B(v) => {{ return v; }}\n    Sh.C => {{ return 100; }}\n  }}\n}}\n"
    );
    check("enum", &body, "i", &[ints(&[3]), ints(&[0]), ints(&[-4])]);
}

#[test]
fn list_bytes_and_nested() {
    let body = format!(
        "pub fn main(n: Int) -> Int\n{HDR}{{\n  let mut xs = List.new();\n  let mut i = 0;\n  while i < n {{\n    xs.push(i * 2);\n    i = i + 1;\n  }}\n  let mut names = List.new();\n  names.push(\"a\");\n  names.push(\"bc\");\n  let mut b = Bytes.new();\n  b.push(7);\n  b.push(n);\n  let g = match xs.get(1) {{\n    Some(v) => v,\n    None => 0 - 1,\n  }};\n  return xs.len() + xs.sum() + g + names.len() + b.byte_len();\n}}\n"
    );
    check(
        "list",
        &body,
        "i",
        &[ints(&[0]), ints(&[1]), ints(&[5]), ints(&[40])],
    );
}

#[test]
fn borrows_and_mutation() {
    let body = format!(
        "struct P {{ name: String, n: Int }}\n\nfn bump(p: &mut P) -> Unit\n{HDR}{{\n  p.n = p.n + 1;\n}}\n\nfn name_len(p: &P) -> Int\n{HDR}{{\n  return p.name.char_count();\n}}\n\nfn first(xs: &List<Int>) -> Int\n{HDR}{{\n  match xs.get(0) {{\n    Some(v) => {{ return v; }}\n    None => {{ return 0 - 1; }}\n  }}\n}}\n\npub fn main(k: Int) -> Int\n{HDR}{{\n  let mut p = P {{ name: \"héllo\", n: k }};\n  bump(&mut p);\n  bump(&mut p);\n  let mut xs = List.new();\n  xs.push(k);\n  xs.push(2);\n  return name_len(&p) + p.n + first(&xs);\n}}\n"
    );
    check("borrow", &body, "i", &[ints(&[3]), ints(&[-1])]);
}

#[test]
fn closures_and_function_values() {
    let body = format!(
        "fn apply(f: fn(Int) -> Int, n: Int) -> Int\n  intent \"x\"\n  requires none\n  ensures none\n  effects of(f)\n{{\n  return f(n);\n}}\n\nfn twice(n: Int) -> Int\n{HDR}{{\n  return n * 2;\n}}\n\npub fn main(k: Int) -> Int\n{HDR}{{\n  let s = \"capture\";\n  let f = move |x| x + k + s.char_count();\n  let a = apply(f, 1);\n  let b = apply(twice, k);\n  return a + b;\n}}\n"
    );
    check("closure", &body, "i", &[ints(&[3]), ints(&[0])]);
}

#[test]
fn stops_unwind_through_cleanup_and_keep_info() {
    // 所有値を持ったまま桁あふれ・ゼロ除算で停止しても、cleanup が解放して生きているブロックは 0 になる。
    let body = format!(
        "struct P {{ name: String, n: Int }}\n\nfn inner(p: &P, d: Int) -> Int\n{HDR}{{\n  return p.n / d;\n}}\n\nfn grow(p: &mut P) -> Unit\n{HDR}{{\n  p.n = p.n * 1000;\n}}\n\npub fn main(k: Int, d: Int) -> Int\n{HDR}{{\n  let mut p = P {{ name: \"owned\", n: k }};\n  let mut xs = List.new();\n  xs.push(\"x\");\n  grow(&mut p);\n  grow(&mut p);\n  return inner(&p, d) + xs.len();\n}}\n"
    );
    let r = check(
        "stop",
        &body,
        "i",
        &[
            ints(&[3, 2]),
            ints(&[3, 0]),
            ints(&[i64::MAX / 1000 + 1, 1]),
            ints(&[i64::MAX / 1000000, 1]),
        ],
    );
    assert!(
        r.iter().any(|s| s.starts_with("stop DivisionByZero")),
        "{r:?}"
    );
    assert!(r.iter().any(|s| s.starts_with("stop Overflow")), "{r:?}");
}

#[test]
fn contract_violation_keeps_during() {
    let body = format!(
        "fn pos(n: Int) -> Int\n  intent \"x\"\n  requires n > 0\n  ensures none\n  effects none\n{{\n  return n;\n}}\n\npub fn main(k: Int) -> Int\n{HDR}{{\n  let s = \"held\";\n  return pos(k) + s.char_count();\n}}\n"
    );
    let r = check("contract", &body, "i", &[ints(&[3]), ints(&[0])]);
    assert!(
        r.iter().any(|s| s.starts_with("stop RequiresViolated")),
        "{r:?}"
    );
}

#[test]
fn drop_order_nested_and_collections() {
    // 構造体の破棄は「値自身 → 欄を宣言順」。List の要素は順に、入れ子と空の集まりを含む。
    let body = format!(
        "struct In {{ tag: String, v: Int }}\n\nstruct Out {{ a: In, b: List<In>, c: String }}\n\npub fn main(n: Int) -> Int\n{HDR}{{\n  let mut items = List.new();\n  let mut i = 0;\n  while i < n {{\n    items.push(In {{ tag: \"t\", v: i }});\n    i = i + 1;\n  }}\n  let o = Out {{ a: In {{ tag: \"head\", v: 0 - 1 }}, b: items, c: \"tail\" }};\n  let empty = Out {{ a: In {{ tag: \"\", v: 0 }}, b: List.new(), c: \"\" }};\n  return o.b.len() + empty.b.len();\n}}\n"
    );
    let r = check_drops("order", &body, "i", &[ints(&[0]), ints(&[1]), ints(&[3])]);
    assert!(r[2].1.len() >= 6, "記録がある: {:?}", r[2].1);
}

#[test]
fn nested_lists_and_clone() {
    let body = format!(
        "pub fn main(n: Int) -> Int\n{HDR}{{\n  let mut rows = List.new();\n  let mut i = 0;\n  while i < n {{\n    let mut row = List.new();\n    row.push(i);\n    row.push(i + 1);\n    rows.push(row);\n    i = i + 1;\n  }}\n  let copy = rows.clone();\n  return rows.len() + copy.len();\n}}\n"
    );
    check("nested", &body, "i", &[ints(&[0]), ints(&[1]), ints(&[4])]);
}

#[test]
fn result_option_and_try() {
    let body = format!(
        "fn parse(n: Int) -> Result<Int, String>\n{HDR}{{\n  if n < 0 {{\n    return Err(\"negative\");\n  }}\n  return Ok(n * 2);\n}}\n\nfn run(n: Int) -> Result<Int, String>\n{HDR}{{\n  let a = parse(n)?;\n  let b = parse(a - 5)?;\n  return Ok(a + b);\n}}\n\npub fn main(n: Int) -> Int\n{HDR}{{\n  match run(n) {{\n    Ok(v) => {{ return v; }}\n    Err(e) => {{ return e.char_count(); }}\n  }}\n}}\n"
    );
    check(
        "try",
        &body,
        "i",
        &[ints(&[1]), ints(&[3]), ints(&[-2]), ints(&[10])],
    );
}

#[test]
fn strings_unicode_order_and_length() {
    // 長さはスカラー値の数、比較はスカラー列の辞書順（補助平面・U+E000〜U+FFFF・結合文字を含む）。
    let body = format!(
        "pub fn main(a: String, b: String) -> Int\n{HDR}{{\n  let mut r = 0;\n  if a < b {{ r = r + 1; }}\n  if a == b {{ r = r + 10; }}\n  if a > b {{ r = r + 100; }}\n  return r * 1000 + a.char_count() * 10 + b.char_count();\n}}\n"
    );
    let samples = [
        "",
        "a",
        "ab",
        "b",
        "é",
        "e\u{301}",
        "\u{e000}",
        "\u{ffff}",
        "\u{1f600}",
        "\u{10000}",
        "日本語",
        "\u{1F600}x",
    ];
    let mut cases = vec![];
    for x in samples {
        for y in samples {
            cases.push(vec![Arg::Str(x.to_string()), Arg::Str(y.to_string())]);
        }
    }
    check("unicode", &body, "i", &cases);
}

#[test]
fn string_results_and_bytes_results_round_trip() {
    let body = format!("pub fn main(s: String) -> String\n{HDR}{{\n  return s;\n}}\n");
    check(
        "strret",
        &body,
        "s",
        &[vec![Arg::Str("日本語😀".into())], vec![Arg::Str("".into())]],
    );
    let body = format!(
        "pub fn main(n: Int) -> Bytes\n{HDR}{{\n  let mut b = Bytes.new();\n  let mut i = 0;\n  while i < n {{\n    b.push(i);\n    i = i + 1;\n  }}\n  return b;\n}}\n"
    );
    check(
        "bytesret",
        &body,
        "y",
        &[ints(&[0]), ints(&[5]), ints(&[200])],
    );
    let body = format!(
        "pub fn main(xs: List<Int>) -> List<Int>\n{HDR}{{\n  let mut ys = List.new();\n  ys.push(xs.sum());\n  ys.push(xs.len());\n  return ys;\n}}\n"
    );
    check(
        "listret",
        &body,
        "l",
        &[
            vec![Arg::List(vec![])],
            vec![Arg::List(vec![Arg::Int(1), Arg::Int(2), Arg::Int(3)])],
        ],
    );
}

#[test]
fn float_edges_and_to_int() {
    let body = format!(
        "pub fn main(x: Float) -> Int\n{HDR}{{\n  match to_int(x) {{\n    Some(v) => {{ return v; }}\n    None => {{ return 0 - 1; }}\n  }}\n}}\n"
    );
    let xs = [
        0.0,
        -0.0,
        1.9,
        -1.9,
        9.2e18,
        -9.223_372_036_854_776e18,
        9.223_372_036_854_776e18,
        1e300,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NAN,
        0.5,
        2.0f64.powi(53),
        2.0f64.powi(53) + 2.0,
    ];
    let cases: Vec<Vec<Arg>> = xs.iter().map(|x| vec![Arg::Float(*x)]).collect();
    check("toint", &body, "i", &cases);
    let body = format!(
        "pub fn main(x: Float, y: Float) -> Bool\n{HDR}{{\n  return x < y || x == y;\n}}\n"
    );
    let mut cases = vec![];
    for a in [f64::NAN, 0.0, -0.0, f64::INFINITY, 1.5] {
        for b in [f64::NAN, 0.0, -0.0, f64::NEG_INFINITY, 1.5] {
            cases.push(vec![Arg::Float(a), Arg::Float(b)]);
        }
    }
    check("fcmp", &body, "b", &cases);
}

#[test]
fn imports_exports_and_determinism() {
    let body = format!("pub fn main(s: String) -> Int\n{HDR}{{\n  return s.char_count();\n}}\n");
    let src = module(&body);
    let p = sigil::ir_eval::lower_sources(&[&src], "main").unwrap();
    let plain = generate_with(
        &p,
        &WOpts {
            trace_drops: false,
            window: false,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(
        plain,
        generate_with(
            &p,
            &WOpts {
                trace_drops: false,
                window: false,
                ..Default::default()
            }
        )
        .unwrap(),
        "同じ入力は同じバイト列"
    );
    let traced = generate_with(
        &p,
        &WOpts {
            trace_drops: true,
            window: false,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(
        !plain.windows(10).any(|w| w == b"sigil_debu"),
        "既定では trace import がない"
    );
    assert!(
        traced.windows(10).any(|w| w == b"sigil_debu"),
        "trace_drops で import が現れる"
    );
    let win = generate_with(
        &p,
        &WOpts {
            trace_drops: false,
            window: true,
            ..Default::default()
        },
    )
    .unwrap();
    for b in [&plain, &traced, &win] {
        for bad in [&b"\"memory\""[..], &b"\"table\""[..]] {
            assert!(!b.windows(bad.len()).any(|w| w == bad));
        }
    }
}

#[test]
fn out_of_scope_is_rejected_with_position() {
    let body = "pub fn main(n: Int) -> Int\n  intent \"試験\"\n  requires none\n  ensures none\n  effects console\n{\n  console.log(&n);\n  return n;\n}\n"
    ;
    let src = module(body);
    let p = sigil::ir_eval::lower_sources(&[&src], "main").unwrap();
    match generate_with(
        &p,
        &WOpts {
            trace_drops: false,
            window: true,
            ..Default::default()
        },
    ) {
        Err(sigil::codegen::wasm::WasmBuildError::Unsupported(d)) => {
            let all = d.join("\n");
            assert!(all.contains("wasm") && all.contains("main"), "{all}");
        }
        other => panic!("拒否されるはず: {other:?}"),
    }
}
