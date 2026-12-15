//! ADR 0101 段2-3: SIR での再検査（構造体ごとの定義モジュールと印、関数ごとの本体モジュール、検証器）。
//!
//! - 定義モジュールの中のアクセスは通り、評価器とネイティブの結果が一致する。
//! - 検査器の判定を外した版（`with_opaque_check_off`）でも、検証器が止める。注入するアクセスの置き場所は
//!   通常の関数・他のモジュールの `impl` メソッド・入口モジュールの関数・クロージャの 4 つ。
//!   評価器とネイティブの両経路で確かめる。
//! - 結んだ後の SIR を使う各経路（評価器・ネイティブ・JS・wasm・Python 束縛・対話実行の追記）で、
//!   共通の入口（`verify_sealed`）が呼ばれる。
mod common;

use sigil::exec::{Options, RunError};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

/// 注入の旗とカウンタはプロセス全体なので、この試験ファイルの試験は 1 つずつ走らせる。
static LOCK: Mutex<()> = Mutex::new(());

fn lock() -> MutexGuard<'static, ()> {
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

const SIG: &str = "  intent \"x\"\n  requires none\n  ensures none\n  effects none\n";

fn module(name: &str, uses: &str, items: &str) -> String {
    format!("module {name}\n  targets server\n  trust none\n{uses}\n{items}")
}

/// 定義側: 印のある `Vault`（欄 `handle`）。定義モジュールの中の読み取り・代入・構築。
fn vault() -> String {
    module(
        "lib.vault",
        "",
        &format!(
            "pub opaque struct Vault {{\n  handle: Int,\n}}\n\n\
pub fn make(n: Int) -> Vault\n{SIG}{{\n  return Vault {{ handle: n }};\n}}\n\n\
pub fn get(v: &Vault) -> Int\n{SIG}{{\n  return v.handle;\n}}\n\n\
pub fn set(v: &mut Vault, n: Int)\n{SIG}{{\n  v.handle = n;\n}}\n\n\
pub fn with_extra<T>(v: &Vault, x: T) -> Int\n{SIG}{{\n  return v.handle;\n}}\n"
        ),
    )
}

/// 他のモジュール `lib.peek`: 通常の関数・トレイトの実装のメソッド・クロージャで `v.handle` を読む
/// （検査器が通常どおり働けば `PrivateField` で拒否される書き方）。
fn peek() -> String {
    module(
        "lib.peek",
        "\nuse lib.vault.Vault;\n",
        &format!(
            "pub trait Peek {{\n  fn peek(self: &Self) -> Int\n    intent \"x\"\n    requires none\n    ensures none\n    effects none;\n}}\n\n\
impl Peek for Vault {{\n  fn peek(self: &Vault) -> Int\n    intent \"x\"\n    requires none\n    ensures none\n    effects none\n  {{\n    return self.handle;\n  }}\n}}\n\n\
pub fn plain(v: &Vault) -> Int\n{SIG}{{\n  return v.handle;\n}}\n\n\
pub fn generic<T>(v: &Vault, x: T) -> Int\n{SIG}{{\n  return v.handle;\n}}\n\n\
pub fn closure(v: Vault) -> Int\n{SIG}{{\n  let f = move |x| x + v.handle;\n  return f(1);\n}}\n"
        ),
    )
}

/// 入口: `body` の本体を持つ `main`（`use` は `uses`）。
fn entry(uses: &str, body: &str) -> String {
    module(
        "app.main",
        uses,
        &format!("pub fn main() -> Int\n{SIG}{{\n{body}\n}}\n"),
    )
}

/// 定義モジュールの外から正しく使う入口（公開の関数だけを使う）。
fn good_entry() -> String {
    entry(
        "\nuse lib.vault.get;\nuse lib.vault.make;\nuse lib.vault.set;\nuse lib.vault.with_extra;\n",
        // 総称関数 `with_extra` の具体化は、呼んだ先（入口）でなく本体が書かれたモジュール（定義側）のものとして数える。
        "  let mut v = make(1);\n  set(&mut v, 41);\n  return get(&v) + with_extra(&v, 1) - 41;",
    )
}

// ---- 置き場所 4 つ（検査器の判定を外すと、検査器をすり抜ける形） ----

