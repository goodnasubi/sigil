//! 共通 SIR から Wasm バイナリ（`Vec<u8>`）を直接作る出力器（ADR 0042、P2-4 段 1「出力器の核」）。
//!
//! 外部ツールチェーン・新しい crate は使わない。出力は Wasm 2.0 の core だけ（GC・例外・末尾呼び出し・SIMD・スレッド・
//! 64 ビットメモリ・`externref`/`funcref` は使わない）。import・メモリ・表を持たず、`memory`/`table` は export しない。
//!
//! 対応集合（段 1）: `Int`（i64）・`Float`（f64）・`Bool`（i32）・`Unit`（Wasm の値を持たない）、定数、局所の代入と読み出し、
//! 算術・比較・論理、基本ブロックの制御（`Goto`/`Branch`/`Switch`/`Return`）、モジュール内の直接呼び出し、検査算術（`CheckedOp`）と
//! 表明（`Assert`）。それ以外（`String`・`Bytes`・`List`・組・構造体・列挙型・クロージャ・借用・組み込み・UI・通信…）は
//! 生成前の走査で拒否し、`Vec<u8>` を返さない（黙って JS へ切り替えない）。
//!
//! # CFG から構造化制御への写像（実装の選択）
//!
//! 各関数を `loop { block…block { br_table pc } 基本ブロック 0 の本体 end … 基本ブロック n-1 の本体 end }` の形にする
//! （`pc` は次に実行する基本ブロックの番号を持つ局所）。ジャンプは「`pc` を書いて外側の `loop` へ `br`」。
//! 到達不能解析も CFG の再構成も要らず、後の段で基本ブロックの種類が増えても本体を足すだけでよい。
//!
//! # 停止の経路
//!
//! 検査算術の失敗・表明の失敗は engine の trap（`unreachable`・整数除算の trap）に頼らない。変更可能な大域 `stop`（i32、
//! `0` なら停止なし、それ以外は `停止地点の番号 + 1`）に書き、SIR どおり `cleanup` へ進む。`Resume` は零値を返し、呼び出し元は
//! 呼び出しの直後に `stop` を見て自分の `cleanup` へ進む。入口の export `entry` は呼び出しの前に `stop` を 0 に戻す。
//! `stop` は export する（メモリ・表ではない）。停止の種類・位置の報告と破棄の完全な形は段 2。engine の trap（`unreachable` の
//! 実行・スタックの枯渇）は停止と区別できる別の経路のまま。
use crate::ir::*;
use std::collections::BTreeMap;
use std::fmt;

#[derive(Debug)]
pub enum WasmBuildError {
    /// 段 1 の対応集合の外（生成前に拒否。出力先 wasm、位置、呼び出し元の関数つき）。
    Unsupported(Vec<String>),
    Internal(String),
}

impl fmt::Display for WasmBuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WasmBuildError::Unsupported(ds) => {
                write!(f, " 出力未対応（出力先 wasm）:")?;
                for d in ds {
                    write!(f, "\n  - {d}")?;
                }
                Ok(())
            }
            WasmBuildError::Internal(m) => write!(f, " 内部エラー（出力先 wasm）: {m}"),
        }
    }
}

impl std::error::Error for WasmBuildError {}

const I32: u8 = 0x7F;
const I64: u8 = 0x7E;
const F64: u8 = 0x7C;

fn uleb(out: &mut Vec<u8>, mut v: u64) {
    loop {
        let b = (v & 0x7F) as u8;
        v >>= 7;
        if v == 0 {
            out.push(b);
            return;
        }
        out.push(b | 0x80);
    }
}

fn sleb(out: &mut Vec<u8>, mut v: i64) {
    loop {
        let b = (v & 0x7F) as u8;
        v >>= 7;
        let done = (v == 0 && b & 0x40 == 0) || (v == -1 && b & 0x40 != 0);
        if done {
            out.push(b);
            return;
        }
        out.push(b | 0x80);
    }
}

fn section(out: &mut Vec<u8>, id: u8, body: &[u8]) {
    out.push(id);
    uleb(out, body.len() as u64);
    out.extend_from_slice(body);
}

fn name(out: &mut Vec<u8>, s: &str) {
    uleb(out, s.len() as u64);
    out.extend_from_slice(s.as_bytes());
}

