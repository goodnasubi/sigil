use std::collections::HashMap;

use super::util::{block_returns, strip_paren};
use super::{
    analyze, contains_ref, contains_ref_outside_fn, show, AccKind, Ck, Local, Prop, Ty, R,
};
use crate::ast::*;
use crate::effects::Options;
use crate::error::{ErrorKind, Span};
use crate::parser::parse;

/// クロージャが外側の値をとらえる方法（ADR 0012 の決定 1 の 5。ADR 0006 の条件 3）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CapMode {
    /// 値を移す（`Copyable` でない値を `move` のクロージャが持つ）。
    Move,
    /// 値を複製して持つ（`Copyable` な値を `move` のクロージャが持つ）。
    Copy,
    /// `&` で借りる（呼び出しの引数の位置のクロージャが、読むだけの値）。
    Ref,
    /// `&mut` で借りる（呼び出しの引数の位置のクロージャが、書き換える値）。
    RefMut,
}

/// クロージャがとらえた値 1 つ。
#[derive(Debug, Clone, PartialEq)]
pub struct Capture {
    pub name: String,
    /// とらえた変数の型（表示用）。
    pub ty: String,
    pub mode: CapMode,
    pub(super) props: Vec<(&'static str, Option<bool>)>,
}

impl Capture {
    /// とらえ方を含めた性質（借りてとらえるなら `&T`・`&mut T` が持つ性質）。決まらなければ `None`。
    pub fn has(&self, prop: &str) -> Option<bool> {
        self.props
            .iter()
            .find(|(n, _)| *n == prop)
            .and_then(|p| p.1)
    }
}

/// クロージャ 1 つの、とらえた値の一覧（ADR 0006 の条件 3: クロージャの型から取り出せる情報）。
#[derive(Debug, Clone, PartialEq)]
pub struct ClosureInfo {
    /// クロージャを含む関数の名前。
    pub func: String,
    pub line: u32,
    /// 呼び出しの引数の位置にない（`let` に入れる・返すなど）。`move` が要る。
    pub escaping: bool,
    pub is_move: bool,
    /// `let` で束縛した名前。
    pub bound: Option<String>,
    pub captures: Vec<Capture>,
}

impl ClosureInfo {
    /// とらえた値のすべてが性質 `prop` を持つか（条件 1 の性質を、とらえた値の一覧に対して調べる）。
    /// 持たないものが 1 つでもあれば `Some(false)`、全部持てば `Some(true)`、決まらなければ `None`。
    pub fn satisfies(&self, prop: &str) -> Option<bool> {
        let mut unknown = false;
        for c in &self.captures {
            match c.has(prop) {
                Some(false) => return Some(false),
                None => unknown = true,
                Some(true) => {}
            }
        }
        if unknown {
            None
        } else {
            Some(true)
        }
    }
}

/// ソースを検査して、クロージャごとのとらえた値の一覧を返す。
pub fn closure_captures(src: &str) -> R<Vec<ClosureInfo>> {
    analyze(&parse(src)?, &[], &[], &Options::default(), false, false).map(|ck| ck.closures)
}

/// 関数の本体の検査中の、クロージャの枠。
pub(super) struct Frame {
    /// クロージャの引数のスコープの位置（これより前のスコープの変数が外側）。
    pub(super) base: usize,
    pub(super) caps: Vec<Cap>,
}

/// 外側の変数のとらえ方の記録（変数ごと）。
pub(super) struct Cap {
    pub(super) name: String,
    pub(super) write: bool,
    /// とらえた場所（経路と、書き換えか）。
    pub(super) paths: Vec<(String, bool)>,
}

/// 検査し終えたクロージャ（型が決まる前の記録）。
pub(super) struct RawClosure {
    pub(super) span: Span,
    pub(super) escaping: bool,
    pub(super) is_move: bool,
    pub(super) bound: Option<String>,
    /// とらえた値（名前・型・とらえ方・書き換えるか）。
    pub(super) caps: Vec<(String, Ty, CapMode, bool)>,
}

impl Ck {
    pub(super) fn closure(
        &mut self,
        is_move: bool,
        params: &[String],
        body: &ClosureBody,
        hint: Option<&Ty>,
    ) -> R<Ty> {
        // 呼び出しの引数の位置のクロージャは、その呼び出しの間だけ生きる。それ以外（`let` に入れる・
        // 返す・入れ物に入れる）は呼び出しより長く生きうるので `move` が要る（位置だけで決める）。
        let escaping = !std::mem::take(&mut self.closure_arg);
        if escaping && !is_move && self.track {
            return self.err(
                ErrorKind::ClosureNeedsMove,
                "呼び出しの引数の位置にないクロージャは、外側の値を持ち出しうるので `move |..| ...` と書く（とらえた値は移すか複製して持つ。何もとらえなくても、位置で決まる）",
            );
        }
        let (hps, hret) = match hint.map(|h| self.shallow(h)) {
            Some(Ty::Fn(ps, r, _)) => (Some(ps), Some(*r)),
            _ => (None, None),
        };
        if let Some(ps) = &hps {
            if ps.len() != params.len() {
                return self.err(
                    ErrorKind::ArgCount,
                    format!(
                        "クロージャの引数は {} 個だが、渡す先は {} 個の引数の関数を求めている",
                        params.len(),
                        ps.len()
                    ),
                );
            }
        }
        let defer = std::mem::take(&mut self.defer);
        self.eff_stack.push(vec![]);
        let origin_mark = self.eff_origin.len();
        self.scopes.push(HashMap::new());
        // 本体の中の流れは捨てる。外側への影響は、本体を調べ終えてから、とらえ方に従って足す。
        let outer_flow = self.flow.clone();
        let log_mark = self.log.len();
        let outer_base = std::mem::replace(&mut self.closure_base, self.scopes.len() - 1);
        self.frames.push(Frame {
            base: self.scopes.len() - 1,
            caps: vec![],
        });
        let mut pts = vec![];
        for (i, p) in params.iter().enumerate() {
            self.shadow_check(p)?;
            self.forget(p);
            let t = match &hps {
                Some(ps) => ps[i].clone(),
                None => self.fresh_known(format!("クロージャの引数 `{p}`")),
            };
            self.scopes.last_mut().expect("scope").insert(
                p.clone(),
                Local {
                    ty: t.clone(),
                    mutable: false,
                    param: true,
                },
            );
            pts.push(t);
        }
        let saved = self.ret.clone();
        let r = match hret {
            Some(r) => r,
            None => self.fresh(),
        };
        self.ret = r.clone();
        let sp = self.span;
        self.closure_depth += 1;
        let outer_loops = std::mem::take(&mut self.loop_stack);
        let res: R<()> = match body {
            ClosureBody::Expr(e) => {
                // 本体がクロージャそのものなら、その効果を取り分けておき、戻り値の型が
                // 置ける位置の関数の型なら入れる検査をする。そうでなければ効果は
                // このクロージャ自身の効果に数える。
                let inner = matches!(strip_paren(e), Expr::Closure { .. });
                if inner {
                    self.defer = true;
                }
                let got = self.expr(e);
                let ce = if inner {
                    self.defer = false;
                    std::mem::take(&mut self.last_closure)
                } else {
                    Vec::new()
                };
                match got {
                    Ok(t) => {
                        self.span = sp;
                        if contains_ref(&self.zonk(&t)) {
                            self.return_roots(e)?;
                        }
                        self.consume(e, &t)?;
                        if self.coerce(&r, &t, e) {
                            match self.zonk(&r) {
                                Ty::Fn(_, _, Some(d)) if inner => {
                                    self.check_fn_insert(&d, e, &t, Some(&ce))
                                }
                                _ => {
                                    for a in ce {
                                        self.add_eff(a);
                                    }
                                    Ok(())
                                }
                            }
                        } else {
                            self.err(
                                ErrorKind::TypeMismatch,
                                format!(
                                    "クロージャの戻り値は `{}` でなければならないが、`{}` である",
                                    self.sh(&r),
                                    self.sh(&t)
                                ),
                            )
                        }
                    }
                    Err(e) => Err(e),
                }
            }
            ClosureBody::Block(b) => self.block(b).and_then(|()| {
                self.span = sp;
                if !block_returns(b) && !self.try_unify(&r, &Ty::Unit) {
                    return self.err(
                        ErrorKind::MissingReturn,
                        format!(
                            "クロージャは `{}` を返すので、すべての道が `return` で終わらなければならない",
                            self.sh(&r)
                        ),
                    );
                }
                Ok(())
            }),
        };
        self.loop_stack = outer_loops;
        self.closure_depth -= 1;
        self.ret = saved;
        // 引数（と式本体の局所）の暗黙の破棄。クロージャの境界より外は数えない。
        if res.is_ok() && !self.flow.dead {
            self.implicit_mount_drop(self.closure_base);
        }
        self.scopes.pop();
        self.sync_borrowed();
        self.flow = outer_flow;
        self.log.truncate(log_mark);
        self.res.clear();
        self.closure_base = outer_base;
        let frame = self.frames.pop();
        let effs = self.eff_stack.pop().unwrap_or_default();
        if defer {
            // 置ける位置のクロージャの効果は外側へ足されないので、その位置も原因にしない
            self.eff_origin.truncate(origin_mark);
            self.last_closure = effs;
        } else {
            for a in effs {
                self.add_eff(a);
            }
        }
        res?;
        self.span = sp;
        self.apply_captures(frame, escaping, is_move)?;
        Ok(Ty::Fn(pts, Box::new(r), None))
    }

