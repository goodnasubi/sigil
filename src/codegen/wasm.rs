//! 共通 SIR から Wasm バイナリ（`Vec<u8>`）を直接作る出力器（ADR 0042、P2-4 段 1「出力器の核」・段 2「値と破棄」）。
//!
//! 外部ツールチェーン・新しい crate は使わない。出力は Wasm 2.0 の core だけ（GC・例外・末尾呼び出し・SIMD・スレッド・
//! 64 ビットメモリ・`externref`/`funcref`・表は使わない。バルクメモリ命令と複数値は core に含まれる）。
//!
//! # 対応集合
//! - 段 1: `Int`（i64）・`Float`（f64）・`Bool`（i32）・`Unit`、定数、局所、算術・比較・論理、`Goto`/`Branch`/`Switch`/`Return`、
//!   モジュール内の直接呼び出し、検査算術（`CheckedOp`）と表明（`Assert`）。
//! - 段 2: 線形メモリ（自前の割り当て器・明示解放・生きているブロック数の計数）、`String`・`Bytes`・`List`・組・構造体・列挙型・
//!   借用（`&`・`&mut`）・クロージャ（`move`・関数値の間接呼び出し）、SIR の `Drop`／`Move`／`cleanup` の明示的な実行、
//!   停止の完全報告（種類・関数・行・`during` を持つ表）、検証用の破棄記録（`trace_drops`）。
//!   標準操作は `List.new/len/is_empty/push/get/sum`、`String.len/byte_len/is_empty`、`Bytes.new/len/is_empty/push/get`、
//!   `Option`／`Result` の判別、`Int.min_value`、`to_float`、`to_int`、集成値・文字列の比較。
//! - 段 2 の外（UI・DOM・通信・OS 層・並行・`Path`・`Cell`・`Shared`・未列挙の標準操作・大域など）は、バイトを返す前の
//!   走査・生成で拒否する（出力先 wasm・位置・呼び出し元の関数つき）。黙って JS へ切り替えない。
//!
//! # CFG から構造化制御への写像（段 1 の選択を維持）
//! 各関数を `loop { block×n { br_table(pc) } 基本ブロック 0 の本体 end … 基本ブロック n-1 の本体 end }` の形にする。
//!
//! # 停止の経路
//! 検査算術・表明・組み込みの失敗は engine の trap に頼らず、大域 `stop`（0 なら停止なし、それ以外は `停止地点の番号 + 1`）へ
//! **最初の 1 つだけ**書いて `cleanup` へ進む。`Resume` は零値を返し、呼び出し元は呼び出しの直後に `stop` を見て自分の
//! `cleanup` へ進む。停止地点の表（種類・関数・行・`during`）はカスタムセクション `sigil.stops`（JSON）に持つ。
//! `unreachable`・範囲外アクセス・整数除算・スタックの枯渇などの engine の trap は停止に読み替えず、内部の失敗のまま区別できる。
//! `memory.grow` の失敗は、文（`Stmt`）が停止地点を持たない SIR の形（契約）では cleanup へ入れないため、trap（内部の失敗）にする
//! （ADR 0042 の確認事項 3。Issue #917 に記録）。決定は ADR 0042 の追記に記録した。停止化は `src/ir.rs` の契約変更を伴う後続段の課題。
//!
//! # メモリ
//! 線形メモリは export しない（最大 16384 ページ＝1 GiB）。論理スタック（借用される局所の枠）は暫定 1 MiB（数値の確定は後続段）。
use crate::exec::{Clause, StopKind};
use crate::ir::*;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;

mod asm;
mod client;
mod entry_check;
mod gen;
mod helpers;
mod rt;
mod show;
mod types;
mod ui;

pub mod cli;

use asm::*;
use types::*;

#[derive(Debug)]
pub enum WasmBuildError {
    /// 対応集合の外（生成前に拒否。出力先 wasm、位置、呼び出し元つき）。
    Unsupported(Vec<String>),
    Internal(String),
}

impl fmt::Display for WasmBuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WasmBuildError::Unsupported(ds) => {
                write!(f, " 出力未対応（出力先 wasm）:")?;
                for d in ds {
                    write!(f, "\n  - {d}")?;
                }
                Ok(())
            }
            WasmBuildError::Internal(m) => write!(f, " 内部エラー（出力先 wasm）: {m}"),
        }
    }
}

impl std::error::Error for WasmBuildError {}

/// 生成のオプション。
#[derive(Debug, Clone, Copy, Default)]
pub struct Options {
    /// 構造体の破棄を評価器の `trace_drops` と同じ記録で `sigil_debug.trace_byte`／`trace_end` へ渡す（検証用の窓口。ADR 0039 決定 4）。
    /// 有効のときだけこの 2 つを import する（新しい Sigil の効果ではない）。
    pub trace_drops: bool,
    /// 検証用の窓口（`win_*` の関数）を export する。値の読み書きだけで、`memory` は export しない。試験用。
    pub window: bool,
    /// 非 UI の入口の境界（CLI の `--emit wasm`。ADR 0042 決定 1）。メモリを host から import し、host が型記述子（カスタム
    /// セクション `sigil.entry`）で線形メモリの値を読み書きできるよう、割り当て・破棄の export を足す。`memory` 自体は export しない。
    pub boundary: bool,
}

