# 機械向けの JSON 出力（`sigil spec --json`・`sigil check --json`）

読み手（AI・先行原型 Atelier・将来の Sigil 製 IDE）が依存してよい欄の一覧。正本は本書で、`tests/json_contract_997.rs`（Issue #997、ADR 0085 決定 4 の H2）が欄の名前の集合と型を固定する。設計の根拠は [ADR 0019](decisions/0019-m6-machine-spec-and-language-server.md) 決定 1・2、検査の種類ごとの状態は [ADR 0085](decisions/0085-p2-5-ide-alignment.md) 決定 4（H1、Issue #995）。

## 共通の規則

- 標準出力に JSON 1 つ（末尾に改行）。標準エラーには出さない（`spec` が失敗するときは標準出力が空で、標準エラーに診断を出して終了コード 1。使い方の誤り（引数不足等）は終了コード 2。`--json` の有無で標準エラーは同じ）。
- **`format`**: 形式の版。現在は `1`。欄を消す・改名する・意味を変えるときだけ上げる。**欄を足すときは上げない**（ADR 0019 決定 1）。読み手は、知らない欄を無視し、`format` が自分の知る値かを確かめる。
- 「省略可」の欄は、条件を満たすときだけ出る（出ないときは欄そのものが無い）。他の欄は常に出る。
- 型の表記: 文字列・整数・真偽値・配列・オブジェクト・null。「文字列／null」は、無いとき null。
- 文字列は UTF-8。`text` は日本語の定型文で、契約の式は正規形のまま（推測による自然言語訳をしない）。

## `sigil spec --json`

`sigil spec [--json] [--root <根>] <ファイル>`。利用者のモジュール 1 つの仕様。

| 欄 | 型 | 意味 |
|---|---|---|
| `format` | 整数 | 形式の版（`1`） |
| `module` | オブジェクト | モジュールの項目（下の「モジュール」） |
| `items` | 配列 | 項目（宣言の順）。要素は下の種類ごとの形 |

`module` の `text` と各 `items` の `text` を、改行 1 つを挟んでつなぐと `sigil spec`（`--json` なし）の出力と一致する。

### 項目に共通の欄

| 欄 | 型 | 意味 |
|---|---|---|
| `kind` | 文字列 | `module`・`type`・`struct`・`enum`・`fn`・`method`・`trait`・`properties` のいずれか |
| `name` | 文字列 | 名前。`method` は `型.メソッド名`（例 `Pair<Int>.first`） |
| `span` | オブジェクト | `{line, col}`（どちらも整数。1 始まり） |
| `text` | 文字列 | `sigil spec` の塊（最後に改行 1 つ） |
| `visibility` | 文字列 | `pub` か `private`。**`module` と `properties` には無い** |

### 種類ごとの追加の欄

- **`module`**: `uses`（配列。`use` したモジュール名）、`targets`（配列。出力先の名前）、`trust_base`（真偽値）、`unchecked_fns`（整数。`unchecked` の関数の数）。省略可: `globals`（配列。大域があるときだけ。各要素は `name`・`type`・`mutable`（真偽値）・`init`（文字列））。
- **`type`**（篩型）: `base`（文字列。基底の型）、`cond`（文字列。条件の式の正規形）。
- **`struct`**: `generics`（配列）、`opaque`（真偽値。`pub opaque struct` なら `true`。ADR 0101・ADR 0019 の追記）、`fields`（配列。各要素は `name`・`type`）。
- **`enum`**: `generics`（配列）、`variants`（配列。各要素は `name`・`fields`（型の文字列の配列））。
- **`fn`・`method`**: 下の「関数の欄」に加えて `trait`（文字列／null。`impl トレイト for 型` の関数ならトレイトの名前）。
- **`trait`**: `fns`（配列。各要素は `name` と「関数の欄」。`kind`・`span`・`text`・`visibility`・`trait` は持たない）。
- **`properties`**（性質の手付け。信頼基盤のみ）: `type_name`（文字列）、`properties`（文字列の配列）、`premise`（文字列）。

`generics` の要素は `name`（文字列）と `bounds`（文字列の配列）。

### 関数の欄

