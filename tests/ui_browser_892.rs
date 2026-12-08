//! Issue #892（P2-2 実装段 4、ADR 0040 決定 2・3・7）: `--ui` の生成物（イベント配送・再描画）の実ブラウザ試験。
//!
//! カウンター例（クリックで加算）を Chromium／Firefox／WebKit で実行し、実 DOM の `click` を 3 回以上発火して
//! 状態と表示の一致を確かめる。submit の `preventDefault`（暗黙の送信が起きない）、古い世代・dispose 後のイベントの無効化、
//! update のオーバーフロー停止（登録解除・root の空化・破棄が一度だけ）も実ブラウザで確認する。
//!
//! ブラウザの発見・起動・必須指定は `tests/js_browser_879.rs` と同じ（`SIGIL_BROWSER_CHROMIUM`／`SIGIL_BROWSER_FIREFOX`／
//! `SIGIL_BROWSER_WEBKIT`、`SIGIL_REQUIRE_BROWSERS`）。最低対応版は ADR 0039 決定 4 のとおり Chromium 67・Firefox 68・
//! Safari（WebKit）14 の机上見積もりで、実測した版は試験出力（`--nocapture`）に User-Agent として記録する。
//! P2-2 全体の完了条件（入力検証・一覧更新・3 ブラウザの完了確認）は本段では満たさない。

#![allow(clippy::type_complexity)]

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");

fn counter_src(start: &str) -> String {
    format!(
        r#"module app.main
  targets browser
  trust none

struct Model {{
  count: Int
}}

enum Event {{
  Increment
}}

fn view(model: &Model) -> UiNode<Event>
  intent "現在値と加算ボタンと加算フォームを表示する"
  requires none
  ensures none
  effects none
{{
  let mut ba = List.new();
  ba.push(ui.id("inc"));
  ba.push(ui.on_click(Event.Increment));
  let mut bk = List.new();
  bk.push(ui.text("増やす"));
  let mut fa = List.new();
  fa.push(ui.id("frm"));
  fa.push(ui.on_submit(Event.Increment));
  let mut fk = List.new();
  fk.push(ui.text("送信"));
  let mut va = List.new();
  va.push(ui.id("val"));
  let mut vk = List.new();
  vk.push(ui.text(ui.display(&model.count)));
  let mut k = List.new();
  k.push(ui.element(UiTag.Span, va, vk));
  k.push(ui.element(UiTag.Button, ba, bk));
  k.push(ui.element(UiTag.Form, fa, fk));
  return ui.element(UiTag.Div, List.new(), k);
}}

fn update(model: &mut Model, event: Event) -> Unit
  intent "イベントに応じてカウンターを増やす"
  requires none
  ensures none
  effects none
{{
  match event {{
    Event.Increment => {{
      model.count = model.count + 1;
    }}
  }}
}}

fn start(root: UiRoot) -> Result<UiMount, UiError>
  intent "カウンターを開始する"
  requires none
  ensures none
  effects dom
{{
  return ui.mount(root, Model {{ count: {start} }}, UiProgram {{ view: view, update: update }});
}}
"#
    )
}

fn base(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sigil_ui892b_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("app")).unwrap();
    d
}

fn build(dir: &Path, src: &str, out: &str) -> Vec<u8> {
    std::fs::write(dir.join("app/main.sigil"), src).unwrap();
    let o = Command::new(SIGIL)
        .current_dir(dir)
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
            out,
        ])
        .output()
        .unwrap();
    assert!(
        o.status.success(),
        "生成に失敗: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    std::fs::read(dir.join(out)).unwrap()
}

/// 試験ページ。実 DOM のイベントを発火し、結果を `result` へ POST する。
const PAGE: &str = r##"<!doctype html>
<meta charset="utf-8">
<div id="host"></div>
<script type="module">
const out = ["ua=" + navigator.userAgent];
const host = { log() {}, traceDrop(t) { out.push("drop=" + t); } };
const text = (root) => root.textContent;
try {
  // --- カウンター: 3 回以上クリックして状態と表示が一致する ---
  const mod = await import("./counter.mjs");
  const root = document.createElement("div");
  document.getElementById("host").appendChild(root);
  const r = mod.mount(root, host);
  out.push("mount=" + r.ok);
  const val = () => root.querySelector("#val").textContent;
  out.push("v0=" + val());
  const oldBtn = root.querySelector("#inc");
  for (let i = 1; i <= 5; i++) {
    root.querySelector("#inc").click();
    out.push("v" + i + "=" + val() + ":" + r.controller.status().state);
  }
  // 古いノード（置換済み）のクリックは model に届かない。
  oldBtn.click();
  out.push("stale=" + val());
  // submit: preventDefault され、ページは遷移しない。
  const href = location.href;
  const ev = new Event("submit", { cancelable: true, bubbles: true });
  root.querySelector("#frm").dispatchEvent(ev);
  out.push("submit.prevented=" + ev.defaultPrevented);
  out.push("submit.val=" + val());
  root.querySelector("#frm").requestSubmit();
  out.push("submit.val2=" + val());
  out.push("href.same=" + (location.href === href));
  // dispose: 登録解除・root の空化。以後のクリックは何も起こさない。
  const keep = root.querySelector("#inc");
  out.push("dispose=" + JSON.stringify(r.controller.dispose()));
  keep.click();
  out.push("after.kids=" + root.childNodes.length);
  out.push("after.state=" + r.controller.status().state);
  out.push("dispose2=" + JSON.stringify(r.controller.dispose()));
  // --- オーバーフロー: 停止・root の空化・以後のイベント拒否 ---
  const mod2 = await import("./overflow.mjs");
  const root2 = document.createElement("div");
  document.getElementById("host").appendChild(root2);
  const r2 = mod2.mount(root2, host);
  out.push("o.mount=" + r2.ok);
  const b2 = root2.querySelector("#inc");
  b2.click();
  out.push("o.v1=" + root2.querySelector("#val").textContent + ":" + r2.controller.status().state);
  root2.querySelector("#inc").click();
  const st = r2.controller.status();
  out.push("o.state=" + st.state + ":" + st.failure.kind);
  out.push("o.kids=" + root2.childNodes.length);
  b2.click();
  out.push("o.kids2=" + root2.childNodes.length);
  out.push("o.dispose=" + JSON.stringify(r2.controller.dispose()));
} catch (e) {
  out.push("error=" + String(e && e.stack ? e.stack : e));
}
await fetch("/result", { method: "POST", body: out.join("\n") });
</script>
"##;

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

