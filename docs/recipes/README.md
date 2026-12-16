# 公式レシピ集

AI が Sigil を書くときの「探せば正解がある」状態を作るための、動くコード付きの手順集です（ロードマップ U2、Issue #1260 の第 1 段）。**全レシピのコードは CI で検査・実行され、壊れると落ちます**。

標準ライブラリの名前・型・効果は [API 索引](../api-index/README.md)（組み込み表と `sigil spec --std --json` の生成物。利用側が書く名前は利用側の型・効果で引けます）で引けます。入口は [llms.txt](../../llms.txt) です。

## レシピ一覧

<!-- index:begin -->
| 識別子 | 題 | 題材 | 必要な許可（`--allow`） |
|---|---|---|---|
| [`recipe.config-port`](config-port/recipe.md) | 設定ファイルと環境変数からポート番号を決める | Result と Option の扱い・範囲の検査 | `console`, `env.args`, `env.get=APP_PORT`, `fs.read={dir}` |
| [`recipe.env-args`](env-args/recipe.md) | 引数と環境変数を読む | 環境変数・引数の読み取り（効果の宣言） | `console`, `env.args`, `env.get=GREETING` |
| [`recipe.file-trim-lines`](file-trim-lines/recipe.md) | ファイルを読み、行を整えて別のファイルへ書く | ファイルの読み書き | `console`, `env.args`, `fs.read={dir}`, `fs.write={dir}` |
| [`recipe.join-text`](join-text/recipe.md) | 文字列と整数をつないで出力する | 文字列の連結と整数の文字列化 | `console` |
| [`recipe.stdin-sum`](stdin-sum/recipe.md) | 標準入力の整数の合計 | 標準入力と整数の処理 | `console` |
<!-- index:end -->

## 1 レシピの形式

`docs/recipes/<名前>/` に、次を置きます。

| ファイル | 内容 |
|---|---|
| `recipe.json` | 識別子・題・題材・宣言する効果（`effects`）・実行時の許可（`allow`。`{dir}` は使い捨てのディレクトリ）・受け入れ条件（`cases`: 引数・標準入力・環境変数・ファイル・期待する終了コードと出力）・よくある誤り（`mistakes`: 例のディレクトリ・診断コード・`kind`・直し方。効果の誤りは任意の `effects` で、書き漏れた効果の名前・カテゴリに絞れる）。引数を読む入口は `"raw_argv": true` |
| `main.sigil` | 動くコード。`module main`（`--root` を付けずにこのディレクトリで実行できる） |
| `recipe.md` | 次の節を持つ説明。「コード」「仕様表示」「実行手順」「よくある誤りとその診断」は `scripts/recipes.py sync` が埋める生成部分で、手で直さない |
| `mistakes/<名前>/main.sigil` | よくある誤りの例。`sigil check` が `recipe.json` の診断コードで必ず落ちる |

`recipe.md` の節は、何ができるか → コード → 仕様表示（効果の一覧。`sigil spec` の出力そのもの）→ 実行手順 → 書き方のポイント → よくある誤りとその診断、の順です。

### レシピを書く・直すとき

レシピのディレクトリで `main.sigil` を書いたり直したりしたら、まず `sigil fmt main.sigil` で整形し、次に `sigil check main.sigil` で検査します。
正規形の検査は `sigil fmt --check` が担い、`sigil check` は正規形でないこと自体を理由にエラーにしません（[ADR 0103 決定 D](../decisions/0103-canonical-form-enforcement.md)）。

### 検査（CI）

`python3 scripts/recipes.py check`（試験 `tests/recipes_1260.rs` が実行する）が、レシピごとに次を確かめます。

1. `main.sigil` が `sigil check` と `sigil fmt --check` を通る。
2. 全ケースを `sigil [--allow …] main.sigil` で実行し、終了コード・標準出力・ファイルが合う。失敗の例（`negative`）のケースが最低 1 件ある。
3. 仕様（`sigil spec`）の効果が `recipe.json` の `effects` と一致する。
4. 各「よくある誤り」の例が、指定の診断コードと `kind` で検査に落ちる。例が通ってしまっても落ちる（検査を緩めたことに気づける）。
5. 識別子の規則（下）と登録簿 `ids.json` に矛盾しない。
6. `recipe.md` の生成部分と、この README の一覧が最新。

レシピを足す・直したら `python3 scripts/recipes.py sync` で生成部分を作り直し、`check` を通します。意図的にコードを壊すと、`check` が落ちます。

### 識別子

- 形式: `recipe.<小文字・数字・ハイフン>`（例 `recipe.stdin-sum`）。ディレクトリ名は `recipe.` を除いた部分と同じ。
- **一度決めたら変えない。再利用しない。** 診断の `recipes` 欄（`sigil check --json`、U2-2）が、この識別子を指す。題や中身を直しても識別子は同じ。
- 登録簿 [ids.json](ids.json) に、これまで付けた識別子を `active`・`retired` で全て記録する（追記だけ）。レシピを廃止するときはディレクトリを消し、登録簿の `status` を `retired` にする。`retired` の識別子は再び使わない。登録簿との矛盾は `check` が落とす。

## 診断からの導線（U2-2）

`sigil check --json` の診断の `recipes` 欄が、その診断に関連するレシピ識別子を返す（欄の意味は [json-output.md](../json-output.md)、決め方は ADR 0019 の追記「診断から関連レシピ識別子への導線（U2-2）」）。

- **対応の正本は各レシピの `recipe.json` の `mistakes`**（診断コード・`kind`）。そこに書いた誤りの診断にだけ、そのレシピを結ぶ。それ以外の診断では空。推測では結ばない。
- 対応表 [`src/diag_recipes.rs`](../../src/diag_recipes.rs) は `python3 scripts/recipes.py sync` が `recipe.json` から作る**生成物**で、手で直さない。`recipe.json` を変えて `sync` を忘れる・登録簿で `active` でない識別子を指す、と `recipes.py check`（試験 `recipes_1260`）と試験 `diagnostic_recipes_1264` が落ちる。
- 同じコードが複数レシピに現れるとき: `EffectMissing`（E3082）は、診断の書き漏れた効果（`missingEffects`）が、その誤りの `effects` に当たるレシピだけ（`console` なら `recipe.stdin-sum`、`env` なら `recipe.env-args`、`fs.read` なら `recipe.file-trim-lines`）。`effects` を持たない誤りは、コードと `kind` が合えば結ぶ。複数に当たれば、識別子の昇順で全て返す（例: `NoSuchMember`（E3034）は受け手の型を構造化して持たないので `recipe.join-text` と `recipe.stdin-sum` の両方）。
- レシピの誤りの例を足すときは `mistakes` に書き（必要なら `effects` も）、`sync` する。

## 範囲と限界

- 最初の 5 件は、AI 実測の現状値（[baseline](../agent-benchmark/results/baseline-2026-12-14-claude-sonnet-5-5.md)）で失敗が多かった題材から選んだ。網羅ではない。
- 標準ライブラリの部品の不足は直さず、[索引の欠け](../api-index/gaps.md)に記録し、回避の書き方をレシピに書く（穴の順位と次に足す部品は [棚卸し](../stdlib-gaps-inventory.md)）。
