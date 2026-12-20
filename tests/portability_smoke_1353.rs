//! Issue #1353（Mac・Windows対応 A1 の 4/4）: OS をまたぐスモーク。
//!
//! CI のマトリクス（ubuntu・windows・macos）の各 OS で、`sigil` のバイナリを実際に起動して同じ入力を与え、
//! 終了コードと標準出力（改行コードの差と区切り文字の差は正規化して比較）が全 OS で同じ期待値に一致することを確かめる。
//! 全 OS で同じ期待値を直接書くので、3 OS の出力は互いに一致する。例外は OS によって意味が変わる 2 項目だけで、
//! `std.os.*` を使う run（Linux x86_64 は動き、それ以外は「未対応」の明示エラー）と `sigil build`（Linux x86_64 以外は
//! 「未対応」の明示エラー。Linux は cc が要るので別の試験が受け持つ）。どちらも「黙って失敗しない」ことを自動で確かめる。
//! 全テストを 3 OS で回すものではなく、代表サンプルだけ。

use sigil::json::{obj, parse, Value};
use sigil::lsp::{path_to_uri, read_frame, Frame, MAX_BODY};
use std::io::{BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

const LINUX_X86_64: bool = cfg!(all(target_os = "linux", target_arch = "x86_64"));

const CORE: &str = r#"module smoke.core
  targets server
  trust none

fn answer() -> Int
  intent "純粋計算（1 から 9 の二乗の和）を 256 で割った余りを返す"
  requires none
  ensures none
  effects none
{
  let mut total = 0;
  let mut i = 1;
  while i <= 9 {
    total = total + i * i;
    i = i + 1;
  }
  return total % 256;
}

fn greet()
  intent "標準出力へ 2 行を書く"
  requires none
  ensures none
  effects console
{
  console.log(&"こんにちは");
  console.log(&"Sigil");
}

fn show(path: Path)
  intent "ファイルを読んで標準出力へ書く"
  requires !path.is_empty()
  ensures none
  effects console, fs.read
{
  match fs.read(&path) {
    Ok(text) => {
      console.log(&text);
    }
    Err(_) => {
      console.log(&"読めなかった");
    }
  }
}
"#;

const BAD: &str = r#"module smoke.bad
  targets server
  trust none

fn f() -> Int
  intent "型の誤り"
  requires none
  ensures none
  effects none
{
  return "s";
}
"#;

/// OS の壁時計（`std.os` の syscall）を使う。Linux x86_64 だけが動く。
const OS_USER: &str = r#"module smoke.osuse
  targets server
  trust none

fn real_clock_ok() -> Bool
  intent "OS の壁時計を取得し妥当な Unix 秒であることを確認する"
  requires none
  ensures none
  effects clock
{
  match clock.unix_seconds() {
    Some(sec) => {
      return sec >= 1700000000;
    }
    None => {
      return false;
    }
  }
}
"#;

/// 試験ごとに別の作業ディレクトリを使う（試験は並行して動くので、共有して消し合わない）。
fn workdir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "sigil-portability-1353-{}-{tag}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("smoke")).unwrap();
    std::fs::write(d.join("smoke/core.sigil"), CORE).unwrap();
    std::fs::write(d.join("smoke/bad.sigil"), BAD).unwrap();
    std::fs::write(d.join("smoke/osuse.sigil"), OS_USER).unwrap();
    std::fs::write(d.join("data.txt"), "data-line\n").unwrap();
    d
}

/// 改行コードと区切り文字の差を正規化する（比較のため）。
fn norm(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes)
        .replace("\r\n", "\n")
        .replace('\\', "/")
}

struct Ran {
    code: i32,
    out: String,
    err: String,
}

fn sigil(dir: &Path, args: &[&str]) -> Ran {
    let o = Command::new(env!("CARGO_BIN_EXE_sigil"))
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    Ran {
        code: o.status.code().unwrap_or(-1),
        out: norm(&o.stdout),
        err: norm(&o.stderr),
    }
}

