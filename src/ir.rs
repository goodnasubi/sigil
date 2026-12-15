//! SIR（Sigil の中間表現。ADR 0015 の決定 2）。
//!
//! 単相化した関数ごとの制御流れ図。所有権（移動・破棄）、契約の検査、異常停止の経路を、評価器（`ir_eval`）と
//! 後続のネイティブ出力が同じ形で読めるよう、明示的に持つ。
//!
//! 形（ADR 0015 の決定 2 が定めるもの）:
//! - `Program{funcs, types, strings, stop_sites, entry, core_only}`（のちに `globals` を足した。ADR 0025 補足 A-1・A-7）、`Func`、`Block{stmts, term}`、`Ty`、`Stmt`、`Term`。
//! - 停止しうる操作（`CheckedOp`・`Assert`・`Call`）は `cleanup` の基本ブロックを持つ。`cleanup` は、その時点で生きている
//!   値を内側のスコープから外側へ（スコープの中は宣言の逆順に）破棄して `Resume` で呼び出し元の `cleanup` へ戻る。
//!   停止も `?` の早期の return も、同じ破棄の並びを通る（決定 5）。
//!
//! ADR が形を定めていない部分（`Place`・`Rvalue`・`Operand`・`Callee`・`Const`）はこの版で決めたもの:
//! - `Operand::Move` は「読んで元を空にする」（移動元は呼び出しの前に空になるので、呼ばれた側が停止しても二重に破棄しない）。
//! - 空の場所の `Drop` は何もしない。破棄の旗は実行時の「空」の印で持ち、`cleanup` は登録された局所すべてを破棄する。
//! - 型ごとの破棄は評価器が値の形から行う（`Ref`・`MutRef` は何も破棄しない）。

use crate::exec::{Clause, StopKind};
use std::fmt;

pub type LocalId = usize;
pub type BlockId = usize;
pub type FuncId = usize;
pub type TypeId = usize;
pub type StrId = usize;
pub type StopId = usize;
pub type GlobalId = usize;

/// 標準の列挙型の腕の番号（宣言の順）。評価器と lowering が同じ番号を使う。
pub const OPTION_SOME: usize = 0;
pub const OPTION_NONE: usize = 1;
pub const RESULT_OK: usize = 0;
pub const RESULT_ERR: usize = 1;
pub const IO_NOT_FOUND: usize = crate::shared_path::IO_NOT_FOUND;
pub const IO_PERMISSION_DENIED: usize = crate::shared_path::IO_PERMISSION_DENIED;
pub const IO_OTHER: usize = crate::shared_path::IO_OTHER;

#[derive(Debug, Clone)]
pub struct Program {
    pub funcs: Vec<Func>,
    pub types: Vec<TypeDef>,
    pub strings: Vec<String>,
    pub stop_sites: Vec<StopSite>,
    /// 大域（`global`・`global mut`）の定義。`GlobalId` はこの表の添字。
    pub globals: Vec<Global>,
    pub entry: FuncId,
    /// OS 層（`console`・`fs`・`Path`）を使わない（`bare` の対象にできる）。
    pub core_only: bool,
    /// 入口の関数が戻ったあとの値の表示で停止したときの行（入口の関数の宣言の行）。
    pub exit_line: u32,
}

/// 大域の定義（ADR 0025 補足 A-1）。型は `Copyable`（`Int`・`Bool`・`Addr`、およびそれだけからなる
/// 構造体・組）に限り、初期値は定数なので、起動時の初期化関数も初期化順序も要らない。
#[derive(Debug, Clone, PartialEq)]
pub struct Global {
    pub name: String,
    pub ty: Ty,
    /// `global mut` なら true。
    pub mutable: bool,
    pub init: GlobalInit,
}

/// 大域の定数初期値。`ty` の形に一致していなければならない（`verify` が検査する）。
#[derive(Debug, Clone, PartialEq)]
pub enum GlobalInit {
    Int(i64),
    Bool(bool),
    /// `raw.addr_null()`（`Addr` 型の大域の初期値は空番地のみ）。
    AddrNull,
    /// 組の各要素（`Ty::Tuple` の大域）。
    Tuple(Vec<GlobalInit>),
    /// 構造体のフィールドを宣言の順に（`Ty::Adt` の構造体の大域）。
    Struct(Vec<GlobalInit>),
}

impl Program {
    /// `std.ui` の型・操作を含むか（Issue #889 の契約変更）。含むなら、最初の出所を説明する文字列を返す。
    /// 段 3 より前はどの実行系（評価器・ネイティブ・JS 出力）も `std.ui` を実行できないので、各入口がこれで拒否する。
    pub fn ui_use(&self) -> Option<String> {
        fn has_ui(t: &Ty) -> bool {
            match t {
                Ty::Ui(..) => true,
                Ty::List(i) | Ty::Ref(i) | Ty::MutRef(i) | Ty::Shared(i) | Ty::Cell(i) => has_ui(i),
                Ty::Tuple(ts) => ts.iter().any(has_ui),
                Ty::FnRef(ps, r) => ps.iter().any(has_ui) || has_ui(r),
                _ => false,
            }
        }
        for g in &self.globals {
            if has_ui(&g.ty) {
                return Some(format!("大域 {} が `std.ui` の値を持つ", g.name));
            }
        }
        for t in &self.types {
            let tys: Vec<&Ty> = match &t.kind {
                TypeKind::Struct { fields } => fields.iter().map(|(_, t)| t).collect(),
                TypeKind::Enum { variants } => variants.iter().flat_map(|v| &v.fields).collect(),
            };
            if tys.into_iter().any(has_ui) {
                return Some(format!("型 {} が `std.ui` の値を持つ", t.name));
            }
        }
        for f in &self.funcs {
            if has_ui(&f.ret) || f.locals.iter().any(|l| has_ui(&l.ty)) {
                return Some(format!("関数 {} が `std.ui` の値を扱う", f.name));
            }
            for b in &f.blocks {
                if let Term::Call {
                    func: Callee::Builtin(bi),
                    ..
                } = &b.term
                {
                    if bi.is_ui() {
                        return Some(format!("関数 {} が `std.ui` の操作を呼ぶ", f.name));
                    }
                }
            }
        }
        None
    }
}

