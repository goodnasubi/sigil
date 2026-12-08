//! P2-3 段 3（Issue #909）: `server.*` の拒否（出力先・書き方・型・効果）と、段 4 の fullstack CLI が未対応のままであること。
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");

const HEAD: &str = "  intent \"試験\"\n  requires none\n  ensures none\n";

fn base(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sigil_s3gate_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("app")).unwrap();
    d
}

fn run_in(dir: &Path, args: &[&str]) -> (i32, String) {
    let o: Output = Command::new(SIGIL)
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    (
        o.status.code().unwrap_or(-1),
        format!(
            "{}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        ),
    )
}

/// 与えた本体（`targets` と宣言）で `sigil run` する。拒否されるはずの組み合わせ用。
fn rejected(tag: &str, targets: &str, decls: &str) -> String {
    let dir = base(tag);
    std::fs::write(
        dir.join("app/main.sigil"),
        format!("module app.main\n  targets {targets}\n  trust none\n\nstruct Q {{ n: Int }}\nstruct A {{ n: Int }}\n\n{decls}"),
    )
    .unwrap();
    let (c, m) = run_in(&dir, &["run", "--root", ".", "app/main.sigil", "start"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_ne!(c, 0, "{tag}: {m}");
    m
}

fn handler(effects: &str, req: &str, resp: &str) -> String {
    format!(
        "fn h(r: {req}) -> Result<{resp}, AppError>\n{HEAD}  effects {effects}\n{{\n  return Err(AppError.NotFound);\n}}\n\n"
    )
}

fn start(body: &str) -> String {
    format!("pub fn start() -> Int\n{HEAD}  effects none\n{{\n{body}\n  return 1;\n}}\n")
}

const REG: &str = "  let mut r = server.router();\n  server.handle(&mut r, client.endpoint(\"/a\", HttpMethod.Post), h);\n";

#[test]
fn server_operations_are_server_only() {
    for targets in ["browser", "bare", "server, browser"] {
        let m = rejected(
            &format!("t-{}", targets.replace(", ", "-")),
            targets,
            &format!("{}{}", handler("none", "Q", "A"), start(REG)),
        );
        assert!(m.contains("targets"), "{targets}: {m}");
    }
}

#[test]
fn unsupported_handlers_and_types_are_rejected_with_reasons() {
    let cases: Vec<(&str, String, &str)> = vec![
        (
            "float",
            format!("struct FloatReq {{ x: Float }}\n{}{}", handler("none", "FloatReq", "A"), start(REG)),
            "Float",
        ),
        (
            "recursive",
            format!(
                "enum Tree {{ Leaf, Node(List<Tree>) }}\n{}{}",
                handler("none", "Tree", "A"),
                start(REG)
            ),
            "再帰",
        ),
        (
            "effects",
            format!("{}{}", handler("fs.read", "Q", "A"), start(REG)),
            "効果",
        ),
        (
            "closure",
            start("  let mut r = server.router();\n  server.handle(&mut r, client.endpoint(\"/a\", HttpMethod.Post), move |q| { return Err(AppError.NotFound); });\n"),
            "server.handle",
        ),
        (
            "expression",
            format!(
                "{}{}",
                handler("none", "Q", "A"),
                start("  let mut r = server.router();\n  let x = server.handle(&mut r, client.endpoint(\"/a\", HttpMethod.Post), h);\n")
            ),
            "文",
        ),
    ];
    for (tag, decls, want) in cases {
        let m = rejected(tag, "server", &decls);
        assert!(m.contains(want), "{tag}: {m}");
    }
}

#[test]
fn the_fullstack_cli_stays_unsupported() {
    let dir = base("cli");
    std::fs::write(
        dir.join("app/main.sigil"),
        format!(
            "module app.main\n  targets server\n  trust none\n\nstruct Q {{ n: Int }}\nstruct A {{ n: Int }}\n\n{}{}",
            handler("none", "Q", "A"),
            start(REG)
        ),
    )
    .unwrap();
    let (c, m) = run_in(
        &dir,
        &[
            "build",
            "--emit",
            "fullstack",
            "--root",
            ".",
            "app/main.sigil",
            "start",
            "-o",
            "out",
        ],
    );
    let _ = std::fs::remove_dir_all(&dir);
    assert_ne!(c, 0, "{m}");
}
