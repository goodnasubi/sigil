//! 評価器とネイティブの意味一致の追加監査（Issue #1221）。#1201 の `List`・`String` の監査が扱っていない部分:
//! `Option`・`Result` のメソッド、`Int` の回転・算術右シフト、`Bytes` の境界（書き込み幅・符号・UTF-8）。
//!
//! 同じ Sigil のプログラムを `common::run` で走らせる。`common::run` は SIR の検証器を通し、評価器の結果と
//! ネイティブの実行ファイルの結果（値・停止の種別）を突き合わせ、食い違えば落とす。
//! この試験は、1 件ごとに落ち方を捕まえて、食い違った案件を全部まとめて報告する（最初の 1 件で止めない）。
//! `Map` 型はこの言語に組み込まれていないので範囲外。既存の試験（`bytes_35d*`・`ashr_range_872`・`rot_ret_35d0` など）と
//! 重なる基本の経路は繰り返さず、境界・空・負数・桁あふれ・失敗側を足す。
//!
//! 注: `Bytes.set`・`Bytes.slice` の `Err` の文言は、評価器とネイティブで違う（既知の差。ADR 0025 補足 F-8、`bytes_35d.rs` が個別に固定）。
//! この試験は文言ではなく「成功か失敗か」と成功時の値を突き合わせるので、失敗側は定数を返す。

mod common;
use std::panic::{catch_unwind, AssertUnwindSafe};

const I64_MAX: &str = "9223372036854775807";
const I64_MIN_EXPR: &str = "(0 - 9223372036854775807 - 1)";

fn program(ret: &str, body: &str) -> String {
    format!(
        "module m.a\n  targets server\n  trust none\n\nfn just(v: Int) -> Option<Int>\n  intent \"x\"\n  requires none\n  ensures none\n  effects none\n{{\n  return Some(v);\n}}\n\nfn nothing() -> Option<Int>\n  intent \"x\"\n  requires none\n  ensures none\n  effects none\n{{\n  return None;\n}}\n\nfn ok(v: Int) -> Result<Int, Int>\n  intent \"x\"\n  requires none\n  ensures none\n  effects none\n{{\n  return Ok(v);\n}}\n\nfn er(v: Int) -> Result<Int, Int>\n  intent \"x\"\n  requires none\n  ensures none\n  effects none\n{{\n  return Err(v);\n}}\n\nfn run() -> {ret}\n  intent \"x\"\n  requires none\n  ensures none\n  effects none\n{{\n{body}\n}}\n"
    )
}

/// 1 件の案件。`Ok(評価器の値)` か、食い違い・失敗の説明。
fn case(label: &str, ret: &str, body: &str, rows: &mut Vec<String>, bad: &mut Vec<String>) {
    let src = program(ret, body);
    let outcome = catch_unwind(AssertUnwindSafe(|| common::run(&src, "run", &[])));
    match outcome {
        Ok(Ok(o)) => rows.push(format!("{label}\t{}", o.value)),
        Ok(Err(f)) => {
            // 実行時の停止（桁あふれなど）は、評価器とネイティブの一致が確かめられた結果。検査・入口の拒否は、案件の書き損じ。
            if matches!(f.error, sigil::exec::RunError::Stop(_)) {
                rows.push(format!("{label}\t停止: {:?}", f.error));
            } else {
                bad.push(format!(
                    "{label}: プログラムが検査で拒否された（案件の書き損じ）: {:?}",
                    f.error
                ));
                rows.push(format!("{label}\t拒否"));
            }
        }
        Err(e) => {
            let msg = e
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
                .unwrap_or_default();
            bad.push(format!(
                "{label}: {}",
                msg.lines().take(6).collect::<Vec<_>>().join(" | ")
            ));
            rows.push(format!("{label}\t食い違い"));
        }
    }
}

