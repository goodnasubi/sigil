# 0106: Float 操作 8 種（`floor`・`ceil`・`round`・`min`・`max`・`abs`・`to_string`・`String.parse_float`。Kagami 段 0b）

- **状態**: 提案（[Issue #1383](https://github.com/goodnasubi/sigil/issues/1383)。レビューは Codex Cloud。本 ADR は Float 操作の実装（PR #1385）に先立って、決めた仕様を記録する。AGENTS.md の「ADR の PR は ADR だけにする」に従い実装とは別の PR にした）
- **日付**: 2026-12-25（JST）
- **対象**: [Issue #1383](https://github.com/goodnasubi/sigil/issues/1383)、レーン D2（実装）・レーン E（本 ADR）
- **置き換え・補足の対象**: [ADR 0013](0013-termination-stdlib-and-function-values.md) 決定 2（標準ライブラリの一覧）を補足する。[ADR 0011](0011-float-semantics.md)（`Float` は IEEE 754 binary64、NaN・無限大を許す）は**変えない**。元 ADR の本文は直さない。
- **関連**: [ADR 0102](0102-stdlib-gaps-first-parts.md)（`Int.to_string`・`String.concat`。同じ実装方式）、[ADR 0105](0105-string-ops-stage0a.md)（段 0a の `String` 操作。同じ形式）、[ADR 0104](0104-p7-kagami.md)（Kagami の段割り）

## 背景

Kagami（`sigil-mirror-pane`）の Sigil 化の段 0（不足部品の追加）の 2 つ目の小片 0b として、`Float` の基本操作 8 種を標準ライブラリに足す。従来の `Float` には `to_bits`・`from_bits`・`to_float`・`to_int` と四則・比較しか無く、CSS の数値（長さ・色・割合）の丸め・比較・文字列化・読み取りが手書きになっていた。`Float` の文字列化と読み取りは、浮動小数の丸めの細部（最短の往復表記、最近接偶数丸め）を誤りやすく、出力先ごとに食い違いやすい。

## 実装方式（決定 0）

すべて**普通の Sigil の関数**（`std.core.float_ops`、`src/stdlib/core_float_ops.sigil`）として書き、lowering が呼び出しに直す（ADR 0102 と同じ。新しい組み込みを足さない）。`Float.to_bits`・`Float.from_bits` と整数演算だけで計算するので、評価器・ネイティブ・JS・Wasm のどれでも同じ関数の意味になる（評価器とネイティブに付随変更を入れていない）。余りの `std.core.float`（暗黙に結ばない）とは別のモジュールにした。

## 公開 API 一覧

すべて効果 `none`、引数は変えない。失敗しない（`parse_float` だけ `Result`）。

| 呼び方 | シグネチャ | 失敗の扱い |
| --- | --- | --- |
| `x.floor()` / `x.ceil()` / `x.round()` | `(self: Float) -> Float` | 失敗しない |
| `x.min(y)` / `x.max(y)` | `(self: Float, other: Float) -> Float` | 失敗しない |
| `x.abs()` | `(self: Float) -> Float` | 失敗しない |
| `x.to_string()` | `(self: Float) -> String` | 失敗しない |
| `s.parse_float()` | `(self: &String) -> Result<Float, ParseError>` | 空・不正書式・範囲外は `Err` |

「parse」は、既存の `String.parse_int` と対称にするため `String` を受け手とする `parse_float` とした（`Float.parse` ではない）。

## 決定

### 決定 1: `floor`・`ceil`・`round`

- 戻り値は `Float`（`Int` ではない）。NaN・±無限大・非有限の入力も扱え、Kagami の座標計算で丸めたあとにも `Float` として使えるため。`Int` が要るときは既存の `to_int(x)`（`Option<Int>`）と組み合わせる。
- NaN・±無限大・±0・|x| ≥ 2^52（すでに整数）はそのまま返す。
- 符号付きゼロ: `floor` は結果が 0 になるとき入力が正なら +0（`floor(0.5) = 0.0`）、負は -1。`ceil` は入力が (-1, 0) なら -0（`ceil(-0.5) = -0.0`）、(0, 1] は 1。`round` は結果が 0 になるとき入力の符号を保つ（`round(-0.4) = -0.0`）。
- `round` は「0.5 は 0 から遠い方へ」（Rust の `f64::round`、C の `round` と同じ。`round(2.5) = 3.0`、`round(-2.5) = -3.0`）。最近接偶数丸めにはしない（JS の `Math.round` は 0.5 を +∞ 側へ丸めるため `-2.5` で異なる。正負で対称になる「0 から遠い方」を採った）。`0.49999999999999994` は 0（`x + 0.5` の誤差で 1 にしない）。
- ビット列の操作（指数部から小数部のビット数を出し、マスクして切り捨て・繰り上げ）で厳密に計算する。

### 決定 2: `min`・`max`

- どちらかが NaN なら **NaN を返す**（欠損が黙って消えない。ADR 0011 の「NaN は伝わる」に合わせる）。
- `-0.0` は `+0.0` より小さいものとして扱う（`min(-0.0, 0.0) = -0.0`、`max(-0.0, 0.0) = 0.0`）。IEEE 754-2019 の `minimum`・`maximum` と同じ。
- ±無限大は通常の大小で扱う。

### 決定 3: `abs`

符号ビットを落とす。`abs(-0.0) = 0.0`、`abs(NaN)` は NaN のまま、`abs(-inf) = inf`。

### 決定 4: `to_string`

- **往復する最短の 10 進**（`to_string` の結果を `parse_float` で読み戻すと、元のビット列に戻る。NaN を除く）。最短の桁数のうち、正確な値に最も近いもの（ちょうど真ん中なら末尾の桁が偶数）を選ぶ。
- 表記は評価器の `console.log` による `Float` の表示と同じ: 指数表記を使わない（`1e21` は `1000000000000000000000.0`、`5e-324` は `0.000…5`）、整数値には `.0` を付ける、`NaN`・`inf`・`-inf`、負のゼロは `-0.0`。これにより既存の表示と食い違わず、4 出力先でも同じ文字列になる。
- 算術は整数列と桁の配列だけ（正確な 10 進展開と、丸めの区間 [x−半 ulp, x+半 ulp] の端との比較）で行い、浮動小数の演算の誤差を含まない。

### 決定 5: `parse_float`

- 受け付ける書式: `[+-]?`（符号）の後に、`数字+ ( . 数字* )?`・`. 数字+` のいずれか、省略可の指数部 `[eE][+-]?数字+`。または大文字小文字を問わない `nan`・`inf`・`infinity`（符号付き可）。空白・桁区切り `_`・16 進・前後の余分な文字は受け付けない。
- 10 進を**正確に**読み、**最近接偶数丸め**で binary64 にする（JSON の数の読み取りと同じ方式。ただし JSON の文法と違い `+1`・`.5`・`1.` は受け付ける。Rust の `str::parse::<f64>` と同じ書式）。
- 失敗: 空文字列・不正書式・**範囲外（有限の最大値を丸めて超える値）は `Err(ParseError)`**（`inf` に黙ってならない）。0 に近すぎる値（アンダーフロー）は `Err` にせず、正しく丸めた ±0 または非正規数にする（`1e-400 → 0.0`、`-1e-400 → -0.0`）。`nan`・`inf` の明示の綴りは受け付けるので、`to_string` → `parse_float` が NaN・±無限大も往復する。
- `ParseError` は `parse_int` と同じ型で、中身を持たない。

## 試験

`tests/float_ops_1383.rs`: 評価器・ネイティブ・`--emit js`・`--emit wasm` の 4 出力先で、NaN・±無限大・±0・整数境界とその前後（2^52 など）・非正規数・最大値・2 の冪の前後・固定種の乱数 70 件、`min`/`max` の特殊値の総当たり、`parse_float` の 90 件超の入力（空・不正・境界・過大・過小）、`to_string` → `parse_float` の往復を、Rust の `f64` から作った期待値と照合する。`effects none` の関数から呼べること、`spec --std --json` の項目、型・個数の誤りの拒否も固定する。

## 範囲外として記録する不具合

SIR の検証が、`while a < b && x.get(i).unwrap_or(0) == 0` のように、短絡の `&&` の右辺に `Option` を返すメソッドの呼び出しを置いた関数（JS・Wasm 出力）を「二重破棄」と誤って拒否する（評価器・ネイティブは通る）。本実装では `byte_at` 関数を挟んで回避した。本 PR では直さない。
