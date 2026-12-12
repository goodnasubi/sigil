//! Python 束縛の符号化の Sigil（ADR 0099 決定 3・4）。入口ごとの呼び出し関数と、型ごとの復号・符号化の関数を
//! Sigil のソースとして作る。型検査・単相化・Cranelift のオブジェクト生成は通常の経路を通る。
//!
//! 符号化（決定 1・3）: 整数・長さ・個数は u64 のリトルエンディアン、変種番号は u32、Bool は 1 バイト、
//! Unit は本体なし、Float は binary64 のビット、文字列・バイト列は長さ付き、一覧は個数付き、
//! 組・構造体・変種のフィールドは宣言順。篩型は基底型で運び、復号のあとに `T.check` で条件を検査する。
//!
//! 生成する関数（`id` は `Types::items` の添字）:
//! - `py_d<id>(b: &Bytes, p: &mut Int, st: &mut Int) -> Option<T>`: 復号。失敗は `st` に 1（型・範囲・形）か
//!   100 + id（篩型の条件違反）を置いて `None`。
//! - `py_e<id>(v: &T, o: &mut Bytes) -> Bool`: 符号化。非有限の Float があれば `false`。
//! - `py_call<k>(req: Bytes) -> Bytes`: 入口 `k` の呼び出し。要求（引数ごとの長さ付きの値）を復号し、
//!   入口の関数を呼び、応答（先頭 u32: 0 値、1 失敗、2 取っ手に載せる値）を返す。

use std::fmt::Write;

use super::python::Entry;
use super::python_types::{Kind, Types};

/// 失敗の種別（応答の u32）。`__init__.py` と C の皮が同じ番号を使う。
pub const FAIL_TYPE: i64 = 1;
pub const FAIL_CONTRACT: i64 = 2;
pub const FAIL_RESULT: i64 = 3;

const PRELUDE: &str = r#"
fn py_unit()
  intent "Unit の値を作る（生成）"
  requires none
  ensures none
  effects none
{
  return;
}

fn py_p32(o: &mut Bytes, v: Int)
  intent "u32 をリトルエンディアンで追加する（生成）"
  requires none
  ensures none
  effects none
{
  o.push(v % 256);
  o.push((v / 256) % 256);
  o.push((v / 65536) % 256);
  o.push((v / 16777216) % 256);
}

fn py_p64(o: &mut Bytes, v: Int)
  intent "i64 をリトルエンディアンの 2 の補数で追加する（生成）"
  requires none
  ensures none
  effects none
{
  let mut w = v;
  let mut i = 0;
  while i < 8 {
    let mut r = w % 256;
    w = w / 256;
    if r < 0 {
      r = r + 256;
      w = w - 1;
    }
    o.push(r);
    i = i + 1;
  }
}

fn py_g8(b: &Bytes, p: &mut Int, st: &mut Int) -> Option<Int>
  intent "1 バイトを読む（生成）"
  requires none
  ensures none
  effects none
{
  if p < 0 {
    st = 1;
    return None;
  }
  match b.get(p) {
    Some(v) => {
      p = p + 1;
      return Some(v);
    }
    None => {
      st = 1;
      return None;
    }
  }
}

fn py_g32(b: &Bytes, p: &mut Int, st: &mut Int) -> Option<Int>
  intent "u32 をリトルエンディアンで読む（生成）"
  requires none
  ensures none
  effects none
{
  let mut acc = 0;
  let mut i = 3;
  while i >= 0 {
    if p < 0 {
      st = 1;
      return None;
    }
    match b.get(p + i) {
      Some(v) => {
        acc = acc * 256 + v;
      }
      None => {
        st = 1;
        return None;
      }
    }
    i = i - 1;
  }
  p = p + 4;
  return Some(acc);
}

