//! Issue #1006（ADR 0088 決定 1）。`std.os.process` の型の宣言と、検査器の登録に使う定数が食い違わないことを確かめる。
//! `process.run` の署名は ADR 0088 決定 1 どおり `opts: &RunOptions`（平坦な引数ではない）。

use sigil::stdlib::{
    embedded, ENV_PAIR_FIELDS, NAMESPACED_FNS, PROCESS_ERROR_ARMS, PROCESS_OUTPUT_FIELDS,
    RUN_OPTIONS_FIELDS,
};

fn source() -> String {
    embedded::lookup("std.os.process", &[]).unwrap().to_string()
}

fn body_after<'a>(src: &'a str, head: &str) -> &'a str {
    src.split(head)
        .nth(1)
        .unwrap_or_else(|| panic!("{head} が宣言にない"))
        .split('}')
        .next()
        .unwrap()
}

fn fields(body: &str) -> Vec<(&str, &str)> {
    body.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|f| {
            let (n, t) = f.split_once(':').unwrap();
            (n.trim(), t.trim())
        })
        .collect()
}

/// 宣言の欄の型（ADR 0088 決定 1）。登録側（`check/register.rs`）も同じ型を持つことは、下の `registered_types_*` が使い方で確かめる。
const TYPES: &[(&str, &[(&str, &str)])] = &[
    (
        "pub struct ProcessOutput {",
        &[
            ("code", "Int"),
            ("stdout", "Bytes"),
            ("stderr", "Bytes"),
            ("descendants_killed", "Bool"),
        ],
    ),
    (
        "pub struct RunOptions {",
        &[
            ("cwd", "String"),
            ("env", "List<EnvPair>"),
            ("timeout_ms", "Int"),
            ("max_output", "Int"),
        ],
    ),
    (
        "pub struct EnvPair {",
        &[("name", "String"), ("value", "String")],
    ),
];

#[test]
fn process_error_arms_match_the_declaration() {
    let src = source();
    let body = body_after(&src, "pub enum ProcessError {");
    // `Signaled(Int, Bool)` の中の `,` で割れないよう、括弧の中身を除いてから割る。
    let flat = body.replace("(Int, Bool)", "");
    let names: Vec<&str> = flat
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    assert_eq!(names, PROCESS_ERROR_ARMS);
}

#[test]
fn struct_fields_match_the_declaration() {
    let src = source();
    let consts: [&[&str]; 3] = [PROCESS_OUTPUT_FIELDS, RUN_OPTIONS_FIELDS, ENV_PAIR_FIELDS];
    for ((head, want), names) in TYPES.iter().zip(consts) {
        let got = fields(body_after(&src, head));
        assert_eq!(&got[..], *want, "{head}（名前と型）");
        let got_names: Vec<&str> = got.iter().map(|(n, _)| *n).collect();
        assert_eq!(got_names, names, "{head}（定数）");
    }
    assert!(
        src.contains("Signaled(Int, Bool),"),
        "Signaled のペイロード"
    );
}

#[test]
fn process_run_takes_run_options() {
    let row = NAMESPACED_FNS
        .iter()
        .find(|r| r.1 == "process" && r.2.starts_with("run("))
        .expect("process.run の行がある");
    assert_eq!(
        row.2,
        "run(program: &String, args: &List<String>, opts: &RunOptions) -> Result<ProcessOutput, ProcessError>"
    );
}

fn check_msg(src: &str) -> String {
    match sigil::check::check(src) {
        Ok(_) => String::new(),
        Err(e) => format!("{:?} {}", e.kind, e.message),
    }
}

fn app(body: &str) -> String {
    format!(
        "module app.main\n  targets server\n  trust none\n\npub fn main(p: String) -> Int\n  intent \"x\"\n  requires none\n  ensures none\n  effects process\n{{\n{body}\n}}\n"
    )
}

/// 検査器の登録は、宣言と同じ欄の型を持つ（構造体の組み立てと欄の読み出し、`Signaled` のペイロード）。
#[test]
fn registered_types_have_the_declared_field_types() {
    let ok = app(
        "  let args = List.new();\n  let pair = EnvPair { name: \"A\", value: \"b\" };\n  let opts = RunOptions { cwd: \"/\", env: List.new(), timeout_ms: 1000, max_output: 4096 };\n  match process.run(&p, &args, &opts) {\n    Ok(o) => {\n      let n = o.code;\n      let k = o.descendants_killed;\n      if k { return 1; }\n      return n;\n    }\n    Err(ProcessError.Signaled(sig, killed)) => { return sig; }\n    Err(e) => { return 0; }\n  }",
    );
    assert_eq!(check_msg(&ok), "", "{ok}");
    // `stdout`・`stderr` は `Bytes`、`env` の要素は `EnvPair`、`Signaled` の第 2 ペイロードは `Bool` として使える（登録側の型）。
    let typed = app(
        "  let mut env = List.new();\n  env.push(EnvPair { name: \"A\", value: \"b\" });\n  let args = List.new();\n  let opts = RunOptions { cwd: \"/\", env: env, timeout_ms: 1000, max_output: 4096 };\n  match process.run(&p, &args, &opts) {\n    Ok(o) => { return o.stdout.byte_len() + o.stderr.byte_len(); }\n    Err(ProcessError.Signaled(sig, killed)) => {\n      if killed { return sig; }\n      return 0;\n    }\n    Err(e) => { return 0; }\n  }",
    );
    assert_eq!(check_msg(&typed), "", "{typed}");
    // 型の違う欄・ペイロードは受け付けない。
    for bad in [
        "  let mut env = List.new();\n  env.push(1);\n  let opts = RunOptions { cwd: \"/\", env: env, timeout_ms: 1000, max_output: 4096 };\n  return 0;",
        "  let args = List.new();\n  let opts = RunOptions { cwd: \"/\", env: List.new(), timeout_ms: 1000, max_output: 4096 };\n  match process.run(&p, &args, &opts) {\n    Ok(o) => { return o.stdout; }\n    Err(e) => { return 0; }\n  }",
        "  let args = List.new();\n  let opts = RunOptions { cwd: \"/\", env: List.new(), timeout_ms: 1000, max_output: 4096 };\n  match process.run(&p, &args, &opts) {\n    Ok(o) => { return 0; }\n    Err(ProcessError.Signaled(sig, killed)) => { return killed; }\n    Err(e) => { return 0; }\n  }",
        "  let opts = RunOptions { cwd: 1, env: List.new(), timeout_ms: 1000, max_output: 4096 };\n  return 0;",
        "  let opts = RunOptions { cwd: \"/\", env: List.new(), timeout_ms: \"x\", max_output: 4096 };\n  return 0;",
        "  let pair = EnvPair { name: 1, value: \"b\" };\n  return 0;",
    ] {
        assert_ne!(check_msg(&app(bad)), "", "{bad}");
    }
}