/// `Option` のメソッド。`Some`・`None` の両側と、`map` の中の桁あふれ（停止）。
fn option_cases(rows: &mut Vec<String>, bad: &mut Vec<String>) {
    let vals = [
        ("0", "0"),
        ("正", "5"),
        ("max", I64_MAX),
        ("min", I64_MIN_EXPR),
    ];
    for (name, v) in vals {
        let body = format!(
            "  let a = just({v});\n  let n = nothing();\n  return (match a.is_some() {{ true => 1, false => 0 }}) * 1000 + (match n.is_none() {{ true => 1, false => 0 }}) * 100 + a.unwrap_or(0 - 1) % 97 + n.unwrap_or(0 - 1) * 10;"
        );
        case(
            &format!("Option is_some/is_none/unwrap_or {name}"),
            "Int",
            &body,
            rows,
            bad,
        );
        let body = format!(
            "  let a = just({v});\n  let b = a.map(|x| x + 1);\n  return b.unwrap_or(0 - 5);"
        );
        case(
            &format!("Option.map(+1) {name}（max は桁あふれで停止）"),
            "Int",
            &body,
            rows,
            bad,
        );
        let body = format!(
            "  let a = just({v});\n  return match a.ok_or(0 - 3) {{ Ok(x) => x, Err(e) => e }};"
        );
        case(
            &format!("Option.ok_or Some {name}"),
            "Int",
            &body,
            rows,
            bad,
        );
    }
    let body = "  let n = nothing();\n  return match n.ok_or(0 - 3) { Ok(x) => x, Err(e) => e };"
        .to_string();
    case("Option.ok_or None", "Int", &body, rows, bad);
    let body = "  let n = nothing();\n  let m = n.map(|x| x + 1);\n  return match m.is_none() { true => 1, false => 0 };".to_string();
    case("Option.map None", "Int", &body, rows, bad);
}

/// `Result` のメソッド。`Ok`・`Err` の両側。
fn result_cases(rows: &mut Vec<String>, bad: &mut Vec<String>) {
    let vals = [
        ("0", "0"),
        ("正", "5"),
        ("max", I64_MAX),
        ("min", I64_MIN_EXPR),
    ];
    for (name, v) in vals {
        let body = format!(
            "  let a = ok({v});\n  let e = er({v});\n  return (match a.is_ok() {{ true => 1, false => 0 }}) * 1000 + (match e.is_err() {{ true => 1, false => 0 }}) * 100 + (match a.ok() {{ Some(x) => x % 97, None => 0 - 1 }}) + (match e.ok() {{ Some(x) => x, None => 0 - 9 }});"
        );
        case(
            &format!("Result is_ok/is_err/ok {name}"),
            "Int",
            &body,
            rows,
            bad,
        );
        let body = format!(
            "  let a = ok({v});\n  let e = er({v});\n  return a.unwrap_or(0 - 1) % 97 + e.unwrap_or(0 - 2);"
        );
        case(&format!("Result.unwrap_or {name}"), "Int", &body, rows, bad);
        let body = format!(
            "  let a = ok({v});\n  let b = a.map(|x| x + 1);\n  return b.unwrap_or(0 - 5);"
        );
        case(
            &format!("Result.map(+1) Ok {name}（max は桁あふれで停止）"),
            "Int",
            &body,
            rows,
            bad,
        );
        let body = format!(
            "  let e = er({v});\n  let b = e.map_err(|x| x - 1);\n  return match b {{ Ok(x) => x, Err(y) => y }};"
        );
        case(
            &format!("Result.map_err(-1) Err {name}（min は桁あふれで停止）"),
            "Int",
            &body,
            rows,
            bad,
        );
    }
    let body = "  let e = er(4);\n  let b = e.map(|x| x + 1);\n  return match b { Ok(x) => x, Err(y) => y * 10 };".to_string();
    case("Result.map Err は通す", "Int", &body, rows, bad);
    let body = "  let a = ok(4);\n  let b = a.map_err(|x| x - 1);\n  return match b { Ok(x) => x, Err(y) => y * 10 };".to_string();
    case("Result.map_err Ok は通す", "Int", &body, rows, bad);
}

