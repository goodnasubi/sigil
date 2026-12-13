//! Issue #1166（ADR 0099 決定 3・4・6・7、P3-3c）。Python 束縛の値の全種の往復・契約と失敗の例外・取っ手の台帳。
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const PROGRAM: &str = r#"module app.main
  targets server
  trust none

type Count = Int where self >= 0;

struct Point {
  x: Int,
  y: Float
}

enum Shape {
  Dot,
  Box(Point, Count),
  Many(List<Int>)
}

enum Tree<T> {
  Leaf(T),
  Branch(Tree<T>, Tree<T>)
}

fn echo_int(x: Int) -> Int
  intent "echo"
  requires none
  ensures none
  effects none
{
  return x;
}

fn echo_bool(x: Bool) -> Bool
  intent "echo"
  requires none
  ensures none
  effects none
{
  return x;
}

fn echo_float(x: Float) -> Float
  intent "echo"
  requires none
  ensures none
  effects none
{
  return x;
}

fn echo_str(x: String) -> String
  intent "echo"
  requires none
  ensures none
  effects none
{
  return x;
}

fn echo_bytes(x: Bytes) -> Bytes
  intent "echo"
  requires none
  ensures none
  effects none
{
  return x;
}

fn echo_list(x: List<Int>) -> List<Int>
  intent "echo"
  requires none
  ensures none
  effects none
{
  return x;
}

fn echo_pair(x: (Int, String)) -> (Int, String)
  intent "echo"
  requires none
  ensures none
  effects none
{
  return x;
}

fn echo_point(x: Point) -> Point
  intent "echo"
  requires none
  ensures none
  effects none
{
  return x;
}

fn echo_shape(x: Shape) -> Shape
  intent "echo"
  requires none
  ensures none
  effects none
{
  return x;
}

fn echo_tree(x: Tree<Count>) -> Tree<Count>
  intent "echo"
  requires none
  ensures none
  effects none
{
  return x;
}

fn echo_opt(x: Option<Int>) -> Option<Int>
  intent "echo"
  requires none
  ensures none
  effects none
{
  return x;
}

fn echo_count(x: Count) -> Count
  intent "echo"
  requires none
  ensures none
  effects none
{
  return x;
}

fn nothing() -> Unit
  intent "unit"
  requires none
  ensures none
  effects none
{
  return;
}

fn need_positive(x: Int) -> Int
  intent "pre"
  requires x > 0
  ensures none
  effects none
{
  return x;
}

fn broken_post(x: Int) -> Int
  intent "post"
  requires none
  ensures result > 100
  effects none
{
  return x;
}

fn fallible(x: Int) -> Result<Int, String>
  intent "result"
  requires none
  ensures none
  effects none
{
  if x < 0 {
    return Err("negative");
  }
  return Ok(x);
}

fn make_list(n: Int) -> List<Int>
  intent "mk"
  requires none
  ensures none
  effects none
{
  let mut l = List.new();
  let mut i = 0;
  while i < n {
    l.push(i);
    i = i + 1;
  }
  return l;
}

fn sum_list(x: List<Int>) -> Int
  intent "sum"
  requires none
  ensures none
  effects none
{
  let mut s = 0;
  let mut i = 0;
  while i < x.len() {
    match x.get(i) {
      Some(v) => {
        s = s + v;
      }
      None => {
        s = s + 0;
      }
    }
    i = i + 1;
  }
  return s;
}

fn overflow(x: Int) -> Int
  intent "ovf"
  requires none
  ensures none
  effects none
{
  return x * x;
}
"#;

