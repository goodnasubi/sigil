// 非 UI の入口の境界（P2-4 段 5 後続。Issue #925）。型記述子（`sigil.entry`）で、JS 出力の境界と同じ値の表現を線形メモリへ
// 書き・から読む。値の表現は JS 出力と同じ: Int=bigint、Float=number、Bool=boolean、Unit=null、String=string、Bytes=Uint8Array、
// 組・`List`=array、構造体=`{ fields }`、列挙型（`Option`・`Result` を含む）=`{ tag, fields }`、ParseError=null（中身を持たない。
// 検査は `null` だけを受け、線形メモリでは所有ブロックのない i32 の欄に 0 を置く。Issue #930）。メモリは内部に閉じる。
let ldBusy = false;

function ldCustom(module, name) {
  const sec = WebAssembly.Module.customSections(module, name);
  return sec.length === 0 ? null : JSON.parse(new TextDecoder().decode(sec[0]));
}

function ldIsHeap(d) {
  return d.k !== "int" && d.k !== "float" && d.k !== "bool" && d.k !== "unit" && d.k !== "perr";
}

// 入力値 `v0`（型記述子 `di0`）の検査と正規化した複製の作成。JS 出力の `conv(…, 0)` と同じ規則と文言（明示の積みで再帰しない）。
// host の値（getter／Proxy を含む）の各プロパティは 1 回だけ読み、検査に通った値だけを複製へ写す。線形メモリへはこの複製だけを
// 書く（検査のあとに host の値を読み直さない。Issue #929）。getter が投げた例外は JS 出力と同じく入口の失敗に丸める。
function ldNormalize(tys, di0, v0) {
  const bad = (m) => { throw new LdEntryError(m); };
  const path = new Set();
  const out = [undefined];
  const st = [[di0, v0, out, 0]];
  while (st.length > 0) {
    const t = st.pop();
    if (t.length === 1) { path.delete(t[0]); continue; }
    const v = t[1];
    const c = t[2];
    const k = t[3];
    const d = tys[t[0]];
    switch (d.k) {
      case "int":
        if (typeof v !== "bigint" || v < INT_MIN || v > INT_MAX) bad("i64 の範囲の bigint でなければならない");
        c[k] = v;
        break;
      case "float":
        if (typeof v !== "number") bad("number（Float）でなければならない");
        c[k] = v;
        break;
      case "bool":
        if (typeof v !== "boolean") bad("boolean でなければならない");
        c[k] = v;
        break;
      case "unit":
        if (v !== null) bad("null（Unit）でなければならない");
        c[k] = v;
        break;
      case "perr":
        if (v !== null) bad("null（ParseError）でなければならない");
        c[k] = v;
        break;
      case "str":
        if (typeof v !== "string") bad("string でなければならない");
        if (!ldWellFormed(v)) bad("孤立サロゲートを含まない UTF-16 でなければならない");
        c[k] = v;
        break;
      case "bytes": {
        if (!(v instanceof Uint8Array)) bad("Bytes は Uint8Array でなければならない");
        const buf = v.buffer;
        if (typeof SharedArrayBuffer !== "undefined" && buf instanceof SharedArrayBuffer) bad("共有 ArrayBuffer は渡せない");
        c[k] = new Uint8Array(v);
        break;
      }
      case "tuple":
      case "struct": {
        const n = d.e.length;
        let src = v;
        if (d.k === "tuple") {
          if (!Array.isArray(v) || v.length !== n) bad("組は要素数 " + n + " の array でなければならない");
        } else {
          const f = v === null || typeof v !== "object" ? undefined : v.fields;
          if (!Array.isArray(f) || f.length !== n) bad("構造体 " + d.n + " は fields が " + n + " 個の { fields } でなければならない");
          src = f;
        }
        if (path.has(v)) bad("循環した値は渡せない");
        path.add(v);
        st.push([v]);
        const dst = new Array(n);
        c[k] = d.k === "struct" ? { fields: dst } : dst;
        for (let i = n - 1; i >= 0; i--) st.push([d.e[i], src[i], dst, i]);
        break;
      }
      case "list": {
        if (!Array.isArray(v)) bad("List は array でなければならない");
        if (path.has(v)) bad("循環した値は渡せない");
        path.add(v);
        st.push([v]);
        const n = v.length;
        const dst = new Array(n);
        c[k] = dst;
        for (let i = n - 1; i >= 0; i--) st.push([d.e, v[i], dst, i]);
        break;
      }
      case "enum": {
        const tag = v === null || typeof v !== "object" ? undefined : v.tag;
        if (typeof tag !== "number" || !Number.isInteger(tag) || tag < 0 || tag >= d.v.length) bad("列挙型 " + d.n + " は腕番号 tag を持つ { tag, fields } でなければならない");
        const arm = d.v[tag];
        const fs = v.fields;
        if (!Array.isArray(fs) || fs.length !== arm.e.length) bad("列挙型 " + d.n + " の腕 " + arm.n + " は fields が " + arm.e.length + " 個でなければならない");
        if (path.has(v)) bad("循環した値は渡せない");
        path.add(v);
        st.push([v]);
        const dst = new Array(arm.e.length);
        c[k] = { tag, fields: dst };
        for (let i = arm.e.length - 1; i >= 0; i--) st.push([arm.e[i], fs[i], dst, i]);
        break;
      }
      default:
        bad("未知の型");
    }
  }
  return out[0];
}

