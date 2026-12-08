//! P2-3 段 3（Issue #909）: `server.router/handle/handle_auth` の境界検証パイプライン（ADR 0041 決定 3）。
//! ソケットなしで `Router.dispatch` を呼び、評価器とネイティブの結果を突き合わせる。
mod common;

use sigil::exec::{Arg, Options};
use std::process::Command;

const DRIVER: &str = include_str!("data/server_stage3_909.sigil");

const OK_HEADERS: &str = "200|application/json; charset=utf-8|nosniff|no-store||";

fn request(method: &str, target: &str, headers: &str, body: &str) -> String {
    format!(
        "{method} {target} HTTP/1.1\r\nHost: local\r\n{headers}Content-Length: {}\r\n\r\n{body}",
        body.len()
    )
}

fn echo_json(extra: &str) -> String {
    format!(
        r#"{{"name":"a\"b","age":30,"tags":["x","y"],"pos":[1,-2],"maybe":{{"Some":[5]}},"inner":{{"flag":true,"kind":{{"Pair":[7,false]}}}},"nothing":null{extra}}}"#
    )
}

fn percent(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

fn cases() -> Vec<(String, String)> {
    let mut cases: Vec<(String, String)> = Vec::new();
    let mut add = |req: String, expected: &str| cases.push((req, expected.to_string()));
    let ok = echo_json("");
    // 正常: POST の本文・GET の req クエリ・認証つき・Unit。
    add(
        request("POST", "/echo", "", &ok),
        &format!("{OK_HEADERS}{ok}"),
    );
    add(
        request("GET", &format!("/echo-get?req={}", percent(&ok)), "", ""),
        &format!("{OK_HEADERS}{ok}"),
    );
    add(
        request(
            "POST",
            "/who",
            "Authorization: Bearer valid\r\n",
            r#"{"n":1}"#,
        ),
        &format!(r#"{OK_HEADERS}{{"who":"alice"}}"#),
    );
    add(
        request("POST", "/nothing", "", "null"),
        &format!("{OK_HEADERS}null"),
    );
    // ルーティング（404/405）。
    add(
        request("GET", "/echo", "", ""),
        "405|text/plain; charset=utf-8||||method not allowed",
    );
    add(
        request("POST", "/echo-get", "", &ok),
        "405|text/plain; charset=utf-8||||method not allowed",
    );
    add(
        request("POST", "/missing", "", &ok),
        "404|text/plain; charset=utf-8||||not found",
    );
    // 認証（一律 401 + WWW-Authenticate: Bearer。検証器の内部の理由は応答に出ない）。
    let unauth = "401|text/plain; charset=utf-8||no-store|Bearer|unauthorized";
    add(request("POST", "/who", "", r#"{"n":1}"#), unauth);
    add(
        request(
            "POST",
            "/who",
            "Authorization: Bearer wrong\r\n",
            r#"{"n":1}"#,
        ),
        unauth,
    );
    // 入力検証: 構文・深さは 400、スキーマ・篩型・範囲は 422。
    let bad = "400|text/plain; charset=utf-8||||bad request";
    let unprocessable = "422|text/plain; charset=utf-8||||unprocessable content";
    add(request("POST", "/echo", "", "{"), bad);
    add(request("POST", "/echo", "", ""), bad);
    let deep = format!("{}0{}", "[".repeat(65), "]".repeat(65));
    add(request("POST", "/echo", "", &deep), bad);
    add(request("GET", "/echo-get", "", ""), bad);
    add(request("GET", "/echo-get?req=%7B", "", ""), bad);
    // 重複キーは解釈の段階で 400（後勝ちにも先勝ちにもしない）。
    add(
        request(
            "POST",
            "/who",
            "Authorization: Bearer valid\r\n",
            r#"{"n":1,"n":2}"#,
        ),
        bad,
    );
    for body in [
        // 欄の欠落・過剰・型違い・null。
        r#"{"name":"a"}"#.to_string(),
        echo_json(r#","extra":1"#),
        ok.replace(r#""name":"a\"b""#, r#""name":1"#),
        ok.replace(r#""tags":["x","y"]"#, r#""tags":null"#),
        // 篩型違反（Age は 0..=150）。
        ok.replace(r#""age":30"#, r#""age":151"#),
        ok.replace(r#""age":30"#, r#""age":-1"#),
        // Int は絶対値 2^53-1 以下の整数だけ。小数・指数は受けない。
        ok.replace(r#""age":30"#, r#""age":9007199254740992"#),
        ok.replace(r#""age":30"#, r#""age":1.5"#),
        ok.replace(r#""age":30"#, r#""age":"30""#),
        // 列挙型・組・Option・Unit の形。
        ok.replace(r#"{"Pair":[7,false]}"#, r#"{"Pair":[7]}"#),
        ok.replace(r#"{"Pair":[7,false]}"#, r#"{"Unknown":[7]}"#),
        ok.replace(r#"{"Pair":[7,false]}"#, r#""Pair""#),
        ok.replace(r#"{"Pair":[7,false]}"#, r#"{"Plain":[]}"#),
        ok.replace(r#""pos":[1,-2]"#, r#""pos":[1]"#),
        ok.replace(r#""maybe":{"Some":[5]}"#, r#""maybe":5"#),
        ok.replace(r#""nothing":null"#, r#""nothing":0"#),
    ] {
        add(request("POST", "/echo", "", &body), unprocessable);
    }
    // 上限（既定 64 KiB）: 本文が超えれば 413（解釈の前）。
    let big = format!(r#"{{"name":"{}"}}"#, "a".repeat(70_000));
    add(
        request("POST", "/echo", "", &big),
        "413|text/plain; charset=utf-8||||content too large",
    );
    // ハンドラの固定の誤りと、JSON に表せない応答は内部の詳細を返さない。
    add(
        request("POST", "/conflict", "", r#"{"n":1}"#),
        "409|text/plain; charset=utf-8||||conflict",
    );
    add(
        request("POST", "/big", "", r#"{"n":5000000000000000}"#),
        "500|text/plain; charset=utf-8||||internal server error",
    );
    add(
        request("POST", "/big", "", r#"{"n":3}"#),
        &format!(r#"{OK_HEADERS}{{"n":6}}"#),
    );
    cases
}

#[test]
fn typed_boundary_matches_native() {
    let cases = cases();
    let dir = common::native::scratch("server-stage3-909");
    let exe = dir.join("dispatch");
    sigil::native::build(&[DRIVER], "probe", &sigil::codegen::Opts::default(), &exe).unwrap();
    let sets: Vec<_> = cases
        .iter()
        .map(|(request, _)| vec![Arg::Str(request.clone())])
        .collect();
    sigil::verify::verify_sources(&[DRIVER], "probe").unwrap();
    let outcomes =
        sigil::ir_eval::run_roots_with(&[DRIVER], "probe", &sets, &Options::captured()).unwrap();
    for ((request, expected), root) in cases.iter().zip(outcomes.roots) {
        let value = root.unwrap();
        let shown: String = request.chars().take(160).collect();
        assert_eq!(value, format!("{expected:?}"), "{shown:?}");
        let native = Command::new(&exe).arg(request).output().unwrap();
        assert!(
            native.status.success(),
            "{}",
            String::from_utf8_lossy(&native.stderr)
        );
        assert_eq!(
            String::from_utf8(native.stdout)
                .unwrap()
                .lines()
                .last()
                .unwrap(),
            value,
            "{shown:?}"
        );
    }
    std::fs::remove_dir_all(dir).unwrap();
}
