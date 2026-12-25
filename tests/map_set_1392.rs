//! 文字列キーの対応表 `Map<V>` と文字列の集合 `Set`（#1392、ADR 0107）。
//! common::run で SIR を検証し、評価器とネイティブの実行結果を比較する。

mod common;

fn program(body: &str) -> String {
    format!(
        r#"module m.a
  targets server
  trust none

fn run() -> Int
  intent "対応表と集合の結果と戻り値を確認する"
  requires none
  ensures none
  effects none
{{
{body}
  return 0;
}}
"#
    )
}

fn check(body: &str) {
    let src = program(body);
    let result = common::run(&src, "run", &[]).unwrap_or_else(|e| panic!("{e}\n{src}"));
    assert_eq!(result.value, "0", "{src}");
}

#[test]
fn map_empty_and_absent_keys() {
    // 空の対応表と不在キー: 件数 0・取得と削除は None・存在確認は false・列挙は空。
    check(
        r#"
  let mut m: Map<Int> = Map.new();
  if m.len() != 0 || !m.is_empty() { return 1; }
  if m.get(&"a").is_some() || m.remove(&"a").is_some() { return 2; }
  if m.contains_key(&"a") || m.contains_key(&"") { return 3; }
  if m.keys().len() != 0 || m.values().len() != 0 { return 4; }
  if m.len() != 0 { return 5; }
"#,
    );
}

#[test]
fn map_insert_get_overwrite_and_return_values() {
    // 新規は true・既存キーの上書きは false（件数・位置は変わらず、値だけ置き換わる）。
    check(
        r#"
  let mut m = Map.new();
  if !m.insert("a", 1) { return 1; }
  if !m.insert("b", 2) { return 2; }
  if m.insert("a", 10) { return 3; }
  if m.len() != 2 || m.is_empty() { return 4; }
  if m.get(&"a").unwrap_or(0) != 10 || m.get(&"b").unwrap_or(0) != 2 { return 5; }
  if !m.contains_key(&"a") || !m.contains_key(&"b") || m.contains_key(&"c") { return 6; }
  if m.get(&"c").is_some() { return 7; }
  let ks = m.keys();
  if ks.join(&",") != "a,b" { return 8; }
  let vs = m.values();
  if vs.len() != 2 || vs.get(0).map(|v| v + 0).unwrap_or(0) != 10 { return 9; }
"#,
    );
}

#[test]
fn map_remove_keeps_order_and_returns_old_value() {
    // 削除は元の値を返し、残りの順序は変えない。最後の 1 件の削除で空に戻り、同じキーを再度加えると末尾になる。
    check(
        r#"
  let mut m = Map.new();
  m.insert("x", 1);
  m.insert("y", 2);
  m.insert("z", 3);
  if m.remove(&"y").unwrap_or(0) != 2 { return 1; }
  if m.remove(&"y").is_some() { return 2; }
  if m.keys().join(&",") != "x,z" || m.len() != 2 { return 3; }
  if m.remove(&"x").unwrap_or(0) != 1 { return 4; }
  if m.remove(&"z").unwrap_or(0) != 3 { return 5; }
  if !m.is_empty() || m.keys().len() != 0 || m.contains_key(&"x") { return 6; }
  if !m.insert("y", 9) || !m.insert("x", 8) { return 7; }
  if m.keys().join(&",") != "y,x" { return 8; }
"#,
    );
}

#[test]
fn map_string_values_and_empty_key() {
    // 値が文字列（所有する値）でも動く。空文字列のキーは普通のキー。キーは大文字小文字・前後の空白を区別する。
    check(
        r#"
  let mut m = Map.new();
  if !m.insert("color", "red") || !m.insert("", "empty") || !m.insert("Color", "blue") || !m.insert("color ", "pad") { return 1; }
  if m.len() != 4 { return 2; }
  if m.get(&"color").unwrap_or("?") != "red" { return 3; }
  if m.get(&"").unwrap_or("?") != "empty" { return 4; }
  if m.get(&"Color").unwrap_or("?") != "blue" || m.get(&"color ").unwrap_or("?") != "pad" { return 5; }
  if m.insert("color", "green") { return 6; }
  if m.get(&"color").unwrap_or("?") != "green" { return 7; }
  if m.remove(&"").unwrap_or("?") != "empty" { return 8; }
  if m.keys().join(&",") != "color,Color,color " { return 9; }
  let vs = m.values();
  if vs.join(&",") != "green,blue,pad" { return 10; }
"#,
    );
}

