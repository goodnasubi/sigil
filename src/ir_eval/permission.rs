//! 効果の許可の検査（ADR 0096 決定 3、Issue #1110）。`Options::permissions` が `Some` のときだけ働く。
//!
//! 検査は 2 段。実行の前に、入口の `effects` 節（呼び出し先の効果をすべて含む上限）にあるカテゴリごとに、
//! 対応する許可の指定があるかを確かめる（`check_entry`）。カテゴリの中の対象（パス・環境変数名・宛先・
//! 実行ファイル）は実行前には分からないので、効果を実行する場所（組み込みの効果・`raw.syscall` の許可表・
//! プロセス起動）で、使った時点に確かめる（このファイルの `Permissions` のメソッド）。

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::path::{Component, Path, PathBuf};

use crate::ast::Effect;
use crate::exec::Permissions;

/// 許可の指定が無くても使える内部の効果（外部の資源に触れない）。
fn is_internal(cat: &str) -> bool {
    matches!(
        cat,
        "state" | "task" | "task.spawn" | "task.suspend" | "task.share"
    )
}

/// 入口の効果の宣言を、許可の指定と照らす。許可の無いものがあれば拒否の理由を返す（実行は始めない）。
pub(super) fn check_entry(
    perms: &Permissions,
    func: &str,
    effects: &[Effect],
) -> Result<(), String> {
    let mut denied: Vec<String> = vec![];
    fn need(denied: &mut Vec<String>, func: &str, cat: &str, ok: bool, flag: &str) {
        if !ok {
            denied.push(format!(
                "入口 {func} は効果 {cat} を宣言しているが、`--allow {flag}` の指定がない（既定は全拒否）"
            ));
        }
    }
    for e in effects {
        let path = match e {
            Effect::Category(p) => p.join("."),
            Effect::Of(x) => {
                denied.push(format!(
                    "入口 {func} の `effects of({x})` は、宣言された効果を特定できないため許可できない"
                ));
                continue;
            }
        };
        match path.as_str() {
            c if is_internal(c) => {}
            "console" => need(&mut denied, func, "console", perms.console, "console"),
            "fs.read" => need(&mut denied, func, "fs.read", !perms.fs_read.is_empty(), "fs.read=<パス>"),
            "fs.write" => need(&mut denied, func, "fs.write", !perms.fs_write.is_empty(), "fs.write=<パス>"),
            "fs" => {
                need(&mut denied, func, "fs.read", !perms.fs_read.is_empty(), "fs.read=<パス>");
                need(&mut denied, func, "fs.write", !perms.fs_write.is_empty(), "fs.write=<パス>");
            }
            "net.client" => need(&mut denied, func, "net.client", !perms.net_client.is_empty(), "net.client=<宛先:ポート>"),
            "net.server" => need(&mut denied, func, "net.server", !perms.net_server.is_empty(), "net.server=<宛先:ポート>"),
            "net" => {
                need(&mut denied, func, "net.client", !perms.net_client.is_empty(), "net.client=<宛先:ポート>");
                need(&mut denied, func, "net.server", !perms.net_server.is_empty(), "net.server=<宛先:ポート>");
            }
            "env" => need(&mut denied, func, "env",
                perms.env_args || !perms.env_names.is_empty(),
                "env.args または --allow env.get=<名前>",
            ),
            "process" => need(
                &mut denied,
                func,
                "process",
                perms.process_exit || !perms.process.is_empty(),
                "process.exit または --allow process=<絶対パス>",
            ),
            "clock" => need(&mut denied, func, "clock", perms.clock, "clock"),
            "random" => need(&mut denied, func, "random", perms.random, "random"),
            // `db`・`foreign`・`dom`・`browser.storage`・`clock_adjust` などは、P3-1c では許可する指定を設けない。
            other => denied.push(format!(
                "入口 {func} は効果 {other} を宣言しているが、スクリプト実行にはこの効果を許可する指定がない"
            )),
        }
    }
    if denied.is_empty() {
        Ok(())
    } else {
        Err(denied.join("\n"))
    }
}

