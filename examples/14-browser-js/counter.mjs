// sigil build --emit js が生成した ES module（ADR 0039）。手で編集しない。
"use strict";
const INT_MIN = -(2n ** 63n);
const INT_MAX = 2n ** 63n - 1n;
const LIMIT = 201326592;
const STOPS = [
  { kind: "RequiresViolated", func: "main", line: 9, during: null },
  { kind: "EnsuresViolated", func: "main", line: 10, during: null },
  { kind: "Overflow", func: "main", line: 16, during: null },
  { kind: "Overflow", func: "main", line: 17, during: null },
];
const NLOCALS = [11];
const PARAMS = [[1]];
const COST = [152];
const ENTRY_PARAMS = [0];
const ENTRY_RET = 0;
const TYS = [
  { k: "int" },
  { k: "float" },
  { k: "bool" },
  { k: "unit" },
  { k: "str" },
  { k: "perr" },
];
const DBG_ESC = [];
const NEEDS_LOG = true;
const TRACE_DROPS = false;
const REAL_DROPS = false;
const NFN = 1;
const HOF_MAP_IDX = -1;
const DROP_TYS = [
  { k: "leaf" },
  { k: "fn" },
];
const ENV_DROP = [-1];
const ENTRY_CHECK_TYS = [
];
const ENTRY_PARAM_CHECKS = [-1];
const ENTRY_RET_DROP = 0;
const FN_DROP = 1;
let S = null;

function f0(fr) {
  const l = fr.l;
  for (;;) {
    switch (fr.bb) {
      case 0: {
        l[2] = (l[1] >= (0n));
        if (!l[2]) { S.stop = 0; fr.bb = 2; continue; }
        fr.bb = 3; continue;
      }
      case 1: {
        l[10] = (l[0] >= (0n));
        if (!l[10]) { S.stop = 1; fr.bb = 11; continue; }
        fr.bb = 12; continue;
      }
      case 2: {
        return 2;
      }
      case 3: {
        l[3] = (0n);
        l[4] = (0n);
        fr.bb = 4; continue;
      }
      case 4: {
        l[5] = (l[4] <= l[1]);
        if (S.hostFail !== null) return 2;
        fr.bb = l[5] ? 5 : 6; continue;
      }
      case 5: {
        { const a = l[3], b = l[4];
        const r = a + b;
        if (r < INT_MIN || r > INT_MAX) { S.stop = 2; fr.bb = 2; continue; }
        l[6] = r; fr.bb = 7; continue;
        }
      }
      case 6: {
        l[8] = l[3];
        if (!hostLog(String(l[8]))) { fr.bb = 2; continue; }
        l[9] = null; fr.bb = 9; continue;
      }
      case 7: {
        l[3] = l[6];
        { const a = l[4], b = (1n);
        const r = a + b;
        if (r < INT_MIN || r > INT_MAX) { S.stop = 3; fr.bb = 2; continue; }
        l[7] = r; fr.bb = 8; continue;
        }
      }
      case 8: {
        l[4] = l[7];
        fr.bb = 4; continue;
      }
      case 9: {
        l[0] = l[3];
        fr.bb = 1; continue;
      }
      case 10: {
        fr.bb = 1; continue;
      }
      case 11: {
        fr.bb = 2; continue;
      }
      case 12: {
        return 0;
      }
      default: return 3;
    }
  }
}

const FUNCS = [f0];

const floatBitsView = new DataView(new ArrayBuffer(8));

// Float の binary64 と Int の符号付き i64 の間でビットを再解釈する。
// NaN の符号・ペイロードは JS エンジンに依存する（ADR 0039／0042）。
function floatToBits(x) {
  floatBitsView.setFloat64(0, x);
  return floatBitsView.getBigInt64(0);
}

function floatFromBits(x) {
  floatBitsView.setBigInt64(0, x);
  return floatBitsView.getFloat64(0);
}

function fmtFloat(x) {
  if (x !== x) return "NaN";
  if (x === Infinity) return "inf";
  if (x === -Infinity) return "-inf";
  if (x === 0) return Object.is(x, -0) ? "-0.0" : "0.0";
  const ax = Math.abs(x);
  const e = ax.toExponential();
  const m = e.indexOf("e");
  const exp10 = Number(e.slice(m + 1));
  let digits = e.slice(0, m).replace(".", "");
  // 最短桁の候補が 2 つ（D と D+1）ちょうど等距離のとき、JS は偶数側、Rust の整形は切り上げ側を選ぶ。
  const dv = new DataView(new ArrayBuffer(8));
  dv.setFloat64(0, ax);
  const hi = dv.getUint32(0);
  const lo = dv.getUint32(4);
  const be = (hi >>> 20) & 0x7ff;
  const frac = (BigInt(hi & 0xfffff) << 32n) | BigInt(lo);
  const man = be === 0 ? frac : frac | (1n << 52n);
  const bin = be === 0 ? -1074 : be - 1075;
  const q = exp10 - (digits.length - 1);
  const d = BigInt(digits);
  const scaleUp = (10n ** BigInt(Math.max(q, 0))) * (2n ** BigInt(Math.max(-bin, 0)));
  const rhs = man * (2n ** BigInt(Math.max(bin, 0))) * (10n ** BigInt(Math.max(-q, 0)));
  let point = exp10 + 1;
  if (2n * rhs === (2n * d + 1n) * scaleUp) {
    const up = (d + 1n).toString();
    if (up.length === digits.length) digits = up;
  }
  let t;
  if (point <= 0) t = "0." + "0".repeat(-point) + digits;
  else if (point >= digits.length) t = digits + "0".repeat(point - digits.length) + ".0";
  else t = digits.slice(0, point) + "." + digits.slice(point);
  return x < 0 ? "-" + t : t;
}

