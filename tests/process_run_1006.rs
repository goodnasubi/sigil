//! Issue #1006（ADR 0088・0089）。評価器で `process.run` を実際に動かす。許可リスト・入力の規則・終了コード・時間切れ・出力超過・
//! シグナル・孫が出力を握る場合（`descendants_killed`）・起動失敗。`Busy` は並行呼び出しに依存し評価器には到達しないので、ここでは試験しない
//! （ADR 0088 決定 7。ネイティブの試験で行う）。

use std::path::PathBuf;
use std::process::Command;
use std::sync::OnceLock;

const PROGRAM: &str = r####"module app.main
targets server
trust none

pub fn t(p: String, a1: String, a2: String, timeout: Int, maxo: Int) -> Int
  intent "動作の確認"
  requires none
  ensures none
  effects process, console
{
  let mut args = List.new();
  if a1 != "-" {
    args.push(a1);
  }
  if a2 != "-" {
    args.push(a2);
  }
  let opts = RunOptions { cwd: "/", env: List.new(), timeout_ms: timeout, max_output: maxo };
  match process.run(&p, &args, &opts) {
    Ok(o) => {
      console.log(&"Ok");
      console.log(&o.code);
      console.log(&o.stdout.byte_len());
      console.log(&o.stderr.byte_len());
      console.log(&o.descendants_killed);
      return 0;
    }
    Err(ProcessError.NotAllowed) => { console.log(&"NotAllowed"); return 0; }
    Err(ProcessError.BadArgument) => { console.log(&"BadArgument"); return 0; }
    Err(ProcessError.Busy) => { console.log(&"Busy"); return 0; }
    Err(ProcessError.Timeout) => { console.log(&"Timeout"); return 0; }
    Err(ProcessError.OutputTooLarge) => { console.log(&"OutputTooLarge"); return 0; }
    Err(ProcessError.Signaled(s, k)) => { console.log(&"Signaled"); console.log(&s); console.log(&k); return 0; }
    Err(ProcessError.SpawnFailed) => { console.log(&"SpawnFailed"); return 0; }
  }
}
"####;

fn root() -> &'static PathBuf {
    static ROOT: OnceLock<PathBuf> = OnceLock::new();
    ROOT.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("sigil_process_1006_{}", std::process::id()));
        std::fs::create_dir_all(dir.join("app")).unwrap();
        std::fs::write(dir.join("app/main.sigil"), PROGRAM).unwrap();
        dir
    })
}

/// `process.run` を呼ぶ小さな Sigil プログラムを評価器で動かし、標準出力（行ごと）を返す。
fn run(
    allow: Option<&str>,
    program: &str,
    a1: &str,
    a2: &str,
    timeout: i64,
    max: i64,
) -> Vec<String> {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_sigil"));
    cmd.arg("run")
        .arg("--root")
        .arg(root())
        .arg(root().join("app/main.sigil"))
        .arg("t")
        .args([program, a1, a2, &timeout.to_string(), &max.to_string()])
        .env_remove("SIGIL_PROCESS_ALLOW")
        .env_remove("SIGIL_PROCESS_MAX");
    if let Some(a) = allow {
        cmd.env("SIGIL_PROCESS_ALLOW", a);
    }
    let out = cmd.output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(str::to_string)
        .collect()
}

const ALLOW: &str = "/bin/echo:/bin/sh:/bin/sleep:/usr/bin/yes:/nonexistent";

fn ok(code: &str, out: &str, err: &str, killed: &str) -> Vec<String> {
    ["Ok", code, out, err, killed, "0"]
        .map(String::from)
        .to_vec()
}

#[test]
fn echo_captures_stdout_and_exit_code() {
    assert_eq!(
        run(Some(ALLOW), "/bin/echo", "hi", "-", 5000, 4096),
        ok("0", "3", "0", "false")
    );
    assert_eq!(
        run(Some(ALLOW), "/bin/sh", "-c", "exit 3", 5000, 4096),
        ok("3", "0", "0", "false")
    );
}

#[test]
fn stderr_is_captured_separately() {
    assert_eq!(
        run(Some(ALLOW), "/bin/sh", "-c", "echo ab 1>&2", 5000, 4096),
        ok("0", "0", "3", "false")
    );
}

