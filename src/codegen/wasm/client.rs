//! 通信（`client.fetch`／`client.fetch_auth`）の発行地点と、要求・応答の型記述子の表（P2-4 段 4、ADR 0042 決定 5）。
//!
//! 発行は host import `fetch` 1 つ。要求の値は 1 組の入れ物（`Tuple([Req])`）に入れて渡し、host が型記述子で線形メモリから読み、
//! JS 出力と同じ JSON の規則（共有の `ui_client.js`）で直列化する。応答も同じ規則で復号して線形メモリへ書く。
//! 記述子と発行地点はカスタムセクション `sigil.client`（JSON）に持つ。

use super::entry_check::{CheckFns, Chk};
use super::gen::operand_ty;
use super::types::*;
use crate::codegen::js::{ast_of_sir_with, collect_refined, EntryAst};
use crate::ir::*;
use std::collections::HashMap;

/// 発行地点の型の組（同じ組は 1 つの地点にまとめる）。
pub struct Site {
    pub req: Ty,
    pub fnty: Ty,
    /// 要求の記述子・応答の記述子の番号。
    pub req_d: usize,
    pub resp_d: usize,
    /// 要求を入れる 1 組の入れ物・`to_event` の関数値の型記述子（`Tys` の番号）。
    pub box_t: u32,
    pub fn_t: u32,
    /// 応答 `Resp` の篩型検査の根（`chk.tys` の番号。検査が要らなければ -1。Issue #937）。
    pub chk: i64,
}

#[derive(Default)]
pub struct Client {
    descs: Vec<String>,
    map: HashMap<Ty, usize>,
    pub sites: Vec<Site>,
    /// 応答の篩型検査の記述子の表（`sigil.client` の `chk.tys`。Issue #937）。
    pub chk_descs: Vec<String>,
}

impl Client {
    pub fn site(&self, req: &Ty, fnty: &Ty) -> Option<usize> {
        self.sites
            .iter()
            .position(|s| s.req == *req && s.fnty == *fnty)
    }

