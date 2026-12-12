//! Issue #1151 の B1（ADR 0096 決定 3）。実行指定行（1 行目の `#!`）に `--allow` などの旗が書かれたファイルは、
//! 直接実行（`./file`）でも `sigil <file>` でも実行しない。許可はファイルの中に書かず、`sigil` の起動の旗で与える。

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Output};

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");

fn program(shebang: &str, effects: &str, body: &str) -> String {
    program_in("run", shebang, effects, body)
}

/// モジュール名はパスから決まるので、ファイル名（拡張子なし）と合わせる。
fn program_in(module: &str, shebang: &str, effects: &str, body: &str) -> String {
    format!(
        "{shebang}\nmodule {module}\n  targets server\n  trust none\n\npub fn main() -> Int\n  intent \"試験用の入口\"\n  requires none\n  ensures none\n  effects {effects}\n{{\n{body}\n}}\n"
    )
}

struct Dir(PathBuf);

impl Dir {
    fn new(tag: &str) -> Self {
        let d = std::env::temp_dir().join(format!("sigil_1151_{tag}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        Dir(d)
    }

    /// 実行権限つきのスクリプトを書く。
    fn script(&self, name: &str, src: &str) -> PathBuf {
        let p = self.0.join(name);
        fs::write(&p, src).unwrap();
        fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
        p
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}
fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

/// `sigil <file>`（旗なし）。
fn via_sigil(d: &Dir, file: &PathBuf) -> Output {
    Command::new(SIGIL)
        .current_dir(&d.0)
        .arg(file)
        .env_remove("SIGIL_PROCESS_ALLOW")
        .output()
        .unwrap()
}

/// 直接実行（`./file`）。実行指定行の `env -S` が引数を分けて `sigil` に渡す。
fn direct(d: &Dir, file: &PathBuf) -> Output {
    Command::new(file)
        .current_dir(&d.0)
        .env_remove("SIGIL_PROCESS_ALLOW")
        .output()
        .unwrap()
}

fn shebang(flags: &str) -> String {
    format!("#!/usr/bin/env -S {SIGIL} {flags}")
}

fn assert_rejected_before_running(o: &Output, flag: &str) {
    assert_eq!(o.status.code(), Some(2), "{}", err(o));
    assert!(
        err(o).contains("実行指定行") && err(o).contains(flag),
        "{}",
        err(o)
    );
    assert_eq!(out(o), "", "実行されていない");
}

#[test]
fn allow_in_the_shebang_line_is_rejected_for_direct_execution() {
    let d = Dir::new("direct");
    let f = d.script(
        "run.sigil",
        &program(
            &shebang("--allow console"),
            "console",
            "console.log(&\"hi\");\n  return 0;",
        ),
    );
    let o = direct(&d, &f);
    assert_rejected_before_running(&o, "--allow");
}

#[test]
fn allow_in_the_shebang_line_is_rejected_for_sigil_file() {
    let d = Dir::new("viasigil");
    let f = d.script(
        "run.sigil",
        &program(
            &shebang("--allow console"),
            "console",
            "console.log(&\"hi\");\n  return 0;",
        ),
    );
    let o = via_sigil(&d, &f);
    assert_rejected_before_running(&o, "--allow");
}

#[test]
fn allow_is_rejected_even_when_the_given_permission_would_not_matter() {
    // 許可が要らない効果なしのファイルでも、実行指定行に旗が書かれていれば拒否する（書式だけで決める）。
    let d = Dir::new("noeffect");
    let f = d.script(
        "run.sigil",
        &program(&shebang("--allow console"), "none", "return 0;"),
    );
    assert_rejected_before_running(&direct(&d, &f), "--allow");
    assert_rejected_before_running(&via_sigil(&d, &f), "--allow");
}

#[test]
fn allow_equals_form_and_trust_base_are_rejected_too() {
    let d = Dir::new("variants");
    let eq = d.script(
        "eq.sigil",
        &program_in(
            "eq",
            "#!/usr/bin/env sigil --allow=console",
            "none",
            "return 0;",
        ),
    );
    assert_rejected_before_running(&via_sigil(&d, &eq), "--allow");
    let tb = d.script(
        "tb.sigil",
        &program_in("tb", &shebang("--trust-base app.main"), "none", "return 0;"),
    );
    assert_rejected_before_running(&direct(&d, &tb), "--trust-base");
    assert_rejected_before_running(&via_sigil(&d, &tb), "--trust-base");
}

#[test]
fn a_plain_shebang_still_runs_directly_and_stays_default_deny() {
    // 比較対象: 旗のない実行指定行は直接実行でも通常どおり動く（上の拒否が「実行できなかった」ためではないことの確認）。
    let d = Dir::new("plain");
    let ok = d.script(
        "ok.sigil",
        &program_in("ok", &shebang(""), "none", "return 7;"),
    );
    let o = direct(&d, &ok);
    assert_eq!(o.status.code(), Some(7), "{}", err(&o));
    // 許可は旗でだけ与えられる。旗のない実行指定行のままでは、効果は拒否される。
    let denied = d.script(
        "denied.sigil",
        &program_in(
            "denied",
            &shebang(""),
            "console",
            "console.log(&\"hi\");\n  return 0;",
        ),
    );
    let o = direct(&d, &denied);
    assert_eq!(o.status.code(), Some(70), "{}", err(&o));
    assert_eq!(out(&o), "");
}

#[test]
fn flags_given_to_sigil_itself_still_work_when_the_shebang_has_none() {
    let d = Dir::new("cli");
    let f = d.script(
        "run.sigil",
        &program(
            "#!/usr/bin/env sigil",
            "console",
            "console.log(&\"hi\");\n  return 0;",
        ),
    );
    let o = Command::new(SIGIL)
        .current_dir(&d.0)
        .args(["--allow", "console"])
        .arg(&f)
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert_eq!(out(&o), "hi\n");
}

/// B2（ADR 0096 決定 3）。型つきの入口の引数も `--allow env.args` が要る。
#[test]
fn typed_entry_arguments_need_allow_env_args() {
    let d = Dir::new("b2");
    let src = program_in("t", "#!/usr/bin/env sigil", "none", "return n;")
        .replace("fn main()", "fn main(n: Int)");
    let f = d.script("t.sigil", &src);
    let o = Command::new(SIGIL)
        .current_dir(&d.0)
        .arg(&f)
        .arg("5")
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(70), "{}", err(&o));
    assert!(err(&o).contains("env.args"), "{}", err(&o));
    let o = Command::new(SIGIL)
        .current_dir(&d.0)
        .args(["--allow", "env.args"])
        .arg(&f)
        .arg("5")
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(5), "{}", err(&o));
}

/// B4（ADR 0096 決定 2）。`Int` を基底にした篩型の戻り値も、`Int` と同じく下位 8 ビットが終了コードになる。
#[test]
fn int_based_refinement_return_maps_to_exit_code() {
    let d = Dir::new("b4");
    let src = program_in("r", "#!/usr/bin/env sigil", "none", "return 300;")
        .replace("fn main() -> Int", "fn main() -> Small")
        .replace(
            "pub fn main",
            "pub type Small = Int where self >= 0;\n\npub fn main",
        );
    let f = d.script("r.sigil", &src);
    let o = Command::new(SIGIL)
        .current_dir(&d.0)
        .arg(&f)
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(300 & 0xff), "{}", err(&o));
    // 比較対象: `Int` の 300 も同じ。
    let g = d.script(
        "q.sigil",
        &program_in("q", "#!/usr/bin/env sigil", "none", "return 300;"),
    );
    let o = Command::new(SIGIL)
        .current_dir(&d.0)
        .arg(&g)
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(300 & 0xff), "{}", err(&o));
}

