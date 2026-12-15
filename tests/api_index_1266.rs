//! API 索引の欠けの解消（U2-3、Issue #1266）。
//!
//! - 利用側が書く名前（`String.trim`・`console.log`・`fs.read` 等）が、利用側の型・効果で `std-index.json` の `surface` から引ける。
//! - 組み込み表（正本）の名前が全て `surface` にあり、件数が `gaps.md` と一致する。
//! - 生成物を古くする・対応を壊すと `scripts/api-index.py check` が落ちる（壊した写しを `--dir` で検査する）。
//! - `spec --std --json` の出力は変わらない（`format` は 1、既存の欄のまま）。

use sigil::json::{parse, Value};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn index_dir() -> PathBuf {
    root().join("docs/api-index")
}

fn script(args: &[&str]) -> Output {
    Command::new("python3")
        .arg(root().join("scripts/api-index.py"))
        .args(args)
        .env("SIGIL", env!("CARGO_BIN_EXE_sigil"))
        .current_dir(root())
        .output()
        .expect("python3 を起動できない（API 索引の検査には python3 が要る）")
}

fn load_index(dir: &Path) -> Value {
    parse(&std::fs::read_to_string(dir.join("std-index.json")).unwrap())
        .expect("std-index.json が JSON でない")
}

fn surface(idx: &Value) -> &[Value] {
    idx.get("surface")
        .and_then(Value::as_array)
        .expect("surface 欄が無い")
}

fn entry<'a>(idx: &'a Value, name: &str) -> &'a Value {
    surface(idx)
        .iter()
        .find(|e| e.get("name").and_then(Value::as_str) == Some(name))
        .unwrap_or_else(|| panic!("利用側の名前 {name} が surface に無い"))
}

fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("api-index-1266-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for f in [
        "std-index.json",
        "std-index.md",
        "gaps.md",
        "surface-names.tsv",
    ] {
        std::fs::copy(index_dir().join(f), d.join(f)).unwrap();
    }
    d
}

fn check_dir(d: &Path) -> Output {
    script(&["check", "--dir", d.to_str().unwrap()])
}

#[test]
fn representative_names_resolve_with_caller_types_and_effects() {
    let idx = load_index(&index_dir());
    // (名前, 利用側のシグネチャ, 効果)
    let want = [
        ("String.trim", "trim(self: &String) -> String", "none"),
        ("console.log", "log<T: Displayable>(x: &T)", "console"),
        (
            "fs.read",
            "read(p: &Path) -> Result<String, IoError>",
            "fs.read",
        ),
        ("List.sum", "sum(self: &List<T>) -> T", "none"),
        (
            "Option.unwrap_or",
            "unwrap_or(self: Option<T>, default: T) -> T",
            "none",
        ),
        ("env.args", "args() -> List<String>", "env"),
    ];
    for (name, sig, eff) in want {
        let e = entry(&idx, name);
        assert_eq!(
            e.get("signature").and_then(Value::as_str),
            Some(sig),
            "{name} のシグネチャ"
        );
        assert_eq!(
            e.get("effects").and_then(Value::as_str),
            Some(eff),
            "{name} の効果"
        );
        assert!(
            !sig.contains("Addr"),
            "{name}: 利用側のシグネチャに内部表現が出ている"
        );
    }
    // 実装に結べる名前と、処理系の内蔵で実装が無い名前の両方が引ける。
    let trim = entry(&idx, "String.trim")
        .get("embedded")
        .and_then(Value::as_array)
        .unwrap();
    assert!(!trim.is_empty(), "String.trim は埋め込み実装に結ばれる");
    // 処理系の内蔵で `spec --std` に実装が無い名前も、利用側の型で引ける（`embedded` は空）。
    let new = entry(&idx, "Bytes.new")
        .get("embedded")
        .and_then(Value::as_array)
        .unwrap();
    assert!(new.is_empty());
}

