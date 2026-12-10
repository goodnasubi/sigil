//! Issue #1028。IDE の要求全体の期限と、包みを加えた JSON 応答の上限を HTTP で確認する。
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");
const SOURCE: &str = include_str!("../ide/server.sigil");
const SPEC: &str = "/api/spec?dir=0&path=a.sigil";
const VIEW: &str = "/api/spec_view?req=%7B%22dir%22%3A0%2C%22path%22%3A%22a.sigil%22%7D";

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!("sigil_ide_1028_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("ws")).unwrap();
        fs::write(root.join("ws/a.sigil"), "").unwrap();
        Self(root)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Server(Child);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn get(port: u16, target: &str) -> (u16, String) {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(35)))
        .unwrap();
    write!(
        stream,
        "GET {target} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    let mut text = String::new();
    stream.read_to_string(&mut text).unwrap();
    let (head, body) = text.split_once("\r\n\r\n").unwrap();
    (head[9..12].parse().unwrap(), body.to_string())
}

fn start(scratch: &Scratch) -> (Server, u16) {
    let root = &scratch.0;
    let source = root.join("ide/server.sigil");
    let compiler = root.join("compiler");
    let bin = root.join("server");
    // コンパイラの実行順に時刻を進める。期限を使い切る状態を待機なしで再現する。
    let clock = format!(
        r#"
fn fixture_elapsed(marker: &String) -> Bool
  intent "偽コンパイラが経過時刻を知らせたか調べる"
  requires none
  ensures none
  effects fs
{{
  match Dir.open(&Path.new(&marker)) {{
    Ok(d) => {{
      let _ = d.close();
      return true;
    }}
    Err(_) => {{ return false; }}
  }}
}}

fn fixture_now() -> Option<Int>
  intent "偽コンパイラの実行順で制御した単調時刻"
  requires none
  ensures none
  effects clock, fs
{{
  let _ = clock.monotonic_nanos();
  if fixture_elapsed(&{:?}) {{
    return Some(60000000000);
  }}
  if fixture_elapsed(&{:?}) {{
    return Some(50000000000);
  }}
  if fixture_elapsed(&{:?}) {{
    return Some(30000000000);
  }}
  return Some(0);
}}
"#,
        root.join("checked"),
        root.join("specified"),
        root.join("expired")
    );
    assert_eq!(SOURCE.matches("clock.monotonic_nanos()").count(), 1);
    let mut patched = SOURCE
        .lines()
        .map(|line| {
            let effects = line.trim().strip_prefix("effects ").unwrap_or_default();
            if effects.split(", ").any(|effect| effect == "clock")
                && !effects.split(", ").any(|effect| effect == "fs")
            {
                format!("{line}, fs")
            } else {
                line.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
        .replace("clock.monotonic_nanos()", "fixture_now()");
    patched.push_str(&clock);
    fs::create_dir_all(root.join("ide")).unwrap();
    fs::write(&source, patched).unwrap();

    fs::write(
        &compiler,
        r#"#!/bin/sh
if [ -f "$0.early" ]; then
  case "$1" in
    spec) mkdir "${0%/*}/expired" ;;
    check) mkdir "${0%/*}/unexpected-check" ;;
  esac
fi
if [ -f "$0.advance" ]; then
  case "$1" in
    spec) mkdir "${0%/*}/specified" ;;
    check) mkdir "${0%/*}/checked" ;;
  esac
fi
case "$1" in
  spec)
    if [ -f "$0.payload" ]; then
      exec cat "$0.payload"
    fi
    printf '{"module":{"name":"m"},"items":[]}'
    ;;
  check) printf '{"checks":[]}' ;;
esac
"#,
    )
    .unwrap();
    fs::set_permissions(&compiler, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(Command::new(SIGIL)
        .args(["build", "--raw-argv", "--root"])
        .arg(root)
        .arg(&source)
        .args(["main", "-o"])
        .arg(&bin)
        .status()
        .unwrap()
        .success());

    let mut child = Command::new(bin)
        .arg("--allow-dir")
        .arg(root.join("ws"))
        .arg("--compiler")
        .arg(&compiler)
        .args(["--port", "0"])
        .env("SIGIL_PROCESS_ALLOW", &compiler)
        .env("SIGIL_WORKERS", "6")
        .env_remove("SIGIL_PROCESS_MAX")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let stdout = child.stdout.take().unwrap();
    let server = Server(child);
    let mut line = String::new();
    BufReader::new(stdout).read_line(&mut line).unwrap();
    let port = line.trim().parse().expect("port line");
    (server, port)
}

#[test]
fn limits_whole_request_and_wrapped_spec_response() {
    let scratch = Scratch::new();
    let (_server, port) = start(&scratch);
    let root = &scratch.0;
    // spec が残り時間を使い切った場合は check を起動しない。
    let early = root.join("compiler.early");
    fs::write(&early, "").unwrap();
    let (status, body) = get(port, VIEW);
    assert_eq!(status, 504, "{body}");
    assert!(body.contains("\"code\":\"ANALYSIS_TIMEOUT\""), "{body}");
    assert!(root.join("expired").is_dir());
    assert!(!root.join("unexpected-check").exists());
    fs::remove_file(early).unwrap();

    // spec が 20 秒、check が 10 秒を使う場合も、合計で期限に達する。
    let advance = root.join("compiler.advance");
    fs::write(&advance, "").unwrap();
    let (status, body) = get(port, VIEW);
    assert_eq!(status, 504, "{body}");
    assert!(body.contains("\"code\":\"ANALYSIS_TIMEOUT\""), "{body}");
    assert!(root.join("specified").is_dir());
    assert!(root.join("checked").is_dir());

    fs::remove_file(advance).unwrap();
    let (status, body) = get(port, VIEW);
    assert_eq!(status, 200, "{body}");
    assert_eq!(body, r#"{"module_name":"m","items":[],"checks":[]}"#);

    // 生の JSON はプロセス出力上限内。包みを足すと応答上限を 1 バイト超える。
    let wrapper_bytes = r#"{"dir":0,"path":"a.sigil","spec":}"#.len();
    let mut payload = vec![b' '; 16 * 1024 * 1024 - wrapper_bytes + 1];
    payload[..2].copy_from_slice(b"{}");
    let payload_file = root.join("compiler.payload");
    fs::write(&payload_file, &payload).unwrap();
    let (status, body) = get(port, SPEC);
    assert_eq!(status, 502, "応答は {} バイト", body.len());
    assert!(body.contains("\"code\":\"RESPONSE_TOO_LARGE\""), "{body}");

    // 上限ぴったりの応答は HTTP の応答上限でも拒否されない。
    payload.pop();
    fs::write(payload_file, payload).unwrap();
    let (status, body) = get(port, SPEC);
    assert_eq!(status, 200, "応答は {} バイト", body.len());
    assert_eq!(body.len(), 16 * 1024 * 1024);
    assert!(body.starts_with(r#"{"dir":0,"path":"a.sigil","spec":{}"#));
    assert!(body.ends_with('}'));
}
