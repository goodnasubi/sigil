//! 型ごとに生成する補助関数: 破棄・等しさ・順序・複写・（検証用の）表示・関数値の呼び出し・検証用の窓口。

use super::asm::*;
use super::rt::*;
use super::types::*;
use super::Prog;
use crate::ir::*;

pub struct Fx {
    pub params: Vec<u8>,
    pub results: Vec<u8>,
    pub locals: Vec<u8>,
    pub body: Asm,
}

pub fn fx(params: &[u8], results: &[u8], locals: &[u8], body: Asm) -> Fx {
    Fx {
        params: params.to_vec(),
        results: results.to_vec(),
        locals: locals.to_vec(),
        body,
    }
}

fn heap_fields(tys: &[Ty]) -> Vec<(usize, &Ty)> {
    tys.iter().enumerate().filter(|(_, t)| is_heap(t)).collect()
}

/// 欄の値（所有値）を作業スタックへ積む。`p` は集成値の番地を持つ局所。
fn push_field(pg: &Prog, a: &mut Asm, t: &Ty, p: u32, off: u32) {
    a.i32c(pg.tys.id(t) as i32)
        .lget(p)
        .i32_load(off)
        .call(pg.ib + F_WS_PUSH);
}

/// 破棄の入口 `drop_all(tid, ptr)`。作業スタックで反復し、再帰しない。値自身の後に欄・要素を宣言順にたどる。
pub fn drop_all(pg: &Prog) -> Fx {
    let n = pg.tys.len();
    let mut a = Asm::new();
    // locals: 2 t, 3 p, 4 i, 5 n, 6 buf, 7 tag, 8 rc
    a.lget(1).i32_eqz().if_(VOID).ret().end();
    a.lget(0).lget(1).call(pg.ib + F_WS_PUSH);
    if n == 0 {
        return fx(&[I32, I32], &[], &[I32; 7], a);
    }
    a.block(VOID).loop_(VOID);
    a.gget(G_WS_LEN).i32_eqz().br_if(1);
    a.gget(G_WS_LEN).i32c(1).i32_sub().gset(G_WS_LEN);
    a.gget(G_WS_BASE)
        .gget(G_WS_LEN)
        .i32c(3)
        .i32_shl()
        .i32_add()
        .lset(8);
    a.lget(8).i32_load(0).lset(2);
    a.lget(8).i32_load(4).lset(3);
    a.lget(3).i32_eqz().br_if(0);
    for _ in 0..n {
        a.block(VOID);
    }
    let targets: Vec<u32> = (0..n).collect();
    a.lget(2).br_table(&targets, n - 1);
    for k in 0..n {
        a.end();
        let ty = pg.tys.list[k as usize].clone();
        match &ty {
            Ty::Str => {
                a.lget(3).call(pg.ib + F_FREE);
            }
            Ty::Bytes => {
                a.lget(3)
                    .i32_load(8)
                    .i32_eqz()
                    .i32_eqz()
                    .if_(VOID)
                    .lget(3)
                    .i32_load(8)
                    .call(pg.ib + F_FREE)
                    .end();
                a.lget(3).call(pg.ib + F_FREE);
            }
            Ty::List(e) => {
                a.lget(3).i32_load(8).lset(6);
                if is_heap(e) {
                    a.lget(3).i32_load(0).lset(4);
                    a.block(VOID).loop_(VOID);
                    a.lget(4).i32_eqz().br_if(1);
                    a.lget(4).i32c(1).i32_sub().lset(4);
                    a.i32c(pg.tys.id(e) as i32)
                        .lget(6)
                        .lget(4)
                        .i32c(3)
                        .i32_shl()
                        .i32_add()
                        .i32_load(0)
                        .call(pg.ib + F_WS_PUSH);
                    a.br(0).end().end();
                }
                a.lget(6)
                    .i32_eqz()
                    .i32_eqz()
                    .if_(VOID)
                    .lget(6)
                    .call(pg.ib + F_FREE)
                    .end();
                a.lget(3).call(pg.ib + F_FREE);
            }
            Ty::Tuple(_) | Ty::Adt(_) if !matches!(&ty, Ty::Adt(id) if matches!(pg.p.types[*id].kind, TypeKind::Enum { .. })) =>
            {
                let ftys = field_tys(pg.p, &ty, None);
                let is_struct = matches!(ty, Ty::Adt(_));
                if pg.opts.trace_drops && is_struct {
                    // 移動済みの欄がなければ、評価器と同じ記録を渡す。
                    a.block(VOID);
                    for (i, _) in heap_fields(&ftys) {
                        a.lget(3).i32_load(8 + 8 * i as u32).i32_eqz().br_if(0);
                    }
                    a.lget(3).call(pg.f_show(k)).call(1);
                    a.end();
                }
                for (i, ft) in heap_fields(&ftys).into_iter().rev() {
                    push_field(pg, &mut a, ft, 3, 8 + 8 * i as u32);
                }
                a.lget(3).call(pg.ib + F_FREE);
            }
            Ty::Adt(id) => {
                let TypeKind::Enum { variants } = &pg.p.types[*id].kind else {
                    unreachable!()
                };
                a.lget(3).i32_load(0).lset(7);
                for (vi, v) in variants.iter().enumerate() {
                    let hf = heap_fields(&v.fields);
                    if hf.is_empty() {
                        continue;
                    }
                    a.lget(7).i32c(vi as i32).i32_eq().if_(VOID);
                    for (i, ft) in hf.into_iter().rev() {
                        push_field(pg, &mut a, ft, 3, 8 + 8 * i as u32);
                    }
                    a.end();
                }
                a.lget(3).call(pg.ib + F_FREE);
            }
            Ty::FnRef(..) => {
                a.lget(3).i32_load(0).i32c(1).i32_sub().lset(8);
                a.lget(8).i32_eqz().if_(VOID);
                a.lget(3).i32_load(8).i32_eqz().i32_eqz().if_(VOID);
                for (fid, tid) in &pg.env_tid {
                    a.lget(3).i32_load(4).i32c(*fid as i32).i32_eq().if_(VOID);
                    a.i32c(*tid as i32)
                        .lget(3)
                        .i32_load(8)
                        .call(pg.ib + F_WS_PUSH);
                    a.end();
                }
                a.end();
                a.lget(3).call(pg.ib + F_FREE);
                a.else_();
                a.lget(3).lget(8).i32_store(0);
                a.end();
            }
            // `Shared`: 参照数を 1 減らし、0 になったら中身を破棄して解放する。`Cell`: 中身を破棄して解放する。
            Ty::Shared(x) => {
                a.lget(3).i32_load(0).i32c(1).i32_sub().lset(8);
                a.lget(8).i32_eqz().if_(VOID);
                if is_heap(x) {
                    push_field(pg, &mut a, x, 3, 8);
                }
                a.lget(3).call(pg.ib + F_FREE);
                a.else_();
                a.lget(3).lget(8).i32_store(0);
                a.end();
            }
            Ty::Cell(x) => {
                if is_heap(x) {
                    push_field(pg, &mut a, x, 3, 8);
                }
                a.lget(3).call(pg.ib + F_FREE);
            }
            Ty::Ui(UiKind::Url, _) => {
                a.lget(3).call(pg.ib + F_FREE);
            }
            Ty::Ui(UiKind::Mount, _) => {
                a.lget(3).call(pg.hi("unmount")).call(pg.f_drain());
            }
            Ty::Ui(_, _) => {
                a.lget(3).call(pg.hi("release")).call(pg.f_drain());
            }
            _ => {}
        }
        a.br(n - 1 - k);
    }
    a.end().end();
    fx(&[I32, I32], &[], &[I32; 7], a)
}

