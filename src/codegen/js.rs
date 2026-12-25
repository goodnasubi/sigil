//! 共通 SIR から ES module（`.mjs`）を作る JavaScript 出力器（ADR 0039、P2-1 段 1〜7）。
//!
//! 対応集合: 段 1 の `Int`（BigInt・検査算術）・`Bool`・`Unit`、算術・比較・短絡、局所の代入・分岐・ループ、関数呼び出し、
//! `console.log`（`host.log` 経由）。段 2 の `Float`・`String` のスカラー核。段 3 の集成値の土台（組・利用者の構造体／列挙型・
//! `Option`・`Result`・`ParseError`、構築・欄の参照・`match`・`?`・移動と破棄・`to_int`／`parse_int` と `Option`／`Result` の
//! 標準操作・入口の境界検証）。段 4 の `List`・`Bytes`・`String.lines`／`as_bytes`。段 5 の関数値（名前つき関数・クロージャ・`move` 取り込み・
//! 間接呼び出し）、高階操作（`List.map`／`find`／`max_by`／`min_by`、`Option.map`、`Result.map`／`map_err`）、`Int.min_value`／
//! `rotl`／`rotr`／`rotr32`／`ashr`。段 6 の契約（`requires`／`ensures`／`result`／`old(e)`）・篩型変換と
//! 標準操作の前提の実行時検査（共通 SIR の表明をそのまま実行し、入口の引数の篩型条件は入口の実行前に
//! `check` 関数で検査して不正を `failure.kind=entry` で拒否する）と、`--trace-drops` 生成物の
//! `host.traceDrop` への破棄記録（評価器の `trace_drops` と同じ列）。段 7 の借用一般形（利用者関数の
//! `&mut` 引数・戻り値、集成値への借用、借用経由の欄アクセス・`match`・メソッド呼び出し、再借用、
//! クロージャによる外側の変数の更新）と集成値の比較（`==`／`!=` と、型検査が許す順序比較）。
//! P2-4 の共通対応集合には `Float.to_bits`／`from_bits` と `String.byte_len` も含む（Issue #1070）。
//! 実ブラウザ確認を要する形など対応集合の外は生成前に走査して拒否する
//! （部分的な `.mjs` を残さず、既存の出力を上書きしない。黙示の native／Wasm 切り替えはしない）。
//!
//! 集成値の表現（生成物の内部。公開ホスト ABI ではない）: 組・構造体は欄を並べた JS の配列、列挙型は `{ a: 腕番号, f: [中身] }`、
//! `ParseError` は `null`。共有借用は指す先の値そのもの（読み取り専用。所有権を複製しない）で、`Copy`・`.clone()` だけが
//! 型記述子に従って深く複製する。排他借用（`&mut`）とクロージャの参照捕捉は場所への参照 `{ c, k }`
//! （持ち主と鍵。指す先は `c[k]`）で、書き込みが元の場所に届く。移動元には空の印（`undefined`）を置く。
//!
//! 生成物の実行は SIR 呼び出しを明示的な枠（frame）の積み山で行う（ADR 0039 決定 3）。JS の呼び出しスタックの深さには
//! 依存せず、論理スタックの上限に達したら、呼び出し地点の `StackExhausted` として cleanup に入る。高階操作の組み込みも同じ枠の
//! 規約の組み込み関数（`HOF_FRAMES`）で、関数値の呼び出しは論理スタックの枠になる。

use crate::exec::RunError;
use crate::ir::{
    AggKind, ArithOp, BinOp, Builtin, Callee, Const, FuncId, Operand, Place, Program, Proj, Rvalue,
    Stmt, StopId, Term, Ty, TypeId, TypeKind, UnOp,
};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;
use std::path::Path;
use std::sync::OnceLock;

/// 論理スタックの上限（ADR 0039 決定 3。初版は 192 MiB）。
const LOGICAL_STACK_BYTES: u64 = 192 * 1024 * 1024;

#[derive(Debug)]
pub enum JsBuildError {
    /// 構文・型検査のエラー、入口の指定の誤り。
    Run(RunError),
    /// 対応集合の外（診断を 1 件ずつ持つ）。
    Unsupported(Vec<String>),
    /// 生成の不具合・ファイルの入出力の失敗。
    Internal(String),
}

impl fmt::Display for JsBuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            JsBuildError::Run(e) => write!(f, "{e}"),
            JsBuildError::Unsupported(ds) => {
                write!(f, " 出力未対応（出力先 js）:")?;
                for d in ds {
                    write!(f, "\n  - {d}")?;
                }
                Ok(())
            }
            JsBuildError::Internal(m) => write!(f, " 内部エラー（出力先 js）: {m}"),
        }
    }
}

/// `--ui` の出力用の宣言（篩型・構造体・列挙型。入口の引数は `UiRoot` だけなので持たない）。`client.fetch` の応答の篩型検査に使う
/// （JS 出力・Wasm 出力で共有）。
pub(crate) fn ui_decl_ast(file: &crate::ast::File) -> EntryAst {
    let mut ea = EntryAst {
        params: vec![],
        refined: vec![],
        structs: vec![],
        enums: vec![],
        check_names: vec![],
    };
    for i in &file.items {
        match i {
            crate::ast::Item::Type(t) => ea.refined.push((t.name.clone(), t.base.clone())),
            crate::ast::Item::Struct(d) => ea.structs.push(d.clone()),
            crate::ast::Item::Enum(d) => ea.enums.push(d.clone()),
            _ => {}
        }
    }
    ea
}

/// 入口の署名の元の宣言（篩型は lowering で基底型に消えるため、入口検査にはこちらが要る）。
#[derive(Debug, Clone)]
pub(crate) struct EntryAst {
    pub(crate) params: Vec<crate::ast::Type>,
    /// 篩型の宣言（名前, 基底型）。
    pub(crate) refined: Vec<(String, crate::ast::Type)>,
    pub(crate) structs: Vec<crate::ast::StructDecl>,
    pub(crate) enums: Vec<crate::ast::EnumDecl>,
    /// 入口の引数の中に現れる篩型の名前（`check` 関数を SIR に含める対象）。
    pub(crate) check_names: Vec<String>,
}

/// 入口 `func` の署名と宣言から `EntryAst` を作る（Wasm 出力の入口検査用）。末尾の一致で決められない型名も返す。
pub(crate) fn build_entry_ast(file: &crate::ast::File, func: &str) -> (EntryAst, Vec<String>) {
    let (names, amb) = entry_refined(file, func);
    let mut ea = EntryAst {
        params: vec![],
        refined: vec![],
        structs: vec![],
        enums: vec![],
        check_names: names,
    };
    for i in &file.items {
        match i {
            crate::ast::Item::Type(t) => ea.refined.push((t.name.clone(), t.base.clone())),
            crate::ast::Item::Struct(d) => ea.structs.push(d.clone()),
            crate::ast::Item::Enum(d) => ea.enums.push(d.clone()),
            crate::ast::Item::Fn(d) if d.name == func => {
                ea.params = d.params.iter().map(|pa| pa.ty.clone()).collect();
            }
            _ => {}
        }
    }
    (ea, amb)
}

pub(crate) fn subst_ty(
    t: &crate::ast::Type,
    subst: &HashMap<String, crate::ast::Type>,
) -> crate::ast::Type {
    use crate::ast::Type;
    match t {
        Type::Path { path, args } if args.is_empty() && path.len() == 1 => {
            subst.get(&path[0]).cloned().unwrap_or_else(|| t.clone())
        }
        Type::Path { path, args } => Type::Path {
            path: path.clone(),
            args: args.iter().map(|a| subst_ty(a, subst)).collect(),
        },
        Type::Ref { mutable, inner } => Type::Ref {
            mutable: *mutable,
            inner: Box::new(subst_ty(inner, subst)),
        },
        Type::Fn {
            params,
            ret,
            effects,
        } => Type::Fn {
            params: params.iter().map(|a| subst_ty(a, subst)).collect(),
            ret: ret.as_ref().map(|r| Box::new(subst_ty(r, subst))),
            effects: effects.clone(),
        },
        Type::Tuple(ts) => Type::Tuple(ts.iter().map(|a| subst_ty(a, subst)).collect()),
    }
}

/// 型のパスに対応する宣言の引き当て結果。
#[derive(Debug, PartialEq, Eq)]
enum DeclFind<'a, T> {
    Found(&'a T),
    None,
    /// 完全一致がなく、末尾が一致する宣言が 2 件以上ある（どれか決められない）。
    Ambiguous,
}

/// 型のパスに対応する宣言を引く。リンク後はパスの先頭が修飾名（`app.b.Port`）に付け替えられており、
/// 宣言名も修飾名なので、まず全体の一致で引く（別モジュールの同名型を取り違えない）。
/// 修飾されていない名前は、末尾が一致する宣言が 1 件だけのときに限りその宣言とする。
/// 2 件以上は `Ambiguous`（黙って `None` にすると入口の検査が外れる fail-open になるので、呼び出し側が拒否する）。
fn decl_find<'a, T>(decls: &'a [T], path: &[String], get: impl Fn(&T) -> &str) -> DeclFind<'a, T> {
    let full = path.join(".");
    if let Some(d) = decls.iter().find(|d| get(d) == full) {
        return DeclFind::Found(d);
    }
    let Some(last) = path.last() else {
        return DeclFind::None;
    };
    let mut it = decls
        .iter()
        .filter(|d| get(d).rsplit('.').next() == Some(last.as_str()));
    match (it.next(), it.next()) {
        (Some(d), None) => DeclFind::Found(d),
        (Some(_), Some(_)) => DeclFind::Ambiguous,
        _ => DeclFind::None,
    }
}

pub(crate) fn decl_match<'a, T>(
    decls: &'a [T],
    path: &[String],
    get: impl Fn(&T) -> &str,
) -> Option<&'a T> {
    match decl_find(decls, path, get) {
        DeclFind::Found(d) => Some(d),
        _ => None,
    }
}

/// SIR の型から、元の宣言の型（篩型の検査記述子を作る入力）を作る。総称の利用者の型は `None`（JS 出力・Wasm 出力で共有）。
pub(crate) fn ast_of_sir_with(ea: &EntryAst, p: &Program, t: &Ty) -> Option<crate::ast::Type> {
    use crate::ast::Type;
    let path = |n: &str, args: Vec<Type>| Type::Path {
        path: n.split('.').map(String::from).collect(),
        args,
    };
    Some(match t {
        Ty::Int => path("Int", vec![]),
        Ty::Float => path("Float", vec![]),
        Ty::Bool => path("Bool", vec![]),
        Ty::Str => path("String", vec![]),
        Ty::Unit => path("Unit", vec![]),
        Ty::List(e) => path("List", vec![ast_of_sir_with(ea, p, e)?]),
        Ty::Tuple(ts) => Type::Tuple(
            ts.iter()
                .map(|x| ast_of_sir_with(ea, p, x))
                .collect::<Option<Vec<_>>>()?,
        ),
        Ty::Adt(id) => {
            let def = &p.types[*id];
            let name = def.name.as_str();
            let segs: Vec<String> = name.split('.').map(String::from).collect();
            if let Some(sd) = decl_match(&ea.structs, &segs, |d| &d.name) {
                if !sd.generics.is_empty() {
                    return None;
                }
                path(name, vec![])
            } else if let Some(ed) = decl_match(&ea.enums, &segs, |d| &d.name) {
                if !ed.generics.is_empty() {
                    return None;
                }
                path(name, vec![])
            } else if name == "Option" || name == "Result" {
                let TypeKind::Enum { variants } = &def.kind else {
                    return None;
                };
                let args = variants
                    .iter()
                    .filter(|v| v.name == "Some" || v.name == "Ok" || v.name == "Err")
                    .map(|v| v.fields.first().and_then(|x| ast_of_sir_with(ea, p, x)))
                    .collect::<Option<Vec<_>>>()?;
                path(name, args)
            } else {
                return None;
            }
        }
        _ => return None,
    })
}

/// 入口の引数の型に現れる篩型の名前と、末尾の一致で決められない型名（Wasm 出力が篩型の入口を拒否するのに使う）。
pub(crate) fn entry_refined(file: &crate::ast::File, func: &str) -> (Vec<String>, Vec<String>) {
    let mut ea = EntryAst {
        params: vec![],
        refined: vec![],
        structs: vec![],
        enums: vec![],
        check_names: vec![],
    };
    for i in &file.items {
        match i {
            crate::ast::Item::Type(t) => ea.refined.push((t.name.clone(), t.base.clone())),
            crate::ast::Item::Struct(d) => ea.structs.push(d.clone()),
            crate::ast::Item::Enum(d) => ea.enums.push(d.clone()),
            crate::ast::Item::Fn(d) if d.name == func => {
                ea.params = d.params.iter().map(|pa| pa.ty.clone()).collect();
            }
            _ => {}
        }
    }
    let mut visited = HashSet::new();
    let mut names = vec![];
    let mut ambiguous = vec![];
    for t in &ea.params.clone() {
        collect_refined(&ea, t, &mut visited, &mut names, &mut ambiguous);
    }
    (names, ambiguous)
}

/// 型の中に現れる篩型の名前を集める（構造体・列挙型の欄、型引数の中も辿る）。
pub(crate) fn collect_refined(
    ea: &EntryAst,
    t: &crate::ast::Type,
    visited: &mut HashSet<String>,
    out: &mut Vec<String>,
    amb: &mut Vec<String>,
) {
    use crate::ast::Type;
    match t {
        Type::Path { path, args } => {
            if path.is_empty() {
                return;
            }
            // 末尾の一致が 2 件以上で決められない型名は、入口の検査が黙って外れるので生成前に拒否する。
            let ambiguous =
                matches!(
                    decl_find(&ea.refined, path, |(n, _)| n),
                    DeclFind::Ambiguous
                ) || matches!(
                    decl_find(&ea.structs, path, |d| &d.name),
                    DeclFind::Ambiguous
                ) || matches!(decl_find(&ea.enums, path, |d| &d.name), DeclFind::Ambiguous);
            if ambiguous {
                let n = path.join(".");
                if !amb.contains(&n) {
                    amb.push(n);
                }
                return;
            }
            if let Some((name, base)) = decl_match(&ea.refined, path, |(n, _)| n) {
                if !out.contains(name) {
                    out.push(name.clone());
                }
                let base = base.clone();
                collect_refined(ea, &base, visited, out, amb);
                return;
            }
            if let Some(sd) = decl_match(&ea.structs, path, |d| &d.name) {
                let key = format!("{}:{args:?}", sd.name);
                if visited.insert(key) {
                    let subst: HashMap<String, Type> = sd
                        .generics
                        .iter()
                        .map(|g| g.name.clone())
                        .zip(args.iter().cloned())
                        .collect();
                    for f in &sd.fields {
                        collect_refined(ea, &subst_ty(&f.ty, &subst), visited, out, amb);
                    }
                }
                return;
            }
            if let Some(ed) = decl_match(&ea.enums, path, |d| &d.name) {
                let key = format!("{}:{args:?}", ed.name);
                if visited.insert(key) {
                    let subst: HashMap<String, Type> = ed
                        .generics
                        .iter()
                        .map(|g| g.name.clone())
                        .zip(args.iter().cloned())
                        .collect();
                    for v in &ed.variants {
                        for f in &v.fields {
                            collect_refined(ea, &subst_ty(f, &subst), visited, out, amb);
                        }
                    }
                }
                return;
            }
            for a in args {
                collect_refined(ea, a, visited, out, amb);
            }
        }
        Type::Ref { inner, .. } => collect_refined(ea, inner, visited, out, amb),
        Type::Fn { params, ret, .. } => {
            for a in params {
                collect_refined(ea, a, visited, out, amb);
            }
            if let Some(r) = ret {
                collect_refined(ea, r, visited, out, amb);
            }
        }
        Type::Tuple(ts) => {
            for a in ts {
                collect_refined(ea, a, visited, out, amb);
            }
        }
    }
}

/// 入口のファイルから `use` を `root` で辿って結び、入口 `func` の `.mjs` を `out` に書く（`sigil build --emit js`）。
///
/// 生成前の診断が一つでもあれば何も書かない。書き出しは同じ場所の一時ファイル経由で、成功したときだけ `out` を置き換える。
/// `trace_drops` の生成物だけが `host.traceDrop` を要求する（ADR 0039 決定 4）。
pub fn build_project(
    root: &Path,
    entry: &Path,
    func: &str,
    out: &Path,
    trace_drops: bool,
) -> Result<(), JsBuildError> {
    build_inner(root, entry, func, out, trace_drops, false)
}

/// `sigil build --emit js --ui`: 入口 `fn(UiRoot) -> Result<UiMount, UiError>`（効果 `dom` だけ）から、
/// `mount(rootElement, host)` を export する `.mjs` を `out` に書く（ADR 0040 決定 6）。診断・書き出しは `build_project` と同じ。
pub fn build_ui_project(
    root: &Path,
    entry: &Path,
    func: &str,
    out: &Path,
    trace_drops: bool,
) -> Result<(), JsBuildError> {
    build_inner(root, entry, func, out, trace_drops, true)
}

/// `--ui` の入口の署名の検査（生成前。ADR 0040 決定 6）。
pub(crate) fn check_ui_entry(d: &crate::ast::FnDecl) -> Result<(), String> {
    use crate::ast::{Effect, Type};
    let name = &d.name;
    let is = |t: &Type, n: &str| matches!(t, Type::Path { path, args } if path.len() == 1 && path[0] == n && args.is_empty());
    if !d.generics.is_empty() {
        return Err(format!("`--ui` の入口 {name} は総称関数にできない"));
    }
    if d.params.len() != 1 || !is(&d.params[0].ty, "UiRoot") {
        return Err(format!(
            "`--ui` の入口 {name} の引数は `UiRoot` の 1 つだけ（`fn(UiRoot) -> Result<UiMount, UiError>`）"
        ));
    }
    let ok_ret = matches!(
        &d.ret,
        Some(Type::Path { path, args })
            if path.len() == 1 && path[0] == "Result" && args.len() == 2
                && is(&args[0], "UiMount") && is(&args[1], "UiError")
    );
    if !ok_ret {
        return Err(format!(
            "`--ui` の入口 {name} の戻り値は `Result<UiMount, UiError>` でなければならない"
        ));
    }
    let dom_only = d.effects.len() == 1
        && matches!(&d.effects[0], Effect::Category(c) if c.len() == 1 && c[0] == "dom");
    if !dom_only {
        return Err(format!(
            "`--ui` の入口 {name} の効果は `dom` だけでなければならない"
        ));
    }
    Ok(())
}

fn build_inner(
    root: &Path,
    entry: &Path,
    func: &str,
    out: &Path,
    trace_drops: bool,
    ui: bool,
) -> Result<(), JsBuildError> {
    let opts = crate::effects::Options::default();
    let file = crate::project::link_project(root, entry, &opts)
        .map_err(|e| JsBuildError::Run(crate::exec::link_error(e, false)))?;
    if !file.module.targets.iter().any(|t| t == "browser") {
        return Err(JsBuildError::Unsupported(vec![
            "入口のモジュールの `targets` に `browser` が必要（ADR 0039 決定 1）".into(),
        ]));
    }
    if ui {
        let Some(d) = file.items.iter().find_map(|i| match i {
            crate::ast::Item::Fn(d) if d.name == func => Some(d),
            _ => None,
        }) else {
            return Err(JsBuildError::Run(RunError::Entry(format!(
                "関数 {func} がない"
            ))));
        };
        check_ui_entry(d).map_err(|m| JsBuildError::Run(RunError::Entry(m)))?;
        let typed = crate::check::typed_with(&file, &opts)
            .map_err(|e| JsBuildError::Run(RunError::Check(e)))?;
        let p = crate::lower::lower_ui(&typed, func)
            .map_err(|e| JsBuildError::Run(RunError::Unsupported(e.0)))?;
        if let Err(errs) = crate::verify::verify(&p) {
            return Err(JsBuildError::Internal(format!(
                "SIR の検証に失敗: {}",
                errs.join("; ")
            )));
        }
        let mut g = Gen::new(&p);
        g.trace_drops = trace_drops;
        g.ui_mode = true;
        // `client.fetch` の応答の篩型検査（ADR 0041 決定 2）に使う宣言。入口の引数は `UiRoot` だけなので検査の対象にならない。
        g.entry_ast = Some(std::rc::Rc::new(ui_decl_ast(&file)));
        g.run()?;
        let js = g.finish();
        return write_atomic(out, &js);
    }
    // 入口の引数の篩型条件は、入口を実行する前に `check` 関数で検査する（ADR 0039 決定 4）。
    // 戻り値の篩型は、値が入口の中で検査済みの形で作られるため、基底型の表現でそのまま渡す。
    let mut ea = EntryAst {
        params: vec![],
        refined: vec![],
        structs: vec![],
        enums: vec![],
        check_names: vec![],
    };
    for i in &file.items {
        match i {
            crate::ast::Item::Type(t) => ea.refined.push((t.name.clone(), t.base.clone())),
            crate::ast::Item::Struct(d) => ea.structs.push(d.clone()),
            crate::ast::Item::Enum(d) => ea.enums.push(d.clone()),
            crate::ast::Item::Fn(d) if d.name == func => {
                ea.params = d.params.iter().map(|pa| pa.ty.clone()).collect();
            }
            _ => {}
        }
    }
    let mut visited = HashSet::new();
    let mut check_names = vec![];
    let mut ambiguous = vec![];
    for t in &ea.params.clone() {
        collect_refined(&ea, t, &mut visited, &mut check_names, &mut ambiguous);
    }
    if !ambiguous.is_empty() {
        return Err(JsBuildError::Unsupported(
            ambiguous
                .iter()
                .map(|n| {
                    format!(
                        "入口の引数の型 `{n}` に対応する宣言が決められない（末尾が一致する宣言が 2 件以上ある）ので、入口の検査を付けられない。修飾した名前で書く"
                    )
                })
                .collect(),
        ));
    }
    ea.check_names = check_names;
    let typed = crate::check::typed_with(&file, &opts)
        .map_err(|e| JsBuildError::Run(RunError::Check(e)))?;
    if !file
        .items
        .iter()
        .any(|i| matches!(i, crate::ast::Item::Fn(d) if d.name == func))
    {
        return Err(JsBuildError::Run(RunError::Entry(format!(
            "関数 {func} がない"
        ))));
    }
    let p = crate::lower::lower_with_checks(&typed, func, &ea.check_names)
        .map_err(|e| JsBuildError::Run(RunError::Unsupported(e.0)))?;
    if let Err(errs) = crate::verify::verify(&p) {
        return Err(JsBuildError::Internal(format!(
            "SIR の検証に失敗: {}",
            errs.join("; ")
        )));
    }
    let mut g = Gen::new(&p);
    g.trace_drops = trace_drops;
    g.entry_ast = Some(std::rc::Rc::new(ea));
    g.run()?;
    let js = g.finish();
    write_atomic(out, &js)
}

