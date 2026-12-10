//! 部分集合の具体値での実行（反例の探索用）。
//!
//! 意味は `docs/contract-prover-subset.md` と同じ（Int は i64 で桁あふれは異常停止）。
//! 記号実行（`mod.rs`）とは独立に書いてあり、両者と評価器（`ir_eval`）の一致は `tests/prove_1042.rs` の差分試験で確かめる。

use super::{simple_ty, Kind, Value};
use crate::ast::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Abort {
    /// 桁あふれ（評価器では異常停止）。
    Overflow,
    /// 最上位の関数の `requires` が偽（反例の候補にならない入力）。
    RequiresFalse,
    /// 最上位の関数の `ensures` が偽（反例）。
    EnsuresFalse,
    /// 呼び出した関数の契約違反など、異常停止（反例の候補にならない）。
    Aborted,
    /// 部分集合の外・燃料切れ。
    Unsupported,
}

type Res<T> = Result<T, Abort>;
type Env = Vec<(String, Value)>;

pub struct Interp<'a> {
    file: &'a File,
    fuel: u64,
}

impl<'a> Interp<'a> {
    pub fn new(file: &'a File) -> Interp<'a> {
        Interp { file, fuel: 20_000 }
    }

    pub fn reset(&mut self) {
        self.fuel = 20_000;
    }

    /// 最上位の呼び出し（契約違反を区別して返す）。
    pub fn call_top(&mut self, f: &FnDecl, args: &[Value]) -> Res<Value> {
        self.call(f, args, 0)
    }

    fn call(&mut self, f: &FnDecl, args: &[Value], depth: u32) -> Res<Value> {
        if depth > 16 {
            return Err(Abort::Unsupported);
        }
        let mut env: Env = f
            .params
            .iter()
            .map(|p| p.name.clone())
            .zip(args.iter().copied())
            .collect();
        let top = depth == 0;
        if let Some(r) = &f.requires {
            if !self.eval_bool(r, &env, None)? {
                return Err(if top {
                    Abort::RequiresFalse
                } else {
                    Abort::Aborted
                });
            }
        }
        let v = self.block(&f.body.stmts, &mut env, depth)?;
        let v = v.ok_or(Abort::Unsupported)?;
        match (f.ret.as_ref().and_then(simple_ty), v) {
            (Some(Kind::Int), Value::Int(_)) | (Some(Kind::Bool), Value::Bool(_)) => {}
            _ => return Err(Abort::Unsupported),
        }
        if let Some(e) = &f.ensures {
            if !self.eval_bool(e, &env, Some(v))? {
                return Err(if top {
                    Abort::EnsuresFalse
                } else {
                    Abort::Aborted
                });
            }
        }
        Ok(v)
    }

    fn block(&mut self, stmts: &[Stmt], env: &mut Env, depth: u32) -> Res<Option<Value>> {
        let n = env.len();
        for s in stmts {
            self.burn()?;
            match &s.kind {
                StmtKind::Let {
                    mutable: false,
                    pattern: Pattern::Bind(name),
                    value,
                    ..
                } => {
                    let v = self.eval(value, env, None, depth)?;
                    env.push((name.clone(), v));
                }
                StmtKind::Return(Some(e)) => {
                    let v = self.eval(e, env, None, depth)?;
                    env.truncate(n);
                    return Ok(Some(v));
                }
                StmtKind::If(i) => {
                    if let Some(v) = self.if_stmt(i, env, depth)? {
                        env.truncate(n);
                        return Ok(Some(v));
                    }
                }
                _ => return Err(Abort::Unsupported),
            }
        }
        env.truncate(n);
        Ok(None)
    }

    fn if_stmt(&mut self, i: &IfStmt, env: &mut Env, depth: u32) -> Res<Option<Value>> {
        let c = match self.eval(&i.cond, env, None, depth)? {
            Value::Bool(b) => b,
            _ => return Err(Abort::Unsupported),
        };
        if c {
            self.block(&i.then.stmts, env, depth)
        } else {
            match i.otherwise.as_deref() {
                None => Ok(None),
                Some(Else::If(j)) => self.if_stmt(j, env, depth),
                Some(Else::Block(b)) => self.block(&b.stmts, env, depth),
            }
        }
    }

    fn burn(&mut self) -> Res<()> {
        if self.fuel == 0 {
            return Err(Abort::Unsupported);
        }
        self.fuel -= 1;
        Ok(())
    }

    fn eval_bool(&mut self, e: &Expr, env: &Env, res: Option<Value>) -> Res<bool> {
        match self.eval(e, env, res, 1)? {
            Value::Bool(b) => Ok(b),
            _ => Err(Abort::Unsupported),
        }
    }

    fn eval(&mut self, e: &Expr, env: &Env, res: Option<Value>, depth: u32) -> Res<Value> {
        self.burn()?;
        Ok(match e {
            Expr::Int(s) => Value::Int(lit(s)?),
            Expr::Bool(b) => Value::Bool(*b),
            Expr::Paren(x) => self.eval(x, env, res, depth)?,
            Expr::Name(n) => {
                env.iter()
                    .rev()
                    .find(|(k, _)| k == n)
                    .ok_or(Abort::Unsupported)?
                    .1
            }
            Expr::Result => res.ok_or(Abort::Unsupported)?,
            Expr::Unary {
                op: UnOp::Not,
                expr,
            } => match self.eval(expr, env, res, depth)? {
                Value::Bool(b) => Value::Bool(!b),
                _ => return Err(Abort::Unsupported),
            },
            Expr::Unary {
                op: UnOp::Neg,
                expr,
            } => {
                if let Expr::Int(s) = &**expr {
                    let v: i128 = s.parse().map_err(|_| Abort::Unsupported)?;
                    return i64::try_from(-v)
                        .map(Value::Int)
                        .map_err(|_| Abort::Unsupported);
                }
                match self.eval(expr, env, res, depth)? {
                    Value::Int(i) => Value::Int(i.checked_neg().ok_or(Abort::Overflow)?),
                    _ => return Err(Abort::Unsupported),
                }
            }
            Expr::Binary { op, lhs, rhs } => self.binary(*op, lhs, rhs, env, res, depth)?,
            Expr::Call { callee, args } => {
                let Expr::Name(name) = &**callee else {
                    return Err(Abort::Unsupported);
                };
                let f = self
                    .file
                    .items
                    .iter()
                    .find_map(|it| match it {
                        Item::Fn(f) if &f.name == name => Some(f),
                        _ => None,
                    })
                    .ok_or(Abort::Unsupported)?;
                let mut vs = Vec::new();
                for a in args {
                    vs.push(self.eval(a, env, res, depth)?);
                }
                if vs.len() != f.params.len() {
                    return Err(Abort::Unsupported);
                }
                self.call(f, &vs, depth.max(1) + 1)?
            }
            _ => return Err(Abort::Unsupported),
        })
    }

    fn binary(
        &mut self,
        op: BinOp,
        l: &Expr,
        r: &Expr,
        env: &Env,
        res: Option<Value>,
        depth: u32,
    ) -> Res<Value> {
        if matches!(op, BinOp::And | BinOp::Or) {
            let a = match self.eval(l, env, res, depth)? {
                Value::Bool(b) => b,
                _ => return Err(Abort::Unsupported),
            };
            if (op == BinOp::And && !a) || (op == BinOp::Or && a) {
                return Ok(Value::Bool(a));
            }
            return match self.eval(r, env, res, depth)? {
                Value::Bool(b) => Ok(Value::Bool(b)),
                _ => Err(Abort::Unsupported),
            };
        }
        let a = self.eval(l, env, res, depth)?;
        let b = self.eval(r, env, res, depth)?;
        match (a, b) {
            (Value::Int(x), Value::Int(y)) => Ok(match op {
                BinOp::Add => Value::Int(x.checked_add(y).ok_or(Abort::Overflow)?),
                BinOp::Sub => Value::Int(x.checked_sub(y).ok_or(Abort::Overflow)?),
                BinOp::Mul => Value::Int(x.checked_mul(y).ok_or(Abort::Overflow)?),
                BinOp::Eq => Value::Bool(x == y),
                BinOp::Ne => Value::Bool(x != y),
                BinOp::Lt => Value::Bool(x < y),
                BinOp::Le => Value::Bool(x <= y),
                BinOp::Gt => Value::Bool(x > y),
                BinOp::Ge => Value::Bool(x >= y),
                _ => return Err(Abort::Unsupported),
            }),
            (Value::Bool(x), Value::Bool(y)) => match op {
                BinOp::Eq => Ok(Value::Bool(x == y)),
                BinOp::Ne => Ok(Value::Bool(x != y)),
                _ => Err(Abort::Unsupported),
            },
            _ => Err(Abort::Unsupported),
        }
    }
}

fn lit(s: &str) -> Res<i64> {
    s.parse::<i64>().map_err(|_| Abort::Unsupported)
}