// ---- 等しさ ----

/// `la`・`lb`（番地の局所）+ `off` の slot どうしの等しさ（i32）を積む。
fn slot_eq(pg: &Prog, a: &mut Asm, t: &Ty, la: u32, lb: u32, off: u32) {
    match t {
        Ty::Int => {
            a.lget(la).i64_load(off).lget(lb).i64_load(off).i64_eq();
        }
        Ty::Float => {
            a.lget(la).f64_load(off).lget(lb).f64_load(off).f64_eq();
        }
        Ty::Unit => {
            a.i32c(1);
        }
        t if is_heap(t) => {
            a.lget(la)
                .i32_load(off)
                .lget(lb)
                .i32_load(off)
                .call(pg.f_eq(pg.tys.id(t)));
        }
        _ => {
            a.lget(la).i32_load(off).lget(lb).i32_load(off).i32_eq();
        }
    }
}

pub fn eq_fn(pg: &Prog, ty: &Ty) -> Fx {
    let ib = pg.ib;
    let mut a = Asm::new();
    // locals: 2 i, 3 n, 4 pa, 5 pb
    a.lget(0)
        .i32_eqz()
        .lget(1)
        .i32_eqz()
        .i32_or()
        .if_(VOID)
        .lget(0)
        .lget(1)
        .i32_eq()
        .ret()
        .end();
    match ty {
        Ty::Str => {
            a.lget(0).lget(1).call(ib + F_STR_EQ);
        }
        Ty::Bytes => {
            a.lget(0).lget(1).call(ib + F_BYTES_EQ);
        }
        Ty::FnRef(..) => {
            a.i32c(0);
        }
        Ty::List(e) => {
            a.lget(0)
                .i32_load(0)
                .lget(1)
                .i32_load(0)
                .i32_ne()
                .if_(VOID)
                .i32c(0)
                .ret()
                .end();
            a.lget(0).i32_load(0).lset(3);
            a.lget(0).i32_load(8).lset(4).lget(1).i32_load(8).lset(5);
            a.block(VOID).loop_(VOID);
            a.lget(2).lget(3).i32_ge_u().br_if(1);
            slot_eq(pg, &mut a, e, 4, 5, 0);
            a.i32_eqz().if_(VOID).i32c(0).ret().end();
            a.lget(4)
                .i32c(8)
                .i32_add()
                .lset(4)
                .lget(5)
                .i32c(8)
                .i32_add()
                .lset(5);
            a.lget(2).i32c(1).i32_add().lset(2).br(0);
            a.end().end();
            a.i32c(1);
        }
        Ty::Adt(id) if matches!(pg.p.types[*id].kind, TypeKind::Enum { .. }) => {
            let TypeKind::Enum { variants } = &pg.p.types[*id].kind else {
                unreachable!()
            };
            a.lget(0)
                .i32_load(0)
                .lget(1)
                .i32_load(0)
                .i32_ne()
                .if_(VOID)
                .i32c(0)
                .ret()
                .end();
            for (vi, v) in variants.iter().enumerate() {
                if v.fields.is_empty() {
                    continue;
                }
                a.lget(0).i32_load(0).i32c(vi as i32).i32_eq().if_(VOID);
                for (i, ft) in v.fields.iter().enumerate() {
                    slot_eq(pg, &mut a, ft, 0, 1, 8 + 8 * i as u32);
                    a.i32_eqz().if_(VOID).i32c(0).ret().end();
                }
                a.end();
            }
            a.i32c(1);
        }
        _ => {
            for (i, ft) in field_tys(pg.p, ty, None).iter().enumerate() {
                slot_eq(pg, &mut a, ft, 0, 1, 8 + 8 * i as u32);
                a.i32_eqz().if_(VOID).i32c(0).ret().end();
            }
            a.i32c(1);
        }
    }
    fx(&[I32, I32], &[I32], &[I32; 4], a)
}