/// SIR から `.mjs` の本文を作る（破棄トレースなし。入口の引数の篩型検査は `build_project` 経由でのみ付く）。
pub fn generate(p: &Program) -> Result<String, JsBuildError> {
    let mut g = Gen::new(p);
    g.run()?;
    Ok(g.finish())
}

fn write_atomic(out: &Path, text: &str) -> Result<(), JsBuildError> {
    let name = out
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "out.mjs".into());
    let tmp = out.with_file_name(format!(".{name}.{}.tmp", std::process::id()));
    std::fs::write(&tmp, text).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        JsBuildError::Internal(format!("{} に書けない: {e}", tmp.display()))
    })?;
    std::fs::rename(&tmp, out).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        JsBuildError::Internal(format!("{} に置けない: {e}", out.display()))
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Sc {
    Int,
    Float,
    Bool,
    Unit,
    Str,
    /// 集成値（組・利用者の構造体／列挙型・`Option`・`Result`）と `ParseError`。
    Agg,
    /// 関数値（名前つき関数・クロージャ）。JS では `{ f: 関数の番号, e: 環境の配列 または null }`。
    Fun,
}

/// 場所の解決結果。`cont[key]` がその場所の値（`cont` は局所の配列 `l`、または欄を持つ配列）。
struct PRef {
    cont: String,
    key: String,
    ty: Ty,
    /// 共有借用（`Ref`）の `Deref` を通ってスカラーの場所または参照の場所そのものに着いた（書き込みが元の変数に届かない）。
    via_ref: bool,
}

fn ty_name(t: &Ty) -> String {
    match t {
        Ty::Int => "Int".into(),
        Ty::Float => "Float".into(),
        Ty::Bool => "Bool".into(),
        Ty::Unit => "Unit".into(),
        Ty::Str => "String".into(),
        Ty::Bytes => "Bytes".into(),
        Ty::List(_) => "List".into(),
        Ty::Tuple(_) => "組".into(),
        Ty::Adt(_) => "構造体・列挙型".into(),
        Ty::Ref(i) => format!("&{}", ty_name(i)),
        Ty::MutRef(i) => format!("&mut {}", ty_name(i)),
        Ty::FnRef(..) => "関数型".into(),
        other => format!("{other:?}"),
    }
}

struct Gen<'a> {
    p: &'a Program,
    /// 生成する関数（入口が 0）。SIR の `FuncId` -> 生成物での番号。
    index: HashMap<FuncId, usize>,
    order: Vec<FuncId>,
    /// 依存元（呼び出し元の関数。診断に出す）。
    parent: HashMap<FuncId, FuncId>,
    /// 停止の地点（SIR の地点と、標準操作が上書きする種類）-> 生成物での番号。
    stops: BTreeMap<(StopId, String), usize>,
    uses_log: bool,
    /// 参照そのもの（`&mut T` の `{ c, k }`）を保つ文脈（参照を含む型の置き先）。それ以外の値の位置ではスカラーの指す先を読む。
    keep_mref: bool,
    /// 使った高階操作の枠（ランタイムの組み込み関数。生成物の関数の表の後ろに足す）。
    hof: BTreeSet<&'static str>,
    diags: Vec<String>,
    bodies: Vec<String>,
    /// 型記述子の表（0〜5 はスカラー）。生成物の `TYS`。
    descs: Vec<String>,
    desc_idx: HashMap<Ty, usize>,
    entry_params: Vec<usize>,
    entry_ret: usize,
    /// `String` を含む集成値を表示する（引用符つきの表示に Rust と同じ脱出の表が要る）。
    dbg_table: bool,
    /// `--trace-drops` の生成物か（`host.traceDrop` を要求し、破棄の記録を渡す）。
    trace_drops: bool,
    /// `--ui` の出力か（`mount(rootElement, host)` を export する。ADR 0040 決定 6）。
    ui_mode: bool,
    /// 入口の署名の元の宣言（篩型の入口検査用。`generate` 経由では無い）。
    entry_ast: Option<std::rc::Rc<EntryAst>>,
    /// 篩型の名前 -> `check` 関数の生成物での番号。
    check_index: HashMap<String, usize>,
    /// 入口の引数ごとの篩型検査の記述子の番号（検査が要らなければ -1）。
    entry_param_checks: Vec<i64>,
    /// 入口の引数の篩型検査の記述子の表（生成物の `ENTRY_CHECK_TYS`）。
    entry_check: super::check_desc::Table,
    /// 破棄の走査の型記述子の表（生成物の `DROP_TYS`。0 は葉）。
    drop_descs: Vec<String>,
    drop_idx: HashMap<Ty, usize>,
    /// 入口の戻り値の破棄の記述子の番号。
    entry_ret_drop: usize,
    /// クロージャの参照捕捉の環境の欄（クロージャの `FuncId`, 欄番号）。
    /// その欄には指す先の値ではなく場所への参照 `{ c, k }` を入れ、外側の変数の更新が届くようにする。
    capture_ref_fields: HashSet<(FuncId, usize)>,
}

const SCALAR_DESCS: [&str; 6] = [
    "{ k: \"int\" }",
    "{ k: \"float\" }",
    "{ k: \"bool\" }",
    "{ k: \"unit\" }",
    "{ k: \"str\" }",
    "{ k: \"perr\" }",
];

/// `String` の `{:?}` 表示が `\u{..}` に脱出するコードポイントの範囲（`[lo, hi, lo, hi, ...]`）。
/// 実行系の標準ライブラリの表から作るので、評価器の表示と同じ判定になる。
/// `List`・`Bytes`・文字列の補助操作の JS の式（`{0}`〜`{2}` は引数）と引数の個数。
fn coll_template(b: Builtin) -> Option<(&'static str, usize)> {
    use Builtin::*;
    Some(match b {
        ListNew => ("[]", 0),
        ListLen => ("BigInt({0}.length)", 1),
        ListIsEmpty => ("({0}.length === 0)", 1),
        ListGet => ("listGet({0}, {1})", 2),
        ListGetMut => ("listGetMut({0}, {1})", 2),
        ListPush => ("listPush({0}, {1})", 2),
        ListSumFloat => ("sumFloat({0})", 1),
        BytesNew => ("bNew()", 0),
        BytesWithCapacity => ("bNew()", 1),
        BytesFromList => ("bFromList({0})", 1),
        BytesLen => ("BigInt({0}.n)", 1),
        BytesIsEmpty => ("({0}.n === 0)", 1),
        BytesGet => ("bGet({0}, {1})", 2),
        BytesSet => ("bSet({0}, {1}, {2})", 3),
        BytesPush => ("bPush({0}, {1})", 2),
        BytesSlice => ("bSlice({0}, {1}, {2})", 3),
        BytesConcat => ("bConcat({0}, {1})", 2),
        CtEq => ("ctEq({0}, {1})", 2),
        // `Shared<Cell<T>>` は `{ x: { x: 値 } }`、`Cell<T>` は `{ x: 値 }`、`Shared<T>` は `{ x: 値 }`（`Shared` の複製は同じ実体を指す）。
        CellNew => ("{ x: {0} }", 1),
        SharedNew => ("{ x: {0}, rc: 1 }", 1),
        SharedGet => ("{0}.x.x", 1),
        SharedSet => ("({0}.x.x = {1}, null)", 2),
        BytesExtend => ("bExtend({0}, {1})", 2),
        BytesToStringUtf8 => ("bToStr({0})", 1),
        BytesPushU16Be => ("bPushN({0}, {1}, 2, false)", 2),
        BytesPushU32Be => ("bPushN({0}, {1}, 4, false)", 2),
        BytesPushU64Be => ("bPushN({0}, {1}, 8, false)", 2),
        BytesPushU32Le => ("bPushN({0}, {1}, 4, true)", 2),
        BytesReadU32Be => ("bReadU32Be({0}, {1})", 2),
        StrLines => ("strLines({0})", 1),
        StrAsBytes => ("strAsBytes({0})", 1),
        _ => return None,
    })
}

