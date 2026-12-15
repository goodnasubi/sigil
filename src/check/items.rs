use std::collections::{HashMap, HashSet};

use crate::ast::*;
use crate::error::{Error, ErrorKind, Span};

use super::types::{contains_param, show, Prop, Ty, TypeDef};
use super::util::collect_calls_block;
use super::{std_heads, Ck, Pos, PRELUDE_TYPES, PRELUDE_VALUES, R};
use crate::stdlib::embedded::is_embedded_name;

fn item_is_embedded(i: &Item) -> bool {
    match i {
        Item::Type(t) => is_embedded_name(&t.name),
        Item::Struct(s) => is_embedded_name(&s.name),
        Item::Enum(e) => is_embedded_name(&e.name),
        Item::Fn(f) => is_embedded_name(&f.name),
        Item::Trait(t) => is_embedded_name(&t.name),
        Item::Global(g) => is_embedded_name(&g.name),
        Item::Properties(p) => is_embedded_name(&p.type_name),
        Item::Impl(im) => {
            matches!(&im.ty, Type::Path { path, .. } if is_embedded_name(&path.join(".")))
        }
        Item::ImplFor(im) => {
            is_embedded_name(&im.trait_name)
                || matches!(&im.ty, Type::Path { path, .. } if is_embedded_name(&path.join(".")))
        }
    }
}

