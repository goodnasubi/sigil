use crate::ast as a;
use crate::check::{ResKind, Resolved, Ty as CTy};
use crate::exec::StopKind;
use crate::ir::{self, AggKind, ArithOp, Builtin, Callee, Const, Operand, Place, Rvalue, Term};
use std::collections::HashMap;

use super::{
    addr, bail, int_lit, needs_drop, peel, strip, trivial, Arm, Fb, Mono, L, MAX_INSTANCES,
    MAX_TYPE_DEPTH, R,
};

fn cmp_op(op: a::BinOp) -> ir::BinOp {
    match op {
        a::BinOp::Add => ir::BinOp::Add,
        a::BinOp::Sub => ir::BinOp::Sub,
        a::BinOp::Mul => ir::BinOp::Mul,
        a::BinOp::Div => ir::BinOp::Div,
        a::BinOp::Rem => ir::BinOp::Rem,
        a::BinOp::Eq => ir::BinOp::Eq,
        a::BinOp::Ne => ir::BinOp::Ne,
        a::BinOp::Lt => ir::BinOp::Lt,
        a::BinOp::Le => ir::BinOp::Le,
        a::BinOp::Gt => ir::BinOp::Gt,
        a::BinOp::Ge => ir::BinOp::Ge,
        a::BinOp::And | a::BinOp::Or => ir::BinOp::Eq,
        a::BinOp::BitAnd => ir::BinOp::BitAnd,
        a::BinOp::BitOr => ir::BinOp::BitOr,
        a::BinOp::BitXor => ir::BinOp::BitXor,
        a::BinOp::Shl | a::BinOp::Shr => unreachable!("shift is arith"),
    }
}

// ---- 式 ----

impl<'a> L<'a> {
    fn moved(&self, e: &a::Expr) -> bool {
        self.t.moves.contains(&addr(e)) || self.t.moves.contains(&addr(strip(e)))
    }

    fn place_op(&self, e: &a::Expr, p: &Place, ty: &ir::Ty) -> Operand {
        if self.moved(e) && !trivial(ty) {
            Operand::Move(p.clone())
        } else {
            Operand::Copy(p.clone())
        }
    }

    fn variant_unit(&mut self, ty: &ir::Ty, name: &str) -> R<Operand> {
        let (tid, idx, fs) = self.variant_of(ty, name)?;
        if !fs.is_empty() {
            return bail(format!("腕 {name} は値を持つ"));
        }
        Ok(self.fresh(
            Rvalue::Aggregate(AggKind::Variant(tid, idx), vec![]),
            ty.clone(),
        ))
    }

    /// 値を持つ腕の構築子を関数の値として使うときの小さな関数（腕ごとに 1 つ）。
    fn ctor_fn(&mut self, ps: &[ir::Ty], ret: &ir::Ty, name: &str) -> R<usize> {
        let (tid, idx, _) = self.variant_of(ret, name)?;
        let key = format!("ctor:{tid}:{idx}");
        if let Some(&f) = self.checks.get(&key) {
            return Ok(f);
        }
        let fid = self.funcs.len();
        self.funcs.push(None);
        self.checks.insert(key, fid);
        let line = self.fb.line;
        let mut nfb = Fb::new(name, ret.clone(), HashMap::new(), line);
        nfb.module = self.fb.module.clone();
        let outer = std::mem::replace(&mut self.fb, nfb);
        self.start();
        let mut ops = vec![];
        for (i, t) in ps.iter().enumerate() {
            let l = self.new_local(&format!("a{i}"), t.clone());
            self.fb.params.push(l);
            if needs_drop(t) {
                self.register(l, false);
            }
            ops.push((l, t.clone()));
        }
        self.fb.scopes.push(vec![]);
        self.fb.body_base = self.fb.reg.len();
        let mut mvs = vec![];
        for (l, t) in &ops {
            mvs.push(self.mv(&Place::local(*l), t));
        }
        self.assign(
            Place::local(0),
            Rvalue::Aggregate(AggKind::Variant(tid, idx), mvs),
        );
        let epi = self.fb.epilogue;
        self.goto(epi);
        self.fb.cur = epi;
        self.drop_from(0);
        self.term(Term::Return);
        let cfb = std::mem::replace(&mut self.fb, outer);
        let f = self.finish(cfb);
        self.funcs[fid] = Some(f);
        Ok(fid)
    }

    /// 値の位置（型 `want` の値が要る所）で式を下げる。検査器は `Copyable` な値への参照を値として受理する
    /// （ADR 0011 決定 4「参照は値を表す」）が、SIR では参照と値は別の型なので、参照のままだと
    /// 評価器の読み方が消費者ごとにずれる（`List<Int>.push(r)` が `()` に見える。#870）。
    /// ここで指す先の値を一時へ読み出して実体化する。組・`Some`/`Ok`/`Err` は要素ごとに `want` を伝える
    /// （`(s, r)` を `(&mut Int, Int)` に入れるとき、借用の要素は参照のまま、値の要素だけ複写になる）。
    pub(super) fn expr_as(&mut self, e: &'a a::Expr, want: &ir::Ty) -> R<Operand> {
        match e {
            a::Expr::Paren(i) => return self.expr_as(i, want),
            a::Expr::Tuple(es) if !es.is_empty() => {
                if let ir::Ty::Tuple(ts) = want {
                    if ts.len() == es.len() {
                        let mut ops = vec![];
                        for (x, t) in es.iter().zip(ts.iter()) {
                            ops.push(self.expr_as(x, t)?);
                        }
                        return Ok(self.fresh(Rvalue::Aggregate(AggKind::Tuple, ops), want.clone()));
                    }
                }
            }
            a::Expr::Call { args, .. } if args.len() == 1 => {
                if let (Some(r), ir::Ty::Adt(tid)) = (self.t.calls.get(&addr(e)).cloned(), want) {
                    if r.kind == ResKind::Fn && matches!(r.name.as_str(), "Some" | "Ok" | "Err") {
                        if let Ok((vt, idx, fs)) = self.variant_of(want, &r.name) {
                            if vt == *tid && fs.len() == 1 {
                                let op = self.expr_as(&args[0], &fs[0])?;
                                return Ok(self.fresh(
                                    Rvalue::Aggregate(AggKind::Variant(vt, idx), vec![op]),
                                    want.clone(),
                                ));
                            }
                        }
                    }
                }
            }
            _ => {}
        }
        let op = self.expr(e)?;
        self.materialize(e, op, want)
    }

    /// 参照の型の式 `e`（下げた結果 `op`）が、参照でない型 `want` の位置に来るとき、指す先を読み出す。
    fn materialize(&mut self, e: &a::Expr, op: Operand, want: &ir::Ty) -> R<Operand> {
        if super::is_ref(want) {
            return Ok(op);
        }
        let (Operand::Copy(p0) | Operand::Move(p0)) = &op else {
            return Ok(op);
        };
        let mut p = p0.clone();
        // 式の型の記録は参照を剥がした型になりうる（`Some(r)` の束縛 `r` は `Int`）ので、下げた後の場所の型を見る。
        // 射影を持つ場所は型を引けないので、式の型の記録に従う。
        let have = if p.proj.is_empty() {
            self.fb.locals[p.base].ty.clone()
        } else {
            self.ety(e)?
        };
        if !super::is_ref(&have) {
            return Ok(op);
        }
        let mut t = have;
        while let ir::Ty::Ref(i) | ir::Ty::MutRef(i) = t {
            p = p.deref();
            t = *i;
        }
        Ok(self.fresh(Rvalue::Use(Operand::Copy(p)), t))
    }

