//! Issue #1166 の Codex レビュー指摘（P2 三件）の回帰試験。
//! 1. ゼロ幅要素のリストを復号できる 2. 仕様ダイジェストが型定義の構造を含む （3. 変種クラス名の衝突は、Sigil が構造体名に `_` を許さないため利用者の型では起きない。名前表での予約は防御として入れてある。）
use std::path::PathBuf;
use std::process::Command;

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

fn fnsrc(name: &str, ty: &str, body: &str) -> String {
    format!(
        "fn {name}(n: Int) -> {ty}\n  intent \"t\"\n  requires none\n  ensures none\n  effects none\n{{\n{body}\n}}\n\n"
    )
}

fn build(tag: &str, decls: &str, fns: &str, entries: &[&str]) -> (PathBuf, PathBuf) {
    let dir = std::env::temp_dir().join(format!("sigil_python_1166r_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("app")).unwrap();
    let src = format!("module app.main\n  targets server\n  trust none\n\n{decls}\n{fns}");
    std::fs::write(dir.join("app/main.sigil"), src).unwrap();
    let mut args = vec!["build", "--python", "app/main.sigil"];
    args.extend(entries);
    args.extend(["-o", "dist/rv"]);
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
    (dir.clone(), dir.join("dist"))
}

fn py(py: &str, dist: &PathBuf, code: &str) -> String {
    let o = Command::new(py)
        .current_dir(dist)
        .env("PYTHONDONTWRITEBYTECODE", "1")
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

#[test]
fn zero_width_lists_decode_beyond_the_byte_count() {
    let Some(p) = python() else { return };
    let fns = fnsrc(
        "units",
        "List<Unit>",
        "  let mut l = List.new();\n  let mut i = 0;\n  while i < n {\n    l.push(nothing());\n    i = i + 1;\n  }\n  return l;",
    ) + "fn nothing() -> Unit\n  intent \"t\"\n  requires none\n  ensures none\n  effects none\n{\n  return;\n}\n";
    let (dir, dist) = build("unit", "", &fns, &["units"]);
    let out = py(
        &p,
        &dist,
        "import rv\nS = rv.Session()\nprint(len(S.units(20).to_python()), len(S.units(0).to_python()))\nS.close()",
    );
    assert_eq!(out.trim(), "20 0");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn digest_covers_variant_order() {
    let Some(p) = python() else { return };
    let f = |t: &str| fnsrc("pick", t, "  return Color.Red;");
    let (d1, a) = build(
        "ord1",
        "enum Color {\n  Red,\n  Blue\n}\n",
        &f("Color"),
        &["pick"],
    );
    let (d2, b) = build(
        "ord2",
        "enum Color {\n  Blue,\n  Red\n}\n",
        &f("Color"),
        &["pick"],
    );
    let spec = "import rv;print(rv._SPEC.hex())";
    assert_ne!(py(&p, &a, spec), py(&p, &b, spec));
    let _ = std::fs::remove_dir_all(d1);
    let _ = std::fs::remove_dir_all(d2);
}

#[test]
fn an_err_larger_than_the_response_limit_is_a_limit_error() {
    let Some(p) = python() else { return };
    let fns = "fn long_err(n: Int) -> Result<Int, String>\n  intent \"t\"\n  requires none\n  ensures none\n  effects none\n{\n  if n > 10 {\n    return Err(\"xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx\");\n  }\n  return Err(\"s\");\n}\n";
    let dir = std::env::temp_dir().join(format!("sigil_python_1166r_err_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("app")).unwrap();
    std::fs::write(
        dir.join("app/main.sigil"),
        format!("module app.main\n  targets server\n  trust none\n\n{fns}"),
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_sigil"))
        .current_dir(&dir)
        .args([
            "build",
            "--python",
            "--response-limit",
            "long_err=64",
            "app/main.sigil",
            "long_err",
            "-o",
            "dist/er",
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let code = "import er\nS = er.Session()\nfor n in (3, 500):\n    try:\n        S.long_err(n)\n    except BaseException as e:\n        print(n, type(e).__name__, getattr(e, 'kind', ''))\nS.close()";
    let text = py(&p, &dir.join("dist"), code);
    assert_eq!(
        text.lines().collect::<Vec<_>>(),
        ["3 SigilResultError ", "500 SigilLimitError response"]
    );
    let _ = std::fs::remove_dir_all(dir);
}
