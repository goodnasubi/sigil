use super::{aggregate, strip, Fx, NOARGS};
use crate::codegen::SFn;
use crate::exec::StopKind;
use crate::ir::{Builtin, Operand, Place, Ty};
use cranelift_codegen::ir::condcodes::{FloatCC, IntCC};
use cranelift_codegen::ir::{types, AtomicRmwOp, InstBuilder, MemFlagsData, Value};
use cranelift_module::Module;

impl<'a, 'p> Fx<'a, 'p> {
    pub(super) fn call_direct(&mut self, g: usize, args: &[Value]) -> Value {
        // 確保器（`std.os.alloc`）の中の呼び出しは、スタックの検査をしない。確保器は下限の外の残りの範囲で一定量しか使わず、
        // 検査すると確保の途中で `exit_group(70)` になり、利用者の枠の破棄（巻き戻し）が行われなくなる（補足 G-2・C-6）。
        if !self.cg.p.funcs[g].name.starts_with("std.os.alloc.") {
            self.guard_stack();
        }
        let fr = self.cg.m.declare_func_in_func(self.cg.fids[g], self.b.func);
        let inst = self.b.ins().call(fr, args);
        let r = self.b.inst_results(inst).to_vec();
        self.after_call(r[1]);
        r[0]
    }

    /// 関数の値（`[関数の番地][環境の語]` の塊）を呼ぶ。
    pub(super) fn call_fnref(&mut self, fv: Value, args: &[Value]) -> Value {
        self.guard_stack();
        let (v, code) = self.call_fnref_raw(fv, args);
        self.after_call(code);
        v
    }

    /// 関数の値を呼んで（値, 符号）を返す（符号の確かめは呼び出し側）。
    pub(super) fn call_fnref_raw(&mut self, fv: Value, args: &[Value]) -> (Value, Value) {
        let fp = self.ld(fv, 0);
        let env = self.ld(fv, 8);
        let res = self.tmp(16);
        let (plain, clos, merge) = (
            self.b.create_block(),
            self.b.create_block(),
            self.b.create_block(),
        );
        let isplain = self.b.ins().icmp_imm_s(IntCC::Equal, env, 0);
        self.b.ins().brif(isplain, plain, NOARGS, clos, NOARGS);
        self.b.switch_to_block(plain);
        let sig = self.sigref(args.len());
        let inst = self.b.ins().call_indirect(sig, fp, args);
        let r = self.b.inst_results(inst).to_vec();
        let a = self.saddr(res);
        self.st(r[0], a, 0);
        self.st(r[1], a, 8);
        self.b.ins().jump(merge, NOARGS);
        self.b.switch_to_block(clos);
        let envp = self.b.ins().iadd_imm_s(fv, 8);
        let mut a2 = vec![envp];
        a2.extend_from_slice(args);
        let sig = self.sigref(a2.len());
        let inst = self.b.ins().call_indirect(sig, fp, &a2);
        let r = self.b.inst_results(inst).to_vec();
        let a = self.saddr(res);
        self.st(r[0], a, 0);
        self.st(r[1], a, 8);
        self.b.ins().jump(merge, NOARGS);
        self.b.switch_to_block(merge);
        let a = self.saddr(res);
        let v = self.ld(a, 0);
        let code = self.ld(a, 8);
        (v, code)
    }

    pub(super) fn finish_call(&mut self, v: Value, rty: &Ty, dty: &Ty, dest: &Place, next: usize) {
        let w = self.finish(v, rty, false, Some(dty));
        if dest.proj.is_empty() {
            if let Some(var) = self.vars.get(dest.base).copied().flatten() {
                self.b.def_var(var, w);
                self.b.ins().jump(self.blocks[next], NOARGS);
                return;
            }
        }
        let (da, _) = self.place(dest);
        self.store_drop(da, w, dty);
        self.b.ins().jump(self.blocks[next], NOARGS);
    }

    // --- 組み込み ---

    fn tag_is(&mut self, v: Value, tag: i64) -> Value {
        let t = self.ld(v, 0);
        let c = self.b.ins().icmp_imm_s(IntCC::Equal, t, tag);
        self.b2i(c)
    }

