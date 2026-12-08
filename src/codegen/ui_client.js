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

// 通信の発行（共有: JS 出力と Wasm の host が同じ実装）。検査の順序・要求の組み立て・応答の復号・中止の管理をここに置き、
// 値の表現に依存する部分（要求の直列化・破棄・完了の投入）は `io` で受ける。
//   io.dropReq()   : 要求の値を破棄する（一度だけ）
//   io.encode()    : 要求の JSON 値（`JsonFail` を投げうる）
//   io.respDi      : 応答の記述子の番号（`TYS` の添字）
//   io.finish(res) : 通信前の失敗の完了（マイクロタスクで投入）
//   io.done(res)   : 通信後の完了
function clientErr(code, status) {
  return { a: 1, f: [code === CLIENT_ERR.status ? { a: code, f: [BigInt(status)] } : { a: code, f: [] }] };
}

function clientIssue(m, path, post, tok, io) {
  const err = clientErr;
  const finish = io.finish;
  // 通信前の検査（この順）: トークン → 要求の直列化 → パス。
  if (tok !== null && !clientTokenOk(tok)) {
    io.dropReq();
    finish(err(CLIENT_ERR.token));
    return;
  }
  let body = null;
  try {
    body = io.encode();
  } catch (e) {
    if (!(e instanceof JsonFail)) throw e;
    io.dropReq();
    finish(err(CLIENT_ERR.decode));
    return;
  }
  io.dropReq();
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
    io.done(res);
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
        if (io.enter) io.enter();
        v = jsonDecode(io.respDi, JSON.parse(raw), 0);
      } catch (e) {
        return done(err(CLIENT_ERR.decode));
      }
      done({ a: 0, f: [v] });
    });
  }).catch(() => done(err(CLIENT_ERR.network)));
}

