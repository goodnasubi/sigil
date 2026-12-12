//! ADR 0099 決定 7（P3-3a）。通常の検査を通る宣言で Python 境界を検査する。
use sigil::ast::Type;
use sigil::project::{link_sources, python::precheck};
use std::{fs, process::Command};

fn program() -> String {
    let mut src = String::from(
        r#"module app.main
  targets server
  trust none

type Count = Int where self >= 0;

enum Tree<T> {
  Leaf(T),
  Branch(Tree<T>, Tree<T>)
}

struct Record {
  data: (Bool, Float, String, Bytes),
  trees: List<Tree<Count>>
}

enum Event {
  Empty,
  Run(Int, fn(Int) -> Int effects none)
}

struct Input {
  index: Int,
  event: Event
}
"#,
    );
    for (signature, effect, body) in [
        (
            "echo(x: Result<Record, Option<String>>) -> Result<Record, Option<String>>",
            "none",
            "return x;",
        ),
        ("show(n: Int)", "console", "console.log(&n);"),
        (
            "borrow(xs: &List<Int>) -> Option<&Int>",
            "none",
            "return xs.get(0);",
        ),
        ("dispatch(x: Input) -> Int", "none", "return 1;"),
        ("resource(s: Tree<Shared<Int>>) -> Int", "none", "return 1;"),
        ("identity<T>(x: T) -> T", "none", "return x;"),
        (
            "argc() -> Int",
            "env",
            "let a = env.args(); return a.len();",
        ),
        ("class() -> Int", "none", "return 0;"),
    ] {
        src.push_str(&format!(
            "\nfn {signature}\n  intent \"検査用\"\n  requires none\n  ensures none\n  effects {effect}\n{{\n  {body}\n}}\n"
        ));
    }
    src
}

fn ty(name: &str, args: Vec<Type>) -> Type {
    Type::Path {
        path: vec![name.to_owned()],
        args,
    }
}

#[test]
fn extracts_only_requested_entries_in_order() {
    let file = link_sources(&[&program()], &Default::default()).unwrap();
    let entries = precheck(&file, &[("show", 16), ("echo", 8192)]).unwrap();
    let [show, echo] = entries.as_slice() else {
        panic!("{entries:?}")
    };
    assert_eq!(show.name, "show");
    assert_eq!(show.params, [("n".into(), ty("Int", vec![]))]);
    assert_eq!(show.ret, ty("Unit", vec![]));
    assert!(show.console);
    assert_eq!(show.response_limit, 16);
    let result = ty(
        "Result",
        vec![
            ty("Record", vec![]),
            ty("Option", vec![ty("String", vec![])]),
        ],
    );
    assert_eq!(echo.name, "echo");
    assert_eq!(echo.params, [("x".into(), result.clone())]);
    assert_eq!(echo.ret, result);
    assert!(!echo.console);
    assert_eq!(echo.response_limit, 8192);
}

#[test]
fn rejects_entire_batch_before_writing() {
    let dir = std::env::temp_dir().join(format!("sigil_python_1160_{}", std::process::id()));
    fs::create_dir_all(dir.join("app")).unwrap();
    fs::write(dir.join("app/main.sigil"), program()).unwrap();
    let good = Command::new(env!("CARGO_BIN_EXE_sigil"))
        .current_dir(&dir)
        .args([
            "build",
            "--python",
            "--response-limit",
            "show=16",
            "app/main.sigil",
            "echo",
            "show",
            "-o",
            "dist",
        ])
        .output()
        .unwrap();
    assert!(
        good.status.success(),
        "{}",
        String::from_utf8_lossy(&good.stderr)
    );
    let spec = String::from_utf8(good.stdout).unwrap();
    assert!(
        spec.contains("response_limit: 16") && spec.contains("response_limit: 1048576"),
        "{spec}"
    );
    assert!(!dir.join("dist").exists());

    for (entry, expected) in [
        ("borrow", &["戻り値", "Option", "借用"][..]),
        (
            "dispatch",
            &["引数", "Input.event", "Event.Run[1]", "関数値"],
        ),
        ("resource", &["引数", "Tree[0]", "Shared"]),
        ("identity", &["型変数"]),
        ("argc", &["効果", "env"]),
        ("echo", &["重複"]),
        ("missing", &["未解決"]),
        ("class", &["Python 名"]),
        ("bad-name", &["Python 名"]),
        ("show", &["応答上限"]),
    ] {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_sigil"));
        cmd.current_dir(&dir).args(["build", "--python"]);
        if entry == "show" {
            cmd.args(["--response-limit", "show=15"]);
        }
        let out = cmd
            .args(["app/main.sigil", "echo", entry, "-o", "dist"])
            .output()
            .unwrap();
        let err = String::from_utf8(out.stderr).unwrap();
        assert_eq!(out.status.code(), Some(1), "{entry}: {err}");
        assert!(
            err.contains(entry) && expected.iter().all(|s| err.contains(s)),
            "{entry}: {err}"
        );
        assert!(!dir.join("dist").exists());
    }
    fs::remove_dir_all(dir).unwrap();
}
