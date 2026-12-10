//! IDE の Chromium 試験で使う Playwright の解決経路。

use std::ffi::OsString;
use std::process::Command;

fn node_path() -> OsString {
    // CI では検証済みの Playwright の配置先が指定される。
    if let Some(path) = std::env::var_os("NODE_PATH").filter(|path| !path.is_empty()) {
        return path;
    }
    match Command::new("npm").args(["root", "-g"]).output() {
        Ok(output) if output.status.success() => {
            String::from_utf8_lossy(&output.stdout).trim().into()
        }
        _ => OsString::new(),
    }
}

pub fn node() -> Command {
    let mut command = Command::new("node");
    command.env("NODE_PATH", node_path());
    command
}

pub fn available() -> bool {
    node()
        .args(["-e", "require('playwright')"])
        .output()
        .is_ok_and(|output| output.status.success())
}