/// SIR の型の Wasm での表現。`Unit` は値を持たない（`None`）。段 1 の外の型は `Err`。
fn val_ty(t: &Ty) -> Result<Option<u8>, String> {
    match t {
        Ty::Int => Ok(Some(I64)),
        Ty::Float => Ok(Some(F64)),
        Ty::Bool => Ok(Some(I32)),
        Ty::Unit => Ok(None),
        other => Err(format!("型 {other:?}")),
    }
}

/// 入口から辿れる関数を、走査の順（入口が先頭、同じ関数からは番号の昇順）に並べる。`(関数, 呼び出し元)`。
fn closure(p: &Program) -> Vec<(FuncId, Option<FuncId>)> {
    let mut seen = vec![false; p.funcs.len()];
    let mut order = vec![(p.entry, None)];
    seen[p.entry] = true;
    let mut i = 0;
    while i < order.len() {
        let f = order[i].0;
        i += 1;
        let mut callees: Vec<FuncId> = vec![];
        for b in &p.funcs[f].blocks {
            if let Term::Call {
                func: Callee::Func(g),
                ..
            } = &b.term
            {
                callees.push(*g);
            }
        }
        callees.sort_unstable();
        for g in callees {
            if g < seen.len() && !seen[g] {
                seen[g] = true;
                order.push((g, Some(f)));
            }
        }
    }
    order
}

fn term_line(p: &Program, t: &Term) -> Option<u32> {
    match t {
        Term::Call { stop, .. } | Term::CheckedOp { stop, .. } | Term::Assert { stop, .. } => {
            p.stop_sites.get(*stop).map(|s| s.line)
        }
        _ => None,
    }
}

