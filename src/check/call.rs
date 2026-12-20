use std::collections::HashMap;

use crate::ast::*;
use crate::error::ErrorKind;

use super::types::{show, substitute, Prop, Sig, Ty, TypeDef};
use super::util::{is_fn_or_fn_list, place_path, place_root, strip_paren};
use super::{AccKind, Atom, Ck, Eff, EffTerm, ResKind, Src, PRELUDE_VALUES, R};

impl Ck {
    /// 置き換えた後のシグネチャの検査を、型が決まってからに回す。
    fn sig_check(&mut self, ps: &[Ty], ret: &Ty, what: &str) {
        if self.track && !self.refine {
            self.sig_checks
                .push((ps.to_vec(), ret.clone(), what.to_string(), self.span));
        }
    }

    /// 関数の型 `ft` の値を `args` で呼ぶ。
    pub(super) fn apply(&mut self, ft: Ty, args: &[Expr], what: &str, eff: Eff) -> R<Ty> {
        match self.shallow(&ft) {
            Ty::Fn(ps, r, _) => {
                let mark = self.log.len();
                let srcs = self.args(&ps, args, what, &eff)?;
                self.check_overlap(mark)?;
                self.sig_check(&ps, &r, what);
                self.set_res(&r, srcs);
                Ok(*r)
            }
            Ty::Var(_) => self.err(
                ErrorKind::CannotInfer,
                format!("{what} の型が決まっていないので、呼べるか分からない"),
            ),
            other => self.err(
                ErrorKind::NotCallable,
                format!("{what} は `{}` で、呼び出せない", self.sh(&other)),
            ),
        }
    }

