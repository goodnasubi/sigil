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

// ---- クライアント通信（ADR 0041 決定 2・5。JSON の規則・検査・発行は共有の `ui_client.js`）----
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
  const finish = (res) => { Promise.resolve().then(() => clientComplete(m, tev, res, -1)); };
  clientIssue(m, ep[0], ep[1].a === 1, tok, {
    dropReq: () => dropVal(info[1], req),
    encode: () => jsonEncode(info[0], req, 0),
    respDi: info[2],
    finish,
    done: (res) => clientComplete(m, tev, res, info[5]),
  });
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
  const rc = uiRootCheck(rootElement);
  if (rc.fail) return rc.fail;
  const doc = rc.doc;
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
