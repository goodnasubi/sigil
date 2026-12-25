#!/usr/bin/env python3
"""標準ライブラリの API 索引の生成と鮮度の検査（U2-1 Issue #1260、U2-3 Issue #1266）。

使い方（リポジトリの根で）:
  python3 scripts/api-index.py gen   [--sigil P]   docs/api-index/std-index.json・std-index.md・gaps.md を再生成する
  python3 scripts/api-index.py check [--sigil P] [--dir D]   再生成した結果が置いてあるものと一致することを確かめる（古ければ失敗）
  python3 scripts/api-index.py find NAME [--dir D]  利用側が書く名前（`String.trim`・`console.log`・`fs.read` 等）を索引から引く

材料は 2 つで、どちらも手書きの写しを持たない。
  - 利用側が書く名前・利用側の型のシグネチャ・効果: 処理系の組み込み表（src/stdlib.rs）が正本。surface-names.tsv はそこから試験が出す生成物。
  - 埋め込み標準モジュールの実装（公開項目・行番号・内部表現のシグネチャ）: `sigil spec --std --json`。
`--dir` は索引の置き場所（既定 docs/api-index。試験が壊した写しで検査が落ちることを確かめるのに使う）。
`--sigil` の既定は環境変数 SIGIL、無ければ target/debug/sigil、target/release/sigil の順。標準ライブラリだけで動く。
形式と読み方は docs/api-index/README.md。
"""
import argparse
import json
import os
import re
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DEFAULT_DIR = os.path.join(ROOT, "docs", "api-index")


def paths(d):
    return {"json": os.path.join(d, "std-index.json"), "md": os.path.join(d, "std-index.md"),
            "surface": os.path.join(d, "surface-names.tsv"), "gaps": os.path.join(d, "gaps.md")}
# 組み込みの型 → それを実装する埋め込みモジュールの名前空間（`String.trim` は `std.core.string` の `trim` に当たる）。
TYPE_MODULE = {"String": ("string", "string_text"), "Int": ("int", "int_text"), "List": ("list", "string_text", "list_ops"), "Bytes": ("bytes",), "Path": ("path",), "Float": ("float", "float_ops"), "Map": ("map",), "Set": ("map",)}
INDEX_FORMAT = 1
# 埋め込み実装の内部表現。利用側の型ではない（索引に印を付ける）。
INTERNAL_TYPES = ("Addr",)


def find_sigil(arg):
    for cand in (arg, os.environ.get("SIGIL"), os.path.join(ROOT, "target", "debug", "sigil"),
                 os.path.join(ROOT, "target", "release", "sigil")):
        if cand and os.path.isfile(cand):
            return cand
    sys.exit("sigil の実行ファイルが見つからない（--sigil か環境変数 SIGIL で指定するか、cargo build する）")


def load_spec(sigil):
    out = subprocess.run([sigil, "spec", "--std", "--json"], cwd=ROOT, capture_output=True, check=False)
    if out.returncode != 0:
        sys.exit("sigil spec --std --json が失敗した: " + out.stderr.decode("utf-8", "replace"))
    return json.loads(out.stdout.decode("utf-8"))


def type_text(t):
    return t if isinstance(t, str) else json.dumps(t, ensure_ascii=False)


def sig_of(item):
    ps = []
    for p in item["params"]:
        prefix = {"own": "", "ref": "&", "mut": "&mut "}.get(p["mode"], p["mode"] + " ")
        ps.append("%s: %s%s" % (p["name"], prefix, type_text(p["type"])))
    gen = ""
    if item.get("generics"):
        gs = []
        for g in item["generics"]:
            gs.append(g["name"] + (": " + " + ".join(g["bounds"]) if g.get("bounds") else ""))
        gen = "<" + ", ".join(gs) + ">"
    ret = item.get("returns")
    return "%s%s(%s)%s" % (item["name"], gen, ", ".join(ps), (" -> " + type_text(ret)) if ret else "")


