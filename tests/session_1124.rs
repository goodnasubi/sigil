//! Issue #1124（ADR 0097 決定 7、段 P3-2c0）。評価器の再開できる実行（`ir_eval::Session`）。
//!
//! 入口の関数の最上位の文を、新しい文だけ実行して続ける。最上位の `let` の値を入力のあいだ持ち越し、
//! 同じ文の並びを一括で実行した結果と、値・出力・停止・破棄の順序（`--trace-drops`）で一致させる。

use sigil::exec::Options;
use sigil::ir_eval::{run_sources_with, Session};

const HEAD: &str = r#"module s
targets server
trust none

struct Probe {
  id: Int,
}

struct Outer {
  p: Probe,
}

fn make(id: Int) -> Probe
  intent "試験"
  requires none
  ensures none
  effects none
{
  return Probe { id: id };
}

fn take(p: Probe) -> Int
  intent "試験"
  requires none
  ensures none
  effects none
{
  return p.id;
}

fn peek(p: &Probe) -> Int
  intent "試験"
  requires none
  ensures none
  effects none
{
  return p.id;
}

"#;

/// 入口の関数 `main` に最上位の文を並べた全体のソース。
fn src(stmts: &[&str]) -> String {
    let mut s = HEAD.to_string();
    // 効果の宣言は本体と一致させる（過不足は検査の誤り）。
    let eff = if stmts.iter().any(|x| x.contains("console.")) {
        "console"
    } else {
        "none"
    };
    s.push_str(&format!(
        "pub fn main()\n  intent \"試験\"\n  requires none\n  ensures none\n  effects {eff}\n{{\n"
    ));
    for st in stmts {
        s.push_str("  ");
        s.push_str(st);
        s.push('\n');
    }
    s.push_str("}\n");
    s
}

fn opts() -> Options {
    Options {
        trace_drops: true,
        capture_console: true,
        ..Options::default()
    }
}

/// 同じ文の並びを一括で実行した（出力, 破棄の記録）。
fn one_shot(stmts: &[&str]) -> (String, Vec<String>) {
    let o = run_sources_with(&[&src(stmts)], "main", &[], &opts())
        .unwrap_or_else(|e| panic!("一括の実行が失敗: {:?}", e.error));
    (o.output, o.drops)
}

/// 文の並びを、`cuts` の区切りごとの入力として再開しながら実行した（出力, 破棄の記録）。
fn resumed(stmts: &[&str], cuts: &[usize]) -> (String, Vec<String>) {
    let mut s = Session::new(opts(), "main");
    let (mut output, mut drops) = (String::new(), vec![]);
    for &n in cuts {
        let o = s.step(&src(&stmts[..n]));
        assert!(o.error.is_none(), "{n} 文目までの入力が失敗: {:?}", o.error);
        assert_eq!(o.done, n);
        output.push_str(&o.output);
        drops.extend(o.drops);
    }
    let f = s.finish();
    output.push_str(&f.output);
    drops.extend(f.drops);
    (output, drops)
}

const PROGRAM: &[&str] = &[
    "let a = make(1);",
    "let b = make(2);",
    "console.log(&peek(&a));",
    "let n = take(a);",
    "let c = make(3);",
    "console.log(&n);",
    "console.log(&peek(&c));",
];

#[test]
fn resumed_run_matches_one_shot_run() {
    let want = one_shot(PROGRAM);
    // 1 文ずつ、2 文ずつ、全部を一度に、のどの区切りでも同じ。
    for cuts in [
        vec![1, 2, 3, 4, 5, 6, 7],
        vec![2, 4, 6, 7],
        vec![3, 7],
        vec![7],
    ] {
        let got = resumed(PROGRAM, &cuts);
        assert_eq!(got, want, "区切り {cuts:?}");
    }
    // 破棄の順序は、`take` が受けた値、そのあとセッションの終わりで `c`、`b`（宣言の逆順）。
    assert_eq!(
        want.1,
        ["Probe { id: 1 }", "Probe { id: 3 }", "Probe { id: 2 }"]
    );
    assert_eq!(want.0, "1\n1\n3\n");
}

