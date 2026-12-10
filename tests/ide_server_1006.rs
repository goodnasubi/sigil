//! Issue #1006（H4a）。`ide/server.sigil` を評価器で起動し、生の HTTP で叩く。
//! 許可ディレクトリ外・`..`・絶対パス・シンボリックリンク越えの拒否、404/405、起動引数の拒否、走査上限を確かめる。
//! 並行上限（429）と 30 秒の時間切れはここでは試験しない（評価器は `process.run` を直列に行う。PR 本文の「未検証」を参照）。

use std::io::{Read, Write};
use std::net::TcpStream;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

struct Fixture {
    root: PathBuf,
    ws: PathBuf,
    compiler: PathBuf,
}

fn fixture(tag: &str) -> Fixture {
    let root = std::env::temp_dir().join(format!("sigil_ide_1006_{}_{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let ws = root.join("ws");
    std::fs::create_dir_all(ws.join("sub")).unwrap();
    std::fs::create_dir_all(root.join("outside")).unwrap();
    std::fs::write(ws.join("a.sigil"), "x").unwrap();
    std::fs::write(root.join("outside/s.txt"), "secret").unwrap();
    symlink(root.join("outside"), ws.join("link")).unwrap();
    symlink(root.join("outside/s.txt"), ws.join("flink")).unwrap();
    let compiler = root.join("fake.sh");
    std::fs::write(&compiler, "#!/bin/sh\necho '{\"spec\":true}'\n").unwrap();
    std::fs::set_permissions(&compiler, std::fs::Permissions::from_mode(0o755)).unwrap();
    Fixture { root, ws, compiler }
}

fn server_cmd(f: &Fixture, extra: &[&str], allow: &str) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_sigil"));
    c.current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(["run", "--raw-argv", "ide/server.sigil", "main"])
        .args(extra)
        .env("SIGIL_PROCESS_ALLOW", allow)
        .env_remove("SIGIL_PROCESS_MAX")
        .stdin(Stdio::null());
    let _ = f;
    c
}

fn start(f: &Fixture) -> (Child, u16) {
    let mut c = server_cmd(
        f,
        &[
            "--allow-dir",
            f.ws.to_str().unwrap(),
            "--compiler",
            f.compiler.to_str().unwrap(),
            "--port",
            "0",
        ],
        f.compiler.to_str().unwrap(),
    );
    let mut child = c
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
    (child, port)
}

fn get(port: u16, target: &str) -> (u16, String) {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(
        s,
        "GET {target} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    parse(&mut s)
}

fn parse(s: &mut TcpStream) -> (u16, String) {
    let mut buf = Vec::new();
    s.read_to_end(&mut buf).unwrap();
    let text = String::from_utf8_lossy(&buf).to_string();
    let status = text[9..12].parse().unwrap();
    let body = text.split("\r\n\r\n").nth(1).unwrap_or("").to_string();
    (status, body)
}

#[test]
fn serves_spec_and_rejects_escapes() {
    let f = fixture("serve");
    let (mut child, port) = start(&f);
    let r = |t: &str| get(port, t).0;
    let (st, body) = get(port, "/api/spec?dir=0&path=a.sigil");
    assert_eq!(st, 200);
    assert!(body.contains("\"spec\":true"), "{body}");
    for bad in [
        "path=..%2Foutside%2Fs.txt",
        "path=%2Fetc%2Fpasswd",
        "path=link%2Fs.txt",
        "path=flink",
        "path=sub%2F..%2Fa.sigil",
        "path=.%2Fa.sigil",
        "path=",
    ] {
        assert_eq!(r(&format!("/api/spec?dir=0&{bad}")), 403, "{bad}");
    }
    assert_eq!(r("/api/spec?dir=0&path=nope.sigil"), 404);
    assert_eq!(r("/api/spec?dir=3&path=a.sigil"), 403);
    assert_eq!(r("/api/spec?dir=0"), 403);
    assert_eq!(r("/other"), 404);
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(
        s,
        "POST /api/spec HTTP/1.1\r\nHost: x\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    assert_eq!(parse(&mut s).0, 405);
    child.kill().unwrap();
    let _ = child.wait();
    let _ = std::fs::remove_dir_all(&f.root);
}

/// `sigil run` は `main` の戻り値を標準出力へ出す（終了コードは 0）。起動を拒否したときはその値が唯一の出力になる。
fn exit_code(f: &Fixture, extra: &[&str], allow: &str) -> Option<i32> {
    let out = server_cmd(f, extra, allow)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).trim().parse().ok()
}

#[test]
fn refuses_bad_startup_arguments() {
    let f = fixture("args");
    let ws = f.ws.to_str().unwrap();
    let c = f.compiler.to_str().unwrap();
    let ok = |extra: &[&str]| exit_code(&f, extra, c);
    assert_eq!(
        ok(&["--allow-dir", ws, "--compiler", c, "--trust-base", "x"]),
        Some(2)
    );
    assert_eq!(ok(&["--allow-dir", "relative", "--compiler", c]), Some(2));
    assert_eq!(ok(&["--compiler", c]), Some(2));
    assert_eq!(
        ok(&["--allow-dir", ws, "--compiler", c, "--port", "70000"]),
        Some(2)
    );
    // コンパイラが許可表にない
    assert_eq!(
        exit_code(
            &f,
            &["--allow-dir", ws, "--compiler", c, "--port", "0"],
            "/bin/true"
        ),
        Some(4)
    );
    let _ = std::fs::remove_dir_all(&f.root);
}

#[test]
fn refuses_workspace_over_scan_limit() {
    let f = fixture("scan");
    let big = f.root.join("big");
    std::fs::create_dir_all(&big).unwrap();
    for i in 0..1001 {
        std::fs::write(Path::new(&big).join(format!("f{i}")), "").unwrap();
    }
    let c = f.compiler.to_str().unwrap();
    assert_eq!(
        exit_code(
            &f,
            &[
                "--allow-dir",
                big.to_str().unwrap(),
                "--compiler",
                c,
                "--port",
                "0"
            ],
            c
        ),
        Some(3)
    );
    let _ = std::fs::remove_dir_all(&f.root);
}
