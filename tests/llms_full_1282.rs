//! `llms.txt` の陳腐化修正と、レシピ・API 索引の実体を届ける生成物 `llms-full.txt`（Issue #1282）。
//!
//! - `llms.txt` が実物と食い違う古い記述（連結・文字列化が無い、ADR 0099 が提案中）を持たず、`llms-full.txt` を案内している。
//! - `llms-full.txt` は `scripts/llms-full.py check` が通る（正本から作り直した結果と一致）。正本を変えて作り直さないと落ちる。
//! - 生成物を壊すと検査が落ちる（壊した写しを `--out` で検査する）。
//! - 全レシピの識別子・コード、組み込み表（`surface-names.tsv`）の全名前が `llms-full.txt` に載る。
//! - 診断の案内（#1278・#1280）と同じ直し方を示す。

use std::path::PathBuf;
use std::process::{Command, Output};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read(rel: &str) -> String {
    std::fs::read_to_string(root().join(rel)).unwrap_or_else(|e| panic!("{rel} を読めない: {e}"))
}

fn script(args: &[&str]) -> Output {
    Command::new("python3")
        .arg(root().join("scripts/llms-full.py"))
        .args(args)
        .current_dir(root())
        .output()
        .expect("python3 を起動できない（llms-full.txt の検査には python3 が要る）")
}

fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("llms-full-1282-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn llms_txt_has_no_stale_claims() {
    let t = read("llms.txt");
    assert!(
        !t.contains("no `Int` to `String` function"),
        "連結・文字列化の部品が入ったのに「無い」と書いている"
    );
    assert!(
        !t.contains("still in the proposed state"),
        "ADR 0099 は承認済みなのに「提案中」と書いている"
    );
    assert!(
        t.contains("String.concat")
            && t.contains("Int.to_string")
            && t.contains("List<String>.join")
    );
    assert!(t.contains("llms-full.txt"), "llms-full.txt への案内が無い");
    let adr = read("docs/decisions/README.md");
    assert!(
        adr.lines()
            .any(|l| l.contains("[0099]") && l.contains("承認")),
        "前提: ADR 0099 が承認済み"
    );
}

#[test]
fn llms_full_is_fresh() {
    let out = script(&["check"]);
    assert!(
        out.status.success(),
        "llms-full.txt が古い: {}\nregenerate: python3 scripts/llms-full.py gen",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn stale_or_broken_copy_fails_check() {
    let good = read("llms-full.txt");
    let d = scratch("broken");
    for (tag, text) in [
        (
            "edited",
            good.replacen("# Part 2", "# Part 2 (hand edited)", 1),
        ),
        ("truncated", good[..good.len() / 2].to_string()),
        ("empty", String::new()),
    ] {
        let f = d.join(format!("{tag}.txt"));
        std::fs::write(&f, text).unwrap();
        let out = script(&["check", "--out", f.to_str().unwrap()]);
        assert!(!out.status.success(), "{tag}: 壊した写しで検査が通った");
    }
    let missing = script(&["check", "--out", d.join("none.txt").to_str().unwrap()]);
    assert!(!missing.status.success(), "無いファイルで検査が通った");
    let ok = d.join("ok.txt");
    std::fs::write(&ok, &good).unwrap();
    assert!(script(&["check", "--out", ok.to_str().unwrap()])
        .status
        .success());
}

#[test]
fn llms_full_carries_recipes_and_every_surface_name() {
    let full = read("llms-full.txt");
    let ids = read("docs/recipes/ids.json");
    let mut n = 0;
    for part in ids.split("\"id\": \"").skip(1) {
        let id = part.split('"').next().unwrap();
        assert!(full.contains(id), "レシピ {id} が llms-full.txt に無い");
        n += 1;
    }
    assert!(n >= 5, "レシピの識別子を読めていない");
    for name in std::fs::read_dir(root().join("docs/recipes")).unwrap() {
        let p = name.unwrap().path();
        let main = p.join("main.sigil");
        if main.is_file() {
            let code = std::fs::read_to_string(&main).unwrap();
            let first = code.lines().find(|l| l.contains("intent")).unwrap().trim();
            assert!(
                full.contains(first),
                "{p:?} のコードが llms-full.txt に無い"
            );
        }
    }
    let mut names = 0;
    for line in read("docs/api-index/surface-names.tsv").lines() {
        let cols: Vec<&str> = line.split('\t').collect();
        let want = format!("{} :: {} :: effects: {}", cols[1], cols[2], cols[3]);
        assert!(
            full.contains(&want),
            "名前 {} が llms-full.txt に無い",
            cols[1]
        );
        names += 1;
    }
    assert!(names > 400, "組み込み表の名前を読めていない");
}

#[test]
fn llms_full_shows_the_fixes_the_diagnostics_show() {
    let full = read("llms-full.txt");
    for needle in [
        "Int.to_string :: to_string(self: Int) -> String",
        "String.concat",
        "List.join :: join(self: &List<String>",
        "Path.new",
        "`l.first()` is `l.get(0)`",
        "`String.new()` is `\"\"`",
        "`unwrap` is `match` or `unwrap_or`",
    ] {
        assert!(full.contains(needle), "llms-full.txt に `{needle}` が無い");
    }
}

#[test]
fn benchmark_setup_gives_llms_full_only_when_asked() {
    let bench = root().join("scripts/agent-benchmark.py");
    for (with, tag) in [(false, "default"), (true, "full")] {
        let d = scratch(tag).join("w");
        let mut c = Command::new("python3");
        c.arg(&bench)
            .args(["setup", "S1"])
            .arg(&d)
            .env("SIGIL", env!("CARGO_BIN_EXE_sigil"))
            .current_dir(root());
        if with {
            c.arg("--with-llms-full");
        }
        let out = c.output().unwrap();
        assert!(
            out.status.success(),
            "setup が失敗: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let has = d.join("docs/llms-full.txt").is_file();
        assert_eq!(has, with, "{tag}: llms-full.txt の有無が条件と合わない");
        let task = std::fs::read_to_string(d.join("TASK.md")).unwrap();
        assert_eq!(
            task.contains("llms-full.txt"),
            with,
            "{tag}: TASK.md の文書の案内が条件と合わない"
        );
        assert!(d.join("docs/llms.txt").is_file() && d.join("docs/README.md").is_file());
    }
}