#[test]
fn only_new_statements_run() {
    let mut s = Session::new(opts(), "main");
    let o1 = s.step(&src(&["console.log(&1);"]));
    assert!(o1.error.is_none(), "{:?}", o1.error);
    assert_eq!((o1.ran, o1.done, o1.output.as_str()), (1, 1, "1\n"));
    // 2 回目の入力は、1 文目を含む全体を渡すが、実行されるのは新しい 2 文目だけ。
    let o2 = s.step(&src(&["console.log(&1);", "console.log(&2);"]));
    assert!(o2.error.is_none(), "{:?}", o2.error);
    assert_eq!((o2.ran, o2.done, o2.output.as_str()), (1, 2, "2\n"));
    // 新しい文が無い入力は何も実行しない。
    let o3 = s.step(&src(&["console.log(&1);", "console.log(&2);"]));
    assert_eq!((o3.ran, o3.done, o3.output.as_str()), (0, 2, ""));
    let f = s.finish();
    assert_eq!(f.output, "");
}

#[test]
fn numbers_do_not_change_when_programs_are_appended() {
    let mut s = Session::new(opts(), "main");
    let o = s.step(&src(&["let a = make(1);", "console.log(&peek(&a));"]));
    assert!(o.error.is_none(), "{:?}", o.error);
    let before = s.program().expect("プログラムがある");
    let o = s.step(&src(&[
        "let a = make(1);",
        "console.log(&peek(&a));",
        "let b = make(2);",
        "console.log(&\"追加の文字列\");",
    ]));
    assert!(o.error.is_none(), "{:?}", o.error);
    let after = s.program().expect("プログラムがある");

    // 関数・型・文字列・停止の地点・大域は、前の番号がそのまま残り、後ろへ足されるだけ。ただし同じ関数は
    // 前の番号へ寄せて増やさず、前の入口の関数は新しい入口の場所に置き換わる（Issue #1133）。
    assert!(after.funcs.len() >= before.funcs.len());
    assert_eq!(after.entry, before.entry);
    for (i, f) in before.funcs.iter().enumerate() {
        if i == before.entry {
            continue;
        }
        assert_eq!(
            format!("{f:?}"),
            format!("{:?}", after.funcs[i]),
            "関数 #{i} {} の番号か中身が変わった",
            f.name
        );
    }
    assert_eq!(
        format!("{:?}", before.types),
        format!("{:?}", &after.types[..before.types.len()])
    );
    assert_eq!(before.strings, after.strings[..before.strings.len()]);
    assert!(after.strings.len() > before.strings.len());
    assert_eq!(
        before.stop_sites,
        after.stop_sites[..before.stop_sites.len()]
    );
    assert_eq!(before.globals, after.globals[..before.globals.len()]);
    // 最上位の `let` の局所の番号も、前の入口の関数と同じ。
    let (b, a) = (&before.funcs[before.entry], &after.funcs[after.entry]);
    for (i, l) in b.locals.iter().enumerate() {
        if l.name == "a" {
            assert_eq!(a.locals[i].name, "a");
        }
    }
    s.finish();
}

#[test]
fn values_are_kept_between_inputs_and_dropped_at_the_end_in_reverse_order() {
    let mut s = Session::new(opts(), "main");
    let o = s.step(&src(&["let a = make(1);", "let b = make(2);"]));
    assert_eq!((o.ran, o.drops.len()), (2, 0), "{:?}", o.error);
    // 持ち越した値は、あとの入力から参照できる（借用）。
    let o = s.step(&src(&[
        "let a = make(1);",
        "let b = make(2);",
        "console.log(&peek(&b));",
        "console.log(&peek(&a));",
    ]));
    assert!(o.error.is_none(), "{:?}", o.error);
    assert_eq!(o.output, "2\n1\n");
    assert!(o.drops.is_empty(), "文の終わりで let を破棄してはならない");
    let f = s.finish();
    assert_eq!(f.drops, ["Probe { id: 2 }", "Probe { id: 1 }"]);
}