// ---- 順序（-1・0・1。比べられなければ 2）----

pub(super) fn slot_cmp(pg: &Prog, a: &mut Asm, t: &Ty, la: u32, lb: u32, off: u32) {
    match t {
        Ty::Int => {
            a.lget(la).i64_load(off).lget(lb).i64_load(off).i64_gt_s();
            a.lget(la)
                .i64_load(off)
                .lget(lb)
                .i64_load(off)
                .i64_lt_s()
                .i32_sub();
        }
        Ty::Bool => {
            a.lget(la).i32_load(off).lget(lb).i32_load(off).i32_gt_u();
            a.lget(la)
                .i32_load(off)
                .lget(lb)
                .i32_load(off)
                .i32_lt_u()
                .i32_sub();
        }
        Ty::Float => {
            a.lget(la)
                .f64_load(off)
                .lget(lb)
                .f64_load(off)
                .f64_lt()
                .if_(I32)
                .i32c(-1);
            a.else_();
            a.lget(la)
                .f64_load(off)
                .lget(lb)
                .f64_load(off)
                .f64_gt()
                .if_(I32)
                .i32c(1);
            a.else_();
            a.lget(la)
                .f64_load(off)
                .lget(lb)
                .f64_load(off)
                .f64_eq()
                .if_(I32)
                .i32c(0)
                .else_()
                .i32c(2)
                .end();
            a.end().end();
        }
        Ty::Unit => {
            a.i32c(0);
        }
        t if is_heap(t) => {
            a.lget(la)
                .i32_load(off)
                .lget(lb)
                .i32_load(off)
                .call(pg.f_cmp(pg.tys.id(t)));
        }
        _ => {
            a.i32c(2);
        }
    }
}

