//! Issue #1001（P2-3 後続、ADR 0041 決定 7・ADR 0085 客観条件 4）: Bearer 認証経路（`client.fetch_auth`）の実ブラウザ操作と、
//! コンテナ内で起動したフルスタック成果物の実ブラウザ確認（Chromium／Firefox／WebKit、JS 出力と Wasm 出力の同一操作比較）。
//!
//! 同じソース（`tests/fullstack_bearer_browser_1001/`）から `sigil build --target fullstack --emit js` と `--emit wasm` を作り、
//! 認証つきの経路（`server.handle_auth`）と静的配信を持つサーバーを (1) ホストのネイティブ、(2) P1 コンテナ（`FROM scratch`、
//! 非 root 65532:65532、`docker run -e` で鍵と audience を渡す）で起動する。実ブラウザは、この試験が立てる小さな HTTP サーバー
//! （1 つのオリジン）の `driver.html` を開き、同じオリジンの `/index.html`（sigil のサーバーが配る生成物。`boot.mjs` が実際に
//! `mount` する）を iframe に開いて、トークン入力→送信ボタン→`client.fetch_auth`→サーバーの検証→`update`→画面更新を実行する。
//! `driver.html` 以外の要求は、`Authorization` 行を含めてそのままサーバー（ホスト／コンテナ）へ中継し、応答は sigil のサーバーのもの。
//!
//! 見ること（画面の表示テキストと HTTP の結果）: 正しいトークンは認証を通り主体名が画面に出る。署名の違うトークン・期限切れ・
//! audience 違いは 401 が画面に `401` と出る（詳細を出さない）。`b64token` に載せられない文字や空は通信前に `InvalidToken`
//! （画面は `token`）。トークンなし・不正は直接の要求でも 401 と `WWW-Authenticate: Bearer`、静的配信は認証なしで 200。
//!
//! 試験用の値: HMAC 鍵・audience・主体は試験専用の固定値（実在の秘密ではない）。トークンは試験が実行時に署名して作り、
//! ブラウザへはドライバーページ（試験の中継サーバーが配る）で渡す。sigil の生成物（`index.html`・`boot.mjs`・`app.mjs`）には
//! 鍵もトークンも入らない（入力欄から受け取る。ADR 0038 決定 4: 署名鍵をブラウザへ渡さない）。
//!
//! 限界: 中継を挟むため、ブラウザから見えるオリジンは試験の中継サーバーで、コンテナの公開ポートへ直接つながない
//! （ブラウザに操作を渡す手段が、ページを開いて結果を POST させる方式のため）。静的配信・型付き API・認証の応答はすべてコンテナ内の
//! サーバーのものを中継したもの。ブラウザとサーバーの間の接続（keep-alive 等）は直結と違う。Node.js の成功はブラウザ対応の根拠にしない。
//! ブラウザの発見・起動・必須指定は `tests/fullstack_browser_949.rs` と同じ（`SIGIL_BROWSER_CHROMIUM`／`SIGIL_BROWSER_FIREFOX`／
//! `SIGIL_BROWSER_WEBKIT`、`SIGIL_REQUIRE_BROWSERS`）。実測した版は `--nocapture` の User-Agent に記録する。
//! コンテナ内の試験は docker が要るため `#[ignore]`（CI の `browser` ジョブが `-- --ignored` で明示実行する）。
#![allow(clippy::type_complexity)]

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");
const CLIENT: &str = include_str!("fullstack_bearer_browser_1001/client.sigil");
const SHARED: &str = include_str!("fullstack_bearer_browser_1001/shared_dto.sigil");
const SERVER: &str = include_str!("fullstack_bearer_browser_1001/server_main.sigil");

/// 試験専用の HMAC 鍵（32 バイトの 16 進）・audience・主体。実在の秘密ではない。
const KEY_HEX: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";
const AUD: &str = "sigil.test";
const SUB: &str = "user:alice-01";