#[test]
fn a_moved_value_is_gone_and_is_dropped_only_by_its_new_owner() {
    let mut s = Session::new(opts(), "main");
    let o = s.step(&src(&["let a = make(1);", "let n = take(a);"]));
    assert!(o.error.is_none(), "{:?}", o.error);
    // `take` の仮引数が破棄された記録は、移動した入力の中。
    assert_eq!(o.drops, ["Probe { id: 1 }"]);
    let f = s.finish();
    assert!(f.drops.is_empty(), "移動した値を終わりでもう一度破棄した");
}

#[test]
fn a_stopped_statement_keeps_the_frame_and_the_other_values() {
    let stmts_ok = ["let a = make(1);", "let b = make(2);", "let n = take(a);"];
    let stopping = "let bad = 1 / (n - 1);";
    let mut s = Session::new(opts(), "main");
    let mut all: Vec<&str> = stmts_ok.to_vec();
    all.push(stopping);
    let o = s.step(&src(&all));
    // 3 文目までは完了し、4 文目で停止する（`n` は 1 なので 0 で割る）。
    assert_eq!((o.ran, o.done), (3, 3));
    let err = format!("{:?}", o.error.expect("停止する"));
    assert!(err.contains("Stop"), "{err}");
    // 移動して破棄された `a` の記録だけで、停止の巻き戻しは `b`・`n` を破棄しない。
    assert_eq!(o.drops, ["Probe { id: 1 }"]);

    // 停止した文を外して続ける。`b` は残っていて、`a` は（移動済みで）空。
    let mut next: Vec<&str> = stmts_ok.to_vec();
    next.push("console.log(&peek(&b));");
    next.push("console.log(&n);");
    let o = s.step(&src(&next));
    assert!(o.error.is_none(), "{:?}", o.error);
    assert_eq!((o.ran, o.done), (2, 5));
    assert_eq!(o.output, "2\n1\n");
    let f = s.finish();
    assert_eq!(f.drops, ["Probe { id: 2 }"]);
}

#[test]
fn a_stop_in_the_middle_of_one_input_runs_only_the_statements_before_it() {
    let mut s = Session::new(opts(), "main");
    let o = s.step(&src(&[
        "let a = make(1);",
        "let z = take(a) - 1;",
        "let bad = 1 / z;",
        "console.log(&99);",
    ]));
    assert_eq!((o.ran, o.done), (2, 2));
    assert!(o.error.is_some());
    assert_eq!(o.output, "", "停止のあとの文は実行しない");
    s.finish();
}

#[test]
fn check_errors_leave_the_session_unchanged() {
    let mut s = Session::new(opts(), "main");
    let o = s.step(&src(&["let a = make(1);"]));
    assert!(o.error.is_none(), "{:?}", o.error);
    // 型の誤り（`a` を移動したあとの再利用）は検査で止まり、何も実行されず、セッションは変わらない。
    let o = s.step(&src(&[
        "let a = make(1);",
        "let n = take(a);",
        "let m = take(a);",
    ]));
    assert!(format!("{:?}", o.error).contains("Check"), "{:?}", o.error);
    assert_eq!((o.ran, o.done), (0, 1));
    let o = s.step(&src(&["let a = make(1);", "console.log(&peek(&a));"]));
    assert!(o.error.is_none(), "{:?}", o.error);
    assert_eq!(o.output, "1\n");
    let f = s.finish();
    assert_eq!(f.drops, ["Probe { id: 1 }"]);
}

#[test]
fn completed_statements_cannot_be_changed() {
    let mut s = Session::new(opts(), "main");
    let o = s.step(&src(&["let a = make(1);", "let b = make(2);"]));
    assert!(o.error.is_none(), "{:?}", o.error);
    // 名前が変わった。
    let o = s.step(&src(&[
        "let c = make(1);",
        "let b = make(2);",
        "let d = make(3);",
    ]));
    let msg = format!("{:?}", o.error);
    assert!(msg.contains("変わった"), "{msg}");
    assert_eq!((o.ran, o.done), (0, 2));
    // 文が減った。
    let o = s.step(&src(&["let a = make(1);"]));
    assert!(format!("{:?}", o.error).contains("減った"), "{:?}", o.error);
    assert_eq!(o.done, 2);
    s.finish();
}

