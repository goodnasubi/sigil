//! SIR の検証器（ADR 0018 の決定 4、PR 1-4）。
//!
//! lowering の出力（`ir::Program`）を、実行せずに静的に確かめる。確かめるのは次の 3 つである。
//! 1. 型の一致: 代入先と右辺、呼び出しの引数と仮引数・戻り値、組・構造体・列挙型の腕の欄、
//!    条件の式（`Bool`）が、SIR の型の上で食い違っていない。番号（基本ブロック・局所・関数・型・停止の地点・欄）が範囲内にある。
//! 2. 移動した値を後で使っていない: 制御流れ図の上で、移動した場所（局所の全体、または欄の経路）を読んでいない。
//!    合流では「移動したかもしれない」を残す。
//! 3. 破棄が各経路でちょうど 1 回: 戻り（`Return`）と巻き戻しの終わり（`Resume`）で、破棄の対象の局所
//!    （戻り値の `_0` を除く）が生きたまま残っていない（破棄の落とし）。また、破棄済みかもしれない局所（合流の後を含む）をもう一度破棄していない
//!    （移動して空になった場所の `Drop` は、旗の規則で何もしないので数えない）。到達しない腕は `Term::Unreachable` で表し、何も検査しない。
//!
//! 解析は局所ごとの状態（未初期化・生きている・移動して空・破棄済み）の集合を、基本ブロックの入口で合流させる前向きの
//! データフローで行う。`cleanup` の辺は、停止しうる操作の引数を移動した後・結果を書く前の状態から出る。
//! 検査器が付けた式の型との照合は、この版では行わない（SIR は式の型を持たないので、SIR の局所と値の型の整合に置き換えた。
//! ADR の記録に明記）。

use crate::ir::*;
use std::collections::HashMap;

const UNINIT: u8 = 1;
const INIT: u8 = 2;
const MOVED: u8 = 4;
const DROPPED: u8 = 8;
/// 移動済みの値を破棄した（何もしない破棄）。`DROPPED`（実際に破棄した）とは区別する（#1015）。
const NOOP_DROPPED: u8 = 16;

#[derive(Clone, PartialEq, Eq, Default)]
struct State {
    /// 局所ごとの状態の集合（ビット）。
    local: Vec<u8>,
    /// 局所ごとの、移動した欄の経路（局所の全体が移動した場合は `local` の `MOVED` で持つ）。
    paths: Vec<Vec<Vec<Proj>>>,
}

impl State {
    fn join(&mut self, o: &State) -> bool {
        let mut ch = false;
        for (a, b) in self.local.iter_mut().zip(&o.local) {
            if *a | *b != *a {
                *a |= *b;
                ch = true;
            }
        }
        for (a, b) in self.paths.iter_mut().zip(&o.paths) {
            for p in b {
                if !a.contains(p) {
                    a.push(p.clone());
                    ch = true;
                }
            }
        }
        ch
    }
}

/// `verify_sealed` を呼んだ回数（試験が、各実行経路で共通の入口が呼ばれたかを検知するための数。ADR 0101 決定 5）。
/// 経路によっては別のスレッドで下ろす（評価器・対話実行）ので、プロセス全体の数にする。
static SEALED_CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// `verify_sealed` を呼んだ回数（プロセス全体）。
#[doc(hidden)]
pub fn sealed_check_count() -> usize {
    SEALED_CALLS.load(std::sync::atomic::Ordering::SeqCst)
}

/// 印のある構造体（`pub opaque struct`）の欄の読み取り・代入・構築が、定義モジュールで書かれた関数の中だけに現れることを、
/// 結んだ後の SIR で再検査する（ADR 0101 決定 5）。違反は利用者向けの診断ではなく、検査器の漏れの検出
/// （検証器の内部エラー）で、呼び出し側は処理を止める。本体のモジュールが不明（空）の関数、定義モジュールが不明（空）の型は
/// 対象にしない（手で作った SIR）。結んだ後の SIR を作る入口（`lower`）がすべての経路で呼ぶ。
pub fn verify_sealed(prog: &Program) -> Result<(), Vec<String>> {
    SEALED_CALLS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    if !prog.types.iter().any(|t| t.opaque) {
        return Ok(());
    }
    let mut errs = vec![];
    for (fi, f) in prog.funcs.iter().enumerate() {
        if f.module.is_empty() {
            continue;
        }
        let mut sc = Sealed {
            prog,
            f,
            tag: format!("fn #{fi} {}（モジュール {}）", f.name, f.module),
            errs: vec![],
        };
        sc.run();
        errs.extend(sc.errs);
    }
    if errs.is_empty() {
        Ok(())
    } else {
        Err(errs)
    }
}

