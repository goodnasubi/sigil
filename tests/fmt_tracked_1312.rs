//! 追跡する `.sigil` が正規形であることの検査（ADR 0103 D-2、Issue #1312）。
//!
//! リポジトリが追跡する `.sigil`（`git ls-files`）に `sigil::fmt::check` をかけ、
//! 除外の一覧（`tests/data/fmt_tracked_exclusions.txt`、理由付き）にないものが
//! 正規形でなければ落ちる。一覧に載せた種別が実物と合わないとき（整形して正規形になった、
//! 追跡から外れた等）も落ちるので、一覧は実物に合わせて減らしていく（ADR 0103 D-3）。

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::Command;

const EXCLUSIONS: &str = "tests/data/fmt_tracked_exclusions.txt";

/// 一覧の種別。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// 読めるが `check` が違いを報告する。
    NotCanonical,
    /// `check` が構文・字句のエラーを返す。
    Unreadable,
}

impl Kind {
    fn parse(s: &str) -> Option<Kind> {
        match s {
            "正規形でない" => Some(Kind::NotCanonical),
            "読めない" => Some(Kind::Unreadable),
            _ => None,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Kind::NotCanonical => "正規形でない",
            Kind::Unreadable => "読めない",
        }
    }
}

/// 1 ファイルを調べた結果。
enum Status {
    Canonical,
    NotCanonical(String),
    Unreadable(String),
}

/// 標準ライブラリのソース（`src/stdlib/` の下）か。標準ライブラリは処理系が
/// `parser::parse_std`（予約名の検査をしない）で読むので、正規形の判定にも同じ読み方の
/// `sigil::fmt::format_std` を使う（ADR 0103 D-4、Issue #1325）。利用者のコードの判定は変えない。
fn is_stdlib(path: &str) -> bool {
    path.starts_with("src/stdlib/")
}

fn classify(path: &str, src: &str) -> Status {
    let checked = if is_stdlib(path) {
        sigil::fmt::format_std(src).map(|want| first_diff(src, &want))
    } else {
        sigil::fmt::check(src).map(|d| d.map(|d| (d.line, d.found, d.expected)))
    };
    match checked {
        Ok(None) => Status::Canonical,
        Ok(Some((line, found, expected))) => {
            Status::NotCanonical(format!("{line} 行目: 実物 `{found}` / 正規形 `{expected}`"))
        }
        Err(e) => Status::Unreadable(e.to_string()),
    }
}

/// 正規形との最初の違い（行番号・実物の行・正規形の行）。`sigil::fmt::check` の報告と同じ形。
fn first_diff(src: &str, want: &str) -> Option<(usize, String, String)> {
    if src == want {
        return None;
    }
    let a: Vec<&str> = src.split('\n').collect();
    let b: Vec<&str> = want.split('\n').collect();
    (0..a.len().max(b.len())).find_map(|i| {
        let (x, y) = (a.get(i).copied(), b.get(i).copied());
        (x != y).then(|| {
            (
                i + 1,
                x.unwrap_or("").to_string(),
                y.unwrap_or("").to_string(),
            )
        })
    })
}

/// 除外の一覧を読む。書き方の誤りは `Err` にまとめて返す。
fn parse_exclusions(text: &str) -> Result<BTreeMap<String, Kind>, Vec<String>> {
    let mut out = BTreeMap::new();
    let mut errs = Vec::new();
    let mut prev: Option<String> = None;
    for (i, line) in text.lines().enumerate() {
        let n = i + 1;
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let cols: Vec<&str> = line.splitn(3, '|').map(str::trim).collect();
        if cols.len() != 3 {
            errs.push(format!("{n} 行目: `<パス> | <種別> | <理由>` の形でない"));
            continue;
        }
        let (path, kind, reason) = (cols[0], cols[1], cols[2]);
        let Some(kind) = Kind::parse(kind) else {
            errs.push(format!(
                "{n} 行目: 種別 `{kind}` は `正規形でない` か `読めない` のどちらか"
            ));
            continue;
        };
        if reason.is_empty() {
            errs.push(format!("{n} 行目: {path} に理由が無い"));
        }
        if !path.ends_with(".sigil") {
            errs.push(format!("{n} 行目: {path} は .sigil でない"));
        }
        if prev.as_deref().is_some_and(|p| p >= path) {
            errs.push(format!(
                "{n} 行目: {path} がパスの順になっていない（重複を含む）"
            ));
        }
        prev = Some(path.to_string());
        out.insert(path.to_string(), kind);
    }
    if errs.is_empty() {
        Ok(out)
    } else {
        Err(errs)
    }
}

