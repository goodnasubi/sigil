//! Issue #1044（ADR 0094 段 2）: `sigil check --json` と `check_status` の、契約の項目別の結果（`contracts`）と
//! モジュール単位の `ContractVerification`（集約）。
//!
//! 守ること:
//! - `Passed`（証明済み）は証明器が `Proved` と判定した項目だけ。決定 2 の条件を欠く例（対象外・桁あふれ・時間切れ・
//!   資源上限・空の前提・`ensures` なし・再現できない反例）は全部 `Unverified`（分類つき理由）。
//! - `CounterExample` は評価器で再現できたものだけ。
//! - 集約: 全項目 `Passed` なら `Passed`、反例が 1 件でもあれば `CounterExample`、それ以外は `Unverified`。
//!   契約を持つ項目が無いモジュールは `Passed` にせず `Unverified`（`NoContracts`）。
//! - `format` は 1 のまま（欄の追加）。

use sigil::check_status::{contract_items, ItemStatus};
use sigil::json::{parse, Value};
use sigil::prove::Options;
use std::time::Duration;

fn root() -> String {
    std::env::temp_dir()
        .join(format!("sigil-1044-{}", std::process::id()))
        .to_string_lossy()
        .into_owned()
}

fn func(name: &str, params: &str, requires: &str, ensures: &str, body: &str) -> String {
    format!(
        "fn {name}({params}) -> Int\n  intent \"試験\"\n  requires {requires}\n  ensures {ensures}\n  effects none\n{{\n{body}\n}}\n\n"
    )
}

/// モジュール `m.<stem>` のファイルを書き、そのパスを返す。
fn write(stem: &str, fns: &str) -> String {
    let dir = std::path::PathBuf::from(root()).join("m");
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(format!("{stem}.sigil"));
    let src = format!("module m.{stem}\n  targets server\n  trust none\n\n{fns}");
    std::fs::write(&p, src).unwrap();
    p.to_string_lossy().into_owned()
}

fn check(path: &str) -> (i32, Value) {
    let o = std::process::Command::new(env!("CARGO_BIN_EXE_sigil"))
        .args(["check", "--root", &root(), "--json", path])
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&o.stdout).into_owned();
    (
        o.status.code().unwrap_or(-1),
        parse(&out).unwrap_or_else(|e| panic!("{e}\n{out}")),
    )
}

fn s(v: &Value, k: &str) -> Option<String> {
    v.get(k).unwrap().as_str().map(String::from)
}

/// `(item, status, reason, counter_example)`。
fn contracts(v: &Value) -> Vec<(String, String, Option<String>, Option<String>)> {
    v.get("contracts")
        .expect("contracts の欄がある")
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            (
                s(c, "item").unwrap(),
                s(c, "status").unwrap(),
                s(c, "reason"),
                s(c, "counter_example"),
            )
        })
        .collect()
}

/// モジュール単位の `ContractVerification`: `(status, reason)`。
fn module_contract(v: &Value) -> (String, Option<String>) {
    let c = v
        .get("checks")
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .find(|c| s(c, "kind").as_deref() == Some("ContractVerification"))
        .unwrap();
    (s(c, "status").unwrap(), s(c, "reason"))
}

const INC: fn() -> String = || {
    func(
        "inc",
        "x: Int",
        "x < 1000",
        "result == x + 1",
        "  return x + 1;",
    )
};
const BAD: fn() -> String = || func("bad", "x: Int", "x < 1000", "result > x", "  return x - 1;");
const HALF: fn() -> String = || func("half", "x: Int", "x >= 0", "result >= 0", "  return x / 2;");
const PLAIN: fn() -> String = || func("plain", "x: Int", "none", "none", "  return x;");

