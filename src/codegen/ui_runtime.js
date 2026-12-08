
// ---- std.ui（ADR 0040 決定 2・3・4・6。Issue #889 段 3: 初期描画・cleanup、Issue #892 段 4: イベント配送・再描画、Issue #894 段 5: 入力取り込み・focus・IME、Issue #896 段 6: origin 基準の URL 解決）----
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
    case "input": return textLike || area;
    case "check": return input && kind === 2;
    default: return false;
  }
}

// 検査の文脈（ADR 0040 決定 4）: host が渡す document の location の origin と URL。`<base href>` には依存しない。
// 取れない・http／https でない（opaque origin 等）なら null（href は全て InvalidUrl になる）。
function uiUrlCtx(doc) {
  try {
    const loc = doc.location;
    const win = doc.defaultView;
    const URLc = win && typeof win.URL === "function" ? win.URL : URL;
    const origin = loc.origin;
    const href = loc.href;
    if (typeof origin !== "string" || typeof href !== "string" || !/^https?:\/\//.test(origin)) return null;
    if (new URLc(href).origin !== origin) return null;
    return { URLc, origin, href };
  } catch (e) {
    return null;
  }
}

// `ui.url` の許可文字列を document の URL を基準に解決し、同一 origin の http／https のときだけ絶対 URL を返す。
function uiResolve(ctx, v) {
  if (ctx === null) return null;
  try {
    const u = new ctx.URLc(v, ctx.href);
    if (u.origin !== ctx.origin || (u.protocol !== "http:" && u.protocol !== "https:")) return null;
    return u.href;
  } catch (e) {
    return null;
  }
}

// 木の検査（`src/ui_check.rs` の `check_tree` と同じ明示スタック。加えて href の解決）。
// InvalidTree(0)、InvalidUrl(1)、LimitExceeded(2) の順に優先する。
function uiValidate(root, ctx) {
  let invalid = false;
  let badUrl = false;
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
        // イベント属性の値は保存する E・変換関数で、文字列の上限には数えない（`src/ui_check.rs` の `attr_string` と同じ）。
        if (typeof a.v === "string" && a.k !== "click" && a.k !== "submit") {
          const n = utf8Len(a.v);
          if (n > UI_LIM.str) exceeded = true;
          total += n;
        }
        // href は document の origin を基準に解決し、同一 origin（http／https）であることを描画前に再確認する。
        if (a.k === "href" && uiResolve(ctx, a.v) === null) badUrl = true;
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
  return invalid ? 0 : badUrl ? 1 : exceeded ? 2 : null;
}

// ---- 閉じた DOM アダプター（ADR 0040 決定 3・4）----
// DOM への呼び出しは createElement・createTextNode・setAttribute（許可一覧のみ）・value/checked の設定・replaceChildren だけ。
function uiSet(el, name, v) {
  if (!UI_SET_ATTRS.includes(name)) throw new InternalError("許可一覧にない属性 " + name);
  el.setAttribute(name, v);
}

// `addEventListener`／`removeEventListener` も閉じたアダプターの一部。DOM Event・target は Sigil に渡さない。
// 登録 `h` は要素・世代・保存値（属性 `a`）と、実際に付けた (種類, 関数) の組 `ls` を持つ。
function uiNewReg(m, el, a, kind, regs) {
  const h = { gen: m.nextGen, kind, a, el, id: null, ls: [], composing: false, start: null, cancel: null };
  regs.push(h); // 付ける途中で例外になっても、付けた分は teardown が外す
  return h;
}

function uiAdd(h, type, fn) {
  h.el.addEventListener(type, fn);
  h.ls.push([type, fn]);
}

function uiListen(m, el, a, kind, regs) {
  const h = uiNewReg(m, el, a, kind, regs);
  uiAdd(h, kind, (domEv) => uiEvent(m, h, domEv, false));
}

// 入力の取り込み。text 系は `input`（IME の composition 中は配送せず、`compositionend` の確定値を一回だけ配送）、
// checkbox は `change`。
function uiListenInput(m, el, a, kind, regs, id) {
  const h = uiNewReg(m, el, a, kind, regs);
  h.id = id;
  if (kind === "check") {
    uiAdd(h, "change", (domEv) => uiEvent(m, h, domEv, false));
    return;
  }
  uiAdd(h, "input", (domEv) => uiEvent(m, h, domEv, false));
  uiAdd(h, "compositionstart", () => {
    // 古い世代（再描画で置き換わった要素）の通知は model 側の状態（`m.commit`）に触れず捨てる（`compositionend` と同じ不変条件）。
    if (m.state !== "running" || h.gen !== m.gen) return;
    h.composing = true; m.commit = null; h.cancel = null; h.start = uiPeek(h.el);
  });
  uiAdd(h, "compositionend", (domEv) => {
    h.composing = false;
    // 取り消し（Esc 等）と値を変えない composition は、要素の値が `compositionstart` 時点のままなので配送しない
    // （`compositionend.data` はブラウザごとの差があるので使わない。ADR 0040 段 7 のメモ）。続く同じ値の `input` も無視する。
    const start = h.start;
    h.start = null;
    // 古い世代（再描画で置き換わった要素）の通知は何も立てずに捨てる（`uiEvent` の世代検査と同じ不変条件）。
    if (m.state !== "running" || h.gen !== m.gen) return;
    if (start !== null && start !== undefined && uiPeek(h.el) === start) {
      // 取り消しは再描画を伴わないので、直後の同じ値の `input` は同じ登録へ届く。id の有無によらず登録単位で見張る。
      h.cancel = start;
      return;
    }
    const before = m.gen;
    uiEvent(m, h, domEv, true);
    // 確定値の配送で再描画されたら、直後に届く同じ値の `input` を一回だけ無視する。Safari 系は確定の後の `input` が
    // focus 復元先の新しい要素へ届き得るので、旧世代の通知として落ちるだけに頼らず、新しい要素の値で見張る。
    if (m.state === "running" && h.gen === before && m.gen !== before && h.id !== null) {
      const n = m.ids.get(h.id);
      m.commit = n === undefined ? null : { id: h.id, value: uiPeek(n.el) };
    }
  });
}

// 確定値の二重配送の判定用に値を読む（読めなければ null。失敗の扱いは配送の側が行う）。
function uiPeek(el) {
  try { const v = el.value; return typeof v === "string" ? v : null; } catch (e) { return null; }
}

function uiIdOf(node) {
  for (const a of node.at) if (a.k === "id") return a.v;
  return null;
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
        case "id": case "class": case "title": case "for": case "name": case "placeholder":
          uiSet(el, a.k, a.v);
          break;
        case "href": {
          const u = uiResolve(m.ctx, a.v);
          if (u === null) throw new InternalError("検査済みの href が解決できない");
          uiSet(el, "href", u);
          break;
        }
        case "required": case "disabled":
          if (a.v) uiSet(el, a.k, "");
          break;
        case "value": el.value = a.v; break;
        case "checked": el.checked = a.v; break;
        case "click": uiListen(m, el, a, "click", regs); break;
        case "submit": uiListen(m, el, a, "submit", regs); break;
        case "input": uiListenInput(m, el, a, "input", regs, uiIdOf(node)); break;
        case "check": uiListenInput(m, el, a, "check", regs, uiIdOf(node)); break;
        default: break;
      }
    }
    // focus の復元のために、入力要素の id → (要素, タグ, 種類) を控える（id の一意は木の検査済み）。
    if (node.tag === 10 || node.tag === 11) {
      for (const a of node.at) if (a.k === "id") m.buildIds.set(a.v, { el, tag: node.tag, kind });
    }
    const kids = [];
    for (const c of node.ch) uiBuild(m, c, kids, regs);
    if (kids.length > 0) el.replaceChildren(...kids);
    out.push(el);
  }
}

