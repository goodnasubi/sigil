//! `sigil ide`（ADR 0093。ADR 0043 決定 6）。
//!
//! 同梱した `ide/*.sigil`（H4a サーバー・H4b〜H4d クライアント）を、キャッシュへ展開・ビルドして起動する入口。
//! サーバーの安全境界・上限（許可ディレクトリ・同時 4・30 秒・16 MiB・1,000 件・50 MiB）はサーバー側（`ide/server.sigil`）が持つ。
//! この入口は引数を検査して渡すだけで、境界を広げる経路（任意コマンド・書き込み・`--trust-base`）を持たない。

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

const SOURCES: [(&str, &str); 4] = [
    ("server.sigil", include_str!("../ide/server.sigil")),
    ("client.sigil", include_str!("../ide/client.sigil")),
    ("client_dto.sigil", include_str!("../ide/client_dto.sigil")),
    ("build_stub.sigil", include_str!("../ide/build_stub.sigil")),
];

pub const USAGE_IDE: &str = "使い方: sigil ide [--allow-dir <ディレクトリ>]... [--port <ポート>] [--host <アドレス>] [--client js|wasm] [--prepare]\n  既定: --host 127.0.0.1 --port 8080 --client js。--allow-dir 無指定は現在のディレクトリだけを許可する。--prepare は両方のクライアントをキャッシュへビルドして終わる（待ち受けない）";

struct Opts {
    dirs: Vec<PathBuf>,
    port: u16,
    host: String,
    client: &'static str,
    prepare: bool,
}

fn host_ok(h: &str) -> bool {
    // IPv4（'.' だけ）か IPv6（':' だけ）の数値表記に使う文字だけ。両方を含む形（IPv4 写像）は net.listen が受け付けないので入口で拒否する
    (2..=45).contains(&h.len())
        && h.bytes()
            .all(|c| c.is_ascii_hexdigit() || c == b'.' || c == b':')
        && !(h.contains('.') && h.contains(':'))
}

fn parse(args: &[String]) -> Result<Opts, String> {
    let mut dirs: Vec<PathBuf> = vec![];
    let mut port: Option<u16> = None;
    let mut host: Option<String> = None;
    let mut client: Option<&'static str> = None;
    let mut prepare = false;
    let mut i = 0;
    while i < args.len() {
        let flag = args[i].as_str();
        if flag == "--prepare" {
            if prepare {
                return Err("--prepare が重複している".into());
            }
            prepare = true;
            i += 1;
            continue;
        }
        let Some(v) = args.get(i + 1) else {
            return Err(format!("{flag} には値が要る"));
        };
        match flag {
            "--allow-dir" => {
                let p = fs::canonicalize(v).map_err(|e| format!("--allow-dir {v}: {e}"))?;
                if !p.is_dir() {
                    return Err(format!("--allow-dir {v} はディレクトリではない"));
                }
                if p.to_str().is_none() {
                    return Err(format!("--allow-dir {v} が UTF-8 ではない"));
                }
                if dirs.contains(&p) {
                    return Err(format!("--allow-dir {v} が重複している"));
                }
                dirs.push(p);
            }
            "--port" => {
                if port.is_some() {
                    return Err("--port が重複している".into());
                }
                port = Some(
                    v.parse::<u16>()
                        .map_err(|_| format!("--port {v} は 0..65535 の整数ではない"))?,
                );
            }
            "--host" => {
                if host.is_some() {
                    return Err("--host が重複している".into());
                }
                if !host_ok(v) {
                    return Err(format!("--host {v} は IPv4/IPv6 の数値表記ではない"));
                }
                host = Some(v.clone());
            }
            "--client" => {
                if client.is_some() {
                    return Err("--client が重複している".into());
                }
                client = Some(match v.as_str() {
                    "js" => "js",
                    "wasm" => "wasm",
                    _ => return Err(format!("--client {v} は js か wasm")),
                });
            }
            _ => return Err(format!("未知の引数 {flag}")),
        }
        i += 2;
    }
    if dirs.is_empty() {
        let cwd = std::env::current_dir().map_err(|e| format!("現在のディレクトリ: {e}"))?;
        let p = fs::canonicalize(cwd).map_err(|e| format!("現在のディレクトリ: {e}"))?;
        if p.to_str().is_none() {
            return Err("現在のディレクトリが UTF-8 ではない".into());
        }
        dirs.push(p);
    }
    Ok(Opts {
        dirs,
        port: port.unwrap_or(8080),
        host: host.unwrap_or_else(|| "127.0.0.1".into()),
        client: client.unwrap_or("js"),
        prepare,
    })
}

