//! Issue #995（ADR 0085 決定 4 の H1）: `sigil check --json` の検査の種類ごとの状態（`checks`）。
//!
//! 成功時・型検査の失敗時・効果検査の失敗時・字句／構文の失敗時・読めないファイルで、`TypeCheck`・`EffectCheck`・
//! `ContractVerification` の状態を固定する。この試験の入力は契約を持つ項目が無いので、`ContractVerification` は `Unverified`（理由 `NoContracts`）または検査未完了の `Unverified`（段 2 の項目別の結果は `tests/check_contracts_1044.rs`）。
//! 既存の `format`・`ok`・`diagnostics`・終了コード・非 JSON の表示は変えない。

use sigil::json::{parse, Value};

fn root() -> String {
    std::env::temp_dir()
        .join(format!("sigil-h1-995-{}", std::process::id()))
        .to_string_lossy()
        .into_owned()
}

fn run(args: &[&str]) -> (i32, String, String) {
    let mut full: Vec<String> = vec!["check".into()];
    full.extend(args.iter().map(|a| a.to_string()));
    full.insert(1, "--root".into());
    full.insert(2, root());
    let o = std::process::Command::new(env!("CARGO_BIN_EXE_sigil"))
        .args(full)
        .output()
        .unwrap();
    (
        o.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&o.stdout).into_owned(),
        String::from_utf8_lossy(&o.stderr).into_owned(),
    )
}

fn write(name: &str, body: &str) -> String {
    let stem = name.trim_end_matches(".sigil");
    let dir = std::path::PathBuf::from(root()).join("m");
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(format!("x_{name}"));
    let src = format!(
        "module m.x_{stem}\n  targets server\n  trust none\n\nfn f(n: Int) -> Int\n  intent \"x\"\n  requires none\n  ensures none\n  effects none\n{{\n{body}\n}}\n"
    );
    std::fs::write(&p, src).unwrap();
    p.to_string_lossy().into_owned()
}

/// `(kind, status, reason があるか, diagnostic の添字)` の 3 件。
fn checks(v: &Value) -> Vec<(String, String, Option<String>, Option<i64>)> {
    v.get("checks")
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            (
                c.get("kind").unwrap().as_str().unwrap().to_string(),
                c.get("status").unwrap().as_str().unwrap().to_string(),
                c.get("reason").unwrap().as_str().map(String::from),
                c.get("diagnostic").unwrap().as_i64(),
            )
        })
        .collect()
}

fn json(path: &str) -> (i32, Value, String) {
    let (code, out, _) = run(&["--json", path]);
    (
        code,
        parse(&out).unwrap_or_else(|e| panic!("{e}\n{out}")),
        out,
    )
}

fn contract_is_unverified(cs: &[(String, String, Option<String>, Option<i64>)]) {
    let c = cs.iter().find(|c| c.0 == "ContractVerification").unwrap();
    assert_eq!(c.1, "Unverified");
    let reason = c.2.as_deref().expect("理由が要る");
    // 通ったファイルはこの試験の入力に契約が無いので `NoContracts`、通らなかったファイルは証明器にかけていない。
    assert!(
        reason.starts_with("NoContracts:")
            || (reason.contains("証明器にかけていない") && reason.contains("実行時に検査")),
        "{reason}"
    );
    assert_eq!(c.3, None);
}

#[test]
fn passing_file_has_type_and_effect_passed_and_contracts_unverified() {
    let p = write("ok.sigil", "  return n;");
    let (code, v, _) = json(&p);
    assert_eq!(code, 0);
    assert_eq!(v.get("format").unwrap().as_i64(), Some(1));
    assert_eq!(v.get("ok").unwrap().as_bool(), Some(true));
    assert_eq!(v.get("diagnostics").unwrap().as_array().unwrap().len(), 0);
    let cs = checks(&v);
    assert_eq!(
        cs.iter()
            .map(|c| (c.0.as_str(), c.1.as_str()))
            .collect::<Vec<_>>(),
        vec![
            ("TypeCheck", "Passed"),
            ("EffectCheck", "Passed"),
            ("ContractVerification", "Unverified")
        ]
    );
    assert!(cs[0].2.is_none() && cs[1].2.is_none());
    contract_is_unverified(&cs);
    for c in v.get("checks").unwrap().as_array().unwrap() {
        assert_eq!(c.get("file").unwrap().as_str(), Some(p.as_str()));
    }
}

#[test]
fn type_error_fails_type_check_and_leaves_effect_check_unverified() {
    let p = write("ty.sigil", "  return true;");
    let (code, v, _) = json(&p);
    assert_eq!(code, 1);
    assert_eq!(v.get("ok").unwrap().as_bool(), Some(false));
    let d = &v.get("diagnostics").unwrap().as_array().unwrap()[0];
    assert_eq!(d.get("kind").unwrap().as_str(), Some("TypeMismatch"));
    assert_eq!(d.get("phase").unwrap().as_str(), Some("check"));
    let cs = checks(&v);
    assert_eq!(
        (cs[0].0.as_str(), cs[0].1.as_str(), cs[0].3),
        ("TypeCheck", "Failed", Some(0))
    );
    assert_eq!(
        (cs[1].0.as_str(), cs[1].1.as_str(), cs[1].3),
        ("EffectCheck", "Unverified", Some(0))
    );
    assert!(cs[1].2.as_deref().unwrap().contains("型検査で失敗"));
    contract_is_unverified(&cs);
}

