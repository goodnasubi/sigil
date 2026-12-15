//! Issue #1094（ADR 0038「補足: 完了条件 3 の改訂」の既知の限界・後続）。IDE の仕様表示・型検査・効果検査の結果と、
//! CLI（`sigil spec --json`・`sigil check --json`）の出力の直接照合。
//!
//! - 仕様表示: `GET /api/spec` の `spec` は `sigil spec --json` の出力そのもの（加工しない）。`GET /api/spec_view` の表示用の欄
//!   （module_name・items の種類・名前・可視性・目的・引数・戻り値・事前事後条件・効果）は、CLI の `spec --json` から試験側で
//!   独立に組み立てた値と一致する（表示用に整形・省略される `text`・`span` などは比べない）。
//! - 型検査・効果検査: `spec_view` の `checks`（kind・status・reason）は `sigil check --json` の `checks` と一致する。比べる単位は
//!   検査の状態であり、診断の本文（行・列・メッセージ）は IDE の API に出ないので、診断は CLI 側で「期待する種類が実際に返る」ことを
//!   確かめ、失敗例が空の診断同士の一致で通らないようにする。
//! - 食い違いの検出: IDE が通すコンパイラの出力を加工する偽のコンパイラを使い、照合が失敗すること（検出できること）を確かめる。
//! - 契約の項目別の照合は `ide_contracts_1049`、CLI と LSP の照合は `lsp_consistency_999` が担う（ここでは変えない）。
#![cfg(unix)]

use sigil::json::{parse, Value};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");

struct Server(Child);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct Resp {
    status: u16,
    body: String,
}

fn tmp(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sigil_ide_1094_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn write(p: &Path, s: &str) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, s).unwrap();
}

fn start(allow_dir: &Path, compiler: &str) -> (Server, u16) {
    let mut child = Command::new(SIGIL)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(["run", "--raw-argv", "ide/server.sigil", "main"])
        .args([
            "--allow-dir",
            allow_dir.to_str().unwrap(),
            "--compiler",
            compiler,
            "--port",
            "0",
        ])
        .env("SIGIL_PROCESS_ALLOW", compiler)
        .env_remove("SIGIL_PROCESS_MAX")
        .env("SIGIL_WORKERS", "8")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut out = child.stdout.take().unwrap();
    let mut line = Vec::new();
    let mut b = [0u8; 1];
    while out.read(&mut b).unwrap() == 1 && b[0] != b'\n' {
        line.push(b[0]);
    }
    let port = String::from_utf8(line)
        .unwrap()
        .trim()
        .parse()
        .expect("port line");
    (Server(child), port)
}