    /// クロージャがとらえた外側の値のとらえ方を決めて、外側の流れに足す（ADR 0012 の決定 1 の 5）。
    /// - 引数の位置で `move` のないもの: 読むだけなら `&`、書き換えるなら `&mut` で借りる（呼び出しの間）。
    /// - `move` のもの、脱出するもの: 値を移す（`Copyable` なら複製）。参照を含む値はとらえられない。
    fn apply_captures(&mut self, frame: Option<Frame>, escaping: bool, is_move: bool) -> R<()> {
        let Some(frame) = frame else { return Ok(()) };
        if !self.track || self.refine {
            return Ok(());
        }
        let mut done = vec![];
        for c in &frame.caps {
            let Some(l) = self.lookup(&c.name).cloned() else {
                continue;
            };
            let ty = self.zonk(&l.ty);
            let has_ref = contains_ref_outside_fn(&ty);
            let by_value = escaping || is_move;
            if by_value && self.owns_mount(&ty, &mut Vec::new()) {
                return self.err(
                    ErrorKind::ClosureCaptureRef,
                    format!(
                        "`{}`（`{}`）は `UiMount` を持つので、クロージャには値でとらえられない（クロージャの破棄が DOM の切り離し `dom` を隠してしまう。ADR 0040 決定 3）",
                        c.name,
                        show(&ty)
                    ),
                );
            }
            let mode = if by_value && !has_ref {
                match self.holds(&ty, Prop::Copyable, 0) {
                    Some(true) => CapMode::Copy,
                    // 型が決まらないものは、移動とみなす（`consume` と同じ保守的な扱い）
                    _ => CapMode::Move,
                }
            } else if by_value && escaping {
                return self.err(
                    ErrorKind::ClosureCaptureRef,
                    format!(
                        "`{}` は参照（`{}`）を含むので、呼び出しより長く生きるクロージャはとらえられない（参照の指す先がクロージャより先に消えうる。値を `.clone()` で複製して持たせる）",
                        c.name,
                        show(&ty)
                    ),
                );
            } else if c.write {
                CapMode::RefMut
            } else if by_value && matches!(ty, Ty::Ref(false, _)) {
                CapMode::Copy
            } else {
                CapMode::Ref
            };
            done.push((c, ty, mode));
        }
        let mut caps = vec![];
        for (c, ty, mode) in done {
            match mode {
                CapMode::Move if self.fn_borrowed.contains(&c.name) => {
                    // 借りている関数の値は、とらえても移動しない。同じ呼び出しで借りていれば重なりになる
                    self.log_acc(&c.name, AccKind::Move);
                }
                CapMode::Move => {
                    if self.holds(&ty, Prop::Copyable, 0).is_none() {
                        // 型が決まってから、使用を調べ直す
                        if !self.is_outer(&c.name) {
                            let at = self.span;
                            self.flow
                                .maybe
                                .entry(c.name.clone())
                                .or_insert((at, ty.clone()));
                        }
                    } else {
                        self.record_move(&c.name, &c.name)?;
                    }
                }
                CapMode::Copy => {
                    for (p, _) in &c.paths {
                        self.touch(p, false, "クロージャのとらえ");
                        self.log_acc(p, AccKind::Read);
                    }
                }
                CapMode::Ref | CapMode::RefMut => {
                    for (p, w) in &c.paths {
                        self.touch(p, *w, "クロージャのとらえ");
                        self.log_acc(p, if *w { AccKind::Mut } else { AccKind::Shared });
                    }
                }
            }
            caps.push((c.name.clone(), ty, mode, c.write));
        }
        self.cur_closures.push(RawClosure {
            span: self.span,
            escaping,
            is_move,
            bound: None,
            caps,
        });
        Ok(())
    }
}
