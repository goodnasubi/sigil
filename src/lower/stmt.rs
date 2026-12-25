use crate::ast as a;
use crate::ir::{self, Place, Rvalue, Term};

use super::{bail, is_ref, needs_drop, strip, Arm, L, R};

impl<'a> L<'a> {
    // ---- 文 ----

    pub(super) fn block(&mut self, b: &'a a::Block) -> R<()> {
        let top = std::mem::replace(&mut self.session_top, false);
        let mark = self.enter_scope();
        for s in &b.stmts {
            self.stmt(s)?;
        }
        self.exit_scope(mark);
        self.session_top = top;
        Ok(())
    }

    /// 再開できる実行の入口の関数の本体。最上位の文ごとに新しい基本ブロックから始め、前の文の終わりは `Return`
    /// （枠を保ったまま止まる）にする。最上位の `let` の局所は、停止の巻き戻しでも破棄しない
    /// （`stmt` が登録簿に入れない）。
    pub(super) fn session_block(&mut self, b: &'a a::Block) -> R<()> {
        let mark = self.enter_scope();
        for s in &b.stmts {
            let nb = self.new_block();
            self.term(Term::Return);
            self.fb.cur = nb;
            if let Some(info) = self.session.as_mut() {
                info.marks.push(nb);
            }
            self.session_top = true;
            let r = self.stmt(s);
            self.session_top = false;
            r?;
        }
        let nb = self.new_block();
        self.term(Term::Return);
        self.fb.cur = nb;
        self.exit_scope(mark);
        if let Some(m) = self.session_err.take() {
            return bail(m);
        }
        Ok(())
    }

    /// 最上位の束縛は分解で得たものも含め、文の終了時に破棄せずセッションに渡す。
    pub(super) fn register_binding(&mut self, local: usize, ty: &ir::Ty, session_binding: bool) {
        if session_binding {
            if let Some(info) = self.session.as_mut() {
                let stmt = info.marks.len().saturating_sub(1);
                info.lets.push(super::SessionLet { local, stmt });
            }
        } else if needs_drop(ty) {
            self.register(local, false);
        }
    }

    fn stmt(&mut self, s: &'a a::Stmt) -> R<()> {
        self.fb.line = s.span.line;
        let mark = self.fb.reg.len();
        match &s.kind {
            a::StmtKind::Let { pattern, value, .. } => {
                let ty = match self.t.let_ty.get(&(s as *const a::Stmt as usize)) {
                    Some(ct) => {
                        let m = self.fb.mono.clone();
                        self.conv(ct, &m)?
                    }
                    None => self.ety(value)?,
                };
                let op = self.expr_as(value, &ty)?;
                match pattern {
                    a::Pattern::Bind(n) => {
                        let l = self.new_local(n, ty.clone());
                        self.assign(Place::local(l), Rvalue::Use(op));
                        self.register_binding(l, &ty, self.session_top);
                        self.push_bind(n, Place::local(l), ty);
                    }
                    a::Pattern::Wild => {
                        let t = self.tmp(ty.clone());
                        self.assign(Place::local(t), Rvalue::Use(op));
                        if needs_drop(&ty) {
                            self.register(t, true);
                        }
                    }
                    p => {
                        let t = self.tmp(ty.clone());
                        self.assign(Place::local(t), Rvalue::Use(op));
                        if needs_drop(&ty) {
                            self.register(t, true);
                        }
                        self.pat_bind(p, &Place::local(t), &ty, None, self.session_top)?;
                    }
                }
                self.flush_temps(mark);
            }
            a::StmtKind::Assign { target, value } => {
                let Some((mut p, ty)) = self.place_expr(target)? else {
                    return bail("代入先が場所でない");
                };
                let want = super::peel(&ty).clone();
                let op = self.expr_as(value, &want)?;
                if is_ref(&ty) {
                    p = p.deref();
                }
                if self.session_top && p.proj.is_empty() {
                    if let Some(info) = self.session.as_mut() {
                        let stmt = info.marks.len().saturating_sub(1);
                        info.reinit.push(super::SessionLet {
                            local: p.base,
                            stmt,
                        });
                    }
                }
                self.assign(p, Rvalue::Use(op));
                self.flush_temps(mark);
            }
            a::StmtKind::Expr(e) => {
                self.expr(e)?;
                self.flush_temps(mark);
            }
            a::StmtKind::Return(_) if self.session_top => {
                return bail("再開できる実行の最上位に `return` は置けない");
            }
            a::StmtKind::Return(e) => {
                if let Some(e) = e {
                    let want = self.fb.ret_ty.clone();
                    let op = self.expr_as(e, &want)?;
                    self.assign(Place::local(0), Rvalue::Use(op));
                }
                self.early_return();
            }
            a::StmtKind::If(i) => {
                let line = s.span.line;
                self.if_stmt(i, line)?;
            }
            a::StmtKind::While { cond, body } => {
                let head = self.new_block();
                let bb = self.new_block();
                let exit = self.new_block();
                self.goto(head);
                self.fb.cur = head;
                self.fb.line = s.span.line;
                let op = self.expr(cond)?;
                self.flush_temps(mark);
                self.term(Term::Branch(op, bb, exit));
                self.fb.cur = bb;
                let scope_mark = self.fb.reg.len();
                self.fb.loops.push(super::LoopTarget {
                    head,
                    exit,
                    scope_mark,
                });
                let r = self.block(body);
                self.fb.loops.pop();
                r?;
                self.goto(head);
                self.fb.cur = exit;
            }
            a::StmtKind::Match {
                scrutinee, arms, ..
            } => {
                let arms: Vec<(&a::Pattern, Arm)> =
                    arms.iter().map(|x| (&x.pattern, Arm::B(&x.body))).collect();
                self.match_(scrutinee, arms, None)?;
                self.flush_temps(mark);
            }
            a::StmtKind::Break => {
                let Some(target) = self.fb.loops.last().copied() else {
                    return bail("`while` ループの外に `break` がある");
                };
                self.drop_from(target.scope_mark);
                self.goto(target.exit);
                self.dead();
            }
            a::StmtKind::Continue => {
                let Some(target) = self.fb.loops.last().copied() else {
                    return bail("`while` ループの外に `continue` がある");
                };
                self.drop_from(target.scope_mark);
                self.goto(target.head);
                self.dead();
            }
        }
        Ok(())
    }

