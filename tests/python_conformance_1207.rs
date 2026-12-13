//! Issue #1207（ADR 0099 決定 7 の P3-3e「適合」）。同じ原文・入力を `sigil run` と生成束縛で実行し、
//! 境界で表現できる値・失敗の種別・許可した標準出力と標準エラーが一致することを示す。
//! 取っ手で返る値は `to_python()` で複製に戻して比べる。CLI で直接渡せない値（構造体・列挙型・組など）は、
//! Int から同じ値を組み立てる Sigil の試験入口（`mk_*`）で作る。
use std::path::PathBuf;
use std::process::Command;

const PROGRAM: &str = r#"module app.main
  targets server
  trust none

type Count = Int where self >= 0;

struct Pt { x: Int, y: Float }

enum Shape {
  Dot,
  Circle(Int),
  Rect(Pt, Int),
  Many(List<Int>),
}

fn add(a: Int, b: Int) -> Int
  intent "足す"
  requires none
  ensures none
  effects none
{
  return a + b;
}

fn flip(b: Bool) -> Bool
  intent "否定"
  requires none
  ensures none
  effects none
{
  match b {
    true => {
      return false;
    }
    false => {
      return true;
    }
  }
}

fn half(n: Int) -> Float
  intent "Float"
  requires none
  ensures none
  effects none
{
  return 1.5;
}

fn greet(name: String) -> String
  intent "String"
  requires none
  ensures none
  effects none
{
  return name;
}

fn mk_pt(n: Int) -> Pt
  intent "構造体を組み立てる"
  requires none
  ensures none
  effects none
{
  return Pt { x: n, y: 2.5 };
}

fn mk_shape(n: Int) -> Shape
  intent "列挙型を組み立てる"
  requires none
  ensures none
  effects none
{
  if n == 0 {
    return Shape.Dot;
  }
  if n == 1 {
    return Shape.Circle(7);
  }
  if n == 2 {
    return Shape.Rect(Pt { x: n, y: 0.5 }, n + 1);
  }
  let mut l = List.new();
  l.push(n);
  l.push(n + 1);
  return Shape.Many(l);
}

fn mk_list(n: Int) -> List<Int>
  intent "リスト"
  requires none
  ensures none
  effects none
{
  let mut l = List.new();
  let mut i = 0;
  while i < n {
    l.push(i * 3);
    i = i + 1;
  }
  return l;
}

fn mk_tuple(n: Int) -> (Int, Bool)
  intent "組"
  requires none
  ensures none
  effects none
{
  return (n, true);
}

fn mk_opt(n: Int) -> Option<Int>
  intent "Option"
  requires none
  ensures none
  effects none
{
  if n > 0 {
    return Some(n);
  }
  return None;
}

fn mk_res(n: Int) -> Result<Int, Int>
  intent "Result"
  requires none
  ensures none
  effects none
{
  if n > 0 {
    return Ok(n);
  }
  return Err(0 - n);
}

fn mk_count(n: Count) -> Count
  intent "篩型（基底型で運ぶ。入口で条件を検査する）"
  requires none
  ensures none
  effects none
{
  return n;
}

fn need_positive(n: Int) -> Int
  intent "事前条件"
  requires n > 0
  ensures none
  effects none
{
  return n;
}

fn broken(n: Int) -> Int
  intent "事後条件の違反"
  requires none
  ensures result > 100
  effects none
{
  return n;
}

fn overflow(n: Int) -> Int
  intent "算術の桁あふれ（異常停止）"
  requires none
  ensures none
  effects none
{
  return n * 4611686018427387904;
}

fn loud(n: Int) -> Int
  intent "標準出力と標準エラーへ書く"
  requires none
  ensures none
  effects console
{
  console.log(&"out-line");
  console.err(&"err-line");
  return n;
}

fn loud_then_fail(n: Int) -> Int
  intent "書いたあとで事後条件に違反する"
  requires none
  ensures result > 100
  effects console
{
  console.log(&"before-failure");
  return n;
}
"#;