def uses_internal(item):
    texts = [type_text(p["type"]) for p in item["params"]] + [type_text(item.get("returns") or "")]
    return any(t.split("<")[0] == it or it in t.replace("<", " ").replace(">", " ").replace(",", " ").split()
               for t in texts for it in INTERNAL_TYPES)


def surface_entries(items, rows):
    """利用側が書く名前ごとの項目。シグネチャ・効果は組み込み表（正本）、`embedded` は対応する埋め込み実装（あれば）。"""
    out = []
    for r in rows:
        kind, name, sig, eff = r
        _c, hit = classify({"items": items}, r)
        e = {"name": name, "kind": kind}
        if kind == "type":
            m = re.match(r"^(.*)（型引数 (\d+) 個）$", sig)
            e["type_params"] = int(m.group(2)) if m else None
        else:
            e["signature"] = sig
            e["effects"] = eff
        e["embedded"] = [{"module": h["module"], "kind": h["kind"], "name": h["name"], "line": h["line"],
                          "internal_types": bool(h.get("internal_types"))} for h in hit]
        out.append(e)
    return out


def build(spec, rows):
    if spec.get("format") != 1:
        sys.exit("sigil spec --std --json の format が 1 でない: %r" % spec.get("format"))
    entries = []
    for m in spec["std"]:
        mod = m["module"]["name"]
        ns = mod.rsplit(".", 1)[-1]
        for it in m["items"]:
            if it.get("visibility") != "pub":
                continue
            kind = it["kind"]
            e = {"module": mod, "namespace": ns, "kind": kind, "name": it["name"], "line": it["span"]["line"]}
            if kind in ("fn", "method"):
                e["signature"] = sig_of(it)
                e["effects"] = list(it["effects"])
                e["intent"] = it.get("intent")
                e["internal_types"] = uses_internal(it)
            elif kind == "struct":
                e["opaque"] = bool(it.get("opaque"))
                e["fields"] = ["%s: %s" % (f["name"], type_text(f["type"])) for f in it.get("fields") or []]
            elif kind == "enum":
                e["variants"] = [v["name"] + ("(%s)" % ", ".join(type_text(f) if isinstance(f, str) else type_text(f.get("type", f)) for f in v["fields"]) if v["fields"] else "")
                                 for v in it["variants"]]
            entries.append(e)
    entries.sort(key=lambda e: (e["module"], e["kind"] not in ("struct", "enum"), e["name"], e["line"]))
    idx = {"format": INDEX_FORMAT, "source": "sigil spec --std --json", "count": len(entries), "items": entries}
    idx["surface_source"] = "src/stdlib.rs (docs/api-index/surface-names.tsv)"
    idx["surface_count"] = len(rows)
    idx["surface"] = surface_entries(entries, rows)
    return idx


def render_json(idx):
    return json.dumps(idx, ensure_ascii=False, indent=1) + "\n"


def cell(s):
    return str(s).replace("|", "\\|").replace("\n", " ")


