//! 改善ロードマップ U1-3（Issue #1256）: `sigil check --json` の診断の修正候補（`suggestions`）の固定。
//! 候補の編集を実際に適用すると、その診断が消える（検査を通る）ことまで確かめる。
//! `sigil check` はファイルを書き換えない（提示のみ。書き換えは試験の中の適用だけ）。

use sigil::json::{parse, Value};
use std::path::{Path, PathBuf};
use std::process::Command;

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");
const HEAD: &str = "  intent \"試験\"\n  requires none\n  ensures none\n";

fn base(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sigil_u13_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("r/app")).unwrap();
    d
}

fn module(items: &str) -> String {
    format!("module app.t\n  targets server\n  trust none\n\n{items}")
}

fn func(sig: &str, effects: &str, body: &str) -> String {
    format!("{sig}\n{HEAD}  effects {effects}\n{{\n{body}\n}}\n")
}

/// `sigil check --json` を走らせ、(終了コード, 全体の JSON) を返す。
fn check(dir: &Path) -> (i32, Value) {
    let out = Command::new(SIGIL)
        .current_dir(dir.join("r"))
        .args(["check", "--json", "--root", ".", "app/t.sigil"])
        .output()
        .unwrap();
    let v = parse(String::from_utf8_lossy(&out.stdout).trim()).unwrap();
    (out.status.code().unwrap(), v)
}

fn first_diag(v: &Value) -> Value {
    match v.get("diagnostics") {
        Some(Value::Arr(a)) if !a.is_empty() => a[0].clone(),
        o => panic!("診断がない: {o:?}"),
    }
}

fn s(v: &Value, k: &str) -> String {
    match v.get(k) {
        Some(Value::Str(x)) => x.clone(),
        o => panic!("{k}: {o:?}"),
    }
}

fn n(v: &Value, k: &str) -> usize {
    match v.get(k) {
        Some(Value::Int(x)) => *x as usize,
        o => panic!("{k}: {o:?}"),
    }
}

fn arr(v: &Value, k: &str) -> Vec<Value> {
    match v.get(k) {
        Some(Value::Arr(x)) => x.clone(),
        o => panic!("{k}: {o:?}"),
    }
}

/// 候補の編集を本文に適用する（行・列は 1 始まり、列は文字数、範囲は半開）。同じ行の 1 編集だけを扱う。
fn apply(src: &str, edits: &[Value]) -> String {
    let mut lines: Vec<String> = src.split('\n').map(str::to_string).collect();
    for e in edits {
        let (l, c, el, ec) = (n(e, "line"), n(e, "col"), n(e, "endLine"), n(e, "endCol"));
        assert_eq!(l, el, "この試験は 1 行の編集だけを扱う");
        let cs: Vec<char> = lines[l - 1].chars().collect();
        let mut out: String = cs[..c - 1].iter().collect();
        out.push_str(&s(e, "newText"));
        out.extend(cs[ec - 1..].iter());
        lines[l - 1] = out;
    }
    lines.join("\n")
}

/// 診断の候補を 1 件取り出し、適用した本文を書いて再検査する。適用後の (終了コード, JSON) を返す。
fn fix_and_recheck(tag: &str, src: &str, applicability: &str) -> (Value, i32, Value) {
    let d = base(tag);
    std::fs::write(d.join("r/app/t.sigil"), src).unwrap();
    let (c, v) = check(&d);
    assert_eq!(c, 1, "最初は診断がある");
    let diag = first_diag(&v);
    let sug = arr(&diag, "suggestions");
    assert_eq!(sug.len(), 1, "{diag:?}");
    assert_eq!(s(&sug[0], "applicability"), applicability);
    assert!(!s(&sug[0], "message").is_empty());
    let edits = arr(&sug[0], "edits");
    assert_eq!(edits.len(), 1);
    assert_eq!(s(&edits[0], "file"), s(&diag, "file"));
    // 提示のみ: 検査はファイルを書き換えない
    assert_eq!(
        std::fs::read_to_string(d.join("r/app/t.sigil")).unwrap(),
        src
    );
    let fixed = apply(src, &edits);
    std::fs::write(d.join("r/app/t.sigil"), &fixed).unwrap();
    let (c2, v2) = check(&d);
    let _ = std::fs::remove_dir_all(&d);
    (sug[0].clone(), c2, v2)
}

#[test]
fn effect_missing_suggests_adding_the_effect_and_it_fixes() {
    let src = module(&func(
        "pub fn main() -> Int",
        "none",
        "  console.log(&\"hi\");\n  return 1;",
    ));
    let (sug, c2, v2) = fix_and_recheck("miss0", &src, "confirm");
    assert!(s(&sug, "message").contains("`console`"), "{sug:?}");
    assert_eq!(c2, 0, "{v2:?}");
    assert!(arr(&v2, "diagnostics").is_empty());
}

