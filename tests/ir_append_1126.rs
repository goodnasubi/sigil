//! Issue #1124（PR #1126、契約変更）。`Program::append` は、同じ型と大域を前の番号へ寄せ、追記後も SIR 検証を通る。

use sigil::ir::*;
use sigil::verify::verify;

/// 構造体 `P { x: Int }` と、その型の大域 `G` を持ち、`G` を読んで局所へ写すだけの入口 `main`。
fn program() -> Program {
    let ty = Ty::Adt(0);
    let func = Func {
        module: String::new(),
        name: "main".into(),
        params: vec![],
        ret: Ty::Unit,
        locals: vec![
            Local {
                name: "_ret".into(),
                ty: Ty::Unit,
            },
            Local {
                name: "g".into(),
                ty: Ty::Ref(Box::new(ty.clone())),
            },
            Local {
                name: "v".into(),
                ty: ty.clone(),
            },
        ],
        blocks: vec![Block {
            stmts: vec![
                Stmt::Assign(Place::local(0), Rvalue::Use(Operand::Const(Const::Unit))),
                Stmt::Assign(Place::local(1), Rvalue::GlobalRef(0)),
                Stmt::Assign(
                    Place::local(2),
                    Rvalue::Use(Operand::Copy(Place::local(1).deref())),
                ),
                Stmt::Drop(Place::local(2)),
            ],
            term: Term::Return,
        }],
    };
    Program {
        funcs: vec![func],
        types: vec![TypeDef {
            module: String::new(),
            opaque: false,
            name: "P".into(),
            kind: TypeKind::Struct {
                fields: vec![("x".into(), Ty::Int)],
            },
            secret: false,
        }],
        strings: vec![],
        stop_sites: vec![],
        globals: vec![Global {
            name: "G".into(),
            ty,
            mutable: false,
            init: GlobalInit::Struct(vec![GlobalInit::Int(0)]),
        }],
        entry: 0,
        core_only: true,
        exit_line: 1,
    }
}

#[test]
fn the_sample_program_is_valid() {
    verify(&program()).unwrap_or_else(|e| panic!("{e:?}"));
}

#[test]
fn appending_the_same_program_keeps_types_and_globals_consistent() {
    let mut p = program();
    let before = p.clone();
    // 関数は別の名前にして追記する（同じ関数は前の番号へ寄せるので、追記の動きを見るには違う関数にする）。
    let mut other = program();
    other.funcs[0].name = "other".into();
    let ap = p.append(other);
    // 同じ型・同じ大域は前の番号へ寄せる（新しい番号を作らない）。
    assert_eq!(p.types.len(), 1);
    assert_eq!(p.globals.len(), 1);
    assert_eq!(ap.globals, vec![0]);
    // 関数だけが追記され、前の関数は変わらない。入口は追記した側の関数。
    assert_eq!(p.funcs.len(), 2);
    assert_eq!(ap.entry, 1);
    assert_eq!(
        format!("{:?}", p.funcs[0]),
        format!("{:?}", before.funcs[0])
    );
    // 追記した関数の局所の型は前の型の番号を指し、大域の型と一致する（検証が通る）。
    assert_eq!(p.funcs[1].locals[2].ty, Ty::Adt(0));
    verify(&p).unwrap_or_else(|e| panic!("{e:?}"));
}

#[test]
fn a_different_type_with_the_same_name_gets_a_new_number() {
    let mut p = program();
    let mut other = program();
    // 欄の形が違う `P` は別の型（新しい番号）。大域も型が違うので別の大域になる。
    other.types[0].kind = TypeKind::Struct {
        fields: vec![("x".into(), Ty::Bool)],
    };
    other.globals[0].init = GlobalInit::Struct(vec![GlobalInit::Bool(false)]);
    let ap = p.append(other);
    assert_eq!(p.types.len(), 2);
    assert_eq!(p.globals.len(), 2);
    assert_eq!(ap.globals, vec![1]);
    assert_eq!(p.funcs[1].locals[2].ty, Ty::Adt(1));
    verify(&p).unwrap_or_else(|e| panic!("{e:?}"));
}