| 欄 | 型 | 意味 |
|---|---|---|
| `intent` | 文字列 | `intent` 節 |
| `params` | 配列 | 各要素は `name`・`mode`（`own`・`ref`・`mut`・`call`）・`type` |
| `returns` | 文字列／null | 戻り値の型。戻り値なしは null |
| `requires` | 文字列／null | 事前条件の正規形の式。`none` は null。複数行の式は改行でつなぐ |
| `ensures` | 文字列／null | 事後条件（同上。`result`・`old(e)` を使う） |
| `effects` | 配列 | 宣言した効果の名前（文字列）。なしは空 |
| `generics` | 配列 | 型引数 |
| `unchecked` | 文字列／null | `unchecked` の前提文。節が無ければ null |
| `raw_ops` | 配列 | 使った原始操作。各要素は `name`・`premise` |
| `uninferred_effects` | 配列 | 推論できなかった効果の名前（文字列） |
| `unchecked_unresolved` | 真偽値 | 検査が失敗して `raw_ops`・`uninferred_effects` が分からないとき真（空の配列と区別する） |
| `touched_globals` | 配列（省略可） | `unchecked` 関数で、検査が通って触る大域が分かり、かつ 1 件以上あるときだけ出る。各要素は `name`・`write`（真偽値）。**欄が無いことは「大域に触らない」を意味しない**（checked 関数は大域に触っても出ない。`unchecked_unresolved` が真のときも出ない） |

契約（`requires`／`ensures`）は**実行時に検査される**。この出力は契約の式を示すだけで、証明済みを意味しない。

### `sigil spec --std --json`

`{format, std}`。`std` は標準モジュールごとの上の形（`format`・`module`・`items`）の配列。

**これは処理系に埋め込んだ標準モジュールの実装の仕様**で、シグネチャは実装の内部表現（`Addr` 等）で書かれたものがある（`String.trim`・`console.log`・`fs.read` など）。出力は Issue #1266（U2-3）でも変えていない（拒否・欄・`format` は従来どおり）。利用側が書く名前を**利用側の型・効果**で引くには、この出力と組み込み表（`src/stdlib.rs`）から生成する [API 索引](api-index/README.md)（`docs/api-index/std-index.json` の `surface` 欄。`format` は 1 のまま・欄の追加）を使う。`sigil` コマンドの出力ではなく、リポジトリの生成物（`scripts/api-index.py`）。

## `sigil check --json`

`sigil check [--json] [--root <根>] [--trust-base <モジュール>]... <ファイル>...`。終了コードは `--json` の有無によらず、全て通れば 0、診断があれば 1（使い方の誤り、例えば引数不足は 2）。

| 欄 | 型 | 意味 |
|---|---|---|
| `format` | 整数 | 形式の版（`1`） |
| `ok` | 真偽値 | 全てのファイルが通ったとき真 |
| `diagnostics` | 配列 | 診断。**宣言ごとに最大 1 件・ファイルあたり最大 10 件**（Issue #1258・U1-4。ソース順。本体の検査で独立した複数の誤りを返す。登録段の誤り（シグネチャ・型・trait・impl）と字句・構文の誤りは最初の 1 件で止まる）。通れば空。件数が 1 件なら従来と同じ形 |
| `checks` | 配列 | 検査の種類ごとの状態（Issue #995 で追加。`format` は 1 のまま） |
| `contracts` | 配列 | 契約を持つ項目（関数）ごとの結果（Issue #1044・ADR 0094 段 2 で追加。**`format` は 1 のまま**。欄の追加なので上げない） |
| `sources` | 配列 | 契約を検査したファイルごとの版（ダイジェスト・時刻。Issue #1047・ADR 0094 段 3 で追加。`format` は 1 のまま） |

### 診断（`diagnostics` の要素）

| 欄 | 型 | 意味 |
|---|---|---|
| `file` | 文字列 | 誤りのあるファイル（`use` で辿った別のモジュールのこともある） |
| `kind` | 文字列 | `ErrorKind` の変種の名前（例 `TypeMismatch`・`Tab`・`Unexpected`・`EffectMissing`・`OfNotParam`・`ReadError`）。変種は増えうる。読み手は知らない `kind` を「その他の誤り」として扱う |
| `phase` | 文字列 | `lex`・`syntax`・`check`、読めないファイルは `read`（`fmt` は `sigil fmt` 側のため check では出ない） |
| `line`・`col` | 整数（`read` は null） | 位置（1 始まり） |
| `message` | 文字列 | 日本語の説明 |
| `code` | 文字列 | 安定した診断コード（`E` + 段 + 3 桁。`kind` とは別で、版をまたいで変わらない。一覧は [diagnostic-codes.md](diagnostic-codes.md)。読めないファイルは `E0001`）。ADR 0019 の追記（U1-2） |
| `endLine`・`endCol` | 整数（`read` は null） | 範囲の終端。`line`・`col` の位置にある字句（名前・数・文字列リテラル・記号 1 文字）の次の位置（半開区間）。式全体の範囲ではない |
| `related` | 配列 | 見比べる位置の `{file, line, col, message}`（二重宣言の最初の宣言、効果の書き漏れの関数の宣言）。無ければ空。`file` は診断と同じファイル。文面にも `（最初の宣言は 行:列）` を併記する（互換） |
| `suggestions` | 配列 | 修正候補（Issue #1256・U1-3）。要素は `{message, applicability, edits}`。`applicability` は `auto`（そのまま適用してよい）か `confirm`（人の確認が要る）。`edits` は `{file, line, col, endLine, endCol, newText}` の並びで、`[line:col, endLine:endCol)` を `newText` に置き換える（`file` は診断と同じファイル、列は文字数）。候補がなければ空。`sigil check` はファイルを書き換えない（提示のみ）。候補を出す診断は `EffectMissing`（`confirm`）・`EffectExtra`（`auto`） |
| `expected`・`actual` | 文字列／null | 期待したものと実際に書かれたもの。型の食い違いの主な経路では、`expected` は要求される型・`actual` は書かれた式の型。`EffectMissing`・`EffectExtra` では、`expected` は本体が起こす効果（推論）・`actual` は `effects` 節に書かれた効果（`effects` 節の書き方で、無ければ `none`）。他は null |
| `missingEffects`・`extraEffects` | 文字列の配列 | `EffectMissing` の書き漏れた効果、`EffectExtra` の余分な効果（原子の名前）。他は空 |
| `recipes` | 文字列の配列 | 関連するレシピ識別子（Issue #1264・U2-2。`recipe.<名前>`、昇順・重複なし）。対応が無い診断・読めないファイル（`read`）は空。対応は各レシピの `recipe.json` の `mistakes`（診断コード・`kind`、効果の誤りは書き漏れた効果）から生成した表で、そこに無い診断には結ばない。識別子は [recipes/README.md](recipes/README.md) の登録簿（`ids.json`）で `active` なもの。人間向けの `sigil check` 出力には出さない（`--json` だけ）。`format` は 1 のまま |

