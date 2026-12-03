//! std.json の重複キー検出の回帰試験（#823）。

mod common;

use sigil::exec::Arg;
use std::fmt::Write as _;

const SOURCE: &str = r#"
module app.main
  targets server
  trust none

pub fn roundtrip(input: String) -> Result<String, Int>
  intent "キーのスコープと出力順を確認する"
  requires none
  ensures none
  effects none
{
  let value = json.parse(&input.as_bytes())?;
  let bytes = json.stringify(&value).map_err(|code| -code)?;
  return Ok(bytes.to_string_utf8().unwrap_or(""));
}

pub fn measure(p: Path, expected: Int) -> Int
  intent "大きなオブジェクトの解析にかかった時間をナノ秒で返す"
  requires none
  ensures none
  effects clock, fs.read
{
  let text = fs.read(&p).unwrap_or("");
  let input = text.as_bytes();
  let start = clock.monotonic_nanos().unwrap_or(-1);
  let parsed = json.parse(&input);
  let end = clock.monotonic_nanos().unwrap_or(-1);
  if start < 0 || end < start {
    return -1;
  }
  match parsed {
    Ok(value) => {
      let nodes = value.nodes();
      match nodes.get(value.root()) {
        Some(node) => {
          match node {
            JsonNode.Object(fields) => {
              if fields.len() == expected {
                return end - start;
              }
            }
            _ => {}
          }
        }
        None => {}
      }
      return -2;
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
    let input = r#"{"prefix":1,"pre":{"pre":2},"":{"prefix":3}}"#;
    let got = common::run(SOURCE, "roundtrip", &[Arg::Str(input.into())]).unwrap();
    assert_eq!(got.value, format!("Ok({input:?})"));

    let duplicate = r#"{"pre":1,"prefix":2,"nested":{"pre":3},"pr\u0065":4}"#;
    let got = common::run(SOURCE, "roundtrip", &[Arg::Str(duplicate.into())]).unwrap();
    assert_eq!(got.value, "Err(400)");
}

#[test]
fn parses_object_with_twenty_thousand_keys_without_quadratic_scan() {
    const MEMBERS: i64 = 20_000;
    let mut input = String::from("{");
    for i in 0..MEMBERS {
        if i > 0 {
            input.push(',');
        }
        write!(input, r#""key{i}":{i}"#).unwrap();
    }
    input.push('}');

    let dir = common::native::scratch("stdlib-json-823");
    let path = dir.join("object.json");
    std::fs::write(&path, input).unwrap();
    let exe = dir.join("measure");
    sigil::verify::verify_sources(&[SOURCE], "measure").unwrap();
    common::native::try_build(&[SOURCE], "measure", &exe, false).unwrap();
    let result = common::native::exec(
        &exe,
        &[Arg::Str(path.to_str().unwrap().into()), Arg::Int(MEMBERS)],
    );
    std::fs::remove_dir_all(dir).unwrap();

    assert_eq!(result.code, Some(0), "{}", result.stderr);
    let nanos: i64 = result.stdout.trim().parse().unwrap();
    assert!(nanos >= 0, "解析または時刻計測に失敗: {nanos}");
    eprintln!("std json.parse ({MEMBERS} メンバー): {nanos} ns");
    // 目標は1秒。CI での並行実行による変動を見込み、Issue #823 の上限目安を適用する。
    assert!(nanos <= 5_000_000_000, "解析が5秒を超えた: {nanos} ns");
}
