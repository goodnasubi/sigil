//! Issue #1011（H4b）。`ide/server.sigil` の型付き表示用 API（GET /api/spec_view）・クライアントの静的配信（--client-dir）と、
//! `ide/client.sigil` の仕様表示画面（`--client js` と `--client wasm` の同一表示）。
//!
//! - サーバーの試験は、固定の応答を返す偽のコンパイラ（シェルスクリプト）を `--compiler` にして、生の HTTP で叩く。
//! - ブラウザの試験は、`sigil build --target fullstack` で作ったクライアント（js と wasm）を、実のコンパイラを使うサーバーから
//!   配り、Chromium（Playwright）で「パス入力→表示」の同じ操作列を実行して画面の文字列を比べる。Node.js と Playwright が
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
    let d = std::env::temp_dir().join(format!("sigil_ide_1011_{tag}_{}", std::process::id()));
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

fn view(port: u16, req_json: &str) -> Resp {
    get(port, &format!("/api/spec_view?req={}", enc(req_json)))
}

/// 偽のコンパイラ。`spec`・`check` の固定の JSON を返す（フラグのファイルで失敗・巨大な出力に切り替える）。
fn fake_compiler(root: &Path) -> PathBuf {
    let c = root.join("fake.sh");
    let script = r#"#!/bin/sh
cmd=$1
if [ "$cmd" = spec ]; then
  [ -f "$0.failspec" ] && { echo oops >&2; exit 1; }
  if [ -f "$0.huge" ]; then
    printf '{"format":1,"module":{"kind":"module","name":"m"},"items":[{"kind":"fn","name":"f","visibility":"pub","intent":"'
    head -c 2000000 /dev/zero | tr '\0' x
    printf '","params":[],"returns":null,"requires":null,"ensures":null,"effects":[]}]}\n'
    exit 0
  fi
  cat <<'JSON'
{"format":1,"module":{"kind":"module","name":"m","uses":[],"targets":["bare"],"trust_base":false,"unchecked_fns":0,"text":"x"},"items":[
{"kind":"struct","name":"P","span":{"line":5,"col":1},"text":"t","visibility":"pub","generics":[],"fields":[{"name":"x","type":"Int"},{"name":"y","type":"String"}]},
{"kind":"enum","name":"E","span":{"line":6,"col":1},"text":"t","visibility":"private","generics":[],"variants":[{"name":"A","fields":[]},{"name":"B","fields":["Int","String"]}]},
{"kind":"fn","name":"f","span":{"line":7,"col":1},"text":"t","visibility":"pub","intent":"例の関数","params":[{"name":"a","mode":"ref","type":"Int"},{"name":"b","mode":"own","type":"String"}],"returns":"Int","requires":"a >= 0","ensures":null,"effects":["fs","console"],"generics":[],"unchecked":null,"raw_ops":[],"uninferred_effects":[],"unchecked_unresolved":false,"trait":null}
]}
JSON
  exit 0
fi
if [ "$cmd" = check ]; then
  if [ -f "$0.checkdiag" ]; then
    echo '{"format":1,"ok":false,"diagnostics":[{"file":"a","kind":"TypeMismatch","phase":"check","line":1,"col":1,"message":"x"}],"checks":[{"file":"a","kind":"TypeCheck","status":"Failed","reason":null,"diagnostic":0},{"file":"a","kind":"EffectCheck","status":"Unverified","reason":"完了していない","diagnostic":null},{"file":"a","kind":"ContractVerification","status":"Unverified","reason":"静的証明器が無い","diagnostic":null}]}'
    exit 1
  fi
  [ -f "$0.checkshape" ] && { echo '{"format":1,"ok":true,"diagnostics":[]}'; exit 0; }
  [ -f "$0.checkcrash" ] && { echo boom >&2; exit 2; }
  echo '{"format":1,"ok":true,"diagnostics":[],"checks":[{"file":"a","kind":"TypeCheck","status":"Passed","reason":null,"diagnostic":null},{"file":"a","kind":"EffectCheck","status":"Passed","reason":null,"diagnostic":null},{"file":"a","kind":"ContractVerification","status":"Unverified","reason":"静的証明器が無い","diagnostic":null}]}'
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

#[test]
fn spec_view_is_typed_closed_and_fails_closed() {
    let root = tmp("view");
    let ws = root.join("ws");
    std::fs::create_dir_all(ws.join("sub")).unwrap();
    std::fs::create_dir_all(root.join("outside")).unwrap();
    std::fs::write(ws.join("a.sigil"), "x").unwrap();
    std::fs::write(root.join("outside/s.txt"), "secret").unwrap();
    symlink(root.join("outside/s.txt"), ws.join("flink")).unwrap();
    let c = fake_compiler(&root);
    let (_srv, port) = start(&ws, c.to_str().unwrap(), None);

    let ok = view(port, r#"{"dir":0,"path":"a.sigil"}"#);
    assert_eq!(ok.status, 200, "{}", ok.body);
    assert!(ok.head.contains("application/json"), "{}", ok.head);
    // 閉じた型 SpecView: 表示に要る欄だけ（text・span・generics 等は出さない）。Option は None／{"Some":[..]}
    assert!(
        ok.body
            .starts_with(r#"{"module_name":"m","items":[{"kind":"struct","name":"P","visibility":{"Some":["pub"]},"purpose":"None","params":[],"returns":"None","pre":"None","post":"None","effs":[],"members":["x: Int","y: String"]}"#),
        "{}",
        ok.body
    );
    assert!(
        ok.body.contains(r#""members":["A","B(Int, String)"]"#),
        "{}",
        ok.body
    );
    assert!(
        ok.body.contains(r#"{"kind":"fn","name":"f","visibility":{"Some":["pub"]},"purpose":{"Some":["例の関数"]},"params":[{"name":"a","mode":"ref","ty":"Int"},{"name":"b","mode":"own","ty":"String"}],"returns":{"Some":["Int"]},"pre":{"Some":["a >= 0"]},"post":"None","effs":["fs","console"],"members":[]}"#),
        "{}",
        ok.body
    );
    assert!(
        !ok.body.contains("\"text\"") && !ok.body.contains("span"),
        "{}",
        ok.body
    );
    // 契約は Unverified のまま出す（証明済みを作らない）
    assert!(
        ok.body.ends_with(r#""checks":[{"kind":"TypeCheck","status":"Passed","reason":"None"},{"kind":"EffectCheck","status":"Passed","reason":"None"},{"kind":"ContractVerification","status":"Unverified","reason":{"Some":["静的証明器が無い"]}}]}"#),
        "{}",
        ok.body
    );

    // 要求の形が違えば 400（欄の過不足・型の違い・JSON でない・req なし）
    for bad in [
        r#"{"dir":0}"#,
        r#"{"dir":0,"path":"a.sigil","x":1}"#,
        r#"{"dir":"0","path":"a.sigil"}"#,
        r#"{"dir":0,"path":1}"#,
        "not json",
        "[]",
    ] {
        assert_eq!(view(port, bad).status, 400, "{bad}");
    }
    assert_eq!(get(port, "/api/spec_view").status, 400);
    // 安全境界は /api/spec と同じ（403・404・範囲外の dir・405）
    for p in [
        "../outside/s.txt",
        "/etc/passwd",
        "flink",
        "sub/../a.sigil",
        "",
    ] {
        let r = view(port, &format!(r#"{{"dir":0,"path":"{p}"}}"#));
        assert_eq!(r.status, 403, "{p}");
        assert!(!r.body.contains("secret"), "{p}");
    }
    assert_eq!(view(port, r#"{"dir":0,"path":"nope.sigil"}"#).status, 404);
    assert_eq!(view(port, r#"{"dir":1,"path":"a.sigil"}"#).status, 403);
    assert_eq!(view(port, r#"{"dir":-1,"path":"a.sigil"}"#).status, 403);
    assert_eq!(
        request(port, "POST", "/api/spec_view?req=%7B%7D").status,
        405
    );

    // コンパイラの失敗は黙らず誤りにする: spec の非 0 → 422、check が 2 以上 → 422、check の診断あり（1）は結果として表示する
    flag(&c, "failspec", true);
    assert_eq!(view(port, r#"{"dir":0,"path":"a.sigil"}"#).status, 422);
    flag(&c, "failspec", false);
    flag(&c, "checkcrash", true);
    assert_eq!(view(port, r#"{"dir":0,"path":"a.sigil"}"#).status, 422);
    flag(&c, "checkcrash", false);
    flag(&c, "checkdiag", true);
    let d = view(port, r#"{"dir":0,"path":"a.sigil"}"#);
    assert_eq!(d.status, 200);
    assert!(
        d.body
            .contains(r#"{"kind":"TypeCheck","status":"Failed","reason":"None"}"#),
        "{}",
        d.body
    );
    assert!(
        d.body.contains(
            r#"{"kind":"EffectCheck","status":"Unverified","reason":{"Some":["完了していない"]}}"#
        ),
        "{}",
        d.body
    );
    flag(&c, "checkdiag", false);
    // コンパイラの出力の形が想定と違う（checks が無い）ときは、空に劣化させず 502（INVALID_SPEC_JSON）
    flag(&c, "checkshape", true);
    let sh = view(port, r#"{"dir":0,"path":"a.sigil"}"#);
    assert_eq!(sh.status, 502, "{}", sh.body);
    assert!(sh.body.contains("INVALID_SPEC_JSON"), "{}", sh.body);
    flag(&c, "checkshape", false);

    // 1 MiB に収まらない結果は、切り捨てず明示的に 502（SPEC_VIEW_TOO_LARGE）
    flag(&c, "huge", true);
    let big = view(port, r#"{"dir":0,"path":"a.sigil"}"#);
    assert_eq!(big.status, 502);
    assert!(
        big.body.contains("SPEC_VIEW_TOO_LARGE") && big.body.len() < 400,
        "{}",
        big.body
    );
    flag(&c, "huge", false);

    // 既存の /api/spec は変わらない（{dir,path,spec} の形）
    let old = get(port, "/api/spec?dir=0&path=a.sigil");
    assert_eq!(old.status, 200);
    assert!(
        old.body
            .starts_with(r#"{"dir":0,"path":"a.sigil","spec":{"format":1,"#),
        "{}",
        old.body
    );
    // --client-dir が無ければ静的配信はしない
    assert_eq!(get(port, "/").status, 404);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn client_dir_serves_only_get_fixed_mime_inside_the_directory() {
    let root = tmp("static");
    let ws = root.join("ws");
    let cl = root.join("client");
    std::fs::create_dir_all(&ws).unwrap();
    std::fs::create_dir_all(cl.join("sub")).unwrap();
    std::fs::create_dir_all(root.join("outside")).unwrap();
    std::fs::write(ws.join("a.sigil"), "x").unwrap();
    std::fs::write(cl.join("index.html"), "<html>idx</html>").unwrap();
    std::fs::write(cl.join("app.mjs"), "export const a = 1;\n").unwrap();
    std::fs::write(cl.join("notes.txt"), "txt").unwrap();
    std::fs::write(cl.join("sub/x.mjs"), "x").unwrap();
    std::fs::write(root.join("outside/o.mjs"), "SECRET").unwrap();
    symlink(root.join("outside/o.mjs"), cl.join("link.mjs")).unwrap();
    symlink(root.join("outside"), cl.join("outd")).unwrap();
    let c = fake_compiler(&root);
    let (_srv, port) = start(&ws, c.to_str().unwrap(), Some(&cl));

    let idx = get(port, "/");
    assert_eq!(idx.status, 200);
    assert_eq!(idx.body, "<html>idx</html>");
    assert!(
        idx.head.contains("content-type: text/html; charset=utf-8"),
        "{}",
        idx.head
    );
    assert!(
        idx.head.contains("x-content-type-options: nosniff"),
        "{}",
        idx.head
    );
    assert!(
        idx.head.contains("content-security-policy: default-src 'self'; script-src 'self'; style-src 'self'; object-src 'none'"),
        "{}",
        idx.head
    );
    assert!(
        !idx.head.contains("wasm-unsafe-eval"),
        "js output must not allow wasm eval"
    );
    let js = get(port, "/app.mjs");
    assert_eq!(js.status, 200);
    assert!(
        js.head
            .contains("content-type: text/javascript; charset=utf-8"),
        "{}",
        js.head
    );
    // 表に無い拡張子・直下でないもの・リンク・'..'・絶対パス・POST は配らない
    assert_eq!(get(port, "/notes.txt").status, 404);
    assert_eq!(get(port, "/sub/x.mjs").status, 404);
    for p in [
        "/link.mjs",
        "/outd",
        "/..%2Foutside%2Fo.mjs",
        "/../outside/o.mjs",
        "//etc/passwd",
        "/.",
        "/a%00.mjs",
    ] {
        let r = get(port, p);
        assert!(r.status == 403 || r.status == 404, "{p}: {}", r.status);
        assert!(!r.body.contains("SECRET"), "{p}");
    }
    assert_eq!(get(port, "/link.mjs").status, 403);
    assert_eq!(request(port, "POST", "/app.mjs").status, 405);
    assert_eq!(request(port, "PUT", "/").status, 405);
    // wasm の出力（app.wasm がある）のときだけ 'wasm-unsafe-eval' を許し、MIME は application/wasm
    std::fs::write(cl.join("app.wasm"), b"\0asm\x01\0\0\0").unwrap();
    let w = get(port, "/app.wasm");
    assert_eq!(w.status, 200);
    assert!(
        w.head.contains("content-type: application/wasm"),
        "{}",
        w.head
    );
    assert!(get(port, "/")
        .head
        .contains("script-src 'self' 'wasm-unsafe-eval'"));
    // API は静的配信より優先される
    assert_eq!(get(port, "/api/workspace?dir=0").status, 200);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn refuses_bad_client_dir_arguments() {
    let root = tmp("args");
    let ws = root.join("ws");
    std::fs::create_dir_all(&ws).unwrap();
    let c = fake_compiler(&root);
    let c = c.to_str().unwrap();
    let w = ws.to_str().unwrap();
    let code = |extra: &[&str]| -> Option<i32> {
        let out = server_cmd(extra, c)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).trim().parse().ok()
    };
    assert_eq!(
        code(&[
            "--allow-dir",
            w,
            "--compiler",
            c,
            "--client-dir",
            "relative"
        ]),
        Some(2)
    );
    assert_eq!(
        code(&["--allow-dir", w, "--compiler", c, "--client-dir", "/a/../b"]),
        Some(2)
    );
    assert_eq!(
        code(&[
            "--allow-dir",
            w,
            "--compiler",
            c,
            "--client-dir",
            "/tmp",
            "--client-dir",
            "/var"
        ]),
        Some(2),
        "duplicate client dir"
    );
    let _ = std::fs::remove_dir_all(&root);
}

// ---- ブラウザ: --client js と --client wasm の同一表示 ----

const DRIVER: &str = r#"
const { chromium } = require('playwright');
(async () => {
  const [port, ...paths] = process.argv.slice(2);
  const browser = await chromium.launch({ args: ['--no-sandbox', '--disable-dev-shm-usage'] });
  const out = [];
  for (const p of paths) {
    const page = await browser.newPage();
    const errors = [];
    page.on('pageerror', (e) => errors.push(String(e)));
    let wasmType = null;
    page.on('response', (r) => { if (r.url().endsWith('.wasm')) wasmType = r.headers()['content-type']; });
    await page.goto(`http://127.0.0.1:${port}/`);
    await page.waitForSelector('#path');
    await page.fill('#path', p);
    await page.click('#show');
    await page.waitForFunction(() => { const t = document.getElementById('status').textContent; return t !== '' && t !== '読み込み中'; }, null, { timeout: 120000 });
    const data = await page.evaluate(() => ({
      status: document.getElementById('status').textContent,
      module: document.getElementById('module').textContent,
      checks: [...document.querySelectorAll('#checks li')].map((e) => e.textContent),
      items: [...document.querySelectorAll('#items li')].map((e) => e.textContent),
    }));
    out.push({ path: p, ...data, errors, wasmType });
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
fn client_shows_the_same_spec_view_for_js_and_wasm() {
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
    std::fs::create_dir_all(&ws).unwrap();
    std::fs::write(
        ws.join("m.sigil"),
        "module m\n  targets bare\n  trust none\n\npub struct P {\n  x: Int,\n}\n\npub fn f(a: Int) -> Int\n  intent \"例の関数\"\n  requires a >= 0\n  ensures result >= 0\n  effects none\n{\n  return a;\n}\n",
    )
    .unwrap();
    let script = root.join("driver.js");
    std::fs::write(&script, DRIVER).unwrap();
    // 1 MiB 超を起こす偽のコンパイラ用のワークスペース
    let ws2 = root.join("ws2");
    std::fs::create_dir_all(&ws2).unwrap();
    std::fs::write(ws2.join("a.sigil"), "x").unwrap();
    let fake = fake_compiler(&root);
    flag(&fake, "huge", true);

    let mut results = Vec::new();
    let mut errors = Vec::new();
    for emit in ["js", "wasm"] {
        let client = build_client(emit, &root.join(format!("dist_{emit}")));
        assert_eq!(client.join("app.wasm").exists(), emit == "wasm");
        let (_s1, p1) = start(&ws, SIGIL, Some(&client));
        let ok = run_driver(&script, p1, &["m.sigil", "nope.sigil", "../x"]);
        let (_s2, p2) = start(&ws2, fake.to_str().unwrap(), Some(&client));
        let big = run_driver(&script, p2, &["a.sigil"]);
        results.push((emit, ok, big));
        errors.push(emit);
    }
    let strip = |s: &str| {
        s.replace("\"wasmType\":null", "")
            .replace("\"wasmType\":\"application/wasm\"", "")
    };
    let (_, js_ok, js_big) = &results[0];
    let (_, wasm_ok, wasm_big) = &results[1];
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
            out.contains("\"status\":\"ok\"") && out.contains("\"module\":\"m\""),
            "{out}"
        );
        // 実のコンパイラの出力をそのまま出す。この例の `f`（requires a >= 0、ensures result >= 0）は証明器が
        // 証明できる（ADR 0094 段 2）ので、集約の ContractVerification は Passed。「証明済み」の表示は段 4。
        assert!(out.contains("ContractVerification: Passed"), "{out}");
        assert!(!out.contains("ContractVerification: Unverified"), "{out}");
        assert!(out.contains("fn f [pub] | 意図: 例の関数"), "{out}");
        assert!(out.contains("事前条件: a >= 0"), "{out}");
        assert!(
            out.contains("見つかりません (404)") && out.contains("許可されていないパスです (403)"),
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
