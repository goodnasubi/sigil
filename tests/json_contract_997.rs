//! Issue #997（ADR 0085 決定 4 の H2）: `sigil spec --json`・`sigil check --json` の出力欄の契約試験。
//!
//! 欄の一覧と意味は `docs/json-output.md` が正本。ここでは、先行原型（Atelier）などの読み手が依存する欄を、
//! 種類ごとに「欄の名前の集合」と「欄の型」で固定する。欄の削除・改名・型の変更・意味の変更（値の語彙）で落ちる。
//! 欄の追加は、`docs/json-output.md` と本試験の表を同時に更新して初めて通る（黙った追加を検知する）。

use sigil::effects::Options;
use sigil::json::{parse, Value};
use sigil::spec::{extract, extract_with};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug)]
enum T {
    /// 文字列
    S,
    /// 整数
    I,
    /// 真偽値
    B,
    /// 文字列か null
    SN,
    /// 配列
    A,
    /// オブジェクト
    O,
    /// null
    N,
}

fn ty_ok(v: &Value, t: T) -> bool {
    matches!(
        (t, v),
        (T::S, Value::Str(_))
            | (T::I, Value::Int(_))
            | (T::B, Value::Bool(_))
            | (T::SN, Value::Str(_) | Value::Null)
            | (T::N, Value::Null)
            | (T::A, Value::Arr(_))
            | (T::O, Value::Obj(_))
    )
}

/// `v` の欄の名前の集合が `want` の名前と完全に一致し、各欄の型が合う。
fn shape(what: &str, v: &Value, want: &[(&str, T)]) {
    let Value::Obj(fs) = v else {
        panic!("{what}: オブジェクトでない: {v}")
    };
    let got: BTreeSet<&str> = fs.iter().map(|(k, _)| k.as_str()).collect();
    let exp: BTreeSet<&str> = want.iter().map(|(k, _)| *k).collect();
    assert_eq!(got, exp, "{what}: 欄の集合が契約と違う\n{v}");
    assert_eq!(fs.len(), want.len(), "{what}: 欄が重複している");
    for (k, t) in want {
        let x = v.get(k).unwrap();
        assert!(ty_ok(x, *t), "{what}: 欄 {k} の型が {t:?} でない: {x}");
    }
}

fn arr<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v.get(k).unwrap().as_array().unwrap()
}

// ---- spec の欄の表（docs/json-output.md の「sigil spec --json」と同じ） ----

const SPAN: &[(&str, T)] = &[("line", T::I), ("col", T::I)];
const ITEM_COMMON: &[(&str, T)] = &[
    ("kind", T::S),
    ("name", T::S),
    ("span", T::O),
    ("text", T::S),
];

fn with(extra: &[(&'static str, T)], base: &[(&'static str, T)]) -> Vec<(&'static str, T)> {
    base.iter().chain(extra.iter()).copied().collect()
}

const FN_FIELDS: &[(&str, T)] = &[
    ("visibility", T::S),
    ("intent", T::S),
    ("params", T::A),
    ("returns", T::SN),
    ("requires", T::SN),
    ("ensures", T::SN),
    ("effects", T::A),
    ("generics", T::A),
    ("unchecked", T::SN),
    ("raw_ops", T::A),
    ("uninferred_effects", T::A),
    ("unchecked_unresolved", T::B),
    ("trait", T::SN),
];

fn spec_json_of(src: &str, opts: &Options) -> Value {
    extract_with(src, opts)
        .unwrap_or_else(|e| panic!("{e}"))
        .to_json()
}

