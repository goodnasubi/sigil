//! P2-3 段 4（Issue #911）: `sigil build --target fullstack`（ADR 0041 決定 6）の試験。
//! 生成物の疎通（静的配信・型付き API・境界防御）、生成後走査（混入の検知と通常生成物の通過）、
//! 生成前診断（ファイルを書かない）を固定する。実ブラウザ・P1 コンテナでの確認は含まない（ADR 0041 補足）。
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");
const CLIENT: &str = include_str!("fullstack_911/client.sigil");
const SHARED: &str = include_str!("fullstack_911/shared_dto.sigil");
const SERVER: &str = include_str!("fullstack_911/server_main.sigil");

fn project(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sigil_fs911_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("app")).unwrap();
    std::fs::write(d.join("app/client.sigil"), CLIENT).unwrap();
    std::fs::write(d.join("app/shared_dto.sigil"), SHARED).unwrap();
    std::fs::write(d.join("app/server_main.sigil"), SERVER).unwrap();
    d
}

fn fullstack(dir: &Path, server_fn: &str) -> (i32, String) {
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
            server_fn,
            "-o",
            "dist",
        ])
        .output()
        .unwrap();
    (
        o.status.code().unwrap_or(-1),
        format!(
            "{}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        ),
    )
}

/// ビルドが拒否されたとき、`dist` も一時ディレクトリも残らない。
fn assert_no_output(dir: &Path) {
    assert!(!dir.join("dist").exists(), "dist が残っている");
    let stray: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| n.starts_with(".dist"))
        .collect();
    assert!(stray.is_empty(), "一時ディレクトリが残っている: {stray:?}");
}

fn rejected(tag: &str, edit: impl Fn(&Path), server_fn: &str, want: &str) {
    let dir = project(tag);
    edit(&dir);
    let (c, m) = fullstack(&dir, server_fn);
    assert_eq!(c, 1, "{tag}: {m}");
    assert!(m.contains(want), "{tag}: {m}");
    assert_no_output(&dir);
    let _ = std::fs::remove_dir_all(&dir);
}

