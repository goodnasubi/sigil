//! Issue #1120（P3-2b）。定義の入力の完結判定: 正しい `fn` の行ごとの接頭辞は未完結（継続行を読む）で、
//! 続きを読んでも直らない誤り（予約名の定義・空の `intent`）は直ちに誤りとして返し、次の入力を巻き込まない。

use sigil::parser::{parse_repl_input, ReplParse};
use std::io::Write;
use std::process::{Command, Stdio};

#[test]
fn every_line_prefix_of_a_valid_fn_is_incomplete() {
    let progs = [
        "fn f(x: Int, y: Int) -> Int\n  intent \"x\"\n  requires x > 0 && y > 0\n  ensures result > 0\n  effects none\n{\n  let mut y = x;\n  if y > 1 {\n    y = y + 1;\n  } else {\n    y = 2;\n  }\n  while y < 10 {\n    y = y + 1;\n  }\n  match y {\n    1 => { return 1; }\n    _ => { return y; }\n  }\n}\n",
        "fn g(s: String) -> Option<Int>\n  intent \"x\"\n  requires none\n  ensures none\n  effects console, clock\n{\n  console.log(&s);\n  return None;\n}\n",
    ];
    let mut bad = 0;
    for full in progs {
        let lines: Vec<&str> = full.lines().collect();
        for n in 1..lines.len() {
            let src = lines[..n].join("\n") + "\n";
            match parse_repl_input(&src) {
                ReplParse::Incomplete => {}
                ReplParse::Error(e) => {
                    eprintln!("BAD prefix {n}: {:?} {}", e.kind, e.message);
                    bad += 1;
                }
                _ => {
                    eprintln!("BAD prefix {n} complete");
                    bad += 1;
                }
            }
        }
        assert!(matches!(parse_repl_input(full), ReplParse::Fn(_)));
    }
    assert_eq!(bad, 0);
}

fn repl(input: &str) -> (Option<i32>, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_sigil"))
        .arg("repl")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let o = child.wait_with_output().unwrap();
    (
        o.status.code(),
        String::from_utf8_lossy(&o.stdout).into_owned(),
        String::from_utf8_lossy(&o.stderr).into_owned(),
    )
}

#[test]
fn unrecoverable_definition_errors_do_not_swallow_the_next_input() {
    for bad in ["fn check\n", "fn f() -> Int\n  intent \"\"\n"] {
        match parse_repl_input(bad) {
            ReplParse::Error(_) => {}
            other => panic!("{bad:?}: {other:?}"),
        }
        // 次の正常な入力は、同じバッファに連結されず評価される。
        let (code, out, err) = repl(&format!("{bad}1 + 1\n"));
        assert_eq!(out, "2\n", "{bad:?}: {err}");
        assert_eq!(code, Some(1), "{bad:?}");
        assert!(err.contains("構文エラー"), "{err}");
    }
}

#[test]
fn pub_alone_on_a_line_waits_for_the_fn() {
    assert!(matches!(parse_repl_input("pub\n"), ReplParse::Incomplete));
    // `pub` の次が `fn` 以外なら、読んだ時点で誤り。
    assert!(matches!(
        parse_repl_input("pub struct\n"),
        ReplParse::Error(_)
    ));
    // `pub` と `fn` の間で改行した定義が 1 つの定義として受け付けられ、後続の式が評価される。
    let input = "pub\nfn f(x: Int) -> Int\n  intent \"x\"\n  requires none\n  ensures none\n  effects none\n{\n  return x + 1;\n}\nf(1)\n";
    let (code, out, err) = repl(input);
    assert_eq!((code, out.as_str()), (Some(0), "2\n"), "{err}");
}
