//! 関数本体の生成（SIR の基本ブロック → Wasm）。構造は `loop { block×n { br_table(pc) } 本体… }`。
//!
//! 所有値の規則（ADR 0042 決定 4）: `Move` は読んで元を空（0）にし、`Drop` は空の値には何もしない。
//! 上書きは古い値を破棄してから書く。停止（検査算術・表明・組み込みの失敗）は大域 `stop` に最初の 1 つだけ書き、
//! `cleanup` へ進む。呼び出しの直後は `stop` を見て自分の `cleanup` へ進む。

use super::asm::*;
use super::helpers::slot_cmp;
use super::rt::*;
use super::types::*;
use super::Prog;
use crate::exec::StopKind;
use crate::ir::*;

const NONE: u32 = u32::MAX;

#[derive(Clone, Copy)]
enum Loc {
    /// `Unit`（値を持たない）。
    No,
    W(u32),
    Frame(u32),
}

enum Where {
    Local(u32),
    Frame(u32),
    /// slot の番地が積んである。
    Mem,
    /// 値（ブロックの番地）が積んである（`Downcast` で終わる場所）。
    Val,
}

/// 借用の型（`&T`・`&mut T`）か。
fn is_borrow_ty(t: &Ty) -> bool {
    matches!(t, Ty::Ref(_) | Ty::MutRef(_))
}

/// 場所の型（コードは出さない）。
pub fn place_ty_of(p: &Program, f: &Func, pl: &Place) -> Ty {
    let mut ty = f.locals[pl.base].ty.clone();
    let mut arm: Option<usize> = None;
    for pr in &pl.proj {
        match pr {
            Proj::Deref => {
                ty = match &ty {
                    Ty::Ref(i) | Ty::MutRef(i) => (**i).clone(),
                    t => t.clone(),
                };
                arm = None;
            }
            Proj::Downcast(v) => {
                while let Ty::Ref(i) | Ty::MutRef(i) = ty.clone() {
                    ty = *i;
                }
                arm = Some(*v)
            }
            Proj::Field(i) => {
                while let Ty::Ref(i) | Ty::MutRef(i) = ty.clone() {
                    ty = *i;
                }
                ty = match &ty {
                    Ty::List(t) => (**t).clone(),
                    t => field_tys(p, t, arm).get(*i).cloned().unwrap_or(Ty::Unit),
                };
                arm = None;
            }
        }
    }
    ty
}

/// 被演算子の型。
pub fn operand_ty(p: &Program, f: &Func, o: &Operand) -> Ty {
    match o {
        Operand::Copy(pl) | Operand::Move(pl) => place_ty_of(p, f, pl),
        Operand::Const(Const::Int(_)) => Ty::Int,
        Operand::Const(Const::Float(_)) => Ty::Float,
        Operand::Const(Const::Bool(_)) => Ty::Bool,
        Operand::Const(Const::Unit) => Ty::Unit,
        Operand::Const(Const::Str(_)) => Ty::Str,
        Operand::Const(Const::Fn(g)) => {
            let g = &p.funcs[*g];
            Ty::FnRef(
                g.params.iter().map(|&l| g.locals[l].ty.clone()).collect(),
                Box::new(g.ret.clone()),
            )
        }
    }
}

pub struct FnOut {
    pub params: Vec<u8>,
    pub results: Vec<u8>,
    pub body: Vec<u8>,
}

pub struct FnGen<'a> {
    pg: &'a Prog<'a>,
    f: &'a Func,
    name: String,
    loc: Vec<Loc>,
    fp: u32,
    u0: u32,
    u1: u32,
    u2: u32,
    u3: u32,
    u4: u32,
    u5: u32,
    u6: u32,
    /// `List.map` の作業用（一覧・関数値・結果の列・添字・失敗の旗）。
    m0: u32,
    m1: u32,
    m2: u32,
    m3: u32,
    m4: u32,
    /// `List.max_by`／`min_by` の鍵の置き場（16 バイト: 最良の鍵、今の鍵）。
    m5: u32,
    frame: u32,
    t0: u32,
    t1: u32,
    t2: u32,
    pc: u32,
    sa: u32,
    a0: u32,
    a1: u32,
    sv32: u32,
    sv64: u32,
    svf: u32,
    code: Asm,
    depth: u32,
    bb: usize,
    pub errs: Vec<String>,
}

fn zero(a: &mut Asm, t: &Ty) {
    match vt(t) {
        Some(I64) => {
            a.i64c(0);
        }
        Some(F64) => {
            a.f64c(0.0);
        }
        Some(_) => {
            a.i32c(0);
        }
        None => {}
    }
}