function cmpStr(a, b) {
  if (a === b) return 0;
  const n = Math.min(a.length, b.length);
  for (let i = 0; i < n; i++) {
    let x = a.charCodeAt(i);
    let y = b.charCodeAt(i);
    if (x !== y) {
      if (x >= 0xd800 && y >= 0xd800) {
        x = x >= 0xe000 ? x - 0x800 : x + 0x2000;
        y = y >= 0xe000 ? y - 0x800 : y + 0x2000;
      }
      return x < y ? -1 : 1;
    }
  }
  return a.length < b.length ? -1 : a.length > b.length ? 1 : 0;
}

function charCount(s) {
  let n = 0;
  for (let i = 0; i < s.length; i++) {
    const c = s.charCodeAt(i);
    if (c >= 0xd800 && c <= 0xdbff) i++;
    n++;
  }
  return BigInt(n);
}

function isSpace(c) {
  return (c >= 0x09 && c <= 0x0d) || c === 0x20 || c === 0x85 || c === 0xa0 || c === 0x1680 ||
    (c >= 0x2000 && c <= 0x200a) || c === 0x2028 || c === 0x2029 || c === 0x202f || c === 0x205f || c === 0x3000;
}

function trimStr(s) {
  let i = 0;
  let j = s.length;
  while (i < j && isSpace(s.charCodeAt(i))) i++;
  while (j > i && isSpace(s.charCodeAt(j - 1))) j--;
  return s.slice(i, j);
}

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

function hostLog(text) {
  if (S.hostFail !== null) return false;
  try {
    const r = S.log.call(S.host, text);
    if (r !== undefined && r !== null && typeof r.then === "function") {
      try { r.then(undefined, () => {}); } catch (_) {}
      if (S.hostFail === null) S.hostFail = "host.log が Promise を返した";
    }
  } catch (e) {
    let m;
    try { m = String(e); } catch (_) { m = "（文字列にできない例外値）"; }
    if (S.hostFail === null) S.hostFail = "host.log が例外を投げた: " + m;
  }
  return S.hostFail === null;
}

// 破棄の記録をホストへ渡す（--trace-drops の生成物だけ）。失敗は log と同じくホスト境界の失敗とし、
// 以後の記録は渡さない（cleanup の破棄自体は続ける）。言語上の停止が先に立っている場合はそちらを保つ。
function hostTrace(text) {
  if (S.traceDead) return;
  try {
    const r = S.traceDrop.call(S.host, text);
    if (r !== undefined && r !== null && typeof r.then === "function") {
      try { r.then(undefined, () => {}); } catch (_) {}
      S.traceDead = true;
      if (S.hostFail === null && S.stop < 0) S.hostFail = "host.traceDrop が Promise を返した";
    }
  } catch (e) {
    S.traceDead = true;
    let m;
    try { m = String(e); } catch (_) { m = "（文字列にできない例外値）"; }
    if (S.hostFail === null && S.stop < 0) S.hostFail = "host.traceDrop が例外を投げた: " + m;
  }
}

const SIL = Symbol("sil");
const RC = Symbol("rc");

function mkEnv(e) {
  e[RC] = 1;
  return e;
}

function copyFn(v) {
  if (v.e === null) return v;
  v.e[RC] = (v.e[RC] || 1) + 1;
  return { f: v.f, e: v.e };
}

function silFn(v) {
  if (v.e === null) return v;
  const c = { f: v.f, e: v.e };
  c[SIL] = 1;
  return c;
}

// 値の破棄を評価器の `trace_drops` と同じ順で記録する（構造体だけが記録の対象で、
// 移動済みの欄を持つ構造体は自分を記録せず、欄・要素を宣言順にたどる。影写しは記録しない）。
function cellSet(s, v, dd) {
  const old = s.x.x;
  s.x.x = v;
  dropVal(dd, old);
  return null;
}