// ---------------------------------------------------------------- トークンの署名（試験専用）
// ADR 0037 決定 1: `sigil1.<payload>.<tag>`。payload は iat・exp（各 8 バイト大端）・audience・主体（各 2 バイトの長さ付き）。
// 署名は HMAC-SHA256（鍵は 32 バイトを直接使う）、対象は `sigil1.<payload の base64url>`。外部クレートは使わない。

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

#[test]
fn token_signing_matches_the_published_fixed_vector() {
    // `tests/data/bearer_507.tsv` の独立に計算した固定ベクタ（鍵 000102…1f、audience sigil.api、主体 user:alice-01、
    // iat 1700000000、exp 1700003600）と一致する。署名の実装の取り違えで、サーバーが拒否する理由を見誤らないための確認。
    let key = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";
    assert_eq!(
        mint(key, "sigil.api", "user:alice-01", 1_700_000_000, 1_700_003_600),
        "sigil1.AAAAAGVT8QAAAAAAZVP_EAAJc2lnaWwuYXBpAA11c2VyOmFsaWNlLTAx.3riSYYpaTap_2allc3wt95bExsPxSXd68Yoa1ReIVoc"
    );
}

/// 試験が使うトークン（有効・署名違い・期限切れ・audience 違い）。
struct Tokens {
    valid: String,
    bad_sig: String,
    expired: String,
    other_aud: String,
}

fn tokens() -> Tokens {
    let n = now();
    let valid = mint(KEY_HEX, AUD, SUB, n - 60, n - 60 + 3600);
    // 別の鍵で署名した、形式の正しいトークン（署名が合わない）。
    let other_key = "ffeeddccbbaa99887766554433221100ffeeddccbbaa99887766554433221100";
    Tokens {
        bad_sig: mint(other_key, AUD, SUB, n - 60, n - 60 + 3600),
        expired: mint(KEY_HEX, AUD, SUB, n - 3700, n - 100),
        other_aud: mint(KEY_HEX, "sigil.other", SUB, n - 60, n - 60 + 3600),
        valid,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Chromium,
    Firefox,
    WebKit,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Kind::Chromium => "chromium",
            Kind::Firefox => "firefox",
            Kind::WebKit => "webkit",
        }
    }
    fn env_var(self) -> &'static str {
        match self {
            Kind::Chromium => "SIGIL_BROWSER_CHROMIUM",
            Kind::Firefox => "SIGIL_BROWSER_FIREFOX",
            Kind::WebKit => "SIGIL_BROWSER_WEBKIT",
        }
    }
}

struct Browser {
    kind: Kind,
    cmd: Vec<String>,
}

fn in_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|d| d.join(name))
        .find(|p| p.is_file())
}

/// Playwright のキャッシュから一番新しい版の実行ファイルを取り出す。
fn playwright_cache(kind: Kind) -> Option<Vec<String>> {
    let home = std::env::var_os("HOME")?;
    let root = PathBuf::from(home).join(".cache/ms-playwright");
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(&root)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .collect();
    dirs.sort();
    let find = |prefix: &str, rel: &str| -> Option<PathBuf> {
        dirs.iter()
            .rev()
            .filter(|d| {
                d.file_name()
                    .map(|n| n.to_string_lossy().starts_with(prefix))
                    .unwrap_or(false)
            })
            .map(|d| d.join(rel))
            .find(|p| p.is_file())
    };
    match kind {
        Kind::Chromium => find(
            "chromium_headless_shell-",
            "chrome-headless-shell-linux64/chrome-headless-shell",
        )
        .or_else(|| find("chromium-", "chrome-linux64/chrome"))
        .map(|p| vec![p.to_string_lossy().into_owned()]),
        Kind::Firefox => {
            find("firefox-", "firefox/firefox").map(|p| vec![p.to_string_lossy().into_owned()])
        }
        Kind::WebKit => find("webkit-", "pw_run.sh")
            .map(|p| vec![p.to_string_lossy().into_owned(), "--headless".into()]),
    }
}