/// 追跡する `.sigil` と除外の一覧を突き合わせ、問題を全て返す。
fn audit(
    tracked: &[String],
    read: impl Fn(&str) -> Result<String, String>,
    excluded: &BTreeMap<String, Kind>,
) -> Vec<String> {
    let mut problems = Vec::new();
    let tracked_set: BTreeSet<&str> = tracked.iter().map(String::as_str).collect();
    for path in tracked {
        let src = match read(path) {
            Ok(s) => s,
            Err(e) => {
                problems.push(format!("{path}: 読み込めない（{e}）"));
                continue;
            }
        };
        let status = classify(path, &src);
        match (excluded.get(path).copied(), status) {
            (None, Status::Canonical) => {}
            (None, Status::NotCanonical(d)) => problems.push(format!(
                "{path}: 正規形でない（{d}）。`sigil fmt` で整形するか、正規形でないこと自体が目的なら理由を付けて {EXCLUSIONS} に載せる"
            )),
            (None, Status::Unreadable(e)) => problems.push(format!(
                "{path}: 読めない（{e}）。直すか、読めないこと自体が目的なら理由を付けて {EXCLUSIONS} に載せる"
            )),
            (Some(_), Status::Canonical) => problems.push(format!(
                "{path}: 正規形になっている。{EXCLUSIONS} から外す"
            )),
            (Some(Kind::NotCanonical), Status::NotCanonical(_))
            | (Some(Kind::Unreadable), Status::Unreadable(_)) => {}
            (Some(k), Status::NotCanonical(_)) | (Some(k), Status::Unreadable(_)) => {
                let now = if k == Kind::NotCanonical {
                    Kind::Unreadable
                } else {
                    Kind::NotCanonical
                };
                problems.push(format!(
                    "{path}: 一覧の種別は `{}` だが、実物は `{}`。{EXCLUSIONS} の種別を直す",
                    k.label(),
                    now.label()
                ));
            }
        }
    }
    for path in excluded.keys() {
        if !tracked_set.contains(path.as_str()) {
            problems.push(format!("{path}: 追跡されていない。{EXCLUSIONS} から外す"));
        }
    }
    problems
}

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

