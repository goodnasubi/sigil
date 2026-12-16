#!/usr/bin/env python3
"""公式レシピ集（docs/recipes/）の検査と同期（U2-1、Issue #1260）。

使い方（リポジトリの根で）:
  python3 scripts/recipes.py check [--sigil P]   全レシピを検査・実行し、文書が生成物と一致することを確かめる（失敗は理由つき）
  python3 scripts/recipes.py sync  [--sigil P]   各 recipe.md の生成部分（コード・仕様表示・実行手順・よくある誤り）と README の一覧を作り直す

レシピ 1 件は docs/recipes/<名前>/ に置く（形式は docs/recipes/README.md）:
  recipe.json   識別子・題・実行の許可・受け入れ条件・よくある誤り
  main.sigil    動くコード（`module main`）
  recipe.md     説明（手書き）と、このスクリプトが埋める生成部分（<!-- X:begin --> … <!-- X:end -->）
  mistakes/*/main.sigil   よくある誤りの例（検査が必ず指定の診断コードで落ちる）

`check` が見るもの: ① main.sigil が `sigil check` を通る ② `sigil fmt --check` を通る ③ 全ケースを `sigil <ファイル>` で
実行して終了コード・出力・ファイルが合う ④ 仕様の効果が recipe.json の宣言と一致する ⑤ 各「よくある誤り」が指定の診断コードで落ちる
⑥ 識別子の登録簿（ids.json）と矛盾しない ⑦ 文書の生成部分が最新。標準ライブラリだけで動く。
"""
import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
RECIPES = os.path.join(ROOT, "docs", "recipes")
IDS_JSON = os.path.join(RECIPES, "ids.json")
README = os.path.join(RECIPES, "README.md")
RUST_TABLE = os.path.join(ROOT, "src", "diag_recipes.rs")
ID_RE = re.compile(r"^recipe\.[a-z0-9]+(-[a-z0-9]+)*$")
CASE_TIMEOUT = 20
RECIPE_KEYS = ("id", "title", "theme", "effects", "allow", "cases", "mistakes")
BLOCKS = ("code", "spec", "run", "mistakes")


def find_sigil(arg):
    for cand in (arg, os.environ.get("SIGIL"), os.path.join(ROOT, "target", "debug", "sigil"),
                 os.path.join(ROOT, "target", "release", "sigil")):
        if cand and os.path.isfile(cand):
            return os.path.abspath(cand)
    sys.exit("sigil の実行ファイルが見つからない（--sigil か環境変数 SIGIL で指定するか、cargo build する）")


def recipe_dirs():
    return sorted(d for d in os.listdir(RECIPES) if os.path.isfile(os.path.join(RECIPES, d, "recipe.json")))


def load(name):
    with open(os.path.join(RECIPES, name, "recipe.json"), encoding="utf-8") as f:
        return json.load(f)


def read(path):
    with open(path, encoding="utf-8", newline="") as f:
        return f.read()


def sh(cmd, cwd, env=None, stdin=b"", timeout=CASE_TIMEOUT):
    r = subprocess.run(cmd, cwd=cwd, env=env, input=stdin, capture_output=True, timeout=timeout)
    return r.returncode, r.stdout.decode("utf-8", "replace"), r.stderr.decode("utf-8", "replace")


def allow_args(recipe, wd, case=None):
    out = []
    for a in (case or {}).get("allow", recipe["allow"]):
        out += ["--allow", a.replace("{dir}", wd)]
    return out


