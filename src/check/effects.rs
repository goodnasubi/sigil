use super::types::PROPS;
use super::{
    contains_ref, effects_subset, is_fn_or_fn_list, show, strip_paren, Atom, CapMode, Capture, Ck,
    ClosureInfo, EffTerm, Flow, Prop, Sig, Ty, R,
};
use crate::ast::*;
use crate::error::{Error, ErrorKind};

impl Ck {
    /// `effects` 節の名前を調べる（ADR 0010 決定 12）。
    pub(super) fn effect_terms(
        &self,
        effects: &[Effect],
        params: &[(String, Ty)],
    ) -> R<Vec<EffTerm>> {
        let mut out = vec![];
        for e in effects {
            match e {
                Effect::Category(path) => {
                    let name = path.join(".");
                    if !self.table.valid(&name) {
                        let hint = if name == "browser" {
                            "（`browser` は実行対象の語で、効果ではない。DOM は `dom`、保存領域は `browser.storage`）"
                        } else {
                            ""
                        };
                        return self.err(
                            ErrorKind::UnknownEffect,
                            format!("効果 `{name}` は、効果のカテゴリの表にない{hint}"),
                        );
                    }
                    out.push(EffTerm::Cat(name));
                }
                Effect::Of(x) => {
                    match params.iter().position(|(n, t)| n == x && is_fn_or_fn_list(t)) {
                        Some(i) => out.push(EffTerm::Of(i)),
                        None => {
                            return self.err(
                                ErrorKind::OfNotParam,
                                format!("`of({x})` の `{x}` は、関数の型（または関数の型のリスト）の引数でなければならない"),
                            )
                        }
                    }
                }
            }
        }
        Ok(out)
    }

    // ---------- 篩型・関数の検査 ----------

    /// 関数 1 つ（または篩型 1 つ）ごとに推論の状態を作り直す。
    pub(super) fn begin(&mut self) {
        self.subst.clear();
        self.pending.clear();
        self.endpoint_pending.clear();
        self.mount_inst.clear();
        self.trait_pending.clear();
        self.must_know.clear();
        self.skipped = None;
        self.rec_ty.clear();
        self.rec_calls.clear();
        self.rec_moves.clear();
        self.rec_lets.clear();
        self.call_stack.clear();
        self.annot_n = 0;
        self.scopes.clear();
        self.refine = false;
        self.result = None;
        self.ret = Ty::Unit;
        self.eff_stack = vec![vec![]];
        self.eff_origin.clear();
        self.fn_params.clear();
        self.fn_borrowed.clear();
        self.local_eff.clear();
        self.defer = false;
        self.flow = Flow::default();
        self.loop_stack.clear();
        self.track = true;
        self.closure_base = 0;
        self.skip_use = false;
        self.pat_moves = false;
        self.res.clear();
        self.log.clear();
        self.used.clear();
        self.sig_checks.clear();
        self.moved_pending.clear();
        self.frames.clear();
        self.closure_arg = false;
        self.cur_closures.clear();
        self.fin_closures.clear();
        self.contract = false;
        self.in_ensures = false;
        self.in_old = false;
        self.ens_used.clear();
        self.let_pending.clear();
    }

    pub(super) fn add_eff(&mut self, a: Atom) {
        if !self.eff_origin.iter().any(|(x, _)| *x == a) {
            self.eff_origin.push((a.clone(), self.span));
        }
        let top = self.eff_stack.last_mut().expect("effect frame");
        if !top.contains(&a) {
            top.push(a);
        }
    }

    pub(super) fn has_var(&self, t: &Ty) -> bool {
        match self.shallow(t) {
            Ty::Var(_) => true,
            Ty::Tuple(ts) => ts.iter().any(|t| self.has_var(t)),
            Ty::Ref(_, i) => self.has_var(&i),
            Ty::Named(_, a) => a.iter().any(|t| self.has_var(t)),
            Ty::Fn(ps, r, _) => ps.iter().any(|t| self.has_var(t)) || self.has_var(&r),
            _ => false,
        }
    }

