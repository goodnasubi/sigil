//! 仕様の抽出（`sigil spec`。ADR 0008 の決定 7）。
//!
//! モジュールの宣言・型の宣言・関数のシグネチャと 4 節を日本語の定型文で出す。関数の本体は
//! 含めない。条件の式（`old(...)`・`result` を含む）は訳さず、正規形の表記で示す。出力は構文
//! だけから決まる（型の情報は使わない）。

use crate::ast::*;
use crate::error::{Error, Span};
use crate::fmt::{expr_lines, is_unit, normalize_effects, type_text};
use crate::json::{obj, Value};
use crate::parser::parse;

/// 仕様の構造（ADR 0019 の決定 1）。日本語の定型文（`text`）は、この構造から作る。
#[derive(Debug, Clone, PartialEq)]
pub struct Spec {
    pub module: SpecItem,
    pub items: Vec<SpecItem>,
}

/// 仕様の 1 項目（モジュール・型・構造体・列挙型・関数・メソッド）。
#[derive(Debug, Clone, PartialEq)]
pub struct SpecItem {
    /// メソッドは `型.名前`。
    pub name: String,
    /// 宣言の始まりの位置。
    pub span: Span,
    /// 宣言が `pub` か（ADR 0021 の決定 6）。モジュール自身は `None`。メソッドは自身の `pub`。
    pub public: Option<bool>,
    pub body: Body,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Body {
    Module {
        /// 出力先の名前（`bare`・`browser`・`server`）。
        targets: Vec<String>,
        trust_base: bool,
        /// 検査を外す（`unchecked`）関数の数。
        unchecked_fns: usize,
        /// `use` した名前（`モジュール名.名前`。ファイルに書かれた順で、文字の順）。
        uses: Vec<String>,
        /// 大域の宣言（ファイルに書かれた順。ADR 0025 補足 A-1）。
        globals: Vec<GlobalSpec>,
    },
    Type {
        base: String,
        /// 条件の式の正規形の行。
        cond: Vec<String>,
    },
    Struct {
        generics: Vec<GenericSpec>,
        /// （名前, 型）
        fields: Vec<(String, String)>,
        /// `pub opaque struct` の印（ADR 0101。欄は定義モジュールの外から読み書き・構築できない）。
        opaque: bool,
    },
    Enum {
        generics: Vec<GenericSpec>,
        /// （名前, 中身の型）
        variants: Vec<(String, Vec<String>)>,
    },
    /// 性質の手付け（ADR 0026 決定 2）。
    Properties {
        type_name: String,
        properties: Vec<String>,
        premise: String,
    },
    Fn {
        method: bool,
        /// `impl トレイト for 型` の関数のとき、実装するトレイトの名前（ADR 0022 の決定 2）。
        trait_name: Option<String>,
        // `FnSpec` は大きく、他のバリアントとの差で `large_enum_variant` になるので箱に入れる。
        spec: Box<FnSpec>,
    },
    /// トレイトの宣言（ADR 0022 の決定 2）。関数は 4 節つきのシグネチャだけを持つ。
    Trait {
        /// （関数の名前, 仕様）
        fns: Vec<(String, FnSpec)>,
    },
}

/// 大域（`global`・`global mut`）の宣言。
#[derive(Debug, Clone, PartialEq)]
pub struct GlobalSpec {
    pub name: String,
    pub ty: String,
    pub mutable: bool,
    /// 定数の初期化式の正規形の行。
    pub init: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GenericSpec {
    pub name: String,
    /// 制約の性質。並べ替えて重複を除いた形。
    pub bounds: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// 受け取る
    Own,
    /// 読む
    Ref,
    /// 書き換える
    Mut,
    /// 関数の値を呼ぶ
    Call,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParamSpec {
    pub name: String,
    pub mode: Mode,
    /// `Ref`・`Mut` は参照の中の型。
    pub ty: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FnSpec {
    pub generics: Vec<GenericSpec>,
    /// 書かれたままの意図（定型文では必要なら `\u` でエスケープする）。
    pub intent: String,
    pub params: Vec<ParamSpec>,
    /// `Unit` と戻り値なしは `None`。
    pub returns: Option<String>,
    pub requires: Option<Vec<String>>,
    pub ensures: Option<Vec<String>>,
    /// 正規形の並び（`of(x)` を含む）。
    pub effects: Vec<String>,
    pub unchecked: Option<Unchecked>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Unchecked {
    pub premise: String,
    /// 使う原始操作（名前, 前提）。検査が失敗して分からないときは `None`。
    pub raw_ops: Option<Vec<(String, String)>>,
    /// 推論できない効果。宣言に委ねる原始操作がない（行を出さない）か、検査が失敗したときは `None`。
    pub uninferred: Option<Vec<String>>,
    /// 本体から直接触る大域（名前, 書き込みか）。名前の順で重複がない。検査が失敗して分からないときは `None`。
    pub globals: Option<Vec<(String, bool)>>,
}

impl Spec {
    /// `sigil spec` の出力。モジュールと各項目の `text` を、改行 1 つを挟んでつなぐ。
    pub fn text(&self) -> String {
        let mut blocks = vec![self.module.text()];
        blocks.extend(self.items.iter().map(SpecItem::text));
        blocks.join("\n")
    }

    /// `sigil spec --json` の値。
    pub fn to_json(&self) -> Value {
        obj(vec![
            ("format", 1i64.into()),
            ("module", self.module.to_json()),
            (
                "items",
                Value::Arr(self.items.iter().map(SpecItem::to_json).collect()),
            ),
        ])
    }
}

/// ソースから仕様のテキストを作る。構文エラーならそのエラー。
pub fn spec(src: &str) -> Result<String, Error> {
    spec_with(src, &crate::effects::Options::default())
}

/// 検査器の設定（テスト用の原始操作）を指定して仕様のテキストを作る。
pub fn spec_with(src: &str, opts: &crate::effects::Options) -> Result<String, Error> {
    Ok(extract_with(src, opts)?.text())
}

/// ソースから仕様の構造を作る。
pub fn extract(src: &str) -> Result<Spec, Error> {
    extract_with(src, &crate::effects::Options::default())
}

/// 検査器の設定（テスト用の原始操作）を指定して仕様の構造を作る。
pub fn extract_with(src: &str, opts: &crate::effects::Options) -> Result<Spec, Error> {
    let file = parse(src)?;
    extract_file(&file, opts, false, &[])
}

/// 埋め込みの `std.*` すべての仕様（`sigil spec --std`。ADR 0025 補足 C-2）。`sigil spec` は利用者のモジュールだけを
/// 表示し、埋め込みのモジュール（確保器 `std.os.alloc` など）はここで別に表示する。処理系の版が同じなら、どのプログラムでも
/// 同じ出力になる。登録順（`EMBEDDED`）。
pub fn std_specs(opts: &crate::effects::Options) -> Result<Vec<Spec>, Error> {
    std_specs_of(crate::stdlib::embedded::EMBEDDED, opts)
}

/// `std_specs` の本体（モジュールの一覧を引数にとる。埋め込みの検査の失敗が `Err` になることを試験するため）。
fn std_specs_of(
    modules: &[(&str, &str)],
    opts: &crate::effects::Options,
) -> Result<Vec<Spec>, Error> {
    // 埋め込みモジュールは標準の名前を定義するので、予約名の検査をしない構文解析を使う。
    let mut files = vec![];
    for (_, src) in modules {
        files.push(crate::parser::parse_std(src)?);
    }
    let mut out = vec![];
    for file in &files {
        // 別の埋め込みモジュールから `use` している関数は、検査に外部の宣言として渡す（補足 E-3）。
        let mut externs = vec![];
        for u in &file.uses {
            let Some((item, m)) = u.path.split_last() else {
                continue;
            };
            let m = m.join(".");
            let before = externs.len();
            for other in files.iter().filter(|f| f.module.name.join(".") == m) {
                for it in &other.items {
                    if let crate::ast::Item::Fn(f) = it {
                        if f.name == *item && f.is_pub {
                            externs.push(it.clone());
                        }
                    }
                }
            }
            // 対応する `pub fn` がなければ、検査が黙って外部の宣言を欠かないよう失敗にする。
            if externs.len() == before {
                return Err(Error::new(
                    crate::error::ErrorKind::UnresolvedUse,
                    u.span,
                    format!(
                        "`use {}` に対応する埋め込みの `pub fn` がない",
                        u.path.join(".")
                    ),
                ));
            }
        }
        out.push(extract_file(file, opts, true, &externs)?);
    }
    Ok(out)
}

/// `sigil spec --std` のテキスト。モジュールごとに `標準モジュール: <名前>` の見出しを付けて並べる。
pub fn std_text(opts: &crate::effects::Options) -> Result<String, Error> {
    let mut blocks = vec![];
    for s in std_specs(opts)? {
        blocks.push(format!("標準モジュール: {}\n", s.module.name));
        blocks.push(s.text());
    }
    Ok(blocks.join("\n"))
}

/// `sigil spec --std --json` の値。
pub fn std_json(opts: &crate::effects::Options) -> Result<Value, Error> {
    Ok(obj(vec![
        ("format", 1i64.into()),
        (
            "std",
            Value::Arr(std_specs(opts)?.iter().map(Spec::to_json).collect()),
        ),
    ]))
}

/// `embedded` は埋め込みモジュール（予約名と許可一覧の確認を飛ばす検査で記録を作る。ADR 0025 補足 A-6）。
fn extract_file(
    file: &File,
    opts: &crate::effects::Options,
    embedded: bool,
    externs: &[crate::ast::Item],
) -> Result<Spec, Error> {
    // `使う原始操作:`・`推論できない効果:` は検査器の解決結果から作る。`unchecked` の関数があるときだけ検査器を呼ぶ。
    // `sigil spec` は許可を検査しないので、このモジュール自身を `trust_base` に挙げて呼ぶ（ADR 0016 の決定 6）。
    let unchecked = unchecked_count(&file.items);
    let reports = if unchecked > 0 {
        let mut o = opts.clone();
        o.trust_base.push(file.module.name.join("."));
        let r = if embedded {
            crate::check::fn_reports_embedded(file, externs, &o)
        } else {
            crate::check::fn_reports(file, &o)
        };
        // 利用者のソースは検査に失敗しても仕様を出す（分からない項目を `None` にする）。埋め込みのモジュールは
        // 処理系のソースなので、検査の失敗は表示欠けにせず、`sigil spec --std` の失敗として返す。
        match r {
            Ok(r) => Some(Some(r)),
            Err(e) if embedded => return Err(e),
            Err(_) => Some(None),
        }
    } else {
        None
    };
    let reports = &reports;
    let m = &file.module;
    let module = SpecItem {
        name: m.name.join("."),
        span: m.span,
        public: None,
        body: Body::Module {
            uses: file.uses.iter().map(|u| u.path.join(".")).collect(),
            targets: m.targets.clone(),
            trust_base: m.trust == Trust::Base,
            unchecked_fns: unchecked,
            globals: file
                .items
                .iter()
                .filter_map(|i| match i {
                    Item::Global(g) => Some(GlobalSpec {
                        name: g.name.clone(),
                        ty: type_text(&g.ty),
                        mutable: g.is_mut,
                        init: expr_lines(&g.init),
                    }),
                    _ => None,
                })
                .collect(),
        },
    };
    let mut items = vec![];
    for item in &file.items {
        match item {
            Item::Type(t) => items.push(SpecItem {
                name: t.name.clone(),
                span: t.span,
                public: Some(t.is_pub),
                body: Body::Type {
                    base: type_text(&t.base),
                    cond: expr_lines(&t.cond),
                },
            }),
            Item::Struct(s) => items.push(SpecItem {
                name: s.name.clone(),
                span: s.span,
                public: Some(s.is_pub),
                body: Body::Struct {
                    generics: generic_specs(&s.generics),
                    fields: s
                        .fields
                        .iter()
                        .map(|f| (f.name.clone(), type_text(&f.ty)))
                        .collect(),
                    opaque: s.is_opaque,
                },
            }),
            Item::Enum(e) => items.push(SpecItem {
                name: e.name.clone(),
                span: e.span,
                public: Some(e.is_pub),
                body: Body::Enum {
                    generics: generic_specs(&e.generics),
                    variants: e
                        .variants
                        .iter()
                        .map(|v| (v.name.clone(), v.fields.iter().map(type_text).collect()))
                        .collect(),
                },
            }),
            Item::Fn(f) => items.push(fn_item(f, false, None, &f.name, &f.generics, reports)),
            Item::Impl(i) => {
                for f in &i.fns {
                    let name = format!("{}.{}", type_text(&i.ty), f.name);
                    // `impl<T> 型<T>` の型引数と、メソッド自身の型引数をあわせて示す。
                    let gs: Vec<Generic> = i
                        .generics
                        .iter()
                        .chain(f.generics.iter())
                        .cloned()
                        .collect();
                    items.push(fn_item(f, true, None, &name, &gs, reports));
                }
            }
            Item::Trait(t) => items.push(SpecItem {
                name: t.name.clone(),
                span: t.span,
                public: Some(t.is_pub),
                body: Body::Trait {
                    fns: t
                        .fns
                        .iter()
                        .map(|f| (f.name.clone(), make_fn_spec(f, &f.generics, reports)))
                        .collect(),
                },
            }),
            Item::ImplFor(i) => {
                for f in &i.fns {
                    let name = format!("{}.{}", type_text(&i.ty), f.name);
                    let gs: Vec<Generic> = i
                        .generics
                        .iter()
                        .chain(f.generics.iter())
                        .cloned()
                        .collect();
                    items.push(fn_item(
                        f,
                        true,
                        Some(i.trait_name.as_str()),
                        &name,
                        &gs,
                        reports,
                    ));
                }
            }
            Item::Global(_) => {}
            Item::Properties(p) => items.push(SpecItem {
                name: p.type_name.clone(),
                span: p.span,
                public: None,
                body: Body::Properties {
                    type_name: p.type_name.clone(),
                    properties: p.properties.clone(),
                    premise: p.premise.clone(),
                },
            }),
        }
    }
    Ok(Spec { module, items })
}

/// `unchecked` の節を持つ関数（`impl` のメソッドを含む）の数。
fn unchecked_count(items: &[Item]) -> usize {
    items
        .iter()
        .map(|i| match i {
            Item::Fn(f) => usize::from(f.unchecked.is_some()),
            Item::Impl(i) => i.fns.iter().filter(|f| f.unchecked.is_some()).count(),
            Item::ImplFor(i) => i.fns.iter().filter(|f| f.unchecked.is_some()).count(),
            _ => 0,
        })
        .sum()
}

fn generic_specs(gs: &[Generic]) -> Vec<GenericSpec> {
    gs.iter()
        .map(|g| {
            let mut bounds: Vec<String> = g.bounds.iter().map(|b| b.join(".")).collect();
            bounds.sort();
            bounds.dedup();
            GenericSpec {
                name: g.name.clone(),
                bounds,
            }
        })
        .collect()
}

/// 検査器の記録。`None` は `unchecked` の関数がなく検査器を呼ばなかった場合、`Some(None)` は検査が失敗した場合。
type Reports = Option<Option<std::collections::HashMap<usize, crate::check::FnReport>>>;

fn param_spec(p: &Param) -> ParamSpec {
    let (mode, ty) = match &p.ty {
        Type::Ref {
            mutable: true,
            inner,
        } => (Mode::Mut, type_text(inner)),
        Type::Ref {
            mutable: false,
            inner,
        } => (Mode::Ref, type_text(inner)),
        // 関数の値の受け渡しは呼び出しの間の借用なので、受け取る（所有する）とは扱わない（ADR 0013）
        t @ Type::Fn { .. } => (Mode::Call, type_text(t)),
        t => (Mode::Own, type_text(t)),
    };
    ParamSpec {
        name: p.name.clone(),
        mode,
        ty,
    }
}

fn fn_item(
    f: &FnDecl,
    method: bool,
    trait_name: Option<&str>,
    name: &str,
    gs: &[Generic],
    reports: &Reports,
) -> SpecItem {
    SpecItem {
        name: name.to_string(),
        span: f.span,
        public: Some(f.is_pub),
        body: Body::Fn {
            method,
            trait_name: trait_name.map(str::to_string),
            spec: Box::new(make_fn_spec(f, gs, reports)),
        },
    }
}

/// 関数・メソッド・トレイトの関数の仕様（4 節とシグネチャ）。
fn make_fn_spec(f: &FnDecl, gs: &[Generic], reports: &Reports) -> FnSpec {
    let unchecked = f.unchecked.as_ref().map(|u| {
        let rep = match reports {
            Some(Some(m)) => m.get(&crate::check::fn_key(f)),
            _ => None,
        };
        Unchecked {
            premise: u.clone(),
            raw_ops: rep.map(|r| r.raw_ops.clone()),
            uninferred: rep.filter(|r| r.delegated).map(|r| r.not_inferred.clone()),
            globals: rep.map(|r| r.globals.clone()),
        }
    });
    FnSpec {
        generics: generic_specs(gs),
        intent: f.intent.clone(),
        params: f.params.iter().map(param_spec).collect(),
        // `-> Unit` は正規形では書かない（ADR 0011 の決定 2）ので、`Unit` も戻り値なしとする。
        returns: f.ret.as_ref().filter(|r| !is_unit(r)).map(type_text),
        requires: f.requires.as_ref().map(expr_lines),
        ensures: f.ensures.as_ref().map(expr_lines),
        effects: normalize_effects(&f.effects, &f.params),
        unchecked,
    }
}

// ---- 日本語の定型文（`text`）。訳はここに置く。 ----

impl SpecItem {
    pub fn kind(&self) -> &'static str {
        match &self.body {
            Body::Module { .. } => "module",
            Body::Type { .. } => "type",
            Body::Struct { .. } => "struct",
            Body::Enum { .. } => "enum",
            Body::Fn { method: false, .. } => "fn",
            Body::Fn { method: true, .. } => "method",
            Body::Trait { .. } => "trait",
            Body::Properties { .. } => "properties",
        }
    }

    /// この項目の `sigil spec` の塊（最後に改行 1 つ、空行で終わらない）。
    pub fn text(&self) -> String {
        let t = self.body_text();
        let Some(public) = self.public else {
            return t;
        };
        // 見出しの行の終わりに公開の別を付ける（ADR 0021 の決定 6）。
        let label = if public {
            "（公開）"
        } else {
            "（非公開）"
        };
        match t.split_once('\n') {
            Some((head, rest)) => format!("{head}{label}\n{rest}"),
            None => format!("{t}{label}"),
        }
    }

    fn body_text(&self) -> String {
        match &self.body {
            Body::Module {
                targets,
                trust_base,
                unchecked_fns,
                uses,
                globals,
            } => module_text(
                &self.name,
                targets,
                *trust_base,
                *unchecked_fns,
                uses,
                globals,
            ),
            Body::Type { base, cond } => format!(
                "型 {}\n  基にする型: {}\n  条件: {}\n",
                self.name,
                base,
                cond.join("\n    ")
            ),
            Body::Struct {
                generics,
                fields,
                opaque,
            } => {
                let fs: Vec<String> = fields.iter().map(|(n, t)| format!("{n}（{t}）")).collect();
                // 印のある構造体だけ、欄の行の次に 1 行足す（印のない構造体の出力は変えない）。
                let seal = if *opaque {
                    "  閉じている: 欄は定義モジュールの外から読み書き・構築できない（opaque）\n"
                } else {
                    ""
                };
                format!(
                    "構造体 {}{}\n  フィールド: {}\n{seal}",
                    self.name,
                    generics_text(generics),
                    fs.join("、")
                )
            }
            Body::Enum { generics, variants } => {
                let vs: Vec<String> = variants
                    .iter()
                    .map(|(n, ts)| {
                        if ts.is_empty() {
                            n.clone()
                        } else {
                            format!("{}（{}）", n, ts.join(", "))
                        }
                    })
                    .collect();
                format!(
                    "列挙型 {}{}\n  バリアント: {}\n",
                    self.name,
                    generics_text(generics),
                    vs.join("、")
                )
            }
            Body::Properties {
                type_name,
                properties,
                premise,
            } => {
                let mut props = Vec::new();
                if properties.iter().any(|s| s == "Sendable") {
                    props.push("Sendable");
                }
                if properties.iter().any(|s| s == "Shareable") {
                    props.push("Shareable");
                }
                format!(
                    "性質の手付け {}\n  性質: {}\n  前提: {}\n",
                    type_name,
                    props.join(", "),
                    intent_text(premise)
                )
            }
            Body::Fn {
                method,
                trait_name,
                spec,
            } => {
                let t = fn_text(if *method { "メソッド" } else { "関数" }, &self.name, spec);
                match trait_name {
                    // どのトレイトの実装かを、見出しの次の行に添える（ADR 0022 の決定 2）。
                    Some(tr) => match t.split_once('\n') {
                        Some((head, rest)) => format!("{head}\n  トレイト: {tr}\n{rest}"),
                        None => format!("{t}  トレイト: {tr}\n"),
                    },
                    None => t,
                }
            }
            Body::Trait { fns } => {
                if fns.is_empty() {
                    return format!("トレイト {}\n  関数: なし\n", self.name);
                }
                let mut s = format!("トレイト {}\n", self.name);
                for (name, f) in fns {
                    // トレイトの関数は、関数と同じ定型文を 1 段下げて並べる。
                    let t = fn_text("関数", name, f);
                    for line in t.lines() {
                        s.push_str("  ");
                        s.push_str(line);
                        s.push('\n');
                    }
                }
                s
            }
        }
    }
}

fn module_text(
    name: &str,
    targets: &[String],
    trust_base: bool,
    unchecked: usize,
    uses: &[String],
    globals: &[GlobalSpec],
) -> String {
    let targets: Vec<&str> = targets
        .iter()
        .map(|t| match t.as_str() {
            "bare" => "実行環境なし",
            "browser" => "ブラウザ",
            "server" => "サーバー",
            other => other,
        })
        .collect();
    let mut s = format!(
        "モジュール {}\n  出力先: {}\n  信頼基盤: {}\n",
        name,
        targets.join(", "),
        if trust_base {
            format!("はい（検査を外す関数 {unchecked} 個）")
        } else {
            "いいえ".to_string()
        }
    );
    // `use` がないモジュールには行を足さない。
    if !uses.is_empty() {
        s.push_str(&format!("  使う名前: {}\n", uses.join("、")));
    }
    // 大域がないモジュールには行を足さない（ADR 0025 補足 A-1）。
    for g in globals {
        s.push_str(&format!(
            "  大域: {}{}: {} = {}\n",
            if g.mutable { "mut " } else { "" },
            g.name,
            g.ty,
            g.init.join("\n    ")
        ));
    }
    s
}

fn generics_text(gs: &[GenericSpec]) -> String {
    if gs.is_empty() {
        return String::new();
    }
    let v: Vec<String> = gs
        .iter()
        .map(|g| {
            if g.bounds.is_empty() {
                g.name.clone()
            } else {
                format!("{}: {}", g.name, g.bounds.join(" + "))
            }
        })
        .collect();
    format!("<{}>", v.join(", "))
}

/// 条件の式。複数行になる式は、2 行目以降を字下げして続ける。
fn cond_text(e: &Option<Vec<String>>) -> String {
    match e {
        None => "なし".to_string(),
        Some(lines) => lines.join("\n    "),
    }
}

/// 引数の受け渡し方の訳（ADR 0003 の規則 7。型を括弧で付記し、移動の注記は省く）。
fn param_text(p: &ParamSpec) -> String {
    let verb = match p.mode {
        Mode::Mut => "を書き換える",
        Mode::Ref => "を読む",
        Mode::Call => "を呼ぶ",
        Mode::Own => "を受け取る",
    };
    format!("{} {}（{}）", p.name, verb, p.ty)
}

/// 効果のカテゴリの訳（ADR 0004 の表）。
fn effect_ja(name: &str) -> String {
    match name {
        "console" => "コンソールに出力する",
        "fs" => "ファイルを読み書きする",
        "fs.read" => "ファイルを読む",
        "fs.write" => "ファイルに書く",
        "net" => "ネットワークに接続し、接続を待ち受ける",
        "net.client" => "ネットワークに接続する",
        "net.server" => "接続を待ち受ける",
        "db" => "データベースを読み書きする",
        "clock" => "現在時刻を読む・待つ",
        "random" => "乱数を得る",
        "env" => "環境変数・起動引数を読む",
        "process" => "他のプロセスを起動する・自分を終了する",
        "dom" => "画面（DOM）を読む・書き換える",
        "browser.storage" => "ブラウザの保存領域を読み書きする",
        "state" => "共有所有の型を通して値を書き換える",
        "foreign" => "外部から渡された関数を呼ぶ",
        "task" => "タスクを起動する・中断しうる・値を共有する",
        "task.spawn" => "並行に動くタスクを起動する",
        "task.suspend" => "中断しうる",
        "task.share" => "他のタスクと共有する値を読み書きする",
        other => return other.to_string(),
    }
    .to_string()
}

fn effects_text(effects: &[String]) -> String {
    if effects.is_empty() {
        return "なし".to_string();
    }
    let v: Vec<String> = effects
        .iter()
        .map(
            |n| match n.strip_prefix("of(").and_then(|r| r.strip_suffix(')')) {
                Some(arg) => format!("{arg} の効果"),
                None => effect_ja(n),
            },
        )
        .collect();
    v.join("、")
}

fn intent_text(s: &str) -> String {
    if s.chars().any(crate::fmt::needs_u_escape) {
        let e = crate::fmt::escape_str(s);
        e[1..e.len() - 1].to_string()
    } else {
        s.to_string()
    }
}

const CHECK_FAILED: &str = "（検査のエラーのため表示できない）";

/// `unchecked` の関数の、検査を外す前提・使う原始操作・推論できない効果の行。
fn unchecked_text(u: &Unchecked) -> String {
    let mut out = format!("  検査を外す: {}\n", intent_text(&u.premise));
    let Some(raw_ops) = &u.raw_ops else {
        out.push_str(&format!("  使う原始操作: {CHECK_FAILED}\n"));
        out.push_str(&format!("  推論できない効果: {CHECK_FAILED}\n"));
        out.push_str(&format!("  触る大域: {CHECK_FAILED}\n"));
        return out;
    };
    let ops = if raw_ops.is_empty() {
        "なし".to_string()
    } else {
        raw_ops
            .iter()
            .map(|(n, p)| format!("{n}（前提: {}）", intent_text(p)))
            .collect::<Vec<_>>()
            .join(", ")
    };
    out.push_str(&format!("  使う原始操作: {ops}\n"));
    if let Some(not_inferred) = &u.uninferred {
        let ne = if not_inferred.is_empty() {
            "なし".to_string()
        } else {
            not_inferred.join(", ")
        };
        out.push_str(&format!("  推論できない効果: {ne}\n"));
    }
    // 触らない関数には行を足さない（ADR 0025 補足 A-1）。
    if let Some(gs) = u.globals.as_ref().filter(|g| !g.is_empty()) {
        let gs: Vec<String> = gs
            .iter()
            .map(|(n, w)| format!("{n}（{}）", if *w { "読み書き" } else { "読む" }))
            .collect();
        out.push_str(&format!("  触る大域: {}\n", gs.join(", ")));
    }
    out
}

fn fn_text(label: &str, name: &str, f: &FnSpec) -> String {
    let params = if f.params.is_empty() {
        "なし".to_string()
    } else {
        f.params
            .iter()
            .map(param_text)
            .collect::<Vec<_>>()
            .join("、")
    };
    let ret = f.returns.clone().unwrap_or_else(|| "なし".to_string());
    let unchecked = f.unchecked.as_ref().map_or(String::new(), unchecked_text);
    format!(
        "{} {}{}\n  意図: {}\n  引数: {}\n  戻り値: {}\n  事前条件: {}\n  事後条件: {}\n  効果: {}\n{}",
        label,
        name,
        generics_text(&f.generics),
        intent_text(&f.intent),
        params,
        ret,
        cond_text(&f.requires),
        cond_text(&f.ensures),
        effects_text(&f.effects),
        unchecked
    )
}

// ---- JSON（`sigil spec --json`。ADR 0019 の決定 1） ----

fn generics_json(gs: &[GenericSpec]) -> Value {
    Value::Arr(
        gs.iter()
            .map(|g| {
                obj(vec![
                    ("name", g.name.clone().into()),
                    ("bounds", g.bounds.clone().into()),
                ])
            })
            .collect(),
    )
}

fn cond_json(c: &Option<Vec<String>>) -> Value {
    c.as_ref().map(|l| l.join("\n")).into()
}

impl SpecItem {
    pub fn to_json(&self) -> Value {
        let mut fields: Vec<(&str, Value)> = vec![
            ("kind", self.kind().into()),
            ("name", self.name.clone().into()),
            (
                "span",
                obj(vec![
                    ("line", self.span.line.into()),
                    ("col", self.span.col.into()),
                ]),
            ),
            ("text", self.text().into()),
        ];
        if let Some(public) = self.public {
            fields.push((
                "visibility",
                (if public { "pub" } else { "private" }).into(),
            ));
        }
        match &self.body {
            Body::Module {
                targets,
                trust_base,
                unchecked_fns,
                uses,
                globals,
            } => {
                fields.push(("uses", uses.clone().into()));
                fields.push(("targets", targets.clone().into()));
                // 既存の出力を変えないよう、大域があるときだけ欄を足す。
                if !globals.is_empty() {
                    fields.push((
                        "globals",
                        Value::Arr(
                            globals
                                .iter()
                                .map(|g| {
                                    obj(vec![
                                        ("name", g.name.clone().into()),
                                        ("type", g.ty.clone().into()),
                                        ("mutable", g.mutable.into()),
                                        ("init", g.init.join("\n").into()),
                                    ])
                                })
                                .collect(),
                        ),
                    ));
                }
                fields.push(("trust_base", (*trust_base).into()));
                fields.push((
                    "unchecked_fns",
                    i64::try_from(*unchecked_fns).unwrap_or(i64::MAX).into(),
                ));
            }
            Body::Type { base, cond } => {
                fields.push(("base", base.clone().into()));
                fields.push(("cond", cond.join("\n").into()));
            }
            Body::Struct {
                generics,
                fields: fs,
                opaque,
            } => {
                fields.push(("generics", generics_json(generics)));
                fields.push(("opaque", Value::Bool(*opaque)));
                fields.push((
                    "fields",
                    Value::Arr(
                        fs.iter()
                            .map(|(n, t)| {
                                obj(vec![("name", n.clone().into()), ("type", t.clone().into())])
                            })
                            .collect(),
                    ),
                ));
            }
            Body::Enum { generics, variants } => {
                fields.push(("generics", generics_json(generics)));
                fields.push((
                    "variants",
                    Value::Arr(
                        variants
                            .iter()
                            .map(|(n, ts)| {
                                obj(vec![
                                    ("name", n.clone().into()),
                                    ("fields", ts.clone().into()),
                                ])
                            })
                            .collect(),
                    ),
                ));
            }
            Body::Properties {
                type_name,
                properties,
                premise,
            } => {
                fields.push(("type_name", type_name.clone().into()));
                fields.push(("properties", properties.clone().into()));
                fields.push(("premise", premise.clone().into()));
            }
            Body::Fn {
                spec: f,
                trait_name,
                ..
            } => {
                fields.extend(fn_spec_json(f));
                // 実装するトレイトの名前（`impl トレイト for 型` の関数だけ。ADR 0022 の決定 2）。
                fields.push(("trait", trait_name.clone().into()));
            }
            Body::Trait { fns } => {
                fields.push((
                    "fns",
                    Value::Arr(
                        fns.iter()
                            .map(|(n, f)| {
                                let mut fs = vec![("name", n.clone().into())];
                                fs.extend(fn_spec_json(f));
                                obj(fs)
                            })
                            .collect(),
                    ),
                ));
            }
        }
        obj(fields)
    }
}

/// 関数の仕様の JSON の欄（関数・メソッド・トレイトの関数で共通。ADR 0019 の決定 1）。
fn fn_spec_json(f: &FnSpec) -> Vec<(&'static str, Value)> {
    let mut fields: Vec<(&str, Value)> = vec![("intent", f.intent.clone().into())];
    fields.push((
        "params",
        Value::Arr(
            f.params
                .iter()
                .map(|p| {
                    let mode = match p.mode {
                        Mode::Own => "own",
                        Mode::Ref => "ref",
                        Mode::Mut => "mut",
                        Mode::Call => "call",
                    };
                    obj(vec![
                        ("name", p.name.clone().into()),
                        ("mode", mode.into()),
                        ("type", p.ty.clone().into()),
                    ])
                })
                .collect(),
        ),
    ));
    fields.push(("returns", f.returns.clone().into()));
    fields.push(("requires", cond_json(&f.requires)));
    fields.push(("ensures", cond_json(&f.ensures)));
    fields.push(("effects", f.effects.clone().into()));
    fields.push(("generics", generics_json(&f.generics)));
    let u = f.unchecked.as_ref();
    fields.push(("unchecked", u.map(|u| u.premise.clone()).into()));
    let raw_ops = u.and_then(|u| u.raw_ops.as_ref()).map_or(vec![], |ops| {
        ops.iter()
            .map(|(n, p)| {
                obj(vec![
                    ("name", n.clone().into()),
                    ("premise", p.clone().into()),
                ])
            })
            .collect()
    });
    fields.push(("raw_ops", Value::Arr(raw_ops)));
    let unin = u.and_then(|u| u.uninferred.clone()).unwrap_or_default();
    fields.push(("uninferred_effects", unin.into()));
    let touched = u.and_then(|u| u.globals.as_ref()).map_or(vec![], |gs| {
        gs.iter()
            .map(|(n, w)| obj(vec![("name", n.clone().into()), ("write", (*w).into())]))
            .collect()
    });
    // 既存の出力を変えないよう、触る大域があるときだけ欄を足す。
    if !touched.is_empty() {
        fields.push(("touched_globals", Value::Arr(touched)));
    }
    // 検査が失敗して `raw_ops`・`uninferred_effects` が分からないとき真（空の配列と区別する）
    fields.push((
        "unchecked_unresolved",
        u.is_some_and(|u| u.raw_ops.is_none()).into(),
    ));
    fields
}

#[cfg(test)]
mod std_tests {
    use super::*;

    const TAIL: &str = "  intent \"x\"\n  requires none\n  ensures none\n  effects none\n";

    fn module(body: &str) -> String {
        format!(
            "module std.core.bad\n  targets server\n  trust base\n\npub fn f(a: Addr) -> Int\n{TAIL}  unchecked \"a は読める\"\n{{\n{body}\n}}\n"
        )
    }

    /// 埋め込みの `unchecked` の関数の検査が失敗したら、表示欠けにせず `sigil spec --std` の失敗にする。
    #[test]
    fn embedded_check_failure_is_an_error() {
        let ok = module("  return raw.load_i64(a);");
        let bad = module("  return missing_name;");
        let opts = crate::effects::Options::default();
        assert!(std_specs_of(&[("std.core.bad", ok.as_str())], &opts).is_ok());
        assert!(std_specs_of(&[("std.core.bad", bad.as_str())], &opts).is_err());
        // 利用者のソースは従来どおり、検査に失敗しても仕様を出す。
        let user = bad.replace("module std.core.bad", "module m.bad");
        assert!(extract(&user).is_ok());
    }

    /// 埋め込みモジュールの `use` に対応する `pub fn` がなければ失敗にする。
    #[test]
    fn embedded_use_without_pub_fn_is_an_error() {
        let opts = crate::effects::Options::default();
        let lib = module("  return raw.load_i64(a);").replace("std.core.bad", "std.core.lib");
        let user = |path: &str| {
            format!(
                "module std.core.usr\n  targets server\n  trust none\n\nuse {path}\n\npub fn g() -> Int\n{TAIL}{{\n  return 0;\n}}\n"
            )
        };
        let run = |u: &str| {
            let m = [("std.core.lib", lib.clone()), ("std.core.usr", user(u))];
            let r: Vec<(&str, &str)> = m.iter().map(|(a, b)| (*a, b.as_str())).collect();
            std_specs_of(&r, &opts)
        };
        assert!(run("std.core.lib.f;").is_ok());
        for bad in ["std.core.lib.nothing;", "std.core.nowhere.f;"] {
            let e = run(bad).expect_err(bad);
            assert_eq!(e.kind, crate::error::ErrorKind::UnresolvedUse, "{bad}");
        }
    }
}
