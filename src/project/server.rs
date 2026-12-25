//! `server.*` の書き換え（ADR 0041 決定 3・5、Issue #909）。
//!
//! 検査を終えたモジュールを 1 つに結んだ後（`link`）、結合したプログラムの上で次のように書き換える。書き換えた結果は、
//! 評価器・ネイティブの前の再検査（`check::typed_with`）で通常のコードと同じに検査される。
//!
//! - `server.router()` → `Router.new()`
//! - `server.serve(router, port)` → `web.serve(router, port)`
//! - `server.static_dir(&mut router, prefix, dir)` → `router.register_static(prefix, dir)`
//! - `server.handle(&mut router, ep, handler)`／`server.handle_auth(...)` → ハンドラの型（`Req`・`Resp`）から生成した
//!   JSON の復号・直列化と境界の検証つきの経路ハンドラを、`router.register(...)` で登録する。
//!
//! 生成する関数は型ごとに 1 つで、名前は `sigil_srv_` で始める（利用者の名前と衝突したら拒否）。復号は `Option` で、失敗は
//! すべて 422（構文・深さ・上限の 400/413 は先の `web.json_input` で決まる）。AST/SIR の契約は変えない。

use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::ast::*;
use crate::error::{Error, ErrorKind, Span};
use crate::project::resolve::Walk;
use crate::project::{ProjectError, R};

/// 本文の既定の上限（ADR 0041 決定 2。エンドポイントごとの設定は段 4 以降）。
const BODY_LIMIT: i64 = 65536;
/// 生成する名前の接頭辞。
const PREFIX: &str = "sigil_srv_";

/// 型の形（JSON の写像を決める）。
#[derive(Debug, Clone, PartialEq)]
enum Sh {
    Int,
    Bool,
    Str,
    Unit,
    List(Box<Sh>),
    Opt(Box<Sh>),
    Tup(Vec<Sh>),
    Struct(String, Vec<(String, Sh)>),
    Enum(String, Vec<(String, Vec<Sh>)>),
    Refined(String, Box<Sh>),
}

struct Decls<'a> {
    structs: HashMap<&'a str, &'a StructDecl>,
    enums: HashMap<&'a str, &'a EnumDecl>,
    refined: HashMap<&'a str, &'a TypeDecl>,
}

pub(super) fn uses_server(file: &File) -> bool {
    let mut found = false;
    for it in &file.items {
        scan_item(it, &mut found);
    }
    found
}

fn scan_item(it: &Item, found: &mut bool) {
    let mut f = |d: &FnDecl| scan_block(&d.body, found);
    match it {
        Item::Fn(d) => f(d),
        Item::Impl(i) => i.fns.iter().for_each(&mut f),
        Item::ImplFor(i) => i.fns.iter().for_each(&mut f),
        _ => {}
    }
}

fn scan_block(b: &Block, found: &mut bool) {
    for s in &b.stmts {
        scan_stmt(s, found);
    }
}

fn scan_stmt(s: &Stmt, found: &mut bool) {
    match &s.kind {
        StmtKind::Let { value, .. } => scan_expr(value, found),
        StmtKind::Assign { target, value } => {
            scan_expr(target, found);
            scan_expr(value, found);
        }
        StmtKind::Expr(e) => scan_expr(e, found),
        StmtKind::Return(e) => {
            if let Some(e) = e {
                scan_expr(e, found)
            }
        }
        StmtKind::If(i) => scan_if(i, found),
        StmtKind::While { cond, body } => {
            scan_expr(cond, found);
            scan_block(body, found);
        }
        StmtKind::Match {
            scrutinee, arms, ..
        } => {
            scan_expr(scrutinee, found);
            arms.iter().for_each(|a| scan_block(&a.body, found));
        }
        StmtKind::Break | StmtKind::Continue => {}
    }
}

fn scan_if(i: &IfStmt, found: &mut bool) {
    scan_expr(&i.cond, found);
    scan_block(&i.then, found);
    match i.otherwise.as_deref() {
        Some(Else::If(n)) => scan_if(n, found),
        Some(Else::Block(b)) => scan_block(b, found),
        None => {}
    }
}

fn scan_expr(e: &Expr, found: &mut bool) {
    match e {
        Expr::Field { expr, .. } => {
            if matches!(&**expr, Expr::Name(n) if n == "server") {
                *found = true;
            }
            scan_expr(expr, found);
        }
        Expr::Old(x) | Expr::Paren(x) | Expr::Try(x) => scan_expr(x, found),
        Expr::Tuple(xs) => xs.iter().for_each(|x| scan_expr(x, found)),
        Expr::Unary { expr, .. } => scan_expr(expr, found),
        Expr::Binary { lhs, rhs, .. } => {
            scan_expr(lhs, found);
            scan_expr(rhs, found);
        }
        Expr::Call { callee, args } => {
            scan_expr(callee, found);
            args.iter().for_each(|a| scan_expr(a, found));
        }
        Expr::StructLit { fields, .. } => fields.iter().for_each(|(_, x)| scan_expr(x, found)),
        Expr::Match {
            scrutinee, arms, ..
        } => {
            scan_expr(scrutinee, found);
            arms.iter().for_each(|a| scan_expr(&a.body, found));
        }
        Expr::Closure { body, .. } => match body {
            ClosureBody::Expr(x) => scan_expr(x, found),
            ClosureBody::Block(b) => scan_block(b, found),
        },
        _ => {}
    }
}