    /// `return`・失敗する `?`: 本体の局所を逆順に破棄して終わりの基本ブロックへ。
    pub(super) fn early_return(&mut self) {
        // 再開できる実行の入口の関数では、早期の抜け（`return`・`?`）が「文の完了」と区別できない。入れ子も含めて拒否する。
        if self.fb.session_entry {
            self.session_err.get_or_insert_with(|| {
                "再開できる実行の入口の関数では `return` と `?` による早期の抜けを使えない（入れ子も含む）"
                    .to_string()
            });
        }
        let base = self.fb.body_base;
        self.drop_from(base);
        let epi = self.fb.epilogue;
        self.goto(epi);
        self.dead();
    }

    fn if_stmt(&mut self, i: &'a a::IfStmt, line: u32) -> R<()> {
        let mark = self.fb.reg.len();
        let op = self.expr(&i.cond)?;
        self.flush_temps(mark);
        let tb = self.new_block();
        let eb = self.new_block();
        let join = self.new_block();
        self.term(Term::Branch(op, tb, eb));
        self.fb.cur = tb;
        self.block(&i.then)?;
        self.goto(join);
        self.fb.cur = eb;
        match i.otherwise.as_deref() {
            None => {}
            Some(a::Else::Block(b)) => self.block(b)?,
            Some(a::Else::If(j)) => {
                self.fb.line = line;
                self.if_stmt(j, line)?;
            }
        }
        self.goto(join);
        self.fb.cur = join;
        Ok(())
    }

    // ---- match とパターン ----

    fn root_ref(&self, e: &a::Expr) -> Option<bool> {
        match e {
            a::Expr::Paren(i) => self.root_ref(i),
            a::Expr::Field { expr, .. } => self.root_ref(expr),
            a::Expr::SelfValue => match self.fb.self_local {
                Some(l) => match &self.fb.locals[l].ty {
                    ir::Ty::MutRef(_) => Some(true),
                    ir::Ty::Ref(_) => Some(false),
                    _ => None,
                },
                None => None,
            },
            a::Expr::Name(n) => match self.lookup(n)?.ty {
                ir::Ty::MutRef(_) => Some(true),
                ir::Ty::Ref(_) => Some(false),
                _ => None,
            },
            _ => None,
        }
    }

    pub(super) fn match_(
        &mut self,
        scrut: &'a a::Expr,
        arms: Vec<(&'a a::Pattern, Arm<'a>)>,
        res: Option<usize>,
    ) -> R<()> {
        let s = strip(scrut);
        let (place, sty, by_ref) = if let a::Expr::Unary {
            op: op @ (a::UnOp::Ref | a::UnOp::RefMut),
            expr: inner,
        } = s
        {
            let (p, ty) = self.expr_place(inner)?;
            (p, ty, Some(*op == a::UnOp::RefMut))
        } else if let Some((p, ty)) = self.place_expr(s)? {
            let br = match &ty {
                ir::Ty::MutRef(_) => Some(true),
                ir::Ty::Ref(_) => Some(false),
                _ => self.root_ref(s),
            };
            (p, ty, br)
        } else {
            let (p, ty) = self.expr_place(s)?;
            let br = match &ty {
                ir::Ty::MutRef(_) => Some(true),
                ir::Ty::Ref(_) => Some(false),
                _ => None,
            };
            (p, ty, br)
        };
        let join = self.new_block();
        for (pat, arm) in arms {
            let fail = self.new_block();
            self.pat_test(pat, &place, &sty, fail)?;
            let mark = self.enter_scope();
            self.pat_bind(pat, &place, &sty, by_ref, false)?;
            match arm {
                Arm::B(b) => self.block(b)?,
                Arm::E(e) => {
                    let m2 = self.fb.reg.len();
                    let op = match res {
                        Some(r) => {
                            let want = self.fb.locals[r].ty.clone();
                            self.expr_as(e, &want)?
                        }
                        None => self.expr(e)?,
                    };
                    if let Some(r) = res {
                        self.assign(Place::local(r), Rvalue::Use(op));
                    }
                    self.flush_temps(m2);
                }
            }
            self.exit_scope(mark);
            self.goto(join);
            self.fb.cur = fail;
        }
        // どの腕にも合わなかった場合（腕がすべて並んでいれば来ない）。
        self.term(Term::Unreachable);
        self.fb.cur = join;
        Ok(())
    }
}
