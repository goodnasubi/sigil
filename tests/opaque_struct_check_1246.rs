//! ADR 0101 段2-2: opaque struct の検査（`PrivateField`、取り込んだ型の印の受け渡し）。
//! 期待値は決め打ち（エラー種別・ファイル・行）。行は、該当の行に付けた目印のコメント（`// HIT`）の行。
//! 検査器の報告位置は式でなく文（契約節は節）の行で、同じ行の欄の参照を指す。

use sigil::effects::Options;
use sigil::project::{check_project, ProjectError};
use sigil::ErrorKind;
use std::path::PathBuf;

struct Tmp(PathBuf);

impl Tmp {
    fn new(tag: &str) -> Tmp {
        let d = std::env::temp_dir().join(format!("sigil-1246-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Tmp(d.canonicalize().unwrap())
    }
    fn write(&self, rel: &str, src: &str) {
        let p = self.0.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, src).unwrap();
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// (種別, 診断のあるファイルの根からの相対パス, 行)
type Got = Result<(), (ErrorKind, String, u32)>;

fn run(tag: &str, files: &[(&str, &str)], entry: &str) -> Got {
    let t = Tmp::new(tag);
    for (rel, src) in files {
        t.write(rel, src);
    }
    match check_project(&t.0, &t.0.join(entry), &Options::default()) {
        Ok(()) => Ok(()),
        Err(ProjectError::Diag { file, error }) => Err((
            error.kind,
            file.strip_prefix(&t.0).unwrap().display().to_string(),
            error.span.line,
        )),
        Err(ProjectError::Read { file, msg }) => panic!("読めない {}: {msg}", file.display()),
    }
}

/// 目印（`// HIT`）のある行。針が行にあることも確かめる（目印の付け間違いを避ける）。
fn hit(src: &str, needle: &str) -> u32 {
    let (i, line) = src
        .lines()
        .enumerate()
        .find(|(_, l)| l.contains("// HIT"))
        .expect("目印がない");
    assert!(line.contains(needle), "目印の行に針がない");
    i as u32 + 1
}

fn module(name: &str, uses: &str, items: &str) -> String {
    format!("module {name}\n  targets server\n  trust none\n{uses}\n{items}")
}

const SIG: &str = "  intent \"x\"\n  requires none\n  ensures none\n  effects none\n";

/// 定義側。印のある `Vault`（欄は `handle: Int`・`inner: Inner`）。印のない `Plain`。
/// 定義モジュールの中では、読み取り・代入・構築がすべて通る。
fn vault_src() -> String {
    let items = format!(
        "pub struct Inner {{\n  g: Int,\n}}\n\npub opaque struct Vault {{\n  handle: Int,\n  inner: Inner,\n}}\n\npub struct Plain {{\n  a: Int,\n}}\n\n\
pub fn make(n: Int) -> Vault\n{SIG}{{\n  return Vault {{ handle: n, inner: Inner {{ g: n }} }};\n}}\n\n\
pub fn get(v: &Vault) -> Int\n{SIG}{{\n  return v.handle + v.inner.g;\n}}\n\n\
pub fn set(v: &mut Vault, n: Int)\n{SIG}{{\n  v.handle = n;\n  v.inner.g = n;\n}}\n\n\
pub fn plain(n: Int) -> Plain\n{SIG}{{\n  return Plain {{ a: n }};\n}}\n"
    );
    module("lib.vault", "", &items)
}

/// 利用側: `use lib.vault.Vault;` と `use lib.vault.make;` を付けて、本体の関数 1 つを書く。
fn app(uses: &str, items: &str) -> String {
    module("app.main", uses, items)
}

const USE_ALL: &str =
    "\nuse lib.vault.Plain;\nuse lib.vault.Vault;\nuse lib.vault.make;\nuse lib.vault.plain;\n";
// 取り込む名前を `make` だけにする（`Vault` は `use` しない）
const USE_MAKE: &str = "\nuse lib.vault.make;\n";

fn app_fn(sig: &str, body: &str) -> String {
    format!("fn t{sig}\n{SIG}{{\n{body}\n}}\n")
}

fn app_fn2(name: &str, sig: &str, body: &str) -> String {
    format!("fn {name}{sig}\n{SIG}{{\n{body}\n}}\n\n")
}

fn case(tag: &str, uses: &str, items: &str, needle: &str, kind: ErrorKind) {
    let src = app(uses, items);
    let line = hit(&src, needle);
    let got = run(
        tag,
        &[("lib/vault.sigil", &vault_src()), ("app/main.sigil", &src)],
        "app/main.sigil",
    );
    assert_eq!(got, Err((kind, "app/main.sigil".into(), line)), "{tag}");
}

fn ok(tag: &str, uses: &str, items: &str) {
    let src = app(uses, items);
    let got = run(
        tag,
        &[("lib/vault.sigil", &vault_src()), ("app/main.sigil", &src)],
        "app/main.sigil",
    );
    assert_eq!(got, Ok(()), "{tag}");
}

// ---- 定義モジュールの中 ----

#[test]
fn definition_module_may_read_assign_and_construct() {
    // 定義モジュール自身（`make` で構築、`get` で読み取り、`set` で代入）を入口として検査する。
    let got = run(
        "def",
        &[("lib/vault.sigil", &vault_src())],
        "lib/vault.sigil",
    );
    assert_eq!(got, Ok(()));
}

// ---- 3 つの操作 × 定義モジュールの外 ----

#[test]
fn read_outside_is_private_field() {
    let f = app_fn("(v: &Vault) -> Int", "  return v.handle; // HIT");
    case("read", USE_ALL, &f, ".handle", ErrorKind::PrivateField);
}

#[test]
fn assign_outside_is_private_field() {
    let f = app_fn("(v: &mut Vault)", "  v.handle = 1; // HIT");
    case("assign", USE_ALL, &f, ".handle", ErrorKind::PrivateField);
}

#[test]
fn literal_outside_stays_private_construction() {
    let f = app_fn(
        "() -> Vault",
        "  return Vault { handle: 1, inner: make(1).inner }; // HIT",
    );
    // 構築の式の位置（既存の `PrivateConstruction` のまま）
    let src = app(USE_ALL, &f);
    let line = hit(&src, "Vault {");
    let got = run(
        "lit",
        &[("lib/vault.sigil", &vault_src()), ("app/main.sigil", &src)],
        "app/main.sigil",
    );
    match got {
        Err((ErrorKind::PrivateConstruction, file, l)) => {
            assert_eq!((file.as_str(), l), ("app/main.sigil", line))
        }
        other => panic!("{other:?}"),
    }
}

// ---- 決定 2 の各形 ----

#[test]
fn received_through_signature_without_use() {
    // `Vault` を `use` せず、`make` の戻り値（シグネチャ経由）で受け取る。
    let f = app_fn("() -> Int", "  let v = make(1);\n  return v.handle; // HIT");
    case("sig-read", USE_MAKE, &f, ".handle", ErrorKind::PrivateField);
    let f = app_fn("()", "  let mut v = make(1);\n  v.handle = 2; // HIT");
    case(
        "sig-assign",
        USE_MAKE,
        &f,
        ".handle",
        ErrorKind::PrivateField,
    );
    let f = app_fn("() -> Int", "  return make(1).handle; // HIT");
    case("sig-call", USE_MAKE, &f, ".handle", ErrorKind::PrivateField);
}

#[test]
fn literal_without_use_is_private_construction() {
    let f = app_fn(
        "() -> Int",
        "  let w = make(1);\n  let v = Vault { handle: 1, inner: w.inner };\n  return 0;",
    );
    let src = app(USE_MAKE, &f);
    let got = run(
        "sig-lit",
        &[("lib/vault.sigil", &vault_src()), ("app/main.sigil", &src)],
        "app/main.sigil",
    );
    assert!(
        matches!(got, Err((ErrorKind::PrivateConstruction, _, _))),
        "{got:?}"
    );
}

#[test]
fn borrows_of_a_field() {
    let helpers = format!(
        "{}{}",
        app_fn2("rd", "(x: &Int) -> Int", "  return x;"),
        app_fn2("wr", "(x: &mut Int)", "  x = 1;")
    );
    let f = format!(
        "{helpers}{}",
        app_fn("(v: &Vault) -> Int", "  return rd(&v.handle); // HIT")
    );
    case("borrow", USE_ALL, &f, ".handle", ErrorKind::PrivateField);
    let f = format!(
        "{helpers}{}",
        app_fn("(v: &mut Vault)", "  wr(&mut v.handle); // HIT")
    );
    case(
        "borrow-mut",
        USE_ALL,
        &f,
        ".handle",
        ErrorKind::PrivateField,
    );
}

#[test]
fn nested_places() {
    let items = format!(
        "pub struct W {{\n  v: Vault,\n}}\n\n{}",
        app_fn("(w: &W) -> Int", "  return w.v.handle; // HIT")
    );
    case(
        "nest-read",
        USE_ALL,
        &items,
        ".handle",
        ErrorKind::PrivateField,
    );
    let items = format!(
        "pub struct W {{\n  v: Vault,\n}}\n\n{}",
        app_fn("(w: &mut W)", "  w.v.handle = 3; // HIT")
    );
    case(
        "nest-assign",
        USE_ALL,
        &items,
        ".handle",
        ErrorKind::PrivateField,
    );
    let f = app_fn("(v: &mut Vault)", "  v.inner.g = 1; // HIT");
    case("nest-inner", USE_ALL, &f, ".inner", ErrorKind::PrivateField);
}

#[test]
fn after_enum_arm_and_other_struct_field() {
    let items = format!(
        "pub enum E {{\n  A(Vault),\n  B(Int),\n}}\n\n{}",
        app_fn(
            "(e: E) -> Int",
            "  return match e { // HIT\n    E.A(v) => v.handle,\n    E.B(n) => n,\n  };"
        )
    );
    case("enum", USE_ALL, &items, "match", ErrorKind::PrivateField);
}

#[test]
fn through_refined_type() {
    let items = format!(
        "type Checked = Vault where true;\n\n{}",
        app_fn("(v: &Checked) -> Int", "  return v.handle; // HIT")
    );
    case(
        "refined",
        USE_ALL,
        &items,
        ".handle",
        ErrorKind::PrivateField,
    );
}

#[test]
fn inside_contract_clauses() {
    let f = "fn t(v: &Vault) -> Int // HIT\n  intent \"x\"\n  requires v.handle > 0\n  ensures none\n  effects none\n{\n  return 0;\n}\n";
    case("requires", USE_ALL, f, "fn t", ErrorKind::PrivateField);
    let f = "fn t(v: &Vault) -> Int // HIT\n  intent \"x\"\n  requires none\n  ensures result == v.handle\n  effects none\n{\n  return 0;\n}\n";
    case("ensures", USE_ALL, f, "fn t", ErrorKind::PrivateField);
}

#[test]
fn impl_body_in_another_module_is_outside() {
    let items = "trait Peek {\n  fn peek(self: &Self) -> Int\n    intent \"x\"\n    requires none\n    ensures none\n    effects none;\n}\n\nimpl Peek for Vault {\n  fn peek(self: &Vault) -> Int\n    intent \"x\"\n    requires none\n    ensures none\n    effects none\n  {\n    return self.handle; // HIT\n  }\n}\n";
    case("impl", USE_ALL, items, ".handle", ErrorKind::PrivateField);
}

// ---- PrivateInPublic との関係 ----

fn priv_field_lib(opaque: &str) -> String {
    module(
        "lib.vault",
        "",
        &format!(
            "struct Handle {{\n  a: Int,\n}}\n\npub {opaque}struct Vault {{\n  h: Handle,\n}}\n"
        ),
    )
}

#[test]
fn opaque_struct_may_hold_a_private_type() {
    let main = module("app.main", "\nuse lib.vault.Vault;\n", "");
    let got = run(
        "pip-opaque",
        &[
            ("lib/vault.sigil", &priv_field_lib("opaque ")),
            ("app/main.sigil", &main),
        ],
        "lib/vault.sigil",
    );
    assert_eq!(got, Ok(()));
}

#[test]
fn plain_struct_with_private_type_is_still_private_in_public() {
    let got = run(
        "pip-plain",
        &[("lib/vault.sigil", &priv_field_lib(""))],
        "lib/vault.sigil",
    );
    // 公開の構造体の宣言の行（`pub struct Vault {` は 5 行目の items の先頭から数えて 9 行目）
    assert_eq!(
        got,
        Err((ErrorKind::PrivateInPublic, "lib/vault.sigil".into(), 9))
    );
}

// ---- 印のない型は従来どおり ----

#[test]
fn plain_struct_fields_stay_readable() {
    let f = app_fn(
        "(p: &Plain) -> Int",
        "  let q = plain(1);\n  return p.a + q.a;",
    );
    ok(
        "plain",
        "\nuse lib.vault.Plain;\nuse lib.vault.plain;\n",
        &f,
    );
}

// ---- 関数型の欄の呼び出し（`v.f(...)`。欄の読み取りに含まれる） ----

/// 関数型の欄 `cb` を持つ印のある型 `Hook` と、その作り手 `make_hook`。
fn hook_src() -> String {
    let items = format!(
        "pub opaque struct Hook {{\n  cb: fn(Int) -> Int effects none,\n}}\n\n\
fn twice(n: Int) -> Int\n{SIG}{{\n  return n + n;\n}}\n\n\
pub fn make_hook() -> Hook\n{SIG}{{\n  return Hook {{ cb: twice }};\n}}\n\n\
pub fn call_hook(h: &Hook, n: Int) -> Int\n{SIG}{{\n  return h.cb(n);\n}}\n"
    );
    module("lib.vault", "", &items)
}

fn hook_case(tag: &str, items: &str, needle: &str) {
    let src = app("\nuse lib.vault.Hook;\nuse lib.vault.make_hook;\n", items);
    let line = hit(&src, needle);
    let got = run(
        tag,
        &[("lib/vault.sigil", &hook_src()), ("app/main.sigil", &src)],
        "app/main.sigil",
    );
    assert_eq!(
        got,
        Err((ErrorKind::PrivateField, "app/main.sigil".into(), line)),
        "{tag}"
    );
}

#[test]
fn definition_module_may_call_a_function_field() {
    let got = run(
        "hook-def",
        &[("lib/vault.sigil", &hook_src())],
        "lib/vault.sigil",
    );
    assert_eq!(got, Ok(()));
}

#[test]
fn calling_a_function_field_outside_is_private_field() {
    let f = app_fn(
        "() -> Int",
        "  let h = make_hook();\n  return h.cb(41); // HIT",
    );
    hook_case("hook-call", &f, "cb(41)");
    let items = format!(
        "pub struct W {{\n  h: Hook,\n}}\n\n{}",
        app_fn("(w: &W) -> Int", "  return w.h.cb(41); // HIT")
    );
    hook_case("hook-nested", &items, "cb(41)");
    let f = "fn t(h: &Hook) -> Int // HIT\n  intent \"x\"\n  requires h.cb(1) > 0\n  ensures none\n  effects none\n{\n  return 0;\n}\n";
    hook_case("hook-requires", f, "fn t");
    // 関数でない欄の名前を呼ぶ形も、同じ診断（欄の有無を診断で区別しない）
    let f = app_fn("(v: &Hook) -> Int", "  return v.cb(1); // HIT");
    hook_case("hook-ref", &f, "cb(1)");
}

#[test]
fn calling_a_non_function_field_outside_is_private_field() {
    // 関数でない欄を呼ぶ形も、メソッド不在でなく同じ診断（欄の有無を診断で区別しない）
    let f = app_fn("(v: &Vault) -> Int", "  return v.handle(1); // HIT");
    case(
        "call-int-field",
        USE_ALL,
        &f,
        "handle(1)",
        ErrorKind::PrivateField,
    );
}