impl Ck {
    pub(super) fn run(&mut self, file: &File) -> R<()> {
        // 0. モジュールの宣言（ADR 0016 の決定 3・6 の補足。名前の予約が許可より先）
        self.span = file.module.span;
        let mname = file.module.name.join(".");
        if !self.embedded
            && file
                .module
                .name
                .first()
                .is_some_and(|h| std_heads().contains(&h.as_str()))
        {
            return self.err(
                ErrorKind::ReservedModuleName,
                format!("モジュール名 `{mname}` は標準ライブラリの名前（`std`・`raw`・`fs`・`console` で始まる名前は利用者は使えない）"),
            );
        }
        // 公開のシグネチャが非公開の型を名指ししない（ADR 0021 の決定 4）。
        // 結合後の再検査（`typed_with`）では、既にモジュール単位で検査済みの埋め込み項目（`std.*`）を除外し、
        // 埋め込み側が使う標準の型名（`Secret` など）と入口モジュールの非公開の同名型が混同されないようにする。
        let non_embedded = File {
            module: file.module.clone(),
            uses: file.uses.clone(),
            items: file
                .items
                .iter()
                .filter(|i| !item_is_embedded(i))
                .cloned()
                .collect(),
            origins: vec![],
        };
        if let Some((span, msg)) = crate::project::private_in_public(&non_embedded) {
            self.span = span;
            return self.err(ErrorKind::PrivateInPublic, msg);
        }
        self.home_types = super::home_types(self.embedded, &mname);
        let externs = self.externs.clone();
        let all: Vec<&Item> = externs.iter().chain(file.items.iter()).collect();
        if self.base_module && !self.embedded && !self.allowed_base.contains(&mname) {
            return self.err(
                ErrorKind::TrustBaseNotAllowed,
                format!("モジュール `{mname}` は `trust base` を宣言しているが、許可がない（検査・実行・組み立ての呼び出しに `--trust-base {mname}` を付ける。許可は人間が決める）"),
            );
        }
        // 1. 型の名前と型引数
        let mut names: HashSet<String> = HashSet::new();
        // 最初に宣言された位置（二重宣言の診断が、一つ目の位置も示すため。U1-1）。
        let mut first_at: HashMap<String, Span> = HashMap::new();
        let mut shells: Vec<(String, TypeDef)> = vec![];
        for item in &all {
            let (name, span, generics, shell) = match item {
                Item::Type(t) => (Some(&t.name), t.span, &[][..], TypeDef::Alias(Ty::Unit)),
                Item::Struct(s) => (
                    Some(&s.name),
                    s.span,
                    &s.generics[..],
                    TypeDef::Struct {
                        params: vec![],
                        fields: vec![],
                    },
                ),
                Item::Enum(e) => (
                    Some(&e.name),
                    e.span,
                    &e.generics[..],
                    TypeDef::Enum {
                        params: vec![],
                        variants: vec![],
                    },
                ),
                Item::Fn(f) => (None, f.span, &f.generics[..], TypeDef::Alias(Ty::Unit)),
                Item::Impl(i) => (None, i.span, &i.generics[..], TypeDef::Alias(Ty::Unit)),
                // トレイトは上の 0' で止まるのでここには来ない。型の同一性としては名前を持つ（ADR 0022 の決定 1）。
                Item::Trait(t) => (Some(&t.name), t.span, &[][..], TypeDef::Alias(Ty::Unit)),
                Item::ImplFor(i) => (None, i.span, &i.generics[..], TypeDef::Alias(Ty::Unit)),
                Item::Global(g) => (None, g.span, &[][..], TypeDef::Alias(Ty::Unit)),
                Item::Properties(p) => (None, p.span, &[][..], TypeDef::Alias(Ty::Unit)),
            };
            self.span = span;
            let Some(n) = name else { continue };
            // `std.os.net`・`std.http` 自身の検査では、その型（表が中身を見せない型として先に登録したもの）の実体の宣言を許す。
            let home_decl = self.home_types.contains(&n.as_str());
            if !home_decl
                && (PRELUDE_TYPES.contains(&n.as_str())
                    || PRELUDE_VALUES.iter().any(|(v, _)| v == n))
            {
                return self.err(
                    ErrorKind::DuplicateDefinition,
                    format!("`{n}` は標準の前置きの名前なので、型の名前に使えない"),
                );
            }
            if !names.insert(n.clone()) {
                let first = first_at.get(n.as_str()).copied();
                return self
                    .err(
                        ErrorKind::DuplicateDefinition,
                        format!("型 `{n}` が二重に宣言されている{}", first_decl_note(first)),
                    )
                    .map_err(|e| with_first(e, first));
            }
            first_at.insert(n.clone(), span);
            let (gs, _) = self.generics(generics, false, false)?;
            let params: Vec<String> = gs.into_iter().map(|(n, _)| n).collect();
            let shell = match shell {
                TypeDef::Struct { fields, .. } => TypeDef::Struct { params, fields },
                TypeDef::Enum { variants, .. } => TypeDef::Enum { params, variants },
                other => other,
            };
            shells.push((n.clone(), shell));
        }
        // 型の名前を先に仮登録（互いに参照できるように）
        for (n, d) in shells {
            self.types.insert(n, d);
        }
        // 2. 型の中身
        for item in &all {
            self.own_gate = file.items.iter().any(|x| std::ptr::eq(x, *item));
            match item {
                Item::Type(t) => {
                    self.span = t.span;
                    let base = self.resolve(&t.base, Pos::Base)?;
                    if self.contains_bad_base(&base) {
                        return self.err(
                            ErrorKind::RefinementBase,
                            format!(
                                "篩型 `{}` の基の型 `{}` は、篩型・参照・関数の型を含まない型でなければならない",
                                t.name,
                                show(&base)
                            ),
                        );
                    }
                    self.types.insert(t.name.clone(), TypeDef::Alias(base));
                }
                Item::Struct(s) => {
                    self.span = s.span;
                    self.tparams = s.generics.iter().map(|g| g.name.clone()).collect();
                    let mut fields = vec![];
                    let mut seen = HashSet::new();
                    for f in &s.fields {
                        if !seen.insert(f.name.clone()) {
                            return self.err(
                                ErrorKind::DuplicateDefinition,
                                format!("フィールド `{}` が二重にある", f.name),
                            );
                        }
                        // 埋め込みモジュール由来の型（`std.http` の `HttpConn` が `TcpStream` を持つ）の中身には、入口の `targets` に
                        // `bare` があっても「核のモジュールでの OS 層の項目の使用」の規則をかけない（`check_fn_origin` と同じ理由）。
                        let core = self.core;
                        if is_embedded_name(&s.name)
                            || crate::stdlib::HTTP_TYPES.contains(&s.name.as_str())
                            || crate::stdlib::WEB_TYPES.contains(&s.name.as_str())
                            || crate::stdlib::PG_TYPES.contains(&s.name.as_str())
                        {
                            self.core = false;
                        }
                        let ty = self.resolve(&f.ty, Pos::Placed);
                        self.core = core;
                        fields.push((f.name.clone(), ty?));
                    }
                    self.tparams.clear();
                    let params = s.generics.iter().map(|g| g.name.clone()).collect();
                    self.types
                        .insert(s.name.clone(), TypeDef::Struct { params, fields });
                }
                Item::Enum(e) => {
                    self.span = e.span;
                    self.tparams = e.generics.iter().map(|g| g.name.clone()).collect();
                    let mut variants = vec![];
                    let mut seen = HashSet::new();
                    for v in &e.variants {
                        if !seen.insert(v.name.clone()) {
                            return self.err(
                                ErrorKind::DuplicateDefinition,
                                format!("値 `{}` が二重にある", v.name),
                            );
                        }
                        let mut ts = vec![];
                        for t in &v.fields {
                            ts.push(self.resolve(t, Pos::Placed)?);
                        }
                        variants.push((v.name.clone(), ts));
                    }
                    self.tparams.clear();
                    let params = e.generics.iter().map(|g| g.name.clone()).collect();
                    self.types
                        .insert(e.name.clone(), TypeDef::Enum { params, variants });
                }
                _ => {}
            }
        }
        self.own_gate = false;
        // 3. 再帰する型（ADR 0013 補遺。輪を通らない腕のある列挙型だけ書ける）
        let founded = self.well_founded();
        for item in &file.items {
            let (name, span) = match item {
                Item::Struct(s) => (&s.name, s.span),
                Item::Enum(e) => (&e.name, e.span),
                _ => continue,
            };
            self.span = span;
            if !founded.contains(name) && self.reaches(name, name, &mut HashSet::new()) {
                return self.err(
                    ErrorKind::RecursiveType,
                    format!(
                        "型 `{name}` が自分自身を含んでいて、値を作り始められない（再帰する型は、輪を通らない腕を持つ列挙型を経由して書く）"
                    ),
                );
            }
        }
        // 4. 関数とメソッドのシグネチャ
        self.register_std()?;
        self.register_raw()?;
        self.register_primitives()?;
        let n_externs = self.externs.len();
        for (idx, item) in all.iter().enumerate() {
            self.own_gate = idx >= n_externs;
            match item {
                Item::Fn(f) => {
                    self.span = f.span;
                    // 埋め込み標準モジュール（`std.*`）の自由関数は、標準ライブラリの
                    // 表が先に登録した宣言の「実体」であることがある（二重宣言では
                    // ない。ADR 0024、PR 6-1c: `sha256` は表で利用者へ見せ、実体は
                    // `std.crypto` が持つ。メソッドについての同じ扱いは
                    // `register_impl` にある）。置き換えを許すのは埋め込みモジュール
                    // の検査のときだけに限る。
                    if self.fns.contains_key(&f.name) && !self.embedded {
                        let first = all[..idx].iter().find_map(|i| match i {
                            Item::Fn(g) if g.name == f.name => Some(g.span),
                            _ => None,
                        });
                        return self
                            .err(
                                ErrorKind::DuplicateDefinition,
                                format!(
                                    "関数 `{}` が二重に宣言されている{}",
                                    f.name,
                                    first_decl_note(first)
                                ),
                            )
                            .map_err(|e| with_first(e, first));
                    }
                    // 埋め込みモジュールの関数のシグネチャには、入口の `targets` の `bare` による OS 層の項目の規則をかけない
                    // （`std.http.conn` が `TcpStream` を受ける。`check_fn_origin` と同じ理由）。
                    let core = self.core;
                    if is_embedded_name(&f.name) {
                        self.core = false;
                    }
                    let sig = self.signature(f, None, &[], &[], false);
                    self.core = core;
                    let sig = sig?;
                    self.fns.insert(f.name.clone(), sig);
                }
                Item::Global(g) => {
                    self.span = g.span;
                    if !self.base_module && !is_embedded_name(&g.name) {
                        return self.err(
                            ErrorKind::GlobalOutsideTrustBase,
                            format!(
                                "大域変数 `{}` が宣言されているが、このモジュールは `trust base` ではない（大域状態は `trust base` のモジュールでのみ宣言できる。ADR 0025 の決定 2）",
                                g.name
                            ),
                        );
                    }
                    if self.globals.contains_key(&g.name) {
                        let first = all[..idx].iter().find_map(|i| match i {
                            Item::Global(h) if h.name == g.name => Some(h.span),
                            _ => None,
                        });
                        return self
                            .err(
                                ErrorKind::DuplicateDefinition,
                                format!(
                                    "大域変数 `{}` が二重に宣言されている{}",
                                    g.name,
                                    first_decl_note(first)
                                ),
                            )
                            .map_err(|e| with_first(e, first));
                    }
                    let ty = self.resolve(&g.ty, Pos::Placed)?;
                    self.globals.insert(g.name.clone(), (ty, g.is_mut));
                }
                Item::Properties(p) => {
                    self.span = p.span;
                    if !self.base_module && !is_embedded_name(&p.type_name) {
                        return self.err(
                            ErrorKind::PropertiesOutsideTrustBase,
                            format!(
                                "性質の手付け `properties {}` が宣言されているが、このモジュールは `trust base` ではない（性質の手付けは `trust base` のモジュールでのみ宣言できる。ADR 0026 の決定 2・ADR 0016 の決定 7）",
                                p.type_name
                            ),
                        );
                    }
                    // 対象の型はこのモジュールで宣言された型であること
                    if !names.contains(&p.type_name)
                        && !PRELUDE_TYPES.contains(&p.type_name.as_str())
                    {
                        return self.err(
                            ErrorKind::UnknownType,
                            format!(
                                "性質の手付けの対象の型 `{}` がこのモジュールで見つからない（手付けは対象の型を宣言したモジュールの中でのみ書ける。ADR 0026 の決定 2）",
                                p.type_name
                            ),
                        );
                    }
                    for prop_name in &p.properties {
                        let prop = match prop_name.as_str() {
                            "Sendable" => Prop::Sendable,
                            "Shareable" => Prop::Shareable,
                            other => {
                                return self.err(
                                    ErrorKind::UnknownProperty,
                                    format!("手付けできる性質は `Sendable` と `Shareable` だけである（見つかったのは `{other}`。ADR 0026 の決定 2）"),
                                );
                            }
                        };
                        self.manual_properties.push((p.type_name.clone(), prop));
                    }
                }
                Item::Impl(i) => {
                    // 埋め込みの型に付くシグネチャも、自由関数と同じく元モジュールの出力先で検査済み。
                    let core = self.core;
                    if matches!(&i.ty, Type::Path { path, .. } if is_embedded_name(&path.join(".")))
                    {
                        self.core = false;
                    }
                    let r = self.register_impl(i, idx >= n_externs, false);
                    self.core = core;
                    r?;
                }
                _ => {}
            }
        }
        self.own_gate = false;
        // 4.5. トレイトと、その実装（ADR 0022 決定 2）。取り込んだ実装は登録だけをし、
        // 置き場所・適合の検査は、それを書いたモジュールの検査で済んでいるものとして扱う。
        for item in &all {
            if let Item::Trait(t) = item {
                self.own_gate = file.items.iter().any(|x| std::ptr::eq(x, *item));
                self.register_trait(t)?;
            }
        }
        self.own_gate = false;
        for (idx, item) in all.iter().enumerate() {
            if let Item::ImplFor(i) = item {
                // 同じ実装が複数の `use` の経路で届いても、登録は 1 回だけ（二重の実装ではない）。
                if self
                    .impl_index
                    .contains_key(&(i as *const ImplForDecl as usize))
                {
                    continue;
                }
                self.own_gate = idx >= n_externs;
                self.register_impl_for(i, idx >= n_externs)?;
            }
        }
        self.build_scc(file);
        // 5. 篩型の条件と関数の本体。宣言ごとに独立に検査する（シグネチャ・型・大域変数は上で登録済みで、
        // 本体の検査はそれだけを読む）。`all_errors` のときは、誤りのあった宣言を飛ばして続け、宣言ごとに最大 1 件を
        // 集める（件数は `MAX_DIAGNOSTICS` まで。ADR 0019 の追記 U1-4）。そうでなければ最初の誤りで止まる。
        let mut errs: Vec<Error> = vec![];
        for item in &file.items {
            if let Err(mut e) = self.check_item(item) {
                if !self.all_errors {
                    return Err(e);
                }
                // `impl` の中の関数ごとの誤りは、先頭にまとまって届く（1 つずつに開く）。
                let rest = e.take_more();
                for x in std::iter::once(e).chain(rest) {
                    // 同じ原因（種類・位置・文面が同じ）の診断は重ねない。
                    if !errs.iter().any(|y| same_diagnostic(y, &x)) {
                        errs.push(x);
                    }
                }
                if errs.len() >= MAX_DIAGNOSTICS {
                    errs.truncate(MAX_DIAGNOSTICS);
                    break;
                }
            }
        }
        self.item_embedded = false;
        self.own_gate = false;
        if errs.is_empty() {
            return Ok(());
        }
        let first = errs.remove(0);
        Err(first.with_more(errs))
    }

