//! 入口の引数の篩型の検査の記述子（カスタムセクション `sigil.entry` の `chk`。Issue #926）。
//!
//! JS 出力の入口の検査（`entry_check_desc`／`checkEntryRefined`。ADR 0039 決定 4）と同じ規則で、引数の型の元の宣言
//! （篩型は SIR で基底型に消えるのでこちらが要る）を辿り、篩型のところに「検査の関数の export 名・基底型の境界の型記述子」を持つ
//! 木を作る。host（`.mjs`）は入口の実行前にこの木を辿り、篩型の値ごとに `bd_check_N` を呼ぶ。

use super::client::Client;
use crate::codegen::check_desc::{Fmt, Table};
use crate::codegen::js::EntryAst;
use crate::ir::*;
use std::collections::HashMap;

/// 篩型の名前 -> (検査の関数の export 名, 検査の戻り値 `Option<基底型>` の型番号)。型番号は host が戻り値のブロックを破棄するのに使う。
pub type CheckFns = HashMap<String, (String, i64)>;

/// 検査の記述子の表と、入口の引数ごとの根の番号（検査が要らなければ -1）。
pub struct Chk<'a> {
    ea: &'a EntryAst,
    p: &'a Program,
    fns: &'a CheckFns,
    /// 木の辿り方は JS 出力と共有（`check_desc`）。
    table: Table,
}

/// 検査の記述子の書式（JSON。篩型の節は検査の関数の export 名・戻り値の型番号・基底型の境界の型記述子を持つ）。
struct JsonFmt<'a, 'b> {
    c: &'b mut Client,
    p: &'a Program,
    fns: &'a CheckFns,
}

impl Fmt for JsonFmt<'_, '_> {
    fn refined(&mut self, name: &str, inner: &str, sir: &Ty) -> String {
        let (f, rt) = self.fns.get(name).cloned().unwrap_or_default();
        let d = self.c.desc(self.p, sir);
        format!(
            r#"{{"k":"refined","f":{},"e":{inner},"d":{d},"n":{},"rt":{rt}}}"#,
            super::json_str(&f),
            super::json_str(name)
        )
    }
    fn list(&mut self, e: &str) -> String {
        format!(r#"{{"k":"list","e":{e}}}"#)
    }
    fn strukt(&mut self, es: &[String]) -> String {
        format!(r#"{{"k":"struct","e":[{}]}}"#, es.join(","))
    }
    fn enum_(&mut self, vs: &[Vec<String>]) -> String {
        let vs: Vec<String> = vs.iter().map(|es| format!("[{}]", es.join(","))).collect();
        format!(r#"{{"k":"enum","v":[{}]}}"#, vs.join(","))
    }
    fn tuple(&mut self, es: &[String]) -> String {
        format!(r#"{{"k":"tuple","e":[{}]}}"#, es.join(","))
    }
    fn leaf(&mut self) -> String {
        r#"{"k":"leaf"}"#.to_string()
    }
}

impl<'a> Chk<'a> {
    pub fn new(ea: &'a EntryAst, p: &'a Program, fns: &'a CheckFns) -> Chk<'a> {
        Chk {
            ea,
            p,
            fns,
            table: Table::default(),
        }
    }

    /// 検査の記述子の表（`sigil.entry` の `chk.tys`／`sigil.client` の `chk.tys`）。
    pub fn descs(&self) -> &[String] {
        &self.table.descs
    }

    pub fn params(&mut self, c: &mut Client, sir_params: &[Ty]) -> Vec<i64> {
        let ps = self.ea.params.clone();
        ps.iter()
            .enumerate()
            .map(|(j, t)| {
                let sir = sir_params.get(j).cloned().unwrap_or(Ty::Unit);
                self.root(c, t, &sir).map_or(-1, |x| x as i64)
            })
            .collect()
    }

    /// 型 `t`（元の宣言）の検査の根の番号。篩型を含まなければ `None`。入口の引数と応答（Issue #937）の検査が使う。
    pub fn root(&mut self, c: &mut Client, t: &crate::ast::Type, sir: &Ty) -> Option<usize> {
        let mut f = JsonFmt {
            c,
            p: self.p,
            fns: self.fns,
        };
        self.table.desc(self.ea, self.p, &mut f, t, sir)
    }
}