/// リポジトリが追跡する `.sigil`（`git ls-files`）。git が使えなければ落とす（黙って飛ばさない）。
fn tracked_sigil() -> Vec<String> {
    let out = Command::new("git")
        .args(["ls-files", "-z", "--", "*.sigil"])
        .current_dir(root())
        .output()
        .unwrap_or_else(|e| panic!("git ls-files を実行できない: {e}"));
    assert!(
        out.status.success(),
        "git ls-files が失敗した: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let mut files: Vec<String> = String::from_utf8(out.stdout)
        .expect("git ls-files の出力が UTF-8 でない")
        .split('\0')
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();
    files.sort();
    files
}

fn load_exclusions() -> BTreeMap<String, Kind> {
    let text = std::fs::read_to_string(root().join(EXCLUSIONS))
        .unwrap_or_else(|e| panic!("{EXCLUSIONS} を読めない: {e}"));
    parse_exclusions(&text)
        .unwrap_or_else(|errs| panic!("{EXCLUSIONS} の書き方の誤り:\n{}", errs.join("\n")))
}

#[test]
fn tracked_sigil_are_canonical_unless_excluded() {
    let tracked = tracked_sigil();
    assert!(!tracked.is_empty(), "追跡する .sigil が 1 件も見つからない");
    let excluded = load_exclusions();
    let problems = audit(
        &tracked,
        |p| std::fs::read_to_string(root().join(p)).map_err(|e| e.to_string()),
        &excluded,
    );
    assert!(
        problems.is_empty(),
        "追跡する .sigil の正規形の検査（ADR 0103 D-2）で {} 件の問題:\n{}",
        problems.len(),
        problems.join("\n")
    );
}

#[test]
fn exclusion_list_is_well_formed() {
    let excluded = load_exclusions();
    assert!(!excluded.is_empty());
}

// ---- 突き合わせ自体の試験（実物のファイルに依らない） ----

const CANON: &str = "module m.a\n  targets server\n  trust none\n\nfn f(x: Int) -> Int\n  intent \"x\"\n  requires none\n  ensures none\n  effects none\n{\n  return x;\n}\n";

fn messy() -> String {
    CANON.replace("return x;", "return (x);")
}

fn reader(files: Vec<(&'static str, String)>) -> impl Fn(&str) -> Result<String, String> {
    let map: BTreeMap<&str, String> = files.into_iter().collect();
    move |p| map.get(p).cloned().ok_or_else(|| "無い".to_string())
}

fn run(files: Vec<(&'static str, String)>, list: &str) -> Vec<String> {
    let tracked: Vec<String> = files.iter().map(|(p, _)| p.to_string()).collect();
    let excluded = parse_exclusions(list).unwrap();
    audit(&tracked, reader(files), &excluded)
}

#[test]
fn canonical_sample_is_canonical() {
    assert!(matches!(classify("a.sigil", CANON), Status::Canonical));
    assert!(matches!(
        classify("a.sigil", &messy()),
        Status::NotCanonical(_)
    ));
    assert!(matches!(
        classify("a.sigil", "module"),
        Status::Unreadable(_)
    ));
}

#[test]
fn unlisted_non_canonical_fails() {
    let p = run(vec![("a.sigil", CANON.into()), ("b.sigil", messy())], "");
    assert_eq!(p.len(), 1, "{p:?}");
    assert!(p[0].starts_with("b.sigil: 正規形でない"), "{p:?}");
}

#[test]
fn unlisted_unreadable_fails() {
    let p = run(vec![("a.sigil", "module".into())], "");
    assert_eq!(p.len(), 1, "{p:?}");
    assert!(p[0].starts_with("a.sigil: 読めない"), "{p:?}");
}

#[test]
fn listed_files_pass() {
    let p = run(
        vec![("a.sigil", messy()), ("b.sigil", "module".into())],
        "a.sigil | 正規形でない | 崩した入力\nb.sigil | 読めない | 誤りの例\n",
    );
    assert!(p.is_empty(), "{p:?}");
}

#[test]
fn stale_entries_fail() {
    let p = run(
        vec![("a.sigil", CANON.into()), ("b.sigil", messy())],
        "a.sigil | 正規形でない | 崩した入力\nb.sigil | 読めない | 誤りの例\nc.sigil | 読めない | 消えた\n",
    );
    assert_eq!(p.len(), 3, "{p:?}");
    assert!(p[0].starts_with("a.sigil: 正規形になっている"), "{p:?}");
    assert!(
        p[1].starts_with("b.sigil: 一覧の種別は `読めない`"),
        "{p:?}"
    );
    assert!(p[2].starts_with("c.sigil: 追跡されていない"), "{p:?}");
}

#[test]
fn malformed_list_is_rejected() {
    for bad in [
        "a.sigil | 正規形でない\n",
        "a.sigil | 崩れている | 理由\n",
        "a.sigil | 正規形でない | \n",
        "a.txt | 正規形でない | 理由\n",
        "b.sigil | 読めない | 理由\na.sigil | 読めない | 理由\n",
        "a.sigil | 読めない | 理由\na.sigil | 読めない | 理由\n",
    ] {
        assert!(parse_exclusions(bad).is_err(), "受け付けてしまう: {bad:?}");
    }
}

/// 予約名（`state`）を定義する、標準ライブラリの読み方でだけ読めるソース。
fn reserved() -> String {
    CANON.replace("fn f(", "fn state(")
}

#[test]
fn stdlib_is_judged_with_format_std() {
    // 利用者のコードとしては読めない（予約名を拒否する判定は変えない）。
    assert!(matches!(
        classify("a.sigil", &reserved()),
        Status::Unreadable(_)
    ));
    // 標準ライブラリとしては読め、正規形かどうかを判定できる。
    assert!(matches!(
        classify("src/stdlib/a.sigil", &reserved()),
        Status::Canonical
    ));
    assert!(matches!(
        classify(
            "src/stdlib/a.sigil",
            &reserved().replace("return x;", "return (x);")
        ),
        Status::NotCanonical(_)
    ));
    assert!(matches!(
        classify("src/stdlib/a.sigil", "module"),
        Status::Unreadable(_)
    ));
}

#[test]
fn stdlib_report_matches_check() {
    // 利用者のコードと同じ形で最初の違いを報告する。
    let user = classify("a.sigil", &messy());
    let std = classify("src/stdlib/a.sigil", &messy());
    match (user, std) {
        (Status::NotCanonical(a), Status::NotCanonical(b)) => assert_eq!(a, b),
        _ => panic!("どちらも正規形でないと報告するはず"),
    }
}
