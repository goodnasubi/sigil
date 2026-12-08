
// ---- std.ui（ADR 0040 決定 2・3・4・6。Issue #889 段 3: 初期描画・cleanup、Issue #892 段 4: イベント配送・再描画）----
const UI_TAGS = ["div", "span", "p", "h1", "h2", "ul", "ol", "li", "button", "label", "input", "textarea", "form", "a"];
const UI_KINDS = ["text", "password", "checkbox", "submit", "button"];
const UI_ERRORS = ["InvalidTree", "InvalidUrl", "LimitExceeded", "HostFailure"];
const UI_LIM = { depth: 256, nodes: 10000, attrs: 32, str: 1048576, total: 8388608, url: 4096 };
const UI_SET_ATTRS = ["id", "class", "title", "for", "name", "placeholder", "href", "type", "required", "disabled"];
const UI_ACTIVE = new WeakSet();

function utf8Len(s) {
  let n = 0;
  for (let i = 0; i < s.length; i++) {
    const c = s.charCodeAt(i);
    if (c < 0x80) n += 1;
    else if (c < 0x800) n += 2;
    else if (c >= 0xd800 && c <= 0xdbff && i + 1 < s.length && s.charCodeAt(i + 1) >= 0xdc00 && s.charCodeAt(i + 1) <= 0xdfff) { n += 4; i++; }
    else n += 3;
  }
  return n;
}

function utf8Bytes(s) {
  const out = [];
  for (const ch of s) {
    const c = ch.codePointAt(0);
    if (c < 0x80) out.push(c);
    else if (c < 0x800) out.push(0xc0 | (c >> 6), 0x80 | (c & 63));
    else if (c < 0x10000) out.push(0xe0 | (c >> 12), 0x80 | ((c >> 6) & 63), 0x80 | (c & 63));
    else out.push(0xf0 | (c >> 18), 0x80 | ((c >> 12) & 63), 0x80 | ((c >> 6) & 63), 0x80 | (c & 63));
  }
  return out;
}

// 厳密な UTF-8 の復号（不正なら null）。Rust の `str::from_utf8` と同じ受理集合。
function utf8Cps(b) {
  const cps = [];
  for (let i = 0; i < b.length; ) {
    const c = b[i];
    if (c < 0x80) { cps.push(c); i++; continue; }
    let n, cp, min;
    if (c >= 0xc2 && c <= 0xdf) { n = 1; cp = c & 0x1f; min = 0x80; }
    else if (c >= 0xe0 && c <= 0xef) { n = 2; cp = c & 0x0f; min = 0x800; }
    else if (c >= 0xf0 && c <= 0xf4) { n = 3; cp = c & 0x07; min = 0x10000; }
    else return null;
    if (i + n >= b.length) return null;
    for (let k = 1; k <= n; k++) {
      const x = b[i + k];
      if ((x & 0xc0) !== 0x80) return null;
      cp = (cp << 6) | (x & 0x3f);
    }
    if (cp < min || cp > 0x10ffff || (cp >= 0xd800 && cp <= 0xdfff)) return null;
    cps.push(cp);
    i += n + 1;
  }
  return cps;
}

// 制御文字・空白（Unicode の White_Space）・バックスラッシュ。
function uiBadCp(c) {
  return c <= 0x20 || (c >= 0x7f && c <= 0xa0) || c === 0x5c || c === 0x1680 || (c >= 0x2000 && c <= 0x200a) ||
    c === 0x2028 || c === 0x2029 || c === 0x202f || c === 0x205f || c === 0x3000;
}

function uiHex(b) {
  if (b >= 0x30 && b <= 0x39) return b - 0x30;
  if (b >= 0x61 && b <= 0x66) return b - 0x61 + 10;
  if (b >= 0x41 && b <= 0x46) return b - 0x41 + 10;
  return -1;
}

