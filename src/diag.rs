//! 診断の付加情報（改善ロードマップ U1-2、Issue #1254）。
//!
//! `sigil check --json` の診断に、機械が次の修正を決められる欄を足す。方針は ADR 0019 の追記
//! 「診断の機械向けの欄（U1-2）」。`Error` に任意の `Detail` を持たせ、欄は `to_json_in` が出す。
//! 検査そのものは変えない（どの診断も、これまでと同じ入力で同じ `kind` と主の位置で拒否される）。

use crate::error::{Error, ErrorKind, Span};
use crate::json::{obj, Value};

/// 読めないファイルの診断（`kind` が `ReadError`。`ErrorKind` の変種ではない）の安定コード。
pub const READ_ERROR_CODE: &str = "E0001";

/// 見比べる位置（二重宣言の一つ目など）。`file` は診断と同じファイル。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Related {
    pub span: Span,
    pub message: String,
}

/// 診断の付加情報。ある診断だけが持つ（持たない欄は JSON で `null`・空の配列）。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Detail {
    pub related: Vec<Related>,
    pub expected: Option<String>,
    pub actual: Option<String>,
    pub missing_effects: Vec<String>,
    pub extra_effects: Vec<String>,
}

impl Error {
    fn detail_mut(&mut self) -> &mut Detail {
        self.detail.get_or_insert_with(Default::default)
    }

    /// 見比べる位置を足す（行が 0 のものは足さない）。
    pub fn with_related(mut self, span: Span, message: impl Into<String>) -> Self {
        if span.line > 0 {
            self.detail_mut().related.push(Related {
                span,
                message: message.into(),
            });
        }
        self
    }

    /// 期待したものと実際に書かれたものを足す。
    pub fn with_expected_actual(
        mut self,
        expected: impl Into<String>,
        actual: impl Into<String>,
    ) -> Self {
        let d = self.detail_mut();
        d.expected = Some(expected.into());
        d.actual = Some(actual.into());
        self
    }

    /// 効果の差分（書き漏れた効果・余分に書いた効果）を足す。
    pub fn with_effect_diff(mut self, missing: Vec<String>, extra: Vec<String>) -> Self {
        let d = self.detail_mut();
        d.missing_effects = missing;
        d.extra_effects = extra;
        self
    }

    /// 安定した診断コード（`kind` とは別。版をまたいで変わらない。ADR 0019 の追記）。
    pub fn code(&self) -> &'static str {
        code(&self.kind)
    }

    /// 機械向けの診断。`src` はこの診断のファイルの本文で、あれば範囲の終端を出す（無ければ `null`）。
    pub fn to_json_in(&self, file: &str, src: Option<&str>) -> Value {
        let mut base = match self.to_json(file) {
            Value::Obj(m) => m,
            v => return v,
        };
        let end = src.and_then(|s| token_end(s, self.span));
        let none = Detail::default();
        let d = self.detail.as_deref().unwrap_or(&none);
        let strs = |xs: &[String]| Value::Arr(xs.iter().map(|x| x.as_str().into()).collect());
        let opt = |x: &Option<String>| x.as_deref().map_or(Value::Null, Into::into);
        let related = d
            .related
            .iter()
            .map(|r| {
                obj(vec![
                    ("file", file.into()),
                    ("line", r.span.line.into()),
                    ("col", r.span.col.into()),
                    ("message", r.message.as_str().into()),
                ])
            })
            .collect::<Vec<_>>();
        base.extend(vec![
            ("code".to_string(), self.code().into()),
            (
                "endLine".to_string(),
                end.map_or(Value::Null, |e| e.line.into()),
            ),
            (
                "endCol".to_string(),
                end.map_or(Value::Null, |e| e.col.into()),
            ),
            ("related".to_string(), Value::Arr(related)),
            ("expected".to_string(), opt(&d.expected)),
            ("actual".to_string(), opt(&d.actual)),
            ("missingEffects".to_string(), strs(&d.missing_effects)),
            ("extraEffects".to_string(), strs(&d.extra_effects)),
        ]);
        Value::Obj(base)
    }
}