fn get(port: u16, target: &str) -> Resp {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(
        s,
        "GET {target} HTTP/1.1\r\nHost: x\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    let mut buf = Vec::new();
    s.read_to_end(&mut buf).unwrap();
    let text = String::from_utf8_lossy(&buf).to_string();
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    Resp {
        status: head[9..12].parse().unwrap(),
        body: body.to_string(),
    }
}

fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.' {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

// ---- 入力 ----

const HEAD: &str = "  targets server\n  trust none\n\n";

/// 成功例: 複数の項目（公開・非公開、引数・戻り値・事前事後条件・効果あり）。
fn ok_src() -> String {
    format!(
        "module ok\n{HEAD}pub fn inc(x: Int) -> Int\n  intent \"1 を足す\"\n  requires x < 1000\n  ensures result == x + 1\n  effects none\n{{\n  return x + 1;\n}}\n\nfn twice(x: Int) -> Int\n  intent \"2 倍にする\"\n  requires none\n  ensures none\n  effects none\n{{\n  return x * 2;\n}}\n\npub fn show(n: Int) -> Int\n  intent \"表示して返す\"\n  requires none\n  ensures none\n  effects console\n{{\n  console.log(&\"n\");\n  return n;\n}}\n"
    )
}

/// 型検査の失敗例: 戻り値の型が合わない（`TypeMismatch`）。
fn type_err_src() -> String {
    format!(
        "module ty\n{HEAD}pub fn bad(x: Int) -> Int\n  intent \"型が合わない\"\n  requires none\n  ensures none\n  effects none\n{{\n  return true;\n}}\n"
    )
}

/// 効果検査の失敗例: `effects state` の関数を `effects none` から呼ぶ（`EffectMissing`）。
fn effect_err_src() -> String {
    format!(
        "module ef\n{HEAD}pub fn bad(n: Int) -> Int\n  intent \"効果が足りない\"\n  requires none\n  ensures none\n  effects none\n{{\n  return g(n);\n}}\n\nfn g(n: Int) -> Int\n  intent \"状態を持つ\"\n  requires none\n  ensures none\n  effects state\n{{\n  let c = Shared.new(Cell.new(n));\n  c.set(n + 1);\n  return n;\n}}\n"
    )
}

/// 効果の誤りが 2 つある例（U1-4、Issue #1262）: `bad` は `state` を書き漏らし（`EffectMissing`）、`g` は `state` を宣言したが
/// 本体は起こさない（`EffectExtra`）。ADR 0004 は書き漏れも余計も誤りとするので、独立した 2 つの宣言の誤りが両方返る。
fn effect_two_errors_src() -> String {
    format!(
        "module ef2\n{HEAD}pub fn bad(n: Int) -> Int\n  intent \"効果が足りない\"\n  requires none\n  ensures none\n  effects none\n{{\n  return g(n);\n}}\n\nfn g(n: Int) -> Int\n  intent \"状態を宣言したが起こさない\"\n  requires none\n  ensures none\n  effects state\n{{\n  return n;\n}}\n"
    )
}

fn workspace(ws: &Path) {
    write(&ws.join("ok.sigil"), &ok_src());
    write(&ws.join("ty.sigil"), &type_err_src());
    write(&ws.join("ef.sigil"), &effect_err_src());
    write(&ws.join("ef2.sigil"), &effect_two_errors_src());
}

// ---- CLI ----

struct Cli {
    code: i32,
    out: String,
}

fn cli(compiler: &str, sub: &str, ws: &Path, rel: &str) -> Cli {
    // IDE サーバーと同じ引数・作業ディレクトリ（`<sub> --json --root <dir> <dir>/<rel>`）。
    let o = Command::new(compiler)
        .current_dir(ws)
        .args([sub, "--json", "--root"])
        .arg(ws)
        .arg(ws.join(rel))
        .output()
        .unwrap();
    Cli {
        code: o.status.code().unwrap(),
        out: String::from_utf8_lossy(&o.stdout).to_string(),
    }
}

fn s(v: &Value, k: &str) -> Option<String> {
    v.get(k).and_then(Value::as_str).map(String::from)
}

fn arr<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v.get(k)
        .and_then(Value::as_array)
        .unwrap_or_else(|| panic!("{k} が配列でない: {v:?}"))
}

/// IDE の `Option` の表現（`null`・`"None"`・`{"Some":[..]}` のいずれか）を文字列の Option にする。
fn opt(v: &Value) -> Option<String> {
    match v {
        Value::Str(x) if x == "None" => None,
        Value::Null => None,
        Value::Str(x) => Some(x.clone()),
        o => o
            .get("Some")
            .and_then(Value::as_array)
            .and_then(|a| a.first())
            .and_then(Value::as_str)
            .map(String::from),
    }
}

/// 1 つの項目の「表示に出る欄」（CLI の `spec --json` の項目から、試験側で独立に取り出す）。
#[derive(Debug, PartialEq)]
struct ViewItem {
    kind: String,
    name: String,
    visibility: Option<String>,
    purpose: Option<String>,
    params: Vec<(String, String, String)>,
    returns: Option<String>,
    pre: Option<String>,
    post: Option<String>,
    effs: Vec<String>,
}

