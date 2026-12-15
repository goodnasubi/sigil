# 0102: 標準ライブラリの穴埋めの最初の部品（`Int.to_string`・`String.concat`・`join`。U3-1）

- **状態**: 提案（[Issue #1268](https://github.com/goodnasubi/sigil/issues/1268)。typesafe-ai 正式判定は**未実施**: この実装環境に `TYPESAFE_API_KEY` が無く、AGENTS.md の「キーが無い環境」の規則に従い、入力を [records/](records/typesafe-u3-1-stdlib-gaps-20261215-input.json) に保存して所有者・見張りへ報告する。判定が下と食い違えば、決定を覆す。実装は別段 U3-2 以降）
- **日付**: 2026-12-15（JST）
- **対象**: [Issue #1268](https://github.com/goodnasubi/sigil/issues/1268)、レーン D2
- **置き換え・補足の対象**: [ADR 0013](0013-termination-stdlib-and-function-values.md) 決定 2（標準ライブラリの一覧）に部品を足す補足。0013 の「停止する取り出しを置かない」と [ADR 0055](0055-string-bytes-length-names.md) の長さの名前は**変えない**。0013・0055 の本文は直さない。
- **関連**: [docs/stdlib-gaps-inventory.md](../stdlib-gaps-inventory.md)（棚卸しと順位、根拠）、[ADR 0012](0012-ownership-check-and-stdlib.md)（`Displayable`・借用の規則）、[ADR 0023](0023-bytes-and-bitwise.md)（`Bytes.concat`）、[ADR 0002](0002-syntax-family.md)（同じ意味の書き方を 1 つにする）

## 背景

U0 の実測（公開課題 9 試行）で、AI が `Int.to_string`・`String.concat`・`+`・`join`・`Option.unwrap`・`String.len` を繰り返し書き、唯一 `gave_up` になった S3 は連結と整数の文字列化の手段を見つけられなかった。これらは標準に無い（`sigil check` で確認）。回避策（`Bytes` 経由・桁の手書き）はあるが、整数の文字列化は手書きの論理で間違いが検査に見えない。棚卸しで順位を付けた（[inventory](../stdlib-gaps-inventory.md)）。

ADR 0013 は M3 の最小の一覧を決める際、`String` の操作を広く足す案（`concat`・`split` など）を採らなかった。その判断の根拠は「一般に知られている傾向に基づく定性的な判断で、この言語で計測した結果ではない」（0012 末尾）で、今回は U0 の実測という新しい材料がある。**広く足すのではなく、記録に名前が出た最小の部品だけを、既存の規則に合わせて足す**。

## 選択肢と決定

評価軸: 検査を緩めない・既定拒否／同じ意図の書き方を 1 つに保つ（ADR 0002）／隠れた停止を作らない（ADR 0013）／AI が最短で安全に書ける形／効果は `none`。

### 決定 1: `Int.to_string` を足す

- 形: `to_string(self: Int) -> String`、効果 `none`（`Int.rotl` と同じく `self` を値で受ける）。
- 意味: 10 進（ASCII の数字）。負数は先頭に `-`。`Int.min_value()` を含む全ての `Int` で正しい文字列を返す（桁あふれなし）。**失敗しない**（異常停止も `Result` も無い）。`console.log(&n)` が出す表記（ADR 0012 の `Displayable`）と同じ文字列。
- 採らない案: ①汎用の `display<T: Displayable>(&T) -> String`（現状 `ui.display` が `targets browser` だけにある。名前空間と効果の整理が別の決定になり、U0 で出た名前 `to_string` とも離れる）、②足さない（桁の手書きが残る）。①は将来、汎用化が要るときに別 ADR で扱う。
- `Float`・`Bool` の文字列化は含めない（`Float` の表示の形式は未決。候補で記録のみ）。

### 決定 2: `String.concat` を足す。`+` は足さない

- 形: `concat(self: &String, other: &String) -> String`、効果 `none`。`Bytes.concat`（ADR 0023）と同じ名前・同じ形。新しい文字列を返し、引数は変えない。
- 意味: `self` の直後に `other` を続けた新しい文字列（UTF-8 の連結は妥当性を保つ）。**失敗しない**。割り当ての失敗は、既存の文字列を作る操作（`trim` など）と同じ扱いで、新しい失敗の種類は作らない（U3-3 の実装で既存の扱いと同じことを試験で確かめる）。
- `+` を `String` に使えるようにするのは、`+` が `Numeric` だけに使える型規則（`OperandTypes`）の変更で、言語仕様の変更。本段・U3 の範囲外。`push_str`・`append`（破壊的な追加）も足さない（書き方を 1 つに保つ）。

### 決定 3: `List<String>` の `join` を足す（U3-3 の後）

- 形: `join(self: &List<String>, sep: &String) -> String`、効果 `none`。空の一覧は空文字列、要素 1 つは区切りなし。**失敗しない**。
- 実装可能性: `List<String>` だけに付く `impl` を組み込み表で書けるかは U3-4 で確かめる。書けなければ、同じ意味の `String` 側の関数（区切りを `self` とする形）に形だけ改める（名前・意味・効果・失敗しないことは変えない）。この変更は U3-4 の PR で理由とともに ADR に追記する。

### 決定 4: `Option.unwrap`・`Result.unwrap`・`expect` は足さない

ADR 0013 決定 2 を維持する。理由は 0013 のとおり（`match`・`unwrap_or` と 2 つ目の書き方になる／本体に隠れた停止が仕様に現れない）。U0 に名前が出たのは、AI が他言語の習慣で書くため。今回の記録に、この判断を覆す材料（`match` では書けない・著しく長くなる場面）は無い。誘導（診断・レシピ）は U1・U2 の領域で本段の範囲外。

### 決定 5: `String.len` の別名は足さない

ADR 0055 を維持する。`len` は文字数かバイト数かが読み手に曖昧になるため `char_count`・`byte_len` に分けた経緯がある。現行の診断は両方の名前を示している。

## 影響

- 本 ADR は決定だけで、`src/stdlib.rs`・`sigil spec`・検査・拒否の範囲は変えない。実装は U3-2（決定 1）→ U3-3（決定 2）→ U3-4（決定 3）→ U3-5（再測定）の順に、各段が「部品＋組み込み表＋索引の再生成＋レシピ＋試験」の組で行う。
- 各段の PR で、組み込み表の追加（D2）、`docs/api-index/surface-names.tsv` の再生成、`gaps.md` の「そもそも標準に無いもの」の更新を行う。
- 決定 4・5 は現状維持。順位 6 以降と候補は U3-5 の再測定で再評価する。

## typesafe-ai 正式判定

未実施（上の状態の注記のとおり）。入力: [records/typesafe-u3-1-stdlib-gaps-20261215-input.json](records/typesafe-u3-1-stdlib-gaps-20261215-input.json)（問い 5 つ: 整数の文字列化・連結・join・unwrap・`String.len`）。キーのある環境で実行し、応答を同名の `-output.json` で保存する。暫定案（本 ADR の各決定）と食い違った問いは、ここに追記して決め直す。