function dropVal(ty0, v0) {
  if (!REAL_DROPS || ty0 === 0) return;
  const st = [[ty0, v0]];
  while (st.length > 0) {
    const t = st.pop();
    const v = t[1];
    if (v === undefined || v === null) continue;
    if (typeof v === "object" && v[SIL] === 1) continue;
    const d = DROP_TYS[t[0]];
    switch (d.k) {
      case "struct": {
        let moved = false;
        for (let i = 0; i < d.e.length; i++) if (v[i] === undefined) moved = true;
        if (TRACE_DROPS && !moved) hostTrace(show(d.s, v, true));
        for (let i = d.e.length - 1; i >= 0; i--) st.push([d.e[i], v[i]]);
        break;
      }
      case "tuple":
        for (let i = d.e.length - 1; i >= 0; i--) st.push([d.e[i], v[i]]);
        break;
      case "list":
        for (let i = v.length - 1; i >= 0; i--) st.push([d.e, v[i]]);
        break;
      case "enum": {
        const es = d.v[v.a];
        for (let i = es.length - 1; i >= 0; i--) st.push([es[i], v.f[i]]);
        break;
      }
      case "shared":
        if (--v.rc === 0) st.push([d.e, v.x]);
        break;
      case "cell":
        st.push([d.e, v.x]);
        break;
      case "mount":
        mountCleanup(v);
        break;
      case "fn":
        if (v.e !== null) {
          const rc = (v.e[RC] || 1) - 1;
          v.e[RC] = rc;
          if (rc === 0 && ENV_DROP[v.f] >= 0) st.push([ENV_DROP[v.f], v.e]);
        }
        break;
      default:
        break;
    }
  }
}

function entryFail(message) {
  return { ok: false, failure: { kind: "entry", message } };
}

function finishFail() {
  // 最初の言語上の停止を、cleanup 中のホスト側の例外で上書きしない。
  if (S.hostFail !== null && S.stop < 0) return { ok: false, failure: { kind: "host", message: S.hostFail } };
  const s = STOPS[S.stop];
  return { ok: false, failure: { kind: "stop", stop: { kind: s.kind, func: s.func, line: s.line, during: s.during } } };
}

class InternalError extends Error {}

function run(g0, args) {
  const frames = [];
  const push = (g, a) => {
    const l = new Array(NLOCALS[g]).fill(null);
    for (let i = 0; i < a.length; i++) l[PARAMS[g][i]] = a[i];
    frames.push({ g, bb: 0, l, cs: null, dest: 0, next: 0, cleanup: 0 });
    S.used += COST[g];
  };
  push(g0, args);
  for (;;) {
    const fr = frames[frames.length - 1];
    const r = FUNCS[fr.g](fr);
    if (r === 1) {
      const [g, a, dest, next, cleanup, stop, dd] = fr.cs;
      if (S.hostFail !== null && S.stop < 0) {
        fr.bb = cleanup;
        continue;
      }
      if (S.used + COST[g] > LIMIT) {
        S.stop = stop;
        fr.bb = cleanup;
        continue;
      }
      fr.dest = dest; fr.next = next; fr.cleanup = cleanup; fr.dd = dd;
      push(g, a);
    } else if (r === 0 || r === 2) {
      const v = fr.l[0];
      // 高階操作の枠が持つ関数値（と、停止時の map の途中結果）は、枠を畳むときに破棄する。
      if (fr.g >= NFN) {
        if (r === 2 && fr.g === HOF_MAP_IDX) dropVal(fr.l[8], fr.l[4]);
        dropVal(FN_DROP, fr.l[2]);
      }
      frames.pop();
      S.used -= COST[fr.g];
      if (frames.length === 0) return r === 0 ? { ok: true, value: v } : { ok: false };
      const c = frames[frames.length - 1];
      if (r === 0 && S.hostFail === null) {
        dropVal(c.dd, c.l[c.dest]);
        c.l[c.dest] = v;
        c.bb = c.next;
      } else {
        c.bb = c.cleanup;
      }
    } else {
      throw new InternalError("到達しないはずの基本ブロックに来た");
    }
  }
}

function exec(args) {
  const r = run(0, args);
  return r.ok ? r : finishFail();
}

// 回転: 有効幅は w が 32 のとき 32、それ以外は 64。量は n の下位ビット（負も 2 の補数）。32 ビット幅の結果は非負。
function rot(x, n, w, left) {
  const bits = w === 32n ? 32n : 64n;
  const mask = (1n << bits) - 1n;
  const u = BigInt.asUintN(Number(bits), x);
  let k = BigInt.asUintN(Number(bits), n) & (bits - 1n);
  if (!left) k = (bits - k) & (bits - 1n);
  const r = ((u << k) | (u >> (bits - k))) & mask;
  return bits === 32n ? r : BigInt.asIntN(64, r);
}

// 算術右シフト。量は下位 6 ビット（0..=63 の外は評価器が止まるため、ネイティブ（Cranelift の sshr）と同じく丸める）。
function ashr(x, n) {
  return x >> BigInt.asUintN(6, n);
}

class EntryError extends Error {}

function mv(c, k) {
  const v = c[k];
  c[k] = undefined;
  return v;
}

function toInt(x) {
  if (Number.isFinite(x)) {
    const t = Math.trunc(x);
    if (t >= -9223372036854775808 && t < 9223372036854775808) return { a: 0, f: [BigInt(t)] };
  }
  return { a: 1, f: [] };
}