    /// 本体の終わり: 繰り延べた性質の制約を調べ、決まっていない型変数があれば `CannotInfer`。
    pub(super) fn finish(&mut self) -> R<()> {
        let pend = std::mem::take(&mut self.pending);
        let mut unknown = None;
        for p in &pend {
            match self.holds(&p.ty, p.prop, 0) {
                Some(true) => {}
                Some(false) => {
                    return Err(Error::new(
                        p.kind.clone(),
                        p.span,
                        p.text.replace("{}", &self.sh(&p.ty))
                            + &self.option_prop_hint(&p.ty, p.prop),
                    ))
                }
                None => unknown = Some(p.span),
            }
        }
        for (t, span, what) in std::mem::take(&mut self.mount_inst) {
            let t = self.zonk(&t);
            if self.owns_mount(&t, &mut Vec::new()) {
                return Err(Error::new(
                    ErrorKind::ConstraintUnsatisfied,
                    span,
                    format!("{what}の型引数に `UiMount` を持つ型 `{}` は渡せない（総称の中での破棄が DOM の切り離し `dom` を隠してしまう。ADR 0040 決定 3）", self.sh(&t)),
                ));
            }
        }
        let tpend = std::mem::take(&mut self.trait_pending);
        for p in &tpend {
            match self.trait_satisfied(&p.trait_name, &p.ty, 0) {
                Some(true) => {}
                Some(false) => {
                    return Err(Error::new(
                        ErrorKind::ConstraintUnsatisfied,
                        p.span,
                        p.text.replace("{}", &self.sh(&p.ty)),
                    ))
                }
                None => unknown = Some(p.span),
            }
        }
        let mk = std::mem::take(&mut self.must_know);
        for (t, what, span) in &mk {
            if self.has_var(t) {
                return Err(Error::new(
                    ErrorKind::CannotInfer,
                    *span,
                    format!(
                        "{what}の型が決まらない（使い方で型が決まるようにするか、型注釈で示す）"
                    ),
                ));
            }
        }
        if let Some(span) = unknown {
            return Err(Error::new(
                ErrorKind::CannotInfer,
                span,
                "型が決まらないので、性質を調べられない",
            ));
        }
        // 型が決まっていない値の移動の後の使用: `Copyable` と分からなければ移動として扱う
        for (t, e) in std::mem::take(&mut self.moved_pending) {
            if self.holds(&self.zonk(&t), Prop::Copyable, 0) != Some(true) {
                return Err(e);
            }
        }
        for (ps, ret, what, span) in std::mem::take(&mut self.sig_checks) {
            if let Some(m) = self.subst_problem(&ps, &ret) {
                return Err(Error::new(
                    ErrorKind::RefSubstitution,
                    span,
                    format!("{what}の型引数に参照を入れた結果が、参照の位置の規則に合わない: {m}"),
                ));
            }
        }
        for (t, span) in std::mem::take(&mut self.endpoint_pending) {
            let z = self.zonk(&t);
            if let Ty::Named(_, args) = &z {
                self.endpoint_wire_check(&args.clone(), span)?;
            }
        }
        // 総称関数の呼び出しなどで具体化した式の型の中の `Endpoint<Req, Resp>` も調べる（型変数が決まった後）。
        let tys: Vec<Ty> = self.rec_ty.iter().map(|(_, t)| t.clone()).collect();
        for t in &tys {
            self.endpoint_deep_check(t, self.span)?;
        }
        for (n, t, span) in std::mem::take(&mut self.let_pending) {
            let z = self.zonk(&t);
            if contains_ref(&z) {
                return Err(Error::new(
                    ErrorKind::LetMutRef,
                    span,
                    format!("`{n}` は、型が決まると `{}` で参照を含むので `let mut` で宣言できない（型が参照を含む変数は `let` で宣言する）", show(&z)),
                ));
            }
            if matches!(z, Ty::Fn(..)) {
                return Err(Error::new(
                    ErrorKind::FnValueReassign,
                    span,
                    format!("`{n}` は、型が決まると関数の型になるので `let mut` で宣言できない（`let` で束縛し直す）"),
                ));
            }
        }
        if let Some(t) = self.skipped.take() {
            self.skipped = Some(self.zonk(&t));
        }
        for raw in std::mem::take(&mut self.cur_closures) {
            let mut captures = vec![];
            for (name, ty, mode, _) in raw.caps {
                let z = self.zonk(&ty);
                // 型が決まらなかったので移動とみなしたものが、決まってみると `Copyable` だった
                let mode = if mode == CapMode::Move
                    && !matches!(z, Ty::Fn(..))
                    && self.holds(&z, Prop::Copyable, 0) == Some(true)
                {
                    CapMode::Copy
                } else {
                    mode
                };
                let seen = match mode {
                    CapMode::Ref => Ty::Ref(false, Box::new(z.clone())),
                    CapMode::RefMut => Ty::Ref(true, Box::new(z.clone())),
                    _ => z.clone(),
                };
                let props = PROPS
                    .iter()
                    .map(|(n, p)| (*n, self.holds(&seen, *p, 0)))
                    .collect();
                captures.push(Capture {
                    name,
                    ty: show(&z),
                    mode,
                    props,
                });
            }
            self.fin_closures.push(ClosureInfo {
                func: self.cur_fn.clone(),
                line: raw.span.line,
                escaping: raw.escaping,
                is_move: raw.is_move,
                bound: raw.bound,
                captures,
            });
        }
        Ok(())
    }

