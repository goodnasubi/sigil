//! Issue #825: 依存 1,024 件の証明 JSON の読み込み（`v.nodes()` 反復参照を含む）と
//! 大量 `List` clone / 小ブロック確保解放のネイティブ性能回帰試験。
//!
//! - 依存 1,024 件相当の JSON（各要素 4 文字列フィールド）を `json.parse` で読み、
//!   `v.nodes()` 経由で全 1,024 件の各フィールドを取り出す処理が、ネイティブ実行で
//!   60 秒以内に完走し、リーク（`sigil_blocks=0`）がないことを確かめる。
//! - `List<String>` の大量 `clone`（事前容量確保 `create_with_cap` とスラブキャッシュ経路）が
//!   リークなく高速に完走することを確かめる。

#[cfg(target_os = "linux")]
mod common;

#[cfg(target_os = "linux")]
mod linux {
    use std::time::{Duration, Instant};

    use super::common::native::{exec_env, scratch, try_build};

    fn live_line(stderr: &str) -> &str {
        stderr
            .lines()
            .find_map(|l| l.strip_prefix("live: "))
            .unwrap_or("")
    }

    fn proof_load_src() -> String {
        r#"module bench.proof825
  targets server
  trust none

fn dec(n: Int) -> String
  intent "非負整数を 10 進文字列にする"
  requires none
  ensures none
  effects none
{
  if n == 0 {
    return "0";
  }
  let mut x = n;
  let mut rev = Bytes.new();
  while x > 0 {
    rev.push(48 + x % 10);
    x = x / 10;
  }
  let mut out = Bytes.new();
  let mut i = rev.byte_len();
  while i > 0 {
    i = i - 1;
    out.push(rev.get(i).unwrap_or(48));
  }
  return out.to_string_utf8().unwrap_or("0");
}

fn node_at(v: &JsonValue, idx: Int) -> Option<JsonNode>
  intent "v.nodes() 経由で idx 番目のノードを返す（forge-attest と同じ呼び出し形）"
  requires none
  ensures none
  effects none
{
  let nodes = v.nodes();
  return match nodes.get(idx) {
    Some(n) => Some(n.clone()),
    None => None,
  };
}

fn object_fields(v: &JsonValue, idx: Int) -> Option<List<JsonField>>
  intent "idx 番目のノードがオブジェクトならそのフィールド一覧を返す"
  requires none
  ensures none
  effects none
{
  return match node_at(&v, idx) {
    Some(n) => match n {
      JsonNode.Object(f) => Some(f),
      _ => None,
    },
    None => None,
  };
}

fn array_items(v: &JsonValue, idx: Int) -> Option<List<Int>>
  intent "idx 番目のノードが配列ならその子の番号一覧を返す"
  requires none
  ensures none
  effects none
{
  return match node_at(&v, idx) {
    Some(n) => match n {
      JsonNode.Array(items) => Some(items),
      _ => None,
    },
    None => None,
  };
}

fn string_at(v: &JsonValue, idx: Int) -> Option<String>
  intent "idx 番目のノードが文字列ならその値を返す"
  requires none
  ensures none
  effects none
{
  return match node_at(&v, idx) {
    Some(n) => match n {
      JsonNode.Str(s) => Some(s),
      _ => None,
    },
    None => None,
  };
}

fn child(fields: &List<JsonField>, key: &String) -> Option<Int>
  intent "オブジェクトの key の子の番号を返す"
  requires none
  ensures none
  effects none
{
  let mut i = 0;
  while i < fields.len() {
    match fields.get(i) {
      Some(f) => {
        if f.name() == key.clone() {
          return Some(f.index() + 0);
        }
      }
      None => {}
    }
    i = i + 1;
  }
  return None;
}

fn str_field(v: &JsonValue, fields: &List<JsonField>, key: &String) -> Option<String>
  intent "オブジェクトの key の文字列フィールドを返す"
  requires none
  ensures none
  effects none
{
  let idx = child(&fields, &key)?;
  return string_at(&v, idx);
}

fn make_deps_json(n: Int) -> Bytes
  intent "依存 n 件を持つ JSON バイト列を作る"
  requires none
  ensures none
  effects none
{
  let mut out = "{\"dependencies\":[".as_bytes();
  let mut i = 0;
  while i < n {
    if i > 0 {
      out.push(44);
    }
    out.extend(&"{\"name\":\"dep".as_bytes());
    out.extend(&dec(i).as_bytes());
    out.extend(&"\",\"pin\":\"v1.0.0\",\"sha256\":\"0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef\",\"source\":\"goodnasubi/sigil\"}".as_bytes());
    i = i + 1;
  }
  out.extend(&"]}".as_bytes());
  return out;
}

fn run_inner(n: Int) -> Result<Int, Int>
  intent "依存 n 件の JSON を読み込み、v.nodes() 経由で全件の 4 フィールドを検証して件数を返す"
  requires none
  ensures none
  effects none
{
  let data = make_deps_json(n);
  let v = json.parse(&data).map_err(|e| -1)?;
  let root = object_fields(&v, v.root()).ok_or(-2)?;
  let dep_idx = child(&root, &"dependencies").ok_or(-3)?;
  let items = array_items(&v, dep_idx).ok_or(-4)?;
  let mut count = 0;
  let mut i = 0;
  while i < items.len() {
    let idx = items.get(i).map(|x| x + 0).unwrap_or(-1);
    let f = object_fields(&v, idx).ok_or(-5)?;
    let name = str_field(&v, &f, &"name").ok_or(-6)?;
    let source = str_field(&v, &f, &"source").ok_or(-7)?;
    let pin = str_field(&v, &f, &"pin").ok_or(-8)?;
    let sha = str_field(&v, &f, &"sha256").ok_or(-9)?;
    if name.byte_len() > 0 && source.byte_len() > 0 && pin.byte_len() > 0 && sha.byte_len() == 64 {
      count = count + 1;
    }
    i = i + 1;
  }
  return Ok(count);
}

pub fn run(n: Int) -> Int
  intent "依存 n 件の JSON 読み込み検証の入口"
  requires none
  ensures none
  effects none
{
  return match run_inner(n) {
    Ok(c) => c,
    Err(e) => e,
  };
}
"#
        .to_string()
    }