    /// 型の記述子（host の `jsonEncode`／`jsonDecode` が読む形）の番号。再帰する型は先に番号を取る。
    pub(super) fn desc(&mut self, p: &Program, t: &Ty) -> usize {
        if let Some(&i) = self.map.get(t) {
            return i;
        }
        let i = self.descs.len();
        self.descs.push(String::new());
        self.map.insert(t.clone(), i);
        let s = match t {
            Ty::Int => r#"{"k":"int"}"#.to_string(),
            Ty::Float => r#"{"k":"float"}"#.to_string(),
            Ty::Bool => r#"{"k":"bool"}"#.to_string(),
            Ty::Unit => r#"{"k":"unit"}"#.to_string(),
            Ty::Str => r#"{"k":"str"}"#.to_string(),
            Ty::Bytes => r#"{"k":"bytes"}"#.to_string(),
            Ty::ParseError => r#"{"k":"perr"}"#.to_string(),
            Ty::List(e) => {
                let e = self.desc(p, e);
                format!(r#"{{"k":"list","e":{e}}}"#)
            }
            Ty::Tuple(ts) => {
                let es: Vec<String> = ts.iter().map(|x| self.desc(p, x).to_string()).collect();
                format!(r#"{{"k":"tuple","e":[{}]}}"#, es.join(","))
            }
            Ty::Adt(id) => match &p.types[*id].kind {
                TypeKind::Struct { fields } => {
                    let es: Vec<String> = fields
                        .iter()
                        .map(|(_, x)| self.desc(p, x).to_string())
                        .collect();
                    let ns: Vec<String> = fields.iter().map(|(n, _)| super::json_str(n)).collect();
                    format!(
                        r#"{{"k":"struct","n":{},"e":[{}],"fn":[{}]}}"#,
                        super::json_str(&p.types[*id].name),
                        es.join(","),
                        ns.join(",")
                    )
                }
                TypeKind::Enum { variants } => {
                    let vs: Vec<String> = variants
                        .iter()
                        .map(|v| {
                            let es: Vec<String> = v
                                .fields
                                .iter()
                                .map(|x| self.desc(p, x).to_string())
                                .collect();
                            format!(
                                r#"{{"n":{},"e":[{}]}}"#,
                                super::json_str(&v.name),
                                es.join(",")
                            )
                        })
                        .collect();
                    format!(
                        r#"{{"k":"enum","n":{},"v":[{}]}}"#,
                        super::json_str(&p.types[*id].name),
                        vs.join(",")
                    )
                }
            },
            _ => r#"{"k":"none"}"#.to_string(),
        };
        self.descs[i] = s;
        i
    }

    pub fn json(&self) -> String {
        let sites: Vec<String> = self
            .sites
            .iter()
            .map(|s| {
                format!(
                    r#"{{"req":{},"resp":{},"box":{},"fn":{},"chk":{}}}"#,
                    s.req_d, s.resp_d, s.box_t, s.fn_t, s.chk
                )
            })
            .collect();
        let chk = if self.chk_descs.is_empty() {
            String::new()
        } else {
            format!(r#","chk":{{"tys":[{}]}}"#, self.chk_descs.join(","))
        };
        format!(
            r#"{{"tys":[{}],"sites":[{}]{chk}}}"#,
            self.descs.join(","),
            sites.join(",")
        )
    }
}

/// 入口の境界（引数の型・戻り値の型）の記述子の表（カスタムセクション `sigil.entry`）。`ret_tid` は戻り値を破棄するときの
/// 型番号（所有ブロックでなければ -1）。
/// `chk` は入口の引数の篩型の検査（Issue #926）。篩型を含む引数があるときだけ `"chk"` を足す。
pub fn boundary_json(
    p: &Program,
    params: &[Ty],
    ret: &Ty,
    ret_tid: i64,
    chk: Option<super::entry_check::Chk<'_>>,
) -> String {
    let mut c = Client::default();
    let ps: Vec<String> = params.iter().map(|t| c.desc(p, t).to_string()).collect();
    let r = c.desc(p, ret);
    // 検査の記述子が境界の型記述子（`d`）を足すので、`tys` は検査の記述子を作った後に出す。
    let chk_json = match chk {
        Some(mut k) => {
            let roots = k.params(&mut c, params);
            if roots.iter().any(|&x| x >= 0) {
                let rs: Vec<String> = roots.iter().map(|x| x.to_string()).collect();
                format!(
                    r#","chk":{{"tys":[{}],"params":[{}]}}"#,
                    k.descs().join(","),
                    rs.join(",")
                )
            } else {
                String::new()
            }
        }
        None => String::new(),
    };
    format!(
        r#"{{"tys":[{}],"params":[{}],"ret":{r},"ret_tid":{ret_tid}{chk_json}}}"#,
        c.descs.join(","),
        ps.join(",")
    )
}

/// 入口から辿れる関数の `client.fetch` を走査して発行地点を作る。生成前に拒否すべきものは `(関数の添字, 理由)` で返す。
///
/// `ck` は応答の篩型検査の入力（元の宣言と、篩型の名前 → 検査の関数の export 名・戻り値の型番号。Issue #937）。無いとき（SIR だけで
/// 生成する API）は、篩型の宣言があるプログラムを黙って検査を外さず拒否する。SIR には篩型の宣言が残らないので、`check` 関数の形
/// （引数 1 つ `self`（借用でない）→ `Option<その型>`）で見分ける。
pub fn scan(
    p: &Program,
    order: &[(FuncId, Option<FuncId>)],
    tys: &Tys,
    ck: Option<(&EntryAst, &CheckFns)>,
) -> Result<Client, Vec<(FuncId, String)>> {
    let mut c = Client::default();
    let mut errs = vec![];
    let mut chk = ck.map(|(ea, fns)| Chk::new(ea, p, fns));
    let refined = ck.is_none()
        && p.funcs.iter().any(|g| {
            let [pl] = g.params[..] else { return false };
            let l = &g.locals[pl];
            if l.name != "self" || is_ref(&l.ty) {
                return false;
            }
            let Ty::Adt(id) = &g.ret else { return false };
            let d = &p.types[*id];
            d.name == "Option"
                && matches!(&d.kind, TypeKind::Enum { variants }
                if variants.iter().any(|v| v.fields.first() == Some(&l.ty)))
        });
    for &(f, _) in order {
        let func = &p.funcs[f];
        for b in &func.blocks {
            let Term::Call {
                func: Callee::Builtin(bi),
                args,
                ..
            } = &b.term
            else {
                continue;
            };
            if !bi.is_net_client() {
                continue;
            }
            let ri = if *bi == Builtin::ClientFetchAuth {
                2
            } else {
                1
            };
            let (Some(ra), Some(fa)) = (args.get(ri), args.get(ri + 1)) else {
                errs.push((f, "client.fetch の引数の個数".to_string()));
                continue;
            };
            let req = operand_ty(p, func, ra);
            let fnty = operand_ty(p, func, fa);
            let Ty::FnRef(ps, _) = &fnty else {
                errs.push((f, "client.fetch の to_event の型".to_string()));
                continue;
            };
            let resp = match ps.first() {
                Some(Ty::Adt(id)) => match &p.types[*id].kind {
                    TypeKind::Enum { variants } if p.types[*id].name == "Result" => {
                        variants.first().and_then(|v| v.fields.first()).cloned()
                    }
                    _ => None,
                },
                _ => None,
            };
            let Some(resp) = resp else {
                errs.push((f, "client.fetch の to_event の引数の型".to_string()));
                continue;
            };
            let mut bad = false;
            for (what, t) in [("要求 `Req`", &req), ("応答 `Resp`", &resp)] {
                if let Some(why) =
                    crate::codegen::js::client_wire_ty_bad(p, t, &mut Default::default())
                {
                    errs.push((
                        f,
                        format!("`client.fetch` の{what}に {why} を含められない（JSON の表現が決まった所有値だけ。ADR 0041 決定 2）"),
                    ));
                    bad = true;
                }
            }
            if refined {
                errs.push((
                    f,
                    "client.fetch の応答の篩型検査（篩型の宣言があるプログラムでは、応答の検査を外せない）"
                        .to_string(),
                ));
                bad = true;
            }
            if bad || c.site(&req, &fnty).is_some() {
                continue;
            }
            let mut chk_root = -1;
            if let (Some((ea, fns)), Some(k)) = (ck, chk.as_mut()) {
                if !ea.refined.is_empty() {
                    match chk_root_of(ea, p, fns, k, &mut c, &resp) {
                        Ok(r) => chk_root = r,
                        Err(why) => {
                            errs.push((f, why));
                            continue;
                        }
                    }
                }
            }
            let (req_d, resp_d) = (c.desc(p, &req), c.desc(p, &resp));
            let boxty = Ty::Tuple(vec![req.clone()]);
            c.sites.push(Site {
                req: req.clone(),
                fnty: fnty.clone(),
                req_d,
                resp_d,
                box_t: tys.id(&boxty),
                fn_t: tys.id(&fnty),
                chk: chk_root,
            });
        }
    }
    if let Some(k) = chk {
        c.chk_descs = k.descs().to_vec();
    }
    if errs.is_empty() {
        Ok(c)
    } else {
        Err(errs)
    }
}

/// 応答 `resp` の篩型検査の根（`chk.tys` の番号。篩型を含まなければ -1）。検査を付けられない応答の型は理由を返す（黙って外さない）。
fn chk_root_of(
    ea: &EntryAst,
    p: &Program,
    fns: &CheckFns,
    k: &mut Chk<'_>,
    c: &mut Client,
    resp: &Ty,
) -> Result<i64, String> {
    let Some(ast) = ast_of_sir_with(ea, p, resp) else {
        return Err(
            "`client.fetch` の応答に総称の利用者の型を含められない（篩型を持つプログラムでは応答の篩型検査を付けられない。ADR 0041 決定 2）"
                .to_string(),
        );
    };
    let (mut names, mut amb) = (vec![], vec![]);
    collect_refined(ea, &ast, &mut Default::default(), &mut names, &mut amb);
    if !amb.is_empty() {
        return Err(format!(
            "応答の型 `{}` に対応する宣言が決められない（修飾した名前で書く）",
            amb.join(", ")
        ));
    }
    if let Some(n) = names.iter().find(|n| !fns.contains_key(*n)) {
        return Err(format!("篩型 {n} の check 関数が SIR にない"));
    }
    Ok(k.root(c, &ast, resp).map_or(-1, |x| x as i64))
}
