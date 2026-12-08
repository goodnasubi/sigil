//! P2-3 段 3（Issue #909）: `server.serve`・`server.static_dir` を実際に待ち受けさせ、TCP で確かめる。
//! ネイティブの実行ファイルを起動し、型付き経路・静的配信・パストラバーサルの拒否・起動の拒否（fail-closed）、
//! 段 2 のクライアント（実サーバー相手の fetch 往復）を固定する。実ブラウザ・P1 コンテナでの確認は後段（ADR 0041 決定 7）。
mod common;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

const MAIN: &str = include_str!("server_e2e_909/main.sigil");
const SHARED: &str = include_str!("server_e2e_909/shared.sigil");
const GREET: &str = include_str!("client_programs_901/greet.sigil");
const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");

const CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self'; object-src 'none';";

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

fn build(tag: &str, entry: &str) -> (PathBuf, PathBuf) {
    let dir = common::native::scratch(tag);
    let exe = dir.join("server");
    sigil::native::build(
        &[MAIN, SHARED],
        entry,
        &sigil::codegen::Opts::default(),
        &exe,
    )
    .unwrap();
    (dir, exe)
}

fn fixtures(dir: &Path) -> PathBuf {
    let outside = dir.join("outside");
    let root = dir.join("static");
    std::fs::create_dir_all(root.join("sub")).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("secret.txt"), "TOPSECRET").unwrap();
    std::fs::write(root.join("index.html"), "<h1>home</h1>").unwrap();
    std::fs::write(root.join("app.mjs"), "export const x = 1;").unwrap();
    std::fs::write(root.join("style.css"), "body{}").unwrap();
    std::fs::write(root.join("logo.svg"), "<svg/>").unwrap();
    std::fs::write(root.join("data.bin"), [0u8, 1, 2]).unwrap();
    std::fs::write(root.join("sub/page.html"), "<p>sub</p>").unwrap();
    std::fs::write(root.join(".hidden"), "TOPSECRET").unwrap();
    std::os::unix::fs::symlink("../outside/secret.txt", root.join("link.txt")).unwrap();
    root
}

fn start(exe: &Path, static_dir: &Path, env: &[(&str, &str)]) -> Server {
    let mut cmd = Command::new(exe);
    cmd.env("SIGIL_APP_HOST", "127.0.0.1")
        .env("STATIC_DIR", static_dir)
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
        // 以後は読み捨てる（パイプが詰まらないように）。
        let mut sink = Vec::new();
        let _ = r.read_to_end(&mut sink);
    });
    let line = rx
        .recv_timeout(Duration::from_secs(10))
        .expect("待ち受けの番号が出ない");
    let port: u16 = line.trim().parse().expect("待ち受けの番号");
    Server { child, port }
}

struct Reply {
    status: u16,
    headers: Vec<(String, String)>,
    body: String,
}

impl Reply {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
}

fn http(port: u16, method: &str, target: &str, headers: &str, body: &str) -> Reply {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    write!(
        s,
        "{method} {target} HTTP/1.1\r\nHost: local\r\nConnection: close\r\n{headers}Content-Length: {}\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    let mut raw = Vec::new();
    let _ = s.read_to_end(&mut raw);
    let text = String::from_utf8_lossy(&raw).to_string();
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    let mut lines = head.lines();
    let status: u16 = lines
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
        body: body.to_string(),
    }
}

