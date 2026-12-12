//! 評価器とネイティブの意味一致の監査（標準ライブラリの `List`・`String` まわり。境界値・空・エラー時）。
//!
//! 同じ Sigil のプログラムを `common::run` で走らせる。`common::run` は SIR の検証器を通し、評価器の結果と
//! ネイティブの実行ファイルの結果（値・停止の種別）を突き合わせ、食い違えば落とす。
//! この試験は、1 件ごとに落ち方を捕まえて、食い違った案件を全部まとめて報告する（最初の 1 件で止めない）。
//! 評価器の結果は、監査の記録に貼れるように表で出す（`--nocapture`）。
//!
//! 範囲: `List`（`get`・`get_mut`・`len`・`is_empty`・`sum`・`min`・`max`・`min_by`・`max_by`・`map`・`find`）と
//! `String`（`trim`・`lines`・`parse_int`・`char_count`・`byte_len`・`is_empty`・`as_bytes`）。
//! この言語に組み込みの `Map` 型は無い（`src/lower/expr.rs` のメソッド表に無い）ので、範囲外。
//! 既存の試験（`list_35c.rs` の `min`/`max` の NaN・空・1 要素など）と重なる基本の経路は繰り返さず、
//! 境界・空・オーバーフロー・総和の順序・Unicode の空白・解析の端を足す。

mod common;
use std::panic::{catch_unwind, AssertUnwindSafe};

/// 指数表記のリテラルは無いので、算術で作る前置き（`t`=1e10、`h`=1e100、`m`=1e308、`u`=1e-161、`sub`=1e-322、`nz`=-0.0）。
const FLOAT_PRE: &str = "  let t = 10000000000.0;\n  let h = t * t * t * t * t * t * t * t * t * t;\n  let m = h * h * h * 100000000.0;\n  let u = 1.0 / (t * t * t * t * t * t * t * t * t * t * t * t * t * t * t * t) / 10.0;\n  let sub = u * u;\n  let nz = (0.0 - 1.0) * 0.0;\n";

const I64_MAX: &str = "9223372036854775807";
const I64_MIN_EXPR: &str = "(0 - 9223372036854775807 - 1)";

fn program(ret: &str, body: &str) -> String {
    format!(
        "module m.a\n  targets server\n  trust none\n\nfn run() -> {ret}\n  intent \"x\"\n  requires none\n  ensures none\n  effects none\n{{\n{body}\n}}\n"
    )
}

