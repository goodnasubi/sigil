//! Issue #1085（U-10）。`process.run` の評価器・ネイティブ・`raw.syscall` の許可表の 3 者を突き合わせる（ADR 0088 決定 7・8、
//! ADR 0089 決定 5）。
//!
//! - ネイティブの経路（`std.os.process` の `spawn_native` など）が発行する syscall 番号は、`src/stdlib/os_process.sigil` の
//!   `raw.syscall(<番号>, …)` から取る。評価器とネイティブで同じ Sigil のコードを動かすので、このソースが「3 者の共通の出どころ」になる。
//! - 評価器の許可表（`check_syscall`）は、ADR 0089 決定 5 のとおり、`fork`・`execve`・`dup3`・`close_range`・`chdir`・`setpgid`・
//!   `pipe2`・`fcntl` を**持たない**（専用 spawn プリミティブが担う）。持つのは `poll`・`waitid`・`wait4`・`kill` と既存の行だけ。
//! - 新しい番号が `os_process.sigil` に足されたら、この試験が失敗し、許可表と ADR 0089 の表の更新を求める。
//!
//! 全部、評価器の許可表の判定（状態を書き換える前の拒否）だけを使い、実際の syscall は発行しない。
//! 評価器とネイティブで `process.run` の結果が一致することは、`tests/process_run_1006.rs` の `evaluator_and_native_agree` が確かめる。

/// ネイティブの経路だけが発行する番号。評価器の許可表には**無い**（ADR 0089 決定 5）。
const NATIVE_ONLY: [(i64, &str); 8] = [
    (57, "fork"),
    (59, "execve"),
    (72, "fcntl"),
    (80, "chdir"),
    (109, "setpgid"),
    (292, "dup3"),
    (293, "pipe2"),
    (436, "close_range"),
];

/// 評価器の許可表にあり、引数を「記録にある子・fd だけ」に絞る新しい行（ADR 0089 決定 5 の表）。
const SHARED_CHECKED: [(i64, &str); 4] =
    [(7, "poll"), (61, "wait4"), (62, "kill"), (247, "waitid")];

/// 既存の行（`raw_syscall_table.rs` ほかの試験が確かめる）と、`std.os.process` が評価器の上でだけ使う擬似 syscall。
/// `exit_group`（231）は子の経路が使い、評価器では模擬停止になる。`openat`（257）は `/dev/null` を開く。
const EXISTING_AND_PSEUDO: [(i64, &str); 9] = [
    (0, "read"),
    (1, "write"),
    (3, "close"),
    (228, "clock_gettime"),
    (231, "exit_group"),
    (257, "openat"),
    (0x7000, "spawn 探査（評価器専用）"),
    (0x7001, "spawn プリミティブ（評価器専用）"),
    (0x7002, "getenv（評価器専用）"),
];

const SOURCE: &str = include_str!("../src/stdlib/os_process.sigil");

fn run(body: &str) -> Result<String, String> {
    let src = format!(
        "module m.t\n  targets server\n  trust base\n\nfn run_test() -> Int\n  intent \"x\"\n  requires none\n  ensures none\n  effects none\n  unchecked \"許可表の判定\"\n{{\n{body}\n}}\n\nfn main() -> Int\n  intent \"x\"\n  requires none\n  ensures none\n  effects none\n  unchecked \"許可表の判定\"\n{{\n  return run_test();\n}}\n"
    );
    let opts = sigil::exec::Options {
        trust_base: vec!["m.t".to_string()],
        ..Default::default()
    };
    match sigil::ir_eval::run_with(&src, "main", &[], &opts) {
        Ok(o) => Ok(o.value),
        Err(e) => Err(format!("{e:?}")),
    }
}

fn stops(body: &str, needle: &str) {
    match run(body) {
        Err(m) => assert!(m.contains(needle), "期待 {needle} / 実際 {m}"),
        Ok(v) => panic!("停止するはずが成功: {v}（{body}）"),
    }
}

/// `os_process.sigil` にある `raw.syscall(<数字>,` の番号を、現れる順に取る（コメントの中の記述も拾うので、重複と余計な番号は
/// 試験側の集合で吸収する）。
fn source_syscall_numbers() -> Vec<i64> {
    let mut out = Vec::new();
    let mut rest = SOURCE;
    while let Some(i) = rest.find("raw.syscall(") {
        rest = &rest[i + "raw.syscall(".len()..];
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        if !digits.is_empty() && rest[digits.len()..].starts_with(',') {
            out.push(digits.parse().unwrap());
        }
    }
    out
}

#[test]
fn native_only_rows_are_not_in_the_evaluator_table() {
    for (n, name) in NATIVE_ONLY {
        let r = run(&format!("  return raw.syscall({n}, 0, 0, 0, 0, 0, 0);"));
        match r {
            Err(m) => assert!(
                m.contains(&format!("許可表にないシステムコール番号 {n}")),
                "{name}（{n}）は評価器の許可表に無いはず: {m}"
            ),
            Ok(v) => panic!("{name}（{n}）が評価器で通った: {v}"),
        }
    }
}