def run_case(sigil, name, recipe, case):
    issues = []
    with tempfile.TemporaryDirectory(prefix="recipe-") as td:
        wd = os.path.realpath(td)
        shutil.copy(os.path.join(RECIPES, name, "main.sigil"), os.path.join(wd, "main.sigil"))
        for fname, content in (case.get("files") or {}).items():
            with open(os.path.join(wd, fname), "w", encoding="utf-8", newline="") as f:
                f.write(content)
        env = {"PATH": os.environ.get("PATH", ""), "HOME": wd}
        env.update(case.get("env") or {})
        cmd = [sigil] + allow_args(recipe, wd, case) + (["--raw-argv"] if recipe.get("raw_argv") else []) + ["main.sigil"] + list(case.get("args") or [])
        try:
            rc, out, err = sh(cmd, wd, env, case.get("stdin", "").encode("utf-8"))
        except subprocess.TimeoutExpired:
            return ["時間切れ"]
        if rc != case.get("expect_rc", 0):
            issues.append("終了コード %s（期待 %s）: %s" % (rc, case.get("expect_rc", 0), err.strip()[:200]))
        if "expect_stdout" in case and out != case["expect_stdout"]:
            issues.append("標準出力 %r（期待 %r）" % (out[:200], case["expect_stdout"]))
        for fname, content in (case.get("expect_files") or {}).items():
            p = os.path.join(wd, fname)
            if not os.path.isfile(p):
                issues.append("ファイル %s が無い" % fname)
            elif read(p) != content:
                issues.append("ファイル %s の内容 %r（期待 %r）" % (fname, read(p)[:200], content))
        for fname in case.get("expect_absent_files") or []:
            if os.path.exists(os.path.join(wd, fname)):
                issues.append("あってはならないファイル %s がある" % fname)
    return issues


def spec_text(sigil, name):
    rc, out, err = sh([sigil, "spec", "main.sigil"], os.path.join(RECIPES, name))
    if rc != 0:
        raise RuntimeError("sigil spec が失敗: " + err.strip())
    return out


def spec_effects(sigil, name):
    rc, out, err = sh([sigil, "spec", "--json", "main.sigil"], os.path.join(RECIPES, name))
    if rc != 0:
        raise RuntimeError("sigil spec --json が失敗: " + err.strip())
    doc = json.loads(out)
    effs = set()
    for it in doc.get("items", []):
        effs |= set(it.get("effects") or [])
    return sorted(effs)


def check_json(sigil, d, rel):
    """`sigil check --json` を実行して診断を返す（ok, diagnostics）。"""
    rc, out, err = sh([sigil, "check", "--json", "--root", os.path.join(d, os.path.dirname(rel)),
                       os.path.join(d, rel)], ROOT)
    doc = json.loads(out)
    return doc["ok"], doc["diagnostics"]


# ---- 文書の生成部分 ----

def block(name, body):
    return "<!-- %s:begin -->\n%s<!-- %s:end -->" % (name, body, name)