    pub(super) fn expr(&mut self, e: &'a a::Expr) -> R<Operand> {
        match e {
            a::Expr::Int(s) => Ok(Operand::Const(Const::Int(int_lit(s)?))),
            a::Expr::Float(s) => match s.replace('_', "").parse::<f64>() {
                Ok(x) => Ok(Operand::Const(Const::Float(x))),
                Err(_) => bail(format!("Float リテラル {s}")),
            },
            a::Expr::Str(s) => Ok(Operand::Const(Const::Str(self.string(s)))),
            a::Expr::Bool(b) => Ok(Operand::Const(Const::Bool(*b))),
            a::Expr::Name(n) => {
                if let Some(b) = self.lookup(n) {
                    return Ok(self.place_op(e, &b.place, &b.ty));
                }
                if let Some((p, _)) = self.global_place(n) {
                    // 大域は `Copyable` だけなので移動の元にならない。
                    return Ok(Operand::Copy(p));
                }
                if let Some(&decl) = self.fns.get(n.as_str()) {
                    if !decl.generics.is_empty() {
                        return bail(format!("総称関数 {n} を値として使うのは未対応"));
                    }
                    let fid = self.instance(decl, HashMap::new(), vec![]);
                    return Ok(Operand::Const(Const::Fn(fid)));
                }
                let ty = self.ety(e)?;
                self.variant_unit(&ty, n)
            }
            a::Expr::Result => Ok(Operand::Copy(Place::local(0))),
            a::Expr::SelfValue => match self.fb.self_local {
                Some(l) => {
                    // メソッドの本体の `self` を値で使う（`let mut f = self;` や `consume(self)`）のは、名前の `Name` と同じく移動。
                    // 検査器は `place_path` で `self` の移動を記録している。常に複写にすると、複写は破棄の記録も fd の close もしない「写し」になり、
                    // 元の `self` が元のまま関数の終わりで破棄される（`File::close` の後に同じ fd がもう一度 close される。Issue #595）。
                    // 契約・篩型の中の `self`（読むだけ）は、検査器が移動を記録しないので、従来どおり複写になる。
                    let ty = self.fb.locals[l].ty.clone();
                    Ok(self.place_op(e, &Place::local(l), &ty))
                }
                None => bail("self の場所がない"),
            },
            a::Expr::Old(i) => match self.fb.olds.get(&addr(i)) {
                Some(&l) => Ok(Operand::Copy(Place::local(l))),
                None => bail("old の記録がない"),
            },
            a::Expr::Paren(i) => self.expr(i),
            a::Expr::Tuple(es) => {
                if es.is_empty() {
                    return Ok(Operand::Const(Const::Unit));
                }
                let ty = self.ety(e)?;
                // 組の型の要素が参照でないのに、要素の式が参照（`Copyable` な値への参照）なら、ここで値へ実体化する。
                // どの値位置（局所の関数値の引数・組み込みの引数・`Cell.new` など）を通っても組の型と中身が合う。
                if matches!(&ty, ir::Ty::Tuple(ts) if ts.len() == es.len()) {
                    return self.expr_as(e, &ty);
                }
                let mut ops = vec![];
                for x in es {
                    ops.push(self.expr(x)?);
                }
                Ok(self.fresh(Rvalue::Aggregate(AggKind::Tuple, ops), ty))
            }
            a::Expr::Unary { op, expr } => self.unary(e, *op, expr),
            a::Expr::Binary { op, lhs, rhs } => self.binary(*op, lhs, rhs),
            a::Expr::Field { expr, name } => {
                if let a::Expr::Name(tn) = strip(expr) {
                    if self.lookup(tn).is_none() && self.is_enum_name(tn) {
                        let ty = self.ety(e)?;
                        if let ir::Ty::FnRef(ps, ret) = &ty {
                            let fid = self.ctor_fn(ps, ret, name)?;
                            return Ok(Operand::Const(Const::Fn(fid)));
                        }
                        return self.variant_unit(&ty, name);
                    }
                }
                match self.place_expr(e)? {
                    Some((p, ty)) => Ok(self.place_op(e, &p, &ty)),
                    None => bail("フィールドの読み"),
                }
            }
            a::Expr::Call { callee, args } => self.call(e, callee, args),
            a::Expr::Try(i) => self.try_expr(i),
            a::Expr::StructLit { fields, .. } => {
                let ty = self.ety(e)?;
                let ir::Ty::Adt(tid) = ty else {
                    return bail("構造体リテラルの型");
                };
                let names: Vec<String> = match &self.types[tid].kind {
                    ir::TypeKind::Struct { fields } => fields.iter().map(|f| f.0.clone()).collect(),
                    _ => return bail("構造体でない"),
                };
                let mut vals: Vec<(String, Operand)> = vec![];
                for (n, x) in fields {
                    let want = match &self.types[tid].kind {
                        ir::TypeKind::Struct { fields } => {
                            fields.iter().find(|f| &f.0 == n).map(|f| f.1.clone())
                        }
                        _ => None,
                    };
                    let op = match want {
                        Some(w) => self.expr_as(x, &w)?,
                        None => self.expr(x)?,
                    };
                    vals.push((n.clone(), op));
                }
                let mut ops = vec![];
                for n in &names {
                    match vals.iter().position(|(m, _)| m == n) {
                        Some(i) => ops.push(vals.remove(i).1),
                        None => return bail(format!("フィールド {n} がない")),
                    }
                }
                Ok(self.fresh(Rvalue::Aggregate(AggKind::Struct(tid), ops), ty))
            }
            a::Expr::Match {
                scrutinee, arms, ..
            } => {
                let ty = self.ety(e)?;
                let r = self.tmp(ty.clone());
                if needs_drop(&ty) {
                    self.register(r, true);
                }
                let arms: Vec<(&a::Pattern, Arm)> =
                    arms.iter().map(|x| (&x.pattern, Arm::E(&x.body))).collect();
                self.match_(scrutinee, arms, Some(r))?;
                Ok(self.mv(&Place::local(r), &ty))
            }
            a::Expr::Closure {
                is_move,
                params,
                body,
            } => self.closure(e, *is_move, params, body),
        }
    }

    fn unary(&mut self, e: &'a a::Expr, op: a::UnOp, inner: &'a a::Expr) -> R<Operand> {
        match op {
            a::UnOp::Not => {
                let a = self.expr(inner)?;
                Ok(self.fresh(Rvalue::Unary(ir::UnOp::Not, a), ir::Ty::Bool))
            }
            a::UnOp::Neg => {
                let a = self.expr(inner)?;
                let ty = self.ety(e)?;
                if peel(&ty) == &ir::Ty::Float {
                    Ok(self.fresh(Rvalue::Unary(ir::UnOp::NegFloat, a), ir::Ty::Float))
                } else {
                    Ok(self.checked(ArithOp::Sub, Operand::Const(Const::Int(0)), a, "-"))
                }
            }
            a::UnOp::BitNot => {
                let a = self.expr(inner)?;
                Ok(self.fresh(Rvalue::Unary(ir::UnOp::BitNot, a), ir::Ty::Int))
            }
            a::UnOp::Ref | a::UnOp::RefMut => {
                let (p, ty) = self.expr_place(inner)?;
                let inner_ty = peel(&ty).clone();
                if op == a::UnOp::Ref {
                    Ok(self.fresh(Rvalue::Ref(p), ir::Ty::Ref(Box::new(inner_ty))))
                } else {
                    Ok(self.fresh(Rvalue::RefMut(p), ir::Ty::MutRef(Box::new(inner_ty))))
                }
            }
        }
    }

    fn checked(&mut self, op: ArithOp, a: Operand, b: Operand, detail: &str) -> Operand {
        if matches!(op, ArithOp::Div | ArithOp::Rem) {
            let c = self.tmp(ir::Ty::Bool);
            self.assign(
                Place::local(c),
                Rvalue::Binary(ir::BinOp::Ne, b.clone(), Operand::Const(Const::Int(0))),
            );
            let site = self.site(StopKind::DivisionByZero, "");
            self.assert(Operand::Copy(Place::local(c)), site);
        }
        let dest = self.tmp(ir::Ty::Int);
        let cleanup = self.cleanup_at(self.fb.reg.len());
        let stop = self.site(StopKind::Overflow, detail);
        let next = self.new_block();
        self.term(Term::CheckedOp {
            op,
            a,
            b,
            dest: Place::local(dest),
            next,
            stop,
            cleanup,
        });
        self.fb.cur = next;
        Operand::Copy(Place::local(dest))
    }

    /// 左辺の値を、右辺の評価で変わらないよう一時に写す。
    fn snapshot(&mut self, op: Operand, ty: &ir::Ty) -> Operand {
        match op {
            Operand::Copy(_) => {
                let t = self.tmp(ty.clone());
                self.assign(Place::local(t), Rvalue::Use(op));
                Operand::Copy(Place::local(t))
            }
            o => o,
        }
    }