pub fn cmp_fn(pg: &Prog, ty: &Ty) -> Fx {
    let ib = pg.ib;
    let mut a = Asm::new();
    // locals: 2 i, 3 n, 4 pa, 5 pb, 6 c
    match ty {
        Ty::Str => {
            a.lget(0).lget(1).call(ib + F_STR_CMP);
        }
        Ty::Bytes => {
            a.lget(0).lget(1).call(ib + F_BYTES_CMP);
        }
        Ty::List(e) => {
            a.lget(0)
                .i32_load(0)
                .lget(1)
                .i32_load(0)
                .i32_lt_u()
                .if_(I32)
                .lget(0)
                .i32_load(0)
                .else_()
                .lget(1)
                .i32_load(0)
                .end()
                .lset(3);
            a.lget(0).i32_load(8).lset(4).lget(1).i32_load(8).lset(5);
            a.block(VOID).loop_(VOID);
            a.lget(2).lget(3).i32_ge_u().br_if(1);
            slot_cmp(pg, &mut a, e, 4, 5, 0);
            a.lset(6);
            a.lget(6).i32_eqz().i32_eqz().if_(VOID).lget(6).ret().end();
            a.lget(4)
                .i32c(8)
                .i32_add()
                .lset(4)
                .lget(5)
                .i32c(8)
                .i32_add()
                .lset(5);
            a.lget(2).i32c(1).i32_add().lset(2).br(0);
            a.end().end();
            a.lget(0).i32_load(0).lget(1).i32_load(0).i32_gt_u();
            a.lget(0)
                .i32_load(0)
                .lget(1)
                .i32_load(0)
                .i32_lt_u()
                .i32_sub();
        }
        Ty::Tuple(ts) => {
            for (i, ft) in ts.iter().enumerate() {
                slot_cmp(pg, &mut a, ft, 0, 1, 8 + 8 * i as u32);
                a.lset(6);
                a.lget(6).i32_eqz().i32_eqz().if_(VOID).lget(6).ret().end();
            }
            a.i32c(0);
        }
        _ => {
            a.i32c(2);
        }
    }
    fx(&[I32, I32], &[I32], &[I32; 5], a)
}

// ---- 複写 ----

/// slot（`src` + `off`）の値の複写を積む。
fn slot_clone(pg: &Prog, a: &mut Asm, t: &Ty, src: u32, off: u32) {
    if is_heap(t) {
        a.lget(src).i32_load(off).call(pg.f_clone(pg.tys.id(t)));
    } else {
        load_slot(a, t, src, off);
    }
}

/// 欄の値を複製して書く（`dst` の番地の局所 + `doff` へ、`src` の番地の局所 + `soff` の値の複製）。`Unit` は値も記憶も持たない
/// ので何もしない（番地だけを積んで残すと、関数の終わりで値が余る）。
fn clone_field(pg: &Prog, a: &mut Asm, t: &Ty, dst: u32, doff: u32, src: u32, soff: u32) {
    if matches!(t, Ty::Unit) {
        return;
    }
    a.lget(dst);
    slot_clone(pg, a, t, src, soff);
    store_op(a, t, doff);
}