    pub(super) fn call(&mut self, callee: &Expr, args: &[Expr]) -> R<Ty> {
        match callee {
            Expr::Name(n) => {
                if self.refine {
                    return match self.fns.get(n).cloned() {
                        Some(sig) if sig.effects_none => {
                            let ft = self.fn_type(&sig, &format!("関数 `{n}`"))?;
                            let targs = std::mem::take(&mut self.last_inst);
                            self.set_resolved(ResKind::Fn, None, n, targs);
                            self.rec_expr(callee, &ft);
                            self.apply(ft, args, &format!("関数 `{n}`"), Eff::default())
                        }
                        Some(_) => self.err(
                            ErrorKind::RefinementEffect,
                            format!(
                                "篩型の条件で呼べるのは `effects none` の関数だけ（`{n}` は違う）"
                            ),
                        ),
                        None => {
                            self.err(ErrorKind::UnknownName, format!("関数 `{n}` が見つからない"))
                        }
                    };
                }
                let known = self.lookup(n).is_some()
                    || self.fns.contains_key(n)
                    || PRELUDE_VALUES.iter().any(|(v, _)| v == n);
                if !known {
                    return self.err(
                        ErrorKind::UnknownName,
                        format!(
                            "関数 `{n}` が見つからない（この版の標準ライブラリにある関数は ADR 0013 の決定 2 の一覧に限る）"
                        ),
                    );
                }
                self.last_inst.clear();
                let ft = self.name(n)?;
                let targs = std::mem::take(&mut self.last_inst);
                let kind = if self.lookup(n).is_some() {
                    ResKind::Local
                } else {
                    ResKind::Fn
                };
                self.set_resolved(kind, None, n, targs.clone());
                self.rec_expr(callee, &ft);
                let eff = if self.lookup(n).is_some() {
                    if self.fn_params.contains(&n.to_string()) {
                        Eff {
                            extra: vec![Atom::Of(n.clone())],
                            ..Eff::default()
                        }
                    } else {
                        Eff {
                            extra: self.local_effect_atoms(n),
                            ..Eff::default()
                        }
                    }
                } else {
                    self.fns.get(n).map_or_else(Eff::default, |sig| Eff {
                        terms: sig.effects.clone(),
                        ..Eff::default()
                    })
                };
                let cspan = self.span;
                let r = self.apply(ft, args, &format!("`{n}`"), eff)?;
                if kind == ResKind::Fn {
                    // 多相再帰の検査は、引数と対応づいて型引数が決まった後に行う。
                    self.span = cspan;
                    let m: HashMap<String, Ty> = targs.iter().cloned().collect();
                    self.poly_check(&m, n)?;
                }
                Ok(r)
            }
            Expr::Field { expr, name } => {
                // 名前空間の関数: `fs.read(p)`・`console.log(x)`。
                if let Expr::Name(ns) = &**expr {
                    let key = format!("{ns}.{name}");
                    if self.lookup(ns).is_none() && self.fns.contains_key(&key) {
                        if let Some(info) = self.raw_ops.get(&key) {
                            let delegated = info.delegated;
                            self.raw_allowed(&key, false)?;
                            self.raw_used.insert(key.clone());
                            self.raw_delegated |= delegated;
                        }
                        if self.core && self.os_items.fns.contains(&key) {
                            return self.os_in_core(&key);
                        }
                        if ns == "ui" {
                            self.ui_browser_only(&key)?;
                        }
                        if ns == "server" {
                            self.server_only(&key, "ADR 0041 決定 5 のサーバー側の標準操作")?;
                        }
                        if key == "console.read_line" {
                            self.server_only(&key, "標準入力を読む操作")?;
                        }
                        if ns == "client" {
                            if key != "client.endpoint" {
                                self.client_browser_only(&key)?;
                            }
                            self.client_use(&key);
                        }
                        let sig = self.fns[&key].clone();
                        let what = format!("`{key}`");
                        let ft = self.fn_type(&sig, &what)?;
                        let targs = std::mem::take(&mut self.last_inst);
                        self.set_resolved(ResKind::Namespaced, None, &key, targs);
                        self.rec_expr(callee, &ft);
                        let eff = Eff {
                            terms: sig.effects.clone(),
                            ..Eff::default()
                        };
                        let r = self.apply(ft, args, &what, eff)?;
                        if key == "client.endpoint" {
                            self.endpoint_pending.push((r.clone(), self.span));
                        }
                        return Ok(r);
                    }
                }
                // 名前空間はあるが、その関数が無い（`console.read_all()`・`String.new()`）。
                if let Expr::Name(ns) = &**expr {
                    if let Some(msg) = self.missing_member_message(ns, name) {
                        return self.err(ErrorKind::NoSuchMember, msg);
                    }
                }
                // 型引数に属する関数: `T.f(...)`（`T` はいまの関数の型引数で、制約のトレイトの
                // 受け手のない関数を呼ぶ。ADR 0022 決定 2）。
                if let Expr::Name(p) = &**expr {
                    if self.lookup(p).is_none()
                        && self.tparams.iter().any(|x| x == p)
                        && !self.types.contains_key(p)
                    {
                        return self.trait_param_typefn(callee, p, name, args);
                    }
                }
                if let Some(tn) = self.type_path(expr) {
                    // `トレイト.m(x, ...)` の形（曖昧なメソッドをトレイトで選ぶ。ADR 0022 決定 2）。
                    if self.traits.contains_key(&tn) {
                        return self.trait_qualified_call(callee, &tn, name, args);
                    }
                    if self.core && self.os_item_type_fn(&tn, name) {
                        return self.os_in_core(&format!("{tn}.{name}"));
                    }
                    match self.types.get(&tn).cloned() {
                        Some(TypeDef::Enum { variants, .. })
                            if variants.iter().any(|(v, _)| v == name) =>
                        {
                            self.last_inst.clear();
                            let ft = self.variant_value(&tn, name)?;
                            let targs = std::mem::take(&mut self.last_inst);
                            self.set_resolved(ResKind::Variant, Some(&tn), name, targs);
                            self.rec_expr(callee, &ft);
                            return self.apply(ft, args, &format!("`{tn}.{name}`"), Eff::default());
                        }
                        Some(TypeDef::Alias(base)) if name == "check" => {
                            let ft = self.check_fn_type(&tn, &base);
                            self.set_resolved(ResKind::Check, Some(&tn), name, vec![]);
                            self.rec_expr(callee, &ft);
                            return self.apply(ft, args, &format!("`{tn}.check`"), Eff::default());
                        }
                        Some(TypeDef::Opaque(_))
                            if !self.methods.contains_key(&(tn.clone(), name.clone())) =>
                        {
                            if let Some(hint) = member_guidance(&tn, name) {
                                return self.err(ErrorKind::NoSuchMember, hint);
                            }
                            return self.err(
                                ErrorKind::NoSuchMember,
                                format!("標準の型 `{tn}` に `{name}` という関数・値がない"),
                            );
                        }
                        _ => {}
                    }
                    let inherent = self.methods.get(&(tn.clone(), name.clone())).cloned();
                    let (sig, kind, owner) = match inherent {
                        Some(s) => (s, ResKind::TypeFn, tn.clone()),
                        None => match self.trait_typefn_sig(&tn, name)? {
                            Some((s, tr)) => (s, ResKind::TraitTypeFn, tr),
                            None => {
                                if let Some(hint) = member_guidance(&tn, name) {
                                    return self.err(ErrorKind::NoSuchMember, hint);
                                }
                                return self.err(
                                    ErrorKind::NoSuchMember,
                                    format!("`{tn}` に `{name}` という関数・値がない"),
                                );
                            }
                        },
                    };
                    if sig.has_self {
                        return self.err(
                            ErrorKind::NotCallable,
                            format!("`{tn}.{name}` は受け手のあるメソッドなので、値に対して `x.{name}(...)` と呼ぶ"),
                        );
                    }
                    let what = format!("`{tn}.{name}`");
                    let ft = self.fn_type(&sig, &what)?;
                    let targs = std::mem::take(&mut self.last_inst);
                    let m: HashMap<String, Ty> = targs.iter().cloned().collect();
                    self.poly_check(&m, name)?;
                    self.set_resolved(kind, Some(&owner), name, targs);
                    self.rec_expr(callee, &ft);
                    let eff = Eff {
                        terms: sig.effects.clone(),
                        ..Eff::default()
                    };
                    return self.apply(ft, args, &what, eff);
                }
                // メソッド呼び出し x.m(...)
                let mark = self.log.len();
                let rt0 = self.expr(expr)?;
                let recv_res = std::mem::take(&mut self.res);
                let rt = self.peel(&rt0);
                // フィールドの関数の呼び出し（ADR 0022 決定 3）: 構造体のフィールドが
                // 関数の型なら、それを呼ぶ。呼んだ効果は、その型の宣言の効果 D。
                // フィールドとメソッドの同名は登録時に弾かれるので曖昧さはない。
                if let Ty::Named(tn, targs) = &rt {
                    if let Some(TypeDef::Struct { params, fields }) = self.types.get(tn).cloned() {
                        if let Some((_, fty)) = fields.iter().find(|(f, _)| f == name) {
                            // 印のある型の欄は、関数の欄でも定義モジュールの外では呼べない（ADR 0101 決定 2。`field` と同じ診断）。
                            if self.extern_opaque.contains(tn) {
                                return self.err(
                                    ErrorKind::PrivateField,
                                    format!("構造体 `{tn}` は中身が閉じられている（`pub opaque struct`）ので、定義したモジュールの外ではフィールド `{name}` を読み取れず、代入もできない（定義したモジュールが `pub` で出すメソッドや関数を使う。ADR 0101 の決定 2）"),
                                );
                            }
                            let m: HashMap<String, Ty> =
                                params.iter().cloned().zip(targs.iter().cloned()).collect();
                            let ft = self.zonk(&substitute(fty, &m));
                            if matches!(ft, Ty::Fn(..)) {
                                let eff = match &ft {
                                    Ty::Fn(_, _, Some(d)) => Eff {
                                        terms: d.clone(),
                                        ..Eff::default()
                                    },
                                    _ => Eff::default(),
                                };
                                self.set_resolved(ResKind::Local, None, name, vec![]);
                                self.rec_expr(callee, &ft);
                                return self.apply(
                                    ft,
                                    args,
                                    &format!("フィールド `{name}` の関数"),
                                    eff,
                                );
                            }
                        }
                    }
                }
                // `List.map` は要素の写しを関数へ値で渡す。fd を所有する要素の写しは元の値より長く生きうる
                // （閉じた後の fd を使う）ので使えない（ADR 0031 決定 3-1。lowering も同じ理由で止める）。
                if name == "map" {
                    if let Ty::Named(tn, targs) = self.shallow(&rt) {
                        if tn == "List" && targs.iter().any(|e| self.owns_fd(e, &mut Vec::new())) {
                            return self.err(
                                ErrorKind::NoSuchMember,
                                format!("`{}` には `map` がない（`TcpListener`・`TcpStream` を中に持つ要素は写しを作れない。ADR 0031 決定 3-1）", show(&self.zonk(&rt))),
                            );
                        }
                    }
                }
                let clone_sig = if name == "clone" {
                    Some(self.clone_sig(&rt)?)
                } else {
                    None
                };
                // 型引数の受け手は、制約のトレイトの関数としてだけ呼べる（ADR 0022 決定 2）。
                // 組み込みの `clone` はこの限りでない（従来どおり型引数でも使える）。
                let mut preset: Option<(Sig, ResKind, String)> = None;
                if let Ty::Param(p) = &rt {
                    if clone_sig.is_none() {
                        match self.trait_param_method_sig(p, name)? {
                            Some((s, tr)) => preset = Some((s, ResKind::TraitMethod, tr)),
                            None => {
                                return self.err(
                                    ErrorKind::NoSuchMember,
                                    format!("型引数 `{p}` にはメソッド `{name}` がない（性質の制約で使えるのは演算子だけ。トレイトの関数は、型引数の制約にそのトレイトを書いたときだけ呼べる）"),
                                )
                            }
                        }
                    }
                }
                let (tn, targs) = match &rt {
                    _ if clone_sig.is_some() => (self.sh(&rt), vec![]),
                    Ty::Named(tn, a) => (tn.clone(), a.clone()),
                    Ty::Str => ("String".to_string(), vec![]),
                    Ty::Int => ("Int".to_string(), vec![]),
                    Ty::Float => ("Float".to_string(), vec![]),
                    Ty::Bool => ("Bool".to_string(), vec![]),
                    Ty::Var(_) => {
                        return self.err(
                            ErrorKind::CannotInfer,
                            format!(
                                "メソッド `{name}` を呼ぶ式の型が決まっていない（先に型を決める）"
                            ),
                        )
                    }
                    Ty::Param(p) => (p.clone(), vec![]),
                    other => {
                        return self.unsupported(&format!(
                            "標準ライブラリの型 `{}` のメソッド `{name}`",
                            show(&self.zonk(other))
                        ))
                    }
                };
                if self.core
                    && clone_sig.is_none()
                    && preset.is_none()
                    && self.os_item_type_fn(&tn, name)
                {
                    return self.os_in_core(&format!("{tn}.{name}"));
                }
                let (sig, res_kind, res_owner) = match preset {
                    Some(x) => x,
                    None => match clone_sig
                        .or_else(|| self.methods.get(&(tn.clone(), name.clone())).cloned())
                    {
                        Some(s) => (s, ResKind::Method, tn.clone()),
                        None => match self.trait_method_sig(&rt, name)? {
                            Some((s, tr)) => (s, ResKind::TraitMethod, tr),
                            None => {
                                if let Some(hint) = member_guidance(&tn, name) {
                                    return self.err(ErrorKind::NoSuchMember, hint);
                                }
                                let hint = self.option_member_hint(&tn, &targs, name);
                                return self.err(
                                    ErrorKind::NoSuchMember,
                                    format!("型 `{tn}` にメソッド `{name}` がない{hint}"),
                                );
                            }
                        },
                    },
                };
                if !sig.has_self {
                    return self.err(
                        ErrorKind::NotCallable,
                        format!("`{name}` は受け手のない関数なので、`{tn}.{name}(...)` と呼ぶ"),
                    );
                }
                let what = format!("メソッド `{tn}.{name}`");
                self.method_tail(
                    callee, expr, &rt0, &rt, recv_res, mark, &sig, res_kind, &res_owner, name,
                    args, &what,
                )
            }
            _ => self.err(
                ErrorKind::NotCallable,
                "呼び出せるのは関数・メソッド・値の構築子だけ",
            ),
        }
    }

