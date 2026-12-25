# 0105: String テキスト操作 8 種（`split`・`contains`・`starts_with`・`ends_with`・`substring`・`replace`・`to_lower`・`to_upper`。Kagami 段 0a）

- **状態**: 提案（[Issue #1381](https://github.com/goodnasubi/sigil/issues/1381)、[PR #1382](https://github.com/goodnasubi/sigil/pull/1382)。typesafe-ai 正式判定（確率 0.92、confidence 0.88）により、本 PR に実装と同梱して仕様を記録する）
- **日付**: 2026-12-25（JST）
- **対象**: [Issue #1381](https://github.com/goodnasubi/sigil/issues/1381)、レーン D2（実装）・レーン E（本 ADR）
- **置き換え・補足の対象**: [ADR 0013](0013-termination-stdlib-and-function-values.md) 決定 2（標準ライブラリの一覧）および [ADR 0102](0102-stdlib-gaps-first-parts.md)（候補として留保していた `String` 操作）を補足する。ADR 0013 の「停止する取り出しを置かない」方針と [ADR 0055](0055-string-bytes-length-names.md) の長さの名前（`char_count`・`byte_len`）は**変えない**。元 ADR の本文は直さない。
- **関連**: [ADR 0002](0002-syntax-family.md)（同じ意味の書き方を 1 つにする）、[ADR 0023](0023-bytes-and-bitwise.md)（`Bytes.slice`・`Bytes.concat`）、[ADR 0104](0104-p7-kagami.md)（Kagami P7 の範囲と段割り）

## 背景

Kagami（`sigil-mirror-pane`）を Sigil 言語へ段階移行する計画の段 0（不足部品を Sigil 本体へ追加）の最初の小片 0a として、`String` の基本テキスト操作 8 種を標準ライブラリに追加する（[Issue #1381](https://github.com/goodnasubi/sigil/issues/1381)、typesafe-ai 正式判定で最初の小片に決定: 確率 0.95、confidence 0.94）。

従来の `String` には `concat`・`char_count`・`byte_len`・`trim`・`lines`・`parse_int`・`as_bytes`・比較程度しかなく、CSS/HTML 解釈を含む実用プログラムで頻用する部分検索・分割・部分文字列切り出し・置換・大小文字変換が手書きになっていた。手書きの代替は境界条件の誤りが型・契約検査に見えにくく、書き方も分岐する。

[ADR 0102](0102-stdlib-gaps-first-parts.md) では `contains`・`split`・`starts_with`・`replace`・`to_upper`・`substring` 等を候補として留保していた。今回の追加は ADR 0102 の実装方式（`std.core.string_text` に通常の Sigil 関数を置き lowering で結ぶ）を踏襲するだけでなく、空区切りでの分割、空パターンの置換、Unicode スカラー値単位の部分文字列、ASCII 限定の大小変換という新しい公開仕様を確定するため、PR #1382 の Codex Cloud レビュー指摘（inline comment 5052867513）を受けて本 ADR に仕様と根拠を記録する。

## 公開 API 一覧

追加する 8 操作はすべて `String` のメソッドとして提供し、効果は `none`、引数は借用で不変（元の文字列を変更せず新しい値を返す）とする。

| メソッド | シグネチャ | 効果 | 失敗の扱い |
| --- | --- | --- | --- |
| `contains` | `contains(self: &String, pat: &String) -> Bool` | `none` | 失敗しない |
| `starts_with` | `starts_with(self: &String, prefix: &String) -> Bool` | `none` | 失敗しない |
| `ends_with` | `ends_with(self: &String, suffix: &String) -> Bool` | `none` | 失敗しない |
| `split` | `split(self: &String, sep: &String) -> List<String>` | `none` | 失敗しない |
| `substring` | `substring(self: &String, start: Int, end: Int) -> Result<String, String>` | `none` | 範囲不正・範囲外は `Result.Err` |
| `replace` | `replace(self: &String, from: &String, to: &String) -> String` | `none` | 失敗しない |
| `to_lower` | `to_lower(self: &String) -> String` | `none` | 失敗しない |
| `to_upper` | `to_upper(self: &String) -> String` | `none` | 失敗しない |

割り当ての失敗は既存の `String` / `Bytes` 操作（`concat`・`trim` 等）と同じ経路であり、新しい失敗の種類は作らない。

## 選択肢と決定

評価軸: 検査を緩めない・既定拒否／隠れた異常停止を作らない（ADR 0013 決定 2）／同じ意図の書き方を 1 つに保つ（ADR 0002 規則 1）／既存標準ライブラリ（`Bytes.slice`・`String.char_count`・`String.concat`）との規約整合／全操作 `effects none`・借用引数で不変・全出力先（評価器・ネイティブ・JS・Wasm）で同一挙動。

### 決定 1: 検索 3 操作（`contains`・`starts_with`・`ends_with`）

- **決定**:
  - `contains(self: &String, pat: &String) -> Bool`: `self` に部分文字列 `pat` が含まれれば `true`、含まれなければ `false`。`pat` が空文字列 `""` なら `self` が空でも常に `true`。`pat` が `self` より長ければ `false`。
  - `starts_with(self: &String, prefix: &String) -> Bool`: `self` の先頭が `prefix` と一致すれば `true`。`prefix` が `""` なら常に `true`。`prefix` が `self` より長ければ `false`。
  - `ends_with(self: &String, suffix: &String) -> Bool`: `self` の末尾が `suffix` と一致すれば `true`。`suffix` が `""` なら常に `true`。`suffix` が `self` より長ければ `false`。
- **既存規約・UTF-8 との整合**: 妥当な UTF-8 文字列同士では UTF-8 の自己同期性によりバイト列の部分一致が常に Unicode スカラー値境界と一致する。失敗ケースが無く `Bool` を返す。

### 決定 2: `split` の分割規則と空区切り（`sep == ""`）

- **選択肢**:
  - (A) 非空の `sep` は左から非重複に分割し、空の `sep` は Unicode スカラー値 1 文字ずつの一覧を返す（空文字列 `""` は空の一覧 `[]`）。
  - (B) 空の `sep` のとき先頭と末尾にも `""` を挟む（例: `"ab".split(&"")` → `["", "a", "b", ""]`）。
  - (C) 空の `sep` を `Result.Err` にする、または `[self]` を返す。
- **決定**: **(A)** を採る。
  - `sep != ""`: 左から非重複に分割する（例: `"aaa".split(&"aa")` → `["", "a"]`）。見つからないときは `[self]`（`"".split(&",")` → `[""]`）。先頭・末尾・連続区切りは空文字列 `""` を保持する（例: `",a,,b,".split(&",")` → `["", "a", "", "b", ""]`）。分割結果を同じ `sep` で `join` すると元の文字列に一致する。
  - `sep == ""`: Unicode スカラー値 1 文字ずつの一覧を返す（例: `"aあ😀é".split(&"")` → `["a", "あ", "😀", "é"]`、`"".split(&"")` → `[]`）。先頭・末尾に余分な `""` が混ざらず、`join(&"")` で元の文字列に戻る。`Result` 化による呼び出し側の不要な失敗分岐も避けられる。

### 決定 3: `substring` のインデックス単位・区間・範囲外

- **選択肢**:
  - (A) Unicode スカラー値単位の半開区間 `[start, end)`、戻り値 `Result<String, String>`。`Bytes.slice` の規約に揃え、`start < 0 || start > end` は `Result.Err("範囲不正")`、`end > char_count`（または `start > char_count`）は `Result.Err("範囲外")`。
  - (B) バイト位置指定の半開区間 `[start, end)`。
  - (C) `(start, len)` 指定、または範囲外を自動クランプして `String` を返す。
- **決定**: **(A)** を採る。
  - 既存規約との整合: `String.char_count`（ADR 0055）と同じ Unicode スカラー値単位とし、区間指定とエラー体系は既存の `Bytes.slice(start: Int, end: Int) -> Result<Bytes, String>` と一致させる。
  - 安全性: マルチバイト文字の途中で切れないことを仕様上保証し、隠れた異常停止（panic）を置かない（ADR 0013 決定 2）。範囲外を黙ってクランプしないことで呼び出し元の境界誤りを検出可能にする。
  - 細部: `0 <= start <= char_count` かつ `start == end` のときは `Result.Ok("")`（`"".substring(0, 0)`・`"abcdef".substring(6, 6)` も `Result.Ok("")`）。`start == end` でも `start > char_count` なら `Result.Err("範囲外")`（例: `"aあ😀é".substring(5, 5)` → `Result.Err("範囲外")`）。

### 決定 4: `replace` の置換規則と空パターン（`from == ""`）

- **選択肢**:
  - (A) 非空の `from` は左から非重複に全置換し、空の `from` は無変更で `self` と同じ内容の新しい `String` を返す。
  - (B) 空の `from` のとき全文字境界に `to` を挿入する。
  - (C) 空の `from` を `Result.Err` にする。
- **決定**: **(A)** を採る。
  - `from != ""`: 左から非重複にすべて `to` へ置換する（例: `"aaa".replace(&"aa", &"b")` → `"ba"`）。`to` が `""` なら全削除。見つからないときは元の内容と等しい新しい `String` を返す。
  - `from == ""`: 無変更で `self` と同じ内容の新しい `String` を返す（`self` が `""` でも `""`）。空パターンでの無限ループや全文字境界への意図しない出力膨張を防ぎ、失敗しない全域関数（`-> String`）として安全に使える。

### 決定 5: `to_lower` / `to_upper` の変換対象範囲

- **選択肢**:
  - (A) ASCII 英字（`A`–`Z` ↔ `a`–`z`）のみを変換し、非 ASCII の Unicode 文字はそのまま保持する。
  - (B) Unicode Full Case Mapping（ロケール依存・1 対多変換を含む）。
- **決定**: **(A)** を採る。
  - CSS/HTML のタグ名・属性名・プロパティ名やプロトコル識別子の正規化では ASCII 限定の大小変換が仕様上求められ、ロケール非依存・決定的・バイト長不変である。
  - 巨大な Unicode 変換表をランタイムや生成 JS/Wasm に持ち込まず、`trust none` の純粋な Sigil 関数で 4 出力先（評価器・ネイティブ・JS・Wasm）の完全一致を保てる。
  - 非 ASCII 文字（日本語・アクセント付き文字 `É`/`é`・絵文字等）は変更しない。将来 Unicode 全般の大小変換が必要になった場合は、互換性を壊さない別名または別モジュールとして独立した ADR で検討する。

### 決定 6: 実装方式（ADR 0102 の踏襲）

- 新しい `Builtin` や契約ファイル（`src/ast.rs`・`src/ir.rs`）は追加せず、`std.core.string_text`（`targets bare, browser, server`、`trust none`）に通常の Sigil 関数として実装し、lowering（`src/lower/expr.rs`）から呼び出す。
- 組み込み表（`src/stdlib.rs`）に利用者向けシグネチャを登録し、API 索引（`docs/api-index/*`）と `llms-full.txt` を同期する。
- `src/stdlib/http_limits.sigil`（所有者承認必須）および `.github/CODEOWNERS` には触れない。

## 試験で固定した細部

`tests/string_ops_1381.rs` の 6 テストで以下を固定している。

1. **4 出力先の挙動一致**: 評価器（`sigil`）・ネイティブ（`sigil build`）・生成 JS（`--emit js`）・生成 Wasm（`--emit wasm`）のすべてで同一の期待出力を検証する。
2. **境界ケースの網羅**:
   - `contains` / `starts_with` / `ends_with`: 空対象、空パターン（常に `true`）、対象より長いパターン（`false`）、Unicode マルチバイト（`"aあ😀é"`）。
   - `split`: 通常分割、先頭・末尾・連続区切り（`",a,,b,"` → 5 要素、`join(&",")` で復元）、見つからない場合（`[self]`）、空文字列に対する非空区切り（`[""]`）、重複候補（`"aaa".split(&"aa")` → `["", "a"]`）、Unicode 区切り（`"あ・い・う"`）、空区切り（`"aあ😀é".split(&"")` → 4 要素、`"".split(&"")` → 0 要素）。
   - `substring`: 通常範囲、空区間（`start == end`、先頭・末尾・空文字列）、Unicode スカラー値境界（`"aあ😀é"` でマルチバイト途中で切れない）、範囲外（`Err("範囲外")`：`"".substring(0, 1)`・`uni.substring(0, 5)`・`uni.substring(5, 5)`）、負数・逆転範囲（`Err("範囲不正")`：`uni.substring(-1, 2)`・`uni.substring(3, 1)`）。
   - `replace`: 全置換、`to == ""` による全削除、非一致、左から非重複（`"aaa".replace(&"aa", &"b")` → `"ba"`）、`from == ""` で無変更（非空・空文字列とも）、Unicode 置換（`"あいうあい".replace(&"あい", &"😀")` → `"😀う😀"`）。
   - `to_lower` / `to_upper`: 英大小文字・数字・記号・日本語・`Éé`・`😀` の混在文字列で ASCII 英字のみ変換され非 ASCII が保持されること、空文字列の扱い。
   - 引数不変: 全操作の呼び出し後も元の `String` 変数が変化しないこと。
3. **効果と仕様出力**: 8 操作すべてを `effects none` の関数から呼べること、および `sigil spec --std --json` に 8 操作すべてが `effects: []` で掲載されること。
4. **不正呼び出しの拒否**: 引数型違い・引数数違い・`String` 以外の型での呼び出しが型検査で拒否されること。

## 影響

- `String` の公開 API に 8 操作が加わる（`src/stdlib.rs`・`src/stdlib/core_string_text.sigil`・`src/stdlib/embedded.rs`・`src/lower/expr.rs`・`docs/api-index/*`・`llms-full.txt`）。
- 既存の `String` 操作（`char_count`・`byte_len`・`concat` 等）や `Bytes.slice` の仕様は変更しない。
- 本 ADR は typesafe-ai 正式判定（確率 0.92、confidence 0.88）に基づき実装と同じ PR（#1382）に同梱した例外として `docs/decisions/README.md` に記録する。