#[test]
fn effect_error_fails_effect_check_and_leaves_type_check_unverified() {
    // `effects none` の関数が、`state` を宣言した関数を呼ぶ（効果の宣言が足りない）。
    let p = write("eff.sigil", "  return g(n);");
    let src = std::fs::read_to_string(&p).unwrap();
    std::fs::write(
        &p,
        format!(
            "{src}\nfn g(n: Int) -> Int\n  intent \"x\"\n  requires none\n  ensures none\n  effects state\n{{\n  return n;\n}}\n"
        ),
    )
    .unwrap();
    let (code, v, out) = json(&p);
    assert_eq!(code, 1, "{out}");
    let d = &v.get("diagnostics").unwrap().as_array().unwrap()[0];
    assert_eq!(
        d.get("kind").unwrap().as_str(),
        Some("EffectMissing"),
        "{out}"
    );
    let cs = checks(&v);
    assert_eq!(
        (cs[1].0.as_str(), cs[1].1.as_str(), cs[1].3),
        ("EffectCheck", "Failed", Some(0))
    );
    assert_eq!(
        (cs[0].0.as_str(), cs[0].1.as_str(), cs[0].3),
        ("TypeCheck", "Unverified", Some(0))
    );
    assert!(cs[0].2.as_deref().unwrap().contains("効果検査で失敗"));
    contract_is_unverified(&cs);
}

#[test]
fn of_clause_error_is_an_effect_check_failure() {
    // `effects of(z)` の `z` が引数に無い（`OfNotParam`。効果の節の誤りで、型検査の失敗ではない）。
    let p = write("of.sigil", "  return n;");
    let src = std::fs::read_to_string(&p).unwrap();
    std::fs::write(&p, src.replacen("effects none", "effects of(z)", 1)).unwrap();
    let (code, v, out) = json(&p);
    assert_eq!(code, 1, "{out}");
    let d = &v.get("diagnostics").unwrap().as_array().unwrap()[0];
    assert_eq!(d.get("kind").unwrap().as_str(), Some("OfNotParam"), "{out}");
    assert_eq!(d.get("phase").unwrap().as_str(), Some("check"));
    let cs = checks(&v);
    assert_eq!(
        (cs[1].0.as_str(), cs[1].1.as_str(), cs[1].3),
        ("EffectCheck", "Failed", Some(0))
    );
    assert_eq!(
        (cs[0].0.as_str(), cs[0].1.as_str(), cs[0].3),
        ("TypeCheck", "Unverified", Some(0))
    );
    contract_is_unverified(&cs);
}

#[test]
fn lex_syntax_and_read_failures_verify_nothing() {
    let lex = write("lex.sigil", "\treturn n;");
    let syn = write("syn.sigil", "  return n");
    let missing = std::path::PathBuf::from(root())
        .join("m")
        .join("x_missing.sigil");
    let missing = missing.to_string_lossy().into_owned();
    let (code, out, _) = run(&["--json", &lex, &syn, &missing]);
    assert_eq!(code, 1);
    let v = parse(&out).unwrap();
    assert_eq!(v.get("diagnostics").unwrap().as_array().unwrap().len(), 3);
    let cs = checks(&v);
    assert_eq!(cs.len(), 9, "ファイルごとに 3 件");
    for (k, chunk) in cs.chunks(3).enumerate() {
        assert_eq!(
            (chunk[0].0.as_str(), chunk[0].1.as_str()),
            ("TypeCheck", "Unverified")
        );
        assert_eq!(
            (chunk[1].0.as_str(), chunk[1].1.as_str()),
            ("EffectCheck", "Unverified")
        );
        assert_eq!(chunk[0].3, Some(k as i64));
        assert!(chunk[0].2.is_some() && chunk[1].2.is_some());
        contract_is_unverified(chunk);
    }
}

#[test]
fn no_status_ever_claims_proof_and_json_flag_keeps_existing_behavior() {
    let ok = write("keep_ok.sigil", "  return n;");
    let bad = write("keep_bad.sigil", "  return true;");
    for p in [&ok, &bad] {
        let (code_j, out_j, err_j) = run(&["--json", p]);
        let (code, out, err) = run(&[p]);
        assert_eq!(code_j, code, "終了コードは変えない");
        assert_eq!(err_j, "");
        let v = parse(&out_j).unwrap();
        // 既存の欄（`format`・`ok`・`diagnostics`）はそのまま。
        assert_eq!(v.get("format").unwrap().as_i64(), Some(1));
        assert_eq!(v.get("ok").unwrap().as_bool(), Some(code == 0));
        // 非 JSON の表示は変わらない（成功は `<パス>: ok`、失敗は標準エラーに診断）。
        if code == 0 {
            assert_eq!(out, format!("{p}: ok\n"));
        } else {
            assert_eq!(out, "");
            assert!(err.starts_with(&format!("{p}:")), "{err}");
        }
        // 証明済みを表す語はどの状態にも現れない。
        for c in v.get("checks").unwrap().as_array().unwrap() {
            let s = c.get("status").unwrap().as_str().unwrap();
            assert!(["Passed", "Failed", "Unverified"].contains(&s), "{s}");
            if c.get("kind").unwrap().as_str() == Some("ContractVerification") {
                assert_eq!(s, "Unverified");
            }
        }
        assert!(!out_j.contains("\"Verified\"") && !out_j.contains("\"Proven\""));
    }
}