function parseInt64(s) {
  if (/^-?[0-9]+$/.test(s)) {
    const n = BigInt(s);
    if (n >= INT_MIN && n <= INT_MAX) return { a: 0, f: [n] };
  }
  return { a: 1, f: [null] };
}

function unwrapOr(v, d, dd) {
  if (v.a === 0) { dropVal(dd, d); return v.f[0]; }
  return d;
}

function okOr(v, e, dd) {
  if (v.a === 0) { dropVal(dd, e); return { a: 0, f: [v.f[0]] }; }
  return { a: 1, f: [e] };
}

function resOk(v, dd) {
  if (v.a === 0) return { a: 0, f: [v.f[0]] };
  dropVal(dd, v.f[0]);
  return { a: 1, f: [] };
}

function dbgEsc(cp) {
  let lo = 0;
  let hi = DBG_ESC.length / 2 - 1;
  while (lo <= hi) {
    const mid = (lo + hi) >> 1;
    if (cp < DBG_ESC[2 * mid]) hi = mid - 1;
    else if (cp > DBG_ESC[2 * mid + 1]) lo = mid + 1;
    else return true;
  }
  return false;
}

// Rust の `{:?}`（String）と同じ引用符つきの表示。
function debugStr(s) {
  let o = "\"";
  for (const ch of s) {
    const cp = ch.codePointAt(0);
    if (ch === "\"") o += "\\\"";
    else if (ch === "\\") o += "\\\\";
    else if (ch === "\n") o += "\\n";
    else if (ch === "\r") o += "\\r";
    else if (ch === "\t") o += "\\t";
    else if (cp === 0) o += "\\0";
    else if (dbgEsc(cp)) o += "\\u{" + cp.toString(16) + "}";
    else o += ch;
  }
  return o + "\"";
}

// 型記述子に従う値の変換（明示的な作業スタック。深い入れ子でも JS の呼び出しスタックを使わない）。
// mode 0: ホストの値 -> 内部（検査して複製）、1: 内部 -> ホストの値（複製）、2: 内部 -> 内部（深い複製。`.clone()`）、
// 3: 内部 -> 内部の影写し（評価器の `shadow`・ネイティブの `copy_val` と同じく `Bytes` は共有し、それ以外は複製する。
// `List.map` の要素と `Copy` の集成値の読み）。
function conv(ty0, v0, mode) {
  const out = [undefined];
  const stack = [[ty0, v0, out, 0]];
  const path = mode === 0 ? new Set() : null;
  const bad = (m) => { throw new EntryError(m); };
  while (stack.length > 0) {
    const t = stack.pop();
    if (t.length === 1) { path.delete(t[0]); continue; }
    const v = t[1];
    const c = t[2];
    const k = t[3];
    const d = TYS[t[0]];
    switch (d.k) {
      case "int":
        if (mode === 0 && (typeof v !== "bigint" || v < INT_MIN || v > INT_MAX)) bad("i64 の範囲の bigint でなければならない");
        c[k] = v;
        break;
      case "float":
        if (mode === 0 && typeof v !== "number") bad("number（Float）でなければならない");
        c[k] = v;
        break;
      case "bool":
        if (mode === 0 && typeof v !== "boolean") bad("boolean でなければならない");
        c[k] = v;
        break;
      case "unit":
        if (mode === 0 && v !== null) bad("null（Unit）でなければならない");
        c[k] = v;
        break;
      case "perr":
        if (mode === 0 && v !== null) bad("null（ParseError）でなければならない");
        c[k] = v;
        break;
      case "str":
        if (mode === 0) {
          if (typeof v !== "string") bad("string でなければならない");
          if (!wellFormed(v)) bad("孤立サロゲートを含まない UTF-16 でなければならない");
        }
        c[k] = v;
        break;
      case "fn":
        if (mode < 2) bad("関数値は境界を渡れない");
        c[k] = mode === 3 ? silFn(v) : copyFn(v);
        break;
      case "tuple":
      case "struct": {
        const n = d.e.length;
        let src = v;
        if (mode === 0) {
          // host の値の各プロパティ（`fields`・`length`）は 1 回だけ読む（getter／Proxy で読みのたびに値が変わっても、検査した値だけを使う。Issue #937）。
          if (d.k === "tuple") {
            if (!Array.isArray(v) || v.length !== n) bad("組は要素数 " + n + " の array でなければならない");
          } else {
            const fl = v === null || typeof v !== "object" ? undefined : v.fields;
            if (!Array.isArray(fl) || fl.length !== n) bad("構造体 " + d.n + " は fields が " + n + " 個の { fields } でなければならない");
            src = fl;
          }
          if (path.has(v)) bad("循環した値は渡せない");
          path.add(v);
          stack.push([v]);
        }
        const dst = new Array(n);
        if (mode === 3) dst[SIL] = 1;
        c[k] = mode === 1 && d.k === "struct" ? { fields: dst } : dst;
        for (let i = n - 1; i >= 0; i--) stack.push([d.e[i], src[i], dst, i]);
        break;
      }
      case "list": {
        if (mode === 0) {
          if (!Array.isArray(v)) bad("List は array でなければならない");
          if (path.has(v)) bad("循環した値は渡せない");
          path.add(v);
          stack.push([v]);
        }
        const len = v.length;
        const dst = new Array(len);
        if (mode === 3) dst[SIL] = 1;
        c[k] = dst;
        for (let i = len - 1; i >= 0; i--) stack.push([d.e, v[i], dst, i]);
        break;
      }
      case "shared":
      case "cell":
        if (mode < 2) bad("共有・可変の入れ物は境界を渡れない");
        // `Shared` の複製は同じ実体を指し参照数を足す。`Cell` の複製は中身も複製した独立の入れ物。
        if (d.k === "shared") {
          if (mode === 2) v.rc++;
          c[k] = v;
        } else if (mode === 2 || mode === 3) {
          const cp = { x: undefined };
          if (mode === 3) cp[SIL] = 1;
          c[k] = cp;
          stack.push([d.e, v.x, cp, "x"]);
        } else {
          c[k] = v;
        }
        break;
      case "bytes": {
        if (mode === 0) {
          if (!(v instanceof Uint8Array)) bad("Bytes は Uint8Array でなければならない");
          if (typeof SharedArrayBuffer !== "undefined" && v.buffer instanceof SharedArrayBuffer) bad("共有 ArrayBuffer は渡せない");
          const cp = new Uint8Array(v);
          c[k] = { d: cp, n: cp.length };
        } else if (mode === 1) {
          c[k] = v.d.slice(0, v.n);
        } else if (mode === 3) {
          c[k] = v;
        } else {
          const cp = v.d.slice(0, v.n);
          c[k] = { d: cp, n: cp.length };
        }
        break;
      }
      case "enum": {
        let arm;
        let fs;
        if (mode === 0) {
          // `tag`・`fields`・`length` は 1 回だけ読む（Issue #937）。
          const tg = v === null || typeof v !== "object" ? undefined : v.tag;
          if (typeof tg !== "number" || !Number.isInteger(tg) || tg < 0 || tg >= d.v.length) bad("列挙型 " + d.n + " は腕番号 tag を持つ { tag, fields } でなければならない");
          arm = tg;
          fs = v.fields;
          if (!Array.isArray(fs) || fs.length !== d.v[arm].e.length) bad("列挙型 " + d.n + " の腕 " + d.v[arm].n + " は fields が " + d.v[arm].e.length + " 個でなければならない");
          if (path.has(v)) bad("循環した値は渡せない");
          path.add(v);
          stack.push([v]);
        } else {
          arm = v.a;
          fs = v.f;
        }
        const es = d.v[arm].e;
        const dst = new Array(es.length);
        if (mode === 3) dst[SIL] = 1;
        c[k] = mode === 1 ? { tag: arm, fields: dst } : { a: arm, f: dst };
        if (mode === 3 && mode !== 1) c[k][SIL] = 1;
        for (let i = es.length - 1; i >= 0; i--) stack.push([es[i], fs[i], dst, i]);
        break;
      }
      default:
        throw new Error("型記述子が不正");
    }
  }
  return out[0];
}

