//! 対話実行（ADR 0097）。関数は項目に、let と式は入口関数の本体に加える。
//! 候補全体を再検査し、許可を起動時に固定した SIR 評価器で新しい文だけを実行する。

use crate::ast::{File, Item, Pattern, StmtKind};
use crate::error::{Error, ErrorKind};
use crate::exec::{Options, RunError, STOP_EXIT_CODE};
use crate::ir_eval::Session as Evaluator;
use crate::parser::{parse_repl_input, ReplParse};
use std::collections::HashMap;
use std::io::{BufRead, Write};

/// 報告に出すファイル名の代わり。
const NAME: &str = "<repl>";
/// 包みの入口関数の名前。利用者の定義には使えない。
const ENTRY: &str = "main";
/// モジュール宣言（セッションの開始時に固定。入力では書けない）。
const MODULE_HEADER: &str = "module repl\n  targets server\n  trust none\n\n";
/// 包みの入口関数の先頭から式の行までの行数（`pub fn` から `{` まで）。
const ENTRY_HEAD_LINES: u32 = 6;

/// 1 入力の結果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Ok,
    /// 失敗した入力（検査・構文は 1、停止・許可なしは 70）。
    Failed(u8),
    /// `process.exit(n)` でセッションを終える。
    Exit(u8),
}

/// 入力を読み切るまで（または `process.exit` まで）セッションを動かし、終了コードを返す。
/// 値は `out`、報告は `err` へ書く。
pub fn run_session(
    input: impl BufRead,
    out: &mut impl Write,
    err: &mut impl Write,
    opts: &Options,
) -> u8 {
    let mut session = Session::default();
    let mut first_failure: Option<u8> = None;
    let mut buf = String::new();
    for line in input.lines() {
        let line = match line {
            Ok(l) => l,
            Err(e) => {
                // 読み取りの失敗（不正な UTF-8 を含む）は、入力列の欠落として失敗に数え、打ち切る。
                let _ = writeln!(err, "{NAME}: 入力を読めない: {e}");
                first_failure.get_or_insert(1);
                buf.clear();
                break;
            }
        };
        buf.push_str(&line);
        buf.push('\n');
        match session.input(&buf, out, err, opts) {
            None => {
                if buf.trim().is_empty() || only_comments(&buf) {
                    buf.clear();
                }
                continue;
            }
            Some(Step::Ok) => {}
            Some(Step::Failed(code)) => {
                first_failure.get_or_insert(code);
            }
            Some(Step::Exit(code)) => return code,
        }
        buf.clear();
    }
    if !buf.trim().is_empty() && !only_comments(&buf) {
        let _ = writeln!(
            err,
            "{NAME}: 入力が未完結のまま終わった: {}",
            buf.trim_end()
        );
        first_failure.get_or_insert(1);
    }
    if let Some(vm) = session.vm {
        let end = vm.finish();
        let _ = write!(out, "{}", end.output);
        for d in end.drops {
            let _ = writeln!(err, "drop: {d}");
        }
    }
    first_failure.unwrap_or(0)
}

fn only_comments(s: &str) -> bool {
    s.lines()
        .all(|l| l.trim().is_empty() || l.trim_start().starts_with("//"))
}

/// 組み立てたソースの中の 1 つの定義の行の範囲（1 始まり、両端を含む）。
#[derive(Clone)]
struct Range {
    name: String,
    start: u32,
    end: u32,
}

/// 確定した入力だけを保持する。評価器は最初の入力の設定で固定する。
#[derive(Default)]
pub struct Session {
    fns: Vec<(String, String)>,
    body: Vec<Statement>,
    vm: Option<Evaluator>,
}

struct Statement {
    text: String,
    expression: bool,
}

struct Candidate {
    file: File,
    release: Vec<String>,
    display: bool,
    src: String,
    lines: Lines,
    ty: String,
}

impl Session {
    /// セッションの定義の入力の文（定義の順）。失敗した入力の前後の比較に使う。
    pub fn definitions(&self) -> Vec<&str> {
        self.fns
            .iter()
            .map(|(_, t)| t.as_str())
            .chain(
                self.body
                    .iter()
                    .filter(|s| !s.expression)
                    .map(|s| s.text.as_str()),
            )
            .collect()
    }

    /// 1 つの入力を処理する。構文として未完結なら `None`（継続行を読む）。
    pub fn input(
        &mut self,
        text: &str,
        out: &mut impl Write,
        err: &mut impl Write,
        opts: &Options,
    ) -> Option<Step> {
        match parse_repl_input(text) {
            ReplParse::Incomplete => None,
            ReplParse::Error(e) => {
                report_error(err, &e, &[], u32::MAX);
                Some(Step::Failed(1))
            }
            ReplParse::Fn(f) => Some(self.define(&f.name, text, err, opts)),
            ReplParse::Let => Some(self.eval(text, false, out, err, opts)),
            ReplParse::Complete(_) => {
                Some(self.eval(&format!("  let _ = {text}\n;"), true, out, err, opts))
            }
        }
    }