    /// 篩型の条件・大域変数・関数の本体 1 つ分の検査（宣言の単位。`run` の 5）。
    fn check_item(&mut self, item: &Item) -> R<()> {
        // 前の項目の値を引き継がない（利用者のコードにだけサーバー専用の型の検査をかける）。
        self.own_gate = true;
        match item {
            Item::Type(t) => self.check_refinement(t)?,
            Item::Global(g) => self.check_global(g)?,
            Item::Fn(f) => {
                self.item_embedded = is_embedded_name(&f.name);
                self.own_gate = !self.item_embedded;
                let sig = self.fns[&f.name].clone();
                self.check_fn_origin(f, &sig)?;
            }
            Item::Impl(i) => {
                self.item_embedded =
                    matches!(&i.ty, Type::Path { path, .. } if is_embedded_name(&path.join(".")));
                self.own_gate = !self.item_embedded;
                self.tparams = i.generics.iter().map(|g| g.name.clone()).collect();
                let r = self.resolve(&i.ty, Pos::Other);
                self.tparams.clear();
                let Ok(Ty::Named(tn, _)) = r else {
                    return Ok(());
                };
                // 1 つの `impl` の中でも、関数ごとに独立（宣言の単位は関数）。
                let mut errs: Vec<Error> = vec![];
                for f in &i.fns {
                    let sig = self.methods[&(tn.clone(), f.name.clone())].clone();
                    if let Err(e) = self.check_fn_origin(f, &sig) {
                        if !self.all_errors {
                            return Err(e);
                        }
                        errs.push(e);
                    }
                }
                return merge_errors(errs);
            }
            Item::ImplFor(i) => {
                let Some(&idx) = self.impl_index.get(&(i as *const ImplForDecl as usize)) else {
                    return Ok(());
                };
                let imp = self.trait_impls[idx].clone();
                self.item_embedded = is_embedded_name(&i.trait_name)
                    || matches!(&i.ty, Type::Path { path, .. } if is_embedded_name(&path.join(".")));
                self.own_gate = !self.item_embedded;
                let mut errs: Vec<Error> = vec![];
                for f in &i.fns {
                    let sig = imp
                        .fns
                        .iter()
                        .find(|(d, _)| d.name == f.name)
                        .map(|(_, s)| s.clone())
                        .expect("登録済みの実装の関数");
                    if let Err(e) = self.check_fn_origin(f, &sig) {
                        if !self.all_errors {
                            return Err(e);
                        }
                        errs.push(e);
                    }
                }
                return merge_errors(errs);
            }
            _ => {}
        }
        Ok(())
    }