    fn binary(&mut self, op: a::BinOp, lhs: &'a a::Expr, rhs: &'a a::Expr) -> R<Operand> {
        if matches!(op, a::BinOp::And | a::BinOp::Or) {
            let r = self.tmp(ir::Ty::Bool);
            let l = self.expr(lhs)?;
            self.assign(Place::local(r), Rvalue::Use(l));
            let more = self.new_block();
            let join = self.new_block();
            let c = Operand::Copy(Place::local(r));
            if op == a::BinOp::And {
                self.term(Term::Branch(c, more, join));
            } else {
                self.term(Term::Branch(c, join, more));
            }
            self.fb.cur = more;
            let rr = self.expr(rhs)?;
            self.assign(Place::local(r), Rvalue::Use(rr));
            self.goto(join);
            self.fb.cur = join;
            return Ok(Operand::Copy(Place::local(r)));
        }
        let lty = self.ety(lhs)?;
        let lty = peel(&lty).clone();
        let simple = matches!(
            strip(rhs),
            a::Expr::Int(_)
                | a::Expr::Float(_)
                | a::Expr::Str(_)
                | a::Expr::Bool(_)
                | a::Expr::Name(_)
        );
        let mut a_ = self.expr(lhs)?;
        if trivial(&lty) && !simple {
            a_ = self.snapshot(a_, &lty);
        }
        let b_ = self.expr(rhs)?;
        let is_cmp = matches!(
            op,
            a::BinOp::Eq | a::BinOp::Ne | a::BinOp::Lt | a::BinOp::Le | a::BinOp::Gt | a::BinOp::Ge
        );
        if is_cmp {
            let scalar = matches!(
                lty,
                ir::Ty::Int | ir::Ty::Float | ir::Ty::Bool | ir::Ty::Str | ir::Ty::Unit
            );
            if scalar {
                return Ok(self.fresh(Rvalue::Binary(cmp_op(op), a_, b_), ir::Ty::Bool));
            }
            let va = self.view_op(a_, &lty);
            let vb = self.view_op(b_, &lty);
            return Ok(self.emit_call(
                Callee::Builtin(Builtin::Compare(cmp_op(op))),
                vec![va, vb],
                ir::Ty::Bool,
            ));
        }
        match lty {
            ir::Ty::Int => match op {
                a::BinOp::BitAnd | a::BinOp::BitOr | a::BinOp::BitXor => {
                    Ok(self.fresh(Rvalue::Binary(cmp_op(op), a_, b_), ir::Ty::Int))
                }
                a::BinOp::Shl => Ok(self.checked(ArithOp::Shl, a_, b_, "<<")),
                a::BinOp::Shr => Ok(self.checked(ArithOp::Shr, a_, b_, ">>")),
                _ => {
                    let aop = match op {
                        a::BinOp::Add => ArithOp::Add,
                        a::BinOp::Sub => ArithOp::Sub,
                        a::BinOp::Mul => ArithOp::Mul,
                        a::BinOp::Div => ArithOp::Div,
                        _ => ArithOp::Rem,
                    };
                    Ok(self.checked(aop, a_, b_, ""))
                }
            },
            ir::Ty::Float => Ok(self.fresh(Rvalue::Binary(cmp_op(op), a_, b_), ir::Ty::Float)),
            ir::Ty::Str => Ok(self.fresh(Rvalue::Binary(ir::BinOp::Add, a_, b_), ir::Ty::Str)),
            t => bail(format!("二項演算の型 {t:?}")),
        }
    }

    /// 値の演算子を、読むだけの見え方（`Copy`）にする（`Move` の一時は登録済みなので写しで足りる）。
    fn view_op(&self, op: Operand, _ty: &ir::Ty) -> Operand {
        match op {
            Operand::Move(p) => Operand::Copy(p),
            o => o,
        }
    }

    // ---- 場所 ----

    /// 場所として読める式の場所と型。場所でない式は `None`。
    pub(super) fn place_expr(&mut self, e: &'a a::Expr) -> R<Option<(Place, ir::Ty)>> {
        match e {
            a::Expr::Name(n) => {
                if let Some(b) = self.lookup(n) {
                    return Ok(Some((b.place, b.ty)));
                }
                Ok(self.global_place(n))
            }
            a::Expr::SelfValue => match self.fb.self_local {
                Some(l) => {
                    let ty = self.fb.locals[l].ty.clone();
                    Ok(Some((Place::local(l), ty)))
                }
                None => Ok(None),
            },
            a::Expr::Result => Ok(Some((Place::local(0), self.fb.ret_ty.clone()))),
            a::Expr::Old(i) => match self.fb.olds.get(&addr(i)) {
                Some(&l) => {
                    let ty = self.fb.locals[l].ty.clone();
                    Ok(Some((Place::local(l), ty)))
                }
                None => Ok(None),
            },
            a::Expr::Paren(i) => self.place_expr(i),
            a::Expr::Field { expr, name } => {
                if let a::Expr::Name(tn) = strip(expr) {
                    if self.lookup(tn).is_none() && self.is_enum_name(tn) {
                        return Ok(None);
                    }
                }
                let (bp, bt) = self.expr_place(expr)?;
                let (i, ft) = self.field_info(&bt, name)?;
                Ok(Some((bp.field(i), ft)))
            }
            _ => Ok(None),
        }
    }

    /// 式を場所にする（場所でなければ評価して一時に入れる）。
    pub(super) fn expr_place(&mut self, e: &'a a::Expr) -> R<(Place, ir::Ty)> {
        if let Some(r) = self.place_expr(e)? {
            return Ok(r);
        }
        let op = self.expr(e)?;
        let ty = self.ety(e)?;
        if let Operand::Move(p) | Operand::Copy(p) = &op {
            if p.proj.is_empty() && self.fb.locals[p.base].name == "_t" {
                return Ok((p.clone(), ty));
            }
        }
        let t = self.tmp(ty.clone());
        self.assign(Place::local(t), Rvalue::Use(op));
        if needs_drop(&ty) {
            self.register(t, true);
        }
        Ok((Place::local(t), ty))
    }

    // ---- 呼び出し ----

    fn emit_call(&mut self, func: Callee, args: Vec<Operand>, ret: ir::Ty) -> Operand {
        let dest = self.tmp(ret.clone());
        let cleanup = self.cleanup_at(self.fb.reg.len());
        let stop = self.site(StopKind::StackExhausted, "");
        let next = self.new_block();
        self.term(Term::Call {
            func,
            args,
            dest: Place::local(dest),
            next,
            cleanup,
            stop,
        });
        self.fb.cur = next;
        if needs_drop(&ret) {
            self.register(dest, true);
        }
        self.mv(&Place::local(dest), &ret)
    }

    fn user_call(
        &mut self,
        decl: &'a a::FnDecl,
        targs: &[(String, CTy)],
        args: Vec<Operand>,
        ret: ir::Ty,
    ) -> R<Operand> {
        // 単相化の上限（ADR 0022 決定 2）: 鍵の型引数の入れ子の深さ。
        fn cty_depth(t: &CTy) -> usize {
            match t {
                CTy::Named(_, a) => 1 + a.iter().map(cty_depth).max().unwrap_or(0),
                CTy::Ref(_, i) => 1 + cty_depth(i),
                CTy::Tuple(ts) => 1 + ts.iter().map(cty_depth).max().unwrap_or(0),
                CTy::Fn(ps, r, _) => {
                    1 + ps
                        .iter()
                        .map(cty_depth)
                        .max()
                        .unwrap_or(0)
                        .max(cty_depth(r))
                }
                _ => 0,
            }
        }
        if targs.iter().any(|(_, t)| cty_depth(t) > MAX_TYPE_DEPTH) {
            return bail(format!(
                "単相化の上限を超えた（InstanceLimit: 型引数の入れ子の深さが上限 {MAX_TYPE_DEPTH} を超えた）"
            ));
        }
        let cm = self.fb.mono.clone();
        let mut mono = Mono::new();
        let mut key = vec![];
        for (n, t) in targs {
            let ty = self.conv(t, &cm)?;
            key.push(ty.clone());
            mono.insert(n.clone(), ty);
        }
        self.user_call_ir(decl, mono, key, args, ret)
    }

    fn user_call_ir(
        &mut self,
        decl: &'a a::FnDecl,
        mono: Mono,
        key: Vec<ir::Ty>,
        args: Vec<Operand>,
        ret: ir::Ty,
    ) -> R<Operand> {
        if !self
            .instances
            .contains_key(&(decl as *const a::FnDecl as usize, key.clone()))
            && self.funcs.len() + self.types.len() >= MAX_INSTANCES
        {
            return bail(format!(
                "単相化の上限を超えた（InstanceLimit: 実体（関数と型）の数が上限 {MAX_INSTANCES} を超えた）"
            ));
        }
        let fid = self.instance(decl, mono, key);
        Ok(self.emit_call(Callee::Func(fid), args, ret))
    }

    /// トレイトの実装の関数を探す（トレイトの名前・型の頭・関数の名前。ADR 0022 決定 2）。
    fn find_trait_fn(
        &self,
        trait_name: &str,
        head: &str,
        name: &str,
    ) -> Option<(&'a a::ImplForDecl, &'a a::FnDecl)> {
        self.trait_fns
            .iter()
            .find(|(t, h, n, _, _)| t == trait_name && h == head && n == name)
            .map(|(_, _, _, im, f)| (*im, *f))
    }

