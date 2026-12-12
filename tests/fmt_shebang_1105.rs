//! Issue #1105。CLI 整形で先頭行の shebang を保持する。

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");
const ENTRY: &str = "app/main.sigil";
const PROGRAM: &str = r#"#!/usr/bin/env sigil
module app.main
  targets server
  trust none

pub fn main(n: Int) -> Int
  intent "受け取った数に 1 を足す"
  requires none
  ensures none
  effects console
{
  console.log(&n);
  return n + 1;
}
"#;

struct Script {
    root: PathBuf,
}

impl Script {
    fn new(tag: &str, source: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("sigil_fmt_1105_{tag}_{}", std::process::id()));
        fs::create_dir_all(root.join("app")).unwrap();
        fs::write(root.join(ENTRY), source).unwrap();
        Self { root }
    }

    fn fmt(&self, options: &[&str]) -> Output {
        Command::new(SIGIL)
            .current_dir(&self.root)
            .arg("fmt")
            .args(options)
            .arg(ENTRY)
            .output()
            .unwrap()
    }

    fn source(&self) -> String {
        fs::read_to_string(self.root.join(ENTRY)).unwrap()
    }
}

impl Drop for Script {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn assert_success(output: &Output) {
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn fmt_preserves_the_first_line_and_passes_check() {
    let expected = PROGRAM.replacen("sigil\n", "sigil  \n", 1);
    let source = expected.replace("  return n + 1;", "return n+1;");
    let script = Script::new("check", &source);

    assert_success(&script.fmt(&[]));
    assert_eq!(script.source(), expected);
    assert_success(&script.fmt(&["--check"]));
}

#[cfg(unix)]
#[test]
fn formatted_script_runs_directly() {
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;

    // 先頭行（`#!`）は許可を与えないため、直接実行では効果を使わない入口にする（ADR 0096 決定 3）。
    let program = PROGRAM
        .replace("  effects console\n", "  effects none\n")
        .replace("  console.log(&n);\n", "")
        // 型つきの入口の仮引数は `--allow env.args` を要する（B2）。許可を与えない直接実行では仮引数を持たせない。
        .replace("main(n: Int)", "main()")
        .replace("return n + 1;", "return 42;")
        .replace("受け取った数に 1 を足す", "42 を返す");
    let source = program.replace("  return 42;", "return 42;");
    let script = Script::new("run", &source);
    let entry = script.root.join(ENTRY);
    fs::set_permissions(&entry, fs::Permissions::from_mode(0o755)).unwrap();
    assert_success(&script.fmt(&[]));
    assert_eq!(script.source(), program);

    let output = Command::new(entry)
        .current_dir(&script.root)
        .env("PATH", Path::new(SIGIL).parent().unwrap())
        .output()
        .unwrap();
    // スクリプトの形では Int の戻り値が終了コードになり、標準出力へは出ない（ADR 0096 決定 2）。
    assert_eq!(
        output.status.code(),
        Some(42),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stdout.is_empty());
}

#[test]
fn fmt_rejects_hash_on_the_second_line_without_rewriting() {
    let source = PROGRAM.replacen("module app.main", "#! second line\nmodule app.main", 1);
    let script = Script::new("hash", &source);

    let output = script.fmt(&[]);
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(
        stderr.contains("2:1: 字句エラー: 使えない文字 `#`"),
        "{stderr}"
    );
    assert_eq!(script.source(), source);
}
