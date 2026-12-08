//! Issue #894（P2-2 実装段 5、ADR 0040 決定 1・3・5）: 入力取り込み・focus／選択範囲の復元・IME composition の実ブラウザ試験。
//!
//! 入力欄（テキスト／チェックボックス）を持つ例を Chromium／Firefox／WebKit で実行し、入力 → event → update → 再描画で
//! 表示が model と一致すること、入力中に focus と選択範囲が保たれること、composition 中の中間 input が配送されず
//! `compositionend` の確定値が一回だけ配送されることを確かめる。入力は `input`／`change`／composition のイベントを
//! ページのスクリプトから発火して再現する（OS レベルの IME 入力ではない）。
//!
//! ブラウザの発見・起動・必須指定は `tests/js_browser_879.rs` と同じ。最低対応版は ADR 0039 決定 4 の机上見積り
//! （Chromium 67・Firefox 68・Safari（WebKit）14）で、実測した版は `--nocapture` の User-Agent に記録する。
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

const FORM_SRC: &str = r#"module app.main
  targets browser
  trust none

struct Model {
  text: String,
  flag: Bool,
  n: Int
}

enum Event {
  Typed(String),
  Checked(Bool)
}

fn on_text(s: String) -> Event
  intent "入力文字列から Event を作る"
  requires none
  ensures none
  effects none
{
  return Event.Typed(s);
}

fn on_flag(b: Bool) -> Event
  intent "真偽から Event を作る"
  requires none
  ensures none
  effects none
{
  return Event.Checked(b);
}

fn view(m: &Model) -> UiNode<Event>
  intent "入力欄・チェックボックス・現在の model を表示する"
  requires none
  ensures none
  effects none
{
  let mut ia = List.new();
  ia.push(ui.id("name"));
  ia.push(ui.value(m.text.clone()));
  ia.push(ui.on_input(UiInputMap { event: on_text }));
  let mut ca = List.new();
  ca.push(ui.id("ok"));
  ca.push(ui.input_kind(UiInputKind.Checkbox));
  ca.push(ui.checked(m.flag));
  ca.push(ui.on_check(UiCheckMap { event: on_flag }));
  let mut sa = List.new();
  sa.push(ui.id("out"));
  let mut sk = List.new();
  sk.push(ui.text(ui.display(&m.n)));
  sk.push(ui.text("|"));
  sk.push(ui.text(m.text.clone()));
  sk.push(ui.text("|"));
  sk.push(ui.text(ui.display(&m.flag)));
  let mut k = List.new();
  k.push(ui.element(UiTag.Span, sa, sk));
  k.push(ui.element(UiTag.Input, ia, List.new()));
  k.push(ui.element(UiTag.Input, ca, List.new()));
  return ui.element(UiTag.Div, List.new(), k);
}

fn update(m: &mut Model, e: Event) -> Unit
  intent "イベントに応じて更新する"
  requires none
  ensures none
  effects none
{
  match e {
    Event.Typed(s) => {
      m.text = s;
      m.n = m.n + 1;
    }
    Event.Checked(b) => {
      m.flag = b;
      m.n = m.n + 1;
    }
  }
}

fn start(root: UiRoot) -> Result<UiMount, UiError>
  intent "フォームを開始する"
  requires none
  ensures none
  effects dom
{
  return ui.mount(root, Model { text: "", flag: false, n: 0 }, UiProgram { view: view, update: update });
}
"#;