    /// メソッド呼び出しの末尾（シグネチャが決まった後。固有・トレイト共通）。
    #[allow(clippy::too_many_arguments)]
    pub(super) fn method_tail(
        &mut self,
        callee: &Expr,
        recv: &Expr,
        rt0: &Ty,
        rt: &Ty,
        recv_res: Vec<Src>,
        mark: usize,
        sig: &Sig,
        kind: ResKind,
        owner: &str,
        name: &str,
        args: &[Expr],
        what: &str,
    ) -> R<Ty> {
        let m = self.instantiate(&sig.generics, what)?;
        // 利用者定義の総称メソッド（標準の入れ物 `List`・`Option` などの組み込みメソッドは除く）にも、
        // `UiMount` を持つ型は渡せない（`fn_type` と同じ契約。ADR 0040 決定 3）。
        if !super::PRELUDE_TYPES.contains(&owner) {
            for (n, _) in &sig.generics {
                self.mount_inst
                    .push((m[n].clone(), self.span, what.to_string()));
            }
        }
        self.require_traits(&m, &sig.trait_bounds, what);
        let targs = std::mem::take(&mut self.last_inst);
        self.poly_check(&m, name)?;
        self.set_resolved(kind, Some(owner), name, targs);
        let selfty = self.peel(&substitute(&sig.params[0].1, &m));
        if !self.try_unify(&selfty, rt) {
            return self.err(
                ErrorKind::TypeMismatch,
                format!(
                    "{what} の受け手は `{}` だが、`{}` である",
                    self.sh(&selfty),
                    self.sh(rt)
                ),
            );
        }
        if let Ty::Ref(true, _) = sig.params[0].1 {
            let Some(root) = place_root(recv).map(str::to_string) else {
                return self.err(
                    ErrorKind::BorrowOfNonPlace,
                    format!("`{name}` は `&mut` の受け手を取るので、変数に対して呼ぶ"),
                );
            };
            self.assignable_place(&root, recv, false)?;
        }
        let mut srcs: Vec<Src> = vec![];
        if let Ty::Ref(m, _) = sig.params[0].1 {
            // 借りる受け手
            let kind = if m { AccKind::Mut } else { AccKind::Shared };
            let place = place_path(strip_paren(recv)).filter(|(r, _)| self.lookup(r).is_some());
            if let Some((_, path)) = &place {
                self.log.truncate(mark);
                self.log_acc(path, kind);
                if m {
                    self.touch(
                        path,
                        true,
                        &format!("`&mut` を受け取るメソッド `{name}` の呼び出し"),
                    );
                }
            }
            srcs = self.borrow_srcs(recv, m, &recv_res, rt0);
        } else {
            // 値で受け取る受け手（`opt.map(..)` など）は移動する
            srcs.extend(recv_res);
            self.consume(recv, rt0)?;
        }
        let ps: Vec<Ty> = sig.params[1..]
            .iter()
            .map(|(_, t)| substitute(t, &m))
            .collect();
        let eff = Eff {
            terms: sig.effects.clone(),
            off: 1,
            ..Eff::default()
        };
        let more = self.args(&ps, args, what, &eff)?;
        srcs.extend(more);
        // `Scope.spawn` は、渡すクロージャに追加の検査が要る（ADR 0026 決定 3）。
        if owner == "Scope" && name == "spawn" {
            let handle = substitute(&sig.ret, &m);
            self.check_spawn(args.first(), None, &handle)?;
        }
        // `RootSlot.start` の `g` と `on_abort` も、起動したルートで走る脱出するクロージャ（ADR 0031 決定 4-1）。
        // 戻り値は `Unit` に限るので、(c) の検査は当たらない。
        if owner == "RootSlot" && name == "start" {
            let marks = std::mem::take(&mut self.last_arg_marks);
            for i in 1..args.len().min(3) {
                let rec = marks.get(i).and_then(|m| m.checked_sub(1));
                self.check_spawn(args.get(i), rec, &Ty::Unit)?;
            }
        }
        self.check_overlap(mark)?;
        let ret = substitute(&sig.ret, &m);
        self.rec_expr(callee, &Ty::Fn(ps.clone(), Box::new(ret.clone()), None));
        let mut all: Vec<Ty> = vec![substitute(&sig.params[0].1, &m)];
        all.extend(ps.iter().cloned());
        self.sig_check(&all, &ret, what);
        self.set_res(&ret, srcs);
        Ok(ret)
    }