fn denied_run(d: &Dir, file: &PathBuf, extra: &[&str]) -> Output {
    Command::new(SIGIL)
        .current_dir(&d.0)
        .args(extra)
        .arg(file)
        .output()
        .unwrap()
}

/// A5: 通信の効果は、許可が無ければ実行の前に拒否する（終了コード 70、出力なし）。許可のない側だけが落ちる。
#[test]
fn net_effects_are_denied_without_their_own_allow() {
    let d = Dir::new("net");
    let client = program_in(
        "nc",
        "#!/usr/bin/env sigil",
        "net.client, task.suspend",
        "match net.connect(&\"127.0.0.1\", 9) {\n    Ok(c) => { return 0; }\n    Err(e) => { return 3; }\n  }",
    );
    let f = d.script("nc.sigil", &client);
    let o = denied_run(&d, &f, &[]);
    assert_eq!(o.status.code(), Some(70), "{}", err(&o));
    assert!(err(&o).contains("net.client"), "{}", err(&o));
    // 別の効果の許可（net.server・console）では通らない。
    for other in ["net.server=127.0.0.1:9", "console"] {
        let o = denied_run(&d, &f, &["--allow", other]);
        assert_eq!(o.status.code(), Some(70), "{other}: {}", err(&o));
    }
    let server = program_in(
        "ns",
        "#!/usr/bin/env sigil",
        "net.server",
        "match net.listen(&\"127.0.0.1\", 0, 1) {\n    Ok(l) => { return 0; }\n    Err(e) => { return 3; }\n  }",
    );
    let g = d.script("ns.sigil", &server);
    let o = denied_run(&d, &g, &[]);
    assert_eq!(o.status.code(), Some(70), "{}", err(&o));
    assert!(err(&o).contains("net.server"), "{}", err(&o));
    let o = denied_run(&d, &g, &["--allow", "net.client=127.0.0.1:9"]);
    assert_eq!(o.status.code(), Some(70), "{}", err(&o));
}