// `ui.url` の許可規則（`src/ui_check.rs` の `check_url` と同じ。ADR 0040 決定 4）。戻りは UiError の腕番号、合格なら null。
function uiUrlErr(v) {
  if (utf8Len(v) > UI_LIM.url) return 2;
  for (const ch of v) if (uiBadCp(ch.codePointAt(0))) return 1;
  const path = v.charCodeAt(0) === 0x2f;
  if (!(path || v.charCodeAt(0) === 0x23) || v.startsWith("//")) return 1;
  const b = utf8Bytes(v);
  const dec = [];
  for (let i = 0; i < b.length; ) {
    if (b[i] === 0x25) {
      const h = i + 1 < b.length ? uiHex(b[i + 1]) : -1;
      const lo = i + 2 < b.length ? uiHex(b[i + 2]) : -1;
      if (h < 0 || lo < 0) return 1;
      dec.push(h * 16 + lo);
      i += 3;
    } else {
      dec.push(b[i]);
      i++;
    }
  }
  const cps = utf8Cps(dec);
  if (cps !== null) {
    if (cps.some(uiBadCp) || (path && cps[0] === 0x2f && cps[1] === 0x2f)) return 1;
  } else if (dec.some((c) => c < 0x20 || c === 0x7f || c === 0x20 || c === 0x5c) || (path && dec[0] === 0x2f && dec[1] === 0x2f)) {
    return 1;
  }
  return null;
}

function uiUrl(v) {
  const e = uiUrlErr(v);
  return e === null ? { a: 0, f: [v] } : { a: 1, f: [{ a: e, f: [] }] };
}

// 要素 `tag`（Input は種類 `kind`）に属性 `a` が適合するか（`src/ui_check.rs` の `attr_allowed` と同じ）。
function uiAttrAllowed(tag, kind, a) {
  const input = tag === 10;
  const area = tag === 11;
  const textLike = input && (kind === 0 || kind === 1);
  switch (a.k) {
    case "id": case "class": case "title": return true;
    case "for": return tag === 9;
    case "name": return tag === 10 || tag === 11 || tag === 8 || tag === 12;
    case "placeholder": return textLike || area;
    case "required": return textLike || (input && kind === 2) || area;
    case "disabled": return tag === 10 || tag === 11 || tag === 8;
    case "kind": return input;
    case "value": return input || area;
    case "checked": return input && kind === 2;
    case "href": return tag === 13;
    case "click": return tag === 8;
    case "submit": return tag === 12;
    default: return false;
  }
}

// 木の検査（`src/ui_check.rs` の `check_tree` と同じ。明示スタック）。InvalidTree(0) を LimitExceeded(2) より優先する。
function uiValidate(root) {
  let invalid = false;
  let exceeded = false;
  let nodes = 0;
  let total = 0;
  const ids = new Set();
  const st = [[root, 1]];
  while (st.length > 0) {
    const t = st.pop();
    const node = t[0];
    const depth = t[1];
    nodes++;
    if (nodes > UI_LIM.nodes || depth > UI_LIM.depth) exceeded = true;
    if (node.t === "text") {
      const n = utf8Len(node.v);
      if (n > UI_LIM.str) exceeded = true;
      total += n;
    } else if (node.t === "frag") {
      for (let i = node.ch.length - 1; i >= 0; i--) st.push([node.ch[i], depth + 1]);
    } else {
      const attrs = node.at;
      if (attrs.length > UI_LIM.attrs) exceeded = true;
      let kind = 0;
      for (const a of attrs) if (a.k === "kind") { kind = a.v; break; }
      const seen = new Set();
      for (const a of attrs) {
        if (seen.has(a.k) || !uiAttrAllowed(node.tag, kind, a)) invalid = true;
        seen.add(a.k);
        // click／submit の値は保存する E で、文字列の上限には数えない（`src/ui_check.rs` の `attr_string` と同じ）。
        if (typeof a.v === "string" && a.k !== "click" && a.k !== "submit") {
          const n = utf8Len(a.v);
          if (n > UI_LIM.str) exceeded = true;
          total += n;
        }
        if (a.k === "id") {
          if (ids.has(a.v)) invalid = true;
          else ids.add(a.v);
        }
      }
      if ((node.tag === 10 || node.tag === 11) && node.ch.length > 0) invalid = true;
      for (let i = node.ch.length - 1; i >= 0; i--) st.push([node.ch[i], depth + 1]);
    }
    if (total > UI_LIM.total) exceeded = true;
  }
  return invalid ? 0 : exceeded ? 2 : null;
}

// ---- 閉じた DOM アダプター（ADR 0040 決定 3・4）----
// DOM への呼び出しは createElement・createTextNode・setAttribute（許可一覧のみ）・value/checked の設定・replaceChildren だけ。
function uiSet(el, name, v) {
  if (!UI_SET_ATTRS.includes(name)) throw new InternalError("許可一覧にない属性 " + name);
  el.setAttribute(name, v);
}