fn expected_items(spec: &Value) -> Vec<ViewItem> {
    arr(spec, "items")
        .iter()
        .map(|it| ViewItem {
            kind: s(it, "kind").unwrap(),
            name: s(it, "name").unwrap(),
            visibility: s(it, "visibility"),
            purpose: s(it, "intent"),
            params: arr(it, "params")
                .iter()
                .map(|p| {
                    (
                        s(p, "name").unwrap(),
                        s(p, "mode").unwrap(),
                        s(p, "type").unwrap(),
                    )
                })
                .collect(),
            returns: s(it, "returns"),
            pre: s(it, "requires"),
            post: s(it, "ensures"),
            effs: it
                .get("effects")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|e| e.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default(),
        })
        .collect()
}

fn ide_items(view: &Value) -> Vec<ViewItem> {
    arr(view, "items")
        .iter()
        .map(|it| ViewItem {
            kind: s(it, "kind").unwrap(),
            name: s(it, "name").unwrap(),
            visibility: opt(it.get("visibility").unwrap()),
            purpose: opt(it.get("purpose").unwrap()),
            params: arr(it, "params")
                .iter()
                .map(|p| {
                    (
                        s(p, "name").unwrap(),
                        s(p, "mode").unwrap(),
                        s(p, "ty").unwrap(),
                    )
                })
                .collect(),
            returns: opt(it.get("returns").unwrap()),
            pre: opt(it.get("pre").unwrap()),
            post: opt(it.get("post").unwrap()),
            effs: arr(it, "effs")
                .iter()
                .map(|e| e.as_str().unwrap().to_string())
                .collect(),
        })
        .collect()
}

type Check = (String, String, Option<String>);

fn checks_of(v: &Value) -> Vec<Check> {
    arr(v, "checks")
        .iter()
        .map(|c| {
            (
                s(c, "kind").unwrap(),
                s(c, "status").unwrap(),
                opt(c.get("reason").unwrap_or(&Value::Null)),
            )
        })
        .collect()
}

/// IDE（`port`）と CLI（`compiler`）を直接比べる。食い違いがあれば `Err(説明)`。
fn compare(port: u16, compiler: &str, ws: &Path, rel: &str) -> Result<(), String> {
    // 仕様表示 1: `/api/spec` の `spec` は `sigil spec --json` の出力そのもの。
    let cs = cli(compiler, "spec", ws, rel);
    let r = get(port, &format!("/api/spec?dir=0&path={}", enc(rel)));
    if cs.code != 0 {
        if r.status != 422 {
            return Err(format!(
                "{rel}: CLI の spec は失敗（{}）だが IDE は {}",
                cs.code, r.status
            ));
        }
    } else {
        if r.status != 200 {
            return Err(format!(
                "{rel}: IDE の /api/spec が {}: {}",
                r.status, r.body
            ));
        }
        let ide = parse(&r.body).map_err(|e| format!("{e}"))?;
        let want = parse(&cs.out).map_err(|e| format!("{e}"))?;
        if ide.get("spec") != Some(&want) {
            return Err(format!(
                "{rel}: /api/spec の spec が `sigil spec --json` と違う"
            ));
        }
    }
    // 仕様表示 2・型検査・効果検査: `/api/spec_view`。
    let cc = cli(compiler, "check", ws, rel);
    if cs.code != 0 {
        return Ok(());
    }
    let r = get(
        port,
        &format!(
            "/api/spec_view?req={}",
            enc(&format!("{{\"dir\":0,\"path\":\"{rel}\"}}"))
        ),
    );
    if r.status != 200 {
        return Err(format!(
            "{rel}: IDE の /api/spec_view が {}: {}",
            r.status, r.body
        ));
    }
    let view = parse(&r.body).map_err(|e| format!("{e}"))?;
    let spec = parse(&cs.out).map_err(|e| format!("{e}"))?;
    let check = parse(&cc.out).map_err(|e| format!("{e}"))?;
    let want_name = spec.get("module").and_then(|m| s(m, "name"));
    if s(&view, "module_name") != want_name {
        return Err(format!("{rel}: module_name が違う"));
    }
    if ide_items(&view) != expected_items(&spec) {
        return Err(format!(
            "{rel}: 仕様表示の項目が違う\nIDE: {:?}\nCLI: {:?}",
            ide_items(&view),
            expected_items(&spec)
        ));
    }
    if checks_of(&view) != checks_of(&check) {
        return Err(format!(
            "{rel}: 型検査・効果検査の状態が違う\nIDE: {:?}\nCLI: {:?}",
            checks_of(&view),
            checks_of(&check)
        ));
    }
    Ok(())
}

