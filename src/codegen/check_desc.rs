//! 篩型の検査の記述子の木の作り方（JS 出力の `entry_check_desc` と Wasm 出力の `entry_check::Chk` が共有する。Issue #937）。
//!
//! 型の元の宣言（篩型は SIR で基底型に消えるので宣言が要る）と対応する SIR の型を一緒に辿り、篩型のところに検査の関数と基底型の
//! 記述子を持つ木を作る。木の辿り方（宣言の照合・型引数の置換・`Option`／`Result` の腕の順・重複の除去）はここで 1 つにし、
//! 出力の書式（JS の object リテラルか、JSON か）と篩型の節の中身（検査の関数の指し方）だけを `Fmt` が受け持つ。

use super::js::{collect_refined, decl_match, subst_ty, EntryAst};
use crate::ast::Type;
use crate::ir::*;
use std::collections::{HashMap, HashSet};

/// 出力の書式。子の根の番号は文字列で渡す（検査が要らない子は `-1`）。
pub(crate) trait Fmt {
    /// 篩型の節。`inner` は基底型の検査の根、`sir` は篩型の値の SIR の型（基底型）。
    fn refined(&mut self, name: &str, inner: &str, sir: &Ty) -> String;
    fn list(&mut self, e: &str) -> String;
    fn strukt(&mut self, es: &[String]) -> String;
    fn enum_(&mut self, vs: &[Vec<String>]) -> String;
    fn tuple(&mut self, es: &[String]) -> String;
    fn leaf(&mut self) -> String;
}

/// 検査の記述子の表（同じ型と SIR の型の組は 1 つにまとめる）。
#[derive(Default)]
pub(crate) struct Table {
    pub descs: Vec<String>,
    idx: HashMap<String, usize>,
}

fn root(x: Option<usize>) -> String {
    x.map_or_else(|| "-1".to_string(), |x| x.to_string())
}

fn sir_variants(p: &Program, sir: &Ty) -> Vec<Vec<Ty>> {
    match sir {
        Ty::Adt(id) => match &p.types[*id].kind {
            TypeKind::Enum { variants } => variants.iter().map(|v| v.fields.clone()).collect(),
            _ => vec![],
        },
        _ => vec![],
    }
}

impl Table {
    /// 型 `t`（元の宣言）の検査の記述子の番号。篩型を含まなければ `None`。`sir` は対応する SIR の型。
    pub(crate) fn desc<F: Fmt>(
        &mut self,
        ea: &EntryAst,
        p: &Program,
        f: &mut F,
        t: &Type,
        sir: &Ty,
    ) -> Option<usize> {
        let mut names = vec![];
        collect_refined(ea, t, &mut HashSet::new(), &mut names, &mut Vec::new());
        if names.is_empty() {
            return None;
        }
        let key = format!("{t:?}|{sir:?}");
        if let Some(&i) = self.idx.get(&key) {
            return Some(i);
        }
        let i = self.descs.len();
        self.idx.insert(key, i);
        self.descs.push(String::new());
        let s = match t {
            Type::Path { path, args } => {
                let last = path.last().map(|x| x.as_str()).unwrap_or("");
                if let Some((name, base)) = decl_match(&ea.refined, path, |(n, _)| n) {
                    let inner = self.desc(ea, p, f, base, sir);
                    f.refined(name, &root(inner), sir)
                } else if last == "List" {
                    let elem = match sir {
                        Ty::List(e) => (**e).clone(),
                        _ => Ty::Unit,
                    };
                    let e = args.first().and_then(|a| self.desc(ea, p, f, a, &elem));
                    f.list(&root(e))
                } else if let Some(sd) = decl_match(&ea.structs, path, |d| &d.name) {
                    let subst: HashMap<String, Type> = sd
                        .generics
                        .iter()
                        .map(|g| g.name.clone())
                        .zip(args.iter().cloned())
                        .collect();
                    let sir_fields: Vec<Ty> = match sir {
                        Ty::Adt(id) => match &p.types[*id].kind {
                            TypeKind::Struct { fields } => {
                                fields.iter().map(|(_, x)| x.clone()).collect()
                            }
                            _ => vec![],
                        },
                        _ => vec![],
                    };
                    let es: Vec<String> = sd
                        .fields
                        .iter()
                        .enumerate()
                        .map(|(j, fd)| {
                            let ft = subst_ty(&fd.ty, &subst);
                            let st = sir_fields.get(j).cloned().unwrap_or(Ty::Unit);
                            root(self.desc(ea, p, f, &ft, &st))
                        })
                        .collect();
                    f.strukt(&es)
                } else if let Some(ed) = decl_match(&ea.enums, path, |d| &d.name) {
                    let subst: HashMap<String, Type> = ed
                        .generics
                        .iter()
                        .map(|g| g.name.clone())
                        .zip(args.iter().cloned())
                        .collect();
                    let sv = sir_variants(p, sir);
                    let vs: Vec<Vec<String>> = ed
                        .variants
                        .iter()
                        .enumerate()
                        .map(|(j, v)| {
                            v.fields
                                .iter()
                                .enumerate()
                                .map(|(k, fd)| {
                                    let ft = subst_ty(fd, &subst);
                                    let st = sv
                                        .get(j)
                                        .and_then(|x| x.get(k))
                                        .cloned()
                                        .unwrap_or(Ty::Unit);
                                    root(self.desc(ea, p, f, &ft, &st))
                                })
                                .collect()
                        })
                        .collect();
                    f.enum_(&vs)
                } else if last == "Option" || last == "Result" {
                    // 腕は SIR の列挙型の順（Option: Some, None。Result: Ok, Err）。中身は Option が型引数 0、Result は腕ごとに型引数 0・1。
                    let vs: Vec<Vec<String>> = sir_variants(p, sir)
                        .iter()
                        .enumerate()
                        .map(|(j, fields)| {
                            fields
                                .iter()
                                .map(|st| {
                                    let ai = if last == "Result" { j } else { 0 };
                                    match args.get(ai) {
                                        Some(a) => root(self.desc(ea, p, f, a, st)),
                                        None => "-1".into(),
                                    }
                                })
                                .collect()
                        })
                        .collect();
                    f.enum_(&vs)
                } else {
                    // 型引数の中だけに篩型がある形（境界の型としては通常現れない）。
                    f.leaf()
                }
            }
            Type::Tuple(ts) => {
                let sir_ts: Vec<Ty> = match sir {
                    Ty::Tuple(xs) => xs.clone(),
                    _ => vec![],
                };
                let es: Vec<String> = ts
                    .iter()
                    .enumerate()
                    .map(|(j, a)| {
                        let st = sir_ts.get(j).cloned().unwrap_or(Ty::Unit);
                        root(self.desc(ea, p, f, a, &st))
                    })
                    .collect();
                f.tuple(&es)
            }
            // 借用・関数値を含む入口は境界の型の走査で拒否される。
            _ => f.leaf(),
        };
        self.descs[i] = s;
        Some(i)
    }
}