#[test]
fn items_report_proved_counterexample_and_unverified_separately() {
    let p = write("items", &format!("{}{}{}{}", INC(), BAD(), HALF(), PLAIN()));
    let (code, v) = check(&p);
    assert_eq!(code, 0);
    // 欄の追加なので `format` は 1 のまま。
    assert_eq!(v.get("format").unwrap().as_i64(), Some(1));
    let cs = contracts(&v);
    // 契約を持たない関数（requires none・ensures none）は項目に出ない。
    let items: Vec<&str> = cs.iter().map(|c| c.0.as_str()).collect();
    assert_eq!(items, ["inc", "bad", "half"]);
    assert_eq!(cs[0].1, "Passed");
    assert_eq!((cs[0].2.clone(), cs[0].3.clone()), (None, None));
    // 反例は評価器で再現できたものだけ。`requires` を満たし、`ensures` が偽になる入力。
    assert_eq!(cs[1].1, "CounterExample");
    assert!(cs[1].3.as_deref().unwrap().starts_with("x="), "{:?}", cs[1]);
    assert_eq!(cs[1].2, None);
    // 対象外は Unverified。契約の誤りとは読ませない（理由は分類つき）。
    assert_eq!(cs[2].1, "Unverified");
    assert!(cs[2].2.as_deref().unwrap().starts_with("OutOfScope:"));
    assert_eq!(cs[2].3, None);
    // 集約: 反例が 1 件でもあれば CounterExample。理由は件数の内訳。
    let (st, reason) = module_contract(&v);
    assert_eq!(st, "CounterExample");
    let reason = reason.unwrap();
    assert!(
        reason.contains("3 件") && reason.contains("OutOfScope 1"),
        "{reason}"
    );
}

#[test]
fn aggregate_all_passed_is_passed() {
    let p = write("allpass", &INC());
    let (_, v) = check(&p);
    assert_eq!(contracts(&v).len(), 1);
    assert_eq!(module_contract(&v), ("Passed".to_string(), None));
}

#[test]
fn aggregate_unverified_only_is_unverified_with_breakdown() {
    let p = write("unv", &format!("{}{}", INC(), HALF()));
    let (_, v) = check(&p);
    let (st, reason) = module_contract(&v);
    assert_eq!(st, "Unverified");
    let reason = reason.unwrap();
    assert!(
        reason.contains("Passed 1") && reason.contains("OutOfScope 1"),
        "{reason}"
    );
}

#[test]
fn module_without_contracts_is_not_passed() {
    let p = write("nocontract", &PLAIN());
    let (code, v) = check(&p);
    assert_eq!(code, 0);
    assert!(contracts(&v).is_empty());
    let (st, reason) = module_contract(&v);
    assert_eq!(st, "Unverified");
    assert!(reason.unwrap().starts_with("NoContracts:"));
}

#[test]
fn failing_file_is_not_sent_to_the_prover() {
    // 型検査で落ちるファイル: 契約の項目は出さず、ContractVerification は Unverified。
    let p = write(
        "badtype",
        &func("f", "x: Int", "x > 0", "result > 0", "  return true;"),
    );
    let (code, v) = check(&p);
    assert_eq!(code, 1);
    assert!(contracts(&v).is_empty());
    let (st, reason) = module_contract(&v);
    assert_eq!(st, "Unverified");
    assert!(reason.is_some());
}

#[test]
fn existing_check_entries_keep_their_shape() {
    // 型検査・効果検査の項目別の状態は持たない（ADR 0092 決定 1）。checks は 3 件のまま、欄も増えない。
    let p = write("shape", &INC());
    let (_, v) = check(&p);
    let cs = v.get("checks").unwrap().as_array().unwrap();
    assert_eq!(cs.len(), 3);
    for c in cs {
        let Value::Obj(fields) = c else {
            panic!("checks の要素はオブジェクト")
        };
        let keys: Vec<&str> = fields.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(keys, ["file", "kind", "status", "reason", "diagnostic"]);
    }
}

// ---- 決定 2 の条件を欠く例（API。負例は全部 Unverified） ----

fn items_of(fns: &str, opts: &Options, reproduce: bool) -> Vec<(String, ItemStatus)> {
    let src = format!("module m.neg\n  targets server\n  trust none\n\n{fns}");
    let file = sigil::parser::parse(&src).unwrap();
    contract_items(&file, opts, &mut |_, _| reproduce)
        .into_iter()
        .map(|i| (i.item, i.status))
        .collect()
}