fn check_item(it: &Value) {
    let kind = it.get("kind").unwrap().as_str().unwrap();
    let name = it.get("name").unwrap().as_str().unwrap();
    let what = format!("{kind} {name}");
    shape(&format!("{what} の span"), it.get("span").unwrap(), SPAN);
    if let Some(vis) = it.get("visibility") {
        assert!(
            ["pub", "private"].contains(&vis.as_str().unwrap()),
            "{what}"
        );
    }
    let want: Vec<(&str, T)> = match kind {
        "module" => with(
            &[
                ("uses", T::A),
                ("targets", T::A),
                ("trust_base", T::B),
                ("unchecked_fns", T::I),
            ],
            ITEM_COMMON,
        ),
        "type" => with(
            &[("visibility", T::S), ("base", T::S), ("cond", T::S)],
            ITEM_COMMON,
        ),
        "struct" => with(
            &[
                ("visibility", T::S),
                ("generics", T::A),
                ("opaque", T::B),
                ("fields", T::A),
            ],
            ITEM_COMMON,
        ),
        "enum" => with(
            &[("visibility", T::S), ("generics", T::A), ("variants", T::A)],
            ITEM_COMMON,
        ),
        "fn" | "method" => with(FN_FIELDS, ITEM_COMMON),
        "trait" => with(&[("visibility", T::S), ("fns", T::A)], ITEM_COMMON),
        "properties" => with(
            &[("type_name", T::S), ("properties", T::A), ("premise", T::S)],
            ITEM_COMMON,
        ),
        k => panic!("未知の kind: {k}"),
    };
    // 任意の欄（あるときだけ出る）。
    let mut want = want;
    if kind == "module" && it.get("globals").is_some() {
        want.push(("globals", T::A));
    }
    if matches!(kind, "fn" | "method") && it.get("touched_globals").is_some() {
        want.push(("touched_globals", T::A));
    }
    // 公開の別がない項目（モジュール・性質の手付け）は `visibility` が無い（`want` が欄の集合として固定する）。
    shape(&what, it, &want);
    for g in it
        .get("generics")
        .map_or(&[][..], |g| g.as_array().unwrap())
    {
        shape(
            &format!("{what} の generics"),
            g,
            &[("name", T::S), ("bounds", T::A)],
        );
        all_strings(&format!("{what} の bounds"), arr(g, "bounds"));
    }
    for k in ["uses", "targets", "properties"] {
        if let Some(a) = it.get(k) {
            all_strings(&format!("{what} の {k}"), a.as_array().unwrap());
        }
    }
    for f in it.get("fields").map_or(&[][..], |g| g.as_array().unwrap()) {
        shape(
            &format!("{what} の fields"),
            f,
            &[("name", T::S), ("type", T::S)],
        );
    }
    if kind == "enum" {
        for vr in arr(it, "variants") {
            shape(
                &format!("{what} の variants"),
                vr,
                &[("name", T::S), ("fields", T::A)],
            );
            all_strings(&format!("{what} の variants.fields"), arr(vr, "fields"));
        }
    }
    if matches!(kind, "fn" | "method") {
        check_fn_parts(&what, it);
    }
    if kind == "trait" {
        for f in arr(it, "fns") {
            // トレイト内の関数: 項目の共通欄（`kind`・`span`・`text`・`visibility`）と `trait` を持たない。
            let mut w: Vec<(&str, T)> = vec![("name", T::S)];
            w.extend(
                FN_FIELDS
                    .iter()
                    .filter(|(k, _)| !["visibility", "trait"].contains(k)),
            );
            if f.get("touched_globals").is_some() {
                w.push(("touched_globals", T::A));
            }
            shape(&format!("{what} の fns"), f, &w);
            check_fn_parts(&what, f);
        }
    }
}

fn all_strings(what: &str, a: &[Value]) {
    for e in a {
        assert!(
            matches!(e, Value::Str(_)),
            "{what}: 要素が文字列でない: {e}"
        );
    }
}

fn check_fn_parts(what: &str, f: &Value) {
    for p in arr(f, "params") {
        shape(
            &format!("{what} の params"),
            p,
            &[("name", T::S), ("mode", T::S), ("type", T::S)],
        );
        assert!(
            ["own", "ref", "mut", "call"].contains(&p.get("mode").unwrap().as_str().unwrap()),
            "{what}: mode の語彙"
        );
    }
    for r in arr(f, "raw_ops") {
        shape(
            &format!("{what} の raw_ops"),
            r,
            &[("name", T::S), ("premise", T::S)],
        );
    }
    for e in arr(f, "effects").iter().chain(arr(f, "uninferred_effects")) {
        assert!(e.as_str().is_some(), "{what}: 効果は文字列");
    }
    // 型引数の境界・params の型は文字列（generics は check_item 側で shape 済み）。
    if let Some(t) = f.get("touched_globals") {
        for g in t.as_array().unwrap() {
            shape(
                &format!("{what} の touched_globals"),
                g,
                &[("name", T::S), ("write", T::B)],
            );
        }
    }
}