def gen_blocks(sigil, name, recipe):
    d = os.path.join(RECIPES, name)
    code = read(os.path.join(d, "main.sigil"))
    spec = spec_text(sigil, name)
    steps = ["```sh", "cd docs/recipes/%s" % name,
             "# main.sigil を編集したら、検査の前に sigil fmt main.sigil を実行する",
             "sigil check main.sigil"]
    for c in recipe["cases"]:
        if c.get("negative"):
            continue
        parts = (["sigil"] + ["--allow %s" % a.replace("{dir}", ".") for a in c.get("allow", recipe["allow"])]
                 + (["--raw-argv"] if recipe.get("raw_argv") else []) + ["main.sigil"] + [shell_quote(a) for a in c.get("args") or []])
        line = " ".join(parts)
        if c.get("stdin"):
            line = "printf %s | %s" % (shell_quote(c["stdin"]), line)
        env = " ".join("%s=%s" % (k, shell_quote(v)) for k, v in (c.get("env") or {}).items())
        steps.append("# %s" % c["name"] + ("（用意するファイル: %s）" % ", ".join(sorted(c["files"])) if c.get("files") else ""))
        steps.append(("%s " % env if env else "") + line)
        break
    steps.append("```")
    cases = ["", "動作の確認に使う条件（`scripts/recipes.py check` が全件を実行する）:", "",
             "| ケース | 引数 | 標準入力 | 環境変数 | 許可 | 期待する終了コード | 期待する標準出力 |", "|---|---|---|---|---|---|---|"]
    for c in recipe["cases"]:
        cases.append("| %s | %s | %s | %s | %s | %s | %s |" % (
            cell(c["name"] + ("（失敗の例）" if c.get("negative") else "")),
            cell(" ".join("`%s`" % a for a in c.get("args") or []) or "なし"),
            cell(repr(c["stdin"]) if c.get("stdin") else "なし"),
            cell(", ".join("%s=%s" % kv for kv in (c.get("env") or {}).items()) or "なし"),
            cell(", ".join("`%s`" % a for a in c["allow"]) if "allow" in c else "（既定）"),
            c.get("expect_rc", 0), cell(repr(c["expect_stdout"]) if "expect_stdout" in c else "—")))
    mistakes = ["| 誤り | 診断コード | `kind` | 直し方 | 例 |", "|---|---|---|---|---|"]
    for m in recipe["mistakes"]:
        mistakes.append("| %s | `%s` | `%s` | %s | [%s/main.sigil](%s/main.sigil) |" % (
            cell(m["what"]), m["code"], m["kind"], cell(m["fix"]), m["dir"], m["dir"]))
    return {
        "code": "```sigil\n%s```\n" % code,
        "spec": "```text\n%s```\n" % spec,
        "run": "\n".join(steps) + "\n" + "\n".join(cases) + "\n",
        "mistakes": "\n".join(mistakes) + "\n",
    }


def cell(s):
    return str(s).replace("|", "\\|").replace("\n", "\\n")


def shell_quote(s):
    return "'" + s.replace("'", "'\\''") + "'" if s != "" else "''"


def fill(text, blocks):
    for k in BLOCKS:
        pat = re.compile(r"<!-- %s:begin -->\n.*?<!-- %s:end -->" % (k, k), re.S)
        if not pat.search(text):
            raise ValueError("recipe.md に <!-- %s:begin --> … <!-- %s:end --> が無い" % (k, k))
        text = pat.sub(lambda _m: block(k, blocks[k]), text, count=1)
    return text


def gen_readme_table(items):
    lines = ["| 識別子 | 題 | 題材 | 必要な許可（`--allow`） |", "|---|---|---|---|"]
    for name, r in items:
        lines.append("| [`%s`](%s/recipe.md) | %s | %s | %s |" % (
            r["id"], name, cell(r["title"]), cell(r["theme"]), cell(", ".join("`%s`" % a for a in r["allow"]) or "なし")))
    return "\n".join(lines) + "\n"


# ---- 診断 → レシピ識別子の対応表（src/diag_recipes.rs。U2-2、Issue #1264） ----

RUST_TEMPLATE = """//! 診断から関連レシピ識別子への対応表（生成物。U2-2、Issue #1264）。
//!
//! **手で直さない。** `python3 scripts/recipes.py sync` が `docs/recipes/*/recipe.json` の `mistakes`（診断コード・`kind`・
//! 効果の絞り込み）から作る。古くなる・識別子が登録簿（`docs/recipes/ids.json`）で `active` でなくなると、
//! `python3 scripts/recipes.py check`（試験 `tests/diagnostic_recipes_1264.rs`）が落ちる。対応の決め方は ADR 0019 の追記（U2-2）。

/// 対応 1 件: 診断コードと `kind` が一致し、`effects` が空か、診断の書き漏れた効果（`missingEffects`）に当たるとき、
/// その診断に `recipe` を結ぶ。
pub struct Link {
    pub code: &'static str,
    pub kind: &'static str,
    pub recipe: &'static str,
    /// 空なら絞らない。あれば、`missingEffects` の原子のどれかが一致する（原子がこの名前そのもの、または `名前.` で始まる）とき。
    pub effects: &'static [&'static str],
}

pub const LINKS: &[Link] = &[
{rows}];

/// 診断に結ぶレシピ識別子（識別子の昇順・重複なし）。対応が無ければ空。推測で識別子を出さない。
pub fn recipes_for(code: &str, kind: &str, missing_effects: &[String]) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = LINKS
        .iter()
        .filter(|l| l.code == code && l.kind == kind)
        .filter(|l| {
            l.effects.is_empty()
                || missing_effects.iter().any(|a| {
                    l.effects
                        .iter()
                        .any(|e| a == e || a.strip_prefix(e).is_some_and(|r| r.starts_with('.')))
                })
        })
        .map(|l| l.recipe)
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}
"""