    /// SIR の型の頭の名前（トレイトの実装を探す鍵。ADR 0022 決定 2）。
    fn ir_head(&self, t: &ir::Ty) -> String {
        match t {
            ir::Ty::Adt(id) => self.types[*id].name.clone(),
            ir::Ty::Int => "Int".into(),
            ir::Ty::Float => "Float".into(),
            ir::Ty::Bool => "Bool".into(),
            ir::Ty::Str => "String".into(),
            ir::Ty::Bytes => "Bytes".into(),
            ir::Ty::Addr => "Addr".into(),
            ir::Ty::List(_) => "List".into(),
            ir::Ty::Path => "Path".into(),
            ir::Ty::ParseError => "ParseError".into(),
            ir::Ty::Shared(_) => "Shared".into(),
            ir::Ty::Cell(_) => "Cell".into(),
            ir::Ty::Ref(i) | ir::Ty::MutRef(i) => self.ir_head(i),
            _ => String::new(),
        }
    }

    /// SIR の型の型引数（`Adt` は登録時のもの、それ以外は中身）。
    fn ir_args(&self, t: &ir::Ty) -> Vec<ir::Ty> {
        match t {
            ir::Ty::Adt(id) => self.adt_args.get(id).cloned().unwrap_or_default(),
            ir::Ty::List(x) | ir::Ty::Shared(x) | ir::Ty::Cell(x) => vec![(**x).clone()],
            ir::Ty::Tuple(ts) => ts.clone(),
            _ => vec![],
        }
    }

    /// 実装の型のパターン（型引数を含む AST の型）を具体的な型に対応させ、単相化の対応を作る。
    fn impl_mono(&mut self, im: &a::ImplForDecl, concrete: &ir::Ty) -> R<(Mono, Vec<ir::Ty>)> {
        fn go(l: &mut L, t: &a::Type, c: &ir::Ty, gens: &[String], mono: &mut Mono) -> R<()> {
            match t {
                a::Type::Path { path, args } => {
                    let name = path.last().map(String::as_str).unwrap_or("");
                    if args.is_empty() && gens.iter().any(|g| g == name) {
                        mono.insert(name.to_string(), c.clone());
                        return Ok(());
                    }
                    if l.ir_head(c) != name {
                        return bail(format!(
                            "トレイトの実装の型 `{name}` と具体的な型が合わない"
                        ));
                    }
                    let ca = l.ir_args(c);
                    if args.len() != ca.len() {
                        return bail("トレイトの実装の型引数の数が合わない");
                    }
                    for (a, cc) in args.iter().zip(ca.iter()) {
                        go(l, a, cc, gens, mono)?;
                    }
                    Ok(())
                }
                a::Type::Ref { inner, .. } => {
                    let inner_c = match c {
                        ir::Ty::Ref(i) | ir::Ty::MutRef(i) => (**i).clone(),
                        other => other.clone(),
                    };
                    go(l, inner, &inner_c, gens, mono)
                }
                a::Type::Tuple(ts) => {
                    let ca = l.ir_args(c);
                    for (a, cc) in ts.iter().zip(ca.iter()) {
                        go(l, a, cc, gens, mono)?;
                    }
                    Ok(())
                }
                a::Type::Fn { .. } => bail("トレイトの実装の型に関数の型は書けない"),
            }
        }
        let gens: Vec<String> = im.generics.iter().map(|g| g.name.clone()).collect();
        let mut mono = Mono::new();
        go(self, &im.ty, concrete, &gens, &mut mono)?;
        let mut key = vec![];
        for g in &gens {
            let Some(t) = mono.get(g) else {
                return bail(format!(
                    "トレイトの実装の型引数 `{g}` が具体的な型から決まらない"
                ));
            };
            key.push(t.clone());
        }
        Ok((mono, key))
    }

    /// 引数を、利用者定義関数の仮引数の型（単相化の下）の値の位置として下げる。`skip` は先に別に渡した受け手の数。
    fn args_for(
        &mut self,
        args: &'a [a::Expr],
        decl: &'a a::FnDecl,
        targs: &[(String, CTy)],
        skip: usize,
    ) -> R<Vec<Operand>> {
        let cm = self.fb.mono.clone();
        let mut mono = Mono::new();
        for (n, t) in targs {
            let ty = self.conv(t, &cm)?;
            mono.insert(n.clone(), ty);
        }
        let mut v = vec![];
        for (i, x) in args.iter().enumerate() {
            let want = decl
                .params
                .get(i + skip)
                .and_then(|p| self.conv_ast(&p.ty, &mono).ok());
            match want {
                Some(w) => v.push(self.expr_as(x, &w)?),
                None => v.push(self.expr(x)?),
            }
        }
        Ok(v)
    }

    fn args_of(&mut self, args: &'a [a::Expr]) -> R<Vec<Operand>> {
        let mut v = vec![];
        for x in args {
            v.push(self.expr(x)?);
        }
        Ok(v)
    }

