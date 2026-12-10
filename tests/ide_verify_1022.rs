//! Issue #1022（H4d）。`ide/server.sigil` の検証結果 API（GET /api/verification）と、`ide/client.sigil` の検証結果画面（画面 3。
//! `--client js` と `--client wasm` の同一表示）。ADR 0092。
//!
//! - 検査の状態（型検査・効果検査の成功と失敗、`ContractVerification` の `Unverified`）と診断の項目への対応づけは、実のコンパイラを使うサーバーで確かめる。
//! - 状態の語彙の保持（`CounterExample`・`Stale` を含む）、不正な語彙・形の拒否、失敗の閉じ方（400・403・404・405・422・502・上限）は、
//!   固定の応答を返す偽のコンパイラで確かめる。
//! - ブラウザの試験は、`sigil build --target fullstack` で作ったクライアント（js と wasm）を実のコンパイラを使うサーバーから配り、
//!   Chromium（Playwright）で「スナップショット入力→検証結果」の同じ操作列を実行して、画面の文字列を比べる。Node.js と Playwright が
//!   無い環境では読み飛ばす（`SIGIL_REQUIRE_BROWSERS` が設定されていれば失敗する）。Node.js の成功を、他のブラウザの対応の根拠にしない。
#![cfg(unix)]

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
    let d = std::env::temp_dir().join(format!("sigil_ide_1022_{tag}_{}", std::process::id()));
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

fn module_src(name: &str, fns: &[String]) -> String {
    let mut s = format!("module {name}\n  targets bare\n  trust none\n\n");
    for f in fns {
        s.push_str(f);
    }
    s
}

fn fn_src(name: &str, effects: &str, body: &str) -> String {
    format!(
        "pub fn {name}(n: Int) -> Int\n  intent \"検証用\"\n  requires n >= 0\n  ensures none\n  effects {effects}\n{{\n  {body}\n}}\n\n"
    )
}

/// 実のコンパイラ用のスナップショット: 通る（good）・型検査で失敗（bad_type）・効果検査で失敗（bad_effect）のモジュール。
fn real_workspace(ws: &Path) {
    write(
        &ws.join("s1/good.sigil"),
        &module_src("good", &[fn_src("ok", "none", "return n;")]),
    );
    write(
        &ws.join("s1/bad_type.sigil"),
        &module_src(
            "bad_type",
            &[
                fn_src("first", "none", "return n;"),
                fn_src("broken", "none", "return \"s\";"),
            ],
        ),
    );
    write(
        &ws.join("s1/bad_effect.sigil"),
        &module_src(
            "bad_effect",
            &[fn_src("noisy", "none", "console.log(&\"x\");\n  return n;")],
        )
        .replace("targets bare", "targets server"),
    );
}

