//! 対話実行 `sigil repl`（ADR 0097、P3-2a）。標準入力から式を 1 つずつ読み、検査のあと SIR 評価器で評価して値を出す。
//!
//! P3-2a はセッションの定義（`fn`・`let`）を持たない。1 入力 = 1 つの式で、仮想の入口関数 `main` に包んで
//! `sigil run` と同じ道（検査 → SIR 評価器）で評価する。検査を省く経路・別の実行器は無い。
//! 効果の許可は起動時の `Options::permissions` だけで、入力からは変えられない。

use crate::error::{Error, ErrorKind};
use crate::exec::{Options, RunError, STOP_EXIT_CODE};
use crate::parser::{parse_repl_expr, ReplParse};
use std::io::{BufRead, Write};

/// 報告に出すファイル名の代わり。
const NAME: &str = "<repl>";
/// 包みの関数の先頭から式の最初の行までの行数（報告の行を入力の行へ直すため）。
const HEADER_LINES: u32 = 10;

/// 1 入力の結果。
enum Step {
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
    let mut first_failure: Option<u8> = None;
    let mut buf = String::new();
    for line in input.lines() {
        let line = match line {
            Ok(l) => l,
            Err(e) => {
                // 読み取りの失敗（不正な UTF-8 を含む）は、入力列の欠落として失敗に数え、打ち切る。
                // 未完結の入力は、下の「EOF で未完結」の報告に回さず、ここで捨てる。
                let _ = writeln!(err, "{NAME}: 入力を読めない: {e}");
                first_failure.get_or_insert(1);
                return first_failure.unwrap_or(1);
            }
        };
        buf.push_str(&line);
        buf.push('\n');
        match parse_repl_expr(&buf) {
            ReplParse::Incomplete => {
                if buf.trim().is_empty() || only_comments(&buf) {
                    buf.clear();
                }
                continue;
            }
            ReplParse::Error(e) => {
                report_error(err, &e);
                first_failure.get_or_insert(1);
            }
            ReplParse::Complete(_) => match eval(&buf, out, err, opts) {
                Step::Ok => {}
                Step::Failed(code) => {
                    first_failure.get_or_insert(code);
                }
                Step::Exit(code) => return code,
            },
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

fn report_error(err: &mut impl Write, e: &Error) {
    let mut e = e.clone();
    if e.span.line > HEADER_LINES {
        e.span.line -= HEADER_LINES;
    }
    let _ = writeln!(err, "{NAME}:{e}");
}

/// 包みのソース。`ret` が `None` なら `Unit`（値を返さない）。
fn wrapper(expr: &str, ret: Option<&str>, effects: &[String]) -> String {
    let eff = if effects.is_empty() {
        "none".to_string()
    } else {
        effects.join(", ")
    };
    let head = format!(
        "module repl\n  targets server\n  trust none\n\npub fn main(){}\n  intent \"repl\"\n  requires none\n  ensures none\n  effects {eff}\n{{\n",
        ret.map(|t| format!(" -> {t}")).unwrap_or_default()
    );
    debug_assert_eq!(head.lines().count() as u32, HEADER_LINES);
    match ret {
        None => format!("{head}  let value = {expr};\n}}\n"),
        Some(_) => format!("{head}  let value = {expr};\n  return value;\n}}\n"),
    }
}

/// 式の型と効果を、検査器の結果から求める（式が起こす効果の集合として扱う。ADR 0097 決定 3）。
/// 効果は「本体が起こすが宣言にない」という検査の誤りから 1 つずつ足して決める。
fn probe(expr: &str, opts: &Options) -> Result<(String, Vec<String>), Error> {
    let mut effects: Vec<String> = vec![];
    for _ in 0..32 {
        let src = wrapper(expr, None, &effects);
        let file = crate::parse(&src)?;
        match crate::check::typed_with(&file, &crate::exec::check_options(opts)) {
            Ok(t) => {
                let ty = file
                    .items
                    .iter()
                    .find_map(|i| match i {
                        crate::ast::Item::Fn(f) if f.name == "main" => f.body.stmts.first(),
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
                    _ => return Err(e),
                }
            }
            Err(e) => return Err(e),
        }
    }
    Err(Error::new(
        ErrorKind::EffectMissing,
        Default::default(),
        "式の効果を決められない",
    ))
}

fn eval(expr: &str, out: &mut impl Write, err: &mut impl Write, opts: &Options) -> Step {
    let (ty, effects) = match probe(expr, opts) {
        Ok(x) => x,
        Err(e) => {
            report_error(err, &e);
            return Step::Failed(1);
        }
    };
    let unit = ty == "Unit";
    if !unit && (ty.contains('_') || ty.starts_with('&') || ty.starts_with("fn(")) {
        let _ = writeln!(err, "{NAME}: 型 {ty} の値は表示できない");
        return Step::Failed(1);
    }
    let src = wrapper(expr, (!unit).then_some(ty.as_str()), &effects);
    match crate::ir_eval::run_sources_with(&[&src], "main", &[], opts) {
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
                    if s.line > HEADER_LINES {
                        s.line -= HEADER_LINES;
                    }
                    let _ = writeln!(err, "{NAME}: {s}");
                    Step::Failed(STOP_EXIT_CODE)
                }
                RunError::Denied(m) => {
                    let _ = writeln!(err, "{NAME}: 効果の許可がない:\n{m}");
                    Step::Failed(STOP_EXIT_CODE)
                }
                RunError::Check(e) => {
                    report_error(err, &e);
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
