//! 値の文字列化の下回り: 出力先（`sink`）・Float の最短 10 進表記（Wasm の中だけで作る。ADR 0042 確認事項 4）。
//!
//! Float は `shared::text::fmt_float`（評価器・JS 出力と同じ。NaN・inf・-inf・符号つきの 0・Rust の `{}` と同じ最短表記で指数なし・
//! 整数に見える値は `.0` つき）と同じ文字列にする。ネイティブ出力（`func/show.rs`）と同じ Steele & White の自由書式（多倍長整数）で桁を作る。
//! 多倍長は 32 ビットの肢 40 個（1280 ビット）。最小の非正規化数でも収まる。

use super::asm::*;
use super::helpers::{fx, Fx};
use super::rt::*;

/// 関数群の相対番号（`Prog::sh(k)`）。
pub const E_EMIT: u32 = 0;
pub const E_SINK_BEGIN: u32 = 1;
pub const E_SINK_END: u32 = 2;
pub const E_BI_MUL: u32 = 3;
pub const E_BI_ADD: u32 = 4;
pub const E_BI_SUB: u32 = 5;
pub const E_BI_CMP: u32 = 6;
pub const E_BI_SET: u32 = 7;
pub const E_BI_POW10: u32 = 8;
pub const E_SHOW_FLOAT: u32 = 9;
pub const N_SH: u32 = 10;

const LIMBS: i32 = 40;
const BI_BYTES: i32 = LIMBS * 4;
/// 作業場: R・S・Mp・Mm・T（各 `BI_BYTES`）＋桁の置き場（32 バイト）。
const WS_BYTES: i32 = BI_BYTES * 5 + 32;
const OFF_S: i32 = BI_BYTES;
const OFF_MP: i32 = BI_BYTES * 2;
const OFF_MM: i32 = BI_BYTES * 3;
const OFF_T: i32 = BI_BYTES * 4;
const OFF_DIG: i32 = BI_BYTES * 5;

fn limb(a: &mut Asm, base: u32, i: u32) {
    a.lget(base).lget(i).i32c(2).i32_shl().i32_add();
}

/// `emit(b)`: 1 バイトを出力先へ渡す。出力先（`G_SINK`）があればそこへ溜め、無ければ検証用の `trace_byte`（import 0）へ。
pub fn emit(trace: bool, ib: u32) -> Fx {
    let mut a = Asm::new();
    // locals: 1 sink, 2 len, 3 cap, 4 nb
    a.gget(G_SINK).lset(1);
    a.lget(1).i32_eqz().if_(VOID);
    if trace {
        a.lget(0).call(0);
        a.ret();
    } else {
        a.unreachable();
    }
    a.end();
    a.lget(1).i32_load(0).lset(2);
    a.lget(1).i32_load(4).lset(3);
    a.lget(2).lget(3).i32_ge_u().if_(VOID);
    a.lget(3).i32c(1).i32_shl().lset(3);
    a.lget(3).i32c(8).i32_add().call(ib + F_ALLOC_RAW).lset(4);
    a.lget(4).lget(1).lget(2).i32c(8).i32_add().memory_copy();
    a.lget(4).lget(3).i32_store(4);
    a.lget(1).call(ib + F_FREE_RAW);
    a.lget(4).lset(1);
    a.lget(1).gset(G_SINK);
    a.end();
    a.lget(1)
        .i32c(8)
        .i32_add()
        .lget(2)
        .i32_add()
        .lget(0)
        .i32_store8(0);
    a.lget(1).lget(2).i32c(1).i32_add().i32_store(0);
    fx(&[I32], &[], &[I32; 4], a)
}

/// `sink_begin()`: 出力先を空で作る。
pub fn sink_begin(ib: u32) -> Fx {
    let mut a = Asm::new();
    a.i32c(64 + 8).call(ib + F_ALLOC_RAW).lset(0);
    a.lget(0).i32c(0).i32_store(0);
    a.lget(0).i32c(64).i32_store(4);
    a.lget(0).gset(G_SINK);
    fx(&[], &[], &[I32], a)
}

