//! Issue #1020（H4c）。`ide/server.sigil` の仕様差分 API（GET /api/spec_diff）と、`ide/client.sigil` の仕様差分画面
//! （`--client js` と `--client wasm` の同一表示）。ADR 0091。
//!
//! - 差分の正しさ（追加・削除・変更・リネームは削除と追加・変更なし・`Unverified` の保持）は、実のコンパイラを使うサーバーで確かめる。
//! - 失敗の閉じ方（400・403・404・405・413・422・502・モジュール数の上限・リンクの無視）は、固定の応答を返す偽のコンパイラで確かめる。
//! - ブラウザの試験は、`sigil build --target fullstack` で作ったクライアント（js と wasm）を実のコンパイラを使うサーバーから配り、
//!   Chromium（Playwright）で「スナップショット A・B 入力→差分」の同じ操作列を実行して、画面の文字列を比べる。Node.js と Playwright が
//!   無い環境では読み飛ばす（`SIGIL_REQUIRE_BROWSERS` が設定されていれば失敗する）。Node.js の成功を、他のブラウザの対応の根拠にしない。
#![cfg(unix)]

use std::io::{Read, Write};
use std::net::TcpStream;
use std::os::unix::fs::{symlink, PermissionsExt};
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
    let d = std::env::temp_dir().join(format!("sigil_ide_1020_{tag}_{}", std::process::id()));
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

fn diff(port: u16, req_json: &str) -> Resp {
    get(port, &format!("/api/spec_diff?req={}", enc(req_json)))
}

fn fn_src(name: &str, params: &str, ret: &str, pre: &str, intent: &str) -> String {
    format!(
        "pub fn {name}({params}) -> {ret}\n  intent \"{intent}\"\n  requires {pre}\n  ensures none\n  effects none\n{{\n  return 0;\n}}\n\n"
    )
}

fn module_src(name: &str, fns: &[String]) -> String {
    let mut s = format!("module {name}\n  targets bare\n  trust none\n\n");
    for f in fns {
        s.push_str(f);
    }
    s
}

fn write(p: &Path, s: &str) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, s).unwrap();
}

/// v1 と v2 の 2 つのスナップショット（追加・削除・変更・リネーム・変更なしを含む）。
fn real_workspace(ws: &Path) {
    let keep = fn_src("keep", "n: Int", "Int", "none", "そのまま");
    write(
        &ws.join("v1/app/main.sigil"),
        &module_src(
            "app.main",
            &[
                keep.clone(),
                fn_src("change", "n: Int", "Int", "n >= 0", "変わる関数")
                    .replace("return 0;", "return n;"),
                fn_src("gone", "n: Int", "Int", "none", "消える関数")
                    .replace("return 0;", "return n;"),
                fn_src("old_name", "n: Int", "Int", "none", "名前が変わる")
                    .replace("return 0;", "return n;"),
            ],
        )
        .replace("return 0;", "return n;"),
    );
    write(
        &ws.join("v1/app/lib.sigil"),
        &module_src(
            "app.lib",
            &[
                fn_src("helper", "n: Int", "Int", "none", "消えるモジュール")
                    .replace("return 0;", "return n;"),
            ],
        ),
    );
    write(
        &ws.join("v1/app/same.sigil"),
        &module_src("app.same", &[keep.replace("return 0;", "return n;")]),
    );
    write(
        &ws.join("v2/app/main.sigil"),
        &module_src(
            "app.main",
            &[
                keep.replace("return 0;", "return n;"),
                fn_src(
                    "change",
                    "n: Int, m: Int",
                    "Result<Int, Int>",
                    "n >= 1",
                    "変わる関数",
                )
                .replace("return 0;", "return Ok(n + m);"),
                fn_src("added", "n: Int", "Int", "none", "増える関数")
                    .replace("return 0;", "return n;"),
                fn_src("new_name", "n: Int", "Int", "none", "名前が変わる")
                    .replace("return 0;", "return n;"),
            ],
        ),
    );
    write(
        &ws.join("v2/app/extra.sigil"),
        &module_src(
            "app.extra",
            &[fn_src("fresh", "n: Int", "Int", "none", "増えるモジュール")
                .replace("return 0;", "return n;")],
        ),
    );
    write(
        &ws.join("v2/app/same.sigil"),
        &module_src("app.same", &[keep.replace("return 0;", "return n;")]),
    );
}