    /// 組み込みの `clone(self: &T) -> T` のシグネチャ（ADR 0013 の決定 2）。受け手の型ごとに作る。
    fn clone_sig(&self, rt: &Ty) -> R<Sig> {
        let shown = self.sh(rt);
        match self.shallow(rt) {
            Ty::Var(_) => {
                return self.err(
                    ErrorKind::CannotInfer,
                    "`clone` を呼ぶ式の型が決まっていない（先に型を決める）",
                )
            }
            Ty::Fn(..) => {
                return self.err(
                    ErrorKind::NoSuchMember,
                    "関数の型には `clone` がない（関数の値は引数に渡しても移動しないので、別名を作らずに元の名前を使う）",
                )
            }
            Ty::Named(n, _)
                if matches!(
                    n.as_str(),
                    "Scope" | "TaskHandle" | "LockGuard" | "RootGroup" | "RootSlot"
                ) =>
            {
                return self.err(
                    ErrorKind::NoSuchMember,
                    format!("`{shown}` には `clone` がない（タスクの持ち手・スコープ・ロックの持ち手は複製できない。ADR 0026 決定 3）"),
                )
            }
            _ => {}
        }
        // `std.ui` の型（中身を見せない型と、関数値を持つ入れ物）は複製できない。中に持つ型（構造体・列挙型・組・
        // 標準の入れ物）も同じ（ADR 0040 決定 1。`owns_fd` と同じ再帰）。
        if self.owns_ui(rt, &mut Vec::new()) {
            return self.err(
                ErrorKind::NoSuchMember,
                format!("`{shown}` には `clone` がない（`std.ui` の型・入れ物は、中に持つ型も含めて複製できない。ADR 0040 決定 1）"),
            );
        }
        // fd・容量の一枠・lease を排他所有する値は複製できない。中に持つ型（構造体・列挙型・組・標準の入れ物）も同じ
        // （複製すると 1 つの fd を 2 つの値が所有し、破棄で 2 回閉じる）。
        if self.owns_fd(rt, &mut Vec::new()) {
            return self.err(
                ErrorKind::NoSuchMember,
                format!("`{shown}` には `clone` がない（接続・容量枠・lease の所有は複製できない。ADR 0031 決定 3-1、ADR 0034 決定 5）"),
            );
        }
        if self.holds(rt, Prop::Copyable, 0) == Some(true) {
            return self.err(
                ErrorKind::CloneOfCopyable,
                format!("`{shown}` は `Copyable` なので `clone` は要らない（値として読む位置で複製される）"),
            );
        }
        Ok(Sig {
            generics: vec![],
            trait_bounds: vec![],
            params: vec![("self".into(), Ty::Ref(false, Box::new(rt.clone())))],
            ret: rt.clone(),
            effects_none: true,
            effects: vec![],
            has_self: true,
        })
    }