#[test]
fn empty_environment_and_closed_stdin() {
    // 環境は空: `$HOME` は空で、`echo` は改行だけ（1 バイト）。
    assert_eq!(
        run(
            Some(ALLOW),
            "/bin/sh",
            "-c",
            "echo \"$HOME$USER\"",
            5000,
            4096
        ),
        ok("0", "1", "0", "false")
    );
    // 標準入力は /dev/null: `read` は即 EOF で終了コード 1（`echo $?` は "1\n" の 2 バイト）。
    assert_eq!(
        run(Some(ALLOW), "/bin/sh", "-c", "read x; echo $?", 5000, 4096),
        ok("0", "2", "0", "false")
    );
}

#[test]
fn not_allowed_and_default_deny() {
    assert_eq!(
        run(Some(ALLOW), "/bin/ls", "-", "-", 5000, 4096)[0],
        "NotAllowed"
    );
    assert_eq!(
        run(None, "/bin/echo", "-", "-", 5000, 4096)[0],
        "NotAllowed"
    );
    assert_eq!(
        run(Some(""), "/bin/echo", "-", "-", 5000, 4096)[0],
        "NotAllowed"
    );
    // 不正な項が 1 つでもあれば、リスト全体が無効（既定拒否）。
    assert_eq!(
        run(
            Some("/bin/echo:relative"),
            "/bin/echo",
            "-",
            "-",
            5000,
            4096
        )[0],
        "NotAllowed"
    );
    assert_eq!(
        run(
            Some("/bin/echo:/bin/echo"),
            "/bin/echo",
            "-",
            "-",
            5000,
            4096
        )[0],
        "NotAllowed"
    );
    assert_eq!(
        run(Some("/bin/./echo"), "/bin/echo", "-", "-", 5000, 4096)[0],
        "NotAllowed"
    );
}

#[test]
fn bad_arguments() {
    for (p, t, m) in [
        ("bin/echo", 5000, 4096),
        ("/bin/../bin/echo", 5000, 4096),
        ("/bin/echo", 0, 4096),
        ("/bin/echo", 30001, 4096),
        ("/bin/echo", 5000, 0),
        ("/bin/echo", 5000, 16_777_217),
    ] {
        assert_eq!(
            run(Some(ALLOW), p, "-", "-", t, m)[0],
            "BadArgument",
            "{p} {t} {m}"
        );
    }
}

#[test]
fn spawn_failed_for_a_missing_program() {
    assert_eq!(
        run(Some(ALLOW), "/nonexistent", "-", "-", 5000, 4096)[0],
        "SpawnFailed"
    );
}

#[test]
fn timeout_kills_the_child() {
    let t = std::time::Instant::now();
    assert_eq!(
        run(Some(ALLOW), "/bin/sleep", "10s", "-", 300, 4096)[0],
        "Timeout"
    );
    assert!(
        t.elapsed() < std::time::Duration::from_secs(5),
        "{:?}",
        t.elapsed()
    );
}

#[test]
fn output_too_large() {
    assert_eq!(
        run(Some(ALLOW), "/usr/bin/yes", "-", "-", 5000, 1000)[0],
        "OutputTooLarge"
    );
}

#[test]
fn signaled_child() {
    assert_eq!(
        run(Some(ALLOW), "/bin/sh", "-c", "kill -9 $$", 5000, 4096),
        ["Signaled", "9", "false", "0"]
    );
}

#[test]
fn grandchild_holding_the_pipe_is_killed_after_the_grace() {
    let t = std::time::Instant::now();
    assert_eq!(
        run(Some(ALLOW), "/bin/sh", "-c", "sleep 5 & exit 0", 5000, 4096),
        ok("0", "0", "0", "true")
    );
    assert!(
        t.elapsed() < std::time::Duration::from_secs(4),
        "{:?}",
        t.elapsed()
    );
}

// --- 評価器とネイティブの一致（ADR 0088 決定 7。境界から離れた入力の固定の場面。`Busy` は対象外）---

const PARITY: &str = r####"module app.main
targets server
trust none

fn report(r: Result<ProcessOutput, ProcessError>)
  intent "結果の種類を出す"
  requires none
  ensures none
  effects console
{
  match r {
    Ok(o) => {
      console.log(&"Ok");
      console.log(&o.code);
      console.log(&o.stdout.byte_len());
      console.log(&o.stderr.byte_len());
      console.log(&o.descendants_killed);
    }
    Err(ProcessError.NotAllowed) => { console.log(&"NotAllowed"); }
    Err(ProcessError.BadArgument) => { console.log(&"BadArgument"); }
    Err(ProcessError.Busy) => { console.log(&"Busy"); }
    Err(ProcessError.Timeout) => { console.log(&"Timeout"); }
    Err(ProcessError.OutputTooLarge) => { console.log(&"OutputTooLarge"); }
    Err(ProcessError.Signaled(s, k)) => { console.log(&"Signaled"); console.log(&s); console.log(&k); }
    Err(ProcessError.SpawnFailed) => { console.log(&"SpawnFailed"); }
  }
}

