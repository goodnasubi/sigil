//! `sigil build --target fullstack`（ADR 0041 決定 6。Issue #911 段 4）。
//!
//! 決定論的な順序で、(1) 共通検証と生成前診断、(2) クライアントビルド（`dist/client/app.mjs`・`boot.mjs`・
//! `index.html`）、(3) サーバービルド（`dist/server/app`）、(4) 生成後走査（秘密検査）を行う。
//! 生成は同じ場所の一時ディレクトリで行い、すべてに成功したときだけ `dist` を置き換える（失敗時に
//! 部分的な出力を残さず、既存の `dist` も壊さない）。

use std::fmt;
use std::path::{Path, PathBuf};

use crate::ast::{Block, ClosureBody, Expr, File, Item, StmtKind, UnOp};

/// ビルドの指定。
pub struct Plan {
    /// `use` を辿る根。
    pub root: PathBuf,
    /// クライアントの入口のファイルと関数（`fn(UiRoot) -> Result<UiMount, UiError>`）。
    pub client: (PathBuf, String),
    /// サーバーの入口のファイルと関数（`fn() -> Int`）。
    pub server: (PathBuf, String),
    /// 出力先（`dist`）。`<dist>/client/` と `<dist>/server/app` を作る。
    pub dist: PathBuf,
}

/// 生成後走査の指摘（秘密の値そのものは持たない）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// `dist/client` からの相対パス。
    pub file: String,
    pub line: usize,
    pub rule: &'static str,
}

#[derive(Debug)]
pub enum FullstackError {
    /// 検査・生成前診断・各ビルドの失敗（メッセージつき）。
    Build(String),
    /// 生成後走査が混入を検知した（成果物は削除済み）。
    Leak(Vec<Finding>),
    /// ファイルの入出力の失敗。
    Io(String),
}

impl fmt::Display for FullstackError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FullstackError::Build(m) => write!(f, "{m}"),
            FullstackError::Io(m) => write!(f, "入出力エラー: {m}"),
            FullstackError::Leak(fs) => {
                write!(f, "生成後走査: クライアントの成果物にサーバー専用の情報が含まれている（成果物は削除した）:")?;
                for x in fs {
                    write!(f, "\n  - {}:{}: {}", x.file, x.line, x.rule)?;
                }
                Ok(())
            }
        }
    }
}

const BOOT_MJS: &str = "import { mount } from \"./app.mjs\";\nconst host = {\n  log() {},\n  traceDrop() {},\n  fetch: (url, init) => fetch(url, init),\n};\nconst r = mount(document.getElementById(\"root\"), host);\nif (!r.ok) {\n  console.error(r.failure);\n}\n";

const INDEX_HTML: &str = "<!doctype html>\n<html lang=\"ja\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>Sigil</title>\n</head>\n<body>\n<div id=\"root\"></div>\n<script type=\"module\" src=\"./boot.mjs\"></script>\n</body>\n</html>\n";