/// 静的ファイル配信と結果 POST の受け取り（127.0.0.1 のみ）。
fn serve(files: HashMap<String, (String, Vec<u8>)>) -> (u16, Arc<Mutex<Option<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let result: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let files = Arc::new(files);
    let slot = result.clone();
    std::thread::spawn(move || {
        listener.set_nonblocking(true).unwrap();
        let deadline = Instant::now() + Duration::from_secs(180);
        while Instant::now() < deadline && slot.lock().unwrap().is_none() {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    let files = files.clone();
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
                                    if buf.len() > 65536 {
                                        return;
                                    }
                                }
                                Err(_) => return,
                            }
                        };
                        let head = String::from_utf8_lossy(&buf[..header_end]).into_owned();
                        let mut parts = head.split_whitespace();
                        let method = parts.next().unwrap_or("");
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
                        let (status, ctype, payload): (&str, &str, Vec<u8>) =
                            if method == "POST" && path == "/result" {
                                *slot.lock().unwrap() =
                                    Some(String::from_utf8_lossy(&body).into_owned());
                                ("200 OK", "text/plain", b"ok".to_vec())
                            } else if let Some((ct, data)) = files.get(&path) {
                                ("200 OK", ct.as_str(), data.clone())
                            } else {
                                ("404 Not Found", "text/plain", b"not found".to_vec())
                            };
                        let resp = format!(
                            "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            payload.len()
                        );
                        let _ = stream.write_all(resp.as_bytes());
                        let _ = stream.write_all(&payload);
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
    files: HashMap<String, (String, Vec<u8>)>,
    work: &Path,
) -> String {
    let (port, slot) = serve(files);
    let url = format!("http://127.0.0.1:{port}/");
    let profile = work.join(format!("profile-{}", browser.kind.name()));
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
        std::fs::File::create(work.join(format!("browser-{}.log", browser.kind.name()))).unwrap();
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
            let log_text =
                std::fs::read_to_string(work.join(format!("browser-{}.log", browser.kind.name())))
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
            let log_text =
                std::fs::read_to_string(work.join(format!("browser-{}.log", browser.kind.name())))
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

#[test]
fn counter_works_in_real_browsers() {
    let work = base("counter");
    let mut files: HashMap<String, (String, Vec<u8>)> = HashMap::new();
    let d1 = work.join("a");
    std::fs::create_dir_all(d1.join("app")).unwrap();
    files.insert(
        "/counter.mjs".into(),
        (
            "text/javascript".into(),
            build(&d1, &counter_src("0"), "out.mjs"),
        ),
    );
    let d2 = work.join("b");
    std::fs::create_dir_all(d2.join("app")).unwrap();
    files.insert(
        "/overflow.mjs".into(),
        (
            "text/javascript".into(),
            build(&d2, &counter_src("9223372036854775806"), "out.mjs"),
        ),
    );
    files.insert("/".into(), ("text/html".into(), PAGE.as_bytes().to_vec()));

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
        let body = run_browser(&browser, files.clone(), &work);
        ran += 1;
        let lines: Vec<&str> = body.lines().collect();
        let ua = lines[0].strip_prefix("ua=").unwrap_or("");
        eprintln!("{}: 実測 User-Agent: {ua}", kind.name());
        if let Some(err) = lines.iter().find_map(|l| l.strip_prefix("error=")) {
            panic!("{}: 試験ページで例外: {err}", kind.name());
        }
        let got: Vec<&str> = lines[1..]
            .iter()
            .copied()
            .filter(|l| !l.starts_with("drop="))
            .collect();
        let want = [
            "mount=true",
            "v0=0",
            "v1=1:running",
            "v2=2:running",
            "v3=3:running",
            "v4=4:running",
            "v5=5:running",
            "stale=5",
            "submit.prevented=true",
            "submit.val=6",
            "submit.val2=7",
            "href.same=true",
            "dispose={\"ok\":true}",
            "after.kids=0",
            "after.state=disposed",
            "dispose2={\"ok\":true}",
            "o.mount=true",
            "o.v1=9223372036854775807:running",
            "o.state=failed:stop",
            "o.kids=0",
            "o.kids2=0",
            "o.dispose={\"ok\":true}",
        ];
        assert_eq!(got, want, "{}: 実ブラウザの結果", kind.name());
    }
    if ran == 0 {
        eprintln!(
            "実ブラウザが 1 つも見つからないため読み飛ばした。SIGIL_BROWSER_CHROMIUM 等で指定するか、CI の browser ジョブで確認する"
        );
    }
    let _ = std::fs::remove_dir_all(&work);
}