// Displayable の表示（Rust 側の評価器と同じ形。`quote` は文字列に引用符をつける）。
// `Shared`／`Cell` の入れ子は SHOW_BOX_MAX 段までで、上限の段は中身を `…` に省く（循環の表示を有限にする。評価器・Wasm と同じ値）。
const SHOW_BOX_MAX = 16;
function show(ty0, v0, quote0) {
  const out = [];
  const st = [[ty0, v0, quote0, 0]];
  while (st.length > 0) {
    const t = st.pop();
    if (typeof t === "string") { out.push(t); continue; }
    const v = t[1];
    const d = TYS[t[0]];
    let pieces = null;
    switch (d.k) {
      case "int": out.push(String(v)); break;
      case "float": out.push(fmtFloat(v)); break;
      case "bool": out.push(v ? "true" : "false"); break;
      case "unit": out.push("()"); break;
      case "perr": out.push("ParseError"); break;
      case "str": out.push(t[2] ? debugStr(v) : v); break;
      case "bytes": out.push("Bytes([" + Array.from(v.d.subarray(0, v.n)).join(", ") + "])"); break;
      case "fn": out.push("<関数>"); break;
      case "cell": pieces = t[3] >= SHOW_BOX_MAX ? ["Cell(…)"] : ["Cell(", [d.e, v.x, true, t[3] + 1], ")"]; break;
      case "shared": pieces = t[3] >= SHOW_BOX_MAX ? ["Shared(…)"] : ["Shared(", [d.e, v.x, true, t[3] + 1], ")"]; break;
      case "mref": pieces = [[d.e, v.c[v.k], t[2], t[3]]]; break;
      case "list": {
        pieces = ["["];
        for (let i = 0; i < v.length; i++) {
          if (i > 0) pieces.push(", ");
          pieces.push([d.e, v[i], true, t[3]]);
        }
        pieces.push("]");
        break;
      }
      case "tuple": {
        pieces = ["("];
        for (let i = 0; i < d.e.length; i++) {
          if (i > 0) pieces.push(", ");
          pieces.push([d.e[i], v[i], true, t[3]]);
        }
        pieces.push(")");
        break;
      }
      case "struct": {
        pieces = [d.n + " { "];
        for (let i = 0; i < d.e.length; i++) {
          if (i > 0) pieces.push(", ");
          pieces.push(d.fn[i] + ": ");
          pieces.push([d.e[i], v[i], true, t[3]]);
        }
        pieces.push(" }");
        break;
      }
      default: {
        const vd = d.v[v.a];
        pieces = [d.opt ? vd.n : d.n + "." + vd.n];
        if (vd.e.length > 0) {
          pieces.push("(");
          for (let i = 0; i < vd.e.length; i++) {
            if (i > 0) pieces.push(", ");
            pieces.push([vd.e[i], v.f[i], true, t[3]]);
          }
          pieces.push(")");
        }
      }
    }
    if (pieces !== null) for (let i = pieces.length - 1; i >= 0; i--) st.push(pieces[i]);
  }
  return out.join("");
}