/// `sigil build --target fullstack` の本体。
pub fn build(plan: &Plan) -> Result<(), FullstackError> {
    diagnose(plan)?;
    let parent = plan
        .dist
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let name = plan
        .dist
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "dist".into());
    let stage = parent.join(format!(".{name}.tmp-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&stage);
    let result = build_into(plan, &stage);
    match result {
        Ok(()) => {
            let _ = std::fs::remove_dir_all(&plan.dist);
            std::fs::rename(&stage, &plan.dist).map_err(|e| {
                let _ = std::fs::remove_dir_all(&stage);
                FullstackError::Io(format!("{}: {e}", plan.dist.display()))
            })
        }
        Err(e) => {
            let _ = std::fs::remove_dir_all(&stage);
            Err(e)
        }
    }
}

fn build_into(plan: &Plan, stage: &Path) -> Result<(), FullstackError> {
    let io = |p: &Path, e: std::io::Error| FullstackError::Io(format!("{}: {e}", p.display()));
    let client_dir = stage.join("client");
    let server_dir = stage.join("server");
    std::fs::create_dir_all(&client_dir).map_err(|e| io(&client_dir, e))?;
    std::fs::create_dir_all(&server_dir).map_err(|e| io(&server_dir, e))?;
    // クライアント: ES module と最小の HTML。
    let app = client_dir.join("app.mjs");
    crate::codegen::js::build_ui_project(&plan.root, &plan.client.0, &plan.client.1, &app, false)
        .map_err(|e| {
        FullstackError::Build(format!(
            "クライアントのビルドに失敗: {}:{e}",
            plan.client.0.display()
        ))
    })?;
    std::fs::write(client_dir.join("boot.mjs"), BOOT_MJS)
        .map_err(|e| io(&client_dir.join("boot.mjs"), e))?;
    std::fs::write(client_dir.join("index.html"), INDEX_HTML)
        .map_err(|e| io(&client_dir.join("index.html"), e))?;
    // サーバー: ネイティブの実行ファイル。
    let mut trust_base = vec![];
    for m in crate::project::load_trust_base_file(&plan.root).map_err(FullstackError::Build)? {
        if !trust_base.contains(&m) {
            trust_base.push(m);
        }
    }
    let opts = crate::codegen::Opts {
        trace_drops: false,
        trust_base,
    };
    crate::native::build_project(
        &plan.root,
        &plan.server.0,
        &plan.server.1,
        &opts,
        &server_dir.join("app"),
    )
    .map_err(|e| {
        FullstackError::Build(format!(
            "サーバーのビルドに失敗: {}:{e}",
            plan.server.0.display()
        ))
    })?;
    // 生成後走査（クライアントの全成果物）。
    let findings = scan_dir(&client_dir)?;
    if !findings.is_empty() {
        let _ = std::fs::remove_dir_all(stage);
        return Err(FullstackError::Leak(findings));
    }
    Ok(())
}

// ---------------------------------------------------------------- 生成前診断

fn load(plan: &Plan, entry: &Path) -> Result<File, FullstackError> {
    crate::project::link_project_raw(&plan.root, entry, &crate::effects::Options::default())
        .map_err(|e| {
            FullstackError::Build(match e {
                crate::project::ProjectError::Diag { file, error } => {
                    format!("{}:{error}", file.display())
                }
                crate::project::ProjectError::Read { file, msg } => {
                    format!("{}: {msg}", file.display())
                }
            })
        })
}

/// 生成前診断（ファイルは書かない）。入口の出力先・共通検証・未登録エンドポイントへの要求。
/// `targets browser` から `targets server` への依存、`browser` でのサーバー専用効果、`Endpoint` の非送信可能型は、
/// 通常の検査（段 1・2）が各ビルドの前に拒否する。ここでは検査を先に通してからビルドを始める。
fn diagnose(plan: &Plan) -> Result<(), FullstackError> {
    let client = load(plan, &plan.client.0)?;
    let server = load(plan, &plan.server.0)?;
    let has = |f: &File, t: &str| f.module.targets.iter().any(|x| x == t);
    if !has(&client, "browser") || has(&client, "server") {
        return Err(FullstackError::Build(format!(
            "{}: クライアントの入口のモジュールは `targets browser`（`server` を含まない）でなければならない",
            plan.client.0.display()
        )));
    }
    if !has(&server, "server") || has(&server, "browser") {
        return Err(FullstackError::Build(format!(
            "{}: サーバーの入口のモジュールは `targets server`（`browser` を含まない）でなければならない",
            plan.server.0.display()
        )));
    }
    let registered = registrations(&server);
    if let Some(regs) = &registered {
        for req in requests(&client) {
            if !regs.contains(&req) {
                return Err(FullstackError::Build(format!(
                    "{}: クライアントが要求するエンドポイント {} {} は、サーバー（{}）に登録されていない（`server.handle`／`server.handle_auth` で登録する）",
                    plan.client.0.display(),
                    req.0,
                    req.1,
                    plan.server.0.display()
                )));
            }
        }
    }
    Ok(())
}

type Ep = (String, String);

/// サーバーの `server.handle`／`handle_auth` が登録するエンドポイント。引数を静的に読めない登録が
/// 1 つでもあれば `None`（登録の有無を証明できないので、この診断は行わない。実行時は 404 で fail-closed）。
fn registrations(file: &File) -> Option<Vec<Ep>> {
    let fns = fn_table(file);
    let mut out = vec![];
    for d in fns.values() {
        let locals = locals(d);
        let mut cs = vec![];
        walk_block(&d.body, &mut cs);
        for (callee, args) in cs {
            if callee == "server.handle" || callee == "server.handle_auth" {
                out.push(resolve(args.get(1)?, &fns, &locals, 0)?);
            }
        }
    }
    Some(out)
}

/// クライアントの `client.fetch`／`client.fetch_auth` が要求する、静的に読めるエンドポイント。
fn requests(file: &File) -> Vec<Ep> {
    let fns = fn_table(file);
    let mut out = vec![];
    for d in fns.values() {
        let locals = locals(d);
        let mut cs = vec![];
        walk_block(&d.body, &mut cs);
        for (callee, args) in cs {
            if callee == "client.fetch" || callee == "client.fetch_auth" {
                if let Some(ep) = args.first().and_then(|a| resolve(a, &fns, &locals, 0)) {
                    out.push(ep);
                }
            }
        }
    }
    out
}

type Fns<'a> = std::collections::HashMap<&'a str, &'a crate::ast::FnDecl>;
type Locals<'a> = std::collections::HashMap<&'a str, &'a Expr>;

/// 関数の本体の先頭の階層の `let 名前 = 式;`。
fn locals(d: &crate::ast::FnDecl) -> Locals<'_> {
    let mut m = Locals::new();
    for s in &d.body.stmts {
        if let StmtKind::Let {
            pattern: crate::ast::Pattern::Bind(n),
            value,
            ..
        } = &s.kind
        {
            m.insert(n.as_str(), value);
        }
    }
    m
}

