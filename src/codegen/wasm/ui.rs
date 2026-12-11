//! UI のホスト境界（P2-4 段 3、ADR 0042 決定 5）: 閉じた import 一覧と、それを使う生成済みの補助関数。
//!
//! import は名前空間 `sigil_host` に置き、入口からの依存閉包で使う操作だけを生成する（使わない能力の import は作らない）。
//! DOM ノード・属性・描画領域・マウントは host 側のハンドル表の添字と世代（i32）だけを Wasm に渡す（`externref` は使わない）。
//! 文字列は線形メモリ上の領域（番地と長さ）で渡す。そのため UI を使う生成物は、メモリを `sigil_host.memory` として
//! **import** する（`memory` は export しない。ホストの JS が `WebAssembly.Memory` を作って渡す）。
//! host が持つ Sigil の値（イベント値・変換関数・model・view・update）は、host 側では不透明な整数（ブロックの番地）で、
//! 破棄は host が待ち行列（`pending_pop`／`pending_ptr`）に積み、Wasm 側の `drain` が `drop_all` で行う（GC には任せない）。

use super::asm::*;
use super::helpers::{fx, Fx};
use super::rt::*;
use super::types::*;
use super::Prog;
use crate::ir::*;
use std::collections::BTreeSet;

pub const NS: &str = "sigil_host";

pub struct Imp {
    pub name: &'static str,
    pub params: &'static [u8],
    pub results: &'static [u8],
}

const fn imp(name: &'static str, params: &'static [u8], results: &'static [u8]) -> Imp {
    Imp {
        name,
        params,
        results,
    }
}

/// 閉じた import 一覧の全体（この順序で番号を振る。生成物ごとに使うものだけを入れる）。
pub const IMPORTS: &[Imp] = &[
    imp("node_text", &[I32, I32], &[I32]),
    imp("el_attr", &[I32], &[]),
    imp("el_child", &[I32], &[]),
    imp("el_end", &[I32], &[I32]),
    imp("frag_end", &[], &[I32]),
    imp("attr_str", &[I32, I32, I32], &[I32]),
    imp("attr_bool", &[I32, I32], &[I32]),
    imp("attr_kind", &[I32], &[I32]),
    imp("attr_event", &[I32, I32, I32], &[I32]),
    imp("attr_fn", &[I32, I32, I32], &[I32]),
    imp("url_check", &[I32, I32], &[I32]),
    imp("mount", &[I32, I32, I32, I32, I32, I32, I32, I32], &[I32]),
    imp("client_mount", &[I32; 11], &[I32]),
    imp("fetch", &[I32; 5], &[]),
    imp("abort", &[I32], &[]),
    imp("release", &[I32], &[]),
    imp("unmount", &[I32], &[]),
    imp("pending_pop", &[], &[I32]),
    imp("pending_ptr", &[], &[I32]),
    // `console.log`（非 UI の入口の境界のみ）: 表示した文字列の領域（番地と長さ）を host の `log(text)` へ渡し、host の失敗なら 1 を返す（ADR 0042 決定 5）。
    imp("log", &[I32, I32], &[I32]),
];

/// 属性（文字列）の鍵の番号（host の `UI_STR_KEYS` と同じ並び）。
pub fn str_key(b: Builtin) -> Option<i32> {
    use Builtin::*;
    Some(match b {
        UiAttrId => 0,
        UiAttrClassName => 1,
        UiAttrTitle => 2,
        UiAttrLabelFor => 3,
        UiAttrName => 4,
        UiAttrPlaceholder => 5,
        UiAttrValue => 6,
        UiAttrHref => 7,
        _ => return None,
    })
}

/// 属性（真偽）の鍵の番号（host の `UI_BOOL_KEYS` と同じ並び）。
pub fn bool_key(b: Builtin) -> Option<i32> {
    use Builtin::*;
    Some(match b {
        UiAttrDisabled => 0,
        UiAttrChecked => 1,
        UiAttrRequired => 2,
        _ => return None,
    })
}

