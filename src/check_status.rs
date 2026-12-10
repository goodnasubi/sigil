//! `sigil check --json` の検査の種類ごとの状態（Issue #995、ADR 0085 決定 4 の H1）。
//!
//! 語彙は ADR 0043 決定 3 の `CheckKind`（`TypeCheck`・`EffectCheck`・`ContractVerification`）と
//! `CheckResult.status`（ここで使うのは `Passed`・`Failed`・`Unverified`）に揃える。
//!
//! 守る規則:
//! - 型検査・効果検査は 1 回の検査（`check_module`）の中で交互に進み、最初の誤りで止まる。したがって
//!   **ファイルが通ったときだけ** 両方を `Passed` にする。失敗したときは、誤りの種類で分かる側だけを `Failed` にし、
//!   もう一方は完了していないので `Unverified`（理由付き）にする。成功を推測で足さない。
//! - `ContractVerification`（ADR 0094 決定 2〜4）は、ファイルが通ったときだけ契約の証明器（`prove`）にかける。
//!   項目（契約を持つ関数）ごとの結果を `contracts` に出し、モジュール単位の `ContractVerification` はその集約とする。
//!   `Passed`（証明済み）は証明器が `Proved` と判定した項目だけ。`CounterExample` は評価器で再現できたものだけ。
//!   それ以外（対象外・時間切れ・示せない等）はすべて分類つき理由の `Unverified` で、「証明できなかった」を契約の誤りと読ませない。
//!   契約は実行時にも検査され続け、静的証明で省かない。
//! - 1 つの入力ファイルにつき 3 件を、`TypeCheck`・`EffectCheck`・`ContractVerification` の順に返す。
//!   型検査・効果検査の項目別の状態は持たない（最初の誤りで止まる検査では作れない。ADR 0092 決定 1）。

use crate::ast::{self, Item};
use crate::error::{ErrorKind, Phase};
use crate::exec::{Arg, Options as RunOptions, RunError, StopKind};
use crate::json::{obj, Value};
use crate::prove::{self, Reason, Verdict};

/// 入力ファイル 1 つの検査の結果。`diagnostic` は `diagnostics` 配列の添字。
#[derive(Debug, Clone)]
pub enum Outcome {
    /// 検査が最後まで通った。
    Passed,
    /// 誤りで止まった。
    Failed { kind: ErrorKind, diagnostic: usize },
    /// ファイルを読めなかった。
    Unread { diagnostic: usize },
}

/// ファイルが通らなかったとき、契約検証を `Unverified` にする理由。
pub const CONTRACT_NOT_CHECKED: &str =
    "型検査・効果検査が完了していないため、契約を証明器にかけていない。契約は実行時に検査される（ADR 0043 決定 3）";

/// 反例の文字列の長さの上限（バイト。ADR 0094 決定 4。超えたら切り捨てず `Unverified`）。
const COUNTER_EXAMPLE_MAX: usize = 256;

/// 契約を持つ項目 1 つの結果（`contracts` の要素。ADR 0094 決定 3）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractItem {
    /// 項目名（関数名。`impl` の関数は `型.関数`）。
    pub item: String,
    pub status: ItemStatus,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ItemStatus {
    /// 証明器が `Proved` と判定した（決定 2 の 5 条件）。
    Passed,
    /// 評価器で再現できた反例（`引数名=値, ...`）。
    CounterExample(String),
    /// 分類つき理由（`分類: 説明`）。
    Unverified(String),
}

impl ItemStatus {
    fn name(&self) -> &'static str {
        match self {
            ItemStatus::Passed => "Passed",
            ItemStatus::CounterExample(_) => "CounterExample",
            ItemStatus::Unverified(_) => "Unverified",
        }
    }

    /// `Unverified` の理由の分類（`:` の前）。
    fn category(&self) -> Option<&str> {
        match self {
            ItemStatus::Unverified(r) => Some(r.split(':').next().unwrap_or(r)),
            _ => None,
        }
    }
}

fn reason_text(r: &Reason) -> String {
    match r {
        Reason::NoContracts => "NoContracts: 証明する ensures が無い".into(),
        Reason::OutOfScope(d) => format!("OutOfScope: 証明器の対象外（{d}）"),
        Reason::Timeout => "Timeout: 証明の時間の上限に達した".into(),
        Reason::ResourceLimit => "ResourceLimit: 探索の歩数・式の大きさの上限に達した".into(),
        Reason::Incomplete => "Incomplete: 証明も反証もできなかった".into(),
        Reason::MayOverflow => "MayOverflow: Int の桁あふれが起きないことを示せなかった".into(),
        Reason::VacuousRequires => "VacuousRequires: requires が充足不能で、証明が空になる".into(),
        Reason::ProverError(d) => format!("ProverError: 証明器の内部の不整合（{d}）"),
    }
}