/// `Int` の回転と算術右シフト。回す量・幅の境界と負の値。
fn rotate_cases(rows: &mut Vec<String>, bad: &mut Vec<String>) {
    let vals = [
        ("0", "0"),
        ("1", "1"),
        ("負1", "(0 - 1)"),
        ("max", I64_MAX),
        ("min", I64_MIN_EXPR),
        ("0x80000001", "2147483649"),
    ];
    let counts = ["0", "1", "31", "32", "63"];
    for (name, v) in vals {
        for c in counts {
            let body = format!("  let n = {v};\n  return n.rotr({c}, 64);");
            case(
                &format!("Int.rotr({c}, 64) {name}"),
                "Int",
                &body,
                rows,
                bad,
            );
            let body = format!("  let n = {v};\n  return n.rotl({c}, 64);");
            case(
                &format!("Int.rotl({c}, 64) {name}"),
                "Int",
                &body,
                rows,
                bad,
            );
            let body = format!("  let n = {v};\n  return n.rotr32({c});");
            case(&format!("Int.rotr32({c}) {name}"), "Int", &body, rows, bad);
            let body = format!("  let n = {v};\n  return n.ashr({c});");
            case(&format!("Int.ashr({c}) {name}"), "Int", &body, rows, bad);
        }
    }
    // 範囲外の回す量（停止か、定めた折り返しか。評価器とネイティブが一致すればよい）
    for c in ["64", "65", "(0 - 1)", I64_MAX] {
        let body = format!("  let n = 12345;\n  return n.ashr({c});");
        case(&format!("Int.ashr 範囲外 {c}"), "Int", &body, rows, bad);
        let body = format!("  let n = 12345;\n  return n.rotr({c}, 64);");
        case(&format!("Int.rotr 範囲外 {c}"), "Int", &body, rows, bad);
        let body = format!("  let n = 12345;\n  return n.rotr32({c});");
        case(&format!("Int.rotr32 範囲外 {c}"), "Int", &body, rows, bad);
    }
}