fn py_g64(b: &Bytes, p: &mut Int, st: &mut Int) -> Option<Int>
  intent "i64 をリトルエンディアンの 2 の補数で読む（生成）"
  requires none
  ensures none
  effects none
{
  let mut acc = 0;
  let mut i = 7;
  while i >= 0 {
    if p < 0 {
      st = 1;
      return None;
    }
    match b.get(p + i) {
      Some(v) => {
        if i == 7 {
          if v >= 128 {
            acc = v - 256;
          } else {
            acc = v;
          }
        } else {
          acc = acc * 256 + v;
        }
      }
      None => {
        st = 1;
        return None;
      }
    }
    i = i - 1;
  }
  p = p + 8;
  return Some(acc);
}

fn py_gcount(b: &Bytes, p: &mut Int, st: &mut Int, min: Int) -> Option<Int>
  intent "個数を読み、残りのバイト数で上限を検査する（生成）"
  requires none
  ensures none
  effects none
{
  match py_g64(&b, &mut p, &mut st) {
    None => {
      return None;
    }
    Some(n) => {
      if n < 0 {
        st = 1;
        return None;
      }
      let rest = b.byte_len() - p;
      if min > 0 {
        if n > rest / min {
          st = 1;
          return None;
        }
      } else {
        if n > 65536 {
          st = 1;
          return None;
        }
      }
      return Some(n);
    }
  }
}

fn py_gbytes(b: &Bytes, p: &mut Int, st: &mut Int) -> Option<Bytes>
  intent "長さ付きのバイト列を読む（生成）"
  requires none
  ensures none
  effects none
{
  match py_gcount(&b, &mut p, &mut st, 1) {
    None => {
      return None;
    }
    Some(n) => {
      match b.slice(p, p + n) {
        Ok(s) => {
          p = p + n;
          return Some(s);
        }
        Err(x) => {
          st = 1;
          return None;
        }
      }
    }
  }
}

fn py_fail(kind: Int, fname: &String, reason: &String, extra: &Bytes) -> Bytes
  intent "失敗の応答を作る（生成）"
  requires none
  ensures none
  effects none
{
  let nm = fname.as_bytes();
  let rs = reason.as_bytes();
  let mut o = Bytes.new();
  py_p32(&mut o, 1);
  py_p32(&mut o, kind);
  py_p64(&mut o, nm.byte_len() + 1 + rs.byte_len() + 1 + extra.byte_len());
  o.extend(&nm);
  o.push(10);
  o.extend(&rs);
  o.push(10);
  o.extend(&extra);
  return o;
}
"#;

fn func(name: &str, params: &str, ret: &str, body: &str) -> String {
    func_with(name, params, ret, body, "none")
}

fn func_with(name: &str, params: &str, ret: &str, body: &str, effects: &str) -> String {
    let r = if ret.is_empty() {
        String::new()
    } else {
        format!(" -> {ret}")
    };
    format!(
        "fn {name}({params}){r}\n  intent \"Python 束縛の符号化（生成）\"\n  requires none\n  ensures none\n  effects {effects}\n{{\n{body}\n}}\n\n"
    )
}

/// 復号の列（各要素を順に読み、すべて読めたら `finish` の式を返す）を入れ子の `match` で作る。
fn chain(ids: &[usize], vars: &mut Vec<String>, finish: &dyn Fn(&[String]) -> String) -> String {
    let k = vars.len();
    if k == ids.len() {
        return finish(vars);
    }
    let v = format!("x{k}");
    vars.push(v.clone());
    let inner = chain(ids, vars, finish);
    vars.pop();
    format!(
        "match py_d{}(&b, &mut p, &mut st) {{\n  None => {{\n    return None;\n  }}\n  Some({v}) => {{\n{inner}\n  }}\n}}",
        ids[k]
    )
}

