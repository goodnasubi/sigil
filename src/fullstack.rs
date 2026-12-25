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
    /// クライアントの出力を Wasm にする（`--emit wasm`）。既定（false）は JS。Wasm で対応外なら、JS へ切り替えずビルドを失敗させる。
    pub client_wasm: bool,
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

const BOOT_WASM_MJS: &str = "import { load } from \"./app.mjs\";\nconst host = {\n  log() {},\n  traceDrop() {},\n  fetch: (url, init) => fetch(url, init),\n};\nconst l = await load(host);\nconst r = l.mount(document.getElementById(\"root\"), host);\nif (!r.ok) {\n  console.error(r.failure);\n}\n";

const INDEX_HTML: &str = "<!doctype html>\n<html lang=\"ja\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>Sigil</title>\n</head>\n<body>\n<div id=\"root\"></div>\n<script type=\"module\" src=\"./boot.mjs\"></script>\n</body>\n</html>\n";

/// 出力先を調べる（生成の前。何も書かない）。`-o` に `.`・`..`・`/`・根や入口を含むディレクトリ・
/// 以前の生成物でない既存の中身のあるディレクトリを渡して、利用者のファイルを消さないようにする。
fn check_dist(plan: &Plan) -> Result<(), FullstackError> {
    let bad = |why: &str| {
        FullstackError::Build(format!("出力先 {} は使えない: {why}", plan.dist.display()))
    };
    let Some(name) = plan.dist.file_name() else {
        return Err(bad(
            "名前のあるディレクトリを指す（`.`・`..`・`/` では置き換えられない）",
        ));
    };
    let parent = plan
        .dist
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let parent_c = parent
        .canonicalize()
        .map_err(|e| bad(&format!("親のディレクトリを開けない（{e}）")))?;
    let dist_c = parent_c.join(name);
    match std::fs::symlink_metadata(&dist_c) {
        Ok(md) => {
            if md.file_type().is_symlink() {
                return Err(bad("シンボリックリンク"));
            }
            if !md.is_dir() {
                return Err(bad("既存のファイル（ディレクトリでない）"));
            }
            let empty = std::fs::read_dir(&dist_c)
                .map(|mut d| d.next().is_none())
                .unwrap_or(false);
            let previous = dist_c.join("client").is_dir() && dist_c.join("server/app").is_file();
            if !empty && !previous {
                return Err(bad(
                    "中身のある既存のディレクトリで、以前の生成物（`client/` と `server/app`）ではない。空のディレクトリか、新しい名前を指す",
                ));
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(bad(&format!("調べられない（{e}）"))),
    }
    let mut guarded: Vec<(&str, PathBuf)> = vec![];
    if let Ok(c) = plan.root.canonicalize() {
        guarded.push(("根（--root）", c));
    }
    if let Ok(c) = std::env::current_dir().and_then(|d| d.canonicalize()) {
        guarded.push(("現在のディレクトリ", c));
    }
    for (what, e) in [
        ("クライアントの入口", &plan.client.0),
        ("サーバーの入口", &plan.server.0),
    ] {
        let full = if e.is_absolute() {
            e.clone()
        } else {
            plan.root.join(e)
        };
        for c in [e.canonicalize(), full.canonicalize()]
            .into_iter()
            .flatten()
        {
            guarded.push((what, c));
        }
    }
    for (what, c) in guarded {
        if c.starts_with(&dist_c) {
            return Err(bad(&format!("{what}（{}）を含む", c.display())));
        }
    }
    Ok(())
}

/// `sigil build --target fullstack` の本体。
pub fn build(plan: &Plan) -> Result<(), FullstackError> {
    check_dist(plan)?;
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
    let pid = std::process::id();
    let stage = parent.join(format!(".{name}.tmp-{pid}"));
    let backup = parent.join(format!(".{name}.old-{pid}"));
    let _ = std::fs::remove_dir_all(&stage);
    let _ = std::fs::remove_dir_all(&backup);
    if let Err(e) = build_into(plan, &stage) {
        let _ = std::fs::remove_dir_all(&stage);
        return Err(e);
    }
    // 置き換え: 旧い dist は退避名へ移し、新しい dist を置けたら捨てる。置けなければ戻す（同じファイルシステム内）。
    let had = std::fs::symlink_metadata(&plan.dist).is_ok();
    if had {
        if let Err(e) = std::fs::rename(&plan.dist, &backup) {
            let _ = std::fs::remove_dir_all(&stage);
            return Err(FullstackError::Io(format!("{}: {e}", plan.dist.display())));
        }
    }
    match std::fs::rename(&stage, &plan.dist) {
        Ok(()) => {
            if had {
                let _ = std::fs::remove_dir_all(&backup);
            }
            Ok(())
        }
        Err(e) => {
            if had {
                let _ = std::fs::rename(&backup, &plan.dist);
            }
            let _ = std::fs::remove_dir_all(&stage);
            Err(FullstackError::Io(format!("{}: {e}", plan.dist.display())))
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
    let (boot, index) = if plan.client_wasm {
        crate::codegen::wasm::cli::build_project(
            &plan.root,
            &plan.client.0,
            &plan.client.1,
            &app,
            false,
            true,
        )
        .map_err(|e| {
            FullstackError::Build(format!(
                "クライアントのビルドに失敗（--emit wasm。JS へは切り替えない）: {}:{e}",
                plan.client.0.display()
            ))
        })?;
        (BOOT_WASM_MJS, INDEX_HTML.to_string())
    } else {
        crate::codegen::js::build_ui_project(
            &plan.root,
            &plan.client.0,
            &plan.client.1,
            &app,
            false,
        )
        .map_err(|e| {
            FullstackError::Build(format!(
                "クライアントのビルドに失敗: {}:{e}",
                plan.client.0.display()
            ))
        })?;
        (BOOT_MJS, INDEX_HTML.to_string())
    };
    std::fs::write(client_dir.join("boot.mjs"), boot)
        .map_err(|e| io(&client_dir.join("boot.mjs"), e))?;
    std::fs::write(client_dir.join("index.html"), index)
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
    if let Some(regs) = registrations(&server, &plan.server.1) {
        for (method, path, auth) in requests(&client, &plan.client.1) {
            let hit = regs.iter().find(|r| r.0 == method && r.1 == path);
            let why = match hit {
                None => Some("サーバー（入口から呼ばれる登録）に登録されていない（`server.handle`／`server.handle_auth` で登録する）"),
                Some(r) if r.2 && !auth => Some("認証必須（`server.handle_auth`）なのに、認証なしの `client.fetch` で要求している（`client.fetch_auth` を使う）"),
                _ => None,
            };
            if let Some(why) = why {
                return Err(FullstackError::Build(format!(
                    "{}: クライアントが要求するエンドポイント {method} {path} は{why}",
                    plan.client.0.display(),
                )));
            }
        }
    }
    Ok(())
}

type Ep = (String, String);
type Fns<'a> = std::collections::HashMap<&'a str, &'a crate::ast::FnDecl>;
type Locals<'a> = std::collections::HashMap<&'a str, &'a Expr>;

/// 入口の関数から到達できる関数（呼び出しと、値として渡される関数の名前を辿る）。入口が見つからなければ全関数。
fn reachable<'a>(fns: &Fns<'a>, entry: &str) -> Vec<&'a crate::ast::FnDecl> {
    let Some(first) = fns.get(entry) else {
        return fns.values().copied().collect();
    };
    let mut seen: std::collections::HashSet<&str> = std::collections::HashSet::new();
    seen.insert(first.name.as_str());
    let mut order = vec![*first];
    let mut i = 0;
    while i < order.len() {
        let d = order[i];
        i += 1;
        let mut names: Vec<&str> = vec![];
        visit_block(&d.body, &mut |e| {
            if let Expr::Name(n) = e {
                names.push(n.as_str());
            }
        });
        for n in names {
            if let Some(f) = fns.get(n) {
                if seen.insert(f.name.as_str()) {
                    order.push(*f);
                }
            }
        }
    }
    order
}

/// 入口から到達できる `server.handle`／`handle_auth` の登録（メソッド・経路・認証必須か）。引数を静的に読めない登録が
/// 1 つでもあれば `None`（登録の有無を証明できないので、この診断は行わない。実行時は 404 で fail-closed）。
fn registrations(file: &File, entry: &str) -> Option<Vec<(String, String, bool)>> {
    let fns = fn_table(file);
    let mut out = vec![];
    for d in reachable(&fns, entry) {
        let locals = locals(d);
        let mut cs = vec![];
        visit_block(&d.body, &mut |e| {
            if let Expr::Call { callee, args } = e {
                if let Some(n) = callee_name(callee) {
                    cs.push((n, args.iter().collect::<Vec<_>>()));
                }
            }
        });
        for (callee, args) in cs {
            if callee == "server.handle" || callee == "server.handle_auth" {
                let (m, p) = resolve(args.get(1)?, &fns, &locals, 0)?;
                out.push((m, p, callee == "server.handle_auth"));
            }
        }
    }
    Some(out)
}

/// 入口から到達できる `client.fetch`／`client.fetch_auth` が要求する、静的に読めるエンドポイント（認証つきか）。
fn requests(file: &File, entry: &str) -> Vec<(String, String, bool)> {
    let fns = fn_table(file);
    let mut out = vec![];
    for d in reachable(&fns, entry) {
        let locals = locals(d);
        let mut cs = vec![];
        visit_block(&d.body, &mut |e| {
            if let Expr::Call { callee, args } = e {
                if let Some(n) = callee_name(callee) {
                    cs.push((n, args.iter().collect::<Vec<_>>()));
                }
            }
        });
        for (callee, args) in cs {
            if callee == "client.fetch" || callee == "client.fetch_auth" {
                if let Some((m, p)) = args.first().and_then(|a| resolve(a, &fns, &locals, 0)) {
                    out.push((m, p, callee == "client.fetch_auth"));
                }
            }
        }
    }
    out
}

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

/// 本体のすべての式を（入れ子の中まで）たどる。
fn visit_block<'a>(b: &'a Block, f: &mut dyn FnMut(&'a Expr)) {
    for s in &b.stmts {
        match &s.kind {
            StmtKind::Let { value, .. } => visit_expr(value, f),
            StmtKind::Assign { target, value } => {
                visit_expr(target, f);
                visit_expr(value, f);
            }
            StmtKind::Expr(e) | StmtKind::Return(Some(e)) => visit_expr(e, f),
            StmtKind::Return(None) => {}
            StmtKind::If(i) => visit_if(i, f),
            StmtKind::While { cond, body } => {
                visit_expr(cond, f);
                visit_block(body, f);
            }
            StmtKind::Match {
                scrutinee, arms, ..
            } => {
                visit_expr(scrutinee, f);
                arms.iter().for_each(|a| visit_block(&a.body, f));
            }
            StmtKind::Break | StmtKind::Continue => {}
        }
    }
}

fn visit_if<'a>(i: &'a crate::ast::IfStmt, f: &mut dyn FnMut(&'a Expr)) {
    visit_expr(&i.cond, f);
    visit_block(&i.then, f);
    match i.otherwise.as_deref() {
        Some(crate::ast::Else::If(n)) => visit_if(n, f),
        Some(crate::ast::Else::Block(b)) => visit_block(b, f),
        None => {}
    }
}

fn visit_expr<'a>(e: &'a Expr, f: &mut dyn FnMut(&'a Expr)) {
    f(e);
    match e {
        Expr::Call { callee, args } => {
            visit_expr(callee, f);
            args.iter().for_each(|a| visit_expr(a, f));
        }
        Expr::Old(x) | Expr::Paren(x) | Expr::Try(x) => visit_expr(x, f),
        Expr::Tuple(xs) => xs.iter().for_each(|x| visit_expr(x, f)),
        Expr::Unary { expr, .. } => visit_expr(expr, f),
        Expr::Binary { lhs, rhs, .. } => {
            visit_expr(lhs, f);
            visit_expr(rhs, f);
        }
        Expr::Field { expr, .. } => visit_expr(expr, f),
        Expr::StructLit { fields, .. } => fields.iter().for_each(|(_, x)| visit_expr(x, f)),
        Expr::Match {
            scrutinee, arms, ..
        } => {
            visit_expr(scrutinee, f);
            arms.iter().for_each(|a| visit_expr(&a.body, f));
        }
        Expr::Closure { body, .. } => match body {
            ClosureBody::Expr(x) => visit_expr(x, f),
            ClosureBody::Block(b) => visit_block(b, f),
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
    "std.os.process",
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

/// 名前・環境変数名・接続文字列の規則（大文字小文字を区別せず照合する）。
fn name_rules(hay: &str) -> Vec<&'static str> {
    let low = hay.to_ascii_lowercase();
    let any = |xs: &[&str]| xs.iter().any(|m| low.contains(&m.to_ascii_lowercase()));
    let mut out = vec![];
    if any(SERVER_MODULES) {
        out.push("サーバー専用モジュール名");
    }
    if any(ENV_NAMES) {
        out.push("サーバーの環境変数名");
    }
    if any(CONNECTION_SCHEMES) {
        out.push("DB・基盤の接続文字列");
    }
    out
}

/// 1 つのテキストを走査する。大文字小文字を区別しない。さらに、文字列の分割・連結（引用符・`+`・空白・改行・
/// バックスラッシュを除いた形）でも名前の規則を照合する（行 0 で報告する。すべてを防ぐものではなく、
/// 段 1・2 の境界検査が主防御で、これは最後の層）。
pub fn scan_text(name: &str, text: &str) -> Vec<Finding> {
    let mut out: Vec<Finding> = vec![];
    for (n, line) in text.lines().enumerate() {
        let mut rules = name_rules(line);
        if let Some(r) = secret_rule(line) {
            rules.push(r);
        }
        for rule in rules {
            out.push(Finding {
                file: name.to_string(),
                line: n + 1,
                rule,
            });
        }
    }
    let joined: String = text
        .chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, '"' | '\'' | '`' | '+' | '\\'))
        .collect();
    for rule in name_rules(&joined) {
        if !out.iter().any(|f| f.rule == rule) {
            out.push(Finding {
                file: name.to_string(),
                line: 0,
                rule,
            });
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
