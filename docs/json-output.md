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
- **`struct`**: `generics`（配列）、`fields`（配列。各要素は `name`・`type`）。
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

## `sigil check --json`

`sigil check [--json] [--root <根>] [--trust-base <モジュール>]... <ファイル>...`。終了コードは `--json` の有無によらず、全て通れば 0、診断があれば 1（使い方の誤り、例えば引数不足は 2）。

| 欄 | 型 | 意味 |
|---|---|---|
| `format` | 整数 | 形式の版（`1`） |
| `ok` | 真偽値 | 全てのファイルが通ったとき真 |
| `diagnostics` | 配列 | 診断。ファイルごとに最大 1 件（最初の誤りで止まる）。通れば空 |
| `checks` | 配列 | 検査の種類ごとの状態（Issue #995 で追加。`format` は 1 のまま） |

### 診断（`diagnostics` の要素）

| 欄 | 型 | 意味 |
|---|---|---|
| `file` | 文字列 | 誤りのあるファイル（`use` で辿った別のモジュールのこともある） |
| `kind` | 文字列 | `ErrorKind` の変種の名前（例 `TypeMismatch`・`Tab`・`Unexpected`・`EffectMissing`・`OfNotParam`・`ReadError`）。変種は増えうる。読み手は知らない `kind` を「その他の誤り」として扱う |
| `phase` | 文字列 | `lex`・`syntax`・`check`、読めないファイルは `read`（`fmt` は `sigil fmt` 側のため check では出ない） |
| `line`・`col` | 整数（`read` は null） | 位置（1 始まり） |
| `message` | 文字列 | 日本語の説明 |

### 検査の種類ごとの状態（`checks` の要素）

入力ファイルごとに 3 件、`TypeCheck`・`EffectCheck`・`ContractVerification` の順。

| 欄 | 型 | 意味 |
|---|---|---|
| `file` | 文字列 | 入力として渡したパス |
| `kind` | 文字列 | `TypeCheck`・`EffectCheck`・`ContractVerification`（ADR 0043 決定 3 の `CheckKind`） |
| `status` | 文字列 | `Passed`・`Failed`・`Unverified`（ADR 0043 決定 3 の語彙の一部。証明済みを表す値は無い） |
| `reason` | 文字列／null | `Unverified` のとき必須の理由。それ以外は null |
| `diagnostic` | 整数／null | 結び付く診断の `diagnostics` の添字。無ければ null |

- `TypeCheck`・`EffectCheck` は**ファイルが通ったときだけ `Passed`**。失敗時は誤りの種類で分かる側だけが `Failed`、もう一方は完了していないので `Unverified`（理由付き）。字句・構文の失敗と読めないファイルは両方 `Unverified`。
- `ContractVerification` は静的証明器が無い間、**常に `Unverified`**（理由は `CONTRACT_REASON` の文面。要旨は「契約の静的証明器が無いため未検証。契約は実行時に検査される」。文面そのものは固定しない）。

## 変更の手順

欄の削除・改名・意味の変更は `format` を上げ、読み手（Atelier を含む）への移行を明記する。欄の追加は `format` を上げないが、本書と `tests/json_contract_997.rs` の表を同時に更新する（更新しないと試験が落ちる）。本書に無い欄を読み手が前提にしてはならない。