class LdEntryError extends Error {}

function ldNew(x, mem, allocation) {
  const dv = () => new DataView(mem.buffer);
  const alloc = (n) => allocation.alloc(x.bd_alloc, n);
  // スロット（8 バイト）への格納。所有ブロックは新しく作り、子の格納は待ち行列に積む。
  const store = (tys, di, v, addr, q) => {
    const d = tys[di];
    switch (d.k) {
      case "int": dv().setBigInt64(addr, v, true); return;
      case "float": dv().setFloat64(addr, v, true); return;
      case "bool": dv().setInt32(addr, v ? 1 : 0, true); return;
      case "unit": return;
      case "perr": dv().setInt32(addr, 0, true); return;
      default: dv().setInt32(addr, block(tys, di, v, q), true);
    }
  };
  const block = (tys, di, v, q) => {
    const d = tys[di];
    switch (d.k) {
      case "str": {
        const u = new TextEncoder().encode(v);
        const b = allocation.alloc(x.bd_str_alloc, u.length);
        new Uint8Array(mem.buffer, x.bd_str_data(b), u.length).set(u);
        return b;
      }
      case "bytes": {
        const n = v.length;
        const hdr = alloc(16);
        const buf = n > 0 ? alloc(n) : 0;
        const w = dv();
        w.setInt32(hdr, n, true);
        w.setInt32(hdr + 4, n, true);
        w.setInt32(hdr + 8, buf, true);
        if (n > 0) new Uint8Array(mem.buffer, buf, n).set(v);
        return hdr;
      }
      case "list": {
        const n = v.length;
        const hdr = alloc(16);
        const buf = n > 0 ? alloc(8 * n) : 0;
        const w = dv();
        w.setInt32(hdr, n, true);
        w.setInt32(hdr + 4, n, true);
        w.setInt32(hdr + 8, buf, true);
        for (let i = 0; i < n; i++) q.push([d.e, v[i], buf + 8 * i]);
        return hdr;
      }
      case "tuple":
      case "struct": {
        const src = d.k === "struct" ? v.fields : v;
        const p = alloc(8 + 8 * d.e.length);
        dv().setInt32(p, 0, true);
        for (let i = 0; i < d.e.length; i++) q.push([d.e[i], src[i], p + 8 + 8 * i]);
        return p;
      }
      default: {
        const arm = d.v[v.tag];
        const p = alloc(8 + 8 * arm.e.length);
        dv().setInt32(p, v.tag, true);
        for (let i = 0; i < arm.e.length; i++) q.push([arm.e[i], v.fields[i], p + 8 + 8 * i]);
        return p;
      }
    }
  };
  return { store, block };
}

