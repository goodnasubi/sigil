//! 公式レシピ集（U2-1、Issue #1260）の検査。
//!
//! `scripts/recipes.py check` が、全レシピのコードの検査・整形・実行、効果の一致、「よくある誤り」の例が指定の診断コードで落ちること、
//! 識別子の登録簿との矛盾、文書の生成部分の鮮度を確かめる。失敗は理由つきで標準エラーに出る。
//! python3 が無い環境では、理由を出して失敗にする。

use std::path::PathBuf;
use std::process::Command;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn recipes_pass_and_docs_are_current() {
    let out = Command::new("python3")
        .arg(root().join("scripts/recipes.py"))
        .arg("check")
        .env("SIGIL", env!("CARGO_BIN_EXE_sigil"))
        .current_dir(root())
        .output()
        .expect("python3 を起動できない（レシピの検査には python3 が要る）");
    assert!(
        out.status.success(),
        "recipes.py check が失敗:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn llms_txt_links_to_recipes_and_api_index() {
    let text = std::fs::read_to_string(root().join("llms.txt")).unwrap();
    for rel in ["docs/recipes/README.md", "docs/api-index/README.md"] {
        let url = format!("https://github.com/goodnasubi/sigil/blob/main/{rel}");
        assert!(text.contains(&url), "llms.txt に {rel} へのリンクが無い");
        assert!(root().join(rel).exists(), "{rel} が無い");
    }
}

/// Issue #1208: 測定の実行が失敗したら、`measure.sh` は失敗の時間を表に出さず、非 0 で終わる。
#[test]
fn measure_script_stops_when_a_run_fails() {
    let dir = std::env::temp_dir().join(format!("measure-1208-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let fake = dir.join("fake-sigil");
    std::fs::write(&fake, "#!/bin/sh\necho 'denied' >&2\nexit 1\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let out = Command::new("bash")
        .arg(root().join("examples/15-script-bench/measure.sh"))
        .arg(&fake)
        .env("RUNS", "1")
        .env("LINES", "1")
        .env("N", "1")
        .current_dir(root())
        .output()
        .expect("bash を起動できない");
    let _ = std::fs::remove_dir_all(&dir);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        !out.status.success(),
        "失敗する実行なのに measure.sh が成功した:\n{stdout}"
    );
    assert!(
        !stdout.contains("| args |"),
        "失敗した実行の行が表に出た:\n{stdout}"
    );
    assert!(String::from_utf8_lossy(&out.stderr).contains("測定の実行が失敗した"));
}
