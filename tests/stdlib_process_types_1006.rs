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

fn field_names(body: &str) -> Vec<&str> {
    body.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|f| f.split(':').next().unwrap().trim())
        .collect()
}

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
    for (head, want) in [
        ("pub struct ProcessOutput {", PROCESS_OUTPUT_FIELDS),
        ("pub struct RunOptions {", RUN_OPTIONS_FIELDS),
        ("pub struct EnvPair {", ENV_PAIR_FIELDS),
    ] {
        assert_eq!(field_names(body_after(&src, head)), want, "{head}");
    }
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