/// 本文のうち、`"<name>":[` から次の欄の直前まで。
fn section<'a>(body: &'a str, name: &str, next: &str) -> &'a str {
    let a = body
        .find(&format!("\"{name}\":["))
        .unwrap_or_else(|| panic!("{name} が無い: {body}"));
    let rest = &body[a..];
    let b = rest.find(&format!("\"{next}\":")).unwrap_or(rest.len());
    &rest[..b]
}

#[test]
fn spec_diff_reports_added_removed_modified_and_treats_rename_as_delete_plus_add() {
    let root = tmp("real");
    let ws = root.join("ws");
    real_workspace(&ws);
    let (_s, port) = start(&ws, SIGIL, None);
    let r = diff(port, r#"{"dir":0,"a":"v1","b":"v2"}"#);
    assert_eq!(r.status, 200, "{}", r.body);
    let added = section(&r.body, "added_modules", "removed_modules");
    let removed = section(&r.body, "removed_modules", "modified_modules");
    let modified = section(&r.body, "modified_modules", "unchanged_modules");
    // モジュールの追加・削除
    assert!(
        added.contains("\"module_name\":\"app.extra\"") && added.contains("\"name\":\"fresh\""),
        "{added}"
    );
    assert!(
        removed.contains("\"module_name\":\"app.lib\"") && removed.contains("\"name\":\"helper\""),
        "{removed}"
    );
    assert!(!added.contains("app.lib") && !removed.contains("app.extra"));
    // 変更されたモジュール app.main: 項目の追加・削除、リネームは削除と追加
    assert!(
        modified.contains("\"module_name\":\"app.main\""),
        "{modified}"
    );
    let add_items = section(modified, "added_items", "removed_items");
    let rem_items = section(modified, "removed_items", "modified_items");
    assert!(
        add_items.contains("\"name\":\"added\"") && add_items.contains("\"name\":\"new_name\""),
        "{add_items}"
    );
    assert!(
        rem_items.contains("\"name\":\"gone\"") && rem_items.contains("\"name\":\"old_name\""),
        "{rem_items}"
    );
    // 変更された項目: 引数・戻り値・事前条件の前後（型・契約の比較）。変わっていない keep と、リネームは変更に出ない
    let mod_items = &modified[modified.find("\"modified_items\":[").unwrap()..];
    assert!(mod_items.contains("\"name\":\"change\""), "{mod_items}");
    assert!(
        mod_items.contains("\"field\":\"params\",\"before\":{\"Some\":[\"n: own Int\"]},\"after\":{\"Some\":[\"n: own Int, m: own Int\"]}"),
        "{mod_items}"
    );
    assert!(
        mod_items.contains("\"field\":\"returns\",\"before\":{\"Some\":[\"Int\"]},\"after\":{\"Some\":[\"Result<Int, Int>\"]}"),
        "{mod_items}"
    );
    assert!(
        mod_items.contains("\"field\":\"pre\",\"before\":{\"Some\":[\"n >= 0\"]},\"after\":{\"Some\":[\"n >= 1\"]}"),
        "{mod_items}"
    );
    assert!(
        !mod_items.contains("\"name\":\"keep\"")
            && !mod_items.contains("old_name")
            && !mod_items.contains("new_name"),
        "{mod_items}"
    );
    // 変更のないモジュールは件数だけ
    assert!(r.body.ends_with("\"unchanged_modules\":1}"), "{}", r.body);
    assert!(!r.body.contains("app.same"));
    // 契約の検査は未検証のまま渡し、証明済みを作らない
    assert!(
        r.body
            .contains("\"kind\":\"ContractVerification\",\"status\":\"Unverified\""),
        "{}",
        r.body
    );
    assert!(
        !r.body
            .contains("\"kind\":\"ContractVerification\",\"status\":\"Passed\""),
        "{}",
        r.body
    );
    // 同じスナップショット同士は差分なし
    let same = diff(port, r#"{"dir":0,"a":"v1","b":"v1"}"#);
    assert_eq!(same.status, 200);
    assert_eq!(
        same.body,
        "{\"added_modules\":[],\"removed_modules\":[],\"modified_modules\":[],\"unchanged_modules\":3}"
    );
    // 既存の API は変わらない
    assert_eq!(get(port, "/api/workspace?dir=0").status, 200);
    let _ = std::fs::remove_dir_all(&root);
}

/// 偽のコンパイラ: `<ファイル>.spec`・`<ファイル>.check` の中身を返す（無ければ空のモジュール・通過）。フラグで失敗に切り替える。
fn diff_fake(root: &Path) -> PathBuf {
    let c = root.join("fakediff.sh");
    let script = r#"#!/bin/sh
cmd=$1
file=$5
if [ "$cmd" = spec ]; then
  [ -f "$0.failspec" ] && { echo oops >&2; exit 1; }
  [ -f "$0.badjson" ] && { echo 'not json'; exit 0; }
  [ -f "$0.badshape" ] && { echo '{"format":1,"module":{"name":"m"}}'; exit 0; }
  if [ -f "$file.spec" ]; then cat "$file.spec"; exit 0; fi
  echo '{"format":1,"module":{"kind":"module","name":"m"},"items":[]}'
  exit 0
fi
if [ "$cmd" = check ]; then
  [ -f "$0.checkcrash" ] && { echo boom >&2; exit 2; }
  [ -f "$0.checkshape" ] && { echo '{"format":1,"ok":true,"diagnostics":[]}'; exit 0; }
  echo '{"format":1,"ok":true,"diagnostics":[],"checks":[{"file":"a","kind":"TypeCheck","status":"Passed","reason":null,"diagnostic":null},{"file":"a","kind":"ContractVerification","status":"Unverified","reason":"静的証明器が無い","diagnostic":null}]}'
  exit 0
fi
exit 3
"#;
    std::fs::write(&c, script).unwrap();
    std::fs::set_permissions(&c, std::fs::Permissions::from_mode(0o755)).unwrap();
    c
}

fn flag(c: &Path, name: &str, on: bool) {
    let p = PathBuf::from(format!("{}.{name}", c.display()));
    if on {
        std::fs::write(p, "").unwrap();
    } else {
        let _ = std::fs::remove_file(p);
    }
}

fn spec_json(name: &str, vis: &str, effects: &str) -> String {
    format!(
        "{{\"format\":1,\"module\":{{\"kind\":\"module\",\"name\":\"{name}\"}},\"items\":[{{\"kind\":\"fn\",\"name\":\"f\",\"visibility\":\"{vis}\",\"intent\":\"i\",\"params\":[],\"returns\":null,\"requires\":null,\"ensures\":null,\"effects\":[{effects}]}}]}}"
    )
}

#[test]
fn spec_diff_is_closed_and_fails_closed() {
    let root = tmp("fake");
    let ws = root.join("ws");
    // 効果・公開範囲の変更（偽のコンパイラの固定の応答で、効果の比較を確かめる）
    write(&ws.join("a/m.sigil"), "x");
    write(&ws.join("a/m.sigil.spec"), &spec_json("m", "pub", "\"fs\""));
    write(&ws.join("b/m.sigil"), "x");
    write(
        &ws.join("b/m.sigil.spec"),
        &spec_json("m", "private", "\"console\", \"fs\""),
    );
    // 同じ内容のスナップショット（上限・失敗の試験用）
    write(&ws.join("c/m.sigil"), "x");
    write(&ws.join("c/m.sigil.spec"), &spec_json("m", "pub", "\"fs\""));
    let fake = diff_fake(&root);
    let (_s, port) = start(&ws, fake.to_str().unwrap(), None);
    let ok = diff(port, r#"{"dir":0,"a":"a","b":"b"}"#);
    assert_eq!(ok.status, 200, "{}", ok.body);
    assert!(
        ok.body.contains("\"field\":\"effs\",\"before\":{\"Some\":[\"fs\"]},\"after\":{\"Some\":[\"console, fs\"]}"),
        "{}",
        ok.body
    );
    assert!(
        ok.body.contains("\"field\":\"visibility\",\"before\":{\"Some\":[\"pub\"]},\"after\":{\"Some\":[\"private\"]}"),
        "{}",
        ok.body
    );
    assert!(
        ok.body
            .contains("\"kind\":\"ContractVerification\",\"status\":\"Unverified\""),
        "{}",
        ok.body
    );
    // 同一なら差分なし（変更のないモジュールでは check を実行しない）
    flag(&fake, "checkcrash", true);
    let same = diff(port, r#"{"dir":0,"a":"a","b":"c"}"#);
    assert_eq!(same.status, 200, "{}", same.body);
    assert!(
        same.body.ends_with("\"unchanged_modules\":1}"),
        "{}",
        same.body
    );
    // 変更のあるモジュールでは check の異常終了（2 以上）を黙らず 422 にする
    assert_eq!(diff(port, r#"{"dir":0,"a":"a","b":"b"}"#).status, 422);
    flag(&fake, "checkcrash", false);
    // check の出力の形が想定と違えば 502
    flag(&fake, "checkshape", true);
    let r = diff(port, r#"{"dir":0,"a":"a","b":"b"}"#);
    assert_eq!(r.status, 502, "{}", r.body);
    assert!(r.body.contains("INVALID_SPEC_JSON"), "{}", r.body);
    flag(&fake, "checkshape", false);
    // spec の失敗・JSON でない・形が違う
    flag(&fake, "failspec", true);
    let r = diff(port, r#"{"dir":0,"a":"a","b":"b"}"#);
    assert_eq!(r.status, 422, "{}", r.body);
    assert!(r.body.contains("SPEC_FAILED"), "{}", r.body);
    flag(&fake, "failspec", false);
    flag(&fake, "badjson", true);
    assert_eq!(diff(port, r#"{"dir":0,"a":"a","b":"b"}"#).status, 502);
    flag(&fake, "badjson", false);
    flag(&fake, "badshape", true);
    assert_eq!(diff(port, r#"{"dir":0,"a":"a","b":"b"}"#).status, 502);
    flag(&fake, "badshape", false);
    // 要求の形（欄の過不足・型の違い・JSON でない）は 400
    for bad in [
        r#"{"dir":0,"a":"a"}"#,
        r#"{"dir":0,"a":"a","b":"b","c":1}"#,
        r#"{"dir":"0","a":"a","b":"b"}"#,
        r#"{"dir":0,"a":1,"b":"b"}"#,
        r#"[1,2,3]"#,
        "not json",
    ] {
        assert_eq!(diff(port, bad).status, 400, "{bad}");
    }
    assert_eq!(get(port, "/api/spec_diff").status, 400);
    // 境界: `..`・絶対パス・空・dir の範囲外・ファイル（ディレクトリでない）は 403、無いものは 404
    for bad in [
        r#"{"dir":0,"a":"../ws","b":"b"}"#,
        r#"{"dir":0,"a":"a","b":"/etc"}"#,
        r#"{"dir":0,"a":"","b":"b"}"#,
        r#"{"dir":0,"a":"a/./","b":"b"}"#,
        r#"{"dir":1,"a":"a","b":"b"}"#,
        r#"{"dir":-1,"a":"a","b":"b"}"#,
        r#"{"dir":0,"a":"a/m.sigil","b":"b"}"#,
    ] {
        assert_eq!(diff(port, bad).status, 403, "{bad}");
    }
    assert_eq!(diff(port, r#"{"dir":0,"a":"a","b":"nope"}"#).status, 404);
    // メソッドは GET だけ
    let post = request(port, "POST", "/api/spec_diff?req=%7B%7D");
    assert_eq!(post.status, 405);
    // シンボリックリンクのスナップショットは 403。スナップショットの中のリンク（ファイル・ディレクトリ）は辿らず、モジュールに数えない
    let outside = root.join("outside");
    write(&outside.join("m.sigil"), "x");
    symlink(&outside, ws.join("link")).unwrap();
    assert_eq!(diff(port, r#"{"dir":0,"a":"link","b":"b"}"#).status, 403);
    symlink(outside.join("m.sigil"), ws.join("b/evil.sigil")).unwrap();
    symlink(&outside, ws.join("b/dirlink")).unwrap();
    let r = diff(port, r#"{"dir":0,"a":"a","b":"b"}"#);
    assert_eq!(r.status, 200, "{}", r.body);
    assert!(
        !r.body.contains("evil") && !r.body.contains("dirlink"),
        "{}",
        r.body
    );
    // 既存の API は変わらない
    assert_eq!(get(port, "/api/workspace?dir=0").status, 200);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn spec_diff_stops_explicitly_at_the_limits() {
    let root = tmp("limits");
    let ws = root.join("ws");
    // モジュールが 16 個を超える（17 個）→ 422（黙って切り捨てない）
    for i in 0..17 {
        write(&ws.join(format!("many/m{i:02}.sigil")), "x");
    }
    write(&ws.join("one/m.sigil"), "x");
    // 差分の本文が 1 MiB 以上 → 502（切り捨てない）
    write(&ws.join("big/m.sigil"), "x");
    let huge = format!(
        "{{\"format\":1,\"module\":{{\"kind\":\"module\",\"name\":\"m\"}},\"items\":[{{\"kind\":\"fn\",\"name\":\"f\",\"visibility\":\"pub\",\"intent\":\"{}\",\"params\":[],\"returns\":null,\"requires\":null,\"ensures\":null,\"effects\":[]}}]}}",
        "x".repeat(1_200_000)
    );
    write(&ws.join("big/m.sigil.spec"), &huge);
    let fake = diff_fake(&root);
    let (_s, port) = start(&ws, fake.to_str().unwrap(), None);
    // 走査の上限（1,000 件）超過 → 413。起動時の走査を通ったあとに作る（起動時の走査は別の上限で拒む）
    for i in 0..1001 {
        write(&ws.join(format!("wide/f{i:04}.txt")), "");
    }
    let r = diff(port, r#"{"dir":0,"a":"many","b":"one"}"#);
    assert_eq!(r.status, 422, "{}", r.body);
    assert!(r.body.contains("TOO_MANY_MODULES"), "{}", r.body);
    let r = diff(port, r#"{"dir":0,"a":"one","b":"wide"}"#);
    assert_eq!(r.status, 413, "{}", r.body);
    assert!(r.body.contains("WORKSPACE_TOO_LARGE"), "{}", r.body);
    let r = diff(port, r#"{"dir":0,"a":"one","b":"big"}"#);
    assert_eq!(r.status, 502, "{}", r.body);
    assert!(r.body.contains("SPEC_DIFF_TOO_LARGE"), "{}", r.body);
    let _ = std::fs::remove_dir_all(&root);
}

const DRIVER: &str = r#"
const { chromium } = require('playwright');
(async () => {
  const [port, ...pairs] = process.argv.slice(2);
  const browser = await chromium.launch({ args: ['--no-sandbox', '--disable-dev-shm-usage'] });
  const out = [];
  for (const pair of pairs) {
    const [a, b] = pair.split('|');
    const page = await browser.newPage();
    const errors = [];
    page.on('pageerror', (e) => errors.push(String(e)));
    let wasmType = null;
    page.on('response', (r) => { if (r.url().endsWith('.wasm')) wasmType = r.headers()['content-type']; });
    await page.goto(`http://127.0.0.1:${port}/`);
    await page.waitForSelector('#snap-a');
    await page.fill('#snap-a', a);
    await page.fill('#snap-b', b);
    await page.click('#diff');
    await page.waitForFunction(() => { const t = document.getElementById('diff-status').textContent; return t !== '' && t !== '読み込み中'; }, null, { timeout: 120000 });
    const data = await page.evaluate(() => ({
      status: document.getElementById('diff-status').textContent,
      summary: document.getElementById('diff-summary').textContent,
      lines: [...document.querySelectorAll('#diff-lines li')].map((e) => e.textContent),
    }));
    out.push({ pair, ...data, errors, wasmType });
    await page.close();
  }
  await browser.close();
  console.log(JSON.stringify(out));
})().catch((e) => { console.error(e); process.exit(1); });
"#;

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

#[test]
fn client_shows_the_same_spec_diff_for_js_and_wasm() {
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
    // 1 MiB 超を起こす偽のコンパイラ用のワークスペース
    let ws2 = root.join("ws2");
    write(&ws2.join("one/m.sigil"), "x");
    write(&ws2.join("big/m.sigil"), "x");
    let huge = format!(
        "{{\"format\":1,\"module\":{{\"kind\":\"module\",\"name\":\"m\"}},\"items\":[{{\"kind\":\"fn\",\"name\":\"f\",\"visibility\":\"pub\",\"intent\":\"{}\",\"params\":[],\"returns\":null,\"requires\":null,\"ensures\":null,\"effects\":[]}}]}}",
        "x".repeat(1_200_000)
    );
    write(&ws2.join("big/m.sigil.spec"), &huge);
    let fake = diff_fake(&root);

    let mut results = Vec::new();
    for emit in ["js", "wasm"] {
        let client = build_client(emit, &root.join(format!("dist_{emit}")));
        assert_eq!(client.join("app.wasm").exists(), emit == "wasm");
        let (_s1, p1) = start(&ws, SIGIL, Some(&client));
        let ok = run_driver(&script, p1, &["v1|v2", "v1|nope", "../x|v2", "v1|v1"]);
        let (_s2, p2) = start(&ws2, fake.to_str().unwrap(), Some(&client));
        let big = run_driver(&script, p2, &["one|big"]);
        results.push((ok, big));
    }
    let strip = |s: &str| {
        s.replace("\"wasmType\":null", "")
            .replace("\"wasmType\":\"application/wasm\"", "")
    };
    let (js_ok, js_big) = &results[0];
    let (wasm_ok, wasm_big) = &results[1];
    // 同じ操作列で、画面の文字列が js と wasm で一致する
    assert_eq!(strip(js_ok), strip(wasm_ok), "js と wasm の表示が違う");
    assert_eq!(
        strip(js_big),
        strip(wasm_big),
        "js と wasm の誤り表示が違う"
    );
    assert!(js_ok.contains("\"wasmType\":null"), "{js_ok}");
    assert!(
        wasm_ok.contains("\"wasmType\":\"application/wasm\""),
        "{wasm_ok}"
    );
    for out in [js_ok, wasm_ok] {
        assert!(out.contains("\"errors\":[]"), "ページの誤り: {out}");
        assert!(
            out.contains("\"summary\":\"追加 1 / 削除 1 / 変更 1 / 変更なし 1\""),
            "{out}"
        );
        assert!(out.contains("[追加] モジュール app.extra"), "{out}");
        assert!(out.contains("[削除] モジュール app.lib"), "{out}");
        assert!(out.contains("[変更] モジュール app.main"), "{out}");
        // 項目の追加・削除、リネームは削除と追加
        assert!(
            out.contains("  + fn added ") && out.contains("  + fn new_name "),
            "{out}"
        );
        assert!(
            out.contains("  - fn gone ") && out.contains("  - fn old_name "),
            "{out}"
        );
        // 型・契約の変更前後
        assert!(
            out.contains("  ~ fn change | 引数: n: own Int → n: own Int, m: own Int"),
            "{out}"
        );
        assert!(out.contains("戻り値: Int → Result<Int, Int>"), "{out}");
        assert!(out.contains("事前条件: n >= 0 → n >= 1"), "{out}");
        // Unverified を理由つきでそのまま出し、契約の「証明済み」は出さない
        assert!(
            out.contains("検査(後) ContractVerification: Unverified（"),
            "{out}"
        );
        assert!(!out.contains("ContractVerification: Passed"), "{out}");
        // 失敗は黙らず表示する
        assert!(
            out.contains("見つかりません (404)") && out.contains("許可されていないパスです (403)"),
            "{out}"
        );
        // 同じ同士は差分なし
        assert!(
            out.contains("\"summary\":\"追加 0 / 削除 0 / 変更 0 / 変更なし 3\""),
            "{out}"
        );
    }
    for out in [js_big, wasm_big] {
        assert!(
            out.contains("502"),
            "上限超過は黙らず 502 を表示する: {out}"
        );
        assert!(out.contains("省略せず中止"), "{out}");
    }
    let _ = std::fs::remove_dir_all(&root);
}

/// 仕様ツリーの完全一致比較（Issue #1020・ADR 0043 決定 2）: 表示用の 8 欄に収まらない変更（trait の関数の契約・properties の前提・
/// 総称の境界・unchecked・trait 欄・module の大域・モジュール名）も「変更なし」にならず、位置情報（span）だけの変更は差分にならない。
#[test]
fn spec_diff_compares_the_whole_tree_except_spans() {
    let root = tmp("exact");
    let ws = root.join("ws");
    let mk = |name: &str,
              line: u32,
              trait_pre: &str,
              prop: &str,
              bound: &str,
              unchecked: &str,
              imp: &str,
              glob: &str| {
        format!(
            "{{\"format\":1,\"module\":{{\"kind\":\"module\",\"name\":\"{name}\",\"span\":{{\"line\":1,\"col\":1}},\"uses\":[],\"targets\":[\"server\"],\"trust_base\":false,\"unchecked_fns\":0,\"globals\":[{glob}]}},\"items\":[\
{{\"kind\":\"trait\",\"name\":\"T\",\"span\":{{\"line\":{line},\"col\":1}},\"visibility\":\"pub\",\"intent\":null,\"fns\":[{{\"name\":\"area\",\"params\":[],\"returns\":\"Int\",\"requires\":\"{trait_pre}\",\"ensures\":null,\"effects\":[]}}]}},\
{{\"kind\":\"properties\",\"name\":\"H\",\"span\":{{\"line\":{line},\"col\":1}},\"properties\":[\"Sendable\"],\"premise\":\"{prop}\"}},\
{{\"kind\":\"fn\",\"name\":\"g\",\"span\":{{\"line\":{line},\"col\":1}},\"visibility\":\"pub\",\"intent\":\"i\",\"params\":[],\"returns\":null,\"requires\":null,\"ensures\":null,\"effects\":[],\"generics\":[{{\"name\":\"T\",\"bound\":\"{bound}\"}}],\"unchecked\":{unchecked},\"raw_ops\":[],\"trait\":{imp}}}]}}"
        )
    };
    // a: 基準。b: span（行番号）だけが違う。c: 全部違う
    let a = mk("m", 5, "n >= 0", "前提", "Shape", "null", "null", "");
    let b = mk("m", 99, "n >= 0", "前提", "Shape", "null", "null", "");
    let c = mk(
        "m2",
        5,
        "n > 0",
        "別の前提",
        "Eq",
        "\"理由\"",
        "\"Shape\"",
        "{\"name\":\"G\",\"ty\":\"Int\"}",
    );
    write(&ws.join("a/m.sigil"), "x");
    write(&ws.join("a/m.sigil.spec"), &a);
    write(&ws.join("b/m.sigil"), "x");
    write(&ws.join("b/m.sigil.spec"), &b);
    write(&ws.join("c/m.sigil"), "x");
    write(&ws.join("c/m.sigil.spec"), &c);
    let fake = diff_fake(&root);
    let (_s, port) = start(&ws, fake.to_str().unwrap(), None);
    // span だけの違いは変更なし（検査も実行されない）
    let same = diff(port, r#"{"dir":0,"a":"a","b":"b"}"#);
    assert_eq!(same.status, 200, "{}", same.body);
    assert!(
        same.body.contains("\"modified_modules\":[]")
            && same.body.contains("\"unchanged_modules\":1"),
        "{}",
        same.body
    );
    // 全部の違いが出る
    let r = diff(port, r#"{"dir":0,"a":"a","b":"c"}"#);
    assert_eq!(r.status, 200, "{}", r.body);
    for want in [
        "\"module_changes\":[",
        "\"field\":\"name\",\"before\":{\"Some\":[\"\\\"m\\\"\"]},\"after\":{\"Some\":[\"\\\"m2\\\"\"]}",
        "\"field\":\"globals\"",
        "\"field\":\"fns\"",
        "\"field\":\"premise\",\"before\":{\"Some\":[\"\\\"前提\\\"\"]},\"after\":{\"Some\":[\"\\\"別の前提\\\"\"]}",
        "\"field\":\"generics\"",
        "\"field\":\"unchecked\"",
        "\"field\":\"trait\"",
    ] {
        assert!(r.body.contains(want), "{want} が無い: {}", r.body);
    }
    // 前後の検査も付く（変更のあるモジュールだけ実行）
    assert!(
        r.body.contains("\"checks_before\":[{") && r.body.contains("Unverified"),
        "{}",
        r.body
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn spec_diff_stops_at_the_item_limit() {
    let root = tmp("items");
    let ws = root.join("ws");
    let items: Vec<String> = (0..501)
        .map(|i| format!("{{\"kind\":\"fn\",\"name\":\"f{i}\",\"visibility\":\"pub\",\"intent\":\"i\",\"params\":[],\"returns\":null,\"requires\":null,\"ensures\":null,\"effects\":[]}}"))
        .collect();
    let big = format!(
        "{{\"format\":1,\"module\":{{\"kind\":\"module\",\"name\":\"m\"}},\"items\":[{}]}}",
        items.join(",")
    );
    write(&ws.join("a/m.sigil"), "x");
    write(&ws.join("a/m.sigil.spec"), &big);
    write(&ws.join("b/m.sigil"), "x");
    write(&ws.join("b/m.sigil.spec"), &big);
    let fake = diff_fake(&root);
    let (_s, port) = start(&ws, fake.to_str().unwrap(), None);
    let r = diff(port, r#"{"dir":0,"a":"a","b":"b"}"#);
    assert_eq!(r.status, 422, "{}", r.body);
    assert!(r.body.contains("TOO_MANY_ITEMS"), "{}", r.body);
    let _ = std::fs::remove_dir_all(&root);
}