/// 位置にある字句の終わり（その字句の次の位置。半開区間 `[位置, 終端)`）。位置が本文の外なら `None`。
/// 字句は、名前・数・文字列リテラル（閉じる `"` まで）・記号 1 文字。
pub fn token_end(src: &str, at: Span) -> Option<Span> {
    if at.line == 0 || at.col == 0 {
        return None;
    }
    let line = src.split('\n').nth(at.line as usize - 1)?;
    let cs: Vec<char> = line.chars().collect();
    let start = at.col as usize - 1;
    let c = *cs.get(start)?;
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let len = if word(c) {
        cs[start..].iter().take_while(|c| word(**c)).count()
    } else if c == '"' {
        let mut i = start + 1;
        while i < cs.len() {
            match cs[i] {
                '\\' => i += 2,
                '"' => {
                    i += 1;
                    break;
                }
                _ => i += 1,
            }
        }
        i.min(cs.len()) - start
    } else {
        1
    };
    Some(Span {
        line: at.line,
        col: (start + len) as u32 + 1,
    })
}

/// 安定した診断コード。`ErrorKind` の変種ごとに 1 つ（網羅の match。変種を足すとここで漏れがコンパイルエラーになる）。
/// 形は `E` + 段（1 字句・2 構文・3 検査・4 整形）+ 3 桁の通し番号。一度決めたコードは変えず、再利用しない。
/// 一覧は docs/diagnostic-codes.md。
pub fn code(kind: &ErrorKind) -> &'static str {
    use ErrorKind::*;
    match kind {
        Bom => "E1001",
        CarriageReturn => "E1002",
        Tab => "E1003",
        NonAsciiOutsideLiteral => "E1004",
        BlockComment => "E1005",
        UnexpectedChar => "E1006",
        UnderscoreName => "E1007",
        FutureReservedWord => "E1008",
        CharLiteral => "E1009",
        UnterminatedString => "E1010",
        NewlineInString => "E1011",
        BadEscape => "E1012",
        LeadingZero => "E1013",
        BadNumber => "E1014",
        CompoundAssign => "E1015",
        RangeOperator => "E1016",
        PathSeparator => "E1017",
        Unexpected => "E2001",
        ReservedWordAsName => "E2002",
        BadNameForm => "E2003",
        ReservedNameDefined => "E2004",
        ModuleMissing => "E2005",
        ModuleDuplicate => "E2006",
        UseMisplaced => "E2007",
        UseForm => "E2008",
        UseDuplicate => "E2009",
        UseUnsorted => "E2010",
        PubTarget => "E2011",
        PubGlobal => "E2012",
        ModuleClauseMissing => "E2013",
        ModuleClauseOrder => "E2014",
        UnknownTarget => "E2015",
        TargetsDuplicate => "E2016",
        TargetsUnsorted => "E2017",
        MissingClause => "E2018",
        ClauseOrder => "E2019",
        EmptyIntent => "E2020",
        EmptyPremise => "E2021",
        EmptyUnchecked => "E2022",
        ComparisonChain => "E2023",
        MixedAndOr => "E2024",
        RefOfRef => "E2025",
        ExprStmtNotCall => "E2026",
        InvalidAssignTarget => "E2027",
        StandaloneBlock => "E2028",
        OldOutsideEnsures => "E2029",
        ResultOutsideEnsures => "E2030",
        SelfOutsideRefinement => "E2031",
        SelfOutsideTrait => "E2032",
        ValueMatchArmBlock => "E2033",
        StmtMatchArmNotBlock => "E2034",
        StmtMatchArmComma => "E2035",
        EmptyEnum => "E2036",
        EmptyMatch => "E2037",
        EmptyStructLiteral => "E2038",
        TypeAliasWithoutWhere => "E2039",
        BadTuple => "E2040",
        NotInP0 => "E2041",
        TooDeep => "E2042",
        OfInFnType => "E2043",
        Unsupported => "E3001",
        UnknownName => "E3002",
        UnknownType => "E3003",
        OsItemInCore => "E3004",
        UncheckedOutsideTrustBase => "E3005",
        TrustBaseNotAllowed => "E3006",
        ReservedModuleName => "E3007",
        RawOutsideUnchecked => "E3008",
        GlobalOutsideTrustBase => "E3009",
        GlobalMutOutsideUnchecked => "E3010",
        GlobalNotCopyable => "E3011",
        GlobalInitNotConst => "E3012",
        GlobalMutSuspend => "E3013",
        PropertiesOutsideTrustBase => "E3014",
        ModulePathMismatch => "E3015",
        ModulePathCase => "E3016",
        UnresolvedUse => "E3017",
        PrivateImport => "E3018",
        UseConflict => "E3019",
        UnusedUse => "E3020",
        ModuleCycle => "E3021",
        ModuleLimit => "E3022",
        TargetMismatch => "E3023",
        PrivateInPublic => "E3024",
        PrivateConstruction => "E3025",
        PrivateField => "E3026",
        DuplicateDefinition => "E3027",
        TypeMismatch => "E3028",
        OperandTypes => "E3029",
        NotEquatable => "E3030",
        NotComparable => "E3031",
        ArgCount => "E3032",
        NotCallable => "E3033",
        NoSuchMember => "E3034",
        FieldSet => "E3035",
        IntLiteralRange => "E3036",
        AssignToImmutable => "E3037",
        AssignThroughSharedRef => "E3038",
        BorrowMutOfImmutable => "E3039",
        BorrowOfNonPlace => "E3040",
        LetMutRef => "E3041",
        RefTypePosition => "E3042",
        RefReturnBorrowCount => "E3043",
        BorrowPosition => "E3044",
        MatchBorrowForm => "E3045",
        UseAfterMove => "E3046",
        MoveFromRef => "E3047",
        MovedInLoop => "E3048",
        BorrowOverlap => "E3049",
        BorrowConflict => "E3050",
        TempBorrow => "E3051",
        ReturnBorrowRoot => "E3052",
        RefSubstitution => "E3053",
        ClosureNeedsMove => "E3054",
        ClosureCaptureRef => "E3055",
        ClosureMoveCaptured => "E3056",
        ContractMove => "E3057",
        EnsuresMoved => "E3058",
        RefineMutBorrow => "E3059",
        RedundantAnnotation => "E3060",
        OldNotCopyable => "E3061",
        MissingReturn => "E3062",
        FnTypePosition => "E3063",
        FnValueReassign => "E3064",
        RecursiveType => "E3065",
        RefinementBase => "E3066",
        RefinementName => "E3067",
        RefinementEffect => "E3068",
        DestructureMismatch => "E3069",
        MemberConflict => "E3070",
        ShadowedName => "E3071",
        ConstraintUnsatisfied => "E3072",
        UnknownProperty => "E3073",
        TypeParamBound => "E3074",
        TypeArgCount => "E3075",
        CannotInfer => "E3076",
        NotExhaustive => "E3077",
        UnreachableArm => "E3078",
        TryOperand => "E3079",
        UnknownEffect => "E3080",
        OfNotParam => "E3081",
        EffectMissing => "E3082",
        EffectExtra => "E3083",
        EffectTarget => "E3084",
        GlobalValue => "E2044",
        PatternMismatch => "E3085",
        InfiniteType => "E3086",
        CloneOfCopyable => "E3087",
        TraitImplPlacement => "E3088",
        TraitImplDuplicate => "E3089",
        TraitImplMismatch => "E3090",
        PolymorphicRecursion => "E3091",
        InstanceLimit => "E3092",
        FnEffectExceeds => "E3093",
        FnCaptureWrite => "E3094",
        FnCaptureNotSendable => "E3095",
        FnCaptureNotShareable => "E3096",
        SpawnCaptureBorrow => "E3097",
        SpawnCaptureNotSendable => "E3098",
        SpawnReturnNotSendable => "E3099",
        FmtVerify => "E4001",
    }
}

/// 読めないファイルの診断（`kind` は `ReadError`。位置は `null`）。新しい欄も、値のない形で必ず持つ。
pub fn read_error_json(file: &str, message: &str) -> Value {
    obj(vec![
        ("file", file.into()),
        ("kind", "ReadError".into()),
        ("phase", "read".into()),
        ("line", Value::Null),
        ("col", Value::Null),
        ("message", message.into()),
        ("code", READ_ERROR_CODE.into()),
        ("endLine", Value::Null),
        ("endCol", Value::Null),
        ("related", Value::Arr(vec![])),
        ("expected", Value::Null),
        ("actual", Value::Null),
        ("missingEffects", Value::Arr(vec![])),
        ("extraEffects", Value::Arr(vec![])),
    ])
}