    /// 宣言した効果と、本体から推論した効果の照合（ADR 0004 の規則 3・ADR 0006 の条件 11）。
    pub(super) fn match_effects(&self, f: &FnDecl, sig: &Sig) -> R<()> {
        let mut declared: Vec<String> = vec![];
        for t in &sig.effects {
            match t {
                EffTerm::Cat(n) => declared.extend(self.table.atoms(n)),
                EffTerm::Of(i) => declared.push(format!("of({})", sig.params[*i].0)),
            }
        }
        let mut inferred: Vec<String> = vec![];
        for a in &self.inferred {
            match a {
                Atom::Cat(n) => inferred.extend(self.table.atoms(n)),
                Atom::Of(x) => inferred.push(format!("of({x})")),
            }
        }
        for t in &self.targets {
            for e in declared.iter().chain(&inferred) {
                if !e.starts_with("of(") && !self.table.allowed_on(e, t) {
                    return self.err(
                        ErrorKind::EffectTarget,
                        format!(
                            "効果 `{e}` は、実行対象 `{t}` では使えない（モジュールの `targets` に `{t}` がある）"
                        ),
                    );
                }
            }
        }
        if let Some(e) = inferred.iter().find(|e| !declared.contains(e)) {
            // 位置は、書き漏れの原因（その効果を起こす最初の呼び出し）。見つからなければ関数の位置のまま。
            let at = self
                .eff_origin
                .iter()
                .find(|(a, _)| match a {
                    Atom::Cat(n) => self.table.atoms(n).contains(e),
                    Atom::Of(x) => format!("of({x})") == *e,
                })
                .map_or(self.span, |(_, sp)| *sp);
            let missing = unique_diff(&inferred, &declared);
            return Err(Error::new(
                ErrorKind::EffectMissing,
                at,
                format!(
                    "関数 `{}` の本体は効果 `{e}` を起こすが、`effects` 節に書かれていない（足す）",
                    f.name
                ),
            )
            .with_expected_actual(effect_list(&inferred), effect_list(&declared))
            .with_effect_diff(missing, vec![])
            .with_related(
                self.span,
                format!("関数 `{}` の宣言（`effects` 節）", f.name),
            )
            .with_effects_line(f.clause_lines[crate::ast::clause::EFFECTS]));
        }
        // 宣言に委ねる原始操作を呼ぶ関数は、宣言が推論より多くてよい（ADR 0016 の決定 4）
        if self.raw_delegated {
            return Ok(());
        }
        if let Some(e) = declared.iter().find(|e| !inferred.contains(e)) {
            let extra = unique_diff(&declared, &inferred);
            return self
                .err(
                    ErrorKind::EffectExtra,
                    format!(
                        "関数 `{}` の `effects` 節に効果 `{e}` があるが、本体は起こさない（取り除く）",
                        f.name
                    ),
                )
                .map_err(|x| {
                    x.with_expected_actual(effect_list(&inferred), effect_list(&declared))
                        .with_effect_diff(vec![], extra)
                        .with_effects_line(f.clause_lines[crate::ast::clause::EFFECTS])
                });
        }
        Ok(())
    }

    /// 局所の関数の値の効果。別名の記録がなければ、型の宣言の効果 D を使う
    /// （置ける位置から取り出した値。ADR 0022 決定 3）。
    pub(super) fn local_effect_atoms(&self, n: &str) -> Vec<Atom> {
        if let Some(effs) = self.local_eff.get(n) {
            return effs.clone();
        }
        match self.lookup(n).map(|l| self.zonk(&l.ty)) {
            Some(Ty::Fn(_, _, Some(d))) => Self::slot_atoms(&d),
            _ => vec![],
        }
    }

    /// 置ける位置の関数の型が宣言する効果 D を、効果の原子の列にする。
    fn slot_atoms(d: &[EffTerm]) -> Vec<Atom> {
        d.iter()
            .filter_map(|t| match t {
                EffTerm::Cat(c) => Some(Atom::Cat(c.clone())),
                EffTerm::Of(_) => None,
            })
            .collect()
    }