struct Sealed<'a> {
    prog: &'a Program,
    f: &'a Func,
    tag: String,
    errs: Vec<String>,
}

impl Sealed<'_> {
    fn run(&mut self) {
        for b in &self.f.blocks {
            for s in &b.stmts {
                match s {
                    Stmt::Assign(d, r) => {
                        self.place(d, "代入");
                        self.rvalue(r);
                    }
                    // 破棄は欄の読み取り・代入・構築ではない。
                    Stmt::Drop(_) => {}
                }
            }
            match &b.term {
                Term::Branch(o, ..) | Term::Switch(o, ..) => self.operand(o),
                Term::Call {
                    func, args, dest, ..
                } => {
                    if let Callee::Indirect(o) = func {
                        self.operand(o);
                    }
                    args.iter().for_each(|o| self.operand(o));
                    self.place(dest, "代入");
                }
                Term::CheckedOp { a, b, dest, .. } => {
                    self.operand(a);
                    self.operand(b);
                    self.place(dest, "代入");
                }
                Term::Assert { cond, .. } => self.operand(cond),
                Term::Goto(_) | Term::Return | Term::Unreachable | Term::Resume => {}
            }
        }
    }

    fn operand(&mut self, o: &Operand) {
        if let Operand::Copy(p) | Operand::Move(p) = o {
            self.place(p, "読み取り");
        }
    }

    fn rvalue(&mut self, r: &Rvalue) {
        match r {
            Rvalue::Use(o)
            | Rvalue::Unary(_, o)
            | Rvalue::Clone(o, _)
            | Rvalue::Discriminant(o) => self.operand(o),
            Rvalue::Binary(_, a, b) => {
                self.operand(a);
                self.operand(b);
            }
            Rvalue::Aggregate(kind, ops) => {
                if let AggKind::Struct(id) = kind {
                    if let Some(t) = self.sealed(*id) {
                        let msg = format!(
                            "{}: 印のある構造体 {} を、定義モジュール {} の外で構築している",
                            self.tag, t.name, t.module
                        );
                        self.errs.push(msg);
                    }
                }
                ops.iter().for_each(|o| self.operand(o));
            }
            Rvalue::Ref(p) | Rvalue::RefMut(p) => self.place(p, "借用"),
            Rvalue::MakeClosure(_, ops) => ops.iter().for_each(|o| self.operand(o)),
            Rvalue::GlobalRef(_) => {}
        }
    }

    /// 型 `id` が印のある構造体で、いまの関数のモジュールが定義モジュールでなければ、その型。
    fn sealed(&self, id: TypeId) -> Option<&TypeDef> {
        let t = self.prog.types.get(id)?;
        (t.opaque && !t.module.is_empty() && t.module != self.f.module).then_some(t)
    }

    /// 場所の連なりをたどり、印のある構造体の欄に触れていれば誤りにする。
    fn place(&mut self, p: &Place, what: &str) {
        let Some(l) = self.f.locals.get(p.base) else {
            return;
        };
        enum Cur {
            Ty(Ty),
            Variant(TypeId, usize),
        }
        let mut cur = Cur::Ty(l.ty.clone());
        for pr in &p.proj {
            // 参照の指す先の欄は、`Deref` を省いても読める（`place_ty` と同じ）。
            // 二重参照（`&&T`・`&mut &T`）も、検査器の `peel` と同じく何段でも外す。
            while let (Cur::Ty(Ty::Ref(i) | Ty::MutRef(i)), Proj::Field(_) | Proj::Downcast(_)) =
                (&cur, pr)
            {
                cur = Cur::Ty((**i).clone());
            }
            let next = match (cur, pr) {
                (
                    Cur::Ty(Ty::Ref(i) | Ty::MutRef(i) | Ty::Shared(i) | Ty::Cell(i)),
                    Proj::Deref,
                ) => Some(Cur::Ty(*i)),
                (Cur::Ty(Ty::Tuple(ts)), Proj::Field(i)) => ts.get(*i).cloned().map(Cur::Ty),
                (Cur::Ty(Ty::List(i)), Proj::Field(_)) => Some(Cur::Ty(*i)),
                (Cur::Ty(Ty::Adt(id)), Proj::Field(i)) => {
                    let Some(def) = self.prog.types.get(id) else {
                        return;
                    };
                    if let Some(t) = self.sealed(id) {
                        let field = match &def.kind {
                            TypeKind::Struct { fields } => {
                                fields.get(*i).map_or("?".to_string(), |f| f.0.clone())
                            }
                            TypeKind::Enum { .. } => "?".to_string(),
                        };
                        let msg = format!(
                            "{}: 印のある構造体 {} の欄 {field} を、定義モジュール {} の外で{what}している",
                            self.tag, t.name, t.module
                        );
                        self.errs.push(msg);
                        return;
                    }
                    match &def.kind {
                        TypeKind::Struct { fields } => fields.get(*i).map(|f| Cur::Ty(f.1.clone())),
                        TypeKind::Enum { .. } => None,
                    }
                }
                (Cur::Ty(Ty::Adt(id)), Proj::Downcast(v)) => Some(Cur::Variant(id, *v)),
                (Cur::Variant(id, v), Proj::Field(i)) => {
                    match self.prog.types.get(id).map(|d| &d.kind) {
                        Some(TypeKind::Enum { variants }) => variants
                            .get(v)
                            .and_then(|vd| vd.fields.get(*i))
                            .cloned()
                            .map(Cur::Ty),
                        _ => None,
                    }
                }
                _ => None,
            };
            match next {
                Some(n) => cur = n,
                None => return,
            }
        }
    }
}