/// 式の雛形の `{n}` を引数で置き換える（引数の文字列の中身は再び走査しない）。
fn fill(tmpl: &str, xs: &[String]) -> String {
    let mut out = String::new();
    let b = tmpl.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'{' && i + 2 < b.len() && b[i + 2] == b'}' && b[i + 1].is_ascii_digit() {
            out.push_str(&xs[(b[i + 1] - b'0') as usize]);
            i += 3;
        } else {
            let ch = tmpl[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

fn debug_escape_ranges() -> &'static Vec<u32> {
    static R: OnceLock<Vec<u32>> = OnceLock::new();
    R.get_or_init(|| {
        let mut v: Vec<u32> = vec![];
        let mut cur: Option<(u32, u32)> = None;
        for cp in 0..=0x10FFFFu32 {
            let Some(c) = char::from_u32(cp) else {
                continue;
            };
            let esc = match c {
                '"' | '\\' | '\n' | '\r' | '\t' | '\0' => false,
                c if (c as u32) < 0x7f && (c as u32) >= 0x20 => false,
                c => format!("{:?}", c.to_string()).starts_with("\"\\u{"),
            };
            if esc {
                cur = match cur {
                    Some((lo, hi)) if hi + 1 == cp => Some((lo, cp)),
                    Some((lo, hi)) => {
                        v.push(lo);
                        v.push(hi);
                        Some((cp, cp))
                    }
                    None => Some((cp, cp)),
                };
            }
        }
        if let Some((lo, hi)) = cur {
            v.push(lo);
            v.push(hi);
        }
        v
    })
}

/// 参照捕捉の一時（lowering が非 `move` クロージャの捕捉のために作る `_t` の局所）が指す場所。
/// 局所が `_t` で、全体でちょうど 1 回だけ、`Rvalue::Ref(place)` で代入されているときに限る
/// （利用者の束縛した借用の局所・再代入される局所・別の代入や呼び出しの結果と共有される局所は対象にしない。
/// 取り違えると、捕捉が別の場所を指して黙って食い違う）。
fn unique_ref_source(func: &crate::ir::Func, local: usize) -> Option<Place> {
    if func.locals.get(local)?.name != "_t" {
        return None;
    }
    let mut src = None;
    let mut writes = 0;
    for b in &func.blocks {
        for st in &b.stmts {
            match st {
                Stmt::Assign(d, r) if d.base == local => {
                    writes += 1;
                    if let (Rvalue::Ref(s), true) = (r, d.proj.is_empty()) {
                        src = Some(s.clone());
                    }
                }
                _ => {}
            }
        }
        if let Term::Call { dest, .. } | Term::CheckedOp { dest, .. } = &b.term {
            if dest.base == local {
                writes += 1;
            }
        }
    }
    if writes == 1 {
        src
    } else {
        None
    }
}

impl<'a> Gen<'a> {
    fn new(p: &'a Program) -> Self {
        // 参照捕捉（`Rvalue::Ref` で作った局所を環境へ入れる欄）を先に洗い出す。
        // 既にある借用の複写を捕捉する欄（捕捉元が `&T`／`&mut T`）は対象でない。
        let mut capture_ref_fields = HashSet::new();
        for func in &p.funcs {
            for b in &func.blocks {
                for st in &b.stmts {
                    if let Stmt::Assign(_, Rvalue::MakeClosure(g, ops)) = st {
                        for (i, op) in ops.iter().enumerate() {
                            if let Operand::Copy(pl) | Operand::Move(pl) = op {
                                if pl.proj.is_empty() && unique_ref_source(func, pl.base).is_some()
                                {
                                    capture_ref_fields.insert((*g, i));
                                }
                            }
                        }
                    }
                }
            }
        }
        Gen {
            p,
            index: HashMap::new(),
            order: vec![],
            parent: HashMap::new(),
            stops: BTreeMap::new(),
            uses_log: false,
            keep_mref: false,
            hof: BTreeSet::new(),
            diags: vec![],
            bodies: vec![],
            descs: SCALAR_DESCS.iter().map(|s| s.to_string()).collect(),
            desc_idx: HashMap::new(),
            entry_params: vec![],
            entry_ret: 0,
            dbg_table: false,
            trace_drops: false,
            ui_mode: false,
            entry_ast: None,
            check_index: HashMap::new(),
            entry_param_checks: vec![],
            entry_check: Default::default(),
            drop_descs: vec!["{ k: \"leaf\" }".to_string()],
            drop_idx: HashMap::new(),
            entry_ret_drop: 0,
            capture_ref_fields,
        }
    }

    fn enqueue(&mut self, f: FuncId, from: Option<FuncId>) -> usize {
        if let Some(&i) = self.index.get(&f) {
            return i;
        }
        let i = self.order.len();
        self.index.insert(f, i);
        self.order.push(f);
        if let Some(from) = from {
            self.parent.insert(f, from);
        }
        i
    }

    /// 診断の前置き（関数名と、入口からの依存の経路）。
    fn at(&self, f: FuncId, line: Option<u32>) -> String {
        let mut chain = vec![self.p.funcs[f].name.clone()];
        let mut cur = f;
        while let Some(&up) = self.parent.get(&cur) {
            chain.push(self.p.funcs[up].name.clone());
            cur = up;
        }
        chain.reverse();
        let line = line.map(|l| format!("（{l} 行付近）")).unwrap_or_default();
        format!(
            "関数 `{}`{line}［入口からの呼び出し: {}］",
            self.p.funcs[f].name,
            chain.join(" → ")
        )
    }

    fn stop_line(&self, s: StopId) -> Option<u32> {
        self.p.stop_sites.get(s).map(|x| x.line)
    }

    fn unsupported(&mut self, f: FuncId, line: Option<u32>, what: String) {
        let d = format!("{}: {what}", self.at(f, line));
        if !self.diags.contains(&d) {
            self.diags.push(d);
        }
    }

    fn run(&mut self) -> Result<(), JsBuildError> {
        if let Some(m) = self.p.client_use().filter(|_| !self.ui_mode) {
            return Err(JsBuildError::Unsupported(vec![format!(
                "`std.web.client` は `--ui` の出力でだけ JS にできる（{m}。`sigil build --emit js --ui`。ADR 0041 決定 5）"
            )]));
        }
        if let Some(m) = self.p.ui_use().filter(|_| !self.ui_mode) {
            return Err(JsBuildError::Unsupported(vec![format!(
                "`std.ui` は `--ui` の出力でだけ JS にできる（{m}。`sigil build --emit js --ui`。ADR 0040 決定 6）"
            )]));
        }
        let entry = self.p.entry;
        self.enqueue(entry, None);
        if self.ui_mode {
            // 入口は `fn(UiRoot) -> Result<UiMount, UiError>`。値は `mount` が作る（境界の変換は行わない）。
            let mut i = 0;
            while i < self.order.len() {
                let fid = self.order[i];
                let body = self.gen_func(fid, i);
                self.bodies.push(body);
                i += 1;
            }
            return if self.diags.is_empty() {
                Ok(())
            } else {
                Err(JsBuildError::Unsupported(std::mem::take(&mut self.diags)))
            };
        }
        // 入口の型（境界の値は ADR 0039 決定 4。借用・関数値・段 3 の集合の外の型は拒否する）。
        {
            let p = self.p;
            let f = &p.funcs[entry];
            let mut bad = vec![];
            let mut params = vec![];
            for &pa in &f.params {
                let t = &f.locals[pa].ty;
                if !self.boundary_ty(t) {
                    bad.push(format!(
                        "入口の引数 `{}` の型 {}",
                        f.locals[pa].name,
                        ty_name(t)
                    ));
                } else {
                    params.push(self.desc(t));
                }
            }
            if !self.boundary_ty(&f.ret) {
                bad.push(format!("入口の戻り値の型 {}", ty_name(&f.ret)));
            } else {
                self.entry_ret = self.desc(&f.ret);
            }
            self.entry_params = params;
            for b in bad {
                self.unsupported(entry, None, format!("{b}は段 7 の対応集合の外"));
            }
        }
        // 入口の引数の篩型検査: `check` 関数を生成対象に入れ、引数ごとの検査の記述子を作る。
        if let Some(ea) = &self.entry_ast {
            let names = ea.check_names.clone();
            for name in &names {
                // `check` 関数は型名と同じ名前で、引数は `self` 1 個、戻りは `Option<基底型>`。
                let found = self.p.funcs.iter().rposition(|f| {
                    f.name == *name && f.params.len() == 1 && f.locals[f.params[0]].name == "self"
                });
                match found {
                    Some(fid) => {
                        let gi = self.enqueue(fid, Some(entry));
                        self.check_index.insert(name.clone(), gi);
                    }
                    None => {
                        self.unsupported(
                            entry,
                            None,
                            format!("篩型 {name} の check 関数が SIR にない"),
                        );
                    }
                }
            }
            let p = self.p;
            let f = &p.funcs[entry];
            let param_tys: Vec<Ty> = f.params.iter().map(|&pa| f.locals[pa].ty.clone()).collect();
            let ast_params = self.entry_ast.as_ref().unwrap().params.clone();
            self.entry_param_checks = ast_params
                .iter()
                .enumerate()
                .map(|(j, t)| {
                    let sir = param_tys.get(j).cloned().unwrap_or(Ty::Unit);
                    self.entry_check_desc(t, &sir)
                        .map(|x| x as i64)
                        .unwrap_or(-1)
                })
                .collect();
        }
        {
            let ret = self.p.funcs[entry].ret.clone();
            self.entry_ret_drop = self.drop_desc(&ret);
        }
        let mut i = 0;
        while i < self.order.len() {
            let fid = self.order[i];
            let body = self.gen_func(fid, i);
            self.bodies.push(body);
            i += 1;
        }
        if self.diags.is_empty() {
            Ok(())
        } else {
            Err(JsBuildError::Unsupported(std::mem::take(&mut self.diags)))
        }
    }

    /// 入口の引数・戻り値にできる型（借用を含まない値の型）。
    fn boundary_ty(&self, t: &Ty) -> bool {
        // 共有・可変の入れ物は入口の境界には出さない（生成前に拒否する。欄・要素に持つ型は `has_ref` が外す）。
        let bare = match t {
            Ty::Ref(x) | Ty::MutRef(x) => &**x,
            x => x,
        };
        !matches!(bare, Ty::Shared(_) | Ty::Cell(_))
            && self.sc(t).is_some()
            && !self.has_ref(t, &mut HashSet::new())
    }

    /// 型が借用か関数値を含むか（入口の引数・戻り値にはできない）。
    fn has_ref(&self, t: &Ty, vis: &mut HashSet<TypeId>) -> bool {
        match t {
            // 共有・可変の入れ物は、欄・要素に持てても入口の境界は渡れない（`conv` の import／export は拒否する）。
            Ty::Ref(_) | Ty::MutRef(_) | Ty::FnRef(..) | Ty::Shared(_) | Ty::Cell(_) => true,
            Ty::List(e) => self.has_ref(e, vis),
            Ty::Tuple(ts) => ts.iter().any(|x| self.has_ref(x, vis)),
            Ty::Adt(id) => {
                if !vis.insert(*id) {
                    return false;
                }
                match &self.p.types[*id].kind {
                    TypeKind::Struct { fields } => fields.iter().any(|(_, t)| self.has_ref(t, vis)),
                    TypeKind::Enum { variants } => variants
                        .iter()
                        .any(|v| v.fields.iter().any(|t| self.has_ref(t, vis))),
                }
            }
            _ => false,
        }
    }

    fn local_ty(&self, f: FuncId, l: usize) -> &Ty {
        &self.p.funcs[f].locals[l].ty
    }

    /// 型が出力器の対応集合か。集成値の欄・要素には借用を含められない。
    fn ty_ok(&self, t: &Ty, vis: &mut HashSet<TypeId>) -> bool {
        match t {
            Ty::Int | Ty::Float | Ty::Bool | Ty::Unit | Ty::Str | Ty::ParseError | Ty::Bytes => {
                true
            }
            Ty::List(e) => self.ty_ok(e, vis),
            // `std.ui` の値（中身は JS 側の不透明な値。型引数 `E` は消える）。
            Ty::Ui(..) => self.ui_mode,
            Ty::FnRef(ps, r) => ps.iter().all(|x| self.ty_ok(x, vis)) && self.ty_ok(r, vis),
            // `Option<&T>`（`List.get` など）のように、欄に借用を持つ値を許す。
            Ty::Ref(i) | Ty::MutRef(i) => self.ty_ok(i, vis),
            Ty::Shared(_) | Ty::Cell(_) => self.box_ok(t, vis),
            Ty::Tuple(ts) => ts.iter().all(|x| self.ty_ok(x, vis)),
            Ty::Adt(id) => {
                if !vis.insert(*id) {
                    return true;
                }
                let def = &self.p.types[*id];
                !def.secret
                    // `std.*` の構造体は対応外。ただし `Map`・`Set`（`std.core.map`、ADR 0107）は
                    // 一覧だけを持つ通常の構造体なので、欄の型を調べて対応集合に入れる。
                    && (!def.name.starts_with("std.") || def.name.starts_with("std.core.map."))
                    && match &def.kind {
                        TypeKind::Struct { fields } => {
                            fields.iter().all(|(_, t)| self.ty_ok(t, vis))
                        }
                        TypeKind::Enum { variants } => variants
                            .iter()
                            .all(|v| v.fields.iter().all(|t| self.ty_ok(t, vis))),
                    }
            }
            _ => false,
        }
    }

    /// `Cell<T>`・`Shared<T>`・`Shared<Cell<T>>` のうち、`T` がスカラ・`String`、または対応集合の構造体・列挙型・組・一覧・`Bytes` のもの。
    /// 中身の破棄は `dropVal` が最後の持ち主の破棄で行う。
    fn box_ok(&self, t: &Ty, vis: &mut HashSet<TypeId>) -> bool {
        // 中身はスカラ・String・対応集合の集成値、または別の箱（入れ子。ADR 0084 決定 1）。
        let x = match t {
            Ty::Shared(x) | Ty::Cell(x) => &**x,
            _ => return false,
        };
        match x {
            Ty::Int | Ty::Float | Ty::Bool | Ty::Unit | Ty::Str => true,
            Ty::Tuple(_) | Ty::Adt(_) | Ty::List(_) | Ty::Bytes => self.ty_ok(x, vis),
            Ty::Shared(_) | Ty::Cell(_) => self.box_ok(x, vis),
            _ => false,
        }
    }

    /// 型の分類（対応集合の外なら `None`）。共有借用は指す先の型の分類と同じ。
    fn sc(&self, t: &Ty) -> Option<Sc> {
        match t {
            Ty::Int => Some(Sc::Int),
            Ty::Bool => Some(Sc::Bool),
            Ty::Unit => Some(Sc::Unit),
            Ty::Float => Some(Sc::Float),
            Ty::Str => Some(Sc::Str),
            Ty::ParseError | Ty::Tuple(_) | Ty::Adt(_) | Ty::List(_) | Ty::Bytes | Ty::Ui(..) => {
                self.ty_ok(t, &mut HashSet::new()).then_some(Sc::Agg)
            }
            Ty::FnRef(..) => self.ty_ok(t, &mut HashSet::new()).then_some(Sc::Fun),
            // `Shared<Cell<T>>`・`Cell<T>`・`Shared<T>` は、局所・構造体の欄・一覧の要素・捕捉に持てる（`ty_ok` が同じ `box_ok` で許す）。
            // 入口の境界には出せない（`has_ref` が箱を含む型を外す）。入れ子は `box_ok` が許す（ADR 0084 決定 1）。
            Ty::Shared(_) | Ty::Cell(_) => self.box_ok(t, &mut HashSet::new()).then_some(Sc::Agg),
            Ty::Ref(inner) => self.sc(inner),
            // `&mut` は場所への参照 `{ c, k }`（持ち主と鍵。指す先は `c[k]`）。
            Ty::MutRef(inner) => self.ty_ok(inner, &mut HashSet::new()).then_some(Sc::Agg),
            _ => None,
        }
    }

    /// 型記述子の番号（借用は指す先の型）。
    fn desc(&mut self, t: &Ty) -> usize {
        match t {
            Ty::Int => 0,
            Ty::Float => 1,
            Ty::Bool => 2,
            Ty::Unit => 3,
            Ty::Str => 4,
            Ty::ParseError => 5,
            Ty::Ref(i) => self.desc(i),
            Ty::FnRef(..) => {
                if let Some(&k) = self.desc_idx.get(t) {
                    return k;
                }
                let k = self.descs.len();
                self.desc_idx.insert(t.clone(), k);
                self.descs.push("{ k: \"fn\" }".to_string());
                k
            }
            Ty::MutRef(i) => {
                let e = self.desc(i);
                if let Some(&k) = self.desc_idx.get(t) {
                    return k;
                }
                let k = self.descs.len();
                self.desc_idx.insert(t.clone(), k);
                self.descs.push(format!("{{ k: \"mref\", e: {e} }}"));
                k
            }
            _ => {
                if let Some(&i) = self.desc_idx.get(t) {
                    return i;
                }
                let i = self.descs.len();
                self.desc_idx.insert(t.clone(), i);
                self.descs.push(String::new());
                let list = |xs: Vec<usize>| {
                    xs.iter()
                        .map(|x| x.to_string())
                        .collect::<Vec<_>>()
                        .join(", ")
                };
                let js = match t {
                    Ty::Tuple(ts) => {
                        let es: Vec<usize> = ts.iter().map(|x| self.desc(x)).collect();
                        format!("{{ k: \"tuple\", e: [{}] }}", list(es))
                    }
                    Ty::List(e) => {
                        let e = self.desc(e);
                        format!("{{ k: \"list\", e: {e} }}")
                    }
                    Ty::Bytes => "{ k: \"bytes\" }".to_string(),
                    Ty::Shared(x) => {
                        let e = self.desc(x);
                        format!("{{ k: \"shared\", e: {e} }}")
                    }
                    Ty::Cell(x) => {
                        let e = self.desc(x);
                        format!("{{ k: \"cell\", e: {e} }}")
                    }
                    Ty::Adt(id) => {
                        let p = self.p;
                        let def = &p.types[*id];
                        match &def.kind {
                            TypeKind::Struct { fields } => {
                                let es: Vec<usize> =
                                    fields.iter().map(|(_, t)| self.desc(t)).collect();
                                let names: Vec<String> =
                                    fields.iter().map(|(n, _)| js_str(n)).collect();
                                format!(
                                    "{{ k: \"struct\", n: {}, fn: [{}], e: [{}] }}",
                                    js_str(&def.name),
                                    names.join(", "),
                                    list(es)
                                )
                            }
                            TypeKind::Enum { variants } => {
                                let mut vs = vec![];
                                for v in variants {
                                    let es: Vec<usize> =
                                        v.fields.iter().map(|t| self.desc(t)).collect();
                                    vs.push(format!(
                                        "{{ n: {}, e: [{}] }}",
                                        js_str(&v.name),
                                        list(es)
                                    ));
                                }
                                let opt = def.name == "Option" || def.name == "Result";
                                format!(
                                    "{{ k: \"enum\", n: {}, opt: {opt}, v: [{}] }}",
                                    js_str(&def.name),
                                    vs.join(", ")
                                )
                            }
                        }
                    }
                    _ => "{ k: \"unit\" }".into(),
                };
                self.descs[i] = js;
                i
            }
        }
    }

    /// 型の中に `String` があるか（引用符つきの表示の脱出表が要るか）。
    fn has_str(&self, t: &Ty, vis: &mut HashSet<TypeId>) -> bool {
        match t {
            Ty::Str => true,
            Ty::Tuple(ts) => ts.iter().any(|x| self.has_str(x, vis)),
            Ty::List(e) => self.has_str(e, vis),
            Ty::Ref(i) | Ty::MutRef(i) => self.has_str(i, vis),
            Ty::Shared(i) | Ty::Cell(i) => self.has_str(i, vis),
            Ty::Adt(id) => {
                if !vis.insert(*id) {
                    return false;
                }
                match &self.p.types[*id].kind {
                    TypeKind::Struct { fields } => fields.iter().any(|(_, t)| self.has_str(t, vis)),
                    TypeKind::Enum { variants } => variants
                        .iter()
                        .any(|v| v.fields.iter().any(|t| self.has_str(t, vis))),
                }
            }
            _ => false,
        }
    }

    /// 場所を `cont[key]` の形に解決する（欄・腕の射影を型でたどる。共有借用の `Deref` は値そのもの）。
    fn resolve(&mut self, f: FuncId, pl: &Place) -> Option<PRef> {
        let p = self.p;
        let mut ty = p.funcs[f].locals[pl.base].ty.clone();
        let mut cont = "l".to_string();
        let mut key = pl.base.to_string();
        let mut variant: Option<usize> = None;
        let mut via_ref = false;
        let mut last_deref_ref = false;
        // クロージャの参照捕捉（`_env.*.<欄>.*`）: 環境の欄には場所への参照 `{ c, k }` が入っており、
        // 指す先は元の場所そのもの（読みも書きも外側の変数に届く）。
        let mut proj: &[Proj] = &pl.proj;
        if p.funcs[f].locals[pl.base].name == "_env" {
            if let [Proj::Deref, Proj::Field(i), Proj::Deref, rest @ ..] = pl.proj.as_slice() {
                if self.capture_ref_fields.contains(&(f, *i)) {
                    if let Ty::Ref(env) = &ty {
                        if let Ty::Tuple(ts) = &**env {
                            if let Some(Ty::Ref(inner)) = ts.get(*i) {
                                cont = format!("l[{}][{i}].c", pl.base);
                                key = format!("l[{}][{i}].k", pl.base);
                                ty = (**inner).clone();
                                proj = rest;
                            }
                        }
                    }
                }
            }
        }
        for pr in proj {
            if !matches!(pr, Proj::Deref) {
                last_deref_ref = false;
            }
            // 参照の局所に対する腕・欄の射影は、評価器と同じく指す先へ自動でたどる（共有借用は値そのもの）。
            if !matches!(pr, Proj::Deref) {
                loop {
                    match &ty {
                        Ty::Ref(inner) => {
                            let t = (**inner).clone();
                            ty = t;
                        }
                        Ty::MutRef(inner) => {
                            let t = (**inner).clone();
                            (cont, key) = (format!("{cont}[{key}].c"), format!("{cont}[{key}].k"));
                            ty = t;
                        }
                        _ => break,
                    }
                }
            }
            let next: Option<(Ty, bool)> = match pr {
                Proj::Deref => match &ty {
                    Ty::Ref(inner) => {
                        if self.sc(inner) != Some(Sc::Agg) {
                            via_ref = true;
                        }
                        last_deref_ref = true;
                        ty = (**inner).clone();
                        continue;
                    }
                    // `&mut` は `{ c, k }`（持ち主と鍵）。指す先は `c[k]`。
                    Ty::MutRef(inner) => {
                        let t = (**inner).clone();
                        (cont, key) = (format!("{cont}[{key}].c"), format!("{cont}[{key}].k"));
                        ty = t;
                        continue;
                    }
                    _ => None,
                },
                Proj::Downcast(v) => match &ty {
                    Ty::Adt(id) if matches!(p.types[*id].kind, TypeKind::Enum { .. }) => {
                        variant = Some(*v);
                        continue;
                    }
                    _ => None,
                },
                Proj::Field(i) => match (&ty, variant) {
                    (Ty::Tuple(ts), None) => ts.get(*i).map(|t| (t.clone(), false)),
                    (Ty::Adt(id), None) => match &p.types[*id].kind {
                        TypeKind::Struct { fields } => {
                            fields.get(*i).map(|(_, t)| (t.clone(), false))
                        }
                        _ => None,
                    },
                    (Ty::Adt(id), Some(v)) => match &p.types[*id].kind {
                        TypeKind::Enum { variants } => variants
                            .get(v)
                            .and_then(|vd| vd.fields.get(*i))
                            .map(|t| (t.clone(), true)),
                        _ => None,
                    },
                    _ => None,
                },
            };
            let Some((nty, is_enum)) = next else {
                self.unsupported(f, None, format!("場所 {pl}（型 {}）の射影", ty_name(&ty)));
                return None;
            };
            let Proj::Field(i) = pr else { return None };
            cont = format!("{cont}[{key}]{}", if is_enum { ".f" } else { "" });
            key = i.to_string();
            ty = nty;
            variant = None;
        }
        Some(PRef {
            cont,
            key,
            ty,
            via_ref: via_ref || last_deref_ref,
        })
    }

    /// 被演算子の式・分類・型。`view` なら集成値の `Copy` でも複製しない（借用の受け手など、読むだけの使い方）。
    fn operand_full(&mut self, f: FuncId, op: &Operand, view: bool) -> Option<(String, Sc, Ty)> {
        match op {
            Operand::Copy(pl) | Operand::Move(pl) => {
                let r = self.resolve(f, pl)?;
                let Some(sc) = self.sc(&r.ty) else {
                    self.unsupported(
                        f,
                        None,
                        format!("場所 {pl}（型 {}）の読み取り", ty_name(&r.ty)),
                    );
                    return None;
                };
                let read = format!("{}[{}]", r.cont, r.key);
                // 読み取り（標準操作の受け手・clone・借用）では `&mut T`（内部表現 `{ c, k }`）を指す先の値へたどる。
                // `&&mut T` のような入れ子でも、共有借用は値そのものなので同じくたどる。
                if view {
                    let mut t = &r.ty;
                    while let Ty::Ref(inner) = t {
                        t = inner;
                    }
                    if let Ty::MutRef(inner) = t {
                        if let Some(isc) = self.sc(inner) {
                            return Some((format!("{read}.c[{read}.k]"), isc, (**inner).clone()));
                        }
                    }
                }
                // 値の位置（演算・分岐・値の引数・要素・戻り値）では、スカラーの `&mut T` を指す先の値として読む。
                if !self.keep_mref {
                    let mut t = &r.ty;
                    while let Ty::Ref(inner) = t {
                        t = inner;
                    }
                    if let Ty::MutRef(inner) = t {
                        if let Some(isc) = self.sc(inner).filter(|k| *k != Sc::Agg) {
                            return Some((format!("{read}.c[{read}.k]"), isc, (**inner).clone()));
                        }
                    }
                }
                let owned_agg = sc == Sc::Agg && !matches!(r.ty, Ty::Ref(_) | Ty::MutRef(_));
                let js = if sc == Sc::Fun
                    && !view
                    && matches!(r.ty, Ty::FnRef(..))
                    && matches!(op, Operand::Move(_))
                {
                    // 関数値の移動は移動元を空にする（評価器の `Move` と同じ）。
                    format!("mv({}, {})", r.cont, r.key)
                } else if sc == Sc::Fun && !view && matches!(op, Operand::Copy(_)) {
                    // 関数値の複写は環境を共有する（評価器の Rc と同じく、最後の所有者が破棄を記録する）。
                    format!("copyFn({read})")
                } else if owned_agg && matches!(op, Operand::Move(_)) {
                    format!("mv({}, {})", r.cont, r.key)
                } else if owned_agg && !view && !matches!(r.ty, Ty::Ui(..)) {
                    let d = self.desc(&r.ty);
                    format!("conv({d}, {read}, 3)")
                } else {
                    read
                };
                Some((js, sc, r.ty))
            }
            Operand::Const(Const::Int(n)) => Some((format!("({n}n)"), Sc::Int, Ty::Int)),
            Operand::Const(Const::Bool(b)) => Some((b.to_string(), Sc::Bool, Ty::Bool)),
            Operand::Const(Const::Unit) => Some(("null".into(), Sc::Unit, Ty::Unit)),
            Operand::Const(Const::Float(x)) => Some((float_lit(*x), Sc::Float, Ty::Float)),
            Operand::Const(Const::Str(i)) => match self.p.strings.get(*i) {
                Some(t) => Some((js_str(t), Sc::Str, Ty::Str)),
                None => {
                    self.unsupported(f, None, "文字列表の範囲外".into());
                    None
                }
            },
            Operand::Const(Const::Fn(g)) => {
                let p = self.p;
                let callee = &p.funcs[*g];
                let ty = Ty::FnRef(
                    callee
                        .params
                        .iter()
                        .map(|&l| callee.locals[l].ty.clone())
                        .collect(),
                    Box::new(callee.ret.clone()),
                );
                let gi = self.enqueue(*g, Some(f));
                Some((format!("{{ f: {gi}, e: null }}"), Sc::Fun, ty))
            }
        }
    }

    fn operand(&mut self, f: FuncId, op: &Operand) -> Option<(String, Sc)> {
        self.operand_full(f, op, false).map(|(x, s, _)| (x, s))
    }

    /// 借用を含む型の位置（借用の引数・欄）では `&mut T` の場所参照を保って読む。
    fn operand_keep(&mut self, f: FuncId, op: &Operand, keep: bool) -> Option<(String, Sc)> {
        let old = self.keep_mref;
        self.keep_mref = keep;
        let r = self.operand(f, op);
        self.keep_mref = old;
        r
    }

    fn view(&mut self, f: FuncId, op: &Operand) -> Option<(String, Sc)> {
        self.operand_full(f, op, true).map(|(x, s, _)| (x, s))
    }

    /// 呼び出し・算術の結果の置き先（欄を持たない局所だけ）。
    fn dest(&mut self, f: FuncId, pl: &Place) -> Option<usize> {
        if pl.proj.is_empty() && self.sc(self.local_ty(f, pl.base)).is_some() {
            Some(pl.base)
        } else {
            let t = self.local_ty(f, pl.base).clone();
            self.unsupported(f, None, format!("場所 {pl}（型 {}）への代入", ty_name(&t)));
            None
        }
    }

    /// 呼び出しの結果の置き先の古い値の破棄の記述子（トレースなしでは葉）。
    fn dest_drop(&mut self, f: FuncId, dest: &Place) -> usize {
        if self.real_drops() {
            let ty = self.local_ty(f, dest.base).clone();
            self.drop_desc(&ty)
        } else {
            0
        }
    }

    /// 破棄を実行する生成物か（`--trace-drops` の記録、または `--ui` の `UiMount` の cleanup）。
    fn real_drops(&self) -> bool {
        self.trace_drops || self.ui_mode
    }

    fn stop_idx(&mut self, s: StopId) -> usize {
        self.stop_idx_kind(s, "")
    }

    /// `kind` が空でなければ、その種類で停止を報告する（`List.sum` の桁あふれなど、標準操作が地点の種類を上書きする停止）。
    fn stop_idx_kind(&mut self, s: StopId, kind: &str) -> usize {
        let n = self.stops.len();
        *self.stops.entry((s, kind.to_string())).or_insert(n)
    }

    /// 参照捕捉の局所（`Rvalue::Ref(place)` で作られたもの）が指す場所への参照 `{ c, k }` の式。
    fn ref_place_js(&mut self, f: FuncId, pl: &Place) -> Option<String> {
        if !pl.proj.is_empty() {
            return None;
        }
        let target = unique_ref_source(&self.p.funcs[f], pl.base);
        let src = target?;
        let r = self.resolve(f, &src)?;
        if let Ty::MutRef(_) = &r.ty {
            let read = format!("{}[{}]", r.cont, r.key);
            return Some(format!("{{ c: {read}.c, k: {read}.k }}"));
        }
        Some(format!("{{ c: {}, k: {} }}", r.cont, r.key))
    }

    fn rvalue(&mut self, f: FuncId, r: &Rvalue) -> Option<String> {
        match r {
            Rvalue::Use(o) => self.operand(f, o).map(|x| x.0),
            Rvalue::Unary(op, o) => {
                let (x, s) = self.operand(f, o)?;
                match (op, s) {
                    (UnOp::Not, Sc::Bool) => Some(format!("!{x}")),
                    (UnOp::BitNot, Sc::Int) => Some(format!("(~{x})")),
                    (UnOp::NegFloat, Sc::Float) => Some(format!("(-{x})")),
                    _ => {
                        self.unsupported(f, None, format!("単項演算 {op:?}（この型の組）"));
                        None
                    }
                }
            }
            Rvalue::Binary(op, a, b) => {
                let (x, sa) = self.operand(f, a)?;
                let (y, sb) = self.operand(f, b)?;
                if sa == Sc::Agg || sb == Sc::Agg {
                    self.unsupported(
                        f,
                        None,
                        format!("集成値の 2 項演算 {op:?}（段 7 の対応集合の外）"),
                    );
                    return None;
                }
                if sa == Sc::Str && sb == Sc::Str {
                    // String の比較はスカラー列の辞書順（UTF-16 の既定比較を使わない）。
                    let ord = match op {
                        BinOp::Lt => Some("<"),
                        BinOp::Le => Some("<="),
                        BinOp::Gt => Some(">"),
                        BinOp::Ge => Some(">="),
                        _ => None,
                    };
                    if let Some(o) = ord {
                        return Some(format!("(cmpStr({x}, {y}) {o} 0)"));
                    }
                    if *op == BinOp::Add {
                        return Some(format!("({x} + {y})"));
                    }
                }
                let js = match (op, sa, sb) {
                    (BinOp::Eq, a, b) if a == b => Some("==="),
                    (BinOp::Ne, a, b) if a == b => Some("!=="),
                    (BinOp::Add, Sc::Float, Sc::Float) => Some("+"),
                    (BinOp::Sub, Sc::Float, Sc::Float) => Some("-"),
                    (BinOp::Mul, Sc::Float, Sc::Float) => Some("*"),
                    (BinOp::Div, Sc::Float, Sc::Float) => Some("/"),
                    (BinOp::Rem, Sc::Float, Sc::Float) => Some("%"),
                    (BinOp::Lt, Sc::Int | Sc::Float, Sc::Int | Sc::Float) if sa == sb => Some("<"),
                    (BinOp::Le, Sc::Int | Sc::Float, Sc::Int | Sc::Float) if sa == sb => Some("<="),
                    (BinOp::Gt, Sc::Int | Sc::Float, Sc::Int | Sc::Float) if sa == sb => Some(">"),
                    (BinOp::Ge, Sc::Int | Sc::Float, Sc::Int | Sc::Float) if sa == sb => Some(">="),
                    (BinOp::BitAnd, Sc::Int, Sc::Int) => Some("&"),
                    (BinOp::BitOr, Sc::Int, Sc::Int) => Some("|"),
                    (BinOp::BitXor, Sc::Int, Sc::Int) => Some("^"),
                    _ => None,
                };
                match js {
                    Some(j) => Some(format!("({x} {j} {y})")),
                    None => {
                        self.unsupported(
                            f,
                            None,
                            format!("2 項演算 {op:?}（この型の組は段 7 の対応集合の外）"),
                        );
                        None
                    }
                }
            }
            Rvalue::Ref(pl) => {
                // 共有借用は指す先の値そのもの（読み取り専用。所有権は複製しない）。
                // 借用先が `&mut T` の場所なら、再借用として指す先の値を読む。
                let r = self.resolve(f, pl)?;
                if self.sc(&r.ty).is_none() {
                    self.unsupported(f, None, format!("{} への借用", ty_name(&r.ty)));
                    return None;
                }
                let read = format!("{}[{}]", r.cont, r.key);
                let mut t = &r.ty;
                while let Ty::Ref(inner) = t {
                    t = inner;
                }
                if let Ty::MutRef(_) = t {
                    return Some(format!("{read}.c[{read}.k]"));
                }
                Some(read)
            }
            Rvalue::RefMut(pl) => {
                // 排他借用は場所への参照 `{ c, k }`（指す先は `c[k]`。書き込みが元の場所に届く）。
                // 借用先が既に `&mut T` なら再借用として同じ場所を指す。
                let r = self.resolve(f, pl)?;
                if self.sc(&r.ty).is_none() {
                    self.unsupported(f, None, format!("{} への排他借用", ty_name(&r.ty)));
                    return None;
                }
                if let Ty::MutRef(_) = &r.ty {
                    let read = format!("{}[{}]", r.cont, r.key);
                    return Some(format!("{{ c: {read}.c, k: {read}.k }}"));
                }
                Some(format!("{{ c: {}, k: {} }}", r.cont, r.key))
            }
            Rvalue::Aggregate(kind, ops) => {
                let field_tys: Vec<Ty> = match kind {
                    AggKind::Struct(id) => match &self.p.types[*id].kind {
                        TypeKind::Struct { fields } => {
                            fields.iter().map(|(_, t)| t.clone()).collect()
                        }
                        _ => vec![],
                    },
                    AggKind::Variant(id, arm) => match &self.p.types[*id].kind {
                        TypeKind::Enum { variants } => variants
                            .get(*arm)
                            .map(|v| v.fields.clone())
                            .unwrap_or_default(),
                        _ => vec![],
                    },
                    AggKind::Tuple => vec![],
                };
                let mut xs = vec![];
                let mut ok = true;
                for (i, o) in ops.iter().enumerate() {
                    let keep = field_tys
                        .get(i)
                        .is_some_and(|t| self.has_ref(t, &mut HashSet::new()));
                    match self.operand_keep(f, o, keep) {
                        Some((x, _)) => xs.push(x),
                        None => ok = false,
                    }
                }
                if !ok {
                    return None;
                }
                Some(match kind {
                    AggKind::Tuple | AggKind::Struct(_) => format!("[{}]", xs.join(", ")),
                    AggKind::Variant(_, arm) => format!("{{ a: {arm}, f: [{}] }}", xs.join(", ")),
                })
            }
            Rvalue::Clone(o, ty) => {
                // 値渡しの型の `.clone()` は同じ値（文字列は不変）。集成値は型記述子に従って深く複製する。
                match self.sc(ty) {
                    Some(Sc::Agg) => {
                        let (x, _) = self.view(f, o)?;
                        let d = self.desc(ty);
                        Some(format!("conv({d}, {x}, 2)"))
                    }
                    Some(_) => self.view(f, o).map(|x| x.0),
                    _ => {
                        self.unsupported(f, None, format!("{} の clone", ty_name(ty)));
                        None
                    }
                }
            }
            Rvalue::Discriminant(o) => {
                let (x, s) = self.view(f, o)?;
                if s != Sc::Agg {
                    self.unsupported(f, None, "列挙型以外の腕の判別".into());
                    return None;
                }
                Some(format!("BigInt({x}.a)"))
            }
            Rvalue::MakeClosure(g, ops) => {
                let gi = self.enqueue(*g, Some(f));
                let mut xs = vec![];
                let mut ok = true;
                for (i, o) in ops.iter().enumerate() {
                    // 参照捕捉の欄には指す先の値ではなく場所への参照を入れる（外側の変数の更新が届く）。
                    if self.capture_ref_fields.contains(&(*g, i)) {
                        match o {
                            Operand::Copy(pl) | Operand::Move(pl) => {
                                match self.ref_place_js(f, pl) {
                                    Some(x) => xs.push(x),
                                    None => ok = false,
                                }
                            }
                            _ => ok = false,
                        }
                        continue;
                    }
                    let keep = match self.p.funcs[*g].params.first() {
                        Some(&pa) => match &self.p.funcs[*g].locals[pa].ty {
                            Ty::Ref(env) => match &**env {
                                Ty::Tuple(ts) => ts
                                    .get(i)
                                    .is_some_and(|t| self.has_ref(t, &mut HashSet::new())),
                                _ => false,
                            },
                            _ => false,
                        },
                        None => false,
                    };
                    match self.operand_keep(f, o, keep) {
                        Some((x, _)) => xs.push(x),
                        None => ok = false,
                    }
                }
                if !ok {
                    return None;
                }
                Some(format!("{{ f: {gi}, e: mkEnv([{}]) }}", xs.join(", ")))
            }
            Rvalue::GlobalRef(_) => {
                self.unsupported(f, None, "大域".into());
                None
            }
        }
    }

    /// 破棄の走査の型記述子の番号。構造体だけが記録の対象で、欄・要素・腕の中身を宣言順にたどる。
    /// 借用・関数値の環境・スカラーは葉（関数値の環境は生成物の `ENV_DROP` でたどる）。
    fn drop_desc(&mut self, t: &Ty) -> usize {
        match t {
            Ty::Tuple(ts) => {
                if let Some(&i) = self.drop_idx.get(t) {
                    return i;
                }
                let i = self.drop_descs.len();
                self.drop_idx.insert(t.clone(), i);
                self.drop_descs.push(String::new());
                let es: Vec<String> = ts.iter().map(|x| self.drop_desc(x).to_string()).collect();
                self.drop_descs[i] = format!("{{ k: \"tuple\", e: [{}] }}", es.join(", "));
                i
            }
            Ty::List(e) => {
                if let Some(&i) = self.drop_idx.get(t) {
                    return i;
                }
                let i = self.drop_descs.len();
                self.drop_idx.insert(t.clone(), i);
                self.drop_descs.push(String::new());
                let e = self.drop_desc(e);
                self.drop_descs[i] = format!("{{ k: \"list\", e: {e} }}");
                i
            }
            Ty::Adt(id) => {
                if let Some(&i) = self.drop_idx.get(t) {
                    return i;
                }
                let i = self.drop_descs.len();
                self.drop_idx.insert(t.clone(), i);
                self.drop_descs.push(String::new());
                let p = self.p;
                let js = match &p.types[*id].kind {
                    TypeKind::Struct { fields } => {
                        if self.has_str(t, &mut HashSet::new()) {
                            self.dbg_table = true;
                        }
                        let show = self.desc(t);
                        let es: Vec<String> = fields
                            .iter()
                            .map(|(_, x)| self.drop_desc(x).to_string())
                            .collect();
                        format!("{{ k: \"struct\", s: {show}, e: [{}] }}", es.join(", "))
                    }
                    TypeKind::Enum { variants } => {
                        let vs: Vec<String> = variants
                            .iter()
                            .map(|v| {
                                let es: Vec<String> = v
                                    .fields
                                    .iter()
                                    .map(|x| self.drop_desc(x).to_string())
                                    .collect();
                                format!("[{}]", es.join(", "))
                            })
                            .collect();
                        format!("{{ k: \"enum\", v: [{}] }}", vs.join(", "))
                    }
                };
                self.drop_descs[i] = js;
                i
            }
            Ty::FnRef(..) => {
                if let Some(&i) = self.drop_idx.get(t) {
                    return i;
                }
                let i = self.drop_descs.len();
                self.drop_idx.insert(t.clone(), i);
                self.drop_descs.push("{ k: \"fn\" }".to_string());
                i
            }
            // `Shared` は参照数が 0 になる最後の持ち主の破棄で中身を破棄し、`Cell` は持ち主の破棄で中身を破棄する。
            // 中身が破棄の記録を持たない型なら、観測できる違いがないので記述子を作らない。
            Ty::Shared(x) | Ty::Cell(x) => {
                if let Some(&i) = self.drop_idx.get(t) {
                    return i;
                }
                let e = self.drop_desc(x);
                if e == 0 {
                    return 0;
                }
                let i = self.drop_descs.len();
                self.drop_idx.insert(t.clone(), i);
                let k = if matches!(t, Ty::Shared(_)) {
                    "shared"
                } else {
                    "cell"
                };
                self.drop_descs.push(format!("{{ k: \"{k}\", e: {e} }}"));
                i
            }
            // `UiMount` の破棄は DOM の切り離しを伴う cleanup（ADR 0040 決定 3）。
            Ty::Ui(crate::ir::UiKind::Mount, _) => {
                if let Some(&i) = self.drop_idx.get(t) {
                    return i;
                }
                let i = self.drop_descs.len();
                self.drop_idx.insert(t.clone(), i);
                self.drop_descs.push("{ k: \"mount\" }".to_string());
                i
            }
            _ => 0,
        }
    }

    /// 入口の引数の篩型検査の記述子の番号（篩型を含まなければ `None`）。
    /// `t` は元の宣言の型、`sir` は対応する SIR の型（篩型は基底型に消えている）。
    fn entry_check_desc(&mut self, t: &crate::ast::Type, sir: &Ty) -> Option<usize> {
        let ea = self.entry_ast.clone()?;
        // 木の辿り方は Wasm 出力と共有（`check_desc`）。表は辿る間だけ取り出す（書式の節が `self` を使うため）。
        let mut tbl = std::mem::take(&mut self.entry_check);
        let r = tbl.desc(&ea, self.p, self, t, sir);
        self.entry_check = tbl;
        r
    }

    fn gen_func(&mut self, fid: FuncId, idx: usize) -> String {
        let p = self.p;
        let func = &p.funcs[fid];
        // 局所の型の走査（使われなくても閉包内の未対応は拒否する）。
        for (i, l) in func.locals.iter().enumerate() {
            if self.sc(&l.ty).is_none() {
                let m = format!(
                    "局所 `{}`（_{i}）の型 {} は段 7 の対応集合の外",
                    l.name,
                    ty_name(&l.ty)
                );
                self.unsupported(fid, None, m);
            }
        }
        if self.sc(&func.ret).is_none() {
            let m = format!("戻り値の型 {} は段 7 の対応集合の外", ty_name(&func.ret));
            self.unsupported(fid, None, m);
        }
        let nblocks = func.blocks.len();
        let mut s = String::new();
        s.push_str(&format!(
            "function f{idx}(fr) {{\n  const l = fr.l;\n  for (;;) {{\n    switch (fr.bb) {{\n"
        ));
        for bi in 0..nblocks {
            let block = &self.p.funcs[fid].blocks[bi];
            let stmts = block.stmts.clone();
            let term = block.term.clone();
            s.push_str(&format!("      case {bi}: {{\n"));
            for st in &stmts {
                match st {
                    Stmt::Assign(pl, rv) => {
                        let d = self.resolve(fid, pl);
                        self.keep_mref = d
                            .as_ref()
                            .is_some_and(|d| self.has_ref(&d.ty, &mut HashSet::new()));
                        let v = self.rvalue(fid, rv);
                        self.keep_mref = false;
                        if let (Some(d), Some(v)) = (d, v) {
                            if d.via_ref {
                                self.unsupported(
                                    fid,
                                    None,
                                    format!("場所 {pl} への書き込みは共有借用を通る（共有借用を通る書き込み）"),
                                );
                            } else if self.sc(&d.ty).is_none() {
                                self.unsupported(
                                    fid,
                                    None,
                                    format!("場所 {pl}（型 {}）への代入", ty_name(&d.ty)),
                                );
                            } else if self.real_drops() {
                                // 評価器の `write` と同じく、古い値を破棄してから置き換える。
                                let dd = self.drop_desc(&d.ty);
                                if dd == 0 {
                                    s.push_str(&format!("        {}[{}] = {v};\n", d.cont, d.key));
                                } else {
                                    s.push_str(&format!(
                                        "        {{ const nv = {v}; dropVal({dd}, {}[{}]); {}[{}] = nv; }}\n",
                                        d.cont, d.key, d.cont, d.key
                                    ));
                                }
                            } else {
                                s.push_str(&format!("        {}[{}] = {v};\n", d.cont, d.key));
                            }
                        }
                    }
                    Stmt::Drop(pl) => {
                        // 破棄は利用者のコードを呼ばない。局所そのものの集成値は空にする。
                        // 欄の破棄は親の破棄に含まれる（二重に破棄しない）。
                        // `--trace-drops` では、空にする前に評価器と同じ破棄の記録を `host.traceDrop` へ渡す。
                        if pl.proj.is_empty() {
                            let ty = self.local_ty(fid, pl.base).clone();
                            if self.real_drops() {
                                let dd = self.drop_desc(&ty);
                                if dd != 0 {
                                    s.push_str(&format!(
                                        "        dropVal({dd}, l[{}]); l[{}] = undefined;\n",
                                        pl.base, pl.base
                                    ));
                                }
                            } else if self.sc(&ty) == Some(Sc::Agg)
                                && !matches!(ty, Ty::Ref(_) | Ty::MutRef(_))
                            {
                                s.push_str(&format!("        l[{}] = undefined;\n", pl.base));
                            }
                        }
                    }
                }
            }
            let t = self.term(fid, &term);
            s.push_str(&t);
            s.push_str("      }\n");
        }
        s.push_str("      default: return 3;\n    }\n  }\n}\n");
        s
    }

    /// `std.ui` の標準操作（ADR 0040 決定 1）。値を作る操作は呼び出しの場で即時に作り、`ui.mount` は `view` を呼ぶ
    /// 枠（`hofUiMount`）を積む。`ui.on_input`／`ui.on_check` は変換関数を属性に保存する（Issue #894）。
    #[allow(clippy::too_many_arguments)]
    fn ui_call(
        &mut self,
        f: FuncId,
        b: Builtin,
        args: &[Operand],
        dest: &Place,
        next: usize,
        cleanup: usize,
        stop: StopId,
        line: Option<u32>,
    ) -> String {
        use Builtin::*;
        let Some(d) = self.dest(f, dest) else {
            return String::new();
        };
        let want = match b {
            UiText | UiFragment | UiAttrId | UiAttrClassName | UiAttrTitle | UiAttrLabelFor
            | UiAttrName | UiAttrPlaceholder | UiAttrDisabled | UiAttrChecked | UiAttrRequired
            | UiAttrValue | UiAttrInputKind | UiAttrHref | UiUrl | UiUnmount | UiDisplay
            | UiOnClick | UiOnSubmit | UiOnInput | UiOnCheck => 1,
            UiElement | UiMount => 3,
            _ => 0,
        };
        if args.len() != want {
            self.unsupported(f, line, format!("標準操作 {b:?} の引数の個数"));
            return String::new();
        }
        let simple = |e: String| format!("        l[{d}] = {e}; fr.bb = {next}; continue;\n");
        let attr = |this: &mut Self, key: &str, conv: &str| -> String {
            match this.operand(f, &args[0]) {
                Some((x, _)) => simple(format!("{{ k: \"{key}\", v: {x}{conv} }}")),
                None => String::new(),
            }
        };
        match b {
            UiText => match self.operand(f, &args[0]) {
                Some((x, _)) => simple(format!("{{ t: \"text\", v: {x} }}")),
                None => String::new(),
            },
            UiDisplay => {
                let Some((x, sc, aty)) = self.operand_full(f, &args[0], true) else {
                    return String::new();
                };
                let show = match sc {
                    Sc::Agg => {
                        if self.has_str(&aty, &mut HashSet::new()) {
                            self.dbg_table = true;
                        }
                        let di = self.desc(&aty);
                        format!("show({di}, {x}, false)")
                    }
                    Sc::Int => format!("String({x})"),
                    Sc::Float => format!("fmtFloat({x})"),
                    Sc::Str => x.clone(),
                    Sc::Bool => format!("({x} ? \"true\" : \"false\")"),
                    Sc::Unit => "\"()\"".to_string(),
                    Sc::Fun => {
                        self.unsupported(f, line, "関数値の ui.display".into());
                        return String::new();
                    }
                };
                simple(show)
            }
            UiElement => {
                let xs: Vec<Option<(String, Sc)>> =
                    args.iter().map(|a| self.operand(f, a)).collect();
                match (&xs[0], &xs[1], &xs[2]) {
                    (Some((t, _)), Some((a, _)), Some((c, _))) => {
                        simple(format!("{{ t: \"el\", tag: {t}.a, at: {a}, ch: {c} }}"))
                    }
                    _ => String::new(),
                }
            }
            UiFragment => match self.operand(f, &args[0]) {
                Some((c, _)) => simple(format!("{{ t: \"frag\", ch: {c} }}")),
                None => String::new(),
            },
            UiAttrId => attr(self, "id", ""),
            UiAttrClassName => attr(self, "class", ""),
            UiAttrTitle => attr(self, "title", ""),
            UiAttrLabelFor => attr(self, "for", ""),
            UiAttrName => attr(self, "name", ""),
            UiAttrPlaceholder => attr(self, "placeholder", ""),
            UiAttrDisabled => attr(self, "disabled", ""),
            UiAttrChecked => attr(self, "checked", ""),
            UiAttrRequired => attr(self, "required", ""),
            UiAttrValue => attr(self, "value", ""),
            UiAttrInputKind => attr(self, "kind", ".a"),
            UiAttrHref => attr(self, "href", ""),
            UiOnInput | UiOnCheck => {
                // 保存するのは変換関数（`UiInputMap`／`UiCheckMap` の唯一の欄）。属性が所有し、世代の破棄で一度だけ破棄する。
                let key = if b == UiOnInput { "input" } else { "check" };
                match self.operand_full(f, &args[0], false) {
                    Some((x, _, _)) => simple(format!("{{ k: \"{key}\", v: {x}[0] }}")),
                    None => String::new(),
                }
            }
            UiOnClick | UiOnSubmit => {
                // 保存する `E` は属性が所有する（描画した世代の破棄で一度だけ破棄する）。
                let key = if b == UiOnClick { "click" } else { "submit" };
                match self.operand_full(f, &args[0], false) {
                    Some((x, _, _)) => simple(format!("{{ k: \"{key}\", v: {x} }}")),
                    None => String::new(),
                }
            }
            UiUrl => match self.operand(f, &args[0]) {
                Some((x, _)) => simple(format!("uiUrl({x})")),
                None => String::new(),
            },
            UiUnmount => match self.operand(f, &args[0]) {
                Some((x, _)) => format!(
                    "        uiUnmount({x});\n        l[{d}] = null; fr.bb = {next}; continue;\n"
                ),
                None => String::new(),
            },
            UiMount => {
                let root = self.operand(f, &args[0]);
                let model = self.operand_full(f, &args[1], false);
                let prog = self.operand_full(f, &args[2], false);
                let (Some((rx, _)), Some((mx, _, mty)), Some((px, _, pty))) = (root, model, prog)
                else {
                    return String::new();
                };
                let md = self.drop_desc(&mty);
                // イベント型 `E` は `UiProgram` の `update` の第 2 引数。発火ごとの複製（記述子）と破棄の記述子を渡す。
                let ety = match &pty {
                    Ty::Adt(id) => match &self.p.types[*id].kind {
                        TypeKind::Struct { fields } => {
                            fields.iter().find_map(|(n, t)| match (n.as_str(), t) {
                                ("update", Ty::FnRef(ps, _)) if ps.len() == 2 => {
                                    Some(ps[1].clone())
                                }
                                _ => None,
                            })
                        }
                        _ => None,
                    },
                    _ => None,
                };
                let Some(ety) = ety else {
                    self.unsupported(f, line, "ui.mount の program 型".into());
                    return String::new();
                };
                if let Some(bad) = ui_event_ty_bad(self.p, &ety, &mut HashSet::new()) {
                    self.unsupported(
                        f,
                        line,
                        format!(
                            "`ui.mount` のイベントの型 `E` に {bad} を含められない（`E` は借用・関数・ホスト資源・`std.ui` の型を含まない所有値。ADR 0040 決定 1・改訂 1）"
                        ),
                    );
                    return String::new();
                }
                let ed = self.desc(&ety);
                let edrop = self.drop_desc(&ety);
                let k = self.stop_idx(stop);
                let dd = self.dest_drop(f, dest);
                self.hof.insert("uiMount");
                format!(
                    "        {{ const pg = {px};\n        fr.cs = [HOF_UIMOUNT, [{rx}, {mx}, pg[0], pg[1], {md}, {k}, [{ed}, {edrop}]], {d}, {next}, {cleanup}, {k}, {dd}];\n        return 1; }}\n"
                )
            }
            _ => {
                self.unsupported(f, line, format!("標準操作 {b:?}"));
                String::new()
            }
        }
    }

    /// SIR の型に対応する AST の型（応答の篩型検査の記述子を作るため）。総称の利用者の型は対象外（`None`）。
    fn ast_of_sir(&self, t: &Ty) -> Option<crate::ast::Type> {
        ast_of_sir_with(self.entry_ast.as_ref()?, self.p, t)
    }

    /// `client.fetch` の応答 `Resp` の篩型検査の記述子の番号（検査が要らなければ -1）。検査に使う `check` 関数を生成対象に入れる。
    /// 篩型の検査を付けられない型（総称の利用者の型）が篩型を持つプログラムに現れたら、黙って外さず拒否する。
    fn client_check_desc(&mut self, f: FuncId, line: Option<u32>, resp: &Ty) -> Option<i64> {
        let has_refined = self
            .entry_ast
            .as_ref()
            .is_some_and(|ea| !ea.refined.is_empty());
        if !has_refined {
            return Some(-1);
        }
        let Some(ast) = self.ast_of_sir(resp) else {
            self.unsupported(
                f,
                line,
                "`client.fetch` の応答に総称の利用者の型を含められない（篩型を持つプログラムでは応答の篩型検査を付けられない。ADR 0041 決定 2）".into(),
            );
            return None;
        };
        let mut names = vec![];
        let mut amb = vec![];
        collect_refined(
            self.entry_ast.as_ref().unwrap(),
            &ast,
            &mut HashSet::new(),
            &mut names,
            &mut amb,
        );
        if !amb.is_empty() {
            self.unsupported(
                f,
                line,
                format!(
                    "応答の型 `{}` に対応する宣言が決められない（修飾した名前で書く）",
                    amb.join(", ")
                ),
            );
            return None;
        }
        for name in &names {
            if self.check_index.contains_key(name) {
                continue;
            }
            let found = self.p.funcs.iter().rposition(|g| {
                g.name == *name && g.params.len() == 1 && g.locals[g.params[0]].name == "self"
            });
            match found {
                Some(fid) => {
                    let gi = self.enqueue(fid, Some(f));
                    self.check_index.insert(name.clone(), gi);
                }
                None => {
                    self.unsupported(f, line, format!("篩型 {name} の check 関数が SIR にない"));
                    return None;
                }
            }
        }
        Some(
            self.entry_check_desc(&ast, resp)
                .map(|x| x as i64)
                .unwrap_or(-1),
        )
    }

    /// `UiProgram`（`ClientProgram` なら中の `program`）の `update` の第 2 引数（イベント型 `E`）。
    fn program_event_ty(&self, pty: &Ty) -> Option<Ty> {
        let Ty::Adt(id) = pty else { return None };
        let TypeKind::Struct { fields } = &self.p.types[*id].kind else {
            return None;
        };
        fields.iter().find_map(|(n, t)| match (n.as_str(), t) {
            ("update", Ty::FnRef(ps, _)) if ps.len() == 2 => Some(ps[1].clone()),
            ("program", inner @ Ty::Adt(_)) => self.program_event_ty(inner),
            _ => None,
        })
    }

    /// `std.web.client` の標準操作（ADR 0041 決定 5）。`client.mount` は `ui.mount` に効果フックを足したもの、
    /// `client.fetch`／`client.fetch_auth` は現在のマウントのイベントキューへ完了を投入する非同期要求の発行。
    #[allow(clippy::too_many_arguments)]
    fn client_call(
        &mut self,
        f: FuncId,
        b: Builtin,
        args: &[Operand],
        dest: &Place,
        next: usize,
        cleanup: usize,
        stop: StopId,
        line: Option<u32>,
    ) -> String {
        use Builtin::*;
        let Some(d) = self.dest(f, dest) else {
            return String::new();
        };
        let want = match b {
            ClientMount | ClientFetch => 3,
            ClientFetchAuth => 4,
            _ => 0,
        };
        if args.len() != want {
            self.unsupported(f, line, format!("標準操作 {b:?} の引数の個数"));
            return String::new();
        }
        if b == ClientMount {
            let root = self.operand(f, &args[0]);
            let model = self.operand_full(f, &args[1], false);
            let prog = self.operand_full(f, &args[2], false);
            let (Some((rx, _)), Some((mx, _, mty)), Some((px, _, pty))) = (root, model, prog)
            else {
                return String::new();
            };
            let md = self.drop_desc(&mty);
            let Some(ety) = self.program_event_ty(&pty) else {
                self.unsupported(f, line, "client.mount の program 型".into());
                return String::new();
            };
            if let Some(bad) = ui_event_ty_bad(self.p, &ety, &mut HashSet::new()) {
                self.unsupported(
                    f,
                    line,
                    format!(
                        "`client.mount` のイベントの型 `E` に {bad} を含められない（`E` は借用・関数・ホスト資源・`std.ui` の型を含まない所有値。ADR 0040 決定 1・改訂 1）"
                    ),
                );
                return String::new();
            }
            let ed = self.desc(&ety);
            let edrop = self.drop_desc(&ety);
            let k = self.stop_idx(stop);
            let dd = self.dest_drop(f, dest);
            self.hof.insert("clientMount");
            return format!(
                "        {{ const cp = {px}; const pg = cp[0];\n        fr.cs = [HOF_CLIENTMOUNT, [{rx}, {mx}, pg[0], pg[1], {md}, {k}, [{ed}, {edrop}], cp[1]], {d}, {next}, {cleanup}, {k}, {dd}];\n        return 1; }}\n"
            );
        }
        // fetch / fetch_auth: (endpoint, [token], req, to_event)
        let auth = b == ClientFetchAuth;
        let ep = self.operand_full(f, &args[0], true);
        let tok = if auth {
            self.operand_full(f, &args[1], true)
        } else {
            None
        };
        let ri = if auth { 2 } else { 1 };
        let req = self.operand_full(f, &args[ri], false);
        let tev = self.operand_full(f, &args[ri + 1], false);
        let (Some((ex, _, _)), Some((rq, _, rty)), Some((tx, _, tty))) = (ep, req, tev) else {
            return String::new();
        };
        let tokx = if auth {
            match tok {
                Some((x, _, _)) => x,
                None => return String::new(),
            }
        } else {
            "null".to_string()
        };
        // `to_event: fn(Result<Resp, ClientError>) -> E`。`Resp` は `Result` の `Ok` の腕の型。
        let Ty::FnRef(ps, eret) = &tty else {
            self.unsupported(f, line, "client.fetch の to_event の型".into());
            return String::new();
        };
        let resp = match ps.first() {
            Some(Ty::Adt(id)) => match &self.p.types[*id].kind {
                TypeKind::Enum { variants } if self.p.types[*id].name == "Result" => {
                    variants.first().and_then(|v| v.fields.first()).cloned()
                }
                _ => None,
            },
            _ => None,
        };
        let Some(resp) = resp else {
            self.unsupported(f, line, "client.fetch の to_event の引数の型".into());
            return String::new();
        };
        let ety = (**eret).clone();
        for (what, t) in [("要求 `Req`", &rty), ("応答 `Resp`", &resp)] {
            if let Some(bad) = client_wire_ty_bad(self.p, t, &mut HashSet::new()) {
                self.unsupported(
                    f,
                    line,
                    format!("`client.fetch` の{what}に {bad} を含められない（JSON の表現が決まった所有値だけ。ADR 0041 決定 2）"),
                );
                return String::new();
            }
        }
        let rd = self.desc(&rty);
        let rdrop = self.drop_desc(&rty);
        let pd = self.desc(&resp);
        let ed = self.desc(&ety);
        let ps0 = self.desc(&ps[0]);
        let Some(ci) = self.client_check_desc(f, line, &resp) else {
            return String::new();
        };
        let _ = (stop, cleanup);
        format!(
            "        clientFetch({ex}, {tokx}, {rq}, {tx}, [{rd}, {rdrop}, {pd}, {ed}, {ps0}, {ci}]);\n        l[{d}] = null; fr.bb = {next}; continue;\n"
        )
    }

    fn stop_js(&mut self, stop: StopId, cleanup: usize) -> String {
        self.stop_js_kind(stop, cleanup, "")
    }

    fn stop_js_kind(&mut self, stop: StopId, cleanup: usize, kind: &str) -> String {
        let k = self.stop_idx_kind(stop, kind);
        format!("{{ S.stop = {k}; fr.bb = {cleanup}; continue; }}")
    }

    fn term(&mut self, f: FuncId, t: &Term) -> String {
        match t {
            Term::Goto(b) => format!("        fr.bb = {b}; continue;\n"),
            Term::Branch(c, a, b) => match self.operand(f, c) {
                Some((x, Sc::Bool)) => format!(
                    "        if (S.hostFail !== null) return 2;\n        fr.bb = {x} ? {a} : {b}; continue;\n"
                ),
                Some(_) => {
                    self.unsupported(f, None, "Bool 以外の条件分岐".into());
                    String::new()
                }
                None => String::new(),
            },
            Term::Switch(o, arms, d) => match self.operand(f, o) {
                Some((x, Sc::Int)) => {
                    let mut s =
                        format!("        if (S.hostFail !== null) return 2;\n        {{ const v = {x};\n");
                    for (n, b) in arms {
                        s.push_str(&format!(
                            "        if (v === ({n}n)) {{ fr.bb = {b}; continue; }}\n"
                        ));
                    }
                    s.push_str(&format!("        fr.bb = {d}; continue; }}\n"));
                    s
                }
                Some(_) => {
                    self.unsupported(f, None, "Int 以外の多分岐".into());
                    String::new()
                }
                None => String::new(),
            },
            Term::Call {
                func,
                args,
                dest,
                next,
                cleanup,
                stop,
            } => {
                let line = self.stop_line(*stop);
                match func {
                    Callee::Func(g) => {
                        let gi = self.enqueue(*g, Some(f));
                        let param_tys: Vec<Ty> = self.p.funcs[*g]
                            .params
                            .iter()
                            .map(|&l| self.p.funcs[*g].locals[l].ty.clone())
                            .collect();
                        let mut xs = vec![];
                        let mut ok = true;
                        for (i, a) in args.iter().enumerate() {
                            let keep = param_tys
                                .get(i)
                                .is_some_and(|t| self.has_ref(t, &mut HashSet::new()));
                            match self.operand_keep(f, a, keep) {
                                Some((x, _)) => xs.push(x),
                                None => ok = false,
                            }
                        }
                        let d = self.dest(f, dest);
                        let (true, Some(d)) = (ok, d) else {
                            return String::new();
                        };
                        let k = self.stop_idx(*stop);
                        let dd = self.dest_drop(f, dest);
                        format!(
                            "        fr.cs = [{gi}, [{}], {d}, {next}, {cleanup}, {k}, {dd}];\n        return 1;\n",
                            xs.join(", ")
                        )
                    }
                    Callee::Builtin(Builtin::Compare(op)) => {
                        // 集成値・借用の比較（評価器の `compare` と同じ意味。欄・要素の再帰比較、
                        // 浮動小数は `==` の意味（NaN は等しくなく、順序比較は偽））。
                        if args.len() != 2 {
                            self.unsupported(f, line, "標準操作 Compare の引数の個数".into());
                            return String::new();
                        }
                        let x = self.operand_full(f, &args[0], true);
                        let y = self.operand_full(f, &args[1], true);
                        let d = self.dest(f, dest);
                        let (Some((x, _, xty)), Some((y, _, _)), Some(d)) = (x, y, d) else {
                            return String::new();
                        };
                        let di = self.desc(&xty);
                        let e = match op {
                            BinOp::Eq => format!("eqv({di}, {x}, {y})"),
                            BinOp::Ne => format!("(!eqv({di}, {x}, {y}))"),
                            BinOp::Lt => format!("(cmpv({di}, {x}, {y}) === -1)"),
                            BinOp::Le => {
                                format!("{{ const o = cmpv({di}, {x}, {y}); l[{d}] = o === -1 || o === 0; }}")
                            }
                            BinOp::Gt => format!("(cmpv({di}, {x}, {y}) === 1)"),
                            BinOp::Ge => {
                                format!("{{ const o = cmpv({di}, {x}, {y}); l[{d}] = o === 1 || o === 0; }}")
                            }
                            _ => {
                                self.unsupported(f, line, format!("比較 {op:?}"));
                                return String::new();
                            }
                        };
                        if matches!(op, BinOp::Le | BinOp::Ge) {
                            format!("        {e} fr.bb = {next}; continue;\n")
                        } else {
                            format!("        l[{d}] = {e}; fr.bb = {next}; continue;\n")
                        }
                    }
                    Callee::Builtin(Builtin::ConsoleLog) => {
                        self.uses_log = true;
                        let a = args.first().and_then(|a| self.operand_full(f, a, true));
                        let d = self.dest(f, dest);
                        let (Some((x, s, aty)), Some(d)) = (a, d) else {
                            return String::new();
                        };
                        let show = match s {
                            Sc::Agg => {
                                if self.has_str(&aty, &mut HashSet::new()) {
                                    self.dbg_table = true;
                                }
                                let di = self.desc(&aty);
                                format!("show({di}, {x}, false)")
                            }
                            Sc::Int => format!("String({x})"),
                            Sc::Float => format!("fmtFloat({x})"),
                            Sc::Str => x.clone(),
                            Sc::Bool => format!("({x} ? \"true\" : \"false\")"),
                            Sc::Unit => "\"()\"".to_string(),
                            Sc::Fun => {
                                self.unsupported(f, line, "関数値の console.log".into());
                                return String::new();
                            }
                        };
                        format!(
                            "        if (!hostLog({show})) {{ fr.bb = {cleanup}; continue; }}\n        l[{d}] = null; fr.bb = {next}; continue;\n"
                        )
                    }
                    Callee::Builtin(
                        b @ (Builtin::StrLen
                        | Builtin::StrByteLen
                        | Builtin::StrIsEmpty
                        | Builtin::StrTrim
                        | Builtin::ToFloat
                        | Builtin::FloatToBits
                        | Builtin::FloatFromBits),
                    ) => {
                        let [arg] = args.as_slice() else {
                            self.unsupported(f, line, format!("標準操作 {b:?} の引数の個数"));
                            return String::new();
                        };
                        let a = self.operand(f, arg);
                        let d = self.dest(f, dest);
                        let (Some((x, s)), Some(d)) = (a, d) else {
                            return String::new();
                        };
                        let want = match b {
                            Builtin::ToFloat | Builtin::FloatFromBits => Sc::Int,
                            Builtin::FloatToBits => Sc::Float,
                            _ => Sc::Str,
                        };
                        if s != want {
                            self.unsupported(f, line, format!("標準操作 {b:?} の引数の型"));
                            return String::new();
                        }
                        let e = match b {
                            Builtin::StrLen => format!("charCount({x})"),
                            Builtin::StrByteLen => format!("BigInt(strAsBytes({x}).n)"),
                            Builtin::StrIsEmpty => format!("({x}.length === 0)"),
                            Builtin::StrTrim => format!("trimStr({x})"),
                            Builtin::ToFloat => format!("Number({x})"),
                            Builtin::FloatToBits => format!("floatToBits({x})"),
                            Builtin::FloatFromBits => format!("floatFromBits({x})"),
                            _ => unreachable!(),
                        };
                        format!("        l[{d}] = {e}; fr.bb = {next}; continue;\n")
                    }
                    Callee::Builtin(b) if coll_template(*b).is_some() => {
                        let (tmpl, n) = coll_template(*b).unwrap();
                        if args.len() != n {
                            self.unsupported(f, line, format!("標準操作 {b:?} の引数の個数"));
                            return String::new();
                        }
                        let mut xs = vec![];
                        for (i, a) in args.iter().enumerate() {
                            // 受け手と借用の引数は読むだけ。`push` の要素だけは移動する。
                            let moves = matches!(
                                (*b, i),
                                (Builtin::ListPush, 1)
                                    | (Builtin::CellNew | Builtin::SharedNew, 0)
                                    | (Builtin::SharedSet, 1)
                            );
                            let r = if moves {
                                self.operand(f, a)
                            } else {
                                self.view(f, a)
                            };
                            match r {
                                Some((x, _)) => xs.push(x),
                                None => return String::new(),
                            }
                        }
                        let Some(d) = self.dest(f, dest) else {
                            return String::new();
                        };
                        let mut e = fill(tmpl, &xs);
                        if *b == Builtin::SharedSet && self.real_drops() {
                            // 評価器の `set` と同じく、新しい値を書いてから古い値を破棄する。
                            if let Some((_, _, aty)) = self.operand_full(f, &args[0], true) {
                                let mut u = aty;
                                while let Ty::Ref(i) | Ty::MutRef(i) = u {
                                    u = *i;
                                }
                                if let Ty::Shared(c) = u {
                                    if let Ty::Cell(x) = *c {
                                        let dd = self.drop_desc(&x);
                                        if dd != 0 {
                                            e = format!("cellSet({}, {}, {dd})", xs[0], xs[1]);
                                        }
                                    }
                                }
                            }
                        }
                        format!("        l[{d}] = {e}; fr.bb = {next}; continue;\n")
                    }
                    Callee::Builtin(
                        b @ (Builtin::ListSumInt | Builtin::ListMin | Builtin::ListMax),
                    ) => {
                        if args.len() != 1 {
                            self.unsupported(f, line, format!("標準操作 {b:?} の引数の個数"));
                            return String::new();
                        }
                        let Some((x, _, aty)) = self.operand_full(f, &args[0], true) else {
                            return String::new();
                        };
                        let Some(d) = self.dest(f, dest) else {
                            return String::new();
                        };
                        if *b == Builtin::ListSumInt {
                            let st = self.stop_js_kind(*stop, *cleanup, "Overflow");
                            return format!(
                                "        {{ const r = sumInt({x}); if (r === null) {st}\n        l[{d}] = r; fr.bb = {next}; continue; }}\n"
                            );
                        }
                        let mut elem = aty;
                        while let Ty::Ref(i) | Ty::MutRef(i) = elem {
                            elem = *i;
                        }
                        let Ty::List(e) = elem else {
                            self.unsupported(f, line, format!("標準操作 {b:?} の引数の型"));
                            return String::new();
                        };
                        let ed = self.desc(&e);
                        let st = self.stop_js_kind(*stop, *cleanup, "StdRequiresViolated");
                        let is_max = *b == Builtin::ListMax;
                        format!(
                            "        {{ const v = {x}; if (v.length === 0) {st}\n        l[{d}] = listBest(v, {ed}, {is_max}); fr.bb = {next}; continue; }}\n"
                        )
                    }
                    Callee::Builtin(
                        b @ (Builtin::ToInt
                        | Builtin::StrParseInt
                        | Builtin::OptIsSome
                        | Builtin::OptIsNone
                        | Builtin::ResIsOk
                        | Builtin::ResIsErr
                        | Builtin::OptUnwrapOr
                        | Builtin::ResUnwrapOr
                        | Builtin::OptOkOr
                        | Builtin::ResOk),
                    ) => {
                        let d = self.dest(f, dest);
                        let want = match b {
                            Builtin::ToInt => 1,
                            Builtin::StrParseInt
                            | Builtin::OptIsSome
                            | Builtin::OptIsNone
                            | Builtin::ResIsOk
                            | Builtin::ResIsErr
                            | Builtin::ResOk => 1,
                            _ => 2,
                        };
                        if args.len() != want {
                            self.unsupported(f, line, format!("標準操作 {b:?} の引数の個数"));
                            return String::new();
                        }
                        // 受け手を借用で受ける操作は読むだけ（複製しない）。値で受ける操作は移動する。
                        let by_ref = matches!(
                            b,
                            Builtin::StrParseInt
                                | Builtin::OptIsSome
                                | Builtin::OptIsNone
                                | Builtin::ResIsOk
                                | Builtin::ResIsErr
                        );
                        let mut xs = vec![];
                        for a in args {
                            let r = if by_ref {
                                self.operand_full(f, a, true)
                            } else {
                                self.operand_full(f, a, false)
                            };
                            match r {
                                Some(x) => xs.push(x),
                                None => return String::new(),
                            }
                        }
                        let Some(d) = d else {
                            return String::new();
                        };
                        let first_ok = match b {
                            Builtin::ToInt => xs[0].1 == Sc::Float,
                            Builtin::StrParseInt => xs[0].1 == Sc::Str,
                            _ => xs[0].1 == Sc::Agg,
                        };
                        if !first_ok {
                            self.unsupported(f, line, format!("標準操作 {b:?} の引数の型"));
                            return String::new();
                        }
                        let x = xs[0].0.clone();
                        // 使われなかった既定値・エラー値は、評価器と同じくその場で破棄する。
                        let e = match b {
                            Builtin::ToInt => format!("toInt({x})"),
                            Builtin::StrParseInt => format!("parseInt64({x})"),
                            Builtin::OptIsSome | Builtin::ResIsOk => format!("({x}.a === 0)"),
                            Builtin::OptIsNone | Builtin::ResIsErr => format!("({x}.a === 1)"),
                            Builtin::OptUnwrapOr | Builtin::ResUnwrapOr => {
                                let dd = self.drop_desc(&xs[1].2.clone());
                                format!("unwrapOr({x}, {}, {dd})", xs[1].0)
                            }
                            Builtin::OptOkOr => {
                                let dd = self.drop_desc(&xs[1].2.clone());
                                format!("okOr({x}, {}, {dd})", xs[1].0)
                            }
                            _ => {
                                // Result.ok: Err の中身は捨てられる。
                                let err_ty = match &xs[0].2 {
                                    Ty::Adt(id) => match &self.p.types[*id].kind {
                                        TypeKind::Enum { variants } => variants
                                            .get(1)
                                            .and_then(|v| v.fields.first())
                                            .cloned()
                                            .unwrap_or(Ty::Unit),
                                        _ => Ty::Unit,
                                    },
                                    _ => Ty::Unit,
                                };
                                let dd = self.drop_desc(&err_ty);
                                format!("resOk({x}, {dd})")
                            }
                        };
                        format!("        l[{d}] = {e}; fr.bb = {next}; continue;\n")
                    }
                    Callee::Builtin(
                        b @ (Builtin::IntMinValue
                        | Builtin::IntRotl
                        | Builtin::IntRotr
                        | Builtin::IntRotr32
                        | Builtin::IntAshr),
                    ) => {
                        let want = match b {
                            Builtin::IntMinValue => 0,
                            Builtin::IntRotl | Builtin::IntRotr => 3,
                            _ => 2,
                        };
                        if args.len() != want {
                            self.unsupported(f, line, format!("標準操作 {b:?} の引数の個数"));
                            return String::new();
                        }
                        let mut xs = vec![];
                        for a in args {
                            match self.operand(f, a) {
                                Some((x, Sc::Int)) => xs.push(x),
                                _ => {
                                    self.unsupported(f, line, format!("標準操作 {b:?} の引数の型"));
                                    return String::new();
                                }
                            }
                        }
                        let Some(d) = self.dest(f, dest) else {
                            return String::new();
                        };
                        let e = match b {
                            Builtin::IntMinValue => "INT_MIN".to_string(),
                            Builtin::IntRotl => {
                                format!("rot({}, {}, {}, true)", xs[0], xs[1], xs[2])
                            }
                            Builtin::IntRotr => {
                                format!("rot({}, {}, {}, false)", xs[0], xs[1], xs[2])
                            }
                            Builtin::IntRotr32 => format!("rot({}, {}, 32n, false)", xs[0], xs[1]),
                            _ => format!("ashr({}, {})", xs[0], xs[1]),
                        };
                        format!("        l[{d}] = {e}; fr.bb = {next}; continue;\n")
                    }
                    Callee::Builtin(
                        b @ (Builtin::ListMap
                        | Builtin::ListFind
                        | Builtin::ListMaxBy
                        | Builtin::ListMinBy
                        | Builtin::OptMap
                        | Builtin::ResMap
                        | Builtin::ResMapErr),
                    ) => {
                        if args.len() != 2 {
                            self.unsupported(f, line, format!("標準操作 {b:?} の引数の個数"));
                            return String::new();
                        }
                        let by_ref = matches!(
                            b,
                            Builtin::ListMap
                                | Builtin::ListFind
                                | Builtin::ListMaxBy
                                | Builtin::ListMinBy
                        );
                        let recv = if by_ref {
                            self.operand_full(f, &args[0], true)
                        } else {
                            self.operand_full(f, &args[0], false)
                        };
                        let fun = self.operand_full(f, &args[1], false);
                        let d = self.dest(f, dest);
                        let (Some((rx, _, rty)), Some((fx, Sc::Fun, fty)), Some(d)) =
                            (recv, fun, d)
                        else {
                            self.unsupported(f, line, format!("標準操作 {b:?} の引数"));
                            return String::new();
                        };
                        let k = self.stop_idx(*stop);
                        let mut fty = fty;
                        while let Ty::Ref(i) = fty {
                            fty = *i;
                        }
                        let (name, extra) = match b {
                            Builtin::ListMap
                            | Builtin::ListFind
                            | Builtin::ListMaxBy
                            | Builtin::ListMinBy => {
                                let mut elem = rty;
                                while let Ty::Ref(i) | Ty::MutRef(i) = elem {
                                    elem = *i;
                                }
                                let Ty::List(e) = elem else {
                                    self.unsupported(
                                        f,
                                        line,
                                        format!("標準操作 {b:?} の受け手の型"),
                                    );
                                    return String::new();
                                };
                                match b {
                                    Builtin::ListMap => {
                                        let Ty::FnRef(_, rt) = &fty else {
                                            self.unsupported(
                                                f,
                                                line,
                                                format!("標準操作 {b:?} の関数の型"),
                                            );
                                            return String::new();
                                        };
                                        let rd = self.drop_desc(&Ty::List(rt.clone()));
                                        (
                                            "map",
                                            format!(", {}, {rd}", self.desc(&e)),
                                        )
                                    }
                                    Builtin::ListFind => ("find", String::new()),
                                    _ => {
                                        let Ty::FnRef(_, kt) = &fty else {
                                            self.unsupported(
                                                f,
                                                line,
                                                format!("標準操作 {b:?} の関数の型"),
                                            );
                                            return String::new();
                                        };
                                        let kd = self.desc(kt);
                                        let kdd = self.drop_desc(kt);
                                        let is_max = *b == Builtin::ListMaxBy;
                                        ("by", format!(", {kd}, {is_max}, {kdd}"))
                                    }
                                }
                            }
                            Builtin::OptMap => ("optMap", String::new()),
                            Builtin::ResMap => ("resMap", String::new()),
                            _ => ("resMapErr", String::new()),
                        };
                        self.hof.insert(name);
                        let dd = self.dest_drop(f, dest);
                        format!(
                            "        fr.cs = [HOF_{}, [{rx}, {fx}{extra}, {k}], {d}, {next}, {cleanup}, {k}, {dd}];\n        return 1;\n",
                            name.to_uppercase()
                        )
                    }
                    Callee::Builtin(b) if b.is_ui() => {
                        self.ui_call(f, *b, args, dest, *next, *cleanup, *stop, line)
                    }
                    Callee::Builtin(b) if b.is_client() => {
                        self.client_call(f, *b, args, dest, *next, *cleanup, *stop, line)
                    }
                    Callee::Builtin(b) => {
                        self.unsupported(
                            f,
                            line,
                            format!("標準操作 {b:?}（効果・型とも段 7 の対応集合の外）"),
                        );
                        String::new()
                    }
                    Callee::Indirect(fo) => {
                        let fv = self.operand_full(f, fo, true);
                        let param_tys: Vec<Ty> = match &fv {
                            Some((_, _, Ty::FnRef(ps, _))) => ps.clone(),
                            _ => vec![],
                        };
                        let mut xs = vec![];
                        let mut ok = true;
                        for (i, a) in args.iter().enumerate() {
                            let keep = param_tys
                                .get(i)
                                .is_some_and(|t| self.has_ref(t, &mut HashSet::new()));
                            match self.operand_keep(f, a, keep) {
                                Some((x, _)) => xs.push(x),
                                None => ok = false,
                            }
                        }
                        let d = self.dest(f, dest);
                        let (true, Some((fx, Sc::Fun, _)), Some(d)) = (ok, fv, d) else {
                            self.unsupported(f, line, "関数値でない値の呼び出し".into());
                            return String::new();
                        };
                        let k = self.stop_idx(*stop);
                        let dd = self.dest_drop(f, dest);
                        let a = xs.join(", ");
                        let sep = if xs.is_empty() { "" } else { ", " };
                        format!(
                            "        {{ const fv = {fx};\n        fr.cs = [fv.f, fv.e === null ? [{a}] : [fv.e{sep}{a}], {d}, {next}, {cleanup}, {k}, {dd}];\n        return 1; }}\n"
                        )
                    }
                }
            }
            Term::CheckedOp {
                op,
                a,
                b,
                dest,
                next,
                stop,
                cleanup,
            } => {
                let x = self.operand(f, a);
                let y = self.operand(f, b);
                let d = self.dest(f, dest);
                let (Some((x, sx)), Some((y, sy)), Some(d)) = (x, y, d) else {
                    return String::new();
                };
                if sx != Sc::Int || sy != Sc::Int {
                    self.unsupported(
                        f,
                        self.stop_line(*stop),
                        format!("算術 {op:?} の Int 以外の型"),
                    );
                    return String::new();
                }
                let st = self.stop_js(*stop, *cleanup);
                let mut s = format!("        {{ const a = {x}, b = {y};\n");
                let body = match op {
                    ArithOp::Add | ArithOp::Sub | ArithOp::Mul => {
                        let o = match op {
                            ArithOp::Add => "+",
                            ArithOp::Sub => "-",
                            _ => "*",
                        };
                        format!("        const r = a {o} b;\n        if (r < INT_MIN || r > INT_MAX) {st}\n        l[{d}] = r; fr.bb = {next}; continue;\n")
                    }
                    ArithOp::Div | ArithOp::Rem => {
                        let o = if *op == ArithOp::Div { "/" } else { "%" };
                        format!("        if (b === 0n || (a === INT_MIN && b === -1n)) {st}\n        l[{d}] = a {o} b; fr.bb = {next}; continue;\n")
                    }
                    ArithOp::Shl => format!("        if (b < 0n || b > 63n) {st}\n        l[{d}] = BigInt.asIntN(64, a << b); fr.bb = {next}; continue;\n"),
                    ArithOp::Shr => format!("        if (b < 0n || b > 63n) {st}\n        l[{d}] = BigInt.asIntN(64, BigInt.asUintN(64, a) >> b); fr.bb = {next}; continue;\n"),
                };
                s.push_str(&body);
                s.push_str("        }\n");
                s
            }
            Term::Assert {
                cond,
                stop,
                next,
                cleanup,
            } => match self.operand(f, cond) {
                Some((x, Sc::Bool)) => {
                    let st = self.stop_js(*stop, *cleanup);
                    format!("        if (!{x}) {st}\n        fr.bb = {next}; continue;\n")
                }
                Some(_) => {
                    self.unsupported(f, None, "Bool 以外の表明".into());
                    String::new()
                }
                None => String::new(),
            },
            Term::Return => "        return 0;\n".into(),
            Term::Resume => "        return 2;\n".into(),
            Term::Unreachable => "        return 3;\n".into(),
        }
    }

    fn finish(mut self) -> String {
        let p = self.p;
        let nfn = self.order.len();
        let fn_drop = self.drop_desc(&Ty::FnRef(vec![], Box::new(Ty::Unit)));
        // クロージャの環境の破棄の記述子（関数ごとの表。環境が無ければ -1）。
        let mut env_drop: Vec<String> = vec![];
        for &fid in &self.order.clone() {
            let f = &p.funcs[fid];
            let d = match f.params.first() {
                Some(&pa) if f.locals[pa].name == "_env" => match &f.locals[pa].ty {
                    Ty::Ref(inner) if matches!(**inner, Ty::Tuple(_)) => {
                        self.drop_desc(inner).to_string()
                    }
                    _ => "-1".into(),
                },
                _ => "-1".into(),
            };
            env_drop.push(d);
        }
        let mut out = String::new();
        out.push_str(
            "// sigil build --emit js が生成した ES module（ADR 0039）。手で編集しない。\n",
        );
        out.push_str("\"use strict\";\n");
        out.push_str("const INT_MIN = -(2n ** 63n);\nconst INT_MAX = 2n ** 63n - 1n;\n");
        out.push_str(&format!("const LIMIT = {LOGICAL_STACK_BYTES};\n"));
        // 停止の地点。
        out.push_str("const STOPS = [\n");
        let mut by_idx: Vec<(usize, StopId, String)> = self
            .stops
            .iter()
            .map(|((s, k), i)| (*i, *s, k.clone()))
            .collect();
        by_idx.sort();
        for (_, sid, kind) in by_idx {
            let s = &p.stop_sites[sid];
            let during = match &s.during {
                Some((func, c)) => format!("[{}, {}]", js_str(func), js_str(&format!("{c:?}"))),
                None => "null".into(),
            };
            out.push_str(&format!(
                "  {{ kind: {}, func: {}, line: {}, during: {during} }},\n",
                js_str(&if kind.is_empty() {
                    format!("{:?}", s.kind)
                } else {
                    kind.clone()
                }),
                js_str(&s.func),
                s.line
            ));
        }
        out.push_str("];\n");
        // 関数の表（局所の数・引数の局所・枠の大きさ）。
        let mut nl = vec![];
        let mut pl = vec![];
        let mut cost = vec![];
        for &fid in &self.order {
            let f = &p.funcs[fid];
            nl.push(f.locals.len().to_string());
            pl.push(format!(
                "[{}]",
                f.params
                    .iter()
                    .map(|x| x.to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
            cost.push((64 + 8 * f.locals.len()).to_string());
        }
        let used_hof: Vec<&(&str, &str, &str)> = HOF_FRAMES
            .iter()
            .filter(|(n, _, _)| self.hof.contains(n))
            .collect();
        for (j, (_, params, _)) in used_hof.iter().enumerate() {
            let _ = j;
            nl.push("11".into());
            pl.push((*params).to_string());
            cost.push("152".into());
        }
        out.push_str(&format!("const NLOCALS = [{}];\n", nl.join(", ")));
        out.push_str(&format!("const PARAMS = [{}];\n", pl.join(", ")));
        out.push_str(&format!("const COST = [{}];\n", cost.join(", ")));
        let ps: Vec<String> = self.entry_params.iter().map(|x| x.to_string()).collect();
        out.push_str(&format!("const ENTRY_PARAMS = [{}];\n", ps.join(", ")));
        out.push_str(&format!("const ENTRY_RET = {};\n", self.entry_ret));
        out.push_str("const TYS = [\n");
        for d in &self.descs {
            out.push_str(&format!("  {d},\n"));
        }
        out.push_str("];\n");
        let esc: Vec<String> = if self.dbg_table {
            debug_escape_ranges()
                .iter()
                .map(|x| x.to_string())
                .collect()
        } else {
            vec![]
        };
        out.push_str(&format!("const DBG_ESC = [{}];\n", esc.join(",")));
        out.push_str(&format!("const NEEDS_LOG = {};\n", self.uses_log));
        out.push_str(&format!("const TRACE_DROPS = {};\n", self.trace_drops));
        out.push_str(&format!("const REAL_DROPS = {};\n", self.real_drops()));
        out.push_str(&format!("const NFN = {nfn};\n"));
        let hof_map_idx = used_hof
            .iter()
            .position(|(n, _, _)| *n == "map")
            .map(|j| (nfn + j) as i64)
            .unwrap_or(-1);
        out.push_str(&format!("const HOF_MAP_IDX = {hof_map_idx};\n"));
        out.push_str("const DROP_TYS = [\n");
        for d in &self.drop_descs {
            out.push_str(&format!("  {d},\n"));
        }
        out.push_str("];\n");
        for _ in &used_hof {
            env_drop.push("-1".into());
        }
        out.push_str(&format!("const ENV_DROP = [{}];\n", env_drop.join(", ")));
        out.push_str("const ENTRY_CHECK_TYS = [\n");
        for d in &self.entry_check.descs {
            out.push_str(&format!("  {d},\n"));
        }
        out.push_str("];\n");
        let epc: Vec<String> = self
            .entry_param_checks
            .iter()
            .map(|x| x.to_string())
            .collect();
        out.push_str(&format!(
            "const ENTRY_PARAM_CHECKS = [{}];\n",
            epc.join(", ")
        ));
        out.push_str(&format!(
            "const ENTRY_RET_DROP = {};\n",
            self.entry_ret_drop
        ));
        out.push_str(&format!("const FN_DROP = {fn_drop};\n"));
        out.push_str("let S = null;\n\n");
        for b in &self.bodies {
            out.push_str(b);
            out.push('\n');
        }
        let mut funcs: Vec<String> = (0..nfn).map(|i| format!("f{i}")).collect();
        if !used_hof.is_empty() {
            out.push_str(HOF_PRELUDE);
            for (j, (name, _, body)) in used_hof.iter().enumerate() {
                out.push_str(body);
                out.push('\n');
                out.push_str(&format!(
                    "const HOF_{} = {};\n",
                    name.to_uppercase(),
                    nfn + j
                ));
                let mut c = name.chars();
                let cap = c
                    .next()
                    .map(|x| x.to_uppercase().collect::<String>())
                    .unwrap_or_default();
                funcs.push(format!("hof{cap}{}", c.as_str()));
            }
        }
        out.push_str(&format!("const FUNCS = [{}];\n\n", funcs.join(", ")));
        if self.ui_mode {
            // `--ui` の出力は `invoke` ではなく `mount(rootElement, host)` を export する（ADR 0040 決定 6）。
            out.push_str(&RUNTIME.replace("export function invoke", "function invoke"));
            out.push_str(UI_RUNTIME);
        } else {
            out.push_str(RUNTIME);
        }
        out
    }
}

fn js_str(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            c if (c as u32) < 0x20 || (c as u32) >= 0x7f => {
                // 非 ASCII は UTF-16 のコード単位で書く（補助平面はサロゲート対）。
                let mut b = [0u16; 2];
                for u in c.encode_utf16(&mut b) {
                    o.push_str(&format!("\\u{u:04x}"));
                }
            }
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

/// Float のリテラル（JS の数値リテラルとして正確に読み戻せる形）。
fn float_lit(x: f64) -> String {
    if x.is_nan() {
        "NaN".into()
    } else if x.is_infinite() {
        if x > 0.0 { "Infinity" } else { "(-Infinity)" }.into()
    } else if x.is_sign_negative() {
        format!("({x:?})")
    } else {
        format!("{x:?}")
    }
}

/// `ui.mount` のイベントの型 `E` が含んではならないもの（借用・関数・共有／可変の入れ物・`std.ui` の型）を探す
/// （ADR 0040 決定 1・改訂 1。複製を拒否される所有資源もここで拒否する）。見つかれば、その説明を返す。
/// `client.fetch` の `Req`／`Resp` にできない型（JSON の表現が決まっていないもの）を探す。見つけたら説明を返す。
/// 許すのは `Int`・`Float`・`Bool`・`String`・`Unit`・一覧・組・構造体・列挙型（`Option`・`Result` を含む）の所有値。
pub(crate) fn client_wire_ty_bad(
    p: &Program,
    t: &Ty,
    seen: &mut HashSet<TypeId>,
) -> Option<String> {
    match t {
        Ty::Int | Ty::Float | Ty::Bool | Ty::Str | Ty::Unit => None,
        Ty::List(i) => client_wire_ty_bad(p, i, seen),
        Ty::Tuple(ts) => ts.iter().find_map(|x| client_wire_ty_bad(p, x, seen)),
        Ty::Adt(id) => {
            if !seen.insert(*id) {
                return None;
            }
            let def = &p.types[*id];
            match &def.kind {
                TypeKind::Struct { fields } => fields
                    .iter()
                    .find_map(|(_, x)| client_wire_ty_bad(p, x, seen)),
                TypeKind::Enum { variants } => variants
                    .iter()
                    .flat_map(|v| &v.fields)
                    .find_map(|x| client_wire_ty_bad(p, x, seen)),
            }
        }
        other => Some(format!("型 {}", ty_name(other))),
    }
}

fn ui_event_ty_bad(p: &Program, t: &Ty, seen: &mut HashSet<TypeId>) -> Option<String> {
    match t {
        Ty::Ref(_) | Ty::MutRef(_) => Some(format!("借用 `{}`", ty_name(t))),
        Ty::FnRef(..) => Some("関数値".to_string()),
        Ty::Ui(..) => Some(format!("`std.ui` の型 `{}`", ty_name(t))),
        Ty::Shared(_) | Ty::Cell(_) => Some(format!("共有・可変の入れ物 `{}`", ty_name(t))),
        Ty::Addr | Ty::Path => Some(format!("ホスト資源 `{}`", ty_name(t))),
        Ty::List(i) => ui_event_ty_bad(p, i, seen),
        Ty::Tuple(ts) => ts.iter().find_map(|x| ui_event_ty_bad(p, x, seen)),
        Ty::Adt(id) => {
            if !seen.insert(*id) {
                return None;
            }
            match &p.types[*id].kind {
                TypeKind::Struct { fields } => {
                    fields.iter().find_map(|(_, x)| ui_event_ty_bad(p, x, seen))
                }
                TypeKind::Enum { variants } => variants
                    .iter()
                    .flat_map(|v| v.fields.iter())
                    .find_map(|x| ui_event_ty_bad(p, x, seen)),
                #[allow(unreachable_patterns)]
                _ => None,
            }
        }
        _ => None,
    }
}

/// 高階操作の組み込み枠（名前, 引数を置く局所, 本体）。SIR の関数と同じ枠の規約（`fr.cs` で呼び、戻りは `fr.l[0]`）で動くので、
/// 関数値の呼び出しも論理スタックの上の枠になり、JS の呼び出し深さに依らない。局所は 10 個、`l[7]` は停止の地点。
const HOF_FRAMES: &[(&str, &str, &str)] = &[
    // `ui.mount(root, model, program)`: `view(&model)` を呼び、木を検査して描画する（ADR 0040 決定 2）。
    // 引数の局所: [4] root、[1] model、[2] view、[3] update、[8] model の破棄の記述子、[7] 停止の地点。
    (
        "uiMount",
        "[4, 1, 2, 3, 8, 7, 9]",
        r#"function hofUiMount(fr) {
  const l = fr.l;
  switch (fr.bb) {
    case 0: return hofCall(fr, l[1], 6, 1, 2);
    // `view` はマウントが所有する（枠を畳むときの汎用の破棄と二重にならないよう、局所を空にして渡す）。
    case 1: { const v = l[2]; l[2] = undefined; l[0] = uiInit(l[4], l[6], l[1], v, l[3], l[8], l[9]); return 0; }
    case 2: { const v = l[2]; l[2] = undefined; uiAbort(l[4], l[1], v, l[3], l[8]); return 2; }
    default: return 2;
  }
}"#,
    ),
    // `client.mount(root, model, program)`: `ui.mount` と同じ初期描画に、効果フック（`l[10]`）を足す（ADR 0041 決定 5）。
    (
        "clientMount",
        "[4, 1, 2, 3, 8, 7, 9, 10]",
        r#"function hofClientMount(fr) {
  const l = fr.l;
  switch (fr.bb) {
    case 0: return hofCall(fr, l[1], 6, 1, 2);
    case 1: { const v = l[2]; l[2] = undefined; const e = l[10]; l[10] = undefined; l[0] = uiInit(l[4], l[6], l[1], v, l[3], l[8], l[9], e); return 0; }
    case 2: { const v = l[2]; l[2] = undefined; const e = l[10]; l[10] = undefined; uiAbort(l[4], l[1], v, l[3], l[8], e); return 2; }
    default: return 2;
  }
}"#,
    ),
    (
        "map",
        "[1, 2, 3, 8, 7]",
        r#"function hofMap(fr) {
  const l = fr.l;
  for (;;) {
    switch (fr.bb) {
      case 0: l[4] = []; l[5] = 0; fr.bb = 1; continue;
      case 1:
        if (l[5] >= l[1].length) { l[0] = l[4]; return 0; }
        return hofCall(fr, conv(l[3], l[1][l[5]], 3), 6, 2, 3);
      case 2: l[4].push(l[6]); l[5]++; fr.bb = 1; continue;
      default: return 2;
    }
  }
}"#,
    ),
    (
        "find",
        "[1, 2, 7]",
        r#"function hofFind(fr) {
  const l = fr.l;
  for (;;) {
    switch (fr.bb) {
      case 0: l[5] = 0; fr.bb = 1; continue;
      case 1:
        if (l[5] >= l[1].length) { l[0] = { a: 1, f: [] }; return 0; }
        return hofCall(fr, l[1][l[5]], 6, 2, 3);
      case 2:
        if (l[6] === true) { l[0] = { a: 0, f: [l[1][l[5]]] }; return 0; }
        l[5]++; fr.bb = 1; continue;
      default: return 2;
    }
  }
}"#,
    ),
    (
        "by",
        "[1, 2, 3, 4, 10, 7]",
        r#"function hofBy(fr) {
  const l = fr.l;
  for (;;) {
    switch (fr.bb) {
      case 0: l[5] = 0; l[8] = -1; fr.bb = 1; continue;
      case 1:
        if (l[5] >= l[1].length) {
          l[0] = l[8] < 0 ? { a: 1, f: [] } : { a: 0, f: [l[1][l[8]]] };
          if (l[8] >= 0) dropVal(l[10], l[9]);
          return 0;
        }
        return hofCall(fr, l[1][l[5]], 6, 2, 3);
      case 2: {
        if (l[8] < 0) {
          l[8] = l[5]; l[9] = l[6];
        } else {
          const o = cmpv(l[3], l[6], l[9]);
          if (l[4] ? o === 1 : o === -1) { dropVal(l[10], l[9]); l[8] = l[5]; l[9] = l[6]; }
          else dropVal(l[10], l[6]);
        }
        l[5]++; fr.bb = 1; continue;
      }
      case 3:
        if (l[8] >= 0) dropVal(l[10], l[9]);
        return 2;
      default: return 2;
    }
  }
}"#,
    ),
    (
        "optMap",
        "[1, 2, 7]",
        r#"function hofOptMap(fr) {
  const l = fr.l;
  switch (fr.bb) {
    case 0:
      if (l[1].a !== 0) { l[0] = { a: 1, f: [] }; return 0; }
      return hofCall(fr, l[1].f[0], 6, 1, 2);
    case 1: l[0] = { a: 0, f: [l[6]] }; return 0;
    default: return 2;
  }
}"#,
    ),
    (
        "resMap",
        "[1, 2, 7]",
        r#"function hofResMap(fr) {
  const l = fr.l;
  switch (fr.bb) {
    case 0:
      if (l[1].a !== 0) { l[0] = { a: 1, f: [l[1].f[0]] }; return 0; }
      return hofCall(fr, l[1].f[0], 6, 1, 2);
    case 1: l[0] = { a: 0, f: [l[6]] }; return 0;
    default: return 2;
  }
}"#,
    ),
    (
        "resMapErr",
        "[1, 2, 7]",
        r#"function hofResMapErr(fr) {
  const l = fr.l;
  switch (fr.bb) {
    case 0:
      if (l[1].a === 0) { l[0] = { a: 0, f: [l[1].f[0]] }; return 0; }
      return hofCall(fr, l[1].f[0], 6, 1, 2);
    case 1: l[0] = { a: 1, f: [l[6]] }; return 0;
    default: return 2;
  }
}"#,
    ),
];