/// プログラム全体の文脈（関数の番号・型記述子・静的文字列）。
pub struct Prog<'a> {
    pub p: &'a Program,
    pub opts: &'a Options,
    /// import の数（`trace_drops` のとき 2）。
    pub ib: u32,
    pub tys: Tys,
    pub str_addr: Vec<u32>,
    /// `Bytes.to_string_utf8` の失敗の文言の表（`rt::UTF8_MSGS`。`UTF8_MSG_STRIDE` バイトおき）の番地。使わなければ 0。
    pub utf8_tab: u32,
    /// `Bytes` の失敗の文言（`rt::MSGS`）の静的文字列の番地。使わなければ 0。
    pub msg: [u32; 5],
    pub fidx: BTreeMap<FuncId, u32>,
    /// 関数値になりうる関数（`MakeClosure` の対象と `Const::Fn` の対象）。
    pub fn_values: Vec<FuncId>,
    pub closure_funcs: BTreeSet<FuncId>,
    /// クロージャの本体 → 環境（組）の型番号。
    pub env_tid: Vec<(FuncId, u32)>,
    b_drop: u32,
    b_eq: u32,
    b_cmp: u32,
    b_clone: u32,
    b_show: u32,
    disp: HashMap<u32, u32>,
    i_show_i64: u32,
    i_show_str: u32,
    /// 文字列化の下回り（`show.rs`）の先頭の関数番号。
    i_sh: u32,
    /// 段 3: 使う host import（`ui::IMPORTS` の順）と、trace import の数。
    hosts: Vec<&'static str>,
    trace_n: u32,
    f_drain: u32,
    f_feed_attrs: u32,
    f_feed_kids: u32,
    f_int_str: u32,
    f_bool_str: u32,
    /// 段 4: `client.fetch` の発行地点と型記述子。
    client: client::Client,
    /// 呼び出しの停止地点（`Term::Call` の `stop`）→ 同じ関数・行の資源枯渇の停止地点（Wasm 出力が足す。`memory.grow` の失敗。
    /// 番号は `p.stop_sites.len()` から続く。Issue #935）。
    pub exhaust: BTreeMap<StopId, StopId>,
    /// 組み込みが自分で起こす停止の合成地点（呼び出しの地点と同じ関数・行・`during` で、種類だけが違う）。呼び出しの地点の種類は
    /// 常に `StackExhausted` なので、評価器と同じ種類で報告するのに使う: `List.min`／`max` の空の一覧（`StdRequiresViolated`）、
    /// `List.sum`（Int）の桁あふれ（`Overflow`）。要素は（呼び出しの地点、種類、合成地点の番号）。同じ行の呼び出しは同じ呼び出しの
    /// 地点を共有するので、呼び出しの地点だけでなく種類でも引く（`kind_site`）。
    pub kind_stop: Vec<(StopId, StopKind, StopId)>,
}

impl Prog<'_> {
    /// host import（`sigil_host.<name>`）の関数の番号。
    pub fn hi(&self, name: &str) -> u32 {
        match self.hosts.iter().position(|n| *n == name) {
            Some(i) => self.trace_n + i as u32,
            None => panic!("host import {name} が一覧にない"),
        }
    }
    pub fn has_host(&self, name: &str) -> bool {
        self.hosts.contains(&name)
    }
    pub fn f_drain(&self) -> u32 {
        self.f_drain
    }
    pub fn f_feed_attrs(&self) -> u32 {
        self.f_feed_attrs
    }
    pub fn f_feed_kids(&self) -> u32 {
        self.f_feed_kids
    }
    pub fn f_int_str(&self) -> u32 {
        self.f_int_str
    }
    pub fn f_bool_str(&self) -> u32 {
        self.f_bool_str
    }
    pub fn f_drop(&self) -> u32 {
        self.b_drop
    }
    pub fn f_eq(&self, tid: u32) -> u32 {
        self.b_eq + tid
    }
    pub fn f_cmp(&self, tid: u32) -> u32 {
        self.b_cmp + tid
    }
    pub fn f_clone(&self, tid: u32) -> u32 {
        self.b_clone + tid
    }
    pub fn f_show(&self, tid: u32) -> u32 {
        self.b_show + tid
    }
    pub fn f_show_i64(&self) -> u32 {
        self.i_show_i64
    }
    pub fn f_show_str(&self) -> u32 {
        self.i_show_str
    }
    /// 文字列化の下回り（`show::E_*`）の関数番号。
    pub fn sh(&self, k: u32) -> u32 {
        self.i_sh + k
    }
    /// 呼び出しの地点 `stop` と同じ位置で、種類が `kind` の合成地点の番号。
    pub fn kind_site(&self, stop: StopId, kind: StopKind) -> Option<StopId> {
        self.kind_stop
            .iter()
            .find(|(o, k, _)| *o == stop && *k == kind)
            .map(|(_, _, n)| *n)
    }
    pub fn f_disp(&self, tid: u32) -> u32 {
        self.disp[&tid]
    }
}

/// 関数の被演算子をすべて集める。
fn operands(func: &Func) -> Vec<&Operand> {
    let mut v: Vec<&Operand> = vec![];
    for b in &func.blocks {
        for s in &b.stmts {
            if let Stmt::Assign(_, rv) = s {
                match rv {
                    Rvalue::Use(a)
                    | Rvalue::Unary(_, a)
                    | Rvalue::Clone(a, _)
                    | Rvalue::Discriminant(a) => v.push(a),
                    Rvalue::Binary(_, a, c) => {
                        v.push(a);
                        v.push(c);
                    }
                    Rvalue::Aggregate(_, xs) | Rvalue::MakeClosure(_, xs) => v.extend(xs.iter()),
                    _ => {}
                }
            }
        }
        match &b.term {
            Term::Call { func, args, .. } => {
                if let Callee::Indirect(o) = func {
                    v.push(o);
                }
                v.extend(args.iter());
            }
            Term::CheckedOp { a, b, .. } => {
                v.push(a);
                v.push(b);
            }
            Term::Branch(o, ..) | Term::Switch(o, ..) | Term::Assert { cond: o, .. } => v.push(o),
            _ => {}
        }
    }
    v
}

/// 入口から辿れる関数を、走査の順（入口が先頭、同じ関数からは番号の昇順）に並べる。`(関数, 呼び出し元)`。
fn closure(p: &Program, extra_roots: &[FuncId]) -> Vec<(FuncId, Option<FuncId>)> {
    let mut seen = vec![false; p.funcs.len()];
    let mut order = vec![(p.entry, None)];
    seen[p.entry] = true;
    // 入口から辿れなくても生成物に含める関数（入口の引数の篩型の `check`。Issue #926）。
    for &r in extra_roots {
        if r < seen.len() && !seen[r] {
            seen[r] = true;
            order.push((r, None));
        }
    }
    let mut i = 0;
    while i < order.len() {
        let f = order[i].0;
        i += 1;
        let mut callees: Vec<FuncId> = vec![];
        for o in operands(&p.funcs[f]) {
            if let Operand::Const(Const::Fn(g)) = o {
                callees.push(*g);
            }
        }
        for b in &p.funcs[f].blocks {
            for s in &b.stmts {
                if let Stmt::Assign(_, Rvalue::MakeClosure(g, _)) = s {
                    callees.push(*g);
                }
            }
            if let Term::Call {
                func: Callee::Func(g),
                ..
            } = &b.term
            {
                callees.push(*g);
            }
        }
        callees.sort_unstable();
        for g in callees {
            if g < seen.len() && !seen[g] {
                seen[g] = true;
                order.push((g, Some(f)));
            }
        }
    }
    order
}

