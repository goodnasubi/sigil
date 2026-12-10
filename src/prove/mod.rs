//! 契約証明器の核（ADR 0094 の段 1。内部 API だけで、CLI・JSON には出さない）。
//!
//! 対象は `effects none` の関数の `requires`／`ensures` のうち、`Int`・`Bool` の部分集合に収まるもの。
//! 部分集合の文法と意味は `docs/contract-prover-subset.md`。
//!
//! 方法: 関数の本体を記号実行して経路ごとの `(経路条件, 戻り値)` を得る。各経路について
//! 「`requires` ∧ 経路条件 ∧ ¬`ensures`」の充足不能と、各 `+ - *` の桁あふれの不在を、多項式と
//! Fourier–Motzkin（`poly.rs`）で示す。示せなければ具体値の探索（`interp.rs`）で反例を探す。
//! 「証明した」は全部示せたときだけ。分からない・打ち切りは `Unverified` で、`Failed` にはしない。

mod interp;
mod poly;

use crate::ast::*;
use interp::{Abort, Interp};
use poly::{Formula, Poly, Solver, Stop};
use std::time::{Duration, Instant};

/// 部分集合の値。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Value {
    Int(i64),
    Bool(bool),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Int,
    Bool,
}

/// 証明できなかった理由（ADR 0094 の決定 2 の分類）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reason {
    /// 証明する `ensures` がない。
    NoContracts,
    /// 部分集合の外（説明つき）。
    OutOfScope(String),
    /// 壁時計の上限。
    Timeout,
    /// 探索の歩数・式の大きさの上限。
    ResourceLimit,
    /// 示せず、反例も見つからなかった。
    Incomplete,
    /// 桁あふれが起きうる（起きないことを示せなかった）。
    MayOverflow,
    /// `requires` が充足不能で、証明が空になる。
    VacuousRequires,
    /// 証明器の内部の不整合。
    ProverError(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// `requires` の下で全部の `ensures` が成り立ち、桁あふれも起きない（部分正当性）。
    Proved,
    /// `requires` を満たす入力で `ensures` が偽になる。この核自身の具体値の実行で再現済み。
    CounterExample(Vec<(String, Value)>),
    Unverified(Reason),
}

#[derive(Debug, Clone)]
pub struct Options {
    pub timeout: Duration,
    pub max_steps: u64,
}

impl Default for Options {
    fn default() -> Options {
        Options {
            timeout: Duration::from_secs(5),
            max_steps: 200_000,
        }
    }
}

/// ソースを読み、関数 `name` の契約を証明する。
pub fn prove_source(src: &str, name: &str, opts: &Options) -> Verdict {
    match crate::parser::parse(src) {
        Ok(file) => prove_fn(&file, name, opts),
        Err(e) => Verdict::Unverified(Reason::ProverError(format!("構文エラー: {e}"))),
    }
}

/// 関数 `name` の契約を証明する。
pub fn prove_fn(file: &File, name: &str, opts: &Options) -> Verdict {
    match prove_inner(file, name, opts) {
        Ok(v) => v,
        Err(Fail::Scope(s)) => Verdict::Unverified(Reason::OutOfScope(s)),
        Err(Fail::Stop(Stop::Timeout)) => Verdict::Unverified(Reason::Timeout),
        Err(Fail::Stop(Stop::ResourceLimit)) => Verdict::Unverified(Reason::ResourceLimit),
    }
}

enum Fail {
    Scope(String),
    Stop(Stop),
}

impl From<Stop> for Fail {
    fn from(s: Stop) -> Fail {
        Fail::Stop(s)
    }
}

fn scope<T>(s: impl Into<String>) -> Result<T, Fail> {
    Err(Fail::Scope(s.into()))
}

pub(crate) fn simple_ty(t: &Type) -> Option<Kind> {
    match t {
        Type::Path { path, args } if args.is_empty() && path.len() == 1 => match path[0].as_str() {
            "Int" => Some(Kind::Int),
            "Bool" => Some(Kind::Bool),
            _ => None,
        },
        _ => None,
    }
}

#[derive(Clone)]
enum Val {
    I(Poly),
    B(Formula),
}

type Env = Vec<(String, Val)>;

const MAX_PATHS: usize = 64;
const MAX_CALL_DEPTH: usize = 8;
const I64_MIN: i128 = i64::MIN as i128;
const I64_MAX: i128 = i64::MAX as i128;