    fn call(&mut self, e: &'a a::Expr, callee: &'a a::Expr, args: &'a [a::Expr]) -> R<Operand> {
        let Some(r) = self.t.calls.get(&addr(e)).cloned() else {
            return bail("呼び出しの解決の記録がない");
        };
        let ret = self.ety(e)?;
        match r.kind {
            ResKind::Fn => match r.name.as_str() {
                "Some" | "Ok" | "Err" => {
                    let ir::Ty::Adt(tid) = ret else {
                        return bail("構築子の型");
                    };
                    let idx = match r.name.as_str() {
                        "Some" => ir::OPTION_SOME,
                        "Ok" => ir::RESULT_OK,
                        _ => ir::RESULT_ERR,
                    };
                    let fs = self
                        .variant_of(&ir::Ty::Adt(tid), r.name.as_str())
                        .map(|v| v.2)
                        .unwrap_or_default();
                    let mut ops = vec![];
                    for (i, x) in args.iter().enumerate() {
                        match fs.get(i) {
                            Some(w) => ops.push(self.expr_as(x, w)?),
                            None => ops.push(self.expr(x)?),
                        }
                    }
                    Ok(self.fresh(
                        Rvalue::Aggregate(AggKind::Variant(tid, idx), ops),
                        ir::Ty::Adt(tid),
                    ))
                }
                "to_float" | "to_int" | "ct_eq" if !self.fns.contains_key(r.name.as_str()) => {
                    let ops = self.args_of(args)?;
                    let b = match r.name.as_str() {
                        "to_float" => Builtin::ToFloat,
                        "to_int" => Builtin::ToInt,
                        _ => Builtin::CtEq,
                    };
                    Ok(self.emit_call(Callee::Builtin(b), ops, ret))
                }
                n => {
                    let decl = match self.fns.get(n) {
                        Some(&d) => d,
                        None => {
                            // 標準ライブラリの表で裸の名前で登録され、埋め込み
                            // モジュールが Sigil の実体を持つ自由関数（ADR 0024、
                            // PR 6-1c: `sha256`。実体は `std.crypto`）は、結合後の
                            // 名前でしか宣言がないため、末尾の名前が一致する
                            // `std.*` の宣言へ寄せて引く（型についての同じ扱いは
                            // `adt` にある）。裸の名前で見つかる経路は従来どおりで、
                            // ここは見つからない場合にだけ働く。複数一致は曖昧
                            // として止める。
                            let mut found: Option<&'a a::FnDecl> = None;
                            for (k, d) in self.fns.iter() {
                                if k.starts_with("std.") && k.rsplit('.').next() == Some(n) {
                                    if found.is_some() {
                                        return bail(format!(
                                            "関数 `{n}` に対応する標準の関数が複数ある（曖昧）"
                                        ));
                                    }
                                    found = Some(d);
                                }
                            }
                            let Some(d) = found else {
                                return bail(format!("関数 {n} がない"));
                            };
                            d
                        }
                    };
                    let ops = self.args_for(args, decl, &r.targs, 0)?;
                    self.user_call(decl, &r.targs, ops, ret)
                }
            },
            ResKind::Local => {
                // 局所の束縛の関数と、置ける位置に格納された関数の値（構造体のフィールド・
                // 列挙型の中身など）の呼び出し。どちらも場所を `Copy` で読む（呼んでも値は
                // 移動しない。複数回呼べる。ADR 0022 決定 3）。
                let Some((p, _)) = self.place_expr(callee)? else {
                    return bail("局所の関数の呼び出し");
                };
                let ops = self.args_of(args)?;
                Ok(self.emit_call(Callee::Indirect(Operand::Copy(p)), ops, ret))
            }
            ResKind::Namespaced => {
                let ops = self.args_of(args)?;
                // `net.listen`（ADR 0031 決定 3-2）は組み込みでなく、埋め込みモジュール `std.os.net` の Sigil の関数が
                // 実体（評価器とネイティブで共用）。結合後の名前で引いて、利用者の関数と同じ呼び出しにする。
                if r.name == "net.listen"
                    || r.name == "net.connect"
                    || r.name == "net.shutdown_signal"
                    || r.name == "net.udp_bind"
                    || r.name == "net.udp_open"
                    || r.name == "random.bytes"
                    || r.name == "process.run"
                    || r.name.starts_with("clock.")
                {
                    self.core_only = false;
                    let full = if r.name == "process.run" {
                        format!("{}.run", crate::stdlib::embedded::PROCESS_MODULE)
                    } else if r.name == "random.bytes" {
                        format!("{}.bytes", crate::stdlib::embedded::RANDOM_MODULE)
                    } else if let Some(f) = r.name.strip_prefix("clock.") {
                        format!("{}.{f}", crate::stdlib::embedded::CLOCK_MODULE)
                    } else {
                        format!(
                            "{}.{}",
                            crate::stdlib::embedded::NET_MODULE,
                            r.name.strip_prefix("net.").unwrap()
                        )
                    };
                    let Some(&decl) = self.fns.get(full.as_str()) else {
                        return bail(format!("{} の実体が結ばれていない", r.name));
                    };
                    return self.user_call(decl, &r.targs, ops, ret);
                }
                // 設定と定型応答も trust none の Sigil 実装をそのまま呼ぶ。
                if let Some(f) = r.name.strip_prefix("web.") {
                    self.core_only = false;
                    let full = format!("{}.{f}", crate::stdlib::embedded::WEB_MODULE);
                    let Some(&decl) = self.fns.get(full.as_str()) else {
                        return bail(format!("{} の実体（std.web）が結ばれていない", r.name));
                    };
                    return self.user_call(decl, &r.targs, ops, ret);
                }
                // JSON も trust none の Sigil 実装を評価器・ネイティブで共用する。
                if let Some(f) = r.name.strip_prefix("json.") {
                    let full = format!("{}.{f}", crate::stdlib::embedded::JSON_MODULE);
                    let Some(&decl) = self.fns.get(full.as_str()) else {
                        return bail(format!("{} の実体（std.json）が結ばれていない", r.name));
                    };
                    return self.user_call(decl, &r.targs, ops, ret);
                }
                // `http.*`（ADR 0032 決定 2-3）も組み込みでなく、埋め込みモジュール `std.http` の同じ名前の Sigil の関数が実体。
                if let Some(f) = r.name.strip_prefix("http.") {
                    self.core_only = false;
                    let full = format!("{}.{f}", crate::stdlib::embedded::HTTP_MODULE);
                    let Some(&decl) = self.fns.get(full.as_str()) else {
                        return bail(format!("{} の実体（std.http）が結ばれていない", r.name));
                    };
                    return self.user_call(decl, &r.targs, ops, ret);
                }
                // PostgreSQL も評価器・ネイティブで同じ trust none の Sigil 実装を呼ぶ。
                if let Some(f) = r.name.strip_prefix("pg.") {
                    self.core_only = false;
                    let full = format!("{}.{f}", crate::stdlib::embedded::PG_MODULE);
                    let Some(&decl) = self.fns.get(full.as_str()) else {
                        return bail(format!("{} の実体（std.pg）が結ばれていない", r.name));
                    };
                    return self.user_call(decl, &r.targs, ops, ret);
                }
                // fs のディレクトリ・ファイル操作（ADR 0049 決定 1・4）も Sigil 実装を評価器・ネイティブで共用する。
                if let Some(f) = r.name.strip_prefix("fs.") {
                    if matches!(
                        f,
                        "create_dir"
                            | "create_dir_all"
                            | "remove_dir"
                            | "remove_file"
                            | "rename"
                            | "open_options"
                            | "open_dir"
                    ) {
                        self.core_only = false;
                        let full = format!("{}.{f}", crate::stdlib::embedded::FS_MODULE);
                        let Some(&decl) = self.fns.get(full.as_str()) else {
                            return bail(format!("{} の実体（std.os.fs）が結ばれていない", r.name));
                        };
                        return self.user_call(decl, &r.targs, ops, ret);
                    }
                }
                // 診断出力と行入力は評価器・ネイティブで std.os.console の実装を共用する。
                if matches!(r.name.as_str(), "console.err" | "console.read_line") {
                    self.core_only = false;
                    let f = &r.name["console.".len()..];
                    let full = format!("{}.{f}", crate::stdlib::embedded::CONSOLE_MODULE);
                    let Some(&decl) = self.fns.get(full.as_str()) else {
                        return bail(format!(
                            "{} の実体（std.os.console）が結ばれていない",
                            r.name
                        ));
                    };
                    return self.user_call(decl, &r.targs, ops, ret);
                }
                let b = match r.name.as_str() {
                    "console.log" => {
                        self.core_only = false;
                        Builtin::ConsoleLog
                    }
                    "env.get" => {
                        self.core_only = false;
                        Builtin::EnvGet
                    }
                    "env.args" => {
                        self.core_only = false;
                        Builtin::EnvArgs
                    }
                    "process.exit" => {
                        self.core_only = false;
                        Builtin::ProcessExit
                    }
                    "fs.read" => {
                        self.core_only = false;
                        Builtin::FsRead
                    }
                    "fs.write" => {
                        self.core_only = false;
                        Builtin::FsWrite
                    }
                    "fs.read_bytes" => {
                        self.core_only = false;
                        Builtin::FsReadBytes
                    }
                    "fs.write_bytes" => {
                        self.core_only = false;
                        Builtin::FsWriteBytes
                    }
                    "raw.addr_null" => Builtin::RawAddrNull,
                    "raw.addr_to_int" => Builtin::RawAddrToInt,
                    "raw.int_to_addr" => Builtin::RawIntToAddr,
                    "raw.offset" => Builtin::RawOffset,
                    "raw.load_u8" => Builtin::RawLoadU8,
                    "raw.store_u8" => Builtin::RawStoreU8,
                    "raw.load_i64" => Builtin::RawLoadI64,
                    "raw.store_i64" => Builtin::RawStoreI64,
                    "raw.load_addr" => Builtin::RawLoadAddr,
                    "raw.store_addr" => Builtin::RawStoreAddr,
                    "raw.copy" => Builtin::RawCopy,
                    "raw.set" => Builtin::RawSet,
                    "raw.alloc" => Builtin::RawAlloc,
                    "raw.free" => Builtin::RawFree,
                    "raw.atomic_load_i64" => Builtin::RawAtomicLoadI64,
                    "raw.atomic_store_i64" => Builtin::RawAtomicStoreI64,
                    "raw.atomic_add_i64" => Builtin::RawAtomicAddI64,
                    "raw.atomic_swap_i64" => Builtin::RawAtomicSwapI64,
                    "raw.atomic_cas_i64" => Builtin::RawAtomicCasI64,
                    "raw.atomic_fence" => Builtin::RawAtomicFence,
                    "raw.io_wait_fd" => {
                        self.core_only = false;
                        Builtin::IoWaitFd
                    }
                    "raw.syscall" => {
                        self.core_only = false;
                        Builtin::RawSyscall
                    }
                    "task.scope" => Builtin::TaskScope,
                    "task.all_ok" => Builtin::TaskAllOk,
                    "task.race" => Builtin::TaskRace,
                    "task.timeout" => Builtin::TaskTimeout,
                    "task.yield" => Builtin::TaskYield,
                    "task.sleep" => Builtin::TaskSleep,
                    "task.channel" => Builtin::TaskChannel,
                    // 複数ルートの入口（ADR 0031 決定 4-1）。検査器の登録と実体は PR 6-3d。
                    "task.roots" | "task.roots_grace" => Builtin::RootsScope,
                    "client.endpoint" => {
                        // `Endpoint` の構築は通常の構造体の構築（ADR 0041 決定 5。契約に `Builtin` を持たない）。
                        let ir::Ty::Adt(tid) = ret else {
                            return bail("client.endpoint の型");
                        };
                        return Ok(self.fresh(
                            Rvalue::Aggregate(AggKind::Struct(tid), ops),
                            ir::Ty::Adt(tid),
                        ));
                    }
                    n if n.starts_with("client.") && self.ui_mode => {
                        let b = match ir::Builtin::client_op(&n[7..]) {
                            Some(b) => b,
                            None => return bail(format!("名前空間の関数 {n}")),
                        };
                        // イベント型 `E` は、`client.fetch*` の `to_event` の戻りと `client.mount` の `ClientProgram` で
                        // 同じ型でなければならない（篩型の区別も含めて、検査器の型の名前で照合する。ADR 0041 決定 5）。
                        let targ = |name: &str| {
                            r.targs
                                .iter()
                                .find(|(k, _)| k == name)
                                .map(|(_, t)| format!("{t:?}"))
                        };
                        match b {
                            ir::Builtin::ClientMount => {
                                if let Some(e) = targ("E") {
                                    self.client_mount_e.push(e);
                                }
                            }
                            _ => {
                                if let Some(e) = targ("E") {
                                    self.client_fetch_e.push(e);
                                }
                                // 応答の型が篩型そのもの・容器（`List`・`Option`・`Result`・組）に包まれた篩型だと、SIR では
                                // 基底型に消えて検査を付けられない。黙って外さず拒否する（構造体・列挙型の欄に入れる）。
                                if let Some((_, resp)) = r.targs.iter().find(|(k, _)| k == "Resp") {
                                    if let Some(name) = self.bare_refined(resp) {
                                        return bail(format!(
                                            "`client.fetch` の応答の型に篩型 `{name}` を直接含められない（構造体・列挙型の欄に入れる。応答の篩型検査を付けられない。ADR 0041 決定 2）"
                                        ));
                                    }
                                }
                            }
                        }
                        b
                    }
                    n if n.starts_with("ui.") && self.ui_mode => {
                        match ir::Builtin::ui_op(&n[3..]) {
                            Some(b) => b,
                            None => return bail(format!("名前空間の関数 {n}")),
                        }
                    }
                    n => return bail(format!("名前空間の関数 {n}")),
                };
                Ok(self.emit_call(Callee::Builtin(b), ops, ret))
            }
            ResKind::Variant => {
                let ir::Ty::Adt(tid) = ret else {
                    return bail("腕の構築子の型");
                };
                let (_, idx, fs) = self.variant_of(&ret, &r.name)?;
                let mut ops = vec![];
                for (i, x) in args.iter().enumerate() {
                    match fs.get(i) {
                        Some(w) => ops.push(self.expr_as(x, w)?),
                        None => ops.push(self.expr(x)?),
                    }
                }
                Ok(self.fresh(
                    Rvalue::Aggregate(AggKind::Variant(tid, idx), ops),
                    ir::Ty::Adt(tid),
                ))
            }
            ResKind::Check => {
                let tn = r.owner.clone().unwrap_or_default();
                let fid = self.check_fn(&tn)?;
                let ops = self.args_of(args)?;
                Ok(self.emit_call(Callee::Func(fid), ops, ret))
            }
            ResKind::TypeFn => {
                let owner = r.owner.clone().unwrap_or_default();
                if let Some(&decl) = self.methods.get(&(owner.clone(), r.name.clone())) {
                    let ops = self.args_for(args, decl, &r.targs, 0)?;
                    return self.user_call(decl, &r.targs, ops, ret);
                }
                let b = match (owner.as_str(), r.name.as_str()) {
                    ("List", "new") => Builtin::ListNew,
                    ("Path", "new") => {
                        self.core_only = false;
                        Builtin::PathNew
                    }
                    ("Cell", "new") => Builtin::CellNew,
                    ("Shared", "new") => Builtin::SharedNew,
                    ("Int", "min_value") => Builtin::IntMinValue,
                    ("Float", "to_bits") => Builtin::FloatToBits,
                    ("Float", "from_bits") => Builtin::FloatFromBits,
                    ("Bytes", "new") => Builtin::BytesNew,
                    ("Bytes", "with_capacity") => Builtin::BytesWithCapacity,
                    ("Bytes", "from_list") => Builtin::BytesFromList,
                    ("SyncShared", "new") => Builtin::SyncSharedNew,
                    ("Lock", "new") => Builtin::LockNew,
                    ("Atomic", "new") => Builtin::AtomicNew,
                    ("Capacity", "new") => Builtin::CapacityNew,
                    (o, n) => return bail(format!("型の関数 {o}.{n}")),
                };
                let ops = self.args_of(args)?;
                Ok(self.emit_call(Callee::Builtin(b), ops, ret))
            }
            ResKind::Method => {
                let a::Expr::Field { expr: recv, name } = strip(callee) else {
                    return bail("メソッド呼び出しの形");
                };
                self.method_call(recv, name, args, &r, ret)
            }
            ResKind::TraitMethod => {
                let a::Expr::Field { expr: recv, name } = strip(callee) else {
                    return bail("メソッド呼び出しの形");
                };
                // `トレイト.m(x, ...)` の修飾形は、受け手が最初の引数（ADR 0022 決定 2）。
                if let a::Expr::Name(n) = strip(recv) {
                    if r.owner.as_deref() == Some(n.as_str()) {
                        let Some((first, rest)) = args.split_first() else {
                            return bail("トレイトで選ぶ呼び出しに受け手がない");
                        };
                        return self.method_call(first, name, rest, &r, ret);
                    }
                }
                self.method_call(recv, name, args, &r, ret)
            }
            ResKind::TraitTypeFn => {
                let a::Expr::Field {
                    expr: head_expr,
                    name,
                } = strip(callee)
                else {
                    return bail("型に属する関数の呼び出しの形");
                };
                let trait_name = r.owner.clone().unwrap_or_default();
                let ops = self.args_of(args)?;
                // 型引数 `T.f()`（検査側が単一の（型引数, Param）対応を 1 つ残す形）か、
                // 具体的な型 `型.f()` かで、実装の探し方が違う（ADR 0022 決定 2）。
                if r.targs.len() == 1
                    && matches!(&r.targs[0].1, CTy::Param(q) if q == &r.targs[0].0)
                {
                    let pname = r.targs[0].0.clone();
                    let Some(cty) = self.fb.mono.get(&pname).cloned() else {
                        return bail(format!("型引数 `{pname}` の具体的な型が決まらない"));
                    };
                    let head = self.ir_head(&cty);
                    let Some((im, decl)) = self.find_trait_fn(&trait_name, &head, name) else {
                        return bail(format!(
                            "型 `{head}` のトレイト `{trait_name}` の実装に関数 `{name}` がない"
                        ));
                    };
                    let (mono, key) = self.impl_mono(im, &cty)?;
                    return self.user_call_ir(decl, mono, key, ops, ret);
                }
                let a::Expr::Name(head) = strip(head_expr) else {
                    return bail("型に属する関数の呼び出しの形");
                };
                let Some((_, decl)) = self.find_trait_fn(&trait_name, head, name) else {
                    return bail(format!(
                        "型 `{head}` のトレイト `{trait_name}` の実装に関数 `{name}` がない"
                    ));
                };
                self.user_call(decl, &r.targs, ops, ret)
            }
        }
    }

