//! ADR 0099 決定 7（P3-3b）。共有ライブラリと子プロセスの束縛を、標準ライブラリだけの Python から使う。
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const PROGRAM: &str = r#"module app.main
  targets server
  trust none

fn score(a: Int, b: Int) -> Int
  intent "足し合わせる"
  requires none
  ensures none
  effects none
{
  return a * 2 + b;
}

fn seven() -> Int
  intent "定数"
  requires none
  ensures none
  effects none
{
  return 7;
}

fn spin() -> Int
  intent "戻らない（期限の試験用）"
  requires none
  ensures none
  effects none
{
  let mut i = 0;
  while i >= 0 {
    i = i + 1;
  }
  return i;
}

fn divide(a: Int, b: Int) -> Int
  intent "ゼロ除算で異常停止する"
  requires none
  ensures none
  effects none
{
  return a / b;
}
"#;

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

struct Work {
    dir: PathBuf,
}

impl Work {
    fn new(tag: &str) -> Work {
        let dir =
            std::env::temp_dir().join(format!("sigil_python_1164_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("app")).unwrap();
        std::fs::write(dir.join("app/main.sigil"), PROGRAM).unwrap();
        Work { dir }
    }

    fn sigil(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_sigil"))
            .current_dir(&self.dir)
            .args(args)
            .output()
            .unwrap()
    }

    fn build(&self) -> PathBuf {
        let out = self.sigil(&[
            "build",
            "--python",
            "app/main.sigil",
            "score",
            "seven",
            "spin",
            "divide",
            "-o",
            "dist/scoring",
        ]);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        self.dir.join("dist")
    }

    fn py(&self, py: &str, dist: &Path, code: &str) -> Output {
        // 生成物の書き換えを試験する（版・ダイジェストの改ざん）ので、同じ秒・同じ大きさの書き換えで古い
        // バイトコードの複製を読まないよう、キャッシュを作らせない。
        Command::new(py)
            .env("PYTHONDONTWRITEBYTECODE", "1")
            .current_dir(dist)
            .args(["-c", code])
            .output()
            .unwrap()
    }
}

impl Drop for Work {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn ok(o: &Output) -> String {
    assert!(
        o.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8(o.stdout.clone()).unwrap()
}

#[test]
fn stdlib_only_python_calls_pure_int_functions() {
    let Some(py) = python() else {
        eprintln!("python3 がないので省略");
        return;
    };
    let w = Work::new("call");
    let dist = w.build();
    let files: Vec<String> = {
        let mut v: Vec<_> = std::fs::read_dir(dist.join("scoring"))
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        v.sort();
        v
    };
    assert_eq!(files, ["__init__.py", "_worker.py", "libsigil.so"]);
    // 公開記号は sigil_py_v1 だけ。
    let nm = Command::new("nm")
        .args(["-D", "--defined-only"])
        .arg(dist.join("scoring/libsigil.so"))
        .output();
    if let Some(nm) = nm.ok().filter(|o| o.status.success()) {
        let text = String::from_utf8_lossy(&nm.stdout);
        let names: Vec<_> = text
            .lines()
            .filter_map(|l| l.split_whitespace().last())
            .collect();
        assert_eq!(names, ["sigil_py_v1"], "{text}");
    }
    let out = w.py(
        &py,
        &dist,
        r#"
import scoring
with scoring.Session() as s:
    print(s.score(20, 2), s.seven(), s.score(-5, 3), s.score(2**62, 0) if False else 0)
    for bad in (True, 1.5, "1", 2**63, -2**63 - 1):
        try:
            s.score(bad, 1)
        except TypeError:
            print("TypeError")
    try:
        s.seven(1)
    except TypeError:
        print("TypeError")
    # 型違反は要求を送る前に落ちるので、セッションは生きている。
    print(s.score(1, 1))
"#,
    );
    let text = ok(&out);
    assert_eq!(
        text.lines().collect::<Vec<_>>(),
        [
            "42 7 -7 0",
            "TypeError",
            "TypeError",
            "TypeError",
            "TypeError",
            "TypeError",
            "TypeError",
            "3"
        ]
    );
}

#[test]
fn rejects_version_and_spec_digest_mismatch_before_execution() {
    let Some(py) = python() else {
        eprintln!("python3 がないので省略");
        return;
    };
    let w = Work::new("mismatch");
    let dist = w.build();
    // 親の版だけ違う。
    let init = dist.join("scoring/__init__.py");
    let original = std::fs::read_to_string(&init).unwrap();
    std::fs::write(&init, original.replace("_VERSION = 1\n", "_VERSION = 2\n")).unwrap();
    let out = w.py(
        &py,
        &dist,
        "import scoring\ntry:\n    scoring.Session()\nexcept scoring.SigilAbortError as e:\n    print('abort', e)\n",
    );
    assert!(ok(&out).starts_with("abort "), "version");
    // 生成仕様のバイト列（ダイジェストの元）だけ違う。
    let spec_line = original.lines().find(|l| l.starts_with("_SPEC")).unwrap();
    let hex = spec_line.split('"').nth(1).unwrap();
    let tampered = format!(
        "{}{}",
        &hex[..hex.len() - 2],
        if hex.ends_with("00") { "01" } else { "00" }
    );
    std::fs::write(&init, original.replace(hex, &tampered)).unwrap();
    let out = w.py(
        &py,
        &dist,
        "import scoring\ntry:\n    scoring.Session()\nexcept scoring.SigilAbortError as e:\n    print('abort', e)\n",
    );
    assert!(ok(&out).starts_with("abort "), "digest");
    // 直接ライブラリを呼び、戻り値と written を確かめる（改ざんは戻す）。
    std::fs::write(&init, &original).unwrap();
    let out = w.py(
        &py,
        &dist,
        r#"
import ctypes, hashlib, os, struct, scoring
# 開始すると子の標準入出力は呼び出しごとの結び直しになるので、結果の表示用に元の標準出力を退避する。
_real = os.dup(1)
_null = os.open(os.devnull, os.O_RDWR)
os.dup2(_null, 1)
os.dup2(_null, 2)
def print(*a):
    os.write(_real, (" ".join(map(str, a)) + "\n").encode())
lib = ctypes.CDLL("./scoring/libsigil.so")
fn = lib.sigil_py_v1
fn.argtypes = [ctypes.c_char_p, ctypes.c_uint64, ctypes.c_void_p, ctypes.c_uint64, ctypes.POINTER(ctypes.c_uint64)]
fn.restype = ctypes.c_int32
out = ctypes.create_string_buffer(1 << 20)
written = ctypes.c_uint64(99)
digest = hashlib.sha256(scoring._SPEC).digest()
def call(req, cap=1 << 20):
    written.value = 99
    rc = fn(req, len(req), out, cap, ctypes.byref(written))
    return rc, written.value
head = struct.pack("<I", 1) + digest
sess = struct.pack("<QQ", 7, 0)
def arg(v):
    return struct.pack("<IQq", 1, 8, v)
def hdr(f, n):
    return struct.pack("<IQQQQ", f, n, 0, 1, 0)
args = hdr(0, 2) + arg(20) + arg(2)
print("bad version", call(struct.pack("<I", 2) + digest + struct.pack("<I", 1) + sess))
print("bad digest", call(struct.pack("<I", 1) + bytes(32) + struct.pack("<I", 1) + sess))
print("unknown op", call(head + struct.pack("<I", 9)))
print("short header", call(head[:10]))
print("call before start", call(head + struct.pack("<I", 2) + args))
print("start trailing", call(head + struct.pack("<I", 1) + sess + b"x"))
print("start without session", call(head + struct.pack("<I", 1)))
print("start capacity", call(head + struct.pack("<I", 1) + sess, 15))
print("start", call(head + struct.pack("<I", 1) + sess, 16))
print("start twice", call(head + struct.pack("<I", 1) + sess))
print("call", call(head + struct.pack("<I", 2) + args))
print(struct.unpack("<Iq", out.raw[:12]))
print("value copy op without key", call(head + struct.pack("<I", 3)))
print("call trailing", call(head + struct.pack("<I", 2) + args + b"x"))
print("call short", call(head + struct.pack("<I", 2) + args[:-1]))
print("unknown tag", call(head + struct.pack("<I", 2) + hdr(0, 2) + struct.pack("<IQq", 9, 8, 20) + arg(2)))
print("arity", call(head + struct.pack("<I", 2) + hdr(0, 1) + arg(20)))
print("function number", call(head + struct.pack("<I", 2) + hdr(9, 0)))
print("capacity", call(head + struct.pack("<I", 2) + args, (1 << 20) - 1))
print("capacity ok", call(head + struct.pack("<I", 2) + args, 1 << 20))
print("end capacity", call(head + struct.pack("<I", 5), 15))
print("end", call(head + struct.pack("<I", 5), 16))
print(struct.unpack("<IQ", out.raw[:12]))
print("call after end", call(head + struct.pack("<I", 2) + args))
"#,
    );
    let text = ok(&out);
    let lines: Vec<_> = text.lines().collect();
    assert_eq!(
        lines,
        [
            "bad version (1, 0)",
            "bad digest (1, 0)",
            "unknown op (1, 0)",
            "short header (1, 0)",
            "call before start (1, 0)",
            "start trailing (1, 0)",
            "start without session (1, 0)",
            "start capacity (2, 0)",
            "start (0, 4)",
            "start twice (1, 0)",
            "call (0, 12)",
            "(0, 42)",
            "value copy op without key (1, 0)",
            "call trailing (1, 0)",
            "call short (1, 0)",
            "unknown tag (1, 0)",
            "arity (1, 0)",
            "function number (1, 0)",
            "capacity (2, 0)",
            "capacity ok (0, 12)",
            "end capacity (2, 0)",
            "end (0, 12)",
            "(0, 0)",
            "call after end (0, 29)",
        ]
    );
}

#[test]
fn child_failures_become_exceptions_and_the_parent_continues() {
    let Some(py) = python() else {
        eprintln!("python3 がないので省略");
        return;
    };
    let w = Work::new("abort");
    let dist = w.build();
    let out = w.py(
        &py,
        &dist,
        r#"
import os, signal, time, scoring

# 子が信号で消えた。
s = scoring.Session()
assert s.score(1, 1) == 3
proc = s._proc
os.kill(proc.pid, signal.SIGKILL)
proc.wait()
try:
    s.score(1, 1)
except scoring.SigilAbortError as e:
    print("abort", type(e).__name__)
try:
    s.score(1, 1)
except scoring.SigilAbortError:
    print("invalid")
s.close()

# Sigil の異常停止（ゼロ除算）。
with scoring.Session() as s:
    try:
        s.divide(1, 0)
    except scoring.SigilAbortError:
        print("stop")
    try:
        s.score(1, 1)
    except scoring.SigilAbortError:
        print("stop invalidates")

# 期限切れは子を止めて回収する。
s = scoring.Session(deadline=0.5)
proc = s._proc
t0 = time.monotonic()
try:
    s.spin()
except scoring.SigilLimitError:
    print("deadline", time.monotonic() - t0 < 10, proc.poll() is not None)
try:
    s.score(1, 1)
except scoring.SigilAbortError:
    print("deadline invalidates")

# 同じ親で新しいセッションを開いて続けられる。
with scoring.Session() as s2:
    print("again", s2.score(2, 3), s2.seven())
"#,
    );
    let text = ok(&out);
    assert_eq!(
        text.lines().collect::<Vec<_>>(),
        [
            "abort SigilAbortError",
            "invalid",
            "stop",
            "stop invalidates",
            "deadline True True",
            "deadline invalidates",
            "again 7 7",
        ]
    );
}

#[test]
fn build_rejects_unsupported_entries_and_writes_nothing() {
    let w = Work::new("reject");
    let out = w.sigil(&[
        "build",
        "--python",
        "app/main.sigil",
        "score",
        "score",
        "-o",
        "dist/scoring",
    ]);
    assert_eq!(out.status.code(), Some(1));
    assert!(!w.dir.join("dist").exists());
    // 既にある出力先は上書きしない。
    std::fs::create_dir_all(w.dir.join("dist/scoring")).unwrap();
    std::fs::write(w.dir.join("dist/scoring/keep"), "x").unwrap();
    let out = w.sigil(&[
        "build",
        "--python",
        "app/main.sigil",
        "score",
        "-o",
        "dist/scoring",
    ]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("既にある"));
    assert_eq!(
        std::fs::read_to_string(w.dir.join("dist/scoring/keep")).unwrap(),
        "x"
    );
    // Python のパッケージ名にできない出力先。
    let out = w.sigil(&[
        "build",
        "--python",
        "app/main.sigil",
        "score",
        "-o",
        "dist/bad-name",
    ]);
    assert_eq!(out.status.code(), Some(1));
    assert!(!w.dir.join("dist/bad-name").exists());
}

#[test]
fn normal_native_build_is_still_an_executable() {
    let w = Work::new("normal");
    let out = w.sigil(&["build", "app/main.sigil", "seven", "-o", "seven.bin"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let bytes = std::fs::read(w.dir.join("seven.bin")).unwrap();
    assert_eq!(&bytes[..4], b"\x7fELF");
    assert_eq!(bytes[16], 2, "ET_EXEC（静的リンクの実行ファイル）のまま");
    let find = |needle: &[u8]| bytes.windows(needle.len()).any(|w| w == needle);
    assert!(!find(b"sigil_py_enter") && !find(b"sigil_py_v1"));
    let run = Command::new(w.dir.join("seven.bin")).output().unwrap();
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "7");
}

#[test]
fn rejects_colliding_names_keywords_and_huge_limits_without_leaving_anything() {
    let w = Work::new("names");
    let mut src = String::from("module app.names\n  targets server\n  trust none\n");
    for name in ["close", "stdout", "stderr", "fine"] {
        src.push_str(&format!(
            "\nfn {name}() -> Int\n  intent \"x\"\n  requires none\n  ensures none\n  effects none\n{{\n  return 1;\n}}\n"
        ));
    }
    std::fs::write(w.dir.join("app/names.sigil"), src).unwrap();
    // 先頭が `_` の名前は字句の段階で書けない（`_` 始まりの検査は念のため）。
    for name in ["close", "stdout", "stderr"] {
        let out = w.sigil(&[
            "build",
            "--python",
            "app/names.sigil",
            name,
            "-o",
            "out/dist/names",
        ]);
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{name}: {err}");
        assert!(err.contains(name) && err.contains("衝突"), "{name}: {err}");
        assert!(!w.dir.join("out").exists(), "{name}");
    }
    // キーワードのパッケージ名と、極端に大きい応答上限。
    for args in [
        vec!["app/names.sigil", "fine", "-o", "out/dist/class"],
        vec![
            "--response-limit",
            "fine=999999999999",
            "app/names.sigil",
            "fine",
            "-o",
            "out/dist/names",
        ],
    ] {
        let mut cmd = vec!["build", "--python"];
        cmd.extend(args);
        let out = w.sigil(&cmd);
        assert_eq!(
            out.status.code(),
            Some(1),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(!w.dir.join("out").exists());
    }
    // 通る名前は通る。
    let out = w.sigil(&[
        "build",
        "--python",
        "app/names.sigil",
        "fine",
        "-o",
        "out/dist/names",
    ]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn concurrent_calls_on_one_session_are_serialized() {
    let Some(py) = python() else {
        eprintln!("python3 がないので省略");
        return;
    };
    let w = Work::new("threads");
    let dist = w.build();
    let out = w.py(
        &py,
        &dist,
        r#"
import threading, scoring
errors = []
with scoring.Session() as s:
    def work(n):
        try:
            for i in range(200):
                assert s.score(n, i) == 2 * n + i
        except BaseException as e:
            errors.append(repr(e))
    threads = [threading.Thread(target=work, args=(n,)) for n in range(8)]
    for t in threads: t.start()
    for t in threads: t.join()
print(errors)
"#,
    );
    assert_eq!(ok(&out).trim(), "[]");
}