#[test]
fn check_fmt_spec_agree_on_every_os() {
    let d = workdir("check");
    let r = sigil(&d, &["check", "smoke/core.sigil"]);
    assert_eq!(
        (r.code, r.out.as_str()),
        (0, "smoke/core.sigil: ok\n"),
        "{}",
        r.err
    );
    let r = sigil(&d, &["fmt", "--check", "smoke/core.sigil"]);
    assert_eq!(
        (r.code, r.out.as_str()),
        (0, "smoke/core.sigil: ok\n"),
        "{}",
        r.err
    );
    // 型エラーは終了コード 1。診断は標準エラーへ出て、標準出力には何も出ない。
    let r = sigil(&d, &["check", "smoke/bad.sigil"]);
    assert_eq!((r.code, r.out.as_str()), (1, ""));
    assert!(r.err.contains("型エラー"), "{}", r.err);
    // 仕様の表示は `--root`（既定は現在のディレクトリ）の下でモジュールを辿る（同一ファイル判定を含む）。
    let r = sigil(&d, &["spec", "smoke/core.sigil"]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(
        r.out
            .starts_with("モジュール smoke.core\n  出力先: サーバー\n"),
        "{}",
        r.out
    );
    for name in ["answer", "greet", "show"] {
        assert!(
            r.out.contains(&format!("関数 {name}（非公開）\n")),
            "{}",
            r.out
        );
    }
}

#[test]
fn pure_console_and_fs_read_runs_agree_on_every_os() {
    let d = workdir("run");
    // `run` は戻り値を標準出力へ書く。純粋計算は 1〜9 の二乗の和 285 を 256 で割った余り 29。
    let r = sigil(&d, &["run", "smoke/core.sigil", "answer"]);
    assert_eq!((r.code, r.out.as_str()), (0, "29\n"), "{}", r.err);
    let r = sigil(&d, &["run", "smoke/core.sigil", "greet"]);
    assert_eq!(
        (r.code, r.out.as_str()),
        (0, "こんにちは\nSigil\n()\n"),
        "{}",
        r.err
    );
    let r = sigil(&d, &["run", "smoke/core.sigil", "show", "data.txt"]);
    assert_eq!(
        (r.code, r.out.as_str()),
        (0, "data-line\n\n()\n"),
        "{}",
        r.err
    );
    let r = sigil(&d, &["run", "smoke/core.sigil", "show", "missing.txt"]);
    assert_eq!(
        (r.code, r.out.as_str()),
        (0, "読めなかった\n()\n"),
        "{}",
        r.err
    );
}

#[test]
fn std_os_run_is_explicit_on_unsupported_os() {
    let d = workdir("osuse");
    let r = sigil(&d, &["run", "smoke/osuse.sigil", "real_clock_ok"]);
    if LINUX_X86_64 {
        assert_eq!((r.code, r.out.as_str()), (0, "true\n"), "{}", r.err);
    } else {
        // 黙った失敗（`false` や異常停止の終了コード 70）ではなく、「未対応」の明示エラーで終了コード 1。
        assert_eq!((r.code, r.out.as_str()), (1, ""), "{}", r.err);
        assert!(
            r.err.contains("未対応") && r.err.contains("std.os"),
            "{}",
            r.err
        );
    }
}

#[test]
fn native_build_is_explicit_on_unsupported_os() {
    if LINUX_X86_64 {
        return; // ネイティブ出力は cc が要る。Linux では別の試験（native_*）が受け持つ。
    }
    let d = workdir("build");
    let out = if cfg!(windows) { "out.exe" } else { "out.bin" };
    let r = sigil(&d, &["build", "smoke/core.sigil", "answer", "-o", out]);
    assert_eq!((r.code, r.out.as_str()), (1, ""), "{}", r.err);
    assert!(
        r.err.contains("Linux x86_64") && r.err.contains("使えません"),
        "{}",
        r.err
    );
    assert!(r.err.contains("--emit js"), "{}", r.err);
    assert!(!d.join(out).exists(), "失敗したのに出力が残った");
}

// --- lsp ---

struct Client {
    child: Child,
    stdin: Option<ChildStdin>,
    out: Receiver<Frame>,
}

const WAIT: Duration = Duration::from_secs(30);

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Client {
    fn start() -> Client {
        let mut child = Command::new(env!("CARGO_BIN_EXE_sigil"))
            .arg("lsp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take();
        let mut rd = BufReader::new(child.stdout.take().unwrap());
        let (tx, out) = channel();
        std::thread::spawn(move || loop {
            let f = read_frame(&mut rd, MAX_BODY);
            let end = matches!(f, Frame::Eof | Frame::Broken(_));
            if tx.send(f).is_err() || end {
                break;
            }
        });
        Client { child, stdin, out }
    }

    fn send(&mut self, v: Value) {
        let body = v.to_json();
        let w = self.stdin.as_mut().unwrap();
        w.write_all(format!("Content-Length: {}\r\n\r\n{body}", body.len()).as_bytes())
            .unwrap();
        w.flush().unwrap();
    }

    fn recv(&mut self) -> Value {
        match self.out.recv_timeout(WAIT) {
            Ok(Frame::Body(b)) => parse(std::str::from_utf8(&b).unwrap()).unwrap(),
            f => panic!("本文が来ない: {f:?}"),
        }
    }

    fn request(&mut self, id: i64, method: &str, params: Value) {
        self.send(obj(vec![
            ("jsonrpc", "2.0".into()),
            ("id", id.into()),
            ("method", method.into()),
            ("params", params),
        ]));
    }

    fn notify(&mut self, method: &str, params: Value) {
        self.send(obj(vec![
            ("jsonrpc", "2.0".into()),
            ("method", method.into()),
            ("params", params),
        ]));
    }

    fn open(&mut self, path: &Path, text: &str) {
        let doc = obj(vec![
            ("uri", path_to_uri(path).into()),
            ("languageId", "sigil".into()),
            ("version", 1i64.into()),
            ("text", text.into()),
        ]);
        self.notify("textDocument/didOpen", obj(vec![("textDocument", doc)]));
    }

    /// 次の `publishDiagnostics` の (URI, 診断の件数)。
    fn publish(&mut self) -> (String, usize) {
        let m = self.recv();
        assert_eq!(
            m.get("method").and_then(Value::as_str),
            Some("textDocument/publishDiagnostics"),
            "{m}"
        );
        let p = m.get("params").unwrap();
        let uri = p.get("uri").and_then(Value::as_str).unwrap().to_string();
        let n = p
            .get("diagnostics")
            .and_then(Value::as_array)
            .unwrap()
            .len();
        (uri, n)
    }

    fn exit_code(&mut self) -> i32 {
        let t = Instant::now();
        loop {
            if let Some(st) = self.child.try_wait().unwrap() {
                return st.code().unwrap_or(-1);
            }
            assert!(t.elapsed() < WAIT, "終了しない");
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

#[test]
fn lsp_initialize_diagnostics_shutdown_agree_on_every_os() {
    let d = workdir("lsp");
    let mut c = Client::start();
    let caps = obj(vec![("general", obj(vec![]))]);
    c.request(
        1,
        "initialize",
        obj(vec![
            ("capabilities", caps),
            ("rootUri", path_to_uri(&d).into()),
        ]),
    );
    let init = c.recv();
    assert_eq!(init.get("id").and_then(Value::as_i64), Some(1), "{init}");
    assert!(
        init.get("result")
            .and_then(|r| r.get("capabilities"))
            .is_some(),
        "{init}"
    );
    c.notify("initialized", obj(vec![]));
    // 正しい文書には診断がなく、型エラーのある文書には診断が付く（診断の応答があること）。
    c.open(&d.join("smoke/core.sigil"), CORE);
    let (uri, n) = c.publish();
    assert!(uri.ends_with("/smoke/core.sigil"), "{uri}");
    assert_eq!(n, 0);
    c.open(&d.join("smoke/bad.sigil"), BAD);
    let (uri, n) = c.publish();
    assert!(uri.ends_with("/smoke/bad.sigil"), "{uri}");
    assert!(n >= 1, "型エラーの診断が付かない");
    c.request(2, "shutdown", Value::Null);
    let m = c.recv();
    assert_eq!(m.get("id").and_then(Value::as_i64), Some(2), "{m}");
    c.notify("exit", Value::Null);
    drop(c.stdin.take());
    assert_eq!(c.exit_code(), 0);
}