// 引数 1 つを Wasm の引数の値へ書く（スカラーはそのまま、所有ブロックは線形メモリへ作る）。
function ldPut(x, mem, tys, di, v, out, allocation) {
  const d = tys[di];
  const w = ldNew(x, mem, allocation);
  switch (d.k) {
    case "int": case "float": out.push(v); return;
    case "bool": out.push(v ? 1 : 0); return;
    case "perr": out.push(0); return;
    case "unit": return;
  }
  const q = [];
  out.push(w.block(tys, di, v, q));
  while (q.length > 0) {
    const t = q.pop();
    w.store(tys, t[0], t[1], t[2], q);
  }
}

// Wasm の戻り値 `raw`（スカラーはそのまま、所有ブロックは番地）を、JS 出力と同じ値の表現へ読む。
function ldGet(mem, tys, di, raw) {
  const d = tys[di];
  switch (d.k) {
    case "int": case "float": return raw;
    case "bool": return raw !== 0;
    case "unit": case "perr": return null;
  }
  const dv = () => new DataView(mem.buffer);
  const dec = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true });
  const root = [undefined];
  const q = [[di, raw, root, 0]];
  const slot = (ei, addr, cont, key) => {
    const e = tys[ei];
    switch (e.k) {
      case "int": cont[key] = dv().getBigInt64(addr, true); break;
      case "float": cont[key] = dv().getFloat64(addr, true); break;
      case "bool": cont[key] = dv().getInt32(addr, true) !== 0; break;
      case "unit": case "perr": cont[key] = null; break;
      default: q.push([ei, dv().getInt32(addr, true), cont, key]);
    }
  };
  while (q.length > 0) {
    const [ti, p, cont, key] = q.pop();
    const t = tys[ti];
    const v = dv();
    switch (t.k) {
      case "str": cont[key] = dec.decode(new Uint8Array(mem.buffer, p + 8, v.getUint32(p, true))); break;
      case "bytes": {
        const n = v.getUint32(p, true);
        const buf = v.getInt32(p + 8, true);
        cont[key] = n > 0 ? new Uint8Array(mem.buffer, buf, n).slice() : new Uint8Array(0);
        break;
      }
      case "list": {
        const n = v.getUint32(p, true);
        const buf = v.getInt32(p + 8, true);
        const arr = new Array(n);
        cont[key] = arr;
        for (let i = n - 1; i >= 0; i--) slot(t.e, buf + 8 * i, arr, i);
        break;
      }
      case "tuple":
      case "struct": {
        const arr = new Array(t.e.length);
        cont[key] = t.k === "struct" ? { fields: arr } : arr;
        for (let i = t.e.length - 1; i >= 0; i--) slot(t.e[i], p + 8 + 8 * i, arr, i);
        break;
      }
      default: {
        const a = v.getInt32(p, true);
        const arm = t.v[a];
        const arr = new Array(arm.e.length);
        cont[key] = { tag: a, fields: arr };
        for (let i = arm.e.length - 1; i >= 0; i--) slot(arm.e[i], p + 8 + 8 * i, arr, i);
      }
    }
  }
  return root[0];
}

// 停止中なら言語上の停止の失敗の応答、そうでなければ null。
function ldStopFailure(module, x) {
  const s = x.stop.value;
  if (s === 0) return null;
  const sites = ldCustom(module, "sigil.stops") || [];
  const site = sites.find((t) => t.id === s - 1);
  if (site === undefined) return { ok: false, failure: { kind: "internal", message: "未知の停止地点" } };
  return { ok: false, failure: { kind: "stop", stop: { kind: site.kind, func: site.func, line: site.line, during: site.during } } };
}

