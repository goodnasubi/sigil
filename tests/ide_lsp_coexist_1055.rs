//! Issue #1055（ADR 0043 決定 7「AI 向け LSP の維持」）。`sigil ide` の稼働中に `sigil lsp` を起動し、文書を開いて
//! 診断（`publishDiagnostics`）と hover が返ることを確かめる。
//!
//! - 診断・hover の結果は、IDE を起動していない状態で同じ操作列を行った結果（基準）と一致する。
//! - 診断は `sigil check --json` の誤り（種類・行・列・文言）と、hover の契約の行は IDE の `/api/verification` の `contracts` と一致する
//!   （既存の一致試験 `lsp_consistency_999`・`ide_contracts_1049` と同じ入力・期待値の考え方）。
//! - 型誤りのある文書は、hover に契約の行（「証明済み」）が付かない（型検査合格・契約証明済みを偽装しない前提を崩さない）。
//! - LSP を動かしている間も、前後で IDE の API が同じ応答を返す（IDE が止まらない・応答が変わらない）。
#![cfg(unix)]

use sigil::json::{obj, parse, Value};
use sigil::lsp::{path_to_uri, read_frame, Frame, MAX_BODY};
use std::io::{BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::sync::OnceLock;
use std::time::Duration;

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");

struct Server(Child);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn tmp(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sigil_ide_lsp_1055_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn write(p: &Path, s: &str) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, s).unwrap();
}

