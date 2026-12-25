//! lowering: 検査済みの構文木（`check::Typed`）から SIR（`ir`）を作る（ADR 0015 の決定 2・5）。
//!
//! - 総称関数・総称型は、入口から届く具体的な型ごとに単相化する。
//! - 局所の値の破棄は、登録簿（`Fb::reg`）で追う。停止しうる操作の `cleanup` は、その時点の登録簿を逆順に破棄して
//!   `Resume` する連鎖で、`return`・`?` の早期の抜けも同じ破棄の並び（登録簿の逆順）を通る。
//! - 値の移動は検査器の表（`Typed::moves`）に従う。表にない読みは複製（`Copy`）か借用。

mod closure;
mod expr;
mod items;
mod pattern;
mod stmt;

use crate::ast as a;
use crate::check::{Ty as CTy, Typed};
use crate::exec::{Clause, StopKind};
use crate::ir::{self, Const, Operand, Place, Rvalue, Stmt, Term};
use std::collections::HashMap;

pub struct LowerError(pub String);

/// 再開できる実行（ADR 0097 決定 7）の下ろし方で、入口の関数の最上位の文について作った情報。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SessionInfo {
    /// 最上位の文ごとの、その文が始まる基本ブロック（先頭からの並び）。各文の終わりは `Return` で、枠を保ったまま止まる。
    pub marks: Vec<ir::BlockId>,
    /// 最上位の `let` の局所と、その `let` がある文の番号。これらの局所は破棄の登録簿に入れない
    /// （停止の巻き戻しでも、文の終わりでも破棄されない。破棄は評価器の側のセッションが持つ）。
    pub lets: Vec<SessionLet>,
    /// 最上位の文として置かれた、局所全体への代入（`a = ...;`）。移動済みの値を入れ直す（再初期化）文で、
    /// 分岐の中の代入は含まない（そこは実行されないことがある）。
    pub reinit: Vec<SessionLet>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionLet {
    pub local: ir::LocalId,
    pub stmt: usize,
}

type R<T> = Result<T, LowerError>;

fn bail<T>(m: impl Into<String>) -> R<T> {
    Err(LowerError(m.into()))
}

type Mono = HashMap<String, ir::Ty>;

fn addr(e: &a::Expr) -> usize {
    e as *const a::Expr as usize
}

fn strip(e: &a::Expr) -> &a::Expr {
    match e {
        a::Expr::Paren(i) => strip(i),
        e => e,
    }
}

fn is_ref(t: &ir::Ty) -> bool {
    matches!(t, ir::Ty::Ref(_) | ir::Ty::MutRef(_))
}

fn peel(t: &ir::Ty) -> &ir::Ty {
    match t {
        ir::Ty::Ref(i) | ir::Ty::MutRef(i) => peel(i),
        t => t,
    }
}

/// 破棄の記録を残す値の型。
pub(crate) fn needs_drop(t: &ir::Ty) -> bool {
    !matches!(
        t,
        ir::Ty::Int
            | ir::Ty::Float
            | ir::Ty::Bool
            | ir::Ty::Unit
            | ir::Ty::Addr
            | ir::Ty::ParseError
            | ir::Ty::Ref(_)
            | ir::Ty::MutRef(_)
    )
}

/// 読んでも元を空にしない型（破棄の記録がない値の組を含む）。
fn trivial(t: &ir::Ty) -> bool {
    match t {
        ir::Ty::Tuple(ts) => ts.iter().all(trivial),
        t => !needs_drop(t),
    }
}

fn int_lit(s: &str) -> R<i64> {
    match s.replace('_', "").parse::<i64>() {
        Ok(n) => Ok(n),
        Err(_) => bail(format!("Int リテラル {s}")),
    }
}

#[derive(Clone)]
struct Bind {
    name: String,
    place: Place,
    ty: ir::Ty,
}

struct Bb {
    stmts: Vec<Stmt>,
    term: Option<Term>,
}

/// `while` ループの lowering 中の飛び先と破棄の基準位置（ADR 0108）。
#[derive(Clone, Copy)]
struct LoopTarget {
    head: usize,
    exit: usize,
    scope_mark: usize,
}

/// 関数 1 つを作っている途中の状態。
struct Fb {
    name: String,
    locals: Vec<ir::Local>,
    blocks: Vec<Bb>,
    cur: usize,
    params: Vec<usize>,
    scopes: Vec<Vec<Bind>>,
    /// 破棄する局所の登録簿（宣言の順）。2 つ目は文の終わりに破棄する一時の値。
    reg: Vec<(usize, bool)>,
    reg_blocks: Vec<Option<usize>>,
    resume: Option<usize>,
    line: u32,
    during: Option<(String, Clause)>,
    mono: Mono,
    ret_ty: ir::Ty,
    epilogue: usize,
    body_base: usize,
    self_local: Option<usize>,
    olds: HashMap<usize, usize>,
    /// 再開できる実行の入口の関数の本体か（`return`・`?` による早期の抜けを拒否する）。
    session_entry: bool,
    /// この関数の本体が書かれたモジュールの名前（`ir::Func::module`。ADR 0101 決定 5）。
    module: String,
    /// いま下げている `while` ループの飛び先と破棄の基準位置（外側から内側の順。ADR 0108）。
    loops: Vec<LoopTarget>,
}

impl Fb {
    fn new(name: &str, ret_ty: ir::Ty, mono: Mono, line: u32) -> Fb {
        Fb {
            name: name.to_string(),
            locals: vec![],
            blocks: vec![],
            cur: 0,
            params: vec![],
            scopes: vec![],
            reg: vec![],
            reg_blocks: vec![],
            resume: None,
            line,
            during: None,
            mono,
            ret_ty,
            epilogue: 0,
            body_base: 0,
            self_local: None,
            olds: HashMap::new(),
            session_entry: false,
            module: String::new(),
            loops: vec![],
        }
    }
}

struct Job<'a> {
    fid: usize,
    decl: &'a a::FnDecl,
    mono: Mono,
}

struct L<'a> {
    t: &'a Typed<'a>,
    fns: HashMap<&'a str, &'a a::FnDecl>,
    methods: HashMap<(String, String), &'a a::FnDecl>,
    /// トレイトの実装の関数（トレイトの名前, 型の頭, 関数の名前, 宣言, 関数。ADR 0022 決定 2）。
    trait_fns: Vec<(String, String, String, &'a a::ImplForDecl, &'a a::FnDecl)>,
    /// 宣言の番地 -> 実体名（トレイトの実装の関数は `<型>/<トレイト>.<関数>`。ADR 0022 決定 1）。
    names: HashMap<usize, String>,
    /// ADT の ID -> 型引数（入れ子の深さの計算用）。
    adt_args: HashMap<usize, Vec<ir::Ty>>,
    structs: HashMap<&'a str, &'a a::StructDecl>,
    /// 宣言（関数・構造体・篩型。番地）-> それが書かれたモジュールの名前（`File::origins`。ADR 0101 決定 5）。
    decl_module: HashMap<usize, String>,
    enums: HashMap<&'a str, &'a a::EnumDecl>,
    refined: HashMap<&'a str, &'a a::TypeDecl>,
    types: Vec<ir::TypeDef>,
    type_ids: HashMap<(String, Vec<ir::Ty>), usize>,
    strings: Vec<String>,
    string_ids: HashMap<String, usize>,
    stops: Vec<ir::StopSite>,
    stop_ids: HashMap<ir::StopSite, usize>,
    funcs: Vec<Option<ir::Func>>,
    instances: HashMap<(usize, Vec<ir::Ty>), usize>,
    queue: Vec<Job<'a>>,
    checks: HashMap<String, usize>,
    /// 入口から辿れなくても SIR に含める篩型の `check`（型名。JS 出力の入口検査用）。
    extra_checks: Vec<String>,
    /// 入口のほかに SIR へ入れる関数（Python 束縛の複数入口。ADR 0099 決定 1）。
    extra_entries: Vec<String>,
    /// `extra_entries` の SIR の番号（同じ順）。
    extra_entry_ids: Vec<usize>,
    /// `--ui` の出力（ADR 0040 決定 6）。`std.ui` の使用を SIR にする。
    ui_mode: bool,
    /// `client.fetch*` の `to_event` の戻り型と `client.mount` の `E`（検査器の型の表記。照合に使う）。
    client_fetch_e: Vec<String>,
    client_mount_e: Vec<String>,
    core_only: bool,
    /// 大域の宣言（`GlobalId` の順。宣言の順）と名前 -> `GlobalId`。
    global_decls: Vec<&'a a::GlobalDecl>,
    global_ids: HashMap<&'a str, usize>,
    /// 型変換済みの大域の表（`run` で作る）。
    globals: Vec<ir::Global>,
    /// 再開できる実行の下ろし方なら、入口の関数の最上位の文の情報を集める（`lower_session`）。
    session: Option<SessionInfo>,
    /// 再開できる実行の入口の関数の宣言（番地）。
    session_decl: usize,
    /// いま下ろしているのが、再開できる実行の入口の関数の最上位の文か（入れ子の `block` に入ると偽になる）。
    session_top: bool,
    /// 再開できる実行の入口の関数で見つけた、対応しない構文の理由（`session_block` の終わりで拒否する）。
    session_err: Option<String>,
    fb: Fb,
}