    /// `check_fn`。埋め込みモジュール由来の関数（確保器 `std.os.alloc` など。結合後の名前が `std.` 始まり）には、
    /// 入口の `targets` に `bare` があっても「核のモジュールでの OS 層の項目の使用」の規則（`OsItemInCore`）をかけない。
    /// 確保器は出力先のプラットフォーム層が与えるもので、利用者のモジュールの検査の対象ではない
    /// （ADR 0025 補足 C-2）。埋め込みモジュール自身の検査は、自分の `targets`（`server`）で通常どおり行う。
    ///
    /// 同じ理由で、効果の実行対象の照合（`EffectTarget`。`match_effects`）も、埋め込み由来の関数では入口の `targets` を
    /// 空にして外す（補足 C-2・補足 J）。結合後の検査は入口の `targets` で全項目を照合するが、暗黙に結ばれる
    /// `std.os.console` などのプラットフォーム層は、実体を出力先が与えるので入口の `targets` の対象ではない。
    /// 埋め込みモジュール自身の `targets` での照合は、読み込み時の `check_module_embedded` が既に行っている。
    /// 利用者の関数（`item_embedded` でないもの）への照合は従来どおり行う。
    fn check_fn_origin(&mut self, f: &FnDecl, sig: &crate::check::Sig) -> R<()> {
        let core = self.core;
        let targets = if self.item_embedded {
            self.core = false;
            std::mem::take(&mut self.targets)
        } else {
            Vec::new()
        };
        let r = self.check_fn(f, sig);
        self.core = core;
        if self.item_embedded {
            self.targets = targets;
        }
        r
    }

