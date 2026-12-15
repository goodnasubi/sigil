//! 改善ロードマップ U1-1（Issue #1252、#1212 B〜E）: 診断の位置・文面の固定。
//! 方針は ADR 0019 の追記「診断の位置の方針」。代表的な誤り（効果の書き漏れ・二重宣言・存在しない `use`・
//! 位置が `0:0` だったもの）について、位置と文面を決め打ちで確かめる。検査は緩めていない（どれも拒否されたまま）。

use std::path::{Path, PathBuf};
use std::process::Command;

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");

const HEAD: &str = "  intent \"試験\"\n  requires none\n  ensures none\n";

fn base(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sigil_u11_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("r/app")).unwrap();
    std::fs::create_dir_all(d.join("outside")).unwrap();
    d
}

/// 根 `<dir>/r` で `sigil <sub> --root <根の絶対パス> <ファイル> [関数]` を走らせ、(終了コード, 標準出力+標準エラー) を返す。
fn run(dir: &Path, sub: &str, file: &str, extra: &[&str]) -> (i32, String) {
    let root = dir.join("r");
    let o = Command::new(SIGIL)
        .current_dir(&root)
        .arg(sub)
        .arg("--root")
        .arg(&root)
        .arg(file)
        .args(extra)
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

fn module(name: &str, uses: &str, items: &str) -> String {
    format!("module {name}\n  targets server\n  trust none\n{uses}\n{items}")
}

fn func(sig: &str, effects: &str, body: &str) -> String {
    format!("{sig}\n{HEAD}  effects {effects}\n{{\n{body}\n}}\n")
}

fn write(dir: &Path, rel: &str, text: &str) {
    std::fs::write(dir.join("r").join(rel), text).unwrap();
}

#[test]
fn effect_missing_points_at_the_call_that_causes_it() {
    let d = base("eff");
    let src = module(
        "app.eff",
        "",
        &func(
            "pub fn main() -> Int",
            "none",
            "  let a = 1;\n  console.log(&\"hi\");\n  return a;",
        ),
    );
    write(&d, "app/eff.sigil", &src);
    let (c, m) = run(&d, "check", "app/eff.sigil", &[]);
    assert_ne!(c, 0, "{m}");
    // 原因の呼び出し `console.log` の行（`let a` の次の行）。関数の頭（`pub fn main`）の行ではない。
    let call_line = src.lines().position(|l| l.contains("console.log")).unwrap() + 1;
    let head_line = src.lines().position(|l| l.contains("pub fn main")).unwrap() + 1;
    assert!(
        m.starts_with(&format!(
            "app/eff.sigil:{call_line}:3: 型エラー: 関数 `main` の本体は効果 `console` を起こすが"
        )),
        "{m}"
    );
    assert!(!m.contains(&format!(":{head_line}:")), "{m}");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn effect_missing_through_a_closure_points_at_the_call_of_it() {
    let d = base("effclo");
    let src = module(
        "app.eff",
        "",
        &func(
            "pub fn main() -> Int",
            "none",
            "  let f = move |x| { console.log(&\"hi\"); return x; };\n  return f(1);",
        ),
    );
    write(&d, "app/eff.sigil", &src);
    let (c, m) = run(&d, "check", "app/eff.sigil", &[]);
    assert_ne!(c, 0, "{m}");
    // `let` で束縛したクロージャの効果は、呼んだ時に外側へ足される。原因は `f(1)` の呼び出し。
    let call_line = src.lines().position(|l| l.contains("return f(1)")).unwrap() + 1;
    assert!(
        m.starts_with(&format!("app/eff.sigil:{call_line}:"))
            && m.contains("効果 `console` を起こすが"),
        "{m}"
    );
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn duplicate_function_shows_both_positions() {
    let d = base("dupfn");
    let one = func("fn f() -> Int", "none", "  return 1;");
    let two = func("fn f() -> Int", "none", "  return 2;");
    let main = func("pub fn main() -> Int", "none", "  return f();");
    let src = module("app.dup", "", &format!("{one}\n{two}\n{main}"));
    write(&d, "app/dup.sigil", &src);
    let (c, m) = run(&d, "check", "app/dup.sigil", &[]);
    assert_ne!(c, 0, "{m}");
    let lines: Vec<usize> = src
        .lines()
        .enumerate()
        .filter(|(_, l)| l.starts_with("fn f()"))
        .map(|(i, _)| i + 1)
        .collect();
    assert_eq!(lines.len(), 2);
    assert!(
        m.starts_with(&format!(
            "app/dup.sigil:{}:1: 型エラー: 関数 `f` が二重に宣言されている（最初の宣言は {}:1）",
            lines[1], lines[0]
        )),
        "{m}"
    );
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn duplicate_type_shows_both_positions() {
    let d = base("duptype");
    let src = module(
        "app.dup",
        "",
        &format!(
            "struct P {{ x: Int }}\n\nstruct P {{ y: Int }}\n\n{}",
            func("pub fn main() -> Int", "none", "  return 0;")
        ),
    );
    write(&d, "app/dup.sigil", &src);
    let (c, m) = run(&d, "check", "app/dup.sigil", &[]);
    assert_ne!(c, 0, "{m}");
    let lines: Vec<usize> = src
        .lines()
        .enumerate()
        .filter(|(_, l)| l.starts_with("struct P"))
        .map(|(i, _)| i + 1)
        .collect();
    assert!(
        m.starts_with(&format!(
            "app/dup.sigil:{}:1: 型エラー: 型 `P` が二重に宣言されている（最初の宣言は {}:1）",
            lines[1], lines[0]
        )),
        "{m}"
    );
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn missing_use_does_not_leak_os_text_or_absolute_path() {
    let d = base("miss");
    let src = module(
        "app.main",
        "\nuse app.gone.x;\n",
        &func("pub fn main() -> Int", "none", "  return 0;"),
    );
    write(&d, "app/main.sigil", &src);
    let (c, m) = run(&d, "check", "app/main.sigil", &[]);
    assert_ne!(c, 0, "{m}");
    let use_line = src
        .lines()
        .position(|l| l.starts_with("use app.gone"))
        .unwrap()
        + 1;
    assert_eq!(
        m.trim_end(),
        format!(
            "app/main.sigil:{use_line}:1: 型エラー: `use app.gone.x` の先のモジュールのファイル `app/gone.sigil` を読めない: ファイルが見つからない"
        )
    );
    assert!(
        !m.contains("os error") && !m.contains("No such file"),
        "{m}"
    );
    assert!(!m.contains(d.to_string_lossy().as_ref()), "{m}");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn symlink_outside_root_use_points_at_the_use_in_the_using_file() {
    let d = base("sym");
    std::fs::write(
        d.join("outside/o.sigil"),
        module(
            "app.o",
            "",
            &func("pub fn x() -> Int", "none", "  return 1;"),
        ),
    )
    .unwrap();
    std::os::unix::fs::symlink("../../outside/o.sigil", d.join("r/app/o.sigil")).unwrap();
    let src = module(
        "app.sym",
        "\nuse app.o.x;\n",
        &func("pub fn main() -> Int", "none", "  return x();"),
    );
    write(&d, "app/sym.sigil", &src);
    let (c, m) = run(&d, "check", "app/sym.sigil", &[]);
    assert_ne!(c, 0, "{m}");
    let use_line = src
        .lines()
        .position(|l| l.starts_with("use app.o"))
        .unwrap()
        + 1;
    // 位置は 0:0 でなく、報告するファイルは依存先でなく `use` を書いたファイル。まだ拒否される（根の外は読まない）。
    assert!(
        m.starts_with(&format!(
            "app/sym.sigil:{use_line}:1: 型エラー: `use app.o.x` の先: "
        )),
        "{m}"
    );
    assert!(
        m.contains("根") && m.contains("の外にある（symlink）"),
        "{m}"
    );
    assert!(!m.contains(":0:0"), "{m}");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn symlink_outside_root_entry_points_at_the_head() {
    let d = base("symentry");
    std::fs::write(
        d.join("outside/o.sigil"),
        module(
            "app.o",
            "",
            &func("pub fn main() -> Int", "none", "  return 1;"),
        ),
    )
    .unwrap();
    std::os::unix::fs::symlink("../../outside/o.sigil", d.join("r/app/o.sigil")).unwrap();
    let (c, m) = run(&d, "check", "app/o.sigil", &[]);
    assert_ne!(c, 0, "{m}");
    assert!(m.starts_with("app/o.sigil:1:1: 型エラー: "), "{m}");
    assert!(!m.contains(":0:0"), "{m}");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn server_reserved_prefix_points_at_the_declaration() {
    let d = base("srvpre");
    let decl = func("fn sigil_srv_zz() -> Int", "none", "  return 1;");
    let src = module(
        "app.srv",
        "",
        &format!(
            "{decl}\n{}",
            func(
                "pub fn start() -> Int",
                "none",
                "  let r = server.router();\n  return 0;"
            )
        ),
    );
    write(&d, "app/srv.sigil", &src);
    let (c, m) = run(&d, "run", "app/srv.sigil", &["start"]);
    assert_ne!(c, 0, "{m}");
    let decl_line = src
        .lines()
        .position(|l| l.starts_with("fn sigil_srv_zz"))
        .unwrap()
        + 1;
    assert!(
        m.starts_with(&format!("app/srv.sigil:{decl_line}:1: 型エラー: 名前 `sigil_srv_zz` は `server.*` の生成する名前の接頭辞")),
        "{m}"
    );
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn server_handle_used_as_a_value_points_at_the_statement() {
    let d = base("srvval");
    let h = func(
        "fn h(r: Q) -> Result<A, AppError>",
        "none",
        "  return Err(AppError.NotFound);",
    );
    let start = func(
        "pub fn start() -> Int",
        "none",
        "  let mut r = server.router();\n  let x = server.handle(&mut r, client.endpoint(\"/a\", HttpMethod.Post), h);\n  return 1;",
    );
    let src = module(
        "app.srv",
        "",
        &format!("struct Q {{ n: Int }}\nstruct A {{ n: Int }}\n\n{h}\n{start}"),
    );
    write(&d, "app/srv.sigil", &src);
    let (c, m) = run(&d, "run", "app/srv.sigil", &["start"]);
    assert_ne!(c, 0, "{m}");
    let line = src
        .lines()
        .position(|l| l.contains("let x = server.handle"))
        .unwrap()
        + 1;
    assert!(
        m.starts_with(&format!(
            "app/srv.sigil:{line}:3: 型エラー: `server.handle` は文として呼ぶ"
        )),
        "{m}"
    );
    assert!(!m.contains(":0:0"), "{m}");
    let _ = std::fs::remove_dir_all(&d);
}

/// 契約の式（捨てる枠）の中の効果は、本体の効果の書き漏れの原因にしない（クマのレビュー指摘1）。
#[test]
fn effect_missing_ignores_effects_seen_only_in_a_contract() {
    let d = base("effcon");
    let say = func(
        "fn say() -> Bool",
        "console",
        "  console.log(&\"c\");\n  return true;",
    );
    let main = "pub fn main() -> Int\n  intent \"試験\"\n  requires say()\n  ensures none\n  effects none\n{\n  console.log(&\"b\");\n  return 1;\n}\n";
    let src = module("app.eff", "", &format!("{say}\n{main}"));
    write(&d, "app/eff.sigil", &src);
    let (c, m) = run(&d, "check", "app/eff.sigil", &[]);
    assert_ne!(c, 0, "{m}");
    let body_line = src
        .lines()
        .position(|l| l.contains("console.log(&\"b\")"))
        .unwrap()
        + 1;
    assert!(
        m.starts_with(&format!("app/eff.sigil:{body_line}:")),
        "契約の行でなく本体の呼び出しを指す: {m}"
    );
    let _ = std::fs::remove_dir_all(&d);
}
