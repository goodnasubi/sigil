// ---- std.ui の Wasm 用の host 層（P2-4 段 3、ADR 0042 決定 5）。----
// 共有部分（`ui_dom.js`: DOM アダプター・木の検査・URL 規則・イベントの取り込みと世代管理・teardown）は JS 出力と同じ実装で、
// ここには Wasm の値（線形メモリの番地）を扱う接着部だけを置く。Wasm でコンパイルできない処理を JS で代わりに実行することはしない。
//
// ハンドル: DOM の宣言木のノード・属性・描画領域・マウントは、この表の添字と世代（i32）だけを Wasm に渡す。
// 解放は Sigil の破棄に合わせて明示的に行い、GC・`FinalizationRegistry`・`WeakRef` には任せない。古い世代の使用は host failure。
// host が持つ Sigil の値（イベント値・変換関数・model・view・update）は不透明な整数（Wasm のブロックの番地）で、
// 破棄は待ち行列に積み、Wasm 側の `drain`（Wasm の中）か `flush`（host からの操作の後）が `ui_drop` で行う。

class InternalError extends Error {}
export class HostFailure extends Error {}

let S = null;

function wellFormed(s) {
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

function entryFail(message) {
  return { ok: false, failure: { kind: "entry", message } };
}

const UI_STR_KEYS = ["id", "class", "title", "for", "name", "placeholder", "value", "href"];
const UI_BOOL_KEYS = ["disabled", "checked", "required"];

// 現在の Wasm 実行（1 つの `mountWasm` が作る host の状態）。イベントの処理中は 1 つだけ。
let H = null;

class Handles {
  constructor() {
    this.val = [null];
    this.kind = [""];
    this.gen = [0];
    this.free = [];
  }
  add(kind, v) {
    let i;
    if (this.free.length > 0) {
      i = this.free.pop();
    } else {
      i = this.val.length;
      if (i > 0xffff) throw new HostFailure("ハンドル表が満杯");
      this.val.push(null);
      this.kind.push("");
      this.gen.push(0);
    }
    this.gen[i] = (this.gen[i] % 0x7fff) + 1;
    this.val[i] = v;
    this.kind[i] = kind;
    return (this.gen[i] << 16) | i;
  }
  slot(h, kind) {
    const i = h & 0xffff;
    if (!(h > 0) || i === 0 || i >= this.val.length || this.gen[i] !== (h >>> 16) || this.val[i] === null || this.kind[i] !== kind) {
      throw new HostFailure("古い世代または不正なハンドル");
    }
    return i;
  }
  get(h, kind) {
    return this.val[this.slot(h, kind)];
  }
  take(h, kind) {
    const i = this.slot(h, kind);
    const v = this.val[i];
    this.val[i] = null;
    this.kind[i] = "";
    this.free.push(i);
    return v;
  }
  live() {
    let n = 0;
    for (let i = 1; i < this.val.length; i++) if (this.val[i] !== null) n++;
    return n;
  }
}

// ---- Wasm の値の破棄（待ち行列）----
// `hh` は host の状態（`m.H`）。イベントの取り消し（`uiFail`）のように、現在の `H` が別の mount を指す場面でも正しい待ち行列に積む。
function dropVal(hh, tid, ptr) {
  if (ptr !== 0 && ptr !== undefined) hh.q.push([tid, ptr]);
}

function flush(hh = H) {
  hh.busy++;
  try {
    while (hh.q.length > 0) {
      const [tid, ptr] = hh.q.shift();
      hh.ex.ui_drop(tid, ptr);
    }
  } finally {
    hh.busy--;
  }
}

// Wasm の実行の外（host からの操作の途中）なら、待ち行列の破棄を今行う。Wasm の中なら、Wasm 側の `drain` が行う。
function flushIfIdle(hh = H) {
  if (hh.busy === 0) flush(hh);
}

// Wasm の export を呼ぶ間は busy（この間に積まれた破棄は Wasm 側の `drain` に任せる）。
function inWasm(f) {
  H.busy++;
  try {
    return f();
  } finally {
    H.busy--;
  }
}

// 木が持つ保存済みのイベント値・変換関数を一度だけ破棄する（前順）。
function uiDropTree(m, root) {
  if (root === null || root === undefined) return;
  const hh = m ? m.H : H;
  const st = [root];
  while (st.length > 0) {
    const n = st.pop();
    if (n.t === "text") continue;
    if (n.t === "el") uiDropAttrs(n.at, hh);
    for (let i = n.ch.length - 1; i >= 0; i--) st.push(n.ch[i]);
  }
}

function uiDropAttrs(attrs, hh) {
  for (const a of attrs) {
    if (a.k === "click" || a.k === "submit" || a.k === "input" || a.k === "check") {
      const v = a.v;
      a.v = 0;
      dropVal(hh, a.tid, v);
    }
  }
}

// 捕捉値（view・update の環境）→ model（入れ物ごと）の順に、一度だけ破棄する。
function uiDropValues(m) {
  const { view, update, slot } = m;
  m.view = 0;
  m.update = 0;
  m.slot = 0;
  dropVal(m.H, m.vtid, view);
  dropVal(m.H, m.utid, update);
  dropVal(m.H, m.stid, slot);
  flushIfIdle(m.H);
}

// ---- Wasm の呼び出し ----
function stopFailure(st) {
  const site = H.stops.find((x) => x.id === st - 1);
  if (!site) return { kind: "internal", message: "未知の停止地点 " + st };
  return {
    kind: "stop",
    message: site.kind + "（" + site.func + "）",
    stop: { kind: site.kind, func: site.func, line: site.line, during: site.during },
  };
}

// 関数値（型番号 tid、ブロック clos）を呼ぶ。停止は fail、エンジンの trap と host の例外は呼び出し側へ投げる。
function wcall(tid, clos, a, b) {
  H.stopG.value = 0;
  const v = inWasm(() => H.ex.ui_call(tid, clos, a, b));
  const st = H.stopG.value;
  if (st !== 0) {
    H.stopG.value = 0;
    return { fail: stopFailure(st) };
  }
  return { value: v };
}

function strNew(s) {
  const bytes = new TextEncoder().encode(s);
  const blk = inWasm(() => H.ex.ui_str_alloc(bytes.length));
  const addr = H.ex.ui_str_data(blk);
  new Uint8Array(H.mem.buffer, addr, bytes.length).set(bytes);
  return blk;
}

function readStr(addr, len) {
  return new TextDecoder("utf-8", { fatal: true }).decode(new Uint8Array(H.mem.buffer, addr, len));
}

function failOf(e) {
  if (e instanceof HostFailure) return { kind: "host", message: e.message };
  return { kind: "internal", message: e instanceof InternalError ? e.message : String(e) };
}

// 一件の処理: （入力値の変換 or 複製）→ update → view → 木の検査 → 描画。失敗は failure で返す（成功は null）。
function uiStep(m, h) {
  const save = H;
  H = m.H;
  try {
    let ev;
    if (h.kind === "input" || h.kind === "check") {
      const got = uiReadInput(h);
      if (got.fail) return got.fail;
      const arg = h.kind === "check" ? (got.v ? 1 : 0) : strNew(got.v);
      const r = wcall(h.a.tid, h.a.v, arg, 0);
      if (r.fail) return r.fail;
      ev = r.value;
    } else {
      ev = inWasm(() => H.ex.ui_clone(h.a.tid, h.a.v));
    }
    const r = uiStepCore(m, ev);
    flushIfIdle();
    return r;
  } catch (e) {
    try { flush(); } catch (e2) { /* 最初の失敗を優先する */ }
    return failOf(e);
  } finally {
    H = save;
  }
}

function uiStepCore(m, ev) {
  let r = wcall(m.utid, m.update, m.slot + 8, ev);
  if (r.fail) return r.fail;
  if (S.hostFail !== null) return { kind: "host", message: S.hostFail };
  if (m.pending !== null) return { kind: "host", message: m.pending };
  r = wcall(m.vtid, m.view, m.slot + 8, 0);
  if (r.fail) return r.fail;
  const node = H.hs.take(r.value, "node");
  m.pendingTree = node;
  if (m.pending !== null) return { kind: "host", message: m.pending };
  const code = uiValidate(node, m.ctx);
  if (code !== null) {
    const name = UI_ERRORS[code];
    return { kind: "stop", error: name, message: "UiError." + name };
  }
  let built;
  try {
    built = uiRender(m, node);
    if (m.pending !== null) return { kind: "host", message: m.pending };
    const focus = uiReadFocus(m);
    const err = uiUnregister(m.regs);
    if (err !== null) throw err;
    m.el.replaceChildren(...built.top);
    uiRestoreFocus(focus, built.ids);
  } catch (e) {
    return { kind: "host", message: "DOM の操作で例外" };
  }
  const old = m.tree;
  m.regs = built.regs;
  m.ids = built.ids;
  m.pendingRegs = null;
  m.gen = m.nextGen;
  m.tree = node;
  m.pendingTree = null;
  uiDropTree(m, old);
  if (S.hostFail !== null) return { kind: "host", message: S.hostFail };
  if (m.pending !== null) return { kind: "host", message: m.pending };
  return null;
}

// ---- import（`sigil_host`。生成した `.wasm` が要求する名前の全体）----
function makeImports() {
  let attrs = [];
  let kids = [];
  const hs = () => H.hs;
  const imports = {
    node_text: (addr, len) => hs().add("node", { t: "text", v: readStr(addr, len) }),
    el_attr: (h) => { attrs.push(hs().take(h, "attr")); },
    el_child: (h) => { kids.push(hs().take(h, "node")); },
    el_end: (tag) => {
      const n = { t: "el", tag, at: attrs, ch: kids };
      attrs = [];
      kids = [];
      return hs().add("node", n);
    },
    frag_end: () => {
      const n = { t: "frag", ch: kids };
      attrs = [];
      kids = [];
      return hs().add("node", n);
    },
    attr_str: (key, addr, len) => hs().add("attr", { k: UI_STR_KEYS[key], v: readStr(addr, len) }),
    attr_bool: (key, b) => hs().add("attr", { k: UI_BOOL_KEYS[key], v: b !== 0 }),
    attr_kind: (arm) => hs().add("attr", { k: "kind", v: arm }),
    attr_event: (kind, tid, ptr) => hs().add("attr", { k: kind === 0 ? "click" : "submit", v: ptr, tid }),
    attr_fn: (kind, tid, ptr) => hs().add("attr", { k: kind === 0 ? "input" : "check", v: ptr, tid }),
    url_check: (addr, len) => {
      const e = uiUrlErr(readStr(addr, len));
      return e === null ? -1 : e;
    },
    // マウント: 木の検査 → 描画。成功はマウントのハンドル、失敗は `-(UiError の腕 + 1)`（消費した値は破棄の待ち行列へ）。
    mount: (rootH, nodeH, slot, view, update, vtid, utid, stid) => {
      const root = hs().take(rootH, "root");
      const node = hs().take(nodeH, "node");
      const m = {
        el: root.el, doc: root.doc, state: "running", slot, view, update, vtid, utid, stid, failure: null,
        effect: null, gen: 0, nextGen: 1, regs: [], pendingRegs: null, tree: null, pendingTree: node,
        busy: false, pending: null, cleaned: false, prep: H.prep, ids: new Map(), buildIds: null,
        ctx: uiUrlCtx(root.doc), commit: null, handle: 0, H,
      };
      let code = uiValidate(node, m.ctx);
      if (code === null) {
        try {
          const r = uiRender(m, node);
          m.el.replaceChildren(...r.top);
          m.regs = r.regs;
          m.ids = r.ids;
          m.pendingRegs = null;
          m.gen = m.nextGen;
          m.tree = node;
          m.pendingTree = null;
        } catch (e) {
          code = 3;
        }
      }
      if (code !== null) {
        m.state = "disposed";
        uiTeardown(m);
        return -(code + 1);
      }
      m.handle = hs().add("mount", m);
      return m.handle;
    },
    // view が停止したとき: 消費した値は Wasm 側で破棄済み。root の権利を解放する（描画はまだ起きていない）。
    abort: (rootH) => {
      const root = hs().take(rootH, "root");
      UI_ACTIVE.delete(root.el);
    },
    release: (h) => {
      const i = h & 0xffff;
      const kind = i > 0 && i < hs().kind.length ? hs().kind[i] : "";
      const v = hs().take(h, kind);
      if (kind === "root") UI_ACTIVE.delete(v.el);
      else if (kind === "node") uiDropTree(null, v);
      else if (kind === "attr") uiDropAttrs([v], H);
    },
    unmount: (h) => {
      const m = hs().take(h, "mount");
      m.handle = 0;
      mountCleanup(m);
    },
    pending_pop: () => {
      const e = H.q.shift();
      if (e === undefined) return 0;
      H.cur = e[1];
      return e[0] + 1;
    },
    pending_ptr: () => H.cur,
  };
  return imports;
}

function customSection(module, name) {
  const sec = WebAssembly.Module.customSections(module, name);
  return sec.length === 0 ? null : JSON.parse(new TextDecoder().decode(sec[0]));
}

function uiController(m, prep) {
  m.prep = prep;
  const status = () => {
    const f = m.failure;
    if (f === null) return { state: m.state };
    const o = { kind: f.kind, message: f.message };
    if (f.error !== undefined) o.error = f.error;
    if (f.stop !== undefined) o.stop = { kind: f.stop.kind, func: f.stop.func, line: f.stop.line, during: f.stop.during };
    return { state: m.state, failure: o };
  };
  const dispose = () => {
    if (m.state === "disposed") return { ok: true };
    if (S !== null) {
      if (m.busy && m.pending === null) m.pending = "実行中の mount への再入";
      return { ok: false, failure: { kind: "host", message: "実行中の mount への再入" } };
    }
    S = { host: prep.host, log: prep.log, traceDrop: prep.traceDrop, traceDead: false, hostFail: null, stop: -1, used: 0 };
    try {
      if (m.handle !== 0) H.hs.take(m.handle, "mount");
      m.handle = 0;
      mountCleanup(m);
      flush();
      return S.hostFail === null ? { ok: true } : { ok: false, failure: { kind: "host", message: S.hostFail } };
    } catch (e) {
      return { ok: false, failure: failOf(e) };
    } finally {
      S = null;
    }
  };
  return Object.freeze({ dispose, status });
}

// 生成した `.wasm`（`WebAssembly.Module`）を `rootElement` に描画する。成功は `{ ok: true, controller, debug }`。
// `debug` は試験用の窓口（生きているブロック数・使用中のハンドル数・import 関数）で、利用者向けの API ではない。
export function mountWasm(module, rootElement, host) {
  if (S !== null) return entryFail("実行中の mount への再入");
  const rc = uiRootCheck(rootElement);
  if (rc.fail) return rc.fail;
  const doc = rc.doc;
  const prep = { host, log: null, traceDrop: null };
  const mem = customSection(module, "sigil.memory");
  const stops = customSection(module, "sigil.stops") || [];
  let inst;
  const hs = new Handles();
  const prev = H;
  H = { hs, q: [], cur: 0, busy: 0, stops, ex: null, mem: null, stopG: null, prep };
  const imports = makeImports();
  try {
    const memory = new WebAssembly.Memory({ initial: mem.initial, maximum: mem.maximum });
    H.mem = memory;
    const sigil_host = Object.assign({ memory }, imports);
    const dbg = { trace: [] };
    const sigil_debug = {
      trace_byte: (b) => { dbg.trace.push(b); },
      trace_end: () => {
        const s = new TextDecoder().decode(new Uint8Array(dbg.trace));
        dbg.trace = [];
        if (host && typeof host.traceDrop === "function") host.traceDrop(s);
      },
    };
    inst = new WebAssembly.Instance(module, { sigil_host, sigil_debug });
  } catch (e) {
    H = prev;
    return { ok: false, failure: { kind: "internal", message: String(e) } };
  }
  H.ex = inst.exports;
  H.stopG = inst.exports.stop;
  const mine = H;
  UI_ACTIVE.add(rootElement);
  S = { host, log: null, traceDrop: null, traceDead: false, hostFail: null, stop: -1, used: 0 };
  let res;
  try {
    const rootH = H.hs.add("root", { el: rootElement, doc });
    H.stopG.value = 0;
    const rp = inWasm(() => H.ex.entry(rootH));
    const st = H.stopG.value;
    if (st !== 0) {
      H.stopG.value = 0;
      res = { ok: false, failure: stopFailure(st) };
    } else {
      const code = inWasm(() => H.ex.ui_result(rp));
      if (code > 0) {
        const m = H.hs.get(code, "mount");
        res = { ok: true, controller: uiController(m, prep) };
      } else {
        const name = UI_ERRORS[-code - 1];
        res = { ok: false, failure: { kind: "entry", error: name, message: "UiError." + name } };
      }
    }
    flush();
  } catch (e) {
    res = { ok: false, failure: failOf(e) };
    try { flush(); } catch (e2) { /* 最初の失敗を優先する */ }
  } finally {
    S = null;
  }
  H = prev;
  if (!res.ok) {
    uiScrub(rootElement);
    return res;
  }
  res.debug = {
    live: () => mine.ex.live_blocks(),
    handles: () => mine.hs.live(),
    mem: mine.mem,
  };
  // 以後のイベントでは、この mount の host の状態を現在にする（複数の mount は別々の `mountWasm` の呼び出し）。
  const ctl = res.controller;
  const withH = (f) => (...a) => {
    const save = H;
    H = mine;
    try { return f(...a); } finally { H = save; }
  };
  res.controller = Object.freeze({ dispose: withH(ctl.dispose), status: ctl.status });
  res.debug.imports = new Proxy(imports, {
    get: (t, k) => withH(t[k]),
  });
  return res;
}