def rust_table(items):
    rows = []
    for name, r in items:
        for m in r["mistakes"]:
            rows.append((m["code"], m["kind"], r["id"], sorted(m.get("effects") or [])))
    rows.sort()
    text = ""
    for code, kind, rid, effs in rows:
        text += '    Link {\n        code: "%s",\n        kind: "%s",\n        recipe: "%s",\n        effects: &[%s],\n    },\n' % (
            code, kind, rid, ", ".join('"%s"' % e for e in effs))
    return RUST_TEMPLATE.replace("{rows}", text)


# ---- 検査 ----

def check_ids(items, errs):
    try:
        with open(IDS_JSON, encoding="utf-8") as f:
            reg = json.load(f)
    except (OSError, ValueError) as e:
        errs.append("ids.json を読めない: %s" % e)
        return
    entries = reg.get("ids", [])
    seen = {}
    for e in entries:
        if e.get("id") in seen:
            errs.append("ids.json に識別子 %s が重複している" % e.get("id"))
        seen[e.get("id")] = e.get("status")
        if e.get("status") not in ("active", "retired"):
            errs.append("ids.json の %s の status が active・retired でない" % e.get("id"))
        if not ID_RE.match(str(e.get("id"))):
            errs.append("ids.json の識別子 %r が形式に合わない" % e.get("id"))
    present = {r["id"] for _, r in items}
    for i in present:
        if seen.get(i) != "active":
            errs.append("識別子 %s が ids.json に active で登録されていない" % i)
    for i, st in seen.items():
        if st == "active" and i not in present:
            errs.append("ids.json で active の %s のレシピが無い（消すときは retired にする。識別子は再利用しない）" % i)
        if st == "retired" and i in present:
            errs.append("retired の識別子 %s のレシピがある（再利用は禁止）" % i)