/// 検証して、見つけた誤りの一覧を返す（空なら正しい）。
pub fn verify(prog: &Program) -> Result<(), Vec<String>> {
    let mut errs = vec![];
    if let Err(e) = verify_sealed(prog) {
        errs.extend(e);
    }
    if prog.entry >= prog.funcs.len() {
        errs.push(format!("入口の関数の番号 {} が範囲外", prog.entry));
    }
    // `Ty::Ui` の形: Node・Attr は型引数（イベントの型 `E`）を 1 つ、ほかは持たない（ADR 0040 補足）。
    fn ui_shape(t: &Ty) -> Option<String> {
        match t {
            Ty::Ui(k, args) => {
                let want = usize::from(matches!(k, UiKind::Node | UiKind::Attr));
                if args.len() != want {
                    return Some(format!(
                        "型 Ui({k:?}) の型引数は {want} 個だが {} 個ある",
                        args.len()
                    ));
                }
                args.iter().find_map(ui_shape)
            }
            Ty::List(i) | Ty::Ref(i) | Ty::MutRef(i) | Ty::Shared(i) | Ty::Cell(i) => ui_shape(i),
            Ty::Tuple(ts) => ts.iter().find_map(ui_shape),
            Ty::FnRef(ps, r) => ps.iter().find_map(ui_shape).or_else(|| ui_shape(r)),
            _ => None,
        }
    }
    for g in &prog.globals {
        if let Some(m) = ui_shape(&g.ty) {
            errs.push(format!("global {}: {m}", g.name));
        }
    }
    for t in &prog.types {
        let tys: Vec<&Ty> = match &t.kind {
            TypeKind::Struct { fields } => fields.iter().map(|(_, t)| t).collect(),
            TypeKind::Enum { variants } => variants.iter().flat_map(|v| &v.fields).collect(),
        };
        if let Some(m) = tys.into_iter().find_map(ui_shape) {
            errs.push(format!("型 {}: {m}", t.name));
        }
    }
    for f in &prog.funcs {
        if let Some(m) = ui_shape(&f.ret).or_else(|| f.locals.iter().find_map(|l| ui_shape(&l.ty)))
        {
            errs.push(format!("fn {}: {m}", f.name));
        }
    }
    for (gi, g) in prog.globals.iter().enumerate() {
        if !global_ty_ok(prog, &g.ty) {
            errs.push(format!(
                "global #{gi} {}: 型 {:?} は Copyable でない（Int・Bool・Addr とそれだけからなる構造体・組に限る）",
                g.name, g.ty
            ));
        } else if !global_init_ok(prog, &g.ty, &g.init) {
            errs.push(format!(
                "global #{gi} {}: 初期値 {:?} が型 {:?} に合わない",
                g.name, g.init, g.ty
            ));
        }
    }
    for (fi, f) in prog.funcs.iter().enumerate() {
        let mut v = Fn {
            prog,
            f,
            tag: format!("fn #{fi} {}", f.name),
            errs: vec![],
        };
        v.run();
        errs.extend(v.errs);
    }
    if errs.is_empty() {
        Ok(())
    } else {
        Err(errs)
    }
}

/// 大域の型として許される型か（ADR 0025 補足 A-1: `Copyable` のみ）。
fn global_ty_ok(prog: &Program, t: &Ty) -> bool {
    match t {
        Ty::Int | Ty::Bool | Ty::Addr => true,
        Ty::Tuple(ts) => ts.iter().all(|t| global_ty_ok(prog, t)),
        Ty::Adt(id) => match prog.types.get(*id).map(|d| &d.kind) {
            Some(TypeKind::Struct { fields }) => fields.iter().all(|(_, t)| global_ty_ok(prog, t)),
            _ => false,
        },
        _ => false,
    }
}

