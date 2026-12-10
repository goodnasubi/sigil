//! Issue #1047（ADR 0094 段 3）: 契約の結果の版への結び付け（ダイジェスト・時刻）と `Stale`。
//!
//! - 各結果（`contracts` の要素）と `sources` に、検査したソースのダイジェスト（`sha256:<16 進>`）と検査の時刻（Unix 秒）が付く。
//! - 同じ内容なら同じダイジェスト・同じ判定。内容が変われば別のダイジェストで、古い結果は `Stale` と分かる。
//! - 検査のあとでソースが変わっていたら、項目もモジュール単位の `ContractVerification` も `Stale`（検査した版のものとして出さない）。
//! - 段 2 の判定（`Passed` は `Proved` のみ等）は弱めない。

use sigil::check_status::{
    checks_for_with, contract_items, is_stale, source_digest, FileContracts, ItemStatus, Outcome,
};
use sigil::json::{parse, Value};
use sigil::prove::Options;

fn root() -> String {
    std::env::temp_dir()
        .join(format!("sigil-1047-{}", std::process::id()))
        .to_string_lossy()
        .into_owned()
}

fn module(stem: &str, body: &str) -> String {
    format!(
        "module m.{stem}\n  targets server\n  trust none\n\nfn inc(x: Int) -> Int\n  intent \"試験\"\n  requires x < 1000\n  ensures result == x + {body}\n  effects none\n{{\n  return x + 1;\n}}\n"
    )
}

fn write(stem: &str, src: &str) -> String {
    let dir = std::path::PathBuf::from(root()).join("m");
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(format!("{stem}.sigil"));
    std::fs::write(&p, src).unwrap();
    p.to_string_lossy().into_owned()
}

fn check(path: &str) -> Value {
    let o = std::process::Command::new(env!("CARGO_BIN_EXE_sigil"))
        .args(["check", "--root", &root(), "--json", path])
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&o.stdout).into_owned();
    parse(&out).unwrap_or_else(|e| panic!("{e}\n{out}"))
}

fn first(v: &Value, key: &str) -> Value {
    v.get(key).unwrap().as_array().unwrap()[0].clone()
}

fn is_digest(d: &str) -> bool {
    d.strip_prefix("sha256:")
        .is_some_and(|h| h.len() == 64 && h.chars().all(|c| c.is_ascii_hexdigit()))
}

#[test]
fn results_carry_digest_and_time() {
    let src = module("bind_a", "1");
    let p = write("bind_a", &src);
    let v = check(&p);
    let c = first(&v, "contracts");
    let d = c.get("digest").unwrap().as_str().unwrap().to_string();
    assert!(is_digest(&d), "{d}");
    // ダイジェストは検査したソースの内容そのもの。
    assert_eq!(d, source_digest(&src));
    assert!(c.get("checked_at").unwrap().as_i64().unwrap() > 1_700_000_000);
    // `sources` に、ファイルごとの同じ版が出る。
    let s = first(&v, "sources");
    assert_eq!(s.get("file").unwrap().as_str(), Some(p.as_str()));
    assert_eq!(s.get("digest").unwrap().as_str(), Some(d.as_str()));
    assert!(s.get("checked_at").unwrap().as_i64().is_some());
    // 検査の直後は Stale ではない（段 2 の判定のまま）。
    assert_eq!(c.get("status").unwrap().as_str(), Some("Passed"));
    // 既存の欄・形は変えない（format は 1）。
    assert_eq!(v.get("format").unwrap().as_i64(), Some(1));
}

#[test]
fn same_content_same_digest_and_same_result() {
    let src = module("bind_b", "1");
    let p = write("bind_b", &src);
    let (a, b) = (check(&p), check(&p));
    let (ca, cb) = (first(&a, "contracts"), first(&b, "contracts"));
    for k in ["digest", "status", "reason", "counter_example", "item"] {
        assert_eq!(ca.get(k), cb.get(k), "{k}");
    }
    assert_eq!(source_digest(&src), source_digest(&src.clone()));
}

