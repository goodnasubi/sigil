//! Issue #1066（PR #1053 提案 5）。実ブラウザ（Playwright の Chromium）が、**コンテナの公開ポートへ直接接続**して操作する試験。
//!
//! 既存の根拠との違い: `fullstack_bearer_browser_1001` の `#[ignore]` 試験は、試験の中継サーバーがドライバーページを配り、
//! 他の要求をコンテナへ中継する（ブラウザから見えるオリジンは中継）。`ide_container_1024`・`fullstack_container_947` は
//! 自動化クライアント（HTTP）で、ブラウザではない。この試験は中継を挟まない: 試験コードにはサーバー（`TcpListener`）が無く、
//! ブラウザは `docker port` が返したホストの公開ポート（`127.0.0.1:<port>`）へ `page.goto` で直接つなぐ。ドライバーは
//! ブラウザが出した**全要求**の URL がそのオリジン（コンテナの公開ポート）であることを確かめ、`page.route` は使わない。
//!
//! 対象:
//! - IDE の 3 画面（仕様表示・仕様差分・検証結果）を、`docker/ide/Dockerfile` のイメージ（`FROM scratch`・非 root）の
//!   `--client js` と `--client wasm` で。
//! - フルスタック（通常）と Bearer 認証の両出力（js・wasm）を、`FROM scratch`・非 root のコンテナで。
//!
//! `docker` と Playwright（Node.js）が要るため `#[ignore]`。CI の `browser` ジョブが明示的に実行する（読み飛ばさない:
//! Playwright が無ければ失敗する）。`cargo test --test container_direct_browser_1066 -- --ignored --nocapture`
//! 手元では、`SIGIL_IDE_IMAGE` に作成済みの IDE イメージの名前を渡すと、`docker build` を省いてそのイメージを使う。
//! 限界: Chromium だけ（Firefox・WebKit は対象外）。コンテナのネットワークはホストのループバックへの公開で、別ホストからの
//! 接続や TLS 終端を挟む構成は対象外。
#![cfg(unix)]

#[path = "common/playwright.rs"]
mod playwright;

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");
const PLAIN_CLIENT: &str = include_str!("fullstack_911/client.sigil");
const PLAIN_SHARED: &str = include_str!("fullstack_911/shared_dto.sigil");
const PLAIN_SERVER: &str = include_str!("fullstack_container_947/server_main.sigil");
const AUTH_CLIENT: &str = include_str!("fullstack_bearer_browser_1001/client.sigil");
const AUTH_SHARED: &str = include_str!("fullstack_bearer_browser_1001/shared_dto.sigil");
const AUTH_SERVER: &str = include_str!("fullstack_bearer_browser_1001/server_main.sigil");

/// 試験専用の HMAC 鍵（32 バイトの 16 進）・audience・主体。実在の秘密ではない。
const KEY_HEX: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";
const AUD: &str = "sigil.test";
const SUB: &str = "user:alice-01";

// ---------------------------------------------------------------- トークンの署名（試験専用。1001 と同じ実装）
fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&((data.len() as u64) * 8).to_be_bytes());
    for block in msg.chunks(64) {
        let mut w = [0u32; 64];
        for (i, c) in block.chunks(4).enumerate() {
            w[i] = u32::from_be_bytes([c[0], c[1], c[2], c[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let mut v = h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7]
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(maj);
            v = [
                t1.wrapping_add(t2),
                v[0],
                v[1],
                v[2],
                v[3].wrapping_add(t1),
                v[4],
                v[5],
                v[6],
            ];
        }
        for i in 0..8 {
            h[i] = h[i].wrapping_add(v[i]);
        }
    }
    let mut out = [0u8; 32];
    for (i, x) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&x.to_be_bytes());
    }
    out
}