    /// 型 `t` が、複製できない `std.ui` の型（中身を見せない型と、関数値を持つ入れ物）を値として中に持つか。
    /// 参照の先と関数の型は数えない。`Shared` 等の `clone` は同じ実体を指す（複製しない）ので数えない。
    fn owns_ui(&self, t: &Ty, seen: &mut Vec<String>) -> bool {
        match self.shallow(t) {
            Ty::Named(n, args) => {
                if crate::stdlib::is_ui_value_type(&n)
                    || crate::stdlib::UI_CONTAINERS.contains(&n.as_str())
                {
                    return true;
                }
                if matches!(
                    n.as_str(),
                    "Shared" | "SyncShared" | "Atomic" | "Capacity" | "PgPool"
                ) {
                    return false;
                }
                if args.iter().any(|a| self.owns_ui(a, seen)) {
                    return true;
                }
                if seen.contains(&n) {
                    return false;
                }
                seen.push(n.clone());
                self.component_types(&n, &args)
                    .iter()
                    .any(|c| self.owns_ui(c, seen))
            }
            Ty::Tuple(ts) => ts.iter().any(|x| self.owns_ui(x, seen)),
            _ => false,
        }
    }

    /// 型 `t` が、fd・容量枠・lease を排他所有する標準の型を値として中に持つか。参照の先と関数の型は数えない。
    fn owns_fd(&self, t: &Ty, seen: &mut Vec<String>) -> bool {
        match self.shallow(t) {
            Ty::Named(n, args) => {
                if matches!(self.types.get(&n), Some(TypeDef::Opaque(_)))
                    && matches!(
                        n.as_str(),
                        "ShutdownSignal"
                            | "TcpListener"
                            | "TcpStream"
                            | "TcpClient"
                            | "UdpSocket"
                            | "UdpClient"
                            | "CapacityPermit"
                            | "PgLease"
                    )
                {
                    return true;
                }
                // `Shared`・`SyncShared`・`Atomic` の `clone` は同じ実体を指す（複製しない）ので数えない。
                if matches!(
                    n.as_str(),
                    "Shared" | "SyncShared" | "Atomic" | "Capacity" | "PgPool"
                ) {
                    return false;
                }
                if args.iter().any(|a| self.owns_fd(a, seen)) {
                    return true;
                }
                if seen.contains(&n) {
                    return false;
                }
                seen.push(n.clone());
                self.component_types(&n, &args)
                    .iter()
                    .any(|c| self.owns_fd(c, seen))
            }
            Ty::Tuple(ts) => ts.iter().any(|x| self.owns_fd(x, seen)),
            _ => false,
        }
    }

