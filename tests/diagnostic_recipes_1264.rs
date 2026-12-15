//! 改善ロードマップ U2-2（Issue #1264）: 診断から関連レシピ識別子への導線（`recipes` 欄）。
//! 方針は ADR 0019 の追記「診断から関連レシピ識別子への導線（U2-2）」。検査は緩めない（拒否される入力は同じく拒否される）。
//!
//! - 各レシピの「よくある誤り」の例で、`recipe.json` の `mistakes` が指すレシピ識別子が返る（対応が正本どおり）。
//! - 効果の誤りは、書き漏れた効果で絞られる。同じコードが複数レシピに現れるときは、該当を全て識別子の昇順で返す。
//! - 対応の無い診断・読めないファイルでは空。複数診断（U1-4）の各件にも欄が付く。通る入力は診断が無い。
//! - 対応表（`src/diag_recipes.rs`）が `recipe.json` と一致すること、識別子が登録簿で `active` であることは
//!   `scripts/recipes.py check`（試験 `recipes_1260`）が見る。ここでも登録簿との一致を確かめる。

use sigil::json::{parse, Value};
use std::path::{Path, PathBuf};
use std::process::Command;

const SIGIL: &str = env!("CARGO_BIN_EXE_sigil");

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn tmp(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sigil_u22_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("app")).unwrap();
    d
}

/// `check --json` を実行して (終了コード, JSON) を返す。
fn check_json(dir: &Path, root_dir: &Path, file: &Path) -> (i32, Value) {
    let o = Command::new(SIGIL)
        .current_dir(dir)
        .args(["check", "--json", "--root"])
        .arg(root_dir)
        .arg(file)
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&o.stdout).into_owned();
    (o.status.code().unwrap(), parse(&out).expect(&out))
}

fn recipes_of(d: &Value) -> Vec<String> {
    d.get("recipes")
        .and_then(Value::as_array)
        .expect("診断に recipes 欄が無い")
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect()
}

fn diagnostics(v: &Value) -> &[Value] {
    v.get("diagnostics").unwrap().as_array().unwrap()
}