fn check_spec(v: &Value) -> Vec<String> {
    shape(
        "spec",
        v,
        &[("format", T::I), ("module", T::O), ("items", T::A)],
    );
    assert_eq!(v.get("format").unwrap().as_i64(), Some(1));
    check_item(v.get("module").unwrap());
    assert_eq!(
        v.get("module").unwrap().get("kind").unwrap().as_str(),
        Some("module")
    );
    let mut kinds = vec![];
    for it in arr(v, "items") {
        check_item(it);
        kinds.push(it.get("kind").unwrap().as_str().unwrap().to_string());
    }
    kinds
}

const ALL: &str = "module m.all\n  targets browser, server\n  trust none\n\ntype Port = Int where self >= 1 && self <= 65535;\n\nstruct Pair<T: Equatable + Sendable>\n{\n  a: T,\n  b: T,\n}\n\nenum Shape\n{\n  Dot,\n  Circle(Int),\n  Rect(Int, Int),\n}\n\npub trait Show {\n  fn show(self: &Self) -> String\n    intent \"見せる\"\n    requires none\n    ensures none\n    effects none;\n}\n\nfn id<T>(x: T) -> T\n  intent \"恒等\"\n  requires x == x\n  ensures result == x\n  effects none\n{\n  return x;\n}\n\nimpl Pair<Int>\n{\n  fn first(p: &Pair<Int>) -> Int\n    intent \"最初\"\n    requires none\n    ensures none\n    effects none\n  {\n    return p.a;\n  }\n}\n\nimpl Show for Shape {\n  fn show(self: &Shape) -> String\n    intent \"見せる\"\n    requires none\n    ensures none\n    effects none\n  {\n    return \"s\";\n  }\n}\n";

#[test]
fn spec_json_every_item_kind_has_the_documented_fields() {
    let v = spec_json_of(ALL, &Options::default());
    let kinds = check_spec(&v);
    for k in ["type", "struct", "enum", "trait", "fn", "method"] {
        assert!(kinds.iter().any(|x| x == k), "{k} の項目が試料に無い");
    }
    // 契約の正規形の文字列（Atelier が表示する）。`none` は null。
    let id = arr(&v, "items")
        .iter()
        .find(|i| i.get("name").unwrap().as_str() == Some("id"))
        .unwrap();
    assert_eq!(id.get("requires").unwrap().as_str(), Some("x == x"));
    assert_eq!(id.get("ensures").unwrap().as_str(), Some("result == x"));
    assert_eq!(id.get("returns").unwrap().as_str(), Some("T"));
    assert_eq!(id.get("visibility").unwrap().as_str(), Some("private"));
    let show = arr(&v, "items")
        .iter()
        .find(|i| i.get("name").unwrap().as_str() == Some("Show"))
        .unwrap();
    assert_eq!(show.get("visibility").unwrap().as_str(), Some("pub"));
    let first = arr(&v, "items")
        .iter()
        .find(|i| i.get("name").unwrap().as_str() == Some("Pair<Int>.first"))
        .unwrap();
    assert!(first.get("requires").unwrap() == &Value::Null);
    // 実装するトレイトの名前。
    let imp = arr(&v, "items")
        .iter()
        .find(|i| i.get("name").unwrap().as_str() == Some("Shape.show"))
        .unwrap();
    assert_eq!(imp.get("trait").unwrap().as_str(), Some("Show"));
    // 効果の宣言の語彙: 効果は文字列の配列、なしは空の配列。
    assert!(arr(id, "effects").is_empty());
    // `text` は日本語の定型文（連結すると `sigil spec` の出力と一致することは m6_spec_json.rs が固定）。
    assert!(id
        .get("text")
        .unwrap()
        .as_str()
        .unwrap()
        .starts_with("関数 id<T>"));
}