fn decode_body(types: &Types, id: usize) -> String {
    let t = &types.items[id];
    let unary = |f: &str| format!("  return {f}(&b, &mut p, &mut st);");
    match &t.kind {
        Kind::Int => unary("py_g64"),
        Kind::Bytes => unary("py_gbytes"),
        Kind::Bool => "  match py_g8(&b, &mut p, &mut st) {\n    None => {\n      return None;\n    }\n    Some(v) => {\n      if v == 0 {\n        return Some(false);\n      }\n      if v == 1 {\n        return Some(true);\n      }\n      st = 1;\n      return None;\n    }\n  }".into(),
        Kind::Unit => "  return Some(py_unit());".into(),
        Kind::Float => "  match py_g64(&b, &mut p, &mut st) {\n    None => {\n      return None;\n    }\n    Some(v) => {\n      let f = Float.from_bits(v);\n      if f - f != 0.0 {\n        st = 1;\n        return None;\n      }\n      return Some(f);\n    }\n  }".into(),
        Kind::Str => "  match py_gbytes(&b, &mut p, &mut st) {\n    None => {\n      return None;\n    }\n    Some(bytes) => {\n      match bytes.to_string_utf8() {\n        Ok(s) => {\n          return Some(s);\n        }\n        Err(x) => {\n          st = 1;\n          return None;\n        }\n      }\n    }\n  }".into(),
        Kind::List(e) => format!(
            "  match py_gcount(&b, &mut p, &mut st, {min}) {{\n    None => {{\n      return None;\n    }}\n    Some(n) => {{\n      let mut xs = List.new();\n      let mut i = 0;\n      while i < n {{\n        match py_d{e}(&b, &mut p, &mut st) {{\n          None => {{\n            return None;\n          }}\n          Some(x) => {{\n            xs.push(x);\n          }}\n        }}\n        i = i + 1;\n      }}\n      return Some(xs);\n    }}\n  }}",
            min = types.min_size(*e)
        ),
        Kind::Tuple(ts) => chain(ts, &mut vec![], &|v| format!("return Some(({}));", v.join(", "))),
        Kind::Refined { name, base } => format!(
            "  match py_d{base}(&b, &mut p, &mut st) {{\n    None => {{\n      return None;\n    }}\n    Some(x) => {{\n      match {name}.check(x) {{\n        Some(c) => {{\n          return Some(c);\n        }}\n        None => {{\n          st = {};\n          return None;\n        }}\n      }}\n    }}\n  }}",
            100 + id
        ),
        Kind::Struct { name, fields } => {
            let ids: Vec<usize> = fields.iter().map(|f| f.1).collect();
            let names: Vec<String> = fields.iter().map(|f| f.0.clone()).collect();
            chain(&ids, &mut vec![], &|v| {
                let init: Vec<String> = names
                    .iter()
                    .zip(v)
                    .map(|(n, x)| format!("{n}: {x}"))
                    .collect();
                format!("return Some({name} {{ {} }});", init.join(", "))
            })
        }
        Kind::Enum { name, variants } => {
            let mut s = String::from("  match py_g32(&b, &mut p, &mut st) {\n    None => {\n      return None;\n    }\n    Some(tag) => {\n");
            for (i, (vname, fields)) in variants.iter().enumerate() {
                let ctor = variant_expr(name, vname);
                let body = chain(fields, &mut vec![], &|v| {
                    if v.is_empty() {
                        format!("return Some({ctor});")
                    } else {
                        format!("return Some({ctor}({}));", v.join(", "))
                    }
                });
                let _ = write!(s, "      if tag == {i} {{\n{body}\n      }}\n");
            }
            s.push_str("      st = 1;\n      return None;\n    }\n  }");
            s
        }
    }
}

/// 変種の式・パターンの書き方（標準の `Option`・`Result` は前置きの名前）。
fn variant_expr(enum_name: &str, variant: &str) -> String {
    match enum_name {
        "Option" | "Result" => variant.to_owned(),
        _ => format!("{enum_name}.{variant}"),
    }
}