pub fn clone_fn(pg: &Prog, ty: &Ty) -> Fx {
    let ib = pg.ib;
    let mut a = Asm::new();
    // locals: 1 q, 2 i, 3 n, 4 sb, 5 db
    a.lget(0).i32_eqz().if_(VOID).i32c(0).ret().end();
    match ty {
        Ty::Str => {
            a.lget(0).call(ib + F_STR_CLONE);
        }
        Ty::FnRef(..) | Ty::Shared(_) => {
            // 参照数を足して同じブロックを指す（`Shared` の複製は同じ実体）。
            a.lget(0).call(ib + F_CLOSURE_INC).lget(0);
        }
        Ty::Cell(x) => {
            a.i32c(16).call(ib + F_ALLOC).lset(1);
            a.lget(1).i32c(0).i32_store(0);
            clone_field(pg, &mut a, x, 1, 8, 0, 8);
            a.lget(1);
        }
        Ty::Bytes => {
            a.call(ib + F_VEC_NEW).lset(1);
            a.lget(0).i32_load(0).lset(3);
            a.lget(3).i32_eqz().i32_eqz().if_(VOID);
            a.lget(3).call(ib + F_ALLOC).lset(5);
            a.lget(5).lget(0).i32_load(8).lget(3).memory_copy();
            a.lget(1)
                .lget(5)
                .i32_store(8)
                .lget(1)
                .lget(3)
                .i32_store(0)
                .lget(1)
                .lget(3)
                .i32_store(4);
            a.end();
            a.lget(1);
        }
        Ty::List(e) => {
            a.call(ib + F_VEC_NEW).lset(1);
            a.lget(0).i32_load(0).lset(3);
            a.lget(0).i32_load(8).lset(4);
            a.block(VOID).loop_(VOID);
            a.lget(2).lget(3).i32_ge_u().br_if(1);
            a.lget(1).i32c(8).call(ib + F_VEC_PUSH_SLOT).lset(5);
            clone_field(pg, &mut a, e, 5, 0, 4, 0);
            a.lget(4).i32c(8).i32_add().lset(4);
            a.lget(2).i32c(1).i32_add().lset(2).br(0);
            a.end().end();
            a.lget(1);
        }
        Ty::Adt(id) if matches!(pg.p.types[*id].kind, TypeKind::Enum { .. }) => {
            let TypeKind::Enum { variants } = &pg.p.types[*id].kind else {
                unreachable!()
            };
            let maxf = variants.iter().map(|v| v.fields.len()).max().unwrap_or(0);
            a.i32c(8 * (1 + maxf as i32)).call(ib + F_ALLOC).lset(1);
            a.lget(1).lget(0).i32_load(0).i32_store(0);
            for (vi, v) in variants.iter().enumerate() {
                if v.fields.is_empty() {
                    continue;
                }
                a.lget(0).i32_load(0).i32c(vi as i32).i32_eq().if_(VOID);
                for (i, ft) in v.fields.iter().enumerate() {
                    clone_field(pg, &mut a, ft, 1, 8 + 8 * i as u32, 0, 8 + 8 * i as u32);
                }
                a.end();
            }
            a.lget(1);
        }
        _ => {
            let ftys = field_tys(pg.p, ty, None);
            a.i32c(8 * (1 + ftys.len() as i32))
                .call(ib + F_ALLOC)
                .lset(1);
            a.lget(1).i32c(0).i32_store(0);
            for (i, ft) in ftys.iter().enumerate() {
                clone_field(pg, &mut a, ft, 1, 8 + 8 * i as u32, 0, 8 + 8 * i as u32);
            }
            a.lget(1);
        }
    }
    fx(&[I32], &[I32], &[I32; 5], a)
}

// ---- 関数値の呼び出し ----

/// 関数値の型 `FnRef(ps, r)` の呼び出し口 `(clos, args…) -> r`。
pub fn disp_fn(pg: &Prog, ty: &Ty) -> Fx {
    let Ty::FnRef(ps, r) = ty else { unreachable!() };
    let mut params = vec![I32];
    params.extend(ps.iter().filter_map(vt));
    let results: Vec<u8> = vt(r).into_iter().collect();
    let mut a = Asm::new();
    for &fid in &pg.fn_values {
        let g = &pg.p.funcs[fid];
        let has_env = pg.closure_funcs.contains(&fid);
        let gps: Vec<Ty> = g.params.iter().map(|&l| g.locals[l].ty.clone()).collect();
        let eff = if has_env { gps[1..].to_vec() } else { gps };
        if &eff != ps || g.ret != **r {
            continue;
        }
        a.lget(0).i32_load(4).i32c(fid as i32).i32_eq().if_(VOID);
        if has_env {
            a.lget(0).i32c(8).i32_add();
        }
        for i in 1..params.len() as u32 {
            a.lget(i);
        }
        a.call(pg.fidx[&fid]).ret();
        a.end();
    }
    a.unreachable();
    fx(&params, &results, &[], a)
}

// ---- 検証用の表示（破棄記録）----

fn lit(pg: &Prog, a: &mut Asm, s: &str) {
    for b in s.bytes() {
        a.i32c(b as i32).call(pg.sh(super::show::E_EMIT));
    }
}