    pub(super) fn builtin(&mut self, b: Builtin, args: &[Operand], stop: usize) -> (Value, Ty) {
        use Builtin::*;
        let u = Ty::Unit;
        match b {
            ClientFetch | ClientFetchAuth | ClientMount => {
                unreachable!(
                    "`std.web.client` は `Program::client_use` で入口が拒否済み（ADR 0041、Issue #901）"
                )
            }
            UiText | UiDisplay | UiElement | UiFragment | UiAttrId | UiAttrClassName
            | UiAttrTitle | UiAttrLabelFor | UiAttrName | UiAttrPlaceholder | UiAttrDisabled
            | UiAttrChecked | UiAttrRequired | UiAttrValue | UiAttrInputKind | UiAttrHref
            | UiOnClick | UiOnSubmit | UiOnInput | UiOnCheck | UiUrl | UiMount | UiUnmount => {
                unreachable!(
                    "`std.ui` は `Program::ui_use` で入口が拒否済み（ADR 0040、Issue #889）"
                )
            }
            ListNew => {
                let e = self.ic(8);
                (self.rt("list_new", &[e]), u)
            }
            ListLen => {
                let (l, _) = self.val(&args[0]);
                (self.rt("list_len", &[l]), u)
            }
            ListIsEmpty => {
                let (l, _) = self.val(&args[0]);
                let n = self.rt("list_len", &[l]);
                let c = self.b.ins().icmp_imm_s(IntCC::Equal, n, 0);
                (self.b2i(c), u)
            }
            ListGet | ListGetMut => {
                let (l, _) = self.val(&args[0]);
                let (i, _) = self.val(&args[1]);
                let p = self.rt("list_get", &[l, i]);
                let c = self.b.ins().icmp_imm_s(IntCC::Equal, p, 0);
                let tag = self.b2i(c);
                (self.mk_enum(tag, &[p]), u)
            }
            ListPush => {
                let (l, lty) = self.val(&args[0]);
                let hint = match &lty {
                    Ty::List(e) => Some((**e).clone()),
                    _ => None,
                };
                let (x, _) = self.argf(&args[1], hint.as_ref());
                let a = self.zero_tmp(8);
                self.st(x, a, 0);
                self.rt("list_push", &[l, a]);
                (self.ic(0), u)
            }
            ListSumInt => {
                let (l, _) = self.val(&args[0]);
                let out = self.zero_tmp(8);
                let rc = self.rt("list_sum_int", &[l, out]);
                let code = self.cg.code_for(stop, Some(StopKind::Overflow), Some(""));
                let c = self.b.ins().icmp_imm_s(IntCC::NotEqual, rc, 0);
                self.fail_if(c, code);
                (self.ld(out, 0), u)
            }
            ListSumFloat => {
                let (l, _) = self.val(&args[0]);
                (self.rt("list_sum_float", &[l]), u)
            }
            ListMin | ListMax => {
                let (l, lty) = self.val(&args[0]);
                let elem = match strip(&lty) {
                    Ty::List(e) => *e,
                    _ => Ty::Int,
                };
                let n = self.rt("list_len", &[l]);
                let name = if b == ListMin { "min" } else { "max" };
                let code = self.cg.code_for(
                    stop,
                    Some(StopKind::StdRequiresViolated),
                    Some(&format!("List.{name} は self.len() > 0 を要求する")),
                );
                let c = self.b.ins().icmp_imm_s(IntCC::Equal, n, 0);
                self.fail_if(c, code);
                let elem_ty = elem.clone();
                // 最良の位置を持つ。最初の要素を仮の最良とし、`sigil_cmp_<k>` が望む向きを返したときだけ取り替える
                // （同順位は先のもの、比べられない相手（戻り 2）は取らない）。
                let want = if b == ListMax { 1 } else { -1 };
                let bs = self.tmp(8);
                let ba = self.saddr(bs);
                let z = self.ic(0);
                self.st(z, ba, 0);
                self.loop_range(n, |s, i| {
                    let ba = s.saddr(bs);
                    let bi = s.ld(ba, 0);
                    let pi = s.rt("list_get", &[l, i]);
                    let pb = s.rt("list_get", &[l, bi]);
                    let (xi, xb) = (s.ld(pi, 0), s.ld(pb, 0));
                    let c = s.cmp_val(&elem_ty, xi, xb);
                    let e = s.b.ins().icmp_imm_s(IntCC::Equal, c, want);
                    let better = s.b2i(e);
                    s.branch(
                        better,
                        |s| {
                            let ba = s.saddr(bs);
                            s.st(i, ba, 0);
                            s.ic(0)
                        },
                        |s| s.ic(0),
                    );
                });
                let ba = self.saddr(bs);
                let idx = self.ld(ba, 0);
                let p = self.rt("list_get", &[l, idx]);
                (p, Ty::Ref(Box::new(elem)))
            }
            ListMap => {
                let (l, lty) = self.val(&args[0]);
                let (f, ft) = self.own(&args[1]);
                let elem = match strip(&lty) {
                    Ty::List(e) => *e,
                    _ => Ty::Int,
                };
                let n = self.rt("list_len", &[l]);
                let e8 = self.ic(8);
                let outl = self.rt("list_new", &[e8]);
                let os = self.tmp(8);
                let oa = self.saddr(os);
                self.st(outl, oa, 0);
                self.loop_range(n, |s, i| {
                    let p = s.rt("list_get", &[l, i]);
                    let mut x = s.ld(p, 0);
                    if aggregate(&elem) {
                        x = s.shadow(&elem, x);
                    }
                    let r = s.call_fnref(f, &[x]);
                    let a = s.zero_tmp(8);
                    s.st(r, a, 0);
                    let oa = s.saddr(os);
                    let ol = s.ld(oa, 0);
                    s.rt("list_push", &[ol, a]);
                });
                let oa = self.saddr(os);
                let out = self.ld(oa, 0);
                self.drop_val(&ft, f);
                (out, u)
            }
            ListFind => {
                let (l, _) = self.val(&args[0]);
                let (f, ft) = self.own(&args[1]);
                let n = self.rt("list_len", &[l]);
                let res = self.tmp(8);
                let done = self.b.create_block();
                self.loop_range(n, |s, i| {
                    let p = s.rt("list_get", &[l, i]);
                    let r = s.call_fnref(f, &[p]);
                    let c = s.b.ins().icmp_imm_s(IntCC::NotEqual, r, 0);
                    let (found, cont) = (s.b.create_block(), s.b.create_block());
                    s.b.ins().brif(c, found, NOARGS, cont, NOARGS);
                    s.b.switch_to_block(found);
                    let e = s.mk_enum_c(0, &[p]);
                    let ra = s.saddr(res);
                    s.st(e, ra, 0);
                    s.b.ins().jump(done, NOARGS);
                    s.b.switch_to_block(cont);
                });
                let z = self.ic(0);
                let e = self.mk_enum_c(1, &[z]);
                let ra = self.saddr(res);
                self.st(e, ra, 0);
                self.b.ins().jump(done, NOARGS);
                self.b.switch_to_block(done);
                let ra = self.saddr(res);
                let out = self.ld(ra, 0);
                self.drop_val(&ft, f);
                (out, u)
            }
            ListMaxBy | ListMinBy => {
                let (l, _) = self.val(&args[0]);
                let (f, ft) = self.own(&args[1]);
                let kt = match strip(&ft) {
                    Ty::FnRef(_, r) => *r,
                    _ => Ty::Int,
                };
                let kts = strip(&kt);
                let want = if b == ListMaxBy { 1 } else { -1 };
                let n = self.rt("list_len", &[l]);
                // 最良の鍵と、その要素の添字（-1 は未定）。
                let (ks, is) = (self.tmp(8), self.tmp(8));
                let (ka, ia) = (self.saddr(ks), self.saddr(is));
                let z = self.ic(0);
                self.st(z, ka, 0);
                let m1 = self.ic(-1);
                self.st(m1, ia, 0);
                self.loop_range(n, |s, i| {
                    let p = s.rt("list_get", &[l, i]);
                    let k = s.call_fnref(f, &[p]);
                    let (ka, ia) = (s.saddr(ks), s.saddr(is));
                    let (bk, bi) = (s.ld(ka, 0), s.ld(ia, 0));
                    let first = s.b.ins().icmp_imm_s(IntCC::Equal, bi, -1);
                    let better = s.branch(
                        first,
                        |s| s.ic(1),
                        |s| {
                            let c = s.cmp_val(&kts, k, bk);
                            let e = s.b.ins().icmp_imm_s(IntCC::Equal, c, want);
                            s.b2i(e)
                        },
                    );
                    s.branch(
                        better,
                        |s| {
                            s.drop_val(&kt, bk);
                            let (ka, ia) = (s.saddr(ks), s.saddr(is));
                            s.st(k, ka, 0);
                            s.st(i, ia, 0);
                            s.ic(0)
                        },
                        |s| {
                            s.drop_val(&kt, k);
                            s.ic(0)
                        },
                    );
                });
                let (ka, ia) = (self.saddr(ks), self.saddr(is));
                let (bk, bi) = (self.ld(ka, 0), self.ld(ia, 0));
                self.drop_val(&kt, bk);
                self.drop_val(&ft, f);
                let none = self.b.ins().icmp_imm_s(IntCC::Equal, bi, -1);
                let r = self.branch(
                    none,
                    |s| {
                        let z = s.ic(0);
                        s.mk_enum_c(1, &[z])
                    },
                    |s| {
                        let p = s.rt("list_get", &[l, bi]);
                        s.mk_enum_c(0, &[p])
                    },
                );
                (r, u)
            }
            OptIsSome | ResIsOk => {
                let (v, _) = self.val(&args[0]);
                (self.tag_is(v, 0), u)
            }
            OptIsNone | ResIsErr => {
                let (v, _) = self.val(&args[0]);
                (self.tag_is(v, 1), u)
            }
            OptUnwrapOr | ResUnwrapOr => {
                let (v, vt) = self.own(&args[0]);
                let (d, dt) = self.own(&args[1]);
                let tag = self.ld(v, 0);
                let c = self.b.ins().icmp_imm_s(IntCC::Equal, tag, 0);
                let r = self.branch(
                    c,
                    |s| {
                        let pay = s.ld(v, 8);
                        let z = s.ic(0);
                        s.st(z, v, 8);
                        s.drop_val(&vt, v);
                        s.drop_val(&dt, d);
                        pay
                    },
                    |s| {
                        s.drop_val(&vt, v);
                        d
                    },
                );
                (r, dt)
            }
            OptMap => {
                let (v, vt) = self.own(&args[0]);
                let (f, ft) = self.own(&args[1]);
                let tag = self.ld(v, 0);
                let c = self.b.ins().icmp_imm_s(IntCC::Equal, tag, 0);
                let r = self.branch(
                    c,
                    |s| {
                        let x = s.ld(v, 8);
                        let z = s.ic(0);
                        s.st(z, v, 8);
                        s.drop_val(&vt, v);
                        let r = s.call_fnref(f, &[x]);
                        s.mk_enum_c(0, &[r])
                    },
                    |s| {
                        s.drop_val(&vt, v);
                        let z = s.ic(0);
                        s.mk_enum_c(1, &[z])
                    },
                );
                self.drop_val(&ft, f);
                (r, u)
            }
            OptOkOr => {
                let (v, vt) = self.own(&args[0]);
                let (e, et) = self.own(&args[1]);
                let tag = self.ld(v, 0);
                let c = self.b.ins().icmp_imm_s(IntCC::Equal, tag, 0);
                let pay = self.branch(
                    c,
                    |s| {
                        let x = s.ld(v, 8);
                        let z = s.ic(0);
                        s.st(z, v, 8);
                        s.drop_val(&vt, v);
                        s.drop_val(&et, e);
                        x
                    },
                    |s| {
                        s.drop_val(&vt, v);
                        e
                    },
                );
                (self.mk_enum(tag, &[pay]), u)
            }
            ResOk => {
                let (v, vt) = self.own(&args[0]);
                let tag = self.ld(v, 0);
                let c = self.b.ins().icmp_imm_s(IntCC::Equal, tag, 0);
                let r = self.branch(
                    c,
                    |s| {
                        let x = s.ld(v, 8);
                        let z = s.ic(0);
                        s.st(z, v, 8);
                        s.drop_val(&vt, v);
                        s.mk_enum_c(0, &[x])
                    },
                    |s| {
                        s.drop_val(&vt, v);
                        let z = s.ic(0);
                        s.mk_enum_c(1, &[z])
                    },
                );
                (r, u)
            }
            ResMap | ResMapErr => {
                let (v, vt) = self.own(&args[0]);
                let (f, ft) = self.own(&args[1]);
                let tag = self.ld(v, 0);
                let c = self.b.ins().icmp_imm_s(IntCC::Equal, tag, 0);
                let map_ok = b == ResMap;
                let r = self.branch(
                    c,
                    |s| {
                        let x = s.ld(v, 8);
                        let z = s.ic(0);
                        s.st(z, v, 8);
                        s.drop_val(&vt, v);
                        let y = if map_ok { s.call_fnref(f, &[x]) } else { x };
                        s.mk_enum_c(0, &[y])
                    },
                    |s| {
                        let x = s.ld(v, 8);
                        let z = s.ic(0);
                        s.st(z, v, 8);
                        s.drop_val(&vt, v);
                        let y = if map_ok { x } else { s.call_fnref(f, &[x]) };
                        s.mk_enum_c(1, &[y])
                    },
                );
                self.drop_val(&ft, f);
                (r, u)
            }
            StrLen => {
                let (s, _) = self.val(&args[0]);
                (self.rt("str_len", &[s]), u)
            }
            StrByteLen => {
                let (s, _) = self.val(&args[0]);
                (self.rt("str_bytes", &[s]), u)
            }
            StrIsEmpty | PathIsEmpty => {
                let (s, _) = self.val(&args[0]);
                (self.rt("str_is_empty", &[s]), u)
            }
            StrTrim => {
                let (s, _) = self.val(&args[0]);
                (self.rt("str_trim", &[s]), u)
            }
            StrLines => {
                let (s, _) = self.val(&args[0]);
                (self.rt("str_lines", &[s]), u)
            }
            StrParseInt => {
                let (s, _) = self.val(&args[0]);
                let out = self.zero_tmp(8);
                let ok = self.rt("str_parse_int", &[s, out]);
                let isbad = self.b.ins().icmp_imm_s(IntCC::Equal, ok, 0);
                let tag = self.b2i(isbad);
                let good = self.b.ins().icmp_imm_s(IntCC::NotEqual, ok, 0);
                let n = self.ld(out, 0);
                let z = self.ic(0);
                let pay = self.b.ins().select(good, n, z);
                (self.mk_enum(tag, &[pay]), u)
            }
            PathNew => {
                let (s, _) = self.val(&args[0]);
                (self.rt("str_clone", &[s]), u)
            }
            PathJoin => {
                let (a, _) = self.val(&args[0]);
                let (c, _) = self.val(&args[1]);
                let (ap, al) = (self.rt("str_data", &[a]), self.rt("str_bytes", &[a]));
                let (cp, cl) = (self.rt("str_data", &[c]), self.rt("str_bytes", &[c]));
                // `std.core.path.join` が文字列の頭をそのまま返す（補足 C-7 の 3-6b）
                (self.rt("path_join", &[ap, al, cp, cl]), u)
            }
            PathFileName | PathParent => {
                let (a, _) = self.val(&args[0]);
                let (ap, al) = (self.rt("str_data", &[a]), self.rt("str_bytes", &[a]));
                let name = if b == PathFileName {
                    "path_file_name"
                } else {
                    "path_parent"
                };
                // 頭の番地か、なければ 0（空番地）
                let st = self.rt(name, &[ap, al]);
                let c = self.b.ins().icmp_imm_s(IntCC::NotEqual, st, 0);
                let r = self.branch(
                    c,
                    |s| s.mk_enum_c(0, &[st]),
                    |s| {
                        let z = s.ic(0);
                        s.mk_enum_c(1, &[z])
                    },
                );
                (r, u)
            }
            CellNew | SharedNew => {
                let (x, _) = self.own(&args[0]);
                let blk = self.blk(8);
                self.st(x, blk, 0);
                (blk, u)
            }
            SyncSharedBorrow => {
                let (v, ty) = self.val(&args[0]);
                match strip(&ty) {
                    Ty::Shared(i) => match *i {
                        Ty::Cell(t) => (self.ld(v, 0), Ty::Ref(t)),
                        _ => (self.unsupported("borrow の対象が SyncShared でない"), u),
                    },
                    _ => (self.unsupported("borrow の対象が SyncShared でない"), u),
                }
            }
            SharedGet | SyncSharedGet => {
                let (v, ty) = self.val(&args[0]);
                let (w, inner) = match strip(&ty) {
                    Ty::Shared(i) => match *i {
                        Ty::Cell(t) => {
                            let c = self.ld(v, 0);
                            (self.ld(c, 0), *t)
                        }
                        t => (self.ld(v, 0), t),
                    },
                    Ty::Cell(t) => (self.ld(v, 0), *t),
                    _ => {
                        return (self.unsupported("get の対象が Shared/Cell でない"), u);
                    }
                };
                let w = if aggregate(&inner) {
                    self.shadow(&inner, w)
                } else {
                    w
                };
                (w, inner)
            }
            SharedSet | AtomicStore => {
                let (v, ty) = self.val(&args[0]);
                let (n, _) = self.own(&args[1]);
                let (cell, inner) = match strip(&ty) {
                    Ty::Shared(i) => match *i {
                        Ty::Cell(t) => (self.ld(v, 0), *t),
                        _ => return (self.unsupported("set の対象が Shared<Cell> でない"), u),
                    },
                    Ty::Cell(t) => (v, *t),
                    _ => return (self.unsupported("set の対象が Shared<Cell> でない"), u),
                };
                let old = self.ld(cell, 0);
                self.st(n, cell, 0);
                self.drop_val(&inner, old);
                (self.ic(0), u)
            }
            IntMinValue => (self.ic(i64::MIN), u),
            ToFloat => {
                let (x, _) = self.val(&args[0]);
                let f = self.b.ins().fcvt_from_sint(types::F64, x);
                (self.b.ins().bitcast(types::I64, MemFlagsData::new(), f), u)
            }
            ToInt => {
                let (x, _) = self.val(&args[0]);
                let f = self.b.ins().bitcast(types::F64, MemFlagsData::new(), x);
                let lo = self.b.ins().f64const(-9_223_372_036_854_775_808.0_f64);
                let hi = self.b.ins().f64const(9_223_372_036_854_775_808.0_f64);
                let c1 = self.b.ins().fcmp(FloatCC::GreaterThanOrEqual, f, lo);
                let c2 = self.b.ins().fcmp(FloatCC::LessThan, f, hi);
                let ok = self.b.ins().band(c1, c2);
                let okw = self.b2i(ok);
                let tag = self.b.ins().bxor_imm_s(okw, 1);
                let n = self.b.ins().fcvt_to_sint_sat(types::I64, f);
                (self.mk_enum(tag, &[n]), u)
            }
            ConsoleLog => {
                // 表示は生成した `sigil_show_<k>` でバッファへ組み立て、文字列は作らない（補足 H-6）。
                let (v, ty) = self.val(&args[0]);
                self.scall(SFn::Begin, &[]);
                let q = self.ic(0);
                self.show_gen(&ty, v, q);
                let (p, n) = self.show_buf();
                self.rt("console_log", &[p, n]);
                self.scall(SFn::End, &[]);
                (self.ic(0), u)
            }
            EnvGet => {
                let (name, _) = self.val(&args[0]);
                let p = self.rt("str_data", &[name]);
                let n = self.rt("str_bytes", &[name]);
                let st = self.rt("env_get", &[p, n]);
                let found = self.b.ins().icmp_imm_s(IntCC::NotEqual, st, 0);
                let r = self.branch(
                    found,
                    |s| s.mk_enum_c(0, &[st]),
                    |s| {
                        let z = s.ic(0);
                        s.mk_enum_c(1, &[z])
                    },
                );
                (r, u)
            }
            EnvArgs => (self.env_args(), Ty::List(Box::new(Ty::Str))),
            // SIR の組み込み呼び出しは Term::Call で表す。Fx::term の ProcessExit 専用分岐が
            // 通常の組み込み処理へ渡す前に start_exit を生成する。
            ProcessExit => unreachable!("明示終了は呼び出しの終端で処理する"),
            FsRead => {
                let (path, _) = self.val(&args[0]);
                let (pp, pl) = (self.rt("str_data", &[path]), self.rt("str_bytes", &[path]));
                let ok = self.zero_tmp(8);
                // 成功なら文字列の頭、失敗なら 0 と `ok` に `IoError` の腕の番号（`std.os.fs.read`）
                let st = self.rt("fs_read", &[pp, pl, ok]);
                let c = self.b.ins().icmp_imm_s(IntCC::NotEqual, st, 0);
                let r = self.branch(
                    c,
                    |s| s.mk_enum_c(0, &[st]),
                    |s| {
                        let io = s.io_error(ok, path);
                        s.mk_enum_c(1, &[io])
                    },
                );
                (r, u)
            }
            FsWrite => {
                let (path, _) = self.val(&args[0]);
                let (text, _) = self.val(&args[1]);
                let (pp, pl) = (self.rt("str_data", &[path]), self.rt("str_bytes", &[path]));
                let (tp, tl) = (self.rt("str_data", &[text]), self.rt("str_bytes", &[text]));
                let ok = self.zero_tmp(8);
                let rc = self.rt("fs_write", &[pp, pl, tp, tl, ok]);
                let c = self.b.ins().icmp_imm_s(IntCC::Equal, rc, 0);
                let r = self.branch(
                    c,
                    |s| {
                        let z = s.ic(0);
                        let unit = s.mk_enum_c(0, &[z]);
                        let _ = unit;
                        let z = s.ic(0);
                        s.mk_enum_c(0, &[z])
                    },
                    |s| {
                        let io = s.io_error(ok, path);
                        s.mk_enum_c(1, &[io])
                    },
                );
                (r, u)
            }
            FsReadBytes => {
                let (path, _) = self.val(&args[0]);
                let (max, _) = self.val(&args[1]);
                let pp = self.rt("str_data", &[path]);
                let pl = self.rt("str_bytes", &[path]);
                let kind = self.zero_tmp(16);
                let bytes = self.rt("fs_read_bytes", &[pp, pl, max, kind]);
                let c = self.b.ins().icmp_imm_s(IntCC::NotEqual, bytes, 0);
                let r = self.branch(
                    c,
                    |s| s.mk_enum_c(0, &[bytes]),
                    |s| {
                        let err = s.binary_io_error(kind, path, max);
                        s.mk_enum_c(1, &[err])
                    },
                );
                (r, u)
            }
            FsWriteBytes => {
                let (path, _) = self.val(&args[0]);
                let (bytes, _) = self.val(&args[1]);
                let (max, _) = self.val(&args[2]);
                let pp = self.rt("str_data", &[path]);
                let pl = self.rt("str_bytes", &[path]);
                // Bytes の頭の配置は複製せず、既存 core.bytes の窓口だけを使う。
                let dp = self.rt("bytes_data", &[bytes]);
                let dl = self.rt("bytes_len", &[bytes]);
                let kind = self.zero_tmp(16);
                let rc = self.rt("fs_write_bytes", &[pp, pl, dp, dl, max, kind]);
                let c = self.b.ins().icmp_imm_s(IntCC::Equal, rc, 0);
                let r = self.branch(
                    c,
                    |s| {
                        let z = s.ic(0);
                        s.mk_enum_c(0, &[z])
                    },
                    |s| {
                        let err = s.binary_io_error(kind, path, max);
                        s.mk_enum_c(1, &[err])
                    },
                );
                (r, u)
            }
            Compare(op) => {
                let (x, tx) = self.val(&args[0]);
                let (y, _) = self.val(&args[1]);
                (self.compare(op, &tx, x, y), u)
            }
            CtEq => {
                let (a, _) = self.val(&args[0]);
                let (b, _) = self.val(&args[1]);
                // `rt` が `'i'` の戻りを `sextend` で 64 ビットにするので、ここで広げ直さない
                (self.rt("bytes_ct_eq", &[a, b]), u)
            }
            StrAsBytes => {
                let (s, _) = self.val(&args[0]);
                // 文字列の中身をそのまま複製する（ランタイムの関数は使わない。補足 F-9）
                let p = self.rt("str_data", &[s]);
                let n = self.rt("str_bytes", &[s]);
                (self.rt("bytes_from_raw", &[p, n]), u)
            }
            IntRotl => {
                let (x, _) = self.val(&args[0]);
                let (n, _) = self.val(&args[1]);
                let (w, _) = self.val(&args[2]);
                (self.rt("int_rotl", &[x, n, w]), u)
            }
            IntRotr => {
                let (x, _) = self.val(&args[0]);
                let (n, _) = self.val(&args[1]);
                let (w, _) = self.val(&args[2]);
                (self.rt("int_rotr", &[x, n, w]), u)
            }
            IntRotr32 => {
                let (x, _) = self.val(&args[0]);
                let (n, _) = self.val(&args[1]);
                (self.rt("int_rotr32", &[x, n]), u)
            }
            IntAshr => {
                let (x, _) = self.val(&args[0]);
                let (n, _) = self.val(&args[1]);
                (self.b.ins().sshr(x, n), u)
            }
            // 浮動小数は i64 のビット列で持つので、読み替えは恒等（ADR 0025 補足 C-3）。
            FloatToBits | FloatFromBits => (self.val(&args[0]).0, u),
            BytesNew => (self.rt("bytes_new", &[]), u),
            BytesWithCapacity => {
                let (c, _) = self.val(&args[0]);
                (self.rt("bytes_with_capacity", &[c]), u)
            }
            BytesFromList => {
                // 一覧の要素を順に積む。0..=255 の外が見つかったら、以降は積まずに、最後に解放して Err（補足 F-9）
                let (l, _) = self.val(&args[0]);
                let n = self.rt("list_len", &[l]);
                let nb = self.rt("bytes_with_capacity", &[n]);
                let bs = self.tmp(8);
                let ba = self.saddr(bs);
                self.st(nb, ba, 0);
                let bad = self.zero_tmp(8);
                self.loop_range(n, |s, i| {
                    let bd = s.ld(bad, 0);
                    let live = s.b.ins().icmp_imm_s(IntCC::Equal, bd, 0);
                    s.branch(
                        live,
                        |s| {
                            let p = s.rt("list_get", &[l, i]);
                            let x = s.ld(p, 0);
                            let c255 = s.ic(255);
                            let out = s.b.ins().icmp(IntCC::UnsignedGreaterThan, x, c255);
                            s.branch(
                                out,
                                |s| {
                                    let one = s.ic(1);
                                    s.st(one, bad, 0);
                                    s.ic(0)
                                },
                                |s| {
                                    let ba = s.saddr(bs);
                                    let b = s.ld(ba, 0);
                                    s.rt("bytes_push", &[b, x]);
                                    s.ic(0)
                                },
                            )
                        },
                        |s| s.ic(0),
                    );
                });
                let bd = self.ld(bad, 0);
                let isbad = self.b.ins().icmp_imm_s(IntCC::NotEqual, bd, 0);
                let r = self.branch(
                    isbad,
                    |s| {
                        let ba = s.saddr(bs);
                        let b = s.ld(ba, 0);
                        s.rt("bytes_free", &[b]);
                        let e = s.str_lit("0..=255 の範囲外");
                        s.mk_enum_c(1, &[e])
                    },
                    |s| {
                        let ba = s.saddr(bs);
                        let b = s.ld(ba, 0);
                        s.mk_enum_c(0, &[b])
                    },
                );
                (r, u)
            }
            BytesLen => {
                let (b, _) = self.val(&args[0]);
                (self.rt("bytes_len", &[b]), u)
            }
            BytesIsEmpty => {
                let (b, _) = self.val(&args[0]);
                (self.rt("bytes_is_empty", &[b]), u)
            }
            BytesGet => {
                let (b, _) = self.val(&args[0]);
                let (i, _) = self.val(&args[1]);
                let out = self.zero_tmp(8);
                let ok = self.rt("bytes_get", &[b, i, out]);
                let isbad = self.b.ins().icmp_imm_s(IntCC::Equal, ok, 0);
                let tag = self.b2i(isbad);
                let good = self.b.ins().icmp_imm_s(IntCC::NotEqual, ok, 0);
                let n = self.ld(out, 0);
                let z = self.ic(0);
                let pay = self.b.ins().select(good, n, z);
                (self.mk_enum(tag, &[pay]), u)
            }
            BytesSet => {
                let (b, _) = self.val(&args[0]);
                let (i, _) = self.val(&args[1]);
                let (val, _) = self.val(&args[2]);
                // 戻りは 0（成功）・1（添字が範囲外）・2（値が範囲外）。`Err` の文字列はここで作る（補足 F-2・F-11 の 5）。
                let rc = self.rt("bytes_set", &[b, i, val]);
                let c = self.b.ins().icmp_imm_s(IntCC::Equal, rc, 0);
                let r = self.branch(
                    c,
                    |s| {
                        let z = s.ic(0);
                        s.mk_enum_c(0, &[z])
                    },
                    |s| {
                        let is_idx = s.b.ins().icmp_imm_s(IntCC::Equal, rc, 1);
                        let e = s.branch(
                            is_idx,
                            |s| s.str_lit("インデックスが範囲外"),
                            |s| s.str_lit("バイト値が 0..=255 の範囲外"),
                        );
                        s.mk_enum_c(1, &[e])
                    },
                );
                (r, u)
            }
            BytesPush => {
                let (b, _) = self.val(&args[0]);
                let (val, _) = self.val(&args[1]);
                self.rt("bytes_push", &[b, val]);
                (self.ic(0), u)
            }
            BytesSlice => {
                let (b, _) = self.val(&args[0]);
                let (st, _) = self.val(&args[1]);
                let (en, _) = self.val(&args[2]);
                // 不正な範囲は空番地。`Err` の文字列はここで作る（補足 F-2）。
                let res = self.rt("bytes_slice", &[b, st, en]);
                let c = self.b.ins().icmp_imm_s(IntCC::NotEqual, res, 0);
                let r = self.branch(
                    c,
                    |s| s.mk_enum_c(0, &[res]),
                    |s| {
                        let e = s.str_lit("スライス範囲が不正");
                        s.mk_enum_c(1, &[e])
                    },
                );
                (r, u)
            }
            BytesConcat => {
                let (b1, _) = self.val(&args[0]);
                let (b2, _) = self.val(&args[1]);
                (self.rt("bytes_concat", &[b1, b2]), u)
            }
            BytesExtend => {
                let (b1, _) = self.val(&args[0]);
                let (b2, _) = self.val(&args[1]);
                self.rt("bytes_extend", &[b1, b2]);
                (self.ic(0), u)
            }
            BytesToStringUtf8 => {
                // 検査と構築は `std.core.string.from_utf8`。失敗の文言は Rust の `Utf8Error` と同じ（補足 F-5）
                let (b, _) = self.val(&args[0]);
                let p = self.rt("bytes_data", &[b]);
                let n = self.rt("bytes_len", &[b]);
                let info = self.zero_tmp(16);
                let st = self.rt("str_from_utf8", &[p, n, info]);
                let ok = self.b.ins().icmp_imm_s(IntCC::NotEqual, st, 0);
                let r = self.branch(
                    ok,
                    |s| s.mk_enum_c(0, &[st]),
                    |s| {
                        let up = s.ld(info, 0);
                        let el = s.ld(info, 8);
                        // 数の表示は生成した表示で組み立て、文字列として取り出す（補足 H-1）。
                        s.scall(SFn::Begin, &[]);
                        let q = s.ic(0);
                        s.show_gen(&Ty::Int, up, q);
                        let ups = s.scall(SFn::EndStr, &[]);
                        let iszero = s.b.ins().icmp_imm_s(IntCC::Equal, el, 0);
                        let msg = s.branch(
                            iszero,
                            |s| {
                                let a = s.str_lit("incomplete utf-8 byte sequence from index ");
                                let m = s.rt("str_concat", &[a, ups]);
                                s.rt("str_free", &[a]);
                                m
                            },
                            |s| {
                                let a = s.str_lit("invalid utf-8 sequence of ");
                                s.scall(SFn::Begin, &[]);
                                let q = s.ic(0);
                                s.show_gen(&Ty::Int, el, q);
                                let els = s.scall(SFn::EndStr, &[]);
                                let m1 = s.rt("str_concat", &[a, els]);
                                let c = s.str_lit(" bytes from index ");
                                let m2 = s.rt("str_concat", &[m1, c]);
                                let m3 = s.rt("str_concat", &[m2, ups]);
                                for t in [a, els, m1, c, m2] {
                                    s.rt("str_free", &[t]);
                                }
                                m3
                            },
                        );
                        s.rt("str_free", &[ups]);
                        s.mk_enum_c(1, &[msg])
                    },
                );
                (r, u)
            }
            BytesPushU16Be => {
                let (b, _) = self.val(&args[0]);
                let (v, _) = self.val(&args[1]);
                self.rt("bytes_push_u16_be", &[b, v]);
                (self.ic(0), u)
            }
            BytesPushU32Be => {
                let (b, _) = self.val(&args[0]);
                let (v, _) = self.val(&args[1]);
                self.rt("bytes_push_u32_be", &[b, v]);
                (self.ic(0), u)
            }
            BytesPushU64Be => {
                let (b, _) = self.val(&args[0]);
                let (v, _) = self.val(&args[1]);
                self.rt("bytes_push_u64_be", &[b, v]);
                (self.ic(0), u)
            }
            BytesPushU32Le => {
                let (b, _) = self.val(&args[0]);
                let (v, _) = self.val(&args[1]);
                self.rt("bytes_push_u32_le", &[b, v]);
                (self.ic(0), u)
            }
            BytesReadU32Be => {
                let (b, _) = self.val(&args[0]);
                let (o, _) = self.val(&args[1]);
                let out = self.zero_tmp(8);
                let ok = self.rt("bytes_read_u32_be", &[b, o, out]);
                let isbad = self.b.ins().icmp_imm_s(IntCC::Equal, ok, 0);
                let tag = self.b2i(isbad);
                let good = self.b.ins().icmp_imm_s(IntCC::NotEqual, ok, 0);
                let n = self.ld(out, 0);
                let z = self.ic(0);
                let pay = self.b.ins().select(good, n, z);
                (self.mk_enum(tag, &[pay]), u)
            }
            RawAddrNull => (self.ic(0), u),
            RawAddrToInt => {
                let (a, _) = self.val(&args[0]);
                (a, u)
            }
            RawIntToAddr => {
                let (v, _) = self.val(&args[0]);
                (v, u)
            }
            RawOffset => {
                let (a, _) = self.val(&args[0]);
                let (n, _) = self.val(&args[1]);
                (self.b.ins().iadd(a, n), u)
            }
            RawLoadU8 => {
                let (a, _) = self.val(&args[0]);
                let b = self.b.ins().load(types::I8, MemFlagsData::trusted(), a, 0);
                (self.b.ins().uextend(types::I64, b), u)
            }
            RawStoreU8 => {
                let (a, _) = self.val(&args[0]);
                let (v, _) = self.val(&args[1]);
                let b = self.b.ins().ireduce(types::I8, v);
                self.b.ins().store(MemFlagsData::trusted(), b, a, 0);
                (self.ic(0), u)
            }
            RawLoadI64 | RawLoadAddr => {
                let (a, _) = self.val(&args[0]);
                (
                    self.b.ins().load(types::I64, MemFlagsData::trusted(), a, 0),
                    u,
                )
            }
            RawStoreI64 | RawStoreAddr => {
                let (a, _) = self.val(&args[0]);
                let (v, _) = self.val(&args[1]);
                self.b.ins().store(MemFlagsData::trusted(), v, a, 0);
                (self.ic(0), u)
            }
            RawCopy => {
                let (dst, _) = self.val(&args[0]);
                let (src, _) = self.val(&args[1]);
                let (n, _) = self.val(&args[2]);
                self.rt("memmove", &[dst, src, n]);
                (self.ic(0), u)
            }
            RawSet => {
                let (dst, _) = self.val(&args[0]);
                let (byte, _) = self.val(&args[1]);
                let (n, _) = self.val(&args[2]);
                self.rt("memset", &[dst, byte, n]);
                (self.ic(0), u)
            }
            RawAlloc => {
                let (size, _) = self.val(&args[0]);
                let (align, _) = self.val(&args[1]);
                // 常に Sigil 製の確保器のシム（ADR 0025 補足 C-2。Rust の確保器とは混在させない）。
                if !self.cg.rt.contains_key("raw_alloc") {
                    return (self.unsupported("確保器 std.os.alloc が結ばれていない"), u);
                }
                (self.rt("raw_alloc", &[size, align]), u)
            }
            RawFree => {
                let (a, _) = self.val(&args[0]);
                let (size, _) = self.val(&args[1]);
                let (align, _) = self.val(&args[2]);
                if !self.cg.rt.contains_key("raw_free") {
                    return (self.unsupported("確保器 std.os.alloc が結ばれていない"), u);
                }
                self.rt("raw_free", &[a, size, align]);
                (self.ic(0), u)
            }
            RawSyscall => {
                let (n, _) = self.val(&args[0]);
                let (a0, _) = self.val(&args[1]);
                let (a1, _) = self.val(&args[2]);
                let (a2, _) = self.val(&args[3]);
                let (a3, _) = self.val(&args[4]);
                let (a4, _) = self.val(&args[5]);
                let (a5, _) = self.val(&args[6]);
                (self.rt("syscall6", &[n, a0, a1, a2, a3, a4, a5]), u)
            }
            // 原子的な操作（ADR 0030 決定 5）。Cranelift の原子命令で直接生成する（逐次一貫）。
            // 番地は 8 バイト整列の生きた領域であることを前提の文が課す（評価器は実行時に検査する）。
            RawAtomicLoadI64 => {
                let (a, _) = self.val(&args[0]);
                let v = self
                    .b
                    .ins()
                    .atomic_load(types::I64, MemFlagsData::trusted(), a);
                (v, u)
            }
            RawAtomicStoreI64 => {
                let (a, _) = self.val(&args[0]);
                let (v, _) = self.val(&args[1]);
                self.b.ins().atomic_store(MemFlagsData::trusted(), v, a);
                (self.ic(0), u)
            }
            RawAtomicAddI64 | RawAtomicSwapI64 => {
                let (a, _) = self.val(&args[0]);
                let (v, _) = self.val(&args[1]);
                let op = if b == RawAtomicAddI64 {
                    AtomicRmwOp::Add
                } else {
                    AtomicRmwOp::Xchg
                };
                let old = self
                    .b
                    .ins()
                    .atomic_rmw(types::I64, MemFlagsData::trusted(), op, a, v);
                (old, u)
            }
            RawAtomicCasI64 => {
                let (a, _) = self.val(&args[0]);
                let (expected, _) = self.val(&args[1]);
                let (new, _) = self.val(&args[2]);
                let old = self
                    .b
                    .ins()
                    .atomic_cas(MemFlagsData::trusted(), a, expected, new);
                (old, u)
            }
            RawAtomicFence => {
                self.b.ins().fence();
                (self.ic(0), u)
            }
            // 並行処理の操作（ADR 0030 決定 1、PR 5-2d）。中断点は `func/task.rs` が作る（再開可能な入口の中）。
            // ここへ来るのは、中断しない操作と、入れ子の呼び出しの中の中断点（評価器と同じ停止）。
            // fd の待ち（ADR 0031 決定 1-1、PR 6-3c）。中断点は `func/task.rs` が作る。
            // 複数ルートの入口（ADR 0031 決定 4）。`task.roots`・`reserve` の中断点も `func/task.rs` が作る。
            RootsScope | RootReserve | RootStart | IoWaitFd | TaskScope | TaskAllOk | TaskRace
            | TaskTimeout | TaskYield | TaskSleep | TaskChannel | ScopeSpawn | TaskJoin
            | ChanSend | ChanRecv | SyncSharedNew | LockNew | LockAcquire | LockGuardGet
            | LockGuardGetMut | AtomicNew | AtomicLoad | CapacityNew | CapacityTryAcquire => {
                self.task_builtin(b, args, stop).expect("並行処理の操作")
            }
        }
    }

