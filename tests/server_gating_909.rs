//! P2-3 段 3（Issue #909）: `server.*` の拒否（出力先・書き方・型・効果）。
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

/// `server.serve` の効果は固定（ADR 0041 段 3 補足）: ハンドラの効果（clock/console/db/env/random/task の範囲）は
/// ハンドラ側の宣言で上限が決まり、入口は余分な効果を宣言できない（過大な宣言は `EffectExtra`）。
#[test]
fn serve_effects_are_exact_and_handler_effects_are_bounded() {
    let serve = |effects: &str| {
        format!(
            "pub fn start() -> Int\n{HEAD}  effects {effects}\n{{\n  let r = server.router();\n  match server.serve(r, 0) {{\n    Ok(_) => {{\n      return 0;\n    }}\n    Err(_) => {{\n      return 7;\n    }}\n  }}\n}}\n"
        )
    };
    let m = rejected(
        "serve-extra",
        "server",
        &serve("clock, console, db, env, fs, net.server, random, task.spawn, task.suspend"),
    );
    assert!(m.contains("`db`") || m.contains("db"), "{m}");
    // ハンドラの効果が上限を超えるものは、登録の時点で拒否される（`fs.read` は上のテストで固定済み）。
    let m = rejected(
        "serve-handler-net",
        "server",
        &format!("{}{}", handler("net.server", "Q", "A"), start(REG)),
    );
    assert!(m.contains("効果") || m.contains("effect"), "{m}");
}