struct Case {
    name: &'static str,
    srcs: Vec<String>,
}

fn cases() -> Vec<Case> {
    vec![
        Case {
            name: "通常の関数（他のモジュール）",
            srcs: vec![
                entry(
                    "\nuse lib.peek.plain;\nuse lib.vault.make;\n",
                    "  let v = make(1);\n  return plain(&v);",
                ),
                vault(),
                peek(),
            ],
        },
        Case {
            name: "他のモジュールの impl メソッド",
            srcs: vec![
                entry(
                    "\nuse lib.peek.Peek;\nuse lib.vault.make;\n",
                    "  let v = make(1);\n  return v.peek();",
                ),
                vault(),
                peek(),
            ],
        },
        Case {
            name: "入口モジュールの関数（読み取り）",
            srcs: vec![
                entry(
                    "\nuse lib.vault.make;\n",
                    "  let v = make(1);\n  return v.handle;",
                ),
                vault(),
            ],
        },
        Case {
            name: "入口モジュールの関数（代入）",
            srcs: vec![
                entry(
                    "\nuse lib.vault.make;\n",
                    "  let mut v = make(1);\n  v.handle = 2;\n  return 0;",
                ),
                vault(),
            ],
        },
        Case {
            name: "入口モジュールの関数（構築）",
            srcs: vec![
                entry(
                    "\nuse lib.vault.Vault;\nuse lib.vault.get;\n",
                    "  let v = Vault { handle: 3 };\n  return get(&v);",
                ),
                vault(),
            ],
        },
        Case {
            name: "総称関数の具体化（他のモジュールの本体）",
            srcs: vec![
                entry(
                    "\nuse lib.peek.generic;\nuse lib.vault.make;\n",
                    "  let v = make(1);\n  return generic(&v, true);",
                ),
                vault(),
                peek(),
            ],
        },
        Case {
            name: "クロージャ（他のモジュール）",
            srcs: vec![
                entry(
                    "\nuse lib.peek.closure;\nuse lib.vault.make;\n",
                    "  let v = make(1);\n  return closure(v);",
                ),
                vault(),
                peek(),
            ],
        },
        Case {
            name: "クロージャ（入口モジュール）",
            srcs: vec![
                entry(
                    "\nuse lib.vault.make;\n",
                    "  let v = make(1);\n  let f = move |x| x + v.handle;\n  return f(1);",
                ),
                vault(),
            ],
        },
    ]
}

fn refs(v: &[String]) -> Vec<&str> {
    v.iter().map(|s| s.as_str()).collect()
}

fn is_leak(e: &RunError) -> bool {
    matches!(e, RunError::Unsupported(m) if m.contains("検査器の漏れ"))
}

// ---- 正常: 定義モジュールの中のアクセス ----

#[test]
fn definition_module_access_matches_across_evaluator_and_native() {
    let _g = lock();
    let srcs = [good_entry(), vault()];
    // `common::run_sources` は、検証器・評価器・ネイティブの実行を同じプログラムで突き合わせる。
    let got = common::run_sources(&refs(&srcs), "main", &[]).unwrap();
    assert_eq!(got.value, "41");
}

#[test]
fn checker_rejects_every_case_without_injection() {
    let _g = lock();
    // 注入なしでは、検査器（段 2-2）が 6 つの形をすべて止める（PrivateField / PrivateConstruction）。
    for c in cases() {
        let r = sigil::ir_eval::lower_sources(&refs(&c.srcs), "main");
        let msg = match r {
            Err(RunError::Module { error, .. }) => error.message,
            Err(RunError::Check(error)) => error.message,
            other => panic!("{}: {:?}", c.name, other.map(|_| ())),
        };
        assert!(
            msg.contains("閉じられている") || msg.contains("構造体リテラルでは作れない"),
            "{}: {msg}",
            c.name
        );
    }
}

// ---- 検査器の判定を外すと、検証器が止める（評価器・ネイティブの両経路） ----