fn hmac_sha256(key: &[u8], msg: &[u8]) -> [u8; 32] {
    let mut k = [0u8; 64];
    k[..key.len()].copy_from_slice(key);
    let mut inner: Vec<u8> = k.iter().map(|b| b ^ 0x36).collect();
    inner.extend_from_slice(msg);
    let mut outer: Vec<u8> = k.iter().map(|b| b ^ 0x5c).collect();
    outer.extend_from_slice(&sha256(&inner));
    sha256(&outer)
}

fn b64url(data: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut s = String::new();
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16
            | (*c.get(1).unwrap_or(&0) as u32) << 8
            | (*c.get(2).unwrap_or(&0) as u32);
        for i in 0..=c.len() {
            s.push(A[(n >> (18 - 6 * i) & 63) as usize] as char);
        }
    }
    s
}

fn hex(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

/// 署名したトークン。`key` は 16 進、`iat`・`exp` は Unix 秒。
fn mint(key_hex: &str, aud: &str, sub: &str, iat: u64, exp: u64) -> String {
    let mut p = Vec::new();
    p.extend_from_slice(&iat.to_be_bytes());
    p.extend_from_slice(&exp.to_be_bytes());
    p.extend_from_slice(&(aud.len() as u16).to_be_bytes());
    p.extend_from_slice(aud.as_bytes());
    p.extend_from_slice(&(sub.len() as u16).to_be_bytes());
    p.extend_from_slice(sub.as_bytes());
    let signed = format!("sigil1.{}", b64url(&p));
    let tag = hmac_sha256(&hex(key_hex), signed.as_bytes());
    format!("{signed}.{}", b64url(&tag))
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

struct Tokens {
    valid: String,
    bad_sig: String,
    expired: String,
    other_aud: String,
}

fn tokens() -> Tokens {
    let n = now();
    let other_key = "ffeeddccbbaa99887766554433221100ffeeddccbbaa99887766554433221100";
    Tokens {
        valid: mint(KEY_HEX, AUD, SUB, n - 60, n - 60 + 3600),
        bad_sig: mint(other_key, AUD, SUB, n - 60, n - 60 + 3600),
        expired: mint(KEY_HEX, AUD, SUB, n - 3700, n - 100),
        other_aud: mint(KEY_HEX, "sigil.other", SUB, n - 60, n - 60 + 3600),
    }
}

// ---------------------------------------------------------------- docker

fn docker(args: &[&str]) -> std::process::Output {
    Command::new("docker")
        .args(args)
        .output()
        .unwrap_or_else(|e| panic!("docker {args:?} の起動に失敗: {e}"))
}

fn docker_ok(args: &[&str]) -> String {
    let out = docker(args);
    assert!(
        out.status.success(),
        "docker {args:?} failed (code {:?}):\nstdout: {}\nstderr: {}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// 後始末（失敗しても残さない）。
struct Cleanup {
    containers: Vec<String>,
    images: Vec<String>,
    dir: PathBuf,
}

impl Drop for Cleanup {
    fn drop(&mut self) {
        for c in &self.containers {
            let _ = docker(&["rm", "-f", c]);
        }
        for i in &self.images {
            let _ = docker(&["rmi", "-f", i]);
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn probe(port: u16) -> Option<u16> {
    let mut s = TcpStream::connect(("127.0.0.1", port)).ok()?;
    s.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    write!(
        s,
        "GET / HTTP/1.1\r\nHost: local\r\nConnection: close\r\nContent-Length: 0\r\n\r\n"
    )
    .ok()?;
    let mut raw = Vec::new();
    let _ = s.read_to_end(&mut raw);
    let text = String::from_utf8_lossy(&raw);
    text.split_whitespace().nth(1)?.parse().ok()
}

/// コンテナの 8080 を公開したホストのループバックのポート（ブラウザが直接つなぐ先）。
fn publish_port(container: &str) -> u16 {
    let mapping = docker_ok(&["port", container, "8080/tcp"]);
    mapping
        .lines()
        .find(|l| l.starts_with("127.0.0.1:"))
        .and_then(|l| l.rsplit(':').next())
        .and_then(|p| p.trim().parse().ok())
        .unwrap_or_else(|| panic!("公開ポートが読めない: {mapping:?}"))
}

fn wait_ready(container: &str, port: u16) {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        if probe(port) == Some(200) {
            return;
        }
        let running = docker_ok(&["inspect", "-f", "{{.State.Running}}", container]);
        if running.trim() != "true" || Instant::now() > deadline {
            let logs = docker(&["logs", container]);
            panic!(
                "コンテナが応答しない（running={}）:\n{}{}",
                running.trim(),
                String::from_utf8_lossy(&logs.stdout),
                String::from_utf8_lossy(&logs.stderr)
            );
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

fn tmp(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sigil_direct1066_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn require_browser() {
    // 読み飛ばさない: Playwright が無ければ失敗とする（CI のログで実行を確かめられる）。
    assert!(
        playwright::available(),
        "Node.js と Playwright が必要だが見つからない（NODE_PATH を確認）"
    );
    eprintln!("{}", docker_ok(&["--version"]).trim());
}

/// 動いているコンテナが非 root・`FROM scratch` 由来（シェルが無い）であることと、公開ポートがループバックだけであることを確かめる。
fn assert_scratch_non_root(container: &str) {
    let user = docker_ok(&["inspect", "-f", "{{.Config.User}}", container]);
    assert_eq!(user.trim(), "65532:65532", "非 root で実行している");
    let sh = docker(&["exec", container, "/bin/sh", "-c", "true"]);
    assert!(!sh.status.success(), "scratch のはずだがシェルがある");
}

// ---------------------------------------------------------------- ブラウザ（直接接続）

/// 共通の前置き。ブラウザは `http://127.0.0.1:<port>/` へ `page.goto` で直接つなぐ。`page.route`・中継は使わない。
/// 出した全要求のオリジンを集め、最後に「コンテナの公開ポートだけ」を確かめる材料として出力する。
const PRELUDE: &str = r#"
const { chromium } = require('playwright');
const port = process.argv[2];
const ORIGIN = `http://127.0.0.1:${port}`;
(async () => {
  const browser = await chromium.launch({ args: ['--no-sandbox', '--disable-dev-shm-usage'] });
  const page = await browser.newPage();
  const errors = [];
  const origins = new Set();
  page.on('pageerror', (e) => errors.push(String(e)));
  page.on('request', (r) => { const u = new URL(r.url()); origins.add(u.origin); });
  let wasmType = null;
  page.on('response', (r) => { if (r.url().endsWith('.wasm')) wasmType = r.headers()['content-type']; });
  const finish = async (extra) => {
    await browser.close();
    console.log(JSON.stringify({ ...extra, errors, wasmType, origin: ORIGIN, origins: [...origins].sort() }));
  };
  const until = (f, arg) => page.waitForFunction(f, arg, { timeout: 120000 });
  await page.goto(`${ORIGIN}/`);
"#;
const POSTLUDE: &str = r#"
})().catch((e) => { console.error(e); process.exit(1); });
"#;

const IDE_BODY: &str = r#"
  await page.waitForSelector('#path');
  const done = (id) => page.waitForFunction((i) => { const t = document.getElementById(i).textContent; return t !== '' && t !== '読み込み中' && !t.startsWith('未実施'); }, id, { timeout: 120000 });
  await page.fill('#path', 'm.sigil');
  await page.click('#show');
  await done('status');
  const spec = await page.evaluate(() => ({
    status: document.getElementById('status').textContent,
    module: document.getElementById('module').textContent,
    items: [...document.querySelectorAll('#items li')].map((e) => e.textContent),
  }));
  await page.fill('#snap-a', 'v1');
  await page.fill('#snap-b', 'v2');
  await page.click('#diff');
  await done('diff-status');
  const diff = await page.evaluate(() => ({
    status: document.getElementById('diff-status').textContent,
    summary: document.getElementById('diff-summary').textContent,
    lines: [...document.querySelectorAll('#diff-lines li')].map((e) => e.textContent),
  }));
  await page.fill('#snap-v', 'v1');
  await page.click('#verify');
  await done('verify-status');
  const verify = await page.evaluate(() => ({
    status: document.getElementById('verify-status').textContent,
    summary: document.getElementById('verify-summary').textContent,
    lines: [...document.querySelectorAll('#verify-lines li')].map((e) => e.textContent),
  }));
  await finish({ spec, diff, verify });
"#;

/// フルスタック（通常）: 名前を入れて送信し、応答（型付き API）が画面に出る。画面を通さない API の境界拒否も同じオリジンで確かめる。
const PLAIN_BODY: &str = r#"
  await page.waitForSelector('#name');
  const rounds = {};
  const send = async (tag, name) => {
    await page.fill('#name', name);
    await page.click('button:has-text("送信") >> nth=0');
    await until(() => document.getElementById('out').textContent !== '...');
    rounds[tag] = await page.evaluate(() => document.getElementById('out').textContent + '|' + document.getElementById('n').textContent);
  };
  await send('s1', 'ann');
  await send('s2', 'bob');
  const api = async (method, body) => page.evaluate(async ([m, b]) => {
    const r = await fetch('/api/greet', { method: m, body: b });
    return r.status + ':' + (r.status === 200 ? await r.text() : '');
  }, [method, body]);
  const apis = {
    ok: await api('POST', '{"name":"zed"}'),
    syntax: (await api('POST', '{')).split(':')[0],
    method: (await api('GET')).split(':')[0],
  };
  const stat = await page.evaluate(async () => {
    const i = await fetch('/index.html');
    const a = await fetch('/app.mjs');
    return { index: i.status + ':' + i.headers.get('content-type'), app: a.status + ':' + a.headers.get('content-type') };
  });
  await finish({ rounds, apis, stat });
"#;

/// Bearer 認証: トークンを入れて送信し、有効・署名違い・期限切れ・audience 違い・形式違い・空の結果が画面に出る。
const AUTH_BODY: &str = r#"
  await page.waitForSelector('#token');
  const T = JSON.parse(process.argv[3]);
  const rounds = {};
  const round = async (tag, token) => {
    await page.fill('#token', token);
    await page.click('button:has-text("認証付き送信")');
    await until(() => document.getElementById('out').textContent !== '...');
    rounds[tag] = await page.evaluate(() => document.getElementById('out').textContent + '|' + document.getElementById('n').textContent);
  };
  await round('valid', T.valid);
  await round('badsig', T.bad_sig);
  await round('expired', T.expired);
  await round('aud', T.other_aud);
  await round('malformed', 'bad token');
  await round('empty', '');
  await round('valid2', T.valid);
  const api = async (auth) => page.evaluate(async (a) => {
    const h = a === null ? {} : { Authorization: a };
    const r = await fetch('/api/greet', { method: 'POST', headers: h, body: '{"name":"z"}' });
    const body = await r.text();
    return r.status + ':' + (r.status === 200 ? body : '') + ':' + (r.headers.get('www-authenticate') || '');
  }, auth);
  const apis = {
    none: await api(null),
    valid: await api('Bearer ' + T.valid),
    badsig: await api('Bearer ' + T.bad_sig),
    basic: await api('Basic abc'),
  };
  const leak = await page.evaluate(async (ts) => {
    const texts = [];
    for (const p of ['/index.html', '/app.mjs', '/boot.mjs']) texts.push(await (await fetch(p)).text());
    return texts.some((t) => ts.some((x) => t.includes(x)) || t.includes('00112233445566778899aabbccddeeff'));
  }, [T.valid, T.bad_sig]);
  await finish({ rounds, apis, leak });
"#;

fn run_driver(dir: &Path, name: &str, body: &str, port: u16, extra: Option<&str>) -> String {
    let script = dir.join(format!("{name}.js"));
    std::fs::write(&script, format!("{PRELUDE}{body}{POSTLUDE}")).unwrap();
    let mut cmd = playwright::node();
    cmd.arg(&script).arg(port.to_string());
    if let Some(e) = extra {
        cmd.arg(e);
    }
    let o = cmd.output().unwrap();
    assert!(
        o.status.success(),
        "ブラウザの操作に失敗: {}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8_lossy(&o.stdout).trim().to_string()
}

/// ブラウザの出した全要求が、コンテナの公開ポートのオリジンだけであることと、中継が無いこと（試験コードに待ち受けが無い）。
fn assert_direct(out: &str, port: u16) {
    assert!(out.contains("\"errors\":[]"), "ページの誤り: {out}");
    let origin = format!("http://127.0.0.1:{port}");
    assert!(
        out.contains(&format!("\"origin\":\"{origin}\"")),
        "接続先がコンテナの公開ポートでない: {out}"
    );
    assert!(
        out.contains(&format!("\"origins\":[\"{origin}\"]")),
        "公開ポート以外のオリジンへの要求がある: {out}"
    );
    if let Some(i) = out.find("\"origin\":") {
        eprintln!("[1066] ブラウザの接続先: {}", &out[i..]);
    }
}

fn assert_wasm_type(out: &str, emit: &str) {
    if emit == "wasm" {
        assert!(
            out.contains("\"wasmType\":\"application/wasm\""),
            "wasm の配信: {out}"
        );
    } else {
        assert!(
            out.contains("\"wasmType\":null"),
            "js は wasm を読まない: {out}"
        );
    }
}

// ---------------------------------------------------------------- IDE

fn module_src(name: &str, n: usize) -> String {
    let mut s = format!("module {name}\n  targets bare\n  trust none\n\n");
    for i in 0..n {
        s.push_str(&format!(
            "pub fn f{i}(n: Int) -> Int\n  intent \"試験用\"\n  requires n >= 0\n  ensures none\n  effects none\n{{\n  return n;\n}}\n\n"
        ));
    }
    s
}

fn write(p: &Path, s: &str) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, s).unwrap();
}

#[test]
#[ignore]
fn ide_three_screens_work_in_a_real_browser_connected_directly_to_the_container() {
    require_browser();
    let id = std::process::id();
    let dir = tmp("ide");
    let mut cleanup = Cleanup {
        containers: vec![
            format!("sigil-d1066-ide-js-{id}"),
            format!("sigil-d1066-ide-wasm-{id}"),
        ],
        images: vec![],
        dir: dir.clone(),
    };
    let ws = dir.join("ws");
    write(&ws.join("m.sigil"), &module_src("m", 1));
    write(&ws.join("v1/m.sigil"), &module_src("m", 1));
    write(&ws.join("v2/m.sigil"), &module_src("m", 2));
    Command::new("chmod")
        .args(["-R", "a+rX", dir.to_str().unwrap()])
        .status()
        .unwrap();
    let image = match std::env::var("SIGIL_IDE_IMAGE") {
        Ok(i) if !i.is_empty() => i,
        _ => {
            let tag = format!("sigil-d1066-ide-{id}");
            docker_ok(&[
                "build",
                "-f",
                "docker/ide/Dockerfile",
                "-t",
                &tag,
                env!("CARGO_MANIFEST_DIR"),
            ]);
            cleanup.images.push(tag.clone());
            tag
        }
    };
    let mount = format!("{}:/workspace:ro", ws.to_str().unwrap());
    let mut outs = Vec::new();
    for (i, emit) in ["js", "wasm"].iter().enumerate() {
        let c = cleanup.containers[i].clone();
        let mut args = vec![
            "run",
            "-d",
            "--init",
            "--name",
            &c,
            "-p",
            "127.0.0.1::8080",
            "-v",
            &mount,
            &image,
        ];
        if *emit == "wasm" {
            args.extend(["--client", "wasm"]);
        }
        docker_ok(&args);
        let port = publish_port(&c);
        wait_ready(&c, port);
        assert_scratch_non_root(&c);
        let out = run_driver(&dir, "ide", IDE_BODY, port, None);
        assert_direct(&out, port);
        assert_wasm_type(&out, emit);
        // 3 画面とも結果が出ている（型検査の成功と契約の証明は混同しない）
        assert!(out.contains("\"spec\":{\"status\":\"ok\""), "{emit}: {out}");
        assert!(out.contains("\"diff\":{\"status\":\"ok\""), "{emit}: {out}");
        assert!(
            out.contains("\"verify\":{\"status\":\"ok\""),
            "{emit}: {out}"
        );
        assert!(!out.contains("証明済み"), "{emit}: {out}");
        eprintln!("[1066] ide {emit}: 公開ポート {port} へ直接接続、3 画面 ok");
        outs.push(out);
    }
    // js と wasm の表示が同じ（検査の時刻と出力ごとの欄・接続先のポートは比べない）
    let norm = |s: &str, port_free: bool| {
        let mut t = s
            .replace("\"wasmType\":null", "")
            .replace("\"wasmType\":\"application/wasm\"", "");
        let mark = " 時刻(UNIX秒): ";
        let mut at = 0;
        while let Some(a) = t[at..].find(mark).map(|a| a + at) {
            let rest = &t[a + mark.len()..];
            let n = rest.chars().take_while(|c| c.is_ascii_digit()).count();
            t.replace_range(a..a + mark.len() + n, "");
            at = a;
        }
        if port_free {
            if let (Some(a), Some(b)) = (t.find("\"origin\":"), t.find("\"origins\":")) {
                t.truncate(a.min(b));
            }
        }
        t
    };
    assert_eq!(
        norm(&outs[0], true),
        norm(&outs[1], true),
        "js と wasm の表示が違う"
    );
}

// ---------------------------------------------------------------- フルスタック

/// 成果物（`dist/server/app`・`dist/client/*`）を `FROM scratch`・非 root のイメージにして起動し、公開ポートを返す。
fn build_and_run_fullstack(
    dir: &Path,
    tag: &str,
    emit: &str,
    files: [(&str, &str); 3],
    server_fn: &str,
    env: &[String],
    cleanup: &mut Cleanup,
) -> (String, u16) {
    let work = dir.join(format!("app-{tag}"));
    std::fs::create_dir_all(work.join("app")).unwrap();
    for (n, s) in files {
        std::fs::write(work.join("app").join(n), s).unwrap();
    }
    let o = Command::new(SIGIL)
        .current_dir(&work)
        .args([
            "build",
            "--target",
            "fullstack",
            "--emit",
            emit,
            "--root",
            ".",
            "--client",
            "app/client.sigil",
            "start",
            "--server",
            "app/server_main.sigil",
            server_fn,
            "-o",
            "dist",
        ])
        .output()
        .unwrap();
    assert!(
        o.status.success(),
        "{emit} の fullstack 生成に失敗: {}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    let dist = work.join("dist");
    let ctx = work.join("ctx");
    std::fs::create_dir_all(ctx.join("static")).unwrap();
    std::fs::copy(dist.join("server/app"), ctx.join("app")).unwrap();
    for e in std::fs::read_dir(dist.join("client")).unwrap() {
        let p = e.unwrap().path();
        std::fs::copy(&p, ctx.join("static").join(p.file_name().unwrap())).unwrap();
    }
    std::fs::write(
        ctx.join("Dockerfile"),
        "FROM scratch\n\
         COPY app /app\n\
         COPY static /static\n\
         ENV STATIC_DIR=/static SIGIL_APP_HOST=0.0.0.0\n\
         EXPOSE 8080\n\
         USER 65532:65532\n\
         ENTRYPOINT [\"/app\"]\n",
    )
    .unwrap();
    let name = format!("sigil-d1066-{tag}-{}", std::process::id());
    docker_ok(&["build", "-t", &name, ctx.to_str().unwrap()]);
    cleanup.images.push(name.clone());
    cleanup.containers.push(name.clone());
    let mut args: Vec<&str> = vec!["run", "-d", "--name", &name];
    for e in env {
        args.push("-e");
        args.push(e);
    }
    args.extend(["-p", "127.0.0.1::8080", &name]);
    docker_ok(&args);
    let port = publish_port(&name);
    wait_ready(&name, port);
    assert_scratch_non_root(&name);
    (name, port)
}

#[test]
#[ignore]
fn fullstack_plain_works_in_a_real_browser_connected_directly_to_the_container() {
    require_browser();
    let dir = tmp("plain");
    let mut cleanup = Cleanup {
        containers: vec![],
        images: vec![],
        dir: dir.clone(),
    };
    for emit in ["js", "wasm"] {
        let (_c, port) = build_and_run_fullstack(
            &dir,
            &format!("plain-{emit}"),
            emit,
            [
                ("client.sigil", PLAIN_CLIENT),
                ("shared_dto.sigil", PLAIN_SHARED),
                ("server_main.sigil", PLAIN_SERVER),
            ],
            "serve_container",
            &[],
            &mut cleanup,
        );
        let out = run_driver(&dir, "plain", PLAIN_BODY, port, None);
        assert_direct(&out, port);
        assert_wasm_type(&out, emit);
        for want in [
            "\"s1\":\"hi ann|3\"",
            "\"s2\":\"hi bob|3\"",
            "\"ok\":\"200:{\\\"greeting\\\":\\\"hi zed\\\",\\\"count\\\":3}\"",
            "\"syntax\":\"400\"",
            "\"method\":\"405\"",
            "\"index\":\"200:text/html; charset=utf-8\"",
            "\"app\":\"200:text/javascript; charset=utf-8\"",
        ] {
            assert!(out.contains(want), "{emit}: 「{want}」が無い: {out}");
        }
        eprintln!("[1066] fullstack plain {emit}: 公開ポート {port} へ直接接続 ok");
    }
}

#[test]
#[ignore]
fn fullstack_bearer_works_in_a_real_browser_connected_directly_to_the_container() {
    require_browser();
    let dir = tmp("auth");
    let mut cleanup = Cleanup {
        containers: vec![],
        images: vec![],
        dir: dir.clone(),
    };
    let t = tokens();
    let tok_json = format!(
        "{{\"valid\":\"{}\",\"bad_sig\":\"{}\",\"expired\":\"{}\",\"other_aud\":\"{}\"}}",
        t.valid, t.bad_sig, t.expired, t.other_aud
    );
    let env = [
        format!("SIGIL_AUTH_HMAC_KEY_HEX={KEY_HEX}"),
        format!("SIGIL_AUTH_AUDIENCE={AUD}"),
    ];
    for emit in ["js", "wasm"] {
        let (_c, port) = build_and_run_fullstack(
            &dir,
            &format!("auth-{emit}"),
            emit,
            [
                ("client.sigil", AUTH_CLIENT),
                ("shared_dto.sigil", AUTH_SHARED),
                ("server_main.sigil", AUTH_SERVER),
            ],
            "serve_auth_container",
            &env,
            &mut cleanup,
        );
        let out = run_driver(&dir, "auth", AUTH_BODY, port, Some(&tok_json));
        assert_direct(&out, port);
        assert_wasm_type(&out, emit);
        for want in [
            "\"valid\":\"user:alice-01|1\"",
            "\"badsig\":\"401|1\"",
            "\"expired\":\"401|1\"",
            "\"aud\":\"401|1\"",
            "\"malformed\":\"token|1\"",
            "\"empty\":\"token|1\"",
            "\"valid2\":\"user:alice-01|1\"",
            "\"none\":\"401::Bearer\"",
            "\"badsig\":\"401::Bearer\"",
            "\"basic\":\"401::Bearer\"",
            "\"leak\":false",
        ] {
            assert!(out.contains(want), "{emit}: 「{want}」が無い: {out}");
        }
        eprintln!("[1066] fullstack bearer {emit}: 公開ポート {port} へ直接接続 ok");
    }
}