/// `sink_end() -> String`: 溜めた文字列を `String` のブロックにして返し、出力先を片づける。
pub fn sink_end(ib: u32) -> Fx {
    let mut a = Asm::new();
    // locals: 0 sink, 1 len, 2 s
    a.gget(G_SINK).lset(0);
    a.i32c(0).gset(G_SINK);
    a.lget(0).i32_load(0).lset(1);
    a.lget(1).i32c(8).i32_add().call(ib + F_ALLOC).lset(2);
    a.lget(2).lget(1).i32_store(0);
    a.lget(2)
        .i32c(8)
        .i32_add()
        .lget(0)
        .i32c(8)
        .i32_add()
        .lget(1)
        .memory_copy();
    a.lget(0).call(ib + F_FREE_RAW);
    a.lget(2);
    fx(&[], &[I32], &[I32; 3], a)
}

/// `bi_mul(p, k)`: `p *= k`（k は 32 ビットに収まる非負）。
pub fn bi_mul() -> Fx {
    let mut a = Asm::new();
    // locals: 2 i, 3 carry(i64), 4 t(i64)
    a.i32c(0).lset(2).i64c(0).lset(3);
    a.block(VOID).loop_(VOID);
    a.lget(2).i32c(LIMBS).i32_ge_u().br_if(1);
    limb(&mut a, 0, 2);
    limb(&mut a, 0, 2);
    a.i32_load(0)
        .i64_extend_i32_u()
        .lget(1)
        .i64_mul()
        .lget(3)
        .i64_add()
        .ltee(4)
        .i32_wrap_i64()
        .i32_store(0);
    a.lget(4).i64c(32).i64_shr_u().lset(3);
    a.lget(2).i32c(1).i32_add().lset(2).br(0);
    a.end().end();
    fx(&[I32, I64], &[], &[I32, I64, I64], a)
}

/// `bi_add(a, b)`: `a += b`。
pub fn bi_add() -> Fx {
    let mut a = Asm::new();
    // locals: 2 i, 3 carry, 4 t
    a.i32c(0).lset(2).i64c(0).lset(3);
    a.block(VOID).loop_(VOID);
    a.lget(2).i32c(LIMBS).i32_ge_u().br_if(1);
    limb(&mut a, 0, 2);
    limb(&mut a, 0, 2);
    a.i32_load(0).i64_extend_i32_u();
    limb(&mut a, 1, 2);
    a.i32_load(0)
        .i64_extend_i32_u()
        .i64_add()
        .lget(3)
        .i64_add()
        .ltee(4)
        .i32_wrap_i64()
        .i32_store(0);
    a.lget(4).i64c(32).i64_shr_u().lset(3);
    a.lget(2).i32c(1).i32_add().lset(2).br(0);
    a.end().end();
    fx(&[I32, I32], &[], &[I32, I64, I64], a)
}

/// `bi_sub(a, b)`: `a -= b`（a ≥ b）。
pub fn bi_sub() -> Fx {
    let mut a = Asm::new();
    // locals: 2 i, 3 borrow, 4 t
    a.i32c(0).lset(2).i64c(0).lset(3);
    a.block(VOID).loop_(VOID);
    a.lget(2).i32c(LIMBS).i32_ge_u().br_if(1);
    limb(&mut a, 0, 2);
    limb(&mut a, 0, 2);
    a.i32_load(0).i64_extend_i32_u();
    limb(&mut a, 1, 2);
    a.i32_load(0)
        .i64_extend_i32_u()
        .i64_sub()
        .lget(3)
        .i64_sub()
        .ltee(4)
        .i32_wrap_i64()
        .i32_store(0);
    a.lget(4).i64c(63).i64_shr_u().lset(3);
    a.lget(2).i32c(1).i32_add().lset(2).br(0);
    a.end().end();
    fx(&[I32, I32], &[], &[I32, I64, I64], a)
}

/// `bi_cmp(a, b) -> i32`: -1・0・1。
pub fn bi_cmp() -> Fx {
    let mut a = Asm::new();
    // locals: 2 i, 3 x, 4 y
    a.i32c(LIMBS - 1).lset(2);
    a.block(VOID).loop_(VOID);
    a.lget(2).i32c(0).i32_lt_s().br_if(1);
    limb(&mut a, 0, 2);
    a.i32_load(0).lset(3);
    limb(&mut a, 1, 2);
    a.i32_load(0).lset(4);
    a.lget(3).lget(4).i32_ne().if_(VOID);
    a.lget(3)
        .lget(4)
        .i32_lt_u()
        .if_(I32)
        .i32c(-1)
        .else_()
        .i32c(1)
        .end()
        .ret();
    a.end();
    a.lget(2).i32c(1).i32_sub().lset(2).br(0);
    a.end().end();
    a.i32c(0);
    fx(&[I32, I32], &[I32], &[I32; 3], a)
}