/// 定数の初期値が型の形に一致するか。
fn global_init_ok(prog: &Program, t: &Ty, i: &GlobalInit) -> bool {
    match (t, i) {
        (Ty::Int, GlobalInit::Int(_)) | (Ty::Bool, GlobalInit::Bool(_)) => true,
        (Ty::Addr, GlobalInit::AddrNull) => true,
        (Ty::Tuple(ts), GlobalInit::Tuple(is)) => {
            ts.len() == is.len() && ts.iter().zip(is).all(|(t, i)| global_init_ok(prog, t, i))
        }
        (Ty::Adt(id), GlobalInit::Struct(is)) => match prog.types.get(*id).map(|d| &d.kind) {
            Some(TypeKind::Struct { fields }) => {
                fields.len() == is.len()
                    && fields
                        .iter()
                        .zip(is)
                        .all(|((_, t), i)| global_init_ok(prog, t, i))
            }
            _ => false,
        },
        _ => false,
    }
}

/// ソースを SIR にして検証する。SIR にできないときは誤りとして返す（呼び出し側は、SIR にできるソースだけを渡す）。
pub fn verify_sources(srcs: &[&str], func: &str) -> Result<(), Vec<String>> {
    match crate::ir_eval::lower_sources(srcs, func) {
        Ok(p) => verify(&p),
        Err(e) => Err(vec![format!("SIR にできない: {e}")]),
    }
}

struct Fn<'a> {
    prog: &'a Program,
    f: &'a Func,
    tag: String,
    errs: Vec<String>,
}

/// 場所をたどる途中の型。
enum Cur {
    Ty(Ty),
    Variant(TypeId, usize),
}

impl<'a> Fn<'a> {
    fn err(&mut self, bb: usize, msg: String) {
        self.errs.push(format!("{} bb{bb}: {msg}", self.tag));
    }

    // ---- 型 ----

    fn place_ty(&self, p: &Place) -> Option<Ty> {
        let mut cur = Cur::Ty(self.f.locals.get(p.base)?.ty.clone());
        for pr in &p.proj {
            // 参照の指す先の欄は、`Deref` を省いても読める。
            // 二重参照（`&&T`・`&mut &T`）も、検査器の `peel` と同じく何段でも外す。
            while let (Cur::Ty(Ty::Ref(t) | Ty::MutRef(t)), Proj::Field(_) | Proj::Downcast(_)) =
                (&cur, pr)
            {
                cur = Cur::Ty((**t).clone());
            }
            cur = match (cur, pr) {
                (
                    Cur::Ty(Ty::Ref(t) | Ty::MutRef(t) | Ty::Shared(t) | Ty::Cell(t)),
                    Proj::Deref,
                ) => Cur::Ty(*t),
                (Cur::Ty(Ty::Tuple(ts)), Proj::Field(i)) => Cur::Ty(ts.get(*i)?.clone()),
                (Cur::Ty(Ty::List(t)), Proj::Field(_)) => Cur::Ty(*t),
                (Cur::Ty(Ty::Adt(id)), Proj::Field(i)) => match &self.prog.types.get(id)?.kind {
                    TypeKind::Struct { fields } => Cur::Ty(fields.get(*i)?.1.clone()),
                    TypeKind::Enum { .. } => return None,
                },
                (Cur::Ty(Ty::Adt(id)), Proj::Downcast(v)) => Cur::Variant(id, *v),
                (Cur::Variant(id, v), Proj::Field(i)) => match &self.prog.types.get(id)?.kind {
                    TypeKind::Enum { variants } => {
                        Cur::Ty(variants.get(v)?.fields.get(*i)?.clone())
                    }
                    TypeKind::Struct { .. } => return None,
                },
                _ => return None,
            };
        }
        match cur {
            Cur::Ty(t) => Some(t),
            Cur::Variant(..) => None,
        }
    }

    fn const_ty(&self, c: &Const) -> Option<Ty> {
        Some(match c {
            Const::Unit => Ty::Unit,
            Const::Int(_) => Ty::Int,
            Const::Float(_) => Ty::Float,
            Const::Bool(_) => Ty::Bool,
            Const::Str(_) => Ty::Str,
            Const::Fn(_) => return None,
        })
    }

    fn op_ty(&self, o: &Operand) -> Option<Ty> {
        match o {
            Operand::Copy(p) | Operand::Move(p) => self.place_ty(p),
            Operand::Const(c) => self.const_ty(c),
        }
    }