#[test]
fn map_values_are_independent_copies() {
    // get / keys / values は複製を返すので、取り出した後に対応表を変えても取り出した値は変わらない。
    check(
        r#"
  let mut m = Map.new();
  m.insert("k", "v1");
  let got = m.get(&"k").unwrap_or("?");
  let ks = m.keys();
  m.insert("k", "v2");
  m.insert("j", "v3");
  if got != "v1" { return 1; }
  if ks.join(&",") != "k" { return 2; }
  if m.get(&"k").unwrap_or("?") != "v2" { return 3; }
"#,
    );
}

#[test]
fn map_many_entries() {
    // 多数のキー（100 件）の挿入・上書き・削除・列挙の順序。
    check(
        r#"
  let mut m = Map.new();
  let mut i = 0;
  while i < 100 {
    if !m.insert(i.to_string(), i * 2) { return 1; }
    i = i + 1;
  }
  if m.len() != 100 { return 2; }
  i = 0;
  while i < 100 {
    if m.get(&i.to_string()).unwrap_or(-1) != i * 2 { return 3; }
    if m.insert(i.to_string(), i * 3) { return 4; }
    i = i + 2;
  }
  if m.len() != 100 { return 5; }
  i = 1;
  while i < 100 {
    if m.remove(&i.to_string()).unwrap_or(-1) != i * 2 { return 6; }
    i = i + 2;
  }
  if m.len() != 50 { return 7; }
  let ks = m.keys();
  let vs = m.values();
  let mut j = 0;
  while j < 50 {
    let k = j * 2;
    if ks.get(j).map(|s| s.byte_len()).unwrap_or(0) != k.to_string().byte_len() { return 8; }
    if vs.get(j).map(|v| v + 0).unwrap_or(-1) != k * 3 { return 9; }
    j = j + 1;
  }
"#,
    );
}

#[test]
fn set_empty_add_contains_remove() {
    // 空の集合・重複の追加（false で変わらない）・不在の削除（false）・最後の 1 件の削除・加えた順の列挙。
    check(
        r#"
  let mut s = Set.new();
  if s.len() != 0 || !s.is_empty() || s.contains(&"a") { return 1; }
  if s.remove(&"a") || s.to_list().len() != 0 { return 2; }
  if !s.add("a") || !s.add("b") || !s.add("") { return 3; }
  if s.add("a") || s.add("") { return 4; }
  if s.len() != 3 || s.is_empty() { return 5; }
  if !s.contains(&"a") || !s.contains(&"b") || !s.contains(&"") || s.contains(&"A") { return 6; }
  if s.to_list().join(&",") != "a,b," { return 7; }
  if !s.remove(&"b") || s.remove(&"b") { return 8; }
  if s.to_list().join(&",") != "a," || s.len() != 2 { return 9; }
  if !s.remove(&"a") || !s.remove(&"") { return 10; }
  if !s.is_empty() || s.len() != 0 || s.contains(&"a") { return 11; }
  if !s.add("z") || s.to_list().join(&",") != "z" { return 12; }
"#,
    );
}

#[test]
fn set_deduplicates_a_word_list() {
    // 利用の典型: 単語の列から重複を除く（初出の順を保つ）。
    check(
        r#"
  let words = "red,green,red,blue,green,red".split(&",");
  let mut seen = Set.new();
  let mut i = 0;
  while i < words.len() {
    match words.get(i) {
      Option.Some(w) => { seen.add(w.clone()); }
      Option.None => {}
    }
    i = i + 1;
  }
  if seen.len() != 3 || seen.to_list().join(&",") != "red,green,blue" { return 1; }
"#,
    );
}

#[test]
fn set_and_map_are_independent_values() {
    // 別々の Map / Set は互いに影響しない。値は移動で渡せる。
    check(
        r#"
  let mut a = Map.new();
  let mut b = Map.new();
  a.insert("k", 1);
  b.insert("k", 2);
  b.insert("only_b", 3);
  if a.get(&"k").unwrap_or(0) != 1 || a.len() != 1 { return 1; }
  if b.get(&"k").unwrap_or(0) != 2 || b.len() != 2 { return 2; }
  let mut s = Set.new();
  s.add("k");
  let t = s;
  if !t.contains(&"k") || t.len() != 1 { return 3; }
"#,
    );
}
