//! Issue #1203（ADR 0099 決定 5・決定 7 の P3-3d）。効果の許可（既定拒否・上限・今回の指定・持ち越し・間接呼び出し）と、
//! console の入出力の取り込み（stdin・session.stdout・session.stderr）。
use std::path::PathBuf;
use std::process::Command;

const PROGRAM: &str = r#"module app.main
  targets server
  trust none

fn quiet(x: Int) -> Int
  intent "効果なし"
  requires none
  ensures none
  effects none
{
  return x + 1;
}

fn say(x: Int) -> Int
  intent "標準出力と標準エラーへ書く"
  requires none
  ensures none
  effects console
{
  console.log(&"out-line");
  console.err(&"err-line");
  return x;
}

fn helper(x: Int) -> Int
  intent "下請け（console）"
  requires none
  ensures none
  effects console
{
  console.log(&"from-helper");
  return x * 2;
}

fn indirect(x: Int) -> Int
  intent "間接に console を使う"
  requires none
  ensures none
  effects console
{
  return helper(x) + 1;
}

fn read_one() -> String
  intent "標準入力から 1 行読む"
  requires none
  ensures none
  effects console
{
  match console.read_line() {
    Some(s) => {
      return s;
    }
    None => {
      return "<eof>";
    }
  }
}

fn echo_err(s: String) -> Int
  intent "受け取った文字列をそのまま標準エラーへ書く"
  requires none
  ensures none
  effects console
{
  console.err(&s);
  return 0;
}

fn log_then_fail(x: Int) -> Int
  intent "書いたあとで事後条件に違反する"
  requires none
  ensures result > 100
  effects console
{
  console.log(&"before-failure");
  return x;
}
"#;

const ENTRIES: &[&str] = &[
    "quiet",
    "say",
    "indirect",
    "read_one",
    "log_then_fail",
    "echo_err",
];

fn python() -> Option<String> {
    ["python3.13", "python3.14", "python3"]
        .into_iter()
        .find(|p| {
            Command::new(p)
                .args(["-c", "import sys; sys.exit(sys.version_info < (3, 9))"])
                .status()
                .is_ok_and(|s| s.success())
        })
        .map(str::to_owned)
}