const ENTRIES: &[&str] = &[
    "echo_int",
    "echo_bool",
    "echo_float",
    "echo_str",
    "echo_bytes",
    "echo_list",
    "echo_pair",
    "echo_point",
    "echo_shape",
    "echo_tree",
    "echo_opt",
    "echo_count",
    "nothing",
    "need_positive",
    "broken_post",
    "fallible",
    "make_list",
    "sum_list",
    "overflow",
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

struct Work {
    dir: PathBuf,
}

impl Work {
    fn new(tag: &str) -> Work {
        let dir =
            std::env::temp_dir().join(format!("sigil_python_1166_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("app")).unwrap();
        std::fs::write(dir.join("app/main.sigil"), PROGRAM).unwrap();
        Work { dir }
    }

    fn build(&self) -> PathBuf {
        let mut args = vec!["build", "--python", "app/main.sigil"];
        args.extend(ENTRIES);
        args.extend(["-o", "dist/rich"]);
        let out = Command::new(env!("CARGO_BIN_EXE_sigil"))
            .current_dir(&self.dir)
            .args(&args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        self.dir.join("dist")
    }

    fn py(&self, py: &str, dist: &Path, code: &str) -> String {
        let o: Output = Command::new(py)
            .current_dir(dist)
            .args(["-c", code])
            .output()
            .unwrap();
        assert!(
            o.status.success(),
            "stdout: {}\nstderr: {}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        );
        String::from_utf8(o.stdout).unwrap()
    }
}

impl Drop for Work {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// 全試験が同じ生成物を使えるよう、生成は 1 試験ごとに行う（並列でも作業ディレクトリは別）。
fn run(tag: &str, code: &str) -> Option<Vec<String>> {
    let py = python()?;
    let w = Work::new(tag);
    let dist = w.build();
    let out = w.py(&py, &dist, code);
    Some(out.lines().map(str::to_owned).collect())
}

const PRELUDE: &str = r#"
import rich
from rich import *
def show(label, f):
    try:
        print(label, "=", repr(f()))
    except BaseException as e:
        print(label, "!", type(e).__name__)
"#;

fn script(body: &str) -> String {
    format!("{PRELUDE}\n{body}")
}

#[test]
fn every_value_kind_round_trips() {
    let code = script(
        r#"
import math
S = Session()
show("int", lambda: S.echo_int(-(1 << 63)))
show("int max", lambda: S.echo_int((1 << 63) - 1))
show("bool", lambda: S.echo_bool(True))
show("unit", lambda: S.nothing())
show("float", lambda: S.echo_float(1.5))
show("float neg zero", lambda: math.copysign(1.0, S.echo_float(-0.0)))
show("str", lambda: S.echo_str("héllo 日本"))
show("bytes", lambda: S.echo_bytes(b"\x00\xff\x10"))
def via(h):
    with h as g:
        return g.to_python()
show("list", lambda: via(S.echo_list([3, 1, 2])))
show("list empty", lambda: via(S.echo_list([])))
show("tuple", lambda: via(S.echo_pair((7, "x"))))
show("struct", lambda: via(S.echo_point(Point(1, 2.5))))
show("enum unit", lambda: via(S.echo_shape(Shape.Dot())))
show("enum nested", lambda: via(S.echo_shape(Shape.Box(Point(-1, -0.5), 3))))
show("enum list", lambda: via(S.echo_shape(Shape.Many([1, 2]))))
show("refined", lambda: S.echo_count(9))
show("some", lambda: via(S.echo_opt(getattr(Option_11, "Some")(5))))
show("none", lambda: via(S.echo_opt(getattr(Option_11, "None")())))
tree = Tree_10.Branch(Tree_10.Leaf(1), Tree_10.Branch(Tree_10.Leaf(2), Tree_10.Leaf(3)))
show("recursive", lambda: via(S.echo_tree(tree)) == tree)
big = list(range(2000))
show("big list", lambda: via(S.echo_list(big)) == big)
S.close()
print("live", S._end_live)
"#,
    );
    let Some(lines) = run("roundtrip", &code) else {
        eprintln!("python3 がないので省略");
        return;
    };
    assert_eq!(
        lines,
        [
            "int = -9223372036854775808",
            "int max = 9223372036854775807",
            "bool = True",
            "unit = None",
            "float = 1.5",
            "float neg zero = -1.0",
            "str = 'héllo 日本'",
            "bytes = b'\\x00\\xff\\x10'",
            "list = [3, 1, 2]",
            "list empty = []",
            "tuple = (7, 'x')",
            "struct = Point(x=1, y=2.5)",
            "enum unit = Shape_Dot()",
            "enum nested = Shape_Box(_0=Point(x=-1, y=-0.5), _1=3)",
            "enum list = Shape_Many(_0=[1, 2])",
            "refined = 9",
            "some = Option_11_Some(_0=5)",
            "none = Option_11_None()",
            "recursive = True",
            "big list = True",
            "live 0",
        ]
    );
}

#[test]
fn each_failure_is_its_own_exception() {
    let code = script(
        r#"
import math
S = Session()
show("type: str for int", lambda: S.echo_int("1"))
show("type: bool for int", lambda: S.echo_int(True))
show("type: int for bool", lambda: S.echo_bool(1))
show("type: range", lambda: S.echo_int(1 << 63))
show("type: nan", lambda: S.echo_float(math.nan))
show("type: inf", lambda: S.echo_float(math.inf))
show("type: neg inf", lambda: S.echo_float(-math.inf))
show("type: surrogate", lambda: S.echo_str("\ud800"))
show("type: wrong list item", lambda: S.echo_list([1, "a"]))
show("type: wrong tuple size", lambda: S.echo_pair((1,)))
cyc = []
cyc.append(cyc)
show("type: cycle", lambda: S.echo_list(cyc))
show("type: arity", lambda: S.echo_int(1, 2))
show("refinement", lambda: S.echo_count(-1))
show("precondition", lambda: S.need_positive(0))
show("postcondition", lambda: S.broken_post(1))
show("ok result", lambda: S.fallible(2))
def err():
    try:
        S.fallible(-1)
    except SigilResultError as e:
        return (e.function, e.value)
show("err result", err)
def kinds():
    out = []
    for f in (lambda: S.echo_count(-1), lambda: S.need_positive(0), lambda: S.broken_post(1)):
        try:
            f()
        except SigilContractError as e:
            out.append((e.function, e.kind, e.type_name))
    return out
show("contract kinds", kinds)
show("still usable", lambda: S.echo_int(5))
show("abort", lambda: S.overflow(1 << 40))
show("after abort", lambda: S.echo_int(5))
S.close()
"#,
    );
    let Some(lines) = run("failures", &code) else {
        eprintln!("python3 がないので省略");
        return;
    };
    assert_eq!(
        lines,
        [
            "type: str for int ! TypeError",
            "type: bool for int ! TypeError",
            "type: int for bool ! TypeError",
            "type: range ! TypeError",
            "type: nan ! TypeError",
            "type: inf ! TypeError",
            "type: neg inf ! TypeError",
            "type: surrogate ! TypeError",
            "type: wrong list item ! TypeError",
            "type: wrong tuple size ! TypeError",
            "type: cycle ! TypeError",
            "type: arity ! TypeError",
            "refinement ! SigilContractError",
            "precondition ! SigilContractError",
            "postcondition ! SigilContractError",
            "ok result = 2",
            "err result = ('fallible', 'negative')",
            "contract kinds = [('echo_count', 'refinement', 'Count'), ('need_positive', 'precondition', ''), ('broken_post', 'postcondition', '')]",
            "still usable = 5",
            "abort ! SigilAbortError",
            "after abort ! SigilAbortError",
        ]
    );
}

#[test]
fn response_limits_and_the_deadline_are_limit_errors() {
    let Some(py) = python() else {
        eprintln!("python3 がないので省略");
        return;
    };
    let w = Work::new("limits");
    let out = Command::new(env!("CARGO_BIN_EXE_sigil"))
        .current_dir(&w.dir)
        .args([
            "build",
            "--python",
            "--response-limit",
            "make_list=64",
            "--response-limit",
            "echo_str=64",
            "app/main.sigil",
            "make_list",
            "echo_str",
            "-o",
            "dist/rich",
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = w.py(
        &py,
        &w.dir.join("dist"),
        r#"
import rich
S = rich.Session()
def show(label, f):
    try:
        print(label, "=", repr(f()))
    except BaseException as e:
        print(label, "!", type(e).__name__, getattr(e, "kind", ""))
show("small", lambda: S.echo_str("ok"))
show("copy too big", lambda: S.make_list(1000).to_python())
show("small list", lambda: S.make_list(3).to_python())
show("result too big", lambda: S.echo_str("x" * 200))
show("after limit", lambda: S.echo_str("still"))
print("live", S.live_handles)
S.close()
"#,
    );
    let lines: Vec<_> = text.lines().collect();
    assert_eq!(
        lines,
        [
            "small = 'ok'",
            "copy too big ! SigilLimitError response",
            "small list = [0, 1, 2]",
            "result too big ! SigilLimitError response",
            "after limit = 'still'",
            "live 2",
        ],
        "{text}"
    );
}

#[test]
fn handle_ledger_rejects_misuse_in_the_parent_and_the_child() {
    let code = script(
        r#"
S = Session()
T = Session()
h = S.make_list(3)
show("live", lambda: S.live_handles)
show("copy", lambda: h.to_python())
show("pass", lambda: S.sum_list(h))
h.close()
h.close()
show("double close", lambda: S.live_handles)
show("released use", lambda: S.sum_list(h))
show("released copy", lambda: h.to_python())
h2 = T.make_list(2)
show("other session", lambda: S.sum_list(h2))
show("other copy", lambda: S.make_list(1).to_python())
show("wrong type", lambda: S.echo_count(S.make_list(2)))
with S.make_list(2) as g:
    pass
show("context closes", lambda: g.to_python())
def escape():
    try:
        with S.make_list(2) as g2:
            raise RuntimeError("boom")
    except RuntimeError:
        pass
    return g2._open
show("exception escape closes", escape)
keep = S.make_list(4)
S.close()
show("closed session", lambda: S.echo_int(1))
show("handle after session", lambda: keep.to_python())
print("end", S._end_live)
T.close()
print("T end", T._end_live)
"#,
    );
    let Some(lines) = run("ledger", &code) else {
        eprintln!("python3 がないので省略");
        return;
    };
    assert_eq!(
        lines,
        [
            "live = 1",
            "copy = [0, 1, 2]",
            "pass = 3",
            "double close = 0",
            "released use ! ReferenceError",
            "released copy ! ReferenceError",
            "other session ! ReferenceError",
            "other copy = [0]",
            "wrong type ! TypeError",
            "context closes ! ReferenceError",
            "exception escape closes = False",
            "closed session ! ValueError",
            "handle after session ! ReferenceError",
            "end 0",
            "T end 0",
        ]
    );
}

#[test]
fn the_native_ledger_rejects_stale_released_and_foreign_keys() {
    let code = r#"
import ctypes, hashlib, os, struct, rich
# 開始すると子の標準入出力は呼び出しごとの結び直しになるので、結果の表示用に元の標準出力を退避する。
_real = os.dup(1)
_null = os.open(os.devnull, os.O_RDWR)
os.dup2(_null, 1)
os.dup2(_null, 2)
def print(*a):
    os.write(_real, (" ".join(map(str, a)) + "\n").encode())
lib = ctypes.CDLL("./rich/libsigil.so")
fn = lib.sigil_py_v1
fn.argtypes = [ctypes.c_char_p, ctypes.c_uint64, ctypes.c_void_p, ctypes.c_uint64, ctypes.POINTER(ctypes.c_uint64)]
fn.restype = ctypes.c_int32
out = ctypes.create_string_buffer(1 << 21)
written = ctypes.c_uint64(0)
head = struct.pack("<I", 1) + hashlib.sha256(rich._SPEC).digest()
def call(op, data=b"", cap=1 << 21):
    written.value = 0
    req = head + struct.pack("<I", op) + data
    rc = fn(req, len(req), out, cap, ctypes.byref(written))
    return rc, bytes(out.raw[: written.value])
def failure(body):
    tag, kind, n = struct.unpack("<IIQ", body[:16])
    return (tag, kind, body[16 : 16 + n].split(b"\n")[1].decode())
def hdr(f, n):
    return struct.pack("<IQQQQ", f, n, 0, 1, 0)
MAKE = 16
def make(n):
    args = hdr(MAKE, 1) + struct.pack("<IQq", 1, 8, n)
    rc, body = call(2, args)
    assert rc == 0 and struct.unpack("<I", body[:4])[0] == 3, body
    _, ty, slot, gen = struct.unpack("<IIQQ", body)
    return slot, gen
def key(s, slot, gen):
    return struct.pack("<QQQ", s, slot, gen)
print("start", call(1, struct.pack("<QQ", 7, 0))[0])
slot, gen = make(3)
print("copy", call(3, key(7, slot, gen))[0])
print("foreign session", failure(call(3, key(8, slot, gen))[1]))
print("unknown slot", failure(call(3, key(7, 999, gen))[1]))
print("stale gen", failure(call(3, key(7, slot, gen + 1))[1]))
print("release", call(4, key(7, slot, gen)))
print("double release", failure(call(4, key(7, slot, gen))[1]))
print("released copy", failure(call(3, key(7, slot, gen))[1]))
slot2, gen2 = make(1)
print("slot reused", slot2 == slot, gen2 == gen + 1)
print("old key is stale", failure(call(3, key(7, slot, gen))[1]))
print("new key copies", call(3, key(7, slot2, gen2))[0])
slot3, gen3 = make(2)
print("end", struct.unpack("<IQ", call(5)[1]))
print("after end", failure(call(2, hdr(0, 1) + struct.pack("<IQq", 1, 8, 1))[1]))
"#;
    let Some(lines) = run("native", code) else {
        eprintln!("python3 がないので省略");
        return;
    };
    assert_eq!(
        lines,
        [
            "start 0",
            "copy 0",
            "foreign session (1, 7, 'session')",
            "unknown slot (1, 7, 'unknown')",
            "stale gen (1, 7, 'stale')",
            "release (0, b'\\x00\\x00\\x00\\x00')",
            "double release (1, 7, 'released')",
            "released copy (1, 7, 'released')",
            "slot reused True True",
            "old key is stale (1, 7, 'stale')",
            "new key copies 0",
            "end (0, 2)",
            "after end (1, 7, 'closed')",
        ]
    );
}

#[test]
fn losing_the_child_invalidates_every_handle_without_sending_releases() {
    let code = script(
        r#"
S = Session()
a = S.make_list(1)
b = S.make_list(2)
S._proc.kill()
S._proc.wait()
show("call after loss", lambda: S.echo_int(1))
show("handles invalid", lambda: (a._open, b._open, S.live_handles))
show("close is quiet", lambda: (a.close(), b.close(), S.close()))
show("use after loss", lambda: S.echo_int(1))
show("copy after loss", lambda: a.to_python())
"#,
    );
    let Some(lines) = run("loss", &code) else {
        eprintln!("python3 がないので省略");
        return;
    };
    assert_eq!(
        lines,
        [
            "call after loss ! SigilAbortError",
            "handles invalid = (False, False, 0)",
            "close is quiet = (None, None, None)",
            "use after loss ! ValueError",
            "copy after loss ! ReferenceError",
        ]
    );
}
