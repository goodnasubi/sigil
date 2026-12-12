//! Issue #1110（ADR 0096 決定 3・5、P3-1c）。スクリプトの形の効果の許可（`--allow`、既定は全拒否）。
//! 許可のない効果は入口の宣言で（実行前）、または使う時に（実行中）止まり、許可は
//! ファイル・環境変数・`--fs-double`・`--trust-base` では広げられない。

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");
const ENTRY: &str = "app/main.sigil";

fn program(params: &str, ret: &str, effects: &str, body: &str) -> String {
    format!(
        "#!/usr/bin/env sigil\nmodule app.main\n  targets server\n  trust none\n\npub fn main({params}) -> {ret}\n  intent \"試験用の入口\"\n  requires none\n  ensures none\n  effects {effects}\n{{\n{body}\n}}\n"
    )
}

struct Script {
    root: PathBuf,
}

impl Script {
    fn new(tag: &str, source: &str) -> Self {
        let root = std::env::temp_dir().join(format!("sigil_1110_{tag}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("app")).unwrap();
        fs::write(root.join(ENTRY), source).unwrap();
        Self { root }
    }

    fn cmd(&self, args: &[&str]) -> Command {
        let mut c = Command::new(SIGIL);
        c.current_dir(&self.root)
            .args(args)
            .env_remove("SIGIL_PROCESS_ALLOW");
        c
    }

    fn sigil(&self, args: &[&str]) -> Output {
        self.cmd(args).output().unwrap()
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
fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn assert_denied(o: &Output) {
    assert_eq!(code(o), Some(70), "{}", err(o));
    assert!(err(o).contains("効果の許可がない"), "{}", err(o));
}

#[test]
fn console_is_denied_by_default_before_running() {
    let s = Script::new(
        "con",
        &program("", "Int", "console", "console.log(&\"hi\");\n  return 0;"),
    );
    let o = s.sigil(&[ENTRY]);
    assert_denied(&o);
    assert!(err(&o).contains("console"));
    assert_eq!(out(&o), "");
    let o = s.sigil(&["--allow", "console", ENTRY]);
    assert_eq!(code(&o), Some(0), "{}", err(&o));
    assert_eq!(out(&o), "hi\n");
}

#[test]
fn env_args_and_env_get_need_their_own_flags() {
    let s = Script::new(
        "env",
        &program(
            "",
            "Int",
            "env",
            "match env.get(&\"SIGIL_1110_X\") {\n    Some(_) => { return 1; }\n    None => { return 2; }\n  }",
        ),
    );
    assert_denied(&s.sigil(&[ENTRY]));
    // 別の名前の許可では足りない（宣言は通り、使う時に止まる）。
    let o = s.sigil(&["--allow", "env.get=OTHER", ENTRY]);
    assert_denied(&o);
    let mut c = s.cmd(&["--allow", "env.get=SIGIL_1110_X", ENTRY]);
    let o = c.env("SIGIL_1110_X", "1").output().unwrap();
    assert_eq!(code(&o), Some(1), "{}", err(&o));

    let a = Script::new(
        "args",
        &program("", "Int", "env", "let a = env.args();\n  return a.len();"),
    );
    assert_denied(&a.sigil(&["--raw-argv", ENTRY, "x"]));
    let o = a.sigil(&["--allow", "env.args", "--raw-argv", ENTRY, "x", "y"]);
    assert_eq!(code(&o), Some(2), "{}", err(&o));
}

#[test]
fn fs_read_is_limited_to_the_allowed_directory() {
    let body = "match fs.read(&Path.new(&p)) {\n    Ok(_) => { return 0; }\n    Err(_) => { return 3; }\n  }";
    let s = Script::new("fsr", &program("p: String", "Int", "fs.read", body));
    let ok = s.root.join("data/a.txt");
    fs::create_dir_all(ok.parent().unwrap()).unwrap();
    fs::write(&ok, "x").unwrap();
    let other = s.root.join("other.txt");
    fs::write(&other, "x").unwrap();
    let ok = ok.to_str().unwrap();
    let other = other.to_str().unwrap();
    let allow = format!("fs.read={}", s.root.join("data").display());

    assert_denied(&s.sigil(&[ENTRY, ok]));
    let o = s.sigil(&["--allow", "env.args", "--allow", &allow, ENTRY, ok]);
    assert_eq!(code(&o), Some(0), "{}", err(&o));
    // 許可ディレクトリの外は使う時に止まる。`..` でも出られない。
    assert_denied(&s.sigil(&["--allow", "env.args", "--allow", &allow, ENTRY, other]));
    let dotdot = s.root.join("data/../other.txt");
    assert_denied(&s.sigil(&[
        "--allow",
        "env.args",
        "--allow",
        &allow,
        ENTRY,
        dotdot.to_str().unwrap(),
    ]));
    // 読む許可は書く許可ではない。
    let w = format!("fs.write={}", s.root.join("data").display());
    assert_denied(&s.sigil(&["--allow", "env.args", "--allow", &w, ENTRY, ok]));
}

#[test]
fn fs_write_is_limited_to_the_allowed_directory() {
    let body = "match fs.write(&Path.new(&p), &\"x\") {\n    Ok(_) => { return 0; }\n    Err(_) => { return 3; }\n  }";
    let s = Script::new("fsw", &program("p: String", "Int", "fs.write", body));
    fs::create_dir_all(s.root.join("data")).unwrap();
    let inside = s.root.join("data/a.txt");
    let outside = s.root.join("b.txt");
    let allow = format!("fs.write={}", s.root.join("data").display());
    assert_denied(&s.sigil(&[ENTRY, inside.to_str().unwrap()]));
    let o = s.sigil(&[
        "--allow",
        "env.args",
        "--allow",
        &allow,
        ENTRY,
        inside.to_str().unwrap(),
    ]);
    assert_eq!(code(&o), Some(0), "{}", err(&o));
    assert!(inside.exists());
    assert_denied(&s.sigil(&[
        "--allow",
        "env.args",
        "--allow",
        &allow,
        ENTRY,
        outside.to_str().unwrap(),
    ]));
    assert!(!outside.exists());
}

#[test]
fn symlink_cannot_escape_the_allowed_directory() {
    let body = "match fs.read(&Path.new(&p)) {\n    Ok(_) => { return 0; }\n    Err(_) => { return 3; }\n  }";
    let s = Script::new("sym", &program("p: String", "Int", "fs.read", body));
    fs::create_dir_all(s.root.join("data")).unwrap();
    fs::write(s.root.join("secret.txt"), "x").unwrap();
    std::os::unix::fs::symlink(s.root.join("secret.txt"), s.root.join("data/link")).unwrap();
    let allow = format!("fs.read={}", s.root.join("data").display());
    let link = s.root.join("data/link");
    assert_denied(&s.sigil(&[
        "--allow",
        "env.args",
        "--allow",
        &allow,
        ENTRY,
        link.to_str().unwrap(),
    ]));
}

#[test]
fn dotdot_after_a_symlink_is_resolved_like_the_os() {
    // `data/link` は許可の外の `outside/sub` を指す。OS は `data/link/../secret.txt` を `outside/secret.txt` と読む。
    let body = "match fs.read(&Path.new(&p)) {\n    Ok(_) => { return 0; }\n    Err(_) => { return 3; }\n  }";
    let s = Script::new("dd", &program("p: String", "Int", "fs.read", body));
    fs::create_dir_all(s.root.join("data")).unwrap();
    fs::create_dir_all(s.root.join("outside/sub")).unwrap();
    fs::write(s.root.join("outside/secret.txt"), "x").unwrap();
    fs::write(s.root.join("data/secret.txt"), "x").unwrap();
    std::os::unix::fs::symlink(s.root.join("outside/sub"), s.root.join("data/link")).unwrap();
    let allow = format!("fs.read={}", s.root.join("data").display());
    let p = format!("{}/data/link/../secret.txt", s.root.display());
    assert_denied(&s.sigil(&["--allow", "env.args", "--allow", &allow, ENTRY, &p]));
}

#[test]
fn unlisted_categories_are_always_denied() {
    let s = Script::new(
        "clk",
        &program(
            "",
            "Int",
            "clock",
            "let t = clock.monotonic_nanos();\n  return 0;",
        ),
    );
    assert_denied(&s.sigil(&[ENTRY]));
    let o = s.sigil(&["--allow", "clock", ENTRY]);
    assert_eq!(code(&o), Some(0), "{}", err(&o));
}

#[test]
fn process_exit_needs_its_flag() {
    let s = Script::new(
        "exit",
        &program("", "Int", "process", "process.exit(4);\n  return 0;"),
    );
    assert_denied(&s.sigil(&[ENTRY]));
    let o = s.sigil(&["--allow", "process.exit", ENTRY]);
    assert_eq!(code(&o), Some(4), "{}", err(&o));
}

#[test]
fn permission_cannot_be_widened_by_file_env_or_other_flags() {
    let s = Script::new(
        "wide",
        &program("", "Int", "console", "console.log(&\"hi\");\n  return 0;"),
    );
    // ファイルの中身は許可を与えない。実行指定行（1 行目）に旗を書いたファイルは実行しない（Issue #1151 B1。
    // 直接実行との両方の固定は tests/script_shebang_1151.rs）。
    let src = fs::read_to_string(s.root.join(ENTRY)).unwrap();
    fs::write(
        s.root.join(ENTRY),
        src.replace(
            "#!/usr/bin/env sigil",
            "#!/usr/bin/env sigil --allow console",
        ),
    )
    .unwrap();
    let o = s.sigil(&[ENTRY]);
    assert_eq!(code(&o), Some(2), "{}", err(&o));
    assert_eq!(out(&o), "");
    // 以降は元の（旗のない）ファイルで、環境変数などが許可にならないことを見る。
    fs::write(s.root.join(ENTRY), src).unwrap();
    // 環境変数・`--fs-double`・`--trust-base` は許可ではない。
    let mut c = s.cmd(&[ENTRY]);
    c.env("SIGIL_ALLOW", "console")
        .env("SIGIL_PROCESS_ALLOW", "/bin/true");
    assert_denied(&c.output().unwrap());
    let o = s.sigil(&["--fs-double", ENTRY]);
    assert!(code(&o) == Some(70) || code(&o) == Some(2), "{}", err(&o));
    assert_ne!(code(&o), Some(0));
    assert_eq!(out(&o), "");
    let o = s.sigil(&["--trust-base", ENTRY]);
    assert_ne!(code(&o), Some(0));
    assert_eq!(out(&o), "");
}

#[test]
fn bad_allow_syntax_and_sigil_run_are_rejected() {
    let s = Script::new(
        "bad",
        &program("", "Int", "console", "console.log(&\"hi\");\n  return 0;"),
    );
    for spec in [
        "foo",
        "fs.read",
        "fs.read=",
        "net.client=x",
        "env.get=",
        "process=rel",
    ] {
        let o = s.sigil(&["--allow", spec, ENTRY]);
        assert_eq!(code(&o), Some(2), "{spec}: {}", err(&o));
    }
    let o = s.sigil(&["run", "--allow", "console", ENTRY, "main"]);
    assert_eq!(code(&o), Some(2), "{}", err(&o));
}

const PROC: &str = "let args = List.new();\n  let opts = RunOptions { cwd: \"/\", env: List.new(), timeout_ms: 5000, max_output: 1000 };\n  match process.run(&p, &args, &opts) {\n    Ok(_) => { return 0; }\n    Err(ProcessError.NotAllowed) => { return 5; }\n    Err(_) => { return 6; }\n  }";

#[test]
fn process_needs_both_the_flag_and_the_environment_variable() {
    let s = Script::new("proc", &program("p: String", "Int", "process", PROC));
    let t = "/usr/bin/true";
    // フラグなし: 実行前に止まる。
    assert_denied(&s.sigil(&[ENTRY, t]));
    // フラグだけ: 環境変数側が拒否し、`NotAllowed` が返る。
    let o = s.sigil(&[
        "--allow",
        "env.args",
        "--allow",
        &format!("process={t}"),
        ENTRY,
        t,
    ]);
    assert_eq!(code(&o), Some(5), "{}", err(&o));
    // 環境変数だけ: フラグが無いので止まる。
    let mut c = s.cmd(&[ENTRY, t]);
    assert_denied(&c.env("SIGIL_PROCESS_ALLOW", t).output().unwrap());
    // 両方: 動く。
    let mut c = s.cmd(&[
        "--allow",
        "env.args",
        "--allow",
        &format!("process={t}"),
        ENTRY,
        t,
    ]);
    let o = c.env("SIGIL_PROCESS_ALLOW", t).output().unwrap();
    assert_eq!(code(&o), Some(0), "{}", err(&o));
    // 別のプログラムは、環境変数が許していてもフラグが許さなければ止まる。
    let mut c = s.cmd(&[
        "--allow",
        "env.args",
        "--allow",
        &format!("process={t}"),
        ENTRY,
        "/usr/bin/false",
    ]);
    let o = c
        .env("SIGIL_PROCESS_ALLOW", "/usr/bin/false")
        .output()
        .unwrap();
    assert_denied(&o);
}

#[test]
fn every_run_path_goes_through_run_project_with() {
    // 呼び出し経路の確認: 許可の検査は `execute_roots`（`run_project_with` の唯一の入口）の中にある。
    let main = fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/main.rs")).unwrap();
    let ev =
        fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/ir_eval/mod.rs")).unwrap();
    assert!(ev.contains("permission::check_entry"));
    assert!(main.contains("permissions:"));
    assert!(
        !main.contains("check_entry"),
        "検査は main.rs ではなく評価器の中で行う"
    );
}

const OPEN: &str = "let opts = match mode {\n    \"w\" => OpenOptions.new().read(false).write(true),\n    \"rw\" => OpenOptions.new().read(true).write(true),\n    _ => OpenOptions.new().read(true),\n  };\n  match opts.open(&Path.new(&p)) {\n    Ok(f) => { let _ = f.close(); return 0; }\n    Err(_) => { return 3; }\n  }";

#[test]
fn handle_based_opens_are_checked_against_the_target_path() {
    let s = Script::new(
        "open",
        &program("p: String, mode: String", "Int", "fs", OPEN),
    );
    fs::create_dir_all(s.root.join("data")).unwrap();
    fs::create_dir_all(s.root.join("output")).unwrap();
    fs::write(s.root.join("data/secret"), "x").unwrap();
    fs::write(s.root.join("secret"), "x").unwrap();
    let rd = format!("fs.read={}", s.root.join("data").display());
    let wr = format!("fs.write={}", s.root.join("output").display());
    let secret = s.root.join("data/secret");
    let secret = secret.to_str().unwrap();
    // 絶対パスの走査（`/` を `O_PATH` で開く）は、許可したパスの配下なら通る。
    let o = s.sigil(&[
        "--allow", "env.args", "--allow", &rd, "--allow", &wr, ENTRY, secret, "r",
    ]);
    assert_eq!(code(&o), Some(0), "{}", err(&o));
    // 読む許可だけの領域は、ハンドル経由でも書けない。
    assert_denied(&s.sigil(&[
        "--allow", "env.args", "--allow", &rd, "--allow", &wr, ENTRY, secret, "w",
    ]));
    // 読み書きで開くには両方の許可が要る。
    let rw = format!("fs.write={}", s.root.join("data").display());
    let o = s.sigil(&[
        "--allow", "env.args", "--allow", &rd, "--allow", &rw, ENTRY, secret, "rw",
    ]);
    assert_eq!(code(&o), Some(0), "{}", err(&o));
    let ro = format!("fs.read={}", s.root.join("output").display());
    assert_denied(&s.sigil(&[
        "--allow", "env.args", "--allow", &rw, "--allow", &ro, ENTRY, secret, "rw",
    ]));
    // 許可の外は、ハンドル経由でも開けない。
    let outside = s.root.join("secret");
    assert_denied(&s.sigil(&[
        "--allow",
        "env.args",
        "--allow",
        &rd,
        "--allow",
        &wr,
        ENTRY,
        outside.to_str().unwrap(),
        "r",
    ]));
}

#[test]
fn process_exit_is_checked_when_used() {
    let s = Script::new("pexit", &program("", "Int", "process", PROC_EXIT));
    // 実行ファイルの許可だけでは `process.exit` は動かない。
    assert_denied(&s.sigil(&["--allow", "process=/usr/bin/true", ENTRY]));
}

const PROC_EXIT: &str = "if false {\n    process.exit(4);\n  }\n  process.exit(4);\n  return 0;";

#[test]
fn traversal_handles_and_fchmod_follow_the_target_permissions() {
    let s = Script::new(
        "trav",
        &program("p: String, mode: String", "Int", "fs", OPEN),
    );
    fs::create_dir_all(s.root.join("output/sub")).unwrap();
    fs::create_dir_all(s.root.join("unrelated")).unwrap();
    fs::write(s.root.join("output/sub/file"), "x").unwrap();
    let wr = format!("fs.write={}", s.root.join("output").display());
    let rd = format!("fs.read={}", s.root.join("unrelated").display());
    let target = s.root.join("output/sub/file");
    // 書く許可の配下は、途中のディレクトリを走査しても読む許可を要らない。
    let o = s.sigil(&[
        "--allow",
        "env.args",
        "--allow",
        &wr,
        "--allow",
        &rd,
        ENTRY,
        target.to_str().unwrap(),
        "w",
    ]);
    assert_eq!(code(&o), Some(0), "{}", err(&o));
}

#[test]
fn fchmod_needs_the_write_permission_of_the_target() {
    let body = "match OpenOptions.new().read(true).open(&Path.new(&p)) {\n    Ok(f) => {\n      let r = f.set_mode(384);\n      let _ = f.close();\n      match r { Ok(_) => { return 0; } Err(_) => { return 3; } }\n    }\n    Err(_) => { return 4; }\n  }";
    let s = Script::new("chmod", &program("p: String", "Int", "fs", body));
    fs::create_dir_all(s.root.join("data")).unwrap();
    fs::create_dir_all(s.root.join("output")).unwrap();
    fs::write(s.root.join("data/file"), "x").unwrap();
    let f = s.root.join("data/file");
    let rd = format!("fs.read={}", s.root.join("data").display());
    let wr = format!("fs.write={}", s.root.join("output").display());
    // 読む許可だけで開いた fd の権限ビットは変えられない。
    assert_denied(&s.sigil(&[
        "--allow",
        "env.args",
        "--allow",
        &rd,
        "--allow",
        &wr,
        ENTRY,
        f.to_str().unwrap(),
    ]));
    let wd = format!("fs.write={}", s.root.join("data").display());
    let o = s.sigil(&[
        "--allow",
        "env.args",
        "--allow",
        &rd,
        "--allow",
        &wd,
        ENTRY,
        f.to_str().unwrap(),
    ]);
    assert_eq!(code(&o), Some(0), "{}", err(&o));
}

#[test]
fn removing_a_link_is_checked_on_the_link_itself() {
    let body = "match fs.remove_file(&Path.new(&p)) {\n    Ok(_) => { return 0; }\n    Err(_) => { return 3; }\n  }";
    let s = Script::new("rm", &program("p: String", "Int", "fs", body));
    fs::create_dir_all(s.root.join("output")).unwrap();
    fs::create_dir_all(s.root.join("outside")).unwrap();
    fs::write(s.root.join("output/file"), "x").unwrap();
    std::os::unix::fs::symlink(s.root.join("output/file"), s.root.join("outside/link")).unwrap();
    let wr = format!("fs.write={}", s.root.join("output").display());
    let rd = format!("fs.read={}", s.root.join("output").display());
    // 許可の外のリンク自体は、指す先が許可の中でも消せない。
    let link = s.root.join("outside/link");
    assert_denied(&s.sigil(&[
        "--allow",
        "env.args",
        "--allow",
        &wr,
        "--allow",
        &rd,
        ENTRY,
        link.to_str().unwrap(),
    ]));
    assert!(link.symlink_metadata().is_ok());
    let inside = s.root.join("output/file");
    let o = s.sigil(&[
        "--allow",
        "env.args",
        "--allow",
        &wr,
        "--allow",
        &rd,
        ENTRY,
        inside.to_str().unwrap(),
    ]);
    assert_eq!(code(&o), Some(0), "{}", err(&o));
}