/// Codex 指摘（#1126）: 欄名だけが違う同名の型は別の型で、大域は（名前・初期値が同じでも）再利用しない。
#[test]
fn a_global_of_a_renamed_field_type_is_not_reused() {
    let mut p = program();
    let mut other = program();
    other.types[0].kind = TypeKind::Struct {
        fields: vec![("y".into(), Ty::Int)],
    };
    let ap = p.append(other);
    assert_eq!(p.types.len(), 2);
    assert_eq!(p.globals.len(), 2);
    assert_eq!(ap.globals, vec![1]);
    assert_eq!(p.globals[1].ty, Ty::Adt(1));
    assert_eq!(p.funcs[1].locals[2].ty, Ty::Adt(1));
    verify(&p).unwrap_or_else(|e| panic!("{e:?}"));
}

/// Codex 指摘（#1126）: 欄が参照する型が違えば、外側の型（`Wrap { p: P }`）も同じ型とは見なさない。
#[test]
fn an_outer_type_over_a_different_inner_type_is_not_shared() {
    let defs = |p_field: Ty| {
        vec![
            TypeDef {
                module: String::new(),
                opaque: false,
                name: "P".into(),
                kind: TypeKind::Struct {
                    fields: vec![("x".into(), p_field)],
                },
                secret: false,
            },
            TypeDef {
                module: String::new(),
                opaque: false,
                name: "Wrap".into(),
                kind: TypeKind::Struct {
                    fields: vec![("p".into(), Ty::Adt(0))],
                },
                secret: false,
            },
        ]
    };
    let mut p = program();
    p.types = defs(Ty::Int);
    let mut other = program();
    other.types = defs(Ty::Bool);
    other.globals[0].init = GlobalInit::Struct(vec![GlobalInit::Bool(false)]);
    let mut same = program();
    same.types = defs(Ty::Int);
    // 内側が違う: `P` も `Wrap` も新しい番号になり、新しい `Wrap` は新しい `P`（番号 2）を指す。
    let mut q = p.clone();
    q.append(other);
    assert_eq!(q.types.len(), 4);
    assert_eq!(q.types[3].name, "Wrap");
    match &q.types[3].kind {
        TypeKind::Struct { fields } => assert_eq!(fields[0].1, Ty::Adt(2)),
        k => panic!("{k:?}"),
    }
    // 内側も同じ: どちらも前の番号へ寄せる。
    let mut r = p.clone();
    r.append(same);
    assert_eq!(r.types.len(), 2);
}

/// `P { x: <inner> }`・`Wrap { p: P }` と、`Wrap` の大域 `G` を持つプログラム（入口は大域を読んで局所へ写す）。
fn wrap_program(inner: Ty, init: GlobalInit) -> Program {
    let mut p = program();
    p.types = vec![
        TypeDef {
            module: String::new(),
            opaque: false,
            name: "P".into(),
            kind: TypeKind::Struct {
                fields: vec![("x".into(), inner)],
            },
            secret: false,
        },
        TypeDef {
            module: String::new(),
            opaque: false,
            name: "Wrap".into(),
            kind: TypeKind::Struct {
                fields: vec![("p".into(), Ty::Adt(0))],
            },
            secret: false,
        },
    ];
    p.globals[0].ty = Ty::Adt(1);
    p.globals[0].init = GlobalInit::Struct(vec![init]);
    p.funcs[0].locals[1].ty = Ty::Ref(Box::new(Ty::Adt(1)));
    p.funcs[0].locals[2].ty = Ty::Adt(1);
    p
}

