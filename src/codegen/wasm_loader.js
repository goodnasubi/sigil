// Sigil の Wasm 出力のローダー（ADR 0042 決定 1。自動生成）。`.wasm` を同じ場所から取得し、SHA-256 を照合してから
// コンパイルする。インスタンスとメモリは内部に閉じ、公開するのは `load`（と UI の `mount`）だけ。
const WASM_SHA256 = "@@SHA@@";
const WASM_URL = new URL("./@@WASM@@", import.meta.url);
const TRACE_DROPS = @@TRACE@@;
const ENTRY_PARAMS = @@PARAMS@@;
const ENTRY_RET = "@@RET@@";
const INT_MIN = -(1n << 63n);
const INT_MAX = (1n << 63n) - 1n;

function hostFail(message) {
  return { ok: false, failure: { kind: "host", message } };
}

function ldEntryFail(message) {
  return { ok: false, failure: { kind: "entry", message } };
}

function toHex(buf) {
  return Array.from(new Uint8Array(buf), (b) => b.toString(16).padStart(2, "0")).join("");
}

async function fetchModule() {
  let bytes;
  try {
    const r = await fetch(WASM_URL);
    if (!r.ok) return { fail: hostFail(".wasm を取得できない（HTTP " + r.status + "）") };
    bytes = new Uint8Array(await r.arrayBuffer());
  } catch (e) {
    return { fail: hostFail(".wasm を取得できない: " + String(e)) };
  }
  let digest;
  try {
    digest = toHex(await crypto.subtle.digest("SHA-256", bytes));
  } catch (e) {
    return { fail: hostFail("SHA-256 を計算できない: " + String(e)) };
  }
  if (digest !== WASM_SHA256) {
    return { fail: hostFail(".wasm の SHA-256 が .mjs の値と一致しない（不整合のためコンパイルしない）") };
  }
  try {
    return { module: await WebAssembly.compile(bytes) };
  } catch (e) {
    return { fail: { ok: false, failure: { kind: "internal", message: String(e) } } };
  }
}

function ldWellFormed(s) {
  for (let i = 0; i < s.length; i++) {
    const c = s.charCodeAt(i);
    if (c >= 0xd800 && c <= 0xdbff) {
      const d = i + 1 < s.length ? s.charCodeAt(i + 1) : 0;
      if (d < 0xdc00 || d > 0xdfff) return false;
      i++;
    } else if (c >= 0xdc00 && c <= 0xdfff) {
      return false;
    }
  }
  return true;
}

@@BODY@@

export async function load(host) {
  const r = await fetchModule();
  if (r.fail) {
    const f = r.fail;
    return { ok: false, failure: f.failure, invoke: () => f, mount: () => f };
  }
  const module = r.module;
  return {
    ok: true,
    invoke: (args, h) => invokeWasm(module, args, h === undefined ? host : h),
    mount: (rootElement, h) => mountEntry(module, rootElement, h === undefined ? host : h),
  };
}

@@UI_EXPORT@@