#[test]
fn closures_and_functions_made_in_an_earlier_input_still_run() {
    let stmts = [
        "let k = 10;",
        "let add = move |x| x + k;",
        "console.log(&add(1));",
        "let m = make(5);",
        "console.log(&peek(&m));",
    ];
    let want = one_shot(&stmts);
    let got = resumed(&stmts, &[1, 2, 3, 4, 5]);
    assert_eq!(got, want);
    assert_eq!(want.0, "11\n5\n");
}

#[test]
fn effects_of_earlier_inputs_are_not_repeated_and_the_file_layer_is_kept() {
    // ファイル層（`fs_files` の差し替え）は入力をまたいで引き継がれる（1 つの評価器のように振る舞う）。
    let o = Options {
        fs_files: Some(Default::default()),
        capture_console: true,
        trace_drops: true,
        ..Options::default()
    };
    let head = |eff: &str, body: &str| {
        let mut s = String::from("module s\ntargets server\ntrust none\n\n");
        s.push_str(&format!(
            "pub fn main()\n  intent \"試験\"\n  requires none\n  ensures none\n  effects {eff}\n{{\n{body}}}\n"
        ));
        s
    };
    let write = "  let p = Path.new(&\"/t/a.txt\");\n  let w = fs.write(&p, &\"hello\");\n";
    let read = "  let r = fs.read(&p);\n  console.log(&r.unwrap_or(\"none\"));\n";
    let mut s = Session::new(o, "main");
    let a = s.step(&head("fs.write", write));
    assert!(a.error.is_none(), "{:?}", a.error);
    let b = s.step(&head(
        "fs.read, fs.write, console",
        &format!("{write}{read}"),
    ));
    assert!(b.error.is_none(), "{:?}", b.error);
    assert_eq!(b.ran, 2, "{:?}", b.error);
    // 1 回目の書き込みが 2 回目の読み込みから見える（ファイル層を引き継ぐ）。
    assert_eq!(b.output, "hello\n");
    s.finish();
}

#[test]
fn a_stack_exhaustion_stop_keeps_the_session_usable() {
    // スタックの枯渇（プロセス全体の停止）も、枠が巻き戻しで戻れば、通常の停止と同じく続けられる。
    let o = Options {
        stack_bytes: 16 * 1024 * 1024,
        capture_console: true,
        trace_drops: true,
        ..Options::default()
    };
    let mut s = Session::new(o, "main");
    let deep = format!(
        "{}fn deep(n: Int) -> Int\n  intent \"試験\"\n  requires none\n  ensures none\n  effects none\n{{\n  return deep(n + 1) + 1;\n}}\n\n",
        "module s\ntargets server\ntrust none\n\n"
    );
    let main = |stmts: &str| {
        format!(
            "{deep}pub fn main()\n  intent \"試験\"\n  requires none\n  ensures none\n  effects none\n{{\n{stmts}}}\n"
        )
    };
    let o = s.step(&main("  let a = 1;\n  let b = deep(0);\n"));
    assert_eq!(o.done, 1, "{:?}", o.error);
    assert!(
        format!("{:?}", o.error).contains("StackExhausted"),
        "{:?}",
        o.error
    );
    let o = s.step(&main("  let a = 1;\n  let c = a + 1;\n"));
    assert!(o.error.is_none(), "{:?}", o.error);
    assert_eq!((o.ran, o.done), (1, 2));
    s.finish();
}

#[test]
fn an_entry_with_a_contract_is_refused_not_silently_skipped() {
    let mut s = Session::new(opts(), "main");
    let body = "module s\ntargets server\ntrust none\n\npub fn main()\n  intent \"試験\"\n  requires 1 == 2\n  ensures none\n  effects console\n{\n  console.log(&1);\n}\n";
    let o = s.step(body);
    assert!(format!("{:?}", o.error).contains("契約"), "{:?}", o.error);
    assert_eq!((o.ran, o.done, o.output.as_str()), (0, 0, ""));
    s.finish();
}