    fn method_call(
        &mut self,
        recv: &'a a::Expr,
        name: &str,
        args: &'a [a::Expr],
        r: &Resolved,
        ret: ir::Ty,
    ) -> R<Operand> {
        // トレイトの実装のメソッド（ADR 0022 決定 2）: 受け手の具体的な型の頭で実装を探す。
        // `トレイト.m(x)` の修飾形も、検査側が同じ解決（TraitMethod）を残すのでここへ来る。
        if r.kind == ResKind::TraitMethod {
            let rty = self.ety(recv)?;
            let peeled = peel(&rty).clone();
            let head = self.ir_head(&peeled);
            let trait_name = r.owner.clone().unwrap_or_default();
            let Some((_, decl)) = self.find_trait_fn(&trait_name, &head, name) else {
                return bail(format!(
                    "型 `{head}` のトレイト `{trait_name}` の実装にメソッド `{name}` がない"
                ));
            };
            let mut ops = vec![];
            match decl.params.first().map(|p| &p.ty) {
                Some(a::Type::Ref { mutable, .. }) => {
                    let (p, ty) = self.expr_place(recv)?;
                    let inner = Box::new(peel(&ty).clone());
                    if *mutable {
                        ops.push(self.fresh(Rvalue::RefMut(p), ir::Ty::MutRef(inner)));
                    } else {
                        ops.push(self.fresh(Rvalue::Ref(p), ir::Ty::Ref(inner)));
                    }
                }
                _ => ops.push(self.expr(recv)?),
            }
            let rest = self.args_for(args, decl, &r.targs, 1)?;
            ops.extend(rest);
            return self.user_call(decl, &r.targs, ops, ret);
        }
        let owner = r.owner.clone().unwrap_or_default();
        if let Some(&decl) = self.methods.get(&(owner.clone(), name.to_string())) {
            let mut ops = vec![];
            match decl.params.first().map(|p| &p.ty) {
                Some(a::Type::Ref { mutable, .. }) => {
                    let (p, ty) = self.expr_place(recv)?;
                    let inner = Box::new(peel(&ty).clone());
                    if *mutable {
                        ops.push(self.fresh(Rvalue::RefMut(p), ir::Ty::MutRef(inner)));
                    } else {
                        ops.push(self.fresh(Rvalue::Ref(p), ir::Ty::Ref(inner)));
                    }
                }
                _ => ops.push(self.expr(recv)?),
            }
            let rest = self.args_for(args, decl, &r.targs, 1)?;
            ops.extend(rest);
            return self.user_call(decl, &r.targs, ops, ret);
        }
        if owner == "Option" && name == "take" {
            let (mut place, ty) = self.expr_place(recv)?;
            if super::is_ref(&ty) {
                place = place.deref();
            }
            let ir::Ty::Adt(tid) = ret.clone() else {
                return bail("Option.take の戻り値の型");
            };
            // 置換値は移動より先に作る。移動と None の格納の間に確保・中断・呼出しを挟まない。
            let none = self.fresh(
                Rvalue::Aggregate(AggKind::Variant(tid, ir::OPTION_NONE), vec![]),
                ret.clone(),
            );
            let value = self.fresh(Rvalue::Use(Operand::Move(place.clone())), ret);
            self.assign(place, Rvalue::Use(none));
            return Ok(value);
        }
        if name == "clone" {
            let (p, ty) = self.expr_place(recv)?;
            let ty = peel(&ty).clone();
            // fd を所有する値は複製できない（ADR 0031 決定 3-1）。検査器が型で止めるが、型引数を通した `clone` は
            // 単相化の後でしか分からないので、ここでも止める（複製すると 1 つの fd を 2 回閉じる）。
            if self.owns_fd(&ty, &mut Vec::new()) {
                return bail(
                    "`TcpListener`・`TcpStream`・`UdpSocket`・`UdpClient` など fd を所有する値を中に持つ値は `clone` できない（1 つの値が 1 つの fd を所有する。ADR 0031 決定 3-1、ADR 0057 決定 1）",
                );
            }
            return Ok(self.fresh(Rvalue::Clone(Operand::Copy(p), ty.clone()), ty));
        }
        // `Int.to_string` は `std.core.int_text.to_string`（普通の Sigil の関数。ADR 0102 決定 1）の呼び出しに直す。
        // 組み込みを足さないので、評価器・ネイティブ・Wasm・JS のどの出力先でも同じ関数の意味になる。
        if owner == "Int" && name == "to_string" {
            let Some(&d) = self.fns.get(crate::stdlib::embedded::INT_TO_STRING_FN) else {
                return bail("std.core.int_text.to_string が結ばれていない");
            };
            let ops = vec![self.expr(recv)?];
            return self.user_call(d, &[], ops, ret);
        }
        // `Float` の操作（`floor`・`ceil`・`round`・`min`・`max`・`abs`・`to_string`。ADR 0106、Issue #1383）は
        // `std.core.float_ops.*`（普通の Sigil の関数）の呼び出しに直す。`Float` は値で渡す（`Int.to_string` と同じ形）。
        if owner == "Float" {
            let target_fn = match name {
                "floor" => Some(crate::stdlib::embedded::FLOAT_OPS_FLOOR_FN),
                "ceil" => Some(crate::stdlib::embedded::FLOAT_OPS_CEIL_FN),
                "round" => Some(crate::stdlib::embedded::FLOAT_OPS_ROUND_FN),
                "min" => Some(crate::stdlib::embedded::FLOAT_OPS_MIN_FN),
                "max" => Some(crate::stdlib::embedded::FLOAT_OPS_MAX_FN),
                "abs" => Some(crate::stdlib::embedded::FLOAT_OPS_ABS_FN),
                "to_string" => Some(crate::stdlib::embedded::FLOAT_OPS_TO_STRING_FN),
                _ => None,
            };
            if let Some(fn_name) = target_fn {
                let Some(&d) = self.fns.get(fn_name) else {
                    return bail(format!("{fn_name} が結ばれていない"));
                };
                // 受け手・引数は `&Float` でも検査を通るので、値へ実体化して渡す（参照のまま渡すと Wasm で `i32` が `f64` 仮引数に入る）。
                let mut ops = vec![self.expr_as(recv, &ir::Ty::Float)?];
                for x in args {
                    ops.push(self.expr_as(x, &ir::Ty::Float)?);
                }
                return self.user_call(d, &[], ops, ret);
            }
        }
        // `String` のテキスト操作（`concat`・`split`・`contains`・`starts_with`・`ends_with`・`substring`・`replace`・`to_lower`・`to_upper`。
        // ADR 0102 決定 2、Issue #1381）は `std.core.string_text.*`（普通の Sigil の関数）の呼び出しに直す。
        // 受け手は `&String` で渡す（`methods` 経由の呼び出しと同じ形）。
        if owner == "String" {
            let target_fn = match name {
                "concat" => Some(crate::stdlib::embedded::STR_TEXT_CONCAT_FN),
                "split" => Some(crate::stdlib::embedded::STR_TEXT_SPLIT_FN),
                "contains" => Some(crate::stdlib::embedded::STR_TEXT_CONTAINS_FN),
                "starts_with" => Some(crate::stdlib::embedded::STR_TEXT_STARTS_WITH_FN),
                "ends_with" => Some(crate::stdlib::embedded::STR_TEXT_ENDS_WITH_FN),
                "substring" => Some(crate::stdlib::embedded::STR_TEXT_SUBSTRING_FN),
                "replace" => Some(crate::stdlib::embedded::STR_TEXT_REPLACE_FN),
                "to_lower" => Some(crate::stdlib::embedded::STR_TEXT_TO_LOWER_FN),
                "to_upper" => Some(crate::stdlib::embedded::STR_TEXT_TO_UPPER_FN),
                "parse_float" => Some(crate::stdlib::embedded::FLOAT_OPS_PARSE_FN),
                _ => None,
            };
            if let Some(fn_name) = target_fn {
                let Some(&d) = self.fns.get(fn_name) else {
                    return bail(format!("{fn_name} が結ばれていない"));
                };
                let (p, ty) = self.expr_place(recv)?;
                let inner = Box::new(peel(&ty).clone());
                let mut ops = vec![self.fresh(Rvalue::Ref(p), ir::Ty::Ref(inner))];
                for x in args {
                    ops.push(self.expr(x)?);
                }
                return self.user_call(d, &[], ops, ret);
            }
        }
        // 一覧の更新は通常の Sigil 関数に渡す。添字と値は参照のまま渡さず実体化する。
        if owner == "List" {
            use crate::stdlib::embedded::{
                LIST_INSERT_FN, LIST_REMOVE_FN, LIST_SET_FN, LIST_SORT_FN,
            };
            let target = match name {
                "sort" => Some(LIST_SORT_FN),
                "set" => Some(LIST_SET_FN),
                "insert" => Some(LIST_INSERT_FN),
                "remove" => Some(LIST_REMOVE_FN),
                _ => None,
            };
            if let Some(target) = target {
                let Some(&decl) = self.fns.get(target) else {
                    return bail(format!("{target} が結ばれていない"));
                };
                let (p, ty) = self.expr_place(recv)?;
                let inner = Box::new(peel(&ty).clone());
                let mut ops = vec![self.fresh(Rvalue::RefMut(p), ir::Ty::MutRef(inner))];
                ops.extend(self.args_for(args, decl, &r.targs, 1)?);
                return self.user_call(decl, &r.targs, ops, ret);
            }
        }
        // `List<String>.join` は `std.core.string_text.join`（ADR 0102 決定 3）の呼び出しに直す。`String.concat` と同じ形。
        if owner == "List" && name == "join" {
            let Some(&d) = self.fns.get(crate::stdlib::embedded::STR_TEXT_JOIN_FN) else {
                return bail("std.core.string_text.join が結ばれていない");
            };
            let (p, ty) = self.expr_place(recv)?;
            let inner = Box::new(peel(&ty).clone());
            let mut ops = vec![self.fresh(Rvalue::Ref(p), ir::Ty::Ref(inner))];
            for x in args {
                ops.push(self.expr(x)?);
            }
            return self.user_call(d, &[], ops, ret);
        }
        use Builtin::*;
        // (組み込み, 受け手を値で渡すか)
        let (b, by_value) = match (owner.as_str(), name) {
            ("List", "len") => (ListLen, false),
            ("List", "is_empty") => (ListIsEmpty, false),
            ("List", "get") => (ListGet, false),
            ("List", "get_mut") => (ListGetMut, false),
            ("List", "push") => (ListPush, false),
            ("List", "map") => (ListMap, false),
            ("List", "find") => (ListFind, false),
            ("List", "max_by") => (ListMaxBy, false),
            ("List", "min_by") => (ListMinBy, false),
            ("List", "min") => (ListMin, false),
            ("List", "max") => (ListMax, false),
            ("List", "sum") => {
                if matches!(ret, ir::Ty::Float) {
                    (ListSumFloat, false)
                } else {
                    (ListSumInt, false)
                }
            }
            ("Option", "is_some") => (OptIsSome, false),
            ("Option", "is_none") => (OptIsNone, false),
            ("Option", "unwrap_or") => (OptUnwrapOr, true),
            ("Option", "map") => (OptMap, true),
            ("Option", "ok_or") => (OptOkOr, true),
            ("Result", "is_ok") => (ResIsOk, false),
            ("Result", "is_err") => (ResIsErr, false),
            ("Result", "unwrap_or") => (ResUnwrapOr, true),
            ("Result", "ok") => (ResOk, true),
            ("Result", "map") => (ResMap, true),
            ("Result", "map_err") => (ResMapErr, true),
            ("String", "char_count") => (StrLen, false),
            ("String", "byte_len") => (StrByteLen, false),
            ("String", "is_empty") => (StrIsEmpty, false),
            ("String", "trim") => (StrTrim, false),
            ("String", "lines") => (StrLines, false),
            ("String", "parse_int") => (StrParseInt, false),
            ("String", "as_bytes") | ("Path", "as_bytes") => (StrAsBytes, false),
            ("Int", "rotl") => (IntRotl, false),
            ("Int", "rotr") => (IntRotr, false),
            ("Int", "rotr32") => (IntRotr32, false),
            ("Int", "ashr") => (IntAshr, false),
            ("Bytes", "byte_len") => (BytesLen, false),
            ("Bytes", "is_empty") => (BytesIsEmpty, false),
            ("Bytes", "get") => (BytesGet, false),
            ("Bytes", "set") => (BytesSet, false),
            ("Bytes", "push") => (BytesPush, false),
            ("Bytes", "slice") => (BytesSlice, false),
            ("Bytes", "concat") => (BytesConcat, false),
            ("Bytes", "extend") => (BytesExtend, false),
            ("Bytes", "to_string_utf8") => (BytesToStringUtf8, false),
            ("Bytes", "push_u16_be") => (BytesPushU16Be, false),
            ("Bytes", "push_u32_be") => (BytesPushU32Be, false),
            ("Bytes", "push_u64_be") => (BytesPushU64Be, false),
            ("Bytes", "push_u32_le") => (BytesPushU32Le, false),
            ("Bytes", "read_u32_be") => (BytesReadU32Be, false),
            ("Path", "is_empty") => (PathIsEmpty, false),
            ("Path", "join") => (PathJoin, false),
            ("Path", "file_name") => (PathFileName, false),
            ("Path", "parent") => (PathParent, false),
            ("Shared", "get") => (SharedGet, false),
            ("Shared", "set") => (SharedSet, false),
            ("Scope", "spawn") => (ScopeSpawn, false),
            ("TaskHandle", "join") => (TaskJoin, true),
            ("Sender", "send") => (ChanSend, false),
            ("Receiver", "recv") => (ChanRecv, false),
            ("SyncShared", "get") => (SyncSharedGet, false),
            ("SyncShared", "borrow") => (SyncSharedBorrow, false),
            ("Lock", "acquire") => (LockAcquire, false),
            ("LockGuard", "get") => (LockGuardGet, false),
            ("LockGuard", "get_mut") => (LockGuardGetMut, false),
            ("Capacity", "try_acquire") => (CapacityTryAcquire, false),
            ("Atomic", "load") => (AtomicLoad, false),
            ("Atomic", "store") => (AtomicStore, false),
            ("RootGroup", "reserve") => (RootReserve, false),
            // `RootSlot` は消費される（ADR 0031 決定 4-1）。
            ("RootSlot", "start") => (RootStart, true),
            (o, n) => {
                if let Some(hint) = crate::check::member_guidance(o, n) {
                    return bail(hint);
                }
                return bail(format!("メソッド {o}.{n}"));
            }
        };
        if owner == "Path" {
            self.core_only = false;
        }
        let mut ops = vec![];
        let mut elem_want: Option<ir::Ty> = None;
        if by_value {
            ops.push(self.expr(recv)?);
        } else {
            let (p, rty) = self.expr_place(recv)?;
            if matches!(b, ListPush) {
                if let ir::Ty::List(e) = peel(&rty) {
                    elem_want = Some((**e).clone());
                }
            }
            // `List.map` は要素の写しを関数へ値で渡す。fd を所有する値の写しは、元の値より長く生きうる
            // （閉じた後の fd を使う）ので、要素が fd を所有する一覧では使えない（ADR 0031 決定 3-1）。
            if matches!(b, ListMap) {
                if let ir::Ty::List(e) = peel(&rty) {
                    if self.owns_fd(e, &mut Vec::new()) {
                        return bail(
                            "`TcpListener`・`TcpStream` を中に持つ値の一覧では `map` を使えない（要素の写しを作れない。ADR 0031 決定 3-1）",
                        );
                    }
                }
            }
            ops.push(Operand::Copy(p));
        }
        // `List.push(v)` の引数は要素の型の値の位置（`&mut Int` などの Copyable な参照は値へ実体化する）。
        for x in args {
            match &elem_want {
                Some(w) => ops.push(self.expr_as(x, w)?),
                None => ops.push(self.expr(x)?),
            }
        }
        // `Int.ashr` の量は `<<`／`>>` と同じく 0..64（ADR 0023 決定 3）。範囲外は算術停止（`Overflow`）。
        // 検査をここで入れるので、評価器・ネイティブ・生成 JS には範囲外の量が届かない。
        if matches!(b, IntAshr) && ops.len() == 2 {
            let n = ops[1].clone();
            for (op, bound) in [(ir::BinOp::Ge, 0), (ir::BinOp::Lt, 64)] {
                let c = self.tmp(ir::Ty::Bool);
                self.assign(
                    Place::local(c),
                    Rvalue::Binary(op, n.clone(), Operand::Const(Const::Int(bound))),
                );
                let site = self.site(StopKind::Overflow, "ashr");
                self.assert(Operand::Copy(Place::local(c)), site);
            }
        }
        Ok(self.emit_call(Callee::Builtin(b), ops, ret))
    }

