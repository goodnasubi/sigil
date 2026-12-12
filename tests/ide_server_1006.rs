//! Issue #1006（H4a）。`ide/server.sigil` を評価器で起動し、生の HTTP で叩く。
//! 許可ディレクトリ外・`..`・絶対パス・シンボリックリンク越えの拒否、404/405、起動引数の拒否、走査上限を確かめる。
//! 並行上限（429）と 30 秒の時間切れはここでは試験しない（評価器は `process.run` を直列に行う。PR 本文の「未検証」を参照）。

use std::io::{Read, Write};
use std::net::TcpStream;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

extern "C" {
    fn mkfifo(path: *const std::os::raw::c_char, mode: u32) -> i32;
}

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
    std::fs::write(ws.join("z.sigil"), "zz").unwrap();
    std::fs::write(ws.join("sub/b.sigil"), "bbb").unwrap();
    std::fs::write(root.join("outside/s.txt"), "secret").unwrap();
    symlink(root.join("outside"), ws.join("link")).unwrap();
    symlink(root.join("outside/s.txt"), ws.join("flink")).unwrap();
    let fifo = std::ffi::CString::new(ws.join("fifo").to_str().unwrap()).unwrap();
    assert_eq!(unsafe { mkfifo(fifo.as_ptr(), 0o600) }, 0);
    let compiler = root.join("fake.sh");
    std::fs::write(&compiler, "#!/bin/sh\n[ -f \"$0.slow\" ] && sleep 3\n[ -f \"$0.fail\" ] && { echo oops; echo err-detail >&2; exit 1; }\n[ -f \"$0.failbig\" ] && { head -c 10000 /dev/zero | tr '\\0' x >&2; exit 1; }\n[ -f \"$0.failbin\" ] && { printf '\\377\\376bad' >&2; echo fallback; exit 1; }\n[ -f \"$0.failempty\" ] && exit 1\n[ -f \"$0.nonjson\" ] && { echo not-json; exit 0; }\n[ -f \"$0.big\" ] && { head -c 17000000 /dev/zero; exit 0; }\n[ -f \"$0.hang\" ] && sleep 40\nprintf '{\"spec\":true,\"args\":\"%s\",\"pwd\":\"%s\"}' \"$*\" \"$PWD\"\n").unwrap();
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
        .env("SIGIL_WORKERS", "8")
        .stdin(Stdio::null());
    let _ = f;
    c
}

/// 試験が途中で落ちてもサーバーを残さない。
struct Server(Child);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn start(f: &Fixture) -> (Server, u16) {
    start_with(f, &[])
}

