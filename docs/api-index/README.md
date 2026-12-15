# 標準ライブラリ API 索引

AI が標準ライブラリの名前・型・効果を**探して引く**ための索引です（ロードマップ U2、Issue #1260・#1266）。手書きの写しは持たず、**処理系の組み込み表（`src/stdlib.rs`、利用側が書く名前・型・効果）と `sigil spec --std --json`（埋め込み実装）からの生成物**です。

| ファイル | 内容 |
|---|---|
| [std-index.json](std-index.json) | 機械向け。`surface`（利用側が書く名前を利用側の型・効果で引く）と `items`（埋め込み実装の公開項目）。形式は下 |
| [std-index.md](std-index.md) | 人・AI が読む版。先頭の表が利用側が書く名前、後ろがモジュールごとの実装 |
| [gaps.md](gaps.md) | **残る欠けの一覧と件数の内訳**（下）。生成物 |
| [surface-names.tsv](surface-names.tsv) | 欠けの材料。処理系の組み込み表（`src/stdlib.rs`）から出した「利用側が書く名前」の一覧。生成物 |

試験: `tests/api_index_1260.rs`（鮮度）・`tests/api_index_1266.rs`（代表名の引き・件数・壊すと落ちる）。

再生成: `cargo build` のあと `python3 scripts/api-index.py gen`。`surface-names.tsv` は `UPDATE_API_INDEX=1 cargo test --test api_index_1260`（処理系の組み込み表を変えたときだけ）。古くなると試験 `tests/api_index_1260.rs` が落ちる（`python3 scripts/api-index.py check`）。

## 引き方

- 利用側が書く名前で引く（まずこれ）: `python3 scripts/api-index.py find String.trim`（`console.log`・`fs.read`・`List.sum`・`Option.unwrap_or`・`env.args` など。表の名前は `std-index.json` の `surface[].name`。メソッドは `型.メソッド`、名前空間の関数は `ns.fn`）。利用側の型のシグネチャと効果が出る。**正本は組み込み表**。
- 実装の項目で引く: `std-index.json` の `items[].name`（メソッドは `型.メソッド` の形）。`namespace` はモジュール名の最後の部分（`std.os.console` なら `console`）。
- 効果で引く: 利用側の効果は `surface[].effects`（**文字列**。`none`・`console`・`fs.read`・`of(f)` など。カンマで区切って複数を書くこともある）。実装の項目 `items[].effects` は**配列**（型が違う）。いずれも、空でない（`none` でない）項目は、その効果を宣言した関数からしか呼べない。
- `internal_types` が真の項目は、シグネチャに埋め込み実装の内部表現（`Addr`）を含む。**利用側が書く型ではない**。利用側のシグネチャは `surface[]`（処理系の組み込み表が正本）にある。gaps.md の表は、そのうち実装に結べないもの・内部表現だけのものの写し（生成物）。

`std-index.json` の形式（`format` は 1。U2-3 の `surface` 系は欄の追加）:

| 欄 | 内容 |
|---|---|
| `format`・`source`・`count` | 形式の版・生成元（`sigil spec --std --json`）・項目数 |
| `surface_source`・`surface_count` | `surface` の生成元（組み込み表）・利用側が書く名前の件数 |
| `surface[].name`・`kind` | 利用側が書く名前（`型.メソッド`・`ns.fn`・自由関数・型名）・種別（`type`・`free`・`ns`・`method`） |
| `surface[].signature` | 文字列。利用側の型のシグネチャ（`kind` が `type` の項目には無い）。**組み込み表が正本** |
| `surface[].effects` | **文字列**（`none`・`console`・`fs.read`・`of(f)` など。`kind` が `type` の項目には無い）。`items[].effects` が配列なのと型が違う。配列化は `format` を上げる機会の検討事項で、U3-1 では変えない（欄の型を変えると既存の読み手を壊す）。型の違いはこの表に明記した |
| `surface[].type_params` | 整数。`kind` が `type` の項目だけ。型引数の数 |
| `surface[].embedded` | 対応する埋め込み実装（`module`・`kind`・`name`・`line`・`internal_types`）。処理系の内蔵で実装が無ければ空 |
| `items[].module`・`namespace`・`kind`・`name`・`line` | 属するモジュール・名前空間・種別（`fn`・`method`・`struct`・`enum`）・名前・埋め込みソースの行 |
| `items[].signature`・`effects`・`intent`・`internal_types` | `fn`・`method` のみ。シグネチャ（`&` は借用、`&mut` は書き換えの借用）・効果の配列・意図・内部表現を含むか |
| `items[].opaque`・`fields` | `struct` のみ。中身を見せない型か・欄 |
| `items[].variants` | `enum` のみ。バリアント |

## 欠けの記録（U2-3 で解消済み・残る分）

U2-1 では、利用側が書く名前 459 件のうち 65 件が索引に全く無く、31 件が内部表現（`Addr`）でしか載らなかった。U2-3（Issue #1266）で、**利用側が書く名前は全て `surface[]` から利用側の型・効果で引ける**ようにした（`spec --std --json` 自体の出力は変えず、組み込み表を正本とする生成経路を足した。決定は [ADR 0019](../decisions/0019-m6-machine-spec-and-language-server.md) の追記）。穴の順位と、次に足す部品の仕様判断は [stdlib-gaps-inventory.md](../stdlib-gaps-inventory.md)（[ADR 0102](../decisions/0102-stdlib-gaps-first-parts.md)）。件数の内訳と残る欠けは [gaps.md](gaps.md)（生成物、件数は試験で実物と一致を固定）。

- **正本の分担**: 利用側の名前・シグネチャ・効果は処理系の組み込み表（`src/stdlib.rs`）。実装の存在・行番号・`Addr` のシグネチャは埋め込み標準モジュール（`spec --std`）。`embedded` は両者を名前の一致で結ぶ。
- **実装はあるが利用側が書く名前ではないもの**: 記憶域・スケジューラ・入出力ループなどの内部関数。意図的に利用側の索引に載せない（`items[]` には残る）。理由と一覧は gaps.md。
- **そもそも標準に無いもの**（U3 の範囲。無いことの記録）: `String` への `+`（`OperandTypes`。連結は `String.concat`）、`Option.unwrap`（`NoSuchMember`）、`String.len`（文字数は `char_count`、バイト数は `byte_len`）。いずれも `sigil check` で実際に落ちることを確かめた（2026-12-15）。回避の書き方は [recipe.join-text](../recipes/join-text/recipe.md) と [recipe.stdin-sum](../recipes/stdin-sum/recipe.md)。標準ライブラリの部品の追加はここでは直さない。なお `Int` から `String` への変換は U3-2（Issue #1270）で `Int.to_string` として、`String` どうしの連結は U3-3（Issue #1272）で `String.concat` として、文字列の一覧の連結は U3-4（Issue #1274）で `List<String>` の `join` として入った（いずれも `surface` で引ける。[recipe.join-text](../recipes/join-text/recipe.md)）。

「載る」の判定は、組み込み表の 1 行につき `surface[]` に 1 項目あること。実装との対応（`embedded`）は名前の一致で、シグネチャの一致は見ません（実装は `Addr` で書かれていて一致しない。gaps.md に規則を生成している）。

## 範囲外

- 診断から索引への導線は後段（診断からレシピへの導線は U2-2 で入った。[recipes/README.md](../recipes/README.md)）。
- `spec --std` 自体の出力は変えない（U2-3 の決定。利用側の型の出力は索引の生成経路で足した）。LSP への反映は含めない。
- 標準ライブラリの部品の追加（U3）・レシピの追加は含めない。
