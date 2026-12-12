use sigil::exec::{Failure, Options, Outcome, RunError, StopKind};
use sigil::ir_eval;

const SOURCE: &str = r#"module test.console_read_line
  targets server
  trust none

fn one() -> Option<String>
  intent "標準入力を1行読む"
  requires none
  ensures none
  effects console
{
  return console.read_line();
}

fn many() -> (Option<String>, Option<String>, Option<String>, Option<String>, Option<String>)
  intent "同じ入力から順に読み、EOFを繰り返し確かめる"
  requires none
  ensures none
  effects console
{
  return (console.read_line(), console.read_line(), console.read_line(), console.read_line(), console.read_line());
}

fn main()
  intent "パイプから1行読み、受け取った本文を出力して終了する"
  requires none
  ensures none
  effects console, process
{
  match console.read_line() {
    Option.Some(line) => { console.log(&line); }
    Option.None => {}
  }
  process.exit(0);
}
"#;

fn run_with_stdin(func: &str, bytes: &[u8]) -> Result<Outcome, Failure> {
    let opts = Options {
        stdin_bytes: Some(bytes.to_vec()),
        ..Options::captured()
    };
    ir_eval::run_with(SOURCE, func, &[], &opts)
}

#[test]
fn reads_one_line_at_a_time_and_preserves_eof() {
    let got = run_with_stdin("many", "こんにちは\r\n\n末尾".as_bytes()).unwrap();
    assert_eq!(
        got.value,
        r#"(Some("こんにちは"), Some(""), Some("末尾"), None, None)"#
    );
    assert_eq!(run_with_stdin("one", b"").unwrap().value, "None");
    assert_eq!(
        run_with_stdin("one", b"\rinside\r").unwrap().value,
        r#"Some("\rinside\r")"#
    );
}

#[test]
fn stops_on_invalid_utf8() {
    let err = run_with_stdin("one", b"\xff\r\n").unwrap_err();
    assert!(
        matches!(err.error, RunError::Stop(ref stop)
            if stop.kind == StopKind::EnsuresViolated && stop.func.ends_with(".decode_stdin_line")),
        "{err:?}"
    );
}

#[test]
fn caps_payload_at_64_kib_excluding_lf_and_crlf() {
    let text = "é".repeat(32 * 1024);
    let expected = format!("Some(\"{text}\")");
    for ending in ["", "\n", "\r\n"] {
        let input = format!("{text}{ending}");
        let got = run_with_stdin("one", input.as_bytes()).unwrap();
        assert!(got.value == expected, "terminator: {ending:?}");
    }
    for ending in ["x", "\r", "\r\r\n"] {
        let input = format!("{text}{ending}");
        let err = run_with_stdin("one", input.as_bytes()).unwrap_err();
        assert!(
            matches!(err.error, RunError::Stop(ref stop)
                if stop.kind == StopKind::RequiresViolated
                && stop.func.ends_with(".require_stdin_line_within_limit")),
            "{err:?}"
        );
    }
}

#[test]
fn requires_console_effect_and_server_target() {
    let no_effect = SOURCE.replacen("effects console", "effects none", 1);
    assert_eq!(
        sigil::check::check(&no_effect).unwrap_err().kind,
        sigil::ErrorKind::EffectMissing
    );
    let browser = SOURCE.replacen("targets server", "targets browser", 1);
    assert_eq!(
        sigil::check::check(&browser).unwrap_err().kind,
        sigil::ErrorKind::TargetMismatch
    );
    let bare = SOURCE.replacen("targets server", "targets bare", 1);
    assert_eq!(
        sigil::check::check(&bare).unwrap_err().kind,
        sigil::ErrorKind::OsItemInCore
    );
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod linux {
    use super::{common, SOURCE};
    use std::fs::File;
    use std::io::Write;
    use std::process::{Command, Output, Stdio};

    const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");

    fn piped(mut command: Command) -> Output {
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all("標準入力\r\n".as_bytes())
            .unwrap();
        child.wait_with_output().unwrap()
    }

    #[test]
    fn reads_real_stdin_and_stops_on_read_failure() {
        let (root, source) = common::stage_src("console_read_line", SOURCE);
        let cli = || {
            let mut command = Command::new(SIGIL);
            command
                .arg("run")
                .arg("--root")
                .arg(&root)
                .arg(&source)
                .arg("one");
            command
        };

        let ok = piped(cli());
        assert!(
            ok.status.success(),
            "{}",
            String::from_utf8_lossy(&ok.stderr)
        );
        assert_eq!(ok.stdout, "Some(\"標準入力\")\n".as_bytes());

        let write_only = File::create(root.join("write_only")).unwrap();
        let failed = cli().stdin(write_only).output().unwrap();
        assert_eq!(
            failed.status.code(),
            Some(i32::from(sigil::exec::STOP_EXIT_CODE))
        );
        assert!(String::from_utf8_lossy(&failed.stderr).contains("require_stdin_read_succeeded"));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn script_and_native_read_the_same_line() {
        let (root, source) = common::stage_src("console_read_line_script", SOURCE);
        let mut script = Command::new(SIGIL);
        // スクリプトの形は効果を既定で全拒否する。使う効果だけを許可する（ADR 0096 決定 3）。
        script
            .arg("--root")
            .arg(&root)
            .args(["--allow", "console", "--allow", "process.exit"])
            .arg(&source);
        let evaluated = piped(script);

        let exe = root.join("read_line");
        let built = Command::new(SIGIL)
            .arg("build")
            .arg("--root")
            .arg(&root)
            .arg(&source)
            .arg("main")
            .arg("-o")
            .arg(&exe)
            .output()
            .unwrap();
        assert!(
            built.status.success(),
            "{}",
            String::from_utf8_lossy(&built.stderr)
        );
        let native = piped(Command::new(&exe));
        let closed = Command::new("sh")
            .args(["-c", "exec 0<&-; exec \"$@\"", "sh"])
            .arg(exe)
            .output()
            .unwrap();
        std::fs::remove_dir_all(root).unwrap();

        for out in [evaluated, native] {
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
            assert_eq!(out.stdout, "標準入力\n".as_bytes());
        }
        assert!(
            closed.status.success(),
            "{}",
            String::from_utf8_lossy(&closed.stderr)
        );
        assert!(closed.stdout.is_empty());
    }
}