fn discover(kind: Kind) -> Option<Browser> {
    if let Ok(v) = std::env::var(kind.env_var()) {
        let cmd: Vec<String> = v.split_whitespace().map(|s| s.to_string()).collect();
        if !cmd.is_empty() {
            return Some(Browser { kind, cmd });
        }
    }
    // CI の全量 test ジョブ等で、明示指定なしにランナー標準のブラウザを
    // 起動しない。CI で実ブラウザを回すのは browser ジョブ（明示指定＋必須指定）。
    if std::env::var_os("CI").is_some() && std::env::var_os("SIGIL_REQUIRE_BROWSERS").is_none() {
        return None;
    }
    if let Some(cmd) = playwright_cache(kind) {
        return Some(Browser { kind, cmd });
    }
    let names: &[&str] = match kind {
        Kind::Chromium => &[
            "google-chrome",
            "google-chrome-stable",
            "chromium",
            "chromium-browser",
            "chrome",
        ],
        Kind::Firefox => &["firefox"],
        Kind::WebKit => &["MiniBrowser"],
    };
    names.iter().find_map(|n| in_path(n)).map(|p| Browser {
        kind,
        cmd: vec![p.to_string_lossy().into_owned()],
    })
}

/// ブラウザ向けの小さな HTTP サーバー（127.0.0.1 のみ）。`own` のファイル（試験ページ）と `POST /result`（結果の受け取り）だけを
/// 自分で答え、それ以外の要求はすべて `upstream`（`sigil build --target fullstack` が作ったサーバー）へそのまま中継して、応答を
/// そのまま返す。ブラウザから見えるオリジンは 1 つ（このサーバー）で、静的配信と型付き API の応答はどちらも sigil のサーバーのもの。
fn serve(
    own: HashMap<String, (String, Vec<u8>)>,
    upstream: u16,
) -> (u16, Arc<Mutex<Option<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let result: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let own = Arc::new(own);
    let slot = result.clone();
    std::thread::spawn(move || {
        listener.set_nonblocking(true).unwrap();
        let deadline = Instant::now() + Duration::from_secs(180);
        while Instant::now() < deadline && slot.lock().unwrap().is_none() {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    let own = own.clone();
                    let slot = slot.clone();
                    std::thread::spawn(move || {
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
                        let mut buf = Vec::new();
                        let mut chunk = [0u8; 8192];
                        let header_end = loop {
                            match stream.read(&mut chunk) {
                                Ok(0) => return,
                                Ok(n) => {
                                    buf.extend_from_slice(&chunk[..n]);
                                    if let Some(p) =
                                        buf.windows(4).position(|w| w == b"\r\n\r\n").map(|p| p + 4)
                                    {
                                        break p;
                                    }
                                    if buf.len() > 262144 {
                                        return;
                                    }
                                }
                                Err(_) => return,
                            }
                        };
                        let head = String::from_utf8_lossy(&buf[..header_end]).into_owned();
                        let mut parts = head.split_whitespace();
                        let method = parts.next().unwrap_or("").to_string();
                        let path = parts.next().unwrap_or("/").to_string();
                        let content_length: usize = head
                            .lines()
                            .find_map(|l| {
                                let (k, v) = l.split_once(':')?;
                                (k.eq_ignore_ascii_case("content-length"))
                                    .then(|| v.trim().parse().ok())?
                            })
                            .unwrap_or(0);
                        let mut body = buf[header_end..].to_vec();
                        while body.len() < content_length {
                            match stream.read(&mut chunk) {
                                Ok(0) => break,
                                Ok(n) => body.extend_from_slice(&chunk[..n]),
                                Err(_) => break,
                            }
                        }
                        if method == "POST" && path == "/result" {
                            *slot.lock().unwrap() =
                                Some(String::from_utf8_lossy(&body).into_owned());
                            let _ = stream.write_all(
                                b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok",
                            );
                            return;
                        }
                        if let Some((ct, data)) = own.get(&path) {
                            let resp = format!(
                                "HTTP/1.1 200 OK\r\nContent-Type: {ct}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                data.len()
                            );
                            let _ = stream.write_all(resp.as_bytes());
                            let _ = stream.write_all(data);
                            return;
                        }
                        // 中継: sigil のサーバーへ要求をそのまま送り、応答のバイト列をそのまま返す。
                        // Bearer 認証の試験なので、`Authorization` 行（あれば）もそのまま渡す。
                        let Ok(mut up) = TcpStream::connect(("127.0.0.1", upstream)) else {
                            let _ = stream.write_all(
                                b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                            );
                            return;
                        };
                        let _ = up.set_read_timeout(Some(Duration::from_secs(10)));
                        let auth: String = head
                            .lines()
                            .filter(|l| l.to_ascii_lowercase().starts_with("authorization:"))
                            .map(|l| format!("{l}\r\n"))
                            .collect();
                        let _ = write!(
                            up,
                            "{method} {path} HTTP/1.1\r\nHost: local\r\nConnection: close\r\n{auth}Content-Length: {}\r\n\r\n",
                            body.len()
                        );
                        let _ = up.write_all(&body);
                        let mut resp = Vec::new();
                        let _ = up.read_to_end(&mut resp);
                        let _ = stream.write_all(&resp);
                    });
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(20));
                }
                Err(_) => break,
            }
        }
    });
    (port, result)
}