fn encode_body(types: &Types, id: usize) -> String {
    let t = &types.items[id];
    let check = |ids: &[(usize, String)]| -> String {
        let mut s = String::new();
        for (i, expr) in ids {
            let _ = write!(
                s,
                "  if !py_e{i}({expr}, &mut o) {{\n    return false;\n  }}\n"
            );
        }
        s
    };
    match &t.kind {
        Kind::Int => "  py_p64(&mut o, v);\n  return true;".into(),
        Kind::Bool => "  if v {\n    o.push(1);\n  } else {\n    o.push(0);\n  }\n  return true;".into(),
        Kind::Unit => "  return true;".into(),
        Kind::Float => "  if v - v != 0.0 {\n    return false;\n  }\n  py_p64(&mut o, Float.to_bits(v));\n  return true;".into(),
        Kind::Str => "  let bs = v.as_bytes();\n  py_p64(&mut o, bs.byte_len());\n  o.extend(&bs);\n  return true;".into(),
        Kind::Bytes => "  py_p64(&mut o, v.byte_len());\n  o.extend(&v);\n  return true;".into(),
        Kind::List(e) => format!(
            "  let n = v.len();\n  py_p64(&mut o, n);\n  let mut i = 0;\n  while i < n {{\n    match v.get(i) {{\n      Some(x) => {{\n        if !py_e{e}(&x, &mut o) {{\n          return false;\n        }}\n      }}\n      None => {{\n        return false;\n      }}\n    }}\n    i = i + 1;\n  }}\n  return true;"
        ),
        Kind::Refined { base, .. } => format!("  return py_e{base}(&v, &mut o);"),
        Kind::Tuple(ts) => {
            let names: Vec<String> = (0..ts.len()).map(|i| format!("a{i}")).collect();
            let steps: Vec<(usize, String)> = ts
                .iter()
                .zip(&names)
                .map(|(&i, n)| (i, format!("&{n}")))
                .collect();
            format!(
                "  match v {{\n    ({}) => {{\n{}      return true;\n    }}\n  }}",
                names.join(", "),
                check(&steps)
            )
        }
        Kind::Struct { fields, .. } => {
            let steps: Vec<(usize, String)> = fields
                .iter()
                .map(|(n, i)| (*i, format!("&v.{n}")))
                .collect();
            format!("{}  return true;", check(&steps))
        }
        Kind::Enum { name, variants } => {
            let mut s = String::from("  match v {\n");
            for (i, (vname, fields)) in variants.iter().enumerate() {
                let names: Vec<String> = (0..fields.len()).map(|j| format!("a{j}")).collect();
                let pat = if fields.is_empty() {
                    variant_expr(name, vname)
                } else {
                    format!("{}({})", variant_expr(name, vname), names.join(", "))
                };
                let steps: Vec<(usize, String)> = fields
                    .iter()
                    .zip(&names)
                    .map(|(&f, n)| (f, format!("&{n}")))
                    .collect();
                let _ = write!(
                    s,
                    "    {pat} => {{\n      py_p32(&mut o, {i});\n{}      return true;\n    }}\n",
                    check(&steps)
                );
            }
            s.push_str("  }");
            s
        }
    }
}

fn unique() -> usize {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static N: AtomicUsize = AtomicUsize::new(0);
    N.fetch_add(1, Ordering::Relaxed)
}

/// 失敗を返す文の並び。名前の隠蔽は禁止なので、変数名は呼ぶたびに別にする。`extra` は別の変数（`Bytes`）の名前で、
/// 空なら詳細の付加データなし。`pre` は付加データを作る文（変数名は `{E}`）。
fn fail_stmt(kind: i64, entry: &str, reason: &str, pre: &str) -> String {
    let n = unique();
    let (decl, ext) = if pre.is_empty() {
        (format!("let ex{n} = Bytes.new();"), format!("ex{n}"))
    } else {
        (pre.replace("{E}", &format!("ex{n}")), format!("ex{n}"))
    };
    format!(
        "let fn{n} = \"{entry}\";\n  let rs{n} = \"{reason}\";\n  {decl}\n  return py_fail({kind}, &fn{n}, &rs{n}, &{ext});"
    )
}

fn fail_with(kind: i64, entry: &str, reason: &str, ext: &str) -> String {
    let n = unique();
    format!(
        "let fn{n} = \"{entry}\";\n  let rs{n} = \"{reason}\";\n  return py_fail({kind}, &fn{n}, &rs{n}, &{ext});"
    )
}

