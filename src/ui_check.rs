//! `std.ui` の木の意味検査と `ui.url` の許可規則の核（ADR 0040 決定 3・4・5、Issue #887）。
//!
//! DOM 描画なしで単体試験できる純粋な検査。`UiNode<E>`／`UiAttr<E>` の公開された内部表現ではなく、検査に
//! 必要な形（イベントの種類だけで `E` の値は持たない）を処理系側に定義する。解釈の判断記録:
//! <https://github.com/goodnasubi/sigil/issues/887>（見張りの判断記録コメント）。
//!
//! - 検査は明示スタックで行い、再帰の深さに依存しない（決定 5）。
//! - 複数の違反があるときは `InvalidTree` を `LimitExceeded` より優先する。
//! - origin 基準の URL 解決と同一 origin の再確認はホスト側（描画段）の責務で、ここは文字列の許可規則まで。

use std::collections::HashSet;

/// `UiTag` の腕（決定 1）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tag {
    Div,
    Span,
    P,
    H1,
    H2,
    Ul,
    Ol,
    Li,
    Button,
    Label,
    Input,
    Textarea,
    Form,
    A,
}

/// `UiInputKind` の腕（決定 1）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputKind {
    Text,
    Password,
    Checkbox,
    Submit,
    Button,
}

/// 検査用の属性・イベント（イベントは種類だけを持つ）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Attr {
    Id(String),
    Class(String),
    Title(String),
    For(String),
    Name(String),
    Placeholder(String),
    Required(bool),
    Disabled(bool),
    Kind(InputKind),
    Value(String),
    Checked(bool),
    Href(String),
    OnClick,
    OnSubmit,
    OnInput,
    OnCheck,
}

/// 検査用の木。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Node {
    Text(String),
    Element {
        tag: Tag,
        attrs: Vec<Attr>,
        children: Vec<Node>,
    },
    Fragment(Vec<Node>),
}

/// `UiError` のうち検査が返す腕（`HostFailure` はホスト側）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiCheckError {
    InvalidTree,
    InvalidUrl,
    LimitExceeded,
}

/// マウント上限（決定 5）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub max_depth: usize,
    pub max_nodes: usize,
    pub max_attrs: usize,
    pub max_string_bytes: usize,
    pub max_total_string_bytes: u64,
    pub max_url_bytes: usize,
}

/// ADR 0040 決定 5 の初版の上限。
pub const LIMITS: Limits = Limits {
    max_depth: 256,
    max_nodes: 10_000,
    max_attrs: 32,
    max_string_bytes: 1 << 20,
    max_total_string_bytes: 8 << 20,
    max_url_bytes: 4096,
};

fn attr_key(a: &Attr) -> u8 {
    match a {
        Attr::Id(_) => 0,
        Attr::Class(_) => 1,
        Attr::Title(_) => 2,
        Attr::For(_) => 3,
        Attr::Name(_) => 4,
        Attr::Placeholder(_) => 5,
        Attr::Required(_) => 6,
        Attr::Disabled(_) => 7,
        Attr::Kind(_) => 8,
        Attr::Value(_) => 9,
        Attr::Checked(_) => 10,
        Attr::Href(_) => 11,
        Attr::OnClick => 12,
        Attr::OnSubmit => 13,
        Attr::OnInput => 14,
        Attr::OnCheck => 15,
    }
}

fn attr_string(a: &Attr) -> Option<&str> {
    match a {
        Attr::Id(s)
        | Attr::Class(s)
        | Attr::Title(s)
        | Attr::For(s)
        | Attr::Name(s)
        | Attr::Placeholder(s)
        | Attr::Value(s)
        | Attr::Href(s) => Some(s),
        _ => None,
    }
}

/// 要素 `tag`（Input は種類 `kind`）に属性・イベント `a` が適合するか（決定 3・4）。
fn attr_allowed(tag: Tag, kind: InputKind, a: &Attr) -> bool {
    let input = tag == Tag::Input;
    let area = tag == Tag::Textarea;
    let text_like = input && matches!(kind, InputKind::Text | InputKind::Password);
    match a {
        Attr::Id(_) | Attr::Class(_) | Attr::Title(_) => true,
        Attr::For(_) => tag == Tag::Label,
        Attr::Name(_) => matches!(tag, Tag::Input | Tag::Textarea | Tag::Button | Tag::Form),
        Attr::Placeholder(_) => text_like || area,
        Attr::Required(_) => text_like || (input && kind == InputKind::Checkbox) || area,
        Attr::Disabled(_) => matches!(tag, Tag::Input | Tag::Textarea | Tag::Button),
        Attr::Kind(_) => input,
        Attr::Value(_) => input || area,
        Attr::Checked(_) => input && kind == InputKind::Checkbox,
        Attr::Href(_) => tag == Tag::A,
        Attr::OnClick => tag == Tag::Button,
        Attr::OnSubmit => tag == Tag::Form,
        Attr::OnInput => text_like || area,
        Attr::OnCheck => input && kind == InputKind::Checkbox,
    }
}