/// 生成前の走査。段 1 の外のものを、位置と呼び出し元の関数つきで集める。
fn scan(p: &Program, order: &[(FuncId, Option<FuncId>)]) -> Vec<String> {
    let mut out = vec![];
    let plain = |pl: &Place| pl.proj.is_empty();
    for &(fi, parent) in order {
        let f = &p.funcs[fi];
        let who = match parent {
            Some(c) => format!("関数 `{}`（`{}` から呼ばれる）", f.name, p.funcs[c].name),
            None => format!("関数 `{}`（入口）", f.name),
        };
        let mut bad = |at: String, what: String| {
            out.push(format!(
                "{who} {at}: {what} は段 1 の対象外（出力先 wasm。JS へは切り替えない）"
            ));
        };
        if let Err(e) = val_ty(&f.ret) {
            bad("戻り値".into(), e);
        }
        for (i, l) in f.locals.iter().enumerate() {
            if let Err(e) = val_ty(&l.ty) {
                bad(format!("局所 _{i} `{}`", l.name), e);
            }
        }
        let opnd = |o: &Operand| -> Option<String> {
            match o {
                Operand::Copy(pl) | Operand::Move(pl) => {
                    (!plain(pl)).then(|| format!("場所の射影 {pl}"))
                }
                Operand::Const(Const::Str(_)) => Some("文字列定数".into()),
                Operand::Const(Const::Fn(_)) => Some("関数値".into()),
                Operand::Const(_) => None,
            }
        };
        for (bi, b) in f.blocks.iter().enumerate() {
            let line = b.term_line(p);
            let at = |s: &str| match line {
                Some(l) => format!("基本ブロック b{bi}{s}（行 {l}）"),
                None => format!("基本ブロック b{bi}{s}"),
            };
            for (si, s) in b.stmts.iter().enumerate() {
                let here = at(&format!(" 文 {si}"));
                match s {
                    Stmt::Drop(pl) => {
                        if !plain(pl) {
                            bad(here, format!("場所の射影 {pl} の破棄"));
                        }
                    }
                    Stmt::Assign(pl, rv) => {
                        if !plain(pl) {
                            bad(here.clone(), format!("場所の射影 {pl} への代入"));
                        }
                        let ops: Vec<&Operand> = match rv {
                            Rvalue::Use(a) | Rvalue::Unary(_, a) => vec![a],
                            Rvalue::Binary(_, a, c) => vec![a, c],
                            Rvalue::Aggregate(..) => {
                                bad(here, "集成値（組・構造体・列挙型）".into());
                                continue;
                            }
                            Rvalue::Ref(_) | Rvalue::RefMut(_) => {
                                bad(here, "借用".into());
                                continue;
                            }
                            Rvalue::Clone(..) => {
                                bad(here, "clone".into());
                                continue;
                            }
                            Rvalue::Discriminant(_) => {
                                bad(here, "列挙型の腕の番号".into());
                                continue;
                            }
                            Rvalue::MakeClosure(..) => {
                                bad(here, "クロージャ".into());
                                continue;
                            }
                            Rvalue::GlobalRef(_) => {
                                bad(here, "大域への参照".into());
                                continue;
                            }
                        };
                        for o in ops {
                            if let Some(w) = opnd(o) {
                                bad(here.clone(), w);
                            }
                        }
                        if let Rvalue::Binary(op, a, _) = rv {
                            let t = op_ty(f, a);
                            let ok = match (op, &t) {
                                (
                                    BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div,
                                    Some(Ty::Float),
                                ) => true,
                                (BinOp::Rem, Some(Ty::Float)) => {
                                    bad(here.clone(), "Float の剰余（Wasm に命令がない）".into());
                                    true
                                }
                                (BinOp::BitAnd | BinOp::BitOr | BinOp::BitXor, Some(Ty::Int)) => {
                                    true
                                }
                                (
                                    BinOp::Eq
                                    | BinOp::Ne
                                    | BinOp::Lt
                                    | BinOp::Le
                                    | BinOp::Gt
                                    | BinOp::Ge,
                                    Some(Ty::Int | Ty::Float | Ty::Unit),
                                ) => true,
                                (BinOp::Eq | BinOp::Ne, Some(Ty::Bool)) => true,
                                _ => false,
                            };
                            if !ok {
                                bad(here, format!("{op:?} の {t:?} への適用"));
                            }
                        }
                    }
                }
            }
            let here = at(" 終端");
            match &b.term {
                Term::Call {
                    func, args, dest, ..
                } => {
                    match func {
                        Callee::Func(_) => {}
                        Callee::Indirect(_) => bad(here.clone(), "関数値の間接呼び出し".into()),
                        Callee::Builtin(bi) => bad(here.clone(), format!("組み込み {bi:?}")),
                    }
                    if !plain(dest) {
                        bad(here.clone(), "射影つきの戻り先".into());
                    }
                    for a in args {
                        if let Some(w) = opnd(a) {
                            bad(here.clone(), w);
                        }
                    }
                }
                Term::CheckedOp { a, b: c, dest, .. } => {
                    for o in [a, c] {
                        if let Some(w) = opnd(o) {
                            bad(here.clone(), w);
                        }
                    }
                    if !plain(dest) {
                        bad(here, "射影つきの戻り先".into());
                    }
                }
                Term::Branch(o, ..) | Term::Switch(o, ..) | Term::Assert { cond: o, .. } => {
                    if let Some(w) = opnd(o) {
                        bad(here, w);
                    }
                }
                Term::Goto(_) | Term::Return | Term::Resume | Term::Unreachable => {}
            }
        }
    }
    out
}

impl Block {
    fn term_line(&self, p: &Program) -> Option<u32> {
        term_line(p, &self.term)
    }
}

fn op_ty(f: &Func, o: &Operand) -> Option<Ty> {
    match o {
        Operand::Copy(pl) | Operand::Move(pl) => f.locals.get(pl.base).map(|l| l.ty.clone()),
        Operand::Const(Const::Int(_)) => Some(Ty::Int),
        Operand::Const(Const::Float(_)) => Some(Ty::Float),
        Operand::Const(Const::Bool(_)) => Some(Ty::Bool),
        Operand::Const(Const::Unit) => Some(Ty::Unit),
        Operand::Const(_) => None,
    }
}

/// 関数の型（引数の並び、結果）。`Unit` は含めない。
type Sig = (Vec<u8>, Vec<u8>);

struct FnGen<'a> {
    p: &'a Program,
    f: &'a Func,
    /// SIR の局所 → Wasm の局所の番号（`Unit` は `None`）。
    map: Vec<Option<u32>>,
    t0: u32,
    t1: u32,
    t2: u32,
    pc: u32,
    /// 入口の関数番号 → Wasm の関数番号。
    index: &'a BTreeMap<FuncId, u32>,
    code: Vec<u8>,
    /// 今いる基本ブロックから外側の `loop` までの `br` の深さ。
    depth: u32,
}