/// `bi_set(p, m, shift)`: `p = m << shift`（m は 64 ビットに収まる非負）。
pub fn bi_set(base: u32) -> Fx {
    let mut a = Asm::new();
    // params: 0 p, 1 m(i64), 2 shift ; locals: 3 idx
    a.lget(0).i32c(0).i32c(BI_BYTES).memory_fill();
    a.lget(2).i32c(5).i32_shr_u().lset(3);
    a.lget(0)
        .lget(3)
        .i32c(2)
        .i32_shl()
        .i32_add()
        .lget(1)
        .i32_wrap_i64()
        .i32_store(0);
    a.lget(0)
        .lget(3)
        .i32c(2)
        .i32_shl()
        .i32_add()
        .lget(1)
        .i64c(32)
        .i64_shr_u()
        .i32_wrap_i64()
        .i32_store(4);
    a.lget(0)
        .i64c(1)
        .lget(2)
        .i32c(31)
        .i32_and()
        .i64_extend_i32_u()
        .i64_shl()
        .call(base + E_BI_MUL);
    fx(&[I32, I64, I32], &[], &[I32], a)
}

/// `bi_pow10(p, n)`: `p *= 10^n`。
pub fn bi_pow10(base: u32) -> Fx {
    let mut a = Asm::new();
    a.block(VOID).loop_(VOID);
    a.lget(1).i32c(0).i32_le_s().br_if(1);
    a.lget(1).i32c(9).i32_ge_s().if_(VOID);
    a.lget(0).i64c(1_000_000_000).call(base + E_BI_MUL);
    a.lget(1).i32c(9).i32_sub().lset(1).br(1);
    a.end();
    a.lget(0).i64c(10).call(base + E_BI_MUL);
    a.lget(1).i32c(1).i32_sub().lset(1).br(0);
    a.end().end();
    fx(&[I32, I32], &[], &[], a)
}