const HOF_PRELUDE: &str = r#"function hofCall(fr, a, dest, next, cleanup) {
  const fv = fr.l[2];
  fr.cs = [fv.f, fv.e === null ? [a] : [fv.e, a], dest, next, cleanup, fr.l[7], 0];
  return 1;
}
"#;

/// `--ui` の出力に足すランタイム（`mount` の export・木の検査・閉じた DOM アダプター。ADR 0040）。
const UI_RUNTIME: &str = concat!(
    include_str!("ui_dom.js"),
    "\n",
    include_str!("ui_client.js"),
    "\n",
    include_str!("ui_runtime.js")
);

/// 生成物に同梱するランタイム（枠の積み山・境界の検査・ホスト呼び出し）。外部のコードも Node.js の API も要求しない。
const RUNTIME: &str = r#"const floatBitsView = new DataView(new ArrayBuffer(8));

// Float の binary64 と Int の符号付き i64 の間でビットを再解釈する。
// NaN の符号・ペイロードは JS エンジンに依存する（ADR 0039／0042）。
function floatToBits(x) {
  floatBitsView.setFloat64(0, x);
  return floatBitsView.getBigInt64(0);
}

function floatFromBits(x) {
  floatBitsView.setBigInt64(0, x);
  return floatBitsView.getFloat64(0);
}