impl FnGen<'_> {
    fn op(&mut self, o: &Operand) {
        match o {
            Operand::Copy(pl) | Operand::Move(pl) => {
                if let Some(i) = self.map[pl.base] {
                    self.code.push(0x20);
                    uleb(&mut self.code, i as u64);
                }
            }
            Operand::Const(Const::Int(n)) => {
                self.code.push(0x42);
                sleb(&mut self.code, *n);
            }
            Operand::Const(Const::Float(x)) => {
                self.code.push(0x44);
                self.code.extend_from_slice(&x.to_bits().to_le_bytes());
            }
            Operand::Const(Const::Bool(b)) => {
                self.code.push(0x41);
                sleb(&mut self.code, *b as i64);
            }
            _ => {}
        }
    }

    fn set_local(&mut self, i: u32) {
        self.code.push(0x21);
        uleb(&mut self.code, i as u64);
    }

    fn get_local(&mut self, i: u32) {
        self.code.push(0x20);
        uleb(&mut self.code, i as u64);
    }

    fn i64c(&mut self, n: i64) {
        self.code.push(0x42);
        sleb(&mut self.code, n);
    }

    fn store(&mut self, pl: &Place) {
        if let Some(i) = self.map[pl.base] {
            self.set_local(i);
        }
    }

    /// 次の基本ブロックへ進む（`extra` は途中にある `if` などの入れ子の数）。
    fn jump(&mut self, to: BlockId, extra: u32) {
        self.code.push(0x41);
        sleb(&mut self.code, to as i64);
        self.set_local(self.pc);
        self.code.push(0x0C);
        uleb(&mut self.code, (self.depth + extra) as u64);
    }

    /// 停止を記録して `cleanup` へ進む。
    fn stop_to(&mut self, stop: StopId, cleanup: BlockId, extra: u32) {
        self.code.push(0x41);
        sleb(&mut self.code, stop as i64 + 1);
        self.code.push(0x24);
        uleb(&mut self.code, 0);
        self.jump(cleanup, extra);
    }

    fn rvalue(&mut self, rv: &Rvalue) {
        match rv {
            Rvalue::Use(a) => self.op(a),
            Rvalue::Unary(op, a) => {
                self.op(a);
                match op {
                    UnOp::Not => self.code.push(0x45),
                    UnOp::NegFloat => self.code.push(0x9A),
                    UnOp::BitNot => {
                        self.i64c(-1);
                        self.code.push(0x85);
                    }
                }
            }
            Rvalue::Binary(op, a, b) => {
                let t = op_ty(self.f, a);
                if t == Some(Ty::Unit) {
                    let eq = matches!(op, BinOp::Eq | BinOp::Le | BinOp::Ge);
                    self.code.push(0x41);
                    sleb(&mut self.code, eq as i64);
                    return;
                }
                self.op(a);
                self.op(b);
                let byte = match (t, op) {
                    (Some(Ty::Int), BinOp::BitAnd) => 0x83,
                    (Some(Ty::Int), BinOp::BitOr) => 0x84,
                    (Some(Ty::Int), BinOp::BitXor) => 0x85,
                    (Some(Ty::Int), BinOp::Eq) => 0x51,
                    (Some(Ty::Int), BinOp::Ne) => 0x52,
                    (Some(Ty::Int), BinOp::Lt) => 0x53,
                    (Some(Ty::Int), BinOp::Gt) => 0x55,
                    (Some(Ty::Int), BinOp::Le) => 0x57,
                    (Some(Ty::Int), BinOp::Ge) => 0x59,
                    (Some(Ty::Float), BinOp::Eq) => 0x61,
                    (Some(Ty::Float), BinOp::Ne) => 0x62,
                    (Some(Ty::Float), BinOp::Lt) => 0x63,
                    (Some(Ty::Float), BinOp::Gt) => 0x64,
                    (Some(Ty::Float), BinOp::Le) => 0x65,
                    (Some(Ty::Float), BinOp::Ge) => 0x66,
                    (Some(Ty::Float), BinOp::Add) => 0xA0,
                    (Some(Ty::Float), BinOp::Sub) => 0xA1,
                    (Some(Ty::Float), BinOp::Mul) => 0xA2,
                    (Some(Ty::Float), BinOp::Div) => 0xA3,
                    (Some(Ty::Bool), BinOp::Eq) => 0x46,
                    (Some(Ty::Bool), BinOp::Ne) => 0x47,
                    _ => unreachable!("走査で拒否済み"),
                };
                self.code.push(byte);
            }
            _ => unreachable!("走査で拒否済み"),
        }
    }

    fn zero(&mut self) {
        match val_ty(&self.f.ret) {
            Ok(Some(I64)) => self.i64c(0),
            Ok(Some(F64)) => {
                self.code.push(0x44);
                self.code.extend_from_slice(&0f64.to_bits().to_le_bytes());
            }
            Ok(Some(_)) => {
                self.code.push(0x41);
                self.code.push(0);
            }
            _ => {}
        }
    }

    fn checked(&mut self, t: &Term) {
        let Term::CheckedOp {
            op,
            a,
            b,
            dest,
            next,
            stop,
            cleanup,
        } = t
        else {
            unreachable!("CheckedOp だけ")
        };
        let (op, next, stop, cleanup) = (*op, *next, *stop, *cleanup);
        let (t0, t1, t2) = (self.t0, self.t1, self.t2);
        self.op(a);
        self.set_local(t0);
        self.op(b);
        self.set_local(t1);
        let bin = |g: &mut Self, byte: u8, x: u32, y: u32| {
            g.get_local(x);
            g.get_local(y);
            g.code.push(byte);
        };
        // 失敗の条件（i32）を積む。
        match op {
            ArithOp::Add | ArithOp::Sub | ArithOp::Mul => {
                bin(self, [0x7C, 0x7D, 0x7E][op as usize % 3], t0, t1);
                self.set_local(t2);
            }
            _ => {}
        }
        match op {
            ArithOp::Add => {
                // ((a ^ r) & (b ^ r)) < 0
                bin(self, 0x85, t0, t2);
                bin(self, 0x85, t1, t2);
                self.code.push(0x83);
                self.i64c(0);
                self.code.push(0x53);
            }
            ArithOp::Sub => {
                // ((a ^ b) & (a ^ r)) < 0
                bin(self, 0x85, t0, t1);
                bin(self, 0x85, t0, t2);
                self.code.push(0x83);
                self.i64c(0);
                self.code.push(0x53);
            }
            ArithOp::Mul => {
                // a == -1 ? b == MIN : (a != 0 && r / a != b)
                self.get_local(t0);
                self.i64c(-1);
                self.code.push(0x51);
                self.code.extend_from_slice(&[0x04, I32]);
                self.get_local(t1);
                self.i64c(i64::MIN);
                self.code.push(0x51);
                self.code.push(0x05);
                self.get_local(t0);
                self.i64c(0);
                self.code.push(0x52);
                self.code.extend_from_slice(&[0x04, I32]);
                bin(self, 0x7F, t2, t0);
                self.get_local(t1);
                self.code.push(0x52);
                self.code.push(0x05);
                self.code.extend_from_slice(&[0x41, 0]);
                self.code.push(0x0B);
                self.code.push(0x0B);
            }
            ArithOp::Div | ArithOp::Rem => {
                // b == 0 || (a == MIN && b == -1)
                self.get_local(t1);
                self.code.push(0x50);
                self.get_local(t0);
                self.i64c(i64::MIN);
                self.code.push(0x51);
                self.get_local(t1);
                self.i64c(-1);
                self.code.push(0x51);
                self.code.push(0x71);
                self.code.push(0x72);
            }
            ArithOp::Shl | ArithOp::Shr => {
                // b >u 63
                self.get_local(t1);
                self.i64c(63);
                self.code.push(0x56);
            }
        }
        self.code.extend_from_slice(&[0x04, 0x40]);
        self.stop_to(stop, cleanup, 1);
        self.code.push(0x05);
        match op {
            ArithOp::Div => bin(self, 0x7F, t0, t1),
            ArithOp::Rem => bin(self, 0x81, t0, t1),
            ArithOp::Shl => bin(self, 0x86, t0, t1),
            ArithOp::Shr => bin(self, 0x88, t0, t1),
            _ => self.get_local(t2),
        }
        self.store(dest);
        self.jump(next, 1);
        self.code.push(0x0B);
        self.code.push(0x00);
    }

    fn term(&mut self, t: &Term) {
        match t {
            Term::Goto(b) => self.jump(*b, 0),
            Term::Branch(c, a, b) => {
                self.op(c);
                self.code.extend_from_slice(&[0x04, 0x40]);
                self.jump(*a, 1);
                self.code.push(0x05);
                self.jump(*b, 1);
                self.code.push(0x0B);
                self.code.push(0x00);
            }
            Term::Switch(c, arms, d) => {
                for (k, to) in arms {
                    self.op(c);
                    self.i64c(*k);
                    self.code.push(0x51);
                    self.code.extend_from_slice(&[0x04, 0x40]);
                    self.jump(*to, 1);
                    self.code.push(0x0B);
                }
                self.jump(*d, 0);
            }
            Term::Call {
                func,
                args,
                dest,
                next,
                cleanup,
                ..
            } => {
                let Callee::Func(g) = func else {
                    unreachable!("走査で拒否済み")
                };
                for a in args {
                    self.op(a);
                }
                self.code.push(0x10);
                uleb(&mut self.code, self.index[g] as u64);
                self.store(dest);
                self.code.extend_from_slice(&[0x23, 0, 0x04, 0x40]);
                self.jump(*cleanup, 1);
                self.code.push(0x0B);
                self.jump(*next, 0);
            }
            Term::CheckedOp { .. } => self.checked(t),
            Term::Assert {
                cond,
                stop,
                next,
                cleanup,
            } => {
                self.op(cond);
                self.code.extend_from_slice(&[0x04, 0x40]);
                self.jump(*next, 1);
                self.code.push(0x05);
                self.stop_to(*stop, *cleanup, 1);
                self.code.push(0x0B);
                self.code.push(0x00);
            }
            Term::Return => {
                if let Some(i) = self.map[0] {
                    self.get_local(i);
                }
                self.code.push(0x0F);
            }
            Term::Resume => {
                self.zero();
                self.code.push(0x0F);
            }
            Term::Unreachable => self.code.push(0x00),
        }
        // どの終端も制御を外へ出す。fall-through しないことを型の上でも保つ。
        if !matches!(t, Term::Unreachable | Term::Return | Term::Resume) {
            self.code.push(0x00);
        }
    }
}