// `addEventListener`／`removeEventListener` も閉じたアダプターの一部。DOM Event・target は Sigil に渡さない。
function uiListen(m, el, a, kind, regs) {
  const h = { gen: m.nextGen, kind, a, el, fn: null, on: false };
  h.fn = (domEv) => uiEvent(m, h, domEv);
  el.addEventListener(kind, h.fn);
  h.on = true;
  regs.push(h);
}

function uiBuild(m, node, out, regs) {
  const doc = m.doc;
  if (node.t === "text") {
    out.push(doc.createTextNode(node.v));
  } else if (node.t === "frag") {
    for (const c of node.ch) uiBuild(m, c, out, regs);
  } else {
    const el = doc.createElement(UI_TAGS[node.tag]);
    let kind = 0;
    for (const a of node.at) if (a.k === "kind") kind = a.v;
    // Button は常に type=button（form の暗黙の送信にしない）。Input は種類を type に出す。
    if (node.tag === 8) uiSet(el, "type", "button");
    else if (node.tag === 10) uiSet(el, "type", UI_KINDS[kind]);
    for (const a of node.at) {
      switch (a.k) {
        case "id": case "class": case "title": case "for": case "name": case "placeholder": case "href":
          uiSet(el, a.k, a.v);
          break;
        case "required": case "disabled":
          if (a.v) uiSet(el, a.k, "");
          break;
        case "value": el.value = a.v; break;
        case "checked": el.checked = a.v; break;
        case "click": uiListen(m, el, a, "click", regs); break;
        case "submit": uiListen(m, el, a, "submit", regs); break;
        default: break;
      }
    }
    const kids = [];
    for (const c of node.ch) uiBuild(m, c, kids, regs);
    if (kids.length > 0) el.replaceChildren(...kids);
    out.push(el);
  }
}

// 木が持つ保存済みのイベント値 E を一度だけ破棄する（前順。破棄後は値を空にして二重にしない）。
function uiDropTree(m, root) {
  if (root === null || root === undefined || m.edrop === 0) return;
  const st = [root];
  while (st.length > 0) {
    const n = st.pop();
    if (n.t === "text") continue;
    if (n.t === "el") {
      for (const a of n.at) {
        if (a.k === "click" || a.k === "submit") {
          const v = a.v;
          a.v = undefined;
          dropVal(m.edrop, v);
        }
      }
    }
    for (let i = n.ch.length - 1; i >= 0; i--) st.push(n.ch[i]);
  }
}

// 登録の解除（DOM の `removeEventListener`）。一件の失敗で残りを止めず、最初の例外を返す。
function uiUnregister(regs) {
  let err = null;
  for (const h of regs) {
    if (!h.on) continue;
    h.on = false;
    try { h.el.removeEventListener(h.kind, h.fn); } catch (e) { if (err === null) err = e; }
  }
  return err;
}

// ---- マウントの寿命 ----
// 描画: 新しい DOM 部品を作ってから root の子を置換する。作る途中の例外は呼び出し側が停止として扱う。
function uiRender(m, node) {
  const top = [];
  const regs = [];
  m.nextGen = m.gen + 1;
  m.pendingRegs = regs;
  uiBuild(m, node, top, regs);
  return { top, regs };
}

// 捕捉値（view・update の環境）→ program → model の順に、一度だけ破棄する。
function uiDropValues(m) {
  const view = m.view;
  const update = m.update;
  const model = m.model;
  m.view = undefined;
  m.update = undefined;
  m.model = undefined;
  dropVal(FN_DROP, view);
  dropVal(FN_DROP, update);
  dropVal(m.mdrop, model);
}

// 現行の登録・木・値をすべて片付ける（一度だけ）: 登録解除 → DOM の切り離し → 木のイベント値・捕捉値・model の破棄 →
// root の権利の解放。戻りは最初の DOM 例外の有無。
function uiTeardown(m) {
  if (m.cleaned) return false;
  m.cleaned = true;
  m.gen = -1;
  let threw = uiUnregister(m.regs) !== null;
  if (m.pendingRegs !== null) {
    if (uiUnregister(m.pendingRegs) !== null) threw = true;
    m.pendingRegs = null;
  }
  m.regs = [];
  try {
    m.el.replaceChildren();
  } catch (e) {
    threw = true;
  }
  const tree = m.tree;
  const pending = m.pendingTree;
  m.tree = null;
  m.pendingTree = null;
  uiDropTree(m, tree);
  uiDropTree(m, pending);
  uiDropValues(m);
  UI_ACTIVE.delete(m.el);
  return threw;
}