    /// 引数として渡された関数の効果。
    pub(super) fn fn_effects(&self, a: &Expr) -> Vec<Atom> {
        match strip_paren(a) {
            Expr::Name(n) => {
                if self.lookup(n).is_some() {
                    if self.fn_params.contains(n) {
                        vec![Atom::Of(n.clone())]
                    } else {
                        self.local_effect_atoms(n)
                    }
                } else {
                    self.fns.get(n).map_or_else(Vec::new, |sig| {
                        sig.effects
                            .iter()
                            .filter_map(|t| match t {
                                EffTerm::Cat(c) => Some(Atom::Cat(c.clone())),
                                // TODO: 関数の型を入れ子にできるようにしたら、
                                // ここで `of(..)` を実引数の効果へ展開する必要がある。
                                EffTerm::Of(_) => None,
                            })
                            .collect()
                    })
                }
            }
            _ => vec![],
        }
    }

    /// 置ける位置の関数の型の効果節を、宣言の効果 D（カテゴリのみ）にする。
    /// `of(...)` は書けない（効果は位置でなくカテゴリで宣言する。ADR 0022 決定 3）。
    pub(super) fn fn_type_terms(&self, effects: &[Effect]) -> R<Vec<EffTerm>> {
        let mut out = vec![];
        for e in effects {
            match e {
                Effect::Category(path) => {
                    let name = path.join(".");
                    if !self.table.valid(&name) {
                        let hint = if name == "browser" {
                            "（`browser` は実行対象の語で、効果ではない。DOM は `dom`、保存領域は `browser.storage`）"
                        } else {
                            ""
                        };
                        return self.err(
                            ErrorKind::UnknownEffect,
                            format!("効果 `{name}` は、効果のカテゴリの表にない{hint}"),
                        );
                    }
                    out.push(EffTerm::Cat(name));
                }
                Effect::Of(x) => {
                    return self.err(
                        ErrorKind::FnTypePosition,
                        format!("置ける位置の関数の型の効果節に `of({x})` は書けない（カテゴリだけで宣言する。ADR 0022 決定 3）"),
                    )
                }
            }
        }
        Ok(out)
    }

    /// 呼び出しの引数として渡された値の効果。引数の型が置ける位置の関数の型なら、
    /// その宣言の効果 D が `of(f)` の代わりになる。また、置ける位置から取り出した
    /// 値（フィールド・戻り値）は、その値の型の宣言の効果 D を持つ（ADR 0022 決定 3）。
    pub(super) fn arg_effects(&self, a: &Expr, t: &Ty, p: &Ty) -> Vec<Atom> {
        if let Ty::Fn(_, _, Some(d)) = self.zonk(p) {
            return Self::slot_atoms(&d);
        }
        if let Ty::Fn(_, _, Some(d)) = self.zonk(t) {
            return Self::slot_atoms(&d);
        }
        self.fn_effects(a)
    }

