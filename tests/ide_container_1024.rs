//! Issue #1024（H4e）: IDE 用 Docker イメージ（`docker/ide/Dockerfile`。ADR 0093 決定 4）を、`FROM scratch`・非 root 65532:65532 の
//! 単一コンテナとしてビルド・起動し、3 画面（クライアントの配信・仕様表示・仕様差分・検証結果）に届くこと、安全境界・上限が
//! コンテナ内でも弱まらないこと（許可ディレクトリは明示のマウントだけ）を確かめる。
//!
//! `docker` が要るため通常は `#[ignore]`。CI の `ide-container` ジョブ（Pull Request で実行）が明示的に実行する。
//! `cargo test --test ide_container_1024 -- --ignored --nocapture`
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, Instant};

fn docker(args: &[&str]) -> Output {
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

struct Cleanup {
    containers: Vec<String>,
    image: String,
    dir: PathBuf,
}

impl Drop for Cleanup {
    fn drop(&mut self) {
        for c in &self.containers {
            let _ = docker(&["rm", "-f", c]);
        }
        let _ = docker(&["rmi", "-f", &self.image]);
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

struct Reply {
    status: u16,
    body: String,
}

fn get(port: u16, target: &str) -> std::io::Result<Reply> {
    let mut s = TcpStream::connect(("127.0.0.1", port))?;
    s.set_read_timeout(Some(Duration::from_secs(20)))?;
    write!(
        s,
        "GET {target} HTTP/1.1\r\nHost: local\r\nConnection: close\r\nContent-Length: 0\r\n\r\n"
    )?;
    let mut raw = Vec::new();
    let _ = s.read_to_end(&mut raw);
    let text = String::from_utf8_lossy(&raw).into_owned();
    let (head, body) = text
        .split_once("\r\n\r\n")
        .ok_or_else(|| std::io::Error::other("応答にヘッダーの終わりがない"))?;
    let status = head
        .split_whitespace()
        .nth(1)
        .and_then(|c| c.parse().ok())
        .ok_or_else(|| std::io::Error::other(format!("状態行が読めない: {head}")))?;
    Ok(Reply {
        status,
        body: body.to_string(),
    })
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
        match get(port, "/") {
            Ok(r) if r.status == 200 => return,
            other => {
                let running = docker_ok(&["inspect", "-f", "{{.State.Running}}", container]);
                if running.trim() != "true" || Instant::now() > deadline {
                    let logs = docker(&["logs", container]);
                    panic!(
                        "コンテナが応答しない（running={}、直近の結果 {:?}）:\n{}{}",
                        running.trim(),
                        other.map(|r| r.status),
                        String::from_utf8_lossy(&logs.stdout),
                        String::from_utf8_lossy(&logs.stderr)
                    );
                }
                std::thread::sleep(Duration::from_millis(200));
            }
        }
    }
}

#[test]
#[ignore]
fn ide_image_builds_and_serves_the_three_screens_with_bounds_intact() {
    // docker が使えない環境では失敗とする（読み飛ばさない）。
    eprintln!("{}", docker_ok(&["--version"]).trim());
    let id = std::process::id();
    let dir = std::env::temp_dir().join(format!("sigil_ide1024_{id}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let cleanup = Cleanup {
        containers: vec![
            format!("sigil-ide1024-a-{id}"),
            format!("sigil-ide1024-b-{id}"),
        ],
        image: format!("sigil-ide1024-{id}"),
        dir: dir.clone(),
    };
    // 許可ディレクトリとしてマウントする作業ディレクトリ。非 root（65532）が読めるようにする。
    let ws = dir.join("ws");
    write(&ws.join("m.sigil"), &module_src("m", 1));
    write(&ws.join("v1/m.sigil"), &module_src("m", 1));
    write(&ws.join("v2/m.sigil"), &module_src("m", 2));
    // マウントの外（ホストの別の場所）。リンクでの脱出を試す。
    write(&dir.join("outside/secret.sigil"), "module secret\n");
    std::os::unix::fs::symlink(dir.join("outside"), ws.join("link")).unwrap();
    Command::new("chmod")
        .args(["-R", "a+rX", dir.to_str().unwrap()])
        .status()
        .unwrap();

    docker_ok(&[
        "build",
        "-f",
        "docker/ide/Dockerfile",
        "-t",
        &cleanup.image,
        env!("CARGO_MANIFEST_DIR"),
    ]);
    // 非 root・scratch（シェルも外部コマンドも無い）
    let user = docker_ok(&["inspect", "-f", "{{.Config.User}}", &cleanup.image]);
    assert_eq!(user.trim(), "65532:65532");

    // 明示のマウント（読み取り専用）で起動する。公開はホストのループバックだけ。
    let mount = format!("{}:/workspace:ro", ws.to_str().unwrap());
    let a = &cleanup.containers[0];
    docker_ok(&[
        "run",
        "-d",
        "--init",
        "--name",
        a,
        "-p",
        "127.0.0.1::8080",
        "-v",
        &mount,
        &cleanup.image,
    ]);
    let port = publish_port(a);
    wait_ready(a, port);

    // クライアントの配信（js 既定）
    let page = get(port, "/").unwrap();
    assert_eq!(page.status, 200);
    assert!(
        page.body.contains("app.mjs") || page.body.contains("boot.mjs"),
        "{}",
        page.body
    );
    assert_eq!(get(port, "/app.mjs").unwrap().status, 200);
    // 画面 1・2・3 の API（仕様表示・仕様差分・検証結果）
    let ws_list = get(port, "/api/workspace?dir=0").unwrap();
    assert_eq!(ws_list.status, 200, "{}", ws_list.body);
    assert!(ws_list.body.contains("v1/m.sigil"), "{}", ws_list.body);
    let view = get(
        port,
        &format!(
            "/api/spec_view?req={}",
            enc(r#"{"dir":0,"path":"m.sigil"}"#)
        ),
    )
    .unwrap();
    assert_eq!(view.status, 200, "{}", view.body);
    let diff = get(
        port,
        &format!(
            "/api/spec_diff?req={}",
            enc(r#"{"dir":0,"a":"v1","b":"v2"}"#)
        ),
    )
    .unwrap();
    assert_eq!(diff.status, 200, "{}", diff.body);
    assert!(diff.body.contains("TypeCheck"), "{}", diff.body);
    let ver = get(
        port,
        &format!(
            "/api/verification?req={}",
            enc(r#"{"dir":0,"snapshot":"v1"}"#)
        ),
    )
    .unwrap();
    assert_eq!(ver.status, 200, "{}", ver.body);
    assert!(ver.body.contains("Unverified"), "{}", ver.body);
    assert!(!ver.body.contains("Proved"), "{}", ver.body);

    // 境界: '..'・絶対パス・マウント外へのリンクは、コンテナ内でも 403
    for p in [
        "../outside/secret.sigil",
        "/etc/passwd",
        "link/secret.sigil",
    ] {
        let r = get(port, &format!("/api/spec?dir=0&path={}", enc(p))).unwrap();
        assert_eq!(r.status, 403, "{p}: {}", r.body);
        assert!(!r.body.contains("secret"), "{p}: {}", r.body);
    }
    assert_eq!(get(port, "/api/workspace?dir=1").unwrap().status, 403);
    // 書き込み・任意コマンドの経路が無い（GET 以外は 405）
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(
        s,
        "POST /api/spec HTTP/1.1\r\nHost: x\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    let mut t = String::new();
    s.read_to_string(&mut t).unwrap();
    assert!(t.starts_with("HTTP/1.1 405"), "{t}");

    // docker stop は（--init で）速やかに終わる
    let started = Instant::now();
    docker_ok(&["stop", "-t", "10", a]);
    assert!(
        started.elapsed() < Duration::from_secs(9),
        "停止が遅い: {:?}",
        started.elapsed()
    );

    // マウント無し: 許可ディレクトリは空の /workspace だけ。広い範囲は既定で許さない。
    let b = &cleanup.containers[1];
    docker_ok(&[
        "run",
        "-d",
        "--init",
        "--name",
        b,
        "-p",
        "127.0.0.1::8080",
        &cleanup.image,
    ]);
    let pb = publish_port(b);
    wait_ready(b, pb);
    let empty = get(pb, "/api/workspace?dir=0").unwrap();
    assert_eq!(empty.status, 200, "{}", empty.body);
    assert!(empty.body.contains("\"total_files\":0"), "{}", empty.body);
    for p in ["/etc/passwd", "../etc/passwd", "../../proc/self/environ"] {
        let r = get(pb, &format!("/api/spec?dir=0&path={}", enc(p))).unwrap();
        assert_eq!(r.status, 403, "{p}: {}", r.body);
    }
}
