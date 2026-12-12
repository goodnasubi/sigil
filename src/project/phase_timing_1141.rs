//! Issue #1141（ADR 0098 決定 1、段 R0）。対話実行の 1 入力の固定費を、段ごとに計る（計時専用。製品の動作は変えない）。
//!
//! 対話実行の 1 入力（`ir_eval::Session::step`）が通る段を、公開の入口と `project` の内側（`Proj`）を段ごとに呼んで計る。
//! 検査・結合・IR への変換は製品と同じ呼び出しで、飛ばしたり弱めたりしない。計った値は標準出力へ表で出す。
//!
//! 環境変数（既定は動作確認用の小さな値。全量は `examples/16-repl-bench/phases.sh`）:
//! `PHASE_RUNS`（繰り返し回数、既定 1）、`PHASE_COUNTS`（利用者の関数の数、空白区切り、既定 `0 2`）、
//! `PHASE_SIZES`（関数 1 つの文の数、空白区切り、既定 `1`）。
//!
//! 計る段（1 入力の中で、この順に通る）:
//! - 標準モジュールの構文解析（`parse_std`。読み込まれた全モジュールの合計）
//! - 標準モジュールの検査（`visit_embedded_roots` 全体 − 構文解析。モジュール単位の検査と名前の解決を含む）
//! - 利用者のモジュールの検査（`visit`。入口のモジュール 1 つ）
//! - 結合（`link`。モジュールを 1 つの構文木へ書き換えて結ぶ）
//! - 結んだ全体の型検査（`check::typed_with`。結んだ標準モジュールの分も含む）
//! - IR への変換（`lower::lower_session`）
//! - 追記（`Program::append_over`。**2 入力目以降の費用**で、最初の入力では呼ばれない。1 入力目の内訳の合計には入れない）
//! - 評価器の準備と実行など（`Session::step` 全体 − 上の段の合計。`M::build` と実行を含む。`1 + 1` の実行そのものは数マイクロ秒）

use super::*;
use std::time::Instant;

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

fn median(v: &mut [f64]) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).expect("NaN でない"));
    v[v.len() / 2]
}

fn env_list(name: &str, default: &str) -> Vec<usize> {
    std::env::var(name)
        .unwrap_or_else(|_| default.to_string())
        .split_whitespace()
        .map(|x| x.parse().expect("整数"))
        .collect()
}

const HEAD: &str = "module s\ntargets server\ntrust none\n\n";
const FN_HEAD: &str = "  intent \"t\"\n  requires none\n  ensures none\n  effects none\n";

/// 利用者の関数 `count` 個（それぞれ `stmts` 個の文）と、入口 `main` を持つソース。`extra` は main の本体の末尾に足す文。
fn source(count: usize, stmts: usize, extra: &str) -> String {
    let mut s = String::from(HEAD);
    for i in 0..count {
        s.push_str(&format!("fn d{i}(n: Int) -> Int\n{FN_HEAD}{{\n"));
        let mut prev = "n".to_string();
        for k in 0..stmts.saturating_sub(1) {
            s.push_str(&format!("  let a{k} = {prev} + {k};\n"));
            prev = format!("a{k}");
        }
        s.push_str(&format!("  return {prev} + {i};\n}}\n\n"));
    }
    s.push_str(&format!(
        "pub fn main()\n{FN_HEAD}{{\n  let _ = 1 + 1;\n{extra}}}\n"
    ));
    s
}

#[derive(Default)]
struct Row {
    std_parse: Vec<f64>,
    std_check: Vec<f64>,
    user_check: Vec<f64>,
    link: Vec<f64>,
    link_total: Vec<f64>,
    typed: Vec<f64>,
    lower: Vec<f64>,
    append: Vec<f64>,
    step_first: Vec<f64>,
    step_second: Vec<f64>,
    rest: Vec<f64>,
}

