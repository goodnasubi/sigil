//! Issue #887（P2-2 実装段 2: 木の意味検査と `ui.url` 検証の核。ADR 0040 決定 3・4・5）の試験。
//! DOM 描画なしの純粋な検査（`sigil::ui_check`）を確かめる。`ui.*` を含むプログラムの未対応拒否の維持は `tests/ui_stage1_883.rs` が引き続き確かめる。

use sigil::ui_check::{
    check_tree, check_tree_with, check_url, Attr, InputKind, Limits, Node, Tag, UiCheckError,
    LIMITS,
};

fn el(tag: Tag, attrs: Vec<Attr>, children: Vec<Node>) -> Node {
    Node::Element {
        tag,
        attrs,
        children,
    }
}
fn text(s: &str) -> Node {
    Node::Text(s.to_string())
}
fn id(s: &str) -> Attr {
    Attr::Id(s.to_string())
}
fn input(kind: InputKind, attrs: Vec<Attr>) -> Node {
    let mut a = vec![Attr::Kind(kind)];
    a.extend(attrs);
    el(Tag::Input, a, vec![])
}
fn tree_err(n: &Node) -> Option<UiCheckError> {
    check_tree(n).err()
}

#[test]
fn counter_tree_passes() {
    let n = el(
        Tag::Div,
        vec![],
        vec![
            text("0"),
            el(Tag::Button, vec![Attr::OnClick], vec![text("増やす")]),
        ],
    );
    assert_eq!(check_tree(&n), Ok(()));
}

#[test]
fn form_tree_passes() {
    let n = Node::Fragment(vec![
        el(Tag::Label, vec![Attr::For("n".into())], vec![text("名前")]),
        el(
            Tag::Form,
            vec![Attr::OnSubmit, Attr::Name("f".into())],
            vec![
                input(
                    InputKind::Text,
                    vec![
                        id("n"),
                        Attr::Placeholder("x".into()),
                        Attr::Required(true),
                        Attr::OnInput,
                    ],
                ),
                // 種類を省略した Input は Text 既定で on_input を許す。
                el(
                    Tag::Input,
                    vec![Attr::OnInput, Attr::Value("v".into())],
                    vec![],
                ),
                input(
                    InputKind::Checkbox,
                    vec![Attr::Checked(true), Attr::Required(false), Attr::OnCheck],
                ),
                input(
                    InputKind::Submit,
                    vec![Attr::Value("送信".into()), Attr::Disabled(false)],
                ),
                el(
                    Tag::Textarea,
                    vec![
                        Attr::Value("t".into()),
                        Attr::OnInput,
                        Attr::Placeholder("p".into()),
                    ],
                    vec![],
                ),
                el(
                    Tag::Button,
                    vec![Attr::Disabled(true), Attr::Name("b".into())],
                    vec![],
                ),
                el(
                    Tag::A,
                    vec![Attr::Href("/x".into()), Attr::Title("t".into())],
                    vec![text("link")],
                ),
            ],
        ),
    ]);
    assert_eq!(check_tree(&n), Ok(()));
}

#[test]
fn markup_in_text_is_just_text() {
    let n = el(
        Tag::P,
        vec![Attr::Title("<script>".into())],
        vec![text("<script>alert(1)</script>&\"'")],
    );
    assert_eq!(check_tree(&n), Ok(()));
}

#[test]
fn duplicate_id_and_attrs_rejected() {
    let d = el(
        Tag::Div,
        vec![],
        vec![
            el(Tag::P, vec![id("a")], vec![]),
            el(Tag::P, vec![id("a")], vec![]),
        ],
    );
    assert_eq!(tree_err(&d), Some(UiCheckError::InvalidTree));
    let d = el(Tag::Div, vec![id("a"), id("b")], vec![]);
    assert_eq!(tree_err(&d), Some(UiCheckError::InvalidTree));
    let d = el(Tag::Button, vec![Attr::OnClick, Attr::OnClick], vec![]);
    assert_eq!(tree_err(&d), Some(UiCheckError::InvalidTree));
    // 別の要素で同じ属性は重複ではない。
    let d = el(
        Tag::Div,
        vec![Attr::Class("a".into())],
        vec![el(Tag::P, vec![Attr::Class("a".into())], vec![])],
    );
    assert_eq!(check_tree(&d), Ok(()));
}