/// `show_i64(v)`: 10 進（評価器の `n.to_string()` と同じ）。作業は `[160, 192)`。
pub fn show_i64(pg: &Prog) -> Fx {
    let mut a = Asm::new();
    // locals: 1 u(i64), 2 pos(i32)
    a.lget(0)
        .i64c(0)
        .i64_lt_s()
        .if_(VOID)
        .i32c(b'-' as i32)
        .call(pg.sh(super::show::E_EMIT))
        .end();
    a.lget(0)
        .i64c(0)
        .i64_lt_s()
        .if_(I64)
        .i64c(0)
        .lget(0)
        .i64_sub()
        .else_()
        .lget(0)
        .end()
        .lset(1);
    a.i32c(192).lset(2);
    a.block(VOID).loop_(VOID);
    a.lget(2).i32c(1).i32_sub().lset(2);
    a.lget(2)
        .lget(1)
        .i64c(10)
        .raw(&[0x82])
        .i32_wrap_i64()
        .i32c(48)
        .i32_add()
        .i32_store8(0);
    a.lget(1).i64c(10).raw(&[0x80]).lset(1);
    a.lget(1).i64_eqz().i32_eqz().br_if(0);
    a.end().end();
    a.block(VOID).loop_(VOID);
    a.lget(2).i32c(192).i32_ge_u().br_if(1);
    a.lget(2).i32_load8_u(0).call(pg.sh(super::show::E_EMIT));
    a.lget(2).i32c(1).i32_add().lset(2).br(0);
    a.end().end();
    fx(&[I64], &[], &[I64, I32], a)
}

/// `show_str(p)`: `{:?}` 形式（引用符つき。`\n`・`\t`・`\r`・`\\`・`\"`・制御文字は `\u{..}`。非 ASCII はそのまま）。
pub fn show_str(pg: &Prog) -> Fx {
    let mut a = Asm::new();
    // locals: 1 i, 2 n, 3 c
    a.i32c(34).call(pg.sh(super::show::E_EMIT));
    a.lget(0).i32_load(0).lset(2);
    a.block(VOID).loop_(VOID);
    a.lget(1).lget(2).i32_ge_u().br_if(1);
    a.lget(0)
        .i32c(8)
        .i32_add()
        .lget(1)
        .i32_add()
        .i32_load8_u(0)
        .lset(3);
    for (c, e) in [
        (10, b'n'),
        (9, b't'),
        (13, b'r'),
        (92, b'\\'),
        (34, b'"'),
        (0, b'0'),
    ] {
        a.lget(3).i32c(c).i32_eq().if_(VOID);
        a.i32c(92)
            .call(pg.sh(super::show::E_EMIT))
            .i32c(e as i32)
            .call(pg.sh(super::show::E_EMIT));
        a.lget(1).i32c(1).i32_add().lset(1).br(1);
        a.end();
    }
    // 他の制御文字は \u{hex}
    a.lget(3)
        .i32c(32)
        .i32_lt_u()
        .lget(3)
        .i32c(127)
        .i32_eq()
        .i32_or()
        .if_(VOID);
    for b in b"\\u{" {
        a.i32c(*b as i32).call(pg.sh(super::show::E_EMIT));
    }
    a.lget(3).i32c(4).i32_shr_u().i32_eqz().i32_eqz().if_(VOID);
    a.lget(3)
        .i32c(4)
        .i32_shr_u()
        .i32c(48)
        .i32_add()
        .call(pg.sh(super::show::E_EMIT));
    a.end();
    // 下位ニブル
    a.lget(3).i32c(15).i32_and().lset(3);
    a.lget(3)
        .i32c(10)
        .i32_lt_u()
        .if_(I32)
        .lget(3)
        .i32c(48)
        .i32_add()
        .else_()
        .lget(3)
        .i32c(87)
        .i32_add()
        .end()
        .call(pg.sh(super::show::E_EMIT));
    a.i32c(125).call(pg.sh(super::show::E_EMIT));
    a.lget(1).i32c(1).i32_add().lset(1).br(1);
    a.end();
    a.lget(3).call(pg.sh(super::show::E_EMIT));
    a.lget(1).i32c(1).i32_add().lset(1).br(0);
    a.end().end();
    a.i32c(34).call(pg.sh(super::show::E_EMIT));
    fx(&[I32], &[], &[I32; 3], a)
}