/// 単相化の実体（関数と型の合計）の数の上限（ADR 0022 決定 2）。
const MAX_INSTANCES: usize = 10_000;
/// 実体の鍵の型引数の入れ子の深さの上限（ADR 0022 決定 2）。
const MAX_TYPE_DEPTH: usize = 32;

pub fn lower(typed: &Typed, entry: &str) -> Result<ir::Program, LowerError> {
    let mut l = L::new(typed);
    l.run(entry)
}

/// 再開できる実行（ADR 0097 決定 7）向けに下ろす。入口の関数の最上位の文を、文ごとに始まりの基本ブロックを持つ
/// 形にし（各文の終わりは `Return`）、最上位の `let` の局所は破棄の登録簿に入れない。入口の関数の本体は
/// 文の並びで、`return` は最上位に置けない。
pub fn lower_session(typed: &Typed, entry: &str) -> Result<(ir::Program, SessionInfo), LowerError> {
    let mut l = L::new(typed);
    l.session = Some(SessionInfo::default());
    let p = l.run(entry)?;
    Ok((p, l.session.take().unwrap_or_default()))
}

/// `lower` に、入口から辿れなくても篩型の `check` 関数を SIR に含める指定を足した版。
/// JS 出力（ADR 0039 決定 4）が入口の引数の篩型条件を、入口を実行する前に検査するために使う。
pub fn lower_with_checks(
    typed: &Typed,
    entry: &str,
    checks: &[String],
) -> Result<ir::Program, LowerError> {
    let mut l = L::new(typed);
    l.extra_checks = checks.to_vec();
    l.run(entry)
}

/// `lower` に、入口のほかの関数も入口として SIR に含める指定を足した版（Python 束縛。ADR 0099 決定 1）。
/// 追加の入口は総称でない関数に限る。
pub fn lower_with_entries(
    typed: &Typed,
    entry: &str,
    more: &[String],
) -> Result<(ir::Program, Vec<usize>), LowerError> {
    let mut l = L::new(typed);
    l.extra_entries = more.to_vec();
    let p = l.run(entry)?;
    Ok((p, std::mem::take(&mut l.extra_entry_ids)))
}

/// `--ui` の出力用に、`std.ui` の使用も SIR にする（`UiRoot` を受ける入口。ADR 0040 決定 6）。
pub fn lower_ui(typed: &Typed, entry: &str) -> Result<ir::Program, LowerError> {
    let mut l = L::new(typed);
    l.ui_mode = true;
    l.run(entry)
}

fn last_name(t: &a::Type) -> Option<&str> {
    match t {
        a::Type::Path { path, .. } => path.last().map(|s| s.as_str()),
        _ => None,
    }
}

fn mentions(t: &a::Type, name: &str) -> bool {
    match t {
        a::Type::Path { path, args } => {
            path.last().is_some_and(|n| n == name) || args.iter().any(|x| mentions(x, name))
        }
        a::Type::Ref { inner, .. } => mentions(inner, name),
        a::Type::Fn { params, ret, .. } => {
            params.iter().any(|x| mentions(x, name))
                || ret.as_deref().is_some_and(|x| mentions(x, name))
        }
        a::Type::Tuple(ts) => ts.iter().any(|x| mentions(x, name)),
    }
}

