//! Issue #999（ADR 0085 決定 4 の H3）: 同一の入力に対する `sigil lsp` と `sigil check`／`sigil spec` の一致試験。
//!
//! 「IDE 稼働中も LSP が通常どおり動く」の本体側の根拠（確認方法は `docs/lsp-consistency.md`）。
//! - 診断: LSP が出す診断と `sigil check --json` の診断が、同じ入力で同じ誤り（種類・行・列・文言）を指す。
//! - 仕様: LSP の hover が返す文字列と `sigil spec --json` の `text` が、同じ項目で一致する。
//!
//! どちらかがずれる（片方だけ変える）と落ちる。LSP の機能の試験は `m6_lsp.rs` にある。

#![allow(dead_code)]

use sigil::json::{obj, parse, Value};
use sigil::lsp::{path_to_uri, read_frame, Frame, MAX_BODY};
use std::io::{BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

struct Client {
    child: Child,
    stdin: Option<ChildStdin>,
    out: Receiver<Frame>,
}

const WAIT: Duration = Duration::from_secs(10);

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Client {
    fn start(env: &[(&str, &str)]) -> Client {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_sigil"));
        cmd.arg("lsp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        for (k, v) in env {
            cmd.env(k, v);
        }
        let mut child = cmd.spawn().unwrap();
        let stdin = child.stdin.take();
        // 読み取りは別のスレッドで行い、待ちすぎたらテストを失敗させる（hang させない）。
        let mut rd = BufReader::new(child.stdout.take().unwrap());
        let (tx, out) = channel();
        std::thread::spawn(move || loop {
            let f = read_frame(&mut rd, MAX_BODY);
            let end = matches!(f, Frame::Eof | Frame::Broken(_));
            if tx.send(f).is_err() || end {
                break;
            }
        });
        Client { child, stdin, out }
    }

    fn raw(&mut self, bytes: &[u8]) {
        let w = self.stdin.as_mut().unwrap();
        w.write_all(bytes).unwrap();
        w.flush().unwrap();
    }

    fn send(&mut self, v: Value) {
        let body = v.to_json();
        self.raw(format!("Content-Length: {}\r\n\r\n{body}", body.len()).as_bytes());
    }

    fn recv(&mut self) -> Value {
        match self.out.recv_timeout(WAIT) {
            Ok(Frame::Body(b)) => parse(std::str::from_utf8(&b).unwrap()).unwrap(),
            f => panic!("本文が来ない: {f:?}"),
        }
    }

    /// 終了を待って終了コードを返す（待ちすぎたら失敗）。
    fn exit_code(&mut self) -> i32 {
        let t = Instant::now();
        loop {
            if let Some(st) = self.child.try_wait().unwrap() {
                return st.code().unwrap_or(-1);
            }
            assert!(t.elapsed() < WAIT, "終了しない");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn request(&mut self, id: i64, method: &str, params: Value) {
        self.send(obj(vec![
            ("jsonrpc", "2.0".into()),
            ("id", id.into()),
            ("method", method.into()),
            ("params", params),
        ]));
    }

    fn notify(&mut self, method: &str, params: Value) {
        self.send(obj(vec![
            ("jsonrpc", "2.0".into()),
            ("method", method.into()),
            ("params", params),
        ]));
    }

    fn initialize(&mut self, encodings: &[&str]) -> Value {
        let general = obj(vec![(
            "positionEncodings",
            Value::Arr(encodings.iter().map(|e| (*e).into()).collect()),
        )]);
        let caps = obj(vec![("general", general)]);
        self.request(1, "initialize", obj(vec![("capabilities", caps)]));
        let r = self.recv();
        self.notify("initialized", obj(vec![]));
        r
    }

    /// ワークスペースの根（`rootUri`）つきの `initialize`。
    fn initialize_root(&mut self, root: &Path) {
        let caps = obj(vec![("general", obj(vec![]))]);
        let params = obj(vec![
            ("capabilities", caps),
            ("rootUri", path_to_uri(root).into()),
        ]);
        self.request(1, "initialize", params);
        self.recv();
        self.notify("initialized", obj(vec![]));
    }

    fn open(&mut self, path: &Path, text: &str) {
        let doc = obj(vec![
            ("uri", path_to_uri(path).into()),
            ("languageId", "sigil".into()),
            ("version", 1i64.into()),
            ("text", text.into()),
        ]);
        self.notify("textDocument/didOpen", obj(vec![("textDocument", doc)]));
    }

    fn change(&mut self, path: &Path, text: &str) {
        let doc = obj(vec![("uri", path_to_uri(path).into())]);
        let change = obj(vec![("text", text.into())]);
        self.notify(
            "textDocument/didChange",
            obj(vec![
                ("textDocument", doc),
                ("contentChanges", Value::Arr(vec![change])),
            ]),
        );
    }

    fn close(&mut self, path: &Path) {
        let doc = obj(vec![("uri", path_to_uri(path).into())]);
        self.notify("textDocument/didClose", obj(vec![("textDocument", doc)]));
    }

    /// 次の `publishDiagnostics` の (URI, 診断の配列)。
    fn publish(&mut self) -> (String, Vec<Value>) {
        let m = self.recv();
        assert_eq!(
            m.get("method").and_then(Value::as_str),
            Some("textDocument/publishDiagnostics"),
            "{m}"
        );
        let p = m.get("params").unwrap();
        let uri = p.get("uri").and_then(Value::as_str).unwrap().to_string();
        let d = p.get("diagnostics").and_then(Value::as_array).unwrap();
        (uri, d.to_vec())
    }

    /// `n` 件の `publishDiagnostics` を受けて、URI の順に並べる。
    fn publishes(&mut self, n: usize) -> Vec<(String, Vec<Value>)> {
        let mut v: Vec<_> = (0..n).map(|_| self.publish()).collect();
        v.sort_by(|a, b| a.0.cmp(&b.0));
        v
    }

    /// `shutdown` の応答までに届いた通知を集め、`exit` して終了コードを返す。
    fn finish(mut self) -> (Vec<(String, Vec<Value>)>, i32) {
        self.request(99, "shutdown", Value::Null);
        let mut got = vec![];
        loop {
            let m = self.recv();
            if m.get("id").and_then(Value::as_i64) == Some(99) {
                break;
            }
            let p = m.get("params").unwrap();
            let uri = p.get("uri").and_then(Value::as_str).unwrap().to_string();
            let d = p.get("diagnostics").and_then(Value::as_array).unwrap();
            got.push((uri, d.to_vec()));
        }
        self.notify("exit", Value::Null);
        drop(self.stdin.take());
        (got, self.exit_code())
    }

    fn hover(&mut self, path: &Path, line: i64, ch: i64) -> Option<String> {
        let pos = obj(vec![("line", line.into()), ("character", ch.into())]);
        let doc = obj(vec![("uri", path_to_uri(path).into())]);
        self.request(
            7,
            "textDocument/hover",
            obj(vec![("textDocument", doc), ("position", pos)]),
        );
        let r = self.recv();
        assert_eq!(r.get("id").and_then(Value::as_i64), Some(7), "{r}");
        let v = r.get("result").unwrap();
        if *v == Value::Null {
            return None;
        }
        let c = v.get("contents").unwrap();
        assert_eq!(c.get("kind").and_then(Value::as_str), Some("plaintext"));
        Some(c.get("value").and_then(Value::as_str).unwrap().to_string())
    }
}

fn root(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "sigil-lsp-consistency-999-{}-{name}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// ソースを、`module` の宣言の名前に対応するパス（`<根>/a/b.sigil`）に置く。
fn stage(root: &Path, text: &str) -> PathBuf {
    let name = text
        .lines()
        .find_map(|l| l.strip_prefix("module "))
        .unwrap()
        .trim()
        .replace('.', "/");
    let p = root.join(format!("{name}.sigil"));
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(&p, text).unwrap();
    p
}

fn cli(args: &[&str]) -> (i32, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_sigil"))
        .args(args)
        .output()
        .unwrap();
    (
        o.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&o.stdout).into_owned(),
    )
}

/// `sigil check --json` の診断（`file` が `p` のもの）。
fn check_diags(root: &Path, p: &Path) -> Vec<Value> {
    let (_, out) = cli(&[
        "check",
        "--json",
        "--root",
        root.to_str().unwrap(),
        p.to_str().unwrap(),
    ]);
    let v = parse(&out).unwrap_or_else(|e| panic!("{e}\n{out}"));
    v.get("diagnostics").unwrap().as_array().unwrap().to_vec()
}

/// LSP が `p` を開いたときに `p` へ出す診断。
fn lsp_diags(root: &Path, p: &Path, text: &str) -> Vec<Value> {
    let mut c = Client::start(&[]);
    c.initialize_root(root);
    c.open(p, text);
    let (uri, d) = c.publish();
    assert_eq!(uri, path_to_uri(p));
    assert_eq!(c.finish().1, 0);
    d
}

/// 診断の一致: 件数・種類（LSP の `code`）・行・列・文言。LSP の位置は 0 始まり、`check` は 1 始まり（列は ASCII の入力で比べる）。
fn assert_same_diagnostics(what: &str, root: &Path, p: &Path, text: &str) {
    let l = lsp_diags(root, p, text);
    let k = check_diags(root, p);
    assert_eq!(l.len(), k.len(), "{what}: 件数\nLSP: {l:?}\ncheck: {k:?}");
    for (a, b) in l.iter().zip(&k) {
        let start = a.get("range").unwrap().get("start").unwrap();
        let line = start.get("line").and_then(Value::as_i64).unwrap() + 1;
        let col = start.get("character").and_then(Value::as_i64).unwrap() + 1;
        assert_eq!(a.get("code"), b.get("kind"), "{what}: 種類");
        assert_eq!(
            Some(line),
            b.get("line").and_then(Value::as_i64),
            "{what}: 行"
        );
        assert_eq!(
            Some(col),
            b.get("col").and_then(Value::as_i64),
            "{what}: 列"
        );
        assert_eq!(a.get("message"), b.get("message"), "{what}: 文言");
        assert_eq!(a.get("source").and_then(Value::as_str), Some("sigil"));
    }
}

fn module_src(name: &str, effects: &str, body: &str) -> String {
    format!(
        "module m.{name}\n  targets server\n  trust none\n\nfn f(n: Int) -> Int\n  intent \"x\"\n  requires none\n  ensures none\n  effects {effects}\n{{\n{body}\n}}\n"
    )
}

#[test]
fn lsp_and_check_agree_on_diagnostics() {
    let r = root("diag");
    // (名前, 効果, 本体)。正常と、誤りの段階（型・効果・字句・構文）ごと。
    let cases = [
        ("ok", "none", "  return n;"),
        ("type", "none", "  return true;"),
        ("effect", "of(z)", "  return n;"),
        ("lex", "none", "\treturn n;"),
        ("syntax", "none", "  return n"),
    ];
    for (name, eff, body) in cases {
        let text = module_src(name, eff, body);
        let p = stage(&r, &text);
        assert_same_diagnostics(name, &r, &p, &text);
        let n = check_diags(&r, &p).len();
        assert_eq!(n, usize::from(name != "ok"), "{name}: 誤りの有無");
    }
}

#[test]
fn lsp_and_check_agree_on_the_repository_examples() {
    // 例は `module` の名前が配置と合わないので、根の下に名前どおりに複製して開く（`m6_lsp.rs` と同じ）。
    let r = root("examples");
    for rel in [
        "01-average/c-brace.sigil",
        "03-ownership/ownership.sigil",
        "05-control/control.sigil",
    ] {
        let text = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("examples")
                .join(rel),
        )
        .unwrap();
        let p = stage(&r, &text);
        assert_same_diagnostics(rel, &r, &p, &text);
        assert!(check_diags(&r, &p).is_empty(), "{rel}");
    }
}

const ALL: &str = "module m.all\n  targets browser, server\n  trust none\n\ntype Port = Int where self >= 1 && self <= 65535;\n\nstruct Pair<T: Equatable + Sendable>\n{\n  a: T,\n  b: T,\n}\n\nenum Shape\n{\n  Dot,\n  Circle(Int),\n  Rect(Int, Int),\n}\n\npub trait Show {\n  fn show(self: &Self) -> String\n    intent \"見せる\"\n    requires none\n    ensures none\n    effects none;\n}\n\nfn id<T>(x: T) -> T\n  intent \"恒等\"\n  requires x == x\n  ensures result == x\n  effects none\n{\n  return x;\n}\n\nimpl Pair<Int>\n{\n  fn first(p: &Pair<Int>) -> Int\n    intent \"最初\"\n    requires none\n    ensures none\n    effects none\n  {\n    return p.a;\n  }\n}\n\nimpl Show for Shape {\n  fn show(self: &Shape) -> String\n    intent \"見せる\"\n    requires none\n    ensures none\n    effects none\n  {\n    return \"s\";\n  }\n}\n";

/// hover の末尾の契約の検証の行（ADR 0094 決定 5）を外した本体と、その行。行は関数・メソッドで契約を持つものだけに付く。
fn split_contract_line(got: &str) -> (&str, Option<&str>) {
    match got.rfind("契約の検証: ") {
        Some(i) if got[..i].ends_with('\n') && got[i..].matches('\n').count() == 1 => {
            (&got[..i], Some(got[i..].trim_end()))
        }
        _ => (got, None),
    }
}

/// `name` が単語として現れる最初の列（0 始まり、ASCII の行）。
fn word_col(line: &str, name: &str) -> Option<usize> {
    let b = line.as_bytes();
    let id = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    (0..line.len().saturating_sub(name.len() - 1)).find(|&i| {
        line[i..].starts_with(name)
            && (i == 0 || !id(b[i - 1]))
            && b.get(i + name.len()).is_none_or(|&c| !id(c))
    })
}

#[test]
fn lsp_hover_equals_spec_json_text_for_every_item() {
    let r = root("spec");
    let p = stage(&r, ALL);
    let (code, out) = cli(&[
        "spec",
        "--json",
        "--root",
        r.to_str().unwrap(),
        p.to_str().unwrap(),
    ]);
    assert_eq!(code, 0, "{out}");
    let spec = parse(&out).unwrap();
    let items = spec.get("items").unwrap().as_array().unwrap();
    let lines: Vec<&str> = ALL.split('\n').collect();
    let mut c = Client::start(&[]);
    c.initialize_root(&r);
    c.open(&p, ALL);
    c.publish();
    let mut seen = vec![];
    for it in items {
        let kind = it.get("kind").unwrap().as_str().unwrap();
        let name = it.get("name").unwrap().as_str().unwrap();
        // 型・構造体・列挙型・トレイト・関数・メソッド。宣言の名前の上で hover する。
        let short = name.rsplit('.').next().unwrap();
        let line = it
            .get("span")
            .unwrap()
            .get("line")
            .and_then(Value::as_i64)
            .unwrap() as usize
            - 1;
        let col = word_col(lines[line], short)
            .unwrap_or_else(|| panic!("{name}: 宣言の行に名前が無い: {}", lines[line]));
        let got = c.hover(&p, line as i64, col as i64).unwrap();
        let want = it.get("text").unwrap().as_str().unwrap();
        let (body, ctr) = split_contract_line(&got);
        assert_eq!(body, want, "{kind} {name}");
        // 契約の行は、関数・メソッドで `requires`／`ensures` が `none` でないものだけ。
        let has_contract = matches!(kind, "fn" | "method")
            && want.lines().any(|l| {
                let l = l.trim_start();
                (l.starts_with("事前条件:") || l.starts_with("事後条件:")) && !l.ends_with("なし")
            });
        assert_eq!(ctr.is_some(), has_contract, "{kind} {name}: {got}");
        seen.push(kind.to_string());
    }
    for k in ["type", "struct", "enum", "trait", "fn", "method"] {
        assert!(seen.iter().any(|x| x == k), "{k} の項目が試料に無い");
    }
    // 契約の正規形（`sigil spec` の `requires`／`ensures`）が hover の文字列に入っている。
    let id = items
        .iter()
        .find(|i| i.get("name").unwrap().as_str() == Some("id"))
        .unwrap();
    let t = id.get("text").unwrap().as_str().unwrap();
    assert!(
        t.contains("事前条件: x == x\n") && t.contains("事後条件: result == x\n"),
        "{t}"
    );
    assert_eq!(c.finish().1, 0);
}

#[test]
fn lsp_hover_follows_the_spec_after_an_edit() {
    // 文書を変えると、hover は変えた後の仕様に変わり、`sigil spec` に同じ文を渡したものと一致する（保存前の編集も同じ）。
    let r = root("edit");
    let p = stage(&r, ALL);
    let edited = ALL.replace("requires x == x", "requires x != x");
    let mut c = Client::start(&[]);
    c.initialize_root(&r);
    c.open(&p, ALL);
    c.publish();
    c.change(&p, &edited);
    c.publish();
    let line = ALL
        .split('\n')
        .position(|l| l.starts_with("fn id<T>"))
        .unwrap() as i64;
    let got = c.hover(&p, line, 3).unwrap();
    assert!(got.contains("事前条件: x != x\n"), "{got}");
    let spec = sigil::spec::extract(&edited).unwrap().to_json();
    let want = spec
        .get("items")
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i.get("name").unwrap().as_str() == Some("id"))
        .unwrap()
        .get("text")
        .unwrap()
        .as_str()
        .unwrap()
        .to_string();
    let (body, ctr) = split_contract_line(&got);
    assert_eq!(body, want);
    // 契約を持つ関数なので、状態の行が付く（`x != x` は充足不能で、証明済みにはならない）。
    let ctr = ctr.expect("契約の行");
    assert!(!ctr.contains("証明済み"), "{ctr}");
    assert_eq!(c.finish().1, 0);
}

#[test]
fn lsp_has_no_sigil_spec_method_and_hover_is_the_spec_window() {
    // ADR 0043 決定 5 の `sigil/spec` という名のメソッドは実装しない（hover が担う。`docs/lsp-consistency.md`）。
    // 未対応の要求として -32601 を返し、サーバーは落ちずに hover に応える。
    let r = root("name");
    let p = stage(&r, ALL);
    let mut c = Client::start(&[]);
    let init = c.initialize(&[]);
    let caps = init.get("result").unwrap().get("capabilities").unwrap();
    assert_eq!(caps.get("hoverProvider"), Some(&Value::Bool(true)));
    c.open(&p, ALL);
    c.publish();
    c.request(5, "sigil/spec", obj(vec![]));
    let e = c.recv();
    assert_eq!(
        e.get("error").unwrap().get("code").and_then(Value::as_i64),
        Some(-32601),
        "{e}"
    );
    let line = ALL
        .split('\n')
        .position(|l| l.starts_with("fn id<T>"))
        .unwrap() as i64;
    assert!(c.hover(&p, line, 3).is_some());
    assert_eq!(c.finish().1, 0);
}