fn kill_tree(child: &mut Child) {
    #[cfg(unix)]
    {
        let pid = child.id();
        let _ = Command::new("kill")
            .args(["-TERM", &format!("-{pid}")])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// ブラウザを起動して試験ページを開き、POST された結果本文を返す。
fn run_browser(
    browser: &Browser,
    own: HashMap<String, (String, Vec<u8>)>,
    upstream: u16,
    work: &Path,
    tag: &str,
) -> String {
    let (port, slot) = serve(own, upstream);
    let url = format!("http://127.0.0.1:{port}/driver.html");
    let profile = work.join(format!("profile-{}-{tag}", browser.kind.name()));
    std::fs::create_dir_all(&profile).unwrap();
    let mut cmd = Command::new(&browser.cmd[0]);
    cmd.args(&browser.cmd[1..]);
    match browser.kind {
        Kind::Chromium => {
            cmd.args([
                "--headless=new",
                "--no-sandbox",
                "--disable-gpu",
                "--disable-dev-shm-usage",
                "--no-proxy-server",
                "--no-first-run",
            ])
            .arg(format!("--user-data-dir={}", profile.display()));
        }
        Kind::Firefox => {
            std::fs::write(
                profile.join("user.js"),
                "user_pref(\"browser.shell.checkDefaultBrowser\", false);\n\
                 user_pref(\"datareporting.policy.dataSubmissionEnabled\", false);\n\
                 user_pref(\"toolkit.telemetry.enabled\", false);\n\
                 user_pref(\"browser.startup.homepage\", \"about:blank\");\n",
            )
            .unwrap();
            cmd.args(["--headless", "--no-remote", "--profile"])
                .arg(&profile)
                .env("MOZ_DISABLE_CONTENT_SANDBOX", "1");
        }
        Kind::WebKit => {}
    }
    let log =
        std::fs::File::create(work.join(format!("browser-{}-{tag}.log", browser.kind.name())))
            .unwrap();
    let log_err = log.try_clone().unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let mut child = cmd
        .arg(&url)
        .env("NO_PROXY", "127.0.0.1,localhost")
        .env("no_proxy", "127.0.0.1,localhost")
        .stdout(Stdio::from(log))
        .stderr(Stdio::from(log_err))
        .spawn()
        .unwrap_or_else(|e| {
            panic!(
                "{} を起動できない（{:?}）: {e}",
                browser.kind.name(),
                browser.cmd
            )
        });
    let deadline = Instant::now() + Duration::from_secs(90);
    let body = loop {
        if let Some(b) = slot.lock().unwrap().clone() {
            break b;
        }
        if Instant::now() > deadline {
            let log_text = std::fs::read_to_string(
                work.join(format!("browser-{}-{tag}.log", browser.kind.name())),
            )
            .unwrap_or_default();
            kill_tree(&mut child);
            panic!(
                "{}: 90 秒以内に結果が返らなかった。ログ末尾:\n{}",
                browser.kind.name(),
                log_text
                    .chars()
                    .rev()
                    .take(2000)
                    .collect::<String>()
                    .chars()
                    .rev()
                    .collect::<String>()
            );
        }
        if let Ok(Some(status)) = child.try_wait() {
            // 結果 POST の直後に終了するブラウザもあるため、少し待ってから判定する。
            std::thread::sleep(Duration::from_millis(500));
            if let Some(b) = slot.lock().unwrap().clone() {
                break b;
            }
            let log_text = std::fs::read_to_string(
                work.join(format!("browser-{}-{tag}.log", browser.kind.name())),
            )
            .unwrap_or_default();
            panic!(
                "{}: 結果を返さずに終了した（{status}）。ログ末尾:\n{}",
                browser.kind.name(),
                log_text
                    .chars()
                    .rev()
                    .take(2000)
                    .collect::<String>()
                    .chars()
                    .rev()
                    .collect::<String>()
            );
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    kill_tree(&mut child);
    body
}

/// `emit`（`js` か `wasm`）でフルスタックを生成し、`dist` の場所を返す。`server_fn` はサーバーの起動関数。
fn build(work: &Path, emit: &str, server_fn: &str) -> PathBuf {
    let d = work.join(format!("app-{emit}-{server_fn}"));
    std::fs::create_dir_all(d.join("app")).unwrap();
    for (n, s) in [
        ("client.sigil", CLIENT),
        ("shared_dto.sigil", SHARED),
        ("server_main.sigil", SERVER),
    ] {
        std::fs::write(d.join("app").join(n), s).unwrap();
    }
    let o = Command::new(SIGIL)
        .current_dir(&d)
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
    d.join("dist")
}

/// ブラウザの相手になるサーバー（ホストのプロセスか、コンテナ）。落とすときに後始末をする。
struct Upstream {
    port: u16,
    cleanup: Box<dyn FnMut()>,
}

impl Drop for Upstream {
    fn drop(&mut self) {
        (self.cleanup)();
    }
}

/// 生成したサーバーをホストで起動する（待ち受けの番号は標準出力の 1 行目）。
fn start_host(dist: &Path) -> Upstream {
    let mut child = Command::new(dist.join("server/app"))
        .env("SIGIL_APP_HOST", "127.0.0.1")
        .env("STATIC_DIR", dist.join("client"))
        .env("SIGIL_AUTH_HMAC_KEY_HEX", KEY_HEX)
        .env("SIGIL_AUTH_AUDIENCE", AUD)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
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
    Upstream {
        port: line.trim().parse().expect("待ち受けの番号"),
        cleanup: Box::new(move || {
            let _ = child.kill();
            let _ = child.wait();
        }),
    }
}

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

/// ホストへ 1 回だけ HTTP 要求を出す（コンテナの起動待ち用）。
fn probe(port: u16) -> Option<u16> {
    let mut s = TcpStream::connect(("127.0.0.1", port)).ok()?;
    s.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    write!(
        s,
        "GET / HTTP/1.1\r\nHost: local\r\nConnection: close\r\n\r\n"
    )
    .ok()?;
    let mut raw = Vec::new();
    let _ = s.read_to_end(&mut raw);
    String::from_utf8_lossy(&raw)
        .lines()
        .next()?
        .split_whitespace()
        .nth(1)?
        .parse()
        .ok()
}

/// 成果物を P1 コンテナ（`FROM scratch`、非 root）で起動する。鍵と audience は `docker run -e` で渡す（イメージに入れない）。
fn start_container(dist: &Path, work: &Path, tag: &str) -> Upstream {
    let id = std::process::id();
    let name = format!("sigil-fsb1001-{tag}-{id}");
    let ctx = work.join(format!("ctx-{tag}"));
    std::fs::create_dir_all(&ctx).unwrap();
    // 成果物をコンテキストへ写す（サーバーと静的ファイル）。
    std::fs::copy(dist.join("server/app"), ctx.join("app")).unwrap();
    std::fs::create_dir_all(ctx.join("static")).unwrap();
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
    docker_ok(&["build", "-t", &name, ctx.to_str().unwrap()]);
    let key = format!("SIGIL_AUTH_HMAC_KEY_HEX={KEY_HEX}");
    let aud = format!("SIGIL_AUTH_AUDIENCE={AUD}");
    docker_ok(&[
        "run",
        "-d",
        "--name",
        &name,
        "-e",
        &key,
        "-e",
        &aud,
        "-p",
        "127.0.0.1::8080",
        &name,
    ]);
    let cleanup_name = name.clone();
    let mut up = Upstream {
        port: 0,
        cleanup: Box::new(move || {
            let _ = docker(&["rm", "-f", &cleanup_name]);
            let _ = docker(&["rmi", "-f", &cleanup_name]);
        }),
    };
    let mapping = docker_ok(&["port", &name, "8080/tcp"]);
    let port: u16 = mapping
        .lines()
        .find(|l| l.starts_with("127.0.0.1:"))
        .and_then(|l| l.rsplit(':').next())
        .and_then(|p| p.trim().parse().ok())
        .unwrap_or_else(|| panic!("公開ポートが読めない: {mapping:?}"));
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        if probe(port) == Some(200) {
            break;
        }
        let running = docker_ok(&["inspect", "-f", "{{.State.Running}}", &name]);
        if running.trim() != "true" || Instant::now() > deadline {
            let logs = docker(&["logs", &name]);
            panic!(
                "コンテナが応答しない（running={}）:\n{}{}",
                running.trim(),
                String::from_utf8_lossy(&logs.stdout),
                String::from_utf8_lossy(&logs.stderr)
            );
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    let user = docker_ok(&["inspect", "-f", "{{.Config.User}}", &name]);
    assert_eq!(user.trim(), "65532:65532", "非 root で実行している");
    up.port = port;
    up
}

/// 試験ページ。`/index.html`（sigil のサーバーが配る生成物）を iframe に開き、実 DOM の入力・クリックで操作する。
/// トークン（`__VALID__` 等）は試験が実行時に署名して差し込む（生成物には入らない）。
const DRIVER: &str = r##"<!doctype html>
<meta charset="utf-8">
<title>driver</title>
<script type="module">
const out = [];
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
try {
  const frame = document.createElement("iframe");
  frame.src = "/index.html";
  document.body.appendChild(frame);
  await new Promise((r) => frame.addEventListener("load", r, { once: true }));
  const win = () => frame.contentWindow;
  const doc = () => frame.contentDocument;
  const until = async (f, what) => {
    for (let i = 0; i < 400; i++) {
      const v = f();
      if (v) return v;
      await sleep(25);
    }
    throw new Error("待ち時間切れ: " + what);
  };
  await until(() => doc().getElementById("token"), "mount");
  out.push("mount=ok");
  out.push("origin.same=" + (win().location.origin === location.origin));
  const type = (id, v) => {
    const e = doc().getElementById(id);
    e.value = v;
    e.dispatchEvent(new (win().Event)("input", { bubbles: true }));
  };
  const send = () => {
    const b = [...doc().querySelectorAll("button")].find((x) => x.textContent === "認証付き送信");
    b.click();
  };
  const shown = () => doc().getElementById("out").textContent + "|" + doc().getElementById("n").textContent;
  const round = async (tag, token) => {
    type("token", token);
    send();
    // update が先に「...」を出し、応答（または通信前の拒否）が来たら結果に変わる。
    out.push(tag + ".pending=" + doc().getElementById("out").textContent);
    await until(() => doc().getElementById("out").textContent !== "...", tag);
    out.push(tag + "=" + shown());
  };
  await round("valid", "__VALID__");
  await round("badsig", "__BADSIG__");
  await round("expired", "__EXPIRED__");
  await round("aud", "__AUD__");
  await round("malformed", "bad token");
  await round("empty", "");
  await round("valid2", "__VALID__");
  // 同じオリジンの認証つき API を、画面を通さずに直接も確かめる（HTTP ステータスと詳細を出さないこと）。
  const api = async (auth) => {
    const h = auth === null ? {} : { Authorization: auth };
    const r = await fetch("/api/greet", { method: "POST", headers: h, body: '{"name":"z"}' });
    const body = await r.text();
    return r.status + ":" + (r.status === 200 ? body : "") + ":" + (r.headers.get("www-authenticate") || "") + ":" + body.includes("__BADSIG__");
  };
  out.push("api.none=" + (await api(null)));
  out.push("api.valid=" + (await api("Bearer __VALID__")));
  out.push("api.badsig=" + (await api("Bearer __BADSIG__")));
  out.push("api.basic=" + (await api("Basic abc")));
  const idx = await fetch("/index.html");
  out.push("static.index=" + idx.status + ":" + idx.headers.get("content-type"));
  const app = await fetch("/app.mjs");
  const appText = await app.text();
  out.push("static.app=" + app.status + ":" + app.headers.get("content-type"));
  // 生成物にトークンも鍵も入っていない。
  const boot = await (await fetch("/boot.mjs")).text();
  const leaked = [appText, boot, await idx.text()].some((t) => t.includes("__VALID__") || t.includes("__BADSIG__") || t.includes("__KEY__"));
  out.push("static.no_secret=" + !leaked);
  // 出力ごとに違う行（`x.` 始まり）: CSP と `.wasm` の配信。
  out.push("x.csp.wasm_eval=" + String(idx.headers.get("content-security-policy") || "").includes("'wasm-unsafe-eval'"));
  const wasm = await fetch("/app.wasm");
  out.push("x.wasm=" + wasm.status + ":" + wasm.headers.get("content-type"));
  out.push("x.ua=" + navigator.userAgent);
} catch (e) {
  out.push("error=" + String(e && e.stack ? e.stack : e));
}
await fetch("/result", { method: "POST", body: out.join("\n") });
</script>
"##;

const WANT: &[&str] = &[
    "mount=ok",
    "origin.same=true",
    "valid.pending=...",
    "valid=user:alice-01|1",
    "badsig.pending=...",
    "badsig=401|1",
    "expired.pending=...",
    "expired=401|1",
    "aud.pending=...",
    "aud=401|1",
    "malformed.pending=...",
    "malformed=token|1",
    "empty.pending=...",
    "empty=token|1",
    "valid2.pending=...",
    "valid2=user:alice-01|1",
    "api.none=401::Bearer:false",
    "api.valid=200:{\"greeting\":\"user:alice-01\",\"count\":1}::false",
    "api.badsig=401::Bearer:false",
    "api.basic=401::Bearer:false",
    "static.index=200:text/html; charset=utf-8",
    "static.app=200:text/javascript; charset=utf-8",
    "static.no_secret=true",
];

fn base(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sigil_fsb1001_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// 全ブラウザ×出力（js・wasm）で同じ操作列を実行し、期待値・出力間の一致・出力ごとの差（CSP と `.wasm`）を確かめる。
fn run_matrix(outputs: &[(&str, &Upstream)], work: &Path) {
    let t = tokens();
    let page = DRIVER
        .replace("__VALID__", &t.valid)
        .replace("__BADSIG__", &t.bad_sig)
        .replace("__EXPIRED__", &t.expired)
        .replace("__AUD__", &t.other_aud)
        .replace("__KEY__", KEY_HEX);
    let mut own: HashMap<String, (String, Vec<u8>)> = HashMap::new();
    own.insert(
        "/driver.html".into(),
        ("text/html".into(), page.into_bytes()),
    );
    let required: Vec<String> = std::env::var("SIGIL_REQUIRE_BROWSERS")
        .unwrap_or_default()
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let mut ran = 0;
    for kind in [Kind::Chromium, Kind::Firefox, Kind::WebKit] {
        let Some(browser) = discover(kind) else {
            assert!(
                !required.iter().any(|r| r == kind.name()),
                "{}: SIGIL_REQUIRE_BROWSERS で必須だが見つからない（{} を設定する）",
                kind.name(),
                kind.env_var()
            );
            eprintln!("{}: 見つからないため読み飛ばす", kind.name());
            continue;
        };
        let mut per_output: Vec<(&str, Vec<String>)> = Vec::new();
        for (emit, up) in outputs {
            let body = run_browser(&browser, own.clone(), up.port, work, emit);
            ran += 1;
            let lines: Vec<String> = body.lines().map(String::from).collect();
            if lines.iter().any(|l| l.starts_with("error=")) {
                panic!("{}/{emit}: 試験ページで例外: {lines:#?}", kind.name());
            }
            let ua = lines
                .iter()
                .find_map(|l| l.strip_prefix("x.ua="))
                .unwrap_or("");
            eprintln!("{}/{emit}: 実測 User-Agent: {ua}", kind.name());
            let common: Vec<String> = lines
                .iter()
                .filter(|l| !l.starts_with("x."))
                .cloned()
                .collect();
            assert_eq!(
                common,
                WANT,
                "{}/{emit}: 実ブラウザの結果が期待と違う",
                kind.name()
            );
            let x = |k: &str| {
                lines
                    .iter()
                    .find_map(|l| l.strip_prefix(k))
                    .unwrap_or("")
                    .to_string()
            };
            if *emit == "wasm" {
                assert_eq!(x("x.csp.wasm_eval="), "true", "{}/wasm", kind.name());
                assert_eq!(x("x.wasm="), "200:application/wasm", "{}/wasm", kind.name());
            } else {
                assert_eq!(x("x.csp.wasm_eval="), "false", "{}/js", kind.name());
                assert!(
                    x("x.wasm=").starts_with("404"),
                    "{}/js: .wasm がある",
                    kind.name()
                );
            }
            per_output.push((emit, common));
        }
        assert_eq!(
            per_output[0].1,
            per_output[1].1,
            "{}: JS 版と Wasm 版の結果が一致しない",
            kind.name()
        );
    }
    if ran == 0 {
        eprintln!(
            "実ブラウザが 1 つも見つからないため読み飛ばした。SIGIL_BROWSER_CHROMIUM 等で指定するか、CI の browser ジョブで確認する"
        );
    }
}

#[test]
fn bearer_fetch_auth_behaves_the_same_with_js_and_wasm_in_real_browsers() {
    let work = base("host");
    let js = start_host(&build(&work, "js", "serve_auth_public"));
    let wasm = start_host(&build(&work, "wasm", "serve_auth_public"));
    run_matrix(&[("js", &js), ("wasm", &wasm)], &work);
    drop((js, wasm));
    let _ = std::fs::remove_dir_all(&work);
}

#[test]
#[ignore]
fn bearer_fetch_auth_works_against_the_scratch_container_in_real_browsers() {
    // docker が使えない環境では失敗とする（読み飛ばさない）。
    eprintln!("{}", docker_ok(&["--version"]).trim());
    let work = base("container");
    let js = start_container(&build(&work, "js", "serve_auth_container"), &work, "js");
    let wasm = start_container(&build(&work, "wasm", "serve_auth_container"), &work, "wasm");
    run_matrix(&[("js", &js), ("wasm", &wasm)], &work);
    drop((js, wasm));
    let _ = std::fs::remove_dir_all(&work);
}
