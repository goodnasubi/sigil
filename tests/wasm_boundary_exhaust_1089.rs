//! Issue #1089: Wasm の入口引数変換で枯渇したとき、境界の停止を返して割り当て済みの値を解放する。
use std::process::Command;

const SOURCE: &str = r#"module app.main
  targets browser
  trust none

fn start(xs: List<String>) -> Int
  intent "文字列の個数を返す"
  requires none
  ensures none
  effects none
{
  return xs.len();
}

pub struct Payload {
  text: String,
  size: Int
}

pub type Checked = Payload where self.size > 0;

fn start_refined(xs: List<Checked>) -> Int
  intent "検査済みの要素数を返す"
  requires none
  ensures none
  effects none
{
  return xs.len();
}

fn start_with_prefix(prefix: String, xs: List<String>) -> Int
  intent "接頭辞の文字数と文字列の個数を足す"
  requires none
  ensures none
  effects none
{
  return prefix.char_count() + xs.len();
}
"#;

const DRIVER: &str = r#"
import assert from "node:assert/strict";
import { webcrypto } from "node:crypto";
import { readFileSync } from "node:fs";
import { load } from "./out.mjs";

globalThis.crypto ??= webcrypto;
globalThis.fetch = async (url) => new Response(readFileSync(url));
const [entry] = process.argv.slice(2);
const hasPrefix = entry === "start_with_prefix";
const isRefined = entry === "start_refined";
const traces = [];
const loaded = await load({ traceDrop: (v) => traces.push(v) });
assert.equal(loaded.ok, true, JSON.stringify(loaded.failure));

// 生成ローダーを通しながら初期ページ数に上限を絞る。後続の invoke でも同じメモリ・インスタンスを使い、
// 新規インスタンスによる初期化で解放漏れや枯渇状態が隠れないようにする。
const RealMemory = WebAssembly.Memory;
const RealInstance = WebAssembly.Instance;
let memory;
let instance;
let checks = 0;
let currentImports;
WebAssembly.Memory = function (desc) {
  assert.equal(desc.initial, 34, entry + " の初期ページ数");
  return memory ??= new RealMemory({ initial: desc.initial, maximum: desc.initial });
};
WebAssembly.Instance = function (module, imports) {
  assert.equal(imports.sigil_host.memory, memory);
  // インスタンスを固定しても、破棄トレースは現在の invoke の import に届ける。
  currentImports = imports;
  instance ??= new RealInstance(module, isRefined ? {
    ...imports,
    sigil_debug: {
      trace_byte: (byte) => currentImports.sigil_debug.trace_byte(byte),
      trace_end: () => currentImports.sigil_debug.trace_end(),
    },
  } : imports);
  if (!isRefined) return instance;
  return { exports: {
    ...instance.exports,
    bd_check_0: (...args) => {
      checks++;
      return instance.exports.bd_check_0(...args);
    },
  } };
};

// 静的データ、Wasm のスタックや初期ページ数、RESERVE／RESERVE_SMALL、破棄作業域の
// INITIAL_DROP_BLOCK、または割り当てのサイズ階級が変わると枯渇する位置も変わり得る。
// その場合は上の初期ページ数 34、下の要素数 20／17 と文字列長 60_000 を見直す。
// start_refined では、入口の引数全体が確保でき、最初の篩型検査のあと、
// 2 回目の検査用コピーの確保で失敗することを checks === 1 で確認する。
const large = Array(20).fill("x".repeat(60_000));
const payload = (text) => ({ fields: [text, 1n] });
const firstArgs = isRefined ? [[payload("first"), ...large.slice(0, 17).map(payload)]]
  : hasPrefix ? ["prefix", large] : [large];
const first = loaded.invoke(firstArgs);
assert.equal(first.ok, false);
assert.equal(first.failure.kind, "stop", JSON.stringify(first.failure));
assert.deepEqual(first.failure.stop, {
  kind: "ResourceExhausted",
  func: "<entry>",
  line: null,
  during: null,
});
assert.equal(instance.exports.live_blocks(), 0, "引数変換失敗後の生存ブロック数");

if (isRefined) {
  assert.equal(checks, 1, "先頭の要素の篩型検査を終え、次の検査の引数変換で枯渇した");
  assert.deepEqual(traces, [], "入口の検査結果を捨てる操作は破棄トレースに出さない");
}
const retryArgs = isRefined ? [[payload("ok")]] : hasPrefix ? ["prefix", ["ok"]] : [["ok"]];
const retry = loaded.invoke(retryArgs);
assert.deepEqual(retry, { ok: true, value: hasPrefix ? 7n : 1n });
assert.equal(instance.exports.live_blocks(), 0, "同じインスタンスでの再実行後の生存ブロック数");
if (isRefined) {
  const { invoke } = await import("./reference.mjs");
  const jsTraces = [];
  assert.deepEqual(invoke(retryArgs, { traceDrop: (v) => jsTraces.push(v) }), retry);
  assert.deepEqual(traces, jsTraces, "成功時の破棄トレースは JS 出力と同じ");
}
"#;

fn check_exhaustion(entry: &str) {
    let dir = std::env::temp_dir().join(format!(
        "sigil_wasm_boundary_1089_{entry}_{}",
        std::process::id()
    ));
    std::fs::create_dir_all(dir.join("app")).unwrap();
    std::fs::write(dir.join("app/main.sigil"), SOURCE).unwrap();
    std::fs::write(dir.join("case.mjs"), DRIVER).unwrap();

    build(&dir, "wasm", entry, "out.mjs");
    if entry == "start_refined" {
        build(&dir, "js", entry, "reference.mjs");
    }

    let node = Command::new("node")
        .current_dir(&dir)
        .args(["case.mjs", entry])
        .output()
        .expect("node（ES module の実行環境）が必要");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        node.status.success(),
        "node が失敗: {}{}",
        String::from_utf8_lossy(&node.stdout),
        String::from_utf8_lossy(&node.stderr)
    );
}

fn build(dir: &std::path::Path, emit: &str, entry: &str, output: &str) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_sigil"));
    command.current_dir(dir).args(["build", "--emit", emit]);
    if entry == "start_refined" {
        command.arg("--trace-drops");
    }
    let result = command
        .args(["--root", ".", "app/main.sigil", entry, "-o", output])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{emit} のビルドに失敗: {}{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
}

#[test]
fn boundary_exhaustion_releases_partial_list_and_allows_reuse() {
    check_exhaustion("start");
}

#[test]
fn boundary_exhaustion_releases_an_already_converted_argument() {
    check_exhaustion("start_with_prefix");
}

#[test]
fn boundary_exhaustion_releases_entry_arguments_during_refinement() {
    check_exhaustion("start_refined");
}