fn sig_of(f: &Func) -> Sig {
    let params = f
        .params
        .iter()
        .filter_map(|&l| val_ty(&f.locals[l].ty).ok().flatten())
        .collect();
    let results = val_ty(&f.ret).ok().flatten().into_iter().collect();
    (params, results)
}

fn gen_func(p: &Program, fid: FuncId, index: &BTreeMap<FuncId, u32>) -> Vec<u8> {
    let f = &p.funcs[fid];
    let mut map = vec![None; f.locals.len()];
    let mut next = 0u32;
    let mut decl: Vec<u8> = vec![];
    for &l in &f.params {
        if val_ty(&f.locals[l].ty).ok().flatten().is_some() {
            map[l] = Some(next);
            next += 1;
        }
    }
    for (i, l) in f.locals.iter().enumerate() {
        if map[i].is_none() && !f.params.contains(&i) {
            if let Some(t) = val_ty(&l.ty).ok().flatten() {
                map[i] = Some(next);
                next += 1;
                decl.push(t);
            }
        }
    }
    let t0 = next;
    let (t1, t2, pc) = (next + 1, next + 2, next + 3);
    decl.extend([I64, I64, I64, I32]);
    let mut g = FnGen {
        p,
        f,
        map,
        t0,
        t1,
        t2,
        pc,
        index,
        code: vec![],
        depth: 0,
    };
    let _ = g.p;
    let n = f.blocks.len();
    // loop { block×n { br_table } 本体… }
    g.code.extend_from_slice(&[0x03, 0x40]);
    for _ in 0..n {
        g.code.extend_from_slice(&[0x02, 0x40]);
    }
    g.get_local(pc);
    g.code.push(0x0E);
    uleb(&mut g.code, (n - 1) as u64);
    for i in 0..n - 1 {
        uleb(&mut g.code, i as u64);
    }
    uleb(&mut g.code, (n - 1) as u64);
    for (k, b) in f.blocks.iter().enumerate() {
        g.code.push(0x0B);
        g.depth = (n - 1 - k) as u32;
        for s in &b.stmts {
            if let Stmt::Assign(pl, rv) = s {
                g.rvalue(rv);
                g.store(pl);
            }
        }
        g.term(&b.term);
    }
    g.code.push(0x0B);
    g.code.push(0x00);
    g.code.push(0x0B);
    // 局所の宣言は型ごとの連長に圧縮する。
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
    body.extend(g.code);
    body
}