    fn args(&mut self, params: &[Ty], args: &[Expr], what: &str, eff: &Eff) -> R<Vec<Src>> {
        if params.len() != args.len() {
            return self.err(
                ErrorKind::ArgCount,
                format!(
                    "{what} の引数は {} 個だが、{} 個渡している",
                    params.len(),
                    args.len()
                ),
            );
        }
        let sp = self.span;
        let mut marks: Vec<usize> = Vec::with_capacity(args.len());
        let mut gained: Vec<Atom> = vec![];
        let mut srcs: Vec<Src> = vec![];
        for (i, (p, a)) in params.iter().zip(args).enumerate() {
            let closure = matches!(strip_paren(a), Expr::Closure { .. });
            // 置ける位置の関数の型の引数（列挙型の値の構築子など）に入るクロージャは
            // 呼び出しより長く生きるので、引数の位置のクロージャとして扱わない
            let placed = matches!(self.zonk(p), Ty::Fn(_, _, Some(_)));
            self.defer = closure;
            self.closure_arg = closure && !placed;
            self.ref_ok = matches!(
                a,
                Expr::Unary {
                    op: UnOp::Ref | UnOp::RefMut,
                    ..
                }
            ) && matches!(self.shallow(p), Ty::Ref(..) | Ty::Var(_));
            let t = self.expr_hint(a, Some(p));
            self.defer = false;
            self.closure_arg = false;
            self.ref_ok = false;
            let t = t?;
            if !closure {
                srcs.append(&mut self.res);
            }
            self.res.clear();
            self.span = sp;
            self.fn_value_form(a, &t)?;
            // 値で受け取る引数は移動する（参照の引数は `&x` と書くので場所ではない）
            // 関数の型の引数へ渡す関数の値は、呼び出しの間だけの共有借用（ADR 0013 の決定 3）
            let fn_arg = (matches!(self.shallow(p), Ty::Fn(..))
                && matches!(self.zonk(&t), Ty::Fn(..))
                || is_fn_or_fn_list(p) && is_fn_or_fn_list(&t))
                && matches!(strip_paren(a), Expr::Name(n) if self.lookup(n).is_some());
            if fn_arg {
                if let Expr::Name(n) = strip_paren(a) {
                    self.log_acc(n, AccKind::Shared);
                }
            } else if !matches!(self.shallow(p), Ty::Ref(..)) {
                self.consume(a, &t)?;
            }
            let of_this = eff
                .terms
                .iter()
                .any(|t| matches!(t, EffTerm::Of(j) if *j == i + eff.off));
            let mut arg_ce: Vec<Atom> = vec![];
            if closure {
                arg_ce = std::mem::take(&mut self.last_closure);
                if of_this {
                    gained.extend(arg_ce.iter().cloned());
                }
            } else if of_this {
                gained.extend(self.arg_effects(a, &t, p));
            }
            if !self.coerce(p, &t, a) {
                let hint = if matches!(self.shallow(p), Ty::Ref(..))
                    && !matches!(self.shallow(&t), Ty::Ref(..))
                {
                    "（借用は呼び出しの位置で `&x`・`&mut x` と書く）"
                } else {
                    self.check_hint(p, &t)
                };
                return self
                    .err(
                        self.mismatch_kind(p, &t),
                        format!(
                            "{what} の第 {} 引数は `{}` でなければならないが、`{}` である{hint}",
                            i + 1,
                            self.sh(p),
                            self.sh(&t)
                        ),
                    )
                    .map_err(|e| e.with_expected_actual(self.sh(p), self.sh(&t)));
            }
            // 置ける位置の関数の型の引数に入れる値の検査（効果の順序・とらえ方）
            if let Ty::Fn(_, _, Some(d)) = self.zonk(p) {
                self.check_fn_insert(&d, a, &t, if closure { Some(&arg_ce) } else { None })?;
            }
            marks.push(self.cur_closures.len());
        }
        self.last_arg_marks = marks;
        for t in &eff.terms {
            if let EffTerm::Cat(c) = t {
                self.add_eff(Atom::Cat(c.clone()));
            }
        }
        for a in eff.extra.iter().cloned().chain(gained) {
            self.add_eff(a);
        }
        Ok(srcs)
    }
}