    fn rv_ty(&self, r: &Rvalue) -> Option<Ty> {
        Some(match r {
            Rvalue::Use(o) => self.op_ty(o)?,
            Rvalue::Unary(UnOp::Not, _) => Ty::Bool,
            Rvalue::Unary(UnOp::NegFloat, _) => Ty::Float,
            Rvalue::Unary(UnOp::BitNot, _) => Ty::Int,
            Rvalue::Binary(op, a, _) => match op {
                BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => Ty::Bool,
                _ => self.op_ty(a)?,
            },
            Rvalue::Aggregate(AggKind::Tuple, ops) => Ty::Tuple(
                ops.iter()
                    .map(|o| self.op_ty(o))
                    .collect::<Option<Vec<_>>>()?,
            ),
            Rvalue::Aggregate(AggKind::Struct(t) | AggKind::Variant(t, _), _) => Ty::Adt(*t),
            Rvalue::Ref(p) => Ty::Ref(Box::new(self.place_ty(p)?)),
            Rvalue::RefMut(p) => Ty::MutRef(Box::new(self.place_ty(p)?)),
            Rvalue::Clone(_, t) => t.clone(),
            Rvalue::Discriminant(_) => Ty::Int,
            Rvalue::MakeClosure(..) => return None,
            Rvalue::GlobalRef(g) => {
                let g = self.prog.globals.get(*g)?;
                if g.mutable {
                    Ty::MutRef(Box::new(g.ty.clone()))
                } else {
                    Ty::Ref(Box::new(g.ty.clone()))
                }
            }
        })
    }

    fn expect(&mut self, bb: usize, what: &str, want: Option<Ty>, got: Option<Ty>) {
        // 参照は読むときに指す先として扱われるので、先頭の参照の層は区別しない。
        fn bare(t: Ty) -> Ty {
            match t {
                Ty::Ref(x) | Ty::MutRef(x) => bare(*x),
                t => t,
            }
        }
        if let (Some(w), Some(g)) = (want, got) {
            let (w, g) = (bare(w), bare(g));
            if w != g {
                self.err(bb, format!("{what}の型が合わない: 期待 {w:?}、実際 {g:?}"));
            }
        }
    }

    // ---- 番号の範囲 ----

    fn check_place(&mut self, bb: usize, p: &Place) -> bool {
        if p.base >= self.f.locals.len() {
            self.err(bb, format!("局所の番号 {} が範囲外", p.base));
            return false;
        }
        true
    }

    fn check_block(&mut self, bb: usize, t: BlockId) {
        if t >= self.f.blocks.len() {
            self.err(bb, format!("基本ブロックの番号 {t} が範囲外"));
        }
    }

    // ---- 型の検査 ----