fn show_slot(pg: &Prog, a: &mut Asm, t: &Ty, src: u32, off: u32) {
    match t {
        Ty::Int => {
            a.lget(src).i64_load(off).call(pg.f_show_i64());
        }
        Ty::Bool => {
            a.lget(src).i32_load(off).if_(VOID);
            lit(pg, a, "true");
            a.else_();
            lit(pg, a, "false");
            a.end();
        }
        Ty::Unit => lit(pg, a, "()"),
        Ty::Float => {
            a.lget(src)
                .f64_load(off)
                .call(pg.sh(super::show::E_SHOW_FLOAT));
        }
        t if is_heap(t) => {
            a.lget(src).i32_load(off).call(pg.f_show(pg.tys.id(t)));
        }
        _ => lit(pg, a, "?"),
    }
}

pub fn show_fn(pg: &Prog, ty: &Ty) -> Fx {
    let mut a = Asm::new();
    // locals: 1 i, 2 n, 3 buf
    match ty {
        Ty::Str => {
            a.lget(0).call(pg.f_show_str());
        }
        Ty::FnRef(..) => lit(pg, &mut a, "<関数>"),
        // 評価器の `Shared(中身)`／`Cell(中身)`（中身は slot @8。`Shared<Cell<T>>` の中身は `Cell` のブロック）。
        // 入れ子の深さが上限（`SHOW_BOX_MAX`）に達したら中身を `…` に省く（循環の表示を有限にする。Issue #990）。
        Ty::Shared(x) | Ty::Cell(x) => {
            let name = if matches!(ty, Ty::Shared(_)) {
                "Shared("
            } else {
                "Cell("
            };
            a.gget(super::rt::G_SHOW_BOX)
                .i32c(super::rt::SHOW_BOX_MAX)
                .i32_ge_u()
                .if_(VOID);
            lit(pg, &mut a, name);
            lit(pg, &mut a, "…)");
            a.else_();
            lit(pg, &mut a, name);
            a.gget(super::rt::G_SHOW_BOX)
                .i32c(1)
                .i32_add()
                .gset(super::rt::G_SHOW_BOX);
            show_slot(pg, &mut a, x, 0, 8);
            a.gget(super::rt::G_SHOW_BOX)
                .i32c(1)
                .i32_sub()
                .gset(super::rt::G_SHOW_BOX);
            lit(pg, &mut a, ")");
            a.end();
        }
        Ty::Bytes => {
            lit(pg, &mut a, "Bytes([");
            a.lget(0).i32_load(0).lset(2).lget(0).i32_load(8).lset(3);
            a.block(VOID).loop_(VOID);
            a.lget(1).lget(2).i32_ge_u().br_if(1);
            a.lget(1).i32_eqz().i32_eqz().if_(VOID);
            lit(pg, &mut a, ", ");
            a.end();
            a.lget(3)
                .lget(1)
                .i32_add()
                .i32_load8_u(0)
                .i64_extend_i32_u()
                .call(pg.f_show_i64());
            a.lget(1).i32c(1).i32_add().lset(1).br(0);
            a.end().end();
            lit(pg, &mut a, "])");
        }
        Ty::List(e) => {
            lit(pg, &mut a, "[");
            a.lget(0).i32_load(0).lset(2).lget(0).i32_load(8).lset(3);
            a.block(VOID).loop_(VOID);
            a.lget(1).lget(2).i32_ge_u().br_if(1);
            a.lget(1).i32_eqz().i32_eqz().if_(VOID);
            lit(pg, &mut a, ", ");
            a.end();
            show_slot(pg, &mut a, e, 3, 0);
            a.lget(3).i32c(8).i32_add().lset(3);
            a.lget(1).i32c(1).i32_add().lset(1).br(0);
            a.end().end();
            lit(pg, &mut a, "]");
        }
        Ty::Tuple(ts) => {
            lit(pg, &mut a, "(");
            for (i, ft) in ts.iter().enumerate() {
                if i > 0 {
                    lit(pg, &mut a, ", ");
                }
                show_slot(pg, &mut a, ft, 0, 8 + 8 * i as u32);
            }
            lit(pg, &mut a, ")");
        }
        Ty::Adt(id) => {
            let def = &pg.p.types[*id];
            match &def.kind {
                TypeKind::Struct { fields } => {
                    lit(pg, &mut a, &format!("{} {{ ", def.name));
                    for (i, (n, ft)) in fields.iter().enumerate() {
                        if i > 0 {
                            lit(pg, &mut a, ", ");
                        }
                        lit(pg, &mut a, &format!("{n}: "));
                        show_slot(pg, &mut a, ft, 0, 8 + 8 * i as u32);
                    }
                    lit(pg, &mut a, " }");
                }
                TypeKind::Enum { variants } => {
                    for (vi, v) in variants.iter().enumerate() {
                        a.lget(0).i32_load(0).i32c(vi as i32).i32_eq().if_(VOID);
                        let head = if def.name == "Option" || def.name == "Result" {
                            v.name.clone()
                        } else {
                            format!("{}.{}", def.name, v.name)
                        };
                        lit(pg, &mut a, &head);
                        if !v.fields.is_empty() {
                            lit(pg, &mut a, "(");
                            for (i, ft) in v.fields.iter().enumerate() {
                                if i > 0 {
                                    lit(pg, &mut a, ", ");
                                }
                                show_slot(pg, &mut a, ft, 0, 8 + 8 * i as u32);
                            }
                            lit(pg, &mut a, ")");
                        }
                        a.end();
                    }
                }
            }
        }
        _ => {}
    }
    fx(&[I32], &[], &[I32; 3], a)
}