#[test]
fn every_builtin_table_name_is_in_the_index_and_counts_match() {
    let idx = load_index(&index_dir());
    let tsv = std::fs::read_to_string(index_dir().join("surface-names.tsv")).unwrap();
    let rows: Vec<&str> = tsv.lines().filter(|l| !l.is_empty()).collect();
    assert_eq!(
        surface(&idx).len(),
        rows.len(),
        "surface の件数が組み込み表（surface-names.tsv）と違う"
    );
    assert_eq!(
        idx.get("surface_count").and_then(Value::as_i64),
        Some(rows.len() as i64)
    );
    for r in &rows {
        let name = r.split('\t').nth(1).unwrap();
        entry(&idx, name);
    }
    // gaps.md の件数は索引の実物から数えた値と一致する。
    let mut found = 0;
    let mut internal = 0;
    let mut absent = 0;
    for e in surface(&idx) {
        let emb = e.get("embedded").and_then(Value::as_array).unwrap();
        if emb.is_empty() {
            absent += 1;
        } else if emb
            .iter()
            .all(|h| h.get("internal_types").and_then(Value::as_bool) == Some(true))
        {
            internal += 1;
        } else {
            found += 1;
        }
    }
    let gaps = std::fs::read_to_string(index_dir().join("gaps.md")).unwrap();
    for (label, n) in [
        ("利用側の型で実装に結べるもの", found),
        ("実装は内部表現（`Addr`）だけのもの", internal),
        ("組み込みで実装に結べないもの", absent),
    ] {
        let line = gaps
            .lines()
            .find(|l| l.starts_with(&format!("| {label} |")))
            .unwrap_or_else(|| panic!("gaps.md に {label} の行が無い"));
        assert!(
            line.contains(&format!("| {n} |")),
            "gaps.md の件数が実物と違う: {line}（実物 {n}）"
        );
    }
    assert_eq!(found + internal + absent, rows.len());
    assert!(gaps.contains(&format!("利用側が書く名前 {} 件", rows.len())));
}

#[test]
fn names_absent_from_the_language_stay_absent() {
    // 無いものをあるように書かない（U3 の範囲）。
    let idx = load_index(&index_dir());
    for name in [
        "String.len",
        "String.concat",
        "Int.to_string",
        "Option.unwrap",
        "String.to_string",
    ] {
        assert!(
            !surface(&idx)
                .iter()
                .any(|e| e.get("name").and_then(Value::as_str) == Some(name)),
            "{name} は標準に無いのに索引にある"
        );
    }
    let out = script(&["find", "String.len"]);
    assert!(!out.status.success(), "標準に無い名前を find が見つけた");
    let ok = script(&["find", "String.trim"]);
    assert!(ok.status.success());
    assert!(String::from_utf8_lossy(&ok.stdout).contains("trim(self: &String) -> String"));
}

#[test]
fn stale_or_broken_generated_files_fail_the_check() {
    // 基準: 置いてあるものは最新。
    let base = check_dir(&index_dir());
    assert!(
        base.status.success(),
        "{}",
        String::from_utf8_lossy(&base.stderr)
    );

    // 1. 利用側のシグネチャを書き換えた索引。
    let d = scratch("sig");
    let p = d.join("std-index.json");
    let t = std::fs::read_to_string(&p).unwrap();
    assert!(t.contains("\"trim(self: &String) -> String\""));
    std::fs::write(
        &p,
        t.replacen(
            "\"trim(self: &String) -> String\"",
            "\"trim(self: &Int) -> String\"",
            1,
        ),
    )
    .unwrap();
    assert!(
        !check_dir(&d).status.success(),
        "シグネチャを書き換えても検査が通った"
    );

    // 2. 組み込み表の写しから 1 行を消した（表と索引の対応が壊れた）。
    let d = scratch("tsv");
    let p = d.join("surface-names.tsv");
    let t = std::fs::read_to_string(&p).unwrap();
    let broken: String = t
        .lines()
        .filter(|l| !l.contains("\tString.trim\t"))
        .map(|l| format!("{l}\n"))
        .collect();
    assert_ne!(broken, t);
    std::fs::write(&p, broken).unwrap();
    assert!(
        !check_dir(&d).status.success(),
        "組み込み表の写しを欠いても検査が通った"
    );

    // 3. gaps.md の件数を書き換えた。
    let d = scratch("gaps");
    let p = d.join("gaps.md");
    let t = std::fs::read_to_string(&p).unwrap();
    std::fs::write(&p, t.replacen("| 31 |", "| 30 |", 1)).unwrap();
    assert!(
        !check_dir(&d).status.success(),
        "gaps.md の件数を書き換えても検査が通った"
    );

    // 4. 効果を書き換えた markdown。
    let d = scratch("md");
    let p = d.join("std-index.md");
    let t = std::fs::read_to_string(&p).unwrap();
    std::fs::write(&p, t.replacen("| `fs.read` |", "| `fs.readx` |", 1)).unwrap();
    assert!(
        !check_dir(&d).status.success(),
        "std-index.md を書き換えても検査が通った"
    );
}

#[test]
fn spec_std_json_output_keeps_its_shape() {
    // 後方互換: `spec --std --json` は従来どおり `{format: 1, std: [...]}`。利用側の索引の欄は混ぜない。
    let out = Command::new(env!("CARGO_BIN_EXE_sigil"))
        .args(["spec", "--std", "--json"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let v = parse(&String::from_utf8(out.stdout).unwrap()).unwrap();
    assert_eq!(v.get("format").and_then(Value::as_i64), Some(1));
    assert!(v.get("std").and_then(Value::as_array).is_some());
    assert!(v.get("surface").is_none());
}