// 索引の「利用側が書く名前」で引ける部品だけを、既存の案内に添える（Issue #1296）。
macro_rules! api_index {
    ($first:literal $(, $other:literal)*) => {
        concat!("。API 索引: docs/api-index/std-index.md（`", $first, "`" $(, "・`", $other, "`")*, "）")
    };
}

impl Ck {
    /// `ns.name` の `ns` が名前空間（またはビルトインの型名）として存在するのに `name` が無いとき、
    /// 存在しないのがメンバーだと示す文面。変数・型と同名なら None（従来の解決に任せる）。
    pub(super) fn missing_member_message(&self, ns: &str, name: &str) -> Option<String> {
        if self.lookup(ns).is_some()
            || self.types.contains_key(ns)
            || self.fns.contains_key(&format!("{ns}.{name}"))
        {
            return None;
        }
        if ns == "String" {
            return member_guidance(ns, name).map(str::to_string);
        }
        let prefix = format!("{ns}.");
        let mut members: Vec<&str> = self
            .fns
            .keys()
            .filter_map(|k| k.strip_prefix(&prefix))
            .filter(|m| !m.contains('.'))
            .collect();
        if members.is_empty() {
            return None;
        }
        members.sort_unstable();
        let list = members
            .iter()
            .map(|m| format!("`{ns}.{m}`"))
            .collect::<Vec<_>>()
            .join("・");
        let index = match (ns, name) {
            ("console", "read_all") => api_index!("console.read_line"),
            _ => "",
        };
        Some(format!(
            "名前空間 `{ns}` に関数 `{name}` は無い（`{ns}` 自体はある）。ある関数: {list}{index}"
        ))
    }
}