fn one_run(src: &str, row: &mut Row) {
    let opts = crate::exec::Options::default();
    let copts = crate::exec::check_options(&opts);

    // 結合の全体（`link_sources`。下の段別の合計と照らす）。
    let t = Instant::now();
    let _ = link_sources(&[src], &copts).expect("結べる");
    row.link_total.push(ms(t));

    // 段別（`link_sources` と同じ手順）。
    let file = crate::parse(src).expect("構文解析できる");
    let entry = file.module.name.join(".");
    let mut p = Proj {
        src: Src::Mem(HashMap::new()),
        opts: &copts,
        mods: HashMap::new(),
        order: vec![],
        stack: vec![],
        cands: HashMap::new(),
        embedded: Default::default(),
    };
    let t = Instant::now();
    p.visit_embedded_roots(&file, None)
        .expect("標準モジュールを検査できる");
    let roots = ms(t);
    // 読み込まれた標準モジュールの構文解析だけを、同じ原文でやり直して計る。
    let names: Vec<String> = p.order.clone();
    let t = Instant::now();
    for n in &names {
        let s = crate::stdlib::embedded::lookup(n, &copts.embedded_extra).expect("登録がある");
        crate::parser::parse_std(s).expect("構文解析できる");
    }
    let parse = ms(t);
    row.std_parse.push(parse);
    row.std_check.push(roots - parse);
    let t = Instant::now();
    p.visit(PathBuf::from("<ソース 1>"), file)
        .expect("入口を検査できる");
    row.user_check.push(ms(t));
    let t = Instant::now();
    let linked = p.link(&entry).expect("結べる");
    row.link.push(ms(t));

    let t = Instant::now();
    let typed = crate::check::typed_with(&linked, &copts).expect("検査に通る");
    row.typed.push(ms(t));
    let t = Instant::now();
    let (prog, _) = crate::lower::lower_session(&typed, "main")
        .map_err(|e| e.0)
        .expect("下ろせる");
    row.lower.push(ms(t));
    let (prog2, _) = crate::lower::lower_session(&typed, "main")
        .map_err(|e| e.0)
        .expect("下ろせる");
    let mut base = prog;
    let old = base.entry;
    let t = Instant::now();
    base.append_over(prog2, Some(old));
    row.append.push(ms(t));

    // 対話実行の 1 入力（新しいセッションの最初の入力と、同じセッションの 2 つ目の入力）。
    let mut s = crate::ir_eval::Session::new(crate::exec::Options::default(), "main");
    let t = Instant::now();
    let o = s.step(src);
    let first = ms(t);
    assert!(o.error.is_none(), "最初の入力が通る");
    row.step_first.push(first);
    let src2 = source_with_more(src);
    let t = Instant::now();
    let o = s.step(&src2);
    row.step_second.push(ms(t));
    assert!(o.error.is_none(), "2 つ目の入力が通る");
    drop(s.finish());

    let sum = parse
        + (roots - parse)
        + row.user_check.last().unwrap()
        + row.link.last().unwrap()
        + row.typed.last().unwrap()
        + row.lower.last().unwrap();
    // 最初の入力ではプログラムを直接保存し、`append_over` は呼ばない（`ir_eval/session.rs` の `step`）ので、追記は引かない。
    row.rest.push(first - sum);
}

/// 同じソースの `main` の本体へ文を 1 つ足す（2 つ目の入力）。
fn source_with_more(src: &str) -> String {
    let end = src.rfind("}\n").expect("main の閉じ括弧");
    format!("{}  let z = 2;\n{}", &src[..end], &src[end..])
}

#[test]
fn phase_timing_1141() {
    let runs: usize = std::env::var("PHASE_RUNS")
        .ok()
        .map_or(1, |x| x.parse().expect("整数"));
    let counts = env_list("PHASE_COUNTS", "0 2");
    let sizes = env_list("PHASE_SIZES", "1");
    let handle = std::thread::Builder::new()
        .stack_size(512 * 1024 * 1024)
        .spawn(move || {
            println!("| 関数の文の数 | 関数の数 | 標準の構文解析 | 標準の検査 | 利用者の検査 | 結合 | 全体の型検査 | IR への変換 | 追記（2 入力目以降） | 準備と実行など（1 入力目） | 1 入力目（全体） | 2 入力目（全体） | `link_sources` 全体 |");
            println!("|---|---|---|---|---|---|---|---|---|---|---|---|---|");
            for &stmts in &sizes {
                for &count in &counts {
                    let src = source(count, stmts, "");
                    let mut row = Row::default();
                    for _ in 0..runs {
                        one_run(&src, &mut row);
                    }
                    let f = |v: &mut Vec<f64>| format!("{:.1}", median(v));
                    println!(
                        "| {stmts} | {count} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |",
                        f(&mut row.std_parse),
                        f(&mut row.std_check),
                        f(&mut row.user_check),
                        f(&mut row.link),
                        f(&mut row.typed),
                        f(&mut row.lower),
                        f(&mut row.append),
                        f(&mut row.rest),
                        f(&mut row.step_first),
                        f(&mut row.step_second),
                        f(&mut row.link_total),
                    );
                }
            }
        })
        .expect("スレッドを作れる");
    handle.join().expect("計測が終わる");
}