/// 入口からの依存閉包が使う import（`IMPORTS` の順）。
pub fn needed(p: &Program, order: &[FuncId], tys: &[Ty]) -> Vec<&'static str> {
    use Builtin::*;
    let mut s: BTreeSet<&'static str> = BTreeSet::new();
    let mut log = false;
    for &f in order {
        for b in &p.funcs[f].blocks {
            let Term::Call {
                func: Callee::Builtin(bi),
                ..
            } = &b.term
            else {
                continue;
            };
            match bi {
                ConsoleLog => {
                    log = true;
                }
                UiText => {
                    s.insert("node_text");
                }
                UiElement => {
                    s.extend(["el_attr", "el_child", "el_end"]);
                }
                UiFragment => {
                    s.extend(["el_child", "frag_end"]);
                }
                UiAttrInputKind => {
                    s.insert("attr_kind");
                }
                UiOnClick | UiOnSubmit => {
                    s.insert("attr_event");
                }
                UiOnInput | UiOnCheck => {
                    s.insert("attr_fn");
                }
                UiUrl => {
                    s.insert("url_check");
                }
                UiMount => {
                    s.extend(["mount", "abort"]);
                }
                ClientMount => {
                    s.extend(["client_mount", "abort"]);
                }
                ClientFetch | ClientFetchAuth => {
                    s.insert("fetch");
                }
                UiUnmount => {
                    s.insert("unmount");
                }
                other => {
                    if str_key(*other).is_some() {
                        s.insert("attr_str");
                    } else if bool_key(*other).is_some() {
                        s.insert("attr_bool");
                    }
                }
            }
        }
    }
    for t in tys {
        if let Ty::Ui(k, _) = t {
            match k {
                UiKind::Node | UiKind::Attr | UiKind::Root => {
                    s.insert("release");
                }
                UiKind::Mount => {
                    s.insert("unmount");
                }
                UiKind::Url => {}
            }
        }
    }
    if !s.is_empty() {
        s.extend(["pending_pop", "pending_ptr"]);
    }
    IMPORTS
        .iter()
        .map(|i| i.name)
        .filter(|n| s.contains(n) || (*n == "log" && log))
        .collect()
}

/// `drain()`: host の待ち行列の破棄を `drop_all` で行う。
pub fn drain(pg: &Prog) -> Fx {
    let mut a = Asm::new();
    // locals: 0 t
    a.block(VOID).loop_(VOID);
    a.call(pg.hi("pending_pop")).lset(0);
    a.lget(0).i32_eqz().br_if(1);
    a.lget(0)
        .i32c(1)
        .i32_sub()
        .call(pg.hi("pending_ptr"))
        .call(pg.f_drop());
    a.br(0).end().end();
    fx(&[], &[], &[I32], a)
}

/// `feed(list)`: `List<Attr|Node>` の各ハンドルを host へ渡し、リストの入れ物（要素は移動済み）を解放する。
pub fn feed(pg: &Prog, host: &str) -> Fx {
    let mut a = Asm::new();
    // locals: 1 buf, 2 i, 3 n
    a.lget(0).i32_load(0).lset(3);
    a.lget(0).i32_load(8).lset(1);
    a.block(VOID).loop_(VOID);
    a.lget(2).lget(3).i32_ge_u().br_if(1);
    a.lget(1)
        .lget(2)
        .i32c(3)
        .i32_shl()
        .i32_add()
        .i32_load(0)
        .call(pg.hi(host));
    a.lget(2).i32c(1).i32_add().lset(2).br(0);
    a.end().end();
    a.lget(1)
        .i32_eqz()
        .i32_eqz()
        .if_(VOID)
        .lget(1)
        .call(pg.ib + F_FREE)
        .end();
    a.lget(0).call(pg.ib + F_FREE);
    fx(&[I32], &[], &[I32, I32, I32], a)
}