    /// 定義を加える（再定義は置き換える）。候補のセッション全体を検査して通ったときだけ確定する。
    fn define(&mut self, name: &str, text: &str, err: &mut impl Write, opts: &Options) -> Step {
        if name == ENTRY {
            let _ = writeln!(
                err,
                "{NAME}: 関数名 `{ENTRY}` は対話実行の入口に使うので定義できない"
            );
            return Step::Failed(1);
        }
        let mut candidate = self.fns.clone();
        match candidate.iter_mut().find(|(n, _)| n == name) {
            Some(slot) => slot.1 = text.to_string(),
            None => candidate.push((name.to_string(), text.to_string())),
        }
        let previous = std::mem::replace(&mut self.fns, candidate);
        let step = match self.probe(None, opts) {
            Ok(candidate) => self.execute(candidate, &mut std::io::sink(), err, opts),
            Err((e, lines)) => {
                let ranges = lines.ranges;
                report_error(err, &e, &ranges, u32::MAX);
                // 既存の定義が再検査で落ちたとき（再定義の影響）は、どの定義かを添える。
                if let Some(r) = ranges
                    .iter()
                    .find(|r| r.start <= e.span.line && e.span.line <= r.end && r.name != name)
                {
                    let _ = writeln!(
                        err,
                        "{NAME}: 落ちたのは定義済みの関数 `{}`（この入力の再検査）。セッションは変わらない",
                        r.name
                    );
                }
                Step::Failed(1)
            }
        };
        if step != Step::Ok {
            self.fns = previous;
        }
        step
    }

    /// 式の型と効果を、検査器の結果から求める（式が起こす効果の集合として扱う。ADR 0097 決定 3）。
    /// 効果は「本体が起こすが宣言にない」という検査の誤りから 1 つずつ足して決める。
    fn probe(&self, stmt: Option<&Statement>, opts: &Options) -> Result<Candidate, (Error, Lines)> {
        let mut effects: Vec<String> = vec![];
        for _ in 0..32 {
            let (src, lines) = self.wrap(stmt, &effects);
            let mut file = crate::parse(&src).map_err(|e| (e, lines.clone()))?;
            let release = generations(&mut file, self.body.iter().chain(stmt));
            match crate::check::typed_with(&file, &crate::exec::check_options(opts)) {
                Ok(t) => {
                    let ty = file
                        .items
                        .iter()
                        .find_map(|i| match i {
                            crate::ast::Item::Fn(f) if f.name == ENTRY => f.body.stmts.last(),
                            _ => None,
                        })
                        .and_then(|s| t.let_type_source(s))
                        .unwrap_or_else(|| "Unit".to_string());
                    return Ok(Candidate {
                        file,
                        release,
                        display: false,
                        src,
                        lines,
                        ty,
                    });
                }
                Err(e) if e.kind == ErrorKind::EffectMissing => {
                    // 「関数 `main` の本体は効果 `X` を起こすが…」の `X`
                    let atom = e.message.split('`').nth(3).map(str::to_string);
                    match atom {
                        Some(a) if !effects.contains(&a) => effects.push(a),
                        _ => return Err((e, lines)),
                    }
                }
                Err(e) => return Err((e, lines)),
            }
        }
        let (_, lines) = self.wrap(stmt, &effects);
        Err((
            Error::new(
                ErrorKind::EffectMissing,
                Default::default(),
                "式の効果を決められない",
            ),
            lines,
        ))
    }

    fn wrap(&self, stmt: Option<&Statement>, effects: &[String]) -> (String, Lines) {
        let (mut src, ranges, next) = assemble(&self.fns);
        let eff = if effects.is_empty() {
            "none".to_string()
        } else {
            effects.join(", ")
        };
        src.push_str(&format!(
            "pub fn {ENTRY}()\n  intent \"repl\"\n  requires none\n  ensures none\n  effects {eff}\n{{\n"
        ));
        let mut expr_line = next + ENTRY_HEAD_LINES;
        for previous in &self.body {
            let text = previous.text.trim_end();
            src.push_str(text);
            src.push('\n');
            expr_line += text.lines().count() as u32;
        }
        if let Some(s) = stmt {
            src.push_str(s.text.trim_end());
            src.push('\n');
        }
        src.push_str("}\n");
        (src, Lines { ranges, expr_line })
    }

    fn eval(
        &mut self,
        expr: &str,
        expression: bool,
        out: &mut impl Write,
        err: &mut impl Write,
        opts: &Options,
    ) -> Step {
        let stmt = Statement {
            text: expr.to_string(),
            expression,
        };
        let mut candidate = match self.probe(Some(&stmt), opts) {
            Ok(x) => x,
            Err((e, lines)) => {
                report_error(err, &e, &lines.ranges, lines.expr_line);
                return Step::Failed(1);
            }
        };
        let ty = &candidate.ty;
        let unit = !expression || ty == "Unit";
        if !unit && (ty.contains('_') || ty.starts_with('&') || ty.starts_with("fn(")) {
            let _ = writeln!(err, "{NAME}: 型 {ty} の値は表示できない");
            return Step::Failed(1);
        }
        candidate.display = !unit;
        let step = self.execute(candidate, out, err, opts);
        if step == Step::Ok {
            self.body.push(stmt);
        }
        step
    }