/// SIR から Wasm バイナリを作る。段 1 の対応集合の外は、バイトを返す前に `Unsupported` で拒否する。
/// 出力は入力だけで決まる（同じ SIR なら同じバイト列）。
pub fn generate(p: &Program) -> Result<Vec<u8>, WasmBuildError> {
    if p.entry >= p.funcs.len() {
        return Err(WasmBuildError::Internal("入口の関数がない".into()));
    }
    let order = closure(p);
    let diags = scan(p, &order);
    if !diags.is_empty() {
        return Err(WasmBuildError::Unsupported(diags));
    }
    for &(f, _) in &order {
        let func = &p.funcs[f];
        if func.blocks.is_empty() || func.locals.is_empty() {
            return Err(WasmBuildError::Internal(format!("関数 {} が空", func.name)));
        }
    }
    let index: BTreeMap<FuncId, u32> = order
        .iter()
        .enumerate()
        .map(|(i, &(f, _))| (f, i as u32))
        .collect();
    let mut sigs: Vec<Sig> = vec![];
    let sig_ix = |s: Sig, sigs: &mut Vec<Sig>| -> u32 {
        match sigs.iter().position(|x| *x == s) {
            Some(i) => i as u32,
            None => {
                sigs.push(s);
                (sigs.len() - 1) as u32
            }
        }
    };
    let mut fn_sigs = vec![];
    for &(f, _) in &order {
        fn_sigs.push(sig_ix(sig_of(&p.funcs[f]), &mut sigs));
    }
    // 入口の包み: `stop` を 0 に戻してから入口を呼ぶ（型は入口と同じ）。
    fn_sigs.push(fn_sigs[0]);
    let mut out = b"\0asm\x01\0\0\0".to_vec();
    let mut b = vec![];
    uleb(&mut b, sigs.len() as u64);
    for (ps, rs) in &sigs {
        b.push(0x60);
        uleb(&mut b, ps.len() as u64);
        b.extend(ps);
        uleb(&mut b, rs.len() as u64);
        b.extend(rs);
    }
    section(&mut out, 1, &b);
    let mut b = vec![];
    uleb(&mut b, fn_sigs.len() as u64);
    for s in &fn_sigs {
        uleb(&mut b, *s as u64);
    }
    section(&mut out, 3, &b);
    // 大域 `stop`: 変更可能な i32、初期値 0。
    section(&mut out, 6, &[1, I32, 1, 0x41, 0, 0x0B]);
    let wrapper = order.len() as u32;
    let mut b = vec![];
    uleb(&mut b, 2);
    name(&mut b, "entry");
    b.push(0);
    uleb(&mut b, wrapper as u64);
    name(&mut b, "stop");
    b.push(3);
    uleb(&mut b, 0);
    section(&mut out, 7, &b);
    let mut bodies: Vec<Vec<u8>> = order.iter().map(|&(f, _)| gen_func(p, f, &index)).collect();
    let nparams = sigs[fn_sigs[0] as usize].0.len();
    let mut w = vec![0, 0x41, 0, 0x24, 0];
    for i in 0..nparams {
        w.push(0x20);
        uleb(&mut w, i as u64);
    }
    w.push(0x10);
    uleb(&mut w, 0);
    w.push(0x0B);
    bodies.push(w);
    let mut b = vec![];
    uleb(&mut b, bodies.len() as u64);
    for body in &bodies {
        uleb(&mut b, body.len() as u64);
        b.extend(body);
    }
    section(&mut out, 10, &b);
    Ok(out)
}