#[test]
fn static_files_and_typed_routes_over_tcp() {
    let (dir, exe) = build("server-e2e-909-public", "serve_public");
    let root = fixtures(&dir);
    let server = start(&exe, &root, &[]);
    let port = server.port;
    // 静的配信: MIME・nosniff・CSP。
    for (target, mime, body) in [
        ("/", "text/html; charset=utf-8", "<h1>home</h1>"),
        ("/index.html", "text/html; charset=utf-8", "<h1>home</h1>"),
        (
            "/app.mjs",
            "text/javascript; charset=utf-8",
            "export const x = 1;",
        ),
        ("/style.css", "text/css; charset=utf-8", "body{}"),
        ("/logo.svg", "image/svg+xml", "<svg/>"),
        ("/data.bin", "application/octet-stream", "\u{0}\u{1}\u{2}"),
        ("/sub/page.html", "text/html; charset=utf-8", "<p>sub</p>"),
    ] {
        let r = http(port, "GET", target, "", "");
        assert_eq!(r.status, 200, "{target}");
        assert_eq!(r.header("content-type"), Some(mime), "{target}");
        assert_eq!(
            r.header("x-content-type-options"),
            Some("nosniff"),
            "{target}"
        );
        assert_eq!(r.header("content-security-policy"), Some(CSP), "{target}");
        assert_eq!(r.body, body, "{target}");
    }
    // 配信しないもの: 隠しファイル・シンボリックリンク・ディレクトリ（index なし）・存在しない。
    for target in ["/.hidden", "/link.txt", "/sub", "/nope.html"] {
        let r = http(port, "GET", target, "", "");
        assert_eq!(r.status, 404, "{target}");
        assert!(!r.body.contains("TOPSECRET"), "{target}");
    }
    // パストラバーサル・不正な経路は 400（または 404）で、ディレクトリの外のファイルを返さない。
    for target in [
        "/../outside/secret.txt",
        "/%2e%2e/outside/secret.txt",
        "/%2E%2E%2Foutside/secret.txt",
        "/sub/../index.html",
        "//index.html",
        "/%00",
        "/index.html%00.png",
        "/%0d%0a",
        "/sub%5c..%5cindex.html",
        "/%252e%252e/outside/secret.txt",
        "/link.txt/../../outside/secret.txt",
    ] {
        let r = http(port, "GET", target, "", "");
        assert!(r.status == 400 || r.status == 404, "{target}: {}", r.status);
        assert!(!r.body.contains("TOPSECRET"), "{target}");
    }
    // 型付き経路: 往復・ヘッダ・拒否。
    let r = http(port, "POST", "/api/greet", "", r#"{"name":"ann"}"#);
    assert_eq!(r.status, 200);
    assert_eq!(r.body, r#"{"greeting":"hi ann","count":3}"#);
    assert_eq!(
        r.header("content-type"),
        Some("application/json; charset=utf-8")
    );
    assert_eq!(r.header("x-content-type-options"), Some("nosniff"));
    assert_eq!(r.header("cache-control"), Some("no-store"));
    for (method, target, body, status) in [
        ("GET", "/api/greet", "", 405),
        ("POST", "/api/greet", "{", 400),
        ("POST", "/api/greet", r#"{"name":1}"#, 422),
        ("POST", "/api/greet", r#"{"name":"a","x":1}"#, 422),
        ("POST", "/api/other", "{}", 404),
        ("POST", "/index.html", "{}", 404),
    ] {
        let r = http(port, method, target, "", body);
        assert_eq!(r.status, status, "{method} {target} {body}");
    }
    // 本文の上限（既定 64 KiB）。
    let big = format!(r#"{{"name":"{}"}}"#, "a".repeat(70_000));
    assert_eq!(http(port, "POST", "/api/greet", "", &big).status, 413);
    std::fs::remove_dir_all(dir).unwrap();
}

/// 起動できない設定は、待ち受ける前に（番号を出さずに）7（serve が Err）を返して止まる。
#[test]
fn startup_failures_are_fail_closed() {
    for (entry, env) in [
        // 認証つきの経路があるのに、鍵の設定がない。
        ("serve_auth", Vec::<(&str, &str)>::new()),
        // 存在しない静的ディレクトリ。
        ("serve_bad_static", vec![]),
        // 重なる経路の登録。
        ("serve_bad_route", vec![]),
    ] {
        let (dir, exe) = build(&format!("server-e2e-909-{entry}"), entry);
        let out = Command::new(&exe)
            .env("SIGIL_APP_HOST", "127.0.0.1")
            .envs(env)
            .output()
            .unwrap();
        // 起動を拒否した入口は 7 を返す（実行ファイルは返り値を標準出力へ書く）。待ち受けの番号は先に出ていない。
        assert_eq!(
            String::from_utf8_lossy(&out.stdout).trim(),
            "7",
            "{entry}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
}

/// 静的配信の上限（Issue #911）: 1024 件を超えるディレクトリ・保持の総量の超過は、無言で切り捨てずに起動を拒否する。
/// ちょうど 1024 件は起動できる。
#[test]
fn static_limits_fail_closed_instead_of_truncating() {
    let (dir, exe) = build("server-e2e-909-static-limits", "serve_public");
    let many = |n: usize| {
        let d = dir.join(format!("many{n}"));
        std::fs::create_dir_all(&d).unwrap();
        for i in 0..n {
            std::fs::write(d.join(format!("f{i:04}.txt")), "x").unwrap();
        }
        d
    };
    for (n, ok) in [(1024usize, true), (1025, false)] {
        let d = many(n);
        if ok {
            let server = start(&exe, &d, &[]);
            assert_eq!(http(server.port, "GET", "/f0000.txt", "", "").status, 200);
            drop(server);
        } else {
            let out = Command::new(&exe)
                .env("SIGIL_APP_HOST", "127.0.0.1")
                .env("STATIC_DIR", &d)
                .output()
                .unwrap();
            assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "7", "{n} 件");
        }
    }
    // 総量: 8 MB のファイルを 9 つ（72 MB）は 64 MiB を超える。
    let big = dir.join("big");
    std::fs::create_dir_all(&big).unwrap();
    for i in 0..9 {
        std::fs::write(big.join(format!("b{i}.bin")), vec![0u8; 8_000_000]).unwrap();
    }
    let out = Command::new(&exe)
        .env("SIGIL_APP_HOST", "127.0.0.1")
        .env("STATIC_DIR", &big)
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "7");
    std::fs::remove_dir_all(dir).unwrap();
}

const FAKE_DOM: &str = r#"
export function makeDom(origin) {
  const win = {};
  class Node_ { constructor(doc) { this.ownerDocument = doc; } }
  class Element extends Node_ {
    constructor(doc, tag) {
      super(doc); this.localName = tag; this.kids = []; this.attrs = {}; this.isConnected = false; this.ls = {};
      this.value = ""; this.checked = false; this.selectionStart = 0; this.selectionEnd = 0; this.selectionDirection = "none";
    }
    get firstChild() { return this.kids[0] ?? null; }
    setAttribute(k, v) { this.attrs[k] = v; }
    replaceChildren(...n) { this.kids = n; }
    addEventListener(t, f) { (this.ls[t] ??= []).push(f); }
    removeEventListener(t, f) { this.ls[t] = (this.ls[t] ?? []).filter((x) => x !== f); }
    focus() { this.ownerDocument.activeElement = this; }
    setSelectionRange(a, b, d) { this.selectionStart = a; this.selectionEnd = b; this.selectionDirection = d; }
  }
  class Text extends Node_ { constructor(doc, t) { super(doc); this.data = t; } }
  win.Element = Element;
  const doc = {
    defaultView: win, activeElement: null,
    location: { origin, href: origin + "/index.html" },
    baseURI: origin + "/index.html",
    createElement(t) { return new Element(doc, t); },
    createTextNode(t) { return new Text(doc, t); },
  };
  const root = new Element(doc, "div");
  root.isConnected = true;
  return { doc, win, root };
}
export function byId(n, id) {
  if (n.attrs && n.attrs.id === id) return n;
  for (const k of n.kids ?? []) { const r = byId(k, id); if (r) return r; }
  return null;
}
export function all(n, tag, acc = []) {
  if (n.localName === tag) acc.push(n);
  for (const k of n.kids ?? []) all(k, tag, acc);
  return acc;
}
export function fire(el, type) {
  const ev = { type, isComposing: false, preventDefault() {} };
  for (const f of [...(el.ls[type] ?? [])]) f(ev);
}
"#;

/// 実サーバー相手に、段 2 のクライアント（`client.fetch`）が往復する。`host.fetch` は実際の `fetch` へ渡す。
const SCENE: &str = r#"
import { pathToFileURL } from "node:url";
import * as dom from "./fakedom.mjs";
const [mjs, origin] = process.argv.slice(2);
const mod = await import(pathToFileURL(mjs).href);
const d = dom.makeDom(origin);
const host = {
  log() {},
  fetch: async (url, init) => {
    const r = await fetch(url, init);
    return { status: r.status, text: () => r.text() };
  },
};
const r = mod.mount(d.root, host);
const text = (id) => dom.byId(d.root, id).kids[0].data;
const sleep = (ms) => new Promise((res) => setTimeout(res, ms));
const el = dom.byId(d.root, "name");
el.value = "ann";
dom.fire(el, "input");
dom.fire(dom.all(d.root, "button")[0], "click");
for (let i = 0; i < 100 && text("out") === "..."; i++) await sleep(20);
console.log("out\t" + text("out"));
console.log("n\t" + text("n"));
console.log("ok\t" + r.ok);
"#;

#[test]
fn client_fetch_round_trips_against_the_real_server() {
    let (dir, exe) = build("server-e2e-909-client", "serve_public");
    let root = fixtures(&dir);
    let server = start(&exe, &root, &[]);
    // クライアントは `/api/greet`（共有のエンドポイントと同じ）へ POST する。
    let work = dir.join("client");
    std::fs::create_dir_all(work.join("app")).unwrap();
    std::fs::write(work.join("fakedom.mjs"), FAKE_DOM).unwrap();
    std::fs::write(work.join("scene.mjs"), SCENE).unwrap();
    std::fs::write(work.join("app/main.sigil"), GREET).unwrap();
    let built = Command::new(SIGIL)
        .current_dir(&work)
        .args([
            "build",
            "--emit",
            "js",
            "--ui",
            "--root",
            ".",
            "app/main.sigil",
            "start",
            "-o",
            "out.mjs",
        ])
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}{}",
        String::from_utf8_lossy(&built.stdout),
        String::from_utf8_lossy(&built.stderr)
    );
    let out = Command::new("node")
        .current_dir(&work)
        .arg("scene.mjs")
        .arg(work.join("out.mjs"))
        .arg(format!("http://127.0.0.1:{}", server.port))
        .output()
        .expect("node（ES module の実行環境）が必要");
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(
        out.status.success(),
        "{text}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(text.contains("out\thi ann"), "{text}");
    assert!(text.contains("n\t3"), "{text}");
    assert!(text.contains("ok\ttrue"), "{text}");
    drop(server);
    std::fs::remove_dir_all(dir).unwrap();
}