fn fnv(h: &mut u64, bytes: &[u8]) {
    for b in bytes {
        *h ^= u64::from(*b);
        *h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
}

/// キャッシュの鍵: 同梱ソース・実行ファイルの中身（同じバイナリならコピーしても同じ）・版。
fn cache_key(exe: &Path) -> Result<String, String> {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for (n, s) in SOURCES {
        fnv(&mut h, n.as_bytes());
        fnv(&mut h, s.as_bytes());
    }
    fnv(&mut h, env!("CARGO_PKG_VERSION").as_bytes());
    let bytes = fs::read(exe).map_err(|e| format!("実行ファイルを読めない: {e}"))?;
    fnv(&mut h, &bytes);
    Ok(format!("{h:016x}"))
}

/// キャッシュの場所。`SIGIL_IDE_CACHE`、`$XDG_CACHE_HOME/sigil/ide`、Windows なら `%LOCALAPPDATA%\\sigil\\ide`（無ければ `%APPDATA%`）、
/// それ以外は `$HOME/.cache/sigil/ide` の順で、どれも無ければエラー
/// （共有の一時ディレクトリへ黙って落とさない。予測できる共有の場所に他者が先置きした生成物を配信しないため）。
fn cache_base() -> Result<PathBuf, String> {
    if let Some(p) = std::env::var_os("SIGIL_IDE_CACHE").filter(|p| !p.is_empty()) {
        return Ok(PathBuf::from(p));
    }
    if let Some(p) = std::env::var_os("XDG_CACHE_HOME").filter(|p| !p.is_empty()) {
        return Ok(PathBuf::from(p).join("sigil").join("ide"));
    }
    if cfg!(windows) {
        for var in ["LOCALAPPDATA", "APPDATA"] {
            if let Some(p) = std::env::var_os(var).filter(|p| !p.is_empty()) {
                return Ok(PathBuf::from(p).join("sigil").join("ide"));
            }
        }
        return Err(
            "キャッシュの場所が決まらない（SIGIL_IDE_CACHE・XDG_CACHE_HOME・LOCALAPPDATA・APPDATA のどれかが要る）"
                .into(),
        );
    }
    if let Some(p) = std::env::var_os("HOME").filter(|p| !p.is_empty()) {
        return Ok(PathBuf::from(p).join(".cache").join("sigil").join("ide"));
    }
    Err(
        "キャッシュの場所が決まらない（SIGIL_IDE_CACHE・XDG_CACHE_HOME・HOME のどれかが要る）"
            .into(),
    )
}

/// リンクでないディレクトリか（先置きされたリンクを辿らない）。
fn real_dir(p: &Path) -> bool {
    fs::symlink_metadata(p).map(|m| m.is_dir()).unwrap_or(false)
}

/// 生成物が揃っているか（`index.html` だけでなく、主要なファイルが全部ある）。
fn client_complete(dir: &Path, emit: &str) -> bool {
    let mut names = vec!["index.html", "boot.mjs", "app.mjs"];
    if emit == "wasm" {
        names.push("app.wasm");
    }
    real_dir(dir)
        && names.iter().all(|n| {
            fs::symlink_metadata(dir.join(n))
                .map(|m| m.is_file())
                .unwrap_or(false)
        })
}

fn materialize(root: &Path) -> Result<(), String> {
    let src = root.join("src").join("ide");
    fs::create_dir_all(&src).map_err(|e| format!("{}: {e}", src.display()))?;
    if !real_dir(root) || !real_dir(&root.join("src")) || !real_dir(&src) {
        return Err(format!(
            "{} がリンクか、ディレクトリではない",
            root.display()
        ));
    }
    for (n, s) in SOURCES {
        let p = src.join(n);
        let is_file = fs::symlink_metadata(&p)
            .map(|m| m.is_file())
            .unwrap_or(false);
        if is_file && fs::read_to_string(&p).ok().as_deref() == Some(s) {
            continue;
        }
        // リンク等が置かれていれば辿らずに消してから書く
        if fs::symlink_metadata(&p).is_ok() {
            fs::remove_file(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        }
        fs::write(&p, s).map_err(|e| format!("{}: {e}", p.display()))?;
    }
    Ok(())
}

fn build_client(exe: &Path, root: &Path, emit: &str) -> Result<PathBuf, String> {
    let out = root.join(emit);
    if client_complete(&out.join("client"), emit) {
        return Ok(out.join("client"));
    }
    if fs::symlink_metadata(&out).is_ok() {
        // 欠けた・壊れた生成物は作り直す（リンクは辿らず消す）
        let _ = if real_dir(&out) {
            fs::remove_dir_all(&out)
        } else {
            fs::remove_file(&out)
        };
    }
    let tmp = root.join(format!("build-{emit}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let src = root.join("src");
    let status = Command::new(exe)
        .current_dir(&src)
        .env_remove("SIGIL_PROCESS_MAX")
        .args([
            "build",
            "--target",
            "fullstack",
            "--emit",
            emit,
            "--root",
            ".",
            "--client",
            "ide/client.sigil",
            "start",
            "--server",
            "ide/build_stub.sigil",
            "serve_stub",
            "-o",
        ])
        .arg(&tmp)
        .status()
        .map_err(|e| format!("クライアントのビルドを起動できない: {e}"))?;
    if !status.success() {
        let _ = fs::remove_dir_all(&tmp);
        return Err(format!("クライアント（{emit}）のビルドに失敗した"));
    }
    // 並行起動との競合は「先に置いた方を使う」（rename が失敗しても出来上がりがあればよい）
    if fs::rename(&tmp, &out).is_err() {
        let _ = fs::remove_dir_all(&tmp);
    }
    if client_complete(&out.join("client"), emit) {
        Ok(out.join("client"))
    } else {
        Err(format!("クライアント（{emit}）の生成物がない"))
    }
}

pub fn run(args: &[String]) -> ExitCode {
    let opts = match parse(args) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("{e}\n{USAGE_IDE}");
            return ExitCode::from(2);
        }
    };
    match launch(&opts) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("sigil ide: {e}");
            ExitCode::from(1)
        }
    }
}

