//! Issue #901 の先行 PR（SIR の契約変更。ADR 0041 決定 5）の試験。
//!
//! 契約変更の内容: `ir::Builtin::ClientFetch`・`ClientFetchAuth`・`ClientMount`（`CLIENT_OPS`）と `Program::client_use`。
//! 実装 PR（段 2）より前はどの実行系も `std.web.client` を実行できないので、評価器・ネイティブ・JS 出力は未対応として
//! 拒否し、検証（`verify`）は形として正しい SIR を受け入れる。

use sigil::codegen::{self, CgError};
use sigil::exec::StopKind;
use sigil::ir::*;

/// `client.fetch` 相当の呼び出し（引数なしの形だけ）を 1 つ持つ関数だけの SIR。
fn client_program() -> Program {
    Program {
        funcs: vec![Func {
            module: String::new(),
            name: "f".into(),
            params: vec![],
            ret: Ty::Unit,
            locals: vec![Local {
                name: "_ret".into(),
                ty: Ty::Unit,
            }],
            blocks: vec![
                Block {
                    stmts: vec![],
                    term: Term::Call {
                        func: Callee::Builtin(Builtin::ClientFetch),
                        args: vec![],
                        dest: Place::local(0),
                        next: 1,
                        cleanup: 2,
                        stop: 0,
                    },
                },
                Block {
                    stmts: vec![],
                    term: Term::Return,
                },
                Block {
                    stmts: vec![],
                    term: Term::Resume,
                },
            ],
        }],
        types: vec![],
        strings: vec![],
        stop_sites: vec![StopSite {
            kind: StopKind::StackExhausted,
            func: "f".into(),
            line: 1,
            during: None,
            detail: String::new(),
        }],
        globals: vec![],
        entry: 0,
        core_only: true,
        exit_line: 1,
    }
}

#[test]
fn client_ops_table_names_the_three_executing_operations() {
    let names: Vec<&str> = CLIENT_OPS.iter().map(|(n, _)| *n).collect();
    assert_eq!(names, ["fetch", "fetch_auth", "mount"]);
    for (n, b) in CLIENT_OPS {
        assert!(b.is_client(), "{n}");
        assert_eq!(Builtin::client_op(n), Some(*b));
        assert!(!b.is_ui(), "{n}");
        assert_eq!(b.is_net_client(), *n != "mount", "{n}");
        // `dom` を持つのは `mount` だけ（`ui.mount` と同じく DOM を変える）。
        assert_eq!(b.is_dom(), *n == "mount", "{n}");
    }
    assert_eq!(Builtin::client_op("endpoint"), None);
    assert!(!Builtin::ListNew.is_client());
    assert!(!Builtin::ListNew.is_net_client());
}

#[test]
fn verify_accepts_well_formed_client_sir() {
    let p = client_program();
    assert_eq!(sigil::verify::verify(&p), Ok(()));
    assert!(p.client_use().unwrap().contains("関数 f"));
}

#[test]
fn programs_without_client_report_no_use() {
    let mut p = client_program();
    p.funcs[0].blocks[0].term = Term::Return;
    assert_eq!(p.client_use(), None);
}

#[test]
fn native_and_js_reject_client_sir_without_artifacts() {
    let p = client_program();
    match codegen::compile(&p, &codegen::Opts::default()) {
        Err(CgError::Unsupported(m)) => assert!(m.contains("std.web.client"), "{m}"),
        other => panic!(
            "ネイティブ出力が拒否されていない: {:?}",
            other.map(|v| v.len())
        ),
    }
    match codegen::js::generate(&p) {
        Err(e) => assert!(format!("{e:?}").contains("std.web.client"), "{e:?}"),
        Ok(_) => panic!("JS 出力が拒否されていない"),
    }
}
