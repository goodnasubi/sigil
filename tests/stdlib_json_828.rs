//! std.json.stringify の重複キー検出の回帰試験（#828）。

mod common;

use sigil::exec::Arg;
use std::fmt::Write as _;

const SOURCE: &str = r#"
module app.main
  targets server
  trust none

fn make_key(n: Int) -> String
  intent "非負整数から key<n> の文字列を作る"
  requires none
  ensures none
  effects none
{
  let mut out = "key".as_bytes();
  let mut digits = Bytes.new();
  let mut x = n;
  if x == 0 {
    digits.push(48);
  }
  while x > 0 {
    digits.push(48 + x % 10);
    x = x / 10;
  }
  let mut i = digits.byte_len();
  while i > 0 {
    i = i - 1;
    out.push(digits.get(i).unwrap_or(48));
  }
  return out.to_string_utf8().unwrap_or("");
}

pub fn valid_scoped() -> Result<String, Int>
  intent "接頭辞キー・空キー・入れ子での同名キーの直列化順を確認する"
  requires none
  ensures none
  effects none
{
  // {"prefix":1,"pre":{"pre":2},"":{"prefix":3}}
  let mut nodes = List.new();
  nodes.push(JsonNode.Int(1));
  nodes.push(JsonNode.Int(2));
  let mut inner1 = List.new();
  inner1.push(JsonField.new("pre", 1));
  nodes.push(JsonNode.Object(inner1));
  nodes.push(JsonNode.Int(3));
  let mut inner2 = List.new();
  inner2.push(JsonField.new("prefix", 3));
  nodes.push(JsonNode.Object(inner2));
  let mut root_fields = List.new();
  root_fields.push(JsonField.new("prefix", 0));
  root_fields.push(JsonField.new("pre", 2));
  root_fields.push(JsonField.new("", 4));
  nodes.push(JsonNode.Object(root_fields));
  let value = JsonValue.new(nodes, 5);
  let bytes = json.stringify(&value)?;
  return Ok(bytes.to_string_utf8().unwrap_or(""));
}

pub fn duplicate_key() -> Result<String, Int>
  intent "同一オブジェクト内の重複キーが400で拒否されることを確認する"
  requires none
  ensures none
  effects none
{
  // {"pre":1,"prefix":2,"nested":{"pre":3},"pre":4}
  let mut nodes = List.new();
  nodes.push(JsonNode.Int(1));
  nodes.push(JsonNode.Int(2));
  nodes.push(JsonNode.Int(3));
  let mut nested = List.new();
  nested.push(JsonField.new("pre", 2));
  nodes.push(JsonNode.Object(nested));
  nodes.push(JsonNode.Int(4));
  let mut root_fields = List.new();
  root_fields.push(JsonField.new("pre", 0));
  root_fields.push(JsonField.new("prefix", 1));
  root_fields.push(JsonField.new("nested", 3));
  root_fields.push(JsonField.new("pre", 4));
  nodes.push(JsonNode.Object(root_fields));
  let value = JsonValue.new(nodes, 5);
  let bytes = json.stringify(&value)?;
  return Ok(bytes.to_string_utf8().unwrap_or(""));
}

pub fn duplicate_empty_key() -> Result<String, Int>
  intent "同一オブジェクト内の空キー重複が400で拒否されることを確認する"
  requires none
  ensures none
  effects none
{
  // {"":1,"a":2,"":3}
  let mut nodes = List.new();
  nodes.push(JsonNode.Int(1));
  nodes.push(JsonNode.Int(2));
  nodes.push(JsonNode.Int(3));
  let mut root_fields = List.new();
  root_fields.push(JsonField.new("", 0));
  root_fields.push(JsonField.new("a", 1));
  root_fields.push(JsonField.new("", 2));
  nodes.push(JsonNode.Object(root_fields));
  let value = JsonValue.new(nodes, 3);
  let bytes = json.stringify(&value)?;
  return Ok(bytes.to_string_utf8().unwrap_or(""));
}

pub fn control_chars() -> Result<String, Int>
  intent "制御文字（lo < 10 と lo >= 10 の双方）・引用符・逆斜線を含むキーと文字列値の直列化を確認する"
  requires none
  ensures none
  effects none
{
  let mut k1 = Bytes.new();
  k1.push(0);
  k1.push(9);
  k1.push(10);
  k1.push(15);

  let mut v1 = Bytes.new();
  v1.push(16);
  v1.push(25);
  v1.push(26);
  v1.push(31);
  v1.push(32);

  let mut k2 = Bytes.new();
  k2.push(10);
  k2.push(31);
  k2.push(34);
  k2.push(92);

  let mut v2 = Bytes.new();
  v2.push(11);
  v2.push(12);
  v2.push(13);
  v2.push(14);
  v2.push(27);
  v2.push(28);
  v2.push(29);
  v2.push(30);
  v2.push(34);
  v2.push(92);

  let mut nodes = List.new();
  nodes.push(JsonNode.Str(v1.to_string_utf8().unwrap_or("")));
  nodes.push(JsonNode.Str(v2.to_string_utf8().unwrap_or("")));
  let mut root_fields = List.new();
  root_fields.push(JsonField.new(k1.to_string_utf8().unwrap_or(""), 0));
  root_fields.push(JsonField.new(k2.to_string_utf8().unwrap_or(""), 1));
  nodes.push(JsonNode.Object(root_fields));
  let value = JsonValue.new(nodes, 2);
  let bytes = json.stringify(&value)?;
  return Ok(bytes.to_string_utf8().unwrap_or(""));
}