/// Codex 指摘（#1126）: 同名で形の違う型が旧側に複数あるとき、最初の候補が合わなくても後ろの候補を探す。
/// 同じ内容の再追記は、型も大域も前の番号へ寄る（大域の状態を引き継げる）。
#[test]
fn a_later_matching_candidate_is_found_when_the_first_does_not_match() {
    let int = || wrap_program(Ty::Int, GlobalInit::Struct(vec![GlobalInit::Int(0)]));
    let boolean = || wrap_program(Ty::Bool, GlobalInit::Struct(vec![GlobalInit::Bool(false)]));
    let mut p = int();
    let first = p.append(boolean());
    assert_eq!(p.types.len(), 4);
    assert_eq!(first.globals, vec![1]);
    verify(&p).unwrap_or_else(|e| panic!("{e:?}"));
    // 同じ Bool 版をもう一度追記しても、型・大域は増えず、同じ番号へ寄る。
    let again = p.append(boolean());
    assert_eq!(p.types.len(), 4);
    assert_eq!(p.globals.len(), 2);
    assert_eq!(again.globals, first.globals);
    verify(&p).unwrap_or_else(|e| panic!("{e:?}"));
}

/// Codex 指摘（#1126）: 依存先の候補が確定する前に、外側の候補を棄却しない（三層: `P`・`Wrap`・`Outer`）。
/// 前の側は `P`・`Wrap` と大域 `G: Wrap`。追記する側は Bool 版の `P`・`Wrap` と `Outer`、大域 `H: Outer`。
#[test]
fn outer_candidates_survive_while_inner_candidates_are_settled() {
    let appended = || {
        let mut p = wrap_program(Ty::Bool, GlobalInit::Struct(vec![GlobalInit::Bool(false)]));
        p.types.push(TypeDef {
            module: String::new(),
            opaque: false,
            name: "Outer".into(),
            kind: TypeKind::Struct {
                fields: vec![("w".into(), Ty::Adt(1))],
            },
            secret: false,
        });
        p.globals[0].name = "H".into();
        p.globals[0].ty = Ty::Adt(2);
        p.globals[0].init = GlobalInit::Struct(vec![p.globals[0].init.clone()]);
        p.funcs[0].locals[1].ty = Ty::Ref(Box::new(Ty::Adt(2)));
        p.funcs[0].locals[2].ty = Ty::Adt(2);
        p
    };
    let mut p = wrap_program(Ty::Int, GlobalInit::Struct(vec![GlobalInit::Int(0)]));
    let first = p.append(appended());
    assert_eq!(p.types.len(), 5);
    assert_eq!(first.globals, vec![1]);
    verify(&p).unwrap_or_else(|e| panic!("{e:?}"));
    // 同じ内容をもう一度追記しても、型も大域も増えず、同じ番号へ寄る。
    let again = p.append(appended());
    assert_eq!(p.types.len(), 5);
    assert_eq!(p.globals.len(), 2);
    assert_eq!(again.globals, first.globals);
    verify(&p).unwrap_or_else(|e| panic!("{e:?}"));
}

/// Codex 指摘（#1126）: 外側の型が共有できなくても、共有できる内側の型（と、その大域）は前の番号へ寄せる。
/// 前の側は同形の `P` が二つ（`Wrap { a: P0, b: P1 }`）、追記する側は `Wrap.b` だけ `P0` に変えたもの。
#[test]
fn an_inner_type_is_shared_even_when_the_outer_type_cannot_be() {
    let pdef = || TypeDef {
        module: String::new(),
        opaque: false,
        name: "P".into(),
        kind: TypeKind::Struct {
            fields: vec![("x".into(), Ty::Int)],
        },
        secret: false,
    };
    let wrap = |a: usize, b: usize| TypeDef {
        module: String::new(),
        opaque: false,
        name: "Wrap".into(),
        kind: TypeKind::Struct {
            fields: vec![("a".into(), Ty::Adt(a)), ("b".into(), Ty::Adt(b))],
        },
        secret: false,
    };
    let mut p = program();
    p.types = vec![pdef(), pdef(), wrap(0, 1)];
    let mut other = program();
    other.types = vec![pdef(), pdef(), wrap(0, 0)];
    verify(&p).unwrap_or_else(|e| panic!("{e:?}"));
    let ap = p.append(other);
    // `Wrap` だけが新しい（前の `Wrap` とは欄が違う）。`P` と大域 `G` は前の番号へ寄る。
    assert_eq!(p.types.len(), 4);
    assert_eq!(p.globals.len(), 1);
    assert_eq!(ap.globals, vec![0]);
    verify(&p).unwrap_or_else(|e| panic!("{e:?}"));
}

