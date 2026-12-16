//! 診断から関連レシピ識別子への対応表（生成物。U2-2、Issue #1264）。
//!
//! **手で直さない。** `python3 scripts/recipes.py sync` が `docs/recipes/*/recipe.json` の `mistakes`（診断コード・`kind`・
//! 効果の絞り込み）から作る。古くなる・識別子が登録簿（`docs/recipes/ids.json`）で `active` でなくなると、
//! `python3 scripts/recipes.py check`（試験 `tests/diagnostic_recipes_1264.rs`）が落ちる。対応の決め方は ADR 0019 の追記（U2-2）。

/// 対応 1 件: 診断コードと `kind` が一致し、`effects` が空か、診断の書き漏れた効果（`missingEffects`）に当たるとき、
/// その診断に `recipe` を結ぶ。
pub struct Link {
    pub code: &'static str,
    pub kind: &'static str,
    pub recipe: &'static str,
    /// 空なら絞らない。あれば、`missingEffects` の原子のどれかが一致する（原子がこの名前そのもの、または `名前.` で始まる）とき。
    pub effects: &'static [&'static str],
}

pub const LINKS: &[Link] = &[
    Link {
        code: "E1008",
        kind: "FutureReservedWord",
        recipe: "recipe.stdin-sum",
        effects: &[],
    },
    Link {
        code: "E3028",
        kind: "TypeMismatch",
        recipe: "recipe.file-trim-lines",
        effects: &[],
    },
    Link {
        code: "E3029",
        kind: "OperandTypes",
        recipe: "recipe.join-text",
        effects: &[],
    },
    Link {
        code: "E3034",
        kind: "NoSuchMember",
        recipe: "recipe.join-text",
        effects: &[],
    },
    Link {
        code: "E3034",
        kind: "NoSuchMember",
        recipe: "recipe.stdin-sum",
        effects: &[],
    },
    Link {
        code: "E3051",
        kind: "TempBorrow",
        recipe: "recipe.file-trim-lines",
        effects: &[],
    },
    Link {
        code: "E3080",
        kind: "UnknownEffect",
        recipe: "recipe.env-args",
        effects: &[],
    },
    Link {
        code: "E3082",
        kind: "EffectMissing",
        recipe: "recipe.env-args",
        effects: &["env"],
    },
    Link {
        code: "E3082",
        kind: "EffectMissing",
        recipe: "recipe.file-trim-lines",
        effects: &["fs"],
    },
    Link {
        code: "E3082",
        kind: "EffectMissing",
        recipe: "recipe.stdin-sum",
        effects: &["console"],
    },
    Link {
        code: "E3085",
        kind: "PatternMismatch",
        recipe: "recipe.config-port",
        effects: &[],
    },
];

/// 診断に結ぶレシピ識別子（識別子の昇順・重複なし）。対応が無ければ空。推測で識別子を出さない。
pub fn recipes_for(code: &str, kind: &str, missing_effects: &[String]) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = LINKS
        .iter()
        .filter(|l| l.code == code && l.kind == kind)
        .filter(|l| {
            l.effects.is_empty()
                || missing_effects.iter().any(|a| {
                    l.effects
                        .iter()
                        .any(|e| a == e || a.strip_prefix(e).is_some_and(|r| r.starts_with('.')))
                })
        })
        .map(|l| l.recipe)
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}
