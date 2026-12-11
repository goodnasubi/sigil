//! Issue #1104（ADR 0096 決定 2・5、P3-1b）。スクリプトの形（`sigil <ファイル> [引数...]`）の
//! 引数・標準出力・標準エラー出力・終了コードを CLI から確かめる。`sigil run` は変わらない。

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");
const ENTRY: &str = "app/main.sigil";

/// 入口 `main` の宣言を組み立てる。
fn program(params: &str, ret: &str, effects: &str, body: &str) -> String {
    let ret = if ret.is_empty() {
        String::new()
    } else {
        format!(" -> {ret}")
    };
    format!(
        "#!/usr/bin/env sigil\nmodule app.main\n  targets server\n  trust none\n\npub fn main({params}){ret}\n  intent \"試験用の入口\"\n  requires none\n  ensures none\n  effects {effects}\n{{\n{body}\n}}\n"
    )
}

struct Script {
    root: PathBuf,
}

impl Script {
    fn new(tag: &str, source: &str) -> Self {
        let root = std::env::temp_dir().join(format!("sigil_1104_{tag}_{}", std::process::id()));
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

fn code(o: &Output) -> Option<i32> {
    o.status.code()
}

fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

#[test]
fn int_return_is_the_exit_code_and_is_not_printed() {
    let src = program(
        "n: Int",
        "Int",
        "console",
        "console.log(&n);\n  return n + 1;",
    );
    let s = Script::new("int", &src);
    let script = s.sigil(&[ENTRY, "6"]);
    assert_eq!(code(&script), Some(7), "{}", err(&script));
    // 標準出力は `console.log` の出力だけで、戻り値 7 は出ない。
    assert_eq!(script.stdout, b"6\n");
    // `sigil run` は従来どおり戻り値を出力し、終了コードは 0。
    let run = s.sigil(&["run", ENTRY, "main", "6"]);
    assert_eq!(code(&run), Some(0), "{}", err(&run));
    assert_eq!(run.stdout, b"6\n7\n");
}

#[test]
fn exit_code_keeps_the_low_eight_bits() {
    let src = program("n: Int", "Int", "none", "return n;");
    let s = Script::new("low8", &src);
    assert_eq!(code(&s.sigil(&[ENTRY, "0"])), Some(0));
    assert_eq!(code(&s.sigil(&[ENTRY, "255"])), Some(255));
    assert_eq!(code(&s.sigil(&[ENTRY, "256"])), Some(0));
    assert_eq!(code(&s.sigil(&[ENTRY, "-1"])), Some(255));
    assert!(s.sigil(&[ENTRY, "7"]).stdout.is_empty());
}

#[test]
fn unit_return_exits_zero_without_printing_the_value() {
    let src = program("", "", "console", "let s = \"hello\";\n  console.log(&s);");
    let s = Script::new("unit", &src);
    let script = s.sigil(&[ENTRY]);
    assert_eq!(code(&script), Some(0), "{}", err(&script));
    assert_eq!(script.stdout, b"hello\n");
    // `sigil run` は従来どおり `()` を出力する。
    let run = s.sigil(&["run", ENTRY, "main"]);
    assert_eq!(run.stdout, b"hello\n()\n");
}

#[test]
fn non_int_return_is_not_printed_and_exits_zero() {
    let src = program("", "String", "none", "return \"3\";");
    let s = Script::new("string", &src);
    let script = s.sigil(&[ENTRY]);
    assert_eq!(code(&script), Some(0), "{}", err(&script));
    assert!(script.stdout.is_empty());
    assert_eq!(s.sigil(&["run", ENTRY, "main"]).stdout, b"\"3\"\n");
}

#[test]
fn process_exit_value_is_the_exit_code() {
    let src = program("", "Int", "process", "process.exit(9);\n  return 3;");
    let s = Script::new("exit", &src);
    let script = s.sigil(&[ENTRY]);
    assert_eq!(code(&script), Some(9), "{}", err(&script));
    assert!(script.stdout.is_empty());
    assert_eq!(code(&s.sigil(&["run", ENTRY, "main"])), Some(9));
}

#[test]
fn typed_arguments_follow_parse_arg() {
    let src = program(
        "a: Int, b: Bool, c: String",
        "Int",
        "console",
        "console.log(&c);\n  if b {\n    return a;\n  }\n  return 0;",
    );
    let s = Script::new("typed", &src);
    let t = s.sigil(&[ENTRY, "5", "true", "word"]);
    assert_eq!(code(&t), Some(5), "{}", err(&t));
    assert_eq!(t.stdout, b"word\n");
    let f = s.sigil(&[ENTRY, "5", "false", "word"]);
    assert_eq!(code(&f), Some(0), "{}", err(&f));
    // 引数の数が合わない入口の指定は失敗（1）。実行されない。
    let bad = s.sigil(&[ENTRY, "5"]);
    assert_eq!(code(&bad), Some(1));
    assert!(bad.stdout.is_empty());
}

#[test]
fn raw_argv_passes_the_tokens_to_env_args() {
    let src = program(
        "",
        "Int",
        "env",
        "let args = env.args();\n  return args.len();",
    );
    let s = Script::new("raw", &src);
    let out = s.sigil(&["--raw-argv", ENTRY, "x", "12", "[1,2]"]);
    assert_eq!(code(&out), Some(3), "{}", err(&out));
    assert!(out.stdout.is_empty());
}

#[test]
fn failing_check_does_not_run_the_script() {
    // 型エラーのスクリプト。実行されれば標準出力に出る `console.log` は走らない。
    let src = program(
        "",
        "Int",
        "console",
        "let s = \"side\";\n  console.log(&s);\n  return false;",
    );
    let s = Script::new("check", &src);
    let out = s.sigil(&[ENTRY]);
    assert_eq!(code(&out), Some(1));
    assert!(out.stdout.is_empty());
    assert!(err(&out).contains("型エラー"), "{}", err(&out));
}

#[test]
fn abnormal_stop_is_reported_like_run_with_exit_70() {
    let src = program("n: Int", "Int", "none", "return 10 / n;");
    let s = Script::new("stop", &src);
    let script = s.sigil(&[ENTRY, "0"]);
    let run = s.sigil(&["run", ENTRY, "main", "0"]);
    assert_eq!(code(&script), Some(70), "{}", err(&script));
    assert!(script.stdout.is_empty());
    assert_eq!(script.stderr, run.stderr);
    assert_eq!(code(&run), Some(70));
    assert!(!script.stderr.is_empty());
}

#[test]
fn missing_module_is_reported_on_stderr_with_exit_1() {
    let src = program("", "Int", "none", "return 1;")
        .replace("trust none\n", "trust none\n\nuse app.missing\n");
    let s = Script::new("module", &src);
    let out = s.sigil(&[ENTRY]);
    assert_eq!(code(&out), Some(1), "{}", err(&out));
    assert!(out.stdout.is_empty());
    assert!(!err(&out).is_empty());
    let run = s.sigil(&["run", ENTRY, "main"]);
    assert_eq!(code(&run), Some(1));
    assert_eq!(out.stderr, run.stderr);
}

#[test]
fn bad_usage_exits_two() {
    let src = program("", "Int", "none", "return 1;");
    let s = Script::new("usage", &src);
    let out = s.sigil(&["--root"]);
    assert_eq!(code(&out), Some(2));
    assert!(out.stdout.is_empty());
    assert!(err(&out).contains("--root"), "{}", err(&out));
    let dup = s.sigil(&["--fs-double", "a=b", "--fs-double", "a=c", ENTRY]);
    assert_eq!(code(&dup), Some(2));
}

#[test]
fn reference_int_return_is_not_an_exit_code() {
    // 判定は戻り値の表示ではなく、入口の宣言の戻り値の型（`Int` そのもの）で行う（Codex 指摘）。
    // `&Int` は参照先の整数をそのまま表示するが、終了コードにはしない。
    let src = program("n: &Int", "&Int", "none", "return n;");
    let s = Script::new("refint", &src);
    let script = s.sigil(&[ENTRY, "7"]);
    assert_eq!(code(&script), Some(0), "{}", err(&script));
    assert!(script.stdout.is_empty());
    // `sigil run` は従来どおり戻り値を出力する。
    assert_eq!(s.sigil(&["run", ENTRY, "main", "7"]).stdout, b"7\n");
}