fn only_unverified(fns: &str, opts: &Options, reproduce: bool, category: &str) {
    let items = items_of(fns, opts, reproduce);
    assert!(!items.is_empty());
    for (name, st) in items {
        match st {
            ItemStatus::Unverified(r) => {
                assert!(r.starts_with(&format!("{category}:")), "{name}: {r}")
            }
            other => panic!("{name}: Unverified のはずが {other:?}"),
        }
    }
}

#[test]
fn negative_examples_of_the_five_conditions_are_all_unverified() {
    let d = Options::default();
    // 条件 2（部分集合の内）: ループ・old・再帰・除算・効果。
    let looped = func(
        "count",
        "n: Int",
        "n >= 0",
        "result == n",
        "  let mut i = 0;\n  while i < n {\n    i = i + 1;\n  }\n  return i;",
    );
    only_unverified(&looped, &d, true, "OutOfScope");
    let old = func("o", "x: Int", "none", "result == old(x)", "  return x;");
    only_unverified(&old, &d, true, "OutOfScope");
    let rec = func(
        "fact",
        "n: Int",
        "n >= 0 && n < 10",
        "result >= 1",
        "  if n == 0 {\n    return 1;\n  }\n  return fact(n - 1);",
    );
    only_unverified(&rec, &d, true, "OutOfScope");
    only_unverified(&HALF(), &d, true, "OutOfScope");
    // 条件 3（桁あふれの不在）: 示せない。
    let ovf = func(
        "add1",
        "x: Int",
        "none",
        "result == x + 1",
        "  return x + 1;",
    );
    only_unverified(&ovf, &d, true, "MayOverflow");
    // 条件 4（探索の上限）: 壁時計は Timeout、歩数は ResourceLimit。
    let zero = Options {
        timeout: Duration::ZERO,
        ..Options::default()
    };
    only_unverified(&INC(), &zero, true, "Timeout");
    let tiny = Options {
        max_steps: 0,
        ..Options::default()
    };
    only_unverified(&INC(), &tiny, true, "ResourceLimit");
    // 条件 1（requires の下で閉じる）: 空の前提は Passed にしない。
    let vac = func(
        "v",
        "x: Int",
        "x > 5 && x < 3",
        "result == 42",
        "  return x;",
    );
    only_unverified(&vac, &d, true, "VacuousRequires");
    // 証明する ensures が無い（requires だけ）。
    let req_only = func("r", "x: Int", "x > 0", "none", "  return x;");
    only_unverified(&req_only, &d, true, "NoContracts");
}

#[test]
fn counterexample_requires_reproduction_and_a_bounded_size() {
    let d = Options::default();
    // 評価器で再現できない候補は CounterExample にしない。
    only_unverified(&BAD(), &d, false, "UnreproducedCandidate");
    let items = items_of(&BAD(), &d, true);
    assert!(
        matches!(&items[0].1, ItemStatus::CounterExample(t) if t == "x=0"),
        "{items:?}"
    );
    // 長すぎる反例は切り捨てず Unverified。
    let names: Vec<String> = (0..12)
        .map(|i| format!("param_with_a_rather_long_name_{i:02}"))
        .collect();
    let params = names
        .iter()
        .map(|n| format!("{n}: Int"))
        .collect::<Vec<_>>()
        .join(", ");
    let big = func(
        "big",
        &params,
        "none",
        &format!("result > {}", names[0]),
        &format!("  return {} - 1;", names[0]),
    );
    only_unverified(&big, &d, true, "CounterExampleTooLarge");
}

#[test]
fn impl_functions_with_contracts_are_listed_as_out_of_scope() {
    let src = "module m.impls\n  targets server\n  trust none\n\ntrait Shape {\n  fn area(self: &Self) -> Int\n    intent \"面積\"\n    requires none\n    ensures result >= 0\n    effects none;\n}\n\nstruct Sq {\n  side: Int,\n}\n\nimpl Shape for Sq {\n  fn area(self: &Sq) -> Int\n    intent \"面積\"\n    requires none\n    ensures result >= 0\n    effects none\n  {\n    return 0;\n  }\n}\n";
    let file = sigil::parser::parse(src).unwrap();
    let items = contract_items(&file, &Options::default(), &mut |_, _| true);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].item, "Sq.area");
    assert!(matches!(&items[0].status, ItemStatus::Unverified(r) if r.starts_with("OutOfScope:")));
}