    fn check_types(&mut self, bb: usize, b: &Block) {
        for s in &b.stmts {
            match s {
                Stmt::Assign(d, r) => {
                    if !self.check_place(bb, d) {
                        continue;
                    }
                    self.operands_in_range(bb, &rv_ops(r));
                    let (dt, rt) = (self.place_ty(d), self.rv_ty(r));
                    self.expect(bb, "代入", dt, rt);
                    self.check_agg(bb, r);
                    if let Rvalue::Clone(o, ty) = r {
                        self.expect(bb, "複製の元", Some(ty.clone()), self.op_ty(o));
                    }
                    if let Rvalue::GlobalRef(g) = r {
                        if *g >= self.prog.globals.len() {
                            self.err(bb, format!("大域の番号 {g} が範囲外"));
                        }
                    }
                    if let Rvalue::MakeClosure(fid, _) = r {
                        if *fid >= self.prog.funcs.len() {
                            self.err(bb, format!("関数の番号 {fid} が範囲外"));
                        }
                    }
                }
                Stmt::Drop(p) => {
                    self.check_place(bb, p);
                }
            }
        }
        match &b.term {
            Term::Goto(t) => self.check_block(bb, *t),
            Term::Branch(c, a, e) => {
                self.operands_in_range(bb, &[c]);
                self.expect(bb, "分岐の条件", Some(Ty::Bool), self.op_ty(c));
                self.check_block(bb, *a);
                self.check_block(bb, *e);
            }
            Term::Switch(c, arms, d) => {
                self.operands_in_range(bb, &[c]);
                for (_, t) in arms {
                    self.check_block(bb, *t);
                }
                self.check_block(bb, *d);
            }
            Term::Call {
                func,
                args,
                dest,
                next,
                cleanup,
                stop,
            } => {
                let refs: Vec<&Operand> = args.iter().collect();
                self.operands_in_range(bb, &refs);
                self.check_place(bb, dest);
                self.check_block(bb, *next);
                self.check_block(bb, *cleanup);
                if *stop >= self.prog.stop_sites.len() {
                    self.err(bb, format!("停止の地点 {stop} が範囲外"));
                }
                match func {
                    Callee::Func(fid) => match self.prog.funcs.get(*fid) {
                        None => self.err(bb, format!("関数の番号 {fid} が範囲外")),
                        Some(g) => {
                            if g.params.len() != args.len() {
                                self.err(
                                    bb,
                                    format!(
                                        "{} の引数の数が合わない: 期待 {}、実際 {}",
                                        g.name,
                                        g.params.len(),
                                        args.len()
                                    ),
                                );
                            } else {
                                for (a, pl) in args.iter().zip(&g.params) {
                                    let want = g.locals.get(*pl).map(|l| l.ty.clone());
                                    self.expect(
                                        bb,
                                        &format!("{} の引数", g.name),
                                        want,
                                        self.op_ty(a),
                                    );
                                }
                            }
                            self.expect(
                                bb,
                                &format!("{} の戻り値", g.name),
                                Some(g.ret.clone()),
                                self.place_ty(dest),
                            );
                        }
                    },
                    Callee::Indirect(o) => self.operands_in_range(bb, &[o]),
                    Callee::Builtin(Builtin::EnvArgs) => {
                        if !args.is_empty() {
                            self.err(bb, "env.args は引数を取らない".into());
                        }
                        self.expect(
                            bb,
                            "env.args の戻り値",
                            Some(Ty::List(Box::new(Ty::Str))),
                            self.place_ty(dest),
                        );
                    }
                    Callee::Builtin(Builtin::ProcessExit) => {
                        if let [code] = args.as_slice() {
                            self.expect(bb, "process.exit の引数", Some(Ty::Int), self.op_ty(code));
                        } else {
                            self.err(bb, "process.exit は終了コードを一つ取る".into());
                        }
                        self.expect(
                            bb,
                            "process.exit の宣言上の戻り値",
                            Some(Ty::Unit),
                            self.place_ty(dest),
                        );
                    }
                    Callee::Builtin(_) => {}
                }
            }
            Term::CheckedOp {
                a,
                b: bo,
                dest,
                next,
                stop,
                cleanup,
                ..
            } => {
                self.operands_in_range(bb, &[a, bo]);
                self.check_place(bb, dest);
                self.check_block(bb, *next);
                self.check_block(bb, *cleanup);
                if *stop >= self.prog.stop_sites.len() {
                    self.err(bb, format!("停止の地点 {stop} が範囲外"));
                }
                self.expect(bb, "演算の左辺", Some(Ty::Int), self.op_ty(a));
                self.expect(bb, "演算の右辺", Some(Ty::Int), self.op_ty(bo));
                self.expect(bb, "演算の結果", Some(Ty::Int), self.place_ty(dest));
            }
            Term::Assert {
                cond,
                stop,
                next,
                cleanup,
            } => {
                self.operands_in_range(bb, &[cond]);
                self.check_block(bb, *next);
                self.check_block(bb, *cleanup);
                if *stop >= self.prog.stop_sites.len() {
                    self.err(bb, format!("停止の地点 {stop} が範囲外"));
                }
                self.expect(bb, "表明の条件", Some(Ty::Bool), self.op_ty(cond));
            }
            Term::Return | Term::Resume | Term::Unreachable => {}
        }
    }

    fn operands_in_range(&mut self, bb: usize, ops: &[&Operand]) {
        for o in ops {
            match o {
                Operand::Copy(p) | Operand::Move(p) => {
                    self.check_place(bb, p);
                }
                Operand::Const(Const::Str(s)) if *s >= self.prog.strings.len() => {
                    self.err(bb, format!("文字列の番号 {s} が範囲外"));
                }
                Operand::Const(Const::Fn(f)) if *f >= self.prog.funcs.len() => {
                    self.err(bb, format!("関数の番号 {f} が範囲外"));
                }
                _ => {}
            }
        }
    }

    /// 構造体・列挙型の腕の欄の数と型。
    fn check_agg(&mut self, bb: usize, r: &Rvalue) {
        let Rvalue::Aggregate(k, ops) = r else { return };
        let (tid, fields): (TypeId, Vec<Ty>) = match k {
            AggKind::Tuple => return,
            AggKind::Struct(t) => match self.prog.types.get(*t).map(|d| &d.kind) {
                Some(TypeKind::Struct { fields }) => {
                    (*t, fields.iter().map(|f| f.1.clone()).collect())
                }
                _ => {
                    self.err(bb, format!("型 {t} は構造体でない"));
                    return;
                }
            },
            AggKind::Variant(t, v) => match self.prog.types.get(*t).map(|d| &d.kind) {
                Some(TypeKind::Enum { variants }) if *v < variants.len() => {
                    (*t, variants[*v].fields.clone())
                }
                _ => {
                    self.err(bb, format!("型 {t} に腕 {v} がない"));
                    return;
                }
            },
        };
        if fields.len() != ops.len() {
            self.err(
                bb,
                format!(
                    "型 {tid} の欄の数が合わない: 期待 {}、実際 {}",
                    fields.len(),
                    ops.len()
                ),
            );
            return;
        }
        for (i, (w, o)) in fields.iter().zip(ops).enumerate() {
            self.expect(
                bb,
                &format!("型 {tid} の欄 {i}"),
                Some(w.clone()),
                self.op_ty(o),
            );
        }
    }

