//! Issue #1038（P2-5 次段）。IDE 画面 1 のワークスペースの階層表示。`ide/server.sigil` の型付き応答（GET /api/workspace_view）と、
//! `ide/client.sigil` の階層ツリー（`--client js` と `--client wasm` の同一表示）。
//!
//! - サーバーの試験は、生の HTTP で境界（欄の検査・範囲外・リンク・空）を確かめる。
//! - ブラウザの試験は、`sigil build --target fullstack` で作ったクライアント（js と wasm）を、実のコンパイラを使うサーバーから
//!   配り、Chromium（Playwright）で「パス入力→表示」の同じ操作列を実行して画面の文字列を比べる。Node.js と Playwright が
//!   無い環境では読み飛ばす（`SIGIL_REQUIRE_BROWSERS` が設定されていれば失敗する）。Node.js の成功を、他のブラウザの対応の根拠にしない。
#![cfg(unix)]

use std::io::{Read, Write};
use std::net::TcpStream;
use std::os::unix::fs::symlink;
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
    let d = std::env::temp_dir().join(format!("sigil_ide_1038_{tag}_{}", std::process::id()));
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

struct Resp {
    status: u16,
    head: String,
    body: String,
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
        head: head.to_lowercase(),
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

fn node_path() -> String {
    let o = Command::new("npm").args(["root", "-g"]).output();
    match o {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).trim().to_string(),
        _ => std::env::var("NODE_PATH").unwrap_or_default(),
    }
}

fn module_src(name: &str, func: &str) -> String {
    format!(
        "module {name}\n  targets bare\n  trust none\n\npub fn {func}(a: Int) -> Int\n  intent \"{name} の関数\"\n  requires a >= 0\n  ensures result >= 0\n  effects none\n{{\n  return a;\n}}\n"
    )
}

/// 2 階層以上・複数モジュールの入れ子のワークスペース。リンク・.sigil 以外のファイル・許可ディレクトリ外を含む。
fn nested_workspace(root: &Path) -> PathBuf {
    let ws = root.join("ws");
    let outside = root.join("outside");
    std::fs::create_dir_all(ws.join("a/b")).unwrap();
    std::fs::create_dir_all(ws.join("z")).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(ws.join("top.sigil"), module_src("top", "t")).unwrap();
    std::fs::write(ws.join("a/m1.sigil"), module_src("a.m1", "f1")).unwrap();
    std::fs::write(ws.join("a/b/m2.sigil"), module_src("a.b.m2", "f2")).unwrap();
    std::fs::write(ws.join("a/b/m3.sigil"), module_src("a.b.m3", "f3")).unwrap();
    std::fs::write(ws.join("z/m4.sigil"), module_src("z.m4", "f4")).unwrap();
    std::fs::write(ws.join("notes.txt"), "x").unwrap();
    std::fs::write(outside.join("out.sigil"), module_src("out", "o")).unwrap();
    symlink(ws.join("top.sigil"), ws.join("link.sigil")).unwrap();
    symlink(&outside, ws.join("linkdir")).unwrap();
    symlink(outside.join("out.sigil"), ws.join("a/out_link.sigil")).unwrap();
    ws
}

fn wsview(port: u16, req_json: &str) -> Resp {
    get(port, &format!("/api/workspace_view?req={}", enc(req_json)))
}

