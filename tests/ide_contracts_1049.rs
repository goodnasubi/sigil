//! Issue #1049（ADR 0094 段 4）。IDE 画面 3 の契約の項目別の表示（証明済み・反例・理由の分類・陳腐化）と、
//! CLI（`sigil check --json`）・LSP（hover）・IDE（`GET /api/verification`）の一致。
//!
//! - 3 者の一致: 同じ入力で、`contracts` の項目ごとの状態（status・reason・counter_example）が、CLI・IDE サーバー・LSP の hover で同じ。
//!   IDE サーバーはコンパイラの出力を通すだけ（導き直さない）なので、ここで一致が崩れたら導出が 2 箇所になったということ。
//! - 「証明済み」は `Passed` の項目からだけ出る（`Unverified`・`CounterExample`・`Stale`・型検査・効果検査の `Passed` からは出ない）。
//! - サーバーは `contracts` の形が想定と違えば 502 にする（`Passed` に理由がある、`Unverified` に理由が無い、語彙の外、など）。
//! - ブラウザの試験は `--client js` と `--client wasm` の同じ操作列で、画面の文字列を比べる。Node.js と Playwright が無い環境では
//!   読み飛ばす（`SIGIL_REQUIRE_BROWSERS` が設定されていれば失敗する）。
#![cfg(unix)]

