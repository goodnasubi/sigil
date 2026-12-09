//! 実行時の下回り（割り当て器・文字列・列・作業スタック・クロージャ）。手で組み立てた Wasm 関数。
//!
//! メモリの配置: `[0, 16)` は空番地の保護、`[FREELIST, FREELIST + 128)` はサイズ階級ごとの空きの先頭、
//! `[DATA_START, …)` は文字列定数、その後に論理スタック（下向き）、その後が割り当て器の領域（上向きに伸びる）。
//! 割り当て器は 2 のべき乗のサイズ階級（頭 8 バイトに階級を持つ）の空き一覧と、先頭の一方向の増分で動く。
//! `alloc`／`free` は「生きているブロックの数」（`G_LIVE`）を数える。`alloc_raw`／`free_raw` は数えない（作業スタック用）。

use super::asm::*;

pub const G_STOP: u32 = 0;
pub const G_BUMP: u32 = 1;
pub const G_LIVE: u32 = 2;
pub const G_SP: u32 = 3;
pub const G_WS_BASE: u32 = 4;
pub const G_WS_CAP: u32 = 5;
pub const G_WS_LEN: u32 = 6;
pub const G_STACK_LO: u32 = 7;
/// `memory.grow` が失敗した（資源枯渇。Issue #935）。立ったら、次の停止点（呼び出しの直後）で資源枯渇の停止として cleanup へ入る。
pub const G_PRESSURE: u32 = 8;
/// 1 のあいだ（列の伸長）、割り当てが `memory.grow` の失敗で満たせないとき、trap せず 0 を返す（呼び出し側が失敗を扱う）。
/// 2 のあいだ（破棄の作業スタックの伸長）は、`memory.grow` の失敗のあとも予備の全体から取れる（cleanup が進められるように）。
pub const G_SOFT: u32 = 9;
/// 文字列化の出力先（`show.rs` の `sink`）の番地。0 のあいだは出力先なし（検証用の記録 `trace_byte` へ流す）。
pub const G_SINK: u32 = 10;
pub const N_GLOBALS: u32 = 11;

/// 割り当て器が常に空けておく末尾の予備（バイト）。通常の伸長は予備を除いた範囲で行い、`memory.grow` が失敗したときだけ
/// 小さな割り当て（`RESERVE_SMALL` 以下）がこの予備から取れる。cleanup（破棄の作業スタック）と停止までの小さな割り当てのため。
pub const RESERVE: u32 = 16 * 65536;
pub const RESERVE_SMALL: u32 = 65536;

pub const FREELIST: u32 = 16;
pub const DATA_START: u32 = 256;
/// 論理スタックの大きさ（暫定。数値の確定は後続段）。
pub const STACK_BYTES: u32 = 1 << 20;

pub const F_ALLOC_RAW: u32 = 0;
pub const F_FREE_RAW: u32 = 1;
pub const F_ALLOC: u32 = 2;
pub const F_FREE: u32 = 3;
pub const F_WS_PUSH: u32 = 4;
#[allow(dead_code)]
pub const F_STR_FROM_DATA: u32 = 5;
pub const F_MEM_EQ: u32 = 6;
pub const F_MEM_CMP: u32 = 7;
pub const F_STR_EQ: u32 = 8;
pub const F_STR_CMP: u32 = 9;
pub const F_STR_CHARS: u32 = 10;
pub const F_VEC_NEW: u32 = 11;
pub const F_VEC_PUSH_SLOT: u32 = 12;
pub const F_BYTES_EQ: u32 = 13;
pub const F_BYTES_CMP: u32 = 14;
pub const F_CLOSURE_NEW: u32 = 15;
pub const F_CLOSURE_INC: u32 = 16;
pub const F_LIVE: u32 = 17;
pub const F_STR_CLONE: u32 = 18;
pub const F_STR_PARSE_INT: u32 = 19;
pub const F_WS_LEN: u32 = 20;
pub const F_STR_TRIM: u32 = 21;
pub const F_LINES_PUSH: u32 = 22;
pub const F_STR_LINES: u32 = 23;
pub const N_RT: u32 = 24;

