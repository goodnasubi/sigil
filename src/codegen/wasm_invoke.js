let busy = false;

function checkArg(t, v) {
  switch (t) {
    case "i":
      if (typeof v !== "bigint" || v < INT_MIN || v > INT_MAX) return "i64 の範囲の bigint でなければならない";
      return null;
    case "f":
      return typeof v === "number" ? null : "number（Float）でなければならない";
    case "b":
      return typeof v === "boolean" ? null : "boolean でなければならない";
    case "u":
      return v === null ? null : "null（Unit）でなければならない";
    case "s":
      if (typeof v !== "string") return "string でなければならない";
      return ldWellFormed(v) ? null : "孤立サロゲートを含まない UTF-16 でなければならない";
    case "y":
      if (!(v instanceof Uint8Array)) return "Bytes は Uint8Array でなければならない";
      if (typeof SharedArrayBuffer !== "undefined" && v.buffer instanceof SharedArrayBuffer) return "共有 ArrayBuffer は渡せない";
      return null;
    case "l":
      if (!Array.isArray(v)) return "List は array でなければならない";
      for (const e of v) {
        if (typeof e !== "bigint" || e < INT_MIN || e > INT_MAX) return "List<Int> の要素は i64 の範囲の bigint でなければならない";
      }
      return null;
    default:
      return "未知の型";
  }
}

function putArg(x, t, v, out) {
  switch (t) {
    case "i":
    case "f":
      out.push(v);
      break;
    case "b":
      out.push(v ? 1 : 0);
      break;
    case "u":
      break;
    case "s": {
      const u = new TextEncoder().encode(v);
      const p = x.win_str_new(u.length);
      for (let i = 0; i < u.length; i++) x.win_str_set(p, i, u[i]);
      out.push(p);
      break;
    }
    case "y": {
      const p = x.win_vec_new();
      for (let i = 0; i < v.length; i++) x.win_bytes_push(p, v[i]);
      out.push(p);
      break;
    }
    case "l": {
      const p = x.win_vec_new();
      for (const e of v) x.win_list_push_int(p, e);
      out.push(p);
      break;
    }
  }
}

function getRet(x, t, v) {
  switch (t) {
    case "i":
    case "f":
      return v;
    case "b":
      return v !== 0;
    case "u":
      return null;
    case "s": {
      const n = x.win_len(v);
      const u = new Uint8Array(n);
      for (let i = 0; i < n; i++) u[i] = x.win_str_get(v, i);
      x.win_free_str(v);
      return new TextDecoder().decode(u);
    }
    case "y": {
      const n = x.win_len(v);
      const u = new Uint8Array(n);
      for (let i = 0; i < n; i++) u[i] = x.win_bytes_get(v, i);
      x.win_free_vec(v);
      return u;
    }
    default: {
      const n = x.win_len(v);
      const r = [];
      for (let i = 0; i < n; i++) r.push(x.win_list_get_int(v, i));
      x.win_free_vec(v);
      return r;
    }
  }
}

function invokeWasm(module, args, host) {
  if (busy) return hostFail("実行中の invoke への再入");
  if (!Array.isArray(args) || args.length !== ENTRY_PARAMS.length) return ldEntryFail("引数の個数が入口と違う");
  for (let i = 0; i < ENTRY_PARAMS.length; i++) {
    const m = checkArg(ENTRY_PARAMS[i], args[i]);
    if (m !== null) return ldEntryFail("引数 " + i + ": " + m);
  }
  let traceDrop = null;
  if (TRACE_DROPS) {
    if (host !== null && typeof host === "object") traceDrop = host.traceDrop;
    if (typeof traceDrop !== "function") return hostFail("この生成物には host.traceDrop（関数）が必要");
  }
  busy = true;
  let hostErr = null;
  try {
    const bytes = [];
    const imports = TRACE_DROPS
      ? {
          sigil_debug: {
            trace_byte: (b) => { bytes.push(b); },
            trace_end: () => {
              const s = new TextDecoder().decode(new Uint8Array(bytes));
              bytes.length = 0;
              if (hostErr !== null) return;
              try {
                const r = traceDrop.call(host, s);
                if (r !== undefined && r !== null && typeof r.then === "function") {
                  try { r.then(undefined, () => {}); } catch (_) {}
                  hostErr = "host.traceDrop が Promise を返した";
                }
              } catch (e) {
                let m;
                try { m = String(e); } catch (_) { m = "（文字列にできない例外値）"; }
                hostErr = "host.traceDrop が例外を投げた: " + m;
              }
            },
          },
        }
      : {};
    const x = new WebAssembly.Instance(module, imports).exports;
    const wargs = [];
    for (let i = 0; i < ENTRY_PARAMS.length; i++) putArg(x, ENTRY_PARAMS[i], args[i], wargs);
    const v = x.entry(...wargs);
    const s = x.stop.value;
    if (s !== 0) {
      const raw = WebAssembly.Module.customSections(module, "sigil.stops")[0];
      const stops = raw ? JSON.parse(new TextDecoder().decode(raw)) : [];
      const site = stops.find((t) => t.id === s - 1);
      if (site === undefined) return { ok: false, failure: { kind: "internal", message: "未知の停止地点" } };
      return { ok: false, failure: { kind: "stop", stop: { kind: site.kind, func: site.func, line: site.line, during: site.during } } };
    }
    const value = getRet(x, ENTRY_RET, v);
    if (hostErr !== null) return hostFail(hostErr);
    return { ok: true, value };
  } catch (e) {
    return { ok: false, failure: { kind: "internal", message: String(e) } };
  } finally {
    busy = false;
  }
}

function mountEntry() {
  return ldEntryFail("この生成物は UI の入口ではない（invoke を使う）");
}
