//! `sigil check --json` の検査の種類ごとの状態（Issue #995、ADR 0085 決定 4 の H1）。
//!
//! 語彙は ADR 0043 決定 3 の `CheckKind`（`TypeCheck`・`EffectCheck`・`ContractVerification`）と
//! `CheckResult.status`（ここで使うのは `Passed`・`Failed`・`Unverified`）に揃える。
//!
//! 守る規則:
//! - 型検査・効果検査は 1 回の検査（`check_module`）の中で交互に進み、最初の誤りで止まる。したがって
//!   **ファイルが通ったときだけ** 両方を `Passed` にする。失敗したときは、誤りの種類で分かる側だけを `Failed` にし、
//!   もう一方は完了していないので `Unverified`（理由付き）にする。成功を推測で足さない。
//! - `ContractVerification` は、静的証明器が無い間は常に `Unverified`（理由付き）。証明済みを表す値は作らない。
//!   契約（`requires`／`ensures`）は実行時に検査される。型検査の成功を契約の証明と混同しない。
//! - 1 つの入力ファイルにつき 3 件を、`TypeCheck`・`EffectCheck`・`ContractVerification` の順に返す。
//!   項目（関数）単位の状態は、最初の誤りで止まる検査では作れないため、今は持たない。

use crate::error::{ErrorKind, Phase};
use crate::json::{obj, Value};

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

/// 契約検証が `Unverified` である理由（常に同じ）。
pub const CONTRACT_REASON: &str =
    "契約（requires・ensures）の静的証明器が無いため未検証。契約は実行時に検査される（ADR 0043 決定 3）";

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
pub fn checks_for(file: &str, outcome: &Outcome) -> Vec<Value> {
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
    vec![
        ty,
        eff,
        entry(
            file,
            "ContractVerification",
            "Unverified",
            Some(CONTRACT_REASON),
            None,
        ),
    ]
}
