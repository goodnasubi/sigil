//! Python 束縛の型の集合（ADR 0099 決定 3）。入口の引数・戻り値から、再帰を含む閉じた型の表を作る。
//! 生成する Sigil の符号化関数と Python の型・符号化は、どちらもこの表から作る。

use std::collections::HashMap;

use crate::ast::{File, Item, Type};

use super::decl::find_decl;

/// 型の種類。子の番号は `Types::items` の添字。
#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Int,
    Bool,
    Unit,
    Float,
    Str,
    Bytes,
    List(usize),
    Tuple(Vec<usize>),
    /// 篩型。`name` は Sigil の型名（`<name>.check` で検査する）。値は基底型で運ぶ。
    Refined {
        name: String,
        base: usize,
    },
    Struct {
        name: String,
        fields: Vec<(String, usize)>,
    },
    Enum {
        name: String,
        variants: Vec<(String, Vec<usize>)>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct TypeInfo {
    pub kind: Kind,
    /// この型を Sigil のソースで書いた形（`Tree<Count>`、`(Int, Bool)` など）。
    pub sigil: String,
    /// 宣言の名前。標準の `Option`・`Result` はそのまま。組・一覧・基本型は空。
    pub decl: String,
    pub generic_args: Vec<usize>,
}

impl TypeInfo {
    /// ハンドルで返す型（List・組・構造体・列挙型）か。篩型は基底型に従う。
    pub fn is_compound(&self, types: &Types) -> bool {
        match &self.kind {
            Kind::List(_) | Kind::Tuple(_) | Kind::Struct { .. } | Kind::Enum { .. } => true,
            Kind::Refined { base, .. } => types.items[*base].is_compound(types),
            _ => false,
        }
    }
}

#[derive(Debug, Default)]
pub struct Types {
    pub items: Vec<TypeInfo>,
    memo: HashMap<String, usize>,
}

impl Types {
    /// `ty` を解決して番号を返す。`subst` は総称の型引数の置き換え。
    pub fn resolve(
        &mut self,
        file: &File,
        ty: &Type,
        subst: &HashMap<String, usize>,
    ) -> Result<usize, String> {
        match ty {
            Type::Ref { .. } | Type::Fn { .. } => Err("借用・関数値は束縛できない".into()),
            Type::Tuple(ts) => {
                let ids = ts
                    .iter()
                    .map(|t| self.resolve(file, t, subst))
                    .collect::<Result<Vec<_>, _>>()?;
                let text = format!(
                    "({})",
                    ids.iter()
                        .map(|&i| self.items[i].sigil.clone())
                        .collect::<Vec<_>>()
                        .join(", ")
                );
                Ok(self.add(&text, Kind::Tuple(ids), String::new(), vec![]))
            }
            Type::Path { path, args } => {
                let name = path.join(".");
                if let Some(&id) = subst.get(&name) {
                    return Ok(id);
                }
                let arg_ids = args
                    .iter()
                    .map(|t| self.resolve(file, t, subst))
                    .collect::<Result<Vec<_>, _>>()?;
                let text = if arg_ids.is_empty() {
                    name.clone()
                } else {
                    format!(
                        "{name}<{}>",
                        arg_ids
                            .iter()
                            .map(|&i| self.items[i].sigil.clone())
                            .collect::<Vec<_>>()
                            .join(", ")
                    )
                };
                if let Some(&id) = self.memo.get(&text) {
                    return Ok(id);
                }
                let simple = |s: &mut Self, kind| Ok(s.add(&text, kind, String::new(), vec![]));
                match (name.as_str(), arg_ids.as_slice()) {
                    ("Int", []) => return simple(self, Kind::Int),
                    ("Bool", []) => return simple(self, Kind::Bool),
                    ("Unit", []) => return simple(self, Kind::Unit),
                    ("Float", []) => return simple(self, Kind::Float),
                    ("String", []) => return simple(self, Kind::Str),
                    ("Bytes", []) => return simple(self, Kind::Bytes),
                    ("List", [e]) => {
                        let e = *e;
                        return simple(self, Kind::List(e));
                    }
                    ("Option", [t]) => {
                        let t = *t;
                        let id = self.add(
                            &text,
                            Kind::Enum {
                                name: "Option".into(),
                                variants: vec![("None".into(), vec![]), ("Some".into(), vec![t])],
                            },
                            "Option".into(),
                            arg_ids.clone(),
                        );
                        return Ok(id);
                    }
                    ("Result", [t, e]) => {
                        let (t, e) = (*t, *e);
                        let id = self.add(
                            &text,
                            Kind::Enum {
                                name: "Result".into(),
                                variants: vec![
                                    ("Ok".into(), vec![t]),
                                    ("Err".into(), vec![e]),
                                ],
                            },
                            "Result".into(),
                            arg_ids.clone(),
                        );
                        return Ok(id);
                    }
                    _ => {}
                }
                if name.starts_with("std.") {
                    return Err(format!("未対応の型 `{name}`"));
                }
                match find_decl(file, &name) {
                    Some(Item::Type(t)) => {
                        let base = self.resolve(file, &t.base, &HashMap::new())?;
                        Ok(self.add(
                            &text,
                            Kind::Refined {
                                name: name.clone(),
                                base,
                            },
                            name,
                            vec![],
                        ))
                    }
                    Some(Item::Struct(s)) => {
                        if s.generics.len() != arg_ids.len() {
                            return Err(format!("型 `{name}` の型引数の個数が合わない"));
                        }
                        // 再帰する型のために、先に番号を確保する（中身は後で埋める）。
                        let id = self.add(
                            &text,
                            Kind::Struct {
                                name: name.clone(),
                                fields: vec![],
                            },
                            name.clone(),
                            arg_ids.clone(),
                        );
                        let sub: HashMap<String, usize> = s
                            .generics
                            .iter()
                            .map(|g| g.name.clone())
                            .zip(arg_ids.iter().copied())
                            .collect();
                        let mut fields = vec![];
                        for f in &s.fields {
                            fields.push((f.name.clone(), self.resolve(file, &f.ty, &sub)?));
                        }
                        self.items[id].kind = Kind::Struct { name, fields };
                        Ok(id)
                    }
                    Some(Item::Enum(e)) => {
                        if e.generics.len() != arg_ids.len() {
                            return Err(format!("型 `{name}` の型引数の個数が合わない"));
                        }
                        let id = self.add(
                            &text,
                            Kind::Enum {
                                name: name.clone(),
                                variants: vec![],
                            },
                            name.clone(),
                            arg_ids.clone(),
                        );
                        let sub: HashMap<String, usize> = e
                            .generics
                            .iter()
                            .map(|g| g.name.clone())
                            .zip(arg_ids.iter().copied())
                            .collect();
                        let mut variants = vec![];
                        for v in &e.variants {
                            let mut fs = vec![];
                            for f in &v.fields {
                                fs.push(self.resolve(file, f, &sub)?);
                            }
                            variants.push((v.name.clone(), fs));
                        }
                        self.items[id].kind = Kind::Enum { name, variants };
                        Ok(id)
                    }
                    _ => Err(format!("未対応の型 `{name}`")),
                }
            }
        }
    }

    fn add(&mut self, text: &str, kind: Kind, decl: String, generic_args: Vec<usize>) -> usize {
        if let Some(&id) = self.memo.get(text) {
            return id;
        }
        let id = self.items.len();
        self.items.push(TypeInfo {
            kind,
            sigil: text.to_owned(),
            decl,
            generic_args,
        });
        self.memo.insert(text.to_owned(), id);
        id
    }

    /// 符号化した長さの下限（個数の上限を決めるのに使う）。0 なら要素を読まずに個数だけ増やせる。
    pub fn min_size(&self, id: usize) -> usize {
        self.min_size_in(id, &mut vec![])
    }

    fn min_size_in(&self, id: usize, seen: &mut Vec<usize>) -> usize {
        if seen.contains(&id) {
            return 0;
        }
        seen.push(id);
        let n = match &self.items[id].kind {
            Kind::Int | Kind::Float | Kind::Str | Kind::Bytes | Kind::List(_) => 8,
            Kind::Bool => 1,
            Kind::Unit => 0,
            Kind::Tuple(ts) => ts.iter().map(|&t| self.min_size_in(t, seen)).sum(),
            Kind::Refined { base, .. } => self.min_size_in(*base, seen),
            Kind::Struct { fields, .. } => fields.iter().map(|f| self.min_size_in(f.1, seen)).sum(),
            Kind::Enum { variants, .. } => {
                4 + variants
                    .iter()
                    .map(|v| v.1.iter().map(|&t| self.min_size_in(t, seen)).sum::<usize>())
                    .min()
                    .unwrap_or(0)
            }
        };
        seen.pop();
        n
    }
}
