//! P2-1 段 8（Issue #879、ADR 0039 決定 4・5・6）: 生成 `.mjs` の実ブラウザ比較試験と CLI 仕上げ。
//!
//! - 同じソース・入口・引数を SIR 評価器（`trace_drops` 有効）と、実ブラウザ
//!   （Chromium／Firefox／WebKit）で ES module として import・実行した生成物
//!   （`--trace-drops`）で実行し、値・停止（種類・関数・位置・`during`）・
//!   `console.log` の記録・破棄の列の完全一致を比較する。Node.js は使わない。
//!   対象事例と許可一覧（ADR 0039 決定 1）の対応は PR 本文の対応表に記す。
//!   段 1〜7 の Node.js 試験（`tests/js_emit_861`〜`880`）が各機能の正常例・失敗例を
//!   網羅し、本試験はその代表事例を実ブラウザで再確認する。
//! - ブラウザ利用例 `examples/14-browser-js/` の `index.html` の import 実行も
//!   同じ試験で確認し、生成物 `counter.mjs` が再生成結果と一致することを固定する。
//! - CLI（`--emit js`／`--emit native`）の usage・診断・終了コード・失敗時の出力不変を
//!   ADR 0039 決定 5 と突き合わせて固定する。
//!
//! 最低対応版（本段で決定）: 生成物が要求するのは ES modules・BigInt・Uint8Array・
//! 厳格な UTF-8 変換（`TextEncoder`／`TextDecoder`）で、律速になるのは BigInt。
//! よって最低対応版は Chromium 67・Firefox 68・Safari（WebKit）14 とする。
//! これは要求機能からの机上の見積もりで、古い版での実機確認はしていない。
//! 実測した版は試験出力（`--nocapture`）に User-Agent として記録し、
//! CI の実測版は PR 本文の試験記録に転記する。
//!
//! ブラウザの発見: 環境変数 `SIGIL_BROWSER_CHROMIUM`／`SIGIL_BROWSER_FIREFOX`／
//! `SIGIL_BROWSER_WEBKIT`（空白区切りのコマンド。WebKit は URL だけを後ろに付ける）に
//! 明示するか、Playwright のキャッシュ（`~/.cache/ms-playwright`）と PATH から探す。
//! ただし CI では、明示指定も必須指定も無い場合に自動探索しない
//! （全量 test ジョブがランナー標準のブラウザを意図せず起動しないため）。
//! `SIGIL_REQUIRE_BROWSERS=chromium,firefox,webkit` を付けると、指定したブラウザが
//! 見つからない場合に試験が失敗する（CI の `browser` ジョブはこれを使う）。
//! ブラウザが 1 つも見つからず必須指定も無い場合は、その旨を表示して比較部分だけを
//! 読み飛ばす（黙って読み飛ばさない。CLI と利用例の鮮度確認は常に行う）。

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