    /// 多相再帰の拒否（ADR 0022 決定 2）: 循環する総称の関数どうしの呼び出しで、呼ぶ側の型引数を
    /// 真に含む型を型引数に渡していたら、その呼び出しの位置でエラーにする。
    pub(super) fn poly_check(&mut self, m: &HashMap<String, Ty>, callee: &str) -> R<()> {
        let (Some(&a), Some(&b)) = (self.scc.get(&self.cur_fn), self.scc.get(callee)) else {
            return Ok(());
        };
        if a != b {
            return Ok(());
        }
        for t in m.values() {
            let z = self.zonk(t);
            if self
                .tparams
                .iter()
                .any(|p| contains_param(&z, p) && z != Ty::Param(p.clone()))
            {
                return self.err(
                    ErrorKind::PolymorphicRecursion,
                    format!(
                        "関数 `{}` から `{callee}` を呼ぶときに、型引数を真に含む型 `{}` を渡している（多相再帰は書けない。単相化が止まらなくなる）",
                        self.cur_fn,
                        show(&z)
                    ),
                );
            }
        }
        Ok(())
    }

    /// 循環する総称の関数の強連結成分を作る（名前で引く。メソッドとトレイトの関数も名前でまとめる）。
    fn build_scc(&mut self, file: &File) {
        let mut generic: HashSet<&str> = HashSet::new();
        let mut bodies: Vec<(&str, &Block, bool)> = vec![];
        for item in &file.items {
            match item {
                Item::Fn(f) => {
                    let g = !f.generics.is_empty();
                    if g {
                        generic.insert(f.name.as_str());
                    }
                    bodies.push((f.name.as_str(), &f.body, g));
                }
                Item::Impl(i) => {
                    let g = !i.generics.is_empty();
                    for f in &i.fns {
                        let gf = g || !f.generics.is_empty();
                        if gf {
                            generic.insert(f.name.as_str());
                        }
                        bodies.push((f.name.as_str(), &f.body, gf));
                    }
                }
                Item::ImplFor(i) => {
                    let g = !i.generics.is_empty();
                    for f in &i.fns {
                        let gf = g || !f.generics.is_empty();
                        if gf {
                            generic.insert(f.name.as_str());
                        }
                        bodies.push((f.name.as_str(), &f.body, gf));
                    }
                }
                _ => {}
            }
        }
        let mut edges: HashMap<String, HashSet<String>> = HashMap::new();
        for (name, body, g) in &bodies {
            if !g {
                continue;
            }
            let mut called = vec![];
            collect_calls_block(body, &mut called);
            for c in called {
                if generic.contains(c.as_str()) {
                    edges.entry(name.to_string()).or_default().insert(c);
                }
            }
        }
        // 到達可能性で強連結成分に分ける（総称の関数の数は小さい）。
        let nodes: Vec<&str> = generic.iter().copied().collect();
        let reach = |from: &str, edges: &HashMap<String, HashSet<String>>| -> HashSet<String> {
            let mut seen = HashSet::new();
            let mut work: Vec<String> = edges
                .get(from)
                .map(|s| s.iter().cloned().collect())
                .unwrap_or_default();
            while let Some(n) = work.pop() {
                if seen.insert(n.clone()) {
                    if let Some(s) = edges.get(&n) {
                        work.extend(s.iter().cloned());
                    }
                }
            }
            seen
        };
        let reaches: HashMap<&str, HashSet<String>> =
            nodes.iter().map(|n| (*n, reach(n, &edges))).collect();
        let mut comp: HashMap<String, usize> = HashMap::new();
        let mut next = 0usize;
        for &n in &nodes {
            if !reaches[n].contains(n) {
                continue; // 循環していない
            }
            if comp.contains_key(n) {
                continue;
            }
            for &m in &nodes {
                if reaches[n].contains(m) && reaches[m].contains(n) {
                    comp.insert(m.to_string(), next);
                }
            }
            next += 1;
        }
        self.scc = comp;
    }
}

