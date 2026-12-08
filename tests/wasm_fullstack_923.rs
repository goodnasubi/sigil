//! Issue #923（P2-4 実装段 5）の試験: `sigil build --target fullstack --emit wasm` と、静的配信の CSP・MIME（ADR 0041 補足）。
//!
//! 既定は JS のまま（`dist/client` に `.wasm` が無く、CSP は ADR 0041 決定 4 のまま）。Wasm を選ぶと `dist/client` に `.wasm` が置かれ、
//! サーバーが `.wasm` を `application/wasm` で返し、`text/html` の応答だけ `'wasm-unsafe-eval'` を許す（`'unsafe-eval'` は許さない）。
//! Wasm で対応外のとき JS へは切り替えず、ビルドを失敗させる（`dist` を残さない）。
//! **Node.js・ローカルサーバーでの確認は実ブラウザでの動作を意味しない**（ADR 0042 決定 7 の実ブラウザ確認は別に残る）。
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");
const CLIENT: &str = include_str!("fullstack_911/client.sigil");
const SHARED: &str = include_str!("fullstack_911/shared_dto.sigil");
const SERVER: &str = include_str!("fullstack_911/server_main.sigil");

const CSP_JS: &str = "default-src 'self'; script-src 'self'; style-src 'self'; object-src 'none';";
const CSP_WASM: &str =
    "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; object-src 'none';";

/// JS 出力では動くが Wasm 出力では対応外（`ui.display` の Float。後続段）のクライアント。
const FLOAT_CLIENT: &str = r#"module app.client
  targets browser
  trust none

struct Model {
  x: Float
}

enum Event {
  Noop
}

fn view(m: &Model) -> UiNode<Event>
  intent "Float を表示する画面"
  requires none
  ensures none
  effects none
{
  let mut k = List.new();
  k.push(ui.text(ui.display(&m.x)));
  return ui.element(UiTag.Div, List.new(), k);
}

fn update(m: &mut Model, e: Event) -> Unit
  intent "何もしない"
  requires none
  ensures none
  effects none
{
  match e {
    Event.Noop => {
    }
  }
}

fn start(root: UiRoot) -> Result<UiMount, UiError>
  intent "開始する"
  requires none
  ensures none
  effects dom
{
  return ui.mount(root, Model { x: 1.5 }, UiProgram { view: view, update: update });
}
"#;

fn project(tag: &str, client: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sigil_fs923_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("app")).unwrap();
    std::fs::write(d.join("app/client.sigil"), client).unwrap();
    std::fs::write(d.join("app/shared_dto.sigil"), SHARED).unwrap();
    std::fs::write(d.join("app/server_main.sigil"), SERVER).unwrap();
    d
}

fn fullstack(dir: &Path, emit: Option<&str>) -> (i32, String) {
    let mut a = vec!["build", "--target", "fullstack"];
    if let Some(e) = emit {
        a.extend_from_slice(&["--emit", e]);
    }
    a.extend_from_slice(&[
        "--root",
        ".",
        "--client",
        "app/client.sigil",
        "start",
        "--server",
        "app/server_main.sigil",
        "serve_public",
        "-o",
        "dist",
    ]);
    let o = Command::new(SIGIL)
        .current_dir(dir)
        .args(a)
        .output()
        .unwrap();
    (
        o.status.code().unwrap_or(-1),
        format!(
            "{}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        ),
    )
}

struct Server {
    child: Child,
    port: u16,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn start(exe: &Path, env: &[(&str, &str)]) -> Server {
    let mut cmd = Command::new(exe);
    cmd.env("SIGIL_APP_HOST", "127.0.0.1")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (k, v) in env {
        cmd.env(k, v);
    }
    let mut child = cmd.spawn().unwrap();
    let stdout = child.stdout.take().unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        let mut r = BufReader::new(stdout);
        let _ = r.read_line(&mut line);
        let _ = tx.send(line);
        let mut sink = Vec::new();
        let _ = r.read_to_end(&mut sink);
    });
    let line = rx
        .recv_timeout(Duration::from_secs(10))
        .expect("待ち受けの番号が出ない");
    Server {
        child,
        port: line.trim().parse().expect("待ち受けの番号"),
    }
}

struct Reply {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Reply {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
}

fn get(port: u16, target: &str) -> Reply {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    write!(
        s,
        "GET {target} HTTP/1.1\r\nHost: local\r\nConnection: close\r\nContent-Length: 0\r\n\r\n"
    )
    .unwrap();
    let mut raw = Vec::new();
    let _ = s.read_to_end(&mut raw);
    let at = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("応答の区切り");
    let head = String::from_utf8_lossy(&raw[..at]).to_string();
    let mut lines = head.lines();
    let status = lines
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|c| c.parse().ok())
        .unwrap_or(0);
    let headers = lines
        .filter_map(|l| l.split_once(": "))
        .map(|(k, v)| (k.to_ascii_lowercase(), v.to_string()))
        .collect();
    Reply {
        status,
        headers,
        body: raw[at + 4..].to_vec(),
    }
}