#[test]
fn nonconforming_attrs_and_events_rejected() {
    let bad = [
        el(Tag::Div, vec![Attr::For("x".into())], vec![]),
        el(Tag::Div, vec![Attr::Name("x".into())], vec![]),
        el(Tag::Div, vec![Attr::Href("/x".into())], vec![]),
        el(Tag::Div, vec![Attr::Kind(InputKind::Text)], vec![]),
        el(Tag::Div, vec![Attr::Value("v".into())], vec![]),
        el(Tag::Div, vec![Attr::Disabled(true)], vec![]),
        el(Tag::Div, vec![Attr::OnClick], vec![]),
        el(Tag::Button, vec![Attr::OnSubmit], vec![]),
        el(Tag::Form, vec![Attr::OnClick], vec![]),
        el(Tag::Button, vec![Attr::Value("v".into())], vec![]),
        el(Tag::Label, vec![Attr::Name("n".into())], vec![]),
        el(Tag::A, vec![Attr::For("x".into())], vec![]),
        input(InputKind::Checkbox, vec![Attr::OnInput]),
        input(InputKind::Checkbox, vec![Attr::Placeholder("p".into())]),
        input(InputKind::Text, vec![Attr::OnCheck]),
        input(InputKind::Text, vec![Attr::Checked(true)]),
        input(InputKind::Submit, vec![Attr::Required(true)]),
        input(InputKind::Button, vec![Attr::OnClick]),
        el(Tag::Textarea, vec![Attr::Checked(true)], vec![]),
        el(Tag::Textarea, vec![Attr::Kind(InputKind::Text)], vec![]),
        el(Tag::Textarea, vec![Attr::OnCheck], vec![]),
    ];
    for (i, n) in bad.iter().enumerate() {
        assert_eq!(tree_err(n), Some(UiCheckError::InvalidTree), "case {i}");
    }
}

#[test]
fn input_and_textarea_have_no_children() {
    for t in [Tag::Input, Tag::Textarea] {
        assert_eq!(
            tree_err(&el(t, vec![], vec![text("x")])),
            Some(UiCheckError::InvalidTree)
        );
        assert_eq!(
            tree_err(&el(t, vec![], vec![Node::Fragment(vec![])])),
            Some(UiCheckError::InvalidTree)
        );
        assert_eq!(check_tree(&el(t, vec![], vec![])), Ok(()));
    }
}

fn chain(depth: usize) -> Node {
    let mut n = text("x");
    for _ in 1..depth {
        n = el(Tag::Div, vec![], vec![n]);
    }
    n
}

#[test]
fn depth_boundary() {
    assert_eq!(check_tree(&chain(256)), Ok(()));
    assert_eq!(tree_err(&chain(257)), Some(UiCheckError::LimitExceeded));
    // 深い木でも検査はスタックを溢れさせない（drop も反復で行う）。
    let deep = chain(300_000);
    assert_eq!(tree_err(&deep), Some(UiCheckError::LimitExceeded));
    std::mem::forget(deep);
}

#[test]
fn node_count_boundary() {
    let n = |k: usize| Node::Fragment((0..k - 1).map(|_| text("a")).collect());
    assert_eq!(check_tree(&n(10_000)), Ok(()));
    assert_eq!(tree_err(&n(10_001)), Some(UiCheckError::LimitExceeded));
}

#[test]
fn attr_count_boundary() {
    // 既定の上限 32 は、重複なしの適合属性では届かない（重複は InvalidTree が優先）。上限の比較は差し替えで確かめる。
    let lim = Limits {
        max_attrs: 3,
        ..LIMITS
    };
    let ok = el(
        Tag::Div,
        vec![id("a"), Attr::Class("c".into()), Attr::Title("t".into())],
        vec![],
    );
    let over = el(
        Tag::Div,
        vec![
            id("a"),
            Attr::Class("c".into()),
            Attr::Title("t".into()),
            Attr::Name("n".into()),
        ],
        vec![],
    );
    assert_eq!(check_tree_with(&ok, &lim), Ok(()));
    // Name は Div に不適合なので InvalidTree。適合する属性で超過させる。
    assert_eq!(check_tree_with(&over, &lim), Err(UiCheckError::InvalidTree));
    let b = el(
        Tag::Button,
        vec![
            id("a"),
            Attr::Class("c".into()),
            Attr::Title("t".into()),
            Attr::Name("n".into()),
        ],
        vec![],
    );
    assert_eq!(check_tree_with(&b, &lim), Err(UiCheckError::LimitExceeded));
    // イベントも数える。
    let e = el(
        Tag::Button,
        vec![
            id("a"),
            Attr::Class("c".into()),
            Attr::Title("t".into()),
            Attr::OnClick,
        ],
        vec![],
    );
    assert_eq!(check_tree_with(&e, &lim), Err(UiCheckError::LimitExceeded));
    // 既定の上限では 33 個は必ず重複を含み InvalidTree が優先される。
    let many = el(
        Tag::Div,
        (0..33).map(|_| Attr::Class("c".into())).collect(),
        vec![],
    );
    assert_eq!(tree_err(&many), Some(UiCheckError::InvalidTree));
}