function listGet(a, i) {
  if (i >= 0n && i < BigInt(a.length)) return { a: 0, f: [a[Number(i)]] };
  return { a: 1, f: [] };
}

function listGetMut(a, i) {
  if (i >= 0n && i < BigInt(a.length)) return { a: 0, f: [{ c: a, k: Number(i) }] };
  return { a: 1, f: [] };
}

function listPush(a, x) {
  a.push(x);
  return null;
}

function sumInt(a) {
  if (a.length === 0) return 0n;
  let acc = a[0];
  for (let i = 1; i < a.length; i++) {
    acc += a[i];
    if (acc < INT_MIN || acc > INT_MAX) return null;
  }
  return acc;
}

function sumFloat(a) {
  if (a.length === 0) return 0;
  let acc = a[0];
  for (let i = 1; i < a.length; i++) acc += a[i];
  return acc;
}

// 値の等しさ（評価器の val_eq と同じ。明示的な作業スタックで深い入れ子でも JS の呼び出しスタックを使わない）。
function eqv(ty0, a0, b0) {
  const stack = [[ty0, a0, b0]];
  while (stack.length > 0) {
    const [ty, a, b] = stack.pop();
    const d = TYS[ty];
    switch (d.k) {
      case "int":
      case "float":
      case "bool":
      case "str":
      case "unit":
      case "perr":
        if (a !== b) return false;
        break;
      case "bytes": {
        if (a.n !== b.n) return false;
        for (let i = 0; i < a.n; i++) if (a.d[i] !== b.d[i]) return false;
        break;
      }
      case "tuple":
      case "struct":
        for (let i = d.e.length - 1; i >= 0; i--) stack.push([d.e[i], a[i], b[i]]);
        break;
      case "list": {
        if (a.length !== b.length) return false;
        for (let i = a.length - 1; i >= 0; i--) stack.push([d.e, a[i], b[i]]);
        break;
      }
      case "enum": {
        if (a.a !== b.a) return false;
        const es = d.v[a.a].e;
        for (let i = es.length - 1; i >= 0; i--) stack.push([es[i], a.f[i], b.f[i]]);
        break;
      }
      case "mref":
        stack.push([d.e, a.c[a.k], b.c[b.k]]);
        break;
      default:
        // 未知の型記述子を「等しくない」として黙って通さない（生成器の不具合）。
        throw new InternalError("eqv: 未知の型記述子 " + String(d.k));
    }
  }
  return true;
}

// 値の順序（評価器の cmp_val と同じ。比べられないものは null）。
function cmpv(ty, a, b) {
  const d = TYS[ty];
  switch (d.k) {
    case "int": return a < b ? -1 : a > b ? 1 : 0;
    case "float": return a < b ? -1 : a > b ? 1 : a === b ? 0 : null;
    case "bool": return a === b ? 0 : a ? 1 : -1;
    case "str": return cmpStr(a, b);
    case "bytes": {
      const n = Math.min(a.n, b.n);
      for (let i = 0; i < n; i++) if (a.d[i] !== b.d[i]) return a.d[i] < b.d[i] ? -1 : 1;
      return a.n < b.n ? -1 : a.n > b.n ? 1 : 0;
    }
    case "mref": return cmpv(d.e, a.c[a.k], b.c[b.k]);
    case "tuple": {
      for (let i = 0; i < d.e.length; i++) {
        const o = cmpv(d.e[i], a[i], b[i]);
        if (o !== 0) return o;
      }
      return 0;
    }
    case "list": {
      const n = Math.min(a.length, b.length);
      for (let i = 0; i < n; i++) {
        const o = cmpv(d.e, a[i], b[i]);
        if (o !== 0) return o;
      }
      return a.length < b.length ? -1 : a.length > b.length ? 1 : 0;
    }
    default: return null;
  }
}