/// `show_float(f)`: Float の最短表記を `emit` へ渡す。
pub fn show_float(base: u32, ib: u32) -> Fx {
    // params: 0 f ; locals(i64): 1 bits, 2 exp, 3 frac, 4 m ; locals(i32): 5 e, 6 neg, 7 big, 8 epos, 9 asym, 10 incl,
    // 11 ws, 12 k, 13 n, 14 d, 15 low, 16 high, 17 i, 18 c, 19 r_sh, 20 s_sh, 21 mp_sh, 22 bl, 23 j
    let (bits, exp, frac, m) = (1u32, 2u32, 3u32, 4u32);
    let (e, neg, big, epos, asym, incl, ws, k, n, d, low, high, i, c, r_sh, s_sh, mp_sh, bl, j) = (
        5u32, 6u32, 7u32, 8u32, 9u32, 10u32, 11u32, 12u32, 13u32, 14u32, 15u32, 16u32, 17u32,
        18u32, 19u32, 20u32, 21u32, 22u32, 23u32,
    );
    let f_emit = base + E_EMIT;
    let f_mul = base + E_BI_MUL;
    let f_add = base + E_BI_ADD;
    let f_sub = base + E_BI_SUB;
    let f_cmp = base + E_BI_CMP;
    let f_set = base + E_BI_SET;
    let f_pow = base + E_BI_POW10;
    let mut a = Asm::new();
    let ch = |a: &mut Asm, s: &str| {
        for b in s.bytes() {
            a.i32c(b as i32).call(f_emit);
        }
    };
    // 作業場の番地 ws + off を積む。
    let wp = |a: &mut Asm, off: i32| {
        a.lget(ws);
        if off != 0 {
            a.i32c(off).i32_add();
        }
    };

    a.lget(0).i64_reinterpret_f64().lset(bits);
    a.lget(bits).i64c(0).i64_lt_s().lset(neg);
    a.lget(bits)
        .i64c(52)
        .i64_shr_u()
        .i64c(0x7FF)
        .i64_and()
        .lset(exp);
    a.lget(bits).i64c((1i64 << 52) - 1).i64_and().lset(frac);
    // NaN・無限大。
    a.lget(exp).i64c(0x7FF).i64_eq().if_(VOID);
    a.lget(frac).i64_eqz().i32_eqz().if_(VOID);
    ch(&mut a, "NaN");
    a.ret();
    a.end();
    a.lget(neg).if_(VOID);
    ch(&mut a, "-");
    a.end();
    ch(&mut a, "inf");
    a.ret();
    a.end();
    // 0（符号つき）。
    a.lget(exp)
        .i64_eqz()
        .lget(frac)
        .i64_eqz()
        .i32_and()
        .if_(VOID);
    a.lget(neg).if_(VOID);
    ch(&mut a, "-");
    a.end();
    ch(&mut a, "0.0");
    a.ret();
    a.end();
    a.lget(neg).if_(VOID);
    ch(&mut a, "-");
    a.end();

    // 分解: f = m・2^e。
    a.lget(exp)
        .i64_eqz()
        .if_(I64)
        .lget(frac)
        .else_()
        .lget(frac)
        .i64c(1i64 << 52)
        .i64_or()
        .end()
        .lset(m);
    a.lget(exp)
        .i64_eqz()
        .if_(I32)
        .i32c(-1074)
        .else_()
        .lget(exp)
        .i32_wrap_i64()
        .i32c(-1075)
        .i32_add()
        .end()
        .lset(e);
    a.lget(m).i64c(1i64 << 52).i64_eq().lset(big);
    a.lget(e).i32c(0).i32_ge_s().lset(epos);
    a.lget(big)
        .lget(e)
        .i32c(-1074)
        .i32_ne()
        .i32_and()
        .lset(asym);
    // R = m<<r_sh, S = 1<<s_sh, Mp = 1<<mp_sh, Mm = 1<<mm_sh（`func/show.rs` と同じ場合分け）。
    a.lget(epos).if_(I32);
    a.lget(big)
        .if_(I32)
        .lget(e)
        .i32c(2)
        .i32_add()
        .else_()
        .lget(e)
        .i32c(1)
        .i32_add()
        .end();
    a.else_();
    a.lget(asym).if_(I32).i32c(2).else_().i32c(1).end();
    a.end().lset(r_sh);
    a.lget(epos).if_(I32);
    a.lget(big).if_(I32).i32c(2).else_().i32c(1).end();
    a.else_();
    a.lget(asym)
        .if_(I32)
        .i32c(2)
        .lget(e)
        .i32_sub()
        .else_()
        .i32c(1)
        .lget(e)
        .i32_sub()
        .end();
    a.end().lset(s_sh);
    a.lget(epos).if_(I32);
    a.lget(big)
        .if_(I32)
        .lget(e)
        .i32c(1)
        .i32_add()
        .else_()
        .lget(e)
        .end();
    a.else_();
    a.lget(asym).if_(I32).i32c(1).else_().i32c(0).end();
    a.end().lset(mp_sh);

    a.i32c(WS_BYTES).call(ib + F_ALLOC_RAW).lset(ws);
    wp(&mut a, 0);
    a.lget(m).lget(r_sh).call(f_set);
    wp(&mut a, OFF_S);
    a.i64c(1).lget(s_sh).call(f_set);
    wp(&mut a, OFF_MP);
    a.i64c(1).lget(mp_sh).call(f_set);
    wp(&mut a, OFF_MM);
    a.i64c(1);
    a.lget(epos).if_(I32).lget(e).else_().i32c(0).end();
    a.call(f_set);
    a.lget(m).i64c(1).i64_and().i64_eqz().lset(incl);

    // 10 進の指数 K の見当: K = floor((e + ビット長 - 1)・log10(2)) + 1。
    a.i64c(64)
        .lget(m)
        .raw(&[0x79])
        .i64_sub()
        .i32_wrap_i64()
        .lset(bl);
    a.lget(e)
        .lget(bl)
        .i32_add()
        .i32c(-1)
        .i32_add()
        .i32c(30103)
        .i32_mul()
        .lset(c);
    a.lget(c).i32c(100000).raw(&[0x6D]).lset(k);
    a.lget(c)
        .i32c(100000)
        .raw(&[0x6F])
        .i32c(0)
        .i32_ne()
        .lget(c)
        .i32c(0)
        .i32_lt_s()
        .i32_and()
        .if_(VOID)
        .lget(k)
        .i32c(-1)
        .i32_add()
        .lset(k)
        .end();
    a.lget(k).i32c(1).i32_add().lset(k);
    // 拡縮。
    a.lget(k).i32c(0).i32_ge_s().if_(VOID);
    wp(&mut a, OFF_S);
    a.lget(k).call(f_pow);
    a.else_();
    for off in [0, OFF_MP, OFF_MM] {
        wp(&mut a, off);
        a.i32c(0).lget(k).i32_sub().call(f_pow);
    }
    a.end();
    // 直し: 区間が [1/10, 1) に収まるよう K を直す（上下どちらのずれも直る）。
    a.loop_(VOID);
    wp(&mut a, OFF_T);
    wp(&mut a, 0);
    a.i32c(BI_BYTES).memory_copy();
    wp(&mut a, OFF_T);
    wp(&mut a, OFF_MP);
    a.call(f_add);
    wp(&mut a, OFF_T);
    wp(&mut a, OFF_S);
    a.call(f_cmp).i32c(0).i32_ge_s().if_(VOID);
    wp(&mut a, OFF_S);
    a.i64c(10).call(f_mul);
    a.lget(k).i32c(1).i32_add().lset(k);
    a.br(1);
    a.end();
    wp(&mut a, OFF_T);
    a.i64c(10).call(f_mul);
    wp(&mut a, OFF_T);
    wp(&mut a, OFF_S);
    a.call(f_cmp).i32c(0).i32_lt_s().if_(VOID);
    for off in [0, OFF_MP, OFF_MM] {
        wp(&mut a, off);
        a.i64c(10).call(f_mul);
    }
    a.lget(k).i32c(-1).i32_add().lset(k);
    a.br(1);
    a.end();
    a.end();

    // 桁を作る。
    a.i32c(0).lset(n);
    a.block(VOID).loop_(VOID);
    for off in [0, OFF_MP, OFF_MM] {
        wp(&mut a, off);
        a.i64c(10).call(f_mul);
    }
    a.i32c(0).lset(d);
    a.loop_(VOID);
    wp(&mut a, 0);
    wp(&mut a, OFF_S);
    a.call(f_cmp).i32c(0).i32_ge_s().if_(VOID);
    wp(&mut a, 0);
    wp(&mut a, OFF_S);
    a.call(f_sub);
    a.lget(d).i32c(1).i32_add().lset(d);
    a.br(1);
    a.end();
    a.end();
    // 区間の端: 下（余りが Mm 以下）・上（余り + Mp が S 以上）。
    wp(&mut a, 0);
    wp(&mut a, OFF_MM);
    a.call(f_cmp).lset(c);
    a.lget(c)
        .i32c(0)
        .i32_lt_s()
        .lget(c)
        .i32_eqz()
        .lget(incl)
        .i32_and()
        .i32_or()
        .lset(low);
    wp(&mut a, OFF_T);
    wp(&mut a, 0);
    a.i32c(BI_BYTES).memory_copy();
    wp(&mut a, OFF_T);
    wp(&mut a, OFF_MP);
    a.call(f_add);
    wp(&mut a, OFF_T);
    wp(&mut a, OFF_S);
    a.call(f_cmp).lset(c);
    a.lget(c)
        .i32c(0)
        .i32_gt_s()
        .lget(c)
        .i32_eqz()
        .lget(incl)
        .i32_and()
        .i32_or()
        .lset(high);
    let put = |a: &mut Asm| {
        a.lget(ws)
            .i32c(OFF_DIG)
            .i32_add()
            .lget(n)
            .i32_add()
            .lget(d)
            .i32_store8(0);
        a.lget(n).i32c(1).i32_add().lset(n);
    };
    // 両方: 余りの 2 倍と S で近い方（ちょうど半分は上へ）。
    a.lget(low).lget(high).i32_and().if_(VOID);
    wp(&mut a, OFF_T);
    wp(&mut a, 0);
    a.i32c(BI_BYTES).memory_copy();
    wp(&mut a, OFF_T);
    wp(&mut a, 0);
    a.call(f_add);
    wp(&mut a, OFF_T);
    wp(&mut a, OFF_S);
    a.call(f_cmp).lset(c);
    // ちょうど半分は上へ（Rust の `{}` と同じ。評価器・JS 出力と揃える）。
    a.lget(c).i32c(0).i32_ge_s().lget(d).i32_add().lset(d);
    put(&mut a);
    a.br(2);
    a.end();
    a.lget(low).if_(VOID);
    put(&mut a);
    a.br(2);
    a.end();
    a.lget(high).if_(VOID);
    a.lget(d).i32c(1).i32_add().lset(d);
    put(&mut a);
    a.br(2);
    a.end();
    put(&mut a);
    a.br(0);
    a.end().end();

    // 繰り上がり（最後の桁が 10 になったときだけ）。
    let dig = |a: &mut Asm, idx: u32| {
        a.lget(ws).i32c(OFF_DIG).i32_add().lget(idx).i32_add();
    };
    a.lget(n).i32c(1).i32_sub().lset(j);
    dig(&mut a, j);
    a.i32_load8_u(0).i32c(10).i32_eq().if_(VOID);
    dig(&mut a, j);
    a.i32c(0).i32_store8(0);
    a.lget(n).i32c(2).i32_sub().lset(i);
    a.block(VOID).loop_(VOID);
    a.lget(i).i32c(0).i32_lt_s().if_(VOID);
    a.lget(ws).i32c(OFF_DIG).i32_add().i32c(1).i32_store8(0);
    a.lget(k).i32c(1).i32_add().lset(k);
    a.br(2);
    a.end();
    dig(&mut a, i);
    a.i32_load8_u(0).i32c(9).i32_eq().if_(VOID);
    dig(&mut a, i);
    a.i32c(0).i32_store8(0);
    a.lget(i).i32c(1).i32_sub().lset(i);
    a.br(1);
    a.end();
    dig(&mut a, i);
    dig(&mut a, i);
    a.i32_load8_u(0).i32c(1).i32_add().i32_store8(0);
    a.end().end();
    a.end();

    // 数字の文字へ直す。
    a.i32c(0).lset(i);
    a.block(VOID).loop_(VOID);
    a.lget(i).lget(n).i32_ge_s().br_if(1);
    dig(&mut a, i);
    dig(&mut a, i);
    a.i32_load8_u(0).i32c(48).i32_add().i32_store8(0);
    a.lget(i).i32c(1).i32_add().lset(i).br(0);
    a.end().end();

    // 並べ方（指数表記は使わない）。`emit_range(from, to)`: 桁 [from, to) を出す。`zeros(cnt)`: 0 を cnt 個。
    let digits = |a: &mut Asm, from: &dyn Fn(&mut Asm), to: &dyn Fn(&mut Asm)| {
        from(a);
        a.lset(i);
        a.block(VOID).loop_(VOID);
        a.lget(i);
        to(a);
        a.i32_ge_s().br_if(1);
        dig(a, i);
        a.i32_load8_u(0).call(f_emit);
        a.lget(i).i32c(1).i32_add().lset(i).br(0);
        a.end().end();
    };
    let zeros = |a: &mut Asm, cnt: &dyn Fn(&mut Asm)| {
        cnt(a);
        a.lset(j);
        a.block(VOID).loop_(VOID);
        a.lget(j).i32c(0).i32_le_s().br_if(1);
        a.i32c(b'0' as i32).call(f_emit);
        a.lget(j).i32c(1).i32_sub().lset(j).br(0);
        a.end().end();
    };
    a.lget(k).i32c(0).i32_le_s().if_(VOID);
    ch(&mut a, "0.");
    zeros(&mut a, &|a| {
        a.i32c(0).lget(k).i32_sub();
    });
    digits(
        &mut a,
        &|a| {
            a.i32c(0);
        },
        &|a| {
            a.lget(n);
        },
    );
    a.else_();
    a.lget(k).lget(n).i32_ge_s().if_(VOID);
    digits(
        &mut a,
        &|a| {
            a.i32c(0);
        },
        &|a| {
            a.lget(n);
        },
    );
    zeros(&mut a, &|a| {
        a.lget(k).lget(n).i32_sub();
    });
    ch(&mut a, ".0");
    a.else_();
    digits(
        &mut a,
        &|a| {
            a.i32c(0);
        },
        &|a| {
            a.lget(k);
        },
    );
    ch(&mut a, ".");
    digits(
        &mut a,
        &|a| {
            a.lget(k);
        },
        &|a| {
            a.lget(n);
        },
    );
    a.end();
    a.end();
    a.lget(ws).call(ib + F_FREE_RAW);
    let mut locals = vec![I64; 4];
    locals.extend([I32; 19]);
    fx(&[F64], &[], &locals, a)
}
