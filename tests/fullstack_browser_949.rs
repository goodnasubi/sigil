//! Issue #949（P2-3／P2-4 後続、ADR 0041 決定 7 の 1・ADR 0042 決定 7）: フルスタック小アプリの実ブラウザ操作試験
//! （Chromium／Firefox／WebKit、JS 出力と Wasm 出力の同一操作比較）。
//!
//! 同じソース（`tests/fullstack_browser_949/`）から `sigil build --target fullstack --emit js` と `--emit wasm` の両方を作り、
//! それぞれ生成したサーバー（ネイティブ）をホストで起動する。実ブラウザは、この試験が立てる小さな HTTP サーバー（1 つのオリジン）
//! の `driver.html` を開き、同じオリジンの `/index.html`（sigil のサーバーが配る生成物。`boot.mjs` が実際に `mount` する）を
//! iframe に開いて、UI 操作（入力→送信ボタン）→ `client.fetch`（型付き要求）→ サーバー応答 → `update` → 画面更新を同一操作列で
//! 実行する。`driver.html` 以外の要求（静的配信も `/api/greet` も）は sigil のサーバーへそのまま中継され、応答は sigil のサーバーのもの。
//!
//! 境界拒否: サーバー側の要求型は年齢を篩型（0〜150）にしており、範囲外（200・-1）は 422 で拒否され、画面は `422` と表示する
//! （クライアント側の要求型は素の Int で、拒否を画面まで通せる）。比較するのは画面の表示テキストと HTTP ステータスで、
//! JS 版と Wasm 版の一致、および期待値との一致を 3 エンジンで確かめる。Wasm 版は `index.html` の CSP が `'wasm-unsafe-eval'` を
//! 許し（JS 版は許さない）、`/app.wasm` が `application/wasm` で配られることも見る。
//!
//! 限界: 中継を挟むため、ブラウザとサーバーの間の接続（keep-alive 等）は sigil のサーバー直結とは違う。コンテナ内での実ブラウザ確認は
//! 含まない（コンテナ内は #947 の自動化クライアント）。Node.js の成功はブラウザ対応の根拠にしない。
//! ブラウザの発見・起動・必須指定は `tests/js_browser_879.rs` と同じ（`SIGIL_BROWSER_CHROMIUM`／`SIGIL_BROWSER_FIREFOX`／
//! `SIGIL_BROWSER_WEBKIT`、`SIGIL_REQUIRE_BROWSERS`。必須のエンジンが見つからなければ失敗する）。実測した版は `--nocapture` の
//! User-Agent に記録する。
#![allow(clippy::type_complexity)]

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");
const CLIENT: &str = include_str!("fullstack_browser_949/client.sigil");
const CLIENT_DTO: &str = include_str!("fullstack_browser_949/client_dto.sigil");
const SERVER_DTO: &str = include_str!("fullstack_browser_949/server_dto.sigil");
const SERVER: &str = include_str!("fullstack_browser_949/server_main.sigil");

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
                        let Ok(mut up) = TcpStream::connect(("127.0.0.1", upstream)) else {
                            let _ = stream.write_all(
                                b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                            );
                            return;
                        };
                        let _ = up.set_read_timeout(Some(Duration::from_secs(10)));
                        let _ = write!(
                            up,
                            "{method} {path} HTTP/1.1\r\nHost: local\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",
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

/// `emit`（`js` か `wasm`）でフルスタックを生成し、`dist` の場所を返す。
fn build(work: &Path, emit: &str) -> PathBuf {
    let d = work.join(format!("app-{emit}"));
    std::fs::create_dir_all(d.join("app")).unwrap();
    for (n, s) in [
        ("client.sigil", CLIENT),
        ("client_dto.sigil", CLIENT_DTO),
        ("server_dto.sigil", SERVER_DTO),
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
            "serve_public",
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

struct Upstream {
    child: Child,
    port: u16,
}

impl Drop for Upstream {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// 生成したサーバーを起動する（待ち受けの番号は標準出力の 1 行目）。
fn start(dist: &Path) -> Upstream {
    let mut child = Command::new(dist.join("server/app"))
        .env("SIGIL_APP_HOST", "127.0.0.1")
        .env("STATIC_DIR", dist.join("client"))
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
        child,
        port: line.trim().parse().expect("待ち受けの番号"),
    }
}

/// 試験ページ。`/index.html`（sigil のサーバーが配る生成物）を iframe に開き、実 DOM の入力・クリックで操作する。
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
  await until(() => doc().getElementById("name") && doc().getElementById("age"), "mount");
  out.push("mount=ok");
  out.push("origin.same=" + (win().location.origin === location.origin));
  const type = (id, v) => {
    const e = doc().getElementById(id);
    e.value = v;
    e.dispatchEvent(new (win().Event)("input", { bubbles: true }));
  };
  const send = () => {
    const b = [...doc().querySelectorAll("button")].find((x) => x.textContent === "送信");
    b.click();
  };
  const shown = () => doc().getElementById("out").textContent + "|" + doc().getElementById("n").textContent;
  const round = async (tag, name, age) => {
    type("name", name);
    type("age", age);
    send();
    // update が先に「...」を出し、応答が来たら結果に変わる。
    out.push(tag + ".pending=" + doc().getElementById("out").textContent);
    await until(() => doc().getElementById("out").textContent !== "...", tag);
    out.push(tag + "=" + shown());
  };
  await round("s1", "ann", "42");
  await round("s2", "ann", "200");
  await round("s3", "ann", "-1");
  await round("s4", "bob", "0");
  // 同じオリジンへの型付き API を、画面を通さずに直接も確かめる（HTTP ステータス）。
  const api = async (method, body) => {
    const r = await fetch("/api/greet", { method, body });
    return r.status + ":" + (r.status === 200 ? await r.text() : "");
  };
  out.push("api.ok=" + (await api("POST", '{"name":"zed","age":7}')));
  out.push("api.range=" + (await api("POST", '{"name":"zed","age":200}')).split(":")[0]);
  out.push("api.type=" + (await api("POST", '{"name":"zed","age":"7"}')).split(":")[0]);
  out.push("api.syntax=" + (await api("POST", "{")).split(":")[0]);
  out.push("api.method=" + (await api("GET")).split(":")[0]);
  const idx = await fetch("/index.html");
  out.push("static.index=" + idx.status + ":" + idx.headers.get("content-type"));
  const app = await fetch("/app.mjs");
  out.push("static.app=" + app.status + ":" + app.headers.get("content-type"));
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
    "s1.pending=...",
    "s1=hi ann|42",
    "s2.pending=...",
    "s2=422|42",
    "s3.pending=...",
    "s3=422|42",
    "s4.pending=...",
    "s4=hi bob|0",
    "api.ok=200:{\"greeting\":\"hi zed\",\"count\":7}",
    "api.range=422",
    "api.type=422",
    "api.syntax=400",
    "api.method=405",
    "static.index=200:text/html; charset=utf-8",
    "static.app=200:text/javascript; charset=utf-8",
];

fn base(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sigil_fsb949_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn fullstack_app_behaves_the_same_with_js_and_wasm_in_real_browsers() {
    let work = base("ex");
    let outputs: Vec<(&str, Upstream)> = ["js", "wasm"]
        .iter()
        .map(|e| (*e, start(&build(&work, e))))
        .collect();
    let mut own: HashMap<String, (String, Vec<u8>)> = HashMap::new();
    own.insert(
        "/driver.html".into(),
        ("text/html".into(), DRIVER.as_bytes().to_vec()),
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
        for (emit, up) in &outputs {
            let body = run_browser(&browser, own.clone(), up.port, &work, emit);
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
            // 出力ごとに違う行: CSP の `'wasm-unsafe-eval'` と `.wasm` の配信。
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
    drop(outputs);
    let _ = std::fs::remove_dir_all(&work);
}