/// A5: `--fs-double 仮のパス=実ファイル`（正しい書式）でも、許可の旗が無ければファイルの読み込みは拒否する。
#[test]
fn fs_double_does_not_replace_the_read_allow() {
    let d = Dir::new("fsd");
    let real = d.0.join("real.txt");
    fs::write(&real, "x").unwrap();
    let src = program_in(
        "fd",
        "#!/usr/bin/env sigil",
        "fs.read",
        "match fs.read(&Path.new(&\"/virtual/x\")) {\n    Ok(_) => { return 0; }\n    Err(_) => { return 3; }\n  }",
    );
    let f = d.script("fd.sigil", &src);
    let dbl = format!("/virtual/x={}", real.display());
    let o = denied_run(&d, &f, &["--fs-double", &dbl]);
    assert_eq!(o.status.code(), Some(70), "{}", err(&o));
    assert!(err(&o).contains("fs.read"), "{}", err(&o));
    assert_eq!(out(&o), "");
}

/// A5: `sigil repl` も既定拒否の経路を通る（効果を使う入力は `--allow` が無ければ止まり、あれば動く）。
#[test]
fn repl_goes_through_the_default_deny_path() {
    use std::io::Write;
    use std::process::Stdio;
    let run = |extra: &[&str]| {
        let mut c = Command::new(SIGIL)
            .arg("repl")
            .args(extra)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        c.stdin
            .take()
            .unwrap()
            .write_all(b"console.log(&\"hi\")\n")
            .unwrap();
        c.wait_with_output().unwrap()
    };
    let o = run(&[]);
    assert_eq!(o.status.code(), Some(70), "{}", err(&o));
    assert!(err(&o).contains("console"), "{}", err(&o));
    assert!(!out(&o).contains("hi"), "{}", out(&o));
    let o = run(&["--allow", "console"]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert!(out(&o).contains("hi"), "{}", out(&o));
}

/// Codex P1: `env -S` は引用符を外して `sigil` へ渡すので、引用付きの旗でも拒否する。
#[test]
fn quoted_or_escaped_flags_in_the_shebang_are_rejected_for_direct_execution() {
    let d = Dir::new("quoted");
    for (i, line) in [
        format!("#!/usr/bin/env -S {SIGIL} \"--allow\" console"),
        format!("#!/usr/bin/env -S {SIGIL} '--allow' console"),
        format!("#!/usr/bin/env -S {SIGIL} --trust-\"base\" app.main"),
        // `env -S` の `${名前}` は未設定なら空に展開される（`--${SIGIL_UNUSED_1151}allow` は `--allow` になる）。
        format!("#!/usr/bin/env -S {SIGIL} --${{SIGIL_UNUSED_1151}}allow console"),
        // 引用符の外の `\_` は引数の区切り（`--allow` と `console` の 2 語になる）。
        format!("#!/usr/bin/env -S {SIGIL} --allow\\_console"),
    ]
    .iter()
    .enumerate()
    {
        let m = format!("q{i}");
        let f = d.script(
            &format!("{m}.sigil"),
            &program_in(&m, line, "console", "console.log(&\"hi\");\n  return 0;"),
        );
        let o = direct(&d, &f);
        assert_eq!(o.status.code(), Some(2), "{line}: {}", err(&o));
        assert_eq!(out(&o), "", "{line}");
    }
}