/// 木を ADR 0040 の上限で検査する。
pub fn check_tree(root: &Node) -> Result<(), UiCheckError> {
    check_tree_with(root, &LIMITS)
}

/// 上限を差し替えて検査する（境界の試験用。通常は [`check_tree`]）。
pub fn check_tree_with(root: &Node, lim: &Limits) -> Result<(), UiCheckError> {
    let mut invalid = false;
    let mut exceeded = false;
    let mut nodes = 0usize;
    let mut total: u64 = 0;
    let mut ids: HashSet<&str> = HashSet::new();
    let mut stack: Vec<(&Node, usize)> = vec![(root, 1)];
    while let Some((node, depth)) = stack.pop() {
        nodes += 1;
        if nodes > lim.max_nodes || depth > lim.max_depth {
            exceeded = true;
        }
        match node {
            Node::Text(s) => {
                if s.len() > lim.max_string_bytes {
                    exceeded = true;
                }
                total += s.len() as u64;
            }
            Node::Fragment(children) => {
                for c in children.iter().rev() {
                    stack.push((c, depth + 1));
                }
            }
            Node::Element {
                tag,
                attrs,
                children,
            } => {
                if attrs.len() > lim.max_attrs {
                    exceeded = true;
                }
                let kind = attrs
                    .iter()
                    .find_map(|a| match a {
                        Attr::Kind(k) => Some(*k),
                        _ => None,
                    })
                    .unwrap_or(InputKind::Text);
                let mut seen = [false; 16];
                for a in attrs {
                    let k = attr_key(a) as usize;
                    if seen[k] || !attr_allowed(*tag, kind, a) {
                        invalid = true;
                    }
                    seen[k] = true;
                    if let Some(s) = attr_string(a) {
                        if s.len() > lim.max_string_bytes {
                            exceeded = true;
                        }
                        total += s.len() as u64;
                    }
                    if let Attr::Id(s) = a {
                        if !ids.insert(s.as_str()) {
                            invalid = true;
                        }
                    }
                }
                if matches!(tag, Tag::Input | Tag::Textarea) && !children.is_empty() {
                    invalid = true;
                }
                for c in children.iter().rev() {
                    stack.push((c, depth + 1));
                }
            }
        }
        if total > lim.max_total_string_bytes {
            exceeded = true;
        }
    }
    if invalid {
        Err(UiCheckError::InvalidTree)
    } else if exceeded {
        Err(UiCheckError::LimitExceeded)
    } else {
        Ok(())
    }
}

fn hex(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn bad_char(c: char) -> bool {
    c.is_control() || c.is_whitespace() || c == '\\'
}

/// `ui.url` の許可規則（決定 4）。許すのは `/` で始まる絶対パス（`//` 不可）と `#` で始まるフラグメントだけ。
/// 4096 UTF-8 bytes 超過は `LimitExceeded`、それ以外の違反は `InvalidUrl`。
pub fn check_url(value: &str) -> Result<(), UiCheckError> {
    if value.len() > LIMITS.max_url_bytes {
        return Err(UiCheckError::LimitExceeded);
    }
    let invalid = Err(UiCheckError::InvalidUrl);
    if value.chars().any(bad_char) {
        return invalid;
    }
    let first = value.as_bytes().first().copied();
    let path = first == Some(b'/');
    if !(path || first == Some(b'#')) || value.starts_with("//") {
        return invalid;
    }
    let b = value.as_bytes();
    let mut dec: Vec<u8> = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let (Some(h), Some(l)) = (
                b.get(i + 1).copied().and_then(hex),
                b.get(i + 2).copied().and_then(hex),
            ) else {
                return invalid;
            };
            dec.push(h * 16 + l);
            i += 3;
        } else {
            dec.push(b[i]);
            i += 1;
        }
    }
    if let Ok(s) = std::str::from_utf8(&dec) {
        if s.chars().any(bad_char) || (path && s.starts_with("//")) {
            return invalid;
        }
    } else if dec
        .iter()
        .any(|&c| c < 0x20 || c == 0x7f || c == b' ' || c == b'\\')
        || (path && dec.starts_with(b"//"))
    {
        return invalid;
    }
    Ok(())
}