def check_recipe(sigil, name, r, errs):
    def bad(msg):
        errs.append("[%s] %s" % (name, msg))
    for k in RECIPE_KEYS:
        if k not in r:
            bad("recipe.json に %s が無い" % k)
            return
    if not ID_RE.match(r["id"]):
        bad("識別子 %r が形式 recipe.<小文字・数字・ハイフン> に合わない" % r["id"])
    if r["id"] != "recipe." + name:
        bad("識別子 %s とディレクトリ名 %s が合わない（recipe.<ディレクトリ名>）" % (r["id"], name))
    d = os.path.join(RECIPES, name)
    if not r["cases"] or not any(not c.get("negative") for c in r["cases"]):
        bad("成功するケースが無い")
    if not any(c.get("negative") for c in r["cases"]):
        bad("失敗の例のケース（negative）が無い")
    if not r["mistakes"]:
        bad("よくある誤りが 1 件も無い")
    # ① 検査
    ok, diags = check_json(sigil, d, "main.sigil")
    if not ok:
        bad("main.sigil が sigil check を通らない: %s" % [x["message"] for x in diags][:2])
        return
    # ② 整形
    rc, out, err = sh([sigil, "fmt", "--check", "main.sigil"], d)
    if rc != 0:
        bad("main.sigil が正規形でない（sigil fmt）: %s" % out.strip()[:200])
    # ③ 実行
    for c in r["cases"]:
        for issue in run_case(sigil, name, r, c):
            bad("ケース「%s」: %s" % (c["name"], issue))
    # ④ 効果
    try:
        eff = spec_effects(sigil, name)
    except RuntimeError as e:
        bad(str(e))
        eff = None
    if eff is not None and sorted(r["effects"]) != eff:
        bad("仕様の効果 %s が recipe.json の effects %s と違う" % (eff, sorted(r["effects"])))
    # ⑤ よくある誤り
    for m in r["mistakes"]:
        rel = os.path.join(m["dir"], "main.sigil")
        if not os.path.isfile(os.path.join(d, rel)):
            bad("誤りの例 %s が無い" % rel)
            continue
        ok2, diags2 = check_json(sigil, d, rel)
        if ok2:
            bad("誤りの例 %s が検査を通ってしまう（落ちるはず）" % rel)
        elif not diags2 or diags2[0]["code"] != m["code"] or diags2[0]["kind"] != m["kind"]:
            bad("誤りの例 %s の診断が %s/%s でない（実際 %s）" % (
                rel, m["code"], m["kind"], [(x["code"], x["kind"]) for x in diags2][:2]))
    # ⑦ 文書
    md = os.path.join(d, "recipe.md")
    if not os.path.isfile(md):
        bad("recipe.md が無い")
        return
    try:
        want = fill(read(md), gen_blocks(sigil, name, r))
    except (ValueError, RuntimeError) as e:
        bad(str(e))
        return
    if want != read(md):
        bad("recipe.md の生成部分が古い（python3 scripts/recipes.py sync）")
    head = read(md).split("\n", 3)
    if "`%s`" % r["id"] not in read(md):
        bad("recipe.md に識別子 `%s` の記載が無い" % r["id"])


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("cmd", choices=("check", "sync"))
    ap.add_argument("--sigil")
    a = ap.parse_args()
    sigil = find_sigil(a.sigil)
    names = recipe_dirs()
    items = [(n, load(n)) for n in names]
    if a.cmd == "sync":
        for n, r in items:
            p = os.path.join(RECIPES, n, "recipe.md")
            text = fill(read(p), gen_blocks(sigil, n, r))
            with open(p, "w", encoding="utf-8", newline="\n") as f:
                f.write(text)
        text = read(README)
        pat = re.compile(r"<!-- index:begin -->\n.*?<!-- index:end -->", re.S)
        if not pat.search(text):
            sys.exit("README.md に <!-- index:begin --> … <!-- index:end --> が無い")
        new = pat.sub(lambda _m: block("index", gen_readme_table(items)), text, count=1)
        with open(README, "w", encoding="utf-8", newline="\n") as f:
            f.write(new)
        with open(RUST_TABLE, "w", encoding="utf-8", newline="\n") as f:
            f.write(rust_table(items))
        print("同期した: %d 件" % len(items))
        return
    errs = []
    if read(RUST_TABLE) != rust_table(items):
        errs.append("src/diag_recipes.rs が recipe.json の mistakes と一致しない（python3 scripts/recipes.py sync）")
    if len(items) < 4:
        errs.append("レシピが 4 件未満（%d 件）" % len(items))
    check_ids(items, errs)
    for n, r in items:
        check_recipe(sigil, n, r, errs)
    text = read(README)
    pat = re.compile(r"<!-- index:begin -->\n.*?<!-- index:end -->", re.S)
    if not pat.search(text) or pat.sub(lambda _m: block("index", gen_readme_table(items)), text, count=1) != text:
        errs.append("README.md のレシピ一覧が古い（python3 scripts/recipes.py sync）")
    if errs:
        sys.exit("レシピの検査が失敗した:\n- " + "\n- ".join(errs))
    print("レシピ %d 件: 全て通った" % len(items))


if __name__ == "__main__":
    main()