/// パスを絶対にし、実在する最も深い祖先を OS の解決どおり実体（シンボリックリンクの先、`..` はリンク先の親）にする。
/// `..` を字句で先に畳むと、リンクを含む経路で OS の解決先とずれる（`data/link/../x`）ので、畳まずに OS へ渡す。
/// 実在しない部分に `..` が残るときは `None`（解決できない）。
fn resolve(path: &str) -> Option<PathBuf> {
    let p = Path::new(path);
    let abs = if p.is_absolute() {
        p.to_path_buf()
    } else {
        std::env::current_dir().ok()?.join(p)
    };
    let mut existing = abs;
    let mut rest: Vec<std::ffi::OsString> = vec![];
    loop {
        if let Ok(real) = std::fs::canonicalize(&existing) {
            let mut out = real;
            for s in rest.iter().rev() {
                match Path::new(s).components().next() {
                    Some(Component::ParentDir) => return None,
                    Some(Component::CurDir) | None => {}
                    _ => out.push(s),
                }
            }
            return Some(out);
        }
        // `..` で終わる実在しない経路など、名前を取れないものは解決できない。
        rest.push(existing.file_name()?.to_os_string());
        if !existing.pop() {
            return None;
        }
    }
}

impl Permissions {
    /// パスの許可の指定（`--allow fs.read=` など）を、比べられる形にする。
    pub fn resolve_path(path: &str) -> Option<PathBuf> {
        resolve(path)
    }

    /// `path` を読む（`write` が偽）・書く（真）ことが許されているか。許可したパスそのものか、その配下。
    pub(super) fn allows_fs(&self, path: &str, write: bool) -> bool {
        let allowed = if write { &self.fs_write } else { &self.fs_read };
        if allowed.is_empty() {
            return false;
        }
        let Some(target) = resolve(path) else {
            return false;
        };
        allowed.iter().any(|a| target.starts_with(a))
    }

    /// `path` が許可したパスのどれかの祖先（か同じ）か。走査用の `O_PATH` ハンドルを開くためだけに使う。
    pub(super) fn is_ancestor_of_allowed(&self, path: &str) -> bool {
        let Some(target) = resolve(path) else {
            return false;
        };
        self.fs_read
            .iter()
            .chain(self.fs_write.iter())
            .any(|a| a.starts_with(&target))
    }

    /// 削除・名前変更・作成のように、パスの最後の構成要素そのもの（リンクなら、その先ではなくリンク自体）を
    /// 変えるときの許可。親までを解決し、最後の名前は追わずに付ける。
    pub(super) fn allows_fs_entry(&self, path: &str) -> bool {
        if self.fs_write.is_empty() {
            return false;
        }
        let p = Path::new(path);
        let (Some(parent), Some(name)) = (p.parent(), p.file_name()) else {
            return self.allows_fs(path, true);
        };
        let parent = if parent.as_os_str().is_empty() {
            Path::new(".")
        } else {
            parent
        };
        let Some(resolved) = resolve(&parent.to_string_lossy()) else {
            return false;
        };
        let target = resolved.join(name);
        self.fs_write.iter().any(|a| target.starts_with(a))
    }

    pub(super) fn allows_env_name(&self, name: &str) -> bool {
        self.env_names.iter().any(|n| n == name)
    }

    /// 接続（`server` が偽）・待ち受け（真）の宛先が許されているか。
    pub(super) fn allows_net(&self, ip: IpAddr, port: u16, server: bool) -> bool {
        let list = if server {
            &self.net_server
        } else {
            &self.net_client
        };
        list.iter().any(|entry| {
            let Some((host, p)) = entry.rsplit_once(':') else {
                return false;
            };
            if p != "*" && p.parse::<u16>().ok() != Some(port) {
                return false;
            }
            let host = host.trim_start_matches('[').trim_end_matches(']');
            if host == "localhost" {
                return ip == IpAddr::V4(Ipv4Addr::LOCALHOST)
                    || ip == IpAddr::V6(Ipv6Addr::LOCALHOST);
            }
            host.parse::<IpAddr>().is_ok_and(|h| h == ip)
        })
    }

    pub(super) fn allows_process(&self, program: &str) -> bool {
        self.process.iter().any(|p| p == program)
    }
}