#[test]
fn spec_json_module_unchecked_globals_and_properties_fields() {
    let opts = Options {
        trust_base: vec!["m.t".to_string()],
        ..Default::default()
    };
    let src = "module m.t\n  targets server\n  trust base\n\nglobal LIMIT: Int = 8\n\nglobal mut COUNT: Int = 0\n\nstruct H {\n  p: Int,\n}\n\nproperties H: Sendable, Shareable \"前提\"\n\nfn writer() -> Int\n  intent \"x\"\n  requires none\n  ensures none\n  effects none\n  unchecked \"前提\"\n{\n  COUNT = 1;\n  return LIMIT;\n}\n\nfn reader() -> Int\n  intent \"y\"\n  requires none\n  ensures none\n  effects none\n{\n  return LIMIT;\n}\n";
    let v = spec_json_of(src, &opts);
    let kinds = check_spec(&v);
    assert!(kinds.iter().any(|k| k == "properties"));
    let m = v.get("module").unwrap();
    assert_eq!(m.get("trust_base").unwrap().as_bool(), Some(true));
    assert_eq!(m.get("unchecked_fns").unwrap().as_i64(), Some(1));
    // 大域があるときだけ `globals` が出る。
    let gs = arr(m, "globals");
    assert_eq!(gs.len(), 2);
    for g in gs {
        shape(
            "globals",
            g,
            &[
                ("name", T::S),
                ("type", T::S),
                ("mutable", T::B),
                ("init", T::S),
            ],
        );
    }
    let w = arr(&v, "items")
        .iter()
        .find(|i| i.get("name").unwrap().as_str() == Some("writer"))
        .unwrap();
    assert_eq!(w.get("unchecked").unwrap().as_str(), Some("前提"));
    assert!(w.get("touched_globals").is_some());
    // 欄が無いことは「触らない」を意味しない: checked 関数は大域を読んでも `touched_globals` が出ない。
    let r = arr(&v, "items")
        .iter()
        .find(|i| i.get("name").unwrap().as_str() == Some("reader"))
        .unwrap();
    assert!(r.get("touched_globals").is_none());
    assert_eq!(r.get("unchecked").unwrap(), &Value::Null);
    // 大域のない版では欄そのものが出ない（既存の出力を変えない規則）。
    let none = spec_json_of(ALL, &Options::default());
    assert!(none.get("module").unwrap().get("globals").is_none());
    for it in arr(&none, "items") {
        assert!(it.get("touched_globals").is_none());
    }
}

#[test]
fn spec_json_text_of_module_and_items_is_japanese_template() {
    // 契約の式は正規形の式のまま、見出しの語は定型文（推測による自然言語訳をしない）。
    let v = extract(ALL).unwrap().to_json();
    let m = v
        .get("module")
        .unwrap()
        .get("text")
        .unwrap()
        .as_str()
        .unwrap();
    assert!(m.starts_with("モジュール m.all\n"), "{m}");
    let id = arr(&v, "items")
        .iter()
        .find(|i| i.get("name").unwrap().as_str() == Some("id"))
        .unwrap();
    let t = id.get("text").unwrap().as_str().unwrap();
    assert!(
        t.contains("事前条件: x == x\n") && t.contains("事後条件: result == x\n"),
        "{t}"
    );
}

// ---- check の欄の表 ----

fn root() -> String {
    std::env::temp_dir()
        .join(format!("sigil-json-contract-997-{}", std::process::id()))
        .to_string_lossy()
        .into_owned()
}

fn write(name: &str, body: &str, effects: &str) -> String {
    let stem = name.trim_end_matches(".sigil");
    let dir = std::path::PathBuf::from(root()).join("m");
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(format!("x_{name}"));
    std::fs::write(
        &p,
        format!(
            "module m.x_{stem}\n  targets server\n  trust none\n\nfn f(n: Int) -> Int\n  intent \"x\"\n  requires none\n  ensures none\n  effects {effects}\n{{\n{body}\n}}\n"
        ),
    )
    .unwrap();
    p.to_string_lossy().into_owned()
}

fn check_json(paths: &[&str]) -> (i32, Value) {
    let mut args = vec!["check", "--json", "--root"];
    let r = root();
    args.push(&r);
    args.extend_from_slice(paths);
    let o = std::process::Command::new(env!("CARGO_BIN_EXE_sigil"))
        .args(&args)
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&o.stdout).into_owned();
    (
        o.status.code().unwrap_or(-1),
        parse(&out).unwrap_or_else(|e| panic!("{e}\n{out}")),
    )
}