pub struct RtFn {
    pub params: Vec<u8>,
    pub results: Vec<u8>,
    pub locals: Vec<u8>,
    pub body: Asm,
}

fn f(params: &[u8], results: &[u8], locals: &[u8], body: Asm) -> RtFn {
    RtFn {
        params: params.to_vec(),
        results: results.to_vec(),
        locals: locals.to_vec(),
        body,
    }
}

pub fn build(ib: u32) -> Vec<RtFn> {
    let mut v = vec![];
    // 0 alloc_raw(size) -> ptr    locals: 1 total, 2 c, 3 head, 4 b, 5 need, 6 cur, 7 pages, 8 limit
    let mut a = Asm::new();
    a.lget(0).i32c(8).i32_add().lset(1);
    a.lget(1)
        .i32c(16)
        .i32_lt_u()
        .if_(VOID)
        .i32c(16)
        .lset(1)
        .end();
    a.i32c(32)
        .lget(1)
        .i32c(1)
        .i32_sub()
        .i32_clz()
        .i32_sub()
        .lset(2);
    a.lget(2).i32c(30).i32_gt_u().if_(VOID).unreachable().end();
    a.lget(2).i32c(2).i32_shl().i32_load(FREELIST).lset(3);
    a.lget(3).i32_eqz().i32_eqz().if_(VOID);
    a.lget(2)
        .i32c(2)
        .i32_shl()
        .lget(3)
        .i32_load(0)
        .i32_store(FREELIST);
    a.lget(3).ret();
    a.end();
    a.i32c(1).lget(2).i32_shl().lset(5);
    a.gget(G_BUMP).lset(4);
    // 8 limit = 現在のメモリの大きさ - 予備（通常の割り当てが使える上限）
    a.memory_size().i32c(16).i32_shl().lset(6);
    a.lget(6).i32c(RESERVE as i32).i32_sub().lset(8);
    a.lget(4).lget(5).i32_add().lget(8).i32_gt_u().if_(VOID);
    a.lget(4)
        .lget(5)
        .i32_add()
        .lget(8)
        .i32_sub()
        .i32c(65535)
        .i32_add()
        .i32c(16)
        .i32_shr_u()
        .lset(7);
    a.lget(7).memory_grow().i32c(-1).i32_eq().if_(VOID);
    // `memory.grow` が失敗した: 資源枯渇を立てる。小さな割り当ては予備から取れる。それ以外は、列の伸長なら 0（呼び出し側が
    // 停止として扱う）、そうでなければ内部 trap（従来どおり）。
    a.i32c(1).gset(G_PRESSURE);
    a.lget(5)
        .i32c(RESERVE_SMALL as i32)
        .i32_le_u()
        .gget(G_SOFT)
        .i32c(2)
        .i32_eq()
        .i32_or()
        .lget(4)
        .lget(5)
        .i32_add()
        .lget(6)
        .i32_le_u()
        .i32_and()
        .i32_eqz()
        .if_(VOID);
    a.gget(G_SOFT)
        .i32c(1)
        .i32_eq()
        .if_(VOID)
        .i32c(0)
        .ret()
        .end();
    a.unreachable();
    a.end();
    a.end();
    a.end();
    a.lget(4).lget(5).i32_add().gset(G_BUMP);
    a.lget(4).lget(2).i32_store(0);
    a.lget(4).i32c(8).i32_add();
    v.push(f(&[I32], &[I32], &[I32; 8], a));
    // 1 free_raw(p)   locals: 1 c
    let mut a = Asm::new();
    a.lget(0).i32c(8).i32_sub().i32_load(0).lset(1);
    a.lget(0)
        .lget(1)
        .i32c(2)
        .i32_shl()
        .i32_load(FREELIST)
        .i32_store(0);
    a.lget(1).i32c(2).i32_shl().lget(0).i32_store(FREELIST);
    v.push(f(&[I32], &[], &[I32], a));
    // 2 alloc(size) -> ptr
    let mut a = Asm::new();
    a.gget(G_LIVE).i32c(1).i32_add().gset(G_LIVE);
    a.lget(0).call(ib + F_ALLOC_RAW).lset(1);
    // 失敗（G_SOFT のとき 0）は数えない。
    a.lget(1).i32_eqz().if_(VOID);
    a.gget(G_LIVE).i32c(1).i32_sub().gset(G_LIVE);
    a.end();
    a.lget(1);
    v.push(f(&[I32], &[I32], &[I32], a));
    // 3 free(p)
    let mut a = Asm::new();
    a.gget(G_LIVE).i32c(1).i32_sub().gset(G_LIVE);
    a.lget(0).call(ib + F_FREE_RAW);
    v.push(f(&[I32], &[], &[], a));
    // 4 ws_push(tid, ptr)   locals: 2 newcap, 3 nb
    let mut a = Asm::new();
    a.gget(G_WS_LEN).gget(G_WS_CAP).i32_eq().if_(VOID);
    a.gget(G_WS_CAP)
        .i32_eqz()
        .if_(I32)
        .i32c(256)
        .else_()
        .gget(G_WS_CAP)
        .i32c(1)
        .i32_shl()
        .end()
        .lset(2);
    // 破棄の作業スタックの伸長は、`memory.grow` が失敗したあとでも予備から取れる（資源枯渇の cleanup のため）。
    a.i32c(2).gset(G_SOFT);
    a.lget(2).i32c(3).i32_shl().call(ib + F_ALLOC_RAW).lset(3);
    a.i32c(0).gset(G_SOFT);
    a.gget(G_WS_CAP).i32_eqz().i32_eqz().if_(VOID);
    a.lget(3)
        .gget(G_WS_BASE)
        .gget(G_WS_LEN)
        .i32c(3)
        .i32_shl()
        .memory_copy();
    a.gget(G_WS_BASE).call(ib + F_FREE_RAW);
    a.end();
    a.lget(3).gset(G_WS_BASE).lget(2).gset(G_WS_CAP);
    a.end();
    a.gget(G_WS_BASE)
        .gget(G_WS_LEN)
        .i32c(3)
        .i32_shl()
        .i32_add()
        .lget(0)
        .i32_store(0);
    a.gget(G_WS_BASE)
        .gget(G_WS_LEN)
        .i32c(3)
        .i32_shl()
        .i32_add()
        .lget(1)
        .i32_store(4);
    a.gget(G_WS_LEN).i32c(1).i32_add().gset(G_WS_LEN);
    v.push(f(&[I32, I32], &[], &[I32, I32], a));
    // 5 str_from_data(off, len) -> p   locals: 2 p
    let mut a = Asm::new();
    a.lget(1).i32c(8).i32_add().call(ib + F_ALLOC).lset(2);
    a.lget(2).lget(1).i32_store(0);
    a.lget(2).i32c(8).i32_add().lget(0).lget(1).memory_copy();
    a.lget(2);
    v.push(f(&[I32, I32], &[I32], &[I32], a));
    // 6 mem_eq(pa, la, pb, lb) -> i32   locals: 4 i
    let mut a = Asm::new();
    a.lget(1).lget(3).i32_ne().if_(VOID).i32c(0).ret().end();
    a.block(VOID).loop_(VOID);
    a.lget(4).lget(1).i32_ge_u().br_if(1);
    a.lget(0)
        .lget(4)
        .i32_add()
        .i32_load8_u(0)
        .lget(2)
        .lget(4)
        .i32_add()
        .i32_load8_u(0)
        .i32_ne()
        .if_(VOID)
        .i32c(0)
        .ret()
        .end();
    a.lget(4).i32c(1).i32_add().lset(4).br(0);
    a.end().end();
    a.i32c(1);
    v.push(f(&[I32; 4], &[I32], &[I32], a));
    // 7 mem_cmp(pa, la, pb, lb) -> -1/0/1   locals: 4 i, 5 n, 6 x, 7 y
    let mut a = Asm::new();
    a.lget(1)
        .lget(3)
        .i32_lt_u()
        .if_(I32)
        .lget(1)
        .else_()
        .lget(3)
        .end()
        .lset(5);
    a.block(VOID).loop_(VOID);
    a.lget(4).lget(5).i32_ge_u().br_if(1);
    a.lget(0).lget(4).i32_add().i32_load8_u(0).lset(6);
    a.lget(2).lget(4).i32_add().i32_load8_u(0).lset(7);
    a.lget(6).lget(7).i32_lt_u().if_(VOID).i32c(-1).ret().end();
    a.lget(6).lget(7).i32_gt_u().if_(VOID).i32c(1).ret().end();
    a.lget(4).i32c(1).i32_add().lset(4).br(0);
    a.end().end();
    a.lget(1).lget(3).i32_lt_u().if_(VOID).i32c(-1).ret().end();
    a.lget(1).lget(3).i32_gt_u();
    v.push(f(&[I32; 4], &[I32], &[I32; 4], a));
    // 8 str_eq(a, b)
    let mut a = Asm::new();
    a.lget(0)
        .i32c(8)
        .i32_add()
        .lget(0)
        .i32_load(0)
        .lget(1)
        .i32c(8)
        .i32_add()
        .lget(1)
        .i32_load(0)
        .call(ib + F_MEM_EQ);
    v.push(f(&[I32, I32], &[I32], &[], a));
    // 9 str_cmp(a, b)
    let mut a = Asm::new();
    a.lget(0)
        .i32c(8)
        .i32_add()
        .lget(0)
        .i32_load(0)
        .lget(1)
        .i32c(8)
        .i32_add()
        .lget(1)
        .i32_load(0)
        .call(ib + F_MEM_CMP);
    v.push(f(&[I32, I32], &[I32], &[], a));
    // 10 str_chars(s) -> i64   locals: 1 i, 2 n, 3 count
    let mut a = Asm::new();
    a.lget(0).i32_load(0).lset(2);
    a.block(VOID).loop_(VOID);
    a.lget(1).lget(2).i32_ge_u().br_if(1);
    a.lget(0)
        .i32c(8)
        .i32_add()
        .lget(1)
        .i32_add()
        .i32_load8_u(0)
        .i32c(0xC0)
        .i32_and()
        .i32c(0x80)
        .i32_ne()
        .if_(VOID);
    a.lget(3).i32c(1).i32_add().lset(3).end();
    a.lget(1).i32c(1).i32_add().lset(1).br(0);
    a.end().end();
    a.lget(3).i64_extend_i32_u();
    v.push(f(&[I32], &[I64], &[I32; 3], a));
    // 11 vec_new() -> p   locals: 0 p
    let mut a = Asm::new();
    a.i32c(16).call(ib + F_ALLOC).lset(0);
    a.lget(0).i32c(0).i32_store(0);
    a.lget(0).i32c(0).i32_store(4);
    a.lget(0).i32c(0).i32_store(8);
    a.lget(0);
    v.push(f(&[], &[I32], &[I32], a));
    // 12 vec_push_slot(v, esz) -> addr   locals: 2 len, 3 cap, 4 newcap, 5 nb
    let mut a = Asm::new();
    a.lget(0).i32_load(0).lset(2).lget(0).i32_load(4).lset(3);
    a.lget(2).lget(3).i32_eq().if_(VOID);
    a.lget(3)
        .i32_eqz()
        .if_(I32)
        .i32c(4)
        .else_()
        .lget(3)
        .i32c(1)
        .i32_shl()
        .end()
        .lset(4);
    // 伸長の割り当てだけは、`memory.grow` の失敗で trap せず 0 を返させ、列を変えずに 0（失敗）を返す。
    a.i32c(1).gset(G_SOFT);
    a.lget(4).lget(1).i32_mul().call(ib + F_ALLOC).lset(5);
    a.i32c(0).gset(G_SOFT);
    a.lget(5).i32_eqz().if_(VOID).i32c(0).ret().end();
    a.lget(3).i32_eqz().i32_eqz().if_(VOID);
    a.lget(5)
        .lget(0)
        .i32_load(8)
        .lget(2)
        .lget(1)
        .i32_mul()
        .memory_copy();
    a.lget(0).i32_load(8).call(ib + F_FREE);
    a.end();
    a.lget(0).lget(5).i32_store(8).lget(0).lget(4).i32_store(4);
    a.end();
    a.lget(0).lget(2).i32c(1).i32_add().i32_store(0);
    a.lget(0).i32_load(8).lget(2).lget(1).i32_mul().i32_add();
    v.push(f(&[I32, I32], &[I32], &[I32; 4], a));
    // 13 bytes_eq(a, b)
    let mut a = Asm::new();
    a.lget(0)
        .i32_load(8)
        .lget(0)
        .i32_load(0)
        .lget(1)
        .i32_load(8)
        .lget(1)
        .i32_load(0)
        .call(ib + F_MEM_EQ);
    v.push(f(&[I32, I32], &[I32], &[], a));
    // 14 bytes_cmp(a, b)
    let mut a = Asm::new();
    a.lget(0)
        .i32_load(8)
        .lget(0)
        .i32_load(0)
        .lget(1)
        .i32_load(8)
        .lget(1)
        .i32_load(0)
        .call(ib + F_MEM_CMP);
    v.push(f(&[I32, I32], &[I32], &[], a));
    // 15 closure_new(func, env) -> p   locals: 2 p
    let mut a = Asm::new();
    a.i32c(16).call(ib + F_ALLOC).lset(2);
    a.lget(2).i32c(1).i32_store(0);
    a.lget(2).lget(0).i32_store(4);
    a.lget(2).lget(1).i32_store(8);
    a.lget(2);
    v.push(f(&[I32, I32], &[I32], &[I32], a));
    // 16 closure_inc(p)
    let mut a = Asm::new();
    a.lget(0).i32_eqz().i32_eqz().if_(VOID);
    a.lget(0).lget(0).i32_load(0).i32c(1).i32_add().i32_store(0);
    a.end();
    v.push(f(&[I32], &[], &[], a));
    // 17 live() -> i32
    let mut a = Asm::new();
    a.gget(G_LIVE);
    v.push(f(&[], &[I32], &[], a));
    // 18 str_clone(s) -> p   locals: 1 p
    let mut a = Asm::new();
    a.lget(0)
        .i32_load(0)
        .i32c(8)
        .i32_add()
        .call(ib + F_ALLOC)
        .lset(1);
    a.lget(1)
        .lget(0)
        .lget(0)
        .i32_load(0)
        .i32c(8)
        .i32_add()
        .memory_copy();
    a.lget(1);
    v.push(f(&[I32], &[I32], &[I32], a));
    // 19 str_parse_int(s) -> (ok, value)   locals: 1 i, 2 n, 3 neg, 4 c, 5 acc(i64), 6 d(i64)
    // 先頭の `-` と数字だけ（空・符号だけ・数字以外・i64 の範囲外は失敗）。負の側で積むので i64 の最小値も読める。
    let mut a = Asm::new();
    a.lget(0).i32_load(0).lset(2);
    a.lget(2).i32c(0).i32_gt_u().if_(VOID);
    a.lget(0).i32_load8_u(8).i32c(45).i32_eq().if_(VOID);
    a.i32c(1).lset(3).i32c(1).lset(1);
    a.end().end();
    a.lget(1)
        .lget(2)
        .i32_ge_u()
        .if_(VOID)
        .i32c(0)
        .i64c(0)
        .ret()
        .end();
    a.block(VOID).loop_(VOID);
    a.lget(1).lget(2).i32_ge_u().br_if(1);
    a.lget(0)
        .i32c(8)
        .i32_add()
        .lget(1)
        .i32_add()
        .i32_load8_u(0)
        .lset(4);
    a.lget(4)
        .i32c(48)
        .i32_sub()
        .i32c(9)
        .i32_gt_u()
        .if_(VOID)
        .i32c(0)
        .i64c(0)
        .ret()
        .end();
    a.lget(4).i32c(48).i32_sub().i64_extend_i32_u().lset(6);
    a.lget(5)
        .i64c(-922_337_203_685_477_580)
        .i64_lt_s()
        .if_(VOID)
        .i32c(0)
        .i64c(0)
        .ret()
        .end();
    a.lget(5).i64c(10).i64_mul().lset(5);
    a.lget(5)
        .i64c(i64::MIN)
        .lget(6)
        .i64_add()
        .i64_lt_s()
        .if_(VOID)
        .i32c(0)
        .i64c(0)
        .ret()
        .end();
    a.lget(5).lget(6).i64_sub().lset(5);
    a.lget(1).i32c(1).i32_add().lset(1).br(0);
    a.end().end();
    a.lget(3).i32_eqz().if_(VOID);
    a.lget(5)
        .i64c(i64::MIN)
        .i64_eq()
        .if_(VOID)
        .i32c(0)
        .i64c(0)
        .ret()
        .end();
    a.i64c(0).lget(5).i64_sub().lset(5);
    a.end();
    a.i32c(1).lget(5);
    v.push(f(&[I32], &[I32, I64], &[I32, I32, I32, I32, I64, I64], a));
    // 20 ws_len(addr) -> len   locals: 1 b0, 2 b1, 3 cp
    // 番地の UTF-8 の 1 文字が `char::is_whitespace`（評価器の `String.trim`）なら、そのバイト数。違えば 0。
    // 文字列は正しい UTF-8（検査器と境界が保証）。空白は U+0009–000D・0020・0085・00A0・1680・2000–200A・2028・2029・202F・205F・3000。
    let mut a = Asm::new();
    a.lget(0).i32_load8_u(0).lset(1);
    a.lget(1).i32c(0x80).i32_lt_u().if_(VOID);
    a.lget(1).i32c(9).i32_sub().i32c(4).i32_le_u();
    a.lget(1).i32c(0x20).i32_eq().i32_or().ret().end();
    a.lget(1).i32c(0xE0).i32_lt_u().if_(VOID);
    a.lget(0).i32_load8_u(1).lset(2);
    a.lget(1).i32c(0xC2).i32_eq();
    a.lget(2).i32c(0x85).i32_eq();
    a.lget(2).i32c(0xA0).i32_eq().i32_or().i32_and();
    a.i32c(2).i32_mul().ret().end();
    a.lget(1).i32c(0xF0).i32_lt_u().if_(VOID);
    a.lget(1)
        .i32c(0x0F)
        .i32_and()
        .i32c(12)
        .i32_shl()
        .lget(0)
        .i32_load8_u(1)
        .i32c(0x3F)
        .i32_and()
        .i32c(6)
        .i32_shl()
        .i32_or()
        .lget(0)
        .i32_load8_u(2)
        .i32c(0x3F)
        .i32_and()
        .i32_or()
        .lset(3);
    a.lget(3).i32c(0x1680).i32_eq();
    a.lget(3)
        .i32c(0x2000)
        .i32_sub()
        .i32c(10)
        .i32_le_u()
        .i32_or();
    a.lget(3).i32c(0x2028).i32_eq().i32_or();
    a.lget(3).i32c(0x2029).i32_eq().i32_or();
    a.lget(3).i32c(0x202F).i32_eq().i32_or();
    a.lget(3).i32c(0x205F).i32_eq().i32_or();
    a.lget(3).i32c(0x3000).i32_eq().i32_or();
    a.i32c(3).i32_mul().ret().end();
    a.i32c(0);
    v.push(f(&[I32], &[I32], &[I32; 3], a));
    // 21 str_trim(s) -> p   locals: 1 base, 2 i, 3 j, 4 l, 5 k, 6 out
    // 先頭と末尾の空白を落とした新しい文字列。
    let mut a = Asm::new();
    a.lget(0).i32c(8).i32_add().lset(1);
    a.lget(0).i32_load(0).lset(3);
    a.block(VOID).loop_(VOID);
    a.lget(2).lget(3).i32_ge_u().br_if(1);
    a.lget(1)
        .lget(2)
        .i32_add()
        .call(ib + F_WS_LEN)
        .ltee(4)
        .i32_eqz()
        .br_if(1);
    a.lget(2).lget(4).i32_add().lset(2).br(0);
    a.end().end();
    a.block(VOID).loop_(VOID);
    a.lget(3).lget(2).i32_le_u().br_if(1);
    a.lget(3).i32c(1).i32_sub().lset(5);
    a.block(VOID).loop_(VOID);
    a.lget(5).lget(2).i32_le_u().br_if(1);
    a.lget(1)
        .lget(5)
        .i32_add()
        .i32_load8_u(0)
        .i32c(0xC0)
        .i32_and()
        .i32c(0x80)
        .i32_ne()
        .br_if(1);
    a.lget(5).i32c(1).i32_sub().lset(5).br(0);
    a.end().end();
    a.lget(1)
        .lget(5)
        .i32_add()
        .call(ib + F_WS_LEN)
        .i32_eqz()
        .br_if(1);
    a.lget(5).lset(3).br(0);
    a.end().end();
    a.lget(3)
        .lget(2)
        .i32_sub()
        .i32c(8)
        .i32_add()
        .call(ib + F_ALLOC)
        .lset(6);
    a.lget(6).lget(3).lget(2).i32_sub().i32_store(0);
    a.lget(6)
        .i32c(8)
        .i32_add()
        .lget(1)
        .lget(2)
        .i32_add()
        .lget(3)
        .lget(2)
        .i32_sub()
        .memory_copy();
    a.lget(6);
    v.push(f(&[I32], &[I32], &[I32; 6], a));
    // 22 lines_push(v, base, start, end) -> ok   locals: 4 str, 5 slot
    // 行 [start, end) を、行末の `\r` を 1 つ外して新しい文字列にし、列 v の末尾へ積む。列の伸長に失敗したら文字列を解放して 0。
    let mut a = Asm::new();
    a.lget(3).lget(2).i32_gt_u().if_(VOID);
    a.lget(1)
        .lget(3)
        .i32_add()
        .i32c(1)
        .i32_sub()
        .i32_load8_u(0)
        .i32c(13)
        .i32_eq()
        .if_(VOID);
    a.lget(3).i32c(1).i32_sub().lset(3).end().end();
    a.lget(3)
        .lget(2)
        .i32_sub()
        .i32c(8)
        .i32_add()
        .call(ib + F_ALLOC)
        .lset(4);
    a.lget(4).lget(3).lget(2).i32_sub().i32_store(0);
    a.lget(4)
        .i32c(8)
        .i32_add()
        .lget(1)
        .lget(2)
        .i32_add()
        .lget(3)
        .lget(2)
        .i32_sub()
        .memory_copy();
    a.lget(0).i32c(8).call(ib + F_VEC_PUSH_SLOT).lset(5);
    a.lget(5).i32_eqz().if_(VOID);
    a.lget(4).call(ib + F_FREE).i32c(0).ret().end();
    a.lget(5).lget(4).i32_store(0);
    a.i32c(1);
    v.push(f(&[I32; 4], &[I32], &[I32; 2], a));
    // 23 str_lines(s) -> vec   locals: 1 v, 2 base, 3 n, 4 start, 5 i
    // `\n` で分け、最後の空の行は落とし、行末の `\r` を外す（`Vec<String>` の列）。伸長に失敗したらそこまでの列を返す
    // （`G_PRESSURE` が立つので、呼び出し側が資源枯渇の停止として扱い、列を破棄する）。
    let mut a = Asm::new();
    a.call(ib + F_VEC_NEW).lset(1);
    a.lget(0).i32c(8).i32_add().lset(2);
    a.lget(0).i32_load(0).lset(3);
    a.block(VOID).loop_(VOID);
    a.lget(5).lget(3).i32_ge_u().br_if(1);
    a.lget(2)
        .lget(5)
        .i32_add()
        .i32_load8_u(0)
        .i32c(10)
        .i32_eq()
        .if_(VOID);
    a.lget(1)
        .lget(2)
        .lget(4)
        .lget(5)
        .call(ib + F_LINES_PUSH)
        .i32_eqz()
        .if_(VOID)
        .lget(1)
        .ret()
        .end();
    a.lget(5).i32c(1).i32_add().lset(4).end();
    a.lget(5).i32c(1).i32_add().lset(5).br(0);
    a.end().end();
    a.lget(4).lget(3).i32_lt_u().if_(VOID);
    a.lget(1)
        .lget(2)
        .lget(4)
        .lget(3)
        .call(ib + F_LINES_PUSH)
        .drop_();
    a.end();
    a.lget(1);
    v.push(f(&[I32], &[I32], &[I32; 5], a));
    assert_eq!(v.len() as u32, N_RT);
    v
}