    // ---- 移動と破棄のデータフロー ----

    fn read(&mut self, bb: usize, st: &State, p: &Place) {
        if p.base >= st.local.len() {
            return;
        }
        let s = st.local[p.base];
        if s & (MOVED | DROPPED | NOOP_DROPPED) != 0 {
            self.err(bb, format!("移動または破棄した値 {p} を使っている"));
            return;
        }
        for q in &st.paths[p.base] {
            if q.starts_with(&p.proj) || p.proj.starts_with(q) {
                self.err(bb, format!("移動した欄 {p} を使っている"));
                return;
            }
        }
    }

    fn mv(&mut self, bb: usize, st: &mut State, o: &Operand) {
        match o {
            Operand::Copy(p) => self.read(bb, st, p),
            Operand::Move(p) => {
                self.read(bb, st, p);
                if p.base >= st.local.len() {
                    return;
                }
                if p.proj.is_empty() {
                    st.local[p.base] = MOVED;
                } else if !p.proj.contains(&Proj::Deref) && !st.paths[p.base].contains(&p.proj) {
                    st.paths[p.base].push(p.proj.clone());
                }
            }
            Operand::Const(_) => {}
        }
    }

    fn write(&mut self, st: &mut State, d: &Place) {
        if d.base >= st.local.len() {
            return;
        }
        if d.proj.is_empty() {
            st.local[d.base] = INIT;
            st.paths[d.base].clear();
        } else {
            st.paths[d.base].retain(|q| !q.starts_with(&d.proj));
        }
    }

    fn stmt(&mut self, bb: usize, st: &mut State, s: &Stmt) {
        match s {
            Stmt::Assign(d, r) => {
                for o in rv_ops(r) {
                    self.mv(bb, st, o);
                }
                match r {
                    Rvalue::Ref(p) | Rvalue::RefMut(p) => self.read(bb, st, p),
                    _ => {}
                }
                self.write(st, d);
            }
            Stmt::Drop(p) => {
                if p.base >= st.local.len() {
                    return;
                }
                if p.proj.is_empty() {
                    // 移動済み（`MOVED` だけ）の破棄は何もしない。実際に破棄した可能性がある（`DROPPED` を含む）ものは、合流の後でも誤り。
                    // 何もしない破棄（`NOOP_DROPPED`）の直後の破棄も誤りだが、合流で「まだ作っていない（`UNINIT`）」の可能性が残る
                    // 場合は許す。ループで「値を作る → 移動 → 後始末の破棄」を繰り返すと、次の周回の先頭で、まだ作っていないその局所の
                    // 後始末の破棄（呼び出しの失敗時の経路）に来るため（#1015）。
                    let cur = st.local[p.base];
                    if cur & DROPPED != 0 || (cur & NOOP_DROPPED != 0 && cur & UNINIT == 0) {
                        self.err(
                            bb,
                            format!("すでに破棄したかもしれない {p} をもう一度破棄している"),
                        );
                    }
                    st.local[p.base] = if cur == MOVED || cur == NOOP_DROPPED {
                        NOOP_DROPPED
                    } else {
                        DROPPED
                    };
                    st.paths[p.base].clear();
                } else if !st.paths[p.base].contains(&p.proj) {
                    st.paths[p.base].push(p.proj.clone());
                }
            }
        }
    }

    fn leaks(&mut self, bb: usize, st: &State, what: &str) {
        for (i, l) in self.f.locals.iter().enumerate() {
            if i == 0 {
                continue;
            }
            if crate::lower::needs_drop(&l.ty) && st.local[i] & INIT != 0 {
                self.err(
                    bb,
                    format!("{what}で局所 _{i} ({}) が破棄されていない", l.name),
                );
            }
        }
    }

