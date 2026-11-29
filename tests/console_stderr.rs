#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

mod common;

use std::process::{Command, Output};

const SOURCE: &str = r#"module test.console_stderr
  targets server
  trust none

fn diagnose(message: &String)
  intent "診断メッセージを出力する"
  requires none
  ensures none
  effects console
{
  console.err(&message);
}

fn main()
  intent "結果と診断を別のストリームに出力する"
  requires none
  ensures none
  effects console, process
{
  console.log(&"{\"ok\":true}");
  diagnose(&"診断");
  diagnose(&"");
  process.exit(0);
}
"#;

fn assert_streams(out: Output) {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(out.stdout, b"{\"ok\":true}\n");
    assert_eq!(out.stderr, "診断\n\n".as_bytes());
}

#[test]
fn console_err_routes_diagnostics_to_stderr() {
    let (root, source) = common::stage_src("console_stderr", SOURCE);
    let cli = |mode| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_sigil"));
        command
            .arg(mode)
            .arg("--root")
            .arg(&root)
            .arg(&source)
            .arg("main");
        command
    };

    let evaluated = cli("run").output().unwrap();
    let exe = root.join("diagnostic");
    let built = cli("build").arg("-o").arg(&exe).output().unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let native = Command::new(exe).output().unwrap();
    std::fs::remove_dir_all(root).unwrap();

    assert_streams(evaluated);
    assert_streams(native);
}

#[test]
fn console_err_requires_console_effect_and_an_os_target() {
    let no_effect = SOURCE.replacen("effects console", "effects none", 1);
    assert_eq!(
        sigil::check::check(&no_effect).unwrap_err().kind,
        sigil::ErrorKind::EffectMissing
    );

    let bare = SOURCE.replacen("targets server", "targets bare", 1);
    assert_eq!(
        sigil::check::check(&bare).unwrap_err().kind,
        sigil::ErrorKind::OsItemInCore
    );
}