struct Lower<'a> {
    file: &'a File,
    bounds: Vec<(i128, i128)>,
    assumptions: Vec<Formula>,
    /// `(その時点の経路条件, 桁あふれを調べる値, その時点までに積んだ呼び出し仮定の数)`。
    /// 呼び出しの仮定は「その呼び出しが戻った後」でしか使えないので、義務ごとに時点を持つ。
    obligations: Vec<(Formula, Poly, usize)>,
    deadline: Instant,
    stack: Vec<String>,
    quiet: u32,
}

fn check_decl(f: &FnDecl) -> Result<(), Fail> {
    if !f.generics.is_empty() {
        return scope(format!("`{}` は型引数を持つ", f.name));
    }
    if !f.effects.is_empty() {
        return scope(format!(
            "`{}` は効果を持つ（effects none だけが対象）",
            f.name
        ));
    }
    for p in &f.params {
        if simple_ty(&p.ty).is_none() {
            return scope(format!(
                "`{}` の引数 `{}` は Int・Bool ではない",
                f.name, p.name
            ));
        }
    }
    if f.ret.as_ref().and_then(simple_ty).is_none() {
        return scope(format!("`{}` の戻り値は Int・Bool ではない", f.name));
    }
    Ok(())
}

enum Work<'b> {
    S(&'b Stmt),
    If(&'b IfStmt),
    Truncate(usize),
}

impl<'b> Work<'b> {
    fn dup(&self) -> Work<'b> {
        match self {
            Work::S(s) => Work::S(s),
            Work::If(i) => Work::If(i),
            Work::Truncate(n) => Work::Truncate(*n),
        }
    }
}

fn push_block<'b>(q: &mut Vec<Work<'b>>, b: &'b Block, env_len: usize) {
    q.push(Work::Truncate(env_len));
    for s in b.stmts.iter().rev() {
        q.push(Work::S(s));
    }
}

impl<'a> Lower<'a> {
    fn fresh(&mut self, lo: i128, hi: i128) -> u32 {
        self.bounds.push((lo, hi));
        (self.bounds.len() - 1) as u32
    }

    fn fresh_val(&mut self, k: Kind) -> Result<Val, Fail> {
        Ok(match k {
            Kind::Int => {
                let v = self.fresh(I64_MIN, I64_MAX);
                Val::I(Poly::var(v))
            }
            Kind::Bool => {
                let v = self.fresh(0, 1);
                Val::B(Formula::le(Poly::constant(1).sub(&Poly::var(v))?))
            }
        })
    }

    fn range(&mut self, cond: &Formula, p: &Poly) {
        if self.quiet == 0 {
            self.obligations
                .push((cond.clone(), p.clone(), self.assumptions.len()));
        }
    }

    fn ev_bool(
        &mut self,
        e: &Expr,
        env: &Env,
        res: Option<&Val>,
        cond: &Formula,
    ) -> Result<Formula, Fail> {
        match self.ev(e, env, res, cond)? {
            Val::B(f) => Ok(f),
            Val::I(_) => scope("Bool が要る位置に Int の式がある"),
        }
    }

    fn ev(&mut self, e: &Expr, env: &Env, res: Option<&Val>, cond: &Formula) -> Result<Val, Fail> {
        if Instant::now() >= self.deadline {
            return Err(Fail::Stop(Stop::Timeout));
        }
        match e {
            Expr::Int(s) => match s.parse::<i64>() {
                Ok(v) => Ok(Val::I(Poly::constant(v as i128))),
                Err(_) => scope(format!("整数リテラル `{s}` を読めない")),
            },
            Expr::Bool(b) => Ok(Val::B(if *b { Formula::True } else { Formula::False })),
            Expr::Paren(x) => self.ev(x, env, res, cond),
            Expr::Name(n) => match env.iter().rev().find(|(k, _)| k == n) {
                Some((_, v)) => Ok(v.clone()),
                None => scope(format!("名前 `{n}` は引数・let の束縛ではない")),
            },
            Expr::Result => match res {
                Some(v) => Ok(v.clone()),
                None => scope("`result` が ensures の外にある"),
            },
            Expr::Old(_) => scope("`old` は段 1 の対象外"),
            Expr::Unary {
                op: UnOp::Not,
                expr,
            } => {
                let f = self.ev_bool(expr, env, res, cond)?;
                Ok(Val::B(f.not()?))
            }
            Expr::Unary {
                op: UnOp::Neg,
                expr,
            } => {
                if let Expr::Int(s) = &**expr {
                    return match s.parse::<i128>() {
                        Ok(v) if v <= I64_MAX + 1 => Ok(Val::I(Poly::constant(-v))),
                        _ => scope(format!("整数リテラル `-{s}` を読めない")),
                    };
                }
                let Val::I(p) = self.ev(expr, env, res, cond)? else {
                    return scope("単項 `-` の対象が Int ではない");
                };
                let q = p.neg()?;
                self.range(cond, &q);
                Ok(Val::I(q))
            }
            Expr::Binary { op, lhs, rhs } => self.binary(*op, lhs, rhs, env, res, cond),
            Expr::Call { callee, args } => self.call(callee, args, env, res, cond),
            _ => scope("部分集合の外の式（Int・Bool の算術・比較・論理・関数呼び出しだけ）"),
        }
    }