function fmtFloat(x) {
  if (x !== x) return "NaN";
  if (x === Infinity) return "inf";
  if (x === -Infinity) return "-inf";
  if (x === 0) return Object.is(x, -0) ? "-0.0" : "0.0";
  const ax = Math.abs(x);
  const e = ax.toExponential();
  const m = e.indexOf("e");
  const exp10 = Number(e.slice(m + 1));
  let digits = e.slice(0, m).replace(".", "");
  // 最短桁の候補が 2 つ（D と D+1）ちょうど等距離のとき、JS は偶数側、Rust の整形は切り上げ側を選ぶ。
  const dv = new DataView(new ArrayBuffer(8));
  dv.setFloat64(0, ax);
  const hi = dv.getUint32(0);
  const lo = dv.getUint32(4);
  const be = (hi >>> 20) & 0x7ff;
  const frac = (BigInt(hi & 0xfffff) << 32n) | BigInt(lo);
  const man = be === 0 ? frac : frac | (1n << 52n);
  const bin = be === 0 ? -1074 : be - 1075;
  const q = exp10 - (digits.length - 1);
  const d = BigInt(digits);
  const scaleUp = (10n ** BigInt(Math.max(q, 0))) * (2n ** BigInt(Math.max(-bin, 0)));
  const rhs = man * (2n ** BigInt(Math.max(bin, 0))) * (10n ** BigInt(Math.max(-q, 0)));
  let point = exp10 + 1;
  if (2n * rhs === (2n * d + 1n) * scaleUp) {
    const up = (d + 1n).toString();
    if (up.length === digits.length) digits = up;
  }
  let t;
  if (point <= 0) t = "0." + "0".repeat(-point) + digits;
  else if (point >= digits.length) t = digits + "0".repeat(point - digits.length) + ".0";
  else t = digits.slice(0, point) + "." + digits.slice(point);
  return x < 0 ? "-" + t : t;
}