impl<'a> FnGen<'a> {
    pub fn new(pg: &'a Prog<'a>, fid: FuncId, who: String) -> FnGen<'a> {
        let f = &pg.p.funcs[fid];
        FnGen {
            pg,
            f,
            name: who,
            loc: vec![],
            fp: NONE,
            u0: 0,
            u1: 0,
            u2: 0,
            u3: 0,
            u4: 0,
            u5: 0,
            u6: 0,
            m0: 0,
            m1: 0,
            m2: 0,
            m3: 0,
            m4: 0,
            m5: 0,
            frame: 0,
            t0: 0,
            t1: 0,
            t2: 0,
            pc: 0,
            sa: 0,
            a0: 0,
            a1: 0,
            sv32: 0,
            sv64: 0,
            svf: 0,
            code: Asm::new(),
            depth: 0,
            bb: 0,
            errs: vec![],
        }
    }

    fn bad(&mut self, what: String) {
        let at = format!("基本ブロック b{}", self.bb);
        self.errs.push(format!(
            "{} {at}: {what} は段 4 の対象外（出力先 wasm。JS へは切り替えない）",
            self.name
        ));
    }

    fn ty_of(&self, l: usize) -> &Ty {
        &self.f.locals[l].ty
    }

    /// 場所の型（コードは出さない）。
    fn place_ty(&self, pl: &Place) -> Ty {
        place_ty_of(self.pg.p, self.f, pl)
    }

    fn op_ty(&self, o: &Operand) -> Ty {
        operand_ty(self.pg.p, self.f, o)
    }

    // ---- 場所 ----

    /// 局所（または枠）の値を積む。
    fn load_local(&mut self, l: usize) {
        match self.loc[l] {
            Loc::No => {}
            Loc::W(i) => {
                self.code.lget(i);
            }
            Loc::Frame(o) => {
                let t = self.ty_of(l).clone();
                self.code.lget(self.fp);
                self.load_addr(&t, o);
            }
        }
    }

    /// 番地が積んである。その slot の値に置き換える。
    fn load_addr(&mut self, t: &Ty, off: u32) {
        match t {
            Ty::Int => {
                self.code.i64_load(off);
            }
            Ty::Float => {
                self.code.f64_load(off);
            }
            Ty::Unit => {
                self.code.drop_();
            }
            _ => {
                self.code.i32_load(off);
            }
        }
    }

    fn resolve(&mut self, pl: &Place) -> (Where, Ty) {
        let b = pl.base;
        let mut ty = self.ty_of(b).clone();
        if pl.proj.is_empty() {
            let w = match self.loc[b] {
                Loc::No => Where::Local(NONE),
                Loc::W(i) => Where::Local(i),
                Loc::Frame(o) => Where::Frame(o),
            };
            return (w, ty);
        }
        self.load_local(b);
        let mut slot = false;
        let mut arm: Option<usize> = None;
        for pr in &pl.proj {
            if !matches!(pr, Proj::Deref) {
                // 借用の上の欄・腕の参照は、借用を暗黙にたどる。
                while let Ty::Ref(i) | Ty::MutRef(i) = ty.clone() {
                    if slot {
                        self.code.i32_load(0);
                    }
                    ty = *i;
                    slot = true;
                }
            }
            if slot {
                // slot の番地から値を読む（次の射影の入力）。
                let t = ty.clone();
                self.load_addr(&t, 0);
                slot = false;
            }
            match pr {
                Proj::Deref => {
                    ty = match &ty {
                        Ty::Ref(i) | Ty::MutRef(i) => (**i).clone(),
                        t => {
                            self.bad(format!("Deref の対象 {t:?}"));
                            t.clone()
                        }
                    };
                    slot = true;
                    arm = None;
                }
                Proj::Downcast(v) => arm = Some(*v),
                Proj::Field(i) => {
                    match &ty {
                        Ty::List(t) => {
                            let t = (**t).clone();
                            self.code.i32_load(8).i32c(8 * *i as i32).i32_add();
                            ty = t;
                        }
                        t => {
                            let ft = field_tys(self.pg.p, t, arm);
                            self.code.i32c(8 * (1 + *i as i32)).i32_add();
                            ty = ft.get(*i).cloned().unwrap_or(Ty::Unit);
                        }
                    }
                    slot = true;
                    arm = None;
                }
            }
        }
        if slot {
            (Where::Mem, ty)
        } else {
            (Where::Val, ty)
        }
    }

    fn read_place(&mut self, pl: &Place, mv: bool) {
        let (w, ty) = self.resolve(pl);
        let clear = mv && is_heap(&ty);
        match w {
            Where::Local(NONE) => {}
            Where::Local(i) => {
                self.code.lget(i);
                if clear {
                    self.code.i32c(0).lset(i);
                }
            }
            Where::Frame(o) => {
                self.code.lget(self.fp);
                self.load_addr(&ty, o);
                if clear {
                    self.code.lget(self.fp).i32c(0).i32_store(o);
                }
            }
            Where::Mem => {
                if clear {
                    self.code.lset(self.sa).lget(self.sa);
                    self.load_addr(&ty, 0);
                    self.code.lget(self.sa).i32c(0).i32_store(0);
                } else {
                    self.load_addr(&ty, 0);
                }
            }
            Where::Val => {}
        }
    }

    fn drop_call(&mut self, ty: &Ty) {
        // 値は積んである。型番号を下に入れるため、いったん局所へ。
        let tid = self.pg.tys.id(ty);
        self.code
            .lset(self.a0)
            .i32c(tid as i32)
            .lget(self.a0)
            .call(self.pg.f_drop());
    }

    /// 積んである値を型ごとの作業用の局所へ移す（値を持たない型は何もしない）。
    fn spill(&mut self, ty: &Ty) -> Option<u32> {
        let l = match vt(ty)? {
            I64 => self.sv64,
            F64 => self.svf,
            _ => self.sv32,
        };
        self.code.lset(l);
        Some(l)
    }

    /// 積んである値を場所へ書く。古い値は先に破棄する。
    fn store_place(&mut self, pl: &Place, drop_old: bool) {
        let ty = self.place_ty(pl);
        let sv = self.spill(&ty).unwrap_or(self.sv32);
        if vt(&ty).is_none() {
            return;
        }
        let dropping = drop_old && is_heap(&ty);
        let (w, _) = self.resolve(pl);
        match w {
            Where::Local(NONE) => {}
            Where::Local(i) => {
                if dropping {
                    self.code.lget(i);
                    self.drop_call(&ty);
                }
                self.code.lget(sv).lset(i);
            }
            Where::Frame(o) => {
                if dropping {
                    self.code.lget(self.fp).i32_load(o);
                    self.drop_call(&ty);
                }
                self.code.lget(self.fp).lget(sv);
                store_op(&mut self.code, &ty, o);
            }
            Where::Mem => {
                self.code.lset(self.sa);
                if dropping {
                    self.code.lget(self.sa).i32_load(0);
                    self.drop_call(&ty);
                }
                self.code.lget(self.sa).lget(sv);
                store_op(&mut self.code, &ty, 0);
            }
            Where::Val => self.bad("値そのものへの代入".into()),
        }
    }

    // ---- 被演算子 ----

    /// 被演算子の値を積む。`own` は所有する文脈（`Const(Str)` を複製し、`Copy` した関数値の参照数を増やす）。
    fn operand(&mut self, o: &Operand, own: bool) {
        match o {
            Operand::Copy(pl) => {
                self.read_place(pl, false);
                if own && matches!(self.place_ty(pl), Ty::FnRef(..)) {
                    self.code
                        .lset(self.a0)
                        .lget(self.a0)
                        .call(self.pg.ib + F_CLOSURE_INC)
                        .lget(self.a0);
                } else if own && matches!(self.place_ty(pl), Ty::Tuple(_)) {
                    // `Copyable` な組（スカラーだけ）の `Copy` は値の複製（元の局所は後で別に破棄されるので、番地を共有しない）。
                    let tid = self.pg.tys.id(&self.place_ty(pl));
                    self.code.call(self.pg.f_clone(tid));
                }
            }
            Operand::Move(pl) => self.read_place(pl, true),
            Operand::Const(Const::Int(n)) => {
                self.code.i64c(*n);
            }
            Operand::Const(Const::Float(x)) => {
                self.code.f64c(*x);
            }
            Operand::Const(Const::Bool(b)) => {
                self.code.i32c(*b as i32);
            }
            Operand::Const(Const::Unit) => {}
            Operand::Const(Const::Str(k)) => {
                self.code.i32c(self.pg.str_addr[*k] as i32);
                if own {
                    self.code.call(self.pg.ib + F_STR_CLONE);
                }
            }
            Operand::Const(Const::Fn(f)) => {
                self.code
                    .i32c(*f as i32)
                    .i32c(0)
                    .call(self.pg.ib + F_CLOSURE_NEW);
            }
        }
    }

    /// 借用をすべてたどった先の値を積む（組み込み・演算の「見る」被演算子）。たどり着いた型を返す。
    fn operand_deref(&mut self, o: &Operand) -> Ty {
        let mut ty = self.op_ty(o);
        self.operand(o, false);
        while let Ty::Ref(i) | Ty::MutRef(i) = ty.clone() {
            self.load_addr(&i, 0);
            ty = *i;
        }
        ty
    }

    // ---- 制御 ----

    fn jump(&mut self, to: BlockId, extra: u32) {
        self.code
            .i32c(to as i32)
            .lset(self.pc)
            .br(self.depth + extra);
    }

    fn set_stop(&mut self, stop: StopId) {
        self.code
            .gget(G_STOP)
            .i32_eqz()
            .if_(VOID)
            .i32c(stop as i32 + 1)
            .gset(G_STOP)
            .end();
    }

    fn stop_to(&mut self, stop: StopId, cleanup: BlockId, extra: u32) {
        self.set_stop(stop);
        self.jump(cleanup, extra);
    }

    fn epilogue(&mut self) {
        if self.frame > 0 {
            self.code
                .lget(self.fp)
                .i32c(self.frame as i32)
                .i32_add()
                .gset(G_SP);
        }
    }

    /// 呼び出しのあと: 停止中なら `cleanup`、でなければ `next`。`memory.grow` が失敗していたら（`G_PRESSURE`）、この呼び出しの
    /// 位置（関数・行）の資源枯渇の停止として `cleanup` へ入る（Issue #935）。
    fn after_call(&mut self, next: BlockId, cleanup: BlockId, stop: StopId) {
        self.code.gget(G_STOP).gget(G_PRESSURE).i32_or().if_(VOID);
        if let Some(&ex) = self.pg.exhaust.get(&stop) {
            self.set_stop(ex);
        }
        self.jump(cleanup, 1);
        self.code.end();
        self.jump(next, 0);
    }

    // ---- 文 ----

    fn stmt(&mut self, s: &Stmt) {
        match s {
            Stmt::Drop(pl) => {
                let ty = self.place_ty(pl);
                if is_heap(&ty) {
                    self.read_place(pl, true);
                    self.drop_call(&ty);
                }
            }
            Stmt::Assign(pl, rv) => {
                let ty = self.place_ty(pl);
                self.rvalue(rv, &ty);
                self.store_place(pl, true);
            }
        }
    }

    fn agg_block(&mut self, tag: i32, ops: &[Operand], ftys: &[Ty]) {
        // 集成値のブロックを作って番地を積む。
        let size = 8 * (1 + ops.len() as i32);
        let s = self.a1;
        self.code.i32c(size).call(self.pg.ib + F_ALLOC).lset(s);
        self.code.lget(s).i32c(tag).i32_store(0);
        for (i, o) in ops.iter().enumerate() {
            let ft = ftys.get(i).cloned().unwrap_or(Ty::Unit);
            if vt(&ft).is_none() {
                self.operand(o, true);
                continue;
            }
            // 値を先に作ってから番地へ書くため、局所経由にする。
            self.operand(o, true);
            let sv = self.spill(&ft).unwrap();
            self.code.lget(s).lget(sv);
            store_op(&mut self.code, &ft, 8 * (1 + i as u32));
        }
        self.code.lget(s);
    }

    fn rvalue(&mut self, rv: &Rvalue, dt: &Ty) {
        match rv {
            Rvalue::Use(o) => {
                let ot = self.op_ty(o);
                if is_ref(&ot) && !is_ref(dt) {
                    // 借用から値の写しを取る（スカラーのみ）。
                    self.operand(o, false);
                    let mut ty = ot;
                    while let Ty::Ref(i) | Ty::MutRef(i) = ty.clone() {
                        self.load_addr(&i, 0);
                        ty = *i;
                    }
                    if is_heap(&ty) {
                        self.bad("借用から所有値への Use".into());
                    }
                } else {
                    self.operand(o, true);
                }
            }
            Rvalue::Unary(op, a) => {
                self.operand_deref(a);
                match op {
                    UnOp::Not => {
                        self.code.i32_eqz();
                    }
                    UnOp::NegFloat => {
                        self.code.f64_neg();
                    }
                    UnOp::BitNot => {
                        self.code.i64c(-1).i64_xor();
                    }
                }
            }
            Rvalue::Binary(op, a, b) => self.binary(*op, a, b),
            Rvalue::Aggregate(k, ops) => {
                let (tag, ftys) = match k {
                    AggKind::Tuple => (0, field_tys(self.pg.p, dt, None)),
                    AggKind::Struct(_) => (0, field_tys(self.pg.p, dt, None)),
                    AggKind::Variant(_, i) => (*i as i32, field_tys(self.pg.p, dt, Some(*i))),
                };
                self.agg_block(tag, ops, &ftys);
            }
            Rvalue::Ref(pl) | Rvalue::RefMut(pl) => {
                // 借用の局所そのもの（`&xs`・`&c`。`xs`・`c` が借用）の借用は、渡し直し（再借用）で、結果は同じ借用の値。
                // 局所の番地を積むと「借用への借用」になり、受け取った側が借用の値を対象の値と読み違える（Issue #1014）。
                if pl.proj.is_empty() && is_borrow_ty(self.ty_of(pl.base)) {
                    self.load_local(pl.base);
                    return;
                }
                let (w, pty) = self.resolve(pl);
                match w {
                    // `Unit` は値を持たない（局所も枠もない）。借用は読まれない番地（0）を積む（`load_addr` が捨てる）。
                    Where::Local(n) if n == NONE && pty == Ty::Unit => {
                        self.code.i32c(0);
                    }
                    Where::Frame(o) => {
                        self.code.lget(self.fp).i32c(o as i32).i32_add();
                    }
                    Where::Mem => {}
                    _ => self.bad("借用の対象".into()),
                }
            }
            Rvalue::Clone(o, ty) => {
                self.operand_deref(o);
                if is_heap(ty) {
                    let tid = self.pg.tys.id(ty);
                    self.code.call(self.pg.f_clone(tid));
                }
            }
            Rvalue::Discriminant(o) => {
                self.operand_deref(o);
                self.code.i32_load(0).i64_extend_i32_u();
            }
            Rvalue::MakeClosure(f, caps) => {
                let g = &self.pg.p.funcs[*f];
                let env_tys = match g.locals.get(g.params[0]).map(|l| &l.ty) {
                    Some(Ty::Ref(t)) | Some(Ty::MutRef(t)) => field_tys(self.pg.p, t, None),
                    _ => vec![],
                };
                let env_heap = match g.locals.get(g.params[0]).map(|l| &l.ty) {
                    Some(Ty::Ref(t)) | Some(Ty::MutRef(t)) => is_heap(t),
                    _ => false,
                };
                if env_heap {
                    self.agg_block(0, caps, &env_tys);
                } else {
                    // 何も捕捉しない（環境は `Unit`）。環境のブロックは作らない（読まれない。`Const::Fn` と同じく 0）。
                    self.code.i32c(0);
                }
                self.code
                    .lset(self.a1)
                    .i32c(*f as i32)
                    .lget(self.a1)
                    .call(self.pg.ib + F_CLOSURE_NEW);
            }
            Rvalue::GlobalRef(_) => self.bad("大域への参照".into()),
        }
    }

    fn binary(&mut self, op: BinOp, a: &Operand, b: &Operand) {
        let t = self.operand_deref(a);
        let tb = self.operand_deref(b);
        if t != tb {
            self.bad(format!("型の違う被演算子 {t:?} と {tb:?}"));
        }
        match (&t, op) {
            (Ty::Str, BinOp::Eq) => {
                self.code.call(self.pg.ib + F_STR_EQ);
            }
            (Ty::Str, BinOp::Ne) => {
                self.code.call(self.pg.ib + F_STR_EQ).i32_eqz();
            }
            (Ty::Str, BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge) => {
                self.code.call(self.pg.ib + F_STR_CMP).i32c(0);
                match op {
                    BinOp::Lt => self.code.i32_lt_s(),
                    BinOp::Le => self.code.i32_le_s(),
                    BinOp::Gt => self.code.i32_gt_s(),
                    _ => self.code.i32_ge_s(),
                };
            }
            (Ty::Unit, _) => {
                // 値を持たない比較（先に積んだ値はない）。
                let eq = matches!(op, BinOp::Eq | BinOp::Le | BinOp::Ge);
                self.code.i32c(eq as i32);
            }
            _ => {
                let byte = match (&t, op) {
                    (Ty::Int, BinOp::BitAnd) => 0x83,
                    (Ty::Int, BinOp::BitOr) => 0x84,
                    (Ty::Int, BinOp::BitXor) => 0x85,
                    (Ty::Int, BinOp::Eq) => 0x51,
                    (Ty::Int, BinOp::Ne) => 0x52,
                    (Ty::Int, BinOp::Lt) => 0x53,
                    (Ty::Int, BinOp::Gt) => 0x55,
                    (Ty::Int, BinOp::Le) => 0x57,
                    (Ty::Int, BinOp::Ge) => 0x59,
                    (Ty::Float, BinOp::Eq) => 0x61,
                    (Ty::Float, BinOp::Ne) => 0x62,
                    (Ty::Float, BinOp::Lt) => 0x63,
                    (Ty::Float, BinOp::Gt) => 0x64,
                    (Ty::Float, BinOp::Le) => 0x65,
                    (Ty::Float, BinOp::Ge) => 0x66,
                    (Ty::Float, BinOp::Add) => 0xA0,
                    (Ty::Float, BinOp::Sub) => 0xA1,
                    (Ty::Float, BinOp::Mul) => 0xA2,
                    (Ty::Float, BinOp::Div) => 0xA3,
                    (Ty::Bool, BinOp::Eq) => 0x46,
                    (Ty::Bool, BinOp::Ne) => 0x47,
                    (Ty::Bool, BinOp::Lt) => 0x49,
                    (Ty::Bool, BinOp::Gt) => 0x4B,
                    (Ty::Bool, BinOp::Le) => 0x4D,
                    (Ty::Bool, BinOp::Ge) => 0x4F,
                    _ => {
                        self.bad(format!("{op:?} の {t:?} への適用"));
                        0x01
                    }
                };
                self.code.raw(&[byte]);
            }
        }
    }

    // ---- 終端 ----

    fn term(&mut self, t: &Term) {
        match t {
            Term::Goto(b) => self.jump(*b, 0),
            Term::Branch(c, a, b) => {
                self.operand_deref(c);
                self.code.if_(VOID);
                self.jump(*a, 1);
                self.code.else_();
                self.jump(*b, 1);
                self.code.end();
            }
            Term::Switch(c, arms, d) => {
                for (k, to) in arms {
                    self.operand_deref(c);
                    self.code.i64c(*k).i64_eq().if_(VOID);
                    self.jump(*to, 1);
                    self.code.end();
                }
                self.jump(*d, 0);
            }
            Term::Call {
                func,
                args,
                dest,
                next,
                cleanup,
                stop,
            } => self.call(func, args, dest, *next, *cleanup, *stop),
            Term::CheckedOp {
                op,
                a,
                b,
                dest,
                next,
                stop,
                cleanup,
            } => self.checked(*op, a, b, dest, *next, *stop, *cleanup),
            Term::Assert {
                cond,
                stop,
                next,
                cleanup,
            } => {
                self.operand_deref(cond);
                self.code.if_(VOID);
                self.jump(*next, 1);
                self.code.else_();
                self.stop_to(*stop, *cleanup, 1);
                self.code.end();
            }
            Term::Return => {
                self.epilogue();
                self.load_local(0);
                self.code.ret();
            }
            Term::Resume => {
                self.epilogue();
                zero(&mut self.code, &self.f.ret.clone());
                self.code.ret();
            }
            Term::Unreachable => {
                self.code.unreachable();
            }
        }
        if !matches!(t, Term::Unreachable | Term::Return | Term::Resume) {
            self.code.unreachable();
        }
    }

    fn call(
        &mut self,
        func: &Callee,
        args: &[Operand],
        dest: &Place,
        next: BlockId,
        cleanup: BlockId,
        stop: StopId,
    ) {
        match func {
            Callee::Func(g) => {
                for a in args {
                    self.operand(a, true);
                }
                self.code.call(self.pg.fidx[g]);
                self.store_place(dest, true);
                self.after_call(next, cleanup, stop);
            }
            Callee::Indirect(o) => {
                let ty = self.operand_deref(o);
                let Ty::FnRef(..) = &ty else {
                    self.bad(format!("関数値でない間接呼び出し {ty:?}"));
                    return;
                };
                for a in args {
                    self.operand(a, true);
                }
                let tid = self.pg.tys.id(&ty);
                self.code.call(self.pg.f_disp(tid));
                self.store_place(dest, true);
                self.after_call(next, cleanup, stop);
            }
            Callee::Builtin(b) => self.builtin(*b, args, dest, next, cleanup, stop),
        }
    }

    /// 列挙型 `t` の腕 `variant` の最初の欄の型。
    fn enum_field(&self, t: &Ty, variant: usize) -> Option<Ty> {
        let Ty::Adt(id) = t else {
            return None;
        };
        match &self.pg.p.types[*id].kind {
            TypeKind::Enum { variants } => variants.get(variant)?.fields.first().cloned(),
            _ => None,
        }
    }

    fn some_none(&mut self, dest: &Place) -> Option<TypeId> {
        match self.place_ty(dest) {
            Ty::Adt(t) => Some(t),
            _ => {
                self.bad("Option を返す組み込みの戻り先".into());
                None
            }
        }
    }

    /// `Result` の値を作る。ok かどうか（0 でなければ Ok）は `sv32`、中身（Ok の値か Err の文字列）は `a0`。ブロックを積む。
    fn finish_result(&mut self) {
        let ib = self.pg.ib;
        self.code.i32c(16).call(ib + F_ALLOC).lset(self.a1);
        self.code
            .lget(self.a1)
            .i32c(RESULT_OK as i32)
            .i32c(RESULT_ERR as i32)
            .lget(self.sv32)
            .select()
            .i32_store(0);
        self.code.lget(self.a1).lget(self.a0).i32_store(8);
        self.code.lget(self.a1);
    }

    fn builtin(
        &mut self,
        b: Builtin,
        args: &[Operand],
        dest: &Place,
        next: BlockId,
        cleanup: BlockId,
        stop: StopId,
    ) {
        use Builtin::*;
        let ib = self.pg.ib;
        match b {
            ListNew | BytesNew => {
                self.code.call(ib + F_VEC_NEW);
            }
            ListLen | BytesLen => {
                self.operand_deref(&args[0]);
                self.code.i32_load(0).i64_extend_i32_u();
            }
            ListIsEmpty | BytesIsEmpty => {
                self.operand_deref(&args[0]);
                self.code.i32_load(0).i32_eqz();
            }
            StrLen => {
                self.operand_deref(&args[0]);
                self.code.call(ib + F_STR_CHARS);
            }
            StrByteLen => {
                self.operand_deref(&args[0]);
                self.code.i32_load(0).i64_extend_i32_u();
            }
            StrIsEmpty => {
                self.operand_deref(&args[0]);
                self.code.i32_load(0).i32_eqz();
            }
            ListPush => {
                let lt = self.operand_deref(&args[0]);
                let Ty::List(et) = lt else {
                    self.bad("List でない ListPush".into());
                    return;
                };
                self.code.i32c(8).call(ib + F_VEC_PUSH_SLOT).lset(self.a1);
                // 0 は伸長の失敗（`memory.grow` の失敗）。要素は列に入らないので、ここで破棄する（所有は列へ移っていない）。
                self.code.lget(self.a1).i32_eqz().if_(VOID);
                self.operand(&args[1], true);
                if let Some(sv) = self.spill(&et) {
                    if is_heap(&et) {
                        self.code
                            .i32c(self.pg.tys.id(&et) as i32)
                            .lget(sv)
                            .call(self.pg.f_drop());
                    }
                }
                self.code.else_();
                self.operand(&args[1], true);
                if let Some(sv) = self.spill(&et) {
                    self.code.lget(self.a1).lget(sv);
                    store_op(&mut self.code, &et, 0);
                }
                self.code.end();
            }
            BytesPush => {
                self.operand_deref(&args[0]);
                self.code.i32c(1).call(ib + F_VEC_PUSH_SLOT).lset(self.a1);
                self.code.lget(self.a1).if_(VOID);
                self.operand_deref(&args[1]);
                self.code.i32_wrap_i64().lset(self.sv32);
                self.code.lget(self.a1).lget(self.sv32).i32_store8(0);
                self.code.end();
            }
            ListGet | ListGetMut | BytesGet => {
                let Some(opt) = self.some_none(dest) else {
                    return;
                };
                let _ = opt;
                let lt = self.operand_deref(&args[0]);
                self.code.lset(self.a0);
                self.operand_deref(&args[1]);
                self.code.lset(self.t0);
                // 0 <= i < len（符号なしの比較で負も弾く）
                self.code
                    .lget(self.t0)
                    .lget(self.a0)
                    .i32_load(0)
                    .i64_extend_i32_u()
                    .i64_lt_u()
                    .if_(I32);
                if b == BytesGet {
                    self.code.i32c(16).call(ib + F_ALLOC).lset(self.a1);
                    self.code
                        .lget(self.a1)
                        .i32c(OPTION_SOME as i32)
                        .i32_store(0);
                    self.code
                        .lget(self.a1)
                        .lget(self.a0)
                        .i32_load(8)
                        .lget(self.t0)
                        .i32_wrap_i64()
                        .i32_add()
                        .i32_load8_u(0)
                        .i64_extend_i32_u()
                        .i64_store(8);
                } else {
                    let _ = lt;
                    self.code.i32c(16).call(ib + F_ALLOC).lset(self.a1);
                    self.code
                        .lget(self.a1)
                        .i32c(OPTION_SOME as i32)
                        .i32_store(0);
                    self.code
                        .lget(self.a1)
                        .lget(self.a0)
                        .i32_load(8)
                        .lget(self.t0)
                        .i32_wrap_i64()
                        .i32c(3)
                        .i32_shl()
                        .i32_add()
                        .i32_store(8);
                }
                self.code.lget(self.a1);
                self.code.else_();
                self.code.i32c(8).call(ib + F_ALLOC).lset(self.a1);
                self.code
                    .lget(self.a1)
                    .i32c(OPTION_NONE as i32)
                    .i32_store(0);
                self.code.lget(self.a1);
                self.code.end();
            }
            OptIsSome | OptIsNone | ResIsOk | ResIsErr => {
                self.operand_deref(&args[0]);
                let idx = match b {
                    OptIsSome => OPTION_SOME,
                    OptIsNone => OPTION_NONE,
                    ResIsOk => RESULT_OK,
                    _ => RESULT_ERR,
                };
                self.code.i32_load(0).i32c(idx as i32).i32_eq();
            }
            IntMinValue => {
                self.code.i64c(i64::MIN);
            }
            ToFloat => {
                self.operand_deref(&args[0]);
                self.code.f64_convert_i64_s();
            }
            ToInt => {
                if self.some_none(dest).is_none() {
                    return;
                }
                self.operand_deref(&args[0]);
                self.code.f64_trunc().lset(self.svf);
                self.code
                    .lget(self.svf)
                    .f64c(-9_223_372_036_854_775_808.0)
                    .f64_ge();
                self.code
                    .lget(self.svf)
                    .f64c(9_223_372_036_854_775_808.0)
                    .f64_lt()
                    .i32_and();
                self.code.if_(I32);
                self.code.i32c(16).call(ib + F_ALLOC).lset(self.a1);
                self.code
                    .lget(self.a1)
                    .i32c(OPTION_SOME as i32)
                    .i32_store(0);
                self.code
                    .lget(self.a1)
                    .lget(self.svf)
                    .raw(&[0xB0])
                    .i64_store(8);
                self.code.lget(self.a1);
                self.code.else_();
                self.code.i32c(8).call(ib + F_ALLOC).lset(self.a1);
                self.code
                    .lget(self.a1)
                    .i32c(OPTION_NONE as i32)
                    .i32_store(0);
                self.code.lget(self.a1);
                self.code.end();
            }
            ListMap => {
                // 評価器と同じ: 要素の写しを関数へ値で渡し、結果を新しい一覧へ積む。関数値は所有して、最後に破棄する。
                let lt = self.op_ty(&args[0]);
                let mut lt0 = lt.clone();
                while let Ty::Ref(i) | Ty::MutRef(i) = lt0.clone() {
                    lt0 = *i;
                }
                let Ty::List(et) = lt0 else {
                    self.bad("List でない ListMap".into());
                    return;
                };
                let mut ft = self.op_ty(&args[1]);
                while let Ty::Ref(i) | Ty::MutRef(i) = ft.clone() {
                    ft = *i;
                }
                let Ty::FnRef(_, rt) = ft.clone() else {
                    self.bad("関数値でない ListMap の引数".into());
                    return;
                };
                let rt = (*rt).clone();
                let out_ty = Ty::List(Box::new(rt.clone()));
                if self.pg.opts.trace_drops && has_struct(self.pg.p, &et, &mut vec![]) {
                    // 評価器の要素の写しは破棄を記録しない（`silent`）が、Wasm の複製は記録する。記録が食い違うので生成前に拒否する。
                    self.bad(
                        "List.map（--trace-drops と、要素に構造体を含む一覧: 写しの破棄の記録が評価器と食い違う）"
                            .into(),
                    );
                    return;
                }
                let (m0, m1, m2, m3, m4) = (self.m0, self.m1, self.m2, self.m3, self.m4);
                self.operand_deref(&args[0]);
                self.code.lset(m0);
                self.operand(&args[1], true);
                self.code.lset(m1);
                self.code.call(ib + F_VEC_NEW).lset(m2);
                self.code.i32c(0).lset(m3).i32c(0).lset(m4);
                self.code.block(VOID).loop_(VOID);
                self.code.lget(m3).lget(m0).i32_load(0).i32_ge_u().br_if(1);
                // 関数値と、要素の写し。
                self.code.lget(m1);
                self.code
                    .lget(m0)
                    .i32_load(8)
                    .lget(m3)
                    .i32c(3)
                    .i32_shl()
                    .i32_add();
                self.load_addr(&et, 0);
                if is_heap(&et) {
                    self.code.call(self.pg.f_clone(self.pg.tys.id(&et)));
                }
                self.code.call(self.pg.f_disp(self.pg.tys.id(&ft)));
                let sv = self.spill(&rt);
                // 停止（または資源枯渇）なら、ここまでの結果を破棄して抜ける。
                self.code.gget(G_STOP).gget(G_PRESSURE).i32_or().if_(VOID);
                // 資源枯渇（`G_PRESSURE`）だけが立って正常に返った値は、ここで破棄する（停止時はゼロ値で、破棄は何もしない）。
                if let Some(sv) = sv {
                    if is_heap(&rt) {
                        self.code.lget(sv);
                        self.drop_call(&rt);
                    }
                }
                self.code.i32c(1).lset(m4).br(2).end();
                self.code
                    .lget(m2)
                    .i32c(8)
                    .call(ib + F_VEC_PUSH_SLOT)
                    .lset(self.a1);
                self.code.lget(self.a1).i32_eqz().if_(VOID);
                // 列の伸長の失敗（`G_PRESSURE` が立つ）。結果の値は列へ移らないので、ここで破棄する。
                if let Some(sv) = sv {
                    if is_heap(&rt) {
                        self.code.lget(sv);
                        self.drop_call(&rt);
                    }
                }
                self.code.i32c(1).lset(m4).br(2);
                self.code.else_();
                if let Some(sv) = sv {
                    self.code.lget(self.a1).lget(sv);
                    store_op(&mut self.code, &rt, 0);
                }
                self.code.end();
                self.code.lget(m3).i32c(1).i32_add().lset(m3).br(0);
                self.code.end().end();
                // 失敗していたら、評価器と同じ順（結果の列、関数値）で破棄し、空の一覧を返す。
                self.code.lget(m4).if_(VOID);
                self.code.lget(m2);
                self.drop_call(&out_ty);
                self.code.end();
                self.code.lget(m1);
                self.drop_call(&ft);
                self.code.lget(m4).if_(I32);
                self.code.call(ib + F_VEC_NEW);
                self.code.else_().lget(m2).end();
            }
            ListSumFloat => {
                // 評価器と同じ: 先頭の要素から始めて順に足す（空なら 0.0）。
                self.operand_deref(&args[0]);
                self.code.lset(self.a0);
                self.code.lget(self.a0).i32_load(0).i32_eqz().if_(F64);
                self.code.f64c(0.0);
                self.code.else_();
                self.code
                    .lget(self.a0)
                    .i32_load(8)
                    .f64_load(0)
                    .lset(self.svf);
                self.code.i32c(1).lset(self.a1);
                self.code.block(VOID).loop_(VOID);
                self.code
                    .lget(self.a1)
                    .lget(self.a0)
                    .i32_load(0)
                    .i32_ge_u()
                    .br_if(1);
                self.code
                    .lget(self.svf)
                    .lget(self.a0)
                    .i32_load(8)
                    .lget(self.a1)
                    .i32c(3)
                    .i32_shl()
                    .i32_add()
                    .f64_load(0)
                    .f64_add()
                    .lset(self.svf);
                self.code
                    .lget(self.a1)
                    .i32c(1)
                    .i32_add()
                    .lset(self.a1)
                    .br(0);
                self.code.end().end();
                self.code.lget(self.svf);
                self.code.end();
            }
            ListMin | ListMax => {
                let mut lt = self.op_ty(&args[0]);
                while let Ty::Ref(i) | Ty::MutRef(i) = lt.clone() {
                    lt = *i;
                }
                let Ty::List(et) = lt else {
                    self.bad("List でない ListMin／ListMax".into());
                    return;
                };
                if !cmp_ok(&et) {
                    self.bad(format!("List.min／max の要素 {et:?}"));
                    return;
                }
                let Some(std) = self.pg.kind_site(stop, StopKind::StdRequiresViolated) else {
                    self.bad("List.min／max の停止地点".into());
                    return;
                };
                let (m0, m2, m3) = (self.m0, self.m2, self.m3);
                self.operand_deref(&args[0]);
                self.code.lset(m0);
                // 空の一覧は評価器と同じく `StdRequiresViolated` の停止。
                self.code.lget(m0).i32_load(0).i32_eqz().if_(VOID);
                self.stop_to(std, cleanup, 1);
                self.code.end();
                self.code.lget(m0).i32_load(8).lset(m2);
                self.code.i32c(1).lset(m3);
                self.code.block(VOID).loop_(VOID);
                self.code.lget(m3).lget(m0).i32_load(0).i32_ge_u().br_if(1);
                self.code
                    .lget(m0)
                    .i32_load(8)
                    .lget(m3)
                    .i32c(3)
                    .i32_shl()
                    .i32_add()
                    .lset(self.a0);
                self.code.lget(m2).lset(self.a1);
                // 厳密に小さい（大きい）ときだけ置き換える（等しい・比べられない（NaN）なら先の要素のまま）。
                slot_cmp(self.pg, &mut self.code, &et, self.a0, self.a1, 0);
                self.code
                    .i32c(if b == ListMin { -1 } else { 1 })
                    .i32_eq()
                    .if_(VOID);
                self.code.lget(self.a0).lset(m2);
                self.code.end();
                self.code.lget(m3).i32c(1).i32_add().lset(m3).br(0);
                self.code.end().end();
                self.code.lget(m2);
            }
            ListFind | ListMaxBy | ListMinBy => {
                if self.some_none(dest).is_none() {
                    return;
                }
                let mut lt = self.op_ty(&args[0]);
                while let Ty::Ref(i) | Ty::MutRef(i) = lt.clone() {
                    lt = *i;
                }
                let Ty::List(_) = lt else {
                    self.bad("List でない ListFind／ListMaxBy／ListMinBy".into());
                    return;
                };
                let mut ft = self.op_ty(&args[1]);
                while let Ty::Ref(i) | Ty::MutRef(i) = ft.clone() {
                    ft = *i;
                }
                let Ty::FnRef(_, rt) = ft.clone() else {
                    self.bad("関数値でない引数".into());
                    return;
                };
                let rt = (*rt).clone();
                let keyed = b != ListFind;
                if keyed && !cmp_ok(&rt) {
                    self.bad(format!("List.max_by／min_by の鍵 {rt:?}"));
                    return;
                }
                let (m0, m1, m2, m3, m4, m5) =
                    (self.m0, self.m1, self.m2, self.m3, self.m4, self.m5);
                self.operand_deref(&args[0]);
                self.code.lset(m0);
                self.operand(&args[1], true);
                self.code.lset(m1);
                self.code.i32c(0).lset(m2).i32c(0).lset(m3).i32c(0).lset(m4);
                if keyed {
                    // 鍵の置き場（小さな割り当ては予備から必ず取れる）。
                    self.code.i32c(16).call(ib + F_ALLOC).lset(m5);
                }
                self.code.block(VOID).loop_(VOID);
                self.code.lget(m3).lget(m0).i32_load(0).i32_ge_u().br_if(1);
                // 要素の番地（借用）を関数へ渡す。
                self.code.lget(m1);
                self.code
                    .lget(m0)
                    .i32_load(8)
                    .lget(m3)
                    .i32c(3)
                    .i32_shl()
                    .i32_add();
                self.code.call(self.pg.f_disp(self.pg.tys.id(&ft)));
                let sv = self.spill(&rt);
                // 停止（または資源枯渇）なら、返った値を破棄して抜ける（停止時はゼロ値で、破棄は何もしない）。
                self.code.gget(G_STOP).gget(G_PRESSURE).i32_or().if_(VOID);
                if let Some(sv) = sv {
                    if is_heap(&rt) {
                        self.code.lget(sv);
                        self.drop_call(&rt);
                    }
                }
                self.code.i32c(1).lset(m4).br(2).end();
                if !keyed {
                    self.code.lget(self.sv32).if_(VOID);
                    self.code
                        .lget(m0)
                        .i32_load(8)
                        .lget(m3)
                        .i32c(3)
                        .i32_shl()
                        .i32_add()
                        .lset(m2);
                    self.code.br(2).end();
                } else {
                    let sv = sv.unwrap_or(self.sv32);
                    self.code.lget(m5).lget(sv);
                    store_op(&mut self.code, &rt, 8);
                    self.code
                        .lget(m0)
                        .i32_load(8)
                        .lget(m3)
                        .i32c(3)
                        .i32_shl()
                        .i32_add()
                        .lset(self.a1);
                    self.code.lget(m5).i32c(8).i32_add().lset(self.a0);
                    // 最初の要素、または厳密に大きい（小さい）鍵なら置き換える（等しい・比べられない（NaN）なら先の要素のまま）。
                    self.code.lget(m2).i32_eqz().if_(I32).i32c(1).else_();
                    slot_cmp(self.pg, &mut self.code, &rt, self.a0, m5, 0);
                    self.code
                        .i32c(if b == ListMaxBy { 1 } else { -1 })
                        .i32_eq()
                        .end();
                    self.code.if_(VOID);
                    if is_heap(&rt) {
                        self.code.lget(m2).if_(VOID);
                        self.code.lget(m5).i32_load(0);
                        self.drop_call(&rt);
                        self.code.end();
                    }
                    self.code.lget(m5).lget(m5).i64_load(8).i64_store(0);
                    self.code.lget(self.a1).lset(m2);
                    self.code.else_();
                    if is_heap(&rt) {
                        self.code.lget(m5).i32_load(8);
                        self.drop_call(&rt);
                    }
                    self.code.end();
                }
                self.code.lget(m3).i32c(1).i32_add().lset(m3).br(0);
                self.code.end().end();
                if keyed {
                    if is_heap(&rt) {
                        self.code.lget(m2).if_(VOID);
                        self.code.lget(m5).i32_load(0);
                        self.drop_call(&rt);
                        self.code.end();
                    }
                    self.code.lget(m5).call(ib + F_FREE);
                }
                self.code.lget(m1);
                self.drop_call(&ft);
                // 見つかった（失敗なし）なら `Some(&要素)`、そうでなければ `None`。
                self.code
                    .lget(m2)
                    .i32_eqz()
                    .i32_eqz()
                    .lget(m4)
                    .i32_eqz()
                    .i32_and()
                    .if_(I32);
                self.code.i32c(16).call(ib + F_ALLOC).lset(self.a1);
                self.code
                    .lget(self.a1)
                    .i32c(OPTION_SOME as i32)
                    .i32_store(0);
                self.code.lget(self.a1).lget(m2).i32_store(8);
                self.code.lget(self.a1);
                self.code.else_();
                self.code.i32c(8).call(ib + F_ALLOC).lset(self.a1);
                self.code
                    .lget(self.a1)
                    .i32c(OPTION_NONE as i32)
                    .i32_store(0);
                self.code.lget(self.a1);
                self.code.end();
            }
            OptUnwrapOr | ResUnwrapOr | OptOkOr | ResOk | OptMap | ResMap | ResMapErr => {
                // 引数は所有値（`Option`／`Result` のブロックと、既定値・関数値）。ブロックは再利用するか、中身を取り出して解放する。
                let mut vty = self.op_ty(&args[0]);
                while let Ty::Ref(i) | Ty::MutRef(i) = vty.clone() {
                    vty = *i;
                }
                let is_res = matches!(b, ResUnwrapOr | ResOk | ResMap | ResMapErr);
                // 先の腕（`Some`／`Ok`）と後の腕（`None`／`Err`）の中身の型。
                let arm0 = self.enum_field(&vty, 0);
                let arm1 = if is_res {
                    self.enum_field(&vty, 1)
                } else {
                    None
                };
                let (Some(t), true) = (arm0.clone(), !is_res || arm1.is_some()) else {
                    self.bad(format!("{b:?} の型 {vty:?}"));
                    return;
                };
                let e = arm1.clone().unwrap_or(Ty::Unit);
                if vt(&t).is_none() || (is_res && vt(&e).is_none()) {
                    self.bad(format!("{b:?} の Unit の中身"));
                    return;
                }
                let (m0, m1) = (self.m0, self.m1);
                self.operand(&args[0], true);
                self.code.lset(m0);
                match b {
                    OptUnwrapOr | ResUnwrapOr => {
                        self.operand(&args[1], true);
                        let sv = self.spill(&t).unwrap();
                        let r = vt(&t).unwrap();
                        // 先の腕（タグ 0）: 中身を取り出し、既定値を破棄する。
                        self.code.lget(m0).i32_load(0).i32_eqz().if_(r);
                        if is_heap(&t) {
                            self.code.lget(sv);
                            self.drop_call(&t);
                        }
                        load_slot(&mut self.code, &t, m0, 8);
                        self.code.lget(m0).call(ib + F_FREE);
                        // 後の腕: `Err` の中身を破棄し、既定値を返す。
                        self.code.else_();
                        if is_res && is_heap(&e) {
                            self.code.lget(m0).i32_load(8);
                            self.drop_call(&e);
                        }
                        self.code.lget(sv);
                        self.code.lget(m0).call(ib + F_FREE);
                        self.code.end();
                    }
                    OptOkOr => {
                        // `Some(x)` は同じ配置の `Ok(x)` として使い回す。`None` は `Err(e)` を作る。
                        let Some(et) = self.enum_field(&self.place_ty(dest), 1) else {
                            self.bad("Option.ok_or の戻り先".into());
                            return;
                        };
                        if vt(&et).is_none() {
                            self.bad("Option.ok_or の Unit の誤り".into());
                            return;
                        }
                        self.operand(&args[1], true);
                        let sv = self.spill(&et).unwrap();
                        self.code.lget(m0).i32_load(0).i32_eqz().if_(VOID);
                        if is_heap(&et) {
                            self.code.lget(sv);
                            self.drop_call(&et);
                        }
                        self.code.else_();
                        self.code.lget(m0).call(ib + F_FREE);
                        self.code.i32c(16).call(ib + F_ALLOC).lset(m0);
                        self.code.lget(m0).i32c(RESULT_ERR as i32).i32_store(0);
                        self.code.lget(m0).lget(sv);
                        store_op(&mut self.code, &et, 8);
                        self.code.end();
                    }
                    ResOk => {
                        // `Ok(x)` は同じ配置の `Some(x)` として使い回す。`Err(e)` は中身を破棄して `None` のタグにする。
                        self.code.lget(m0).i32_load(0).if_(VOID);
                        if is_heap(&e) {
                            self.code.lget(m0).i32_load(8);
                            self.drop_call(&e);
                        }
                        self.code.lget(m0).i32c(OPTION_NONE as i32).i32_store(0);
                        self.code.end();
                    }
                    _ => {
                        // `map`／`map_err`: 該当の腕だけ関数を呼び、結果を同じブロックの中身へ書く（停止時はゼロ値）。
                        let mut ft = self.op_ty(&args[1]);
                        while let Ty::Ref(i) | Ty::MutRef(i) = ft.clone() {
                            ft = *i;
                        }
                        let Ty::FnRef(_, rt) = ft.clone() else {
                            self.bad("関数値でない引数".into());
                            return;
                        };
                        let rt = (*rt).clone();
                        if vt(&rt).is_none() {
                            self.bad(format!("{b:?} の Unit の結果"));
                            return;
                        }
                        self.operand(&args[1], true);
                        self.code.lset(m1);
                        let (arg_ty, on_err) = match b {
                            ResMapErr => (e.clone(), true),
                            _ => (t.clone(), false),
                        };
                        self.code.lget(m0).i32_load(0);
                        if !on_err {
                            self.code.i32_eqz();
                        }
                        self.code.if_(VOID);
                        self.code.lget(m1);
                        load_slot(&mut self.code, &arg_ty, m0, 8);
                        self.code.call(self.pg.f_disp(self.pg.tys.id(&ft)));
                        let sv = self.spill(&rt).unwrap();
                        self.code.lget(m0).lget(sv);
                        store_op(&mut self.code, &rt, 8);
                        self.code.end();
                        self.code.lget(m1);
                        self.drop_call(&ft);
                    }
                }
                // `unwrap_or` は中身（または既定値）を積み済み。ほかは再利用したブロックを返す。
                if !matches!(b, OptUnwrapOr | ResUnwrapOr) {
                    self.code.lget(m0);
                }
            }
            StrAsBytes => {
                self.operand_deref(&args[0]);
                self.code.call(ib + F_STR_AS_BYTES);
            }
            BytesWithCapacity => {
                // 評価器・JS 出力と同じく、容量は読むだけ（意味に影響しない）。
                self.operand_deref(&args[0]);
                self.code.drop_().call(ib + F_VEC_NEW);
            }
            BytesExtend => {
                self.operand_deref(&args[0]);
                self.operand_deref(&args[1]);
                self.code.call(ib + F_BYTES_EXTEND).drop_();
            }
            BytesConcat => {
                self.operand_deref(&args[0]);
                self.operand_deref(&args[1]);
                self.code.call(ib + F_BYTES_CONCAT);
            }
            BytesPushU16Be | BytesPushU32Be | BytesPushU64Be | BytesPushU32Le => {
                let (w, le) = match b {
                    BytesPushU16Be => (2, 0),
                    BytesPushU32Be => (4, 0),
                    BytesPushU64Be => (8, 0),
                    _ => (4, 1),
                };
                self.operand_deref(&args[0]);
                self.operand_deref(&args[1]);
                self.code.i32c(w).i32c(le).call(ib + F_BYTES_PUSH_N).drop_();
            }
            BytesFromList => {
                // 範囲外の要素が 1 つでもあれば Err。ok = sv32、列 = a0。
                self.operand_deref(&args[0]);
                self.code.call(ib + F_BYTES_FROM_LIST);
                self.code.lset(self.a0).lset(self.sv32);
                self.code.lget(self.sv32).if_(I32).lget(self.a0).else_();
                self.code
                    .i32c(self.pg.msg[MSG_FROM_LIST] as i32)
                    .call(ib + F_STR_CLONE);
                self.code.end().lset(self.a0);
                self.finish_result();
            }
            BytesSet => {
                self.operand_deref(&args[0]);
                self.operand_deref(&args[1]);
                self.operand_deref(&args[2]);
                self.code.call(ib + F_BYTES_SET).lset(self.sv32);
                // 0 = 成功。1 = インデックス範囲外、2 = 不正な引数。
                self.code.lget(self.sv32).if_(I32);
                self.code
                    .i32c(self.pg.msg[MSG_INDEX] as i32)
                    .i32c(self.pg.msg[MSG_BAD_ARG] as i32)
                    .lget(self.sv32)
                    .i32c(1)
                    .i32_eq()
                    .select()
                    .call(ib + F_STR_CLONE);
                self.code.else_().i32c(0).end().lset(self.a0);
                self.code.lget(self.sv32).i32_eqz().lset(self.sv32);
                self.finish_result();
            }
            BytesSlice => {
                self.operand_deref(&args[0]);
                self.operand_deref(&args[1]);
                self.operand_deref(&args[2]);
                self.code.call(ib + F_BYTES_SLICE);
                // (code, vec)。code 0 = 成功、1 = 範囲外、2 = 範囲不正。
                self.code.lset(self.a0).lset(self.sv32);
                self.code.lget(self.sv32).if_(I32);
                self.code
                    .i32c(self.pg.msg[MSG_OUT_OF_RANGE] as i32)
                    .i32c(self.pg.msg[MSG_BAD_RANGE] as i32)
                    .lget(self.sv32)
                    .i32c(1)
                    .i32_eq()
                    .select()
                    .call(ib + F_STR_CLONE);
                self.code.else_().lget(self.a0).end().lset(self.a0);
                self.code.lget(self.sv32).i32_eqz().lset(self.sv32);
                self.finish_result();
            }
            BytesToStringUtf8 => {
                self.operand_deref(&args[0]);
                self.code.lset(self.a0);
                self.code
                    .lget(self.a0)
                    .i32_load(8)
                    .lget(self.a0)
                    .i32_load(0)
                    .call(ib + F_UTF8_CHECK);
                // (kind, idx)
                self.code.lset(self.a1).lset(self.sv32);
                self.code.lget(self.sv32).i32_eqz().if_(I32);
                self.code.lget(self.a0).call(ib + F_BYTES_TO_STR);
                self.code.else_();
                self.code
                    .lget(self.sv32)
                    .lget(self.a1)
                    .i32c(self.pg.utf8_tab as i32)
                    .call(ib + F_UTF8_MSG);
                self.code.end().lset(self.a0);
                self.code.lget(self.sv32).i32_eqz().lset(self.sv32);
                self.finish_result();
            }
            BytesReadU32Be => {
                let Some(_) = self.some_none(dest) else {
                    return;
                };
                self.operand_deref(&args[0]);
                self.operand_deref(&args[1]);
                self.code.call(ib + F_BYTES_READ_U32_BE);
                self.code.lset(self.t0).lset(self.sv32);
                self.code.lget(self.sv32).if_(I32);
                self.code.i32c(16).call(ib + F_ALLOC).lset(self.a1);
                self.code
                    .lget(self.a1)
                    .i32c(OPTION_SOME as i32)
                    .i32_store(0);
                self.code.lget(self.a1).lget(self.t0).i64_store(8);
                self.code.lget(self.a1);
                self.code.else_();
                self.code.i32c(8).call(ib + F_ALLOC).lset(self.a1);
                self.code
                    .lget(self.a1)
                    .i32c(OPTION_NONE as i32)
                    .i32_store(0);
                self.code.lget(self.a1);
                self.code.end();
            }
            StrTrim => {
                self.operand_deref(&args[0]);
                self.code.call(ib + F_STR_TRIM);
            }
            StrLines => {
                self.operand_deref(&args[0]);
                self.code.call(ib + F_STR_LINES);
            }
            StrParseInt => {
                let rty = self.place_ty(dest);
                let Ty::Adt(rid) = rty else {
                    self.bad("parse_int の戻り先".into());
                    return;
                };
                let TypeKind::Enum { variants } = &self.pg.p.types[rid].kind else {
                    self.bad("parse_int の戻り先".into());
                    return;
                };
                let ok = variants.iter().position(|v| v.name == "Ok").unwrap_or(0) as i32;
                let err = variants.iter().position(|v| v.name == "Err").unwrap_or(1) as i32;
                self.operand_deref(&args[0]);
                self.code.call(ib + F_STR_PARSE_INT);
                self.code.lset(self.t0).lset(self.a1);
                self.code.i32c(16).call(ib + F_ALLOC).lset(self.a0);
                self.code.lget(self.a1).if_(VOID);
                self.code.lget(self.a0).i32c(ok).i32_store(0);
                self.code.lget(self.a0).lget(self.t0).i64_store(8);
                self.code.else_();
                self.code.lget(self.a0).i32c(err).i32_store(0);
                self.code.lget(self.a0).i32c(0).i32_store(8);
                self.code.end();
                self.code.lget(self.a0);
            }
            ListSumInt => {
                // 評価器と同じ: 先頭から順に検査つきで足し、あふれたら停止。
                let Some(over) = self.pg.kind_site(stop, StopKind::Overflow) else {
                    self.bad("List.sum の停止地点".into());
                    return;
                };
                self.operand_deref(&args[0]);
                self.code.lset(self.a0);
                self.code.i64c(0).lset(self.t0).i32c(0).lset(self.a1);
                self.code.block(VOID).loop_(VOID);
                self.code
                    .lget(self.a1)
                    .lget(self.a0)
                    .i32_load(0)
                    .i32_ge_u()
                    .br_if(1);
                self.code
                    .lget(self.a0)
                    .i32_load(8)
                    .lget(self.a1)
                    .i32c(3)
                    .i32_shl()
                    .i32_add()
                    .i64_load(0)
                    .lset(self.t1);
                self.code
                    .lget(self.t0)
                    .lget(self.t1)
                    .i64_add()
                    .lset(self.t2);
                self.code
                    .lget(self.t0)
                    .lget(self.t2)
                    .i64_xor()
                    .lget(self.t1)
                    .lget(self.t2)
                    .i64_xor()
                    .i64_and()
                    .i64c(0)
                    .i64_lt_s();
                self.code.if_(VOID);
                // 桁あふれは、評価器と同じ `Overflow` の停止（呼び出しの地点の種類は `StackExhausted`）。
                self.stop_to(over, cleanup, 3);
                self.code.end();
                self.code.lget(self.t2).lset(self.t0);
                self.code
                    .lget(self.a1)
                    .i32c(1)
                    .i32_add()
                    .lset(self.a1)
                    .br(0);
                self.code.end().end();
                self.code.lget(self.t0);
            }
            Compare(op) => {
                let t = self.operand_deref(&args[0]);
                self.code.lset(self.a0);
                self.operand_deref(&args[1]);
                self.code.lset(self.a1);
                if !is_heap(&t) {
                    self.bad(format!("Compare の {t:?}"));
                    return;
                }
                let tid = self.pg.tys.id(&t);
                match op {
                    BinOp::Eq | BinOp::Ne => {
                        self.code
                            .lget(self.a0)
                            .lget(self.a1)
                            .call(self.pg.f_eq(tid));
                        if op == BinOp::Ne {
                            self.code.i32_eqz();
                        }
                    }
                    _ => {
                        self.code
                            .lget(self.a0)
                            .lget(self.a1)
                            .call(self.pg.f_cmp(tid))
                            .lset(self.sv32);
                        let c = self.sv32;
                        match op {
                            BinOp::Lt => {
                                self.code.lget(c).i32c(-1).i32_eq();
                            }
                            BinOp::Gt => {
                                self.code.lget(c).i32c(1).i32_eq();
                            }
                            BinOp::Le => {
                                self.code
                                    .lget(c)
                                    .i32c(-1)
                                    .i32_eq()
                                    .lget(c)
                                    .i32_eqz()
                                    .i32_or();
                            }
                            _ => {
                                self.code
                                    .lget(c)
                                    .i32c(1)
                                    .i32_eq()
                                    .lget(c)
                                    .i32_eqz()
                                    .i32_or();
                            }
                        }
                    }
                }
            }
            UiText => {
                self.operand(&args[0], true);
                self.code.lset(self.a0);
                self.code
                    .lget(self.a0)
                    .i32c(8)
                    .i32_add()
                    .lget(self.a0)
                    .i32_load(0)
                    .call(self.pg.hi("node_text"));
                let tid = self.pg.tys.id(&Ty::Str);
                self.code
                    .i32c(tid as i32)
                    .lget(self.a0)
                    .call(self.pg.f_drop());
            }
            ConsoleLog => {
                // `console.log` は非 UI の入口の境界だけ（host の `log(text)` へ渡す。UI／フルスタックの Wasm では未対応）。
                if !self.pg.opts.boundary {
                    self.bad("console.log（UI・フルスタックの Wasm 出力）".into());
                    return;
                }
                let t = self.operand_deref(&args[0]);
                match t {
                    Ty::Int => {
                        self.code.call(self.pg.f_int_str());
                    }
                    Ty::Bool => {
                        self.code.call(self.pg.f_bool_str());
                    }
                    Ty::Str => {
                        self.code.call(ib + F_STR_CLONE);
                    }
                    Ty::Float => {
                        // Wasm の中だけで最短表記を作る（host の助けなし。ADR 0042 確認事項 4）。評価器・JS 出力と同じ文字列。
                        self.code.call(self.pg.sh(super::show::E_SINK_BEGIN));
                        self.code.call(self.pg.sh(super::show::E_SHOW_FLOAT));
                        self.code.call(self.pg.sh(super::show::E_SINK_END));
                    }
                    Ty::Unit => {
                        // 評価器・JS 出力と同じ `()`。値は持たないので、出力先へ 2 文字だけ渡す。
                        self.code.call(self.pg.sh(super::show::E_SINK_BEGIN));
                        for b in *b"()" {
                            self.code
                                .i32c(b as i32)
                                .call(self.pg.sh(super::show::E_EMIT));
                        }
                        self.code.call(self.pg.sh(super::show::E_SINK_END));
                    }
                    other => {
                        // `Displayable` は Int・Float・Bool・Unit・String だけ。ここへ来るのは検査器を通らない型。
                        self.bad(format!(
                            "console.log の {other:?}（Int・Float・Bool・Unit・String のみ）"
                        ));
                        return;
                    }
                }
                self.code.lset(self.a0);
                self.code
                    .lget(self.a0)
                    .i32c(8)
                    .i32_add()
                    .lget(self.a0)
                    .i32_load(0)
                    .call(self.pg.hi("log"));
                // host の失敗（例外・Promise・不正な UTF-8）は戻り値 1。表示した文字列を破棄したうえで、通常の実行を続けず cleanup へ進む
                // （JS 出力の `hostLog` が false のとき cleanup へ進むのと同じ。ホストの失敗として報告するのは host のローダー）。
                self.code.lset(self.a1);
                let tid = self.pg.tys.id(&Ty::Str);
                self.code
                    .i32c(tid as i32)
                    .lget(self.a0)
                    .call(self.pg.f_drop());
                self.code.lget(self.a1).if_(VOID);
                self.set_stop(stop);
                self.jump(cleanup, 1);
                self.code.end();
                self.jump(next, 0);
                return;
            }
            UiDisplay => {
                let t = self.operand_deref(&args[0]);
                match t {
                    Ty::Int => {
                        self.code.call(self.pg.f_int_str());
                    }
                    Ty::Bool => {
                        self.code.call(self.pg.f_bool_str());
                    }
                    Ty::Str => {
                        self.code.call(ib + F_STR_CLONE);
                    }
                    other => {
                        self.bad(format!("ui.display の {other:?}（Int・Bool・String のみ。Float の文字列化は後続段）"));
                        return;
                    }
                }
            }
            UiElement => {
                let tag_ty = self.op_ty(&args[0]);
                self.operand(&args[0], true);
                self.code.lset(self.a1);
                self.code.lget(self.a1).i32_load(0).lset(self.a0);
                self.code
                    .i32c(self.pg.tys.id(&tag_ty) as i32)
                    .lget(self.a1)
                    .call(self.pg.f_drop());
                self.operand(&args[1], true);
                self.code.call(self.pg.f_feed_attrs());
                self.operand(&args[2], true);
                self.code.call(self.pg.f_feed_kids());
                self.code.lget(self.a0).call(self.pg.hi("el_end"));
            }
            UiFragment => {
                self.operand(&args[0], true);
                self.code.call(self.pg.f_feed_kids());
                self.code.call(self.pg.hi("frag_end"));
            }
            UiAttrId | UiAttrClassName | UiAttrTitle | UiAttrLabelFor | UiAttrName
            | UiAttrPlaceholder | UiAttrValue | UiAttrHref => {
                let key = super::ui::str_key(b).unwrap();
                let st = self.op_ty(&args[0]);
                self.operand(&args[0], true);
                self.code.lset(self.a0);
                self.code
                    .i32c(key)
                    .lget(self.a0)
                    .i32c(8)
                    .i32_add()
                    .lget(self.a0)
                    .i32_load(0)
                    .call(self.pg.hi("attr_str"));
                self.code
                    .i32c(self.pg.tys.id(&st) as i32)
                    .lget(self.a0)
                    .call(self.pg.f_drop());
            }
            UiAttrDisabled | UiAttrChecked | UiAttrRequired => {
                let key = super::ui::bool_key(b).unwrap();
                self.code.i32c(key);
                self.operand_deref(&args[0]);
                self.code.call(self.pg.hi("attr_bool"));
            }
            UiAttrInputKind => {
                let kt = self.op_ty(&args[0]);
                self.operand(&args[0], true);
                self.code.lset(self.a1);
                self.code.lget(self.a1).i32_load(0).lset(self.a0);
                self.code
                    .i32c(self.pg.tys.id(&kt) as i32)
                    .lget(self.a1)
                    .call(self.pg.f_drop());
                self.code.lget(self.a0).call(self.pg.hi("attr_kind"));
            }
            UiOnClick | UiOnSubmit => {
                let et = self.op_ty(&args[0]);
                self.code
                    .i32c(i32::from(b == UiOnSubmit))
                    .i32c(self.pg.tys.id(&et) as i32);
                self.operand(&args[0], true);
                self.code.call(self.pg.hi("attr_event"));
            }
            UiOnInput | UiOnCheck => {
                let mt = self.op_ty(&args[0]);
                let ft = field_tys(self.pg.p, &mt, None);
                let Some(fnty) = ft.first() else {
                    self.bad("変換関数の入れ物".into());
                    return;
                };
                self.operand(&args[0], true);
                self.code.lset(self.a1);
                self.code.lget(self.a1).i32_load(8).lset(self.a0);
                self.code.lget(self.a1).i32c(0).i32_store(8);
                self.code
                    .i32c(self.pg.tys.id(&mt) as i32)
                    .lget(self.a1)
                    .call(self.pg.f_drop());
                self.code
                    .i32c(i32::from(b == UiOnCheck))
                    .i32c(self.pg.tys.id(fnty) as i32)
                    .lget(self.a0)
                    .call(self.pg.hi("attr_fn"));
            }
            UiUrl => {
                // 検査は host（JS 出力と同じ `uiUrlErr`）。合格した文字列はそのまま `Url` になる。
                let rty = self.place_ty(dest);
                let Ty::Adt(rid) = rty else {
                    self.bad("ui.url の戻り先".into());
                    return;
                };
                let TypeKind::Enum { variants } = &self.pg.p.types[rid].kind else {
                    self.bad("ui.url の戻り先".into());
                    return;
                };
                let ok = variants.iter().position(|v| v.name == "Ok").unwrap_or(0) as i32;
                let err = variants.iter().position(|v| v.name == "Err").unwrap_or(1) as i32;
                let st = self.op_ty(&args[0]);
                self.operand(&args[0], true);
                self.code.lset(self.a0);
                self.code
                    .lget(self.a0)
                    .i32c(8)
                    .i32_add()
                    .lget(self.a0)
                    .i32_load(0)
                    .call(self.pg.hi("url_check"))
                    .lset(self.a1);
                self.code.lget(self.a1).i32c(0).i32_lt_s().if_(I32);
                // 合格: Ok(Url)
                self.code.i32c(16).call(ib + F_ALLOC).lset(self.sv32);
                self.code.lget(self.sv32).i32c(ok).i32_store(0);
                self.code.lget(self.sv32).lget(self.a0).i32_store(8);
                self.code.lget(self.sv32);
                self.code.else_();
                // 不合格: 文字列を破棄して Err(UiError)
                self.code
                    .i32c(self.pg.tys.id(&st) as i32)
                    .lget(self.a0)
                    .call(self.pg.f_drop());
                self.code.i32c(8).call(ib + F_ALLOC).lset(self.a0);
                self.code.lget(self.a0).lget(self.a1).i32_store(0);
                self.code.i32c(16).call(ib + F_ALLOC).lset(self.sv32);
                self.code.lget(self.sv32).i32c(err).i32_store(0);
                self.code.lget(self.sv32).lget(self.a0).i32_store(8);
                self.code.lget(self.sv32);
                self.code.end();
            }
            ClientFetch | ClientFetchAuth => {
                let auth = b == ClientFetchAuth;
                let ri = if auth { 2 } else { 1 };
                if args.len() != ri + 2 {
                    self.bad(format!("{b:?} の引数の個数"));
                    return;
                }
                let req_ty = self.op_ty(&args[ri]);
                let fn_ty = self.op_ty(&args[ri + 1]);
                let Some(site) = self.pg.client.site(&req_ty, &fn_ty) else {
                    self.bad("client.fetch の発行地点".into());
                    return;
                };
                // 要求を 1 組の入れ物へ入れる（host が型記述子で読み、入れ物の破棄は host の待ち行列が行う）。
                self.code.i32c(16).call(ib + F_ALLOC).lset(self.u0);
                self.code.lget(self.u0).i32c(0).i32_store(0);
                if vt(&req_ty).is_some() {
                    self.code.lget(self.u0);
                    self.operand(&args[ri], true);
                    store_op(&mut self.code, &req_ty, 8);
                } else {
                    self.operand(&args[ri], true);
                }
                self.code.i32c(site as i32);
                self.operand_deref(&args[0]);
                if auth {
                    self.operand_deref(&args[1]);
                } else {
                    self.code.i32c(0);
                }
                self.code.lget(self.u0);
                self.operand(&args[ri + 1], true);
                self.code.call(self.pg.hi("fetch"));
                self.code.call(self.pg.f_drain());
                self.jump(next, 0);
                return;
            }
            UiUnmount => {
                self.operand(&args[0], true);
                self.code.call(self.pg.hi("unmount"));
                self.code.call(self.pg.f_drain());
                self.jump(next, 0);
                return;
            }
            UiMount | ClientMount => {
                let client = b == ClientMount;
                let mty = self.op_ty(&args[1]);
                let pty = self.op_ty(&args[2]);
                let slot_ty = Ty::Tuple(vec![mty.clone()]);
                let ftys = field_tys(self.pg.p, &pty, None);
                if ftys.len() != 2 || vt(&mty).is_none() {
                    self.bad("ui.mount の model・program の型".into());
                    return;
                }
                // `client.mount` の program は `{ program: UiProgram, effect }`、`ui.mount` は `{ view, update }`。
                let ptys = if client {
                    field_tys(self.pg.p, &ftys[0], None)
                } else {
                    ftys.clone()
                };
                if ptys.len() != 2 {
                    self.bad("ui.mount の program の型".into());
                    return;
                }
                let (vtid, utid) = (
                    self.pg.tys.id(&ptys[0]) as i32,
                    self.pg.tys.id(&ptys[1]) as i32,
                );
                let (ptid, stid) = (self.pg.tys.id(&pty) as i32, self.pg.tys.id(&slot_ty) as i32);
                // 効果フック（`client.mount` だけ）: 関数値の型と、その第 2 引数（イベントの型 `E`）。
                let (eftid, etid) = if client {
                    let Ty::FnRef(eps, _) = &ftys[1] else {
                        self.bad("client.mount の effect の型".into());
                        return;
                    };
                    let Some(ety) = eps.get(1) else {
                        self.bad("client.mount の effect の型".into());
                        return;
                    };
                    (self.pg.tys.id(&ftys[1]) as i32, self.pg.tys.id(ety) as i32)
                } else {
                    (0, 0)
                };
                let rty = self.place_ty(dest);
                let Ty::Adt(rid) = rty else {
                    self.bad("ui.mount の戻り先".into());
                    return;
                };
                let TypeKind::Enum { variants } = &self.pg.p.types[rid].kind else {
                    self.bad("ui.mount の戻り先".into());
                    return;
                };
                let ok = variants.iter().position(|v| v.name == "Ok").unwrap_or(0) as i32;
                let err = variants.iter().position(|v| v.name == "Err").unwrap_or(1) as i32;
                // root は先に取り出す（view が停止したときも、成功した描画でも、host に一度だけ渡す）。
                self.operand(&args[0], true);
                self.code.lset(self.u4);
                // model を入れる 1 組の入れ物（`&mut Model` は欄の番地）。
                self.code.i32c(16).call(ib + F_ALLOC).lset(self.u0);
                self.code.lget(self.u0).i32c(0).i32_store(0);
                self.code.lget(self.u0);
                self.operand(&args[1], true);
                store_op(&mut self.code, &mty, 8);
                // program から view・update（と効果）を取り出し、入れ物（空の欄）は解放する。
                self.operand(&args[2], true);
                self.code.lset(self.u1);
                if client {
                    // `ClientProgram { program, effect }`: 内側の `UiProgram` の入れ物（u5）も空にして解放する。
                    self.code.lget(self.u1).i32_load(8).lset(self.u5);
                    self.code.lget(self.u1).i32_load(16).lset(self.u6);
                    self.code.lget(self.u5).i32_load(8).lset(self.u2);
                    self.code.lget(self.u5).i32_load(16).lset(self.u3);
                    self.code.lget(self.u5).i32c(0).i32_store(8);
                    self.code.lget(self.u5).i32c(0).i32_store(16);
                    self.code.lget(self.u1).i32c(0).i32_store(8);
                    self.code.lget(self.u1).i32c(0).i32_store(16);
                    self.code
                        .i32c(self.pg.tys.id(&ftys[0]) as i32)
                        .lget(self.u5)
                        .call(self.pg.f_drop());
                } else {
                    self.code.lget(self.u1).i32_load(8).lset(self.u2);
                    self.code.lget(self.u1).i32_load(16).lset(self.u3);
                    self.code.lget(self.u1).i32c(0).i32_store(8);
                    self.code.lget(self.u1).i32c(0).i32_store(16);
                }
                self.code.i32c(ptid).lget(self.u1).call(self.pg.f_drop());
                // 初回の view（`&model`）。
                self.code
                    .lget(self.u2)
                    .lget(self.u0)
                    .i32c(8)
                    .i32_add()
                    .call(self.pg.f_disp(vtid as u32))
                    .lset(self.sv32);
                self.code.gget(G_STOP).if_(VOID);
                self.code.i32c(stid).lget(self.u0).call(self.pg.f_drop());
                self.code.i32c(vtid).lget(self.u2).call(self.pg.f_drop());
                self.code.i32c(utid).lget(self.u3).call(self.pg.f_drop());
                if client {
                    self.code.i32c(eftid).lget(self.u6).call(self.pg.f_drop());
                }
                self.code.lget(self.u4).call(self.pg.hi("abort"));
                self.code.call(self.pg.f_drain());
                self.jump(cleanup, 1);
                self.code.end();
                self.code
                    .lget(self.u4)
                    .lget(self.sv32)
                    .lget(self.u0)
                    .lget(self.u2)
                    .lget(self.u3);
                if client {
                    self.code
                        .lget(self.u6)
                        .i32c(vtid)
                        .i32c(utid)
                        .i32c(eftid)
                        .i32c(etid)
                        .i32c(stid)
                        .call(self.pg.hi("client_mount"));
                } else {
                    self.code
                        .i32c(vtid)
                        .i32c(utid)
                        .i32c(stid)
                        .call(self.pg.hi("mount"));
                }
                self.code.lset(self.a1);
                self.code.call(self.pg.f_drain());
                // Result を作る（失敗は `-(UiError の腕 + 1)`）。
                self.code.lget(self.a1).i32c(0).i32_lt_s().if_(I32);
                self.code.i32c(8).call(ib + F_ALLOC).lset(self.a0);
                self.code
                    .lget(self.a0)
                    .i32c(0)
                    .lget(self.a1)
                    .i32_sub()
                    .i32c(1)
                    .i32_sub()
                    .i32_store(0);
                self.code.i32c(16).call(ib + F_ALLOC).lset(self.sv32);
                self.code.lget(self.sv32).i32c(err).i32_store(0);
                self.code.lget(self.sv32).lget(self.a0).i32_store(8);
                self.code.lget(self.sv32);
                self.code.else_();
                self.code.i32c(16).call(ib + F_ALLOC).lset(self.sv32);
                self.code.lget(self.sv32).i32c(ok).i32_store(0);
                self.code.lget(self.sv32).lget(self.a1).i32_store(8);
                self.code.lget(self.sv32);
                self.code.end();
            }
            CellNew | SharedNew => {
                // `Cell<T>` は `[0][中身]`、`Shared<X>` は `[参照数 1][中身]`。中身を先に作ってからブロックを確保する。
                if args.len() != 1 {
                    self.bad(format!("{b:?} の引数の個数"));
                    return;
                }
                let it = self.op_ty(&args[0]);
                self.operand(&args[0], true);
                let sv = self.spill(&it);
                self.code.i32c(16).call(ib + F_ALLOC).lset(self.a1);
                self.code
                    .lget(self.a1)
                    .i32c(if b == SharedNew { 1 } else { 0 })
                    .i32_store(0);
                if let Some(sv) = sv {
                    self.code.lget(self.a1).lget(sv);
                    store_op(&mut self.code, &it, 8);
                }
                self.code.lget(self.a1);
            }
            SharedGet | SharedSet => {
                let want = if b == SharedGet { 1 } else { 2 };
                if args.len() != want {
                    self.bad(format!("{b:?} の引数の個数"));
                    return;
                }
                let st = self.operand_deref(&args[0]);
                let Ty::Shared(inner) = st else {
                    self.bad(format!("{b:?} の受け手の型"));
                    return;
                };
                let Ty::Cell(t) = *inner else {
                    self.bad(format!("{b:?} の受け手の型"));
                    return;
                };
                // 受け手 `Shared` のブロックの中身（`Cell` のブロック）の番地。
                self.code.i32_load(8).lset(self.a0);
                if b == SharedGet {
                    if is_heap(&t) {
                        self.bad("Shared.get の中身が所有値".into());
                        return;
                    }
                    load_slot(&mut self.code, &t, self.a0, 8);
                } else {
                    self.operand(&args[1], true);
                    let sv = self.spill(&t);
                    // 古い値は、新しい値を書いてから破棄する。
                    if is_heap(&t) {
                        self.code.lget(self.a0).i32_load(8).lset(self.a1);
                    }
                    if let Some(sv) = sv {
                        self.code.lget(self.a0).lget(sv);
                        store_op(&mut self.code, &t, 8);
                    }
                    if is_heap(&t) {
                        self.code.lget(self.a1);
                        self.drop_call(&t);
                    }
                }
            }
            CtEq => {
                // 評価器と同じ: 長さが違えば false。同じ長さなら全バイトを見て（早期終了なし）差の OR を取る（定数時間性を保つ）。
                if args.len() != 2 {
                    self.bad(format!("{b:?} の引数の個数"));
                    return;
                }
                let (a0, a1, m3, m4) = (self.a0, self.a1, self.m3, self.m4);
                self.operand_deref(&args[0]);
                self.code.lset(a0);
                self.operand_deref(&args[1]);
                self.code.lset(a1);
                self.code
                    .lget(a0)
                    .i32_load(0)
                    .lget(a1)
                    .i32_load(0)
                    .i32_eq()
                    .if_(I32);
                self.code.i32c(0).lset(m3).i32c(0).lset(m4);
                self.code.block(VOID).loop_(VOID);
                self.code.lget(m3).lget(a0).i32_load(0).i32_ge_u().br_if(1);
                self.code
                    .lget(m4)
                    .lget(a0)
                    .i32_load(8)
                    .lget(m3)
                    .i32_add()
                    .i32_load8_u(0)
                    .lget(a1)
                    .i32_load(8)
                    .lget(m3)
                    .i32_add()
                    .i32_load8_u(0)
                    .i32_xor()
                    .i32_or()
                    .lset(m4);
                self.code.lget(m3).i32c(1).i32_add().lset(m3);
                self.code.br(0);
                self.code.end().end();
                self.code.lget(m4).i32_eqz();
                self.code.else_();
                self.code.i32c(0);
                self.code.end();
            }
            IntAshr => {
                // 量の範囲（0..64）は lowering が検査済み。Wasm の `i64.shr_s` も量を下位 6 ビットで丸める。
                self.operand_deref(&args[0]);
                self.operand_deref(&args[1]);
                self.code.i64_shr_s();
            }
            IntRotl | IntRotr | IntRotr32 => {
                // 評価器と同じ意味: 幅が 32 なら 32 ビットで回して非負に零拡張、それ以外は 64 ビット。
                // 量は下位ビット（`i32/i64.rotl/rotr` は量を幅で丸める。負も 2 の補数）。
                let (t0, t1, t2) = (self.t0, self.t1, self.t2);
                let want = if b == IntRotr32 { 2 } else { 3 };
                if args.len() != want {
                    self.bad(format!("{b:?} の引数の個数"));
                    return;
                }
                self.operand_deref(&args[0]);
                self.code.lset(t0);
                self.operand_deref(&args[1]);
                self.code.lset(t1);
                let left = b == IntRotl;
                let wide32 = |s: &mut Self| {
                    s.code.lget(t0).i32_wrap_i64().lget(t1).i32_wrap_i64();
                    if left {
                        s.code.i32_rotl();
                    } else {
                        s.code.i32_rotr();
                    }
                    s.code.i64_extend_i32_u();
                };
                if b == IntRotr32 {
                    wide32(self);
                } else {
                    self.operand_deref(&args[2]);
                    self.code.lset(t2);
                    self.code.lget(t2).i64c(32).i64_eq().if_(I64);
                    wide32(self);
                    self.code.else_();
                    self.code.lget(t0).lget(t1);
                    if left {
                        self.code.i64_rotl();
                    } else {
                        self.code.i64_rotr();
                    }
                    self.code.end();
                }
            }
            FloatToBits => {
                self.operand_deref(&args[0]);
                self.code.i64_reinterpret_f64();
            }
            FloatFromBits => {
                self.operand_deref(&args[0]);
                self.code.f64_reinterpret_i64();
            }
            other => {
                self.bad(format!("組み込み {other:?}"));
                return;
            }
        }
        self.store_place(dest, true);
        if matches!(
            b,
            ListSumInt
                | CellNew
                | SharedNew
                | ListPush
                | BytesPush
                | StrLines
                | StrAsBytes
                | BytesExtend
                | BytesConcat
                | BytesPushU16Be
                | BytesPushU32Be
                | BytesPushU64Be
                | BytesPushU32Le
                | BytesFromList
                | BytesSlice
                | ListMap
                | ListMin
                | ListMax
                | ListFind
                | ListMaxBy
                | ListMinBy
                | OptMap
                | ResMap
                | ResMapErr
        ) {
            self.after_call(next, cleanup, stop);
        } else {
            self.jump(next, 0);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn checked(
        &mut self,
        op: ArithOp,
        a: &Operand,
        b: &Operand,
        dest: &Place,
        next: BlockId,
        stop: StopId,
        cleanup: BlockId,
    ) {
        let (t0, t1, t2) = (self.t0, self.t1, self.t2);
        self.operand_deref(a);
        self.code.lset(t0);
        self.operand_deref(b);
        self.code.lset(t1);
        let bin = |g: &mut Self, byte: u8, x: u32, y: u32| {
            g.code.lget(x).lget(y).raw(&[byte]);
        };
        if matches!(op, ArithOp::Add | ArithOp::Sub | ArithOp::Mul) {
            bin(self, [0x7C, 0x7D, 0x7E][op as usize], t0, t1);
            self.code.lset(t2);
        }
        match op {
            ArithOp::Add => {
                bin(self, 0x85, t0, t2);
                bin(self, 0x85, t1, t2);
                self.code.i64_and().i64c(0).i64_lt_s();
            }
            ArithOp::Sub => {
                bin(self, 0x85, t0, t1);
                bin(self, 0x85, t0, t2);
                self.code.i64_and().i64c(0).i64_lt_s();
            }
            ArithOp::Mul => {
                self.code.lget(t0).i64c(-1).i64_eq().if_(I32);
                self.code.lget(t1).i64c(i64::MIN).i64_eq();
                self.code.else_();
                self.code.lget(t0).i64c(0).i64_ne().if_(I32);
                bin(self, 0x7F, t2, t0);
                self.code.lget(t1).i64_ne();
                self.code.else_().i32c(0).end();
                self.code.end();
            }
            ArithOp::Div | ArithOp::Rem => {
                self.code.lget(t1).i64_eqz();
                self.code
                    .lget(t0)
                    .i64c(i64::MIN)
                    .i64_eq()
                    .lget(t1)
                    .i64c(-1)
                    .i64_eq()
                    .i32_and()
                    .i32_or();
            }
            ArithOp::Shl | ArithOp::Shr => {
                self.code.lget(t1).i64c(63).i64_gt_u();
            }
        }
        self.code.if_(VOID);
        self.stop_to(stop, cleanup, 1);
        self.code.else_();
        match op {
            ArithOp::Div => bin(self, 0x7F, t0, t1),
            ArithOp::Rem => bin(self, 0x81, t0, t1),
            ArithOp::Shl => bin(self, 0x86, t0, t1),
            ArithOp::Shr => bin(self, 0x88, t0, t1),
            _ => {
                self.code.lget(t2);
            }
        }
        self.store_place(dest, false);
        self.jump(next, 1);
        self.code.end();
    }

    // ---- 関数全体 ----

    pub fn run(mut self) -> (FnOut, Vec<String>) {
        let f = self.f;
        // 値の型を持つ引数、その後ろに非引数の局所、その後ろに作業用の局所。
        let mut addressed = vec![false; f.locals.len()];
        for b in &f.blocks {
            for s in &b.stmts {
                if let Stmt::Assign(_, Rvalue::Ref(p) | Rvalue::RefMut(p)) = s {
                    if p.proj.is_empty() && !is_borrow_ty(&f.locals[p.base].ty) {
                        addressed[p.base] = true;
                    }
                }
            }
        }
        let mut params = vec![];
        let mut next = 0u32;
        let mut loc = vec![Loc::No; f.locals.len()];
        let mut frame = 0u32;
        let mut param_locs = vec![];
        for &l in &f.params {
            if let Err(e) = check_local_ty(self.pg.p, &f.locals[l].ty, &mut vec![]) {
                self.errs.push(format!(
                    "{} 引数 _{l}: {e} は段 4 の対象外（出力先 wasm）",
                    self.name
                ));
            }
            if let Some(t) = vt(&f.locals[l].ty) {
                params.push(t);
                param_locs.push((l, next));
                if !addressed[l] {
                    loc[l] = Loc::W(next);
                }
                next += 1;
            }
        }
        for (l, a) in addressed.iter().enumerate() {
            if *a && vt(&f.locals[l].ty).is_some() {
                loc[l] = Loc::Frame(frame);
                frame += 8;
            }
        }
        let mut decl: Vec<u8> = vec![];
        for (l, lc) in f.locals.iter().enumerate() {
            if let Err(e) = check_local_ty(self.pg.p, &lc.ty, &mut vec![]) {
                self.errs.push(format!(
                    "{} 局所 _{l} `{}`: {e} は段 4 の対象外（出力先 wasm）",
                    self.name, lc.name
                ));
                continue;
            }
            if matches!(loc[l], Loc::No) && !f.params.contains(&l) && !addressed[l] {
                if let Some(t) = vt(&lc.ty) {
                    loc[l] = Loc::W(next);
                    next += 1;
                    decl.push(t);
                }
            }
        }
        let mut alloc = |t: u8, decl: &mut Vec<u8>| {
            let i = next;
            next += 1;
            decl.push(t);
            i
        };
        self.t0 = alloc(I64, &mut decl);
        self.t1 = alloc(I64, &mut decl);
        self.t2 = alloc(I64, &mut decl);
        self.pc = alloc(I32, &mut decl);
        self.sa = alloc(I32, &mut decl);
        self.a0 = alloc(I32, &mut decl);
        self.a1 = alloc(I32, &mut decl);
        self.sv32 = alloc(I32, &mut decl);
        self.sv64 = alloc(I64, &mut decl);
        self.svf = alloc(F64, &mut decl);
        self.fp = alloc(I32, &mut decl);
        self.u0 = alloc(I32, &mut decl);
        self.u1 = alloc(I32, &mut decl);
        self.u2 = alloc(I32, &mut decl);
        self.u3 = alloc(I32, &mut decl);
        self.u4 = alloc(I32, &mut decl);
        self.u5 = alloc(I32, &mut decl);
        self.u6 = alloc(I32, &mut decl);
        self.m0 = alloc(I32, &mut decl);
        self.m1 = alloc(I32, &mut decl);
        self.m2 = alloc(I32, &mut decl);
        self.m3 = alloc(I32, &mut decl);
        self.m4 = alloc(I32, &mut decl);
        self.m5 = alloc(I32, &mut decl);
        self.loc = loc;
        self.frame = frame;
        let results: Vec<u8> = vt(&f.ret).into_iter().collect();
        let n = f.blocks.len();
        // 前置き: 枠の確保。
        if frame > 0 {
            self.code
                .gget(G_SP)
                .i32c(frame as i32)
                .i32_sub()
                .lset(self.fp);
            self.code
                .lget(self.fp)
                .gget(G_STACK_LO)
                .i32_lt_u()
                .if_(VOID)
                .unreachable()
                .end();
            self.code.lget(self.fp).gset(G_SP);
            self.code
                .lget(self.fp)
                .i32c(0)
                .i32c(frame as i32)
                .memory_fill();
            for (l, w) in &param_locs {
                if let Loc::Frame(o) = self.loc[*l] {
                    let t = f.locals[*l].ty.clone();
                    self.code.lget(self.fp).lget(*w);
                    store_op(&mut self.code, &t, o);
                }
            }
        }
        self.code.loop_(VOID);
        for _ in 0..n {
            self.code.block(VOID);
        }
        let targets: Vec<u32> = (0..n as u32).collect();
        self.code.lget(self.pc).br_table(&targets, n as u32 - 1);
        for (k, bl) in f.blocks.iter().enumerate() {
            self.code.end();
            self.bb = k;
            self.depth = (n - 1 - k) as u32;
            for s in &bl.stmts {
                self.stmt(s);
            }
            self.term(&bl.term);
        }
        self.code.end();
        self.code.unreachable();
        let mut body = vec![];
        let mut runs: Vec<(u32, u8)> = vec![];
        for t in decl {
            match runs.last_mut() {
                Some((c, ty)) if *ty == t => *c += 1,
                _ => runs.push((1, t)),
            }
        }
        uleb(&mut body, runs.len() as u64);
        for (c, t) in runs {
            uleb(&mut body, c as u64);
            body.push(t);
        }
        body.extend(&self.code.b);
        body.push(0x0B);
        (
            FnOut {
                params,
                results,
                body,
            },
            self.errs,
        )
    }
}

/// 型が利用者の構造体を（入れ子の中にも）含むか。
fn has_struct(p: &Program, t: &Ty, seen: &mut Vec<TypeId>) -> bool {
    match t {
        Ty::Adt(id) => {
            if seen.contains(id) {
                return false;
            }
            seen.push(*id);
            match &p.types[*id].kind {
                TypeKind::Struct { .. } => true,
                TypeKind::Enum { variants } => variants
                    .iter()
                    .flat_map(|v| v.fields.iter())
                    .any(|f| has_struct(p, f, seen)),
            }
        }
        Ty::Tuple(ts) => ts.iter().any(|x| has_struct(p, x, seen)),
        Ty::List(e) | Ty::Ref(e) | Ty::MutRef(e) => has_struct(p, e, seen),
        _ => false,
    }
}

/// `List.min`／`max`／`max_by`／`min_by` の比較（`slot_cmp`）が扱える型（評価器の `cmp_val` と同じ範囲）。
fn cmp_ok(t: &Ty) -> bool {
    match t {
        Ty::Int | Ty::Float | Ty::Bool | Ty::Str | Ty::Bytes => true,
        Ty::List(e) => cmp_ok(e),
        Ty::Tuple(ts) => ts.iter().all(cmp_ok),
        _ => false,
    }
}

// `Option.ok_or`／`Result.ok` は、`Some`／`Ok` のブロックを同じ配置のまま使い回す（タグ 0 の腕の中身は同じ位置・同じ型）。
const _: () = assert!(OPTION_SOME == RESULT_OK);
