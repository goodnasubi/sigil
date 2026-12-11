//! Issue #1060（PR #1053 提案 2）。IDE 画面 1 の運用上の限界 3 点を「仕様として残す」と決めたので、その扱いを固定する。
//!
//! 1. 画面は許可ディレクトリの番号 0 だけを表示する（API は他の番号も受け付けるが、画面から選ぶ UI は無い）。
//! 2. 階層は起動時のスナップショットで、起動後のファイルの増減は反映しない（API でも画面でも）。
//! 3. 走査の上限（深さ 32 など）を超えるワークスペースでは、サーバーは待ち受けず終了値 3 で止まる（階層を出さない）。
//!
//! 限界は画面に常に表示する（`#tree-note`）。ブラウザの試験は `--client js` と `--client wasm` の同一表示を Chromium で確かめる
//! （Node.js と Playwright が無い環境では読み飛ばす。`SIGIL_REQUIRE_BROWSERS` が設定されていれば失敗する）。
#![cfg(unix)]

#[path = "common/playwright.rs"]
mod playwright;

use std::io::{Read, Write};
use std::net::TcpStream;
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

fn tmp(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sigil_ide_1060_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn server_cmd(extra: &[&str]) -> Command {
    let mut c = Command::new(SIGIL);
    c.current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(["run", "--raw-argv", "ide/server.sigil", "main"])
        .args(extra)
        .env("SIGIL_PROCESS_ALLOW", SIGIL)
        .env_remove("SIGIL_PROCESS_MAX")
        .env("SIGIL_WORKERS", "8")
        .stdin(Stdio::null());
    c
}

fn allow_args<'a>(dirs: &'a [&'a Path], client_dir: Option<&'a Path>) -> Vec<&'a str> {
    let mut args = Vec::new();
    for d in dirs {
        args.push("--allow-dir");
        args.push(d.to_str().unwrap());
    }
    args.extend(["--compiler", SIGIL, "--port", "0"]);
    if let Some(c) = client_dir {
        args.push("--client-dir");
        args.push(c.to_str().unwrap());
    }
    args
}