/// 入口 `k` の呼び出し関数。`params` と `ret` は `Types` の番号。
fn call_body(types: &Types, entry: &Entry, params: &[usize], ret: usize) -> String {
    let name = &entry.name;
    let mut vars = vec![];
    let mut s = String::new();
    let mut close = String::new();
    s.push_str("  let mut p = 0;\n  let mut st = 0;\n");
    for (i, &ty) in params.iter().enumerate() {
        let _ = write!(
            s,
            "match py_g64(&req, &mut p, &mut st) {{\n  None => {{\n  {}\n  }}\n  Some(l{i}) => {{\n  let s{i} = p;\n  match py_d{ty}(&req, &mut p, &mut st) {{\n    None => {{\n      if st >= 100 {{\n        {}\n      }}\n      {}\n    }}\n    Some(a{i}) => {{\n      if p != s{i} + l{i} {{\n        {}\n      }}\n",
            fail_stmt(FAIL_TYPE, name, "shape", ""),
            fail_stmt(
                FAIL_CONTRACT,
                name,
                "refinement",
                "let mut {E} = Bytes.new();\n  py_p64(&mut {E}, st - 100);"
            ),
            fail_stmt(FAIL_TYPE, name, "value", ""),
            fail_stmt(FAIL_TYPE, name, "length", "")
        );
        close.push_str("}\n}\n}\n}\n");
        vars.push(format!("a{i}"));
    }
    let _ = write!(
        s,
        "if p != req.byte_len() {{\n  {}\n}}\nlet r = {name}({});\n",
        fail_stmt(FAIL_TYPE, name, "trailing", ""),
        vars.join(", ")
    );
    let ok = |ty: usize, val: &str| {
        let tag = if types.items[ty].is_compound(types) {
            2
        } else {
            0
        };
        format!(
            "let mut o = Bytes.new();\npy_p32(&mut o, {tag});\nif !py_e{ty}(&{val}, &mut o) {{\n  {}\n}}\nreturn o;\n",
            fail_stmt(FAIL_TYPE, name, "float", "")
        )
    };
    match &types.items[ret].kind {
        Kind::Enum { name: en, variants } if en == "Result" => {
            let (ok_ty, err_ty) = (variants[0].1[0], variants[1].1[0]);
            let _ = write!(
                s,
                "match r {{\n  Ok(v) => {{\n{}\n  }}\n  Err(x) => {{\n    let mut ext = Bytes.new();\n    if !py_e{err_ty}(&x, &mut ext) {{\n      {}\n    }}\n    {}\n  }}\n}}\n",
                ok(ok_ty, "v"),
                fail_stmt(FAIL_TYPE, name, "float", ""),
                fail_with(FAIL_RESULT, name, "err", "ext")
            );
        }
        _ => s.push_str(&ok(ret, "r")),
    }
    s.push_str(&close);
    s
}

/// 全入口の Sigil ソースを作る。`entries` に対応する `(引数の型, 戻りの型)` の番号を渡す。
pub fn generate(types: &Types, entries: &[Entry], sigs: &[(Vec<usize>, usize)]) -> String {
    let mut src = String::from("module py.gen\n  targets server\n  trust none\n");
    src.push_str(PRELUDE);
    for id in 0..types.items.len() {
        let ty = &types.items[id].sigil;
        src.push_str(&func(
            &format!("py_d{id}"),
            "b: &Bytes, p: &mut Int, st: &mut Int",
            &format!("Option<{ty}>"),
            &decode_body(types, id),
        ));
        src.push_str(&func(
            &format!("py_e{id}"),
            &format!("v: &{ty}, o: &mut Bytes"),
            "Bool",
            &encode_body(types, id),
        ));
    }
    for (k, (entry, (params, ret))) in entries.iter().zip(sigs).enumerate() {
        src.push_str(&func_with(
            &format!("py_call{k}"),
            "req: Bytes",
            "Bytes",
            &call_body(types, entry, params, *ret),
            if entry.console { "console" } else { "none" },
        ));
    }
    src
}