/// Codex 指摘（#1126）: 同形の型候補が複数あっても、既存の大域との対応を保つ。
/// 同形の `P` が二つ（未使用の型引数ちがいの単相化）と、それぞれの型の大域 `A`・`B`。同じプログラムの再追記で
/// `A`・`B` はどちらも前の番号へ寄る。
#[test]
fn same_shape_types_keep_the_correspondence_with_existing_globals() {
    let build = || {
        let mut p = program();
        let pdef = || TypeDef {
            module: String::new(),
            opaque: false,
            name: "P".into(),
            kind: TypeKind::Struct {
                fields: vec![("x".into(), Ty::Int)],
            },
            secret: false,
        };
        p.types = vec![pdef(), pdef()];
        p.globals = vec![
            Global {
                name: "A".into(),
                ty: Ty::Adt(0),
                mutable: false,
                init: GlobalInit::Struct(vec![GlobalInit::Int(0)]),
            },
            Global {
                name: "B".into(),
                ty: Ty::Adt(1),
                mutable: false,
                init: GlobalInit::Struct(vec![GlobalInit::Int(0)]),
            },
        ];
        p
    };
    let mut p = build();
    verify(&p).unwrap_or_else(|e| panic!("{e:?}"));
    let ap = p.append(build());
    assert_eq!(p.types.len(), 2);
    assert_eq!(p.globals.len(), 2);
    assert_eq!(ap.globals, vec![0, 1]);
    verify(&p).unwrap_or_else(|e| panic!("{e:?}"));
}

#[test]
fn an_identical_function_is_not_appended_again() {
    // Issue #1133: 付け替え後の内容が同じ関数は、新しい番号を作らず前の番号へ寄せる。
    let mut p = program();
    let before = p.clone();
    let ap = p.append(program());
    assert_eq!(p.funcs.len(), before.funcs.len());
    assert_eq!(ap.entry, before.entry);
    assert_eq!(format!("{:?}", p.funcs), format!("{:?}", before.funcs));
    verify(&p).unwrap_or_else(|e| panic!("{e:?}"));
}

#[test]
fn a_different_function_with_the_same_name_is_appended() {
    // 名前が同じでも中身が違う関数は別の番号（寄せない）。前の関数は変わらない。
    let mut p = program();
    let before = p.clone();
    let mut other = program();
    other.funcs[0].locals[0].name = "renamed".into();
    let ap = p.append(other);
    assert_eq!(p.funcs.len(), before.funcs.len() + 1);
    assert_eq!(ap.entry, before.funcs.len());
    assert_eq!(
        format!("{:?}", p.funcs[0]),
        format!("{:?}", before.funcs[0])
    );
    verify(&p).unwrap_or_else(|e| panic!("{e:?}"));
}

#[test]
fn the_entry_function_takes_the_place_of_the_previous_entry() {
    // `append_over`: 追記した側の入口は、前の入口の番号の関数を置き換える（関数の数は増えない）。
    let mut p = program();
    let before = p.clone();
    let mut other = program();
    other.funcs[0].locals[0].name = "renamed".into();
    let ap = p.append_over(other, Some(before.entry));
    assert_eq!(p.funcs.len(), before.funcs.len());
    assert_eq!(ap.entry, before.entry);
    assert_eq!(p.funcs[before.entry].locals[0].name, "renamed");
    verify(&p).unwrap_or_else(|e| panic!("{e:?}"));
}