    fn binary(
        &mut self,
        op: BinOp,
        l: &Expr,
        r: &Expr,
        env: &Env,
        res: Option<&Val>,
        cond: &Formula,
    ) -> Result<Val, Fail> {
        match op {
            BinOp::And | BinOp::Or => {
                let a = self.ev_bool(l, env, res, cond)?;
                let guard = if op == BinOp::And {
                    a.clone()
                } else {
                    a.not()?
                };
                let b = self.ev_bool(r, env, res, &Formula::and(cond.clone(), guard))?;
                Ok(Val::B(if op == BinOp::And {
                    Formula::and(a, b)
                } else {
                    Formula::or(a, b)
                }))
            }
            _ => {
                let a = self.ev(l, env, res, cond)?;
                let b = self.ev(r, env, res, cond)?;
                match (a, b) {
                    (Val::I(x), Val::I(y)) => self.int_op(op, &x, &y, cond),
                    (Val::B(x), Val::B(y)) if matches!(op, BinOp::Eq | BinOp::Ne) => {
                        let same = Formula::or(
                            Formula::and(x.clone(), y.clone()),
                            Formula::and(x.not()?, y.not()?),
                        );
                        Ok(Val::B(if op == BinOp::Eq { same } else { same.not()? }))
                    }
                    _ => scope(format!("演算子 {op:?} の型が合わない・部分集合の外")),
                }
            }
        }
    }

    fn int_op(&mut self, op: BinOp, x: &Poly, y: &Poly, cond: &Formula) -> Result<Val, Fail> {
        let one = Poly::constant(1);
        Ok(match op {
            BinOp::Add | BinOp::Sub | BinOp::Mul => {
                let p = match op {
                    BinOp::Add => x.add(y)?,
                    BinOp::Sub => x.sub(y)?,
                    _ => x.mul(y)?,
                };
                self.range(cond, &p);
                Val::I(p)
            }
            BinOp::Le => Val::B(Formula::le(x.sub(y)?)),
            BinOp::Lt => Val::B(Formula::le(x.sub(y)?.add(&one)?)),
            BinOp::Ge => Val::B(Formula::le(y.sub(x)?)),
            BinOp::Gt => Val::B(Formula::le(y.sub(x)?.add(&one)?)),
            BinOp::Eq => Val::B(Formula::and(Formula::le(x.sub(y)?), Formula::le(y.sub(x)?))),
            BinOp::Ne => Val::B(Formula::or(
                Formula::le(x.sub(y)?.add(&one)?),
                Formula::le(y.sub(x)?.add(&one)?),
            )),
            BinOp::Div | BinOp::Rem => {
                return scope("除算・剰余は段 1 の対象外（0 除算の不在は証明条件に入れていない）")
            }
            _ => return scope(format!("演算子 {op:?} は段 1 の対象外")),
        })
    }

