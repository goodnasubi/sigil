//! Issue #1096: UI 入力・通信応答の Wasm 境界で枯渇したときの停止と後片付け。
use sigil::codegen::wasm::{cli::generate_pair, ui_host_module};
use std::process::Command;

const GREET: &str = include_str!("client_programs_901/greet.sigil");

const DRIVER: &str = r#"
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { setImmediate } from "node:timers/promises";
import { mountWasm } from "./host.mjs";

const [route] = process.argv.slice(2);
class Element {
  constructor(tag) {
    this.ownerDocument = doc;
    this.localName = tag;
    this.kids = [];
    this.listeners = new Map();
  }
  get firstChild() { return this.kids[0] ?? null; }
  replaceChildren(...kids) { this.kids = kids; }
  setAttribute() {}
  addEventListener(type, fn) { this.listeners.set(type, fn); }
  removeEventListener(type, fn) {
    assert.equal(this.listeners.get(type), fn);
    this.listeners.delete(type);
  }
}
const doc = {
  defaultView: { Element },
  location: { origin: "http://localhost", href: "http://localhost/app/" },
  createElement: (tag) => new Element(tag),
  createTextNode: (data) => ({ data }),
};
const root = new Element("div");
root.isConnected = true;

const RealMemory = WebAssembly.Memory;
const RealInstance = WebAssembly.Instance;
const module = new WebAssembly.Module(readFileSync("out.wasm"));
let wasm;
let input;
let completion;
let recording = false;
const allocations = [];
const releases = [];
const drops = [];
const calls = [];
WebAssembly.Memory = function (desc) {
  return new RealMemory({ initial: desc.initial, maximum: desc.initial });
};
WebAssembly.Instance = function (module, imports) {
  const sigilHost = imports.sigil_host;
  const { attr_fn, fetch } = sigilHost;
  sigilHost.attr_fn = (kind, tid, ptr) => {
    if (kind === 0) input = [tid, ptr];
    return attr_fn(kind, tid, ptr);
  };
  sigilHost.fetch = (site, endpoint, token, request, callback) => {
    completion = callback;
    return fetch(site, endpoint, token, request, callback);
  };
  const raw = new RealInstance(module, imports).exports;
  wasm = raw;
  const exports = { ...raw };
  // 本物の確保・解放を呼ぶ。上限による 0 と、そこまでに得たブロックの解放順を観測する。
  const checks = Object.keys(raw).filter((name) => name.startsWith("ui_check_"));
  for (const name of ["ui_alloc", "ui_str_alloc", "ui_free", "ui_call", "ui_drop", ...checks]) {
    exports[name] = (...args) => {
      const result = raw[name](...args);
      if (recording) {
        if (name === "ui_alloc" || name === "ui_str_alloc") allocations.push([name, result]);
        else if (name === "ui_free") releases.push(args[0]);
        else if (name === "ui_drop") drops.push(args);
        else calls.push(name);
      }
      return result;
    };
  }
  return { exports };
};

let finish;
const mounted = mountWasm(module, root, {
  fetch() { return new Promise((resolve) => { finish = resolve; }); },
});
assert.equal(mounted.ok, true, JSON.stringify(mounted.failure));
if (route !== "input") {
  root.firstChild.kids[1].listeners.get("click")({});
  assert.equal(typeof finish, "function", "要求を発行してから応答の変換を調べる");
}
const nodes = root.firstChild.kids;
const field = nodes[0];
const onInput = field.listeners.get("input");
assert.equal(typeof onInput, "function");
assert.ok(input[1] > 0, "マウントの木が入力ハンドラを所有している");

// メモリを増やせない状態で、通常領域に入るだけ大きなブロックを確保する。
// 65,536 バイトの要求にはヘッダーが付くので階級は 131,072 バイト。小さい確保用の予備域は消費しない。
const fillers = [];
for (let ptr; (ptr = wasm.ui_alloc(65_536)) !== 0;) fillers.push(ptr);
// 残りの通常領域に収まらず、予備域からも取れない文字列。UI 入力・応答本文の制限内。
const large = "x".repeat(131_072);
recording = true;
if (route === "input") {
  field.value = large;
  onInput({});
} else {
  const greeting = route === "refine" ? { text: large, size: 1 } : large;
  const body = JSON.stringify({ greeting, count: 1 });
  finish({ status: 200, text: async () => body });
  await setImmediate();
}
const status = mounted.controller.status();
assert.equal(status.state, "failed", JSON.stringify(status));
assert.equal(status.failure.kind, "stop");
assert.deepEqual(status.failure.stop, {
  kind: "ResourceExhausted", func: "<ui>", line: null, during: null,
});
assert.deepEqual(calls, [], "変換に失敗した入力・応答は Wasm の関数に渡らない");

