//! 入口の引数の篩型の検査の記述子（カスタムセクション `sigil.entry` の `chk`。Issue #926）。
//!
//! JS 出力の入口の検査（`entry_check_desc`／`checkEntryRefined`。ADR 0039 決定 4）と同じ規則で、引数の型の元の宣言
//! （篩型は SIR で基底型に消えるのでこちらが要る）を辿り、篩型のところに「検査の関数の export 名・基底型の境界の型記述子」を持つ
//! 木を作る。host（`.mjs`）は入口の実行前にこの木を辿り、篩型の値ごとに `bd_check_N` を呼ぶ。

use super::client::Client;
use crate::codegen::js::{decl_match, subst_ty, EntryAst};
use crate::ir::*;
use std::collections::{HashMap, HashSet};

/// 検査の記述子の表と、入口の引数ごとの根の番号（検査が要らなければ -1）。
pub struct Chk<'a> {
    ea: &'a EntryAst,
    p: &'a Program,
    /// 篩型の名前 -> 検査の関数の export 名。
    fns: &'a HashMap<String, String>,
    pub descs: Vec<String>,
    idx: HashMap<String, usize>,
}

impl<'a> Chk<'a> {
    pub fn new(ea: &'a EntryAst, p: &'a Program, fns: &'a HashMap<String, String>) -> Chk<'a> {
        Chk {
            ea,
            p,
            fns,
            descs: vec![],
            idx: HashMap::new(),
        }
    }

    pub fn params(&mut self, c: &mut Client, sir_params: &[Ty]) -> Vec<i64> {
        let ps = self.ea.params.clone();
        ps.iter()
            .enumerate()
            .map(|(j, t)| {
                let sir = sir_params.get(j).cloned().unwrap_or(Ty::Unit);
                self.desc(c, t, &sir).map_or(-1, |x| x as i64)
            })
            .collect()
    }

    fn opt(&mut self, c: &mut Client, t: &crate::ast::Type, sir: &Ty) -> String {
        self.desc(c, t, sir)
            .map(|x| x.to_string())
            .unwrap_or_else(|| "-1".into())
    }

    fn sir_variants(&self, sir: &Ty) -> Vec<Vec<Ty>> {
        match sir {
            Ty::Adt(id) => match &self.p.types[*id].kind {
                TypeKind::Enum { variants } => variants.iter().map(|v| v.fields.clone()).collect(),
                _ => vec![],
            },
            _ => vec![],
        }
    }

    /// 型 `t`（元の宣言）の検査の記述子の番号。篩型を含まなければ `None`。`sir` は対応する SIR の型。
    fn desc(&mut self, c: &mut Client, t: &crate::ast::Type, sir: &Ty) -> Option<usize> {
        use crate::ast::Type;
        let ea = self.ea;
        let mut names = vec![];
        crate::codegen::js::collect_refined(
            ea,
            t,
            &mut HashSet::new(),
            &mut names,
            &mut Vec::new(),
        );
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
        let js = match t {
            Type::Path { path, args } => {
                let last = path.last().map(|x| x.as_str()).unwrap_or("");
                if let Some((name, base)) = decl_match(&ea.refined, path, |(n, _)| n) {
                    let (name, base) = (name.clone(), base.clone());
                    let inner = self.opt(c, &base, sir);
                    let f = self.fns.get(&name).cloned().unwrap_or_default();
                    let d = c.desc(self.p, sir);
                    format!(
                        r#"{{"k":"refined","f":{},"e":{inner},"d":{d},"n":{}}}"#,
                        super::json_str(&f),
                        super::json_str(&name)
                    )
                } else if last == "List" {
                    let elem = match sir {
                        Ty::List(e) => (**e).clone(),
                        _ => Ty::Unit,
                    };
                    let e = match args.first() {
                        Some(a) => self.opt(c, a, &elem),
                        None => "-1".into(),
                    };
                    format!(r#"{{"k":"list","e":{e}}}"#)
                } else if let Some(sd) = decl_match(&ea.structs, path, |d| &d.name).cloned() {
                    let subst: HashMap<String, Type> = sd
                        .generics
                        .iter()
                        .map(|g| g.name.clone())
                        .zip(args.iter().cloned())
                        .collect();
                    let sir_fields: Vec<Ty> = match sir {
                        Ty::Adt(id) => match &self.p.types[*id].kind {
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
                        .map(|(j, f)| {
                            let ft = subst_ty(&f.ty, &subst);
                            let st = sir_fields.get(j).cloned().unwrap_or(Ty::Unit);
                            self.opt(c, &ft, &st)
                        })
                        .collect();
                    format!(r#"{{"k":"struct","e":[{}]}}"#, es.join(","))
                } else if let Some(ed) = decl_match(&ea.enums, path, |d| &d.name).cloned() {
                    let subst: HashMap<String, Type> = ed
                        .generics
                        .iter()
                        .map(|g| g.name.clone())
                        .zip(args.iter().cloned())
                        .collect();
                    let sv = self.sir_variants(sir);
                    let vs: Vec<String> = ed
                        .variants
                        .iter()
                        .enumerate()
                        .map(|(j, v)| {
                            let es: Vec<String> = v
                                .fields
                                .iter()
                                .enumerate()
                                .map(|(k, f)| {
                                    let ft = subst_ty(f, &subst);
                                    let st = sv
                                        .get(j)
                                        .and_then(|x| x.get(k))
                                        .cloned()
                                        .unwrap_or(Ty::Unit);
                                    self.opt(c, &ft, &st)
                                })
                                .collect();
                            format!("[{}]", es.join(","))
                        })
                        .collect();
                    format!(r#"{{"k":"enum","v":[{}]}}"#, vs.join(","))
                } else if last == "Option" || last == "Result" {
                    // 腕は SIR の列挙型の順（Option: Some, None。Result: Ok, Err）。
                    let sv = self.sir_variants(sir);
                    let vs: Vec<String> = sv
                        .iter()
                        .enumerate()
                        .map(|(j, fields)| {
                            let es: Vec<String> = fields
                                .iter()
                                .map(|st| {
                                    let ai = if last == "Result" { j } else { 0 };
                                    match args.get(ai) {
                                        Some(a) => self.opt(c, a, st),
                                        None => "-1".into(),
                                    }
                                })
                                .collect();
                            format!("[{}]", es.join(","))
                        })
                        .collect();
                    format!(r#"{{"k":"enum","v":[{}]}}"#, vs.join(","))
                } else {
                    r#"{"k":"leaf"}"#.to_string()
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
                        self.opt(c, a, &st)
                    })
                    .collect();
                format!(r#"{{"k":"tuple","e":[{}]}}"#, es.join(","))
            }
            _ => r#"{"k":"leaf"}"#.to_string(),
        };
        self.descs[i] = js;
        Some(i)
    }
}
