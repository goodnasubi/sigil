//! Issue #889 配下の先行 PR（SIR の契約変更。ADR 0040 決定 1・3）の試験。
//!
//! 契約変更の内容: `ir::Ty::Ui(UiKind, ..)`・`ir::Builtin::Ui*`（`ui.*` の 23 操作）・`UiMount` の暗黙破棄が `dom` を伴う
//! 印と、検査器での `dom` の伝播。段 3 より前はどの実行系も `std.ui` を実行できないので、評価器・ネイティブ・JS 出力は
//! 未対応として拒否し、検証（`verify`）は形として正しい SIR を受け入れる。

use sigil::codegen::{self, CgError};
use sigil::exec::StopKind;
use sigil::ir::*;
use std::process::Command;

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");

/// `ui.text("a")` を呼んで `UiNode<Int>` を返す関数だけの SIR。
fn ui_program() -> Program {
    let node = Ty::Ui(UiKind::Node, vec![Ty::Int]);
    Program {
        funcs: vec![Func {
            module: String::new(),
            name: "f".into(),
            params: vec![],
            ret: node.clone(),
            locals: vec![Local {
                name: "_ret".into(),
                ty: node,
            }],
            blocks: vec![
                Block {
                    stmts: vec![],
                    term: Term::Call {
                        func: Callee::Builtin(Builtin::UiText),
                        args: vec![Operand::Const(Const::Str(0))],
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
        strings: vec!["a".into()],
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
fn ui_ops_table_matches_the_standard_operations() {
    // `Builtin::ui_op` の名前は `std.ui` の標準操作（`ui.<名前>`）と 1 対 1 で、`dom` を持つのは `mount`・`unmount` だけ。
    let names: Vec<&str> = UI_OPS.iter().map(|(n, _)| *n).collect();
    let std_names: Vec<String> = sigil::stdlib::UI_FNS
        .iter()
        .map(|(sig, _)| sig.split(['(', '<']).next().unwrap().to_string())
        .collect();
    assert_eq!(names, std_names);
    for (n, b) in UI_OPS {
        assert!(b.is_ui(), "{n}");
        assert_eq!(Builtin::ui_op(n), Some(*b));
        assert_eq!(b.is_dom(), matches!(*n, "mount" | "unmount"), "{n}");
    }
    assert_eq!(Builtin::ui_op("nope"), None);
    assert!(!Builtin::ListNew.is_ui());
    // 効果は標準操作の表と一致する（`dom` は 2 つだけ）。
    for ((sig, eff), (n, b)) in sigil::stdlib::UI_FNS.iter().zip(UI_OPS) {
        assert_eq!(*eff == "dom", b.is_dom(), "{sig} / {n}");
    }
}

#[test]
fn verify_accepts_well_formed_ui_sir() {
    let p = ui_program();
    assert_eq!(sigil::verify::verify(&p), Ok(()));
    assert!(p.ui_use().unwrap().contains("関数 f"));
}

#[test]
fn programs_without_ui_report_no_use() {
    let mut p = ui_program();
    p.funcs[0].ret = Ty::Int;
    p.funcs[0].locals[0].ty = Ty::Int;
    p.funcs[0].blocks[0].term = Term::Return;
    assert_eq!(p.ui_use(), None);
}

#[test]
fn ui_types_in_declarations_are_detected() {
    let mut p = ui_program();
    p.funcs[0].blocks[0].term = Term::Return;
    p.funcs[0].ret = Ty::Unit;
    p.funcs[0].locals[0].ty = Ty::Unit;
    p.types.push(TypeDef {
        module: String::new(),
        opaque: false,
        name: "Holder".into(),
        kind: TypeKind::Struct {
            fields: vec![(
                "m".into(),
                Ty::List(Box::new(Ty::Ui(UiKind::Mount, vec![]))),
            )],
        },
        secret: false,
    });
    assert!(p.ui_use().unwrap().contains("Holder"));
}

#[test]
fn native_and_js_reject_ui_sir_without_artifacts() {
    let p = ui_program();
    match codegen::compile(&p, &codegen::Opts::default()) {
        Err(CgError::Unsupported(m)) => assert!(m.contains("std.ui"), "{m}"),
        other => panic!(
            "ネイティブ出力が拒否されていない: {:?}",
            other.map(|v| v.len())
        ),
    }
    match codegen::js::generate(&p) {
        Err(e) => assert!(format!("{e:?}").contains("std.ui"), "{e:?}"),
        Ok(_) => panic!("JS 出力が拒否されていない"),
    }
}

fn check_src(body: &str) -> (i32, String) {
    let dir =
        std::env::temp_dir().join(format!("sigil_ui889_{}_{}", std::process::id(), body.len()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("app")).unwrap();
    std::fs::write(
        dir.join("app/main.sigil"),
        format!("module app.main\n  targets browser\n  trust none\n\n{body}"),
    )
    .unwrap();
    let o = Command::new(SIGIL)
        .current_dir(&dir)
        .args(["check", "--root", ".", "app/main.sigil"])
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    (
        o.status.code().unwrap_or(-1),
        format!(
            "{}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        ),
    )
}

fn func(sig: &str, effects: &str, body: &str) -> String {
    format!(
        "fn {sig}\n  intent \"x\"\n  requires none\n  ensures none\n  effects {effects}\n{{\n{body}\n}}\n\n"
    )
}

#[test]
fn implicit_drop_of_unmount_requires_dom() {
    // 暗黙の破棄（引数のまま関数が終わる）は DOM を切り離すので `dom` が要る。
    let (c, m) = check_src(&func("drop_it(m: UiMount) -> Unit", "none", ""));
    assert_eq!(c, 1, "{m}");
    assert!(m.contains("dom"), "{m}");
    // `dom` を宣言すれば通る（完全一致）。
    let (c, m) = check_src(&func("drop_it(m: UiMount) -> Unit", "dom", ""));
    assert_eq!(c, 0, "{m}");
    // 移動して返すなら破棄は起きず、`dom` を宣言すると余分になる。
    let (c, m) = check_src(&func("keep(m: UiMount) -> UiMount", "none", "  return m;"));
    assert_eq!(c, 0, "{m}");
    let (c, m) = check_src(&func("keep(m: UiMount) -> UiMount", "dom", "  return m;"));
    assert_eq!(c, 1, "{m}");
    // `unmount` に渡して移動した場合は `unmount` 自身の `dom` だけ。
    let (c, m) = check_src(&func("stop(m: UiMount) -> Unit", "dom", "  ui.unmount(m);"));
    assert_eq!(c, 0, "{m}");
}

#[test]
fn implicit_drop_of_local_and_early_return_require_dom() {
    // 局所に束縛した `UiMount` を持ったままスコープを出る。`Result` に包んでも同じ。
    let src = func(
        "scoped(r: UiRoot) -> Unit",
        "dom",
        "  let res = ui.mount(r, 0, UiProgram { view: v, update: u });",
    );
    let helpers = format!(
        "{}{}",
        func(
            "v(m: &Int) -> UiNode<Int>",
            "none",
            "  return ui.text(\"a\");"
        ),
        func("u(m: &mut Int, e: Int) -> Unit", "none", "")
    );
    let (c, m) = check_src(&format!("{helpers}{src}"));
    assert_eq!(c, 0, "{m}");
    // 条件つきの早期 return でも、未移動の `UiMount` は暗黙に破棄される。
    let early = func(
        "early(m: UiMount, c: Bool) -> Unit",
        "none",
        "  if c {\n    return;\n  }\n  ui.unmount(m);",
    );
    let (c, m) = check_src(&early);
    assert_eq!(c, 1, "{m}");
    assert!(m.contains("dom"), "{m}");
}

#[test]
fn programs_with_ui_still_fail_in_every_runtime_with_a_location() {
    // 段 3 より前: lowering の入口の拒否が維持される（`sigil check` は通る）。
    let dir = std::env::temp_dir().join(format!("sigil_ui889_run_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("app")).unwrap();
    std::fs::write(
        dir.join("app/main.sigil"),
        format!(
            "module app.main\n  targets browser\n  trust none\n\n{}",
            func(
                "probe() -> Int",
                "none",
                "  let n: UiNode<Int> = ui.text(\"a\");\n  return 1;"
            )
        ),
    )
    .unwrap();
    let run = |args: &[&str]| {
        Command::new(SIGIL)
            .current_dir(&dir)
            .args(args)
            .output()
            .unwrap()
    };
    assert_eq!(
        run(&["check", "--root", ".", "app/main.sigil"])
            .status
            .code(),
        Some(0)
    );
    for args in [
        vec!["run", "--root", ".", "app/main.sigil", "probe"],
        vec![
            "build",
            "--root",
            ".",
            "app/main.sigil",
            "probe",
            "-o",
            "o.bin",
        ],
        vec![
            "build",
            "--emit",
            "js",
            "--root",
            ".",
            "app/main.sigil",
            "probe",
            "-o",
            "o.mjs",
        ],
    ] {
        let o = run(&args);
        let msg = String::from_utf8_lossy(&o.stderr).into_owned();
        assert_eq!(o.status.code(), Some(1), "{args:?}: {msg}");
        assert!(
            msg.contains("std.ui") && msg.contains("行目"),
            "{args:?}: {msg}"
        );
    }
    assert!(!dir.join("o.bin").exists() && !dir.join("o.mjs").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

// ---- 別系統レビュー（PR #890）の指摘への対応 ----

#[test]
fn generic_functions_cannot_take_mount_owning_types() {
    // 総称の中での破棄は `dom` を隠すので、`UiMount` を持つ型は型引数に渡せない。
    let sink = func("sink<T>(x: T) -> Unit", "none", "");
    let call = func("f(m: UiMount) -> Unit", "none", "  sink(m);");
    let (c, m) = check_src(&format!("{sink}{call}"));
    assert_eq!(c, 1, "{m}");
    assert!(m.contains("UiMount"), "{m}");
    // 入れ物に包んでも同じ。
    let call = func("f(m: UiMount) -> Unit", "none", "  sink(Some(m));");
    let (c, m) = check_src(&format!("{sink}{call}"));
    assert_eq!(c, 1, "{m}");
    // `UiMount` を持たない型はこれまでどおり渡せる。
    let call = func("f(n: Int) -> Unit", "none", "  sink(n);");
    let (c, m) = check_src(&format!("{sink}{call}"));
    assert_eq!(c, 0, "{m}");
}

#[test]
fn closure_params_and_captures_of_mount_are_counted() {
    let st = "struct Sink {\n  f: fn(UiMount) -> Unit effects none\n}\n\n";
    // クロージャの引数の `UiMount` を落とすと `dom`（`effects none` の枠に入らない）。
    let mk = func("mk() -> Sink", "none", "  return Sink { f: move |m| { } };");
    let (c, m) = check_src(&format!("{st}{mk}"));
    assert_eq!(c, 1, "{m}");
    // `UiMount` を値でとらえるクロージャは作れない。
    let cap = func(
        "cap(m: UiMount) -> Unit",
        "none",
        "  let g = move || { let k = 1; };\n  g();",
    );
    let (c, m) = check_src(&cap);
    assert_eq!(c, 1, "{m}"); // `m` を使わないなら捕捉は起きず、`dom`（引数の破棄）で落ちる
    let cap = func(
        "cap(m: UiMount) -> Unit",
        "dom",
        "  let g = move || { ui.unmount(m); };\n  g();",
    );
    let (c, m) = check_src(&cap);
    assert_eq!(c, 1, "{m}");
}

#[test]
fn closure_return_does_not_count_outer_mount() {
    // クロージャの中の `return` は、とらえていない外側の `UiMount` を数えない。
    let f = func(
        "f(m: UiMount) -> UiMount",
        "none",
        "  let g = move |x| { return x; };\n  let y = g(1);\n  return m;",
    );
    let (c, m) = check_src(&f);
    assert_eq!(c, 0, "{m}");
}

#[test]
fn overwriting_assignment_drops_the_old_mount() {
    let f = func(
        "f(m: UiMount) -> Option<UiMount>",
        "none",
        "  let mut x = Some(m);\n  x = None;\n  return x;",
    );
    let (c, m) = check_src(&f);
    assert_eq!(c, 1, "{m}");
    assert!(m.contains("dom"), "{m}");
    let f = func(
        "f(m: UiMount) -> Option<UiMount>",
        "dom",
        "  let mut x = Some(m);\n  x = None;\n  return x;",
    );
    let (c, m) = check_src(&f);
    assert_eq!(c, 0, "{m}");
}

#[test]
fn refinement_alias_over_mount_requires_dom() {
    let ty = "type Held = Option<UiMount> where true;\n\n";
    let f = func("f(m: Held) -> Unit", "none", "");
    let (c, m) = check_src(&format!("{ty}{f}"));
    assert_eq!(c, 1, "{m}");
    assert!(m.contains("dom"), "{m}");
}

#[test]
fn verify_fixes_the_shape_of_ui_types_and_scans_globals() {
    let mut p = ui_program();
    p.funcs[0].locals[0].ty = Ty::Ui(UiKind::Mount, vec![Ty::Int]);
    let e = sigil::verify::verify(&p).unwrap_err().join("\n");
    assert!(e.contains("型引数"), "{e}");
    let mut p = ui_program();
    p.funcs[0].ret = Ty::Ui(UiKind::Node, vec![]);
    assert!(sigil::verify::verify(&p).is_err());
    assert!(sigil::verify::verify(&ui_program()).is_ok());
    // 大域の型も `ui_use` の走査対象。
    let mut p = ui_program();
    p.funcs[0].blocks[0].term = Term::Return;
    p.funcs[0].ret = Ty::Unit;
    p.funcs[0].locals[0].ty = Ty::Unit;
    p.globals.push(Global {
        name: "g".into(),
        ty: Ty::Ui(UiKind::Root, vec![]),
        mutable: false,
        init: GlobalInit::Int(0),
    });
    assert!(p.ui_use().unwrap().contains("大域"));
}

#[test]
fn generic_methods_cannot_take_mount_owning_types() {
    // 利用者定義の総称型のメソッド（`impl` の型引数）。
    let holder = "struct Holder<T> {\n  v: T\n}\n\nimpl<T> Holder<T> {\n  fn drop_it(self: Holder<T>) -> Unit\n    intent \"x\"\n    requires none\n    ensures none\n    effects none\n  {\n  }\n}\n\n";
    let f = func(
        "f(m: UiMount) -> Unit",
        "none",
        "  let h = Holder { v: m };\n  h.drop_it();",
    );
    let (c, m) = check_src(&format!("{holder}{f}"));
    assert_eq!(c, 1, "{m}");
    assert!(m.contains("UiMount"), "{m}");
    // `UiMount` を持たない型なら通る。
    let f = func(
        "f(n: Int) -> Unit",
        "none",
        "  let h = Holder { v: n };\n  h.drop_it();",
    );
    let (c, m) = check_src(&format!("{holder}{f}"));
    assert_eq!(c, 0, "{m}");
    // メソッド自身の型引数。
    let sink = "struct Unit1 {\n  n: Int\n}\n\nimpl Unit1 {\n  fn sink<T>(self: Unit1, x: T) -> Unit\n    intent \"x\"\n    requires none\n    ensures none\n    effects none\n  {\n  }\n}\n\n";
    let f = func(
        "f(m: UiMount) -> Unit",
        "none",
        "  let u = Unit1 { n: 1 };\n  u.sink(m);",
    );
    let (c, m) = check_src(&format!("{sink}{f}"));
    assert_eq!(c, 1, "{m}");
    assert!(m.contains("UiMount"), "{m}");
    // 標準の入れ物のメソッドは例外（ADR 補足の限界）。
    let f = func(
        "f(m: UiMount) -> Option<UiMount>",
        "none",
        "  let o = Some(m);\n  return o;",
    );
    let (c, m) = check_src(&f);
    assert_eq!(c, 0, "{m}");
}