    fn call(
        &mut self,
        callee: &Expr,
        args: &[Expr],
        env: &Env,
        res: Option<&Val>,
        cond: &Formula,
    ) -> Result<Val, Fail> {
        let Expr::Name(name) = callee else {
            return scope("呼び出し先が名前ではない");
        };
        let Some(f) = self.file.items.iter().find_map(|it| match it {
            Item::Fn(f) if &f.name == name => Some(f),
            _ => None,
        }) else {
            return scope(format!("呼び出し先 `{name}` が同じファイルの関数ではない"));
        };
        check_decl(f)?;
        if self.stack.contains(name) {
            return scope(format!("再帰（`{name}`）は段 1 の対象外"));
        }
        if self.stack.len() >= MAX_CALL_DEPTH {
            return scope("呼び出しが深すぎる");
        }
        if args.len() != f.params.len() {
            return scope(format!("`{name}` の引数の数が合わない"));
        }
        let mut cenv: Env = Vec::new();
        for (a, p) in args.iter().zip(&f.params) {
            let v = self.ev(a, env, res, cond)?;
            match (&v, simple_ty(&p.ty)) {
                (Val::I(_), Some(Kind::Int)) | (Val::B(_), Some(Kind::Bool)) => {}
                _ => return scope(format!("`{name}` の引数の型が合わない")),
            }
            cenv.push((p.name.clone(), v));
        }
        let rv = self.fresh_val(f.ret.as_ref().and_then(simple_ty).unwrap_or(Kind::Int))?;
        self.stack.push(name.clone());
        self.quiet += 1;
        let req = match &f.requires {
            Some(r) => self.ev_bool(r, &cenv, None, cond),
            None => Ok(Formula::True),
        };
        let ens = match &f.ensures {
            Some(en) => self.ev_bool(en, &cenv, Some(&rv), cond),
            None => Ok(Formula::True),
        };
        self.quiet -= 1;
        self.stack.pop();
        // 呼び出しが戻ったなら、被呼び出し側の requires と ensures は成り立っていた（部分正当性）。
        let facts = Formula::and(req?, ens?);
        self.assumptions.push(Formula::or(cond.not()?, facts));
        Ok(rv)
    }

    /// 本体を記号実行して、経路ごとの `(経路条件, 戻り値)` を返す。
    fn exec(&mut self, f: &'a FnDecl, env0: Env) -> Result<Vec<(Formula, Val)>, Fail> {
        let ret = f.ret.as_ref().and_then(simple_ty);
        let mut outs: Vec<(Formula, Val)> = Vec::new();
        let mut q0: Vec<Work> = Vec::new();
        for s in f.body.stmts.iter().rev() {
            q0.push(Work::S(s));
        }
        let mut todo = vec![(q0, env0, Formula::True)];
        while let Some((mut q, mut env, cond)) = todo.pop() {
            if cond == Formula::False {
                continue;
            }
            let mut finished = false;
            while let Some(item) = q.pop() {
                let ifs = match item {
                    Work::Truncate(n) => {
                        env.truncate(n);
                        continue;
                    }
                    Work::If(i) => i,
                    Work::S(s) => match &s.kind {
                        StmtKind::Let {
                            mutable: false,
                            pattern: Pattern::Bind(name),
                            ty,
                            value,
                        } => {
                            let v = self.ev(value, &env, None, &cond)?;
                            if let Some(t) = ty {
                                match (&v, simple_ty(t)) {
                                    (Val::I(_), Some(Kind::Int))
                                    | (Val::B(_), Some(Kind::Bool)) => {}
                                    _ => return scope("let の型注釈が Int・Bool と合わない"),
                                }
                            }
                            env.push((name.clone(), v));
                            continue;
                        }
                        StmtKind::Return(Some(e)) => {
                            let v = self.ev(e, &env, None, &cond)?;
                            match (&v, ret) {
                                (Val::I(_), Some(Kind::Int)) | (Val::B(_), Some(Kind::Bool)) => {}
                                _ => return scope("return の型が戻り値の型と合わない"),
                            }
                            outs.push((cond.clone(), v));
                            finished = true;
                            break;
                        }
                        StmtKind::If(i) => i,
                        _ => {
                            return scope(
                                "本体の文が部分集合の外（let・if・return だけ。ループ・代入・match などは対象外）",
                            )
                        }
                    },
                };
                let c = self.ev_bool(&ifs.cond, &env, None, &cond)?;
                let n = env.len();
                let mut qa: Vec<Work> = q.iter().map(Work::dup).collect();
                let mut qb: Vec<Work> = q.iter().map(Work::dup).collect();
                push_block(&mut qa, &ifs.then, n);
                match ifs.otherwise.as_deref() {
                    None => {}
                    Some(Else::Block(b)) => push_block(&mut qb, b, n),
                    Some(Else::If(j)) => qb.push(Work::If(j)),
                }
                if todo.len() + outs.len() >= MAX_PATHS {
                    return Err(Fail::Stop(Stop::ResourceLimit));
                }
                todo.push((qb, env.clone(), Formula::and(cond.clone(), c.not()?)));
                todo.push((qa, env, Formula::and(cond.clone(), c)));
                // この状態は 2 つに分かれて続くので、ここで打ち切る。
                finished = true;
                break;
            }
            if !finished {
                return scope("return で終わらない経路がある");
            }
        }
        Ok(outs)
    }
}