// cleanup（dispose・unmount・Sigil の破棄）。冪等。
function mountCleanup(m) {
  if (m.state === "disposed") return;
  const failed = m.state === "failed";
  m.state = "disposed";
  if (failed) return;
  // 最初の失敗を cleanup の二次失敗で上書きしない。
  if (uiTeardown(m) && S !== null && S.hostFail === null) S.hostFail = "DOM の切り離しで例外";
}

function uiUnmount(m) {
  mountCleanup(m);
}

// 停止: 最初の失敗を記録し、登録解除・root の空化・所有値の破棄を一度だけ行って、以後のイベントを拒否する。
function uiFail(m, failure) {
  if (m.failure === null) m.failure = failure;
  if (m.state === "running") m.state = "failed";
  uiTeardown(m);
}

// `ui.mount` の初期化: 木の検査 → 描画。失敗は Result の Err で返し、消費した値を破棄して root を空にする。
function uiInit(root, node, model, view, update, mdrop, ety) {
  const m = {
    el: root.el, doc: root.doc, state: "running", model, mdrop, view, update, failure: null,
    edesc: ety[0], edrop: ety[1], gen: 0, nextGen: 1, regs: [], pendingRegs: null, tree: null, pendingTree: node,
    busy: false, pending: null, cleaned: false, prep: null,
  };
  let code = uiValidate(node);
  if (code === null) {
    try {
      const r = uiRender(m, node);
      m.el.replaceChildren(...r.top);
      m.regs = r.regs;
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
    return { a: 1, f: [{ a: code, f: [] }] };
  }
  return { a: 0, f: [m] };
}

// `view` の中で停止したとき: 消費した値を破棄し、root の権利を解放する（描画はまだ起きていない）。
function uiAbort(root, model, view, update, mdrop) {
  const m = { el: root.el, doc: root.doc, state: "disposed", model, mdrop, view, update };
  uiDropValues(m);
  UI_ACTIVE.delete(root.el);
}

function uiScrub(el) {
  try { el.replaceChildren(); } catch (e) { /* 失敗の通知は済んでいる */ }
  UI_ACTIVE.delete(el);
}

// ---- イベント配送（ADR 0040 決定 3）----
// 閉包 `{f, e}` を呼ぶ（`hofCall` と同じ引数の並べ方）。
function uiCall(fv, args) {
  return run(fv.f, fv.e === null ? args : [fv.e, ...args]);
}

function uiStopFailure() {
  const r = finishFail().failure;
  if (r.kind === "host") return { kind: "host", message: r.message };
  return { kind: "stop", message: r.stop.kind + "（" + r.stop.func + "）", stop: r.stop };
}

// 登録 `h` の発火。DOM Event は読まない（submit の `preventDefault` だけ）。戻りは無し。
function uiEvent(m, h, domEv) {
  if (h.kind === "submit") {
    try { domEv.preventDefault(); } catch (e) { /* 失敗しても Sigil には渡さない */ }
  }
  // 解除済み・古い世代・停止後・dispose 後のイベントは model に届かない。
  if (m.state !== "running" || h.gen !== m.gen) return;
  if (m.busy) {
    // 処理中の同期的な再入は host failure として、実行中の処理の終わりに停止する。
    if (m.pending === null) m.pending = "同じマウントへのイベントの再入";
    return;
  }
  if (S !== null) {
    // 別の Sigil の実行の最中に届いた（ホストの同期的な再入）。このマウントは host failure として停止する。
    uiFail(m, { kind: "host", message: "実行中の Sigil からの同期的な再入" });
    return;
  }
  m.busy = true;
  S = { host: m.prep.host, log: m.prep.log, traceDrop: m.prep.traceDrop, traceDead: false, hostFail: null, stop: -1, used: 0 };
  try {
    const fail = uiStep(m, h);
    if (fail !== null) uiFail(m, fail);
  } catch (e) {
    uiFail(m, { kind: "internal", message: e instanceof InternalError ? e.message : String(e) });
  } finally {
    S = null;
    m.busy = false;
  }
}

// 一件の処理: 複製 → update → view → 木の検査 → 描画。失敗は failure オブジェクトで返す（成功は null）。
function uiStep(m, h) {
  const ev = conv(m.edesc, h.a.v, 2);
  let r = uiCall(m.update, [{ c: m, k: "model" }, ev]);
  if (!r.ok || S.hostFail !== null) return uiStopFailure();
  if (m.pending !== null) return { kind: "host", message: m.pending };
  r = uiCall(m.view, [m.model]);
  if (!r.ok || S.hostFail !== null) {
    return uiStopFailure();
  }
  const node = r.value;
  m.pendingTree = node;
  if (m.pending !== null) return { kind: "host", message: m.pending };
  const code = uiValidate(node);
  if (code !== null) {
    const name = UI_ERRORS[code];
    // 失敗の kind は P2-1 の四種のまま（ADR 0040 決定 6）。イベント中の木の失敗は「停止」として UiError の名前を添える。
    return { kind: "stop", error: name, message: "UiError." + name };
  }
  let built;
  try {
    built = uiRender(m, node);
    if (m.pending !== null) return { kind: "host", message: m.pending };
    const err = uiUnregister(m.regs);
    if (err !== null) throw err;
    m.el.replaceChildren(...built.top);
  } catch (e) {
    return { kind: "host", message: "DOM の操作で例外" };
  }
  // 成功: 古い世代を破棄し、新しい世代を現行にする。
  const old = m.tree;
  m.regs = built.regs;
  m.pendingRegs = null;
  m.gen = m.nextGen;
  m.tree = node;
  m.pendingTree = null;
  uiDropTree(m, old);
  // 旧世代の破棄中のホスト境界の失敗（traceDrop の例外・Promise）も、update／view 中と同じく停止にする。
  if (S.hostFail !== null) return { kind: "host", message: S.hostFail };
  if (m.pending !== null) return { kind: "host", message: m.pending };
  return null;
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
      mountCleanup(m);
      return S.hostFail === null ? { ok: true } : { ok: false, failure: { kind: "host", message: S.hostFail } };
    } catch (e) {
      return { ok: false, failure: { kind: "internal", message: e instanceof InternalError ? e.message : String(e) } };
    } finally {
      S = null;
    }
  };
  return Object.freeze({ dispose, status });
}