impl<'a> L<'a> {
    fn new(t: &'a Typed<'a>) -> L<'a> {
        let mut l = L {
            t,
            fns: HashMap::new(),
            methods: HashMap::new(),
            trait_fns: vec![],
            names: HashMap::new(),
            adt_args: HashMap::new(),
            structs: HashMap::new(),
            decl_module: HashMap::new(),
            enums: HashMap::new(),
            refined: HashMap::new(),
            types: vec![],
            type_ids: HashMap::new(),
            strings: vec![],
            string_ids: HashMap::new(),
            stops: vec![],
            stop_ids: HashMap::new(),
            funcs: vec![],
            instances: HashMap::new(),
            queue: vec![],
            checks: HashMap::new(),
            extra_checks: vec![],
            extra_entries: vec![],
            extra_entry_ids: vec![],
            client_fetch_e: vec![],
            client_mount_e: vec![],
            ui_mode: false,
            core_only: true,
            global_decls: vec![],
            global_ids: HashMap::new(),
            globals: vec![],
            session: None,
            session_decl: 0,
            session_top: false,
            session_err: None,
            fb: Fb::new("", ir::Ty::Unit, HashMap::new(), 0),
        };
        let entry_module = t.file.module.name.join(".");
        for (idx, it) in t.file.items.iter().enumerate() {
            // 項目が書かれたモジュール（結合した後のプログラムの `origins`。足りない項目は入口のモジュール）。
            let module = t
                .file
                .origins
                .get(idx)
                .cloned()
                .unwrap_or_else(|| entry_module.clone());
            match it {
                a::Item::Fn(d) => {
                    l.decl_module.insert(d as *const a::FnDecl as usize, module);
                    l.fns.insert(d.name.as_str(), d);
                }
                a::Item::Struct(s) => {
                    l.decl_module
                        .insert(s as *const a::StructDecl as usize, module);
                    l.structs.insert(s.name.as_str(), s);
                }
                a::Item::Enum(e) => {
                    l.enums.insert(e.name.as_str(), e);
                }
                a::Item::Type(td) => {
                    l.decl_module
                        .insert(td as *const a::TypeDecl as usize, module);
                    l.refined.insert(td.name.as_str(), td);
                }
                a::Item::Impl(im) => {
                    for f in &im.fns {
                        l.decl_module
                            .insert(f as *const a::FnDecl as usize, module.clone());
                    }
                    if let Some(tn) = last_name(&im.ty) {
                        for f in &im.fns {
                            l.methods.insert((tn.to_string(), f.name.clone()), f);
                            // 標準ライブラリの表で裸の名前で登録された型のメソッドは、
                            // 検査器が裸の名前で解決するため、末尾の名前でも引ける
                            // ようにする（ADR 0024 の `Secret`。実体は `std.crypto`）。
                            // 利用者自身の同名の型の実装があれば、そちらの登録が
                            // 後勝ちで上書きする（この別名は `or_insert` で守る）。
                            if tn.starts_with("std.") {
                                if let Some(bare) = tn.rsplit('.').next() {
                                    l.methods
                                        .entry((bare.to_string(), f.name.clone()))
                                        .or_insert(f);
                                }
                            }
                        }
                    }
                }
                a::Item::ImplFor(im) => {
                    for f in &im.fns {
                        l.decl_module
                            .insert(f as *const a::FnDecl as usize, module.clone());
                    }
                    if let Some(tn) = last_name(&im.ty) {
                        for f in &im.fns {
                            l.trait_fns.push((
                                im.trait_name.clone(),
                                tn.to_string(),
                                f.name.clone(),
                                im,
                                f,
                            ));
                            // 実体名は `<型のモジュール>.<型>/<トレイトのモジュール>.<トレイト>.<関数>`
                            // （ADR 0022 決定 1。固有のメソッドや、別のトレイトの同じ名前の関数と別の名前になる）。
                            l.names.insert(
                                f as *const a::FnDecl as usize,
                                format!("{tn}/{}.{}", im.trait_name, f.name),
                            );
                        }
                    }
                }
                a::Item::Trait(_) => {}
                a::Item::Global(g) => {
                    l.global_ids.insert(g.name.as_str(), l.global_decls.len());
                    l.global_decls.push(g);
                }
                a::Item::Properties(_) => {}
            }
        }
        l
    }

    fn run(&mut self, entry: &str) -> R<ir::Program> {
        // `std.ui`（ADR 0040）の生成・実行は後続段。型・効果の検査だけが使え、SIR・各出力へはダミー値や代替を作らず
        // ここで拒否する（JS・ネイティブ・`sigil run` はどれもこの入口を通る）。
        if let Some((line, name)) = self.t.ui_uses.first().filter(|_| !self.ui_mode) {
            return bail(format!(
                "`std.ui` は生成・実行にまだ対応していない（ADR 0040 段 1 は型・効果の検査まで）。{line} 行目の `{name}` ほか、使用 {} 件",
                self.t.ui_uses.len()
            ));
        }
        // ADR 0041 決定 5 のクライアント通信（`Endpoint`・`client.endpoint` など）の生成・実行は後続段。
        // 段 1 は型・標準操作の検査まで。代替や空実装を作らずここで拒否する。
        // `Endpoint`・`HttpMethod`・`client.endpoint` は値の構築だけの通常のデータで、サーバー側（`server.handle`。段 3）でも
        // 使う。通信そのもの（`client.fetch*`・`client.mount`・`ClientProgram`・`ClientError`）はブラウザ向けの出力だけ。
        let pure = |n: &str| matches!(n, "Endpoint" | "HttpMethod" | "client.endpoint");
        if let Some((line, name)) = self
            .t
            .client_uses
            .iter()
            .find(|(_, n)| !pure(n))
            .filter(|_| !self.ui_mode)
        {
            return bail(format!(
                "クライアント通信（ADR 0041）は生成・実行にまだ対応していない（`--emit js --ui` の出力だけ）。{line} 行目の `{name}` ほか、使用 {} 件",
                self.t.client_uses.len()
            ));
        }
        let Some(&decl) = self.fns.get(entry) else {
            return bail(format!("関数 {entry} がない"));
        };
        if !decl.generics.is_empty() {
            return bail(format!("総称関数 {entry} は入口にできない"));
        }
        // 標準の列挙型を先に登録する（評価器が名前で探す）
        self.adt("Option", vec![ir::Ty::Unit])?;
        self.adt("Result", vec![ir::Ty::Unit, ir::Ty::Unit])?;
        self.adt("IoError", vec![])?;
        self.adt("BinaryIoError", vec![])?;
        self.lower_globals()?;
        let s0 = self.stop(StopKind::StackExhausted, entry, decl.span.line, None, "");
        debug_assert_eq!(s0, 0);
        if self.session.is_some() {
            self.session_decl = decl as *const a::FnDecl as usize;
        }
        let fid = self.instance(decl, HashMap::new(), vec![]);
        // 確保器を結んだプログラムでは、入口から辿れなくてもその入口の関数を SIR に入れる。ネイティブはシムから
        // 呼び、評価器は呼ばない（ADR 0025 補足 A-2・B-2・B-3）。
        // 文字列の表現（`std.core.string`。補足 D-3）の入口も同じ。`eq`・`cmp` もシムから呼ぶので入れる（3-5e-i）。
        use crate::stdlib::embedded::{
            ALLOC_FN, BYTES_CLONE_FN, BYTES_CMP_FN, BYTES_CONCAT_FN, BYTES_CREATE_FN,
            BYTES_CT_EQ_FN, BYTES_DATA_FN, BYTES_EMPTY_FN, BYTES_EQ_FN, BYTES_EXTEND_FN,
            BYTES_FREE_FN, BYTES_FROM_RAW_FN, BYTES_GET_FN, BYTES_IS_EMPTY_FN, BYTES_LEN_FN,
            BYTES_PUSH_FN, BYTES_PUSH_U16_BE_FN, BYTES_PUSH_U32_BE_FN, BYTES_PUSH_U32_LE_FN,
            BYTES_PUSH_U64_BE_FN, BYTES_READ_U32_BE_FN, BYTES_SET_FN, BYTES_SLICE_FN,
            CONSOLE_LOG_FN, ENV_GET_FN, FREE_FN, FS_READ_BYTES_FN, FS_READ_FN, FS_WRITE_BYTES_FN,
            FS_WRITE_FN, INT_ROTL_FN, INT_ROTR32_FN, INT_ROTR_FN, LIST_CREATE_CAP_FN,
            LIST_CREATE_FN, LIST_FREE_FN, LIST_GET_FN, LIST_LEN_FN, LIST_PUSH_FN,
            LIST_SUM_FLOAT_FN, LIST_SUM_INT_FN, LIVE_FN, PATH_FILE_NAME_FN, PATH_JOIN_FN,
            PATH_PARENT_FN, STR_BYTES_FN, STR_CLONE_FN, STR_CMP_FN, STR_CONCAT_FN, STR_DATA_FN,
            STR_EQ_FN, STR_FREE_FN, STR_FROM_UTF8_FN, STR_IS_EMPTY_FN, STR_LEN_FN, STR_LINES_FN,
            STR_NEW_LOSSY_FN, STR_PARSE_INT_FN, STR_TRIM_FN, THREAD_JOIN_FN, THREAD_MAIN_FN,
            THREAD_SPAWN_FN,
        };
        for n in [
            BYTES_EMPTY_FN,
            BYTES_CREATE_FN,
            BYTES_FREE_FN,
            BYTES_FROM_RAW_FN,
            BYTES_CLONE_FN,
            BYTES_DATA_FN,
            BYTES_LEN_FN,
            BYTES_IS_EMPTY_FN,
            BYTES_GET_FN,
            BYTES_SET_FN,
            BYTES_PUSH_FN,
            BYTES_SLICE_FN,
            BYTES_CONCAT_FN,
            BYTES_EXTEND_FN,
            BYTES_PUSH_U16_BE_FN,
            BYTES_PUSH_U32_BE_FN,
            BYTES_PUSH_U64_BE_FN,
            BYTES_PUSH_U32_LE_FN,
            BYTES_READ_U32_BE_FN,
            BYTES_CT_EQ_FN,
            BYTES_EQ_FN,
            BYTES_CMP_FN,
            INT_ROTL_FN,
            INT_ROTR_FN,
            INT_ROTR32_FN,
            LIST_CREATE_FN,
            LIST_CREATE_CAP_FN,
            LIST_FREE_FN,
            LIST_PUSH_FN,
            LIST_GET_FN,
            LIST_LEN_FN,
            LIST_SUM_INT_FN,
            LIST_SUM_FLOAT_FN,
            STR_LINES_FN,
            ALLOC_FN,
            FREE_FN,
            LIVE_FN,
            CONSOLE_LOG_FN,
            ENV_GET_FN,
            THREAD_SPAWN_FN,
            THREAD_JOIN_FN,
            THREAD_MAIN_FN,
            FS_READ_FN,
            FS_WRITE_FN,
            FS_READ_BYTES_FN,
            FS_WRITE_BYTES_FN,
            PATH_JOIN_FN,
            PATH_FILE_NAME_FN,
            PATH_PARENT_FN,
            STR_NEW_LOSSY_FN,
            STR_FREE_FN,
            STR_CLONE_FN,
            STR_DATA_FN,
            STR_BYTES_FN,
            STR_LEN_FN,
            STR_IS_EMPTY_FN,
            STR_TRIM_FN,
            STR_CONCAT_FN,
            STR_PARSE_INT_FN,
            STR_FROM_UTF8_FN,
            STR_EQ_FN,
            STR_CMP_FN,
        ] {
            if n != entry {
                if let Some(&d) = self.fns.get(n) {
                    self.instance(d, HashMap::new(), vec![]);
                }
            }
        }
        for name in std::mem::take(&mut self.extra_entries) {
            let Some(&d) = self.fns.get(name.as_str()) else {
                return bail(format!("関数 {name} がない"));
            };
            if !d.generics.is_empty() {
                return bail(format!("総称関数 {name} は入口にできない"));
            }
            let id = self.instance(d, HashMap::new(), vec![]);
            self.extra_entry_ids.push(id);
        }
        while let Some(job) = self.queue.pop() {
            let fid = job.fid;
            let f = self.lower_fn(job)?;
            self.funcs[fid] = Some(f);
        }
        // `client.fetch*` が結果として配送するイベント型は、マウントの `E` と同じでなければならない。
        // 結果イベントの配送先（どのマウントか）は実行時の文脈で決まり、型だけでは結べない。そこで、`E` の違うマウントが
        // 複数あるプログラム、型引数のままの `E`（総称の中）は生成前に拒否し、マウントの `E` は 1 種類に限る。
        let mut mount_es = self.client_mount_e.clone();
        mount_es.sort();
        mount_es.dedup();
        if mount_es.len() > 1 {
            return bail(format!(
                "`client.mount` のイベント型 `E` が異なるマウントを 1 つのプログラムに含められない（結果イベントの配送先を型で結べない。{} 種類）。ADR 0041 決定 5",
                mount_es.len()
            ));
        }
        if let Some(bad) = self
            .client_fetch_e
            .iter()
            .chain(self.client_mount_e.iter())
            .find(|e| e.contains("Param("))
        {
            return bail(format!(
                "`client.*` のイベント型 `E` を総称の型引数のままにできない（`{bad}`。具体の型で呼ぶ。ADR 0041 決定 5）"
            ));
        }
        if let Some(bad) = self
            .client_fetch_e
            .iter()
            .find(|e| !self.client_mount_e.contains(e))
        {
            return bail(format!(
                "`client.fetch` の `to_event` の戻り型 `{bad}` が、`client.mount` のイベント型 `E` と一致しない（結果イベントはそのマウントの `E` でなければならない。ADR 0041 決定 5）"
            ));
        }
        // `client.fetch` の応答の篩型検査（ADR 0041 決定 2）に使うので、`--ui` でクライアント通信を使うときは
        // すべての篩型の `check` も SIR に含める。
        if self.ui_mode && !self.t.client_uses.is_empty() {
            let mut all: Vec<String> = self.refined.keys().map(|s| s.to_string()).collect();
            all.sort();
            self.extra_checks.extend(all);
        }
        // JS 出力の入口検査用に、入口から辿れない篩型の `check` も SIR に含める。
        for name in std::mem::take(&mut self.extra_checks) {
            self.check_fn(&name)?;
            while let Some(job) = self.queue.pop() {
                let fid = job.fid;
                let f = self.lower_fn(job)?;
                self.funcs[fid] = Some(f);
            }
        }
        // fd を所有する型（`TcpListener`・`TcpStream`）を持つプログラムには、破棄で呼ぶ `std.os.net.close_fd` を SIR に入れる
        // （ADR 0031 決定 3-1、PR 6-3e）。ネイティブの破棄の関数がシムから呼び、評価器は値の破棄で閉じる。
        if self
            .types
            .iter()
            .any(|t| crate::stdlib::FD_TYPES.contains(&t.name.as_str()))
        {
            if let Some(&d) = self.fns.get(crate::stdlib::embedded::NET_CLOSE_FN) {
                self.instance(d, HashMap::new(), vec![]);
            }
            while let Some(job) = self.queue.pop() {
                let fid = job.fid;
                let f = self.lower_fn(job)?;
                self.funcs[fid] = Some(f);
            }
        }
        // 並行処理の操作を使うプログラムには、タスクの実行の割り当て（`std.os.sched`。ADR 0030 決定 1・2、PR 5-2d）を
        // SIR に入れる。ネイティブの生成コードが呼び、評価器は呼ばない。使わないプログラムには入れない（SIR を肥やさない）。
        if self.uses_sched() {
            use crate::stdlib::embedded::{SCHED_FNS, SCHED_MODULE};
            for (n, _) in SCHED_FNS {
                if let Some(&d) = self.fns.get(format!("{SCHED_MODULE}.{n}").as_str()) {
                    self.instance(d, HashMap::new(), vec![]);
                }
            }
            while let Some(job) = self.queue.pop() {
                let fid = job.fid;
                let f = self.lower_fn(job)?;
                self.funcs[fid] = Some(f);
            }
        }
        let funcs = std::mem::take(&mut self.funcs)
            .into_iter()
            .map(|f| f.ok_or_else(|| LowerError("未生成の関数".into())))
            .collect::<R<Vec<_>>>()?;
        let prog = ir::Program {
            funcs,
            types: std::mem::take(&mut self.types),
            strings: std::mem::take(&mut self.strings),
            stop_sites: std::mem::take(&mut self.stops),
            globals: std::mem::take(&mut self.globals),
            entry: fid,
            core_only: self.core_only,
            exit_line: decl.span.line,
        };
        // 結んだ後の SIR で、印のある構造体の欄が定義モジュールの外から触れられていないことを再検査する
        // （ADR 0101 決定 5）。`lower*` はすべてこの `run` を通るので、評価器・ネイティブ・JS・wasm・Python 束縛・
        // 対話実行の追記のどの経路も、この 1 か所を通る。違反は検査器の漏れで、利用者向けの診断でなく内部エラーとして止める。
        if let Err(errs) = crate::verify::verify_sealed(&prog) {
            return bail(format!(
                "内部エラー（検査器の漏れ。ADR 0101 決定 5）: {}",
                errs.join(" / ")
            ));
        }
        Ok(prog)
    }

    /// 型 `t` が、構造体・列挙型の欄を介さずに篩型を含むとき、その名前（`List`・`Option`・`Result`・組の中も辿る）。
    pub(super) fn bare_refined(&self, t: &CTy) -> Option<String> {
        match t {
            CTy::Named(n, args) => {
                if self.refined.contains_key(n.as_str()) {
                    return Some(n.clone());
                }
                if matches!(n.as_str(), "List" | "Option" | "Result") {
                    return args.iter().find_map(|a| self.bare_refined(a));
                }
                None
            }
            CTy::Tuple(ts) => ts.iter().find_map(|a| self.bare_refined(a)),
            _ => None,
        }
    }

    /// 名前 `n` が列挙型か。標準ライブラリの表で裸の名前で登録され、埋め込みモジュールが実体を持つ列挙
    /// （`NetError`。実体は `std.os.net.NetError`）も含める（型そのものの寄せは `adt` が行う）。
    pub(super) fn is_enum_name(&self, n: &str) -> bool {
        self.enums.contains_key(n)
            || matches!(n, "Option" | "Result" | "HttpMethod")
            || (self.ui_mode && matches!(n, "UiTag" | "UiInputKind" | "UiError" | "ClientError"))
            || (crate::stdlib::OPAQUE_TYPES.iter().any(|(t, _, _)| *t == n)
                && self
                    .enums
                    .keys()
                    .any(|k| k.starts_with("std.") && k.rsplit('.').next() == Some(n)))
    }

    /// 型 `t` が、fd を所有する型（`std.os.net` の `TcpListener`・`TcpStream`）を値として中に持つか。
    pub(super) fn owns_fd(&self, t: &ir::Ty, seen: &mut Vec<usize>) -> bool {
        match t {
            ir::Ty::Adt(id) => {
                if crate::stdlib::FD_TYPES.contains(&self.types[*id].name.as_str()) {
                    return true;
                }
                if seen.contains(id) {
                    return false;
                }
                seen.push(*id);
                let parts: Vec<ir::Ty> = match &self.types[*id].kind {
                    ir::TypeKind::Struct { fields } => {
                        fields.iter().map(|(_, t)| t.clone()).collect()
                    }
                    ir::TypeKind::Enum { variants } => variants
                        .iter()
                        .flat_map(|v| v.fields.iter().cloned())
                        .collect(),
                };
                parts.iter().any(|p| self.owns_fd(p, seen))
            }
            ir::Ty::Tuple(ts) => ts.iter().any(|x| self.owns_fd(x, seen)),
            // `Shared` の `clone` は同じ実体を指す（複製しない）ので数えない。
            ir::Ty::List(e) | ir::Ty::Cell(e) => self.owns_fd(e, seen),
            _ => false,
        }
    }

    /// 生成した関数が、実行の割り当てを要る並行処理の操作を呼んでいるか。`task.yield` と、割り当てを使わない
    /// `Atomic.new`・`Atomic.store`・`SyncShared` は含まない（ネイティブでは通常の呼び出しで済む）。
    fn uses_sched(&self) -> bool {
        use ir::Builtin::*;
        self.funcs.iter().flatten().any(|f| {
            f.blocks.iter().any(|b| {
                matches!(
                    &b.term,
                    Term::Call {
                        func: ir::Callee::Builtin(
                            TaskScope
                                | TaskAllOk
                                | TaskRace
                                | TaskTimeout
                                | TaskSleep
                                | TaskChannel
                                | ScopeSpawn
                                | TaskJoin
                                | ChanSend
                                | ChanRecv
                                | LockNew
                                | LockAcquire
                                | AtomicLoad
                                | IoWaitFd
                                | RootsScope
                                | RootReserve
                                | RootStart
                        ),
                        ..
                    }
                )
            })
        })
    }

    // --- 大域（ADR 0025 補足 A-1） ---

    /// 大域の宣言を `Program.globals` の表にする。型は `Copyable` で初期値は定数（検査が保証する）。
    fn lower_globals(&mut self) -> R<()> {
        let decls = self.global_decls.clone();
        for d in decls {
            let ty = self.conv_ast(&d.ty, &HashMap::new())?;
            let init = self.global_init(&d.init, &ty)?;
            self.globals.push(ir::Global {
                name: d.name.clone(),
                ty,
                mutable: d.is_mut,
                init,
            });
        }
        Ok(())
    }

    fn global_init(&self, e: &a::Expr, ty: &ir::Ty) -> R<ir::GlobalInit> {
        match e {
            a::Expr::Paren(x) => self.global_init(x, ty),
            a::Expr::Int(s) => Ok(ir::GlobalInit::Int(int_lit(s)?)),
            a::Expr::Unary {
                op: a::UnOp::Neg,
                expr,
            } => match &**expr {
                a::Expr::Int(s) => Ok(ir::GlobalInit::Int(int_lit(&format!("-{s}"))?)),
                _ => bail("大域の初期値が定数でない"),
            },
            a::Expr::Bool(b) => Ok(ir::GlobalInit::Bool(*b)),
            a::Expr::Call { .. } => Ok(ir::GlobalInit::AddrNull),
            a::Expr::Tuple(xs) => {
                let ir::Ty::Tuple(ts) = ty else {
                    return bail("大域の組の型が合わない");
                };
                Ok(ir::GlobalInit::Tuple(
                    xs.iter()
                        .zip(ts)
                        .map(|(x, t)| self.global_init(x, t))
                        .collect::<R<Vec<_>>>()?,
                ))
            }
            a::Expr::StructLit { fields, .. } => {
                let ir::Ty::Adt(tid) = ty else {
                    return bail("大域の構造体の型が合わない");
                };
                let ir::TypeKind::Struct { fields: defs } = &self.types[*tid].kind else {
                    return bail("大域の構造体の型が合わない");
                };
                let mut out = vec![];
                for (n, t) in defs {
                    let Some((_, x)) = fields.iter().find(|(fnm, _)| fnm == n) else {
                        return bail(format!("大域の初期値にフィールド {n} がない"));
                    };
                    out.push(self.global_init(x, t)?);
                }
                Ok(ir::GlobalInit::Struct(out))
            }
            _ => bail("大域の初期値が定数でない"),
        }
    }

    /// 名前が大域なら、`GlobalRef` を一時に入れて、その指す先（`Deref`）の場所と型を返す。
    /// 参照の型は不変の大域なら `Ref<T>`、`global mut` なら `MutRef<T>`。
    fn global_place(&mut self, n: &str) -> Option<(Place, ir::Ty)> {
        let &g = self.global_ids.get(n)?;
        let gl = &self.globals[g];
        let ty = gl.ty.clone();
        let rty = if gl.mutable {
            ir::Ty::MutRef(Box::new(ty.clone()))
        } else {
            ir::Ty::Ref(Box::new(ty.clone()))
        };
        let t = self.tmp(rty);
        self.assign(Place::local(t), Rvalue::GlobalRef(g));
        Some((Place::local(t).deref(), ty))
    }

    // --- 表 ---

    fn stop(
        &mut self,
        kind: StopKind,
        func: &str,
        line: u32,
        during: Option<(String, Clause)>,
        detail: &str,
    ) -> usize {
        let s = ir::StopSite {
            kind,
            func: func.to_string(),
            line,
            during,
            detail: detail.to_string(),
        };
        if let Some(&i) = self.stop_ids.get(&s) {
            return i;
        }
        let i = self.stops.len();
        self.stops.push(s.clone());
        self.stop_ids.insert(s, i);
        i
    }

    /// 現在の地点での停止の地点。
    fn site(&mut self, kind: StopKind, detail: &str) -> usize {
        let (n, l, d) = (self.fb.name.clone(), self.fb.line, self.fb.during.clone());
        self.stop(kind, &n, l, d, detail)
    }

    fn string(&mut self, s: &str) -> usize {
        if let Some(&i) = self.string_ids.get(s) {
            return i;
        }
        let i = self.strings.len();
        self.strings.push(s.to_string());
        self.string_ids.insert(s.to_string(), i);
        i
    }

    fn instance(&mut self, decl: &'a a::FnDecl, mono: Mono, key: Vec<ir::Ty>) -> usize {
        let k = (decl as *const a::FnDecl as usize, key);
        if let Some(&f) = self.instances.get(&k) {
            return f;
        }
        // 単相化の上限（数の上限）は、エラーを返せる `user_call` と `adt` で見る（ADR 0022 決定 2）。
        let fid = self.funcs.len();
        self.funcs.push(None);
        self.instances.insert(k, fid);
        self.queue.push(Job { fid, decl, mono });
        fid
    }

    // --- 型 ---

    fn adt(&mut self, name: &str, args: Vec<ir::Ty>) -> R<usize> {
        // 標準ライブラリの表で裸の名前で登録され、埋め込みモジュールが実体を
        // 持つ型（ADR 0024 の `Secret`）は、利用者側の裸の名前（`Secret`）と
        // 実装側の結合後の名前（`std.crypto.Secret`）を同じ型として扱うため、
        // 実体の名前へ寄せてから引く（SIR 上も 1 つの型になる）。
        let name: &str = if self.structs.contains_key(name) || self.enums.contains_key(name) {
            name
        } else {
            // 末尾の名前が一致する `std.*` の型が複数あると、どれを選ぶかが
            // 不定になるため、曖昧なときは止める（現在は `Secret` だけ）。
            let mut found: Option<&str> = None;
            for k in self.structs.keys().chain(self.enums.keys()) {
                if k.starts_with("std.") && k.rsplit('.').next() == Some(name) {
                    if found.is_some() {
                        return bail(format!("型 `{name}` に対応する標準の型が複数ある（曖昧）"));
                    }
                    found = Some(k);
                }
            }
            found.unwrap_or(name)
        };
        let key = (name.to_string(), args.clone());
        if let Some(&i) = self.type_ids.get(&key) {
            return Ok(i);
        }
        if self.funcs.len() + self.types.len() >= MAX_INSTANCES {
            return bail(format!(
                "単相化の上限を超えた（InstanceLimit: 実体（関数と型）の数が上限 {MAX_INSTANCES} を超えた）"
            ));
        }
        let (struct_module, struct_opaque) = match self.structs.get(name) {
            Some(s) => (
                self.decl_module
                    .get(&(*s as *const a::StructDecl as usize))
                    .cloned(),
                s.is_opaque,
            ),
            None => (None, false),
        };
        let id = self.types.len();
        self.adt_args.insert(id, args.clone());
        self.type_ids.insert(key, id);
        self.types.push(ir::TypeDef {
            name: name.to_string(),
            kind: ir::TypeKind::Struct { fields: vec![] },
            // 秘密の同一性はここで一度だけ決める。寄せた先の名前が
            // `std.crypto.Secret` のときだけ、その宣言から来た型である。
            // `std` は標準ライブラリ専用の名前で利用者は名乗れないため、
            // この結合後の名前は埋め込みモジュールの宣言そのものを指す。
            // 利用者が定義した同名の型は別のキー（裸の名前や自モジュール
            // 修飾の名前）になり、ここには来ない。
            secret: name == "std.crypto.Secret",
            // 構造体を定義したモジュールと印（ADR 0101 決定 5）。
            module: struct_module.unwrap_or_default(),
            opaque: struct_opaque,
        });
        let arg = |i: usize| args.get(i).cloned().unwrap_or(ir::Ty::Unit);
        let v = |n: &str, f: Vec<ir::Ty>| ir::VariantDef {
            name: n.to_string(),
            fields: f,
            indirect: false,
        };
        let kind = match name {
            "Option" => ir::TypeKind::Enum {
                variants: vec![v("Some", vec![arg(0)]), v("None", vec![])],
            },
            "Result" => ir::TypeKind::Enum {
                variants: vec![v("Ok", vec![arg(0)]), v("Err", vec![arg(1)])],
            },
            "IoError" => ir::TypeKind::Enum {
                variants: vec![
                    v("NotFound", vec![ir::Ty::Path]),
                    v("PermissionDenied", vec![ir::Ty::Path]),
                    v("Other", vec![ir::Ty::Path]),
                    v("AlreadyExists", vec![ir::Ty::Path]),
                    v("DirectoryNotEmpty", vec![ir::Ty::Path]),
                    v("Busy", vec![ir::Ty::Path]),
                    v("InvalidInput", vec![ir::Ty::Path]),
                    v("LimitExceeded", vec![ir::Ty::Path]),
                    v("NotSameFileSystem", vec![ir::Ty::Path]),
                    v("IsADirectory", vec![ir::Ty::Path]),
                    v("NotADirectory", vec![ir::Ty::Path]),
                    v("InvalidPath", vec![ir::Ty::Path]),
                ],
            },
            "BinaryIoError" => {
                let io = self.adt("IoError", vec![])?;
                ir::TypeKind::Enum {
                    variants: vec![
                        v("InvalidLimit", vec![ir::Ty::Int]),
                        v("InvalidPath", vec![]),
                        v("TooLarge", vec![ir::Ty::Int]),
                        v("UnsupportedFile", vec![]),
                        v("Io", vec![ir::Ty::Adt(io)]),
                    ],
                }
            }
            "LockBroken" => ir::TypeKind::Struct { fields: vec![] },
            // `std.ui` の閉じた列挙型と入れ物（ADR 0040 決定 1。腕・欄の並びは `stdlib` の表と同じ）。
            "UiTag" => ir::TypeKind::Enum {
                variants: crate::stdlib::UI_TAG_ARMS
                    .iter()
                    .map(|n| v(n, vec![]))
                    .collect(),
            },
            "UiInputKind" => ir::TypeKind::Enum {
                variants: crate::stdlib::UI_INPUT_KIND_ARMS
                    .iter()
                    .map(|n| v(n, vec![]))
                    .collect(),
            },
            "UiError" => ir::TypeKind::Enum {
                variants: crate::stdlib::UI_ERROR_ARMS
                    .iter()
                    .map(|n| v(n, vec![]))
                    .collect(),
            },
            "UiProgram" => ir::TypeKind::Struct {
                fields: vec![
                    (
                        "view".into(),
                        ir::Ty::FnRef(
                            vec![ir::Ty::Ref(Box::new(arg(0)))],
                            Box::new(ir::Ty::Ui(ir::UiKind::Node, vec![arg(1)])),
                        ),
                    ),
                    (
                        "update".into(),
                        ir::Ty::FnRef(
                            vec![ir::Ty::MutRef(Box::new(arg(0))), arg(1)],
                            Box::new(ir::Ty::Unit),
                        ),
                    ),
                ],
            },
            // クライアント通信の型（ADR 0041 決定 5）。腕・欄の並びは `stdlib` の表と同じ。
            "HttpMethod" => ir::TypeKind::Enum {
                variants: crate::stdlib::HTTP_METHOD_ARMS
                    .iter()
                    .map(|n| v(n, vec![]))
                    .collect(),
            },
            "ClientError" => ir::TypeKind::Enum {
                variants: crate::stdlib::CLIENT_ERROR_ARMS
                    .iter()
                    .map(|n| {
                        if *n == crate::stdlib::CLIENT_ERROR_PAYLOAD_ARM {
                            v(n, vec![ir::Ty::Int])
                        } else {
                            v(n, vec![])
                        }
                    })
                    .collect(),
            },
            "Endpoint" => {
                let m = self.adt("HttpMethod", vec![])?;
                ir::TypeKind::Struct {
                    fields: vec![
                        ("path".into(), ir::Ty::Str),
                        ("method".into(), ir::Ty::Adt(m)),
                    ],
                }
            }
            "ClientProgram" => {
                let p = self.adt("UiProgram", vec![arg(0), arg(1)])?;
                ir::TypeKind::Struct {
                    fields: vec![
                        ("program".into(), ir::Ty::Adt(p)),
                        (
                            "effect".into(),
                            ir::Ty::FnRef(
                                vec![ir::Ty::Ref(Box::new(arg(0))), arg(1)],
                                Box::new(ir::Ty::Unit),
                            ),
                        ),
                    ],
                }
            }
            "UiInputMap" => ir::TypeKind::Struct {
                fields: vec![(
                    "event".into(),
                    ir::Ty::FnRef(vec![ir::Ty::Str], Box::new(arg(0))),
                )],
            },
            "UiCheckMap" => ir::TypeKind::Struct {
                fields: vec![(
                    "event".into(),
                    ir::Ty::FnRef(vec![ir::Ty::Bool], Box::new(arg(0))),
                )],
            },
            _ => {
                if let Some(&s) = self.structs.get(name) {
                    let m: Mono = s
                        .generics
                        .iter()
                        .map(|g| g.name.clone())
                        .zip(args.iter().cloned())
                        .collect();
                    let mut fields = vec![];
                    for f in &s.fields {
                        fields.push((f.name.clone(), self.conv_ast(&f.ty, &m)?));
                    }
                    ir::TypeKind::Struct { fields }
                } else if let Some(&e) = self.enums.get(name) {
                    let m: Mono = e
                        .generics
                        .iter()
                        .map(|g| g.name.clone())
                        .zip(args.iter().cloned())
                        .collect();
                    let mut variants = vec![];
                    for vr in &e.variants {
                        let mut fs = vec![];
                        for t in &vr.fields {
                            fs.push(self.conv_ast(t, &m)?);
                        }
                        variants.push(ir::VariantDef {
                            name: vr.name.clone(),
                            fields: fs,
                            indirect: vr.fields.iter().any(|t| mentions(t, name)),
                        });
                    }
                    ir::TypeKind::Enum { variants }
                } else {
                    return bail(format!("未知の型 {name}"));
                }
            }
        };
        self.types[id].kind = kind;
        Ok(id)
    }

    fn named(&mut self, n: &str, args: Vec<ir::Ty>) -> R<ir::Ty> {
        let one = |args: &[ir::Ty]| Box::new(args.first().cloned().unwrap_or(ir::Ty::Unit));
        Ok(match n {
            "List" => ir::Ty::List(one(&args)),
            "Path" => ir::Ty::Path,
            "ParseError" => ir::Ty::ParseError,
            "Shared" => ir::Ty::Shared(one(&args)),
            "Cell" => ir::Ty::Cell(one(&args)),
            // 並行処理の取っ手は評価器では番号（ADR 0026）。共有の部品は `Cell` と同じ入れ物。
            "Scope" | "TaskHandle" | "Sender" | "Receiver" => ir::Ty::Int,
            // `RootGroup`（ADR 0031 決定 4-1）も番号。前置き型なので、利用者は同じ名前の型を宣言できない。
            "RootGroup" => ir::Ty::Int,
            // `RootSlot` は破棄で上限を返す持ち手なので、`LockGuard` と同じく破棄される型にする。
            "RootSlot" | "CapacityPermit" => ir::Ty::Cell(Box::new(ir::Ty::Int)),
            "Capacity" => ir::Ty::Shared(Box::new(ir::Ty::Cell(Box::new(ir::Ty::Int)))),
            // `clone` が同じ実体を指す（ADR 0026 決定 3）ので、`Shared<Cell<T>>` の形にする。
            "SyncShared" | "Atomic" => ir::Ty::Shared(Box::new(ir::Ty::Cell(one(&args)))),
            // `Lock` は評価器では番号。`LockGuard` は破棄で解放する持ち手なので、破棄される型にする。
            "Lock" => ir::Ty::Int,
            "LockGuard" => ir::Ty::Cell(one(&args)),
            // `std.ui` の値（ADR 0040 決定 1）。中身は公開しない。
            "UiRoot" => ir::Ty::Ui(ir::UiKind::Root, vec![]),
            "UiMount" => ir::Ty::Ui(ir::UiKind::Mount, vec![]),
            "UiUrl" => ir::Ty::Ui(ir::UiKind::Url, vec![]),
            "UiNode" => ir::Ty::Ui(
                ir::UiKind::Node,
                vec![args.first().cloned().unwrap_or(ir::Ty::Unit)],
            ),
            "UiAttr" => ir::Ty::Ui(
                ir::UiKind::Attr,
                vec![args.first().cloned().unwrap_or(ir::Ty::Unit)],
            ),
            "Int" => ir::Ty::Int,
            "Float" => ir::Ty::Float,
            "Bool" => ir::Ty::Bool,
            "String" => ir::Ty::Str,
            "Bytes" => ir::Ty::Bytes,
            "Addr" => ir::Ty::Addr,
            "Unit" => ir::Ty::Unit,
            _ => {
                if let Some(&td) = self.refined.get(n) {
                    return self.conv_ast(&td.base, &HashMap::new());
                }
                ir::Ty::Adt(self.adt(n, args)?)
            }
        })
    }

    fn conv(&mut self, t: &CTy, m: &Mono) -> R<ir::Ty> {
        Ok(match t {
            CTy::Int => ir::Ty::Int,
            CTy::Float => ir::Ty::Float,
            CTy::Bool => ir::Ty::Bool,
            CTy::Str => ir::Ty::Str,
            CTy::Unit => ir::Ty::Unit,
            CTy::Tuple(ts) => {
                if ts.is_empty() {
                    ir::Ty::Unit
                } else {
                    let mut v = vec![];
                    for x in ts {
                        v.push(self.conv(x, m)?);
                    }
                    ir::Ty::Tuple(v)
                }
            }
            CTy::Ref(mu, i) => {
                let i = Box::new(self.conv(i, m)?);
                if *mu {
                    ir::Ty::MutRef(i)
                } else {
                    ir::Ty::Ref(i)
                }
            }
            CTy::Named(n, args) => {
                let mut v = vec![];
                for x in args {
                    v.push(self.conv(x, m)?);
                }
                self.named(n, v)?
            }
            CTy::Param(p) => match m.get(p) {
                Some(t) => t.clone(),
                None => return bail(format!("型引数 {p} が具体化されていない")),
            },
            CTy::Var(_) => ir::Ty::Unit,
            CTy::Fn(ps, r, _) => {
                let mut v = vec![];
                for x in ps {
                    v.push(self.conv(x, m)?);
                }
                ir::Ty::FnRef(v, Box::new(self.conv(r, m)?))
            }
        })
    }

    fn conv_ast(&mut self, t: &a::Type, m: &Mono) -> R<ir::Ty> {
        Ok(match t {
            a::Type::Path { path, args } => {
                let n = path.last().map(|s| s.as_str()).unwrap_or("");
                if path.len() == 1 {
                    if let Some(t) = m.get(n) {
                        return Ok(t.clone());
                    }
                }
                let mut v = vec![];
                for x in args {
                    v.push(self.conv_ast(x, m)?);
                }
                self.named(n, v)?
            }
            a::Type::Ref { mutable, inner } => {
                let i = Box::new(self.conv_ast(inner, m)?);
                if *mutable {
                    ir::Ty::MutRef(i)
                } else {
                    ir::Ty::Ref(i)
                }
            }
            a::Type::Fn { params, ret, .. } => {
                let mut v = vec![];
                for x in params {
                    v.push(self.conv_ast(x, m)?);
                }
                let r = match ret {
                    Some(r) => self.conv_ast(r, m)?,
                    None => ir::Ty::Unit,
                };
                ir::Ty::FnRef(v, Box::new(r))
            }
            a::Type::Tuple(ts) => {
                if ts.is_empty() {
                    ir::Ty::Unit
                } else {
                    let mut v = vec![];
                    for x in ts {
                        v.push(self.conv_ast(x, m)?);
                    }
                    ir::Ty::Tuple(v)
                }
            }
        })
    }

    /// 式の型（現在の単相化の下で）。
    fn ety(&mut self, e: &a::Expr) -> R<ir::Ty> {
        let t = self.t;
        let ct = t
            .expr_ty
            .get(&addr(e))
            .or_else(|| t.expr_ty.get(&addr(strip(e))));
        match ct {
            Some(ct) => {
                let m = self.fb.mono.clone();
                self.conv(ct, &m)
            }
            None => bail("式の型の記録がない"),
        }
    }

    fn field_info(&self, ty: &ir::Ty, name: &str) -> R<(usize, ir::Ty)> {
        match peel(ty) {
            ir::Ty::Adt(tid) => match &self.types[*tid].kind {
                ir::TypeKind::Struct { fields } => match fields.iter().position(|(n, _)| n == name)
                {
                    Some(i) => Ok((i, fields[i].1.clone())),
                    None => bail(format!("フィールド {name} がない")),
                },
                _ => bail(format!("フィールド {name} を持たない型")),
            },
            ir::Ty::Tuple(ts) => match name.parse::<usize>() {
                Ok(i) if i < ts.len() => Ok((i, ts[i].clone())),
                _ => bail(format!("組の添字 {name}")),
            },
            _ => bail(format!("フィールド {name} を持たない型")),
        }
    }
}