fn prove_inner(file: &File, name: &str, opts: &Options) -> Result<Verdict, Fail> {
    let Some(f) = file.items.iter().find_map(|it| match it {
        Item::Fn(f) if f.name == name => Some(f),
        _ => None,
    }) else {
        return scope(format!("関数 `{name}` が見つからない"));
    };
    check_decl(f)?;
    let Some(ens) = &f.ensures else {
        return Ok(Verdict::Unverified(Reason::NoContracts));
    };
    let deadline = Instant::now() + opts.timeout;
    let mut lw = Lower {
        file,
        bounds: Vec::new(),
        assumptions: Vec::new(),
        obligations: Vec::new(),
        deadline,
        stack: vec![name.to_string()],
        quiet: 0,
    };
    let mut env: Env = Vec::new();
    for p in &f.params {
        let k = simple_ty(&p.ty).unwrap_or(Kind::Int);
        let v = lw.fresh_val(k)?;
        env.push((p.name.clone(), v));
    }
    let req = match &f.requires {
        Some(r) => lw.ev_bool(r, &env, None, &Formula::True)?,
        None => Formula::True,
    };
    // 空虚判定に使う仮定は、requires の評価までに積んだものだけ。
    let n_req = lw.assumptions.len();
    let paths = lw.exec(f, env.clone())?;
    let mut goals: Vec<(Formula, Formula, usize)> = Vec::new();
    for (cond, val) in &paths {
        let e = lw.ev_bool(ens, &env, Some(val), cond)?;
        goals.push((cond.clone(), e, lw.assumptions.len()));
    }
    let mut solver = Solver::new(deadline, opts.max_steps);
    solver.bounds = lw.bounds.clone();
    let assume_upto = |k: usize| {
        lw.assumptions[..k]
            .iter()
            .cloned()
            .fold(Formula::True, Formula::and)
    };
    if f.requires.is_some() && solver.unsat(&[req.clone(), assume_upto(n_req)])? {
        return Ok(Verdict::Unverified(Reason::VacuousRequires));
    }
    let mut proved = true;
    for (cond, p, k) in &lw.obligations {
        let assume = assume_upto(*k);
        let out = Formula::or(
            Formula::le(Poly::constant(I64_MAX + 1).sub(p)?),
            Formula::le(p.sub(&Poly::constant(I64_MIN - 1))?),
        );
        if !solver.unsat(&[req.clone(), assume, cond.clone(), out])? {
            proved = false;
            break;
        }
    }
    if proved {
        for (cond, e, k) in &goals {
            if !solver.unsat(&[req.clone(), assume_upto(*k), cond.clone(), e.not()?])? {
                proved = false;
                break;
            }
        }
    }
    if proved {
        return Ok(Verdict::Proved);
    }
    Ok(search(file, f, deadline))
}

/// 示せなかった関数に対して、具体値で反例を探す。
fn search(file: &File, f: &FnDecl, deadline: Instant) -> Verdict {
    const INTS: [i64; 15] = [
        0,
        1,
        -1,
        2,
        -2,
        3,
        -3,
        5,
        10,
        100,
        i64::MAX,
        i64::MIN,
        i64::MAX - 1,
        i64::MIN + 1,
        1 << 32,
    ];
    let cands: Vec<Vec<Value>> = f
        .params
        .iter()
        .map(|p| match simple_ty(&p.ty) {
            Some(Kind::Bool) => vec![Value::Bool(false), Value::Bool(true)],
            _ => INTS.iter().map(|i| Value::Int(*i)).collect(),
        })
        .collect();
    let mut idx = vec![0usize; cands.len()];
    let mut interp = Interp::new(file);
    let mut overflow = false;
    for _ in 0..20_000u32 {
        if Instant::now() >= deadline {
            break;
        }
        let args: Vec<Value> = idx.iter().zip(&cands).map(|(i, c)| c[*i]).collect();
        interp.reset();
        match interp.call_top(f, &args) {
            Err(Abort::EnsuresFalse) => {
                let named = f.params.iter().map(|p| p.name.clone()).zip(args).collect();
                return Verdict::CounterExample(named);
            }
            Err(Abort::Overflow) => overflow = true,
            _ => {}
        }
        // 桁上げ（先頭の引数から回す）。
        let mut k = 0;
        loop {
            if k == idx.len() {
                return finish(overflow);
            }
            idx[k] += 1;
            if idx[k] < cands[k].len() {
                break;
            }
            idx[k] = 0;
            k += 1;
        }
    }
    finish(overflow)
}

fn finish(overflow: bool) -> Verdict {
    Verdict::Unverified(if overflow {
        Reason::MayOverflow
    } else {
        Reason::Incomplete
    })
}
