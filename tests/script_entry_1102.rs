//! Issue #1102（ADR 0096 決定 1・5）。スクリプトの既定入口を CLI から実行する。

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
        let root = std::env::temp_dir().join(format!("sigil_1102_{tag}_{}", std::process::id()));
        fs::create_dir_all(root.join("app")).unwrap();
        fs::write(root.join(ENTRY), source).unwrap();
        Self { root }
    }

    fn sigil(&self, args: &[&str]) -> Output {
        // スクリプトの形は既定で効果が全拒否（#1110）。この試験は出力・終了コードを確かめるので、
        // 使う効果をまとめて許可する（許可そのものの試験は script_allow_1110.rs）。
        let allow: &[&str] = if args.first() == Some(&"run") {
            &[]
        } else {
            &[
                "--allow",
                "console",
                "--allow",
                "env.args",
                "--allow",
                "process.exit",
            ]
        };
        Command::new(SIGIL)
            .current_dir(&self.root)
            .args(allow)
            .args(args)
            .output()
            .unwrap()
    }
}

impl Drop for Script {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn assert_same_output(actual: &Output, expected: &Output) {
    assert_eq!(actual.status, expected.status);
    assert_eq!(actual.stdout, expected.stdout);
    assert_eq!(actual.stderr, expected.stderr);
}

#[test]
fn default_entry_matches_run_with_the_same_flags_and_arguments() {
    let script = Script::new("default", PROGRAM);
    let actual = script.sigil(&["--root", ".", "--trace-drops", ENTRY, "41"]);
    let expected = script.sigil(&["run", "--root", ".", "--trace-drops", ENTRY, "main", "41"]);
    assert_eq!(
        expected.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&expected.stderr)
    );
    assert_eq!(expected.stdout, b"41\n42\n");
    // 終了の約束（ADR 0096 決定 2、P3-1b）: スクリプトの形は戻り値を出力せず、`Int` を終了コードにする。
    // それ以外（検査・実行・標準エラー出力）は `sigil run` と同じ。
    assert_eq!(actual.status.code(), Some(42));
    assert_eq!(actual.stdout, b"41\n");
    assert_eq!(actual.stderr, expected.stderr);
}

#[cfg(unix)]
#[test]
fn executable_script_uses_the_shebang() {
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;

    let script = Script::new("shebang", PROGRAM);
    let entry = script.root.join(ENTRY);
    fs::set_permissions(&entry, fs::Permissions::from_mode(0o755)).unwrap();
    let output = Command::new(entry)
        .current_dir(&script.root)
        .env("PATH", Path::new(SIGIL).parent().unwrap())
        .arg("41")
        .output()
        .unwrap();
    // 先頭行（`#!`）は許可を与えない。`console` の許可がないので、実行前に止まる（ADR 0096 決定 3、P3-1c）。
    assert_eq!(output.status.code(), Some(70));
    assert!(String::from_utf8_lossy(&output.stderr).contains("効果の許可がない"));
    assert!(output.stdout.is_empty());
}

#[test]
fn hash_on_the_second_line_is_still_a_lexical_error() {
    let source = PROGRAM.replacen("module app.main", "#! second line\nmodule app.main", 1);
    let script = Script::new("hash", &source);
    let output = script.sigil(&[ENTRY, "41"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(
        stderr.contains("2:1: 字句エラー: 使えない文字 `#`"),
        "{stderr}"
    );
}

#[test]
fn missing_main_fails_without_running_another_function() {
    let script = Script::new("missing", &PROGRAM.replace("fn main(", "fn other("));
    let output = script.sigil(&[ENTRY, "41"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("関数 main がない"), "{stderr}");
    assert_same_output(&output, &script.sigil(&["run", ENTRY, "main", "41"]));
}

#[test]
fn script_still_checks_the_program_before_running_it() {
    let script = Script::new("check", &PROGRAM.replace("return n + 1;", "return false;"));
    let output = script.sigil(&[ENTRY, "41"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("型エラー"), "{stderr}");
    assert_same_output(&output, &script.sigil(&["run", ENTRY, "main", "41"]));
}

#[test]
fn subcommand_names_keep_their_meaning() {
    let script = Script::new("command", PROGRAM);
    fs::write(script.root.join("run"), PROGRAM).unwrap();
    let output = script.sigil(&["run"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("使い方"));
}