const expected = {
  input: ["ui_str_alloc"],
  result: ["ui_alloc", "ui_alloc", "ui_str_alloc"],
  refine: ["ui_alloc", "ui_str_alloc"],
}[route];
assert.deepEqual(allocations.map(([name]) => name), expected);
assert.equal(allocations.at(-1)[1], 0, "文字列の割り当てが枯渇した");
const partial = allocations.slice(0, -1).map(([, ptr]) => ptr);
assert.ok(partial.every((ptr) => ptr !== 0));
assert.deepEqual(releases, partial.reverse(), "構築途中のブロックを逆順で解放する");

assert.equal(root.firstChild, null);
assert.ok(nodes.every((node) => !node.listeners || node.listeners.size === 0));
assert.equal(drops.filter(([tid, ptr]) => tid === input[0] && ptr === input[1]).length, 1);
if (route !== "input") {
  assert.ok(completion > 0);
  assert.equal(drops.filter(([, ptr]) => ptr === completion).length, 1);
}
assert.equal(mounted.debug.live(), fillers.length, "停止直後に残るのは試験が確保したブロックだけ");
assert.equal(mounted.debug.handles(), 1, "dispose までコントローラーのハンドルだけが残る");

const operations = [allocations.length, releases.length, drops.length, calls.length];
field.value = "small";
onInput({});
assert.deepEqual(mounted.controller.status(), status, "解除前に保存した入力コールバックも拒否する");
assert.deepEqual(mounted.controller.dispose(), { ok: true });
assert.deepEqual(mounted.controller.dispose(), { ok: true });
assert.deepEqual(mounted.controller.status(), { ...status, state: "disposed" });
assert.deepEqual([allocations.length, releases.length, drops.length, calls.length], operations);
recording = false;
for (const ptr of fillers.reverse()) wasm.ui_free(ptr);
assert.equal(mounted.debug.live(), 0);
assert.equal(mounted.debug.handles(), 0);

// 失敗時に root は解放される。公開 API からマウントし直すと、新しい Wasm インスタンスを使う。
const oldWasm = wasm;
const remounted = mountWasm(module, root, {});
assert.equal(remounted.ok, true, JSON.stringify(remounted.failure));
assert.notEqual(wasm, oldWasm);
assert.deepEqual(remounted.controller.dispose(), { ok: true });
assert.equal(remounted.debug.live(), 0);
assert.equal(remounted.debug.handles(), 0);
"#;

fn check_exhaustion(route: &str) {
    let dir = std::env::temp_dir().join(format!(
        "sigil_wasm_ui_boundary_1096_{route}_{}",
        std::process::id()
    ));
    std::fs::create_dir_all(dir.join("app")).unwrap();
    let source = if route == "refine" {
        GREET
            .replace(
                "struct GreetResp {\n  greeting: String,",
                "struct GreetingPayload {\n  text: String,\n  size: Int\n}\n\n\
                 type Greeting = GreetingPayload where self.size > 0;\n\n\
                 struct GreetResp {\n  greeting: Greeting,",
            )
            .replace("m.out = v.greeting;", "m.out = v.greeting.text;")
    } else {
        GREET.to_owned()
    };
    let entry = dir.join("app/main.sigil");
    let wasm = dir.join("out.wasm");
    std::fs::write(&entry, source).unwrap();
    let (bytes, _) = generate_pair(&dir, &entry, "start", &wasm, false, true)
        .expect("UI 用の Wasm を生成できる");
    std::fs::write(&wasm, bytes).unwrap();
    std::fs::write(dir.join("host.mjs"), ui_host_module()).unwrap();
    std::fs::write(dir.join("case.mjs"), DRIVER).unwrap();

    let node = Command::new("node")
        .current_dir(&dir)
        .args(["case.mjs", route])
        .output()
        .expect("node（ES module の実行環境）が必要");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        node.status.success(),
        "node が失敗（{route}）: {}{}",
        String::from_utf8_lossy(&node.stdout),
        String::from_utf8_lossy(&node.stderr)
    );
}

#[test]
fn ui_input_exhaustion_closes_mount_and_drops_handler() {
    check_exhaustion("input");
}

#[test]
fn response_result_exhaustion_releases_partial_blocks() {
    check_exhaustion("result");
}

#[test]
fn response_refinement_exhaustion_releases_partial_blocks() {
    check_exhaustion("refine");
}
