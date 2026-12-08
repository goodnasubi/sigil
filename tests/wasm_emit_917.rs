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

use sigil::codegen::wasm::{generate, generate_with, Options as WOpts, WasmBuildError};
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
    assert!(o.status.success(), "node が失敗: {}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8(o.stdout).unwrap().lines().map(|l| l.to_string()).collect()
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

fn wasm_norms(dir: &std::path::Path, src: &str, ret: &str, cases: &[Vec<Arg>], trace: bool) -> Vec<Got> {
    let p = sigil::ir_eval::lower_sources(&[src], "main").expect("SIR にできる");
    sigil::verify::verify(&p).expect("SIR の検証");
    let bytes = generate_with(&p, &WOpts { trace_drops: trace, window: true }).expect("Wasm を生成できる");
    let texts: Vec<Vec<String>> = cases.iter().map(|a| a.iter().map(arg_text).collect()).collect();
    let lines = run_node(dir, &bytes, ret, &texts);
    assert_eq!(lines.len(), cases.len());
    lines
        .iter()
        .map(|j| {
            assert_eq!(field(j, "valid").as_deref(), Some("true"), "{j}");
            assert!(field(j, "trap").is_none(), "trap（停止でも成功でもない）: {j}");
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
        "s" => format!("ok {}", hex(v)),
        "l" => format!("ok {}", v.trim_matches(['[', ']']).replace(' ', "")),
        "y" => {
            let inner = v.trim_start_matches("Bytes(").trim_end_matches(')').trim_matches(['[', ']']);
            let bs: Vec<u8> = inner.split(',').filter(|s| !s.trim().is_empty()).map(|s| s.trim().parse().unwrap()).collect();
            format!("ok {}", bs.iter().map(|b| format!("{b:02x}")).collect::<String>())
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
        assert_eq!(g.live, "0", "{tag}: 引数 {a:?}: 終了時に生きているブロックが残っている");
        all.push(want);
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
    let r = check("struct", &body, "i", &[ints(&[3]), ints(&[0]), ints(&[-7])]);
    assert_eq!(r[0], "ok 5");
}