pub fn duplicate_control_char_key() -> Result<String, Int>
  intent "制御文字を含む重複キーが400で拒否されることを確認する"
  requires none
  ensures none
  effects none
{
  let mut k1 = Bytes.new();
  k1.push(10);
  k1.push(31);
  let mut k2 = Bytes.new();
  k2.push(10);
  k2.push(31);

  let mut nodes = List.new();
  nodes.push(JsonNode.Int(1));
  nodes.push(JsonNode.Int(2));
  let mut root_fields = List.new();
  root_fields.push(JsonField.new(k1.to_string_utf8().unwrap_or(""), 0));
  root_fields.push(JsonField.new(k2.to_string_utf8().unwrap_or(""), 1));
  nodes.push(JsonNode.Object(root_fields));
  let value = JsonValue.new(nodes, 2);
  let bytes = json.stringify(&value)?;
  return Ok(bytes.to_string_utf8().unwrap_or(""));
}

pub fn measure(out_path: Path, count: Int, expected_len: Int) -> Int
  intent "大きなオブジェクトの直列化にかかった時間をナノ秒で返し、出力をファイルへ書く"
  requires none
  ensures none
  effects clock, fs.write
{
  let mut nodes = List.new();
  let mut fields = List.new();
  let mut i = 0;
  while i < count {
    let idx = nodes.len();
    nodes.push(JsonNode.Int(i));
    fields.push(JsonField.new(make_key(i), idx));
    i = i + 1;
  }
  let root = nodes.len();
  nodes.push(JsonNode.Object(fields));
  let value = JsonValue.new(nodes, root);

  let start = clock.monotonic_nanos().unwrap_or(-1);
  let encoded = json.stringify(&value);
  let end = clock.monotonic_nanos().unwrap_or(-1);
  if start < 0 || end < start {
    return -1;
  }
  match encoded {
    Ok(bytes) => {
      if bytes.byte_len() != expected_len {
        return -2;
      }
      match fs.write_bytes(&out_path, &bytes, expected_len) {
        Ok(_) => {
          return end - start;
        }
        Err(_) => {
          return -4;
        }
      }
    }
    Err(code) => {
      return -code;
    }
  }
  return -3;
}
"#;

#[test]
fn keys_are_scoped_to_each_object_and_keep_input_order() {
    let expected = r#"{"prefix":1,"pre":{"pre":2},"":{"prefix":3}}"#;
    let got = common::run(SOURCE, "valid_scoped", &[]).unwrap();
    assert_eq!(got.value, format!("Ok({expected:?})"));

    let got = common::run(SOURCE, "duplicate_key", &[]).unwrap();
    assert_eq!(got.value, "Err(400)");

    let got = common::run(SOURCE, "duplicate_empty_key", &[]).unwrap();
    assert_eq!(got.value, "Err(400)");
}

#[test]
fn escapes_control_chars_in_keys_and_string_values() {
    let expected = concat!(
        r#"{"\u0000\u0009\u000a\u000f":"\u0010\u0019\u001a\u001f ","#,
        r#""\u000a\u001f\"\\":"\u000b\u000c\u000d\u000e\u001b\u001c\u001d\u001e\"\\"}"#,
    );
    let got = common::run(SOURCE, "control_chars", &[]).unwrap();
    assert_eq!(got.value, format!("Ok({expected:?})"));

    let got = common::run(SOURCE, "duplicate_control_char_key", &[]).unwrap();
    assert_eq!(got.value, "Err(400)");
}

#[test]
fn stringifies_object_with_twenty_thousand_keys_without_quadratic_scan() {
    const MEMBERS: i64 = 20_000;
    let mut expected = String::from("{");
    for i in 0..MEMBERS {
        if i > 0 {
            expected.push(',');
        }
        write!(expected, r#""key{i}":{i}"#).unwrap();
    }
    expected.push('}');
    let expected_len = expected.len() as i64;

    let dir = common::native::scratch("stdlib-json-828");
    let out_path = dir.join("out.json");
    let exe = dir.join("measure");
    sigil::verify::verify_sources(&[SOURCE], "measure").unwrap();
    common::native::try_build(&[SOURCE], "measure", &exe, false).unwrap();
    let result = common::native::exec(
        &exe,
        &[
            Arg::Str(out_path.to_str().unwrap().into()),
            Arg::Int(MEMBERS),
            Arg::Int(expected_len),
        ],
    );
    let actual = std::fs::read_to_string(&out_path);
    std::fs::remove_dir_all(dir).unwrap();

    assert_eq!(result.code, Some(0), "{}", result.stderr);
    let nanos: i64 = result.stdout.trim().parse().unwrap();
    assert!(nanos >= 0, "直列化または時刻計測に失敗: {nanos}");
    assert_eq!(
        actual.unwrap(),
        expected,
        "2万メンバーの直列化結果が期待文字列と一致しない"
    );
    eprintln!("std json.stringify ({MEMBERS} メンバー): {nanos} ns");
    // 目標は1秒。CI での並行実行による変動を見込み、Issue #828 の上限目安を適用する。
    assert!(nanos <= 5_000_000_000, "直列化が5秒を超えた: {nanos} ns");
}
