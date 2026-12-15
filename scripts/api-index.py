#!/usr/bin/env python3
"""標準ライブラリの API 索引の生成と鮮度の検査（U2-1、Issue #1260）。

使い方（リポジトリの根で）:
  python3 scripts/api-index.py gen   [--sigil P]   docs/api-index/std-index.json・std-index.md・gaps.md を再生成する
  python3 scripts/api-index.py check [--sigil P]   再生成した結果が置いてあるものと一致することを確かめる（古ければ失敗）

索引の唯一の材料は `sigil spec --std --json`（公開（pub）の関数・メソッド・構造体・列挙型）。手書きの写しは持たない。
`--sigil` の既定は環境変数 SIGIL、無ければ target/debug/sigil、target/release/sigil の順。標準ライブラリだけで動く。
形式と読み方は docs/api-index/README.md。
"""
import argparse
import json
import os
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT_DIR = os.path.join(ROOT, "docs", "api-index")
JSON_PATH = os.path.join(OUT_DIR, "std-index.json")
MD_PATH = os.path.join(OUT_DIR, "std-index.md")
SURFACE_PATH = os.path.join(OUT_DIR, "surface-names.tsv")
GAPS_PATH = os.path.join(OUT_DIR, "gaps.md")
# 組み込みの型 → それを実装する埋め込みモジュールの名前空間（`String.trim` は `std.core.string` の `trim` に当たる）。
TYPE_MODULE = {"String": "string", "Int": "int", "List": "list", "Bytes": "bytes", "Path": "path", "Float": "float"}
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


def build(spec):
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
    return {"format": INDEX_FORMAT, "source": "sigil spec --std --json", "count": len(entries), "items": entries}


def render_json(idx):
    return json.dumps(idx, ensure_ascii=False, indent=1) + "\n"


def cell(s):
    return str(s).replace("|", "\\|").replace("\n", " ")


def render_md(idx):
    lines = [
        "# 標準ライブラリ API 索引（生成物）",
        "",
        "**このファイルは `python3 scripts/api-index.py gen` が `sigil spec --std --json` から生成する。手で直さない**"
        "（古くなると試験 `tests/api_index_1260.rs` が落ちる）。読み方・限界は [README.md](README.md)。",
        "",
        "`internal` が `Addr` の行は、埋め込み実装の内部表現（`Addr`）で書かれたシグネチャで、利用側の書き方ではない。",
        "",
        "公開の項目数: %d" % idx["count"],
        "",
    ]
    by_mod = {}
    for e in idx["items"]:
        by_mod.setdefault(e["module"], []).append(e)
    lines.append("## モジュール一覧")
    lines.append("")
    lines.append("| モジュール | 公開の項目数 |")
    lines.append("|---|---|")
    for mod, es in by_mod.items():
        lines.append("| [`%s`](#%s) | %d |" % (mod, mod.replace(".", ""), len(es)))
    lines.append("")
    for mod, es in by_mod.items():
        lines.append("## %s" % mod)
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


def load_surface():
    rows = []
    with open(SURFACE_PATH, encoding="utf-8", newline="") as f:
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
        hit = [e for e in items if e["kind"] == "method" and e["name"] == name]
        if ty in TYPE_MODULE:
            hit += [e for e in items if e["kind"] == "fn" and e["namespace"] == TYPE_MODULE[ty] and e["name"] == fn]
    if not hit:
        return "absent", []
    if all(e.get("internal_types") for e in hit):
        return "internal", hit
    return "found", hit


def render_gaps(idx, rows):
    groups = {"found": [], "internal": [], "absent": []}
    for r in rows:
        c, hit = classify(idx, r)
        groups[c].append((r, hit))
    lines = [
        "# 索引の欠け（生成物）",
        "",
        "**このファイルは `python3 scripts/api-index.py gen` が、[surface-names.tsv](surface-names.tsv)（処理系の組み込み表から出した、"
        "利用側が書く名前）と [std-index.json](std-index.json)（`sigil spec --std --json` の生成物）から作る。手で直さない。**"
        "意味と読み方は [README.md](README.md)。",
        "",
        "利用側が書く名前 %d 件のうち、索引に利用側の型で載るもの %d 件、**内部表現（`Addr`）でしか載らないもの %d 件、"
        "索引に全く無いもの %d 件**。" % (len(rows), len(groups["found"]), len(groups["internal"]), len(groups["absent"])),
        "",
        "「載る」は、同じ名前の公開項目があること（`ns.fn` は同じ名前空間の関数、`型.メソッド` は同名のメソッド、"
        "`String`・`Int`・`List`・`Bytes`・`Path`・`Float` は対応する `std.core.*` の同名の関数）。シグネチャの一致までは見ない。",
        "",
    ]
    titles = (
        ("absent", "索引に全く無いもの", "`spec --std` に現れない。利用側のシグネチャと効果は、下の表（処理系の組み込み表）が正本。"),
        ("internal", "内部表現（`Addr`）でしか載らないもの",
         "`spec --std` には載るが、引数・戻り値が `Addr` で、利用側が書く型ではない。利用側のシグネチャは下の表が正本。"),
    )
    for key, title, note in titles:
        lines.append("## %s（%d 件）" % (title, len(groups[key])))
        lines.append("")
        lines.append(note)
        lines.append("")
        lines.append("| 名前 | 利用側のシグネチャ | 効果 |")
        lines.append("|---|---|---|")
        for (kind, name, sig, eff), _ in groups[key]:
            lines.append("| `%s` | `%s` | %s |" % (cell(name), cell(sig), cell(eff or "なし")))
        lines.append("")
    return "\n".join(lines)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("cmd", choices=("gen", "check"))
    ap.add_argument("--sigil")
    a = ap.parse_args()
    idx = build(load_spec(find_sigil(a.sigil)))
    want = {JSON_PATH: render_json(idx), MD_PATH: render_md(idx), GAPS_PATH: render_gaps(idx, load_surface())}
    if a.cmd == "gen":
        os.makedirs(OUT_DIR, exist_ok=True)
        for p, text in want.items():
            with open(p, "w", encoding="utf-8", newline="\n") as f:
                f.write(text)
        print("生成した: %d 項目" % idx["count"])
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
        sys.exit("索引が古い（sigil spec --std --json と一致しない）: %s\n`python3 scripts/api-index.py gen` で再生成する" % ", ".join(bad))
    print("索引は最新: %d 項目" % idx["count"])


if __name__ == "__main__":
    main()