function listBest(a, ty, isMax) {
  let best = 0;
  for (let i = 1; i < a.length; i++) {
    const o = cmpv(ty, a[i], a[best]);
    if (isMax ? o === 1 : o === -1) best = i;
  }
  return a[best];
}

function bNew() {
  return { d: new Uint8Array(16), n: 0 };
}

function bGrow(b, extra) {
  const need = b.n + extra;
  if (need > b.d.length) {
    let cap = b.d.length * 2;
    if (cap < need) cap = need;
    const nd = new Uint8Array(cap);
    nd.set(b.d.subarray(0, b.n));
    b.d = nd;
  }
}

function bErr(m) {
  return { a: 1, f: [m] };
}

function bFromList(a) {
  const d = new Uint8Array(a.length);
  for (let i = 0; i < a.length; i++) {
    if (a[i] < 0n || a[i] > 255n) return bErr("0..=255 の範囲外");
    d[i] = Number(a[i]);
  }
  return { a: 0, f: [{ d, n: d.length }] };
}

function bGet(b, i) {
  if (i >= 0n && i < BigInt(b.n)) return { a: 0, f: [BigInt(b.d[Number(i)])] };
  return { a: 1, f: [] };
}

function bSet(b, i, v) {
  if (i >= 0n && v >= 0n && v <= 255n) {
    if (i < BigInt(b.n)) {
      b.d[Number(i)] = Number(v);
      return { a: 0, f: [null] };
    }
    return bErr("インデックス範囲外");
  }
  return bErr("不正な引数");
}

function bPush(b, v) {
  bGrow(b, 1);
  b.d[b.n++] = Number(BigInt.asUintN(8, v));
  return null;
}

function bSlice(b, s, e) {
  if (s >= 0n && s <= e) {
    if (e <= BigInt(b.n)) {
      const d = b.d.slice(Number(s), Number(e));
      return { a: 0, f: [{ d, n: d.length }] };
    }
    return bErr("範囲外");
  }
  return bErr("範囲不正");
}

function bConcat(a, b) {
  const d = new Uint8Array(a.n + b.n);
  d.set(a.d.subarray(0, a.n));
  d.set(b.d.subarray(0, b.n), a.n);
  return { d, n: d.length };
}

// 定数時間の比較（`ct_eq`）: 長さが違えば false。同じ長さなら全バイトを見て（早期終了なし）差の OR を取る。
function ctEq(a, b) {
  if (a.n !== b.n) return false;
  let diff = 0;
  for (let i = 0; i < a.n; i++) diff |= a.d[i] ^ b.d[i];
  return diff === 0;
}

function bExtend(a, b) {
  bGrow(a, b.n);
  a.d.set(b.d.subarray(0, b.n), a.n);
  a.n += b.n;
  return null;
}

function bPushN(b, v, w, le) {
  bGrow(b, w);
  const x = BigInt.asUintN(8 * w, v);
  for (let i = 0; i < w; i++) {
    const byte = Number((x >> BigInt(8 * i)) & 0xffn);
    b.d[b.n + (le ? i : w - 1 - i)] = byte;
  }
  b.n += w;
  return null;
}

function bReadU32Be(b, off) {
  if (off >= 0n && off + 4n <= BigInt(b.n)) {
    const o = Number(off);
    const x = ((b.d[o] << 24) | (b.d[o + 1] << 16) | (b.d[o + 2] << 8) | b.d[o + 3]) >>> 0;
    return { a: 0, f: [BigInt(x)] };
  }
  return { a: 1, f: [] };
}

// Rust の `String::from_utf8` の失敗の文言（有効な範囲の終わりと、不正な列の長さ）。
function utf8Err(b, n) {
  let i = 0;
  while (i < n) {
    const first = b[i];
    if (first < 128) { i++; continue; }
    const bad = (len) => len === null
      ? "incomplete utf-8 byte sequence from index " + i
      : "invalid utf-8 sequence of " + len + " bytes from index " + i;
    const at = (k) => (i + k < n ? b[i + k] : -1);
    const cont = (c) => (c & 0xc0) === 0x80;
    if (first >= 0xc2 && first <= 0xdf) {
      const c1 = at(1);
      if (c1 === -1) return bad(null);
      if (!cont(c1)) return bad(1);
      i += 2;
    } else if (first >= 0xe0 && first <= 0xef) {
      const c1 = at(1);
      if (c1 === -1) return bad(null);
      const ok = (first === 0xe0 && c1 >= 0xa0 && c1 <= 0xbf) || (first >= 0xe1 && first <= 0xec && c1 >= 0x80 && c1 <= 0xbf) ||
        (first === 0xed && c1 >= 0x80 && c1 <= 0x9f) || (first >= 0xee && c1 >= 0x80 && c1 <= 0xbf);
      if (!ok) return bad(1);
      const c2 = at(2);
      if (c2 === -1) return bad(null);
      if (!cont(c2)) return bad(2);
      i += 3;
    } else if (first >= 0xf0 && first <= 0xf4) {
      const c1 = at(1);
      if (c1 === -1) return bad(null);
      const ok = (first === 0xf0 && c1 >= 0x90 && c1 <= 0xbf) || (first >= 0xf1 && first <= 0xf3 && c1 >= 0x80 && c1 <= 0xbf) ||
        (first === 0xf4 && c1 >= 0x80 && c1 <= 0x8f);
      if (!ok) return bad(1);
      const c2 = at(2);
      if (c2 === -1) return bad(null);
      if (!cont(c2)) return bad(2);
      const c3 = at(3);
      if (c3 === -1) return bad(null);
      if (!cont(c3)) return bad(3);
      i += 4;
    } else {
      return bad(1);
    }
  }
  return null;
}