struct Server {
    child: Child,
    port: u16,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn start(exe: &Path, env: &[(&str, &str)]) -> Server {
    let mut cmd = Command::new(exe);
    cmd.env("SIGIL_APP_HOST", "127.0.0.1")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (k, v) in env {
        cmd.env(k, v);
    }
    let mut child = cmd.spawn().unwrap();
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
    Server {
        child,
        port: line.trim().parse().expect("待ち受けの番号"),
    }
}

struct Reply {
    status: u16,
    headers: Vec<(String, String)>,
    body: String,
}

impl Reply {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
}

fn http(port: u16, method: &str, target: &str, headers: &str, body: &str) -> Reply {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    write!(
        s,
        "{method} {target} HTTP/1.1\r\nHost: local\r\nConnection: close\r\n{headers}Content-Length: {}\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    let mut raw = Vec::new();
    let _ = s.read_to_end(&mut raw);
    let text = String::from_utf8_lossy(&raw).to_string();
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    let mut lines = head.lines();
    let status = lines
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|c| c.parse().ok())
        .unwrap_or(0);
    let headers = lines
        .filter_map(|l| l.split_once(": "))
        .map(|(k, v)| (k.to_ascii_lowercase(), v.to_string()))
        .collect();
    Reply {
        status,
        headers,
        body: body.to_string(),
    }
}

/// 共通検証→クライアント→サーバー→走査が通り、生成物が同一オリジンで静的配信と型付き API として応答する。
#[test]
fn fullstack_build_serves_static_assets_and_typed_api() {
    let dir = project("ok");
    let (c, m) = fullstack(&dir, "serve_public");
    assert_eq!(c, 0, "{m}");
    for f in [
        "dist/client/app.mjs",
        "dist/client/boot.mjs",
        "dist/client/index.html",
        "dist/server/app",
    ] {
        assert!(dir.join(f).is_file(), "{f}");
    }
    // 生成は決定論的（同じ入力から同じクライアント成果物）。
    let first = std::fs::read(dir.join("dist/client/app.mjs")).unwrap();
    let (c, m) = fullstack(&dir, "serve_public");
    assert_eq!(c, 0, "{m}");
    assert_eq!(
        first,
        std::fs::read(dir.join("dist/client/app.mjs")).unwrap()
    );
    let html = std::fs::read_to_string(dir.join("dist/client/index.html")).unwrap();
    assert!(
        html.contains("./boot.mjs") && html.contains("type=\"module\""),
        "{html}"
    );
    assert!(
        !html.contains("<script>"),
        "インラインのスクリプトは CSP で止まる"
    );
    let static_dir = dir.join("dist/client");
    let server = start(
        &dir.join("dist/server/app"),
        &[("STATIC_DIR", static_dir.to_str().unwrap())],
    );
    let port = server.port;
    for (target, mime) in [
        ("/", "text/html; charset=utf-8"),
        ("/index.html", "text/html; charset=utf-8"),
        ("/app.mjs", "text/javascript; charset=utf-8"),
        ("/boot.mjs", "text/javascript; charset=utf-8"),
    ] {
        let r = http(port, "GET", target, "", "");
        assert_eq!(r.status, 200, "{target}");
        assert_eq!(r.header("content-type"), Some(mime), "{target}");
        assert_eq!(r.header("x-content-type-options"), Some("nosniff"));
        assert!(r
            .header("content-security-policy")
            .is_some_and(|c| c.contains("script-src 'self'")));
    }
    assert_eq!(
        http(port, "GET", "/app.mjs", "", "").body.as_bytes(),
        first.as_slice()
    );
    // 型付き API（公開）。
    let r = http(port, "POST", "/api/greet", "", r#"{"name":"ann"}"#);
    assert_eq!(r.status, 200);
    assert_eq!(r.body, r#"{"greeting":"hi ann","count":3}"#);
    // 境界防御: 構文・型・欄の過不足・未登録・メソッド違い・上限超過。
    for (method, target, body, status) in [
        ("POST", "/api/greet", "{", 400),
        ("POST", "/api/greet", r#"{"name":1}"#, 422),
        ("POST", "/api/greet", r#"{"name":"a","x":1}"#, 422),
        ("GET", "/api/greet", "", 405),
        ("POST", "/api/other", "{}", 404),
    ] {
        let r = http(port, method, target, "", body);
        assert_eq!(r.status, status, "{method} {target} {body}");
    }
    let big = format!(r#"{{"name":"{}"}}"#, "a".repeat(70_000));
    assert_eq!(http(port, "POST", "/api/greet", "", &big).status, 413);
    // 生成したクライアントは ES module として読め、`mount` を持つ。
    let probe = dir.join("probe.mjs");
    std::fs::write(
        &probe,
        "const m = await import(process.argv[2]);\nconsole.log(typeof m.mount);\n",
    )
    .unwrap();
    let o = Command::new("node")
        .arg(&probe)
        .arg(dir.join("dist/client/app.mjs"))
        .output()
        .expect("node（ES module の実行環境）が必要");
    assert_eq!(String::from_utf8_lossy(&o.stdout).trim(), "function");
    drop(server);
    let _ = std::fs::remove_dir_all(&dir);
}

/// 認証つきの経路: Bearer なし・不正なトークンは 401（詳細を出さない）。鍵がなければ起動しない。
#[test]
fn fullstack_server_rejects_unauthenticated_requests() {
    let dir = project("auth");
    // 認証必須の経路には、認証つきの要求（`client.fetch_auth`）だけを出すクライアントを使う。
    let authed = CLIENT.replace(
        "client.fetch(&ep, greet_req(m.name.clone()), to_done);",
        "client.fetch_auth(&ep, &m.token, greet_req(m.name.clone()), to_done);",
    );
    assert_ne!(authed, CLIENT);
    std::fs::write(dir.join("app/client.sigil"), authed).unwrap();
    let (c, m) = fullstack(&dir, "serve_auth");
    assert_eq!(c, 0, "{m}");
    let exe = dir.join("dist/server/app");
    let out = Command::new(&exe)
        .env("SIGIL_APP_HOST", "127.0.0.1")
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        "7",
        "鍵なしは起動しない"
    );
    let key = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";
    let server = start(
        &exe,
        &[
            ("SIGIL_AUTH_HMAC_KEY_HEX", key),
            ("SIGIL_AUTH_AUDIENCE", "aud"),
        ],
    );
    for headers in [
        "",
        "Authorization: Bearer garbage\r\n",
        "Authorization: Basic abc\r\n",
    ] {
        let r = http(
            server.port,
            "POST",
            "/api/greet",
            headers,
            r#"{"name":"a"}"#,
        );
        assert_eq!(r.status, 401, "{headers:?}");
        assert!(r
            .header("www-authenticate")
            .is_some_and(|v| v.starts_with("Bearer")));
        assert!(!r.body.contains("garbage"));
    }
    drop(server);
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------- 生成後走査

#[test]
fn scan_flags_server_only_names_secrets_and_connection_strings() {
    use sigil::fullstack::scan_text;
    for (text, rule) in [
        ("import 'std.web.serve'", "サーバー専用モジュール名"),
        ("const m = 'std.os.net';", "サーバー専用モジュール名"),
        (
            "const k = 'SIGIL_AUTH_HMAC_KEY_HEX';",
            "サーバーの環境変数名",
        ),
        ("x = 'DATABASE_URL'", "サーバーの環境変数名"),
        ("u = 'postgres://user:pw@db/app'", "DB・基盤の接続文字列"),
        ("u = 'redis://cache:6379'", "DB・基盤の接続文字列"),
        ("u = 'POSTGRES://user:pw@db/app'", "DB・基盤の接続文字列"),
        ("k = 'sigil_auth_hmac_key_hex'", "サーバーの環境変数名"),
        (
            "k = \"SIGIL_AUTH_\" + \"HMAC_KEY_HEX\";",
            "サーバーの環境変数名",
        ),
        ("k = 'post' + 'gres://u:p@h/d';", "DB・基盤の接続文字列"),
        ("-----BEGIN RSA PRIVATE KEY-----", "秘密鍵（PEM）"),
        ("id = 'AKIAABCDEFGHIJKLMNOP'", "アクセスキー ID"),
        (
            "const hmacKey = '00112233445566778899aabbccddeeff00112233';",
            "鍵らしい 16 進文字列",
        ),
    ] {
        let f = scan_text("x.mjs", text);
        assert!(f.iter().any(|x| x.rule == rule), "{text}: {f:?}");
        // 指摘に秘密の値そのものは含めない。
        assert!(format!("{f:?}").len() < 200);
    }
    // 通常のクライアントのコードは誤検知しない（ハッシュらしい長い 16 進だけでは落とさない）。
    for ok in [
        "export function mount(root, host) { return { ok: true }; }",
        "const url = 'http://localhost:8080/api/greet'; // https://example.com",
        "const digest = 'e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855';",
        "const name = 'Sigil'; const std = 1;",
    ] {
        assert!(scan_text("x.mjs", ok).is_empty(), "{ok}");
    }
}

#[test]
fn scan_runs_over_every_generated_client_file_and_deletes_the_output() {
    // 通常の生成物（app.mjs・boot.mjs・index.html）は通る（`fullstack_build_serves...` でも確認）。
    // 混入させた負例: クライアントの文字列にサーバー専用の値が入ると、ビルドは失敗し、何も残さない。
    for (tag, leak) in [
        ("env", "SIGIL_AUTH_HMAC_KEY_HEX"),
        ("db", "postgres://u:p@h/db"),
        ("mod", "std.os.net"),
    ] {
        let dir = project(&format!("leak-{tag}"));
        // 既存の dist は、失敗したビルドで壊れない。
        let (c, m) = fullstack(&dir, "serve_public");
        assert_eq!(c, 0, "{m}");
        let before = std::fs::read(dir.join("dist/client/app.mjs")).unwrap();
        let src = CLIENT.replace("m.out = \"network\";", &format!("m.out = \"{leak}\";"));
        assert_ne!(src, CLIENT);
        std::fs::write(dir.join("app/client.sigil"), src).unwrap();
        let (c, m) = fullstack(&dir, "serve_public");
        assert_eq!(c, 1, "{tag}: {m}");
        assert!(
            m.contains("生成後走査") && m.contains("app.mjs"),
            "{tag}: {m}"
        );
        assert!(
            !m.contains(leak) || tag == "mod",
            "{tag}: 混入した値を出力に出さない: {m}"
        );
        assert_eq!(
            before,
            std::fs::read(dir.join("dist/client/app.mjs")).unwrap(),
            "{tag}: 既存の dist を壊さない"
        );
        let stray = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .any(|e| e.file_name().to_string_lossy().starts_with(".dist"));
        assert!(!stray, "{tag}: 一時ディレクトリが残っている");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

// ---------------------------------------------------------------- 生成前診断

#[test]
fn pre_generation_diagnostics_write_no_files() {
    // browser から server への依存（直接）。
    rejected(
        "browser-uses-server",
        |d| {
            let s = std::fs::read_to_string(d.join("app/client.sigil")).unwrap();
            std::fs::write(
                d.join("app/client.sigil"),
                s.replacen(
                    "use app.shared_dto",
                    "use app.server_main.serve_public;\nuse app.shared_dto",
                    1,
                ),
            )
            .unwrap();
        },
        "serve_public",
        "app/client.sigil",
    );
    // browser でのサーバー専用効果。
    rejected(
        "browser-fs",
        |d| {
            let s = std::fs::read_to_string(d.join("app/client.sigil")).unwrap();
            std::fs::write(
                d.join("app/client.sigil"),
                s.replace(
                    "fn name_event(s: String) -> Event\n  intent \"入力をイベントにする\"\n  requires none\n  ensures none\n  effects none\n{",
                    "fn name_event(s: String) -> Event\n  intent \"入力をイベントにする\"\n  requires none\n  ensures none\n  effects fs.read\n{",
                ),
            )
            .unwrap();
        },
        "serve_public",
        "app/client.sigil",
    );
    // 登録されていないエンドポイントへの要求。
    rejected(
        "unregistered-endpoint",
        |d| {
            let s = std::fs::read_to_string(d.join("app/client.sigil")).unwrap();
            std::fs::write(
                d.join("app/client.sigil"),
                s.replace(
                    "let ep = greet_endpoint();",
                    "let ep = client.endpoint(\"/api/unknown\", HttpMethod.Post);",
                )
                .replace("use app.shared_dto.greet_endpoint;\n", ""),
            )
            .unwrap();
        },
        "serve_public",
        "/api/unknown",
    );
    // 入口の出力先の取り違え（クライアントとサーバーを逆に渡す）。
    let dir = project("swapped");
    let o = Command::new(SIGIL)
        .current_dir(&dir)
        .args([
            "build",
            "--target",
            "fullstack",
            "--root",
            ".",
            "--client",
            "app/server_main.sigil",
            "serve_public",
            "--server",
            "app/client.sigil",
            "start",
            "-o",
            "dist",
        ])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(1));
    assert_no_output(&dir);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn fullstack_flags_are_validated() {
    let dir = project("flags");
    for args in [
        vec!["build", "--target", "wasm"],
        vec![
            "build",
            "--target",
            "fullstack",
            "--emit",
            "js",
            "--client",
            "a",
            "b",
            "--server",
            "c",
            "d",
            "-o",
            "dist",
        ],
        vec![
            "build",
            "--target",
            "fullstack",
            "--client",
            "app/client.sigil",
            "start",
            "-o",
            "dist",
        ],
        vec!["build", "--client", "a", "b", "x", "y", "-o", "z"],
        vec![
            "build",
            "--target",
            "fullstack",
            "--client",
            "a",
            "b",
            "--server",
            "c",
            "d",
        ],
    ] {
        let o = Command::new(SIGIL)
            .current_dir(&dir)
            .args(&args)
            .output()
            .unwrap();
        assert_eq!(o.status.code(), Some(1), "{args:?}");
        assert_no_output(&dir);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------- 出力先の検査・診断の到達範囲

fn fullstack_to(dir: &Path, dist: &str) -> (i32, String) {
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
            "serve_public",
            "-o",
            dist,
        ])
        .output()
        .unwrap();
    (
        o.status.code().unwrap_or(-1),
        format!(
            "{}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        ),
    )
}

/// `-o` に、利用者のファイルを含むディレクトリや、以前の生成物でない既存の中身を渡しても、何も消さない。
#[test]
fn output_directory_never_deletes_user_files() {
    let dir = project("dist-guard");
    std::fs::write(dir.join("keep.txt"), "KEEP").unwrap();
    std::fs::create_dir_all(dir.join("other")).unwrap();
    std::fs::write(dir.join("other/data.txt"), "KEEP").unwrap();
    std::fs::write(dir.join("afile"), "KEEP").unwrap();
    for dist in [".", "..", "./", "/", "app", "other", "afile", "app/.."] {
        let (c, m) = fullstack_to(&dir, dist);
        assert_eq!(c, 1, "-o {dist}: {m}");
        assert!(m.contains("出力先"), "-o {dist}: {m}");
    }
    for f in [
        "keep.txt",
        "other/data.txt",
        "afile",
        "app/client.sigil",
        "app/server_main.sigil",
    ] {
        assert!(dir.join(f).exists(), "{f} が消えた");
    }
    assert_eq!(
        std::fs::read_to_string(dir.join("keep.txt")).unwrap(),
        "KEEP"
    );
    // 空のディレクトリ・以前の生成物は置き換えられる。
    std::fs::create_dir_all(dir.join("empty")).unwrap();
    let (c, m) = fullstack_to(&dir, "empty");
    assert_eq!(c, 0, "{m}");
    assert!(dir.join("empty/server/app").is_file());
    let (c, m) = fullstack_to(&dir, "empty");
    assert_eq!(c, 0, "{m}");
    let stray = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .any(|e| e.file_name().to_string_lossy().starts_with(".empty"));
    assert!(!stray, "退避・一時のディレクトリが残っている");
    let _ = std::fs::remove_dir_all(&dir);
}

/// 登録・要求の診断は、入口から到達できるものだけを数える。認証の有無も組で照合する。
#[test]
fn endpoint_diagnostic_follows_reachability_and_authentication() {
    let unused = "\nfn unused_registration() -> Int\n  intent \"どの入口からも呼ばれない登録\"\n  requires none\n  ensures none\n  effects none\n{\n  let mut r = server.router();\n  server.handle(&mut r, client.endpoint(\"/api/other\", HttpMethod.Post), greet);\n  return 1;\n}\n";
    // サーバーの未使用関数だけが登録する経路への要求は、診断が拒否する。
    rejected(
        "unreachable-registration",
        |d| {
            let s = std::fs::read_to_string(d.join("app/server_main.sigil")).unwrap();
            std::fs::write(d.join("app/server_main.sigil"), format!("{s}{unused}")).unwrap();
            let c = std::fs::read_to_string(d.join("app/client.sigil")).unwrap();
            std::fs::write(
                d.join("app/client.sigil"),
                c.replace(
                    "let ep = greet_endpoint();",
                    "let ep = client.endpoint(\"/api/other\", HttpMethod.Post);",
                )
                .replace("use app.shared_dto.greet_endpoint;\n", ""),
            )
            .unwrap();
        },
        "serve_public",
        "/api/other",
    );
    // クライアントの未使用関数の要求は数えない（ビルドが通る）。
    let dir = project("unreachable-request");
    let unused_fetch = "\nfn unused_request(m: &Model) -> Unit\n  intent \"どこからも呼ばれない要求\"\n  requires none\n  ensures none\n  effects net.client\n{\n  let ep = client.endpoint(\"/api/nowhere\", HttpMethod.Post);\n  client.fetch(&ep, greet_req(m.name.clone()), to_done);\n}\n";
    let c = std::fs::read_to_string(dir.join("app/client.sigil")).unwrap();
    std::fs::write(dir.join("app/client.sigil"), format!("{c}{unused_fetch}")).unwrap();
    let (code, m) = fullstack(&dir, "serve_public");
    assert_eq!(code, 0, "{m}");
    let _ = std::fs::remove_dir_all(&dir);
    // 認証必須の経路に、認証なしの要求。
    rejected("auth-mismatch", |_| {}, "serve_auth", "client.fetch_auth");
}