fn run(tag: &str, code: &str) -> Option<Vec<String>> {
    let py = python()?;
    let dir: PathBuf =
        std::env::temp_dir().join(format!("sigil_python_1203_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("app")).unwrap();
    std::fs::write(dir.join("app/main.sigil"), PROGRAM).unwrap();
    let mut args = vec!["build", "--python", "app/main.sigil"];
    args.extend(ENTRIES);
    args.extend(["-o", "dist/fx"]);
    let out = Command::new(env!("CARGO_BIN_EXE_sigil"))
        .current_dir(&dir)
        .args(&args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let o = Command::new(&py)
        .current_dir(dir.join("dist"))
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .args(["-c", code])
        .output()
        .unwrap();
    let text = format!(
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    assert!(o.status.success(), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
    Some(
        String::from_utf8(o.stdout)
            .unwrap()
            .lines()
            .map(str::to_owned)
            .collect(),
    )
}

const PRELUDE: &str = r#"
import fx
def show(label, f):
    try:
        print(label, "=", repr(f()))
    except BaseException as e:
        print(label, "!", type(e).__name__, getattr(e, "args", ("",))[0][:40] if e.args else "")
"#;

fn script(body: &str) -> String {
    format!("{PRELUDE}\n{body}")
}

#[test]
fn denies_console_by_default_and_needs_both_ceiling_and_choice() {
    let code = script(
        r#"
# 既定は空集合: 拒否され、入出力がない
S = fx.Session()
show("default", lambda: S.say(1))
print("out", S.stdout, S.stderr)
show("choice only", lambda: S.say(1, allow={"console"}))
print("out", S.stdout, S.stderr)
show("quiet ok", lambda: S.quiet(1))
S.close()
# 上限だけ（今回の指定なし）も拒否
S = fx.Session(allow={"console"})
show("ceiling only", lambda: S.say(1))
print("out", S.stdout, S.stderr)
# 上限と今回の指定の両方
show("both", lambda: S.say(7, allow={"console"}))
print("out", S.stdout, S.stderr)
# 許可は持ち越されない
show("carry", lambda: S.say(1))
print("out", S.stdout, S.stderr)
# 効果のない入口は、許可を渡しても入出力しない
show("quiet with allow", lambda: S.quiet(1, allow={"console"}))
print("out", S.stdout, S.stderr)
S.close()
"#,
    );
    let Some(lines) = run("deny", &code) else {
        return;
    };
    assert_eq!(
        lines,
        [
            "default ! PermissionError say: console-not-allowed",
            "out b'' b''",
            "choice only ! PermissionError say: exceeds-ceiling",
            "out b'' b''",
            "quiet ok = 2",
            "ceiling only ! PermissionError say: console-not-allowed",
            "out b'' b''",
            "both = 7",
            "out b'out-line\\n' b'err-line\\n'",
            "carry ! PermissionError say: console-not-allowed",
            "out b'' b''",
            "quiet with allow = 2",
            "out b'' b''",
        ]
    );
}

#[test]
fn rejects_unknown_permissions_and_non_sets() {
    let code = script(
        r#"
show("unknown ceiling", lambda: fx.Session(allow={"fs"}))
show("string", lambda: fx.Session(allow="console"))
S = fx.Session()
show("unknown call", lambda: S.say(1, allow={"net"}))
show("bad stdin", lambda: S.read_one(stdin="text", allow={"console"}))
S.close()
"#,
    );
    let Some(lines) = run("unknown", &code) else {
        return;
    };
    assert_eq!(lines.len(), 4);
    for l in &lines {
        assert!(l.contains("! TypeError"), "{l}");
    }
}

#[test]
fn indirect_calls_are_checked_and_stdout_is_per_call() {
    let code = script(
        r#"
S = fx.Session(allow={"console"})
show("indirect denied", lambda: S.indirect(5))
print("out", S.stdout)
show("indirect allowed", lambda: S.indirect(5, allow={"console"}))
print("out", S.stdout, S.stderr)
show("next call resets", lambda: S.quiet(1))
print("out", S.stdout, S.stderr)
S.close()
"#,
    );
    let Some(lines) = run("indirect", &code) else {
        return;
    };
    assert_eq!(
        lines,
        [
            "indirect denied ! PermissionError indirect: console-not-allowed",
            "out b''",
            "indirect allowed = 11",
            "out b'from-helper\\n' b''",
            "next call resets = 2",
            "out b'' b''",
        ]
    );
}

#[test]
fn stdin_is_only_what_the_host_passes_and_unread_input_is_dropped() {
    let code = script(
        r#"
S = fx.Session(allow={"console"})
show("no stdin", lambda: S.read_one(allow={"console"}))
show("one line", lambda: S.read_one(stdin=b"hello\nworld\n", allow={"console"}))
# 未読の "world" は次の呼び出しへ持ち越されない
show("next", lambda: S.read_one(stdin=b"", allow={"console"}))
# 入力の指定だけでは console を許可しない
show("stdin only", lambda: S.read_one(stdin=b"secret\n"))
show("after denied", lambda: S.read_one(allow={"console"}))
S.close()
"#,
    );
    let Some(lines) = run("stdin", &code) else {
        return;
    };
    assert_eq!(
        lines,
        [
            "no stdin = '<eof>'",
            "one line = 'hello'",
            "next = '<eof>'",
            "stdin only ! PermissionError read_one: console-not-allowed",
            "after denied = '<eof>'",
        ]
    );
}

#[test]
fn output_before_a_failure_is_kept() {
    let code = script(
        r#"
S = fx.Session(allow={"console"})
show("fail", lambda: S.log_then_fail(1, allow={"console"}))
print("out", S.stdout, S.stderr)
S.close()
"#,
    );
    let Some(lines) = run("fail", &code) else {
        return;
    };
    assert_eq!(
        lines[0].split(' ').take(3).collect::<Vec<_>>().join(" "),
        "fail ! SigilContractError"
    );
    assert_eq!(lines[1], "out b'before-failure\\n' b''");
}

#[test]
fn large_output_does_not_deadlock_and_stays_whole() {
    let code = script(
        r#"
S = fx.Session(allow={"console"})
for i in range(3):
    S.say(i, allow={"console"})
print("last", S.stdout, S.stderr)
S.close()
"#,
    );
    let Some(lines) = run("repeat", &code) else {
        return;
    };
    assert_eq!(lines, ["last b'out-line\\n' b'err-line\\n'"]);
}

#[test]
fn capacity_one_byte_short_returns_2_with_no_input_consumed_and_no_output() {
    let code = script(
        r#"
import ctypes, hashlib, os, struct
_real = os.dup(1)
def pr(*a):
    os.write(_real, (" ".join(map(str, a)) + "\n").encode())
r, w = os.pipe()
os.dup2(w, 1)
os.dup2(w, 2)
os.set_blocking(r, False)
lib = ctypes.CDLL("./fx/libsigil.so")
fn = lib.sigil_py_v1
fn.argtypes = [ctypes.c_char_p, ctypes.c_uint64, ctypes.c_void_p, ctypes.c_uint64, ctypes.POINTER(ctypes.c_uint64)]
fn.restype = ctypes.c_int32
out = ctypes.create_string_buffer(1 << 20)
written = ctypes.c_uint64(0)
def call(req, cap):
    written.value = 0
    return fn(req, len(req), out, cap, ctypes.byref(written))
head = struct.pack("<I", 1) + hashlib.sha256(fx._SPEC).digest()
pr("start", call(head + struct.pack("<I", 1) + struct.pack("<QQ", 7, 1), 16))
limit = fx._ENTRIES[1][4]
req = head + struct.pack("<I", 2) + struct.pack("<IQQQQ", 1, 1, 1, 1, 0) + struct.pack("<IQq", 1, 8, 5)
pr("short", call(req, limit - 1))
try:
    pr("output", os.read(r, 100))
except BlockingIOError:
    pr("output", "none")
pr("exact", call(req, limit))
pr("output", os.read(r, 4096).startswith(b"out-line\n"))
"#,
    );
    let Some(lines) = run("cap", &code) else {
        return;
    };
    assert_eq!(
        lines,
        [
            "start 0",
            "short 2",
            "output none",
            "exact 0",
            "output True"
        ]
    );
}

#[test]
fn output_that_looks_like_an_end_mark_is_kept_whole() {
    // 利用者プログラムが旧形式の印（印 + 呼び出し番号）と同じバイト列を書いても、出力は欠落しない。
    let code = script(
        r#"
import struct
S = fx.Session(allow={"console"})
fake = "before" + "\x00SIGIL-CALL-END\x00" + "\x01" + "\x00" * 7 + "after"
fake2 = "before" + "\x00SIGIL-CALL-END\x00" + "\x01" + "\x00" * 7 + "\x01" + "\x00" * 7 + "after"
for f in (fake, fake2):
    S.echo_err(f, allow={"console"})
    print("ok", S.stderr == f.encode() + b"\n")
S.close()
"#,
    );
    let Some(lines) = run("mark", &code) else {
        return;
    };
    assert_eq!(lines[0], "ok True");
    assert_eq!(lines[1], "ok True");
}

#[test]
fn output_over_the_cap_keeps_the_head_and_drops_the_rest() {
    // 1 回の出力が上限（64 MiB）を超えたら、先頭を保持し、超えた後続だけを捨てる。
    let code = script(
        r#"
import os, struct, threading
r, w = os.pipe()
cap = fx._Capture(r, 5)
mark = fx._MARK + struct.pack("<Q", 5) + struct.pack("<Q", 1)
def feed():
    big = b"A" * (1 << 20)
    for _ in range(64):
        view = memoryview(big)
        while view:
            view = view[os.write(w, view):]
    for blob in (b"B" * (1 << 20), mark):
        view = memoryview(blob)
        while view:
            view = view[os.write(w, view):]
    os.close(w)
t = threading.Thread(target=feed)
t.start()
out = cap.take(1, 60)
t.join()
print("len", len(out), "head", out[:4], "tail", out[-4:], "allA", out.count(b"A") == len(out))
"#,
    );
    let Some(lines) = run("cap", &code) else {
        return;
    };
    assert_eq!(lines[0], "len 67108864 head b'AAAA' tail b'AAAA' allA True");
}