`code` 以降の欄は Issue #1254（U1-2）で足した（`recipes` は Issue #1264 で後から足した）。欄の追加なので `format` は 1 のまま。複数件になっても各診断が上の全欄を持つ（U1-4。`format` は 1 のまま）。同じ種別・位置・文面の診断は 1 件にまとめる。`sigil check` の人間向け出力は 1 診断 1 行（`ファイル:行:列: 文面`）。

### 検査の種類ごとの状態（`checks` の要素）

入力ファイルごとに 3 件、`TypeCheck`・`EffectCheck`・`ContractVerification` の順。

| 欄 | 型 | 意味 |
|---|---|---|
| `file` | 文字列 | 入力として渡したパス |
| `kind` | 文字列 | `TypeCheck`・`EffectCheck`・`ContractVerification`（ADR 0043 決定 3 の `CheckKind`） |
| `status` | 文字列 | `Passed`・`Failed`・`Unverified`、`ContractVerification` だけは `CounterExample`・`Stale` も（ADR 0043 決定 3、ADR 0094 決定 4 の語彙。`ContractVerification` の `Passed` が「証明済み」。`Stale` は検査中にソースが変わったときだけ） |
| `reason` | 文字列／null | `Unverified`・`Stale` のとき必須の理由。`ContractVerification` が集約の `CounterExample` のときも理由（件数の内訳）。`Stale` の理由は `Stale:` で始まる説明。それ以外は null |
| `diagnostic` | 整数／null | 結び付く診断の `diagnostics` の添字。無ければ null。複数診断のとき、`TypeCheck` は最初の型検査の誤り、`EffectCheck` は最初の効果の誤りを指す。誤りのある宣言の検査が終わっていないため、他方は `Unverified`（理由に失敗の種類）になる |

- `TypeCheck`・`EffectCheck` は**ファイルが通ったときだけ `Passed`**。失敗時は誤りの種類で分かる側だけが `Failed`、もう一方は完了していないので `Unverified`（理由付き）。字句・構文の失敗と読めないファイルは両方 `Unverified`。
- `ContractVerification` の `status` は、検査中にソースが変わったときだけ `Stale`（下の `contracts` の説明）。それ以外は `contracts`（下）の**集約**（ADR 0094 決定 3）。ファイルが通ったときだけ証明器にかける。全項目が `Passed` なら `Passed`、1 件でも `CounterExample` なら `CounterExample`、それ以外は `Unverified`（理由は件数の内訳。例: `契約を持つ項目 3 件: Passed 1・CounterExample 0・Unverified 2（未検証の内訳: OutOfScope 2）`）。**契約を持つ項目が 1 件も無い**ファイルは `Passed` にせず `Unverified`（理由は `NoContracts:` で始まる）。ファイルが型検査・効果検査を通らなかったときは証明器にかけず `Unverified`。文面は固定しない（分類は `contracts` の理由の先頭で読む）。

### 契約の項目別の結果（`contracts` の要素）

通ったファイルの、`requires` か `ensures` を持つ関数ごとに 1 件（宣言の順。`impl` の関数は `型.関数`）。通らなかったファイルの項目は出さない。型検査・効果検査の項目別の状態は持たない（ADR 0092 決定 1）。