def render_md(idx):
    lines = [
        "# 標準ライブラリ API 索引（生成物）",
        "",
        "**このファイルは `python3 scripts/api-index.py gen` が組み込み表（`src/stdlib.rs`）と `sigil spec --std --json` から生成する。手で直さない**"
        "（古くなると試験 `tests/api_index_1260.rs` が落ちる）。読み方・限界は [README.md](README.md)。",
        "",
        "`internal` が `Addr` の行は、埋め込み実装の内部表現（`Addr`）で書かれたシグネチャで、利用側の書き方ではない。",
        "",
        "公開の項目数: %d" % idx["count"],
        "",
    ]
    lines += [
        "## 利用側が書く名前（%d 件。シグネチャ・効果の正本は組み込み表 `src/stdlib.rs`）" % idx["surface_count"],
        "",
        "利用側が書く型・効果で引く表。`実装` は対応する埋め込み実装の有無（`Addr` は実装が内部表現だけ、`-` は処理系の内蔵）。",
        "",
        "| 名前 | シグネチャ | 効果 | 実装 |",
        "|---|---|---|---|",
    ]
    for e in idx["surface"]:
        sig = e.get("signature") or "型（型引数 %s 個）" % e.get("type_params")
        emb = "-" if not e["embedded"] else ("Addr" if all(h["internal_types"] for h in e["embedded"]) else "あり")
        lines.append("| `%s` | `%s` | %s | %s |" % (cell(e["name"]), cell(sig), cell(e.get("effects") or "なし"), emb))
    lines.append("")
    lines.append("## 埋め込み標準モジュールの実装（`sigil spec --std --json`）")
    lines.append("")
    by_mod = {}
    for e in idx["items"]:
        by_mod.setdefault(e["module"], []).append(e)
    lines.append("### モジュール一覧")
    lines.append("")
    lines.append("| モジュール | 公開の項目数 |")
    lines.append("|---|---|")
    for mod, es in by_mod.items():
        lines.append("| [`%s`](#%s) | %d |" % (mod, mod.replace(".", ""), len(es)))
    lines.append("")
    for mod, es in by_mod.items():
        lines.append("### %s" % mod)
        lines.append("")
        lines.append("| 種別 | 名前・シグネチャ | 効果 | internal | 意図 |")
        lines.append("|---|---|---|---|---|")
        for e in es:
            if e["kind"] in ("fn", "method"):
                lines.append("| %s | `%s` | %s | %s | %s |" % (
                    e["kind"], cell(e["signature"]), cell(", ".join(e["effects"]) or "なし"),
                    "Addr" if e["internal_types"] else "", cell(e["intent"] or "")))
            elif e["kind"] == "struct":
                body = "（不透明）" if e["opaque"] else "{ %s }" % ", ".join(e["fields"])
                lines.append("| struct | `%s` %s |  |  |  |" % (cell(e["name"]), cell(body)))
            else:
                lines.append("| enum | `%s` { %s } |  |  |  |" % (cell(e["name"]), cell(", ".join(e["variants"]))))
        lines.append("")
    return "\n".join(lines)


def load_surface(path):
    rows = []
    with open(path, encoding="utf-8", newline="") as f:
        for line in f.read().split("\n"):
            if line:
                kind, name, sig, eff = line.split("\t")
                rows.append((kind, name, sig, eff))
    return rows


def classify(idx, row):
    """表の 1 行を 'found'（索引に利用側の型で載る）・'internal'（`Addr` の内部表現でしか載らない）・'absent' に分ける。"""
    kind, name, _sig, _eff = row
    items = idx["items"]
    if kind == "type":
        hit = [e for e in items if e["kind"] in ("struct", "enum") and e["name"] == name]
    elif kind == "free":
        hit = [e for e in items if e["kind"] == "fn" and e["name"] == name]
    elif kind == "ns":
        ns, fn = name.split(".", 1)
        hit = [e for e in items if e["kind"] == "fn" and e["namespace"] == ns and e["name"] == fn]
    else:
        ty, fn = name.split(".", 1)
        # 総称型の実装のメソッドは、埋め込み側の名前が `Map<V>.get` のように型引数付きになる（利用側は `Map.get`）。
        hit = [e for e in items if e["kind"] == "method" and re.sub(r"<[^>]*>", "", e["name"]) == name]
        if ty in TYPE_MODULE:
            hit += [e for e in items if e["kind"] == "fn" and e["namespace"] in TYPE_MODULE[ty] and e["name"] == fn]
    if not hit:
        return "absent", []
    if all(e.get("internal_types") for e in hit):
        return "internal", hit
    return "found", hit


def unlinked(idx):
    """組み込み表のどの名前にも対応しない公開の埋め込み項目（利用側が書く名前ではない実装内部）。"""
    used = set()
    for e in idx["surface"]:
        for h in e["embedded"]:
            used.add((h["module"], h["kind"], h["name"], h["line"]))
    return [e for e in idx["items"] if (e["module"], e["kind"], e["name"], e["line"]) not in used]