use sigil::json::{obj, parse, Value};
use sigil::lsp::{path_to_uri, read_frame, Frame, MAX_BODY};
use std::io::{BufReader, Read, Write};
use std::net::TcpStream;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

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
    let d = std::env::temp_dir().join(format!("sigil_ide_1049_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn server_cmd(extra: &[&str], allow: &str) -> Command {
    let mut c = Command::new(SIGIL);
    c.current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(["run", "--raw-argv", "ide/server.sigil", "main"])
        .args(extra)
        .env("SIGIL_PROCESS_ALLOW", allow)
        .env_remove("SIGIL_PROCESS_MAX")
        .env("SIGIL_WORKERS", "8")
        .stdin(Stdio::null());
    c
}

fn start(allow_dir: &Path, compiler: &str, client_dir: Option<&Path>) -> (Server, u16) {
    let mut args = vec![
        "--allow-dir",
        allow_dir.to_str().unwrap(),
        "--compiler",
        compiler,
        "--port",
        "0",
    ];
    if let Some(c) = client_dir {
        args.push("--client-dir");
        args.push(c.to_str().unwrap());
    }
    let mut child = server_cmd(&args, compiler)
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

fn request(port: u16, method: &str, target: &str) -> Resp {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(
        s,
        "{method} {target} HTTP/1.1\r\nHost: x\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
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

fn get(port: u16, target: &str) -> Resp {
    request(port, "GET", target)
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

fn write(p: &Path, s: &str) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, s).unwrap();
}

fn have_playwright() -> bool {
    Command::new("node")
        .args(["-e", "require('playwright')"])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn build_client(emit: &str, out: &Path) -> PathBuf {
    let o = Command::new(SIGIL)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args([
            "build",
            "--target",
            "fullstack",
            "--emit",
            emit,
            "--root",
            ".",
            "--client",
            "ide/client.sigil",
            "start",
            "--server",
            "ide/build_stub.sigil",
            "serve_stub",
            "-o",
        ])
        .arg(out)
        .output()
        .unwrap();
    assert!(
        o.status.success(),
        "{emit} の生成に失敗: {}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    out.join("client")
}

fn run_driver(script: &Path, port: u16, paths: &[&str]) -> String {
    eprintln!("driver: port={port} paths={paths:?}");
    let o = Command::new("node")
        .arg(script)
        .arg(port.to_string())
        .args(paths)
        .env("NODE_PATH", node_path())
        .output()
        .unwrap();
    assert!(
        o.status.success(),
        "ブラウザの操作に失敗: {}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8_lossy(&o.stdout).trim().to_string()
}

fn node_path() -> String {
    let o = Command::new("npm").args(["root", "-g"]).output();
    match o {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).trim().to_string(),
        _ => std::env::var("NODE_PATH").unwrap_or_default(),
    }
}

fn verify(port: u16, req_json: &str) -> Resp {
    get(port, &format!("/api/verification?req={}", enc(req_json)))
}

fn func(name: &str, params: &str, requires: &str, ensures: &str, body: &str) -> String {
    format!(
        "pub fn {name}({params}) -> Int\n  intent \"試験\"\n  requires {requires}\n  ensures {ensures}\n  effects none\n{{\n{body}\n}}\n\n"
    )
}

fn module(name: &str, fns: &[String]) -> String {
    format!(
        "module {name}\n  targets server\n  trust none\n\n{}",
        fns.concat()
    )
}

/// 証明済み（inc）・反例あり（bad）・未検証（half。除算は証明器の対象外）の 3 項目。
fn mixed() -> String {
    module(
        "c",
        &[
            func(
                "inc",
                "x: Int",
                "x < 1000",
                "result == x + 1",
                "  return x + 1;",
            ),
            func("bad", "x: Int", "x < 1000", "result > x", "  return x - 1;"),
            func("half", "x: Int", "x >= 0", "result >= 0", "  return x / 2;"),
        ],
    )
}

fn only_proved() -> String {
    module(
        "p",
        &[func(
            "inc",
            "x: Int",
            "x < 1000",
            "result == x + 1",
            "  return x + 1;",
        )],
    )
}

/// 実のコンパイラ用: s1 = 3 項目の混在、s2 = 証明済みだけ。
fn real_workspace(ws: &Path) {
    write(&ws.join("s1/c.sigil"), &mixed());
    write(&ws.join("s2/p.sigil"), &only_proved());
}

fn opt(v: &Value) -> Option<String> {
    match v {
        Value::Str(s) if s == "None" => None,
        Value::Null => None,
        Value::Str(s) => Some(s.clone()),
        o => o
            .get("Some")
            .and_then(Value::as_array)
            .and_then(|a| a.first())
            .and_then(Value::as_str)
            .map(String::from),
    }
}

type Item = (String, String, Option<String>, Option<String>);

/// CLI: `sigil check --json` の `contracts`。
fn cli_contracts(root: &Path, file: &Path) -> Vec<Item> {
    let o = Command::new(SIGIL)
        .args(["check", "--json", "--root"])
        .arg(root)
        .arg(file)
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&o.stdout).to_string();
    let v = parse(&out).unwrap_or_else(|e| panic!("{e}\n{out}"));
    v.get("contracts")
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            let s = |k: &str| c.get(k).and_then(Value::as_str).map(String::from);
            (
                s("item").unwrap(),
                s("status").unwrap(),
                s("reason"),
                s("counter_example"),
            )
        })
        .collect()
}

/// IDE サーバー: `/api/verification` の最初のモジュールの `contracts`。
fn ide_contracts(port: u16, snap: &str) -> Vec<Item> {
    let r = verify(port, &format!("{{\"dir\":0,\"snapshot\":\"{snap}\"}}"));
    assert_eq!(r.status, 200, "{}", r.body);
    let v = parse(&r.body).unwrap();
    let m = &v.get("modules").unwrap().as_array().unwrap()[0];
    m.get("contracts")
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            (
                c.get("item").unwrap().as_str().unwrap().to_string(),
                c.get("status").unwrap().as_str().unwrap().to_string(),
                opt(c.get("reason").unwrap()),
                opt(c.get("counter_example").unwrap()),
            )
        })
        .collect()
}

/// 状態の表示の 1 行（LSP の hover・IDE 画面と同じ語。ここは試験側で独立に組み立てる）。
fn display(i: &Item) -> String {
    match i.1.as_str() {
        "Passed" => "証明済み（Passed）".to_string(),
        "CounterExample" => format!("反例あり（CounterExample）: {}", i.3.clone().unwrap()),
        "Unverified" => format!("未検証（Unverified）: {}", i.2.clone().unwrap()),
        "Stale" => format!("陳腐化（Stale）: {}", i.2.clone().unwrap()),
        s => panic!("語彙の外: {s}"),
    }
}

struct Lsp {
    child: Child,
    stdin: Option<ChildStdin>,
    out: Receiver<Frame>,
}