// ---- 検証用の窓口（生成オプションで有効にしたときだけ export する）----

/// `(name, Fx)` の並び。`memory` は export せず、この窓口の関数だけが値を読み書きする。
pub fn window(pg: &Prog) -> Vec<(&'static str, Fx)> {
    let ib = pg.ib;
    let mut v = vec![];
    let mut a = Asm::new();
    a.lget(0)
        .i32c(8)
        .i32_add()
        .call(ib + F_ALLOC)
        .lset(1)
        .lget(1)
        .lget(0)
        .i32_store(0)
        .lget(1);
    v.push(("win_str_new", fx(&[I32], &[I32], &[I32], a)));
    let mut a = Asm::new();
    a.lget(0)
        .i32c(8)
        .i32_add()
        .lget(1)
        .i32_add()
        .lget(2)
        .i32_store8(0);
    v.push(("win_str_set", fx(&[I32; 3], &[], &[], a)));
    let mut a = Asm::new();
    a.lget(0).i32c(8).i32_add().lget(1).i32_add().i32_load8_u(0);
    v.push(("win_str_get", fx(&[I32; 2], &[I32], &[], a)));
    let mut a = Asm::new();
    a.lget(0).i32_load(0);
    v.push(("win_len", fx(&[I32], &[I32], &[], a)));
    let mut a = Asm::new();
    a.lget(0).call(ib + F_FREE);
    v.push(("win_free_str", fx(&[I32], &[], &[], a)));
    let mut a = Asm::new();
    a.call(ib + F_VEC_NEW);
    v.push(("win_vec_new", fx(&[], &[I32], &[], a)));
    let mut a = Asm::new();
    a.lget(0)
        .i32c(1)
        .call(ib + F_VEC_PUSH_SLOT)
        .lget(1)
        .i32_store8(0);
    v.push(("win_bytes_push", fx(&[I32; 2], &[], &[], a)));
    let mut a = Asm::new();
    a.lget(0).i32_load(8).lget(1).i32_add().i32_load8_u(0);
    v.push(("win_bytes_get", fx(&[I32; 2], &[I32], &[], a)));
    let mut a = Asm::new();
    a.lget(0)
        .i32c(8)
        .call(ib + F_VEC_PUSH_SLOT)
        .lget(1)
        .i64_store(0);
    v.push(("win_list_push_int", fx(&[I32, I64], &[], &[], a)));
    let mut a = Asm::new();
    a.lget(0)
        .i32_load(8)
        .lget(1)
        .i32c(3)
        .i32_shl()
        .i32_add()
        .i64_load(0);
    v.push(("win_list_get_int", fx(&[I32; 2], &[I64], &[], a)));
    let mut a = Asm::new();
    a.lget(0)
        .i32_load(8)
        .i32_eqz()
        .i32_eqz()
        .if_(VOID)
        .lget(0)
        .i32_load(8)
        .call(ib + F_FREE)
        .end();
    a.lget(0).call(ib + F_FREE);
    v.push(("win_free_vec", fx(&[I32], &[], &[], a)));
    v
}