impl Program {
    /// `std.web.client` の操作（`client.fetch`・`client.fetch_auth`・`client.mount`）を呼ぶか（Issue #901 の契約変更）。
    /// 呼ぶなら、最初の出所を説明する文字列を返す。段 2 の実装 PR までどの実行系も実行できないので、各入口がこれで拒否する。
    pub fn client_use(&self) -> Option<String> {
        for f in &self.funcs {
            for b in &f.blocks {
                if let Term::Call {
                    func: Callee::Builtin(bi),
                    ..
                } = &b.term
                {
                    if bi.is_client() {
                        return Some(format!("関数 {} が `std.web.client` の操作を呼ぶ", f.name));
                    }
                }
            }
        }
        None
    }
}

/// `Program::append` が、追記した側の番号を前のプログラムの番号の続きへ付け替えた量（再開できる実行。ADR 0097 決定 7）。
#[derive(Debug, Clone)]
pub struct Appended {
    /// 追記した側の入口の関数の、結合後の番号。
    pub entry: FuncId,
    /// 追記した側の大域の番号 -> 結合後の番号（同じ名前・型・初期値の大域は前の番号へ寄せる）。
    pub globals: Vec<GlobalId>,
}

/// 型の形を、型の番号でなく名前で表す（別々に作ったプログラムの間で型を比べるため）。
pub fn ty_shape(t: &Ty, types: &[TypeDef]) -> String {
    match t {
        Ty::Adt(i) => match types.get(*i) {
            Some(d) => format!("Adt({})", d.name),
            None => format!("Adt(#{i})"),
        },
        Ty::List(x) => format!("List({})", ty_shape(x, types)),
        Ty::Ref(x) => format!("Ref({})", ty_shape(x, types)),
        Ty::MutRef(x) => format!("MutRef({})", ty_shape(x, types)),
        Ty::Shared(x) => format!("Shared({})", ty_shape(x, types)),
        Ty::Cell(x) => format!("Cell({})", ty_shape(x, types)),
        Ty::Tuple(xs) => format!(
            "Tuple({})",
            xs.iter()
                .map(|x| ty_shape(x, types))
                .collect::<Vec<_>>()
                .join(",")
        ),
        Ty::FnRef(ps, r) => format!(
            "Fn({})->{}",
            ps.iter()
                .map(|x| ty_shape(x, types))
                .collect::<Vec<_>>()
                .join(","),
            ty_shape(r, types)
        ),
        Ty::Ui(k, xs) => format!(
            "Ui({k:?},{})",
            xs.iter()
                .map(|x| ty_shape(x, types))
                .collect::<Vec<_>>()
                .join(",")
        ),
        t => format!("{t:?}"),
    }
}

/// 型定義の形（名前・種類・欄の形）。別々に作ったプログラムの間で型定義が同じかを比べる。
fn type_shape(t: &TypeDef, types: &[TypeDef]) -> String {
    let body = match &t.kind {
        TypeKind::Struct { fields } => format!(
            "struct {}",
            fields
                .iter()
                .map(|(n, t)| format!("{n}:{}", ty_shape(t, types)))
                .collect::<Vec<_>>()
                .join(",")
        ),
        TypeKind::Enum { variants } => format!(
            "enum {}",
            variants
                .iter()
                .map(|v| format!(
                    "{}{}({})",
                    v.name,
                    if v.indirect { "*" } else { "" },
                    v.fields
                        .iter()
                        .map(|t| ty_shape(t, types))
                        .collect::<Vec<_>>()
                        .join(",")
                ))
                .collect::<Vec<_>>()
                .join("|")
        ),
    };
    format!("{} {} {} {} {body}", t.name, t.secret, t.module, t.opaque)
}

/// 番号の付け替え（`Program::append`）。
/// 型の中の型番号を `types`（追記した側の番号 -> 結合後の番号）で付け替える。
fn map_ty(t: &Ty, types: &[TypeId]) -> Ty {
    let m = |x: &Ty| map_ty(x, types);
    match t {
        Ty::Adt(i) => Ty::Adt(types[*i]),
        Ty::List(x) => Ty::List(Box::new(m(x))),
        Ty::Ref(x) => Ty::Ref(Box::new(m(x))),
        Ty::MutRef(x) => Ty::MutRef(Box::new(m(x))),
        Ty::Shared(x) => Ty::Shared(Box::new(m(x))),
        Ty::Cell(x) => Ty::Cell(Box::new(m(x))),
        Ty::Tuple(xs) => Ty::Tuple(xs.iter().map(m).collect()),
        Ty::FnRef(ps, r) => Ty::FnRef(ps.iter().map(m).collect(), Box::new(m(r))),
        Ty::Ui(k, xs) => Ty::Ui(*k, xs.iter().map(m).collect()),
        t => t.clone(),
    }
}

/// 型定義が持つ欄の型（構造体は欄、列挙は各場合の欄を順に並べたもの）。
fn field_tys(t: &TypeDef) -> Vec<&Ty> {
    match &t.kind {
        TypeKind::Struct { fields } => fields.iter().map(|(_, t)| t).collect(),
        TypeKind::Enum { variants } => variants.iter().flat_map(|v| v.fields.iter()).collect(),
    }
}

type Score = (usize, std::cmp::Reverse<usize>);

/// 追記した側の型 `o` と旧側の型 `old` が、候補の対応（追記した側の型 j の候補 `cand[j]`）のもとで同じ形か。
fn ty_compat(o: &Ty, old: &Ty, cand: &[Vec<TypeId>]) -> bool {
    let all = |xs: &[Ty], ys: &[Ty]| {
        xs.len() == ys.len() && xs.iter().zip(ys).all(|(x, y)| ty_compat(x, y, cand))
    };
    match (o, old) {
        (Ty::Adt(j), Ty::Adt(m)) => cand[*j].contains(m),
        (Ty::List(x), Ty::List(y))
        | (Ty::Ref(x), Ty::Ref(y))
        | (Ty::MutRef(x), Ty::MutRef(y))
        | (Ty::Shared(x), Ty::Shared(y))
        | (Ty::Cell(x), Ty::Cell(y)) => ty_compat(x, y, cand),
        (Ty::Tuple(xs), Ty::Tuple(ys)) => all(xs, ys),
        (Ty::FnRef(ps, r), Ty::FnRef(qs, s)) => all(ps, qs) && ty_compat(r, s, cand),
        (Ty::Ui(k, xs), Ty::Ui(l, ys)) => k == l && all(xs, ys),
        (a, b) => a == b,
    }
}