function cmpStr(a, b) {
  if (a === b) return 0;
  const n = Math.min(a.length, b.length);
  for (let i = 0; i < n; i++) {
    let x = a.charCodeAt(i);
    let y = b.charCodeAt(i);
    if (x !== y) {
      if (x >= 0xd800 && y >= 0xd800) {
        x = x >= 0xe000 ? x - 0x800 : x + 0x2000;
        y = y >= 0xe000 ? y - 0x800 : y + 0x2000;
      }
      return x < y ? -1 : 1;
    }
  }
  return a.length < b.length ? -1 : a.length > b.length ? 1 : 0;
}

function charCount(s) {
  let n = 0;
  for (let i = 0; i < s.length; i++) {
    const c = s.charCodeAt(i);
    if (c >= 0xd800 && c <= 0xdbff) i++;
    n++;
  }
  return BigInt(n);
}

function isSpace(c) {
  return (c >= 0x09 && c <= 0x0d) || c === 0x20 || c === 0x85 || c === 0xa0 || c === 0x1680 ||
    (c >= 0x2000 && c <= 0x200a) || c === 0x2028 || c === 0x2029 || c === 0x202f || c === 0x205f || c === 0x3000;
}

function trimStr(s) {
  let i = 0;
  let j = s.length;
  while (i < j && isSpace(s.charCodeAt(i))) i++;
  while (j > i && isSpace(s.charCodeAt(j - 1))) j--;
  return s.slice(i, j);
}