const DIAG: &[(&str, T)] = &[
    ("file", T::S),
    ("kind", T::S),
    ("phase", T::S),
    ("line", T::I),
    ("col", T::I),
    ("message", T::S),
    // U1-2（Issue #1254）で足した欄。既存の欄は変えていない
    ("code", T::S),
    ("endLine", T::I),
    ("endCol", T::I),
    ("related", T::A),
    ("suggestions", T::A),
    ("expected", T::SN),
    ("actual", T::SN),
    ("missingEffects", T::A),
    ("extraEffects", T::A),
    ("recipes", T::A),
];

const CHECK_ENTRY: &[(&str, T)] = &[
    ("file", T::S),
    ("kind", T::S),
    ("status", T::S),
    ("reason", T::SN),
    ("diagnostic", T::N),
];

#[test]
fn check_json_top_level_diagnostics_and_checks_have_the_documented_fields() {
    let ok = write("c_ok.sigil", "  return n;", "none");
    let ty = write("c_ty.sigil", "  return true;", "none");
    let lex = write("c_lex.sigil", "\treturn n;", "none");
    let syn = write("c_syn.sigil", "  return n", "none");
    let missing = std::path::PathBuf::from(root())
        .join("m")
        .join("x_c_missing.sigil");
    let missing = missing.to_string_lossy().into_owned();

    let (code, v) = check_json(&[&ok]);
    assert_eq!(code, 0);
    shape(
        "check(成功)",
        &v,
        &[
            ("format", T::I),
            ("ok", T::B),
            ("diagnostics", T::A),
            ("checks", T::A),
            ("contracts", T::A),
            ("sources", T::A),
        ],
    );
    assert_eq!(v.get("format").unwrap().as_i64(), Some(1));
    assert_eq!(v.get("ok").unwrap().as_bool(), Some(true));
    assert!(arr(&v, "diagnostics").is_empty());

    let (code, v) = check_json(&[&ok, &ty, &lex, &syn, &missing]);
    assert_eq!(code, 1);
    shape(
        "check(失敗)",
        &v,
        &[
            ("format", T::I),
            ("ok", T::B),
            ("diagnostics", T::A),
            ("checks", T::A),
            ("contracts", T::A),
            ("sources", T::A),
        ],
    );
    assert_eq!(v.get("format").unwrap().as_i64(), Some(1));
    assert_eq!(v.get("ok").unwrap().as_bool(), Some(false));
    let ds = arr(&v, "diagnostics");
    assert_eq!(ds.len(), 4);
    let phases: Vec<&str> = ds
        .iter()
        .map(|d| d.get("phase").unwrap().as_str().unwrap())
        .collect();
    // 位置のない診断（読めないファイル）は line・col が null で、phase は `read`。
    assert_eq!(phases, ["check", "lex", "syntax", "read"]);
    for d in ds {
        let kind = d.get("kind").unwrap().as_str().unwrap();
        if d.get("phase").unwrap().as_str() == Some("read") {
            assert_eq!(kind, "ReadError");
            shape(
                "診断(read)",
                d,
                &[
                    ("file", T::S),
                    ("kind", T::S),
                    ("phase", T::S),
                    ("line", T::N),
                    ("col", T::N),
                    ("message", T::S),
                    ("code", T::S),
                    ("endLine", T::N),
                    ("endCol", T::N),
                    ("related", T::A),
                    ("suggestions", T::A),
                    ("expected", T::N),
                    ("actual", T::N),
                    ("missingEffects", T::A),
                    ("extraEffects", T::A),
                    ("recipes", T::A),
                ],
            );
        } else {
            shape("診断", d, DIAG);
        }
    }
    // `checks`: 入力ファイルごとに 3 件、順序は TypeCheck・EffectCheck・ContractVerification。
    let cs = arr(&v, "checks");
    assert_eq!(cs.len(), 15);
    for chunk in cs.chunks(3) {
        let kinds: Vec<&str> = chunk
            .iter()
            .map(|c| c.get("kind").unwrap().as_str().unwrap())
            .collect();
        assert_eq!(kinds, ["TypeCheck", "EffectCheck", "ContractVerification"]);
        for c in chunk {
            let mut want = CHECK_ENTRY.to_vec();
            // `diagnostic` は診断の添字（整数）か null。
            want.retain(|(k, _)| *k != "diagnostic");
            let d = c.get("diagnostic").unwrap();
            assert!(matches!(d, Value::Int(_) | Value::Null), "{d}");
            want.push((
                "diagnostic",
                if matches!(d, Value::Int(_)) {
                    T::I
                } else {
                    T::N
                },
            ));
            shape("checks", c, &want);
            let status = c.get("status").unwrap().as_str().unwrap();
            // `Failed` は診断の添字を持ち、添字は `diagnostics` の範囲内。`Passed` は診断も理由も無い。
            match status {
                "Failed" => {
                    let i = c
                        .get("diagnostic")
                        .unwrap()
                        .as_i64()
                        .expect("Failed は添字");
                    assert!((0..ds.len() as i64).contains(&i), "添字が範囲外: {i}");
                    assert_eq!(c.get("reason").unwrap(), &Value::Null);
                }
                "Passed" => {
                    assert_eq!(c.get("diagnostic").unwrap(), &Value::Null);
                    assert_eq!(c.get("reason").unwrap(), &Value::Null);
                }
                _ => {}
            }
            // 状態の語彙。証明済みを表す値（`Verified`・`Proven` 等）は無い。
            assert!(
                ["Passed", "Failed", "CounterExample", "Unverified"].contains(&status),
                "{status}"
            );
            if c.get("kind").unwrap().as_str() == Some("ContractVerification") {
                // 契約を持つ項目が無いファイル（この試験の入力）は Passed にせず Unverified（NoContracts）。
                assert_eq!(status, "Unverified");
                assert!(c.get("reason").unwrap().as_str().is_some());
            }
            if status == "Unverified" {
                assert!(
                    c.get("reason").unwrap().as_str().is_some(),
                    "Unverified は理由が要る"
                );
            }
        }
    }
}

