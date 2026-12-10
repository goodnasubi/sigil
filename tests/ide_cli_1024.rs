//! Issue #1024（H4e）。`sigil ide`（ADR 0093。ADR 0043 決定 6）。
//!
//! - 既定・`--allow-dir`・`--port`・`--host`・`--client` がそれぞれ効くこと、不正な引数を黙らず拒否すること。
//! - H4a の安全境界・上限が `sigil ide` 経由でも、外部公開用の `--host 0.0.0.0` でも弱まらないこと（`..`・絶対パス・リンクの拒否、1,000 件の上限）。
//! - `--client js` と `--client wasm` の 3 画面（仕様表示・仕様差分・検証結果）の同一表示（Chromium。Node.js と Playwright が
//!   無い環境では読み飛ばす。`SIGIL_REQUIRE_BROWSERS` が設定されていれば失敗する）。
//! - IDE の実行中も `sigil lsp` が動くこと。
#![cfg(unix)]

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::OnceLock;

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
    let d = std::env::temp_dir().join(format!("sigil_ide_1024_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn write(p: &Path, s: &str) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, s).unwrap();
}

/// 試験の間で共有するキャッシュ。`--prepare` で両方のクライアントを 1 回だけビルドする（それ自体の試験を兼ねる）。
fn cache() -> &'static Path {
    static C: OnceLock<PathBuf> = OnceLock::new();
    C.get_or_init(|| {
        let d = std::env::temp_dir().join(format!("sigil_ide_1024_cache_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let o = Command::new(SIGIL)
            .arg("ide")
            .arg("--prepare")
            .env("SIGIL_IDE_CACHE", &d)
            .output()
            .unwrap();
        assert!(
            o.status.success(),
            "--prepare に失敗: {}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        );
        assert!(
            o.stdout.is_empty(),
            "--prepare は待ち受けず何も出さない: {}",
            String::from_utf8_lossy(&o.stdout)
        );
        d
    })
}

fn ide_cmd(cwd: &Path, args: &[&str]) -> Command {
    let mut c = Command::new(SIGIL);
    c.current_dir(cwd)
        .arg("ide")
        .args(args)
        .env("SIGIL_IDE_CACHE", cache())
        .stdin(Stdio::null());
    c
}

/// `sigil ide` を起動して、最初の標準出力の行（待ち受けのポート）を読む。
fn start(cwd: &Path, args: &[&str]) -> (Server, u16) {
    let mut child = ide_cmd(cwd, args)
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

fn module_src(name: &str, n: usize) -> String {
    let mut s = format!("module {name}\n  targets bare\n  trust none\n\n");
    for i in 0..n {
        s.push_str(&format!(
            "pub fn f{i}(n: Int) -> Int\n  intent \"試験用\"\n  requires n >= 0\n  ensures none\n  effects none\n{{\n  return n;\n}}\n\n"
        ));
    }
    s
}

fn workspace(ws: &Path) {
    write(&ws.join("v1/m.sigil"), &module_src("m", 1));
    write(&ws.join("v2/m.sigil"), &module_src("m", 2));
    // 仕様表示（画面 1）は許可ディレクトリを根に検査するので、モジュール名とパスを合わせる
    write(&ws.join("m.sigil"), &module_src("m", 1));
}

fn rejected(args: &[&str]) -> String {
    let d = tmp("rej");
    let o = ide_cmd(&d, args).output().unwrap();
    assert_eq!(
        o.status.code(),
        Some(2),
        "{args:?} は終了コード 2 で拒否する"
    );
    assert!(o.stdout.is_empty(), "待ち受けない: {args:?}");
    String::from_utf8_lossy(&o.stderr).to_string()
}

#[test]
fn defaults_allow_only_the_current_directory() {
    let root = tmp("defaults");
    let ws = root.join("ws");
    workspace(&ws);
    let other = root.join("other");
    write(&other.join("x.sigil"), "x");
    // `--port 0` 以外は既定（--host 127.0.0.1・--client js・許可は現在のディレクトリだけ）
    let (_s, port) = start(&ws, &["--port", "0"]);
    let r = get(port, "/api/workspace?dir=0");
    assert_eq!(r.status, 200, "{}", r.body);
    assert!(r.body.contains("v1/m.sigil"), "{}", r.body);
    assert!(!r.body.contains("x.sigil"), "{}", r.body);
    // 許可は 1 件だけ
    assert_eq!(get(port, "/api/workspace?dir=1").status, 403);
    // 3 画面を配る（js: .wasm は無い）
    let page = get(port, "/");
    assert_eq!(page.status, 200);
    assert!(page.body.contains("<html") || page.body.contains("<!"));
    assert_eq!(get(port, "/app.mjs").status, 200);
    assert_eq!(get(port, "/app.wasm").status, 404);
    // 現在のディレクトリの外は読めない
    let outside = other.join("x.sigil");
    for p in [
        "../other/x.sigil".to_string(),
        outside.to_str().unwrap().to_string(),
    ] {
        let r = get(port, &format!("/api/spec?dir=0&path={}", enc(&p)));
        assert_eq!(r.status, 403, "{p}: {}", r.body);
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn flags_take_effect() {
    let root = tmp("flags");
    let a = root.join("a");
    let b = root.join("b");
    workspace(&a);
    write(&b.join("only_b.sigil"), "x");
    // --allow-dir（複数）・--client wasm（.wasm を配る）・--host 0.0.0.0（外部公開用の数値表記）
    let (_s, port) = start(
        &root,
        &[
            "--allow-dir",
            a.to_str().unwrap(),
            "--allow-dir",
            b.to_str().unwrap(),
            "--client",
            "wasm",
            "--host",
            "0.0.0.0",
            "--port",
            "0",
        ],
    );
    assert!(get(port, "/api/workspace?dir=0")
        .body
        .contains("v1/m.sigil"));
    assert!(get(port, "/api/workspace?dir=1")
        .body
        .contains("only_b.sigil"));
    assert_eq!(get(port, "/api/workspace?dir=2").status, 403);
    assert_eq!(get(port, "/app.wasm").status, 200);
    // --port: 空きポートを明示して待ち受ける
    let free = {
        let l = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        l.local_addr().unwrap().port()
    };
    let (_s2, p2) = start(&a, &["--port", &free.to_string()]);
    assert_eq!(p2, free);
    assert_eq!(get(free, "/api/workspace?dir=0").status, 200);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn bad_arguments_are_rejected_without_listening() {
    let d = tmp("bad_dir");
    let missing = d.join("missing");
    let file = d.join("f");
    write(&file, "x");
    let cases: Vec<Vec<&str>> = vec![
        vec!["--port", "70000"],
        vec!["--port", "x"],
        vec!["--port", "1", "--port", "2"],
        vec!["--host", "localhost"],
        vec!["--host", "1.2.3.4/x"],
        vec!["--host", "::ffff:127.0.0.1"],
        vec!["--host", ""],
        vec!["--host", "127.0.0.1", "--host", "127.0.0.1"],
        vec!["--client", "dart"],
        vec!["--client", "js", "--client", "wasm"],
        vec!["--allow-dir", missing.to_str().unwrap()],
        vec!["--allow-dir", file.to_str().unwrap()],
        vec![
            "--allow-dir",
            d.to_str().unwrap(),
            "--allow-dir",
            d.to_str().unwrap(),
        ],
        vec!["--allow-dir"],
        vec!["--trust-base", "std.os"],
        vec!["--compiler", "/bin/sh"],
        vec!["--client-dir", "/"],
        vec!["--exec", "ls"],
        vec!["unknown"],
    ];
    for c in &cases {
        let e = rejected(c);
        assert!(
            e.contains("sigil ide") || e.contains("--") || e.contains("未知"),
            "{c:?}: {e}"
        );
    }
    // サーバー側も --host を検査する（経路に依らず名前解決・空白・NUL を受け付けない）
    let o = Command::new(SIGIL)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args([
            "run",
            "--raw-argv",
            "ide/server.sigil",
            "main",
            "--allow-dir",
        ])
        .arg(&d)
        .args(["--compiler", SIGIL, "--host", "localhost", "--port", "0"])
        .env("SIGIL_PROCESS_ALLOW", SIGIL)
        .env("SIGIL_WORKERS", "8")
        .output()
        .unwrap();
    assert_eq!(
        o.status.code(),
        Some(2),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&o.stdout).trim(), "2");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn safety_bounds_hold_with_an_exposed_host() {
    let root = tmp("bounds");
    let ws = root.join("ws");
    workspace(&ws);
    let outside = root.join("outside");
    write(&outside.join("secret.sigil"), "module secret\n");
    std::os::unix::fs::symlink(&outside, ws.join("link")).unwrap();
    std::os::unix::fs::symlink(outside.join("secret.sigil"), ws.join("v1/leak.sigil")).unwrap();
    let (_s, port) = start(&ws, &["--host", "0.0.0.0", "--port", "0"]);
    // 境界: '..'・絶対パス・リンクの脱出は 403（拒否を黙らない）
    let abs = outside.join("secret.sigil");
    for p in [
        "../outside/secret.sigil",
        "v1/../../outside/secret.sigil",
        abs.to_str().unwrap(),
        "link/secret.sigil",
        "v1/leak.sigil",
    ] {
        let r = get(port, &format!("/api/spec?dir=0&path={}", enc(p)));
        assert_eq!(r.status, 403, "{p}: {}", r.body);
        assert!(!r.body.contains("secret"), "{p}: {}", r.body);
    }
    // 範囲外のディレクトリ番号・GET 以外・静的配信の '..' も拒否する
    assert_eq!(get(port, "/api/workspace?dir=5").status, 403);
    let st = get(port, "/%2e%2e/etc/passwd");
    assert!(st.status == 403 || st.status == 404, "{}", st.status);
    assert!(!st.body.contains("root:"), "{}", st.body);
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(
        s,
        "POST /api/spec HTTP/1.1\r\nHost: x\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    let mut t = String::new();
    s.read_to_string(&mut t).unwrap();
    assert!(t.starts_with("HTTP/1.1 405"), "{t}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn startup_entry_limit_stops_the_ide() {
    let root = tmp("limit");
    let ws = root.join("ws");
    for i in 0..1001 {
        write(&ws.join(format!("f{i}.sigil")), "x");
    }
    // 1,000 件の上限を超える許可ディレクトリでは待ち受けない（終了コード 3）
    let o = ide_cmd(&ws, &["--port", "0"]).output().unwrap();
    assert_eq!(
        o.status.code(),
        Some(3),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&o.stdout).trim(), "3");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn lsp_keeps_working_while_the_ide_runs() {
    let root = tmp("lsp");
    let ws = root.join("ws");
    workspace(&ws);
    let (_s, port) = start(&ws, &["--port", "0"]);
    assert_eq!(get(port, "/api/workspace?dir=0").status, 200);
    let mut child = Command::new(SIGIL)
        .arg("lsp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let frame = |s: &str| format!("Content-Length: {}\r\n\r\n{s}", s.len());
    let mut stdin = child.stdin.take().unwrap();
    stdin
        .write_all(
            frame(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{}}}"#)
                .as_bytes(),
        )
        .unwrap();
    stdin
        .write_all(frame(r#"{"jsonrpc":"2.0","id":2,"method":"shutdown"}"#).as_bytes())
        .unwrap();
    stdin
        .write_all(frame(r#"{"jsonrpc":"2.0","method":"exit"}"#).as_bytes())
        .unwrap();
    drop(stdin);
    let mut out = String::new();
    child
        .stdout
        .take()
        .unwrap()
        .read_to_string(&mut out)
        .unwrap();
    let _ = child.wait();
    assert!(
        out.contains("\"id\":1") && out.contains("capabilities"),
        "{out}"
    );
    // LSP を動かしたあとも IDE は応答する
    assert_eq!(get(port, "/api/workspace?dir=0").status, 200);
    let _ = std::fs::remove_dir_all(&root);
}

fn have_playwright() -> bool {
    Command::new("node")
        .args(["-e", "require('playwright')"])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn node_path() -> String {
    match Command::new("npm").args(["root", "-g"]).output() {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).trim().to_string(),
        _ => std::env::var("NODE_PATH").unwrap_or_default(),
    }
}

const DRIVER: &str = r#"
const { chromium } = require('playwright');
(async () => {
  const port = process.argv[2];
  const browser = await chromium.launch({ args: ['--no-sandbox', '--disable-dev-shm-usage'] });
  const page = await browser.newPage();
  const errors = [];
  page.on('pageerror', (e) => errors.push(String(e)));
  let wasmType = null;
  page.on('response', (r) => { if (r.url().endsWith('.wasm')) wasmType = r.headers()['content-type']; });
  await page.goto(`http://127.0.0.1:${port}/`);
  await page.waitForSelector('#path');
  const done = (id) => page.waitForFunction((i) => { const t = document.getElementById(i).textContent; return t !== '' && t !== '読み込み中' && !t.startsWith('未実施'); }, id, { timeout: 120000 });
  // 画面 1: 仕様表示
  await page.fill('#path', 'm.sigil');
  await page.click('#show');
  await done('status');
  const spec = await page.evaluate(() => ({
    status: document.getElementById('status').textContent,
    module: document.getElementById('module').textContent,
    items: [...document.querySelectorAll('#items li')].map((e) => e.textContent),
  }));
  // 画面 2: 仕様差分
  await page.fill('#snap-a', 'v1');
  await page.fill('#snap-b', 'v2');
  await page.click('#diff');
  await done('diff-status');
  const diff = await page.evaluate(() => ({
    status: document.getElementById('diff-status').textContent,
    summary: document.getElementById('diff-summary').textContent,
    lines: [...document.querySelectorAll('#diff-lines li')].map((e) => e.textContent),
  }));
  // 画面 3: 検証結果
  await page.fill('#snap-v', 'v1');
  await page.click('#verify');
  await done('verify-status');
  const verify = await page.evaluate(() => ({
    status: document.getElementById('verify-status').textContent,
    summary: document.getElementById('verify-summary').textContent,
    lines: [...document.querySelectorAll('#verify-lines li')].map((e) => e.textContent),
  }));
  await browser.close();
  console.log(JSON.stringify({ spec, diff, verify, errors, wasmType }));
})().catch((e) => { console.error(e); process.exit(1); });
"#;

#[test]
fn three_screens_render_identically_for_js_and_wasm() {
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
    workspace(&ws);
    let script = root.join("driver.js");
    std::fs::write(&script, DRIVER).unwrap();
    let mut outs = Vec::new();
    for client in ["js", "wasm"] {
        let (_s, port) = start(&ws, &["--client", client, "--port", "0"]);
        let o = Command::new("node")
            .arg(&script)
            .arg(port.to_string())
            .env("NODE_PATH", node_path())
            .output()
            .unwrap();
        assert!(
            o.status.success(),
            "ブラウザの操作に失敗: {}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        );
        outs.push(String::from_utf8_lossy(&o.stdout).trim().to_string());
    }
    let strip = |s: &str| {
        let mut t = s
            .replace("\"wasmType\":null", "")
            .replace("\"wasmType\":\"application/wasm\"", "");
        // 検査の時刻は実行ごとに違うので比べない
        let mark = " 時刻(UNIX秒): ";
        while let Some(a) = t.find(mark) {
            let rest = &t[a + mark.len()..];
            let n = rest.chars().take_while(|c| c.is_ascii_digit()).count();
            t.replace_range(a..a + mark.len() + n, "");
        }
        t
    };
    assert_eq!(strip(&outs[0]), strip(&outs[1]), "js と wasm の表示が違う");
    assert!(outs[0].contains("\"wasmType\":null"), "{}", outs[0]);
    assert!(
        outs[1].contains("\"wasmType\":\"application/wasm\""),
        "{}",
        outs[1]
    );
    for out in &outs {
        assert!(out.contains("\"errors\":[]"), "ページの誤り: {out}");
        // 3 画面とも結果が出ている（型検査の成功と契約の証明は混同しない）
        assert!(out.contains("\"spec\":{\"status\":\"ok\""), "{out}");
        assert!(out.contains("\"diff\":{\"status\":\"ok\""), "{out}");
        assert!(out.contains("\"verify\":{\"status\":\"ok\""), "{out}");
        assert!(!out.contains("証明済み"), "{out}");
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn cache_location_is_never_a_shared_temp_fallback_and_broken_cache_is_rebuilt() {
    let d = tmp("cachecase");
    // どの場所の指定も無ければ、共有の temp へ落とさずエラー（終了コード 1）
    let o = Command::new(SIGIL)
        .current_dir(&d)
        .args(["ide", "--port", "0"])
        .env_remove("SIGIL_IDE_CACHE")
        .env_remove("XDG_CACHE_HOME")
        .env_remove("HOME")
        .output()
        .unwrap();
    assert_eq!(
        o.status.code(),
        Some(1),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    assert!(String::from_utf8_lossy(&o.stderr).contains("キャッシュの場所"));
    // 生成物が欠けたキャッシュは、次の起動で作り直す（index.html だけ残っていても再利用しない）。共有のキャッシュは壊さず、複製で試す
    let mine = d.join("cache");
    assert!(Command::new("cp")
        .arg("-r")
        .arg(cache())
        .arg(&mine)
        .status()
        .unwrap()
        .success());
    let key = std::fs::read_dir(&mine)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let app = key.join("js/client/app.mjs");
    assert!(app.is_file());
    std::fs::remove_file(&app).unwrap();
    let mut child = Command::new(SIGIL)
        .current_dir(&d)
        .args(["ide", "--port", "0"])
        .env("SIGIL_IDE_CACHE", &mine)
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
    let _srv = Server(child);
    let port: u16 = String::from_utf8(line).unwrap().trim().parse().unwrap();
    assert_eq!(get(port, "/app.mjs").status, 200);
    assert!(app.is_file());
    let _ = std::fs::remove_dir_all(&d);
}