fn fmt_inputs(inputs: &[(String, prove::Value)]) -> String {
    inputs
        .iter()
        .map(|(k, v)| match v {
            prove::Value::Int(i) => format!("{k}={i}"),
            prove::Value::Bool(b) => format!("{k}={b}"),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// 証明核が見つけた反例を、評価器（`sigil run` と同じ実行系）で再現できるか（ADR 0094 決定 4）。
/// 再現 = 関数 `name` が、その入力で `ensures` 違反の異常停止をすること。
pub fn reproduces_in_project(
    root: &std::path::Path,
    entry: &std::path::Path,
    name: &str,
    inputs: &[(String, prove::Value)],
) -> bool {
    let args: Vec<Arg> = inputs
        .iter()
        .map(|(_, v)| match v {
            prove::Value::Int(i) => Arg::Int(*i),
            prove::Value::Bool(b) => Arg::Bool(*b),
        })
        .collect();
    match crate::ir_eval::run_project_with(root, entry, name, &args, &RunOptions::default()) {
        Err(f) => match f.error {
            RunError::Stop(s) => {
                s.kind == StopKind::EnsuresViolated && s.during.is_none() && s.func == name
            }
            _ => false,
        },
        Ok(_) => false,
    }
}

fn has_contract(f: &ast::FnDecl) -> bool {
    f.requires.is_some() || f.ensures.is_some()
}

fn impl_type_name(t: &ast::Type) -> String {
    match t {
        ast::Type::Path { path, .. } => path.join("."),
        _ => "_".into(),
    }
}

/// 反例の再現の問い合わせ（関数名・反例の入力 → 評価器で再現できたか）。
pub type Reproduce<'a> = dyn FnMut(&str, &[(String, prove::Value)]) -> bool + 'a;

/// ファイルの契約を持つ項目（関数）ごとの結果。`reproduce(関数名, 反例の入力)` は評価器での再現の可否。
/// 契約を持つ項目が無ければ空。
pub fn contract_items(
    file: &ast::File,
    opts: &prove::Options,
    reproduce: &mut Reproduce<'_>,
) -> Vec<ContractItem> {
    let mut out = Vec::new();
    for it in &file.items {
        match it {
            Item::Fn(f) if has_contract(f) => {
                let status = match prove::prove_fn(file, &f.name, opts) {
                    Verdict::Proved => ItemStatus::Passed,
                    Verdict::Unverified(r) => ItemStatus::Unverified(reason_text(&r)),
                    Verdict::CounterExample(inputs) => {
                        let text = fmt_inputs(&inputs);
                        if !reproduce(&f.name, &inputs) {
                            ItemStatus::Unverified(
                                "UnreproducedCandidate: 証明器の反例の候補を評価器で再現できなかった".into(),
                            )
                        } else if text.len() > COUNTER_EXAMPLE_MAX {
                            ItemStatus::Unverified(
                                "CounterExampleTooLarge: 反例が長すぎて出せない".into(),
                            )
                        } else {
                            ItemStatus::CounterExample(text)
                        }
                    }
                };
                out.push(ContractItem {
                    item: f.name.clone(),
                    status,
                });
            }
            Item::Impl(d) => impl_items(&mut out, &impl_type_name(&d.ty), &d.fns),
            Item::ImplFor(d) => impl_items(&mut out, &impl_type_name(&d.ty), &d.fns),
            _ => {}
        }
    }
    out
}

fn impl_items(out: &mut Vec<ContractItem>, ty: &str, fns: &[ast::FnDecl]) {
    for f in fns.iter().filter(|f| has_contract(f)) {
        out.push(ContractItem {
            item: format!("{ty}.{}", f.name),
            status: ItemStatus::Unverified(
                "OutOfScope: 証明器の対象外（impl の関数は段 2 の対象外）".into(),
            ),
        });
    }
}

/// 項目別の結果から、モジュール単位の `ContractVerification` の `(status, reason)`（ADR 0094 決定 3 の集約）。
fn aggregate(items: &[ContractItem]) -> (&'static str, Option<String>) {
    if items.is_empty() {
        return (
            "Unverified",
            Some("NoContracts: 契約（requires・ensures）を持つ項目が無い".into()),
        );
    }
    let count = |n: &str| items.iter().filter(|i| i.status.name() == n).count();
    let (p, c, u) = (
        count("Passed"),
        count("CounterExample"),
        count("Unverified"),
    );
    if p == items.len() {
        return ("Passed", None);
    }
    let mut cats: Vec<(&str, usize)> = Vec::new();
    for cat in items.iter().filter_map(|i| i.status.category()) {
        match cats.iter_mut().find(|(k, _)| *k == cat) {
            Some((_, n)) => *n += 1,
            None => cats.push((cat, 1)),
        }
    }
    cats.sort();
    let mut reason = format!(
        "契約を持つ項目 {} 件: Passed {p}・CounterExample {c}・Unverified {u}",
        items.len()
    );
    if !cats.is_empty() {
        let v: Vec<String> = cats.iter().map(|(k, n)| format!("{k} {n}")).collect();
        reason.push_str(&format!("（未検証の内訳: {}）", v.join("・")));
    }
    (
        if c > 0 {
            "CounterExample"
        } else {
            "Unverified"
        },
        Some(reason),
    )
}

/// `contracts` の要素。
pub fn contract_entries(file: &str, items: &[ContractItem]) -> Vec<Value> {
    items
        .iter()
        .map(|i| {
            let (reason, ce) = match &i.status {
                ItemStatus::Passed => (Value::Null, Value::Null),
                ItemStatus::CounterExample(t) => (Value::Null, t.as_str().into()),
                ItemStatus::Unverified(r) => (r.as_str().into(), Value::Null),
            };
            obj(vec![
                ("file", file.into()),
                ("item", i.item.as_str().into()),
                ("status", i.status.name().into()),
                ("reason", reason),
                ("counter_example", ce),
            ])
        })
        .collect()
}

/// 効果の検査で見つかる誤りか（型検査の誤りと分ける）。`Phase::Check` の誤りのうち、ここに挙げた効果の節・効果の宣言の誤りだけを
/// `EffectCheck` の失敗とし、それ以外は `TypeCheck` の失敗とする。**効果に関わる `ErrorKind` を足したときは、ここへ足す**
/// （足し忘れると型検査の失敗に倒れる。`tests/check_status_995.rs` の効果の失敗の試験で押さえる）。
fn is_effect_error(kind: &ErrorKind) -> bool {
    use ErrorKind::*;
    matches!(
        kind,
        UnknownEffect
            | EffectMissing
            | EffectExtra
            | EffectTarget
            | RefinementEffect
            | FnEffectExceeds
            | GlobalMutSuspend
            | OfNotParam
    )
}

fn entry(
    file: &str,
    kind: &str,
    status: &str,
    reason: Option<&str>,
    diagnostic: Option<usize>,
) -> Value {
    obj(vec![
        ("file", file.into()),
        ("kind", kind.into()),
        ("status", status.into()),
        ("reason", reason.map_or(Value::Null, Into::into)),
        (
            "diagnostic",
            diagnostic.map_or(Value::Null, |i| Value::Int(i as i64)),
        ),
    ])
}

/// 入力ファイル 1 つ分の 3 件（`TypeCheck`・`EffectCheck`・`ContractVerification`）。
/// 契約の項目別の結果は無い（ファイルが通らなかった、または証明器にかけていない）ものとして作る。
pub fn checks_for(file: &str, outcome: &Outcome) -> Vec<Value> {
    checks_for_with(file, outcome, &[])
}

/// `checks_for` に、ファイルが通ったときの契約の項目別の結果 `items` を足したもの。
pub fn checks_for_with(file: &str, outcome: &Outcome, items: &[ContractItem]) -> Vec<Value> {
    let (ty, eff) = match outcome {
        Outcome::Passed => (
            entry(file, "TypeCheck", "Passed", None, None),
            entry(file, "EffectCheck", "Passed", None, None),
        ),
        Outcome::Unread { diagnostic } => {
            let r = "ファイルを読めなかったため、検査していない";
            (
                entry(file, "TypeCheck", "Unverified", Some(r), Some(*diagnostic)),
                entry(
                    file,
                    "EffectCheck",
                    "Unverified",
                    Some(r),
                    Some(*diagnostic),
                ),
            )
        }
        Outcome::Failed { kind, diagnostic } => match kind.phase() {
            Phase::Check if is_effect_error(kind) => (
                entry(
                    file,
                    "TypeCheck",
                    "Unverified",
                    Some(
                        "最初の誤りで検査が止まったため、型検査は完了していない（効果検査で失敗）",
                    ),
                    Some(*diagnostic),
                ),
                entry(file, "EffectCheck", "Failed", None, Some(*diagnostic)),
            ),
            Phase::Check => (
                entry(file, "TypeCheck", "Failed", None, Some(*diagnostic)),
                entry(
                    file,
                    "EffectCheck",
                    "Unverified",
                    Some(
                        "最初の誤りで検査が止まったため、効果検査は完了していない（型検査で失敗）",
                    ),
                    Some(*diagnostic),
                ),
            ),
            // 字句・構文（整形の誤りはここに来ない）。型・効果の検査には進んでいない。
            _ => {
                let r = "字句・構文の検査で失敗したため、検査していない";
                (
                    entry(file, "TypeCheck", "Unverified", Some(r), Some(*diagnostic)),
                    entry(
                        file,
                        "EffectCheck",
                        "Unverified",
                        Some(r),
                        Some(*diagnostic),
                    ),
                )
            }
        },
    };
    let contract = match outcome {
        Outcome::Passed => {
            let (status, reason) = aggregate(items);
            entry(
                file,
                "ContractVerification",
                status,
                reason.as_deref(),
                None,
            )
        }
        _ => entry(
            file,
            "ContractVerification",
            "Unverified",
            Some(CONTRACT_NOT_CHECKED),
            None,
        ),
    };
    vec![ty, eff, contract]
}