/// 大域変数の初期化式が定数式か（ADR 0025 補足 A-1）。
/// 整数・真偽値の字句（整数は負号つきも可）、それだけからなる構造体・組、`raw.addr_null()` だけ。
/// 違えば、理由（不適格な式の種類）を返す。
fn global_const_violation(e: &Expr) -> Option<&'static str> {
    match e {
        Expr::Int(_) | Expr::Bool(_) => None,
        Expr::Paren(x) => global_const_violation(x),
        Expr::Unary {
            op: UnOp::Neg,
            expr,
        } if matches!(**expr, Expr::Int(_)) => None,
        Expr::Tuple(xs) => xs.iter().find_map(global_const_violation),
        Expr::StructLit { fields, .. } => {
            fields.iter().find_map(|(_, x)| global_const_violation(x))
        }
        Expr::Call { callee, args } if args.is_empty() => match &**callee {
            Expr::Field { expr, name }
                if name == "addr_null" && matches!(&**expr, Expr::Name(ns) if ns == "raw") =>
            {
                None
            }
            _ => Some("関数の呼び出し"),
        },
        Expr::Call { .. } => Some("関数の呼び出し"),
        Expr::Float(_) => Some("浮動小数点数の字句"),
        Expr::Str(_) => Some("文字列の字句"),
        Expr::Name(_) => Some("名前の参照"),
        Expr::Unary { .. } | Expr::Binary { .. } => Some("演算"),
        Expr::Field { .. } => Some("フィールドの参照"),
        Expr::Match { .. } => Some("`match`"),
        Expr::Closure { .. } => Some("クロージャ"),
        Expr::Try(_) => Some("`?`"),
        Expr::Old(_) | Expr::Result | Expr::SelfValue => Some("契約の式にだけ書ける形"),
    }
}