    fn run(&mut self) {
        let n = self.f.blocks.len();
        if n == 0 {
            self.errs.push(format!("{}: 基本ブロックがない", self.tag));
            return;
        }
        for (bb, b) in self.f.blocks.iter().enumerate() {
            self.check_types(bb, b);
            // `Unreachable` は `Branch`・`Switch` の腕としてだけ指される。
            if !matches!(b.term, Term::Branch(..) | Term::Switch(..)) {
                for t in b.term.succs() {
                    if self
                        .f
                        .blocks
                        .get(t)
                        .is_some_and(|x| x.term == Term::Unreachable)
                    {
                        self.err(
                            bb,
                            format!("到達しない基本ブロック bb{t} へ分岐以外の辺で続いている"),
                        );
                    }
                }
            }
        }
        if !self.errs.is_empty() {
            return;
        }
        let nl = self.f.locals.len();
        let mut init = State {
            local: vec![UNINIT; nl],
            paths: vec![vec![]; nl],
        };
        for p in &self.f.params {
            if *p < nl {
                init.local[*p] = INIT;
            }
        }
        let mut ins: HashMap<usize, State> = HashMap::new();
        ins.insert(0, init);
        let mut work = vec![0usize];
        // 誤りは最後の（不動点の）状態で一度だけ出す。
        while let Some(bb) = work.pop() {
            let mut st = ins[&bb].clone();
            let saved = std::mem::take(&mut self.errs);
            let succ = self.block(bb, &mut st, false);
            self.errs = saved;
            for (t, s) in succ {
                match ins.get_mut(&t) {
                    Some(old) => {
                        if old.join(&s) {
                            work.push(t);
                        }
                    }
                    None => {
                        ins.insert(t, s);
                        work.push(t);
                    }
                }
            }
        }
        let mut order: Vec<usize> = ins.keys().copied().collect();
        order.sort();
        for bb in order {
            let mut st = ins[&bb].clone();
            self.block(bb, &mut st, true);
        }
    }

    /// 基本ブロックを実行して、後続の（ブロック, 状態）を返す。`report` が偽なら誤りは捨てる（呼び出し側で）。
    fn block(&mut self, bb: usize, st: &mut State, _report: bool) -> Vec<(usize, State)> {
        let b = &self.f.blocks[bb];
        for s in &b.stmts {
            self.stmt(bb, st, s);
        }
        let mut out = vec![];
        match &b.term {
            Term::Goto(t) => out.push((*t, st.clone())),
            Term::Branch(c, a, e) => {
                self.mv(bb, st, c);
                for t in [a, e] {
                    out.push((*t, st.clone()));
                }
            }
            Term::Switch(c, arms, d) => {
                self.mv(bb, st, c);
                for (_, t) in arms {
                    out.push((*t, st.clone()));
                }
                out.push((*d, st.clone()));
            }
            Term::Call {
                func,
                args,
                dest,
                next,
                cleanup,
                ..
            } => {
                if let Callee::Indirect(o) = func {
                    self.mv(bb, st, o);
                }
                for a in args {
                    self.mv(bb, st, a);
                }
                // 明示終了の呼び出しは戻らず、異常停止の巻き戻しにも進まない。
                if !matches!(func, Callee::Builtin(Builtin::ProcessExit)) {
                    out.push((*cleanup, st.clone()));
                    self.write(st, dest);
                    out.push((*next, st.clone()));
                }
            }
            Term::CheckedOp {
                a,
                b: bo,
                dest,
                next,
                cleanup,
                ..
            } => {
                self.mv(bb, st, a);
                self.mv(bb, st, bo);
                out.push((*cleanup, st.clone()));
                self.write(st, dest);
                out.push((*next, st.clone()));
            }
            Term::Assert {
                cond,
                next,
                cleanup,
                ..
            } => {
                self.mv(bb, st, cond);
                out.push((*cleanup, st.clone()));
                out.push((*next, st.clone()));
            }
            Term::Return => {
                self.leaks(bb, st, "戻り");
                if self.f.ret != Ty::Unit && st.local[0] & INIT == 0 {
                    self.err(bb, "戻り値 _0 が書かれていない".to_string());
                }
            }
            Term::Resume => self.leaks(bb, st, "巻き戻しの終わり"),
            // 来ない基本ブロック。何も検査しない（ここへの辺は、戻りへの辺と違って漏れを隠さない）。
            Term::Unreachable => {}
        }
        out
    }
}

fn rv_ops(r: &Rvalue) -> Vec<&Operand> {
    match r {
        Rvalue::Use(o) | Rvalue::Unary(_, o) | Rvalue::Clone(o, _) | Rvalue::Discriminant(o) => {
            vec![o]
        }
        Rvalue::Binary(_, a, b) => vec![a, b],
        Rvalue::Aggregate(_, ops) | Rvalue::MakeClosure(_, ops) => ops.iter().collect(),
        Rvalue::Ref(_) | Rvalue::RefMut(_) | Rvalue::GlobalRef(_) => vec![],
    }
}