fn go(p: &String, a1: &String, a2: &String, timeout: Int, maxo: Int)
  intent "1 つの呼び出し"
  requires none
  ensures none
  effects process, console
{
  let mut args = List.new();
  args.push(a1.clone());
  if a2 != "-" {
    args.push(a2.clone());
  }
  let opts = RunOptions { cwd: "/", env: List.new(), timeout_ms: timeout, max_output: maxo };
  report(process.run(&p, &args, &opts));
}

fn many(n: Int)
  intent "引数を n 個渡す（上限 64 ちょうどと超過。評価器とネイティブで同じ結果）"
  requires none
  ensures none
  effects process, console
{
  let mut args = List.new();
  let mut i = 0;
  while i < n {
    args.push("x");
    i = i + 1;
  }
  let opts = RunOptions { cwd: "/", env: List.new(), timeout_ms: 5000, max_output: 4096 };
  report(process.run(&"/bin/echo", &args, &opts));
}

pub fn main() -> Int
  intent "評価器とネイティブの一致を見る固定の場面（境界から離れた入力。ADR 0088 決定 7）"
  requires none
  ensures none
  effects process, console
{
  go(&"/bin/echo", &"hi", &"-", 5000, 4096);
  go(&"/bin/sh", &"-c", &"exit 3", 5000, 4096);
  go(&"/bin/sh", &"-c", &"echo ab 1>&2", 5000, 4096);
  go(&"/bin/sleep", &"10s", &"-", 300, 4096);
  go(&"/usr/bin/yes", &"-", &"-", 5000, 1000);
  go(&"/bin/sh", &"-c", &"kill -9 $$", 5000, 4096);
  go(&"/bin/sh", &"-c", &"sleep 5 & exit 0", 5000, 4096);
  go(&"/nonexistent", &"-", &"-", 5000, 4096);
  go(&"/bin/ls", &"-", &"-", 5000, 4096);
  many(64);
  many(65);
  go(&"bin/echo", &"-", &"-", 5000, 4096);
  return 0;
}
"####;

#[test]
fn evaluator_and_native_agree() {
    let dir =
        std::env::temp_dir().join(format!("sigil_process_1006_parity_{}", std::process::id()));
    std::fs::create_dir_all(dir.join("app")).unwrap();
    std::fs::write(dir.join("app/main.sigil"), PARITY).unwrap();
    let bin = dir.join("out");
    let sigil = env!("CARGO_BIN_EXE_sigil");
    let build = Command::new(sigil)
        .args(["build", "--root"])
        .arg(&dir)
        .arg(dir.join("app/main.sigil"))
        .arg("main")
        .arg("-o")
        .arg(&bin)
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stderr)
    );
    let native = Command::new(&bin)
        .env("SIGIL_PROCESS_ALLOW", ALLOW)
        .output()
        .unwrap();
    let eval = Command::new(sigil)
        .args(["run", "--root"])
        .arg(&dir)
        .arg(dir.join("app/main.sigil"))
        .arg("main")
        .env("SIGIL_PROCESS_ALLOW", ALLOW)
        .output()
        .unwrap();
    assert!(native.status.success() && eval.status.success());
    let (n, e) = (
        String::from_utf8_lossy(&native.stdout),
        String::from_utf8_lossy(&eval.stdout),
    );
    assert_eq!(n, e);
    assert!(
        n.contains("OutputTooLarge") && n.contains("Timeout") && n.contains("NotAllowed"),
        "{n}"
    );
}

#[test]
fn child_exit_before_the_deadline_is_not_a_timeout_even_if_a_grandchild_holds_the_pipe() {
    // 直接の子は期限（400ms）の前（約 250ms。起動の遅れに 150ms の余裕）に終わる。孫が出力パイプを握る（猶予の 100ms が期限をまたぐのは起動が約 50ms 以上遅れたとき。またがない場合でも本試験の主張は成り立つ）。ADR 0088 決定 4:
    // 子の終了コードで返し（Timeout にしない）、孫のためにグループを強制終了する。
    let t = std::time::Instant::now();
    assert_eq!(
        run(
            Some(ALLOW),
            "/bin/sh",
            "-c",
            "sleep 5 & sleep 0.25; exit 0",
            400,
            4096
        ),
        ok("0", "0", "0", "true")
    );
    assert!(
        t.elapsed() < std::time::Duration::from_secs(3),
        "{:?}",
        t.elapsed()
    );
}