fn start_with(f: &Fixture, more_dirs: &[&str]) -> (Server, u16) {
    let mut args = vec!["--allow-dir", f.ws.to_str().unwrap()];
    for d in more_dirs {
        args.push("--allow-dir");
        args.push(d);
    }
    args.extend(["--compiler", f.compiler.to_str().unwrap(), "--port", "0"]);
    let mut c = server_cmd(f, &args, f.compiler.to_str().unwrap());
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
    (Server(child), port)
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
    let (_srv, port) = start(&f);
    let r = |t: &str| get(port, t).0;
    let (st, body) = get(port, "/api/spec?dir=0&path=a.sigil");
    assert_eq!(st, 200);
    assert!(
        body.starts_with("{\"dir\":0,\"path\":\"a.sigil\",\"spec\":{\"spec\":true"),
        "{body}"
    );
    // コンパイラへ渡る引数と cwd は固定の形（spec --json --root <dir> <絶対パス>）
    let ws = f.ws.to_str().unwrap();
    assert!(
        body.contains(&format!("spec --json --root {ws} {ws}/a.sigil")),
        "{body}"
    );
    assert!(body.contains(&format!("\"pwd\":\"{ws}\"")), "{body}");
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
    assert_eq!(r("/api/spec?dir=0&path=sub"), 403, "directory");
    assert_eq!(r("/api/spec?dir=0&path=fifo"), 403, "fifo");
    assert_eq!(r("/api/spec?path=a.sigil"), 403, "dir required");
    assert_eq!(r("/api/spec?dir=3&path=a.sigil"), 403);
    assert_eq!(r("/api/spec?dir=0"), 403);
    assert_eq!(r("/other"), 404);
    let (_, body) = get(port, "/api/spec?dir=0&path=..%2Fx");
    assert!(
        body.starts_with("{\"error\":{\"code\":\"FORBIDDEN\",\"message\":\""),
        "{body}"
    );
    assert!(
        !body.contains(".."),
        "the error never echoes the input: {body}"
    );
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(
        s,
        "POST /api/spec HTTP/1.1\r\nHost: x\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    assert_eq!(parse(&mut s).0, 405);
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
    assert_eq!(
        ok(&["--allow-dir", ws, "--allow-dir", ws, "--compiler", c]),
        Some(2),
        "duplicate dir"
    );
    assert_eq!(
        ok(&["--allow-dir", ws, "--compiler", c, "--compiler", c]),
        Some(2),
        "duplicate compiler"
    );
    assert_eq!(
        ok(&[
            "--allow-dir",
            ws,
            "--compiler",
            c,
            "--port",
            "1",
            "--port",
            "2"
        ]),
        Some(2),
        "duplicate port"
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

#[test]
fn refuses_to_start_with_too_few_workers() {
    let f = fixture("workers");
    let c = f.compiler.to_str().unwrap();
    let args = [
        "--allow-dir",
        f.ws.to_str().unwrap(),
        "--compiler",
        c,
        "--port",
        "0",
    ];
    for w in ["", "4", "5", "x", "-8", "+8", "3000000000", "99999999999"] {
        let out = server_cmd(&f, &args, c)
            .env("SIGIL_WORKERS", w)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .output()
            .unwrap();
        assert_eq!(
            String::from_utf8_lossy(&out.stdout).trim(),
            "7",
            "workers={w:?}"
        );
    }
    let _ = std::fs::remove_dir_all(&f.root);
}

/// ネイティブビルドで、同時 5 件目が待たされず 429 になる（ADR 0088 決定 5・7）。ワーカー数は配備条件の境界値 6。
#[test]
fn native_fifth_concurrent_request_gets_429_immediately() {
    let f = fixture("native");
    std::fs::write(format!("{}.slow", f.compiler.display()), "").unwrap();
    let bin = f.root.join("ide_native");
    let st = Command::new(env!("CARGO_BIN_EXE_sigil"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(["build", "--raw-argv", "ide/server.sigil", "main", "-o"])
        .arg(&bin)
        .status()
        .unwrap();
    assert!(st.success());
    let c = f.compiler.to_str().unwrap();
    let mut cmd = Command::new(&bin);
    cmd.args([
        "--allow-dir",
        f.ws.to_str().unwrap(),
        "--compiler",
        c,
        "--port",
        "0",
    ])
    .env("SIGIL_PROCESS_ALLOW", c)
    .env("SIGIL_WORKERS", "6")
    .env_remove("SIGIL_PROCESS_MAX")
    .stdout(Stdio::piped())
    .stderr(Stdio::null());
    let mut child = cmd.spawn().unwrap();
    let mut out = child.stdout.take().unwrap();
    let srv = Server(child);
    let mut line = Vec::new();
    let mut b = [0u8; 1];
    while out.read(&mut b).unwrap() == 1 && b[0] != b'\n' {
        line.push(b[0]);
    }
    let port: u16 = String::from_utf8(line).unwrap().trim().parse().unwrap();
    let t0 = std::time::Instant::now();
    let hs: Vec<_> = (0..5)
        .map(|_| {
            std::thread::spawn(move || {
                let t = std::time::Instant::now();
                (get(port, "/api/spec?dir=0&path=a.sigil").0, t.elapsed())
            })
        })
        .collect();
    let rs: Vec<_> = hs.into_iter().map(|h| h.join().unwrap()).collect();
    let n429: Vec<_> = rs.iter().filter(|r| r.0 == 429).collect();
    assert_eq!(rs.iter().filter(|r| r.0 == 200).count(), 4, "{rs:?}");
    assert_eq!(n429.len(), 1, "{rs:?}");
    assert!(n429[0].1 < std::time::Duration::from_secs(2), "{rs:?}");
    assert!(t0.elapsed() < std::time::Duration::from_secs(30));
    drop(srv);
    let _ = std::fs::remove_dir_all(&f.root);
}

fn marker(f: &Fixture, name: &str, on: bool) {
    let p = format!("{}.{name}", f.compiler.display());
    if on {
        std::fs::write(p, "").unwrap();
    } else {
        let _ = std::fs::remove_file(p);
    }
}

/// コンパイラの結果の写し: 非 0 終了は 422、出力が 16 MiB を超えれば 502。
#[test]
fn maps_compiler_failure_and_oversized_output() {
    let f = fixture("map");
    let (_srv, port) = start(&f);
    marker(&f, "fail", true);
    let (st, body) = get(port, "/api/spec?dir=0&path=a.sigil");
    assert_eq!(st, 422);
    assert!(
        body.starts_with("{\"error\":{\"code\":\"SPEC_FAILED\",\"message\":"),
        "{body}"
    );
    assert!(
        body.contains("\"detail\":\"err-detail\\u000a\"}}"),
        "stderr first: {body}"
    );
    marker(&f, "fail", false);
    marker(&f, "failbig", true);
    let (st, body) = get(port, "/api/spec?dir=0&path=a.sigil");
    assert_eq!(st, 422);
    let detail = body.split("\"detail\":\"").nth(1).unwrap();
    assert_eq!(
        detail.trim_end_matches("\"}}").len(),
        4096,
        "detail is capped at 4 KiB"
    );
    marker(&f, "failbig", false);
    marker(&f, "failbin", true);
    let (st, body) = get(port, "/api/spec?dir=0&path=a.sigil");
    assert_eq!(st, 422);
    assert!(
        body.contains("\"detail\":\"fallback\\u000a\"}}"),
        "invalid-UTF-8 stderr falls back to stdout: {body}"
    );
    marker(&f, "failbin", false);
    marker(&f, "failempty", true);
    let (st, body) = get(port, "/api/spec?dir=0&path=a.sigil");
    assert_eq!(st, 422);
    assert!(body.ends_with("\"detail\":\"\"}}"), "empty detail: {body}");
    marker(&f, "failempty", false);
    marker(&f, "nonjson", true);
    let (st, body) = get(port, "/api/spec?dir=0&path=a.sigil");
    assert_eq!(st, 502);
    assert!(body.contains("\"code\":\"INVALID_SPEC_JSON\""), "{body}");
    marker(&f, "nonjson", false);
    marker(&f, "big", true);
    // 17 MB を読んで上限超過を判定する経路。負荷が高いと全体が 30 秒の時間制限（504）に当たることがある
    // （CI で約 30.8 秒の失敗が 3 回。Issue #1150、#1147 の監査）。この試験が確かめるのは 502 への写し方で、
    // 速さではないので、時間切れの 504 だけは 1 回やり直す。ほかの状態は 1 回目のまま判定する。
    let (mut st, mut body) = get(port, "/api/spec?dir=0&path=a.sigil");
    if st == 504 && body.contains("\"code\":\"ANALYSIS_TIMEOUT\"") {
        eprintln!("big: 時間切れ（504）だったので 1 回やり直す");
        (st, body) = get(port, "/api/spec?dir=0&path=a.sigil");
    }
    assert_eq!(st, 502, "{body}");
    assert!(body.contains("\"code\":\"RESPONSE_TOO_LARGE\""), "{body}");
    marker(&f, "big", false);
    assert_eq!(get(port, "/api/spec?dir=0&path=a.sigil").0, 200);
    let _ = std::fs::remove_dir_all(&f.root);
}

/// 30 秒を超えるコンパイラは 504（時間切れ）。約 31 秒かかる。
#[test]
fn compiler_timeout_is_504() {
    let f = fixture("timeout");
    let (_srv, port) = start(&f);
    marker(&f, "hang", true);
    let t = std::time::Instant::now();
    let (st, body) = get(port, "/api/spec?dir=0&path=a.sigil");
    assert_eq!(st, 504);
    assert!(body.contains("\"code\":\"ANALYSIS_TIMEOUT\""), "{body}");
    assert!(t.elapsed() >= std::time::Duration::from_secs(29));
    assert!(
        t.elapsed() < std::time::Duration::from_secs(40),
        "{:?}",
        t.elapsed()
    );
    marker(&f, "hang", false);
    let _ = std::fs::remove_dir_all(&f.root);
}

#[test]
fn serves_several_allowed_directories() {
    let f = fixture("multi");
    let ws2 = f.root.join("ws2");
    std::fs::create_dir_all(&ws2).unwrap();
    std::fs::write(ws2.join("b.sigil"), "y").unwrap();
    let (_srv, port) = start_with(&f, &[ws2.to_str().unwrap()]);
    assert_eq!(get(port, "/api/spec?dir=1&path=b.sigil").0, 200);
    assert_eq!(get(port, "/api/spec?dir=0&path=b.sigil").0, 404);
    assert_eq!(get(port, "/api/spec?dir=1&path=a.sigil").0, 404);
    assert_eq!(get(port, "/api/spec?dir=2&path=a.sigil").0, 403);
    let _ = std::fs::remove_dir_all(&f.root);
}

/// 起動時の走査上限: 総バイト数 50 MiB・深さ 32・空ディレクトリ 1,001 個（ディレクトリも 1 件として数える）。
#[test]
fn scan_limits_bytes_depth_and_empty_directories() {
    let f = fixture("scan2");
    let c = f.compiler.to_str().unwrap();
    let run = |d: &Path| {
        exit_code(
            &f,
            &[
                "--allow-dir",
                d.to_str().unwrap(),
                "--compiler",
                c,
                "--port",
                "0",
            ],
            c,
        )
    };
    let fat = f.root.join("fat");
    std::fs::create_dir_all(&fat).unwrap();
    for i in 0..2 {
        std::fs::File::create(fat.join(format!("f{i}")))
            .unwrap()
            .set_len(30 * 1024 * 1024)
            .unwrap();
    }
    assert_eq!(run(&fat), Some(3));
    let deep = f.root.join("deep");
    let mut p = deep.clone();
    for _ in 0..34 {
        p = p.join("d");
    }
    std::fs::create_dir_all(&p).unwrap();
    assert_eq!(run(&deep), Some(3));
    let links = f.root.join("links");
    std::fs::create_dir_all(&links).unwrap();
    for i in 0..1001 {
        symlink("/nonexistent", links.join(format!("l{i}"))).unwrap();
    }
    assert_eq!(run(&links), Some(3), "symlinks are counted too");
    let dirs = f.root.join("dirs");
    for i in 0..1001 {
        std::fs::create_dir_all(dirs.join(format!("d{i}"))).unwrap();
    }
    assert_eq!(run(&dirs), Some(3));
    let _ = std::fs::remove_dir_all(&f.root);
}

/// 親ディレクトリの一覧読みは 5,000 件まで。順序は OS 依存で境界ちょうどは固定できないため、主張は「後ろの対象が可にならない（200 と 403 の両方が出る）」までと弱い。
/// 要求は 510 件（200 の分は偽コンパイラを起動する）。重く不安定になる場合は刻みを粗くしてよい。
/// 起動後に 5,100 件に育ったディレクトリでは、後ろの対象が可にならない。
#[test]
fn listing_is_capped_at_5000_entries() {
    let f = fixture("cap");
    let (_srv, port) = start(&f);
    let big = f.ws.join("grown");
    std::fs::create_dir_all(&big).unwrap();
    for i in 0..5100 {
        std::fs::write(big.join(format!("f{i}")), "").unwrap();
    }
    let (mut ok, mut forbidden) = (0, 0);
    for i in (0..5100).step_by(10) {
        match get(port, &format!("/api/spec?dir=0&path=grown%2Ff{i}")).0 {
            200 => ok += 1,
            403 => forbidden += 1,
            other => panic!("unexpected {other}"),
        }
    }
    assert!(ok > 0 && forbidden > 0, "ok={ok} forbidden={forbidden}");
    let _ = std::fs::remove_dir_all(&f.root);
}

/// `GET /api/workspace`: 起動時のスナップショット（通常ファイルのみ・相対パスの辞書順）。起動後の増減は反映しない。
#[test]
fn workspace_snapshot_is_taken_at_startup() {
    let f = fixture("snap");
    let (_srv, port) = start(&f);
    let expect = "{\"dir\":0,\"total_files\":3,\"total_bytes\":6,\"files\":[{\"path\":\"a.sigil\",\"bytes\":1},{\"path\":\"sub/b.sigil\",\"bytes\":3},{\"path\":\"z.sigil\",\"bytes\":2}]}";
    let (st, body) = get(port, "/api/workspace?dir=0");
    assert_eq!((st, body.as_str()), (200, expect));
    std::fs::write(f.ws.join("later.sigil"), "new").unwrap();
    assert_eq!(
        get(port, "/api/workspace?dir=0").1,
        expect,
        "no growth after startup"
    );
    assert_eq!(get(port, "/api/workspace?dir=1").0, 403);
    assert_eq!(get(port, "/api/workspace").0, 403);
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(s, "POST /api/workspace?dir=0 HTTP/1.1\r\nHost: x\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
    assert_eq!(parse(&mut s).0, 405);
    let _ = std::fs::remove_dir_all(&f.root);
}