    // ---- `?` ----

    fn try_expr(&mut self, inner: &'a a::Expr) -> R<Operand> {
        let op = self.expr(inner)?;
        let ity = self.ety(inner)?;
        let t = self.tmp(ity.clone());
        self.assign(Place::local(t), Rvalue::Use(op));
        self.register(t, true);
        let tp = Place::local(t);
        let d = self.tmp(ir::Ty::Int);
        self.assign(
            Place::local(d),
            Rvalue::Discriminant(Operand::Copy(tp.clone())),
        );
        let ok = self.new_block();
        let fail = self.new_block();
        self.term(Term::Switch(
            Operand::Copy(Place::local(d)),
            vec![(0, ok)],
            fail,
        ));
        self.fb.cur = fail;
        let rty = self.fb.ret_ty.clone();
        let ir::Ty::Adt(rt) = rty else {
            return bail("? の戻り値の型");
        };
        let is_option = self.types[rt].name == "Option";
        if is_option {
            self.assign(
                Place::local(0),
                Rvalue::Aggregate(AggKind::Variant(rt, ir::OPTION_NONE), vec![]),
            );
        } else {
            let (_, _, fs) = self.variant_of(&ity, "Err")?;
            let et = fs.first().cloned().unwrap_or(ir::Ty::Unit);
            let mvd = self.mv(&tp.downcast(ir::RESULT_ERR).field(0), &et);
            self.assign(
                Place::local(0),
                Rvalue::Aggregate(AggKind::Variant(rt, ir::RESULT_ERR), vec![mvd]),
            );
        }
        self.early_return();
        self.fb.cur = ok;
        let (_, _, fs) = self.variant_of(&ity, if is_option { "Some" } else { "Ok" })?;
        let pt = fs.first().cloned().unwrap_or(ir::Ty::Unit);
        let val = self.mv(&tp.downcast(0).field(0), &pt);
        if !needs_drop(&pt) {
            // 容器は文の終わり（`if`／`while` の分岐の前を含む）に破棄される。
            // 成功値が容器の内側を指したままだと、破棄後の読み取りになる（#602）。
            // 破棄の前に、独立した局所（破棄不要）へ取り出す。スカラーの組は `needs_drop` が真で
            // 登録が要るため、従来どおり（この修正の対象外）。
            let v = self.tmp(pt);
            self.assign(Place::local(v), Rvalue::Use(val));
            return Ok(Operand::Copy(Place::local(v)));
        }
        Ok(val)
    }
}