impl Drop for Lsp {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Lsp {
    fn start(root: &Path) -> Lsp {
        let mut child = Command::new(SIGIL)
            .arg("lsp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take();
        let mut rd = BufReader::new(child.stdout.take().unwrap());
        let (tx, out) = channel();
        std::thread::spawn(move || loop {
            let f = read_frame(&mut rd, MAX_BODY);
            let end = matches!(f, Frame::Eof | Frame::Broken(_));
            if tx.send(f).is_err() || end {
                break;
            }
        });
        let mut l = Lsp { child, stdin, out };
        let caps = obj(vec![("general", obj(vec![]))]);
        l.send(obj(vec![
            ("jsonrpc", "2.0".into()),
            ("id", 1i64.into()),
            ("method", "initialize".into()),
            (
                "params",
                obj(vec![
                    ("capabilities", caps),
                    ("rootUri", path_to_uri(root).into()),
                ]),
            ),
        ]));
        l.recv();
        l.notify("initialized", obj(vec![]));
        l
    }

    fn send(&mut self, v: Value) {
        let body = v.to_json();
        let w = self.stdin.as_mut().unwrap();
        w.write_all(format!("Content-Length: {}\r\n\r\n{body}", body.len()).as_bytes())
            .unwrap();
        w.flush().unwrap();
    }

    fn notify(&mut self, method: &str, params: Value) {
        self.send(obj(vec![
            ("jsonrpc", "2.0".into()),
            ("method", method.into()),
            ("params", params),
        ]));
    }

    fn recv(&mut self) -> Value {
        let t = Instant::now();
        match self.out.recv_timeout(Duration::from_secs(30)) {
            Ok(Frame::Body(b)) => parse(std::str::from_utf8(&b).unwrap()).unwrap(),
            f => panic!("本文が来ない: {f:?} ({:?})", t.elapsed()),
        }
    }

    fn open(&mut self, path: &Path, text: &str) {
        let doc = obj(vec![
            ("uri", path_to_uri(path).into()),
            ("languageId", "sigil".into()),
            ("version", 1i64.into()),
            ("text", text.into()),
        ]);
        self.notify("textDocument/didOpen", obj(vec![("textDocument", doc)]));
        // 診断の通知を 1 件受ける
        let m = self.recv();
        assert_eq!(
            m.get("method").and_then(Value::as_str),
            Some("textDocument/publishDiagnostics"),
            "{m}"
        );
    }

    fn hover(&mut self, path: &Path, line: i64, ch: i64) -> Option<String> {
        let pos = obj(vec![("line", line.into()), ("character", ch.into())]);
        let doc = obj(vec![("uri", path_to_uri(path).into())]);
        self.send(obj(vec![
            ("jsonrpc", "2.0".into()),
            ("id", 7i64.into()),
            ("method", "textDocument/hover".into()),
            (
                "params",
                obj(vec![("textDocument", doc), ("position", pos)]),
            ),
        ]));
        let r = self.recv();
        let v = r.get("result").unwrap();
        if *v == Value::Null {
            return None;
        }
        let c = v.get("contents").unwrap();
        Some(c.get("value").and_then(Value::as_str).unwrap().to_string())
    }
}

/// LSP: 項目の宣言の名前の上の hover の、契約の行（`契約の検証: ` の後ろ）。
fn lsp_lines(root: &Path, file: &Path, text: &str, names: &[&str]) -> Vec<Option<String>> {
    let mut l = Lsp::start(root);
    l.open(file, text);
    names
        .iter()
        .map(|n| {
            let (line, col) = text
                .split('\n')
                .enumerate()
                .find_map(|(i, s)| {
                    s.strip_prefix("pub fn ")
                        .filter(|r| r.starts_with(&format!("{n}(")))
                        .map(|_| (i, 7))
                })
                .unwrap();
            let h = l.hover(file, line as i64, col as i64).unwrap();
            h.lines()
                .find_map(|x| x.strip_prefix("契約の検証: "))
                .map(String::from)
        })
        .collect()
}

#[test]
fn cli_lsp_and_ide_agree_on_every_contract_item() {
    let root = tmp("agree");
    let ws = root.join("ws");
    real_workspace(&ws);
    let (_s, port) = start(&ws, SIGIL, None);
    for (snap, file, text, names) in [
        ("s1", "c.sigil", mixed(), &["inc", "bad", "half"][..]),
        ("s2", "p.sigil", only_proved(), &["inc"][..]),
    ] {
        let dir = ws.join(snap);
        let cli = cli_contracts(&dir, &dir.join(file));
        let ide = ide_contracts(port, snap);
        assert_eq!(cli.len(), names.len(), "{cli:?}");
        // CLI と IDE: 項目・状態・理由・反例が同じ（IDE は導き直さない）
        assert_eq!(cli, ide, "{snap}: CLI と IDE が違う");
        // LSP の hover: 項目ごとに同じ状態の行
        let lsp = lsp_lines(&dir, &dir.join(file), &text, names);
        for (i, want) in cli.iter().enumerate() {
            assert_eq!(want.0, names[i]);
            assert_eq!(
                lsp[i].as_deref(),
                Some(display(want).as_str()),
                "{snap} {}",
                want.0
            );
        }
        if snap == "s1" {
            let st: Vec<&str> = cli.iter().map(|i| i.1.as_str()).collect();
            assert_eq!(st, ["Passed", "CounterExample", "Unverified"], "{cli:?}");
            assert!(cli[1].3.as_deref().unwrap().starts_with("x="), "{cli:?}");
            assert!(
                cli[2].2.as_deref().unwrap().starts_with("OutOfScope"),
                "{cli:?}"
            );
        }
    }
    let _ = std::fs::remove_dir_all(&root);
}

/// 偽のコンパイラ用の `<ファイル>.check`（型検査・効果検査は `Passed`。契約検証と `contracts` は引数）。
fn check_json(contract_status: &str, contract_reason: &str, contracts: &str) -> String {
    let c = if contracts.is_empty() {
        String::new()
    } else {
        format!(",\"contracts\":[{contracts}]")
    };
    format!(
        "{{\"format\":1,\"ok\":true,\"diagnostics\":[],\"checks\":[{{\"file\":\"a\",\"kind\":\"TypeCheck\",\"status\":\"Passed\",\"reason\":null,\"diagnostic\":null}},{{\"file\":\"a\",\"kind\":\"EffectCheck\",\"status\":\"Passed\",\"reason\":null,\"diagnostic\":null}},{{\"file\":\"a\",\"kind\":\"ContractVerification\",\"status\":\"{contract_status}\",\"reason\":{contract_reason},\"diagnostic\":null}}]{c}}}"
    )
}

fn citem(item: &str, status: &str, reason: &str, ce: &str, at: &str) -> String {
    format!(
        "{{\"item\":\"{item}\",\"status\":\"{status}\",\"reason\":{reason},\"counter_example\":{ce},\"digest\":\"sha256:00\",\"checked_at\":{at}}}"
    )
}

#[test]
fn lsp_hover_adds_no_contract_line_for_a_file_that_fails_the_checks() {
    // 証明できる関数 `inc` と、型誤りの関数を同じファイルに置く。CLI は通っていないファイルの `contracts` を出さない。
    // LSP も、検査を通っていない文書には契約の行を付けない（「証明済み」を出さない）。
    let root = tmp("lspfail");
    let dir = root.join("ws");
    let text = module(
        "c",
        &[
            func(
                "inc",
                "x: Int",
                "x < 1000",
                "result == x + 1",
                "  return x + 1;",
            ),
            func("broken", "x: Int", "none", "none", "  return true;"),
        ],
    );
    let file = dir.join("c.sigil");
    write(&file, &text);
    assert!(cli_contracts(&dir, &file).is_empty());
    let l = lsp_lines(&dir, &file, &text, &["inc"]);
    assert_eq!(l, vec![None]);
    // 型誤りを直せば、同じ関数に「証明済み」の行が付く
    let fixed = text.replace("return true;", "return x;");
    write(&file, &fixed);
    let l = lsp_lines(&dir, &file, &fixed, &["inc"]);
    assert_eq!(l, vec![Some("証明済み（Passed）".to_string())]);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn server_passes_contracts_through_and_fails_closed_on_a_bad_shape() {
    let root = tmp("shape");
    let ws = root.join("ws");
    let snap = |name: &str, check: &str| {
        write(&ws.join(format!("{name}/m.sigil")), "x");
        write(&ws.join(format!("{name}/m.sigil.check")), check);
    };
    // 語彙の全部（Passed・CounterExample・Unverified・Stale）がそのまま通る
    snap(
        "vocab",
        &check_json(
            "CounterExample",
            "\"契約を持つ項目 4 件\"",
            &[
                citem("a", "Passed", "null", "null", "1700000000"),
                citem("b", "CounterExample", "null", "\"x=-1\"", "1700000000"),
                citem("c", "Unverified", "\"Timeout: 上限\"", "null", "null"),
                citem("d", "Stale", "\"Stale: 変わった\"", "null", "1700000000"),
            ]
            .join(","),
        ),
    );
    // `contracts` が無い（旧い出力）は空として通る
    snap(
        "absent",
        &check_json("Unverified", "\"NoContracts: x\"", ""),
    );
    let bad = |name: &str, c: String| snap(name, &check_json("Unverified", "\"r\"", &c));
    bad(
        "passed_with_reason",
        citem("a", "Passed", "\"なぜか\"", "null", "1"),
    );
    bad(
        "unverified_no_reason",
        citem("a", "Unverified", "null", "null", "1"),
    );
    bad(
        "passed_with_ce",
        citem("a", "Passed", "null", "\"x=1\"", "1"),
    );
    bad("failed_item", citem("a", "Failed", "\"r\"", "null", "1"));
    bad(
        "ce_with_reason",
        citem("a", "CounterExample", "\"r\"", "\"x=1\"", "1"),
    );
    bad(
        "ce_without_ce",
        citem("a", "CounterExample", "null", "null", "1"),
    );
    bad(
        "unverified_with_ce",
        citem("a", "Unverified", "\"r\"", "\"x=1\"", "1"),
    );
    bad("stale_no_reason", citem("a", "Stale", "null", "null", "1"));
    bad(
        "unknown_status",
        citem("a", "Verified", "null", "null", "1"),
    );
    bad(
        "ce_not_string",
        citem("a", "CounterExample", "null", "5", "1"),
    );
    bad("at_not_int", citem("a", "Passed", "null", "null", "\"t\""));
    bad("no_item", "{\"status\":\"Passed\",\"reason\":null,\"counter_example\":null,\"digest\":\"d\",\"checked_at\":1}".into());
    snap(
        "not_array",
        &check_json("Unverified", "\"r\"", "").replacen("]}", "],\"contracts\":{}}", 1),
    );
    let fake = verify_fake(&root);
    let (_s, port) = start(&ws, fake.to_str().unwrap(), None);

    let items = ide_contracts(port, "vocab");
    let st: Vec<&str> = items.iter().map(|i| i.1.as_str()).collect();
    assert_eq!(st, ["Passed", "CounterExample", "Unverified", "Stale"]);
    assert_eq!(items[1].3.as_deref(), Some("x=-1"));
    assert_eq!(items[2].2.as_deref(), Some("Timeout: 上限"));
    assert_eq!(items[0].2, None);
    let r = verify(port, r#"{"dir":0,"snapshot":"vocab"}"#);
    assert!(
        r.body.contains("\"checked_at\":{\"Some\":[1700000000]}"),
        "{}",
        r.body
    );
    assert!(r.body.contains("\"checked_at\":\"None\""), "{}", r.body);

    assert!(ide_contracts(port, "absent").is_empty());
    for name in [
        "passed_with_reason",
        "passed_with_ce",
        "failed_item",
        "ce_with_reason",
        "ce_without_ce",
        "unverified_with_ce",
        "unverified_no_reason",
        "stale_no_reason",
        "unknown_status",
        "ce_not_string",
        "at_not_int",
        "no_item",
        "not_array",
    ] {
        let r = verify(port, &format!("{{\"dir\":0,\"snapshot\":\"{name}\"}}"));
        assert_eq!(r.status, 502, "{name}: {}", r.body);
        assert!(r.body.contains("INVALID_SPEC_JSON"), "{name}: {}", r.body);
    }
    let _ = std::fs::remove_dir_all(&root);
}

/// 偽のコンパイラ: `<ファイル>.spec`・`<ファイル>.check` の中身を返す（無ければ空のモジュール・通過）。フラグで失敗に切り替える。
fn verify_fake(root: &Path) -> PathBuf {
    let c = root.join("fakeverify.sh");
    let script = r#"#!/bin/sh
cmd=$1
file=$5
if [ "$cmd" = spec ]; then
  [ -f "$0.failspec" ] && { echo oops >&2; exit 1; }
  if [ -f "$file.spec" ]; then cat "$file.spec"; exit 0; fi
  echo '{"format":1,"module":{"kind":"module","name":"m"},"items":[]}'
  exit 0
fi
if [ "$cmd" = check ]; then
  [ -f "$0.checkcrash" ] && { echo boom >&2; exit 2; }
  [ -f "$0.badjson" ] && { echo 'not json'; exit 0; }
  if [ -f "$file.check" ]; then cat "$file.check"; exit 0; fi
  echo '{"format":1,"ok":true,"diagnostics":[],"checks":[{"file":"a","kind":"TypeCheck","status":"Passed","reason":null,"diagnostic":null},{"file":"a","kind":"EffectCheck","status":"Passed","reason":null,"diagnostic":null},{"file":"a","kind":"ContractVerification","status":"Unverified","reason":"静的証明器が無い","diagnostic":null}]}'
  exit 0
fi
exit 3
"#;
    std::fs::write(&c, script).unwrap();
    std::fs::set_permissions(&c, std::fs::Permissions::from_mode(0o755)).unwrap();
    c
}

const DRIVER: &str = r#"
const { chromium } = require('playwright');
(async () => {
  const [port, ...snaps] = process.argv.slice(2);
  const browser = await chromium.launch({ args: ['--no-sandbox', '--disable-dev-shm-usage'] });
  const out = [];
  for (const snap of snaps) {
    const page = await browser.newPage();
    const errors = [];
    page.on('pageerror', (e) => errors.push(String(e)));
    let wasmType = null;
    page.on('response', (r) => { if (r.url().endsWith('.wasm')) wasmType = r.headers()['content-type']; });
    await page.goto(`http://127.0.0.1:${port}/`);
    await page.waitForSelector('#snap-v');
    const read = () => page.evaluate(() => ({
      status: document.getElementById('verify-status').textContent,
      summary: document.getElementById('verify-summary').textContent,
      lines: [...document.querySelectorAll('#verify-lines li')].map((e) => e.textContent),
      note: document.getElementById('verify-note').textContent,
    }));
    const before = await read();
    await page.fill('#snap-v', snap);
    await page.click('#verify');
    await page.waitForFunction(() => { const t = document.getElementById('verify-status').textContent; return t !== '' && t !== '読み込み中' && !t.startsWith('未実施'); }, null, { timeout: 120000 });
    const after = await read();
    // 結果を出した後で入力を変えると、前回の結果は陳腐化と表示される
    await page.fill('#snap-v', snap + '_changed');
    const stale = await read();
    // 検査中に入力を変えると、届いた結果は現在の入力と合わないので陳腐化と表示される
    await page.route('**/api/verification*', async (route) => { await new Promise((r) => setTimeout(r, 1500)); await route.continue(); });
    await page.fill('#snap-v', snap);
    await page.click('#verify');
    await page.waitForFunction(() => document.getElementById('verify-status').textContent === '読み込み中', null, { timeout: 120000 });
    await page.fill('#snap-v', snap + '_during');
    await page.waitForFunction(() => document.getElementById('verify-status').textContent !== '読み込み中', null, { timeout: 120000 });
    const during = await read();
    out.push({ snap, before, after, stale, during, errors, wasmType });
    await page.close();
  }
  await browser.close();
  console.log(JSON.stringify(out));
})().catch((e) => { console.error(e); process.exit(1); });
"#;

#[test]
fn client_shows_contract_items_the_same_for_js_and_wasm_and_proves_only_from_passed() {
    if !have_playwright() {
        assert!(
            std::env::var_os("SIGIL_REQUIRE_BROWSERS").is_none(),
            "Node.js と Playwright が必須だが見つからない"
        );
        eprintln!("Node.js／Playwright が無いため読み飛ばした（CI の browser ジョブで確認する）");
        return;
    }
    let root = tmp("browser");
    let ws = root.join("ws");
    real_workspace(&ws);
    let script = root.join("driver.js");
    std::fs::write(&script, DRIVER).unwrap();
    // 偽のコンパイラ: 証明済みが 1 つも無い（未検証・陳腐化だけ。型検査・効果検査は Passed）
    let ws2 = root.join("ws2");
    write(&ws2.join("nop/m.sigil"), "x");
    write(
        &ws2.join("nop/m.sigil.check"),
        &check_json(
            "Stale",
            "\"Stale: 検査中にソースが変わった\"",
            &[
                citem(
                    "u",
                    "Unverified",
                    "\"MayOverflow: 桁あふれ\"",
                    "null",
                    "null",
                ),
                citem("s", "Stale", "\"Stale: 変わった\"", "null", "1700000000"),
            ]
            .join(","),
        ),
    );
    let fake = verify_fake(&root);

    let mut results = Vec::new();
    for emit in ["js", "wasm"] {
        let client = build_client(emit, &root.join(format!("dist_{emit}")));
        let (_s1, p1) = start(&ws, SIGIL, Some(&client));
        let real = run_driver(&script, p1, &["s1", "s2"]);
        let (_s2, p2) = start(&ws2, fake.to_str().unwrap(), Some(&client));
        let nop = run_driver(&script, p2, &["nop"]);
        results.push((real, nop));
    }
    let strip = |s: &str| {
        let mark = " 時刻(UNIX秒): ";
        let mut t = s
            .replace("\"wasmType\":null", "")
            .replace("\"wasmType\":\"application/wasm\"", "");
        while let Some(a) = t.find(mark) {
            let rest = &t[a + mark.len()..];
            let n = rest.chars().take_while(|c| c.is_ascii_digit()).count();
            t.replace_range(a..a + mark.len() + n, "");
        }
        t
    };
    assert_eq!(
        strip(&results[0].0),
        strip(&results[1].0),
        "js と wasm の表示が違う"
    );
    assert_eq!(
        strip(&results[0].1),
        strip(&results[1].1),
        "js と wasm の表示が違う"
    );

    // 画面の行（`after.lines`）を取り出す
    let lines = |out: &str, i: usize| -> Vec<String> {
        let v = parse(out).unwrap();
        let e = &v.as_array().unwrap()[i];
        assert_eq!(
            e.get("errors").unwrap().as_array().unwrap().len(),
            0,
            "{out}"
        );
        e.get("after")
            .unwrap()
            .get("lines")
            .unwrap()
            .as_array()
            .unwrap()
            .iter()
            .map(|l| l.as_str().unwrap().to_string())
            .collect()
    };
    for (real, nop) in &results {
        // s1: 証明済み 1 件・反例あり 1 件・未検証 1 件。「証明済み」は Passed の項目の行だけ
        let s1 = lines(real, 0);
        let proved: Vec<&String> = s1.iter().filter(|l| l.contains("証明済み")).collect();
        assert_eq!(proved.len(), 1, "{s1:?}");
        assert!(proved[0].contains("契約 inc: 証明済み（Passed）"), "{s1:?}");
        assert!(
            s1.iter()
                .any(|l| l.contains("契約 bad: 反例あり（CounterExample）")
                    && l.contains("反例: x=")),
            "{s1:?}"
        );
        assert!(
            s1.iter()
                .any(|l| l.contains("契約 half: 未検証（Unverified）（OutOfScope")),
            "{s1:?}"
        );
        // モジュール単位の契約検証は反例あり（集約）で、証明済みではない
        assert!(
            s1.iter().any(|l| l.contains("契約検証（ContractVerification）: 反例あり（CounterExample）")),
            "{s1:?}"
        );
        assert!(
            s1.iter()
                .any(|l| l.contains("型検査（TypeCheck）: 成功（Passed。契約の証明ではない）")),
            "{s1:?}"
        );
        // s2: 全項目が Passed なので、モジュール単位も証明済み
        let s2 = lines(real, 1);
        assert!(
            s2.iter()
                .any(|l| l.contains("契約検証（ContractVerification）: 証明済み（Passed）")),
            "{s2:?}"
        );
        assert!(
            s2.iter()
                .any(|l| l.contains("契約 inc: 証明済み（Passed）")),
            "{s2:?}"
        );
        // 偽: 未検証・陳腐化・型検査と効果検査の Passed だけ。「証明済み」はどこにも出ない
        let n = lines(nop, 0);
        assert!(
            n.iter()
                .any(|l| l.contains("契約 u: 未検証（Unverified）（MayOverflow")),
            "{n:?}"
        );
        assert!(
            n.iter()
                .any(|l| l.contains("契約 s: 陳腐化（Stale）（Stale")),
            "{n:?}"
        );
        assert!(
            n.iter().any(
                |l| l.contains("型検査（TypeCheck）: 成功（Passed。契約の証明ではない）")
                    && !l.contains("証明済み")
            ),
            "{n:?}"
        );
        assert!(n.iter().all(|l| !l.contains("証明済み")), "{n:?}");
    }
    let _ = std::fs::remove_dir_all(&root);
}