#[test]
fn injected_leaks_are_stopped_by_the_verifier_in_evaluator_and_native() {
    let _g = lock();
    let mut failed: Vec<String> = vec![];
    for c in cases() {
        let srcs = refs(&c.srcs);
        // 評価器の経路（`sigil run`）。
        let r = sigil::check::with_opaque_check_off(|| {
            sigil::ir_eval::run_sources_with(&srcs, "main", &[], &Options::captured())
        });
        match r {
            Err(f) if is_leak(&f.error) => {}
            other => failed.push(format!("評価器 {}: {:?}", c.name, other.map(|o| o.value))),
        }
        // ネイティブの経路（`sigil build`）。実行ファイルは作られない。
        let out = std::env::temp_dir().join(format!("sigil-1248-native-{}", std::process::id()));
        let b = sigil::check::with_opaque_check_off(|| {
            sigil::native::build(&srcs, "main", &sigil::codegen::Opts::default(), &out)
        });
        match b {
            Err(sigil::native::BuildError::Run(e)) if is_leak(&e) => {}
            other => failed.push(format!(
                "ネイティブ {}: {:?}",
                c.name,
                other.err().map(|e| format!("{e:?}"))
            )),
        }
        if out.exists() {
            failed.push(format!("{}: 実行ファイルが作られた", c.name));
        }
    }
    // 落ちた置き場所を一覧で出す（誤りの注入で、どの置き場所の事例が落ちるかを見るため）。
    assert!(
        failed.is_empty(),
        "止まらなかった置き場所:\n{}",
        failed.join("\n")
    );
}

#[test]
fn verifier_finds_the_leak_in_a_lowered_program() {
    let _g = lock();
    // 検証器そのものを SIR に直接かける: 正しい SIR（定義モジュールの関数だけが欄に触れる）は通り、
    // 関数のモジュールを書き換えて「他のモジュールの関数が欄に触れている」形にすると止まる。
    let srcs = [good_entry(), vault()];
    let mut p = sigil::ir_eval::lower_sources(&refs(&srcs), "main").expect("SIR にできる");
    assert!(sigil::verify::verify_sealed(&p).is_ok());
    assert!(p.types.iter().any(|t| t.opaque && t.module == "lib.vault"));
    let mut hit = 0;
    for f in &mut p.funcs {
        if f.module == "lib.vault" && (f.name == "lib.vault.get" || f.name == "lib.vault.set") {
            f.module = "app.main".into();
            hit += 1;
        }
    }
    assert_eq!(
        hit, 2,
        "get と set の本体が定義モジュールのものとして下ろされている"
    );
    let errs = sigil::verify::verify_sealed(&p).expect_err("止まる");
    assert!(errs.iter().any(|e| e.contains("handle")), "{errs:?}");
}

#[test]
fn verifier_peels_references_of_any_depth() {
    let _g = lock();
    // 入口の書き方では `&&T` は書けない（ADR 0003）が、SIR は参照を重ねた型を持てる。
    // 検査器の `peel` と同じく、検証器も欄・分岐の手前の参照を何段でも外して印を見る。
    use sigil::ir::Ty;
    let srcs = [good_entry(), vault()];
    let mut p = sigil::ir_eval::lower_sources(&refs(&srcs), "main").expect("SIR にできる");
    let mut wrapped = 0;
    for f in &mut p.funcs {
        if f.name == "lib.vault.get" {
            f.module = "app.main".into();
            for l in &mut f.locals {
                if let Ty::Ref(_) = l.ty {
                    l.ty = Ty::Ref(Box::new(l.ty.clone()));
                    wrapped += 1;
                }
            }
        }
    }
    assert!(wrapped > 0, "参照の局所があり、二重にできた");
    let errs = sigil::verify::verify_sealed(&p).expect_err("二重参照越しでも止まる");
    assert!(errs.iter().any(|e| e.contains("handle")), "{errs:?}");
    // 二重参照を可変参照に替えた形（`&mut &T`）も同じ。
    for f in &mut p.funcs {
        for l in &mut f.locals {
            if let Ty::Ref(i) = &l.ty {
                if let Ty::Ref(_) = **i {
                    l.ty = Ty::MutRef(i.clone());
                }
            }
        }
    }
    let errs = sigil::verify::verify_sealed(&p).expect_err("&mut &T でも止まる");
    assert!(errs.iter().any(|e| e.contains("handle")), "{errs:?}");
}

// ---- 結んだ後の SIR を使う各経路で、共通の入口が呼ばれる ----