function wellFormed(s) {
  for (let i = 0; i < s.length; i++) {
    const c = s.charCodeAt(i);
    if (c >= 0xd800 && c <= 0xdbff) {
      const d = i + 1 < s.length ? s.charCodeAt(i + 1) : 0;
      if (d < 0xdc00 || d > 0xdfff) return false;
      i++;
    } else if (c >= 0xdc00 && c <= 0xdfff) {
      return false;
    }
  }
  return true;
}

function hostLog(text) {
  if (S.hostFail !== null) return false;
  try {
    const r = S.log.call(S.host, text);
    if (r !== undefined && r !== null && typeof r.then === "function") {
      try { r.then(undefined, () => {}); } catch (_) {}
      if (S.hostFail === null) S.hostFail = "host.log が Promise を返した";
    }
  } catch (e) {
    let m;
    try { m = String(e); } catch (_) { m = "（文字列にできない例外値）"; }
    if (S.hostFail === null) S.hostFail = "host.log が例外を投げた: " + m;
  }
  return S.hostFail === null;
}

// 破棄の記録をホストへ渡す（--trace-drops の生成物だけ）。失敗は log と同じくホスト境界の失敗とし、
// 以後の記録は渡さない（cleanup の破棄自体は続ける）。言語上の停止が先に立っている場合はそちらを保つ。
function hostTrace(text) {
  if (S.traceDead) return;
  try {
    const r = S.traceDrop.call(S.host, text);
    if (r !== undefined && r !== null && typeof r.then === "function") {
      try { r.then(undefined, () => {}); } catch (_) {}
      S.traceDead = true;
      if (S.hostFail === null && S.stop < 0) S.hostFail = "host.traceDrop が Promise を返した";
    }
  } catch (e) {
    S.traceDead = true;
    let m;
    try { m = String(e); } catch (_) { m = "（文字列にできない例外値）"; }
    if (S.hostFail === null && S.stop < 0) S.hostFail = "host.traceDrop が例外を投げた: " + m;
  }
}

const SIL = Symbol("sil");
const RC = Symbol("rc");

function mkEnv(e) {
  e[RC] = 1;
  return e;
}

function copyFn(v) {
  if (v.e === null) return v;
  v.e[RC] = (v.e[RC] || 1) + 1;
  return { f: v.f, e: v.e };
}

function silFn(v) {
  if (v.e === null) return v;
  const c = { f: v.f, e: v.e };
  c[SIL] = 1;
  return c;
}

// 値の破棄を評価器の `trace_drops` と同じ順で記録する（構造体だけが記録の対象で、
// 移動済みの欄を持つ構造体は自分を記録せず、欄・要素を宣言順にたどる。影写しは記録しない）。
function cellSet(s, v, dd) {
  const old = s.x.x;
  s.x.x = v;
  dropVal(dd, old);
  return null;
}

function dropVal(ty0, v0) {
  if (!REAL_DROPS || ty0 === 0) return;
  const st = [[ty0, v0]];
  while (st.length > 0) {
    const t = st.pop();
    const v = t[1];
    if (v === undefined || v === null) continue;
    if (typeof v === "object" && v[SIL] === 1) continue;
    const d = DROP_TYS[t[0]];
    switch (d.k) {
      case "struct": {
        let moved = false;
        for (let i = 0; i < d.e.length; i++) if (v[i] === undefined) moved = true;
        if (TRACE_DROPS && !moved) hostTrace(show(d.s, v, true));
        for (let i = d.e.length - 1; i >= 0; i--) st.push([d.e[i], v[i]]);
        break;
      }
      case "tuple":
        for (let i = d.e.length - 1; i >= 0; i--) st.push([d.e[i], v[i]]);
        break;
      case "list":
        for (let i = v.length - 1; i >= 0; i--) st.push([d.e, v[i]]);
        break;
      case "enum": {
        const es = d.v[v.a];
        for (let i = es.length - 1; i >= 0; i--) st.push([es[i], v.f[i]]);
        break;
      }
      case "shared":
        if (--v.rc === 0) st.push([d.e, v.x]);
        break;
      case "cell":
        st.push([d.e, v.x]);
        break;
      case "mount":
        mountCleanup(v);
        break;
      case "fn":
        if (v.e !== null) {
          const rc = (v.e[RC] || 1) - 1;
          v.e[RC] = rc;
          if (rc === 0 && ENV_DROP[v.f] >= 0) st.push([ENV_DROP[v.f], v.e]);
        }
        break;
      default:
        break;
    }
  }
}

function entryFail(message) {
  return { ok: false, failure: { kind: "entry", message } };
}

function finishFail() {
  // 最初の言語上の停止を、cleanup 中のホスト側の例外で上書きしない。
  if (S.hostFail !== null && S.stop < 0) return { ok: false, failure: { kind: "host", message: S.hostFail } };
  const s = STOPS[S.stop];
  return { ok: false, failure: { kind: "stop", stop: { kind: s.kind, func: s.func, line: s.line, during: s.during } } };
}

class InternalError extends Error {}

function run(g0, args) {
  const frames = [];
  const push = (g, a) => {
    const l = new Array(NLOCALS[g]).fill(null);
    for (let i = 0; i < a.length; i++) l[PARAMS[g][i]] = a[i];
    frames.push({ g, bb: 0, l, cs: null, dest: 0, next: 0, cleanup: 0 });
    S.used += COST[g];
  };
  push(g0, args);
  for (;;) {
    const fr = frames[frames.length - 1];
    const r = FUNCS[fr.g](fr);
    if (r === 1) {
      const [g, a, dest, next, cleanup, stop, dd] = fr.cs;
      if (S.hostFail !== null && S.stop < 0) {
        fr.bb = cleanup;
        continue;
      }
      if (S.used + COST[g] > LIMIT) {
        S.stop = stop;
        fr.bb = cleanup;
        continue;
      }
      fr.dest = dest; fr.next = next; fr.cleanup = cleanup; fr.dd = dd;
      push(g, a);
    } else if (r === 0 || r === 2) {
      const v = fr.l[0];
      // 高階操作の枠が持つ関数値（と、停止時の map の途中結果）は、枠を畳むときに破棄する。
      if (fr.g >= NFN) {
        if (r === 2 && fr.g === HOF_MAP_IDX) dropVal(fr.l[8], fr.l[4]);
        dropVal(FN_DROP, fr.l[2]);
      }
      frames.pop();
      S.used -= COST[fr.g];
      if (frames.length === 0) return r === 0 ? { ok: true, value: v } : { ok: false };
      const c = frames[frames.length - 1];
      if (r === 0 && S.hostFail === null) {
        dropVal(c.dd, c.l[c.dest]);
        c.l[c.dest] = v;
        c.bb = c.next;
      } else {
        c.bb = c.cleanup;
      }
    } else {
      throw new InternalError("到達しないはずの基本ブロックに来た");
    }
  }
}

function exec(args) {
  const r = run(0, args);
  return r.ok ? r : finishFail();
}

// 回転: 有効幅は w が 32 のとき 32、それ以外は 64。量は n の下位ビット（負も 2 の補数）。32 ビット幅の結果は非負。
function rot(x, n, w, left) {
  const bits = w === 32n ? 32n : 64n;
  const mask = (1n << bits) - 1n;
  const u = BigInt.asUintN(Number(bits), x);
  let k = BigInt.asUintN(Number(bits), n) & (bits - 1n);
  if (!left) k = (bits - k) & (bits - 1n);
  const r = ((u << k) | (u >> (bits - k))) & mask;
  return bits === 32n ? r : BigInt.asIntN(64, r);
}

// 算術右シフト。量は下位 6 ビット（0..=63 の外は評価器が止まるため、ネイティブ（Cranelift の sshr）と同じく丸める）。
function ashr(x, n) {
  return x >> BigInt.asUintN(6, n);
}

class EntryError extends Error {}

function mv(c, k) {
  const v = c[k];
  c[k] = undefined;
  return v;
}

function toInt(x) {
  if (Number.isFinite(x)) {
    const t = Math.trunc(x);
    if (t >= -9223372036854775808 && t < 9223372036854775808) return { a: 0, f: [BigInt(t)] };
  }
  return { a: 1, f: [] };
}

function parseInt64(s) {
  if (/^-?[0-9]+$/.test(s)) {
    const n = BigInt(s);
    if (n >= INT_MIN && n <= INT_MAX) return { a: 0, f: [n] };
  }
  return { a: 1, f: [null] };
}

function unwrapOr(v, d, dd) {
  if (v.a === 0) { dropVal(dd, d); return v.f[0]; }
  return d;
}

function okOr(v, e, dd) {
  if (v.a === 0) { dropVal(dd, e); return { a: 0, f: [v.f[0]] }; }
  return { a: 1, f: [e] };
}

function resOk(v, dd) {
  if (v.a === 0) return { a: 0, f: [v.f[0]] };
  dropVal(dd, v.f[0]);
  return { a: 1, f: [] };
}

function dbgEsc(cp) {
  let lo = 0;
  let hi = DBG_ESC.length / 2 - 1;
  while (lo <= hi) {
    const mid = (lo + hi) >> 1;
    if (cp < DBG_ESC[2 * mid]) hi = mid - 1;
    else if (cp > DBG_ESC[2 * mid + 1]) lo = mid + 1;
    else return true;
  }
  return false;
}

// Rust の `{:?}`（String）と同じ引用符つきの表示。
function debugStr(s) {
  let o = "\"";
  for (const ch of s) {
    const cp = ch.codePointAt(0);
    if (ch === "\"") o += "\\\"";
    else if (ch === "\\") o += "\\\\";
    else if (ch === "\n") o += "\\n";
    else if (ch === "\r") o += "\\r";
    else if (ch === "\t") o += "\\t";
    else if (cp === 0) o += "\\0";
    else if (dbgEsc(cp)) o += "\\u{" + cp.toString(16) + "}";
    else o += ch;
  }
  return o + "\"";
}

// 型記述子に従う値の変換（明示的な作業スタック。深い入れ子でも JS の呼び出しスタックを使わない）。
// mode 0: ホストの値 -> 内部（検査して複製）、1: 内部 -> ホストの値（複製）、2: 内部 -> 内部（深い複製。`.clone()`）、
// 3: 内部 -> 内部の影写し（評価器の `shadow`・ネイティブの `copy_val` と同じく `Bytes` は共有し、それ以外は複製する。
// `List.map` の要素と `Copy` の集成値の読み）。
function conv(ty0, v0, mode) {
  const out = [undefined];
  const stack = [[ty0, v0, out, 0]];
  const path = mode === 0 ? new Set() : null;
  const bad = (m) => { throw new EntryError(m); };
  while (stack.length > 0) {
    const t = stack.pop();
    if (t.length === 1) { path.delete(t[0]); continue; }
    const v = t[1];
    const c = t[2];
    const k = t[3];
    const d = TYS[t[0]];
    switch (d.k) {
      case "int":
        if (mode === 0 && (typeof v !== "bigint" || v < INT_MIN || v > INT_MAX)) bad("i64 の範囲の bigint でなければならない");
        c[k] = v;
        break;
      case "float":
        if (mode === 0 && typeof v !== "number") bad("number（Float）でなければならない");
        c[k] = v;
        break;
      case "bool":
        if (mode === 0 && typeof v !== "boolean") bad("boolean でなければならない");
        c[k] = v;
        break;
      case "unit":
        if (mode === 0 && v !== null) bad("null（Unit）でなければならない");
        c[k] = v;
        break;
      case "perr":
        if (mode === 0 && v !== null) bad("null（ParseError）でなければならない");
        c[k] = v;
        break;
      case "str":
        if (mode === 0) {
          if (typeof v !== "string") bad("string でなければならない");
          if (!wellFormed(v)) bad("孤立サロゲートを含まない UTF-16 でなければならない");
        }
        c[k] = v;
        break;
      case "fn":
        if (mode < 2) bad("関数値は境界を渡れない");
        c[k] = mode === 3 ? silFn(v) : copyFn(v);
        break;
      case "tuple":
      case "struct": {
        const n = d.e.length;
        let src = v;
        if (mode === 0) {
          // host の値の各プロパティ（`fields`・`length`）は 1 回だけ読む（getter／Proxy で読みのたびに値が変わっても、検査した値だけを使う。Issue #937）。
          if (d.k === "tuple") {
            if (!Array.isArray(v) || v.length !== n) bad("組は要素数 " + n + " の array でなければならない");
          } else {
            const fl = v === null || typeof v !== "object" ? undefined : v.fields;
            if (!Array.isArray(fl) || fl.length !== n) bad("構造体 " + d.n + " は fields が " + n + " 個の { fields } でなければならない");
            src = fl;
          }
          if (path.has(v)) bad("循環した値は渡せない");
          path.add(v);
          stack.push([v]);
        }
        const dst = new Array(n);
        if (mode === 3) dst[SIL] = 1;
        c[k] = mode === 1 && d.k === "struct" ? { fields: dst } : dst;
        for (let i = n - 1; i >= 0; i--) stack.push([d.e[i], src[i], dst, i]);
        break;
      }
      case "list": {
        if (mode === 0) {
          if (!Array.isArray(v)) bad("List は array でなければならない");
          if (path.has(v)) bad("循環した値は渡せない");
          path.add(v);
          stack.push([v]);
        }
        const len = v.length;
        const dst = new Array(len);
        if (mode === 3) dst[SIL] = 1;
        c[k] = dst;
        for (let i = len - 1; i >= 0; i--) stack.push([d.e, v[i], dst, i]);
        break;
      }
      case "shared":
      case "cell":
        if (mode < 2) bad("共有・可変の入れ物は境界を渡れない");
        // `Shared` の複製は同じ実体を指し参照数を足す。`Cell` の複製は中身も複製した独立の入れ物。
        if (d.k === "shared") {
          if (mode === 2) v.rc++;
          c[k] = v;
        } else if (mode === 2 || mode === 3) {
          const cp = { x: undefined };
          if (mode === 3) cp[SIL] = 1;
          c[k] = cp;
          stack.push([d.e, v.x, cp, "x"]);
        } else {
          c[k] = v;
        }
        break;
      case "bytes": {
        if (mode === 0) {
          if (!(v instanceof Uint8Array)) bad("Bytes は Uint8Array でなければならない");
          if (typeof SharedArrayBuffer !== "undefined" && v.buffer instanceof SharedArrayBuffer) bad("共有 ArrayBuffer は渡せない");
          const cp = new Uint8Array(v);
          c[k] = { d: cp, n: cp.length };
        } else if (mode === 1) {
          c[k] = v.d.slice(0, v.n);
        } else if (mode === 3) {
          c[k] = v;
        } else {
          const cp = v.d.slice(0, v.n);
          c[k] = { d: cp, n: cp.length };
        }
        break;
      }
      case "enum": {
        let arm;
        let fs;
        if (mode === 0) {
          // `tag`・`fields`・`length` は 1 回だけ読む（Issue #937）。
          const tg = v === null || typeof v !== "object" ? undefined : v.tag;
          if (typeof tg !== "number" || !Number.isInteger(tg) || tg < 0 || tg >= d.v.length) bad("列挙型 " + d.n + " は腕番号 tag を持つ { tag, fields } でなければならない");
          arm = tg;
          fs = v.fields;
          if (!Array.isArray(fs) || fs.length !== d.v[arm].e.length) bad("列挙型 " + d.n + " の腕 " + d.v[arm].n + " は fields が " + d.v[arm].e.length + " 個でなければならない");
          if (path.has(v)) bad("循環した値は渡せない");
          path.add(v);
          stack.push([v]);
        } else {
          arm = v.a;
          fs = v.f;
        }
        const es = d.v[arm].e;
        const dst = new Array(es.length);
        if (mode === 3) dst[SIL] = 1;
        c[k] = mode === 1 ? { tag: arm, fields: dst } : { a: arm, f: dst };
        if (mode === 3 && mode !== 1) c[k][SIL] = 1;
        for (let i = es.length - 1; i >= 0; i--) stack.push([es[i], fs[i], dst, i]);
        break;
      }
      default:
        throw new Error("型記述子が不正");
    }
  }
  return out[0];
}

