//! 対話実行 `sigil repl`（ADR 0097、P3-2a・b）。標準入力から定義と式を 1 つずつ読み、検査のあと SIR 評価器で評価して値を出す。
//!
//! 1 入力は定義（`fn`）または式。セッションは `fn` の定義を溜め、式は仮想の入口関数 `main` に包んで
//! `sigil run` と同じ道（検査 → SIR 評価器）で評価する（P3-2b。`let` と値の保持は P3-2c）。
//! 検査を省く経路・別の実行器は無い。入力を加えた候補のセッション全体を検査し、通ったときだけ確定する。
//! 効果の許可は起動時の `Options::permissions` だけで、入力からは変えられない。

use crate::error::{Error, ErrorKind};
use crate::exec::{Options, RunError, STOP_EXIT_CODE};
use crate::parser::{parse_repl_input, ReplParse};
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
                return first_failure.unwrap_or(1);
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

/// セッション。`fn` の定義（名前と入力の文）を溜める。式は定義を持たず、評価のたびに包んで検査する。
#[derive(Debug, Default)]
pub struct Session {
    fns: Vec<(String, String)>,
}

impl Session {
    /// セッションの定義の入力の文（定義の順）。失敗した入力の前後の比較に使う。
    pub fn definitions(&self) -> Vec<&str> {
        self.fns.iter().map(|(_, t)| t.as_str()).collect()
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
            ReplParse::Complete(_) => Some(self.eval(text, out, err, opts)),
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
        let (src, ranges, _) = assemble(&candidate);
        let checked = crate::parse(&src).and_then(|file| {
            crate::check::check_file_with(&file, &crate::exec::check_options(opts))
        });
        match checked {
            Ok(()) => {
                self.fns = candidate;
                Step::Ok
            }
            Err(e) => {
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
        }
    }

    /// 式の型と効果を、検査器の結果から求める（式が起こす効果の集合として扱う。ADR 0097 決定 3）。
    /// 効果は「本体が起こすが宣言にない」という検査の誤りから 1 つずつ足して決める。
    fn probe(&self, expr: &str, opts: &Options) -> Result<(String, Vec<String>), (Error, Lines)> {
        let mut effects: Vec<String> = vec![];
        for _ in 0..32 {
            let (src, lines) = self.wrap(expr, None, &effects);
            let file = crate::parse(&src).map_err(|e| (e, lines.clone()))?;
            match crate::check::typed_with(&file, &crate::exec::check_options(opts)) {
                Ok(t) => {
                    let ty = file
                        .items
                        .iter()
                        .find_map(|i| match i {
                            crate::ast::Item::Fn(f) if f.name == ENTRY => f.body.stmts.first(),
                            _ => None,
                        })
                        .and_then(|s| t.let_type_source(s))
                        .unwrap_or_else(|| "Unit".to_string());
                    return Ok((ty, effects));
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
        let (_, lines) = self.wrap(expr, None, &effects);
        Err((
            Error::new(
                ErrorKind::EffectMissing,
                Default::default(),
                "式の効果を決められない",
            ),
            lines,
        ))
    }

    /// 定義の並びのあとに、式を包んだ入口関数を置いたソース。`ret` が `None` なら `Unit`（値を返さない）。
    fn wrap(&self, expr: &str, ret: Option<&str>, effects: &[String]) -> (String, Lines) {
        let (mut src, ranges, next) = assemble(&self.fns);
        let eff = if effects.is_empty() {
            "none".to_string()
        } else {
            effects.join(", ")
        };
        src.push_str(&format!(
            "pub fn {ENTRY}(){}\n  intent \"repl\"\n  requires none\n  ensures none\n  effects {eff}\n{{\n",
            ret.map(|t| format!(" -> {t}")).unwrap_or_default()
        ));
        src.push_str(&format!("  let value = {expr};\n"));
        if ret.is_some() {
            src.push_str("  return value;\n");
        }
        src.push_str("}\n");
        (
            src,
            Lines {
                ranges,
                expr_line: next + ENTRY_HEAD_LINES,
            },
        )
    }

    fn eval(&self, expr: &str, out: &mut impl Write, err: &mut impl Write, opts: &Options) -> Step {
        let (ty, effects) = match self.probe(expr, opts) {
            Ok(x) => x,
            Err((e, lines)) => {
                report_error(err, &e, &lines.ranges, lines.expr_line);
                return Step::Failed(1);
            }
        };
        let unit = ty == "Unit";
        if !unit && (ty.contains('_') || ty.starts_with('&') || ty.starts_with("fn(")) {
            let _ = writeln!(err, "{NAME}: 型 {ty} の値は表示できない");
            return Step::Failed(1);
        }
        let (src, lines) = self.wrap(expr, (!unit).then_some(ty.as_str()), &effects);
        match crate::ir_eval::run_sources_with(&[&src], ENTRY, &[], opts) {
            Ok(o) => {
                let _ = write!(out, "{}", o.output);
                if !unit {
                    let _ = writeln!(out, "{}", o.value);
                }
                for d in &o.drops {
                    let _ = writeln!(err, "drop: {d}");
                }
                Step::Ok
            }
            Err(f) => {
                let _ = write!(out, "{}", f.output);
                for d in f.drops.iter() {
                    let _ = writeln!(err, "drop: {d}");
                }
                match f.error {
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
                }
            }
        }
    }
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