/// (束縛の関数名, CLI へ渡す引数, Python の呼び出し式)。CLI と束縛は同じ入力を受ける。
const CASES: &[(&str, &[&str], &str)] = &[
    ("add", &["2", "40"], "S.add(2, 40)"),
    (
        "add",
        &["-9223372036854775807", "-1"],
        "S.add(-9223372036854775807, -1)",
    ),
    ("flip", &["true"], "S.flip(True)"),
    ("half", &["1"], "S.half(1)"),
    ("greet", &["héllo"], "S.greet('héllo')"),
    ("mk_pt", &["4"], "S.mk_pt(4)"),
    ("mk_shape", &["0"], "S.mk_shape(0)"),
    ("mk_shape", &["1"], "S.mk_shape(1)"),
    ("mk_shape", &["2"], "S.mk_shape(2)"),
    ("mk_shape", &["5"], "S.mk_shape(5)"),
    ("mk_list", &["0"], "S.mk_list(0)"),
    ("mk_list", &["4"], "S.mk_list(4)"),
    ("mk_tuple", &["5"], "S.mk_tuple(5)"),
    ("mk_opt", &["3"], "S.mk_opt(3)"),
    ("mk_opt", &["0"], "S.mk_opt(0)"),
    ("mk_res", &["3"], "S.mk_res(3)"),
    ("mk_res", &["-8"], "S.mk_res(-8)"),
    ("mk_count", &["6"], "S.mk_count(6)"),
    // 注: 篩型の引数に条件違反の値（-1）を渡す入力は、ここでは照合しない。束縛は入口で SigilContractError にするが、
    // `sigil run` は引数の篩型を入口で検査しない（値をそのまま返す）。この食い違いは Issue #1207 に報告した。
    ("need_positive", &["2"], "S.need_positive(2)"),
    ("need_positive", &["0"], "S.need_positive(0)"),
    ("broken", &["1"], "S.broken(1)"),
    ("overflow", &["4"], "S.overflow(4)"),
    ("loud", &["3"], "S.loud(3, allow={'console'})"),
    (
        "loud_then_fail",
        &["1"],
        "S.loud_then_fail(1, allow={'console'})",
    ),
];

