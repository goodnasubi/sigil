//! Issue #947（P2-3、ADR 0041 決定 7 の 4）: `sigil build --target fullstack` の成果物を P1 コンテナ（`FROM scratch`、非 root
//! 65532:65532）で起動し、同一オリジンの静的配信と型付き API が完結することを自動化クライアントで確かめる。
//!
//! `docker` が要るため通常は `#[ignore]`。CI の `container` ジョブ（Pull Request で実行）が明示的に実行する。
//! `cargo test --test fullstack_container_947 -- --ignored`
//!
//! 確かめること: コンテナ内のサーバーが待ち受け（ホストへ公開した 1 つのポート＝1 つのオリジン）、そのオリジンから
//! クライアント成果物（`index.html`・`boot.mjs`・`app.mjs`。ホスト側で生成したファイルとバイト一致）と型付き API
//! （正常応答と、構文・型・欄の過不足・メソッド・未登録・上限超過の境界拒否）が返る。実ブラウザでの操作は含まない（別 Issue）。
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, Instant};

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");
const CLIENT: &str = include_str!("fullstack_911/client.sigil");
const SHARED: &str = include_str!("fullstack_911/shared_dto.sigil");
const SERVER: &str = include_str!("fullstack_container_947/server_main.sigil");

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

/// 後始末（失敗しても残さない）。
struct Cleanup {
    container: String,
    image: String,
    dir: PathBuf,
}