fn diag_kinds(compiler: &str, ws: &Path, rel: &str) -> Vec<String> {
    let c = cli(compiler, "check", ws, rel);
    let v = parse(&c.out).unwrap();
    arr(&v, "diagnostics")
        .iter()
        .map(|d| s(d, "kind").unwrap())
        .collect()
}

fn status_of(compiler: &str, ws: &Path, rel: &str, kind: &str) -> (String, Option<String>) {
    let c = cli(compiler, "check", ws, rel);
    let v = parse(&c.out).unwrap();
    let ck = checks_of(&v).into_iter().find(|c| c.0 == kind).unwrap();
    (ck.1, ck.2)
}

#[test]
fn ide_spec_display_matches_the_cli_spec_output() {
    let root = tmp("spec");
    let ws = root.join("ws");
    workspace(&ws);
    let (_s, port) = start(&ws, SIGIL);
    compare(port, SIGIL, &ws, "ok.sigil").unwrap_or_else(|e| panic!("{e}"));
    // 前提: 比べた項目が空でない（空同士の一致で通らない）。
    let spec = parse(&cli(SIGIL, "spec", &ws, "ok.sigil").out).unwrap();
    let names: Vec<String> = expected_items(&spec).into_iter().map(|i| i.name).collect();
    assert_eq!(names, ["inc", "twice", "show"]);
    let items = expected_items(&spec);
    assert_eq!(items[0].visibility.as_deref(), Some("pub"));
    assert_eq!(items[1].visibility.as_deref(), Some("private"));
    assert_eq!(items[2].effs, ["console"]);
    assert_eq!(items[0].params, [("x".into(), "own".into(), "Int".into())]);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn ide_and_cli_agree_on_a_passing_type_and_effect_check() {
    let root = tmp("pass");
    let ws = root.join("ws");
    workspace(&ws);
    let (_s, port) = start(&ws, SIGIL);
    compare(port, SIGIL, &ws, "ok.sigil").unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(status_of(SIGIL, &ws, "ok.sigil", "TypeCheck").0, "Passed");
    assert_eq!(status_of(SIGIL, &ws, "ok.sigil", "EffectCheck").0, "Passed");
    assert!(diag_kinds(SIGIL, &ws, "ok.sigil").is_empty());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn ide_and_cli_agree_on_a_failing_type_check() {
    let root = tmp("tyfail");
    let ws = root.join("ws");
    workspace(&ws);
    let (_s, port) = start(&ws, SIGIL);
    // 期待する診断が実際に返る（空の診断同士の一致で通らない）。
    assert_eq!(diag_kinds(SIGIL, &ws, "ty.sigil"), ["TypeMismatch"]);
    assert_eq!(status_of(SIGIL, &ws, "ty.sigil", "TypeCheck").0, "Failed");
    // 構文・型の失敗でも、仕様は取れる限り IDE と CLI で同じ。
    compare(port, SIGIL, &ws, "ty.sigil").unwrap_or_else(|e| panic!("{e}"));
    let r = get(
        port,
        &format!(
            "/api/spec_view?req={}",
            enc(r#"{"dir":0,"path":"ty.sigil"}"#)
        ),
    );
    assert_eq!(r.status, 200, "{}", r.body);
    let v = parse(&r.body).unwrap();
    let tc = checks_of(&v)
        .into_iter()
        .find(|c| c.0 == "TypeCheck")
        .unwrap();
    assert_eq!(tc.1, "Failed", "IDE の型検査の状態");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn ide_and_cli_agree_on_a_failing_effect_check() {
    let root = tmp("effail");
    let ws = root.join("ws");
    workspace(&ws);
    let (_s, port) = start(&ws, SIGIL);
    assert_eq!(diag_kinds(SIGIL, &ws, "ef.sigil"), ["EffectMissing"]);
    assert_eq!(status_of(SIGIL, &ws, "ef.sigil", "EffectCheck").0, "Failed");
    compare(port, SIGIL, &ws, "ef.sigil").unwrap_or_else(|e| panic!("{e}"));
    let r = get(
        port,
        &format!(
            "/api/spec_view?req={}",
            enc(r#"{"dir":0,"path":"ef.sigil"}"#)
        ),
    );
    assert_eq!(r.status, 200, "{}", r.body);
    let v = parse(&r.body).unwrap();
    let ec = checks_of(&v)
        .into_iter()
        .find(|c| c.0 == "EffectCheck")
        .unwrap();
    assert_eq!(ec.1, "Failed", "IDE の効果検査の状態");
    let _ = std::fs::remove_dir_all(&root);
}

/// 独立した宣言の効果の誤りが 2 つあるとき、`EffectMissing` と `EffectExtra` が宣言の順に両方返り、IDE と CLI が一致する
/// （Issue #1262。`ef.sigil` が前提にしていた「最初の誤りで止まる」は U1-4 で変わった）。
#[test]
fn ide_and_cli_agree_on_two_independent_effect_errors() {
    let root = tmp("effail2");
    let ws = root.join("ws");
    workspace(&ws);
    let (_s, port) = start(&ws, SIGIL);
    assert_eq!(
        diag_kinds(SIGIL, &ws, "ef2.sigil"),
        ["EffectMissing", "EffectExtra"]
    );
    assert_eq!(
        status_of(SIGIL, &ws, "ef2.sigil", "EffectCheck").0,
        "Failed"
    );
    compare(port, SIGIL, &ws, "ef2.sigil").unwrap_or_else(|e| panic!("{e}"));
    let _ = std::fs::remove_dir_all(&root);
}

/// IDE が通すコンパイラの出力を加工すると、直接照合が失敗する（食い違いを検出できる）。
#[test]
fn the_comparison_fails_when_the_ide_alters_what_the_compiler_says() {
    let root = tmp("alter");
    let ws = root.join("ws");
    workspace(&ws);
    // 実のコンパイラへ委譲しつつ、spec の項目名・check の状態を書き換える偽のコンパイラ。
    let fake = root.join("fake.sh");
    let script = |sub_filter: &str| {
        format!("#!/bin/sh\ncase \"$1\" in\n  {sub_filter}\n  *) exec {SIGIL} \"$@\" ;;\nesac\n")
    };
    let cases = [
        (
            "spec) {SIGIL} \"$@\" | sed 's/\"name\":\"inc\"/\"name\":\"inc2\"/g' ;;",
            "spec",
        ),
        (
            "check) {SIGIL} \"$@\" | sed 's/\"kind\":\"TypeCheck\",\"status\":\"Passed\"/\"kind\":\"TypeCheck\",\"status\":\"Failed\"/' ; exit 0 ;;",
            "check",
        ),
    ];
    for (body, tag) in cases {
        let body = body.replace("{SIGIL}", SIGIL);
        write(&fake, &script(&body));
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        let (_s, port) = start(&ws, fake.to_str().unwrap());
        // CLI は実のコンパイラ、IDE は加工する偽のコンパイラ経由。
        let want = if tag == "spec" {
            "/api/spec の spec"
        } else {
            "型検査・効果検査の状態が違う"
        };
        match compare(port, SIGIL, &ws, "ok.sigil") {
            Err(e) => assert!(e.contains(want), "{tag}: 想定と別の理由で失敗: {e}"),
            Ok(()) => panic!("{tag}: 加工が検出されなかった"),
        }
    }
    let _ = std::fs::remove_dir_all(&root);
}