export function mount(rootElement, host) {
  if (S !== null) return entryFail("実行中の mount への再入");
  let doc;
  try {
    if (rootElement === null || typeof rootElement !== "object") return entryFail("rootElement が Element でない");
    doc = rootElement.ownerDocument;
    const win = doc ? doc.defaultView : null;
    const El = win ? win.Element : undefined;
    if (typeof El !== "function" || !(rootElement instanceof El)) return entryFail("rootElement が同じ realm の Element でない");
    const ln = String(rootElement.localName).toLowerCase();
    if (ln === "html" || ln === "head" || ln === "body") return entryFail("html・head・body は root にできない");
    if (rootElement.isConnected !== true) return entryFail("rootElement が文書に接続されていない");
    if (rootElement.firstChild !== null) return entryFail("rootElement が空でない");
    if (UI_ACTIVE.has(rootElement)) return entryFail("同じ rootElement が既にマウントされている");
  } catch (e) {
    return { ok: false, failure: { kind: "host", message: "rootElement の読み取りで例外" } };
  }
  let prep;
  try {
    prep = prepare([], host);
  } catch (e) {
    return entryFail("host の読み取りで例外");
  }
  if (prep.fail) return prep.fail;
  prep.host = host;
  UI_ACTIVE.add(rootElement);
  S = { host, log: prep.log, traceDrop: prep.traceDrop, traceDead: false, hostFail: null, stop: -1, used: 0 };
  let res;
  try {
    const r = exec([{ el: rootElement, doc }]);
    if (!r.ok) {
      res = r;
    } else if (S.hostFail === null && r.value.a === 0) {
      res = { ok: true, controller: uiController(r.value.f[0], prep) };
    } else {
      if (r.value.a === 0) mountCleanup(r.value.f[0]);
      if (S.hostFail !== null) {
        res = finishFail();
      } else {
        const name = UI_ERRORS[r.value.f[0].a];
        res = { ok: false, failure: { kind: "entry", error: name, message: "UiError." + name } };
      }
    }
  } catch (e) {
    res = { ok: false, failure: { kind: "internal", message: e instanceof InternalError ? e.message : String(e) } };
  } finally {
    S = null;
  }
  if (!res.ok) uiScrub(rootElement);
  return res;
}