fn base(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sigil_ui894b_{tag}_{}", std::process::id()));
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
<input id="outside">
<div id="host"></div>
<script type="module">
const out = ["ua=" + navigator.userAgent];
const host = { log() {}, traceDrop() {} };
try {
  const mod = await import("./form.mjs");
  const root = document.createElement("div");
  document.getElementById("host").appendChild(root);
  const r = mod.mount(root, host);
  out.push("mount=" + r.ok);
  const el = (id) => root.querySelector("#" + id);
  const shown = () => el("out").textContent;
  const sel = (e) => e.selectionStart + "-" + e.selectionEnd;
  out.push("s0=" + shown());
  // 入力 → event → update → 再描画。入力中に focus と選択範囲が保たれる。
  const first = el("name");
  first.focus();
  out.push("focused0=" + (document.activeElement === first));
  const typed = [["h", 1], ["he", 1], ["hello", 2]];
  for (let i = 0; i < typed.length; i++) {
    const e = el("name");
    e.value = typed[i][0];
    e.setSelectionRange(typed[i][1], typed[i][1]);
    e.dispatchEvent(new Event("input", { bubbles: true }));
    const n = el("name");
    out.push("t" + i + "=" + shown() + ":" + n.value + ":same=" + (n === e) + ":focus=" + (document.activeElement === n) + ":sel=" + sel(n));
  }
  // チェックボックス（実際のクリックで change が発火する）。
  el("ok").click();
  out.push("c1=" + shown() + ":" + el("ok").checked);
  el("ok").click();
  out.push("c2=" + shown() + ":" + el("ok").checked);
  // IME: composition 中の中間 input は配送されず、compositionend の確定値が一回だけ配送される。
  const ime = el("name");
  ime.focus();
  ime.dispatchEvent(new CompositionEvent("compositionstart", { bubbles: true }));
  ime.value = "に";
  ime.dispatchEvent(new InputEvent("input", { bubbles: true, isComposing: true }));
  ime.value = "にほ";
  ime.dispatchEvent(new InputEvent("input", { bubbles: true, isComposing: true }));
  out.push("ime.mid=" + shown() + ":same=" + (el("name") === ime) + ":" + ime.value);
  ime.value = "日本";
  ime.dispatchEvent(new CompositionEvent("compositionend", { bubbles: true, data: "日本" }));
  out.push("ime.end=" + shown());
  ime.dispatchEvent(new InputEvent("input", { bubbles: true, isComposing: false }));
  out.push("ime.dup=" + shown());
  // マウント外の focus は変えない。
  const outside = document.getElementById("outside");
  outside.focus();
  const e2 = el("name");
  e2.value = "x";
  e2.dispatchEvent(new Event("input", { bubbles: true }));
  out.push("outside=" + (document.activeElement === outside) + ":" + shown());
  // 古いノードの入力は model に届かない。
  e2.value = "stale";
  e2.dispatchEvent(new Event("input", { bubbles: true }));
  out.push("stale=" + shown());
  out.push("dispose=" + JSON.stringify(r.controller.dispose()));
  const last = el("name");
  out.push("after.kids=" + root.childNodes.length + ":" + (last === null));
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
fn input_focus_and_ime_work_in_real_browsers() {
    let work = base("form");
    let mut files: HashMap<String, (String, Vec<u8>)> = HashMap::new();
    let d = work.join("a");
    std::fs::create_dir_all(d.join("app")).unwrap();
    files.insert(
        "/form.mjs".into(),
        ("text/javascript".into(), build(&d, FORM_SRC, "out.mjs")),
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
        let want = [
            "mount=true",
            "s0=0||false",
            "focused0=true",
            "t0=1|h|false:h:same=false:focus=true:sel=1-1",
            "t1=2|he|false:he:same=false:focus=true:sel=1-1",
            "t2=3|hello|false:hello:same=false:focus=true:sel=2-2",
            "c1=4|hello|true:true",
            "c2=5|hello|false:false",
            "ime.mid=5|hello|false:same=true:にほ",
            "ime.end=6|日本|false",
            "ime.dup=6|日本|false",
            "outside=true:7|x|false",
            "stale=7|x|false",
            "dispose={\"ok\":true}",
            "after.kids=0:true",
        ];
        assert_eq!(&lines[1..], &want, "{}: 実ブラウザの結果", kind.name());
    }
    if ran == 0 {
        eprintln!(
            "実ブラウザが 1 つも見つからないため読み飛ばした。SIGIL_BROWSER_CHROMIUM 等で指定するか、CI の browser ジョブで確認する"
        );
    }
    let _ = std::fs::remove_dir_all(&work);
}