def render_gaps(idx):
    rows = idx["surface"]
    groups = {"found": [], "internal": [], "absent": []}
    for e in rows:
        if not e["embedded"]:
            groups["absent"].append(e)
        elif all(h["internal_types"] for h in e["embedded"]):
            groups["internal"].append(e)
        else:
            groups["found"].append(e)
    un = unlinked(idx)
    lines = [
        "# 索引の欠け（生成物）",
        "",
        "**このファイルは `python3 scripts/api-index.py gen` が [std-index.json](std-index.json) から作る。手で直さない。**"
        "意味と読み方は [README.md](README.md)。",
        "",
        "## 解消した欠け（U2-3）",
        "",
        "利用側が書く名前 %d 件は、すべて [std-index.json](std-index.json) の `surface`（と [std-index.md](std-index.md) の先頭の表）から"
        "**利用側の型・効果で引ける**。シグネチャと効果の正本は処理系の組み込み表（`src/stdlib.rs`）で、"
        "[surface-names.tsv](surface-names.tsv) はそこから試験が出す生成物。埋め込み標準モジュール（`sigil spec --std --json`）は"
        "実装の仕様で、対応する実装があれば `surface[].embedded` に結ぶ。" % len(rows),
        "",
        "| 区分 | 件数 | 意味 |",
        "|---|---|---|",
        "| 利用側の型で実装に結べるもの | %d | 同名の公開項目があり、そのシグネチャが内部表現（`Addr`）を含まない |" % len(groups["found"]),
        "| 実装は内部表現（`Addr`）だけのもの | %d | 例 `String.trim`・`console.log`・`fs.read`。`items[]` のシグネチャは `Addr` で、利用側が書く型は `surface[]` にある |" % len(groups["internal"]),
        "| 組み込みで実装に結べないもの | %d | 処理系が内蔵する名前（`spec --std` に実装が無い）。`surface[]` のシグネチャと効果が唯一の記述 |" % len(groups["absent"]),
        "",
        "「載る」の判定: 利用側が書く名前（組み込み表の 1 行）ごとに `surface[]` に 1 項目あり、シグネチャ・効果は表のとおり。"
        "実装との対応（`embedded`）は**名前の一致**（`ns.fn` は同じ名前空間の関数、`型.メソッド` は同名のメソッド、"
        "`String`・`Int`・`List`・`Bytes`・`Path`・`Float` は対応する `std.core.*` の同名の関数、型は同名の構造体・列挙型）で、"
        "実装のシグネチャが表と一致するかまでは見ない（実装は `Addr` で書かれていて一致しない）。",
        "",
        "## 残る欠け",
        "",
        "### 実装はあるが利用側が書く名前ではないもの（%d 件）" % len(un),
        "",
        "`spec --std` の公開項目のうち、組み込み表のどの名前にも対応しないもの。標準モジュールの内部の部品（記憶域・スケジューラ・"
        "入出力ループ・暗号の内部関数など）で、`Addr` 等の内部表現で書かれており、利用側のプログラムからは書けない・書く名前ではない。"
        "意図的に利用側の索引に載せない（`items[]` には実装の仕様として残る）。",
        "",
        "| モジュール | 件数 | 名前 |",
        "|---|---|---|",
    ]
    by = {}
    for e in un:
        by.setdefault(e["module"], []).append(e["name"])
    for mod, names in by.items():
        lines.append("| `%s` | %d | %s |" % (mod, len(names), cell(", ".join("`%s`" % n for n in names))))
    lines += [
        "",
        "### そもそも標準に無いもの（U3 の範囲。ここでは直さない）",
        "",
        "`String` への `+`（`OperandTypes`。連結は `concat`）、"
        "`Option.unwrap`（`NoSuchMember`）、`String.len`（文字数は `char_count`、バイト数は `byte_len`）。"
        "組み込み表にも埋め込み実装にも無いので、索引にも無い（あるように書かない）。U3-5 の再測定（[記録](../agent-benchmark/results/remeasure-2026-12-15-claude-sonnet-5-5.md)）でも、部品が入った状態で残る幻覚の名前（`Path.from`・`List.first`・`Option.unwrap`・`String.len` など）は、別名を足さない方針のまま。穴の順位と仕様判断は [標準ライブラリの穴の棚卸し](../stdlib-gaps-inventory.md)・[ADR 0102](../decisions/0102-stdlib-gaps-first-parts.md)。回避の書き方は "
        "[recipe.join-text](../recipes/join-text/recipe.md)・[recipe.stdin-sum](../recipes/stdin-sum/recipe.md)。",
        "",
        "## 実装に結べない・内部表現だけの名前の一覧",
        "",
        "利用側のシグネチャと効果は、組み込み表が正本（`surface[]` と同じ内容）。",
        "",
    ]
    titles = (
        ("absent", "組み込みで実装に結べないもの"),
        ("internal", "実装は内部表現（`Addr`）だけのもの"),
    )
    for key, title in titles:
        lines.append("### %s（%d 件）" % (title, len(groups[key])))
        lines.append("")
        lines.append("| 名前 | 利用側のシグネチャ | 効果 |")
        lines.append("|---|---|---|")
        for e in groups[key]:
            sig = e.get("signature") or "型（型引数 %s 個）" % e.get("type_params")
            lines.append("| `%s` | `%s` | %s |" % (cell(e["name"]), cell(sig), cell(e.get("effects") or "なし")))
        lines.append("")
    return "\n".join(lines)