    /// 関数の値 `value`（型 `vt`）を、宣言の効果 `d` の置ける位置に入れられるか
    /// （ADR 0022 決定 3）:
    /// - 値の効果 E が `d` 以下（⊑）でなければならない。E に `of(...)` を含むものは入れられない。
    /// - 入れられるのは名前の関数と `move` クロージャだけ（呼び出し側で形は確かめてある）。
    /// - クロージャは、とらえた値を書き換えず、とらえた値がすべて `Sendable`・`Shareable`。
    ///
    /// `closure_effs` は、値がクロージャのときに取り分けた推論の効果。
    pub(super) fn check_fn_insert(
        &mut self,
        d: &[EffTerm],
        value: &Expr,
        vt: &Ty,
        closure_effs: Option<&[Atom]>,
    ) -> R<()> {
        let value = strip_paren(value);
        let e: Vec<Atom> = match value {
            Expr::Closure { .. } => {
                self.check_stored_closure_captures()?;
                closure_effs.unwrap_or(&[]).to_vec()
            }
            Expr::Name(n) => {
                if self.lookup(n).is_some() {
                    if self.fn_params.contains(n) {
                        return self.err(
                            ErrorKind::FnTypePosition,
                            format!("引数 `{n}` の効果は `of({n})` でしか分からないので、置ける位置には入れられない（ADR 0022 決定 3）"),
                        );
                    }
                    if let Some(effs) = self.local_eff.get(n) {
                        effs.clone()
                    } else {
                        match self.zonk(vt) {
                            Ty::Fn(_, _, Some(d2)) => Self::slot_atoms(&d2),
                            _ => vec![],
                        }
                    }
                } else {
                    match self.fns.get(n) {
                        Some(sig) => sig
                            .effects
                            .iter()
                            .map(|t| match t {
                                EffTerm::Cat(c) => Atom::Cat(c.clone()),
                                EffTerm::Of(i) => Atom::Of(sig.params[*i].0.clone()),
                            })
                            .collect(),
                        None => vec![],
                    }
                }
            }
            // フィールドから取り出した値・戻り値で作られた値は、その型の宣言の効果を持つ
            Expr::Field { .. } | Expr::Call { .. } => match self.zonk(vt) {
                Ty::Fn(_, _, Some(d2)) => Self::slot_atoms(&d2),
                _ => vec![],
            },
            _ => vec![],
        };
        if let Some(Atom::Of(x)) = e.iter().find(|a| matches!(a, Atom::Of(_))) {
            return self.err(
                ErrorKind::FnTypePosition,
                format!("効果が `of({x})` を含む関数の値は、置ける位置には入れられない（ADR 0022 決定 3）"),
            );
        }
        let et: Vec<EffTerm> = e
            .iter()
            .filter_map(|a| match a {
                Atom::Cat(c) => Some(EffTerm::Cat(c.clone())),
                Atom::Of(_) => None,
            })
            .collect();
        if !effects_subset(&self.table, &et, d) {
            let datoms: std::collections::HashSet<String> = d
                .iter()
                .flat_map(|t| match t {
                    EffTerm::Cat(c) => self.table.atoms(c),
                    EffTerm::Of(_) => vec![],
                })
                .collect();
            let over: Vec<String> = e
                .iter()
                .filter_map(|a| match a {
                    Atom::Cat(c) => Some(c.clone()),
                    Atom::Of(_) => None,
                })
                .filter(|c| !self.table.atoms(c).iter().all(|a| datoms.contains(a)))
                .collect();
            return self.err(
                ErrorKind::FnEffectExceeds,
                format!(
                    "関数の値の効果 `{}` が、置く位置の宣言の効果 `{}` を超えている（効果の順序 ⊑。ADR 0022 決定 3）",
                    over.join(", "),
                    d.iter()
                        .map(|t| match t {
                            EffTerm::Cat(c) => c.clone(),
                            EffTerm::Of(i) => format!("of(#{i})"),
                        })
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            );
        }
        Ok(())
    }

    /// 置ける位置に入れるクロージャ（直前に検査したもの）のとらえ方の検査
    /// （ADR 0022 決定 3）: 借用ではとらえられず、とらえた値を書き換えられず、
    /// とらえた値はすべて `Sendable`・`Shareable` でなければならない。
    fn check_stored_closure_captures(&mut self) -> R<()> {
        let Some(raw) = self.cur_closures.last() else {
            return Ok(());
        };
        let caps: Vec<(String, Ty, CapMode, bool)> = raw.caps.clone();
        for (name, ty, mode, write) in &caps {
            if matches!(mode, CapMode::Ref | CapMode::RefMut) {
                return self.err(
                    ErrorKind::FnTypePosition,
                    format!("借用でとらえた値 `{name}` を持つクロージャは、置ける位置には入れられない（`move` クロージャにする。ADR 0022 決定 3）"),
                );
            }
            if *write {
                return self.err(
                    ErrorKind::FnCaptureWrite,
                    format!("入れたクロージャは、とらえた値 `{name}` を書き換えられない（呼び出しは何度でもでき、同じとらえた値を読む。ADR 0022 決定 3）"),
                );
            }
            let z = self.zonk(ty);
            if self.holds(&z, Prop::Sendable, 0) != Some(true) {
                return self.err(
                    ErrorKind::FnCaptureNotSendable,
                    format!("とらえた値 `{name}` の型 `{}` は `Sendable` でないので、置ける位置に入れるクロージャはとらえられない（ADR 0022 決定 3）", show(&z)),
                );
            }
            if self.holds(&z, Prop::Shareable, 0) != Some(true) {
                return self.err(
                    ErrorKind::FnCaptureNotShareable,
                    format!("とらえた値 `{name}` の型 `{}` は `Shareable` でないので、置ける位置に入れるクロージャはとらえられない（ADR 0022 決定 3）", show(&z)),
                );
            }
        }
        Ok(())
    }
}

/// 効果の一覧の文字列（`effects` 節の書き方。空なら `none`）。
fn effect_list(es: &[String]) -> String {
    if es.is_empty() {
        "none".to_string()
    } else {
        es.join(", ")
    }
}

/// `a` のうち `b` に無いものを、重複なく順に返す（宣言に同じ効果が重なって書かれたときの二重の列挙を避ける）。
fn unique_diff(a: &[String], b: &[String]) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for x in a {
        if !b.contains(x) && !out.contains(x) {
            out.push(x.clone());
        }
    }
    out
}
