//! Issue #1133。再開できる実行は、入力のたびに同じ関数を重複して追記しない。
//!
//! 入力のたびに全体を lower して追記しても、前と同じ関数（標準ライブラリを含む）は前の番号へ寄せ、入口の関数は
//! 前の入口の場所に置く。関数の数は入力の数に比例して増えない。
use sigil::exec::Options;
use sigil::ir::Program;
use sigil::ir_eval::Session;

fn head(ret: &str) -> String {
    format!("module s\ntargets server\ntrust none\n\nfn f(n: Int) -> Int\n  intent \"t\"\n  requires none\n  ensures none\n  effects none\n{{\n  return n + {ret};\n}}\n\n")
}

fn source(f_adds: &str, body: &str) -> String {
    format!(
        "{}pub fn main()\n  intent \"t\"\n  requires none\n  ensures none\n  effects none\n{{\n{body}}}\n",
        head(f_adds)
    )
}

/// (関数の数, 入口以外のブロックの数)。
fn size(p: &Program) -> (usize, usize) {
    let blocks = p
        .funcs
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != p.entry)
        .map(|(_, f)| f.blocks.len())
        .sum();
    (p.funcs.len(), blocks)
}

#[test]
fn the_program_does_not_grow_with_the_number_of_inputs() {
    // 入力ごとに文が 1 つ増える。関数・ブロック（入口以外）・入口の番号は、最初の入力から変わらない。
    let mut s = Session::new(Options::default(), "main");
    let mut body = String::new();
    let mut first = None;
    for i in 0..120 {
        body.push_str(&format!("  let a{i} = f({i});\n"));
        let o = s.step(&source("1", &body));
        assert!(o.error.is_none(), "{:?}", o.error);
        if i == 0 || i == 119 {
            let p = s.program().unwrap();
            let now = (size(&p), p.entry, p.strings.len());
            match &first {
                None => first = Some((now, p.stop_sites.len())),
                Some((then, stops)) => {
                    assert_eq!(&now, then, "入力 {i} 件目で増えた");
                    // 停止の地点は、増えた文の分（検査つき演算ごとに少数）だけ増える。入力ごとの全体の重複はしない。
                    assert!(
                        p.stop_sites.len() - stops <= 4 * 119,
                        "{}",
                        p.stop_sites.len()
                    );
                }
            }
        }
    }
    s.finish();
}

#[test]
fn redefining_a_function_back_and_forth_reuses_the_older_versions() {
    // 関数の 2 つの版を交互に定義しても、関数の数は 2 版ぶんより増えない（同じ版は前の番号へ寄せる）。
    let mut s = Session::new(Options::default(), "main");
    let mut body = String::new();
    let mut counts = vec![];
    for i in 0..40 {
        body.push_str(&format!("  let a{i} = f({i});\n"));
        let o = s.step(&source(if i % 2 == 0 { "1" } else { "2" }, &body));
        assert!(o.error.is_none(), "{:?}", o.error);
        if i >= 1 {
            counts.push(s.program().unwrap().funcs.len());
        }
    }
    // 2 つの版が出そろったあと（i = 1 以降）は増えない。
    assert!(counts.windows(2).all(|w| w[0] == w[1]), "{counts:?}");
    s.finish();
}