/// `Bytes` の書き込み幅・符号・UTF-8 の境界。
fn bytes_cases(rows: &mut Vec<String>, bad: &mut Vec<String>) {
    let vals = [
        ("0", "0"),
        ("255", "255"),
        ("256", "256"),
        ("負1", "(0 - 1)"),
        ("max", I64_MAX),
        ("min", I64_MIN_EXPR),
    ];
    for (name, v) in vals {
        let body = format!(
            "  let mut b = Bytes.new();\n  b.push({v});\n  b.push_u16_be({v});\n  b.push_u32_be({v});\n  b.push_u64_be({v});\n  b.push_u32_le({v});\n  let mut h = 0;\n  let mut i = 0;\n  while i < b.byte_len() {{\n    h = (h * 31 + b.get(i).unwrap_or(0 - 1)) % 1000003;\n    i = i + 1;\n  }}\n  return h * 100 + b.byte_len();"
        );
        case(&format!("Bytes push 各幅 {name}"), "Int", &body, rows, bad);
        let body = format!(
            "  let mut b = Bytes.new();\n  b.push(1);\n  b.push(2);\n  b.push(3);\n  b.push(4);\n  b.push(5);\n  return match b.set(2, {v}) {{ Ok(u) => b.get(2).unwrap_or(0 - 1), Err(m) => 0 - 1 }};"
        );
        case(&format!("Bytes.set 値 {name}"), "Int", &body, rows, bad);
    }
    // 4 バイト読み（範囲の端と符号）
    for off in ["0", "1", "2", "3", "(0 - 1)", I64_MAX] {
        let body = format!(
            "  let mut b = Bytes.new();\n  b.push(255);\n  b.push(255);\n  b.push(255);\n  b.push(255);\n  b.push(1);\n  b.push(128);\n  return b.read_u32_be({off}).unwrap_or(0 - 1);"
        );
        case(
            &format!("Bytes.read_u32_be off={off}（上位ビットが立つ値）"),
            "Int",
            &body,
            rows,
            bad,
        );
    }
    // UTF-8 の端（長さ・継続バイト・過長・サロゲート・範囲外）
    let seqs: [(&str, Vec<&str>); 8] = [
        ("空", vec![]),
        ("ASCII", vec!["104", "105"]),
        ("2 バイト（é）", vec!["195", "169"]),
        ("3 バイト（あ）", vec!["227", "129", "130"]),
        ("4 バイト（😀）", vec!["240", "159", "152", "128"]),
        ("継続バイト単独", vec!["128"]),
        ("過長符号化（C0 80）", vec!["192", "128"]),
        ("サロゲート（ED A0 80）", vec!["237", "160", "128"]),
    ];
    for (name, bs) in seqs {
        let mut pushes = String::from("  let mut l = List.new();\n");
        for x in &bs {
            pushes.push_str(&format!("  l.push({x});\n"));
        }
        let body = format!(
            "{pushes}  return match Bytes.from_list(&l) {{ Ok(b) => match b.to_string_utf8() {{ Ok(s) => s.char_count() * 100 + s.byte_len(), Err(m) => 0 - 1 }}, Err(m) => 0 - 2 }};"
        );
        case(
            &format!("Bytes.to_string_utf8 {name}"),
            "Int",
            &body,
            rows,
            bad,
        );
    }
    // slice / concat / extend の空・端
    let body = "  let mut a = Bytes.new();\n  a.push(1);\n  a.push(2);\n  let b = Bytes.new();\n  let c = a.concat(&b);\n  let d = b.concat(&a);\n  let mut e = Bytes.new();\n  e.extend(&a);\n  e.extend(&b);\n  return c.byte_len() * 100 + d.byte_len() * 10 + e.byte_len();".to_string();
    case("Bytes concat/extend 空", "Int", &body, rows, bad);
    for (s, e) in [
        ("0", "0"),
        ("2", "2"),
        ("0", "2"),
        ("1", "0"),
        ("(0 - 1)", "1"),
        ("0", "3"),
    ] {
        let body = format!(
            "  let mut a = Bytes.new();\n  a.push(7);\n  a.push(9);\n  return match a.slice({s}, {e}) {{ Ok(x) => x.byte_len() + 10, Err(m) => 0 - 1 }};"
        );
        case(
            &format!("Bytes.slice({s}, {e}) 長さ 2"),
            "Int",
            &body,
            rows,
            bad,
        );
    }
}

/// 群ごとに別の試験にして、nextest で並列に走らせる（1 案件ごとにネイティブのビルドが要るので、1 本にまとめると長い）。
fn report(group: &str, run: fn(&mut Vec<String>, &mut Vec<String>)) {
    let mut rows = Vec::new();
    let mut bad = Vec::new();
    run(&mut rows, &mut bad);
    eprintln!("--- {group}: 評価器の結果（ネイティブと一致したもの） ---");
    for r in &rows {
        eprintln!("{r}");
    }
    eprintln!(
        "--- {group}: 案件数 {}、食い違い・失敗 {} ---",
        rows.len(),
        bad.len()
    );
    assert!(
        bad.is_empty(),
        "評価器とネイティブが食い違った案件:\n{}",
        bad.join("\n")
    );
}

#[test]
fn option_methods_agree() {
    report("option", option_cases);
}

#[test]
fn result_methods_agree() {
    report("result", result_cases);
}

#[test]
fn int_rotate_and_shift_agree() {
    report("rotate", rotate_cases);
}

#[test]
fn bytes_boundaries_agree() {
    report("bytes", bytes_cases);
}