// 入口の引数の篩型の条件を、入口を実行する前に検査する（Issue #926。ADR 0039 決定 4。JS 出力の `checkEntryRefined` と同じ順序）。
// 篩型の値ごとに、基底型の値の新しい複製を線形メモリへ書き、`bd_check_N` を呼ぶ（検査の関数が値を消費する）。
// 戻りは null（合格）、または失敗の応答。条件式の中の停止は言語上の停止として返す。
function ldCheckEntry(module, x, mem, tys, chk, nargs, dropCheckResult) {
  const st = [];
  for (let i = chk.params.length - 1; i >= 0; i--) {
    if (chk.params[i] >= 0) st.push([chk.params[i], nargs[i], 0]);
  }
  while (st.length > 0) {
    const t = st.pop();
    const d = chk.tys[t[0]];
    const v = t[1];
    if (t[2] === 1) {
      const a = [];
      const allocation = wasmBoundaryAlloc(x.bd_free);
      try {
        ldPut(x, mem, tys, d.d, v, a, allocation);
        allocation.transfer();
      } finally {
        allocation.release();
      }
      const raw = x[d.f](...a);
      const sf = ldStopFailure(module, x);
      if (sf !== null) return sf;
      const arm = new DataView(mem.buffer).getInt32(raw, true);
      dropCheckResult(d.rt, raw);
      if (arm !== 0) return ldEntryFail("篩型 " + d.n + " の条件を満たしていない");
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
        for (let i = d.e.length - 1; i >= 0; i--) {
          if (d.e[i] >= 0) st.push([d.e[i], v[i], 0]);
        }
        break;
      case "struct":
        for (let i = d.e.length - 1; i >= 0; i--) {
          if (d.e[i] >= 0) st.push([d.e[i], v.fields[i], 0]);
        }
        break;
      case "enum": {
        const es = d.v[v.tag];
        for (let i = es.length - 1; i >= 0; i--) {
          if (es[i] >= 0) st.push([es[i], v.fields[i], 0]);
        }
        break;
      }
      default:
        break;
    }
  }
  return null;
}

