//! Python 束縛の型の表と、Python 側のクラス（ADR 0099 決定 3）。構造体は凍結した dataclass、列挙型は基底クラスと
//! 変種ごとのクラス（フィールドは `_0`・`_1`…）で、標準の `Option`・`Result` と総称の具体化も同じ形で作る。

use std::collections::HashSet;

use super::python::python_name;
use super::python_types::{Kind, Types};

/// 生成するモジュールの名前空間で、型の名前が衝突してはならない名前。
const RESERVED: &[&str] = &[
    "Handle",
    "Session",
    "SigilContractError",
    "SigilResultError",
    "SigilLimitError",
    "SigilAbortError",
    "type",
    "int",
    "float",
    "bool",
    "str",
    "bytes",
    "list",
    "tuple",
    "len",
    "isinstance",
    "enumerate",
    "zip",
    "object",
    "range",
    "next",
    "max",
    "id",
    "set",
    "getattr",
    "setattr",
    "bytearray",
    "memoryview",
    "ValueError",
    "TypeError",
    "ReferenceError",
    "PermissionError",
    "Exception",
    "BaseException",
    "AssertionError",
    "EOFError",
    "OSError",
    "RecursionError",
    "BlockingIOError",
    "os",
    "sys",
    "struct",
    "math",
    "time",
    "select",
    "threading",
    "subprocess",
    "hashlib",
    "dataclasses",
];

/// クラスを持つ型（構造体・列挙型）ごとの Python のクラス名。それ以外は空文字。
pub fn class_names(types: &Types) -> Vec<String> {
    let mut used: HashSet<String> = RESERVED.iter().map(|s| s.to_string()).collect();
    let mut out = Vec::new();
    for (id, item) in types.items.iter().enumerate() {
        if !matches!(item.kind, Kind::Struct { .. } | Kind::Enum { .. }) {
            out.push(String::new());
            continue;
        }
        let mut name = if item.generic_args.is_empty() {
            item.decl.clone()
        } else {
            format!("{}_{id}", item.decl)
        };
        // 基底名と、列挙型の変種クラス名（`基底_変種`）の全てが未使用であること。
        let free = |n: &str, used: &HashSet<String>| {
            python_name(n)
                && !used.contains(n)
                && match &item.kind {
                    Kind::Enum { variants, .. } => variants.iter().all(|(v, _)| {
                        !used.contains(&format!("{n}_{v}")) && format!("{n}_{v}") != n
                    }),
                    _ => true,
                }
        };
        if !free(&name, &used) {
            name = format!("{name}_{id}");
        }
        used.insert(name.clone());
        if let Kind::Enum { variants, .. } = &item.kind {
            for (v, _) in variants {
                used.insert(format!("{name}_{v}"));
            }
        }
        out.push(name);
    }
    out
}

fn tuple_text(ids: &[usize]) -> String {
    let mut s = String::from("(");
    for id in ids {
        s.push_str(&format!("{id}, "));
    }
    s.push(')');
    s
}

/// 型ごとの Python のクラスの定義。
pub fn class_defs(types: &Types, names: &[String]) -> Result<String, String> {
    let mut s = String::new();
    for (id, item) in types.items.iter().enumerate() {
        match &item.kind {
            Kind::Struct { fields, .. } => {
                for (f, _) in fields {
                    if !python_name(f) {
                        return Err(format!(
                            "型 {} のフィールド名 `{f}` は Python の名前にできない",
                            item.sigil
                        ));
                    }
                }
                s.push_str(&format!(
                    "@dataclasses.dataclass(frozen=True, slots=True)\nclass {}:\n    \"\"\"{}\"\"\"\n",
                    names[id], item.sigil
                ));
                if fields.is_empty() {
                    s.push_str("    pass\n");
                }
                for (f, _) in fields {
                    s.push_str(&format!("    {f}: object\n"));
                }
                s.push('\n');
            }
            Kind::Enum { variants, .. } => {
                s.push_str(&format!(
                    "class {}:\n    \"\"\"{}。変種は `{}.<変種名>`（`getattr` でも取れる）\"\"\"\n\n    __slots__ = ()\n\n\n",
                    names[id], item.sigil, names[id]
                ));
                for (v, fields) in variants {
                    let cls = format!("{}_{v}", names[id]);
                    s.push_str(&format!(
                        "@dataclasses.dataclass(frozen=True, slots=True)\nclass {cls}({}):\n",
                        names[id]
                    ));
                    if fields.is_empty() {
                        s.push_str("    pass\n");
                    }
                    for i in 0..fields.len() {
                        s.push_str(&format!("    _{i}: object\n"));
                    }
                    s.push_str(&format!("\n\nsetattr({}, {v:?}, {cls})\n\n", names[id]));
                }
            }
            _ => {}
        }
    }
    Ok(s)
}

/// `_TYPES` の表。
pub fn type_table(types: &Types, names: &[String]) -> String {
    let mut s = String::new();
    for (id, item) in types.items.iter().enumerate() {
        let row = match &item.kind {
            Kind::Int => "(\"int\",)".to_string(),
            Kind::Bool => "(\"bool\",)".to_string(),
            Kind::Unit => "(\"unit\",)".to_string(),
            Kind::Float => "(\"float\",)".to_string(),
            Kind::Str => "(\"str\",)".to_string(),
            Kind::Bytes => "(\"bytes\",)".to_string(),
            Kind::List(e) => format!("(\"list\", {e})"),
            Kind::Tuple(ts) => format!("(\"tuple\", {})", tuple_text(ts)),
            Kind::Refined { base, .. } => format!("(\"refined\", {base})"),
            Kind::Struct { fields, .. } => {
                let fnames: String = fields.iter().map(|(f, _)| format!("{f:?}, ")).collect();
                let ftypes: Vec<usize> = fields.iter().map(|(_, t)| *t).collect();
                format!(
                    "(\"struct\", {}, ({fnames}), {})",
                    names[id],
                    tuple_text(&ftypes)
                )
            }
            Kind::Enum { variants, .. } => {
                let classes: String = variants
                    .iter()
                    .map(|(v, _)| format!("{}_{v}, ", names[id]))
                    .collect();
                let fields: String = variants
                    .iter()
                    .map(|(_, f)| format!("{}, ", tuple_text(f)))
                    .collect();
                format!("(\"enum\", {}, ({classes}), ({fields}))", names[id])
            }
        };
        s.push_str(&format!("    {row},  # {id}\n"));
    }
    s
}

/// `_TYPE_NAMES`（Sigil の型の書き方）。
pub fn type_names(types: &Types) -> String {
    types
        .items
        .iter()
        .map(|i| format!("{:?}, ", i.sigil))
        .collect()
}