fn who(p: &Program, order: &[(FuncId, Option<FuncId>)], fid: FuncId) -> String {
    let parent = order.iter().find(|(f, _)| *f == fid).and_then(|(_, c)| *c);
    match parent {
        Some(c) => format!(
            "関数 `{}`（`{}` から呼ばれる）",
            p.funcs[fid].name, p.funcs[c].name
        ),
        None => format!("関数 `{}`（入口）", p.funcs[fid].name),
    }
}

fn collect_strings(p: &Program, order: &[(FuncId, Option<FuncId>)]) -> Vec<usize> {
    let mut ids = BTreeSet::new();
    for &(f, _) in order {
        for o in operands(&p.funcs[f]) {
            if let Operand::Const(Const::Str(k)) = o {
                ids.insert(*k);
            }
        }
    }
    ids.into_iter().collect()
}

/// UI の host 層（ES module のソース、P2-4 段 3）。共有部分（`ui_dom.js`）は JS 出力と同じ実装で、Wasm 用の接着部（`wasm_host.js`）
/// を足したもの。`export function mountWasm(module, rootElement, host)` が、生成した `.wasm` の `WebAssembly.Module` を描画する。
/// CLI 段の `.mjs` ローダー（`load(host)`／`mount(rootElement, host)`）は、これを包む形で後続段が作る。
pub fn ui_host_module() -> String {
    format!(
        "{}\n{}\n{}",
        include_str!("ui_dom.js"),
        include_str!("ui_client.js"),
        include_str!("wasm_host.js")
    )
}

/// SIR から Wasm バイナリを作る（既定のオプション）。段 2 の対応集合の外は、バイトを返す前に `Unsupported` で拒否する。
/// 入力は検証済みの SIR（`verify::verify` を通ったもの）であること。同じ SIR なら同じバイト列になる。
pub fn generate(p: &Program) -> Result<Vec<u8>, WasmBuildError> {
    generate_with(p, &Options::default())
}

pub fn generate_with(p: &Program, opts: &Options) -> Result<Vec<u8>, WasmBuildError> {
    generate_report(p, opts).map(|(b, _)| b)
}

/// `generate_with` に、生成物が import する `sigil_host.*` の名前（依存閉包から決まる一覧）を添えて返す。
/// CLI 段の生成後検査（import ⊆ 依存閉包の一覧）が使う。
pub fn generate_report(
    p: &Program,
    opts: &Options,
) -> Result<(Vec<u8>, Vec<String>), WasmBuildError> {
    generate_report_checked(p, opts, None)
}