#[test]
fn check_json_diagnostic_kind_and_phase_vocabulary_is_stable() {
    // 読み手が分岐に使う `phase` の語彙（`fmt` は `sigil fmt` 側のため check では出ない）。
    let ty = write("v_ty.sigil", "  return true;", "none");
    let eff = write("v_eff.sigil", "  return n;", "of(z)");
    let (_, v) = check_json(&[&ty, &eff]);
    let kinds: Vec<(&str, &str)> = arr(&v, "diagnostics")
        .iter()
        .map(|d| {
            (
                d.get("kind").unwrap().as_str().unwrap(),
                d.get("phase").unwrap().as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(kinds, [("TypeMismatch", "check"), ("OfNotParam", "check")]);
}

#[test]
fn spec_json_failure_has_empty_stdout_and_diagnostic_on_stderr() {
    // 失敗: 標準出力は空、標準エラーに診断、終了コード 1（使い方の誤りは 2）。
    let syn = write("s_syn.sigil", "  return n", "none");
    let o = std::process::Command::new(env!("CARGO_BIN_EXE_sigil"))
        .args(["spec", "--json", "--root", &root(), &syn])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(1));
    assert!(
        o.stdout.is_empty(),
        "{}",
        String::from_utf8_lossy(&o.stdout)
    );
    assert!(!o.stderr.is_empty());
    let o = std::process::Command::new(env!("CARGO_BIN_EXE_sigil"))
        .args(["spec", "--json"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(2));
}

#[test]
fn spec_json_error_and_std_shapes() {
    // `--std --json`: `format` と `std`（各要素は spec と同じ形）。
    let o = std::process::Command::new(env!("CARGO_BIN_EXE_sigil"))
        .args(["spec", "--std", "--json"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0));
    let v = parse(&String::from_utf8_lossy(&o.stdout)).unwrap();
    shape("spec --std", &v, &[("format", T::I), ("std", T::A)]);
    assert_eq!(v.get("format").unwrap().as_i64(), Some(1));
    let std = arr(&v, "std");
    assert!(!std.is_empty());
    for s in std {
        check_spec(s);
    }
}