    /// バイナリ I/O の内部出力を通常の列挙型へ結ぶ。パスは Io のときだけ複製する。
    fn binary_io_error(&mut self, kind_slot: Value, path: Value, max: Value) -> Value {
        let k = self
            .b
            .ins()
            .load(types::I64, MemFlagsData::new(), kind_slot, 0);
        let io = self.b.ins().icmp_imm_s(IntCC::Equal, k, 4);
        self.branch(
            io,
            |s| {
                let slot = s.b.ins().iadd_imm_s(kind_slot, 8);
                let err = s.io_error(slot, path);
                s.mk_enum_c(4, &[err])
            },
            |s| {
                let a = s.b.ins().icmp_imm_s(IntCC::Equal, k, 0);
                let b = s.b.ins().icmp_imm_s(IntCC::Equal, k, 2);
                let payload = s.b.ins().bor(a, b);
                s.branch(payload, |s| s.mk_enum(k, &[max]), |s| s.mk_enum(k, &[]))
            },
        )
    }

    /// `IoError(kind, path)` の塊（`kind_slot` に 32 ビットの種別が入っている）。
    fn io_error(&mut self, kind_slot: Value, path: Value) -> Value {
        let k = self
            .b
            .ins()
            .load(types::I32, MemFlagsData::new(), kind_slot, 0);
        let kw = self.b.ins().uextend(types::I64, k);
        // 借りた経路は呼び出し側が解放するので、エラーの値は自分の複製を持つ。
        let own = self.rt("str_clone", &[path]);
        self.mk_enum(kw, &[own])
    }
}