fn fn_table(file: &File) -> Fns<'_> {
    file.items
        .iter()
        .filter_map(|i| match i {
            Item::Fn(d) => Some((d.name.as_str(), d)),
            _ => None,
        })
        .collect()
}

/// `&ep`・`client.endpoint("/p", HttpMethod.M)`・引数なしの関数の呼び出し（本体が `return` 1 つ）を読む。
fn resolve(e: &Expr, fns: &Fns<'_>, locals: &Locals<'_>, depth: usize) -> Option<Ep> {
    if depth > 4 {
        return None;
    }
    match e {
        Expr::Name(n) => resolve(locals.get(n.as_str())?, fns, locals, depth + 1),
        Expr::Paren(x) => resolve(x, fns, locals, depth),
        Expr::Unary {
            op: UnOp::Ref,
            expr,
        } => resolve(expr, fns, locals, depth),
        Expr::Call { callee, args } => {
            if callee_name(callee).as_deref() == Some("client.endpoint") && args.len() == 2 {
                let Expr::Str(path) = &args[0] else {
                    return None;
                };
                let Expr::Field { expr, name } = &args[1] else {
                    return None;
                };
                if !matches!(&**expr, Expr::Name(n) if n == "HttpMethod") {
                    return None;
                }
                return Some((name.to_uppercase(), path.clone()));
            }
            if let Expr::Name(f) = &**callee {
                if args.is_empty() {
                    let d = fns.get(f.as_str())?;
                    if d.body.stmts.len() == 1 {
                        if let StmtKind::Return(Some(x)) = &d.body.stmts[0].kind {
                            return resolve(x, fns, &Locals::new(), depth + 1);
                        }
                    }
                }
            }
            None
        }
        _ => None,
    }
}

fn callee_name(e: &Expr) -> Option<String> {
    match e {
        Expr::Name(n) => Some(n.clone()),
        Expr::Field { expr, name } => Some(format!("{}.{name}", callee_name(expr)?)),
        _ => None,
    }
}

fn walk_block<'a>(b: &'a Block, out: &mut Vec<(String, Vec<&'a Expr>)>) {
    for s in &b.stmts {
        match &s.kind {
            StmtKind::Let { value, .. } => walk_expr(value, out),
            StmtKind::Assign { target, value } => {
                walk_expr(target, out);
                walk_expr(value, out);
            }
            StmtKind::Expr(e) => walk_expr(e, out),
            StmtKind::Return(Some(e)) => walk_expr(e, out),
            StmtKind::Return(None) => {}
            StmtKind::If(i) => walk_if(i, out),
            StmtKind::While { cond, body } => {
                walk_expr(cond, out);
                walk_block(body, out);
            }
            StmtKind::Match {
                scrutinee, arms, ..
            } => {
                walk_expr(scrutinee, out);
                arms.iter().for_each(|a| walk_block(&a.body, out));
            }
        }
    }
}

fn walk_if<'a>(i: &'a crate::ast::IfStmt, out: &mut Vec<(String, Vec<&'a Expr>)>) {
    walk_expr(&i.cond, out);
    walk_block(&i.then, out);
    match i.otherwise.as_deref() {
        Some(crate::ast::Else::If(n)) => walk_if(n, out),
        Some(crate::ast::Else::Block(b)) => walk_block(b, out),
        None => {}
    }
}

fn walk_expr<'a>(e: &'a Expr, out: &mut Vec<(String, Vec<&'a Expr>)>) {
    match e {
        Expr::Call { callee, args } => {
            if let Some(n) = callee_name(callee) {
                out.push((n, args.iter().collect()));
            }
            walk_expr(callee, out);
            args.iter().for_each(|a| walk_expr(a, out));
        }
        Expr::Old(x) | Expr::Paren(x) | Expr::Try(x) => walk_expr(x, out),
        Expr::Tuple(xs) => xs.iter().for_each(|x| walk_expr(x, out)),
        Expr::Unary { expr, .. } => walk_expr(expr, out),
        Expr::Binary { lhs, rhs, .. } => {
            walk_expr(lhs, out);
            walk_expr(rhs, out);
        }
        Expr::Field { expr, .. } => walk_expr(expr, out),
        Expr::StructLit { fields, .. } => fields.iter().for_each(|(_, x)| walk_expr(x, out)),
        Expr::Match {
            scrutinee, arms, ..
        } => {
            walk_expr(scrutinee, out);
            arms.iter().for_each(|a| walk_expr(&a.body, out));
        }
        Expr::Closure { body, .. } => match body {
            ClosureBody::Expr(x) => walk_expr(x, out),
            ClosureBody::Block(b) => walk_block(b, out),
        },
        _ => {}
    }
}