/// `generate_report` に、入口の引数の篩型の検査（`ea`。`boundary` のときだけ）を足した版。篩型の `check` 関数を生成物に含め、
/// host が入口の実行前に呼べる `bd_check_N` として export し、検査の記述子を `sigil.entry` の `chk` に持つ（Issue #926）。
pub(crate) fn generate_report_checked(
    p: &Program,
    opts: &Options,
    ea: Option<&crate::codegen::js::EntryAst>,
) -> Result<(Vec<u8>, Vec<String>), WasmBuildError> {
    if p.entry >= p.funcs.len() {
        return Err(WasmBuildError::Internal("入口の関数がない".into()));
    }
    if !p.globals.is_empty() {
        // 大域は入口から参照されるときだけ問題になるが、段 2 は大域を扱わない（参照は生成時に拒否する）。
    }
    // 入口の引数の篩型の `check` 関数（型名と同じ名前で、引数は `self` 1 個）。
    let mut check_fns: Vec<(String, FuncId)> = vec![];
    let mut diags: Vec<String> = vec![];
    // UI 出力（`boundary` でない）では、`client.fetch` の応答の篩型検査（Issue #937）に使う: 宣言された篩型の `check` 関数のうち SIR にあるものを
    // 生成物に含める（`--ui` の lowering は、通信を使うときすべての篩型の `check` を SIR に含める）。応答の型に現れるのに無いものは、走査が拒否する。
    if let Some(ea) = ea {
        let ui_names: Vec<String>;
        let names = if opts.boundary {
            &ea.check_names
        } else if uses_net_client(p) {
            ui_names = ea.refined.iter().map(|(n, _)| n.clone()).collect();
            &ui_names
        } else {
            &[][..].to_vec()
        };
        for name in names {
            match p.funcs.iter().rposition(|f| {
                f.name == *name && f.params.len() == 1 && f.locals[f.params[0]].name == "self"
            }) {
                Some(fid) => check_fns.push((name.clone(), fid)),
                None if opts.boundary => {
                    diags.push(format!("篩型 {name} の check 関数が SIR にない"))
                }
                None => {}
            }
        }
    }
    let roots: Vec<FuncId> = check_fns.iter().map(|c| c.1).collect();
    let order = closure(p, &roots);
    // 型の走査。
    for &(f, _) in &order {
        let func = &p.funcs[f];
        if func.blocks.is_empty() || func.locals.is_empty() {
            return Err(WasmBuildError::Internal(format!("関数 {} が空", func.name)));
        }
        if let Err(e) = check_local_ty(p, &func.ret, &mut vec![]) {
            diags.push(format!(
                "{} 戻り値: {e} は段 4 の対象外（出力先 wasm。JS へは切り替えない）",
                who(p, &order, f)
            ));
        }
        for (i, l) in func.locals.iter().enumerate() {
            if let Err(e) = check_local_ty(p, &l.ty, &mut vec![]) {
                diags.push(format!(
                    "{} 局所 _{i} `{}`: {e} は段 4 の対象外（出力先 wasm。JS へは切り替えない）",
                    who(p, &order, f),
                    l.name
                ));
            }
        }
    }
    if opts.boundary {
        let f = &p.funcs[p.entry];
        for (i, &l) in f.params.iter().enumerate() {
            if let Err(e) = types::boundary_ty(p, &f.locals[l].ty, &mut vec![]) {
                diags.push(format!(
                    "入口 `{}` の引数 {i}: {e}は Wasm 出力の境界に出せない（出力先 wasm。JS へは切り替えない）",
                    f.name
                ));
            }
        }
        if let Err(e) = types::boundary_ty(p, &f.ret, &mut vec![]) {
            diags.push(format!(
                "入口 `{}` の戻り値: {e}は Wasm 出力の境界に出せない（出力先 wasm。JS へは切り替えない）",
                f.name
            ));
        }
    }
    if !diags.is_empty() {
        return Err(WasmBuildError::Unsupported(diags));
    }
    let mut tys = Tys::default();
    for &(f, _) in &order {
        let func = &p.funcs[f];
        tys.add(p, &func.ret);
        for l in &func.locals {
            tys.add(p, &l.ty);
        }
        for b in &func.blocks {
            for s in &b.stmts {
                if let Stmt::Assign(_, Rvalue::Clone(_, t)) = s {
                    tys.add(p, t);
                }
            }
        }
        // 名前つきの関数を値として直接渡す（局所に置かない）場合も、関数値の型を登録する。
        for o in operands(func) {
            if let Operand::Const(Const::Fn(_)) = o {
                tys.add(p, &gen::operand_ty(p, func, o));
            }
        }
    }
    // `console.log` は表示した文字列（`String` のブロック）を作って破棄する。プログラムに `String` が無くても型番号を用意する。
    let uses_console = order.iter().any(|&(f, _)| {
        p.funcs[f].blocks.iter().any(|b| {
            matches!(
                &b.term,
                Term::Call {
                    func: Callee::Builtin(Builtin::ConsoleLog),
                    ..
                }
            )
        })
    });
    if uses_console {
        tys.add(p, &Ty::Str);
    }
    // 段 3: UI の組み込みが使う型（イベント値・マウントの model を入れる 1 組の入れ物）。
    for &(f, _) in &order {
        let func = &p.funcs[f];
        for b in &func.blocks {
            if let Term::Call {
                func: Callee::Builtin(bi),
                args,
                ..
            } = &b.term
            {
                match bi {
                    Builtin::UiOnClick | Builtin::UiOnSubmit => {
                        if let Some(a) = args.first() {
                            tys.add(p, &gen::operand_ty(p, func, a));
                        }
                    }
                    Builtin::UiMount | Builtin::ClientMount => {
                        if let Some(a) = args.get(1) {
                            tys.add(p, &Ty::Tuple(vec![gen::operand_ty(p, func, a)]));
                        }
                    }
                    Builtin::ClientFetch | Builtin::ClientFetchAuth => {
                        let ri = if *bi == Builtin::ClientFetchAuth {
                            2
                        } else {
                            1
                        };
                        if let (Some(r), Some(t)) = (args.get(ri), args.get(ri + 1)) {
                            tys.add(p, &Ty::Tuple(vec![gen::operand_ty(p, func, r)]));
                            tys.add(p, &gen::operand_ty(p, func, t));
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    let mut closure_funcs = BTreeSet::new();
    let mut named = BTreeSet::new();
    for &(f, _) in &order {
        for b in &p.funcs[f].blocks {
            for s in &b.stmts {
                if let Stmt::Assign(_, Rvalue::MakeClosure(g, _)) = s {
                    closure_funcs.insert(*g);
                }
            }
        }
    }
    for &(f, _) in &order {
        for o in operands(&p.funcs[f]) {
            if let Operand::Const(Const::Fn(g)) = o {
                named.insert(*g);
            }
        }
    }
    let mut fn_values: Vec<FuncId> = closure_funcs.iter().chain(named.iter()).copied().collect();
    fn_values.sort_unstable();
    fn_values.dedup();
    let mut env_tid = vec![];
    for &g in &closure_funcs {
        let gf = &p.funcs[g];
        if let Some(Ty::Ref(t) | Ty::MutRef(t)) = gf.locals.get(gf.params[0]).map(|l| &l.ty) {
            // 何も捕捉しないクロージャの環境は `Unit`（値を持たない）。環境のブロックを作らない（`MakeClosure`）ので、破棄の対象もない。
            if is_heap(t) {
                tys.add(p, t);
                env_tid.push((g, tys.id(t)));
            }
        }
    }
    // 静的文字列（`[長さ i32][pad][バイト]`、8 バイト境界）。
    let ids = collect_strings(p, &order);
    let mut str_addr = vec![0u32; p.strings.len()];
    let mut data: Vec<u8> = vec![];
    for k in ids {
        let s = &p.strings[k];
        str_addr[k] = rt::DATA_START + data.len() as u32;
        data.extend_from_slice(&(s.len() as u32).to_le_bytes());
        data.extend_from_slice(&[0; 4]);
        data.extend_from_slice(s.as_bytes());
        while !data.len().is_multiple_of(8) {
            data.push(0);
        }
    }
    // `Bytes` の失敗の文言（評価器・JS 出力と同じ文字列。値を返す操作がある場合だけ置く）。
    let bytes_msgs = order.iter().any(|&(f, _)| {
        p.funcs[f].blocks.iter().any(|b| {
            matches!(
                &b.term,
                Term::Call {
                    func: Callee::Builtin(
                        Builtin::BytesFromList
                            | Builtin::BytesSet
                            | Builtin::BytesSlice
                            | Builtin::BytesToStringUtf8
                    ),
                    ..
                }
            )
        })
    });
    let mut utf8_tab = 0u32;
    let mut msg = [0u32; 5];
    if bytes_msgs {
        let put = |data: &mut Vec<u8>, s: &str| -> u32 {
            let at = rt::DATA_START + data.len() as u32;
            data.extend_from_slice(&(s.len() as u32).to_le_bytes());
            data.extend_from_slice(&[0; 4]);
            data.extend_from_slice(s.as_bytes());
            while !data.len().is_multiple_of(8) {
                data.push(0);
            }
            at
        };
        while !data.len().is_multiple_of(8) {
            data.push(0);
        }
        utf8_tab = rt::DATA_START + data.len() as u32;
        for m in rt::UTF8_MSGS {
            let start = data.len();
            put(&mut data, m);
            data.resize(start + rt::UTF8_MSG_STRIDE as usize, 0);
        }
        for (k, m) in rt::MSGS.iter().enumerate() {
            msg[k] = put(&mut data, m);
        }
    }
    let stack_lo = (rt::DATA_START + data.len() as u32 + 7) & !7;
    let stack_hi = stack_lo + rt::STACK_BYTES;
    let pages = stack_hi.div_ceil(65536) + 1 + rt::RESERVE / 65536;

    let trace_n: u32 = if opts.trace_drops { 2 } else { 0 };
    let order_ids: Vec<FuncId> = order.iter().map(|(f, _)| *f).collect();
    let hosts = ui::needed(p, &order_ids, &tys.list);
    let host_names: Vec<String> = hosts.iter().map(|s| s.to_string()).collect();
    // 篩型の検査の関数の export 名（boundary は `bd_check_N`、UI は `ui_check_N`）と、戻り値 `Option<基底型>` の型番号。
    let mut check_exports: entry_check::CheckFns = HashMap::new();
    for (i, (tname, fid)) in check_fns.iter().enumerate() {
        let en = format!(
            "{}{i}",
            if opts.boundary {
                "bd_check_"
            } else {
                "ui_check_"
            }
        );
        let rt = p.funcs[*fid].ret.clone();
        let rt = if is_heap(&rt) { tys.id(&rt) as i64 } else { -1 };
        check_exports.insert(tname.clone(), (en, rt));
    }
    let client = match client::scan(
        p,
        &order,
        &tys,
        ea.filter(|_| !opts.boundary).map(|ea| (ea, &check_exports)),
    ) {
        Ok(c) => c,
        Err(es) => {
            return Err(WasmBuildError::Unsupported(
                es.into_iter()
                    .map(|(f, why)| {
                        format!(
                            "{} {why} は段 4 の対象外（出力先 wasm。JS へは切り替えない）",
                            who(p, &order, f)
                        )
                    })
                    .collect(),
            ))
        }
    };
    let ib: u32 = trace_n + hosts.len() as u32;
    let nt = tys.len();
    let user_base = ib + rt::N_RT;
    let mut fidx = BTreeMap::new();
    for (i, &(f, _)) in order.iter().enumerate() {
        fidx.insert(f, user_base + i as u32);
    }
    let b_drop = user_base + order.len() as u32;
    let b_eq = b_drop + 1;
    let b_cmp = b_eq + nt;
    let b_clone = b_cmp + nt;
    let b_show = b_clone + nt;
    // `console.log` の引数が Float・Unit なら、文字列化の補助関数（`show.rs`）が要る。`Displayable` は Int・Float・Bool・Unit・String
    // だけ（集成値は検査器が拒否する。`check::unify`）。Int・Bool・String は `ui.display` と同じ補助関数で済む。
    let console_show = order_ids.iter().any(|&f| {
        p.funcs[f].blocks.iter().any(|b| match &b.term {
            Term::Call {
                func: Callee::Builtin(Builtin::ConsoleLog),
                args,
                ..
            } => args.first().is_some_and(|a| {
                let mut t = gen::operand_ty(p, &p.funcs[f], a);
                while let Ty::Ref(i) | Ty::MutRef(i) = t.clone() {
                    t = *i;
                }
                matches!(t, Ty::Float | Ty::Unit)
            }),
            _ => false,
        })
    });
    let sh_on = opts.trace_drops || console_show;
    let after_trace_show = if opts.trace_drops {
        b_show + nt + 2
    } else {
        b_show
    };
    let after_show = if sh_on {
        after_trace_show + show::N_SH
    } else {
        after_trace_show
    };
    let i_show_i64 = b_show + nt;
    let i_show_str = i_show_i64 + 1;
    let mut disp = HashMap::new();
    let mut next = after_show;
    for (tid, t) in tys.list.iter().enumerate() {
        if matches!(t, Ty::FnRef(..)) {
            disp.insert(tid as u32, next);
            next += 1;
        }
    }
    // `log`（`console.log`）だけの import は UI の仕組み（描画領域・待ち行列）を要しない。
    let ui_on = hosts.iter().any(|h| *h != "log");
    // `ui.display` は host を呼ばないが、Int・Bool の文字列化の補助関数が要る（host import は増やさない）。
    let display_only = !ui_on
        && order_ids.iter().any(|&f| {
            p.funcs[f].blocks.iter().any(|b| {
                matches!(
                    &b.term,
                    Term::Call {
                        func: Callee::Builtin(Builtin::UiDisplay | Builtin::ConsoleLog),
                        ..
                    }
                )
            })
        });
    let (f_drain, f_feed_attrs, f_feed_kids, f_int_str, f_bool_str) = if ui_on {
        let base = next;
        (base, base + 1, base + 2, base + 3, base + 4)
    } else if display_only {
        (u32::MAX, u32::MAX, u32::MAX, next, next + 1)
    } else {
        (u32::MAX, u32::MAX, u32::MAX, u32::MAX, u32::MAX)
    };
    // 呼び出しの直後に、`memory.grow` の失敗を資源枯渇の停止として扱うための地点（呼び出しごとの位置を保つ）。
    let mut exhaust: BTreeMap<StopId, StopId> = BTreeMap::new();
    for &(f, _) in &order {
        for b in &p.funcs[f].blocks {
            if let Term::Call { stop, .. } = &b.term {
                let n = p.stop_sites.len() + exhaust.len();
                exhaust.entry(*stop).or_insert(n);
            }
        }
    }
    let mut kind_stop: Vec<(StopId, StopKind, StopId)> = vec![];
    for &(f, _) in &order {
        for b in &p.funcs[f].blocks {
            if let Term::Call {
                func: Callee::Builtin(bi),
                stop,
                ..
            } = &b.term
            {
                let kind = match bi {
                    Builtin::ListMin | Builtin::ListMax => StopKind::StdRequiresViolated,
                    Builtin::ListSumInt => StopKind::Overflow,
                    _ => continue,
                };
                if !kind_stop.iter().any(|(o, k, _)| o == stop && *k == kind) {
                    let n = p.stop_sites.len() + exhaust.len() + kind_stop.len();
                    kind_stop.push((*stop, kind, n));
                }
            }
        }
    }
    let pg = Prog {
        p,
        opts,
        ib,
        tys,
        str_addr,
        utf8_tab,
        msg,
        fidx,
        fn_values,
        closure_funcs,
        env_tid,
        b_drop,
        b_eq,
        b_cmp,
        b_clone,
        b_show,
        disp,
        i_show_i64,
        i_show_str,
        i_sh: after_trace_show,
        hosts,
        trace_n,
        f_drain,
        f_feed_attrs,
        f_feed_kids,
        f_int_str,
        f_bool_str,
        client,
        exhaust,
        kind_stop,
    };
    let _ = after_show;

    // ---- 関数の本体 ----
    struct F {
        params: Vec<u8>,
        results: Vec<u8>,
        body: Vec<u8>,
    }
    let mut fns: Vec<F> = vec![];
    let mk = |fx: helpers::Fx| -> F {
        let mut body = vec![];
        let mut runs: Vec<(u32, u8)> = vec![];
        for t in &fx.locals {
            match runs.last_mut() {
                Some((c, ty)) if ty == t => *c += 1,
                _ => runs.push((1, *t)),
            }
        }
        uleb(&mut body, runs.len() as u64);
        for (c, t) in runs {
            uleb(&mut body, c as u64);
            body.push(t);
        }
        body.extend(&fx.body.b);
        body.push(0x0B);
        F {
            params: fx.params,
            results: fx.results,
            body,
        }
    };
    for r in rt::build(ib) {
        fns.push(mk(helpers::Fx {
            params: r.params,
            results: r.results,
            locals: r.locals,
            body: r.body,
        }));
    }
    let mut errs: Vec<String> = vec![];
    for &(f, _) in &order {
        let g = gen::FnGen::new(&pg, f, who(p, &order, f));
        let (out, e) = g.run();
        errs.extend(e);
        fns.push(F {
            params: out.params,
            results: out.results,
            body: out.body,
        });
    }
    if !errs.is_empty() {
        return Err(WasmBuildError::Unsupported(errs));
    }
    fns.push(mk(helpers::drop_all(&pg)));
    for t in &pg.tys.list {
        fns.push(mk(helpers::eq_fn(&pg, t)));
    }
    for t in &pg.tys.list {
        fns.push(mk(helpers::cmp_fn(&pg, t)));
    }
    for t in &pg.tys.list {
        fns.push(mk(helpers::clone_fn(&pg, t)));
    }
    if opts.trace_drops {
        for t in &pg.tys.list {
            fns.push(mk(helpers::show_fn(&pg, t)));
        }
        fns.push(mk(helpers::show_i64(&pg)));
        fns.push(mk(helpers::show_str(&pg)));
    }
    if sh_on {
        let base = pg.sh(0);
        fns.push(mk(show::emit(opts.trace_drops, ib)));
        fns.push(mk(show::sink_begin(ib)));
        fns.push(mk(show::sink_end(ib)));
        fns.push(mk(show::bi_mul()));
        fns.push(mk(show::bi_add()));
        fns.push(mk(show::bi_sub()));
        fns.push(mk(show::bi_cmp()));
        fns.push(mk(show::bi_set(base)));
        fns.push(mk(show::bi_pow10(base)));
        fns.push(mk(show::show_float(base, ib)));
    }
    for t in &pg.tys.list {
        if matches!(t, Ty::FnRef(..)) {
            fns.push(mk(helpers::disp_fn(&pg, t)));
        }
    }
    if ui_on {
        fns.push(mk(ui::drain(&pg)));
        for (name, host) in [("attrs", "el_attr"), ("kids", "el_child")] {
            let _ = name;
            if pg.has_host(host) {
                fns.push(mk(ui::feed(&pg, host)));
            } else {
                // 使わない補助は空の関数（番号を詰めるための体）にしない: 常に同じ形の関数を置く。
                fns.push(mk(helpers::Fx {
                    params: vec![I32],
                    results: vec![],
                    locals: vec![],
                    body: {
                        let mut a = Asm::new();
                        a.unreachable();
                        a
                    },
                }));
            }
        }
        fns.push(mk(ui::int_str(&pg)));
        fns.push(mk(ui::bool_str(&pg)));
    } else if display_only {
        fns.push(mk(ui::int_str(&pg)));
        fns.push(mk(ui::bool_str(&pg)));
    }
    // 入口の包み: `stop` を 0 に戻してから入口を呼ぶ。
    let entry_sig = (
        fns[(pg.fidx[&p.entry] - ib) as usize].params.clone(),
        fns[(pg.fidx[&p.entry] - ib) as usize].results.clone(),
    );
    let mut w = Asm::new();
    w.i32c(0).gset(rt::G_STOP);
    w.i32c(0).gset(rt::G_PRESSURE);
    for i in 0..entry_sig.0.len() as u32 {
        w.lget(i);
    }
    w.call(pg.fidx[&p.entry]);
    fns.push(mk(helpers::Fx {
        params: entry_sig.0.clone(),
        results: entry_sig.1.clone(),
        locals: vec![],
        body: w,
    }));
    let entry_wrapper = ib + (fns.len() as u32 - 1);
    let mut exports: Vec<(String, u8, u32)> = vec![
        ("entry".into(), 0, entry_wrapper),
        ("stop".into(), 3, rt::G_STOP),
        ("live_blocks".into(), 0, ib + rt::F_LIVE),
    ];
    if ui_on {
        let entry_ret = p.funcs[p.entry].ret.clone();
        let mut ex: Vec<(&str, helpers::Fx)> = vec![
            ("ui_call", ui::ui_call(&pg)),
            ("ui_clone", ui::ui_clone(&pg)),
            ("ui_str_alloc", ui::str_alloc(&pg)),
            ("ui_str_data", ui::str_data()),
        ];
        if let Some(r) = ui::ui_result(&pg, &entry_ret) {
            ex.push(("ui_result", r));
        }
        for (n, fx) in ex {
            fns.push(mk(fx));
            exports.push((n.into(), 0, ib + fns.len() as u32 - 1));
        }
        exports.push(("ui_drop".into(), 0, pg.f_drop()));
        if pg.has_host("fetch") {
            // host が応答の値を線形メモリへ作るための割り当て（ブロックの大きさ → 番地）。
            exports.push(("ui_alloc".into(), 0, ib + rt::F_ALLOC));
        }
    }
    if opts.boundary {
        for (n, fx) in [
            ("bd_str_alloc", ui::str_alloc(&pg)),
            ("bd_str_data", ui::str_data()),
        ] {
            fns.push(mk(fx));
            exports.push((n.into(), 0, ib + fns.len() as u32 - 1));
        }
        exports.push(("bd_alloc".into(), 0, ib + rt::F_ALLOC));
        exports.push(("bd_drop".into(), 0, pg.f_drop()));
        // 篩型の検査: `check` を呼んで腕番号（Some=0 が合格）を返す。停止は `stop` に残る。
        for (tname, fid) in check_fns.iter() {
            let params = fns[(pg.fidx[fid] - ib) as usize].params.clone();
            let n = params.len() as u32;
            let mut w = Asm::new();
            w.i32c(0).gset(rt::G_STOP);
            w.i32c(0).gset(rt::G_PRESSURE);
            for k in 0..n {
                w.lget(k);
            }
            w.call(pg.fidx[fid]).lset(n);
            w.gget(rt::G_STOP).if_(VOID).i32c(0).ret().end();
            w.lget(n).i32_load(0);
            fns.push(mk(helpers::Fx {
                params,
                results: vec![I32],
                locals: vec![I32],
                body: w,
            }));
            exports.push((check_exports[tname].0.clone(), 0, ib + fns.len() as u32 - 1));
        }
    }
    // 応答の篩型の検査（UI 出力。Issue #937）: `check` を呼んで戻り値 `Option<基底型>` のブロックを返す（host が腕を読み、ブロックを破棄する）。
    // 停止は `stop` に残り、戻り値は 0。
    if !opts.boundary && !pg.client.sites.is_empty() {
        for (tname, fid) in check_fns.iter() {
            let params = fns[(pg.fidx[fid] - ib) as usize].params.clone();
            let n = params.len() as u32;
            let mut w = Asm::new();
            w.i32c(0).gset(rt::G_STOP);
            w.i32c(0).gset(rt::G_PRESSURE);
            for k in 0..n {
                w.lget(k);
            }
            w.call(pg.fidx[fid]).lset(n);
            w.gget(rt::G_STOP).if_(VOID).i32c(0).ret().end();
            w.lget(n);
            fns.push(mk(helpers::Fx {
                params,
                results: vec![I32],
                locals: vec![I32],
                body: w,
            }));
            exports.push((check_exports[tname].0.clone(), 0, ib + fns.len() as u32 - 1));
        }
    }
    if opts.window {
        for (n, fx) in helpers::window(&pg) {
            fns.push(mk(fx));
            exports.push((n.into(), 0, ib + fns.len() as u32 - 1));
        }
    }

    // ---- バイナリ ----
    let mut sigs: Vec<(Vec<u8>, Vec<u8>)> = vec![];
    let sig_ix = |s: (Vec<u8>, Vec<u8>), sigs: &mut Vec<(Vec<u8>, Vec<u8>)>| -> u32 {
        match sigs.iter().position(|x| *x == s) {
            Some(i) => i as u32,
            None => {
                sigs.push(s);
                (sigs.len() - 1) as u32
            }
        }
    };
    let mut imp_sigs = vec![];
    if opts.trace_drops {
        imp_sigs.push(sig_ix((vec![I32], vec![]), &mut sigs));
        imp_sigs.push(sig_ix((vec![], vec![]), &mut sigs));
    }
    let host_sigs: Vec<(u32, &'static str)> = pg
        .hosts
        .iter()
        .map(|n| {
            let i = ui::IMPORTS.iter().find(|i| i.name == *n).unwrap();
            (
                sig_ix((i.params.to_vec(), i.results.to_vec()), &mut sigs),
                *n,
            )
        })
        .collect();
    let fn_sigs: Vec<u32> = fns
        .iter()
        .map(|f| sig_ix((f.params.clone(), f.results.clone()), &mut sigs))
        .collect();
    let mut out = b"\0asm\x01\0\0\0".to_vec();
    let mut b = vec![];
    uleb(&mut b, sigs.len() as u64);
    for (ps, rs) in &sigs {
        b.push(0x60);
        uleb(&mut b, ps.len() as u64);
        b.extend(ps);
        uleb(&mut b, rs.len() as u64);
        b.extend(rs);
    }
    section(&mut out, 1, &b);
    let mem_import = ui_on || opts.boundary;
    if opts.trace_drops || mem_import {
        let mut b = vec![];
        uleb(
            &mut b,
            (trace_n as usize + host_sigs.len() + usize::from(mem_import)) as u64,
        );
        if opts.trace_drops {
            for (n, s) in [("trace_byte", imp_sigs[0]), ("trace_end", imp_sigs[1])] {
                name(&mut b, "sigil_debug");
                name(&mut b, n);
                b.push(0);
                uleb(&mut b, s as u64);
            }
        }
        for (s, n) in &host_sigs {
            name(&mut b, ui::NS);
            name(&mut b, n);
            b.push(0);
            uleb(&mut b, *s as u64);
        }
        if mem_import {
            // メモリは host が作って渡す（export はしない）。
            name(&mut b, ui::NS);
            name(&mut b, "memory");
            b.push(2);
            b.push(1);
            uleb(&mut b, pages as u64);
            uleb(&mut b, 16384);
        }
        section(&mut out, 2, &b);
    }
    let mut b = vec![];
    uleb(&mut b, fn_sigs.len() as u64);
    for s in &fn_sigs {
        uleb(&mut b, *s as u64);
    }
    section(&mut out, 3, &b);
    // メモリ（export しない）。最大 16384 ページ。UI を使う生成物は host から import する（上の import 節）。
    if !mem_import {
        let mut b = vec![];
        uleb(&mut b, 1);
        b.push(1);
        uleb(&mut b, pages as u64);
        uleb(&mut b, 16384);
        section(&mut out, 5, &b);
    }
    // 大域。
    let mut b = vec![];
    uleb(&mut b, rt::N_GLOBALS as u64);
    let inits: [u32; 12] = [0, stack_hi, 0, stack_hi, 0, 0, 0, stack_lo, 0, 0, 0, 0];
    for v in inits {
        b.push(I32);
        b.push(1);
        b.push(0x41);
        sleb(&mut b, v as i64);
        b.push(0x0B);
    }
    section(&mut out, 6, &b);
    let mut b = vec![];
    uleb(&mut b, exports.len() as u64);
    for (n, k, i) in &exports {
        name(&mut b, n);
        b.push(*k);
        uleb(&mut b, *i as u64);
    }
    section(&mut out, 7, &b);
    let mut b = vec![];
    uleb(&mut b, fns.len() as u64);
    for f in &fns {
        uleb(&mut b, f.body.len() as u64);
        b.extend(&f.body);
    }
    section(&mut out, 10, &b);
    if !data.is_empty() {
        let mut b = vec![];
        uleb(&mut b, 1);
        b.push(0);
        b.push(0x41);
        sleb(&mut b, rt::DATA_START as i64);
        b.push(0x0B);
        uleb(&mut b, data.len() as u64);
        b.extend(&data);
        section(&mut out, 11, &b);
    }
    // メモリの大きさ（import するメモリを host が作るときの初期ページ数と上限）。
    if mem_import {
        let mut b = vec![];
        name(&mut b, "sigil.memory");
        b.extend(format!("{{\"initial\":{pages},\"maximum\":16384}}").as_bytes());
        section(&mut out, 0, &b);
    }
    // 入口の境界の型記述子（カスタムセクション）。
    if opts.boundary {
        let f = &p.funcs[p.entry];
        let params: Vec<Ty> = f.params.iter().map(|&l| f.locals[l].ty.clone()).collect();
        let ret_tid = if is_heap(&f.ret) {
            pg.tys.id(&f.ret) as i64
        } else {
            -1
        };
        let mut b = vec![];
        name(&mut b, "sigil.entry");
        let chk = ea.map(|ea| entry_check::Chk::new(ea, p, &check_exports));
        b.extend(client::boundary_json(p, &params, &f.ret, ret_tid, chk).as_bytes());
        section(&mut out, 0, &b);
    }
    // 通信の発行地点と型記述子（カスタムセクション）。
    if !pg.client.sites.is_empty() {
        let mut b = vec![];
        name(&mut b, "sigil.client");
        b.extend(pg.client.json().as_bytes());
        section(&mut out, 0, &b);
    }
    // 停止地点の表（カスタムセクション）。
    let mut b = vec![];
    name(&mut b, "sigil.stops");
    b.extend(stops_json(p, &order, &pg.exhaust, &pg.kind_stop).as_bytes());
    section(&mut out, 0, &b);
    Ok((out, host_names))
}

/// 通信（`client.fetch`／`client.fetch_auth`）の呼び出しが SIR にあるか。
fn uses_net_client(p: &Program) -> bool {
    p.funcs.iter().any(|f| {
        f.blocks.iter().any(|b| {
            matches!(&b.term, Term::Call { func: Callee::Builtin(bi), .. } if bi.is_net_client())
        })
    })
}

fn json_str(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

/// 入口から辿れる関数が参照する停止地点だけを、番号つきで JSON にする（番号は `Program::stop_sites` の添字。`exhaust` の
/// 地点は `p.stop_sites.len()` から続く資源枯渇の停止地点で、元の呼び出しの地点と同じ関数・行・`during` を持つ）。
fn stops_json(
    p: &Program,
    order: &[(FuncId, Option<FuncId>)],
    exhaust: &BTreeMap<StopId, StopId>,
    kind_stop: &[(StopId, StopKind, StopId)],
) -> String {
    let mut ids = BTreeSet::new();
    for &(f, _) in order {
        for b in &p.funcs[f].blocks {
            match &b.term {
                Term::Call { stop, .. }
                | Term::CheckedOp { stop, .. }
                | Term::Assert { stop, .. } => {
                    ids.insert(*stop);
                }
                _ => {}
            }
        }
    }
    let mut entries: Vec<(StopId, &StopSite, StopKind)> = vec![];
    for id in &ids {
        if let Some(site) = p.stop_sites.get(*id) {
            entries.push((*id, site, site.kind));
        }
    }
    for (orig, syn) in exhaust {
        if let Some(site) = p.stop_sites.get(*orig) {
            entries.push((*syn, site, StopKind::ResourceExhausted));
        }
    }
    for (orig, kind, syn) in kind_stop {
        if let Some(site) = p.stop_sites.get(*orig) {
            entries.push((*syn, site, *kind));
        }
    }
    let mut s = String::from("[");
    for (n, (id, site, kind)) in entries.iter().enumerate() {
        if n > 0 {
            s.push(',');
        }
        let kind = match kind {
            StopKind::RequiresViolated => "RequiresViolated",
            StopKind::EnsuresViolated => "EnsuresViolated",
            StopKind::StdRequiresViolated => "StdRequiresViolated",
            StopKind::Overflow => "Overflow",
            StopKind::DivisionByZero => "DivisionByZero",
            StopKind::StackExhausted => "StackExhausted",
            StopKind::ResourceExhausted => "ResourceExhausted",
        };
        let during = match &site.during {
            Some((f, c)) => format!(
                "[{},{}]",
                json_str(f),
                json_str(match c {
                    Clause::Requires => "Requires",
                    Clause::Ensures => "Ensures",
                })
            ),
            None => "null".into(),
        };
        s.push_str(&format!(
            "{{\"id\":{id},\"kind\":\"{kind}\",\"func\":{},\"line\":{},\"during\":{during}}}",
            json_str(&site.func),
            site.line
        ));
    }
    s.push(']');
    s
}