#[test]
fn workspace_view_is_typed_closed_and_excludes_links() {
    let root = tmp("server");
    let ws = nested_workspace(&root);
    let (_s, port) = start(&ws, SIGIL, None);

    let r = wsview(port, r#"{"dir":0}"#);
    assert_eq!(r.status, 200, "{}", r.body);
    assert!(r.head.contains("application/json"), "{}", r.head);
    // 従来の GET /api/workspace と同じ起動時のスナップショット
    let old = get(port, "/api/workspace?dir=0");
    assert_eq!(old.status, 200);
    assert_eq!(r.body, old.body);
    // 通常ファイルだけ・相対パスの辞書順。リンク（ファイル・ディレクトリ）と許可ディレクトリの外は載らない
    let expect = [
        "a/b/m2.sigil",
        "a/b/m3.sigil",
        "a/m1.sigil",
        "notes.txt",
        "top.sigil",
        "z/m4.sigil",
    ];
    let mut last = 0;
    for p in expect {
        let at = r
            .body
            .find(&format!("\"path\":\"{p}\""))
            .unwrap_or_else(|| panic!("{p} が無い: {}", r.body));
        assert!(at >= last, "辞書順でない: {}", r.body);
        last = at;
    }
    for bad in ["link.sigil", "linkdir", "out_link", "out.sigil", "outside"] {
        assert!(!r.body.contains(bad), "{bad} が載っている: {}", r.body);
    }
    assert!(r.body.contains("\"total_files\":"), "{}", r.body);

    // 欄の過不足・型の違い・JSON でない・req 無しは 400
    for req in [
        r#"{}"#,
        r#"{"dir":0,"x":1}"#,
        r#"{"dir":"0"}"#,
        r#"{"dir":0.5}"#,
        r#"{"d":0}"#,
        r#"[0]"#,
        "nope",
    ] {
        assert_eq!(wsview(port, req).status, 400, "{req}");
    }
    assert_eq!(get(port, "/api/workspace_view").status, 400);
    // 範囲外の番号は 403
    for req in [r#"{"dir":1}"#, r#"{"dir":-1}"#, r#"{"dir":999999}"#] {
        assert_eq!(wsview(port, req).status, 403, "{req}");
    }
    // GET 以外は 405
    let r = request(
        port,
        "POST",
        &format!("/api/workspace_view?req={}", enc(r#"{"dir":0}"#)),
    );
    assert_eq!(r.status, 405);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn workspace_view_of_empty_and_non_module_workspaces() {
    let root = tmp("empty");
    let empty = root.join("empty");
    std::fs::create_dir_all(&empty).unwrap();
    let (_s, port) = start(&empty, SIGIL, None);
    let r = wsview(port, r#"{"dir":0}"#);
    assert_eq!(r.status, 200, "{}", r.body);
    assert!(r.body.contains("\"total_files\":0"), "{}", r.body);
    assert!(r.body.contains("\"files\":[]"), "{}", r.body);
    let _ = std::fs::remove_dir_all(&root);
}

// ---- ブラウザ: 階層表示と、階層から選んだ仕様表示（js と wasm の同一表示） ----

const TREE_DRIVER: &str = r#"
const { chromium } = require('playwright');
(async () => {
  const [port, pick] = process.argv.slice(2);
  const browser = await chromium.launch({ args: ['--no-sandbox', '--disable-dev-shm-usage'] });
  const page = await browser.newPage();
  const errors = [];
  page.on('pageerror', (e) => errors.push(String(e)));
  let wasmType = null;
  page.on('response', (r) => { if (r.url().endsWith('.wasm')) wasmType = r.headers()['content-type']; });
  await page.goto(`http://127.0.0.1:${port}/`);
  await page.waitForSelector('#tree-load');
  const before = await page.evaluate(() => ({
    status: document.getElementById('tree-status').textContent,
    rows: document.querySelectorAll('#tree li').length,
  }));
  await page.click('#tree-load');
  await page.waitForFunction(() => { const t = document.getElementById('tree-status').textContent; return t !== '' && t !== '読み込み中'; }, null, { timeout: 120000 });
  const tree = await page.evaluate(() => ({
    status: document.getElementById('tree-status').textContent,
    summary: document.getElementById('tree-summary').textContent,
    rows: [...document.querySelectorAll('#tree li')].map((e) => e.textContent),
    files: [...document.querySelectorAll('#tree button.tree-file')].map((e) => e.title),
    dirs: [...document.querySelectorAll('#tree li.tree-dir')].map((e) => e.textContent),
  }));
  let view = null;
  if (pick !== '-') {
    await page.click(`#tree button.tree-file[title="${pick}"]`);
    await page.waitForFunction(() => { const t = document.getElementById('status').textContent; return t !== '' && t !== '読み込み中'; }, null, { timeout: 120000 });
    view = await page.evaluate(() => ({
      path: document.getElementById('path').value,
      status: document.getElementById('status').textContent,
      module: document.getElementById('module').textContent,
      checks: [...document.querySelectorAll('#checks li')].map((e) => e.textContent),
      items: [...document.querySelectorAll('#items li')].map((e) => e.textContent),
    }));
  }
  await browser.close();
  console.log(JSON.stringify({ before, tree, view, errors, wasmType }));
})().catch((e) => { console.error(e); process.exit(1); });
"#;

fn run_tree_driver(script: &Path, port: u16, pick: &str) -> String {
    let o = Command::new("node")
        .arg(script)
        .arg(port.to_string())
        .arg(pick)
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

#[test]
fn client_shows_the_workspace_hierarchy_the_same_for_js_and_wasm() {
    if !have_playwright() {
        assert!(
            std::env::var_os("SIGIL_REQUIRE_BROWSERS").is_none(),
            "Node.js と Playwright が必須だが見つからない"
        );
        eprintln!("Node.js／Playwright が無いため読み飛ばした（CI の browser ジョブで確認する）");
        return;
    }
    let root = tmp("browser");
    let ws = nested_workspace(&root);
    let empty = root.join("empty");
    std::fs::create_dir_all(&empty).unwrap();
    let only_text = root.join("only_text");
    std::fs::create_dir_all(&only_text).unwrap();
    std::fs::write(only_text.join("readme.txt"), "x").unwrap();
    let script = root.join("driver.js");
    std::fs::write(&script, TREE_DRIVER).unwrap();

    let mut results = Vec::new();
    for emit in ["js", "wasm"] {
        let client = build_client(emit, &root.join(format!("dist_{emit}")));
        let (_s1, p1) = start(&ws, SIGIL, Some(&client));
        let nested = run_tree_driver(&script, p1, "a/b/m2.sigil");
        let (_s2, p2) = start(&empty, SIGIL, Some(&client));
        let none = run_tree_driver(&script, p2, "-");
        let (_s3, p3) = start(&only_text, SIGIL, Some(&client));
        let text = run_tree_driver(&script, p3, "-");
        results.push((emit, nested, none, text));
    }
    let strip = |s: &str| {
        s.replace(",\"wasmType\":null", "")
            .replace(",\"wasmType\":\"application/wasm\"", "")
    };
    let (_, js_n, js_e, js_t) = &results[0];
    let (_, wasm_n, wasm_e, wasm_t) = &results[1];
    // 同じ操作列で、画面の文字列が js と wasm で一致する
    assert_eq!(
        strip(js_n),
        strip(wasm_n),
        "入れ子の階層表示が js と wasm で違う"
    );
    assert_eq!(strip(js_e), strip(wasm_e), "空のワークスペースの表示が違う");
    assert_eq!(strip(js_t), strip(wasm_t), "モジュールの無い表示が違う");
    assert!(js_n.contains("\"wasmType\":null"), "{js_n}");
    assert!(
        wasm_n.contains("\"wasmType\":\"application/wasm\""),
        "{wasm_n}"
    );

    for out in [js_n, wasm_n] {
        assert!(out.contains("\"errors\":[]"), "ページの誤り: {out}");
        // 取得前は空
        assert!(
            out.contains("\"before\":{\"status\":\"\",\"rows\":0}"),
            "{out}"
        );
        // 2 階層以上・複数モジュール。ディレクトリは入れ子の字下げ、ファイルはその下
        let rows = "\"rows\":[\"a/\",\"\u{3000}b/\",\"\u{3000}\u{3000}m2.sigil\",\"\u{3000}\u{3000}m3.sigil\",\"\u{3000}m1.sigil\",\"top.sigil\",\"z/\",\"\u{3000}m4.sigil\"]";
        assert!(out.contains(rows), "{out}");
        assert!(
            out.contains("\"files\":[\"a/b/m2.sigil\",\"a/b/m3.sigil\",\"a/m1.sigil\",\"top.sigil\",\"z/m4.sigil\"]"),
            "{out}"
        );
        assert!(
            out.contains("\"dirs\":[\"a/\",\"\u{3000}b/\",\"z/\"]"),
            "{out}"
        );
        assert!(
            out.contains("モジュール 5 件 / 走査したファイル 6 件"),
            "{out}"
        );
        // リンク・許可ディレクトリの外・.sigil 以外は出ない
        for bad in ["link", "out", "notes"] {
            assert!(
                !out.contains(&format!("\"{bad}")),
                "{bad} が表示された: {out}"
            );
        }
        assert!(
            !out.contains("out.sigil") && !out.contains("linkdir"),
            "{out}"
        );
        // 階層から選んだモジュールの仕様表示が従来どおり（項目・契約・契約検証の集約）
        assert!(out.contains("\"path\":\"a/b/m2.sigil\""), "{out}");
        assert!(
            out.contains("\"status\":\"ok\",\"module\":\"a.b.m2\""),
            "{out}"
        );
        assert!(out.contains("fn f2 [pub] | 意図: a.b.m2 の関数"), "{out}");
        assert!(out.contains("事前条件: a >= 0"), "{out}");
        // この例の f2（requires a >= 0、ensures result >= 0）は証明器が証明できる（ADR 0094 段 2）ので集約は Passed。
        assert!(out.contains("ContractVerification: Passed"), "{out}");
        assert!(!out.contains("ContractVerification: Unverified"), "{out}");
    }
    // 空のワークスペース・モジュールの無いワークスペースでも表示が壊れない
    for out in [js_e, wasm_e] {
        assert!(out.contains("\"errors\":[]"), "{out}");
        assert!(out.contains("\"status\":\"ok\""), "{out}");
        assert!(
            out.contains("モジュール 0 件 / 走査したファイル 0 件"),
            "{out}"
        );
        assert!(out.contains("\"rows\":[]"), "{out}");
    }
    for out in [js_t, wasm_t] {
        assert!(out.contains("\"errors\":[]"), "{out}");
        assert!(
            out.contains("モジュール 0 件 / 走査したファイル 1 件"),
            "{out}"
        );
        assert!(out.contains("\"rows\":[]"), "{out}");
    }
    let _ = std::fs::remove_dir_all(&root);
}