function invokeWasm(module, args, host) {
  if (ldBusy) return ldHostFail("実行中の invoke への再入");
  const ent = ldCustom(module, "sigil.entry");
  if (ent === null) return { ok: false, failure: { kind: "internal", message: "sigil.entry がない" } };
  const tys = ent.tys;
  if (!Array.isArray(args) || args.length !== ent.params.length) return ldEntryFail("引数の個数が入口と違う");
  // 検査しながら正規化した複製を作る。以降は host の値を読まない。getter／Proxy の例外は JS 出力と同じく入口の失敗にする。
  const nargs = [];
  for (let i = 0; i < ent.params.length; i++) {
    try {
      nargs.push(ldNormalize(tys, ent.params[i], args[i]));
    } catch (e) {
      if (e instanceof LdEntryError) return ldEntryFail("引数 " + i + ": " + e.message);
      return ldEntryFail("引数または host の読み取りで例外");
    }
  }
  let traceDrop = null;
  if (TRACE_DROPS) {
    if (host !== null && typeof host === "object") traceDrop = host.traceDrop;
    if (typeof traceDrop !== "function") return ldHostFail("この生成物には host.traceDrop（関数）が必要");
  }
  // `console.log` を使う生成物は host.log（関数）を要る（JS 出力と同じく、欠落・非関数は実行前に入口の失敗にする）。
  let hostLog = null;
  const needsLog = WebAssembly.Module.imports(module).some((i) => i.module === "sigil_host" && i.name === "log");
  if (needsLog) {
    try {
      if (host !== null && typeof host === "object") hostLog = host.log;
    } catch (_) {
      return ldEntryFail("host.log の読み取りで例外");
    }
    if (typeof hostLog !== "function") return ldEntryFail("この生成物には host.log（関数）が必要");
  }
  ldBusy = true;
  let hostErr = null;
  // `host.log` の失敗は、その場で実行を止めて cleanup へ進み（Wasm 側が戻り値 1 で止める）、言語上の停止より優先して host の失敗にする
  // （JS 出力の `hostLog` と同じ）。`host.traceDrop` の失敗は以後の記録だけ止め、cleanup の破棄は続ける（言語上の停止を保つ）。
  let logFailed = false;
  let traceDead = false;
  let traceMuted = false;
  try {
    const mm = ldCustom(module, "sigil.memory");
    const mem = new WebAssembly.Memory({ initial: mm.initial, maximum: mm.maximum });
    const bytes = [];
    const imports = { sigil_host: { memory: mem } };
    if (TRACE_DROPS) {
      imports.sigil_debug = {
        trace_byte: (b) => { if (!traceMuted) bytes.push(b); },
        trace_end: () => {
          if (traceMuted) return;
          const s = new TextDecoder("utf-8", { ignoreBOM: true }).decode(new Uint8Array(bytes));
          bytes.length = 0;
          if (traceDead) return;
          try {
            const r = traceDrop.call(host, s);
            if (r !== undefined && r !== null && typeof r.then === "function") {
              try { r.then(undefined, () => {}); } catch (_) {}
              traceDead = true;
              if (hostErr === null) hostErr = "host.traceDrop が Promise を返した";
            }
          } catch (e) {
            traceDead = true;
            let m;
            try { m = String(e); } catch (_) { m = "（文字列にできない例外値）"; }
            if (hostErr === null) hostErr = "host.traceDrop が例外を投げた: " + m;
          }
        },
      };
    }
    if (needsLog) {
      // 戻り値: 0 = 成功、1 = host の失敗（Wasm 側が通常の実行を止めて cleanup へ進む）。
      imports.sigil_host.log = (p, n) => {
        if (hostErr !== null) {
          logFailed = true;
          return 1;
        }
        let text;
        try {
          text = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true }).decode(new Uint8Array(mem.buffer, p, n));
        } catch (_) {
          hostErr = "console.log の文字列が妥当な UTF-8 でない";
          logFailed = true;
          return 1;
        }
        try {
          const r = hostLog.call(host, text);
          if (r !== undefined && r !== null && typeof r.then === "function") {
            try { r.then(undefined, () => {}); } catch (_) {}
            hostErr = "host.log が Promise を返した";
          }
        } catch (e) {
          let m;
          try { m = String(e); } catch (_) { m = "（文字列にできない例外値）"; }
          hostErr = "host.log が例外を投げた: " + m;
        }
        if (hostErr !== null) {
          logFailed = true;
          return 1;
        }
        return 0;
      };
    }
    const x = new WebAssembly.Instance(module, imports).exports;
    const wargs = [];
    const allocation = wasmBoundaryAlloc(x.bd_free);
    try {
      for (let i = 0; i < ent.params.length; i++) ldPut(x, mem, tys, ent.params[i], nargs[i], wargs, allocation);
      if (ent.chk !== undefined) {
        const bad = ldCheckEntry(module, x, mem, tys, ent.chk, nargs, (tid, raw) => {
          // JS 出力は入口の検査結果を記録せず捨てる。Wasm では一時値を解放し、破棄の記録は揃える。
          traceMuted = true;
          try {
            x.bd_drop(tid, raw);
          } finally {
            traceMuted = false;
          }
        });
        if (bad !== null) return bad;
        if (hostErr !== null) return ldHostFail(hostErr);
      }
      allocation.transfer();
    } finally {
      allocation.release();
    }
    const raw = x.entry(...wargs);
    if (logFailed) return ldHostFail(hostErr);
    const sf = ldStopFailure(module, x);
    if (sf !== null) return sf;
    const value = ldGet(mem, tys, ent.ret, raw);
    // 戻り値を取り出した後、Sigil 内の所有値を規則どおり破棄する（ADR 0039 決定 4）。
    if (ent.ret_tid >= 0) x.bd_drop(ent.ret_tid, raw);
    if (hostErr !== null) return ldHostFail(hostErr);
    return { ok: true, value };
  } catch (e) {
    if (e instanceof WasmBoundaryExhausted) {
      return { ok: false, failure: { kind: "stop", stop: wasmBoundaryStop("<entry>") } };
    }
    return { ok: false, failure: { kind: "internal", message: String(e) } };
  } finally {
    ldBusy = false;
  }
}

function mountEntry() {
  return ldEntryFail("この生成物は UI の入口ではない（invoke を使う）");
}