fn case_modules() -> Vec<CaseModule> {
    vec![
        // 検査算術・ビット演算・ループ・console.log。失敗例: 桁あふれ・ゼロ除算の停止。
        CaseModule {
            tag: "arith",
            spec: "I",
            src: r#"
pub fn main(n: Int, k: Int) -> Int
  intent "検査算術・ビット演算・ループ"
  requires none
  ensures none
  effects console
{
  let mut s = 0;
  let mut i = 0;
  while i < 5 {
    s = s + i * n;
    i = i + 1;
  }
  console.log(&s);
  let bits = (n << 3) | (k & 7) ^ ~n;
  console.log(&bits);
  console.log(&(n >> 1));
  return s / k + n % 3;
}
"#,
            cases: vec![
                vec![i(10), i(3)],
                vec![i(-7), i(2)],
                vec![i(i64::MAX), i(1)],
                vec![i(5), i(0)],
            ],
        },
        // Float・String（trim・char_count・lines・parse_int）。失敗例: parse_int の失敗、NaN・負のゼロ。
        CaseModule {
            tag: "float_string",
            spec: "T(F,S,I)",
            src: r#"
pub fn main(x: Float, t: String) -> (Float, String, Int)
  intent "Float と String の操作"
  requires none
  ensures none
  effects console
{
  console.log(&x);
  let trimmed = t.trim();
  console.log(&trimmed);
  let parsed = match trimmed.parse_int() {
    Ok(v) => v,
    Err(_) => -1,
  };
  let n = trimmed.char_count() + trimmed.lines().len();
  return (x * 2.0 + 0.5, trimmed, n + parsed);
}
"#,
            cases: vec![
                vec![Arg::Float(1.5), Arg::Str("  42  ".into())],
                vec![Arg::Float(-0.0), Arg::Str("héllo🌍\r\nnext".into())],
                vec![Arg::Float(f64::NAN), Arg::Str("+3".into())],
            ],
        },
        // 構造体・列挙型・Option／Result・match・?・集成値の比較・破棄。
        // 失敗例: requires 違反の停止（during 付き）。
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
  effects console
{
  let probe = Probe { id: n };
  console.log(&probe.id);
  let mut shape = Shape.Dot;
  match wrap(n) {
    Ok(s) => { shape = s; }
    Err(e) => {
      console.log(&e);
      shape = Shape.Seg(0 - 1);
    }
  }
  let same = shape == Shape.Dot;
  return (shape, same);
}
"#,
            cases: vec![vec![i(0)], vec![i(1)], vec![i(2)], vec![i(-1)]],
        },
        // List（new・push・map・sum）・Bytes（push_u32_be・read_u32_be・to_string_utf8）・
        // move クロージャ。失敗例: 不正 UTF-8 の Err、空の List。
        CaseModule {
            tag: "list_bytes",
            spec: "L(I)",
            src: r#"
pub fn main(n: Int) -> List<Int>
  intent "List・Bytes・クロージャ"
  requires none
  ensures none
  effects console
{
  let mut xs = List.new();
  let mut i = 0;
  while i < n {
    xs.push(i * i);
    i = i + 1;
  }
  let doubled = xs.map(move |v| v * 2 + n);
  console.log(&doubled.sum());
  let mut b = Bytes.new();
  b.push_u32_be(305419896);
  b.push(255);
  console.log(&b.byte_len());
  match b.read_u32_be(0) {
    Some(v) => { console.log(&v); }
    None => { console.log(&-1); }
  }
  match b.to_string_utf8() {
    Ok(s) => { console.log(&s); }
    Err(_) => { console.log(&"bad utf8"); }
  }
  return doubled;
}
"#,
            cases: vec![vec![i(0)], vec![i(4)], vec![i(-1)]],
        },
        // 契約（requires・ensures・result・old）・篩型変換・&mut 借用・破棄列。
        // 失敗例: 篩型変換の None（範囲外）。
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
  effects console
{
  let probe = Probe { id: n };
  console.log(&probe.id);
  let mut m = n;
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
    ]
}

// ---------------------------------------------------------------- 共通の道具

fn base(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sigil_js879_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("app")).unwrap();
    d
}

fn write_main(dir: &Path, src: &str) {
    let module = format!("module app.main\n  targets browser\n  trust none\n{src}");
    std::fs::write(dir.join("app/main.sigil"), module).unwrap();
}

fn build_js(dir: &Path, func: &str, out: &Path, trace: bool) -> Output {
    let mut cmd = Command::new(SIGIL);
    cmd.current_dir(dir).args(["build", "--emit", "js"]);
    if trace {
        cmd.arg("--trace-drops");
    }
    cmd.args(["--root", "."])
        .arg("app/main.sigil")
        .arg(func)
        .arg("-o")
        .arg(out)
        .output()
        .unwrap()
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

/// 評価器側の正規形: (出力, 値または停止, 破棄の列)。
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

/// 試験ページ。生成物を import して invoke を呼び、結果を /result へ POST する。
/// Node.js の API は使わない（実ブラウザでそのまま動く形）。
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
    const bytes = new Uint8Array(a.slice(2).match(/../g).map((h) => parseInt(h, 16)));
    return new TextDecoder().decode(bytes);
  }
  if (a.startsWith("b:")) return a.slice(2) === "true";
  if (a === "u") return null;
  if (a.startsWith("raw:")) return eval(a.slice(4));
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
const out = ["ua=" + navigator.userAgent];
try {
  for (const m of manifest) {
    const mod = await import("./" + m.file);
    const spec = eval(m.spec);
    for (const c of m.cases) {
      const logs = [];
      const drops = [];
      const host = { log: (t) => { logs.push(t); }, traceDrop: (t) => { drops.push(t); } };
      const r = mod.invoke(c.map(decode), host);
      out.push("logs=" + logs.map(hex).join(","));
      out.push("drops=" + drops.map(hex).join(","));
      if (r.ok) {
        out.push("ok=" + render(spec, r.value));
      } else if (r.failure.kind === "stop") {
        const s = r.failure.stop;
        out.push("fail=stop:" + s.kind + ":" + s.func + ":" + s.line + ":" + (s.during ? s.during.join("/") : "-"));
      } else {
        out.push("fail=" + r.failure.kind);
      }
    }
  }
  // ホスト境界の失敗（JS 側だけの確認）: 型不正な引数も host の欠落も、実行前の検査で entry。
  const first = await import("./" + manifest[0].file);
  const full = { log: () => {}, traceDrop: () => {} };
  const badArg = first.invoke([1, 2n], full);
  const noHost = first.invoke([1n, 2n], {});
  const badArgs = first.invoke("nope", full);
  out.push("raw=" + [badArg, noHost, badArgs].map((r) => (r.ok ? "ok" : r.failure.kind)).join(","));
  // ブラウザ利用例の import 実行（iframe の表示を読む）。
  const frame = document.createElement("iframe");
  frame.src = "/example/index.html";
  document.body.appendChild(frame);
  let text = "";
  for (let n = 0; n < 100; n++) {
    await new Promise((r) => setTimeout(r, 100));
    try { text = frame.contentDocument.body.innerText; } catch (e) { text = ""; }
    if (text.includes("value:")) break;
  }
  out.push("example=" + hex(text));
} catch (e) {
  out.push("error=" + hex(String(e && e.stack ? e.stack : e)));
}
await fetch("/result", { method: "POST", body: out.join("\n") });
</script>
"#;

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