/// 結合したプログラムの `server.*` を書き換える。
pub(super) fn desugar(mut file: File, entry_path: &Path) -> R<File> {
    if !uses_server(&file) {
        return Ok(file);
    }
    let fail = |span: Span, msg: String| ProjectError::Diag {
        file: entry_path.to_path_buf(),
        error: Error::new(ErrorKind::Unsupported, span, msg),
    };
    // 生成する名前と衝突する利用者の名前を拒否する。
    for it in &file.items {
        if let Some(n) = crate::project::decl::item_name(it) {
            if n.starts_with(PREFIX) {
                return Err(fail(
                    crate::project::decl::item_span(it).unwrap_or(Span { line: 1, col: 1 }),
                    format!("名前 `{n}` は `server.*` の生成する名前の接頭辞 `{PREFIX}` で始まり、使えない"),
                ));
            }
        }
    }
    let snapshot = file.clone();
    let decls = Decls {
        structs: snapshot
            .items
            .iter()
            .filter_map(|i| match i {
                Item::Struct(s) => Some((s.name.as_str(), s)),
                _ => None,
            })
            .collect(),
        enums: snapshot
            .items
            .iter()
            .filter_map(|i| match i {
                Item::Enum(e) => Some((e.name.as_str(), e)),
                _ => None,
            })
            .collect(),
        refined: snapshot
            .items
            .iter()
            .filter_map(|i| match i {
                Item::Type(t) => Some((t.name.as_str(), t)),
                _ => None,
            })
            .collect(),
    };
    let fns: HashMap<&str, &FnDecl> = snapshot
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Fn(d) => Some((d.name.as_str(), d)),
            _ => None,
        })
        .collect();
    let mut cx = Cx {
        decls: &decls,
        fns: &fns,
        gen: Gen::default(),
        counter: 0,
        err: None,
        cur: Span { line: 1, col: 1 },
        used: HashSet::new(),
    };
    for it in &mut file.items {
        match it {
            Item::Fn(d) => cx.block(&mut d.body),
            Item::Impl(i) => i.fns.iter_mut().for_each(|d| cx.block(&mut d.body)),
            Item::ImplFor(i) => i.fns.iter_mut().for_each(|d| cx.block(&mut d.body)),
            _ => {}
        }
    }
    if let Some((span, msg)) = cx.err {
        return Err(fail(span, msg));
    }
    if cx.gen.src.is_empty() {
        return Ok(file);
    }
    let text = format!(
        "module sigil_srv_gen\n  targets server\n  trust none\n\n{}",
        cx.gen.src
    );
    let parsed = crate::parse(&text).map_err(|e| ProjectError::Diag {
        file: entry_path.to_path_buf(),
        error: Error::new(
            ErrorKind::Unsupported,
            e.span,
            format!(
                "`server.*` の生成コードを読めない（処理系の誤り）: {}",
                e.message
            ),
        ),
    })?;
    let map: HashMap<String, Result<String, String>> = cx
        .gen
        .names
        .iter()
        .map(|(k, v)| (k.clone(), Ok(v.clone())))
        .collect();
    let mut w = Walk::new(&map, HashMap::new());
    for mut it in parsed.items {
        w.item(&mut it);
        file.items.push(it);
    }
    Ok(file)
}

#[derive(Default)]
struct Gen {
    /// 生成した関数のソース。
    src: String,
    /// 型の形 → 復号・直列化の関数の番号。
    dec: HashMap<String, usize>,
    enc: HashMap<String, usize>,
    /// 生成したソースの仮の名前（`Tk`・`sigil_srv_hN`）→ 結合後の名前。
    names: HashMap<String, String>,
    /// 宣言の名前 → 仮の型名。
    tnames: HashMap<String, String>,
    next: usize,
}

struct Cx<'a> {
    decls: &'a Decls<'a>,
    fns: &'a HashMap<&'a str, &'a FnDecl>,
    gen: Gen,
    counter: usize,
    err: Option<(Span, String)>,
    /// いま調べている文の位置（式の中の誤りが、その文を指すため。U1-1）。
    cur: Span,
    #[allow(dead_code)]
    used: HashSet<String>,
}