/// 各型の候補から、欄の型が（ほかの型の候補のもとで）旧型と合わないものを、変化がなくなるまで外す。
/// 外す順に結果が依存しない（候補は減る一方）。
fn prune_candidates(cand: &mut [Vec<TypeId>], other: &[TypeDef], old: &[TypeDef]) {
    loop {
        let mut changed = false;
        for i in 0..cand.len() {
            let fields = field_tys(&other[i]);
            let kept: Vec<TypeId> = cand[i]
                .iter()
                .copied()
                .filter(|&k| {
                    let olds = field_tys(&old[k]);
                    olds.len() == fields.len()
                        && fields.iter().zip(&olds).all(|(o, q)| ty_compat(o, q, cand))
                })
                .collect();
            if kept.len() != cand[i].len() {
                cand[i] = kept;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
}

struct Shift<'a> {
    /// 追記した側の関数の番号 -> 結合後の番号（同じ関数は前の番号へ寄せる）。
    f: &'a [FuncId],
    /// 追記した側の型の番号 -> 結合後の番号（同じ型は前の番号へ寄せる）。
    types: &'a [TypeId],
    /// 追記した側の文字列の番号 -> 結合後の番号（同じ文字列は前の番号へ寄せる）。
    s: &'a [usize],
    /// 追記した側の停止の地点の番号 -> 結合後の番号（同じ地点は前の番号へ寄せる）。
    stop: &'a [usize],
    globals: &'a [GlobalId],
}

impl Shift<'_> {
    fn ty(&self, t: &Ty) -> Ty {
        map_ty(t, self.types)
    }

    fn operand(&self, o: &Operand) -> Operand {
        match o {
            Operand::Const(Const::Str(i)) => Operand::Const(Const::Str(self.s[*i])),
            Operand::Const(Const::Fn(f)) => Operand::Const(Const::Fn(self.f[*f])),
            o => o.clone(),
        }
    }

    fn ops(&self, os: &[Operand]) -> Vec<Operand> {
        os.iter().map(|o| self.operand(o)).collect()
    }

    fn agg(&self, k: &AggKind) -> AggKind {
        match k {
            AggKind::Tuple => AggKind::Tuple,
            AggKind::Struct(t) => AggKind::Struct(self.types[*t]),
            AggKind::Variant(t, v) => AggKind::Variant(self.types[*t], *v),
        }
    }

    fn rvalue(&self, r: &Rvalue) -> Rvalue {
        match r {
            Rvalue::Use(o) => Rvalue::Use(self.operand(o)),
            Rvalue::Unary(op, o) => Rvalue::Unary(*op, self.operand(o)),
            Rvalue::Binary(op, a, b) => Rvalue::Binary(*op, self.operand(a), self.operand(b)),
            Rvalue::Aggregate(k, os) => Rvalue::Aggregate(self.agg(k), self.ops(os)),
            Rvalue::Ref(p) => Rvalue::Ref(p.clone()),
            Rvalue::RefMut(p) => Rvalue::RefMut(p.clone()),
            Rvalue::Clone(o, t) => Rvalue::Clone(self.operand(o), self.ty(t)),
            Rvalue::Discriminant(o) => Rvalue::Discriminant(self.operand(o)),
            Rvalue::MakeClosure(f, os) => Rvalue::MakeClosure(self.f[*f], self.ops(os)),
            Rvalue::GlobalRef(g) => Rvalue::GlobalRef(self.globals[*g]),
        }
    }

    fn term(&self, t: &Term) -> Term {
        match t {
            Term::Goto(b) => Term::Goto(*b),
            Term::Branch(o, a, b) => Term::Branch(self.operand(o), *a, *b),
            Term::Switch(o, arms, d) => Term::Switch(self.operand(o), arms.clone(), *d),
            Term::Call {
                func,
                args,
                dest,
                next,
                cleanup,
                stop,
            } => Term::Call {
                func: match func {
                    Callee::Func(f) => Callee::Func(self.f[*f]),
                    Callee::Indirect(o) => Callee::Indirect(self.operand(o)),
                    Callee::Builtin(b) => Callee::Builtin(*b),
                },
                args: self.ops(args),
                dest: dest.clone(),
                next: *next,
                cleanup: *cleanup,
                stop: self.stop[*stop],
            },
            Term::CheckedOp {
                op,
                a,
                b,
                dest,
                next,
                stop,
                cleanup,
            } => Term::CheckedOp {
                op: *op,
                a: self.operand(a),
                b: self.operand(b),
                dest: dest.clone(),
                next: *next,
                stop: self.stop[*stop],
                cleanup: *cleanup,
            },
            Term::Assert {
                cond,
                stop,
                next,
                cleanup,
            } => Term::Assert {
                cond: self.operand(cond),
                stop: self.stop[*stop],
                next: *next,
                cleanup: *cleanup,
            },
            t => t.clone(),
        }
    }

    fn func(&self, f: &Func) -> Func {
        Func {
            name: f.name.clone(),
            params: f.params.clone(),
            ret: self.ty(&f.ret),
            module: f.module.clone(),
            locals: f
                .locals
                .iter()
                .map(|l| Local {
                    name: l.name.clone(),
                    ty: self.ty(&l.ty),
                })
                .collect(),
            blocks: f
                .blocks
                .iter()
                .map(|b| Block {
                    stmts: b
                        .stmts
                        .iter()
                        .map(|s| match s {
                            Stmt::Assign(p, r) => Stmt::Assign(p.clone(), self.rvalue(r)),
                            Stmt::Drop(p) => Stmt::Drop(p.clone()),
                        })
                        .collect(),
                    term: self.term(&b.term),
                })
                .collect(),
        }
    }
}

impl Program {
    /// 別に作ったプログラムを、このプログラムの末尾へ追記する（再開できる実行。ADR 0097 決定 7）。
    ///
    /// 追記するのは関数・型・文字列・停止の地点で、**このプログラムの既存の番号は変えない**（追記した側の番号だけを
    /// 末尾の続きへ付け替える）。型（名前と欄の形が同じもの）と大域（名前・可変か・型の形・初期値が同じもの）は、
    /// 新しい番号を作らず前の番号へ寄せる（大域の状態を引き継ぎ、型の番号を食い違わせないため）。
    pub fn append(&mut self, other: Program) -> Appended {
        self.append_over(other, None)
    }

    /// `append` のうえで、追記した側の入口の関数を、`reuse` の番号の関数（前の入口。もう実行しない）の場所に置く。
    /// 入口の関数が入力ごとに増えないようにするため。
    pub fn append_over(&mut self, other: Program, reuse: Option<FuncId>) -> Appended {
        let f0 = self.funcs.len();
        // 型: 名前と、各欄の形（型の名前で表す）が同じ型は、新しい番号を作らず前の番号へ寄せる。
        // 大域が持つ型の番号と、追記した側の局所・集約の型の番号を食い違わせないため。
        let old_types = self.types.len();
        // 名前と形（欄の型を名前で表したもの）が同じ旧型を候補にし、欄が参照する型の付け替え後の番号まで
        // 旧型と一致しない型は候補から外す（外した型を欄に持つ外側の型も外れる）。変化がなくなるまで繰り返す。
        // 候補は、名前と形が同じ旧型すべて（同名で形が同じ旧型が複数あっても、後ろの候補を探せるように）。
        let mut cand: Vec<Vec<TypeId>> = other
            .types
            .iter()
            .map(|t| {
                let want = type_shape(t, &other.types);
                (0..old_types)
                    .filter(|&k| type_shape(&self.types[k], &self.types) == want)
                    .collect()
            })
            .collect();
        prune_candidates(&mut cand, &other.types, &self.types);
        // 各型を前から順に確定する。候補ごとに選んだ場合の絞り込みを試し、(1) 前の大域へ寄せられる大域の数が最も多く、
        // (2) 共有できず新しい番号になる型の数が最も少ない候補を選ぶ（どちらも同じなら前の候補）。同形の旧型が複数
        // あっても大域の対応が崩れず、外側の型が共有できなくても共有できる内側の型は前の番号へ寄せる。
        // どの候補も合わなければ新しい番号。
        let empties = |c: &[Vec<TypeId>]| c.iter().filter(|x| x.is_empty()).count();
        let reusable = |c: &[Vec<TypeId>]| {
            other
                .globals
                .iter()
                .filter(|g| {
                    self.globals.iter().any(|x| {
                        x.name == g.name
                            && x.mutable == g.mutable
                            && x.init == g.init
                            && ty_compat(&g.ty, &x.ty, c)
                    })
                })
                .count()
        };
        for i in 0..cand.len() {
            // (前の大域へ寄せられる大域の数, 新しい番号になる型の数の逆順)、その選び方の候補の表。
            let mut best: Option<(Score, Vec<Vec<TypeId>>)> = None;
            for &k in &cand[i] {
                let mut trial = cand.clone();
                trial[i] = vec![k];
                prune_candidates(&mut trial, &other.types, &self.types);
                let score = (reusable(&trial), std::cmp::Reverse(empties(&trial)));
                if !trial[i].is_empty() && best.as_ref().is_none_or(|(m, _)| score > *m) {
                    best = Some((score, trial));
                }
            }
            match best {
                Some((_, trial)) => cand = trial,
                None => {
                    cand[i].clear();
                    prune_candidates(&mut cand, &other.types, &self.types);
                }
            }
        }
        let mut types: Vec<TypeId> = Vec::with_capacity(other.types.len());
        let mut fresh_types: Vec<usize> = vec![];
        for (i, c) in cand.iter().enumerate() {
            match c.first() {
                Some(k) => types.push(*k),
                None => {
                    types.push(old_types + fresh_types.len());
                    fresh_types.push(i);
                }
            }
        }
        // 大域: 同じものは前の番号へ。型は付け替え後の番号で比べる（名前だけで比べると、同名で形の違う型を同じと見なす）。
        let mut globals = Vec::with_capacity(other.globals.len());
        let mut fresh: Vec<Global> = vec![];
        for g in &other.globals {
            let want = map_ty(&g.ty, &types);
            let same = self.globals.iter().position(|x| {
                x.name == g.name && x.mutable == g.mutable && x.init == g.init && x.ty == want
            });
            match same {
                Some(i) => globals.push(i),
                None => {
                    globals.push(self.globals.len() + fresh.len());
                    fresh.push(g.clone());
                }
            }
        }
        // 文字列・停止の地点: 内容が同じものは前の番号へ寄せる（同じ関数を前の番号へ寄せるときに、参照先が一致するため）。
        let mut str_at: std::collections::HashMap<String, usize> = Default::default();
        for (i, x) in self.strings.iter().enumerate() {
            str_at.entry(x.clone()).or_insert(i);
        }
        let smap: Vec<usize> = other
            .strings
            .iter()
            .map(|x| {
                *str_at.entry(x.clone()).or_insert_with(|| {
                    self.strings.push(x.clone());
                    self.strings.len() - 1
                })
            })
            .collect();
        let mut stop_at: std::collections::HashMap<StopSite, usize> = Default::default();
        for (i, x) in self.stop_sites.iter().enumerate() {
            stop_at.entry(x.clone()).or_insert(i);
        }
        let stopmap: Vec<usize> = other
            .stop_sites
            .iter()
            .map(|x| {
                *stop_at.entry(x.clone()).or_insert_with(|| {
                    self.stop_sites.push(x.clone());
                    self.stop_sites.len() - 1
                })
            })
            .collect();
        // 関数: 付け替え後の内容が前の関数と同じものは、新しい番号を作らず前の番号へ寄せる（長いセッションで
        // 標準ライブラリなどの同じ関数が入力ごとに増えないように）。呼び出し先も同じ寄せ方をしたうえで等しい
        // 関数だけが同じになる（互いに呼び合う関数も、同時に等しいと仮定して確かめる）。入口の関数は、
        // `reuse` があればその番号の関数を置き換える（前の入口は、もう実行しない）。
        const NONE: usize = usize::MAX;
        let n = other.funcs.len();
        let reuse = reuse.filter(|&r| r < f0);
        let mut by_name: std::collections::HashMap<&str, Vec<usize>> = Default::default();
        for (k, f) in self.funcs.iter().enumerate() {
            if Some(k) != reuse {
                by_name.entry(f.name.as_str()).or_default().push(k);
            }
        }
        let cands: Vec<Vec<usize>> = other
            .funcs
            .iter()
            .enumerate()
            .map(|(j, f)| {
                if reuse.is_some() && j == other.entry {
                    return vec![];
                }
                by_name
                    .get(f.name.as_str())
                    .map(|ks| {
                        ks.iter()
                            .copied()
                            .filter(|&k| {
                                let o = &self.funcs[k];
                                o.params == f.params
                                    && o.locals.len() == f.locals.len()
                                    && o.blocks.len() == f.blocks.len()
                            })
                            .collect()
                    })
                    .unwrap_or_default()
            })
            .collect();
        let mut pos = vec![0usize; n];
        let mut fmap = vec![NONE; n];
        loop {
            for j in 0..n {
                fmap[j] = match (cands[j].get(pos[j]), reuse) {
                    (Some(&k), _) => k,
                    (None, Some(r)) if j == other.entry => r,
                    _ => NONE,
                };
            }
            let shift = Shift {
                f: &fmap,
                types: &types,
                s: &smap,
                stop: &stopmap,
                globals: &globals,
            };
            let mut changed = false;
            for j in 0..n {
                if let Some(&k) = cands[j].get(pos[j]) {
                    if shift.func(&other.funcs[j]) != self.funcs[k] {
                        pos[j] += 1;
                        changed = true;
                    }
                }
            }
            if !changed {
                break;
            }
        }
        // 寄せられなかった関数に、末尾の続きの番号を付ける。
        let mut next = f0;
        for j in 0..n {
            if cands[j].get(pos[j]).is_none() && fmap[j] == NONE {
                fmap[j] = next;
                next += 1;
            }
        }
        let shift = Shift {
            f: &fmap,
            types: &types,
            s: &smap,
            stop: &stopmap,
            globals: &globals,
        };
        for mut g in fresh {
            g.ty = shift.ty(&g.ty);
            self.globals.push(g);
        }
        for &i in &fresh_types {
            let t = &other.types[i];
            self.types.push(TypeDef {
                name: t.name.clone(),
                kind: match &t.kind {
                    TypeKind::Struct { fields } => TypeKind::Struct {
                        fields: fields
                            .iter()
                            .map(|(n, t)| (n.clone(), shift.ty(t)))
                            .collect(),
                    },
                    TypeKind::Enum { variants } => TypeKind::Enum {
                        variants: variants
                            .iter()
                            .map(|v| VariantDef {
                                name: v.name.clone(),
                                fields: v.fields.iter().map(|t| shift.ty(t)).collect(),
                                indirect: v.indirect,
                            })
                            .collect(),
                    },
                },
                secret: t.secret,
                module: t.module.clone(),
                opaque: t.opaque,
            });
        }
        for (j, f) in other.funcs.iter().enumerate() {
            if cands[j].get(pos[j]).is_some() {
                continue;
            }
            let moved = shift.func(f);
            if fmap[j] < f0 {
                self.funcs[fmap[j]] = moved;
            } else {
                self.funcs.push(moved);
            }
        }
        self.core_only &= other.core_only;
        self.exit_line = other.exit_line;
        self.entry = fmap[other.entry];
        Appended {
            entry: fmap[other.entry],
            globals,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Func {
    /// 報告に出す関数名（クロージャは持ち主の関数、篩型の `check` は型の名前）。
    pub name: String,
    pub params: Vec<LocalId>,
    pub ret: Ty,
    pub locals: Vec<Local>,
    pub blocks: Vec<Block>,
    /// この関数の本体が書かれたモジュールの名前（ADR 0101 決定 5）。クロージャは持ち主の関数のモジュール、
    /// 総称関数の具体化は本体が書かれたモジュール（具体化した先ではない）。名前からは決められない
    /// （結合時の改名は入口モジュールの関数と `impl` のメソッドに及ばない）ため、lowering が宣言から決めて持たせる。
    /// 空は「不明」（手で作った SIR）で、構造体の印の再検査はこの関数を対象にしない。
    pub module: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Local {
    pub name: String,
    pub ty: Ty,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    pub stmts: Vec<Stmt>,
    pub term: Term,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Ty {
    Int,
    Float,
    Bool,
    Unit,
    Str,
    Bytes,
    Addr,
    Path,
    ParseError,
    List(Box<Ty>),
    Tuple(Vec<Ty>),
    Adt(TypeId),
    Ref(Box<Ty>),
    MutRef(Box<Ty>),
    Shared(Box<Ty>),
    Cell(Box<Ty>),
    FnRef(Vec<Ty>, Box<Ty>),
    /// `std.ui` の値（ADR 0040 決定 1・3、Issue #889 の契約変更）。`Node`・`Attr` はイベントの型 `E` を 1 つ持ち、
    /// ほかは型引数を持たない。内部表現は公開せず、評価器・各出力が `UiKind` ごとに決める（段 3 より前は
    /// どの実行系も対応せず、未対応として拒否する）。
    Ui(UiKind, Vec<Ty>),
}

/// `std.ui` の値の種類（`Ty::Ui`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UiKind {
    /// 描画領域の所有権（複製・比較・共有・送信できない所有資源）。
    Root,
    /// 描画の開始後の所有資源。**破棄は DOM の切り離しを伴う（効果 `dom`）**: `Stmt::Drop` が空でない
    /// `Ui(Mount)` の場所に当たる地点は、登録解除→DOM の切り離し→現行木と捕捉値・program・model の破棄→
    /// `Root` の権利解放を行う暗黙の cleanup で、`unmount` の本体と同じ（ADR 0040 決定 3）。
    /// 暗黙の破棄の `dom` は検査器が呼び出し側へ伝播させる（`check::ownership`）。SIR 自体は関数ごとの効果を持たない。
    Mount,
    /// 所有された宣言の木のノード（`E` を 1 つ持つ）。
    Node,
    /// 所有された宣言の属性（`E` を 1 つ持つ）。
    Attr,
    /// 検査済みの不透明な URL 文字列。
    Url,
}

#[derive(Debug, Clone)]
pub struct TypeDef {
    pub name: String,
    pub kind: TypeKind,
    /// 埋め込みモジュール `std.crypto` が定義した `Secret` そのものか
    /// （ADR 0024、PR 6-1b）。lower が型を作るときに、どの宣言から来たかで
    /// 一度だけ決める同一性の印。秘密の扱い（記述子の種類 17・破棄前の
    /// ゼロ化・表示の秘匿）は生成系がこの印だけを見て決める。名前で
    /// 決めると、利用者が同名の `struct Secret` を定義したときに誤って
    /// 秘密扱いになる（先頭フィールドを `Bytes` とみなして壊れる）。
    pub secret: bool,
    /// この型（構造体）を定義したモジュールの名前（ADR 0101 決定 5）。構造体以外・手で作った SIR は空。
    pub module: String,
    /// `pub opaque struct` の印（ADR 0101 決定 1・5）。印のある構造体の欄の読み取り・代入・構築は、
    /// `module` で書かれた関数の中だけに現れる（`verify::verify_sealed` が再検査する）。
    pub opaque: bool,
}

#[derive(Debug, Clone)]
pub enum TypeKind {
    Struct { fields: Vec<(String, Ty)> },
    Enum { variants: Vec<VariantDef> },
}

#[derive(Debug, Clone)]
pub struct VariantDef {
    pub name: String,
    pub fields: Vec<Ty>,
    /// 値が自分自身を含む腕（箱に入れる）。
    pub indirect: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct StopSite {
    pub kind: StopKind,
    pub func: String,
    pub line: u32,
    /// 契約の式の評価中の停止なら、その契約を持つ関数と節。
    pub during: Option<(String, Clause)>,
    pub detail: String,
}

impl StopSite {
    /// 報告の文字列（`report::stop_message`）。
    pub fn message(&self) -> String {
        crate::report::stop_message(
            self.kind,
            &self.func,
            self.line,
            self.during.as_ref().map(|(f, c)| (f.as_str(), *c)),
            &self.detail,
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Place {
    pub base: LocalId,
    pub proj: Vec<Proj>,
}

impl Place {
    pub fn local(base: LocalId) -> Place {
        Place { base, proj: vec![] }
    }

    pub fn field(&self, i: usize) -> Place {
        let mut p = self.clone();
        p.proj.push(Proj::Field(i));
        p
    }

    pub fn downcast(&self, v: usize) -> Place {
        let mut p = self.clone();
        p.proj.push(Proj::Downcast(v));
        p
    }

    pub fn deref(&self) -> Place {
        let mut p = self.clone();
        p.proj.push(Proj::Deref);
        p
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Proj {
    /// 構造体・組・列挙型の腕の値・一覧の要素の位置。
    Field(usize),
    /// 列挙型の値を、その腕の中身として見る（腕の番号）。
    Downcast(usize),
    /// 参照の指す先。
    Deref,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Const {
    Unit,
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(StrId),
    /// 環境を持たない関数の値。
    Fn(FuncId),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Operand {
    /// 複製（`Copyable` な値）または参照の写し。
    Copy(Place),
    /// 読んで、元を空にする。
    Move(Place),
    Const(Const),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArithOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Shl,
    Shr,
}

/// 停止しない 2 項演算（比較は構造的。`Add` は `Float` か `String`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    BitAnd,
    BitOr,
    BitXor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnOp {
    Not,
    NegFloat,
    BitNot,
}

#[derive(Debug, Clone, PartialEq)]
pub enum AggKind {
    Tuple,
    Struct(TypeId),
    Variant(TypeId, usize),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Rvalue {
    Use(Operand),
    Unary(UnOp, Operand),
    Binary(BinOp, Operand, Operand),
    Aggregate(AggKind, Vec<Operand>),
    /// 共有借用（元の場所の読み取り専用の見え方）。
    Ref(Place),
    /// 排他借用。
    RefMut(Place),
    /// 具体的な型での `clone`。
    Clone(Operand, Ty),
    /// 列挙型の値の腕の番号（`Switch` に渡す）。
    Discriminant(Operand),
    /// 環境つきの関数の値。環境は組（捕捉した値の並び）で、関数の第 1 引数（環境への参照）に渡る。
    MakeClosure(FuncId, Vec<Operand>),
    /// 大域への参照。型は不変の大域なら `Ref<T>`、`global mut` なら `MutRef<T>`（`T` は大域の型）。
    /// 読み書きは参照の `Deref` を通す。
    GlobalRef(GlobalId),
}

impl Builtin {
    /// `std.ui` の標準操作 `ui.<name>` に対応する `Builtin`（`UI_OPS` の表。名前は `crate::stdlib::UI_FNS` と同じ並び）。
    pub fn ui_op(name: &str) -> Option<Builtin> {
        UI_OPS.iter().find(|(n, _)| *n == name).map(|(_, b)| *b)
    }

    /// `std.ui` の操作か。
    pub fn is_ui(self) -> bool {
        UI_OPS.iter().any(|(_, b)| *b == self)
    }

    /// 実行すると DOM を変える操作か（効果 `dom`）。
    pub fn is_dom(self) -> bool {
        matches!(
            self,
            Builtin::UiMount | Builtin::UiUnmount | Builtin::ClientMount
        )
    }

    /// `std.web.client` の標準操作 `client.<name>` に対応する `Builtin`（`CLIENT_OPS` の表）。
    pub fn client_op(name: &str) -> Option<Builtin> {
        CLIENT_OPS.iter().find(|(n, _)| *n == name).map(|(_, b)| *b)
    }

    /// `std.web.client` の実行を伴う操作か。
    pub fn is_client(self) -> bool {
        CLIENT_OPS.iter().any(|(_, b)| *b == self)
    }

    /// 実行すると同一オリジンへ非同期要求を発行する操作か（効果 `net.client`）。
    pub fn is_net_client(self) -> bool {
        matches!(self, Builtin::ClientFetch | Builtin::ClientFetchAuth)
    }
}

/// `client.<名前>` と `Builtin` の対応（ADR 0041 決定 5 の表のうち、実行を伴う 3 つ。`client.endpoint` は通常の構造体の
/// 構築として表すので `Builtin` を持たない）。効果は `fetch`・`fetch_auth` が `net.client`、`mount` が `dom`。
pub const CLIENT_OPS: &[(&str, Builtin)] = &[
    ("fetch", Builtin::ClientFetch),
    ("fetch_auth", Builtin::ClientFetchAuth),
    ("mount", Builtin::ClientMount),
];

/// `ui.<名前>` と `Builtin` の対応（ADR 0040 決定 1 の表と同じ 23 個）。
pub const UI_OPS: &[(&str, Builtin)] = &[
    ("text", Builtin::UiText),
    ("display", Builtin::UiDisplay),
    ("element", Builtin::UiElement),
    ("fragment", Builtin::UiFragment),
    ("id", Builtin::UiAttrId),
    ("class_name", Builtin::UiAttrClassName),
    ("title", Builtin::UiAttrTitle),
    ("label_for", Builtin::UiAttrLabelFor),
    ("name", Builtin::UiAttrName),
    ("placeholder", Builtin::UiAttrPlaceholder),
    ("disabled", Builtin::UiAttrDisabled),
    ("checked", Builtin::UiAttrChecked),
    ("required", Builtin::UiAttrRequired),
    ("value", Builtin::UiAttrValue),
    ("input_kind", Builtin::UiAttrInputKind),
    ("href", Builtin::UiAttrHref),
    ("on_click", Builtin::UiOnClick),
    ("on_submit", Builtin::UiOnSubmit),
    ("on_input", Builtin::UiOnInput),
    ("on_check", Builtin::UiOnCheck),
    ("url", Builtin::UiUrl),
    ("mount", Builtin::UiMount),
    ("unmount", Builtin::UiUnmount),
];

/// 標準ライブラリの本体を持つ操作。`Call` の `Callee::Builtin` は関数の値を呼びうるもの（`map` など）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Builtin {
    ListNew,
    ListLen,
    ListIsEmpty,
    ListGet,
    ListGetMut,
    ListPush,
    ListSumInt,
    ListSumFloat,
    ListMin,
    ListMax,
    ListMap,
    ListFind,
    ListMaxBy,
    ListMinBy,
    OptIsSome,
    OptIsNone,
    OptUnwrapOr,
    OptMap,
    OptOkOr,
    ResIsOk,
    ResIsErr,
    ResUnwrapOr,
    ResOk,
    ResMap,
    ResMapErr,
    StrLen,
    StrByteLen,
    StrIsEmpty,
    StrTrim,
    StrLines,
    StrParseInt,
    PathNew,
    PathIsEmpty,
    PathJoin,
    PathFileName,
    PathParent,
    CellNew,
    SharedNew,
    /// `Shared<Cell<T>>` の `get`・`set`。
    SharedGet,
    SharedSet,
    IntMinValue,
    ToFloat,
    ToInt,
    CtEq,
    StrAsBytes,
    IntRotl,
    IntRotr,
    IntRotr32,
    IntAshr,
    /// `Float.to_bits`・`Float.from_bits`（ADR 0025 補足 C-3）。IEEE 754 binary64 のビット列を `Int` と読み替える。
    FloatToBits,
    FloatFromBits,
    BytesNew,
    BytesWithCapacity,
    BytesFromList,
    BytesLen,
    BytesIsEmpty,
    BytesGet,
    BytesSet,
    BytesPush,
    BytesSlice,
    BytesConcat,
    BytesExtend,
    BytesToStringUtf8,
    BytesPushU16Be,
    BytesPushU32Be,
    BytesPushU64Be,
    BytesPushU32Le,
    BytesReadU32Be,
    ConsoleLog,
    /// 環境変数を読む（`&String -> Option<String>`、効果 `env`）。
    EnvGet,
    /// 型変換前の起動引数を順番どおりに取得する `env.args() -> List<String>`（ADR 0015 追補 A-1、効果 `env`）。
    EnvArgs,
    /// `process.exit(code: Int) -> Unit` は `code` の下位 8 ビットを終了コードに使い、プログラム全体を終了する（ADR 0015 追補 A-2、効果 `process`）。
    ProcessExit,
    FsRead,
    FsWrite,
    FsReadBytes,
    FsWriteBytes,
    RawAddrNull,
    RawAddrToInt,
    RawIntToAddr,
    RawOffset,
    RawLoadU8,
    RawStoreU8,
    RawLoadI64,
    RawStoreI64,
    RawLoadAddr,
    RawStoreAddr,
    RawCopy,
    RawSet,
    RawAlloc,
    RawFree,
    RawSyscall,
    /// 原子的な操作の原始操作（ADR 0030 決定 5）。メモリ順序は逐次一貫のみ。8 バイト整列の番地を取る。
    /// `RawAtomicAddI64`・`RawAtomicSwapI64`・`RawAtomicCasI64` は、操作の前の値を返す。
    RawAtomicLoadI64,
    RawAtomicStoreI64,
    RawAtomicAddI64,
    RawAtomicSwapI64,
    RawAtomicCasI64,
    RawAtomicFence,
    /// fd の準備完了を待つ内部の原始操作 `io.wait_fd(fd: Int, events: Int) -> Int`（ADR 0031 決定 1-1）。
    /// 効果は `task.suspend`。`trust base` のモジュールからだけ呼べる。戻り値は準備のできたイベントの印（負の値はエラー）。
    IoWaitFd,
    /// 並行処理（ADR 0026 決定 3）
    TaskScope,
    TaskAllOk,
    TaskRace,
    TaskTimeout,
    TaskYield,
    TaskSleep,
    TaskChannel,
    ScopeSpawn,
    TaskJoin,
    ChanSend,
    ChanRecv,
    SyncSharedNew,
    SyncSharedGet,
    /// `SyncShared<T>` の内容を共有参照で読む（効果 `task.share`）。
    SyncSharedBorrow,
    LockNew,
    LockAcquire,
    /// `LockGuard` の中身への参照（`get` / `get_mut`。ADR 0026 決定 3、Issue #188）。
    LockGuardGet,
    LockGuardGetMut,
    CapacityNew,
    CapacityTryAcquire,
    AtomicNew,
    AtomicLoad,
    AtomicStore,
    /// 複数ルートの入口（ADR 0031 決定 4-1、PR 6-3b）。`task.roots(limit, f)`・`RootGroup.reserve()`・
    /// `RootSlot.start(conn, g, on_abort)`。実体（評価器・ネイティブ）は 6-3d で入る。
    RootsScope,
    RootReserve,
    RootStart,
    /// `std.ui` の標準操作（ADR 0040 決定 1、Issue #889 の契約変更）。名前は `ui.*` の操作に 1 対 1 で対応する。
    /// 効果を持つのは `UiMount`・`UiUnmount`（`dom`）だけで、ほかは `none`。段 3 より前はどの実行系にも実体がなく、
    /// 評価器・ネイティブ・JS 出力・検証は未対応として拒否する。
    UiText,
    UiDisplay,
    UiElement,
    UiFragment,
    UiAttrId,
    UiAttrClassName,
    UiAttrTitle,
    UiAttrLabelFor,
    UiAttrName,
    UiAttrPlaceholder,
    UiAttrDisabled,
    UiAttrChecked,
    UiAttrRequired,
    UiAttrValue,
    UiAttrInputKind,
    UiAttrHref,
    UiOnClick,
    UiOnSubmit,
    UiOnInput,
    UiOnCheck,
    UiUrl,
    UiMount,
    UiUnmount,
    /// `std.web.client` の標準操作（ADR 0041 決定 5、Issue #901 の契約変更）。`client.<名前>` に 1 対 1 で対応する
    /// （`CLIENT_OPS`）。効果は `ClientFetch`・`ClientFetchAuth` が `net.client`、`ClientMount` が `dom`。
    /// 段 2 の実装 PR までどの実行系にも実体がなく、評価器・ネイティブ・JS 出力は未対応として拒否する。
    ClientFetch,
    ClientFetchAuth,
    ClientMount,
    /// 組・一覧・構造体・列挙型の比較（深い入れ子で止まりうるので `Call` を通す）。
    Compare(BinOp),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Callee {
    Func(FuncId),
    /// 関数の値（クロージャ・関数名）の呼び出し。
    Indirect(Operand),
    Builtin(Builtin),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Stmt {
    Assign(Place, Rvalue),
    /// 場所の値を破棄する（空なら何もしない）。破棄した場所は空になる。
    Drop(Place),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Term {
    Goto(BlockId),
    Branch(Operand, BlockId, BlockId),
    Switch(Operand, Vec<(i64, BlockId)>, BlockId),
    Call {
        func: Callee,
        args: Vec<Operand>,
        dest: Place,
        next: BlockId,
        cleanup: BlockId,
        /// スタックの枯渇の地点（呼び出し側の関数と行）。
        stop: StopId,
    },
    CheckedOp {
        op: ArithOp,
        a: Operand,
        b: Operand,
        dest: Place,
        next: BlockId,
        stop: StopId,
        cleanup: BlockId,
    },
    Assert {
        cond: Operand,
        stop: StopId,
        next: BlockId,
        cleanup: BlockId,
    },
    Return,
    /// 実行に来ない基本ブロックの終わり（腕がすべて並んだ `match` の取りこぼしの腕と、どこからも来ないブロック）。
    /// 検証器は、`Branch`・`Switch` の腕としてだけ指されることを求める（`Goto`・`Call` の `next`・`cleanup` などから指すのは誤り）。
    Unreachable,
    /// 停止の巻き戻しを呼び出し元の `cleanup` へ続ける。
    Resume,
}

impl Term {
    /// 次に進みうる基本ブロック。
    pub fn succs(&self) -> Vec<BlockId> {
        match self {
            Term::Goto(t) => vec![*t],
            Term::Branch(_, a, b) => vec![*a, *b],
            Term::Switch(_, arms, d) => arms.iter().map(|(_, t)| *t).chain([*d]).collect(),
            Term::Call { next, cleanup, .. }
            | Term::CheckedOp { next, cleanup, .. }
            | Term::Assert { next, cleanup, .. } => vec![*next, *cleanup],
            Term::Return | Term::Resume | Term::Unreachable => vec![],
        }
    }
}

// ---------------------------------------------------------------------------
// 表示（デバッグ用）

impl fmt::Display for Place {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "_{}", self.base)?;
        for p in &self.proj {
            match p {
                Proj::Field(i) => write!(f, ".{i}")?,
                Proj::Downcast(v) => write!(f, " as v{v}")?,
                Proj::Deref => write!(f, ".*")?,
            }
        }
        Ok(())
    }
}

impl fmt::Display for Program {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, func) in self.funcs.iter().enumerate() {
            writeln!(
                f,
                "fn #{i} {} params={:?} ret={:?}",
                func.name, func.params, func.ret
            )?;
            for (j, l) in func.locals.iter().enumerate() {
                writeln!(f, "  let _{j}: {:?} // {}", l.ty, l.name)?;
            }
            for (j, b) in func.blocks.iter().enumerate() {
                writeln!(f, " bb{j}:")?;
                for s in &b.stmts {
                    match s {
                        Stmt::Assign(p, r) => writeln!(f, "    {p} = {r:?}")?,
                        Stmt::Drop(p) => writeln!(f, "    drop {p}")?,
                    }
                }
                writeln!(f, "    {:?}", b.term)?;
            }
        }
        Ok(())
    }
}