/// クライアントのキャッシュ（`sigil ide --prepare` で 1 回だけビルド）。
fn cache() -> &'static Path {
    static C: OnceLock<PathBuf> = OnceLock::new();
    C.get_or_init(|| {
        let d =
            std::env::temp_dir().join(format!("sigil_ide_lsp_1055_cache_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let o = Command::new(SIGIL)
            .args(["ide", "--prepare"])
            .env("SIGIL_IDE_CACHE", &d)
            .output()
            .unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        d
    })
}

/// `sigil ide` を `ws` を許可ディレクトリとして起動し、待ち受けのポートを返す。
fn start_ide(ws: &Path) -> (Server, u16) {
    let mut child = Command::new(SIGIL)
        .current_dir(ws)
        .args(["ide", "--port", "0"])
        .env("SIGIL_IDE_CACHE", cache())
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

fn get(port: u16, target: &str) -> (u16, String) {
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
    (head[9..12].parse().unwrap(), body.to_string())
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

/// IDE の `/api/verification`（スナップショット `snap`）の本文。時刻（`timestamp`・`checked_at`）は実行ごとに違うので除く。
fn ide_verification(port: u16, snap: &str) -> String {
    let req = format!("{{\"dir\":0,\"snapshot\":\"{snap}\"}}");
    let (st, body) = get(port, &format!("/api/verification?req={}", enc(&req)));
    assert_eq!(st, 200, "{body}");
    strip_times(&body)
}

fn strip_times(s: &str) -> String {
    let mut t = s.to_string();
    for key in ["\"timestamp\":{\"Some\":[", "\"checked_at\":{\"Some\":["] {
        let mut at = 0;
        while let Some(a) = t[at..].find(key) {
            let from = at + a + key.len();
            let n = t[from..].chars().take_while(|c| c.is_ascii_digit()).count();
            t.replace_range(from..from + n, "T");
            at = from + 1;
        }
    }
    t
}

fn func(name: &str, body: &str, ret: &str) -> String {
    format!(
        "pub fn {name}(x: Int) -> {ret}\n  intent \"試験\"\n  requires x < 1000\n  ensures result == x + 1\n  effects none\n{{\n  {body}\n}}\n\n"
    )
}

fn module(name: &str, fns: &str) -> String {
    format!("module {name}\n  targets server\n  trust none\n\n{fns}")
}

/// 型誤りのある版（`inc` は証明できる形だが、同じファイルの `broken` が型検査に落ちる）。
fn bad_src() -> String {
    module(
        "c",
        &(func("inc", "return x + 1;", "Int") + &func("broken", "return true;", "Int")),
    )
}

/// 直した版（検査を通り、`inc` は証明済みになる）。
fn good_src() -> String {
    module(
        "c",
        &(func("inc", "return x + 1;", "Int") + &func("broken", "return x + 1;", "Int")),
    )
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
        let params = obj(vec![
            ("capabilities", obj(vec![("general", obj(vec![]))])),
            ("rootUri", path_to_uri(root).into()),
        ]);
        l.send(obj(vec![
            ("jsonrpc", "2.0".into()),
            ("id", 1i64.into()),
            ("method", "initialize".into()),
            ("params", params),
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
        match self.out.recv_timeout(Duration::from_secs(30)) {
            Ok(Frame::Body(b)) => parse(std::str::from_utf8(&b).unwrap()).unwrap(),
            f => panic!("本文が来ない: {f:?}"),
        }
    }

    /// 次の `publishDiagnostics` の診断の列を `(code, 行, 列, 文言)` で返す。
    fn diagnostics(&mut self) -> Vec<(String, i64, i64, String)> {
        let m = self.recv();
        assert_eq!(
            m.get("method").and_then(Value::as_str),
            Some("textDocument/publishDiagnostics"),
            "{m}"
        );
        m.get("params")
            .unwrap()
            .get("diagnostics")
            .and_then(Value::as_array)
            .unwrap()
            .iter()
            .map(|d| {
                let start = d.get("range").unwrap().get("start").unwrap();
                (
                    d.get("code")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                    start.get("line").and_then(Value::as_i64).unwrap(),
                    start.get("character").and_then(Value::as_i64).unwrap(),
                    d.get("message")
                        .and_then(Value::as_str)
                        .unwrap()
                        .to_string(),
                )
            })
            .collect()
    }

    fn open(&mut self, path: &Path, text: &str) -> Vec<(String, i64, i64, String)> {
        let doc = obj(vec![
            ("uri", path_to_uri(path).into()),
            ("languageId", "sigil".into()),
            ("version", 1i64.into()),
            ("text", text.into()),
        ]);
        self.notify("textDocument/didOpen", obj(vec![("textDocument", doc)]));
        self.diagnostics()
    }

    fn change(&mut self, path: &Path, text: &str) -> Vec<(String, i64, i64, String)> {
        let doc = obj(vec![("uri", path_to_uri(path).into())]);
        let c = obj(vec![("text", text.into())]);
        self.notify(
            "textDocument/didChange",
            obj(vec![
                ("textDocument", doc),
                ("contentChanges", Value::Arr(vec![c])),
            ]),
        );
        self.diagnostics()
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
        Some(
            v.get("contents")
                .unwrap()
                .get("value")
                .and_then(Value::as_str)
                .unwrap()
                .to_string(),
        )
    }
}

/// 操作列の結果: 型誤りの版の診断・hover、直した版の診断・hover。
#[derive(Debug, PartialEq)]
struct Session {
    bad_diags: Vec<(String, i64, i64, String)>,
    bad_hover: Option<String>,
    good_diags: Vec<(String, i64, i64, String)>,
    good_hover: Option<String>,
}

fn decl_line(text: &str, name: &str) -> i64 {
    text.lines()
        .position(|l| l.starts_with(&format!("pub fn {name}(")))
        .unwrap() as i64
}

/// `file`（モジュール `m.c`）を開き、型誤りの版 → 直した版の順に診断と hover（`inc` の宣言）を取る。`between` は各段の間に呼ぶ。
fn session(root: &Path, file: &Path, between: &mut dyn FnMut(&str)) -> Session {
    let (bad, good) = (bad_src(), good_src());
    write(file, &bad);
    let mut l = Lsp::start(root);
    let bad_diags = l.open(file, &bad);
    between("opened");
    let bad_hover = l.hover(file, decl_line(&bad, "inc"), 7);
    between("hovered-bad");
    write(file, &good);
    let good_diags = l.change(file, &good);
    between("changed");
    let good_hover = l.hover(file, decl_line(&good, "inc"), 7);
    between("hovered-good");
    Session {
        bad_diags,
        bad_hover,
        good_diags,
        good_hover,
    }
}

#[test]
fn lsp_diagnostics_and_hover_work_while_the_ide_runs_and_match_the_baseline() {
    let root = tmp("coexist");
    let ws = root.join("ws");
    // LSP の根とモジュールの配置: `s1/c.sigil`（モジュール `c`）。IDE のスナップショットも `s1`。
    let dir = ws.join("s1");
    let file = dir.join("c.sigil");

    // 基準: IDE を起動していない状態
    let base = session(&dir, &file, &mut |_| {});

    // IDE を起動し、LSP の操作の間に IDE の API を呼ぶ（IDE が応答し続けることを確かめる）
    write(&file, &good_src());
    let (_ide, port) = start_ide(&ws);
    let before = ide_verification(port, "s1");
    let mut calls = 0;
    let with_ide = session(&dir, &file, &mut |step| {
        calls += 1;
        let (st, _) = get(port, &format!("/api/workspace?dir=0&step={step}"));
        assert_eq!(st, 200, "{step}");
    });
    assert_eq!(calls, 4);

    // 診断・hover は、IDE の稼働の有無によらず同じ
    assert_eq!(with_ide, base);

    // 型誤りの版: 診断が 1 件返り、hover に契約の行は付かない（型検査合格・証明済みを偽装しない）
    assert_eq!(with_ide.bad_diags.len(), 1, "{:?}", with_ide.bad_diags);
    let (code, line, _col, msg) = &with_ide.bad_diags[0];
    assert_eq!(code, "TypeMismatch", "{msg}");
    assert_eq!(*line, decl_line(&bad_src(), "broken") + 6, "{msg}");
    let bh = with_ide
        .bad_hover
        .as_deref()
        .expect("型誤りの版でも hover は返る");
    assert!(bh.starts_with("関数 inc（公開）"), "{bh}");
    assert!(!bh.contains("契約の検証"), "{bh}");

    // 直した版: 診断なし。hover は仕様の塊と、証明済みの契約の行
    assert!(with_ide.good_diags.is_empty(), "{:?}", with_ide.good_diags);
    let gh = with_ide.good_hover.as_deref().unwrap();
    assert!(gh.starts_with("関数 inc（公開）"), "{gh}");
    assert!(gh.contains("契約の検証: 証明済み（Passed）"), "{gh}");

    // IDE の稼働中も同じ入力で、LSP の診断は `sigil check --json` の誤りと、hover の契約の行は IDE の `contracts` と一致する
    let ide_after = ide_verification(port, "s1");
    assert_eq!(ide_after, before, "LSP を動かしても IDE の応答は変わらない");
    assert!(
        ide_after.contains("\"item\":\"inc\",\"status\":\"Passed\""),
        "IDE の contracts も inc を証明済みとする（LSP の hover と同じ）: {ide_after}"
    );

    // 型誤りの版を CLI にかけた誤りと LSP の診断が同じ位置・文言
    write(&file, &bad_src());
    let o = Command::new(SIGIL)
        .args(["check", "--json", "--root"])
        .arg(&dir)
        .arg(&file)
        .output()
        .unwrap();
    let cli = parse(&String::from_utf8_lossy(&o.stdout)).unwrap();
    let d = &cli.get("diagnostics").unwrap().as_array().unwrap()[0];
    assert_eq!(
        d.get("message").and_then(Value::as_str),
        Some(msg.as_str()),
        "CLI と LSP の文言"
    );
    assert_eq!(
        d.get("kind").and_then(Value::as_str),
        Some(code.as_str()),
        "CLI と LSP の種類"
    );
    assert_eq!(
        d.get("line").and_then(Value::as_i64),
        Some(*line + 1),
        "CLI と LSP の行（CLI は 1 始まり）"
    );
    let _ = std::fs::remove_dir_all(&root);
}