const ENTRIES: &[&str] = &[
    "add",
    "flip",
    "half",
    "greet",
    "mk_pt",
    "mk_shape",
    "mk_list",
    "mk_tuple",
    "mk_opt",
    "mk_res",
    "mk_count",
    "need_positive",
    "broken",
    "overflow",
    "loud",
    "loud_then_fail",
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

fn esc(s: &str) -> String {
    s.replace('\n', "\\n")
}

/// `sigil run` の結果を、照合用の 1 行（`関数 引数 => 種別 値 out=… err=…`）にする。
fn cli_line(dir: &std::path::Path, func: &str, args: &[&str]) -> String {
    let o = Command::new(env!("CARGO_BIN_EXE_sigil"))
        .current_dir(dir)
        .args(["run", "app/main.sigil", func])
        .args(args)
        .output()
        .unwrap();
    let out = String::from_utf8(o.stdout).unwrap();
    let err = String::from_utf8(o.stderr).unwrap();
    let head = format!("{func} {} =>", args.join(" "));
    match o.status.code() {
        Some(0) => {
            // 値は最後の行。それより前が、プログラム自身が標準出力へ書いたもの。
            let body = out.strip_suffix('\n').unwrap();
            let (printed, value) = match body.rsplit_once('\n') {
                Some((p, v)) => (format!("{p}\n"), v),
                None => (String::new(), body),
            };
            format!("{head} ok {value} out={} err={}", esc(&printed), esc(&err))
        }
        Some(70) => {
            // 失敗の種別は、停止のメッセージから決める（束縛の例外の種類と対応する）。
            let kind = if err.contains("契約違反: requires") {
                "contract:precondition"
            } else if err.contains("契約違反: ensures") {
                "contract:postcondition"
            } else if err.contains("契約違反") {
                "contract:refinement"
            } else {
                "abort"
            };
            format!("{head} fail {kind} out={}", esc(&out))
        }
        c => panic!("{func}: 想定外の終了 {c:?}\nstdout: {out}\nstderr: {err}"),
    }
}

const DRIVER: &str = r#"
import dataclasses, json
import fx

def disp(v):
    """境界で表現できる値を、`sigil run` の表示と同じ書き方にする。"""
    if v is True:
        return "true"
    if v is False:
        return "false"
    if isinstance(v, (int, float)):
        return repr(v)
    if isinstance(v, str):
        return json.dumps(v, ensure_ascii=False)
    if isinstance(v, list):
        return "[" + ", ".join(disp(x) for x in v) + "]"
    if isinstance(v, tuple):
        return "(" + ", ".join(disp(x) for x in v) + ")"
    cls = type(v).__name__
    if dataclasses.is_dataclass(v):
        fs = [f.name for f in dataclasses.fields(v)]
        if fs and fs[0].startswith("_"):
            inner = ", ".join(disp(getattr(v, f)) for f in fs)
            head = cls.rsplit("_", 1)
            name = head[1] if cls.startswith("Option_") else cls.replace("_", ".", 1)
            return name + "(" + inner + ")"
        if not fs and "_" in cls:
            return cls.rsplit("_", 1)[1] if cls.startswith("Option_") else cls.replace("_", ".", 1)
        return cls + " { " + ", ".join(f + ": " + disp(getattr(v, f)) for f in fs) + " }"
    raise AssertionError(("未対応の値", cls, v))

def esc(b):
    return b.decode().replace("\n", "\\n")

def run(head, thunk, result=False):
    # 異常停止のあとは同じ束縛の子を使えないので、入力ごとに新しい Session で呼ぶ。
    S = fx.Session(allow={"console"})
    try:
        v = thunk(S)
        if isinstance(v, fx.Handle):
            with v as h:
                v = h.to_python()
        shown = ("Ok(" + disp(v) + ")") if result else disp(v)
        line = head + " ok " + shown + " out=" + esc(S.stdout) + " err=" + esc(S.stderr)
    except fx.SigilResultError as e:
        line = head + " ok Err(" + disp(e.value) + ") out=" + esc(S.stdout) + " err=" + esc(S.stderr)
    except fx.SigilContractError as e:
        line = head + " fail contract:" + e.kind + " out=" + esc(S.stdout)
    except fx.SigilAbortError:
        line = head + " fail abort out=" + esc(S.stdout)
    finally:
        S.close()
    print(line)
"#;

#[test]
fn run_and_the_generated_binding_agree() {
    let Some(py) = python() else {
        eprintln!("python3 がないので省略");
        return;
    };
    let dir: PathBuf =
        std::env::temp_dir().join(format!("sigil_python_1207_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("app")).unwrap();
    std::fs::write(dir.join("app/main.sigil"), PROGRAM).unwrap();
    let mut args = vec!["build", "--python", "app/main.sigil"];
    args.extend(ENTRIES);
    args.extend(["-o", "dist/fx"]);
    let b = Command::new(env!("CARGO_BIN_EXE_sigil"))
        .current_dir(&dir)
        .args(&args)
        .output()
        .unwrap();
    assert!(b.status.success(), "{}", String::from_utf8_lossy(&b.stderr));

    let expected: Vec<String> = CASES.iter().map(|(f, a, _)| cli_line(&dir, f, a)).collect();

    let mut code = String::from(DRIVER);
    for (f, a, call) in CASES {
        let head = format!("{f} {} =>", a.join(" "));
        let result = if f.starts_with("mk_res") {
            ", result=True"
        } else {
            ""
        };
        code.push_str(&format!("run({head:?}, lambda S: {call}{result})\n"));
    }
    let o = Command::new(&py)
        .current_dir(dir.join("dist"))
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .args(["-c", &code])
        .output()
        .unwrap();
    let text = format!(
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    assert!(o.status.success(), "{text}");
    let got: Vec<String> = String::from_utf8(o.stdout)
        .unwrap()
        .lines()
        .map(str::to_owned)
        .collect();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(got.len(), expected.len(), "{text}");
    for (g, e) in got.iter().zip(&expected) {
        assert_eq!(g, e, "束縛と `sigil run` が食い違う\n{text}");
    }
}