def find(idx, name):
    hits = [e for e in idx["surface"] if e["name"] == name]
    if not hits:
        hits = [e for e in idx["surface"] if e["name"].endswith("." + name) or e["name"].split(".")[-1] == name]
    return hits


def read_index(d):
    with open(paths(d)["json"], encoding="utf-8") as f:
        return json.load(f)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("cmd", choices=("gen", "check", "find"))
    ap.add_argument("name", nargs="?")
    ap.add_argument("--sigil")
    ap.add_argument("--dir", default=DEFAULT_DIR)
    a = ap.parse_args()
    ps = paths(a.dir)
    if a.cmd == "find":
        if not a.name:
            sys.exit("find には名前が要る（例: String.trim）")
        hits = find(read_index(a.dir), a.name)
        if not hits:
            sys.exit("索引に無い: %s（標準に無い名前は gaps.md の「そもそも標準に無いもの」）" % a.name)
        for e in hits:
            print("%s\t%s\t効果: %s" % (e["name"], e.get("signature") or "型（型引数 %s 個）" % e.get("type_params"), e.get("effects") or "なし"))
        return
    idx = build(load_spec(find_sigil(a.sigil)), load_surface(ps["surface"]))
    want = {ps["json"]: render_json(idx), ps["md"]: render_md(idx), ps["gaps"]: render_gaps(idx)}
    if a.cmd == "gen":
        os.makedirs(a.dir, exist_ok=True)
        for p, text in want.items():
            with open(p, "w", encoding="utf-8", newline="\n") as f:
                f.write(text)
        print("生成した: %d 項目、利用側の名前 %d 件" % (idx["count"], idx["surface_count"]))
        return
    bad = []
    for p, text in want.items():
        try:
            with open(p, encoding="utf-8", newline="") as f:
                have = f.read()
        except OSError:
            have = None
        if have != text:
            bad.append(os.path.relpath(p, ROOT))
    if bad:
        sys.exit("索引が古い（sigil spec --std --json と組み込み表から作った結果と一致しない）: %s\n`python3 scripts/api-index.py gen` で再生成する" % ", ".join(bad))
    print("索引は最新: %d 項目、利用側の名前 %d 件" % (idx["count"], idx["surface_count"]))


if __name__ == "__main__":
    main()