function bToStr(b) {
  const e = utf8Err(b.d, b.n);
  if (e !== null) return bErr(e);
  return { a: 0, f: [new TextDecoder("utf-8", { fatal: true, ignoreBOM: true }).decode(b.d.subarray(0, b.n))] };
}

function strLines(s) {
  const p = s.split("\n");
  if (p.length > 0 && p[p.length - 1] === "") p.pop();
  return p.map((l) => (l.endsWith("\r") ? l.slice(0, -1) : l));
}

function strAsBytes(s) {
  const d = new TextEncoder().encode(s);
  return { d, n: d.length };
}

function prepare(args, host) {
  if (!Array.isArray(args) || args.length !== ENTRY_PARAMS.length) {
    return { fail: entryFail("引数の個数が入口と違う") };
  }
  const vals = [];
  for (let i = 0; i < ENTRY_PARAMS.length; i++) {
    try {
      vals.push(conv(ENTRY_PARAMS[i], args[i], 0));
    } catch (e) {
      if (e instanceof EntryError) return { fail: entryFail("引数 " + i + ": " + e.message) };
      throw e;
    }
  }
  let log = null;
  if (NEEDS_LOG) {
    if (host !== null && typeof host === "object") log = host.log;
    if (typeof log !== "function") return { fail: entryFail("この生成物には host.log（関数）が必要") };
  }
  let traceDrop = null;
  if (TRACE_DROPS) {
    if (host !== null && typeof host === "object") traceDrop = host.traceDrop;
    if (typeof traceDrop !== "function") {
      return { fail: { ok: false, failure: { kind: "host", message: "この生成物には host.traceDrop（関数）が必要" } } };
    }
  }
  return { vals, log, traceDrop };
}

// 入口の引数の篩型条件を、入口を実行する前に検査する（ADR 0039 決定 4）。
// 戻りは null（合格）、または失敗の応答。条件式の中の停止は言語上の停止として返す。
function checkEntryRefined(vals) {
  const st = [];
  for (let i = ENTRY_PARAM_CHECKS.length - 1; i >= 0; i--) {
    if (ENTRY_PARAM_CHECKS[i] >= 0) st.push([ENTRY_PARAM_CHECKS[i], vals[i], 0]);
  }
  while (st.length > 0) {
    const t = st.pop();
    const d = ENTRY_CHECK_TYS[t[0]];
    const v = t[1];
    if (t[2] === 1) {
      const r = run(d.f, [conv(d.d, v, 3)]);
      if (!r.ok) return finishFail();
      if (r.value.a !== 0) return entryFail("篩型 " + d.n + " の条件を満たしていない");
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
        for (let i = d.e.length - 1; i >= 0; i--) {
          if (d.e[i] >= 0) st.push([d.e[i], v[i], 0]);
        }
        break;
      case "enum": {
        const es = d.v[v.a];
        for (let i = es.length - 1; i >= 0; i--) {
          if (es[i] >= 0) st.push([es[i], v.f[i], 0]);
        }
        break;
      }
      default:
        break;
    }
  }
  return null;
}

export function invoke(args, host) {
  if (S !== null) {
    S.hostFail = "実行中の invoke への再入";
    return { ok: false, failure: { kind: "host", message: "実行中の invoke への再入" } };
  }
  let prep;
  try {
    prep = prepare(args, host);
  } catch (e) {
    return entryFail("引数または host の読み取りで例外");
  }
  if (prep.fail) return prep.fail;
  const vals = prep.vals;
  const log = prep.log;
  S = { host, log, traceDrop: prep.traceDrop, traceDead: false, hostFail: null, stop: -1, used: 0 };
  try {
    const bad = checkEntryRefined(vals);
    if (bad !== null) return bad;
    if (S.hostFail !== null) return finishFail();
    const r = exec(vals);
    if (r.ok) {
      const inner = r.value;
      r.value = conv(ENTRY_RET, inner, 1);
      // 戻り値を取り出した後、Sigil 内の所有値を規則どおり破棄する（ADR 0039 決定 4）。
      dropVal(ENTRY_RET_DROP, inner);
      if (S.hostFail !== null) return finishFail();
    }
    return r;
  } catch (e) {
    return { ok: false, failure: { kind: "internal", message: e instanceof InternalError ? e.message : String(e) } };
  } finally {
    S = null;
  }
}