#[test]
fn the_read_position_of_stdin_carries_over_between_inputs() {
    let o = Options {
        stdin_bytes: Some(b"a\nb\n".to_vec()),
        capture_console: true,
        ..Options::default()
    };
    let head = "module s\ntargets server\ntrust none\n\n";
    let main = |body: &str| {
        format!("{head}pub fn main()\n  intent \"試験\"\n  requires none\n  ensures none\n  effects console\n{{\n{body}}}\n")
    };
    let l1 = "  let x = console.read_line();\n  console.log(&x.unwrap_or(\"EOF\"));\n";
    let l2 = "  let y = console.read_line();\n  console.log(&y.unwrap_or(\"EOF\"));\n";
    let mut s = Session::new(o, "main");
    let a = s.step(&main(l1));
    assert!(a.error.is_none(), "{:?}", a.error);
    let b = s.step(&main(&format!("{l1}{l2}")));
    assert!(b.error.is_none(), "{:?}", b.error);
    // 一括の実行なら `a`、`b` の順。再開しても 2 回目の入力は続きの `b` を読む。
    assert_eq!((a.output.as_str(), b.output.as_str()), ("a\n", "b\n"));
    s.finish();
}

#[test]
fn an_early_exit_in_the_entry_is_refused_even_when_nested() {
    let mut s = Session::new(opts(), "main");
    // 入れ子の `return`（通常の実行なら以降を実行しない）。
    let o = s.step(&src(&["if true { return; }", "console.log(&1);"]));
    assert!(
        format!("{:?}", o.error).contains("早期の抜け"),
        "{:?}",
        o.error
    );
    assert_eq!((o.ran, o.done, o.output.as_str()), (0, 0, ""));
    // 最上位の `return` も同じ。
    let o = s.step(&src(&["return;", "console.log(&1);"]));
    assert!(o.error.is_some(), "{:?}", o.error);
    assert_eq!(o.ran, 0);
    // 早期の抜けのない入口は、そのあとも使える。
    let o = s.step(&src(&["console.log(&2);"]));
    assert!(o.error.is_none(), "{:?}", o.error);
    assert_eq!(o.output, "2\n");
    s.finish();
}

#[test]
fn the_entry_cannot_be_called_from_its_own_body() {
    let mut s = Session::new(opts(), "main");
    let o = s.step(&src(&["main();", "console.log(&1);"]));
    let msg = format!("{:?}", o.error);
    assert!(msg.contains("呼べない"), "{msg}");
    assert_eq!((o.ran, o.done, o.output.as_str()), (0, 0, ""));
    s.finish();
}

/// Codex 指摘（#1125）: 停止した文が移動した値は、停止した文を外した次の入力でも移動済みとして拒否する。
#[test]
fn a_value_moved_by_a_stopped_statement_stays_moved_in_later_inputs() {
    let ok = ["let a = make(1);", "let b = make(2);"];
    let stopping = "let bad = take(a) / (peek(&b) - 2);";
    let mut s = Session::new(opts(), "main");
    let mut first: Vec<&str> = ok.to_vec();
    first.push(stopping);
    let o = s.step(&src(&first));
    assert_eq!((o.ran, o.done), (2, 2));
    assert!(format!("{:?}", o.error.expect("停止する")).contains("Stop"));

    // 停止した文を外して `a` を使うと、実行前に拒否する（空の値を読んで `()` を出さない）。
    let mut bad: Vec<&str> = ok.to_vec();
    bad.push("console.log(&peek(&a));");
    let o = s.step(&src(&bad));
    let err = format!("{:?}", o.error.expect("拒否される"));
    assert!(err.contains("移動済み"), "{err}");
    assert_eq!((o.ran, o.done), (0, 2));
    assert_eq!(o.output, "");

    // 移動していない `b` は使える。拒否は状態を変えない。
    let mut good: Vec<&str> = ok.to_vec();
    good.push("console.log(&peek(&b));");
    let o = s.step(&src(&good));
    assert!(o.error.is_none(), "{:?}", o.error);
    assert_eq!((o.ran, o.done), (1, 3));
    assert_eq!(o.output, "2\n");
    assert_eq!(s.finish().drops, ["Probe { id: 2 }"]);
}