#[test]
fn changed_content_changes_the_digest_and_the_old_result_is_stale() {
    let old_src = module("bind_c", "1");
    let p = write("bind_c", &old_src);
    let old = first(&check(&p), "contracts");
    let old_digest = old.get("digest").unwrap().as_str().unwrap().to_string();
    // 同じパスの内容を変える（証明できない契約にする）。
    let new_src = module("bind_c", "2");
    write("bind_c", &new_src);
    let new = first(&check(&p), "contracts");
    let new_digest = new.get("digest").unwrap().as_str().unwrap();
    assert_ne!(old_digest, new_digest);
    // 古い結果は、現在のソースに対して Stale。同じ内容なら Stale ではない。
    assert!(is_stale(&old_digest, &new_src));
    assert!(!is_stale(&old_digest, &old_src));
    assert!(!is_stale(new_digest, &new_src));
    // 内容が変われば判定も新しい版のもの（`result == x + 2` は反例）。
    assert_eq!(new.get("status").unwrap().as_str(), Some("CounterExample"));
}

fn items_for(src: &str) -> Vec<sigil::check_status::ContractItem> {
    let file = sigil::parser::parse(src).unwrap();
    contract_items(&file, &Options::default(), &mut |_, _| true)
}

fn module_contract(fc: &FileContracts) -> (String, Option<String>) {
    let cs = checks_for_with("f", &Outcome::Passed, Some(fc));
    let c = cs
        .iter()
        .find(|c| c.get("kind").unwrap().as_str() == Some("ContractVerification"))
        .unwrap();
    (
        c.get("status").unwrap().as_str().unwrap().to_string(),
        c.get("reason").unwrap().as_str().map(String::from),
    )
}

#[test]
fn unchanged_source_keeps_the_stage2_result() {
    let src = module("bind_d", "1");
    let fc = FileContracts::bind(items_for(&src), &src, Some(&src), Some(1_800_000_000));
    assert!(!fc.stale);
    assert_eq!(fc.items.len(), 1);
    assert_eq!(fc.items[0].status, ItemStatus::Passed);
    assert_eq!(fc.digest, source_digest(&src));
    assert_eq!(fc.checked_at, Some(1_800_000_000));
    assert_eq!(module_contract(&fc), ("Passed".to_string(), None));
}

#[test]
fn source_changed_during_the_check_makes_everything_stale() {
    let src = module("bind_e", "1");
    let changed = module("bind_e", "2");
    let fc = FileContracts::bind(items_for(&src), &src, Some(&changed), None);
    assert!(fc.stale);
    assert!(matches!(&fc.items[0].status, ItemStatus::Stale(r) if r.starts_with("Stale:")));
    // 結果は検査した版（src）のダイジェストに結び付いたまま（いまのソースのものではない）。
    assert_eq!(fc.digest, source_digest(&src));
    assert_eq!(fc.checked_at, None);
    let (st, reason) = module_contract(&fc);
    assert_eq!(st, "Stale");
    assert!(reason.unwrap().starts_with("Stale:"));
    // 読み直せなかった（消えた）場合も、変わったものとみなす。
    let gone = FileContracts::bind(items_for(&src), &src, None, None);
    assert!(gone.stale);
    assert_eq!(module_contract(&gone).0, "Stale");
    // 反例も、検査した版のものとして出さない。
    let bad = module("bind_f", "2");
    let fc = FileContracts::bind(items_for(&bad), &bad, Some(&src), None);
    assert!(matches!(fc.items[0].status, ItemStatus::Stale(_)));
}

#[test]
fn stale_applies_even_when_there_are_no_items() {
    // 項目が無くても、検査中に変わったファイルは NoContracts ではなく Stale（契約を足された可能性がある）。
    let plain = "module m.bind_g\n  targets server\n  trust none\n";
    let changed = module("bind_g", "1");
    let fc = FileContracts::bind(vec![], plain, Some(&changed), None);
    assert_eq!(module_contract(&fc).0, "Stale");
    // 変わっていなければ従来どおり NoContracts の Unverified。
    let fc = FileContracts::bind(vec![], plain, Some(plain), None);
    let (st, reason) = module_contract(&fc);
    assert_eq!(st, "Unverified");
    assert!(reason.unwrap().starts_with("NoContracts:"));
}