    #[test]
    fn proof_1024_nodes_clone_load_is_fast_and_leak_free() {
        let dir = scratch("perf_proof_1024_825");
        let exe = dir.join("proof_1024");
        let src = proof_load_src();
        let built = try_build(&[src.as_str()], "run", &exe, false);
        assert!(built.is_ok(), "ネイティブビルドに失敗: {built:?}");

        let t0 = Instant::now();
        let ran = exec_env(&exe, &["1024".to_string()], &[("SIGIL_RT_LIVE", "1")]);
        let elapsed = t0.elapsed();
        let _ = std::fs::remove_dir_all(&dir);

        assert_eq!(ran.code, Some(0), "異常終了: {}", ran.stderr);
        assert_eq!(ran.stdout.trim(), "1024");
        assert_eq!(live_line(&ran.stderr), "sigil_blocks=0", "{}", ran.stderr);
        assert!(
            elapsed < Duration::from_secs(60),
            "依存 1,024 件の読み込みが 60 秒を超過: {elapsed:?}"
        );
    }

    #[test]
    fn list_clone_prealloc_and_small_alloc_churn_are_leak_free() {
        let src = r#"module bench.listclone825
  targets server
  trust none

pub fn run(iters: Int) -> Int
  intent "要素数 512 の List<String> を iters 回 clone して破棄する"
  requires none
  ensures none
  effects none
{
  let mut base = List.new();
  let mut i = 0;
  while i < 512 {
    base.push("dependency-entry-sample-0123456789abcdef".clone());
    i = i + 1;
  }
  let mut acc = 0;
  let mut k = 0;
  while k < iters {
    let c = base.clone();
    acc = acc + c.len();
    k = k + 1;
  }
  return acc;
}
"#;
        let dir = scratch("perf_list_clone_825");
        let exe = dir.join("list_clone");
        let built = try_build(&[src], "run", &exe, false);
        assert!(built.is_ok(), "ネイティブビルドに失敗: {built:?}");

        let t0 = Instant::now();
        let ran = exec_env(&exe, &["200".to_string()], &[("SIGIL_RT_LIVE", "1")]);
        let elapsed = t0.elapsed();
        let _ = std::fs::remove_dir_all(&dir);

        assert_eq!(ran.code, Some(0), "異常終了: {}", ran.stderr);
        assert_eq!(ran.stdout.trim(), "102400");
        assert_eq!(live_line(&ran.stderr), "sigil_blocks=0", "{}", ran.stderr);
        assert!(
            elapsed < Duration::from_secs(15),
            "List<String> clone 反復が 15 秒を超過: {elapsed:?}"
        );
    }
}