#[test]
fn generated_modules_match_evaluator_in_real_browsers() {
    let modules = case_modules();
    let work = base("browser");
    // 事例モジュールを生成し、評価器側の期待値を先に求める。
    let mut files: HashMap<String, (String, Vec<u8>)> = HashMap::new();
    let mut manifest = String::from("[");
    let mut expected: Vec<(String, String, Vec<String>)> = vec![];
    for (mi, m) in modules.iter().enumerate() {
        let dir = work.join(m.tag);
        std::fs::create_dir_all(dir.join("app")).unwrap();
        write_main(&dir, m.src);
        let mjs = dir.join("out.mjs");
        let b = build_js(&dir, "main", &mjs, true);
        assert!(
            b.status.success(),
            "{}: 生成に失敗: {}",
            m.tag,
            String::from_utf8_lossy(&b.stderr)
        );
        files.insert(
            format!("/case{mi}.mjs"),
            ("text/javascript".into(), std::fs::read(&mjs).unwrap()),
        );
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
            "{{\"file\":\"case{mi}.mjs\",\"spec\":{:?},\"cases\":[{}]}}",
            m.spec,
            cases_json.join(",")
        ));
        for a in &m.cases {
            expected.push(eval_norm(&dir, "main", a));
        }
    }
    manifest.push(']');
    // ブラウザ利用例（コミット済みの生成物をそのまま配信する）。
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/14-browser-js");
    files.insert(
        "/example/index.html".into(),
        (
            "text/html".into(),
            std::fs::read(example.join("index.html")).unwrap(),
        ),
    );
    files.insert(
        "/example/counter.mjs".into(),
        (
            "text/javascript".into(),
            std::fs::read(example.join("counter.mjs")).unwrap(),
        ),
    );
    files.insert(
        "/".into(),
        (
            "text/html".into(),
            HARNESS.replace("__MANIFEST__", &manifest).into_bytes(),
        ),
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
        let case_lines = &lines[1..1 + expected.len() * 3];
        for (idx, (wl, wv, wd)) in expected.iter().enumerate() {
            let parse = |l: &str, pre: &str| -> Vec<String> {
                let v = l.strip_prefix(pre).unwrap();
                if v.is_empty() {
                    vec![]
                } else {
                    v.split(',').map(unhex).collect()
                }
            };
            let gl = parse(case_lines[idx * 3], "logs=");
            let gd = parse(case_lines[idx * 3 + 1], "drops=");
            let gr = case_lines[idx * 3 + 2];
            let joined: String = gl.iter().map(|l| format!("{l}\n")).collect();
            assert_eq!(joined, *wl, "{}: 事例 {idx} の console.log", kind.name());
            assert_eq!(js_norm(gr), *wv, "{}: 事例 {idx} の値・停止", kind.name());
            assert_eq!(gd, *wd, "{}: 事例 {idx} の破棄の列", kind.name());
        }
        let raw = lines[1 + expected.len() * 3].strip_prefix("raw=").unwrap();
        assert_eq!(
            raw,
            "entry,entry,entry",
            "{}: ホスト境界の失敗",
            kind.name()
        );
        let example_text = unhex(
            lines[2 + expected.len() * 3]
                .strip_prefix("example=")
                .unwrap(),
        );
        assert!(
            example_text.contains("log: 55") && example_text.contains("value: 55"),
            "{}: ブラウザ利用例の表示が想定と違う: {example_text:?}",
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

// ---------------------------------------------------------------- 利用例の鮮度

#[test]
fn browser_example_generated_module_is_fresh() {
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/14-browser-js");
    let dir = base("example");
    let out = dir.join("counter.mjs");
    let b = Command::new(SIGIL)
        .args(["build", "--emit", "js", "--root"])
        .arg(&example)
        .arg(example.join("app/main.sigil"))
        .arg("main")
        .arg("-o")
        .arg(&out)
        .output()
        .unwrap();
    assert!(
        b.status.success(),
        "利用例の再生成に失敗: {}",
        String::from_utf8_lossy(&b.stderr)
    );
    assert_eq!(
        std::fs::read(&out).unwrap(),
        std::fs::read(example.join("counter.mjs")).unwrap(),
        "examples/14-browser-js/counter.mjs が古い。README の手順で再生成する"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------- CLI 仕上げ

fn cli(dir: &Path, args: &[&str]) -> Output {
    Command::new(SIGIL)
        .current_dir(dir)
        .arg("build")
        .args(args)
        .output()
        .unwrap()
}

const CLI_SRC: &str = r#"
pub fn main(n: Int) -> Int
  intent "CLI 試験"
  requires none
  ensures none
  effects console
{
  console.log(&n);
  return n + 1;
}
"#;

#[test]
fn cli_invalid_specifications_exit_1_and_preserve_output() {
    let dir = base("cli");
    write_main(&dir, CLI_SRC);
    let out = dir.join("o.mjs");
    let before = "// 既存の出力\n";
    std::fs::write(&out, before).unwrap();
    let o = out.to_str().unwrap();
    // Wasm 出力が未対応の入口（`--trace-drops` では生成前に拒否される、要素が構造体の `List.map`）。
    std::fs::write(
        dir.join("app/unsupported.sigil"),
        "module app.unsupported\n  targets browser\n  trust none\n\npub struct Probe {\n  id: Int,\n}\n\npub fn main(n: Int) -> Int\n  intent \"Wasm 未対応\"\n  requires none\n  ensures none\n  effects none\n{\n  let mut xs = List.new();\n  xs.push(Probe { id: n });\n  let ys = xs.map(move |p| p.id + 1);\n  return ys.sum();\n}\n",
    )
    .unwrap();
    // ADR 0039 決定 5: 未知の出力器・重複／矛盾した指定・不正な入口は終了コード 1。
    // 失敗時に部分的な .mjs を残さず、既存の出力も上書きしない。
    let cases: Vec<Vec<&str>> = vec![
        vec![],
        vec!["--emit"],
        vec![
            "--emit",
            "wasm",
            "--trace-drops",
            "app/unsupported.sigil",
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
            "--fs-double",
            "a=b",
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
        vec![
            "--emit",
            "native",
            "--fs-double",
            "a=b",
            "app/main.sigil",
            "main",
            "-o",
            o,
        ],
        vec!["--bogus", "app/main.sigil", "main", "-o", o],
        vec!["--root"],
        vec![
            "--root",
            ".",
            "--root",
            ".",
            "--emit",
            "js",
            "app/main.sigil",
            "main",
            "-o",
            o,
        ],
        vec!["--trust-base"],
        vec!["--fs-double"],
        vec!["--emit", "js", "app/main.sigil", "main"],
        vec!["--emit", "js", "app/main.sigil", "main", "-o"],
        vec!["--emit", "js", "app/main.sigil", "main", "extra", "-o", o],
        vec!["--emit", "js", "app/main.sigil", "missing_fn", "-o", o],
        vec!["--emit", "js", "app/missing.sigil", "main", "-o", o],
    ];
    for c in &cases {
        let r = cli(&dir, c);
        assert_eq!(
            r.status.code(),
            Some(1),
            "{c:?}: {}",
            String::from_utf8_lossy(&r.stderr)
        );
        assert_eq!(
            std::fs::read_to_string(&out).unwrap(),
            before,
            "{c:?}: 既存の出力を上書きした"
        );
    }
    // 正常系は 0。--root・--trace-drops の併用も受け付ける。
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
    assert!(std::fs::read_to_string(&out)
        .unwrap()
        .contains("export function invoke(args, host)"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn cli_usage_describes_emit_js_and_native() {
    let dir = base("usage");
    let r = cli(&dir, &[]);
    let err = String::from_utf8_lossy(&r.stderr);
    assert_eq!(r.status.code(), Some(1));
    for needle in [
        "sigil build [--emit js|wasm|native]",
        "--emit js",
        "invoke(args, host)",
        "終了コード 1",
    ] {
        assert!(err.contains(needle), "usage に {needle} が無い:\n{err}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