#[test]
fn effect_missing_with_existing_effects_appends_and_it_fixes() {
    let src = module(&func(
        "pub fn main() -> Int",
        "console",
        "  let w = clock.unix_nanos().unwrap_or(-1);\n  console.log(&\"hi\");\n  return 1;",
    ));
    let d = base("miss1");
    std::fs::write(d.join("r/app/t.sigil"), &src).unwrap();
    let (_, v) = check(&d);
    let diag = first_diag(&v);
    assert_eq!(s(&diag, "kind"), "EffectMissing");
    let sug = arr(&diag, "suggestions");
    assert_eq!(sug.len(), 1, "{diag:?}");
    let e = &arr(&sug[0], "edits")[0];
    assert_eq!(s(e, "newText"), "console, clock", "既存の項は残して足す");
    let _ = std::fs::remove_dir_all(&d);
    let (_, c2, v2) = fix_and_recheck("miss1b", &src, "confirm");
    assert_eq!(c2, 0, "{v2:?}");
}

#[test]
fn effect_extra_suggests_removing_it_and_it_fixes() {
    // 余分な項の 1 つを外す（残りは保つ）
    let src = module(&func(
        "pub fn main() -> Int",
        "console, clock",
        "  console.log(&\"hi\");\n  return 1;",
    ));
    let (sug, c2, v2) = fix_and_recheck("extra1", &src, "auto");
    assert!(s(&sug, "message").contains("`clock`"), "{sug:?}");
    assert_eq!(c2, 0, "{v2:?}");
    // 全部外すと `none`
    let src = module(&func("pub fn main() -> Int", "console", "  return 1;"));
    let (_, c2, v2) = fix_and_recheck("extra2", &src, "auto");
    assert_eq!(c2, 0, "{v2:?}");
}

#[test]
fn diagnostics_without_a_fix_have_an_empty_suggestions_field() {
    // 型の食い違い: 候補は出さない（欄は空の配列で必ずある）
    let src = module(&func(
        "pub fn main() -> Int",
        "none",
        "  let x: Int = \"a\";\n  return x;",
    ));
    let d = base("none");
    std::fs::write(d.join("r/app/t.sigil"), &src).unwrap();
    let (_, v) = check(&d);
    let diag = first_diag(&v);
    assert_eq!(s(&diag, "kind"), "TypeMismatch");
    assert!(arr(&diag, "suggestions").is_empty());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn no_suggestion_when_the_clause_cannot_be_edited_safely() {
    // カテゴリが含む効果の一部が余分なとき（`fs` を `fs.read` に狭める）は、項の書き換えが要るので候補を出さない
    let src = module(&func("pub fn main() -> Int", "fs", "  return 1;"));
    let d = base("cat");
    std::fs::write(d.join("r/app/t.sigil"), &src).unwrap();
    let (_, v) = check(&d);
    let diag = first_diag(&v);
    assert_eq!(s(&diag, "kind"), "EffectExtra");
    // 項 `fs` が余分の全体ではない（`fs.read`・`fs.write` などの原子）ので、機械的な編集は出さない
    assert!(arr(&diag, "suggestions").is_empty(), "{diag:?}");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn read_error_has_the_empty_suggestions_field() {
    let d = base("read");
    let out = Command::new(SIGIL)
        .current_dir(d.join("r"))
        .args(["check", "--json", "--root", ".", "app/none.sigil"])
        .output()
        .unwrap();
    let v = parse(String::from_utf8_lossy(&out.stdout).trim()).unwrap();
    let diag = first_diag(&v);
    assert_eq!(s(&diag, "kind"), "ReadError");
    assert!(arr(&diag, "suggestions").is_empty());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn human_output_is_unchanged() {
    // `sigil check`（`--json` なし）の出力には、修正候補を出さない（文面の互換）。
    let src = module(&func(
        "pub fn main() -> Int",
        "none",
        "  console.log(&\"hi\");\n  return 1;",
    ));
    let d = base("human");
    std::fs::write(d.join("r/app/t.sigil"), &src).unwrap();
    let out = Command::new(SIGIL)
        .current_dir(d.join("r"))
        .args(["check", "--root", ".", "app/t.sigil"])
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(text.trim().lines().count(), 1, "{text}");
    assert!(!text.contains("候補"), "{text}");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn no_auto_suggestion_when_a_remaining_category_still_covers_the_extra_effect() {
    // `fs` が `fs.write` を含むので、項 `fs.write` を外しても診断は消えない。候補を出さず、余分の一覧は重ならない。
    let src = module(&func(
        "pub fn main() -> Int",
        "fs, fs.write",
        "  let b = fs.read_bytes(&Path.new(&\"x\"), 8);\n  return 1;",
    ));
    let d = base("overlap");
    std::fs::write(d.join("r/app/t.sigil"), &src).unwrap();
    let (_, v) = check(&d);
    let diag = first_diag(&v);
    assert_eq!(s(&diag, "kind"), "EffectExtra");
    assert!(arr(&diag, "suggestions").is_empty(), "{diag:?}");
    assert_eq!(arr(&diag, "extraEffects").len(), 1, "{diag:?}");
    let _ = std::fs::remove_dir_all(&d);
}
