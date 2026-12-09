//! 型の表現（Wasm の値の型・線形メモリの配置）と、型記述子の表。
//!
//! 値の表現（内部配置は公開 ABI ではない。ADR 0042 決定 3）:
//! - `Int`＝i64、`Float`＝f64、`Bool`＝i32、`Unit`＝値なし。
//! - `ParseError`＝所有ブロックのない i32（中身を持たない。欄には 0 を置く）。入口の境界での値の表現は JS 出力と同じ `null`（Issue #930）。
//! - `String`・`Bytes`・`List`・組・構造体・列挙型・関数値は、ブロックへの番地（i32）。**0 は「空」**（移動済み・未初期化）。
//! - 借用（`Ref`・`MutRef`）は、指す先の **欄（8 バイトの slot）の番地**（i32）。
//! - ブロックの配置: 集成値は `[腕の番号 i32 @0][欄 i @ 8 + 8i]`（組・構造体の腕は 0）。`String` は `[バイト数 i32 @0][UTF-8 @8…]`。
//!   `Bytes`・`List` は `[長さ i32 @0][容量 i32 @4][バッファ番地 i32 @8]`（`Bytes` は 1 バイト、`List` は 8 バイトの slot）。
//!   関数値は `[参照数 i32 @0][関数の番号 i32 @4][環境（組）の番地 i32 @8]`。
//!   `Shared<X>` は `[参照数 i32 @0][中身の slot @8]`（複製は参照数を足して同じブロックを指す。最後の持ち主の破棄で中身を破棄して解放する）、
//!   `Cell<T>` は `[0 @0][中身の slot @8]`（複製は中身を複製した別のブロック）。

use super::asm::*;
use crate::ir::*;
use std::collections::HashMap;

/// 値が線形メモリのブロックを持つ型（所有値）。
pub fn is_heap(t: &Ty) -> bool {
    matches!(
        t,
        Ty::Str
            | Ty::Bytes
            | Ty::List(_)
            | Ty::Tuple(_)
            | Ty::Adt(_)
            | Ty::FnRef(..)
            | Ty::Ui(..)
            | Ty::Shared(_)
            | Ty::Cell(_)
    )
}

pub fn is_ref(t: &Ty) -> bool {
    matches!(t, Ty::Ref(_) | Ty::MutRef(_))
}

/// Wasm の値の型。`Unit` は値を持たない。
pub fn vt(t: &Ty) -> Option<u8> {
    match t {
        Ty::Int => Some(I64),
        Ty::Float => Some(F64),
        Ty::Unit => None,
        _ => Some(I32),
    }
}

/// 入口の境界（引数・戻り値）に出せる型か（外なら理由）。値として持てる型（スカラー・`String`・`Bytes`・`List`・組・
/// 利用者の構造体・列挙型・`Option`・`Result`・`ParseError`）だけ。値の表現は JS 出力と同じ `null`（`ParseError` は中身を持たない）。
/// 関数値・借用・`std.ui` の値・`Secret` は出せない。
pub fn boundary_ty(p: &Program, t: &Ty, seen: &mut Vec<TypeId>) -> Result<(), String> {
    match t {
        Ty::Int | Ty::Float | Ty::Bool | Ty::Unit | Ty::Str | Ty::Bytes | Ty::ParseError => Ok(()),
        Ty::List(i) => boundary_ty(p, i, seen),
        Ty::Tuple(ts) => ts.iter().try_for_each(|x| boundary_ty(p, x, seen)),
        Ty::Adt(id) => {
            if seen.contains(id) {
                return Ok(());
            }
            seen.push(*id);
            let d = &p.types[*id];
            if d.secret {
                return Err(format!("型 {}（`Secret`）", d.name));
            }
            match &d.kind {
                TypeKind::Struct { fields } => {
                    fields.iter().try_for_each(|(_, x)| boundary_ty(p, x, seen))
                }
                TypeKind::Enum { variants } => variants
                    .iter()
                    .flat_map(|v| &v.fields)
                    .try_for_each(|x| boundary_ty(p, x, seen)),
            }
        }
        other => Err(format!("型 {other:?}")),
    }
}