impl Drop for Cleanup {
    fn drop(&mut self) {
        let _ = docker(&["rm", "-f", &self.container]);
        let _ = docker(&["rmi", "-f", &self.image]);
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

struct Reply {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Reply {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
}

fn http(port: u16, method: &str, target: &str, body: &str) -> std::io::Result<Reply> {
    let mut s = TcpStream::connect(("127.0.0.1", port))?;
    s.set_read_timeout(Some(Duration::from_secs(10)))?;
    write!(
        s,
        "{method} {target} HTTP/1.1\r\nHost: local\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )?;
    let mut raw = Vec::new();
    let _ = s.read_to_end(&mut raw);
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| std::io::Error::other("応答にヘッダーの終わりがない"))?;
    let head = String::from_utf8_lossy(&raw[..split]).into_owned();
    let mut lines = head.lines();
    let status = lines
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|c| c.parse().ok())
        .ok_or_else(|| std::io::Error::other(format!("状態行が読めない: {head}")))?;
    let headers = lines
        .filter_map(|l| l.split_once(": "))
        .map(|(k, v)| (k.to_ascii_lowercase(), v.to_string()))
        .collect();
    Ok(Reply {
        status,
        headers,
        body: raw[split + 4..].to_vec(),
    })
}

fn build_fullstack(dir: &Path) {
    std::fs::create_dir_all(dir.join("app")).unwrap();
    std::fs::write(dir.join("app/client.sigil"), CLIENT).unwrap();
    std::fs::write(dir.join("app/shared_dto.sigil"), SHARED).unwrap();
    std::fs::write(dir.join("app/server_main.sigil"), SERVER).unwrap();
    let o = Command::new(SIGIL)
        .current_dir(dir)
        .args([
            "build",
            "--target",
            "fullstack",
            "--root",
            ".",
            "--client",
            "app/client.sigil",
            "start",
            "--server",
            "app/server_main.sigil",
            "serve_container",
            "-o",
            "dist",
        ])
        .output()
        .unwrap();
    assert!(
        o.status.success(),
        "fullstack の生成に失敗: {}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
}

#[test]
#[ignore]
fn fullstack_artifacts_serve_static_and_typed_api_same_origin_in_container() {
    // docker が使えない環境では失敗とする（読み飛ばさない）。
    let version = docker_ok(&["--version"]);
    eprintln!("{}", version.trim());

    let dir = std::env::temp_dir().join(format!("sigil_fs947_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let id = std::process::id();
    let cleanup = Cleanup {
        container: format!("sigil-fs947-{id}"),
        image: format!("sigil-fs947-{id}"),
        dir: dir.clone(),
    };

    build_fullstack(&dir);
    std::fs::write(
        dir.join("Dockerfile"),
        "FROM scratch\n\
         COPY dist/server/app /app\n\
         COPY dist/client /static\n\
         ENV STATIC_DIR=/static SIGIL_APP_HOST=0.0.0.0\n\
         EXPOSE 8080\n\
         USER 65532:65532\n\
         ENTRYPOINT [\"/app\"]\n",
    )
    .unwrap();
    docker_ok(&["build", "-t", &cleanup.image, dir.to_str().unwrap()]);
    // ホストのループバックの空きポートへ公開する（1 つのポート＝1 つのオリジン）。
    docker_ok(&[
        "run",
        "-d",
        "--name",
        &cleanup.container,
        "-p",
        "127.0.0.1::8080",
        &cleanup.image,
    ]);
    let mapping = docker_ok(&["port", &cleanup.container, "8080/tcp"]);
    let port: u16 = mapping
        .lines()
        .find(|l| l.starts_with("127.0.0.1:"))
        .and_then(|l| l.rsplit(':').next())
        .and_then(|p| p.trim().parse().ok())
        .unwrap_or_else(|| panic!("公開ポートが読めない: {mapping:?}"));

    // 起動を待つ（コンテナが落ちたら、ログを付けて失敗する）。
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        match http(port, "GET", "/", "") {
            Ok(r) if r.status == 200 => break,
            other => {
                let running =
                    docker_ok(&["inspect", "-f", "{{.State.Running}}", &cleanup.container]);
                if running.trim() != "true" || Instant::now() > deadline {
                    let logs = docker(&["logs", &cleanup.container]);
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

    // 静的配信: クライアント成果物は、ホストで生成したファイルとバイト一致で返る。
    for (target, file, mime) in [
        ("/", "index.html", "text/html; charset=utf-8"),
        ("/index.html", "index.html", "text/html; charset=utf-8"),
        ("/app.mjs", "app.mjs", "text/javascript; charset=utf-8"),
        ("/boot.mjs", "boot.mjs", "text/javascript; charset=utf-8"),
    ] {
        let r = http(port, "GET", target, "").unwrap();
        assert_eq!(r.status, 200, "{target}");
        assert_eq!(r.header("content-type"), Some(mime), "{target}");
        assert_eq!(r.header("x-content-type-options"), Some("nosniff"));
        assert!(r
            .header("content-security-policy")
            .is_some_and(|c| c.contains("script-src 'self'")));
        let want = std::fs::read(dir.join("dist/client").join(file)).unwrap();
        assert_eq!(r.body, want, "{target} がホストの成果物と一致しない");
    }
    // 同じオリジン（同じホスト・ポート）の型付き API: 正常系。
    let r = http(port, "POST", "/api/greet", r#"{"name":"ann"}"#).unwrap();
    assert_eq!(r.status, 200);
    assert_eq!(
        String::from_utf8_lossy(&r.body),
        r#"{"greeting":"hi ann","count":3}"#
    );
    // 境界拒否: 構文・型・欄の過不足・メソッド違い・未登録・上限超過。
    for (method, target, body, status) in [
        ("POST", "/api/greet", "{", 400),
        ("POST", "/api/greet", r#"{"name":1}"#, 422),
        ("POST", "/api/greet", r#"{"name":"a","x":1}"#, 422),
        ("GET", "/api/greet", "", 405),
        ("POST", "/api/other", "{}", 404),
    ] {
        let r = http(port, method, target, body).unwrap();
        assert_eq!(r.status, status, "{method} {target} {body}");
    }
    let big = format!(r#"{{"name":"{}"}}"#, "a".repeat(70_000));
    assert_eq!(http(port, "POST", "/api/greet", &big).unwrap().status, 413);
    // 試験の間、コンテナは動き続けている（落ちて別のプロセスが答えた、という読み違いを避ける）。
    let running = docker_ok(&["inspect", "-f", "{{.State.Running}}", &cleanup.container]);
    assert_eq!(running.trim(), "true");
    let user = docker_ok(&["inspect", "-f", "{{.Config.User}}", &cleanup.image]);
    assert_eq!(user.trim(), "65532:65532", "非 root で実行している");
}