/// `int_str(v)`: Int の 10 進（評価器の `ui.display` と同じ）を `String` のブロックにする。作業は `[160, 192)`。
pub fn int_str(pg: &Prog) -> Fx {
    let mut a = Asm::new();
    // locals: 1 u(i64), 2 pos, 3 neg, 4 p, 5 len
    a.lget(0).i64c(0).i64_lt_s().lset(3);
    a.lget(3)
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
    a.lget(3)
        .if_(VOID)
        .lget(2)
        .i32c(1)
        .i32_sub()
        .lset(2)
        .lget(2)
        .i32c(45)
        .i32_store8(0)
        .end();
    a.i32c(192).lget(2).i32_sub().lset(5);
    a.lget(5).i32c(8).i32_add().call(pg.ib + F_ALLOC).lset(4);
    a.lget(4).lget(5).i32_store(0);
    a.lget(4).i32c(8).i32_add().lget(2).lget(5).memory_copy();
    a.lget(4);
    fx(&[I64], &[I32], &[I64, I32, I32, I32, I32], a)
}

/// `bool_str(b)`: `"true"`／`"false"` の `String` のブロック。
pub fn bool_str(pg: &Prog) -> Fx {
    let mut a = Asm::new();
    // locals: 1 p
    a.lget(0).if_(VOID);
    a.i32c(12).call(pg.ib + F_ALLOC).lset(1);
    a.lget(1).i32c(4).i32_store(0);
    a.lget(1).i32c(0x6575_7274).i32_store(8);
    a.else_();
    a.i32c(13).call(pg.ib + F_ALLOC).lset(1);
    a.lget(1).i32c(5).i32_store(0);
    a.lget(1).i32c(0x736c_6166).i32_store(8);
    a.lget(1).i32c(b'e' as i32).i32_store8(12);
    a.end();
    a.lget(1);
    fx(&[I32], &[I32], &[I32], a)
}

/// export `ui_call(tid, clos, a, b) -> i32`: 型番号 `tid` の関数値を 1〜2 個の引数（すべて i32）で呼ぶ。
/// 関数値は借用で、引数は呼び先の所有になる。`Unit` を返す型は 0 を返す。
///
/// 入口（`entry`・篩型の `check` の包みと同じ）で `G_STOP` と `G_PRESSURE` を 0 に戻す（Issue #939）。呼び先の利用者の関数は、呼び出しの
/// 直後に両方を見て cleanup へ入る（`after_call`）ので、前の呼び出しや host の割り当て（`ui_str_alloc` など）が残した古い値を
/// 今回の停止にしないため。host が呼ぶ前に `stop` を 0 に戻す形（`wasm_host.js`）は、この戻しと二重になるが意味は変わらない
/// （host は呼び出しのあとに `stop` を読む）。
///
/// 他の UI 経路の export（`ui_clone`・`ui_alloc`・`ui_str_alloc`・`ui_str_data`・`ui_drop`・`ui_result`）は戻さない: 利用者の関数を呼ばず、
/// `G_STOP`／`G_PRESSURE` を見る停止判定（`after_call`）も持たないので、残った値の影響を受けない。割り当てで立った圧力は、次の
/// `ui_call`／`entry` の入口で捨てる（枯渇が続くなら、次の `memory.grow` の失敗で立て直される）。
pub fn ui_call(pg: &Prog) -> Fx {
    let mut a = Asm::new();
    a.i32c(0).gset(G_STOP);
    a.i32c(0).gset(G_PRESSURE);
    for (tid, t) in pg.tys.list.iter().enumerate() {
        let Ty::FnRef(ps, r) = t else { continue };
        if ps.is_empty() || ps.len() > 2 || ps.iter().any(|x| vt(x) != Some(I32)) {
            continue;
        }
        if !matches!(vt(r), None | Some(I32)) {
            continue;
        }
        a.lget(0).i32c(tid as i32).i32_eq().if_(VOID);
        a.lget(1).lget(2);
        if ps.len() == 2 {
            a.lget(3);
        }
        a.call(pg.f_disp(tid as u32));
        if vt(r).is_none() {
            a.i32c(0);
        }
        a.ret().end();
    }
    a.unreachable();
    fx(&[I32, I32, I32, I32], &[I32], &[], a)
}

