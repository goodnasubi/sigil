use std::collections::HashMap;

use crate::ast::*;
use crate::error::{Error, ErrorKind};

use super::types::{show, Sig, Ty, TypeDef};
use super::util::{block_returns, is_fn_or_fn_list};
use super::{fn_key, Atom, Ck, EffTerm, FnReport, Local, R};

impl Ck {
    pub(super) fn check_refinement(&mut self, t: &TypeDecl) -> R<()> {
        self.span = t.span;
        let Some(TypeDef::Alias(base)) = self.types.get(&t.name).cloned() else {
            return Ok(());
        };
        self.begin();
        self.scopes = vec![HashMap::from([(
            "self".to_string(),
            Local {
                ty: base,
                mutable: false,
                param: true,
            },
        )])];
        self.refine = true;
        let r = self.expect(&Ty::Bool, &t.cond, "篩型の条件");
        self.refine = false;
        r?;
        self.finish()?;
        self.flush_typed();
        Ok(())
    }

    pub(super) fn check_fn(&mut self, f: &FnDecl, sig: &Sig) -> R<()> {
        self.env = sig.generics.iter().cloned().collect();
        self.cur_trait_bounds = sig.trait_bounds.clone();
        self.tparams = sig.generics.iter().map(|(n, _)| n.clone()).collect();
        let r = self.check_fn_in(f, sig);
        self.env.clear();
        self.cur_trait_bounds.clear();
        self.tparams.clear();
        self.skip = None;
        r
    }

    fn check_fn_in(&mut self, f: &FnDecl, sig: &Sig) -> R<()> {
        if f.unchecked.is_some() && !self.base_module && !self.item_embedded {
            return Err(Error::new(
                ErrorKind::UncheckedOutsideTrustBase,
                f.span,
                format!(
                    "関数 `{}` に `unchecked` の節があるが、このモジュールは `trust base` ではない（`unchecked` は `trust base` のモジュールの関数にだけ書ける）",
                    f.name
                ),
            ));
        }
        self.raw_fn = f.unchecked.is_some();
        self.raw_used.clear();
        self.raw_delegated = false;
        self.touched_global_mut.set(false);
        self.touched_globals.borrow_mut().clear();
        let r = self.check_fn_body(f, sig);
        self.raw_fn = false;
        r
    }

    /// `global mut` に触る関数は、中断しうる効果（`task.suspend`・`task.spawn`）を宣言できない
    /// （ADR 0025 補足 A-1。ADR 0018 決定 7「確保器の中に中断点を置かない」の機械的な担保）。
    fn check_global_mut_effects(&mut self, f: &FnDecl, sig: &Sig) -> R<()> {
        if !self.touched_global_mut.get() {
            return Ok(());
        }
        for t in &sig.effects {
            let EffTerm::Cat(n) = t else { continue };
            if let Some(e) = self
                .table
                .atoms(n)
                .into_iter()
                .find(|a| a == "task.suspend" || a == "task.spawn")
            {
                self.span = f.span;
                return self.err(
                    ErrorKind::GlobalMutSuspend,
                    format!(
                        "関数 `{}` は可変な大域変数（`global mut`）に触るので、中断しうる効果 `{e}` を宣言できない（ADR 0025 補足 A-1）",
                        f.name
                    ),
                );
            }
        }
        Ok(())
    }

    fn check_fn_body(&mut self, f: &FnDecl, sig: &Sig) -> R<()> {
        self.skip = None;
        self.annots.clear();
        self.cur_fn = f.name.clone();
        self.body_once(f, sig)?;
        self.flush_typed();
        let mut fin = std::mem::take(&mut self.fin_closures);
        self.closures.append(&mut fin);
        self.span = f.span;
        self.record_report(f, sig);
        self.check_global_mut_effects(f, sig)?;
        self.match_effects(f, sig)?;
        // 型注釈の要否: 注釈を 1 つ外して検査し直し、同じ型に決まれば冗長
        let annots = self.annots.clone();
        for (i, (span, declared)) in annots.iter().enumerate() {
            self.skip = Some(i);
            let again = self.body_once(f, sig);
            if again.is_ok() && self.skipped.as_ref() == Some(declared) {
                return Err(Error::new(
                    ErrorKind::RedundantAnnotation,
                    *span,
                    format!(
                        "型注釈 `{}` を外しても同じ型に決まるので、型注釈を取り除く",
                        show(declared)
                    ),
                ));
            }
        }
        Ok(())
    }

    /// 関数の記録（使った原始操作と、宣言だけの効果）を残す。
    fn record_report(&mut self, f: &FnDecl, sig: &Sig) {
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
        let mut not_inferred: Vec<String> = vec![];
        for e in declared {
            if !inferred.contains(&e) && !not_inferred.contains(&e) {
                not_inferred.push(e);
            }
        }
        let raw_ops = self
            .raw_used
            .iter()
            .map(|k| (k.clone(), self.raw_ops[k].premise.clone()))
            .collect();
        self.reports.insert(
            fn_key(f),
            FnReport {
                raw_ops,
                delegated: self.raw_delegated,
                not_inferred,
                globals: self
                    .touched_globals
                    .borrow()
                    .iter()
                    .map(|(n, w)| (n.clone(), *w))
                    .collect(),
            },
        );
    }

    fn body_once(&mut self, f: &FnDecl, sig: &Sig) -> R<()> {
        self.span = f.span;
        self.begin();
        let mut scope = HashMap::new();
        for (n, t) in &sig.params {
            scope.insert(
                n.clone(),
                Local {
                    ty: t.clone(),
                    mutable: false,
                    param: true,
                },
            );
        }
        self.scopes = vec![scope];
        self.fn_params = sig
            .params
            .iter()
            .filter(|(_, t)| is_fn_or_fn_list(t))
            .map(|(n, _)| n.clone())
            .collect();
        self.fn_borrowed = self.fn_params.iter().cloned().collect();
        self.ret = sig.ret.clone();
        // 契約の式は効果の推論に数えない（捨てる枠で検査する）
        self.eff_stack.push(vec![]);
        let origin_mark = self.eff_origin.len();
        self.track = false;
        self.contract = true;
        let mut contract_res: R<()> = Ok(());
        if let Some(r) = &f.requires {
            contract_res = self.expect(&Ty::Bool, r, "`requires`").map(|_| ());
        }
        if let (Ok(()), Some(e)) = (&contract_res, &f.ensures) {
            self.result = Some(sig.ret.clone());
            self.in_ensures = true;
            contract_res = self.expect(&Ty::Bool, e, "`ensures`").map(|_| ());
            self.in_ensures = false;
            self.result = None;
        }
        self.contract = false;
        self.track = true;
        // 捨てる枠の効果の位置は、本体の診断の原因として使わない
        self.eff_origin.truncate(origin_mark);
        contract_res?;
        self.eff_stack.pop();
        self.block(&f.body)?;
        if !self.flow.dead {
            // 本体の終わりで、引数のうち移動していない `UiMount` を暗黙に破棄する（`dom`。ADR 0040 決定 3）。
            self.implicit_mount_drop(0);
            self.ens_check()?;
        }
        self.inferred = self.eff_stack[0].clone();
        self.span = f.span;
        if sig.ret != Ty::Unit && !block_returns(&f.body) {
            return self.err(
                ErrorKind::MissingReturn,
                format!(
                    "関数 `{}` は `{}` を返すので、すべての道が `return` で終わらなければならない",
                    f.name,
                    show(&sig.ret)
                ),
            );
        }
        self.finish()
    }
}