fn start(dirs: &[&Path], client_dir: Option<&Path>) -> (Server, u16) {
    let mut child = server_cmd(&allow_args(dirs, client_dir))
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

fn module_src(name: &str) -> String {
    format!(
        "module {name}\n  targets bare\n  trust none\n\npub fn f(a: Int) -> Int\n  intent \"{name} の関数\"\n  requires a >= 0\n  ensures result >= 0\n  effects none\n{{\n  return a;\n}}\n"
    )
}

fn files_of(body: &str) -> Vec<String> {
    // {"path":"<相対パス>","bytes":N} の path を順に集める（欄の順は固定）
    let mut out = Vec::new();
    let mut rest = body;
    while let Some(i) = rest.find("\"path\":\"") {
        rest = &rest[i + 8..];
        let end = rest.find('"').unwrap();
        out.push(rest[..end].to_string());
        rest = &rest[end..];
    }
    out
}

#[test]
fn snapshot_is_taken_at_startup_and_other_dirs_are_api_only() {
    let root = tmp("snap");
    let d0 = root.join("d0");
    let d1 = root.join("d1");
    std::fs::create_dir_all(&d0).unwrap();
    std::fs::create_dir_all(&d1).unwrap();
    std::fs::write(d0.join("a.sigil"), module_src("a")).unwrap();
    std::fs::write(d1.join("b.sigil"), module_src("b")).unwrap();
    let (_s, port) = start(&[&d0, &d1], None);

    let q = |dir: u32| format!("/api/workspace_view?req=%7B%22dir%22%3A{dir}%7D");
    let (st0, b0) = get(port, &q(0));
    assert_eq!(st0, 200, "{b0}");
    assert_eq!(files_of(&b0), ["a.sigil"], "{b0}");
    // API は番号 1 も受け付ける（画面から選ぶ UI が無いだけ）
    let (st1, b1) = get(port, &q(1));
    assert_eq!(st1, 200, "{b1}");
    assert_eq!(files_of(&b1), ["b.sigil"], "{b1}");
    // 範囲外の番号は 403（安全境界は変えていない）
    assert_eq!(get(port, &q(2)).0, 403);

    // 起動後にファイルを足しても、削除しても、スナップショットは変わらない
    std::fs::write(d0.join("later.sigil"), module_src("later")).unwrap();
    std::fs::remove_file(d1.join("b.sigil")).unwrap();
    let (_, a0) = get(port, &q(0));
    assert_eq!(files_of(&a0), ["a.sigil"], "起動後の追加が反映された: {a0}");
    let (_, a1) = get(port, &q(1));
    assert_eq!(files_of(&a1), ["b.sigil"], "起動後の削除が反映された: {a1}");
    assert_eq!(a0, b0);
    assert_eq!(a1, b1);
    // 同じスナップショットを旧形式の GET /api/workspace も返す
    let (sw, w0) = get(port, "/api/workspace?dir=0");
    assert_eq!(sw, 200, "{w0}");
    assert_eq!(files_of(&w0), ["a.sigil"], "{w0}");
}

#[test]
fn over_the_scan_limit_the_server_stops_at_startup_with_exit_3() {
    let root = tmp("deep");
    let ws = root.join("ws");
    // 深さの上限 32 を超える入れ子（上限そのものは緩めない）
    let mut p = ws.clone();
    for i in 0..40 {
        p = p.join(format!("d{i}"));
    }
    std::fs::create_dir_all(&p).unwrap();
    std::fs::write(p.join("x.sigil"), module_src("x")).unwrap();
    let o = server_cmd(&allow_args(&[&ws], None))
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(
        o.status.code(),
        Some(3),
        "{}",
        String::from_utf8_lossy(&o.stdout)
    );
    // 待ち受けのポートの行は出ない（`sigil run` が戻り値 3 を出すだけ）
    assert_eq!(
        String::from_utf8_lossy(&o.stdout).trim(),
        "3",
        "ポートの行が出た"
    );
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

const NOTE_DRIVER: &str = r#"
const pw = require('playwright');
const BROWSER = process.env.SIGIL_IDE_BROWSER || 'chromium';
const engine = pw[BROWSER];
(async () => {
  const port = process.argv[2];
  const browser = await engine.launch();
  const page = await browser.newPage();
  const errors = [];
  page.on('pageerror', (e) => errors.push(String(e)));
  await page.goto(`http://127.0.0.1:${port}/`);
  await page.waitForSelector('#tree-load');
  const before = await page.evaluate(() => document.getElementById('tree-note').textContent);
  await page.click('#tree-load');
  await page.waitForFunction(() => { const t = document.getElementById('tree-status').textContent; return t !== '' && t !== '読み込み中'; }, null, { timeout: 120000 });
  const after = await page.evaluate(() => ({
    note: document.getElementById('tree-note').textContent,
    files: [...document.querySelectorAll('#tree button.tree-file')].map((e) => e.title),
  }));
  await browser.close();
  console.log(JSON.stringify({ before, after, errors }));
})().catch((e) => { console.error(e); process.exit(1); });
"#;

#[test]
fn screen1_always_shows_its_limits_and_shows_only_dir_0_for_js_and_wasm() {
    if !playwright::available() {
        assert!(
            std::env::var_os("SIGIL_REQUIRE_BROWSERS").is_none(),
            "Node.js と Playwright が必須だが見つからない"
        );
        eprintln!("Node.js／Playwright が無いため読み飛ばした（手元の記録で確認する）");
        return;
    }
    let root = tmp("browser");
    let d0 = root.join("d0");
    let d1 = root.join("d1");
    std::fs::create_dir_all(&d0).unwrap();
    std::fs::create_dir_all(&d1).unwrap();
    std::fs::write(d0.join("a.sigil"), module_src("a")).unwrap();
    std::fs::write(d1.join("b.sigil"), module_src("b")).unwrap();
    let script = root.join("driver.js");
    std::fs::write(&script, NOTE_DRIVER).unwrap();

    let mut outs = Vec::new();
    for emit in ["js", "wasm"] {
        let client = build_client(emit, &root.join(format!("dist_{emit}")));
        let (_s, port) = start(&[&d0, &d1], Some(&client));
        let o = playwright::node()
            .arg(&script)
            .arg(port.to_string())
            .output()
            .unwrap();
        assert!(
            o.status.success(),
            "ブラウザの操作に失敗: {}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        );
        let out = String::from_utf8_lossy(&o.stdout).trim().to_string();
        assert!(out.contains("\"errors\":[]"), "{emit}: {out}");
        // 読み込み前から、3 点の限界が画面に出ている
        for s in [
            "許可ディレクトリ 0 番だけ",
            "起動時のスナップショット",
            "起動後のファイルの増減は反映しません",
            "サーバーを再起動",
            ".sigil ファイルだけ",
            "1,000 件・50 MiB・深さ 32",
            "サーバーは起動しません",
        ] {
            assert!(out.contains(s), "{emit}: 注記に「{s}」が無い: {out}");
        }
        // 番号 0 の階層だけが出る（番号 1 の b.sigil は出ない）
        assert!(out.contains("\"files\":[\"a.sigil\"]"), "{emit}: {out}");
        assert!(!out.contains("b.sigil"), "{emit}: {out}");
        outs.push(out);
    }
    assert_eq!(outs[0], outs[1], "js と wasm で表示が違う");
}