/// Codex 指摘（#1125）: 移動した変数への再代入（再初期化）は、入力を分けても通常の所有権規則どおり許す。
#[test]
fn a_moved_variable_can_be_reinitialized_in_a_later_input() {
    let mut s = Session::new(opts(), "main");
    let o = s.step(&src(&["let mut a = make(1);", "let n = take(a);"]));
    assert!(o.error.is_none(), "{:?}", o.error);
    let o = s.step(&src(&[
        "let mut a = make(1);",
        "let n = take(a);",
        "a = make(3);",
        "console.log(&peek(&a));",
    ]));
    assert!(o.error.is_none(), "{:?}", o.error);
    assert_eq!(o.output, "3\n");
    assert_eq!(s.finish().drops, ["Probe { id: 3 }"]);
}

/// 停止した文が移動した変数も、あとの入力で再代入してから使うなら許す（再代入の前の使用は拒否する）。
#[test]
fn a_variable_moved_by_a_stopped_statement_can_be_reinitialized() {
    let ok = ["let mut a = make(1);", "let b = make(2);"];
    let stopping = "let bad = take(a) / (peek(&b) - 2);";
    let mut s = Session::new(opts(), "main");
    let mut first: Vec<&str> = ok.to_vec();
    first.push(stopping);
    let o = s.step(&src(&first));
    assert_eq!((o.ran, o.done), (2, 2));
    let mut before: Vec<&str> = ok.to_vec();
    before.push("console.log(&peek(&a));");
    before.push("a = make(3);");
    let o = s.step(&src(&before));
    assert!(
        format!("{:?}", o.error.expect("拒否される")).contains("移動済み"),
        "再代入の前の使用は拒否する"
    );
    let mut after: Vec<&str> = ok.to_vec();
    after.push("a = make(3);");
    after.push("console.log(&peek(&a));");
    let o = s.step(&src(&after));
    assert!(o.error.is_none(), "{:?}", o.error);
    assert_eq!(o.output, "3\n");
    s.finish();
}

/// Codex 指摘（#1125）: 停止した文による欄の部分移動も、次の入力で移動済みとして拒否する。
#[test]
fn a_field_moved_by_a_stopped_statement_stays_moved_in_later_inputs() {
    let ok = ["let a = Outer { p: make(1) };", "let b = make(2);"];
    let mut s = Session::new(opts(), "main");
    let mut first: Vec<&str> = ok.to_vec();
    first.push("let bad = take(a.p) / (peek(&b) - 2);");
    let o = s.step(&src(&first));
    assert_eq!((o.ran, o.done), (2, 2));
    assert!(format!("{:?}", o.error.expect("停止する")).contains("Stop"));

    let mut bad: Vec<&str> = ok.to_vec();
    bad.push("console.log(&peek(&a.p));");
    let o = s.step(&src(&bad));
    let err = format!("{:?}", o.error.expect("拒否される"));
    assert!(err.contains("移動済み"), "{err}");
    assert_eq!((o.ran, o.done, o.output.as_str()), (0, 2, ""));
    s.finish();
}

/// Codex 指摘（#1125）: 分岐の中の代入は再初期化と見なさない（実行されないことがある）。
#[test]
fn an_assignment_in_a_branch_does_not_reinitialize_a_moved_variable() {
    let ok = ["let mut a = make(1);", "let b = make(2);"];
    let mut s = Session::new(opts(), "main");
    let mut first: Vec<&str> = ok.to_vec();
    first.push("let bad = take(a) / (peek(&b) - 2);");
    let o = s.step(&src(&first));
    assert_eq!((o.ran, o.done), (2, 2));

    let mut bad: Vec<&str> = ok.to_vec();
    bad.push("if false { a = make(3); }");
    bad.push("console.log(&peek(&a));");
    let o = s.step(&src(&bad));
    let err = format!("{:?}", o.error.expect("拒否される"));
    assert!(err.contains("移動済み"), "{err}");
    assert_eq!((o.ran, o.done), (0, 2));
    s.finish();
}