struct Dir(PathBuf);

impl Dir {
    fn new(tag: &str) -> Dir {
        let d = std::env::temp_dir().join(format!("sigil-1248-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("lib")).unwrap();
        std::fs::create_dir_all(d.join("app")).unwrap();
        // JS・wasm の出力は入口のモジュールに `browser` を要るので、両方の対象にする。
        let both = |s: String| s.replace("targets server", "targets browser, server");
        std::fs::write(d.join("lib/vault.sigil"), both(vault())).unwrap();
        std::fs::write(d.join("app/main.sigil"), both(good_entry())).unwrap();
        Dir(d.canonicalize().unwrap())
    }
    fn entry(&self) -> PathBuf {
        self.0.join("app/main.sigil")
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn calls<T>(f: impl FnOnce() -> T) -> (usize, T) {
    let before = sigil::verify::sealed_check_count();
    let r = f();
    (sigil::verify::sealed_check_count() - before, r)
}

#[test]
fn every_path_calls_the_common_entry() {
    let _g = lock();
    let d = Dir::new("paths");
    // 評価器
    let (n, r) = calls(|| {
        sigil::ir_eval::run_project_with(&d.0, &d.entry(), "main", &[], &Options::captured())
    });
    assert_eq!(r.unwrap().value, "41");
    assert!(n >= 1, "評価器: {n}");
    // ネイティブ（`sigil build` が使う下ろし）
    let (n, r) = calls(|| sigil::ir_eval::lower_project(&d.0, &d.entry(), "main", &[]));
    assert!(r.is_ok());
    assert!(n >= 1, "ネイティブの下ろし: {n}");
    let out = d.0.join("exe");
    let (n, r) = calls(|| {
        sigil::native::build_project(
            &d.0,
            &d.entry(),
            "main",
            &sigil::codegen::Opts::default(),
            &out,
        )
    });
    assert!(r.is_ok(), "{:?}", r.err().map(|e| format!("{e:?}")));
    assert!(n >= 1, "ネイティブの build: {n}");
    // JS
    let js = d.0.join("out.mjs");
    let (n, r) = calls(|| sigil::codegen::js::build_project(&d.0, &d.entry(), "main", &js, false));
    assert!(r.is_ok(), "{:?}", r.err().map(|e| format!("{e:?}")));
    assert!(n >= 1, "JS: {n}");
    // wasm
    let wasm = d.0.join("out_wasm.mjs");
    let (n, r) = calls(|| {
        sigil::codegen::wasm::cli::build_project(&d.0, &d.entry(), "main", &wasm, false, false)
    });
    assert!(r.is_ok(), "{:?}", r.err().map(|e| format!("{e:?}")));
    assert!(n >= 1, "wasm: {n}");
    // Python 束縛が使う下ろし（`lower_with_entries`）
    let file = sigil::project::link_project(&d.0, &d.entry(), &sigil::effects::Options::default())
        .map_err(|e| format!("{e:?}"))
        .unwrap();
    let typed = sigil::check::typed(&file).unwrap();
    let (n, r) = calls(|| sigil::lower::lower_with_entries(&typed, "main", &[]));
    assert!(r.is_ok());
    assert!(n >= 1, "Python 束縛の下ろし: {n}");
}

#[test]
fn repl_append_calls_the_common_entry() {
    let _g = lock();
    // 対話実行の追記: 1 つのソースを、文を足しながら下ろす（定義モジュールの中のアクセス）。
    let src = |extra: &str| {
        format!(
            "module repl.m\n  targets server\n  trust none\n\npub opaque struct Box1 {{\n  n: Int,\n}}\n\nfn main()\n  intent \"x\"\n  requires none\n  ensures none\n  effects none\n{{\n  let b = Box1 {{ n: 1 }};\n  let m = b.n;\n{extra}}}\n"
        )
    };
    let mut s = sigil::ir_eval::Session::new(Options::captured(), "main");
    let before = sigil::verify::sealed_check_count();
    let _ = s.step(&src(""));
    let _ = s.step(&src("  let k = m + 1;\n"));
    let n = sigil::verify::sealed_check_count() - before;
    let _ = s.finish();
    assert!(n >= 2, "追記ごとに呼ばれる: {n}");
}