/// `Option` の中身を取り出さずに使ったときの案内の結び（U4-2、Issue #1304）。
const OPTION_MATCH_EXAMPLE: &str = "例: docs/recipes/stdin-sum/recipe.md";

impl Ck {
    /// `Option<T>` の値に、中身 `T` のメソッドを呼んだときの案内（U4-2、Issue #1304）。
    /// 中身の型にそのメソッド（受け手のあるもの）があるときだけ、`match` で取り出す直し方を返す（無ければ空）。文面だけで、検査は緩めない。
    fn option_member_hint(&self, tn: &str, targs: &[Ty], name: &str) -> String {
        let [inner] = targs else {
            return String::new();
        };
        if tn != "Option" {
            return String::new();
        }
        let inner = match self.zonk(inner) {
            Ty::Ref(_, t) => *t,
            t => t,
        };
        let inner_tn = match &inner {
            Ty::Named(n, _) => n.clone(),
            Ty::Str => "String".to_string(),
            Ty::Int => "Int".to_string(),
            Ty::Float => "Float".to_string(),
            Ty::Bool => "Bool".to_string(),
            _ => return String::new(),
        };
        // 受け手のない型関数（`List.new` など）は、取り出しても `x.name(...)` とは呼べないので案内しない。
        if !self
            .methods
            .get(&(inner_tn, name.to_string()))
            .is_some_and(|s| s.has_self)
        {
            return String::new();
        }
        format!(
            "。`{name}` は中身の `{}` のメソッドなので、`match` で `Option.Some(x)` の腕から中身を取り出してから `x.{name}(...)` と呼ぶ（`Option.None` の腕も書く。{OPTION_MATCH_EXAMPLE}）",
            show(&inner)
        )
    }

    /// 性質 `prop` の要る所に `Option<T>` を渡し、中身 `T` はその性質を持つときの案内（U4-2、Issue #1304）。
    /// 今は `Displayable`（`console.log` など）だけ。当たらなければ空。文面だけで、検査は緩めない。
    pub(super) fn option_prop_hint(&self, ty: &Ty, prop: Prop) -> String {
        if prop != Prop::Displayable {
            return String::new();
        }
        let Ty::Named(n, args) = self.zonk(ty) else {
            return String::new();
        };
        let [inner] = args.as_slice() else {
            return String::new();
        };
        if n != "Option" || self.holds(inner, prop, 0) != Some(true) {
            return String::new();
        }
        format!(
            "。中身の `{}` を使うには、`match` で `Option.Some(x)` の腕から取り出してから渡す（`Option.None` の腕も書く。{OPTION_MATCH_EXAMPLE}）",
            show(inner)
        )
    }
}

/// 無い関数・メソッドを呼んだとき、直し方を示す案内（`len_guidance` と同じ形:
/// 「`型` に `名前` は無い。…」）。案内は診断の文面だけで、検査は緩めない。
pub(crate) fn member_guidance(tn: &str, name: &str) -> Option<&'static str> {
    match (tn, name) {
        (_, "len") => len_guidance(tn),
        ("String", "new") => Some(
            "`String` に `new` は無い。空文字列は `\"\"`（文字列リテラル）、文字列は `\"…\"` で書く",
        ),
        ("Path", "from") => Some(concat!(
            "`Path` に `from` は無い。文字列から作るには `Path.new(&s)`（`s` は `String`）",
            api_index!("Path.new")
        )),
        ("List", "first") => Some(concat!(
            "`List` に `first` は無い。先頭の要素は `get(0)`（`Option<&T>`。空なら `None`）",
            api_index!("List.get")
        )),
        ("Option", "unwrap" | "expect") => Some(concat!(
            "`Option` に `unwrap`・`expect` は無い。値の取り出しは `match`、既定値があるなら `unwrap_or`",
            api_index!("Option.unwrap_or")
        )),
        ("Result", "unwrap" | "expect") => Some(concat!(
            "`Result` に `unwrap`・`expect` は無い。値の取り出しは `match`、既定値があるなら `unwrap_or`",
            api_index!("Result.unwrap_or")
        )),
        _ => None,
    }
}

fn len_guidance(tn: &str) -> Option<&'static str> {
    match tn {
        "String" => Some(concat!(
            "`String` に `len` は無い。文字数は `char_count`、バイト数は `byte_len`",
            api_index!("String.char_count", "String.byte_len")
        )),
        "Bytes" => Some(concat!(
            "`Bytes` に `len` は無い。バイト数は `byte_len`",
            api_index!("Bytes.byte_len")
        )),
        "Secret" => Some(concat!(
            "`Secret` に `len` は無い。バイト数は `byte_len`",
            api_index!("Secret.byte_len")
        )),
        _ => None,
    }
}