/// `Cell<T>`・`Shared<T>`・`Shared<Cell<T>>` のうち、`T` が `Int`・`Float`・`Bool`・`Unit`・`String` か、段 2 の対応集合の構造体・列挙型・組・一覧・`Bytes` のもの。
/// 中身は入れ物の外へ持ち出されない所有値で、最後の持ち主の破棄で（評価器と同じ順に）破棄する。入れ物を中身に入れ子にする形は `check_ty` が拒否する。
pub fn box_ty_ok(p: &Program, t: &Ty, seen: &mut Vec<TypeId>) -> bool {
    fn payload(p: &Program, t: &Ty, seen: &mut Vec<TypeId>) -> bool {
        matches!(
            t,
            Ty::Int
                | Ty::Float
                | Ty::Bool
                | Ty::Unit
                | Ty::Str
                | Ty::Bytes
                | Ty::Tuple(_)
                | Ty::Adt(_)
                | Ty::List(_)
        ) && check_ty(p, t, seen).is_ok()
    }
    match t {
        Ty::Cell(x) => payload(p, x, seen),
        Ty::Shared(x) => payload(p, x, seen) || matches!(&**x, Ty::Cell(y) if payload(p, y, seen)),
        _ => false,
    }
}

/// 局所・戻り値の型の検査。`box_ty_ok` の入れ物は、借用を外した最上位でも許す（欄・要素・捕捉に持つ形は `check_ty` が同じ `box_ty_ok` で許す。入れ子と入口の境界には出せない）。
pub fn check_local_ty(p: &Program, t: &Ty, seen: &mut Vec<TypeId>) -> Result<(), String> {
    let mut u = t;
    while let Ty::Ref(i) | Ty::MutRef(i) = u {
        u = i;
    }
    if box_ty_ok(p, u, seen) {
        return Ok(());
    }
    check_ty(p, t, seen)
}

/// 段 2 の対応集合の型か（外なら理由）。
pub fn check_ty(p: &Program, t: &Ty, seen: &mut Vec<TypeId>) -> Result<(), String> {
    match t {
        Ty::Int | Ty::Float | Ty::Bool | Ty::Unit | Ty::Str | Ty::Bytes | Ty::ParseError => Ok(()),
        Ty::List(i) | Ty::Ref(i) | Ty::MutRef(i) => check_ty(p, i, seen),
        Ty::Tuple(ts) => ts.iter().try_for_each(|x| check_ty(p, x, seen)),
        Ty::FnRef(ps, r) => {
            ps.iter().try_for_each(|x| check_ty(p, x, seen))?;
            check_ty(p, r, seen)
        }
        Ty::Adt(id) => {
            if seen.contains(id) {
                return Ok(());
            }
            seen.push(*id);
            let d = &p.types[*id];
            if d.secret {
                return Err(format!("型 {}（`Secret`）", d.name));
            }
            match &d.kind {
                TypeKind::Struct { fields } => {
                    fields.iter().try_for_each(|(_, x)| check_ty(p, x, seen))
                }
                TypeKind::Enum { variants } => variants
                    .iter()
                    .flat_map(|v| &v.fields)
                    .try_for_each(|x| check_ty(p, x, seen)),
            }
        }
        // `std.ui` の値（段 3）。Node・Attr・Mount・Root は host のハンドル表の添字（i32）、Url は検査済みの String。
        // イベントの型 `E` は、`std.ui` の型を含まない所有ブロック（ADR 0040 決定 1・改訂 1）。
        Ty::Ui(k, args) => {
            for e in args {
                check_ty(p, e, seen)?;
                if matches!(k, UiKind::Node | UiKind::Attr)
                    && (!is_heap(e) || contains_ui(p, e, &mut vec![]))
                {
                    return Err(format!(
                        "イベントの型 {e:?}（`E` は `std.ui` の型を含まない所有値のブロックでなければならない）"
                    ));
                }
            }
            Ok(())
        }
        Ty::Shared(_) | Ty::Cell(_) => {
            if box_ty_ok(p, t, seen) {
                Ok(())
            } else {
                Err(format!(
                    "共有・可変の入れ物 {t:?}（中身は Int・Float・Bool・Unit・String・構造体・列挙型・組・一覧・Bytes のもの。入れ子・入口の境界には出せない）"
                ))
            }
        }
        other => Err(format!("型 {other:?}")),
    }
}

