//! Python 束縛の生成前検査（ADR 0099 決定 1・3・5）。出力先には触れない。

use std::collections::HashSet;

use crate::ast::{Effect, File, Generic, Item, Type};

use super::decl::find_decl;

/// 定型の上限超過応答。失敗タグと種別（各 u32）、空の詳細の長さ（u64）。
pub const MIN_RESPONSE_LIMIT: u64 = 4 + 4 + 8;

/// 生成順の入口仕様。型名は結合後のものを保ち、篩型の条件は同じ File から引く。
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub name: String,
    pub params: Vec<(String, Type)>,
    pub ret: Type,
    pub response_limit: u64,
    pub console: bool,
}

/// 通常の検査と結合を終えたファイルから、指定された全入口が適合するときだけ仕様を返す。
pub fn precheck(file: &File, entries: &[(&str, u64)]) -> Result<Vec<Entry>, String> {
    if entries.is_empty() {
        return Err("Python の入口を指定してください".into());
    }
    let mut names = HashSet::new();
    let mut types = Types {
        file,
        seen: HashSet::new(),
    };
    let mut specs = Vec::new();
    for &(name, response_limit) in entries {
        if !python_name(name) {
            return Err(format!("入口 `{name}` は Python 名として不正"));
        }
        if !names.insert(name) {
            return Err(format!("入口 `{name}` が重複している"));
        }
        let Some(Item::Fn(f)) = find_decl(file, name) else {
            return Err(format!("入口 `{name}` は未解決"));
        };
        if response_limit < MIN_RESPONSE_LIMIT {
            return Err(format!(
                "入口 `{name}` の応答上限は {MIN_RESPONSE_LIMIT} バイト以上必要"
            ));
        }
        let ret = f.ret.clone().unwrap_or_else(|| Type::Path {
            path: vec!["Unit".into()],
            args: vec![],
        });
        types.visit(&ret, &format!("入口 `{name}` の戻り値"), &[], &f.generics)?;
        for p in &f.params {
            types.visit(
                &p.ty,
                &format!("入口 `{name}` の引数 `{}`", p.name),
                &[],
                &f.generics,
            )?;
        }
        if let Some(g) = f.generics.first() {
            return Err(format!("入口 `{name}` の型変数 `{}` が未確定", g.name));
        }
        for effect in &f.effects {
            let category = match effect {
                Effect::Category(parts) if matches!(parts.as_slice(), [category] if category == "console") => {
                    continue
                }
                Effect::Category(parts) => parts.join("."),
                Effect::Of(param) => format!("of({param})"),
            };
            return Err(format!(
                "入口 `{name}` の効果 `{category}` は許可されない（console のみ）"
            ));
        }
        specs.push(Entry {
            name: name.into(),
            params: f
                .params
                .iter()
                .map(|p| (p.name.clone(), p.ty.clone()))
                .collect(),
            ret,
            response_limit,
            console: !f.effects.is_empty(),
        });
    }
    Ok(specs)
}

// Sigil の識別子は ASCII。Python のソフトキーワードは関数名に使える。
fn python_name(name: &str) -> bool {
    const RESERVED: &[&str] = &[
        "False",
        "None",
        "True",
        "and",
        "as",
        "assert",
        "async",
        "await",
        "break",
        "class",
        "continue",
        "def",
        "del",
        "elif",
        "else",
        "except",
        "finally",
        "for",
        "from",
        "global",
        "if",
        "import",
        "in",
        "is",
        "lambda",
        "nonlocal",
        "not",
        "or",
        "pass",
        "raise",
        "return",
        "try",
        "while",
        "with",
        "yield",
        "__debug__",
    ];
    let mut bytes = name.bytes();
    bytes
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == b'_')
        && bytes.all(|c| c.is_ascii_alphanumeric() || c == b'_')
        && !RESERVED.contains(&name)
}

struct Types<'a> {
    file: &'a File,
    seen: HashSet<String>,
}

impl Types<'_> {
    fn visit(
        &mut self,
        ty: &Type,
        path: &str,
        bound: &[Generic],
        free: &[Generic],
    ) -> Result<(), String> {
        let (name, args) = match ty {
            Type::Ref { .. } => return Err(format!("{path} に借用を含む")),
            Type::Fn { .. } => return Err(format!("{path} に関数値を含む")),
            Type::Tuple(fields) => {
                for (i, field) in fields.iter().enumerate() {
                    self.visit(field, &format!("{path} -> 組[{i}]"), bound, free)?;
                }
                return Ok(());
            }
            Type::Path { path: parts, args } => (parts.join("."), args),
        };
        if free.iter().any(|g| g.name == name) {
            return Err(format!("{path} の型変数 `{name}` が未確定"));
        }
        if bound.iter().any(|g| g.name == name) {
            return Ok(());
        }

        // 型引数は具体化のたびにすべて検査する。各仮型引数には検査済みの具体型だけが
        // 入るので、宣言本体は名前ごとに一度でよい。再帰で型引数が変わっても展開を止める。
        for (i, arg) in args.iter().enumerate() {
            self.visit(arg, &format!("{path} -> {name}[{i}]"), bound, free)?;
        }
        if matches!(
            name.as_str(),
            "Int" | "Float" | "Bool" | "Unit" | "String" | "Bytes" | "List" | "Option" | "Result"
        ) || !self.seen.insert(name.clone())
        {
            return Ok(());
        }
        if crate::stdlib::FD_TYPES.contains(&name.as_str())
            || name
                .strip_prefix("std.crypto.")
                .is_some_and(|n| crate::stdlib::SERVER_SECRET_TYPES.contains(&n))
        {
            return Err(format!("{path} は未対応の型 `{name}`"));
        }
        match find_decl(self.file, &name) {
            Some(Item::Type(t)) => self.visit(&t.base, &format!("{path} -> {name}"), &[], &[])?,
            Some(Item::Struct(s)) => {
                for field in &s.fields {
                    self.visit(
                        &field.ty,
                        &format!("{path} -> {name}.{}", field.name),
                        &s.generics,
                        &[],
                    )?;
                }
            }
            Some(Item::Enum(e)) => {
                for v in &e.variants {
                    for (i, field) in v.fields.iter().enumerate() {
                        self.visit(
                            field,
                            &format!("{path} -> {name}.{}[{i}]", v.name),
                            &e.generics,
                            &[],
                        )?;
                    }
                }
            }
            _ => return Err(format!("{path} は未対応の型 `{name}`")),
        }
        Ok(())
    }
}
