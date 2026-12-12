//! Issue #1170。`sigil --help`・`-h`・`help` と `--version`・`version`。`sigil <ファイル>`（ADR 0096）とぶつけない。
use std::process::{Command, Output};

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");

fn run(dir: &std::path::Path, args: &[&str]) -> Output {
    Command::new(SIGIL)
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

fn workdir(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("sigil_cli_help_1170_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn help_prints_the_usage_on_stdout_and_exits_zero() {
    let d = workdir("help");
    let bare = run(&d, &[]);
    assert_eq!(bare.status.code(), Some(2));
    let usage = String::from_utf8(bare.stderr).unwrap();
    for arg in ["--help", "-h", "help"] {
        let o = run(&d, &[arg]);
        assert_eq!(o.status.code(), Some(0), "{arg}");
        assert!(o.stderr.is_empty(), "{arg}");
        // 引数なしと同じ使い方（標準出力へ出し、末尾は println の改行）。
        assert_eq!(
            String::from_utf8(o.stdout).unwrap().trim_end(),
            usage.trim_end(),
            "{arg}"
        );
    }
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn version_prints_the_crate_version() {
    let d = workdir("version");
    for arg in ["--version", "version"] {
        let o = run(&d, &[arg]);
        assert_eq!(o.status.code(), Some(0), "{arg}");
        assert_eq!(
            String::from_utf8(o.stdout).unwrap(),
            format!("sigil {}\n", env!("CARGO_PKG_VERSION")),
            "{arg}"
        );
    }
    let _ = std::fs::remove_dir_all(&d);
}

const SCRIPT: &str = "module help\n  targets server\n  trust none\n\npub fn main() -> Int\n  intent \"終了コード 7\"\n  requires none\n  ensures none\n  effects none\n{\n  return 7;\n}\n";

#[test]
fn script_execution_is_unaffected() {
    let d = workdir("script");
    // 入口のファイルの名前は `.sigil` で終わる必要があるので、`help`・`--help` はファイル名として使えず、
    // 使い方の表示とぶつからない。`help.sigil` のような名前は従来どおりスクリプトとして動く。
    std::fs::write(d.join("help.sigil"), SCRIPT).unwrap();
    assert_eq!(run(&d, &["help.sigil"]).status.code(), Some(7));
    // 拡張子のない `help` という名前のファイルがあっても、使い方を表示する（入口にはなれないため）。
    std::fs::write(d.join("help"), SCRIPT).unwrap();
    assert_eq!(run(&d, &["help"]).status.code(), Some(0));
    // 後ろに引数があるときは使い方・版にならず、ファイルとして扱う（存在しないファイルの誤り）。
    for args in [
        &["--version", "x"][..],
        &["--help", "x"][..],
        &["help", "x"][..],
    ] {
        let o = run(&d, args);
        assert_eq!(o.status.code(), Some(1), "{args:?}");
        assert!(o.stdout.is_empty(), "{args:?}");
    }
    let _ = std::fs::remove_dir_all(&d);
}