/// `Copyable` な値（`clone` は不要で、書くと誤り）。
fn copyable(sh: &Sh) -> bool {
    match sh {
        Sh::Int | Sh::Bool | Sh::Unit => true,
        Sh::Tup(xs) => xs.iter().all(copyable),
        Sh::Refined(_, b) => copyable(b),
        _ => false,
    }
}

fn name_expr(n: &str) -> Expr {
    Expr::Name(n.to_string())
}

fn ns_call(ns: &str, f: &str, args: Vec<Expr>) -> Expr {
    Expr::Call {
        callee: Box::new(Expr::Field {
            expr: Box::new(name_expr(ns)),
            name: f.to_string(),
        }),
        args,
    }
}

fn server_callee(callee: &Expr) -> Option<&str> {
    if let Expr::Field { expr, name } = callee {
        if matches!(&**expr, Expr::Name(n) if n == "server") {
            return Some(name.as_str());
        }
    }
    None
}

/// `&mut r` なら `r`、そうでなければそのまま（`&mut Router` の引数）。
fn receiver(e: Expr) -> Expr {
    match e {
        Expr::Unary {
            op: UnOp::RefMut,
            expr,
        } => *expr,
        Expr::Paren(x) => receiver(*x),
        other => other,
    }
}

impl Cx<'_> {
    fn fail(&mut self, span: Span, msg: String) {
        if self.err.is_none() {
            self.err = Some((span, msg));
        }
    }

    fn block(&mut self, b: &mut Block) {
        let stmts = std::mem::take(&mut b.stmts);
        let mut out = Vec::with_capacity(stmts.len());
        for mut s in stmts {
            if let StmtKind::Expr(Expr::Call { callee, .. }) = &s.kind {
                if matches!(
                    server_callee(callee),
                    Some("handle" | "handle_auth" | "static_dir")
                ) {
                    let span = s.span;
                    let StmtKind::Expr(Expr::Call { callee, args }) = s.kind else {
                        unreachable!()
                    };
                    let name = server_callee(&callee).unwrap_or("").to_string();
                    let outer = std::mem::replace(&mut self.cur, span);
                    let new = self.register_stmts(&name, args, span);
                    self.cur = outer;
                    out.extend(new);
                    continue;
                }
            }
            let outer = std::mem::replace(&mut self.cur, s.span);
            self.stmt(&mut s);
            self.cur = outer;
            out.push(s);
        }
        b.stmts = out;
    }

    fn stmt(&mut self, s: &mut Stmt) {
        match &mut s.kind {
            StmtKind::Let { value, .. } => self.expr(value),
            StmtKind::Assign { target, value } => {
                self.expr(target);
                self.expr(value);
            }
            StmtKind::Expr(e) => self.expr(e),
            StmtKind::Return(e) => {
                if let Some(e) = e {
                    self.expr(e)
                }
            }
            StmtKind::If(i) => self.if_stmt(i),
            StmtKind::While { cond, body } => {
                self.expr(cond);
                self.block(body);
            }
            StmtKind::Match {
                scrutinee, arms, ..
            } => {
                self.expr(scrutinee);
                arms.iter_mut().for_each(|a| self.block(&mut a.body));
            }
            StmtKind::Break | StmtKind::Continue => {}
        }
    }

    fn if_stmt(&mut self, i: &mut IfStmt) {
        self.expr(&mut i.cond);
        self.block(&mut i.then);
        match i.otherwise.as_deref_mut() {
            Some(Else::If(n)) => self.if_stmt(n),
            Some(Else::Block(b)) => self.block(b),
            None => {}
        }
    }

    fn expr(&mut self, e: &mut Expr) {
        // 先に子を書き換える。
        match e {
            Expr::Old(x) | Expr::Paren(x) | Expr::Try(x) => self.expr(x),
            Expr::Tuple(xs) => xs.iter_mut().for_each(|x| self.expr(x)),
            Expr::Unary { expr, .. } => self.expr(expr),
            Expr::Binary { lhs, rhs, .. } => {
                self.expr(lhs);
                self.expr(rhs);
            }
            Expr::Field { expr, .. } => self.expr(expr),
            Expr::Call { callee, args } => {
                self.expr(callee);
                args.iter_mut().for_each(|a| self.expr(a));
            }
            Expr::StructLit { fields, .. } => fields.iter_mut().for_each(|(_, x)| self.expr(x)),
            Expr::Match {
                scrutinee, arms, ..
            } => {
                self.expr(scrutinee);
                arms.iter_mut().for_each(|a| self.expr(&mut a.body));
            }
            Expr::Closure { body, .. } => match body {
                ClosureBody::Expr(x) => self.expr(x),
                ClosureBody::Block(b) => self.block(b),
            },
            _ => {}
        }
        if let Expr::Call { callee, args } = e {
            match server_callee(callee) {
                Some("router") => {
                    *e = ns_call("Router", "new", vec![]);
                }
                Some("serve") => {
                    let args = std::mem::take(args);
                    *e = ns_call("web", "serve", args);
                }
                Some(op @ ("handle" | "handle_auth" | "static_dir")) => {
                    let op = op.to_string();
                    self.fail(
                        self.cur,
                        format!(
                            "`server.{op}` は文として呼ぶ（`server.{op}(...);`。値を使わない）"
                        ),
                    );
                }
                _ => {}
            }
        }
    }

    /// `server.handle`・`handle_auth`・`static_dir` の文を、登録の文へ書き換える。
    fn register_stmts(&mut self, op: &str, mut args: Vec<Expr>, span: Span) -> Vec<Stmt> {
        for a in &mut args {
            self.expr(a);
        }
        let mk = |kind| Stmt { kind, span };
        if op == "static_dir" {
            if args.len() != 3 {
                self.fail(span, "`server.static_dir` は引数 3 つ".into());
                return vec![];
            }
            let mut it = args.into_iter();
            let router = receiver(it.next().expect("3 つ"));
            let call = Expr::Call {
                callee: Box::new(Expr::Field {
                    expr: Box::new(router),
                    name: "register_static".into(),
                }),
                args: it.collect(),
            };
            return vec![mk(StmtKind::Expr(call))];
        }
        if args.len() != 3 {
            self.fail(
                span,
                format!("`server.{op}` は引数 3 つ（router・endpoint・handler）"),
            );
            return vec![];
        }
        let handler = args.pop().expect("3 つ");
        let ep = args.pop().expect("3 つ");
        let router = receiver(args.pop().expect("3 つ"));
        let auth = op == "handle_auth";
        let Expr::Name(hname) = &handler else {
            self.fail(
                span,
                format!("`server.{op}` のハンドラは名前付きの関数で書く（クロージャ・式は使えない。型から JSON の変換を作るため）"),
            );
            return vec![];
        };
        let Some(decl) = self.fns.get(hname.as_str()).copied() else {
            self.fail(
                span,
                format!("`server.{op}` のハンドラ `{hname}` が関数として見つからない"),
            );
            return vec![];
        };
        let (wrapper, ep_fn) = match self.site(decl, hname, auth, span) {
            Ok(w) => w,
            Err(m) => {
                self.fail(span, m);
                return vec![];
            }
        };
        self.counter += 1;
        let tmp = format!("{PREFIX}ep{}", self.counter);
        // let tmp = <ep>;
        let let_ep = mk(StmtKind::Let {
            mutable: false,
            pattern: Pattern::Bind(tmp.clone()),
            ty: None,
            value: Expr::Call {
                callee: Box::new(name_expr(&ep_fn)),
                args: vec![ep],
            },
        });
        let method = Expr::Match {
            scrutinee: Box::new(Expr::Field {
                expr: Box::new(name_expr(&tmp)),
                name: "method".into(),
            }),
            arms: vec![
                ExprArm {
                    pattern: Pattern::Variant {
                        path: vec!["HttpMethod".into(), "Get".into()],
                        args: vec![],
                    },
                    body: Expr::Str("GET".into()),
                    line: span.line,
                },
                ExprArm {
                    pattern: Pattern::Variant {
                        path: vec!["HttpMethod".into(), "Post".into()],
                        args: vec![],
                    },
                    body: Expr::Str("POST".into()),
                    line: span.line,
                },
            ],
            end_line: span.line,
        };
        let path = Expr::Call {
            callee: Box::new(Expr::Field {
                expr: Box::new(Expr::Field {
                    expr: Box::new(name_expr(&tmp)),
                    name: "path".into(),
                }),
                name: "clone".into(),
            }),
            args: vec![],
        };
        let handler_box = Expr::StructLit {
            path: vec!["RouteHandler".into()],
            fields: vec![("handle".into(), name_expr(&wrapper))],
        };
        let call = Expr::Call {
            callee: Box::new(Expr::Field {
                expr: Box::new(router),
                name: "register".into(),
            }),
            args: vec![method, path, handler_box, Expr::Bool(!auth)],
        };
        vec![let_ep, mk(StmtKind::Expr(call))]
    }

    /// 1 つのハンドラのために、復号・直列化・経路ハンドラを生成し、経路ハンドラの（結合後の）名前を返す。
    fn site(
        &mut self,
        decl: &FnDecl,
        hname: &str,
        auth: bool,
        _span: Span,
    ) -> Result<(String, String), String> {
        if !decl.generics.is_empty() {
            return Err(format!("ハンドラ `{hname}` は総称にできない"));
        }
        let want = if auth { 2 } else { 1 };
        if decl.params.len() != want {
            return Err(format!(
                "ハンドラ `{hname}` の引数は {want} 個（{}）",
                if auth {
                    "要求・認証済みの主体"
                } else {
                    "要求"
                }
            ));
        }
        let req_ty = decl.params[0].ty.clone();
        let Some(Type::Path { path, args }) = &decl.ret else {
            return Err(format!(
                "ハンドラ `{hname}` の戻り値は `Result<Resp, AppError>`"
            ));
        };
        if path.len() != 1 || path[0] != "Result" || args.len() != 2 {
            return Err(format!(
                "ハンドラ `{hname}` の戻り値は `Result<Resp, AppError>`"
            ));
        }
        let resp_ty = args[0].clone();
        let req_sh = self
            .shape(&req_ty, &mut vec![])
            .map_err(|m| format!("ハンドラ `{hname}` の要求の型: {m}"))?;
        let resp_sh = self
            .shape(&resp_ty, &mut vec![])
            .map_err(|m| format!("ハンドラ `{hname}` の応答の型: {m}"))?;
        let dec = self.dec_fn(&req_sh);
        let enc = self.enc_fn(&resp_sh);
        let n = self.gen.next;
        self.gen.next += 1;
        let mut effs: Vec<String> = vec![];
        for e in &decl.effects {
            match e {
                Effect::Category(c) => {
                    if !matches!(
                        c.first().map(String::as_str),
                        Some("clock" | "console" | "db" | "env" | "random" | "task")
                    ) {
                        return Err(format!(
                            "ハンドラ `{hname}` の効果 `{}` は、経路ハンドラの効果の上限（clock・console・db・env・random・task）を超える",
                            c.join(".")
                        ));
                    }
                    effs.push(c.join("."));
                }
                Effect::Of(_) => {
                    return Err(format!("ハンドラ `{hname}` は `of(...)` の効果を持てない"));
                }
            }
        }
        let eff = if effs.is_empty() {
            "none".to_string()
        } else {
            effs.join(", ")
        };
        let wname = format!("{PREFIX}route{n}");
        let epname = format!("{PREFIX}ep{n}");
        let req_src = self.ty_src(&req_sh);
        let resp_src = self.ty_src(&resp_sh);
        self.gen.src.push_str(&format!(
            "fn {epname}(ep: Endpoint<{req_src}, {resp_src}>) -> Endpoint<{req_src}, {resp_src}>\n  intent \"エンドポイントの型引数をハンドラの型に決める\"\n  requires none\n  ensures none\n  effects none\n{{\n  return ep;\n}}\n\n"
        ));
        let hph = format!("{PREFIX}h{n}");
        self.gen.names.insert(hph.clone(), hname.to_string());
        let (ident_open, ident_arg, ident_close) = if auth {
            (
                "match req.identity() {\n            None => { return web.error_response(401); }\n            Some(identity) => {\n",
                ", identity",
                "            }\n          }\n",
            )
        } else {
            ("", "", "")
        };
        self.gen.src.push_str(&format!(
            r#"fn {wname}(req: &AppRequest) -> HttpResponse
  intent "型付きの経路: 境界の検証・復号・ハンドラ・直列化（ADR 0041 決定 3）"
  requires none
  ensures none
  effects {eff}
{{
  match web.json_input(&req, {BODY_LIMIT}) {{
    Err(r) => {{ return r; }}
    Ok(jv) => {{
      let nodes = jv.nodes();
      match {dec}(&nodes, jv.root()) {{
        None => {{ return web.error_response(422); }}
        Some(value) => {{
          {ident_open}match {hph}(value{ident_arg}) {{
            Err(e) => {{ return web.app_error_response(e); }}
            Ok(resp) => {{
              match {enc}(&resp) {{
                None => {{ return web.error_response(500); }}
                Some(body) => {{ return web.json_output(body); }}
              }}
            }}
          }}
{ident_close}        }}
      }}
    }}
  }}
}}

"#
        ));
        Ok((wname, epname))
    }

    /// 型の形を求める。
    fn shape(&mut self, t: &Type, stack: &mut Vec<String>) -> Result<Sh, String> {
        match t {
            Type::Tuple(ts) if ts.is_empty() => Ok(Sh::Unit),
            Type::Tuple(ts) => Ok(Sh::Tup(
                ts.iter()
                    .map(|x| self.shape(x, stack))
                    .collect::<Result<_, _>>()?,
            )),
            Type::Ref { .. } | Type::Fn { .. } => Err("借用・関数型は JSON に写せない".into()),
            Type::Path { path, args } => {
                let n = path.join(".");
                match (n.as_str(), args.len()) {
                    ("Int", 0) => Ok(Sh::Int),
                    ("Bool", 0) => Ok(Sh::Bool),
                    ("String", 0) => Ok(Sh::Str),
                    ("Unit", 0) => Ok(Sh::Unit),
                    ("Float", 0) => Err("`Float` は段 3 では未対応（実数の整形が未実装）".into()),
                    ("List", 1) => Ok(Sh::List(Box::new(self.shape(&args[0], stack)?))),
                    ("Option", 1) => Ok(Sh::Opt(Box::new(self.shape(&args[0], stack)?))),
                    (_, 0) => {
                        if stack.contains(&n) {
                            return Err(format!("再帰する型 `{n}` は未対応"));
                        }
                        if let Some(s) = self.decls.structs.get(n.as_str()).copied() {
                            if !s.generics.is_empty() {
                                return Err(format!("総称の型 `{n}` は未対応"));
                            }
                            stack.push(n.clone());
                            let mut fs = vec![];
                            for f in &s.fields {
                                fs.push((f.name.clone(), self.shape(&f.ty, stack)?));
                            }
                            stack.pop();
                            return Ok(Sh::Struct(n, fs));
                        }
                        if let Some(e) = self.decls.enums.get(n.as_str()).copied() {
                            if !e.generics.is_empty() {
                                return Err(format!("総称の型 `{n}` は未対応"));
                            }
                            stack.push(n.clone());
                            let mut arms = vec![];
                            for v in &e.variants {
                                let mut fs = vec![];
                                for ft in &v.fields {
                                    fs.push(self.shape(ft, stack)?);
                                }
                                arms.push((v.name.clone(), fs));
                            }
                            stack.pop();
                            return Ok(Sh::Enum(n, arms));
                        }
                        if let Some(r) = self.decls.refined.get(n.as_str()).copied() {
                            stack.push(n.clone());
                            let base = self.shape(&r.base, stack)?;
                            stack.pop();
                            return Ok(Sh::Refined(n, Box::new(base)));
                        }
                        Err(format!(
                            "型 `{n}` は JSON に写せない（構造体・列挙型・篩型・基本の型だけ）"
                        ))
                    }
                    _ => Err(format!("型 `{n}` は JSON に写せない")),
                }
            }
        }
    }

    /// 型名の仮の名前（`Tk`）。
    fn tname(&mut self, n: &str) -> String {
        if let Some(t) = self.gen.tnames.get(n) {
            return t.clone();
        }
        let t = format!("T{}", self.gen.tnames.len());
        self.gen.tnames.insert(n.to_string(), t.clone());
        self.gen.names.insert(t.clone(), n.to_string());
        t
    }

    fn ty_src(&mut self, sh: &Sh) -> String {
        match sh {
            Sh::Int => "Int".into(),
            Sh::Bool => "Bool".into(),
            Sh::Str => "String".into(),
            Sh::Unit => "Unit".into(),
            Sh::List(x) => format!("List<{}>", self.ty_src(x)),
            Sh::Opt(x) => format!("Option<{}>", self.ty_src(x)),
            Sh::Tup(xs) => {
                let v: Vec<String> = xs.iter().map(|x| self.ty_src(x)).collect();
                format!("({})", v.join(", "))
            }
            Sh::Struct(n, _) | Sh::Enum(n, _) | Sh::Refined(n, _) => self.tname(n),
        }
    }

    fn dec_fn(&mut self, sh: &Sh) -> String {
        let key = format!("{sh:?}");
        if let Some(i) = self.gen.dec.get(&key) {
            return format!("{PREFIX}dec{i}");
        }
        let i = self.gen.next;
        self.gen.next += 1;
        self.gen.dec.insert(key, i);
        let name = format!("{PREFIX}dec{i}");
        let ty = self.ty_src(sh);
        let body = self.dec_body(sh);
        self.gen.src.push_str(&format!(
            "fn {name}(nodes: &List<JsonNode>, i: Int) -> Option<{ty}>\n  intent \"JSON の節から型の値を復号する（欠落・過剰・型違い・篩型違反は None）\"\n  requires none\n  ensures none\n  effects none\n{{\n{body}}}\n\n"
        ));
        name
    }

    fn enc_fn(&mut self, sh: &Sh) -> String {
        let key = format!("{sh:?}");
        if let Some(i) = self.gen.enc.get(&key) {
            return format!("{PREFIX}enc{i}");
        }
        let i = self.gen.next;
        self.gen.next += 1;
        self.gen.enc.insert(key, i);
        let name = format!("{PREFIX}enc{i}");
        let ty = self.ty_src(sh);
        let body = self.enc_body(sh);
        self.gen.src.push_str(&format!(
            "fn {name}(v: &{ty}) -> Option<Bytes>\n  intent \"型の値を JSON の本文にする（表せない値は None）\"\n  requires none\n  ensures none\n  effects none\n{{\n{body}}}\n\n"
        ));
        name
    }

    fn dec_body(&mut self, sh: &Sh) -> String {
        match sh {
            Sh::Int => "  match nodes.get(i)? {\n    JsonNode.Int(v) => {\n      if web.json_int_ok(v) {\n        return Some(v);\n      }\n      return None;\n    }\n    _ => { return None; }\n  }\n  return None;\n".into(),
            Sh::Bool => "  match nodes.get(i)? {\n    JsonNode.Bool(v) => { return Some(v); }\n    _ => { return None; }\n  }\n  return None;\n".into(),
            Sh::Str => "  match nodes.get(i)? {\n    JsonNode.Str(v) => { return Some(v.clone()); }\n    _ => { return None; }\n  }\n  return None;\n".into(),
            Sh::Unit => "  match nodes.get(i)? {\n    JsonNode.Null => { return Some(web.unit()); }\n    _ => { return None; }\n  }\n  return None;\n".into(),
            Sh::List(x) => {
                let d = self.dec_fn(x);
                format!("  match nodes.get(i)? {{\n    JsonNode.Array(items) => {{\n      let mut out = List.new();\n      let mut k = 0;\n      while k < items.len() {{\n        let ix = items.get(k)?;\n        out.push({d}(&nodes, ix)?);\n        k = k + 1;\n      }}\n      return Some(out);\n    }}\n    _ => {{ return None; }}\n  }}\n  return None;\n")
            }
            Sh::Opt(x) => {
                let d = self.dec_fn(x);
                format!("  match nodes.get(i)? {{\n    JsonNode.Str(s) => {{\n      if s == \"None\" {{\n        return Some(None);\n      }}\n      return None;\n    }}\n    JsonNode.Object(fields) => {{\n      if fields.len() != 1 {{\n        return None;\n      }}\n      let ix = web.json_find(&fields, &\"Some\")?;\n      match nodes.get(ix)? {{\n        JsonNode.Array(items) => {{\n          if items.len() != 1 {{\n            return None;\n          }}\n          let jx = items.get(0)?;\n          return Some(Some({d}(&nodes, jx)?));\n        }}\n        _ => {{ return None; }}\n      }}\n    }}\n    _ => {{ return None; }}\n  }}\n  return None;\n")
            }
            Sh::Tup(xs) => {
                let n = xs.len();
                let mut s = format!("  match nodes.get(i)? {{\n    JsonNode.Array(items) => {{\n      if items.len() != {n} {{\n        return None;\n      }}\n");
                let mut parts = vec![];
                for (k, x) in xs.iter().enumerate() {
                    let d = self.dec_fn(x);
                    s.push_str(&format!("      let ix{k} = items.get({k})?;\n"));
                    parts.push(format!("{d}(&nodes, ix{k})?"));
                }
                s.push_str(&format!("      return Some(({}));\n    }}\n    _ => {{ return None; }}\n  }}\n  return None;\n", parts.join(", ")));
                s
            }
            Sh::Struct(n, fields) => {
                let t = self.tname(n);
                let mut s = format!("  match nodes.get(i)? {{\n    JsonNode.Object(fields) => {{\n      if fields.len() != {} {{\n        return None;\n      }}\n", fields.len());
                let mut lits = vec![];
                for (k, (fname, fsh)) in fields.iter().enumerate() {
                    let d = self.dec_fn(fsh);
                    s.push_str(&format!("      let f{k} = web.json_find(&fields, &\"{fname}\")?;\n"));
                    lits.push(format!("{fname}: {d}(&nodes, f{k})?"));
                }
                s.push_str(&format!("      return Some({t} {{ {} }});\n    }}\n    _ => {{ return None; }}\n  }}\n  return None;\n", lits.join(", ")));
                s
            }
            Sh::Enum(n, arms) => {
                let t = self.tname(n);
                let mut s = String::from("  match nodes.get(i)? {\n");
                // 単位の腕は文字列。
                s.push_str("    JsonNode.Str(s) => {\n");
                for (arm, fs) in arms {
                    if fs.is_empty() {
                        s.push_str(&format!("      if s == \"{arm}\" {{\n        return Some({t}.{arm});\n      }}\n"));
                    }
                }
                s.push_str("      return None;\n    }\n");
                // 中身のある腕は `{"腕": [中身...]}`。
                if arms.iter().any(|(_, fs)| !fs.is_empty()) {
                    s.push_str("    JsonNode.Object(fields) => {\n      if fields.len() != 1 {\n        return None;\n      }\n");
                    for (arm, fs) in arms {
                        if fs.is_empty() {
                            continue;
                        }
                        s.push_str(&format!("      match web.json_find(&fields, &\"{arm}\") {{\n        Some(ix) => {{\n          match nodes.get(ix)? {{\n            JsonNode.Array(items) => {{\n              if items.len() != {} {{\n                return None;\n              }}\n", fs.len()));
                        let mut parts = vec![];
                        for (k, x) in fs.iter().enumerate() {
                            let d = self.dec_fn(x);
                            s.push_str(&format!("              let ix{k} = items.get({k})?;\n"));
                            parts.push(format!("{d}(&nodes, ix{k})?"));
                        }
                        s.push_str(&format!("              return Some({t}.{arm}({}));\n            }}\n            _ => {{ return None; }}\n          }}\n        }}\n        None => {{}}\n      }}\n", parts.join(", ")));
                    }
                    s.push_str("      return None;\n    }\n");
                }
                s.push_str("    _ => { return None; }\n  }\n  return None;\n");
                s
            }
            Sh::Refined(n, base) => {
                let t = self.tname(n);
                let d = self.dec_fn(base);
                format!("  let value = {d}(&nodes, i)?;\n  return {t}.check(value);\n")
            }
        }
    }

    fn enc_body(&mut self, sh: &Sh) -> String {
        match sh {
            Sh::Int => "  return web.json_int_text(v);\n".into(),
            Sh::Bool => "  match v {\n    true => { return Some(\"true\".as_bytes()); }\n    false => { return Some(\"false\".as_bytes()); }\n  }\n".into(),
            Sh::Str => "  return Some(web.json_quote(&v));\n".into(),
            Sh::Unit => "  return Some(\"null\".as_bytes());\n".into(),
            Sh::List(x) => {
                let e = self.enc_fn(x);
                format!("  let mut out = \"[\".as_bytes();\n  let mut k = 0;\n  while k < v.len() {{\n    if k > 0 {{\n      out.push(44);\n    }}\n    let item = v.get(k)?;\n    out.extend(&{e}(&item)?);\n    k = k + 1;\n  }}\n  out.push(93);\n  return Some(out);\n")
            }
            Sh::Opt(x) => {
                let e = self.enc_fn(x);
                format!("  match v {{\n    None => {{ return Some(\"\\\"None\\\"\".as_bytes()); }}\n    Some(item) => {{\n      let mut out = \"{{\\\"Some\\\":[\".as_bytes();\n      out.extend(&{e}(&item)?);\n      out.extend(&\"]}}\".as_bytes());\n      return Some(out);\n    }}\n  }}\n")
            }
            Sh::Tup(xs) => {
                let binds: Vec<String> = (0..xs.len()).map(|k| format!("p{k}")).collect();
                let src = if xs.iter().all(copyable) { "v" } else { "v.clone()" };
                let mut s = format!(
                    "  let ({}) = {src};\n  let mut out = \"[\".as_bytes();\n",
                    binds.join(", ")
                );
                for (k, x) in xs.iter().enumerate() {
                    let e = self.enc_fn(x);
                    if k > 0 {
                        s.push_str("  out.push(44);\n");
                    }
                    s.push_str(&format!("  out.extend(&{e}(&p{k})?);\n"));
                }
                s.push_str("  out.push(93);\n  return Some(out);\n");
                s
            }
            Sh::Struct(_, fields) => {
                let mut s = String::from("  let mut out = \"{\".as_bytes();\n");
                for (k, (fname, fsh)) in fields.iter().enumerate() {
                    let e = self.enc_fn(fsh);
                    if k > 0 {
                        s.push_str("  out.push(44);\n");
                    }
                    s.push_str(&format!("  out.extend(&\"\\\"{fname}\\\":\".as_bytes());\n  out.extend(&{e}(&v.{fname})?);\n"));
                }
                s.push_str("  out.push(125);\n  return Some(out);\n");
                s
            }
            Sh::Enum(n, arms) => {
                let t = self.tname(n);
                let mut s = String::from("  match v {\n");
                for (arm, fs) in arms {
                    if fs.is_empty() {
                        s.push_str(&format!("    {t}.{arm} => {{ return Some(\"\\\"{arm}\\\"\".as_bytes()); }}\n"));
                    } else {
                        let binds: Vec<String> = (0..fs.len()).map(|k| format!("p{k}")).collect();
                        s.push_str(&format!("    {t}.{arm}({}) => {{\n      let mut out = \"{{\\\"{arm}\\\":[\".as_bytes();\n", binds.join(", ")));
                        for (k, x) in fs.iter().enumerate() {
                            let e = self.enc_fn(x);
                            if k > 0 {
                                s.push_str("      out.push(44);\n");
                            }
                            s.push_str(&format!("      out.extend(&{e}(&p{k})?);\n"));
                        }
                        s.push_str("      out.extend(&\"]}\".as_bytes());\n      return Some(out);\n    }\n");
                    }
                }
                s.push_str("  }\n");
                s
            }
            Sh::Refined(_, base) => {
                // 篩型の値は基底の型と同じ表現（SIR でも基底に消える）。
                let e = self.enc_fn(base);
                let t = self.ty_src(base);
                let _ = t;
                format!("  return {e}(&v);\n")
            }
        }
    }
}