#[test]
fn string_size_boundaries() {
    let s = |n: usize| "a".repeat(n);
    assert_eq!(check_tree(&text(&s(1 << 20))), Ok(()));
    assert_eq!(
        tree_err(&text(&s((1 << 20) + 1))),
        Some(UiCheckError::LimitExceeded)
    );
    // 属性の文字列値も単一文字列の上限に含まれる。
    assert_eq!(
        check_tree(&el(Tag::Div, vec![Attr::Class(s(1 << 20))], vec![])),
        Ok(())
    );
    assert_eq!(
        tree_err(&el(Tag::Div, vec![Attr::Class(s((1 << 20) + 1))], vec![])),
        Some(UiCheckError::LimitExceeded)
    );
    // UTF-8 のバイト数で数える（3 バイト文字）。
    assert_eq!(
        tree_err(&text(&"あ".repeat((1 << 20) / 3 + 1))),
        Some(UiCheckError::LimitExceeded)
    );
    // 合計: 8 MiB ちょうどは正常、+1 は拒否（text と属性値の合計）。
    let eight = Node::Fragment((0..8).map(|_| text(&s(1 << 20))).collect());
    assert_eq!(check_tree(&eight), Ok(()));
    let nine = Node::Fragment(
        (0..8)
            .map(|_| text(&s(1 << 20)))
            .chain([el(Tag::Div, vec![Attr::Class("a".into())], vec![])])
            .collect(),
    );
    assert_eq!(tree_err(&nine), Some(UiCheckError::LimitExceeded));
}

#[test]
fn invalid_tree_wins_over_limit() {
    let n = Node::Fragment(vec![
        text(&"a".repeat((1 << 20) + 1)),
        el(Tag::Div, vec![Attr::OnClick], vec![]),
    ]);
    assert_eq!(tree_err(&n), Some(UiCheckError::InvalidTree));
}

#[test]
fn url_accepts() {
    for u in [
        "/",
        "/a/b?q=1&r=2",
        "/a%2Fb",
        "#",
        "#frag",
        "/%E3%81%82",
        "/a#b",
        "/%7e",
    ] {
        assert_eq!(check_url(u), Ok(()), "{u}");
    }
}

#[test]
fn url_rejects() {
    let bad = [
        "",
        "//evil.example/x",
        "http://x/",
        "https://x/",
        "javascript:alert(1)",
        "data:text/html,x",
        "mailto:a@b",
        "a/b",
        "./a",
        "../a",
        "?q=1",
        " /a",
        "/a b",
        "/a\tb",
        "/a\nb",
        "/a\u{0}b",
        "/a\u{7f}b",
        "/a\\b",
        "\\a",
        "/a\u{3000}b",
        "/%",
        "/%1",
        "/%zz",
        "/%G0",
        "/a%2",
        "#%x",
        "/%0A",
        "/%09",
        "/%20",
        "/%00",
        "/%7F",
        "/%5C",
        "/%5c",
        "/%C2%A0x",
        "/%E3%80%80",
        "/%2F/evil",
        "/%2f%2fevil",
        "#a%0Ab",
    ];
    for u in bad {
        assert_eq!(check_url(u), Err(UiCheckError::InvalidUrl), "{u:?}");
    }
}

#[test]
fn url_length_boundary() {
    let ok = format!("/{}", "a".repeat(4095));
    assert_eq!(ok.len(), 4096);
    assert_eq!(check_url(&ok), Ok(()));
    let over = format!("/{}", "a".repeat(4096));
    assert_eq!(check_url(&over), Err(UiCheckError::LimitExceeded));
}