fn launch(opts: &Opts) -> Result<ExitCode, String> {
    let exe = std::env::current_exe().map_err(|e| format!("実行ファイルの場所: {e}"))?;
    let exe = fs::canonicalize(exe).map_err(|e| format!("実行ファイルの場所: {e}"))?;
    let root = cache_base()?.join(cache_key(&exe)?);
    let root = {
        fs::create_dir_all(&root).map_err(|e| format!("{}: {e}", root.display()))?;
        fs::canonicalize(&root).map_err(|e| format!("{}: {e}", root.display()))?
    };
    materialize(&root)?;
    if opts.prepare {
        for emit in ["js", "wasm"] {
            build_client(&exe, &root, emit)?;
        }
        return Ok(ExitCode::SUCCESS);
    }
    let client_dir = build_client(&exe, &root, opts.client)?;
    let mut cmd = Command::new(&exe);
    cmd.current_dir(root.join("src"))
        .env("SIGIL_PROCESS_ALLOW", &exe)
        .env("SIGIL_WORKERS", "8")
        .env_remove("SIGIL_PROCESS_MAX")
        .args([
            "run",
            "--root",
            ".",
            "--raw-argv",
            "ide/server.sigil",
            "main",
        ]);
    let mut seen = HashSet::new();
    for d in &opts.dirs {
        if seen.insert(d.clone()) {
            cmd.arg("--allow-dir").arg(d);
        }
    }
    cmd.arg("--compiler")
        .arg(&exe)
        .arg("--client-dir")
        .arg(&client_dir)
        .arg("--host")
        .arg(&opts.host)
        .arg("--port")
        .arg(opts.port.to_string());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let e = cmd.exec();
        Err(format!("サーバーを起動できない: {e}"))
    }
    #[cfg(not(unix))]
    {
        let st = cmd
            .status()
            .map_err(|e| format!("サーバーを起動できない: {e}"))?;
        Ok(ExitCode::from(st.code().unwrap_or(1) as u8))
    }
}