impl Ck {
    /// 大域に置ける型か。`Copyable` な葉（`Int`・`Bool`・`Addr` など）と、それだけからなる組・構造体
    /// （構造体は一般には `Copyable` でないが、欄がすべて大域に置ける型なら置ける。ADR 0025 補足 A-1）。
    fn global_type_ok(&self, t: &Ty, depth: u32) -> bool {
        if depth > 32 {
            return false;
        }
        match self.shallow(t) {
            Ty::Tuple(ts) => ts.iter().all(|x| self.global_type_ok(x, depth + 1)),
            Ty::Named(n, args) if matches!(self.types.get(&n), Some(TypeDef::Struct { .. })) => {
                self.component_types(&n, &args)
                    .iter()
                    .all(|x| self.global_type_ok(x, depth + 1))
            }
            other => self.holds(&other, Prop::Copyable, 0) == Some(true),
        }
    }

    /// 大域変数の型と初期化式の検査（ADR 0025 補足 A-1）。直前の関数の検査の状態は引き継がない。
    fn check_global(&mut self, g: &GlobalDecl) -> R<()> {
        self.span = g.span;
        let (expected_ty, _) = self.globals[&g.name].clone();
        if !self.global_type_ok(&expected_ty, 0) {
            return self.err(
                ErrorKind::GlobalNotCopyable,
                format!(
                    "大域変数 `{}` の型 `{}` は `Copyable` でない（大域に置けるのは `Int`・`Bool`・`Addr` と、それだけからなる構造体・組。ADR 0025 補足 A-1）",
                    g.name,
                    self.sh(&expected_ty)
                ),
            );
        }
        if let Some(what) = global_const_violation(&g.init) {
            return self.err(
                ErrorKind::GlobalInitNotConst,
                format!(
                    "大域変数 `{}` の初期化式に定数式でない{what}がある（初期化式は整数・真偽値の字句、それだけからなる構造体・組、`raw.addr_null()` に限る。ADR 0025 補足 A-1）",
                    g.name
                ),
            );
        }
        // 関数の検査の状態を持ち越さない。`raw.addr_null()` だけは `unchecked` の外でも書ける特例。
        self.begin();
        self.scopes = vec![HashMap::new()];
        self.env.clear();
        self.tparams.clear();
        self.cur_fn.clear();
        self.raw_used.clear();
        self.raw_delegated = false;
        self.raw_fn = true;
        let init_ty = self.expr(&g.init);
        self.raw_fn = false;
        self.raw_used.clear();
        let init_ty = init_ty?;
        if !self.coerce(&expected_ty, &init_ty, &g.init) {
            return self.err(
                ErrorKind::TypeMismatch,
                format!(
                    "大域変数 `{}` の初期化式の型は `{}` でなければならないが、`{}` である",
                    g.name,
                    self.sh(&expected_ty),
                    self.sh(&init_ty)
                ),
            );
        }
        self.finish()
    }
}