/// Codex 指摘（#1125）: 完了した文の内容も変えられない（名前・型が同じでも、中身が違えば拒否する）。
#[test]
fn the_content_of_a_completed_statement_cannot_be_changed() {
    let mut s = Session::new(opts(), "main");
    let o = s.step(&src(&["let a = make(1);", "take(a);"]));
    assert!(o.error.is_none(), "{:?}", o.error);
    // `take(a);` を `peek(&a);` に変えると、実行時の `a` は空のまま（移動済み）なのに、全体の検査は通ってしまう。
    let o = s.step(&src(&[
        "let a = make(1);",
        "peek(&a);",
        "console.log(&peek(&a));",
    ]));
    let msg = format!("{:?}", o.error.expect("拒否される"));
    assert!(msg.contains("変わった"), "{msg}");
    assert_eq!((o.ran, o.done, o.output.as_str()), (0, 2, ""));
    s.finish();
}

/// 行がずれる（前に空行が増える）だけなら、完了した文は同じとして続けられる。
#[test]
fn moving_the_lines_does_not_change_a_completed_statement() {
    let mut s = Session::new(opts(), "main");
    let o = s.step(&src(&["let a = make(1);"]));
    assert!(o.error.is_none(), "{:?}", o.error);
    let shifted = src(&["let a = make(1);", "console.log(&peek(&a));"]).replacen(
        "module s\n",
        "module s\n\n\n",
        1,
    );
    let o = s.step(&shifted);
    assert!(o.error.is_none(), "{:?}", o.error);
    assert_eq!((o.ran, o.done, o.output.as_str()), (1, 2, "1\n"));
    s.finish();
}

/// Codex 指摘（#1125）: 文字列リテラルの中身（位置に見える文字）の違いも、完了した文の変更として拒否する。
#[test]
fn a_change_inside_a_string_literal_of_a_completed_statement_is_rejected() {
    let mut s = Session::new(opts(), "main");
    let o = s.step(&src(&["let a = \"end_line: 1\";"]));
    assert!(o.error.is_none(), "{:?}", o.error);
    let o = s.step(&src(&["let a = \"end_line: 2\";", "console.log(&a);"]));
    let msg = format!("{:?}", o.error.expect("拒否される"));
    assert!(msg.contains("変わった"), "{msg}");
    assert_eq!((o.ran, o.done, o.output.as_str()), (0, 1, ""));
    s.finish();
}

/// Codex 指摘（#1125）: `if` や `match` の中の位置も、行がずれるだけなら変更と見なさない。
#[test]
fn moving_the_lines_does_not_change_a_completed_if_or_match() {
    let stmts = [
        "if true { console.log(&1); }",
        "match 1 { 1 => { console.log(&2); } _ => { console.log(&3); } }",
    ];
    let mut s = Session::new(opts(), "main");
    let o = s.step(&src(&stmts));
    assert!(o.error.is_none(), "{:?}", o.error);
    let more = [stmts[0], stmts[1], "console.log(&4);"];
    let shifted = src(&more).replacen("module s\n", "module s\n\n\n", 1);
    let o = s.step(&shifted);
    assert!(o.error.is_none(), "{:?}", o.error);
    assert_eq!((o.ran, o.done, o.output.as_str()), (1, 3, "4\n"));
    s.finish();
}

/// 入口の本体を 1 行（`{ let a = ..; }`）で書いても、文が増えて続けられる（同じ文は同じ文字列になる）。
#[test]
fn a_one_line_body_can_be_extended_with_more_statements() {
    let one_line = |stmts: &[&str]| {
        let s = src(stmts);
        let head = &s[..s.rfind("\n{\n").expect("本体の開き") + 1];
        format!("{head}{{ {} }}\n", stmts.join(" "))
    };
    let mut s = Session::new(opts(), "main");
    let o = s.step(&one_line(&["let a = make(1);"]));
    assert!(o.error.is_none(), "{:?}", o.error);
    let o = s.step(&one_line(&["let a = make(1);", "console.log(&peek(&a));"]));
    assert!(o.error.is_none(), "{:?}", o.error);
    assert_eq!((o.ran, o.done, o.output.as_str()), (1, 2, "1\n"));
    s.finish();
}