#[test]
fn verification_reports_check_states_and_never_makes_proved() {
    let root = tmp("real");
    let ws = root.join("ws");
    real_workspace(&ws);
    let (_s, port) = start(&ws, SIGIL, None);
    let r = verify(port, r#"{"dir":0,"snapshot":"s1"}"#);
    assert_eq!(r.status, 200, "{}", r.body);
    let b = &r.body;
    assert!(b.starts_with("{\"snapshot\":\"s1\",\"modules\":["), "{b}");
    // モジュールは相対パスの辞書順
    let (p1, p2, p3) = (
        b.find("\"path\":\"bad_effect.sigil\"").unwrap(),
        b.find("\"path\":\"bad_type.sigil\"").unwrap(),
        b.find("\"path\":\"good.sigil\"").unwrap(),
    );
    assert!(p1 < p2 && p2 < p3, "{b}");
    let bad_effect = &b[p1..p2];
    let bad_type = &b[p2..p3];
    let good = &b[p3..];
    // 通るモジュール: 型検査・効果検査は Passed、契約検証は Unverified（契約を持つ項目が無いので NoContracts）で、証明済みにならない
    assert!(
        good.contains("\"kind\":\"TypeCheck\",\"status\":\"Passed\"")
            && good.contains("\"kind\":\"EffectCheck\",\"status\":\"Passed\""),
        "{good}"
    );
    assert!(
        good.contains("\"kind\":\"ContractVerification\",\"status\":\"Unverified\"")
            && good.contains("NoContracts"),
        "{good}"
    );
    assert!(
        !b.contains("\"kind\":\"ContractVerification\",\"status\":\"Passed\"")
            && !b.contains("Verified\"")
            && !b.contains("証明済み"),
        "{b}"
    );
    // 型検査で失敗するモジュール: 失敗は TypeCheck、効果検査は完了していないので Unverified（成功を推測で足さない）
    assert!(
        bad_type.contains("\"kind\":\"TypeCheck\",\"status\":\"Failed\"")
            && bad_type.contains("\"kind\":\"EffectCheck\",\"status\":\"Unverified\""),
        "{bad_type}"
    );
    // 診断は行・桁・メッセージと、その行を含む項目の名前（場所の対応づけだけ）
    assert!(
        bad_type.contains("\"phase\":\"check\"")
            && bad_type.contains("\"item\":{\"Some\":[\"broken\"]}"),
        "{bad_type}"
    );
    assert!(
        bad_type.contains("{\"kind\":\"fn\",\"name\":\"broken\",\"diagnostics\":[0]}")
            && bad_type.contains("{\"kind\":\"fn\",\"name\":\"first\",\"diagnostics\":[]}"),
        "{bad_type}"
    );
    // 効果検査の失敗は EffectCheck
    assert!(
        bad_effect.contains("\"kind\":\"EffectCheck\",\"status\":\"Failed\""),
        "{bad_effect}"
    );
    // 検査の時刻（Unix 秒）が付く。反例は無い（反例探索は無い）
    assert!(b.contains("\"timestamp\":{\"Some\":["), "{b}");
    assert!(b.contains("\"counter_example\":\"None\""), "{b}");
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

fn flag(c: &Path, name: &str, on: bool) {
    let p = PathBuf::from(format!("{}.{name}", c.display()));
    if on {
        std::fs::write(p, "").unwrap();
    } else {
        let _ = std::fs::remove_file(p);
    }
}

fn check_json(entries: &str, diags: &str) -> String {
    format!("{{\"format\":1,\"ok\":true,\"diagnostics\":[{diags}],\"checks\":[{entries}]}}")
}

/// 理由が 1 MiB を超える検査の出力（3 件の検査は揃っている）。
fn huge_check() -> String {
    check_json(
        &[
            entry("TypeCheck", "Passed", "null", "null", ""),
            entry("EffectCheck", "Passed", "null", "null", ""),
            entry(
                "ContractVerification",
                "Unverified",
                &format!("\"{}\"", "x".repeat(1_200_000)),
                "null",
                "",
            ),
        ]
        .join(","),
        "",
    )
}

fn entry(kind: &str, status: &str, reason: &str, diag: &str, extra: &str) -> String {
    format!(
        "{{\"file\":\"a\",\"kind\":\"{kind}\",\"status\":\"{status}\",\"reason\":{reason},\"diagnostic\":{diag}{extra}}}"
    )
}

#[test]
fn verification_is_closed_and_fails_closed() {
    let root = tmp("fake");
    let ws = root.join("ws");
    write(&ws.join("ok/m.sigil"), "x");
    // 状態の語彙は、コンパイラの出力のまま渡る（CounterExample・Stale・反例を含む）
    write(&ws.join("vocab/m.sigil"), "x");
    write(
        &ws.join("vocab/m.sigil.check"),
        &check_json(
            &[
                entry("TypeCheck", "Stale", "\"古い\"", "null", ""),
                entry("EffectCheck", "Passed", "null", "null", ""),
                entry(
                    "ContractVerification",
                    "CounterExample",
                    "\"反例あり\"",
                    "0",
                    ",\"counter_example\":\"{ x: -1 }\"",
                ),
            ]
            .join(","),
            "{\"file\":\"a\",\"kind\":\"ContractViolation\",\"phase\":\"check\",\"line\":3,\"col\":1,\"message\":\"m\"}",
        ),
    );
    // 語彙の外・診断の添字の範囲外・診断の形違いは 502
    for (dir, status, diag, diags) in [
        ("badstatus", "Verified", "null", ""),
        ("baddiag", "Passed", "5", ""),
        ("badshape", "Passed", "null", "7"),
    ] {
        write(&ws.join(format!("{dir}/m.sigil")), "x");
        write(
            &ws.join(format!("{dir}/m.sigil.check")),
            &check_json(&entry("TypeCheck", status, "null", diag, ""), diags),
        );
    }
    // 値を黙って落とす形違い（reason・diagnostic・line の型違い、検査の件数・種類の過不足）も 502
    let three = |reason: &str, diag: &str| {
        [
            entry("TypeCheck", "Passed", reason, diag, ""),
            entry("EffectCheck", "Passed", "null", "null", ""),
            entry("ContractVerification", "Unverified", "null", "null", ""),
        ]
        .join(",")
    };
    let good_diag = "{\"file\":\"a\",\"kind\":\"K\",\"phase\":\"check\",\"line\":3,\"col\":1,\"message\":\"m\"}";
    let bad_line = "{\"file\":\"a\",\"kind\":\"K\",\"phase\":\"check\",\"line\":\"3\",\"col\":1,\"message\":\"m\"}";
    let cases = [
        ("badreason", check_json(&three("5", "null"), "")),
        (
            "baddiagtype",
            check_json(&three("null", "\"0\""), good_diag),
        ),
        ("badline", check_json(&three("null", "null"), bad_line)),
        ("nochecks", check_json("", "")),
        (
            "dupkind",
            check_json(
                &[
                    entry("TypeCheck", "Passed", "null", "null", ""),
                    entry("TypeCheck", "Passed", "null", "null", ""),
                    entry("ContractVerification", "Unverified", "null", "null", ""),
                ]
                .join(","),
                "",
            ),
        ),
    ];
    for (dir, body) in &cases {
        write(&ws.join(format!("{dir}/m.sigil")), "x");
        write(&ws.join(format!("{dir}/m.sigil.check")), body);
    }
    write(&ws.join("badkind/m.sigil"), "x");
    write(
        &ws.join("badkind/m.sigil.check"),
        &check_json(&entry("ProofCheck", "Passed", "null", "null", ""), ""),
    );
    // 1 MiB 超（理由が大きい）
    write(&ws.join("big/m.sigil"), "x");
    write(&ws.join("big/m.sigil.check"), &huge_check());
    // 項目 501 個（上限 500）
    write(&ws.join("many/m.sigil"), "x");
    let items: Vec<String> = (0..501)
        .map(|i| {
            format!(
                "{{\"kind\":\"fn\",\"name\":\"f{i}\",\"span\":{{\"line\":{},\"col\":1}}}}",
                i + 1
            )
        })
        .collect();
    write(
        &ws.join("many/m.sigil.spec"),
        &format!(
            "{{\"format\":1,\"module\":{{\"kind\":\"module\",\"name\":\"m\"}},\"items\":[{}]}}",
            items.join(",")
        ),
    );
    // モジュール 17 個（上限 16）
    for i in 0..17 {
        write(&ws.join(format!("many_modules/m{i:02}.sigil")), "x");
    }
    // 空のスナップショット（モジュールが無い）
    std::fs::create_dir_all(ws.join("empty")).unwrap();
    let fake = verify_fake(&root);
    let (_s, port) = start(&ws, fake.to_str().unwrap(), None);

    let ok = verify(port, r#"{"dir":0,"snapshot":"ok"}"#);
    assert_eq!(ok.status, 200, "{}", ok.body);
    assert!(
        ok.body.contains("\"kind\":\"ContractVerification\",\"status\":\"Unverified\",\"reason\":{\"Some\":[\"静的証明器が無い\"]}"),
        "{}",
        ok.body
    );
    let v = verify(port, r#"{"dir":0,"snapshot":"vocab"}"#);
    assert_eq!(v.status, 200, "{}", v.body);
    for want in [
        "\"status\":\"Stale\"",
        "\"status\":\"CounterExample\"",
        "\"counter_example\":{\"Some\":[\"{ x: -1 }\"]}",
        "\"diagnostic\":{\"Some\":[0]}",
    ] {
        assert!(v.body.contains(want), "{want} が無い: {}", v.body);
    }
    // 語彙の外・形違いは黙って通さず 502
    for snap in [
        "badstatus",
        "baddiag",
        "badshape",
        "badkind",
        "badreason",
        "baddiagtype",
        "badline",
        "nochecks",
        "dupkind",
    ] {
        let r = verify(port, &format!("{{\"dir\":0,\"snapshot\":\"{snap}\"}}"));
        assert_eq!(r.status, 502, "{snap}: {}", r.body);
        assert!(r.body.contains("INVALID_SPEC_JSON"), "{snap}: {}", r.body);
    }
    // 上限
    let big = verify(port, r#"{"dir":0,"snapshot":"big"}"#);
    assert_eq!(big.status, 502, "{}", &big.body[..big.body.len().min(200)]);
    assert!(big.body.contains("VERIFICATION_TOO_LARGE"));
    let many = verify(port, r#"{"dir":0,"snapshot":"many"}"#);
    assert_eq!(many.status, 422, "{}", many.body);
    assert!(many.body.contains("TOO_MANY_ITEMS"));
    let mm = verify(port, r#"{"dir":0,"snapshot":"many_modules"}"#);
    assert_eq!(mm.status, 422, "{}", mm.body);
    assert!(mm.body.contains("TOO_MANY_MODULES"));
    // モジュールが無いスナップショットは、結果が無いことをそのまま返す
    let empty = verify(port, r#"{"dir":0,"snapshot":"empty"}"#);
    assert_eq!(empty.status, 200, "{}", empty.body);
    assert!(empty.body.contains("\"modules\":[]"), "{}", empty.body);
    // spec が失敗しても、検査の結果と診断は出す（items は空）
    flag(&fake, "failspec", true);
    let nospec = verify(port, r#"{"dir":0,"snapshot":"ok"}"#);
    assert_eq!(nospec.status, 200, "{}", nospec.body);
    assert!(nospec.body.contains("\"items\":[]"), "{}", nospec.body);
    flag(&fake, "failspec", false);
    // check の異常終了は 422、JSON でなければ 502
    flag(&fake, "checkcrash", true);
    let crash = verify(port, r#"{"dir":0,"snapshot":"ok"}"#);
    assert_eq!(crash.status, 422, "{}", crash.body);
    assert!(crash.body.contains("SPEC_FAILED"));
    flag(&fake, "checkcrash", false);
    flag(&fake, "badjson", true);
    let bj = verify(port, r#"{"dir":0,"snapshot":"ok"}"#);
    assert_eq!(bj.status, 502, "{}", bj.body);
    flag(&fake, "badjson", false);
    // 要求の形（400）と境界（403・404・405）
    for bad in [
        "{}",
        r#"{"dir":0}"#,
        r#"{"dir":"0","snapshot":"ok"}"#,
        r#"{"dir":0,"snapshot":1}"#,
        r#"{"dir":0,"snapshot":"ok","x":1}"#,
        "not json",
    ] {
        let r = verify(port, bad);
        assert_eq!(r.status, 400, "{bad}: {}", r.body);
    }
    for bad in [
        r#"{"dir":0,"snapshot":"../x"}"#,
        r#"{"dir":0,"snapshot":"/etc"}"#,
        r#"{"dir":0,"snapshot":""}"#,
        r#"{"dir":0,"snapshot":"ok/m.sigil"}"#,
        r#"{"dir":9,"snapshot":"ok"}"#,
        r#"{"dir":-1,"snapshot":"ok"}"#,
    ] {
        let r = verify(port, bad);
        assert_eq!(r.status, 403, "{bad}: {}", r.body);
    }
    assert_eq!(verify(port, r#"{"dir":0,"snapshot":"nope"}"#).status, 404);
    let post = request(
        port,
        "POST",
        &format!(
            "/api/verification?req={}",
            enc(r#"{"dir":0,"snapshot":"ok"}"#)
        ),
    );
    assert_eq!(post.status, 405);
    // スナップショットの中のリンクは辿らない
    std::os::unix::fs::symlink(ws.join("vocab"), ws.join("ok/link")).unwrap();
    let l = verify(port, r#"{"dir":0,"snapshot":"ok"}"#);
    assert!(
        l.status == 200 && !l.body.contains("link") && !l.body.contains("CounterExample"),
        "{} {}",
        l.status,
        l.body
    );
    let _ = std::fs::remove_dir_all(&root);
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
fn client_shows_the_same_verification_for_js_and_wasm() {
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
    write(&ws2.join("big/m.sigil"), "x");
    write(&ws2.join("big/m.sigil.check"), &huge_check());
    let fake = verify_fake(&root);

    let mut results = Vec::new();
    for emit in ["js", "wasm"] {
        let client = build_client(emit, &root.join(format!("dist_{emit}")));
        assert_eq!(client.join("app.wasm").exists(), emit == "wasm");
        let (_s1, p1) = start(&ws, SIGIL, Some(&client));
        let ok = run_driver(&script, p1, &["s1", "nope", "../x"]);
        let (_s2, p2) = start(&ws2, fake.to_str().unwrap(), Some(&client));
        let big = run_driver(&script, p2, &["big"]);
        results.push((ok, big));
    }
    let strip = |s: &str| {
        // 検査の時刻は実行ごとに違うので比べない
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
        // 検査前は「未実施」（成功・未検証と混同しない）
        assert!(out.contains("未実施（まだ検査していません）"), "{out}");
        // 状態とバッジ: 成功は契約の証明ではないと添え、契約検証は未検証（理由つき）で、証明済みは出ない
        assert!(
            out.contains("型検査（TypeCheck）: 成功（Passed。契約の証明ではない）"),
            "{out}"
        );
        assert!(
            out.contains("契約検証（ContractVerification）: 未検証（Unverified）（"),
            "{out}"
        );
        assert!(out.contains("型検査（TypeCheck）: 失敗（Failed）"), "{out}");
        assert!(
            out.contains("効果検査（EffectCheck）: 失敗（Failed）"),
            "{out}"
        );
        assert!(
            out.contains(
                "効果検査（EffectCheck）: 未検証（Unverified）（最初の誤りで検査が止まった"
            ),
            "{out}"
        );
        assert!(
            !out.contains("証明済み") && !out.contains("ContractVerification）: 成功"),
            "{out}"
        );
        // 診断と項目
        assert!(out.contains("診断 0: 行 "), "{out}");
        assert!(out.contains("（項目 broken）"), "{out}");
        assert!(out.contains("項目 fn broken 診断 1 件"), "{out}");
        assert!(out.contains("項目 fn first 診断 0 件"), "{out}");
        // 要約と、検査の単位の注記
        assert!(
            out.contains("モジュール 3 / 失敗 2 / 契約検証 未検証 3"),
            "{out}"
        );
        assert!(out.contains("検査の単位はモジュールです"), "{out}");
        // 検査中に入力を変えると、届いた結果は陳腐化と表示される（現在の入力と合わない結果を現在の結果にしない）
        assert!(
            out.contains("\"during\":{\"status\":\"ok\",\"summary\":\"[陳腐化] モジュール 3"),
            "{out}"
        );
        // 入力を変えると前回の結果は陳腐化
        assert!(out.contains("[陳腐化] モジュール 3"), "{out}");
        assert!(
            out.contains("[陳腐化: 入力が変わったため前回の結果]"),
            "{out}"
        );
        // 失敗は黙らず表示する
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