// Displayable の表示（Rust 側の評価器と同じ形。`quote` は文字列に引用符をつける）。
// `Shared`／`Cell` の入れ子は SHOW_BOX_MAX 段までで、上限の段は中身を `…` に省く（循環の表示を有限にする。評価器・Wasm と同じ値）。
const SHOW_BOX_MAX = 16;
function show(ty0, v0, quote0) {
  const out = [];
  const st = [[ty0, v0, quote0, 0]];
  while (st.length > 0) {
    const t = st.pop();
    if (typeof t === "string") { out.push(t); continue; }
    const v = t[1];
    const d = TYS[t[0]];
    let pieces = null;
    switch (d.k) {
      case "int": out.push(String(v)); break;
      case "float": out.push(fmtFloat(v)); break;
      case "bool": out.push(v ? "true" : "false"); break;
      case "unit": out.push("()"); break;
      case "perr": out.push("ParseError"); break;
      case "str": out.push(t[2] ? debugStr(v) : v); break;
      case "bytes": out.push("Bytes([" + Array.from(v.d.subarray(0, v.n)).join(", ") + "])"); break;
      case "fn": out.push("<関数>"); break;
      case "cell": pieces = t[3] >= SHOW_BOX_MAX ? ["Cell(…)"] : ["Cell(", [d.e, v.x, true, t[3] + 1], ")"]; break;
      case "shared": pieces = t[3] >= SHOW_BOX_MAX ? ["Shared(…)"] : ["Shared(", [d.e, v.x, true, t[3] + 1], ")"]; break;
      case "mref": pieces = [[d.e, v.c[v.k], t[2], t[3]]]; break;
      case "list": {
        pieces = ["["];
        for (let i = 0; i < v.length; i++) {
          if (i > 0) pieces.push(", ");
          pieces.push([d.e, v[i], true, t[3]]);
        }
        pieces.push("]");
        break;
      }
      case "tuple": {
        pieces = ["("];
        for (let i = 0; i < d.e.length; i++) {
          if (i > 0) pieces.push(", ");
          pieces.push([d.e[i], v[i], true, t[3]]);
        }
        pieces.push(")");
        break;
      }
      case "struct": {
        pieces = [d.n + " { "];
        for (let i = 0; i < d.e.length; i++) {
          if (i > 0) pieces.push(", ");
          pieces.push(d.fn[i] + ": ");
          pieces.push([d.e[i], v[i], true, t[3]]);
        }
        pieces.push(" }");
        break;
      }
      default: {
        const vd = d.v[v.a];
        pieces = [d.opt ? vd.n : d.n + "." + vd.n];
        if (vd.e.length > 0) {
          pieces.push("(");
          for (let i = 0; i < vd.e.length; i++) {
            if (i > 0) pieces.push(", ");
            pieces.push([vd.e[i], v.f[i], true, t[3]]);
          }
          pieces.push(")");
        }
      }
    }
    if (pieces !== null) for (let i = pieces.length - 1; i >= 0; i--) st.push(pieces[i]);
  }
  return out.join("");
}

function listGet(a, i) {
  if (i >= 0n && i < BigInt(a.length)) return { a: 0, f: [a[Number(i)]] };
  return { a: 1, f: [] };
}

function listGetMut(a, i) {
  if (i >= 0n && i < BigInt(a.length)) return { a: 0, f: [{ c: a, k: Number(i) }] };
  return { a: 1, f: [] };
}

function listPush(a, x) {
  a.push(x);
  return null;
}

function sumInt(a) {
  if (a.length === 0) return 0n;
  let acc = a[0];
  for (let i = 1; i < a.length; i++) {
    acc += a[i];
    if (acc < INT_MIN || acc > INT_MAX) return null;
  }
  return acc;
}

function sumFloat(a) {
  if (a.length === 0) return 0;
  let acc = a[0];
  for (let i = 1; i < a.length; i++) acc += a[i];
  return acc;
}

// 値の等しさ（評価器の val_eq と同じ。明示的な作業スタックで深い入れ子でも JS の呼び出しスタックを使わない）。
function eqv(ty0, a0, b0) {
  const stack = [[ty0, a0, b0]];
  while (stack.length > 0) {
    const [ty, a, b] = stack.pop();
    const d = TYS[ty];
    switch (d.k) {
      case "int":
      case "float":
      case "bool":
      case "str":
      case "unit":
      case "perr":
        if (a !== b) return false;
        break;
      case "bytes": {
        if (a.n !== b.n) return false;
        for (let i = 0; i < a.n; i++) if (a.d[i] !== b.d[i]) return false;
        break;
      }
      case "tuple":
      case "struct":
        for (let i = d.e.length - 1; i >= 0; i--) stack.push([d.e[i], a[i], b[i]]);
        break;
      case "list": {
        if (a.length !== b.length) return false;
        for (let i = a.length - 1; i >= 0; i--) stack.push([d.e, a[i], b[i]]);
        break;
      }
      case "enum": {
        if (a.a !== b.a) return false;
        const es = d.v[a.a].e;
        for (let i = es.length - 1; i >= 0; i--) stack.push([es[i], a.f[i], b.f[i]]);
        break;
      }
      case "mref":
        stack.push([d.e, a.c[a.k], b.c[b.k]]);
        break;
      default:
        // 未知の型記述子を「等しくない」として黙って通さない（生成器の不具合）。
        throw new InternalError("eqv: 未知の型記述子 " + String(d.k));
    }
  }
  return true;
}

// 値の順序（評価器の cmp_val と同じ。比べられないものは null）。
function cmpv(ty, a, b) {
  const d = TYS[ty];
  switch (d.k) {
    case "int": return a < b ? -1 : a > b ? 1 : 0;
    case "float": return a < b ? -1 : a > b ? 1 : a === b ? 0 : null;
    case "bool": return a === b ? 0 : a ? 1 : -1;
    case "str": return cmpStr(a, b);
    case "bytes": {
      const n = Math.min(a.n, b.n);
      for (let i = 0; i < n; i++) if (a.d[i] !== b.d[i]) return a.d[i] < b.d[i] ? -1 : 1;
      return a.n < b.n ? -1 : a.n > b.n ? 1 : 0;
    }
    case "mref": return cmpv(d.e, a.c[a.k], b.c[b.k]);
    case "tuple": {
      for (let i = 0; i < d.e.length; i++) {
        const o = cmpv(d.e[i], a[i], b[i]);
        if (o !== 0) return o;
      }
      return 0;
    }
    case "list": {
      const n = Math.min(a.length, b.length);
      for (let i = 0; i < n; i++) {
        const o = cmpv(d.e, a[i], b[i]);
        if (o !== 0) return o;
      }
      return a.length < b.length ? -1 : a.length > b.length ? 1 : 0;
    }
    default: return null;
  }
}

function listBest(a, ty, isMax) {
  let best = 0;
  for (let i = 1; i < a.length; i++) {
    const o = cmpv(ty, a[i], a[best]);
    if (isMax ? o === 1 : o === -1) best = i;
  }
  return a[best];
}

function bNew() {
  return { d: new Uint8Array(16), n: 0 };
}

function bGrow(b, extra) {
  const need = b.n + extra;
  if (need > b.d.length) {
    let cap = b.d.length * 2;
    if (cap < need) cap = need;
    const nd = new Uint8Array(cap);
    nd.set(b.d.subarray(0, b.n));
    b.d = nd;
  }
}

function bErr(m) {
  return { a: 1, f: [m] };
}

function bFromList(a) {
  const d = new Uint8Array(a.length);
  for (let i = 0; i < a.length; i++) {
    if (a[i] < 0n || a[i] > 255n) return bErr("0..=255 の範囲外");
    d[i] = Number(a[i]);
  }
  return { a: 0, f: [{ d, n: d.length }] };
}

function bGet(b, i) {
  if (i >= 0n && i < BigInt(b.n)) return { a: 0, f: [BigInt(b.d[Number(i)])] };
  return { a: 1, f: [] };
}

function bSet(b, i, v) {
  if (i >= 0n && v >= 0n && v <= 255n) {
    if (i < BigInt(b.n)) {
      b.d[Number(i)] = Number(v);
      return { a: 0, f: [null] };
    }
    return bErr("インデックス範囲外");
  }
  return bErr("不正な引数");
}

function bPush(b, v) {
  bGrow(b, 1);
  b.d[b.n++] = Number(BigInt.asUintN(8, v));
  return null;
}

function bSlice(b, s, e) {
  if (s >= 0n && s <= e) {
    if (e <= BigInt(b.n)) {
      const d = b.d.slice(Number(s), Number(e));
      return { a: 0, f: [{ d, n: d.length }] };
    }
    return bErr("範囲外");
  }
  return bErr("範囲不正");
}

function bConcat(a, b) {
  const d = new Uint8Array(a.n + b.n);
  d.set(a.d.subarray(0, a.n));
  d.set(b.d.subarray(0, b.n), a.n);
  return { d, n: d.length };
}

// 定数時間の比較（`ct_eq`）: 長さが違えば false。同じ長さなら全バイトを見て（早期終了なし）差の OR を取る。
function ctEq(a, b) {
  if (a.n !== b.n) return false;
  let diff = 0;
  for (let i = 0; i < a.n; i++) diff |= a.d[i] ^ b.d[i];
  return diff === 0;
}

function bExtend(a, b) {
  bGrow(a, b.n);
  a.d.set(b.d.subarray(0, b.n), a.n);
  a.n += b.n;
  return null;
}

function bPushN(b, v, w, le) {
  bGrow(b, w);
  const x = BigInt.asUintN(8 * w, v);
  for (let i = 0; i < w; i++) {
    const byte = Number((x >> BigInt(8 * i)) & 0xffn);
    b.d[b.n + (le ? i : w - 1 - i)] = byte;
  }
  b.n += w;
  return null;
}

function bReadU32Be(b, off) {
  if (off >= 0n && off + 4n <= BigInt(b.n)) {
    const o = Number(off);
    const x = ((b.d[o] << 24) | (b.d[o + 1] << 16) | (b.d[o + 2] << 8) | b.d[o + 3]) >>> 0;
    return { a: 0, f: [BigInt(x)] };
  }
  return { a: 1, f: [] };
}

// Rust の `String::from_utf8` の失敗の文言（有効な範囲の終わりと、不正な列の長さ）。
function utf8Err(b, n) {
  let i = 0;
  while (i < n) {
    const first = b[i];
    if (first < 128) { i++; continue; }
    const bad = (len) => len === null
      ? "incomplete utf-8 byte sequence from index " + i
      : "invalid utf-8 sequence of " + len + " bytes from index " + i;
    const at = (k) => (i + k < n ? b[i + k] : -1);
    const cont = (c) => (c & 0xc0) === 0x80;
    if (first >= 0xc2 && first <= 0xdf) {
      const c1 = at(1);
      if (c1 === -1) return bad(null);
      if (!cont(c1)) return bad(1);
      i += 2;
    } else if (first >= 0xe0 && first <= 0xef) {
      const c1 = at(1);
      if (c1 === -1) return bad(null);
      const ok = (first === 0xe0 && c1 >= 0xa0 && c1 <= 0xbf) || (first >= 0xe1 && first <= 0xec && c1 >= 0x80 && c1 <= 0xbf) ||
        (first === 0xed && c1 >= 0x80 && c1 <= 0x9f) || (first >= 0xee && c1 >= 0x80 && c1 <= 0xbf);
      if (!ok) return bad(1);
      const c2 = at(2);
      if (c2 === -1) return bad(null);
      if (!cont(c2)) return bad(2);
      i += 3;
    } else if (first >= 0xf0 && first <= 0xf4) {
      const c1 = at(1);
      if (c1 === -1) return bad(null);
      const ok = (first === 0xf0 && c1 >= 0x90 && c1 <= 0xbf) || (first >= 0xf1 && first <= 0xf3 && c1 >= 0x80 && c1 <= 0xbf) ||
        (first === 0xf4 && c1 >= 0x80 && c1 <= 0x8f);
      if (!ok) return bad(1);
      const c2 = at(2);
      if (c2 === -1) return bad(null);
      if (!cont(c2)) return bad(2);
      const c3 = at(3);
      if (c3 === -1) return bad(null);
      if (!cont(c3)) return bad(3);
      i += 4;
    } else {
      return bad(1);
    }
  }
  return null;
}

function bToStr(b) {
  const e = utf8Err(b.d, b.n);
  if (e !== null) return bErr(e);
  return { a: 0, f: [new TextDecoder("utf-8", { fatal: true, ignoreBOM: true }).decode(b.d.subarray(0, b.n))] };
}

function strLines(s) {
  const p = s.split("\n");
  if (p.length > 0 && p[p.length - 1] === "") p.pop();
  return p.map((l) => (l.endsWith("\r") ? l.slice(0, -1) : l));
}

function strAsBytes(s) {
  const d = new TextEncoder().encode(s);
  return { d, n: d.length };
}

function prepare(args, host) {
  if (!Array.isArray(args) || args.length !== ENTRY_PARAMS.length) {
    return { fail: entryFail("引数の個数が入口と違う") };
  }
  const vals = [];
  for (let i = 0; i < ENTRY_PARAMS.length; i++) {
    try {
      vals.push(conv(ENTRY_PARAMS[i], args[i], 0));
    } catch (e) {
      if (e instanceof EntryError) return { fail: entryFail("引数 " + i + ": " + e.message) };
      throw e;
    }
  }
  let log = null;
  if (NEEDS_LOG) {
    if (host !== null && typeof host === "object") log = host.log;
    if (typeof log !== "function") return { fail: entryFail("この生成物には host.log（関数）が必要") };
  }
  let traceDrop = null;
  if (TRACE_DROPS) {
    if (host !== null && typeof host === "object") traceDrop = host.traceDrop;
    if (typeof traceDrop !== "function") {
      return { fail: { ok: false, failure: { kind: "host", message: "この生成物には host.traceDrop（関数）が必要" } } };
    }
  }
  return { vals, log, traceDrop };
}

// 入口の引数の篩型条件を、入口を実行する前に検査する（ADR 0039 決定 4）。
// 戻りは null（合格）、または失敗の応答。条件式の中の停止は言語上の停止として返す。
function checkEntryRefined(vals) {
  const st = [];
  for (let i = ENTRY_PARAM_CHECKS.length - 1; i >= 0; i--) {
    if (ENTRY_PARAM_CHECKS[i] >= 0) st.push([ENTRY_PARAM_CHECKS[i], vals[i], 0]);
  }
  while (st.length > 0) {
    const t = st.pop();
    const d = ENTRY_CHECK_TYS[t[0]];
    const v = t[1];
    if (t[2] === 1) {
      const r = run(d.f, [conv(d.d, v, 3)]);
      if (!r.ok) return finishFail();
      if (r.value.a !== 0) return entryFail("篩型 " + d.n + " の条件を満たしていない");
      continue;
    }
    switch (d.k) {
      case "refined":
        st.push([t[0], v, 1]);
        if (d.e >= 0) st.push([d.e, v, 0]);
        break;
      case "list":
        if (d.e >= 0) for (let i = v.length - 1; i >= 0; i--) st.push([d.e, v[i], 0]);
        break;
      case "tuple":
      case "struct":
        for (let i = d.e.length - 1; i >= 0; i--) {
          if (d.e[i] >= 0) st.push([d.e[i], v[i], 0]);
        }
        break;
      case "enum": {
        const es = d.v[v.a];
        for (let i = es.length - 1; i >= 0; i--) {
          if (es[i] >= 0) st.push([es[i], v.f[i], 0]);
        }
        break;
      }
      default:
        break;
    }
  }
  return null;
}

export function invoke(args, host) {
  if (S !== null) {
    S.hostFail = "実行中の invoke への再入";
    return { ok: false, failure: { kind: "host", message: "実行中の invoke への再入" } };
  }
  let prep;
  try {
    prep = prepare(args, host);
  } catch (e) {
    return entryFail("引数または host の読み取りで例外");
  }
  if (prep.fail) return prep.fail;
  const vals = prep.vals;
  const log = prep.log;
  S = { host, log, traceDrop: prep.traceDrop, traceDead: false, hostFail: null, stop: -1, used: 0 };
  try {
    const bad = checkEntryRefined(vals);
    if (bad !== null) return bad;
    if (S.hostFail !== null) return finishFail();
    const r = exec(vals);
    if (r.ok) {
      const inner = r.value;
      r.value = conv(ENTRY_RET, inner, 1);
      // 戻り値を取り出した後、Sigil 内の所有値を規則どおり破棄する（ADR 0039 決定 4）。
      dropVal(ENTRY_RET_DROP, inner);
      if (S.hostFail !== null) return finishFail();
    }
    return r;
  } catch (e) {
    return { ok: false, failure: { kind: "internal", message: e instanceof InternalError ? e.message : String(e) } };
  } finally {
    S = null;
  }
}
"#;

/// 検査の記述子の書式（JS の object リテラル。篩型の節は検査の関数の添字と、基底型の型記述子の番号を持つ）。
impl<'a> super::check_desc::Fmt for Gen<'a> {
    fn refined(&mut self, name: &str, inner: &str, sir: &Ty) -> String {
        let f = self.check_index.get(name).copied().unwrap_or(usize::MAX);
        let d = self.desc(sir);
        format!(
            "{{ k: \"refined\", f: {f}, e: {inner}, d: {d}, n: {} }}",
            js_str(name)
        )
    }
    fn list(&mut self, e: &str) -> String {
        format!("{{ k: \"list\", e: {e} }}")
    }
    fn strukt(&mut self, es: &[String]) -> String {
        format!("{{ k: \"struct\", e: [{}] }}", es.join(", "))
    }
    fn enum_(&mut self, vs: &[Vec<String>]) -> String {
        let vs: Vec<String> = vs.iter().map(|es| format!("[{}]", es.join(", "))).collect();
        format!("{{ k: \"enum\", v: [{}] }}", vs.join(", "))
    }
    fn tuple(&mut self, es: &[String]) -> String {
        format!("{{ k: \"tuple\", e: [{}] }}", es.join(", "))
    }
    fn leaf(&mut self) -> String {
        "{ k: \"leaf\" }".to_string()
    }
}

#[cfg(test)]
mod decl_find_tests {
    use super::{decl_find, DeclFind};

    fn path(s: &str) -> Vec<String> {
        s.split('.').map(String::from).collect()
    }

    #[test]
    fn exact_match_wins_even_with_same_suffix_elsewhere() {
        let decls = vec!["app.a.Port".to_string(), "app.b.Port".to_string()];
        assert_eq!(
            decl_find(&decls, &path("app.b.Port"), |d| d),
            DeclFind::Found(&decls[1])
        );
    }

    #[test]
    fn single_suffix_match_is_found() {
        let decls = vec!["app.a.Port".to_string(), "app.b.Other".to_string()];
        assert_eq!(
            decl_find(&decls, &path("Port"), |d| d),
            DeclFind::Found(&decls[0])
        );
    }

    #[test]
    fn two_suffix_matches_are_ambiguous_not_none() {
        let decls = vec!["app.a.Port".to_string(), "app.b.Port".to_string()];
        assert_eq!(decl_find(&decls, &path("Port"), |d| d), DeclFind::Ambiguous);
    }

    #[test]
    fn no_match_and_empty_path_are_none() {
        let decls = vec!["app.a.Port".to_string()];
        assert_eq!(decl_find(&decls, &path("Nope"), |d| d), DeclFind::None);
        assert_eq!(decl_find(&decls, &[], |d| d), DeclFind::None);
    }
}