/// 二重宣言の診断に、一つ目の宣言の位置を関連位置の欄（`related`）として足す。
fn with_first(e: Error, first: Option<Span>) -> Error {
    match first {
        Some(sp) => e.with_related(sp, "最初の宣言"),
        None => e,
    }
}

/// 二重宣言の診断に足す、一つ目の宣言の位置（行:列）。この項目の中に見つからなければ（取り込んだ宣言など）何も足さない。
fn first_decl_note(first: Option<Span>) -> String {
    match first {
        Some(sp) if sp.line > 0 => format!("（最初の宣言は {}:{}）", sp.line, sp.col),
        _ => String::new(),
    }
}

/// 1 回の検査で返す診断の件数の上限（ADR 0019 の追記 U1-4）。誤りが多いファイルで、出力が長くなりすぎず、
/// 連鎖で見当違いの診断が増える余地も限る。
pub(super) const MAX_DIAGNOSTICS: usize = 10;

/// 種類・位置・文面が同じ診断か（同じ原因を重ねて返さない）。
fn same_diagnostic(a: &Error, b: &Error) -> bool {
    a.kind == b.kind && a.span == b.span && a.message == b.message
}

/// 複数の診断を、先頭に残りをまとめた 1 つの `Err` にする（無ければ `Ok`）。
fn merge_errors(mut errs: Vec<Error>) -> R<()> {
    if errs.is_empty() {
        return Ok(());
    }
    let first = errs.remove(0);
    Err(first.with_more(errs))
}
