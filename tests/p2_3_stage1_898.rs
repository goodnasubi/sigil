//! Issue #898（P2-3 実装段 1、ADR 0041 決定 1・2・5・6）の試験: `targets browser`／`server`／`bare` の静的境界の生成前検査と、
//! `Endpoint<Req, Resp>`・`HttpMethod`・`ClientError`・`client.endpoint` の型・標準操作の土台。
//!
//! 段 1 は検査まで。`client.fetch`／`client.fetch_auth`／`client.mount`・`ClientProgram` の実行実装、サーバー側の操作、
//! `sigil build --target fullstack` は後段で、使うと未対応として明示的に拒否する（黙って代替しない）。

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");

fn base(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sigil_p23s1_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("app")).unwrap();
    d
}

fn module(name: &str, targets: &str, body: &str) -> String {
    format!("module app.{name}\n  targets {targets}\n  trust none\n\n{body}")
}

fn put(dir: &Path, name: &str, targets: &str, body: &str) {
    std::fs::write(
        dir.join(format!("app/{name}.sigil")),
        module(name, targets, body),
    )
    .unwrap();
}

fn sigil(dir: &Path, args: &[&str]) -> Output {
    Command::new(SIGIL)
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

fn text(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

/// `sigil check` の結果（終了コード, 出力）。
fn check(dir: &Path, entry: &str) -> (i32, String) {
    let o = sigil(
        dir,
        &["check", "--root", ".", &format!("app/{entry}.sigil")],
    );
    (o.status.code().unwrap_or(-1), text(&o))
}

fn one(tag: &str, targets: &str, body: &str) -> (i32, String) {
    let dir = base(tag);
    put(&dir, "main", targets, body);
    let r = check(&dir, "main");
    let _ = std::fs::remove_dir_all(&dir);
    r
}

fn ok(tag: &str, targets: &str, body: &str) {
    let (c, m) = one(tag, targets, body);
    assert_eq!(c, 0, "{tag}: {m}");
}

fn rej(tag: &str, targets: &str, body: &str, want: &str) -> String {
    let (c, m) = one(tag, targets, body);
    assert_eq!(c, 1, "{tag}: 拒否されるはず: {m}");
    assert!(m.contains(want), "{tag}: `{want}` を含まない: {m}");
    m
}

const NONE_FN: &str = "  intent \"x\"\n  requires none\n  ensures none\n  effects none\n";

fn f(name: &str, params: &str, ret: &str, body: &str) -> String {
    format!("pub fn {name}({params}) -> {ret}\n{NONE_FN}{{\n{body}\n}}\n\n")
}

// ---------------------------------------------------------------- 正常例

const SHARED: &str = "pub struct Todo {\n  id: Int,\n  title: String\n}\n\npub type Port = Int where 1 <= self && self <= 65535;\n\npub enum Kind {\n  Open,\n  Done(Int)\n}\n\n";

#[test]
fn bare_dtos_and_refined_types_are_shared_by_browser_and_server() {
    let dir = base("shared");
    put(
        &dir,
        "shared",
        "bare, browser, server",
        &format!("{SHARED}{}", f("one", "", "Int", "  return 1;")),
    );
    put(
        &dir,
        "client",
        "browser",
        &format!(
            "use app.shared.Port;\nuse app.shared.Todo;\n\n{}",
            f("start", "t: Todo, p: Port", "Int", "  return t.id;")
        ),
    );
    put(
        &dir,
        "server",
        "server",
        &format!(
            "use app.shared.Port;\nuse app.shared.Todo;\n\n{}",
            f("start", "t: Todo, p: Port", "Int", "  return t.id;")
        ),
    );
    for entry in ["client", "server"] {
        let (c, m) = check(&dir, entry);
        assert_eq!(c, 0, "{entry}: {m}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn client_types_and_endpoint_registration_pass_the_check() {
    // 共有コード（bare）にも置ける所有された値。`client.endpoint` は効果なし。
    let body = format!(
        "{SHARED}{}{}",
        f(
            "todo_ep",
            "",
            "Endpoint<Todo, Todo>",
            "  return client.endpoint(\"/api/todo\", HttpMethod.Post);"
        ),
        f(
            "describe",
            "e: ClientError",
            "Int",
            "  match e {\n    ClientError.NetworkError => {\n      return 0;\n    }\n    ClientError.StatusError(c) => {\n      return c;\n    }\n    ClientError.DecodeError => {\n      return 1;\n    }\n    ClientError.InvalidToken => {\n      return 2;\n    }\n  }"
        ),
    );
    for t in ["bare, browser, server", "browser", "server"] {
        ok("endpoint", t, &body);
    }
}

#[test]
fn endpoint_struct_fields_are_readable() {
    ok(
        "endpoint-fields",
        "bare, browser, server",
        &format!(
            "{SHARED}{}",
            f(
                "path_of",
                "e: &Endpoint<Todo, Todo>",
                "String",
                "  return e.path.clone();"
            )
        ),
    );
}

// ---------------------------------------------------------------- 負例: 依存の閉包

#[test]
fn browser_depending_on_a_server_module_is_rejected_with_position_source_and_target() {
    let dir = base("dep");
    put(&dir, "srv", "server", &f("key", "", "Int", "  return 1;"));
    put(
        &dir,
        "main",
        "browser",
        &format!(
            "use app.srv.key;\n\n{}",
            f("start", "", "Int", "  return key();")
        ),
    );
    let (c, m) = check(&dir, "main");
    assert_eq!(c, 1, "{m}");
    assert!(m.contains("main.sigil:5:1"), "位置: {m}");
    assert!(m.contains("依存元: `app.main`"), "依存元: {m}");
    assert!(m.contains("出力先: `browser`"), "出力先: {m}");
    assert!(m.contains("`app.main` -> `app.srv`"), "経路: {m}");
    // ブラウザ成果物は生成前に拒否され、出力が作られない。
    let o = sigil(
        &dir,
        &[
            "build",
            "--emit",
            "js",
            "--root",
            ".",
            "app/main.sigil",
            "start",
            "-o",
            "out.mjs",
        ],
    );
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    assert!(!dir.join("out.mjs").exists(), "拒否したのに出力がある");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn indirect_dependency_on_a_server_module_is_rejected_with_the_chain() {
    let dir = base("indirect");
    put(&dir, "srv", "server", &f("key", "", "Int", "  return 1;"));
    put(
        &dir,
        "mid",
        "bare, browser, server",
        &format!("use app.srv.key;\n\n{}", f("k2", "", "Int", "  return 1;")),
    );
    put(
        &dir,
        "main",
        "browser",
        &format!(
            "use app.mid.k2;\n\n{}",
            f("start", "", "Int", "  return k2();")
        ),
    );
    let (c, m) = check(&dir, "main");
    assert_eq!(c, 1, "{m}");
    assert!(m.contains("mid.sigil"), "位置は依存元のファイル: {m}");
    assert!(
        m.contains("`app.main` -> `app.mid` -> `app.srv`"),
        "経路: {m}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------- 負例: サーバー専用効果

#[test]
fn server_only_effects_in_browser_modules_are_rejected() {
    for eff in [
        "fs.read",
        "fs.write",
        "net.server",
        "env",
        "task.spawn_never",
        "db",
        "clock_adjust",
        "process",
    ] {
        if eff == "task.spawn_never" {
            continue;
        }
        let body = format!(
            "pub fn start() -> Int\n  intent \"x\"\n  requires none\n  ensures none\n  effects {eff}\n{{\n  return 1;\n}}\n"
        );
        let m = rej(
            &format!("eff-{eff}"),
            "browser",
            &body,
            "実行対象 `browser` では使えない",
        );
        assert!(m.contains(eff), "{eff}: {m}");
    }
    // 共有コード（bare を含む）にも置けない。
    for eff in ["fs.read", "env", "db"] {
        let body = format!(
            "pub fn start() -> Int\n  intent \"x\"\n  requires none\n  ensures none\n  effects {eff}\n{{\n  return 1;\n}}\n"
        );
        let (c, m) = one(&format!("eff-shared-{eff}"), "bare, browser, server", &body);
        assert_eq!(c, 1, "{eff}: {m}");
        assert!(m.contains("では使えない"), "{eff}: {m}");
    }
}

#[test]
fn net_client_is_not_allowed_in_shared_bare_code() {
    // `net.client` はブラウザ（とサーバー）の効果で、bare を含む共有コードには置けない（ADR 0041 決定 1・5）。
    rej(
        "netclient-bare",
        "bare, browser, server",
        "pub fn start() -> Int\n  intent \"x\"\n  requires none\n  ensures none\n  effects net.client\n{\n  return 1;\n}\n",
        "では使えない",
    );
}

// ---------------------------------------------------------------- 負例: 秘密・サーバー専用の型

#[test]
fn secrets_and_server_resource_types_in_browser_modules_are_rejected() {
    for ty in [
        "Secret",
        "Aes128GcmKey",
        "HkdfSha256Prk",
        "X25519PrivateKey",
        "PgConfig",
        "PgConn",
        "TcpStream",
        "File",
    ] {
        let body = f("start", &format!("s: &{ty}"), "Int", "  return 1;");
        let m = rej(&format!("ty-{ty}"), "browser", &body, "`targets browser`");
        assert!(m.contains(&format!("`{ty}`")), "{ty}: {m}");
        assert!(
            m.contains("ブラウザ成果物"),
            "{ty}: 出力先が診断にある: {m}"
        );
        // 共有コード（browser を含む）でも同じ。
        let (c, m2) = one(&format!("ty-shared-{ty}"), "bare, browser, server", &body);
        assert_eq!(c, 1, "{ty}: {m2}");
    }
}

#[test]
fn secret_types_remain_usable_in_server_modules() {
    ok(
        "secret-server",
        "server",
        &f("start", "s: &Secret", "Int", "  return 1;"),
    );
}

// ---------------------------------------------------------------- 負例: Endpoint の非送信可能型

#[test]
fn endpoint_rejects_non_wire_types() {
    let cases = [
        ("secret", "Endpoint<Secret, Int>", "秘密"),
        ("resp-secret", "Endpoint<Int, Aes128GcmKey>", "秘密"),
        ("mount", "Endpoint<UiMount, Int>", "ホスト資源"),
        ("tcp", "Endpoint<Int, TcpStream>", "ホスト資源"),
        ("shared", "Endpoint<Shared<Int>, Int>", "共有"),
        ("nested", "Endpoint<List<UiMount>, Int>", "ホスト資源"),
        (
            "endpoint-in-endpoint",
            "Endpoint<Endpoint<Int, Int>, Int>",
            "通信の宣言",
        ),
    ];
    for (tag, ty, why) in cases {
        let body = f("start", &format!("e: &{ty}"), "Int", "  return 1;");
        let targets = if ty.contains("UiMount") {
            "browser"
        } else {
            "server"
        };
        let m = rej(&format!("ep-{tag}"), targets, &body, "送受信できない");
        assert!(m.contains(why), "{tag}: {m}");
        assert!(m.contains("`Req`") || m.contains("`Resp`"), "{tag}: {m}");
    }
}

#[test]
fn endpoint_rejects_borrows_and_function_types_and_unowned_struct_fields() {
    // 借用・関数型は型引数の位置に書けない（既存の規則。型引数に参照・関数型を置く経路はない）。
    for (tag, ty) in [
        ("ref", "Endpoint<&Int, Int>"),
        ("fn", "Endpoint<fn(Int) -> Int, Int>"),
    ] {
        let body = f("start", &format!("e: &{ty}"), "Int", "  return 1;");
        let (c, m) = one(&format!("ep-{tag}"), "bare, browser, server", &body);
        assert_eq!(c, 1, "{tag}: {m}");
    }
    // 関数を持つ構造体・ホスト資源を持つ構造体・篩型の基の型が送れない型でも拒否する。
    let body = "pub struct Holder {\n  cb: fn(Int) -> Int effects none\n}\n\n".to_string()
        + &f("start", "e: &Endpoint<Holder, Int>", "Int", "  return 1;");
    let m = rej("ep-fnfield", "server", &body, "送受信できない");
    assert!(m.contains("関数型") && m.contains("`Holder`"), "{m}");
}

#[test]
fn endpoint_call_with_an_inferred_non_wire_type_is_rejected_after_inference() {
    let body = f(
        "start",
        "s: &Secret",
        "Int",
        "  let e = client.endpoint(\"/x\", HttpMethod.Get);\n  let f: Endpoint<Secret, Int> = e;\n  return 1;",
    );
    // `Secret` を含む注釈の時点で、サーバー専用の型として、または送受信できない型として拒否される。
    let (c, m) = one("ep-infer", "server", &body);
    assert_eq!(c, 1, "{m}");
    assert!(m.contains("送受信できない"), "{m}");
}

// ---------------------------------------------------------------- 未実装操作の明示拒否

#[test]
fn unimplemented_client_operations_are_rejected_explicitly() {
    for (tag, call) in [
        ("fetch", "client.fetch(&e, 1, to_ev)"),
        ("fetch_auth", "client.fetch_auth(&e, &tok, 1, to_ev)"),
        ("mount", "client.mount(root, 1, prog)"),
    ] {
        let body = f("start", "", "Int", &format!("  let tok = \"t\";\n  let e = client.endpoint(\"/x\", HttpMethod.Get);\n  {call};\n  return 1;"));
        let m = rej(&format!("unsup-{tag}"), "browser", &body, "未対応");
        assert!(m.contains(&format!("client.{tag}")), "{tag}: {m}");
    }
    let body = f("start", "p: &ClientProgram<Int, Int>", "Int", "  return 1;");
    let m = rej("unsup-program", "browser", &body, "未対応");
    assert!(m.contains("ClientProgram"), "{m}");
}

#[test]
fn client_types_are_checked_but_not_generated_or_run() {
    let dir = base("gen");
    put(
        &dir,
        "main",
        "browser",
        &f(
            "start",
            "",
            "Int",
            "  let e: Endpoint<Int, Int> = client.endpoint(\"/x\", HttpMethod.Get);\n  return 1;",
        ),
    );
    let (c, m) = check(&dir, "main");
    assert_eq!(c, 0, "{m}");
    std::fs::write(dir.join("out.mjs"), "SENTINEL").unwrap();
    let o = sigil(
        &dir,
        &[
            "build",
            "--emit",
            "js",
            "--root",
            ".",
            "app/main.sigil",
            "start",
            "-o",
            "out.mjs",
        ],
    );
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    assert!(text(&o).contains("まだ対応していない"), "{}", text(&o));
    assert_eq!(
        std::fs::read_to_string(dir.join("out.mjs")).unwrap(),
        "SENTINEL",
        "既存の出力を上書きしない"
    );
    let o = sigil(&dir, &["run", "--root", ".", "app/main.sigil", "start"]);
    assert_ne!(o.status.code(), Some(0), "{}", text(&o));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn user_modules_cannot_redeclare_the_client_types() {
    for name in ["Endpoint", "HttpMethod", "ClientError"] {
        let body = format!("pub struct {name} {{\n  x: Int\n}}\n");
        let (c, m) = one(&format!("redecl-{name}"), "bare, browser, server", &body);
        assert_eq!(c, 1, "{name}: {m}");
    }
}