// ---------------------------------------------------------------- 生成後走査

/// サーバー専用の標準モジュール名（クライアントの成果物に現れてはならない）。
const SERVER_MODULES: &[&str] = &[
    "std.os.net",
    "std.os.fs",
    "std.os.env",
    "std.os.thread",
    "std.os.sched",
    "std.os.random",
    "std.pg",
    "std.web",
    "std.http",
    "std.crypto",
];

/// サーバーの設定に使う環境変数名の接頭辞・名前。
const ENV_NAMES: &[&str] = &[
    "SIGIL_AUTH_",
    "SIGIL_HTTP_",
    "SIGIL_APP_",
    "SIGIL_PG_",
    "DATABASE_URL",
    "PGPASSWORD",
];

/// DB・メッセージ基盤の接続文字列の方式。
const CONNECTION_SCHEMES: &[&str] = &[
    "postgres://",
    "postgresql://",
    "mysql://",
    "mariadb://",
    "mongodb://",
    "mongodb+srv://",
    "redis://",
    "rediss://",
    "amqp://",
    "amqps://",
    "mssql://",
    "sqlserver://",
];

/// 秘密鍵らしい文字列を 1 行ずつ調べる。
fn secret_rule(line: &str) -> Option<&'static str> {
    if line.contains("-----BEGIN") && line.contains("PRIVATE KEY-----") {
        return Some("秘密鍵（PEM）");
    }
    // AWS のアクセスキー ID（AKIA + 大文字英数 16）。
    let b = line.as_bytes();
    let mut i = 0;
    while i + 20 <= b.len() {
        if &b[i..i + 4] == b"AKIA"
            && b[i + 4..i + 20]
                .iter()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
        {
            return Some("アクセスキー ID");
        }
        i += 1;
    }
    // 鍵・秘密らしい名前のそばにある 32 文字以上の 16 進文字列（HMAC 鍵など）。
    let lower = line.to_ascii_lowercase();
    if ["key", "secret", "hmac", "password", "token"]
        .iter()
        .any(|k| lower.contains(k))
    {
        let mut run = 0;
        for c in line.chars() {
            if c.is_ascii_hexdigit() {
                run += 1;
                if run >= 32 {
                    return Some("鍵らしい 16 進文字列");
                }
            } else {
                run = 0;
            }
        }
    }
    None
}

/// 1 つのテキストを走査する。
pub fn scan_text(name: &str, text: &str) -> Vec<Finding> {
    let mut out = vec![];
    for (n, line) in text.lines().enumerate() {
        let mut add = |rule: &'static str| {
            out.push(Finding {
                file: name.to_string(),
                line: n + 1,
                rule,
            })
        };
        if SERVER_MODULES.iter().any(|m| line.contains(m)) {
            add("サーバー専用モジュール名");
        }
        if ENV_NAMES.iter().any(|m| line.contains(m)) {
            add("サーバーの環境変数名");
        }
        if CONNECTION_SCHEMES.iter().any(|m| line.contains(m)) {
            add("DB・基盤の接続文字列");
        }
        if let Some(r) = secret_rule(line) {
            add(r);
        }
    }
    out
}

/// `dir` 以下の全ファイルを走査する（パスの昇順。決定論的）。
pub fn scan_dir(dir: &Path) -> Result<Vec<Finding>, FullstackError> {
    let mut files = vec![];
    collect(dir, &mut files)?;
    files.sort();
    let mut out = vec![];
    for f in files {
        let bytes =
            std::fs::read(&f).map_err(|e| FullstackError::Io(format!("{}: {e}", f.display())))?;
        let text = String::from_utf8_lossy(&bytes);
        let rel = f
            .strip_prefix(dir)
            .unwrap_or(&f)
            .to_string_lossy()
            .to_string();
        out.extend(scan_text(&rel, &text));
    }
    Ok(out)
}

fn collect(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), FullstackError> {
    let rd = std::fs::read_dir(dir)
        .map_err(|e| FullstackError::Io(format!("{}: {e}", dir.display())))?;
    for ent in rd {
        let ent = ent.map_err(|e| FullstackError::Io(e.to_string()))?;
        let p = ent.path();
        let ty = ent
            .file_type()
            .map_err(|e| FullstackError::Io(format!("{}: {e}", p.display())))?;
        if ty.is_dir() {
            collect(&p, out)?;
        } else {
            // シンボリックリンクを含め、見つけたものはすべて走査する（読めないものは入出力エラーで止める）。
            out.push(p);
        }
    }
    Ok(())
}