fn read_json(rel: &str) -> Value {
    let p = root().join(rel);
    parse(&std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{rel}: {e}")))
        .unwrap_or_else(|e| panic!("{rel}: {e:?}"))
}

/// 全レシピの「よくある誤り」: (レシピ識別子, 例のディレクトリ, 診断コード, `kind`)。
fn all_mistakes() -> Vec<(String, PathBuf, String, String)> {
    let mut out = Vec::new();
    let mut dirs: Vec<_> = std::fs::read_dir(root().join("docs/recipes"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.join("recipe.json").is_file())
        .collect();
    dirs.sort();
    for d in dirs {
        let r = read_json(&format!(
            "docs/recipes/{}/recipe.json",
            d.file_name().unwrap().to_str().unwrap()
        ));
        let id = r.get("id").unwrap().as_str().unwrap().to_string();
        for m in r.get("mistakes").unwrap().as_array().unwrap() {
            out.push((
                id.clone(),
                d.join(m.get("dir").unwrap().as_str().unwrap()),
                m.get("code").unwrap().as_str().unwrap().to_string(),
                m.get("kind").unwrap().as_str().unwrap().to_string(),
            ));
        }
    }
    out
}

#[test]
fn every_recipe_mistake_returns_its_recipe_id() {
    let ms = all_mistakes();
    assert!(ms.len() >= 10, "よくある誤りの例が少なすぎる: {}", ms.len());
    for (id, dir, code, kind) in ms {
        let (rc, v) = check_json(&dir, &dir, &dir.join("main.sigil"));
        assert_eq!(rc, 1, "{}", dir.display());
        let d = &diagnostics(&v)[0];
        assert_eq!(d.get("code").unwrap().as_str(), Some(code.as_str()));
        assert_eq!(d.get("kind").unwrap().as_str(), Some(kind.as_str()));
        let rs = recipes_of(d);
        assert!(
            rs.contains(&id),
            "{} の診断 {code}/{kind} に {id} が結ばれていない: {rs:?}",
            dir.display()
        );
        // 昇順・重複なし。
        let mut sorted = rs.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(rs, sorted);
    }
}

#[test]
fn effect_errors_are_narrowed_by_the_missing_effect() {
    // 同じ E3082（EffectMissing）でも、書き漏れた効果の違うレシピだけに絞られる。
    for (rel, want) in [
        ("stdin-sum/mistakes/missing-effect", "recipe.stdin-sum"),
        ("env-args/mistakes/missing-env", "recipe.env-args"),
        (
            "file-trim-lines/mistakes/missing-fs",
            "recipe.file-trim-lines",
        ),
    ] {
        let dir = root().join("docs/recipes").join(rel);
        let (_, v) = check_json(&dir, &dir, &dir.join("main.sigil"));
        let d = &diagnostics(&v)[0];
        assert_eq!(d.get("code").unwrap().as_str(), Some("E3082"));
        assert_eq!(recipes_of(d), [want], "{rel}");
    }
}

#[test]
fn a_code_in_several_recipes_returns_all_of_them_in_order() {
    // E3034（NoSuchMember）は、受け手の型を構造化して持たないので、コードと kind で結ぶ全レシピを返す。
    let dir = root().join("docs/recipes/join-text/mistakes/int-to-string");
    let (_, v) = check_json(&dir, &dir, &dir.join("main.sigil"));
    assert_eq!(
        recipes_of(&diagnostics(&v)[0]),
        ["recipe.join-text", "recipe.stdin-sum"]
    );
}

fn app(tag: &str, src: &str) -> (i32, Value) {
    let d = tmp(tag);
    std::fs::write(d.join("app/t.sigil"), src).unwrap();
    let r = check_json(&d, Path::new("."), Path::new("app/t.sigil"));
    let _ = std::fs::remove_dir_all(&d);
    r
}

const HEAD: &str = "  intent \"試験\"\n  requires none\n  ensures none\n";

fn module(items: &str) -> String {
    format!("module app.t\n  targets server\n  trust none\n\n{items}")
}

#[test]
fn unmapped_diagnostics_have_an_empty_list() {
    // 対応が無いコード（未知の名前 E3002）は空。推測で識別子を出さない。
    let (rc, v) = app(
        "unmapped",
        &module(&format!(
            "fn a() -> Int\n{HEAD}  effects none\n{{\n  return zz;\n}}\n"
        )),
    );
    assert_eq!(rc, 1);
    let d = &diagnostics(&v)[0];
    assert_eq!(d.get("code").unwrap().as_str(), Some("E3002"));
    assert!(recipes_of(d).is_empty());
}

#[test]
fn a_read_error_has_the_field_and_it_is_empty() {
    let d = tmp("read");
    let (rc, v) = check_json(&d, Path::new("."), Path::new("app/missing.sigil"));
    let _ = std::fs::remove_dir_all(&d);
    assert_eq!(rc, 1);
    let diag = &diagnostics(&v)[0];
    assert_eq!(diag.get("kind").unwrap().as_str(), Some("ReadError"));
    assert!(recipes_of(diag).is_empty());
}

#[test]
fn every_diagnostic_of_a_multi_error_file_has_the_field() {
    // U1-4: 独立な宣言の誤りが複数返るとき、各件が自分のコードで結ばれる（E3082 は絞られ、E3002 は空）。
    let src = module(&format!(
        "fn a() -> Int\n{HEAD}  effects none\n{{\n  console.log(&\"hi\");\n  return 1;\n}}\n\nfn b() -> Int\n{HEAD}  effects none\n{{\n  return zz;\n}}\n"
    ));
    let (rc, v) = app("multi", &src);
    assert_eq!(rc, 1);
    let ds = diagnostics(&v);
    assert_eq!(ds.len(), 2);
    assert_eq!(ds[0].get("code").unwrap().as_str(), Some("E3082"));
    assert_eq!(recipes_of(&ds[0]), ["recipe.stdin-sum"]);
    assert_eq!(ds[1].get("code").unwrap().as_str(), Some("E3002"));
    assert!(recipes_of(&ds[1]).is_empty());
}

#[test]
fn a_passing_input_has_no_diagnostics() {
    let (rc, v) = app(
        "pass",
        &module(&format!(
            "fn a() -> Int\n{HEAD}  effects none\n{{\n  return 1;\n}}\n"
        )),
    );
    assert_eq!(rc, 0);
    assert!(diagnostics(&v).is_empty());
}

#[test]
fn linked_ids_exist_and_are_active_in_the_registry() {
    let reg = read_json("docs/recipes/ids.json");
    let active: Vec<&str> = reg
        .get("ids")
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e.get("status").unwrap().as_str() == Some("active"))
        .map(|e| e.get("id").unwrap().as_str().unwrap())
        .collect();
    for (id, ..) in all_mistakes() {
        assert!(
            active.contains(&id.as_str()),
            "{id} が登録簿で active でない"
        );
    }
    // 対応表の識別子も、全て active（`LINKS` は recipe.json から生成される）。
    for l in sigil::diag_recipes::LINKS {
        assert!(
            active.contains(&l.recipe),
            "{} が登録簿で active でない",
            l.recipe
        );
    }
}

/// 意図的に対応を壊すと落ちる: 対応表と食い違う例（どのレシピの誤りでもない診断）は結ばれない。
#[test]
fn recipes_for_does_not_invent_links() {
    use sigil::diag_recipes::recipes_for;
    assert!(recipes_for("E3002", "UnknownName", &[]).is_empty());
    // コードは同じでも kind が違えば結ばない。
    assert!(recipes_for("E3082", "EffectExtra", &["console".into()]).is_empty());
    // 効果で絞る: `net` を書き漏らした EffectMissing に結ぶレシピは無い。
    assert!(recipes_for("E3082", "EffectMissing", &["net.client".into()]).is_empty());
    // カテゴリ（fs）は fs.read・fs.write に当たる。名前の途中までの一致（`f`）は当たらない。
    assert_eq!(
        recipes_for("E3082", "EffectMissing", &["fs.read".into()]),
        ["recipe.file-trim-lines"]
    );
    assert!(recipes_for("E3082", "EffectMissing", &["f".into()]).is_empty());
}