#[test]
fn shared_rows_reject_targets_that_are_not_recorded_children() {
    // poll: nfds は 0〜2、timeout は 0..=30100。fd は起こした子の読み取り fd だけ、events は POLLIN だけ。
    stops(
        "  let p = raw.alloc(32, 16);\n  return raw.syscall(7, raw.addr_to_int(p), 3, 0, 0, 0, 0);",
        "raw.syscall poll: nfds は 0（待つだけ）〜2",
    );
    stops(
        "  let p = raw.alloc(16, 16);\n  return raw.syscall(7, raw.addr_to_int(p), 1, 30101, 0, 0, 0);",
        "raw.syscall poll: nfds は 0（待つだけ）〜2",
    );
    stops(
        "  let p = raw.alloc(16, 16);\n  raw.store_i64(p, 0);\n  return raw.syscall(7, raw.addr_to_int(p), 1, 0, 0, 0, 0);",
        "raw.syscall poll: 起こした子の読み取り fd だけ",
    );
    // wait4: 起こした子の pid だけ。
    stops(
        "  let p = raw.alloc(8, 8);\n  return raw.syscall(61, 1, raw.addr_to_int(p), 0, 0, 0, 0);",
        "raw.syscall wait4: 起こした子の pid だけ",
    );
    // waitid: P_PID・起こした子・WEXITED|WNOHANG|WNOWAIT だけ。
    stops(
        "  let p = raw.alloc(128, 16);\n  return raw.syscall(247, 1, 1, raw.addr_to_int(p), 16777221, 0, 0);",
        "raw.syscall waitid: P_PID・起こした子",
    );
    stops(
        "  let p = raw.alloc(128, 16);\n  return raw.syscall(247, 0, 1, raw.addr_to_int(p), 16777221, 0, 0);",
        "raw.syscall waitid: P_PID・起こした子",
    );
    // kill: 起こした子のプロセスグループへの SIGKILL（9）だけ。
    stops(
        "  return raw.syscall(62, -1, 9, 0, 0, 0, 0);",
        "raw.syscall kill: 起こした子のプロセスグループへの SIGKILL",
    );
    stops(
        "  return raw.syscall(62, -1, 15, 0, 0, 0, 0);",
        "raw.syscall kill: 起こした子のプロセスグループへの SIGKILL",
    );
    stops(
        "  return raw.syscall(62, 1, 9, 0, 0, 0, 0);",
        "raw.syscall kill: 起こした子のプロセスグループへの SIGKILL",
    );
}

#[test]
fn evaluator_only_pseudo_rows_are_closed() {
    // 探査は 0（評価器の専用経路がある）を返す。ネイティブのカーネルは -ENOSYS を返し、`std.os.process` は Sigil の経路へ進む。
    assert_eq!(
        run("  return raw.syscall(28672, 0, 0, 0, 0, 0, 0);").unwrap(),
        "0"
    );
    // getenv は名前 1..=256 バイト・cap 1..=65536。範囲外は拒否。
    stops(
        "  let p = raw.alloc(16, 16);\n  return raw.syscall(28674, raw.addr_to_int(p), 0, raw.addr_to_int(p), 8, 0, 0);",
        "raw.syscall getenv: 名前は 1..=256 バイト",
    );
    // spawn プリミティブは、生きた領域でない計画を拒否する（子は起こさない）。
    let r = run("  return raw.syscall(28673, 0, 0, 0, 0, 0, 0);");
    match r {
        Err(m) => assert!(
            !m.contains("許可表にない"),
            "spawn の計画の検査（ヌル番地・生きていない領域）で止まるはず: {m}"
        ),
        Ok(v) => panic!("不正な計画で spawn が通った: {v}"),
    }
}

#[test]
fn every_syscall_in_os_process_is_accounted_for() {
    let found = source_syscall_numbers();
    assert!(!found.is_empty(), "os_process.sigil から番号を取れなかった");
    let known: Vec<i64> = NATIVE_ONLY
        .iter()
        .chain(SHARED_CHECKED.iter())
        .chain(EXISTING_AND_PSEUDO.iter())
        .map(|(n, _)| *n)
        .collect();
    for n in &found {
        assert!(
            known.contains(n),
            "os_process.sigil が発行する番号 {n} が、この試験の 3 つの表のどれにも無い。評価器の許可表（`check_syscall`）と \
             ADR 0089 決定 5 の表を更新し、この試験の表にも足すこと"
        );
    }
    // 表の側も、実際に発行されるものだけを載せる（載せたまま使われなくなった番号を残さない）。
    for (n, name) in NATIVE_ONLY.iter().chain(SHARED_CHECKED.iter()) {
        assert!(
            found.contains(n),
            "{name}（{n}）は os_process.sigil で発行されていない。表から外すこと"
        );
    }
}