#[test]
fn default_stays_js_and_csp_is_unchanged() {
    let dir = project("js", CLIENT);
    let (c, m) = fullstack(&dir, None);
    assert_eq!(c, 0, "{m}");
    assert!(!dir.join("dist/client/app.wasm").exists(), "既定は JS");
    let (c, m) = fullstack(&dir, Some("js"));
    assert_eq!(c, 0, "--emit js は既定と同じ: {m}");
    assert!(!dir.join("dist/client/app.wasm").exists());
    let server = start(
        &dir.join("dist/server/app"),
        &[("STATIC_DIR", dir.join("dist/client").to_str().unwrap())],
    );
    for t in ["/", "/index.html", "/app.mjs", "/boot.mjs"] {
        let r = get(server.port, t);
        assert_eq!(r.status, 200, "{t}");
        assert_eq!(r.header("content-security-policy"), Some(CSP_JS), "{t}");
    }
    assert_eq!(get(server.port, "/app.wasm").status, 404);
}

#[test]
fn wasm_client_is_built_and_served_with_mime_and_csp() {
    let dir = project("wasm", CLIENT);
    let (c, m) = fullstack(&dir, Some("wasm"));
    assert_eq!(c, 0, "{m}");
    for f in [
        "dist/client/app.mjs",
        "dist/client/app.wasm",
        "dist/client/boot.mjs",
        "dist/client/index.html",
        "dist/server/app",
    ] {
        assert!(dir.join(f).is_file(), "{f}");
    }
    let first = std::fs::read(dir.join("dist/client/app.wasm")).unwrap();
    let (c, m) = fullstack(&dir, Some("wasm"));
    assert_eq!(c, 0, "{m}");
    assert_eq!(
        first,
        std::fs::read(dir.join("dist/client/app.wasm")).unwrap(),
        "決定論"
    );
    let server = start(
        &dir.join("dist/server/app"),
        &[("STATIC_DIR", dir.join("dist/client").to_str().unwrap())],
    );
    let w = get(server.port, "/app.wasm");
    assert_eq!(w.status, 200);
    assert_eq!(w.header("content-type"), Some("application/wasm"));
    assert_eq!(w.header("x-content-type-options"), Some("nosniff"));
    assert_eq!(
        w.header("content-security-policy"),
        Some(CSP_JS),
        "HTML 以外は決定 4 のまま"
    );
    assert_eq!(w.body, first);
    for t in ["/", "/index.html"] {
        let r = get(server.port, t);
        assert_eq!(
            r.header("content-type"),
            Some("text/html; charset=utf-8"),
            "{t}"
        );
        let csp = r.header("content-security-policy").unwrap();
        assert_eq!(csp, CSP_WASM, "{t}");
        assert!(!csp.contains("'unsafe-eval'") && !csp.contains("unsafe-inline"));
    }
    for t in ["/app.mjs", "/boot.mjs"] {
        let r = get(server.port, t);
        assert_eq!(r.header("content-security-policy"), Some(CSP_JS), "{t}");
    }
}

#[test]
fn unsupported_wasm_client_fails_without_js_fallback_or_output() {
    let dir = project("unsup", FLOAT_CLIENT);
    // JS では通る。
    let (c, m) = fullstack(&dir, None);
    assert_eq!(c, 0, "JS なら通る: {m}");
    let _ = std::fs::remove_dir_all(dir.join("dist"));
    let (c, m) = fullstack(&dir, Some("wasm"));
    assert_eq!(c, 1, "{m}");
    assert!(
        m.contains("wasm") && m.contains("JS へは切り替えない"),
        "{m}"
    );
    assert!(!dir.join("dist").exists(), "dist が残っている");
}

#[test]
fn fullstack_rejects_native_emit_and_ui() {
    let dir = project("flags", CLIENT);
    for extra in [["--emit", "native"], ["--ui", "--ui"]] {
        let mut a = vec!["build", "--target", "fullstack"];
        a.extend_from_slice(&extra);
        a.extend_from_slice(&[
            "--root",
            ".",
            "--client",
            "app/client.sigil",
            "start",
            "--server",
            "app/server_main.sigil",
            "serve_public",
            "-o",
            "dist",
        ]);
        let o = Command::new(SIGIL)
            .current_dir(&dir)
            .args(a)
            .output()
            .unwrap();
        assert_eq!(o.status.code(), Some(1), "{extra:?}");
    }
    assert!(!dir.join("dist").exists());
}