/// 型が `std.ui` の型を含むか。
pub fn contains_ui(p: &Program, t: &Ty, seen: &mut Vec<TypeId>) -> bool {
    match t {
        Ty::Ui(..) => true,
        Ty::List(i) | Ty::Ref(i) | Ty::MutRef(i) => contains_ui(p, i, seen),
        Ty::Tuple(ts) => ts.iter().any(|x| contains_ui(p, x, seen)),
        Ty::FnRef(ps, r) => ps.iter().any(|x| contains_ui(p, x, seen)) || contains_ui(p, r, seen),
        Ty::Adt(id) => {
            if seen.contains(id) {
                return false;
            }
            seen.push(*id);
            match &p.types[*id].kind {
                TypeKind::Struct { fields } => fields.iter().any(|(_, x)| contains_ui(p, x, seen)),
                TypeKind::Enum { variants } => variants
                    .iter()
                    .flat_map(|v| &v.fields)
                    .any(|x| contains_ui(p, x, seen)),
            }
        }
        _ => false,
    }
}

/// 型記述子の表（所有値の型に番号を振る。順序は発見順で決定的）。
#[derive(Default)]
pub struct Tys {
    pub list: Vec<Ty>,
    map: HashMap<Ty, u32>,
}

impl Tys {
    /// 所有値の型（と、その中の所有値の型）を登録する。
    pub fn add(&mut self, p: &Program, t: &Ty) {
        match t {
            Ty::Ref(i) | Ty::MutRef(i) => return self.add(p, i),
            _ if !is_heap(t) => return,
            _ => {}
        }
        if self.map.contains_key(t) {
            return;
        }
        self.map.insert(t.clone(), self.list.len() as u32);
        self.list.push(t.clone());
        match t {
            Ty::List(i) | Ty::Shared(i) | Ty::Cell(i) => self.add(p, i),
            Ty::Tuple(ts) => ts.iter().for_each(|x| self.add(p, x)),
            Ty::FnRef(ps, r) => {
                ps.iter().for_each(|x| self.add(p, x));
                self.add(p, r)
            }
            Ty::Ui(_, args) => args.iter().for_each(|x| self.add(p, x)),
            Ty::Adt(id) => match &p.types[*id].kind {
                TypeKind::Struct { fields } => fields.iter().for_each(|(_, x)| self.add(p, x)),
                TypeKind::Enum { variants } => variants
                    .iter()
                    .flat_map(|v| &v.fields)
                    .for_each(|x| self.add(p, x)),
            },
            _ => {}
        }
    }

    pub fn id(&self, t: &Ty) -> u32 {
        self.map[t]
    }

    pub fn len(&self) -> u32 {
        self.list.len() as u32
    }
}

/// 集成値の欄の型（組・構造体は `arm = None`、列挙型は腕）。
pub fn field_tys(p: &Program, t: &Ty, arm: Option<usize>) -> Vec<Ty> {
    match t {
        Ty::Tuple(ts) => ts.clone(),
        Ty::Adt(id) => match &p.types[*id].kind {
            TypeKind::Struct { fields } => fields.iter().map(|(_, x)| x.clone()).collect(),
            TypeKind::Enum { variants } => {
                arm.map(|a| variants[a].fields.clone()).unwrap_or_default()
            }
        },
        _ => vec![],
    }
}

/// slot の番地から欄の値を積む（`addr` は slot の番地を持つ i32 局所）。
pub fn load_slot(a: &mut Asm, t: &Ty, addr: u32, off: u32) {
    match t {
        Ty::Int => {
            a.lget(addr).i64_load(off);
        }
        Ty::Float => {
            a.lget(addr).f64_load(off);
        }
        Ty::Unit => {}
        _ => {
            a.lget(addr).i32_load(off);
        }
    }
}

/// 積んである値を slot へ書く手順の後半（番地が先に積んである前提）。
pub fn store_op(a: &mut Asm, t: &Ty, off: u32) {
    match t {
        Ty::Int => {
            a.i64_store(off);
        }
        Ty::Float => {
            a.f64_store(off);
        }
        Ty::Unit => {}
        _ => {
            a.i32_store(off);
        }
    }
}