    fn execute(
        &mut self,
        candidate: Candidate,
        out: &mut impl Write,
        err: &mut impl Write,
        opts: &Options,
    ) -> Step {
        let lines = candidate.lines;
        let vm = self
            .vm
            .get_or_insert_with(|| Evaluator::new(opts.clone(), ENTRY));
        let result = vm.repl_step(
            &candidate.src,
            candidate.file,
            candidate.release,
            candidate.display,
        );
        let _ = write!(out, "{}", result.output);
        for d in result.drops {
            let _ = writeln!(err, "drop: {d}");
        }
        match result.error {
            None => Step::Ok,
            Some(error) => match error {
                RunError::Exit(code) => Step::Exit(code),
                RunError::Stop(mut s) => {
                    s.line = lines.map(s.line);
                    let _ = writeln!(err, "{NAME}: {s}");
                    Step::Failed(STOP_EXIT_CODE)
                }
                RunError::Denied(m) => {
                    let _ = writeln!(err, "{NAME}: 効果の許可がない:\n{m}");
                    Step::Failed(STOP_EXIT_CODE)
                }
                RunError::Check(e) => {
                    report_error(err, &e, &lines.ranges, lines.expr_line);
                    Step::Failed(1)
                }
                e => {
                    let _ = writeln!(err, "{NAME}:{e}");
                    Step::Failed(1)
                }
            },
        }
    }
}

/// 検査前に同名の束縛を世代別にする。右辺は更新前の世代を参照する。
/// `$` は入力の識別子に現れない。最後の文が成功したときに破棄する名前を返す。
fn generations<'a>(
    file: &mut File,
    statements: impl Iterator<Item = &'a Statement>,
) -> Vec<String> {
    fn bind(
        p: &mut Pattern,
        names: &mut HashMap<String, String>,
        seen: &mut std::collections::HashSet<String>,
        release: &mut Vec<String>,
    ) {
        match p {
            Pattern::Bind(n) => {
                let key = n.clone();
                if !seen.insert(key.clone()) {
                    *n = names[&key].clone();
                    return;
                }
                if let Some(old) = names.get(&key) {
                    release.push(old.clone());
                    *n = format!("{old}$");
                }
                names.insert(key, n.clone());
            }
            Pattern::Tuple(ps) => {
                for p in ps {
                    bind(p, names, seen, release);
                }
            }
            _ => {}
        }
    }
    let mut names = HashMap::new();
    let mut release = vec![];
    for item in &mut file.items {
        let Item::Fn(f) = item else { continue };
        if f.name != ENTRY {
            continue;
        }
        for (i, (stmt, input)) in f.body.stmts.iter_mut().zip(statements).enumerate() {
            release.clear();
            if let StmtKind::Let { pattern, value, .. } = &mut stmt.kind {
                *value = crate::check::rename_names(value, &names);
                if input.expression {
                    let name = format!("$result{i}");
                    *pattern = Pattern::Bind(name.clone());
                    release.push(name);
                } else {
                    bind(pattern, &mut names, &mut Default::default(), &mut release);
                    release.reverse();
                }
            }
        }
        break;
    }
    release
}

/// 組み立てたソースの行を、入力の行へ直す表。
#[derive(Clone)]
struct Lines {
    ranges: Vec<Range>,
    expr_line: u32,
}

impl Lines {
    fn map(&self, line: u32) -> u32 {
        map_line(line, &self.ranges, self.expr_line)
    }
}

fn map_line(line: u32, ranges: &[Range], expr_line: u32) -> u32 {
    if line >= expr_line {
        return line - expr_line + 1;
    }
    match ranges.iter().find(|r| r.start <= line && line <= r.end) {
        Some(r) => line - r.start + 1,
        None => line,
    }
}

fn report_error(err: &mut impl Write, e: &Error, ranges: &[Range], expr_line: u32) {
    let mut e = e.clone();
    e.span.line = map_line(e.span.line, ranges, expr_line);
    let _ = writeln!(err, "{NAME}:{e}");
}

/// モジュール宣言と定義の並びのソース、各定義の行の範囲、次の（定義のあとの）行を返す。
fn assemble(fns: &[(String, String)]) -> (String, Vec<Range>, u32) {
    let mut src = MODULE_HEADER.to_string();
    let mut line = MODULE_HEADER.lines().count() as u32 + 1;
    let mut ranges = Vec::new();
    for (name, text) in fns {
        let text = text.trim_end_matches('\n');
        let n = text.lines().count() as u32;
        ranges.push(Range {
            name: name.clone(),
            start: line,
            end: line + n.saturating_sub(1),
        });
        src.push_str(text);
        src.push_str("\n\n");
        line += n + 1;
    }
    (src, ranges, line)
}