enum Arm<'a> {
    B(&'a a::Block),
    E(&'a a::Expr),
}

impl<'a> L<'a> {
    // ---- 関数の組み立て ----

    fn new_local(&mut self, name: &str, ty: ir::Ty) -> usize {
        self.fb.locals.push(ir::Local {
            name: name.to_string(),
            ty,
        });
        self.fb.locals.len() - 1
    }

    fn tmp(&mut self, ty: ir::Ty) -> usize {
        self.new_local("_t", ty)
    }

    fn new_block(&mut self) -> usize {
        self.fb.blocks.push(Bb {
            stmts: vec![],
            term: None,
        });
        self.fb.blocks.len() - 1
    }

    fn emit(&mut self, s: Stmt) {
        let c = self.fb.cur;
        self.fb.blocks[c].stmts.push(s);
    }

    fn assign(&mut self, p: Place, r: Rvalue) {
        self.emit(Stmt::Assign(p, r));
    }

    fn term(&mut self, t: Term) {
        let c = self.fb.cur;
        let b = &mut self.fb.blocks[c];
        if b.term.is_none() {
            b.term = Some(t);
        }
    }

    fn goto(&mut self, b: usize) {
        self.term(Term::Goto(b));
    }

    /// 以降を、どこからも来ない（死んだ）基本ブロックに続ける。
    fn dead(&mut self) {
        let b = self.new_block();
        self.fb.cur = b;
    }

    fn register(&mut self, l: usize, temp: bool) {
        self.fb.reg.push((l, temp));
        self.fb.reg_blocks.push(None);
    }

    fn resume_block(&mut self) -> usize {
        if let Some(b) = self.fb.resume {
            return b;
        }
        let b = self.new_block();
        self.fb.blocks[b].term = Some(Term::Resume);
        self.fb.resume = Some(b);
        b
    }

    /// 登録簿の先頭 `n` 個を逆順に破棄して `Resume` する連鎖の入口。
    fn cleanup_at(&mut self, n: usize) -> usize {
        if n == 0 {
            return self.resume_block();
        }
        if let Some(b) = self.fb.reg_blocks[n - 1] {
            return b;
        }
        let next = self.cleanup_at(n - 1);
        let b = self.new_block();
        let l = self.fb.reg[n - 1].0;
        self.fb.blocks[b].stmts.push(Stmt::Drop(Place::local(l)));
        self.fb.blocks[b].term = Some(Term::Goto(next));
        self.fb.reg_blocks[n - 1] = Some(b);
        b
    }

    /// `mark` 以降に登録した一時の値を逆順に破棄し、登録簿から外す。
    fn flush_temps(&mut self, mark: usize) {
        let idxs: Vec<usize> = (mark..self.fb.reg.len())
            .filter(|&i| self.fb.reg[i].1)
            .collect();
        let Some(&first) = idxs.first() else {
            return;
        };
        for &i in idxs.iter().rev() {
            let l = self.fb.reg[i].0;
            self.emit(Stmt::Drop(Place::local(l)));
        }
        let tail: Vec<(usize, bool)> = self.fb.reg.drain(mark..).filter(|x| !x.1).collect();
        self.fb.reg.extend(tail);
        let n = self.fb.reg.len();
        self.fb.reg_blocks.truncate(first);
        self.fb.reg_blocks.resize(n, None);
    }

    /// `mark` 以降の登録を逆順に破棄する（登録簿は変えない）。
    fn drop_from(&mut self, mark: usize) {
        for i in (mark..self.fb.reg.len()).rev() {
            let l = self.fb.reg[i].0;
            self.emit(Stmt::Drop(Place::local(l)));
        }
    }

    fn enter_scope(&mut self) -> usize {
        self.fb.scopes.push(vec![]);
        self.fb.reg.len()
    }

    fn exit_scope(&mut self, mark: usize) {
        self.drop_from(mark);
        self.fb.reg.truncate(mark);
        self.fb.reg_blocks.truncate(mark);
        self.fb.scopes.pop();
    }

    fn lookup(&self, n: &str) -> Option<Bind> {
        for sc in self.fb.scopes.iter().rev() {
            for b in sc.iter().rev() {
                if b.name == n {
                    return Some(b.clone());
                }
            }
        }
        None
    }

    fn push_bind(&mut self, name: &str, place: Place, ty: ir::Ty) {
        if let Some(sc) = self.fb.scopes.last_mut() {
            sc.push(Bind {
                name: name.to_string(),
                place,
                ty,
            });
        }
    }

    fn finish(&mut self, fb: Fb) -> ir::Func {
        // 終わりのないブロックは、入口から辿れなければ `Unreachable`、辿れるなら（lowering の誤りだが）従来どおり `Return`。
        let mut reach = vec![false; fb.blocks.len()];
        let mut work = vec![0usize];
        while let Some(b) = work.pop() {
            if b < reach.len() && !reach[b] {
                reach[b] = true;
                if let Some(t) = &fb.blocks[b].term {
                    work.extend(t.succs());
                }
            }
        }
        let blocks = fb
            .blocks
            .into_iter()
            .enumerate()
            .map(|(i, b)| ir::Block {
                stmts: b.stmts,
                term: b.term.unwrap_or(if reach[i] {
                    Term::Return
                } else {
                    Term::Unreachable
                }),
            })
            .collect();
        ir::Func {
            name: fb.name,
            params: fb.params,
            ret: fb.ret_ty,
            locals: fb.locals,
            blocks,
            module: fb.module,
        }
    }

    /// `_ret`・入口・終わりの基本ブロックを作る。
    fn start(&mut self) {
        let ret = self.fb.ret_ty.clone();
        let r = self.new_local("_ret", ret.clone());
        debug_assert_eq!(r, 0);
        let entry = self.new_block();
        self.fb.cur = entry;
        self.fb.epilogue = self.new_block();
        if ret == ir::Ty::Unit {
            self.assign(Place::local(0), Rvalue::Use(Operand::Const(Const::Unit)));
        }
    }

    fn mv(&self, p: &Place, ty: &ir::Ty) -> Operand {
        if trivial(ty) {
            Operand::Copy(p.clone())
        } else {
            Operand::Move(p.clone())
        }
    }

    /// 値を新しい一時に入れ、読む操作を返す。
    fn fresh(&mut self, rv: Rvalue, ty: ir::Ty) -> Operand {
        let t = self.tmp(ty.clone());
        self.assign(Place::local(t), rv);
        if needs_drop(&ty) {
            self.register(t, true);
        }
        self.mv(&Place::local(t), &ty)
    }

    fn assert(&mut self, cond: Operand, stop: usize) {
        let cleanup = self.cleanup_at(self.fb.reg.len());
        let next = self.new_block();
        self.term(Term::Assert {
            cond,
            stop,
            next,
            cleanup,
        });
        self.fb.cur = next;
    }
}