| 欄 | 型 | 意味 |
|---|---|---|
| `file` | 文字列 | 入力として渡したパス |
| `item` | 文字列 | 関数名 |
| `status` | 文字列 | `Passed`（証明済み）・`CounterExample`・`Unverified`・`Stale`（下の説明） |
| `reason` | 文字列／null | `Unverified`・`Stale` のとき必須。`分類: 説明` の形で、`Stale` は `Stale: 説明`、`Unverified` の分類は `NoContracts`・`OutOfScope`・`Timeout`・`ResourceLimit`・`Incomplete`・`MayOverflow`・`VacuousRequires`・`ProverError`・`UnreproducedCandidate`・`CounterExampleTooLarge`。それ以外は null |
| `counter_example` | 文字列／null | `CounterExample` のとき `引数名=値, ...`（256 バイトまで。超えたら `Unverified`）。それ以外は null |
| `digest` | 文字列 | 検査したソース（証明器にかけた内容）のダイジェスト。`sha256:` と 64 桁の 16 進（既存の SHA-256 の実装。版の識別が目的） |
| `checked_at` | 整数／null | 検査の実行時刻（Unix 秒。取れなければ null） |

- `Passed` は証明器が `Proved` と判定した項目だけ（ADR 0094 決定 2 の 5 条件。意味は `docs/contract-prover-subset.md`）。対象外・時間切れ・示せない等はすべて `Unverified` で、契約の誤りを意味しない。契約は実行時にも検査され続け、静的証明で省かない。
- `CounterExample` は、証明核の反例を**評価器で実行して `ensures` 違反を再現できた**ものだけ（決定 4）。再現できない候補は `Unverified`（`UnreproducedCandidate`）。
- 証明の時間の上限は 1 項目あたり 5 秒（既定）。
- **`Stale`（ADR 0094 決定 4）**: `status` が `Stale` の項目は、検査したソースと結果を使う時点のソースが違う。`sigil check --json` は、検査のあとにファイルを読み直し、`digest` が違えば（読み直せなければ）そのファイルの項目をすべて `Stale`（理由は `Stale:` で始まる）にし、反例も証明済みも検査した版のものとして出さない。このときモジュール単位の `ContractVerification` も、項目の有無によらず `Stale`。**読み直しの時点**: 複数のファイルを渡したときも、読み直しは**そのファイルの検査（証明器にかける処理）の直後**にファイルごとに行う。すべての検査が終わってからまとめて読み直すのではない（後のファイルの検査に時間がかかっても、先のファイルの `Stale` の判定は検査の直後の内容で決まる）。

**読む側の照合（ADR 0094 決定 5 の補足）**: 結果を**保持して後で使う**読む側（IDE の画面が前回の結果を残す、拡張が結果を覚えておく、など）は、使う時点の現在のソースの `sha256:` ダイジェストと結果の `digest` を比べ、違えば `Stale` と表示することが**必須**（`check_status::is_stale`。同じ内容なら同じ `digest` で、判定も同じ。`checked_at` だけが違いうる）。要求ごとに検査して結果をその場で表示するだけで保存しない読む側は、照合を要しない（検査と表示のあいだの変化は、上の「検査のあとの読み直し」が `Stale` にする）。IDE サーバー（`GET /api/verification`）は後者で、`contracts` をコンパイラの出力のまま通し、導き直さない。IDE のクライアントは、結果を出したあとに入力を変えたら前回の結果に「陳腐化」の印を付ける（既存）。LSP の hover は、開いている文書の内容を証明器にかけて状態の行を出す（保存した内容と違うときは、反例を評価器で再現できないので `UnreproducedCandidate` の `Unverified` になる）。

### 契約を検査したファイルごとの版（`sources` の要素）

`file`（入力パス）・`digest`（上と同じ）・`checked_at`（上と同じ）。契約の項目が無いファイルも出す（`NoContracts` の結果の版が分かる）。通らなかったファイルは出さない。

### 項目の範囲と分類の境界

- 項目は `requires` か `ensures` を持つ関数。トップレベルの関数は証明器にかける。`requires` だけの関数は証明する `ensures` が無いので `Unverified`（`NoContracts`）。
- `impl`・`impl トレイト for 型` の関数は、契約があれば `型.関数` として項目に出し、`requires` だけでも `Unverified`（`OutOfScope`。段 2・3 では証明しない）。トレイト宣言側（本体なし）の契約は項目に出ない（実装側の項目で見る）。

## 変更の手順

欄の削除・改名・意味の変更は `format` を上げ、読み手（Atelier を含む）への移行を明記する。欄の追加は `format` を上げないが、本書と `tests/json_contract_997.rs` の表を同時に更新する（更新しないと試験が落ちる）。本書に無い欄を読み手が前提にしてはならない。