// 木が持つ保存済みのイベント値 E を一度だけ破棄する（前順。破棄後は値を空にして二重にしない）。
function uiDropTree(m, root) {
  if (root === null || root === undefined) return;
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
        } else if (a.k === "input" || a.k === "check") {
          const v = a.v;
          a.v = undefined;
          dropVal(FN_DROP, v);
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
    const ls = h.ls;
    h.ls = [];
    for (const [type, fn] of ls) {
      try { h.el.removeEventListener(type, fn); } catch (e) { if (err === null) err = e; }
    }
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
  const ids = new Map();
  m.buildIds = ids;
  uiBuild(m, node, top, regs);
  m.buildIds = null;
  return { top, regs, ids };
}

// 捕捉値（view・update の環境）→ program → model の順に、一度だけ破棄する。
function uiDropValues(m) {
  const view = m.view;
  const update = m.update;
  const model = m.model;
  const effect = m.effect === undefined ? null : m.effect;
  m.view = undefined;
  m.update = undefined;
  m.model = undefined;
  m.effect = null;
  // 発行済みで未完了の要求は中止する（完了しても配送されない）。
  if (m.inflight) {
    for (const ac of m.inflight) { try { ac.abort(); } catch (e) { /* 中止の失敗は無視する */ } }
    m.inflight.clear();
  }
  dropVal(FN_DROP, view);
  dropVal(FN_DROP, update);
  if (effect !== null) dropVal(FN_DROP, effect);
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
function uiInit(root, node, model, view, update, mdrop, ety, effect) {
  const m = {
    el: root.el, doc: root.doc, state: "running", model, mdrop, view, update, failure: null,
    // `client.mount` の効果フック（`ui.mount` では null）と、発行した要求の中止用の集合（ADR 0041 決定 5）。
    effect: effect === undefined ? null : effect, inflight: new Set(), evc: null,
    edesc: ety[0], edrop: ety[1], gen: 0, nextGen: 1, regs: [], pendingRegs: null, tree: null, pendingTree: node,
    busy: false, pending: null, cleaned: false, prep: null, ids: new Map(), buildIds: null, ctx: uiUrlCtx(root.doc), commit: null,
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
    return { a: 1, f: [{ a: code, f: [] }] };
  }
  return { a: 0, f: [m] };
}

// `view` の中で停止したとき: 消費した値を破棄し、root の権利を解放する（描画はまだ起きていない）。
function uiAbort(root, model, view, update, mdrop, effect) {
  const m = { el: root.el, doc: root.doc, state: "disposed", model, mdrop, view, update, effect: effect === undefined ? null : effect };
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
// `commit` は IME の `compositionend` からの配送（確定値を一回だけ配送する）。
function uiEvent(m, h, domEv, commit) {
  if (h.kind === "submit") {
    try { domEv.preventDefault(); } catch (e) { /* 失敗しても Sigil には渡さない */ }
  }
  // 解除済み・古い世代・停止後・dispose 後のイベントは model に届かない。
  if (m.state !== "running" || h.gen !== m.gen) return;
  if (h.kind === "input" && !commit) {
    // composition 中の中間の input は配送しない。直前の compositionend で配送済みの確定値と同じ input も配送しない。
    let composing = h.composing;
    try { if (domEv.isComposing === true) composing = true; } catch (e) { /* 読めなければ composition とは見なさない */ }
    if (composing) return;
    // 取り消し直後の同じ値の `input` は一回だけ配送しない（次の入力は配送する）。
    const cv = h.cancel;
    h.cancel = null;
    if (cv !== null && uiPeek(h.el) === cv) return;
    const c = m.commit;
    m.commit = null;
    if (c !== null && c.id === h.id && c.value !== null && uiPeek(h.el) === c.value) return;
  } else {
    m.commit = null;
  }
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

// 入力値の取り込み（ADR 0040 決定 3・5）。text 系は妥当な UTF-16 の String（孤立サロゲートは置換せず境界失敗、
// 上限超過は割り当てる前に拒否）、checkbox は Bool にコピーする。検証（parse_int・篩型等）は update 側の責務。
function uiReadInput(h) {
  let v;
  try {
    v = h.kind === "check" ? h.el.checked : h.el.value;
  } catch (e) {
    return { fail: { kind: "host", message: "入力値の読み取りで例外" } };
  }
  if (h.kind === "check") {
    // checkbox の値は Bool だけ（真偽値でない値を黙って false に丸めない）。
    if (typeof v !== "boolean") return { fail: { kind: "host", message: "チェック状態が真偽値でない" } };
    return { v };
  }
  if (typeof v !== "string") return { fail: { kind: "host", message: "入力値が文字列でない" } };
  // UTF-16 の単位数が上限を超えれば UTF-8 でも超える（1 単位は 1 バイト以上）。数える前に拒否する。
  if (v.length > UI_LIM.str || utf8Len(v) > UI_LIM.str) {
    return { fail: { kind: "stop", error: "LimitExceeded", message: "UiError.LimitExceeded" } };
  }
  if (!wellFormed(v)) return { fail: { kind: "host", message: "入力値が妥当な UTF-16 でない" } };
  return { v };
}

// focus と選択範囲（ADR 0040 決定 3）。再描画の前に、root 内の木が持つ入力要素のうち focus 中のものと選択範囲を読む。
// 選択範囲の添字は DOM の UTF-16 の値のまま不透明に扱い、Sigil の String.len／Int とは混ぜない。
function uiReadFocus(m) {
  const act = m.doc.activeElement;
  if (act === null || act === undefined) return null;
  for (const [id, e] of m.ids) {
    if (e.el !== act) continue;
    const text = e.tag === 11 || e.kind === 0 || e.kind === 1;
    if (!text) return { id, tag: e.tag, kind: e.kind, sel: null };
    return { id, tag: e.tag, kind: e.kind, sel: { start: act.selectionStart, end: act.selectionEnd, dir: act.selectionDirection } };
  }
  return null; // マウント外・木の外の focus は変えない
}

// 新しい木に、同じ id で同じ要素・入力型のものがあるときだけ focus と選択範囲を戻す。
function uiRestoreFocus(f, ids) {
  if (f === null) return;
  const n = ids.get(f.id);
  if (n === undefined || n.tag !== f.tag || n.kind !== f.kind) return;
  n.el.focus({ preventScroll: true });
  if (f.sel !== null && typeof f.sel.start === "number" && typeof f.sel.end === "number") {
    n.el.setSelectionRange(f.sel.start, f.sel.end, typeof f.sel.dir === "string" ? f.sel.dir : "none");
  }
}

// 一件の処理: 複製 → update → view → 木の検査 → 描画。失敗は failure オブジェクトで返す（成功は null）。
function uiStep(m, h) {
  let ev;
  if (h.kind === "input" || h.kind === "check") {
    // DOM の現在値（検査済みの String／Bool）を保存した変換関数に渡して E を作る。
    const got = uiReadInput(h);
    if (got.fail) return got.fail;
    const mapped = uiCall(h.a.v, [got.v]);
    if (!mapped.ok || S.hostFail !== null) return uiStopFailure();
    ev = mapped.value;
  } else {
    ev = conv(m.edesc, h.a.v, 2);
  }
  return uiStepEvent(m, ev);
}

// イベント `ev` の 1 サイクル（更新 → 描画 → 効果）。`client.mount` の効果フックには、`update` が消費する前の `E` の複製を渡す。
function uiStepEvent(m, ev) {
  const evc = m.effect !== null ? conv(m.edesc, ev, 2) : null;
  const fail = uiStepCore(m, ev);
  if (fail !== null || evc === null) {
    if (evc !== null) dropVal(m.edrop, evc);
    return fail;
  }
  // 効果段階: 更新後の最新状態と発生イベントで `effect` を呼ぶ（`net.client`・`console`）。
  S.cm = m;
  const r = uiCall(m.effect, [m.model, evc]);
  S.cm = null;
  if (!r.ok || S.hostFail !== null) return uiStopFailure();
  if (m.pending !== null) return { kind: "host", message: m.pending };
  return null;
}

function uiStepCore(m, ev) {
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
  const code = uiValidate(node, m.ctx);
  if (code !== null) {
    const name = UI_ERRORS[code];
    // 失敗の kind は P2-1 の四種のまま（ADR 0040 決定 6）。イベント中の木の失敗は「停止」として UiError の名前を添える。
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
  // 成功: 古い世代を破棄し、新しい世代を現行にする。
  const old = m.tree;
  m.regs = built.regs;
  m.ids = built.ids;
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

// ---- クライアント通信（ADR 0041 決定 2・5）----
// ワイヤ形式: Int は JSON の数（絶対値が 2^53-1 以下。超える値は表せない）、Float は有限な数、Bool、String は妥当な UTF-16、
// Unit は null、List・組は配列、構造体は欄名の object（欄の過不足を拒否）、列挙型は腕の名前の文字列（欄なし）または
// `{ "腕": [欄...] }`（`Option`・`Result` も同じ）。受け取る本文は 1 MiB まで、ネストは 128 まで。
const CLIENT_MAX_BODY = 1048576;
const CLIENT_MAX_DEPTH = 128;
const CLIENT_ERR = { network: 0, status: 1, decode: 2, token: 3 };

class JsonFail extends Error {}

function jsonEncode(di, v, depth) {
  if (depth > CLIENT_MAX_DEPTH) throw new JsonFail("深さの上限");
  const d = TYS[di];
  switch (d.k) {
    case "int":
      if (v > 9007199254740991n || v < -9007199254740991n) throw new JsonFail("Int が 2^53-1 を超える");
      return Number(v);
    case "float":
      if (!Number.isFinite(v)) throw new JsonFail("有限でない Float");
      return v;
    case "bool": return v;
    case "unit": return null;
    case "str":
      if (!wellFormed(v)) throw new JsonFail("孤立サロゲート");
      return v;
    case "list": return v.map((x) => jsonEncode(d.e, x, depth + 1));
    case "tuple": return v.map((x, i) => jsonEncode(d.e[i], x, depth + 1));
    case "struct": {
      // 欄名が `__proto__` でも欄になるよう、プロトタイプを持たない object にする。
      const o = Object.create(null);
      for (let i = 0; i < d.e.length; i++) o[d.fn[i]] = jsonEncode(d.e[i], v[i], depth + 1);
      return o;
    }
    case "enum": {
      const arm = d.v[v.a];
      if (arm.e.length === 0) return arm.n;
      return { [arm.n]: v.f.map((x, i) => jsonEncode(arm.e[i], x, depth + 1)) };
    }
    default:
      throw new JsonFail("表現のない型");
  }
}

function jsonDecode(di, j, depth) {
  if (depth > CLIENT_MAX_DEPTH) throw new JsonFail("深さの上限");
  const d = TYS[di];
  switch (d.k) {
    case "int":
      if (typeof j !== "number" || !Number.isSafeInteger(j)) throw new JsonFail("Int でない");
      return BigInt(j);
    case "float":
      if (typeof j !== "number" || !Number.isFinite(j)) throw new JsonFail("有限な Float でない");
      return j;
    case "bool":
      if (typeof j !== "boolean") throw new JsonFail("Bool でない");
      return j;
    case "unit":
      if (j !== null) throw new JsonFail("Unit でない");
      return null;
    case "str":
      if (typeof j !== "string" || !wellFormed(j)) throw new JsonFail("String でない");
      return j;
    case "list":
      if (!Array.isArray(j)) throw new JsonFail("List でない");
      return j.map((x) => jsonDecode(d.e, x, depth + 1));
    case "tuple":
      if (!Array.isArray(j) || j.length !== d.e.length) throw new JsonFail("組でない");
      return j.map((x, i) => jsonDecode(d.e[i], x, depth + 1));
    case "struct": {
      if (j === null || typeof j !== "object" || Array.isArray(j)) throw new JsonFail("構造体でない");
      const keys = Object.keys(j);
      if (keys.length !== d.e.length) throw new JsonFail("欄の過不足");
      const out = new Array(d.e.length);
      for (let i = 0; i < d.e.length; i++) {
        if (!Object.prototype.hasOwnProperty.call(j, d.fn[i])) throw new JsonFail("欄がない");
        out[i] = jsonDecode(d.e[i], j[d.fn[i]], depth + 1);
      }
      return out;
    }
    case "enum": {
      if (typeof j === "string") {
        const a = d.v.findIndex((x) => x.n === j && x.e.length === 0);
        if (a < 0) throw new JsonFail("未知の腕");
        return { a, f: [] };
      }
      if (j === null || typeof j !== "object" || Array.isArray(j)) throw new JsonFail("列挙型でない");
      const keys = Object.keys(j);
      if (keys.length !== 1) throw new JsonFail("腕が 1 つでない");
      const a = d.v.findIndex((x) => x.n === keys[0] && x.e.length > 0);
      if (a < 0) throw new JsonFail("未知の腕");
      const fs = j[keys[0]];
      if (!Array.isArray(fs) || fs.length !== d.v[a].e.length) throw new JsonFail("腕の欄の数");
      return { a, f: fs.map((x, i) => jsonDecode(d.v[a].e[i], x, depth + 1)) };
    }
    default:
      throw new JsonFail("表現のない型");
  }
}

// `Authorization: Bearer` に載せられる形（RFC 6750 の b64token）。空・不正形式は通信前に拒否する。
function clientTokenOk(t) {
  return typeof t === "string" && t.length > 0 && t.length <= 4096 && /^[A-Za-z0-9._~+\/-]+=*$/.test(t);
}

// 同一オリジンの絶対パスだけ（スキーム・ホスト・`//`・`\`・制御文字は拒否する）。
function clientPathOk(p) {
  return typeof p === "string" && p.length > 0 && p.length <= 2048 && p[0] === "/" && p[1] !== "/" && !/[\\\u0000-\u001f\u007f?#]/.test(p) && wellFormed(p);
}

// 応答 `v` の篩型条件を `check` 関数で検査する（入口の引数と同じ記述子 `ENTRY_CHECK_TYS`）。戻りは 0（合格）・1（違反）・2（停止）。
function clientRefine(ci, v0) {
  const st = [[ci, v0, 0]];
  while (st.length > 0) {
    const t = st.pop();
    const d = ENTRY_CHECK_TYS[t[0]];
    const v = t[1];
    if (t[2] === 1) {
      const r = run(d.f, [conv(d.d, v, 3)]);
      if (!r.ok || S.hostFail !== null) return 2;
      if (r.value.a !== 0) return 1;
      continue;
    }
    switch (d.k) {
      case "refined":
        st.push([t[0], v, 1]);
        if (d.e >= 0) st.push([d.e, v, 0]);
        break;
      case "list":
        if (d.e >= 0) for (let i = v.length - 1; i >= 0; i--) st.push([d.e, v[i], 0]);
        break;
      case "tuple":
      case "struct":
        for (let i = d.e.length - 1; i >= 0; i--) if (d.e[i] >= 0) st.push([d.e[i], v[i], 0]);
        break;
      case "enum": {
        const es = d.v[v.a];
        for (let i = es.length - 1; i >= 0; i--) if (es[i] >= 0) st.push([es[i], v.f[i], 0]);
        break;
      }
      default:
        break;
    }
  }
  return 0;
}

// 完了（Ok／Err の Result）をマウントへ非同期に投入する。呼び出しは常にマイクロタスク以降で、Sigil の実行中には届かない。
function clientComplete(m, tev, res, refine) {
  if (m.state !== "running" || S !== null) {
    // 停止・dispose 済み（または別の実行中）: 配送せず、関数値を破棄する。
    if (S === null) {
      S = { host: m.prep ? m.prep.host : null, log: m.prep ? m.prep.log : null, traceDrop: m.prep ? m.prep.traceDrop : null, traceDead: false, hostFail: null, stop: -1, used: 0 };
      try { dropVal(FN_DROP, tev); } finally { S = null; }
    }
    return;
  }
  if (m.busy) {
    uiFail(m, { kind: "host", message: "実行中のマウントへの通信完了の再入" });
    return;
  }
  m.busy = true;
  S = { host: m.prep.host, log: m.prep.log, traceDrop: m.prep.traceDrop, traceDead: false, hostFail: null, stop: -1, used: 0 };
  try {
    let fail = null;
    // 応答の篩型の違反は `DecodeError`（言語上の停止は停止として扱う）。
    let rc = 0;
    if (res.a === 0 && refine >= 0) rc = clientRefine(refine, res.f[0]);
    if (rc === 1) res = { a: 1, f: [{ a: CLIENT_ERR.decode, f: [] }] };
    const mapped = rc === 2 ? { ok: false } : uiCall(tev, [res]);
    if (!mapped.ok || S.hostFail !== null) fail = uiStopFailure();
    else fail = uiStepEvent(m, mapped.value);
    if (fail !== null) uiFail(m, fail);
  } catch (e) {
    uiFail(m, { kind: "internal", message: e instanceof InternalError ? e.message : String(e) });
  } finally {
    S = null;
    m.busy = false;
  }
}

// `client.fetch`／`client.fetch_auth`（効果 `net.client`）: 同一オリジンへ型付き要求を非同期に発行する。戻りは Unit。
// info = [Req の記述子, Req の破棄の記述子, Resp の記述子, E の記述子, Result<Resp, ClientError> の記述子]
function clientFetch(ep, tok, req, tev, info) {
  const m = S.cm;
  if (m === null || m === undefined) {
    dropVal(info[1], req);
    dropVal(FN_DROP, tev);
    if (S.hostFail === null) S.hostFail = "client.fetch がマウントの効果フックの外で呼ばれた";
    return;
  }
  const err = (code, status) => ({ a: 1, f: [code === CLIENT_ERR.status ? { a: code, f: [BigInt(status)] } : { a: code, f: [] }] });
  const finish = (res) => { Promise.resolve().then(() => clientComplete(m, tev, res, -1)); };
  // 通信前の検査（この順）: トークン → 要求の直列化 → パス。
  if (tok !== null && !clientTokenOk(tok)) {
    dropVal(info[1], req);
    finish(err(CLIENT_ERR.token));
    return;
  }
  const path = ep[0];
  const post = ep[1].a === 1;
  let body = null;
  try {
    body = jsonEncode(info[0], req, 0);
  } catch (e) {
    if (!(e instanceof JsonFail)) throw e;
    dropVal(info[1], req);
    finish(err(CLIENT_ERR.decode));
    return;
  }
  dropVal(info[1], req);
  if (!clientPathOk(path)) {
    finish(err(CLIENT_ERR.network));
    return;
  }
  let text = null;
  if (body !== null) {
    text = JSON.stringify(body);
    if (utf8Len(text) > CLIENT_MAX_BODY) {
      finish(err(CLIENT_ERR.decode));
      return;
    }
  }
  // 同一オリジンの保証は `<base href>` に依存させず、文書の origin を基準にした絶対 URL で発行する（`ui.url` と同じ）。
  const ctx = m.ctx;
  if (ctx === null || ctx === undefined) {
    finish(err(CLIENT_ERR.network));
    return;
  }
  let url = ctx.origin + path;
  const init = { method: post ? "POST" : "GET", credentials: "same-origin", redirect: "error", cache: "no-store", headers: { "Accept": "application/json" } };
  if (tok !== null) init.headers["Authorization"] = "Bearer " + tok;
  if (post) {
    init.headers["Content-Type"] = "application/json";
    init.body = text === null ? "null" : text;
  } else if (text !== null) {
    url = url + "?req=" + encodeURIComponent(text);
  }
  let doFetch = null;
  try {
    const h = m.prep ? m.prep.host : null;
    if (h !== null && typeof h === "object" && typeof h.fetch === "function") doFetch = (u, i) => h.fetch(u, i);
    else if (m.doc && m.doc.defaultView && typeof m.doc.defaultView.fetch === "function") doFetch = (u, i) => m.doc.defaultView.fetch(u, i);
  } catch (e) {
    doFetch = null;
  }
  if (doFetch === null) {
    finish(err(CLIENT_ERR.network));
    return;
  }
  let ac = null;
  try {
    if (typeof AbortController === "function") { ac = new AbortController(); init.signal = ac.signal; m.inflight.add(ac); }
  } catch (e) {
    ac = null;
  }
  const done = (res) => {
    if (ac !== null) m.inflight.delete(ac);
    clientComplete(m, tev, res, info[5]);
  };
  let p;
  try {
    p = Promise.resolve(doFetch(url, init));
  } catch (e) {
    p = Promise.reject(e);
  }
  p.then((resp) => {
    if (resp === null || typeof resp !== "object") return done(err(CLIENT_ERR.network));
    const status = resp.status;
    if (typeof status !== "number" || !Number.isInteger(status)) return done(err(CLIENT_ERR.network));
    if (status !== 200) return done(err(CLIENT_ERR.status, status));
    return Promise.resolve(resp.text()).then((raw) => {
      if (typeof raw !== "string" || raw.length > CLIENT_MAX_BODY || utf8Len(raw) > CLIENT_MAX_BODY) return done(err(CLIENT_ERR.decode));
      let v;
      try {
        v = jsonDecode(info[2], JSON.parse(raw), 0);
      } catch (e) {
        return done(err(CLIENT_ERR.decode));
      }
      done({ a: 0, f: [v] });
    });
  }).catch(() => done(err(CLIENT_ERR.network)));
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
