# 標準ライブラリ API 索引

AI が標準ライブラリの名前・型・効果を**探して引く**ための索引です（ロードマップ U2、Issue #1260）。手書きの写しは持たず、**`sigil spec --std --json` からの生成物**です。

| ファイル | 内容 |
|---|---|
| [std-index.json](std-index.json) | 機械向け。公開（`pub`）の関数・メソッド・構造体・列挙型を、モジュール・名前空間・名前・シグネチャ・効果・意図で引ける形にしたもの。形式は下 |
| [std-index.md](std-index.md) | 人・AI が読む版。モジュールごとの表 |
| [gaps.md](gaps.md) | **索引の欠けの一覧**（下）。生成物 |
| [surface-names.tsv](surface-names.tsv) | 欠けの材料。処理系の組み込み表（`src/stdlib.rs`）から出した「利用側が書く名前」の一覧。生成物 |

再生成: `cargo build` のあと `python3 scripts/api-index.py gen`。`surface-names.tsv` は `UPDATE_API_INDEX=1 cargo test --test api_index_1260`（処理系の組み込み表を変えたときだけ）。古くなると試験 `tests/api_index_1260.rs` が落ちる（`python3 scripts/api-index.py check`）。

## 引き方

- 名前で引く: `std-index.json` の `items[].name`（メソッドは `型.メソッド` の形）。`namespace` はモジュール名の最後の部分（`std.os.console` なら `console`）。
- 効果で引く: `effects` が空でない項目は、その効果を宣言した関数からしか呼べない。
- `internal_types` が真の項目は、シグネチャに埋め込み実装の内部表現（`Addr`）を含む。**利用側が書く型ではない**。利用側のシグネチャは [gaps.md](gaps.md) の表（処理系の組み込み表）にある。

`std-index.json` の形式（`format` は 1）:

| 欄 | 内容 |
|---|---|
| `format`・`source`・`count` | 形式の版・生成元（`sigil spec --std --json`）・項目数 |
| `items[].module`・`namespace`・`kind`・`name`・`line` | 属するモジュール・名前空間・種別（`fn`・`method`・`struct`・`enum`）・名前・埋め込みソースの行 |
| `items[].signature`・`effects`・`intent`・`internal_types` | `fn`・`method` のみ。シグネチャ（`&` は借用、`&mut` は書き換えの借用）・効果の配列・意図・内部表現を含むか |
| `items[].opaque`・`fields` | `struct` のみ。中身を見せない型か・欄 |
| `items[].variants` | `enum` のみ。バリアント |

## 欠け（索引に無いもの）の記録

`spec --std` が出すのは、処理系に**埋め込んだ標準モジュールの実装**（Sigil のソース）の仕様で、利用側が書く名前（`console.log`・`s.trim()`・`env.args()`）の全てを、利用側の型で出すわけではありません。無いものをあるように書かないため、次を [gaps.md](gaps.md) に生成して記録します（件数の内訳は gaps.md の冒頭）。

- **索引に全く無いもの**: 例 `Int`・`List`・`Option`・`Result` のメソッドの多く、`Path.new`、`env.args`、`process.exit`、`Bytes.new`・`Bytes.to_string_utf8` など。`spec --std` に現れないため、シグネチャと効果は処理系の組み込み表が正本で、gaps.md の表に写している。
- **内部表現（`Addr`）でしか載らないもの**: 例 `String.trim`・`String.parse_int`・`console.log`・`fs.read`。索引には載るが、シグネチャが `Addr` で、利用側の型と違う。
- **そもそも標準に無いもの**（gaps.md には出ない。無いことの記録）: `String` どうしの連結（`+` は `OperandTypes`、`concat` は `NoSuchMember`）、`Int` から `String` への変換（`to_string` は `NoSuchMember`）、`Option.unwrap`（`NoSuchMember`）、`String.len`（文字数は `char_count`、バイト数は `byte_len`）。いずれも `sigil check` で実際に落ちることを確かめた（2026-12-15）。AI 実測の現状値で幻覚として繰り返し出た名前。回避の書き方は [recipe.join-text](../recipes/join-text/recipe.md) と [recipe.stdin-sum](../recipes/stdin-sum/recipe.md)。標準ライブラリの部品の追加は U3 の範囲で、ここでは直さない。

「載る」の判定は名前の一致までで、シグネチャの一致は見ません（gaps.md の冒頭に判定規則を書いている）。

## 範囲外

- 診断から索引への導線は後段（診断からレシピへの導線は U2-2 で入った。[recipes/README.md](../recipes/README.md)）。
- `spec --std` 自体の出力の変更（利用側の型での出力、組み込み表の出力）は、この段に含めない。欠けの解消はその後の段で扱う。