/// export `ui_clone(tid, p) -> i32`: 型番号 `tid` の所有値の複製（イベント値の発火ごとの複製）。
pub fn ui_clone(pg: &Prog) -> Fx {
    let mut a = Asm::new();
    for (tid, t) in pg.tys.list.iter().enumerate() {
        if !matches!(
            t,
            Ty::Str | Ty::Bytes | Ty::List(_) | Ty::Tuple(_) | Ty::Adt(_)
        ) {
            continue;
        }
        a.lget(0).i32c(tid as i32).i32_eq().if_(VOID);
        a.lget(1).call(pg.f_clone(tid as u32)).ret().end();
    }
    a.unreachable();
    fx(&[I32, I32], &[I32], &[], a)
}

/// 境界からの割り当て（`bd_alloc`・`ui_alloc`、または文字列の `*_str_alloc`）。
/// 確保できなければ 0 を返す。文字列では確保できたときだけ長さを置く。
pub fn host_alloc(pg: &Prog, string: bool) -> Fx {
    let mut a = Asm::new();
    let header = if string { 8 } else { 0 };
    // サイズ階級の上限を先に確かめ、ヘッダーを加えるときの i32 の折り返しも防ぐ。
    a.lget(0)
        .i32c(MAX_BLOCK_BYTES - 8 - header)
        .i32_gt_u()
        .if_(VOID)
        .i32c(0)
        .ret()
        .end();
    a.i32c(SOFT_BOUNDARY).gset(G_SOFT);
    a.lget(0)
        .i32c(header)
        .i32_add()
        .call(pg.ib + F_ALLOC)
        .lset(1);
    a.i32c(0).gset(G_SOFT);
    if string {
        a.lget(1).if_(VOID);
        a.lget(1).lget(0).i32_store(0);
        a.end();
    }
    a.lget(1);
    fx(&[I32], &[I32], &[I32], a)
}

/// 未受け渡しの境界ブロックを逆順で解放する。割り当て領域の末尾なら、サイズ階級に固定せず巻き戻す。
pub fn host_free(pg: &Prog) -> Fx {
    let mut a = Asm::new();
    a.lget(0).i32c(8).i32_sub().lset(1);
    a.lget(1)
        .i32c(1)
        .lget(1)
        .i32_load(0)
        .i32_shl()
        .i32_add()
        .gget(G_BUMP)
        .i32_eq()
        .if_(VOID);
    a.lget(1).gset(G_BUMP);
    a.gget(G_LIVE).i32c(1).i32_sub().gset(G_LIVE);
    a.else_();
    a.lget(0).call(pg.ib + F_FREE);
    a.end();
    fx(&[I32], &[], &[I32], a)
}

/// export `ui_str_data(block) -> addr`: `String` のブロックの中身の番地。
pub fn str_data() -> Fx {
    let mut a = Asm::new();
    a.lget(0).i32c(8).i32_add();
    fx(&[I32], &[I32], &[], a)
}

/// export `ui_result(p) -> i32`: 入口の戻り値 `Result<UiMount, UiError>` を取り出して解放する。
/// 成功はマウントのハンドル（正）、失敗は `-(UiError の腕の番号 + 1)`。
pub fn ui_result(pg: &Prog, rty: &Ty) -> Option<Fx> {
    let Ty::Adt(id) = rty else { return None };
    let TypeKind::Enum { variants } = &pg.p.types[*id].kind else {
        return None;
    };
    let ok = variants.iter().position(|v| v.name == "Ok")?;
    if !matches!(
        variants.get(ok)?.fields.first(),
        Some(Ty::Ui(UiKind::Mount, _))
    ) {
        return None;
    }
    let tid = pg.tys.id(rty) as i32;
    let mut a = Asm::new();
    // locals: 1 h, 2 arm
    a.lget(0).i32_load(0).i32c(ok as i32).i32_eq().if_(VOID);
    a.lget(0).i32_load(8).lset(1);
    a.lget(0).i32c(0).i32_store(8);
    a.i32c(tid).lget(0).call(pg.f_drop());
    a.lget(1).ret().end();
    a.lget(0).i32_load(8).i32_load(0).lset(2);
    a.i32c(tid).lget(0).call(pg.f_drop());
    a.i32c(0).lget(2).i32_sub().i32c(1).i32_sub();
    Some(fx(&[I32], &[I32], &[I32, I32], a))
}