fn pushes(var: &str, vals: &[&str]) -> String {
    let mut s = format!("  let mut {var} = List.new();\n");
    for v in vals {
        s.push_str(&format!("  {var}.push({v});\n"));
    }
    s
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

/// `xs.get(i)` の結果（なければ -7）。
fn get_cases(rows: &mut Vec<String>, bad: &mut Vec<String>) {
    let idx = [
        ("0", "0"),
        ("last", "2"),
        ("len", "3"),
        ("neg1", "(0 - 1)"),
        ("i64max", I64_MAX),
        ("i64min", I64_MIN_EXPR),
    ];
    for (name, i) in idx {
        let body = format!(
            "{}  return match xs.get({i}) {{ Some(v) => v, None => 0 - 7 }};",
            pushes("xs", &["10", "20", "30"])
        );
        case(
            &format!("List.get[10,20,30] idx={name}"),
            "Int",
            &body,
            rows,
            bad,
        );
        let body = format!(
            "{}  return match xs.get_mut({i}) {{ Some(r) => 1, None => 0 }};",
            pushes("xs", &["10", "20", "30"])
        );
        case(
            &format!("List.get_mut[10,20,30] idx={name}"),
            "Int",
            &body,
            rows,
            bad,
        );
    }
    let body = "  let xs = List.new();\n  let first = match xs.get(0) { Some(v) => v, None => 0 - 7 };\n  \
                return first + xs.len() * 100 + (match xs.is_empty() { true => 1000, false => 0 });"
        .to_string();
    case("List 空: get(0)/len/is_empty", "Int", &body, rows, bad);
}

fn sum_cases(rows: &mut Vec<String>, bad: &mut Vec<String>) {
    let int_lists: [(&str, Vec<&str>); 7] = [
        ("空", vec![]),
        ("1 要素", vec!["5"]),
        ("max+1(桁あふれ)", vec![I64_MAX, "1"]),
        ("min-1(桁あふれ)", vec![I64_MIN_EXPR, "(0 - 1)"]),
        ("max+min", vec![I64_MAX, I64_MIN_EXPR]),
        (
            "max,1,-1(途中で桁あふれ、戻る)",
            vec![I64_MAX, "1", "(0 - 1)"],
        ),
        ("負の混在", vec!["3", "(0 - 10)", "4"]),
    ];
    for (name, vals) in int_lists {
        let body = if vals.is_empty() {
            "  let ys = List.new();\n  return ys.sum();".to_string()
        } else {
            format!("{}  return ys.sum();", pushes("ys", &vals))
        };
        case(&format!("List<Int>.sum {name}"), "Int", &body, rows, bad);
    }
    let float_lists: [(&str, Vec<&str>); 10] = [
        ("0.1 x10(順序依存)", vec!["0.1"; 10]),
        (
            "1e16,1,-1e16",
            vec!["10000000000000000.0", "1.0", "(0.0 - 10000000000000000.0)"],
        ),
        ("1,1e100,-1e100,1", vec!["1.0", "h", "(0.0 - h)", "1.0"]),
        ("inf,-inf(NaN)", vec!["(1.0 / 0.0)", "(0.0 - 1.0 / 0.0)"]),
        ("1e308*2(オーバーフロー)", vec!["m", "m"]),
        ("-0.0 だけ", vec!["nz"]),
        ("非正規化数 1e-322 x3", vec!["sub", "sub", "sub"]),
        ("NaN を含む", vec!["1.0", "((m + m) - (m + m))", "2.0"]),
        (
            "大小混在 8 要素",
            vec![
                "100000000.0",
                "0.00000001",
                "100000000.0",
                "0.00000001",
                "100000000.0",
                "0.00000001",
                "100000000.0",
                "0.00000001",
            ],
        ),
        (
            "3 要素 1/3",
            vec!["(1.0 / 3.0)", "(1.0 / 3.0)", "(1.0 / 3.0)"],
        ),
    ];
    for (name, vals) in float_lists {
        let body = format!("{FLOAT_PRE}{}  return xs.sum();", pushes("xs", &vals));
        case(
            &format!("List<Float>.sum {name}"),
            "Float",
            &body,
            rows,
            bad,
        );
    }
    let body = "  let ys = List.new();\n  return ys.sum();".to_string();
    case("List<Float>.sum 空", "Float", &body, rows, bad);
    let body = "  let mut xs = List.new();\n  xs.push(1.5);\n  let ys = xs.map(|x| x * ((0.0 - 1.0) * 0.0));\n  return ys.sum();".to_string();
    case("List<Float>.sum 0.0 の列(符号)", "Float", &body, rows, bad);
}

fn minmax_cases(rows: &mut Vec<String>, bad: &mut Vec<String>) {
    let lists: [(&str, Vec<&str>); 5] = [
        ("符号付きゼロ -0.0,0.0", vec!["nz", "0.0"]),
        ("符号付きゼロ 0.0,-0.0", vec!["0.0", "nz"]),
        (
            "±inf と有限",
            vec!["(1.0 / 0.0)", "1.0", "(0.0 - 1.0 / 0.0)"],
        ),
        ("非正規化数と 0", vec!["sub", "0.0"]),
        ("重複", vec!["2.0", "2.0", "2.0"]),
    ];
    for (name, vals) in lists {
        for f in ["min", "max"] {
            let body = format!("{FLOAT_PRE}{}  return xs.{f}();", pushes("xs", &vals));
            case(
                &format!("List<Float>.{f} {name}"),
                "Float",
                &body,
                rows,
                bad,
            );
        }
    }
    let ints: [(&str, Vec<&str>); 3] = [
        ("極値", vec![I64_MAX, I64_MIN_EXPR, "0"]),
        ("負だけ", vec!["(0 - 3)", "(0 - 9)", "(0 - 1)"]),
        ("重複", vec!["4", "4", "4"]),
    ];
    for (name, vals) in ints {
        for f in ["min", "max"] {
            let body = format!("{}  return xs.{f}();", pushes("xs", &vals));
            case(&format!("List<Int>.{f} {name}"), "Int", &body, rows, bad);
        }
    }
}

fn by_cases(rows: &mut Vec<String>, bad: &mut Vec<String>) {
    // キーの同順位: 先頭・末尾のどちらが選ばれるか（要素は [10, 20, 30, 40] で、キーはすべて同じ）。
    for f in ["max_by", "min_by"] {
        let body = format!(
            "{}  return match xs.{f}(|x| 5) {{ Some(v) => v, None => 0 - 7 }};",
            pushes("xs", &["10", "20", "30", "40"])
        );
        case(
            &format!("List.{f} キー全同値(同順位の選び方)"),
            "Int",
            &body,
            rows,
            bad,
        );
        let body = format!(
            "{}  return match xs.{f}(|x| x % 2) {{ Some(v) => v, None => 0 - 7 }};",
            pushes("xs", &["10", "21", "30", "41", "50"])
        );
        case(
            &format!("List.{f} キーが 2 値(同順位が複数)"),
            "Int",
            &body,
            rows,
            bad,
        );
        // 要素が Float のとき（同値・符号付きゼロ・NaN を含む）。
        for (name, vals) in [
            ("同値", vec!["1.5", "1.5", "1.5"]),
            ("符号付きゼロ", vec!["0.0", "nz", "0.0"]),
            ("NaN を含む", vec!["1.0", "((m + m) - (m + m))", "2.0"]),
        ] {
            let body = format!(
                "{FLOAT_PRE}{}  return match xs.{f}(|x| x) {{ Some(v) => v, None => 0.0 - 7.0 }};",
                pushes("xs", &vals)
            );
            case(
                &format!("List<Float>.{f} Float キー {name}"),
                "Float",
                &body,
                rows,
                bad,
            );
        }
        let body = format!(
            "{}  return match xs.{f}(|x| x) {{ Some(v) => v, None => 0 - 7 }};",
            pushes("xs", &[I64_MAX, I64_MIN_EXPR, "0"])
        );
        case(&format!("List.{f} Int キーの極値"), "Int", &body, rows, bad);
        let body = format!(
            "{}  return match xs.{f}(|x| x) {{ Some(v) => v, None => 0 - 7 }};",
            pushes("xs", &["7"])
        );
        case(&format!("List.{f} 1 要素"), "Int", &body, rows, bad);
    }
    // 空の List: 型は使い方から決まる。
    for f in ["max_by", "min_by"] {
        let body = format!("  let xs = List.new();\n  return match xs.{f}(|x| x) {{ Some(v) => v, None => 0 - 7 }};");
        case(&format!("List.{f} 空"), "Int", &body, rows, bad);
    }
    let body = "  let xs = List.new();\n  return match xs.find(|x| x > 0) { Some(v) => v, None => 0 - 7 };".to_string();
    case("List.find 空", "Int", &body, rows, bad);
    let body = format!(
        "{}  return match xs.find(|x| x > 100) {{ Some(v) => v, None => 0 - 7 }};",
        pushes("xs", &["1", "2"])
    );
    case("List.find 該当なし", "Int", &body, rows, bad);
    let body = format!(
        "{}  return match xs.find(|x| x % 10 == 0) {{ Some(v) => v, None => 0 - 7 }};",
        pushes("xs", &["5", "30", "10", "20"])
    );
    case("List.find 先頭の該当（重複あり）", "Int", &body, rows, bad);
    let body = format!(
        "{}  let ys = xs.map(|x| x * 2);\n  return ys.len() * 1000 + ys.sum();",
        pushes("xs", &["1", "2", "3"])
    );
    case("List.map の長さと総和", "Int", &body, rows, bad);
}

fn string_cases(rows: &mut Vec<String>, bad: &mut Vec<String>) {
    // `trim`: 結果の byte_len*1000 + char_count。
    let trims: [(&str, &str); 14] = [
        ("空", ""),
        ("ASCII 空白のみ", "  \\t\\r\\n  "),
        ("両端の空白", "  ab  "),
        ("内側の空白は残す", " a b "),
        ("U+3000 全角空白", "\\u{3000}x\\u{3000}"),
        ("U+00A0 NBSP", "\\u{a0}x\\u{a0}"),
        ("U+0085 NEL", "\\u{85}x\\u{85}"),
        (
            "U+000B 垂直タブ・U+000C 改ページ",
            "\\u{b}\\u{c}x\\u{c}\\u{b}",
        ),
        ("U+200B ゼロ幅空白(空白でない)", "\\u{200b}x\\u{200b}"),
        ("U+FEFF BOM(空白でない)", "\\u{feff}x"),
        ("U+2028・U+2029", "\\u{2028}x\\u{2029}"),
        ("U+180E(空白でない)", "\\u{180e}x"),
        ("U+001C〜U+001F", "\\u{1c}\\u{1d}\\u{1e}\\u{1f}x"),
        ("結合文字は残す", " e\\u{301} "),
    ];
    for (name, s) in trims {
        let body =
            format!("  let t = \"{s}\".trim();\n  return t.byte_len() * 1000 + t.char_count();");
        case(&format!("String.trim {name}"), "Int", &body, rows, bad);
    }
    // `lines`: 行数*10000 + 最初の行の byte_len*100 + 最後の行の byte_len。
    let lines: [(&str, &str); 12] = [
        ("空", ""),
        ("改行だけ", "\\n"),
        ("末尾の改行なし", "a\\nb"),
        ("末尾に改行", "a\\nb\\n"),
        ("末尾に 2 つの改行", "a\\nb\\n\\n"),
        ("CRLF", "a\\r\\nb\\r\\n"),
        ("単独の CR", "a\\rb"),
        ("CR だけ", "\\r"),
        ("先頭の空行", "\\na"),
        ("連続する空行", "a\\n\\n\\nb"),
        ("U+0085・U+2028 は行区切りでない", "a\\u{85}b\\u{2028}c"),
        ("CRLF と LF の混在、末尾 CR", "a\\r\\nb\\nc\\r"),
    ];
    for (name, s) in lines {
        let body = format!(
            "  let ls = \"{s}\".lines();\n  let n = ls.len();\n  let first = match ls.get(0) {{ Some(l) => l.byte_len(), None => 0 - 1 }};\n  let last = match ls.get(n - 1) {{ Some(l) => l.byte_len(), None => 0 - 1 }};\n  return n * 10000 + first * 100 + last;"
        );
        case(&format!("String.lines {name}"), "Int", &body, rows, bad);
    }
    // `parse_int`: Ok(v) は v、Err は -1000000。
    let parses: [(&str, &str); 28] = [
        ("0", "0"),
        ("-0", "-0"),
        ("+5", "+5"),
        ("先頭に空白", " 5"),
        ("末尾に空白", "5 "),
        ("空", ""),
        ("符号だけ -", "-"),
        ("符号だけ +", "+"),
        ("i64 最大", "9223372036854775807"),
        ("i64 最大 + 1", "9223372036854775808"),
        ("i64 最小", "-9223372036854775808"),
        ("i64 最小 - 1", "-9223372036854775809"),
        ("先頭のゼロ", "007"),
        ("先頭のゼロ（巨大）", "0000000000000000000000000000009"),
        ("20 桁超", "123456789012345678901234567890"),
        ("16 進", "0x10"),
        ("2 進", "0b11"),
        ("桁区切り", "1_000"),
        ("小数点", "1.0"),
        ("指数", "1e3"),
        ("二重の符号", "--5"),
        ("符号の後に空白", "- 5"),
        ("全角数字", "１２"),
        ("アラビア・インド数字", "\\u{663}"),
        ("改行を含む", "5\\n"),
        ("NUL を含む", "5\\u{0}"),
        ("負の先頭のゼロ", "-007"),
        ("プラスの先頭のゼロ", "+007"),
    ];
    for (name, s) in parses {
        let body =
            format!("  return match \"{s}\".parse_int() {{ Ok(v) => v, Err(e) => 0 - 1000000 }};");
        case(&format!("String.parse_int {name}"), "Int", &body, rows, bad);
    }
    // 文字数・バイト数・空判定・as_bytes。
    let counts: [(&str, &str); 9] = [
        ("空", ""),
        ("ASCII", "abc"),
        ("2 バイト", "é"),
        ("結合文字", "e\\u{301}"),
        ("3 バイト", "日本語"),
        ("4 バイト(絵文字)", "😀"),
        ("ZWJ 列", "👨\\u{200d}👩\\u{200d}👧"),
        ("NUL を含む", "a\\u{0}b"),
        ("最大のスカラー値", "\\u{10ffff}"),
    ];
    for (name, s) in counts {
        let body = format!(
            "  let s = \"{s}\";\n  let b = s.as_bytes();\n  return s.char_count() * 100000 + s.byte_len() * 1000 + b.byte_len() * 10 + (match s.is_empty() {{ true => 1, false => 0 }});"
        );
        case(
            &format!("String.char_count/byte_len/as_bytes {name}"),
            "Int",
            &body,
            rows,
            bad,
        );
    }
    // 比較（`==`）。`String` に `+` は無い。正規化の違う列（é と e+U+0301）は等しくない。
    let body = "  let a = \"é\";\n  let b = \"e\\u{301}\";\n  return (match a == b { true => 1, false => 0 }) * 10 + (match a == a { true => 1, false => 0 });".to_string();
    case("String == 正規化の違う列", "Int", &body, rows, bad);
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
fn list_get_and_get_mut_agree() {
    report("get", get_cases);
}

#[test]
fn list_sum_agrees() {
    report("sum", sum_cases);
}

#[test]
fn list_min_and_max_agree() {
    report("min/max", minmax_cases);
}

#[test]
fn list_by_find_and_map_agree() {
    report("by/find/map", by_cases);
}

#[test]
fn string_methods_agree() {
    report("string", string_cases);
}
