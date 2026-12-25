# 0107: 文字列キーの対応表 `Map<V>` と文字列の集合 `Set`（Kagami 段 0d）

- **状態**: 提案（[Issue #1392](https://github.com/goodnasubi/sigil/issues/1392)。レビューは Codex Cloud。本 ADR は実装 PR に先立って、決めた仕様を記録する。AGENTS.md の「ADR の PR は ADR だけにする」に従い実装とは別の PR にした）
- **日付**: 2026-12-25（JST）
- **対象**: [Issue #1392](https://github.com/goodnasubi/sigil/issues/1392)、レーン D2（実装）・レーン E（本 ADR）
- **置き換え・補足の対象**: [ADR 0013](0013-termination-stdlib-and-function-values.md) 決定 2（標準ライブラリの一覧。`Set`・`Map` を一覧に入れず予約名に残した判断）を補足する。[ADR 0012](0012-ownership-check-and-stdlib.md) 決定 5（標準の前置きの型の予約名）の `Set`・`Map` を、中身を持つ型にする。元 ADR の本文は直さない。
- **関連**: [ADR 0102](0102-stdlib-gaps-first-parts.md)・[ADR 0105](0105-string-ops-stage0a.md)・[ADR 0106](0106-float-ops-stage0b.md)（同じ「普通の Sigil で書く」方式）、[ADR 0024](0024-crypto-primitives.md) の `Secret`（埋め込みモジュールの構造体を標準の型として見せる作法）、[ADR 0025](0025-runtime-replacement.md) 決定 1（将来の `Map<K, V>`。下記）

## 背景

Kagami（`sigil-mirror-pane`）の Sigil 化の段 0（不足部品の追加）の 4 つ目の小片 0d。CSS 宣言・HTML 属性・配置計算では、キーによる引きと重複の除去が頻出するが、Sigil には `Map` と `Set` に当たる部品が無く、`List` の線形探索と手書きの重複管理で代替するしかなかった。`Set`・`Map` は ADR 0012 決定 5 で予約名として置かれ、ADR 0013 で一覧に入れず「型として使う宣言はエラー」とされてきた。

## 実装方式（決定 0）

組み込みの処理は足さず、**埋め込みモジュール `std.core.map`（`src/stdlib/core_map.sigil`）の普通の Sigil の構造体**として書く。`Secret`・`Sha256` と同じ作法で、検査器には標準の型（`OPAQUE_TYPES`。`Map` は型引数 1 つ、`Set` は 0 個）と表のメソッド（`IMPLS`）として見せ、実体は同名の構造体が持つ。メソッドは `impl` の本体として書かれ、lowering・評価器・ネイティブ・JS・Wasm の既存の経路をそのまま通る（評価器とネイティブに付随変更を入れない）。処理系側の変更は、予約名 `Map`・`Set` を `std.core.map` 自身の型の宣言に限って許すことと、lowering の「`Map`・`Set` は SIR の対象外」の拒否を外すことだけである。

## 決定

### 決定 1: 型

- `Map<V>`: **キーは `String` 固定**、値の型 `V` は任意（型引数は値の 1 つだけ）。キーの型を型引数にしない（`Map<K, V>` にしない）。キー型を広げる（`Int` など）のは、等価性・ハッシュの設計が要るため別の決定にする。
- `Set`: **要素は `String` 固定**（型引数なし）。`Set<Int>` などは作れない。
- 旧来の形（`Set<T>`・`Map<K, V>`・`Map`（型引数なし））は、型引数の数が合わず従来どおり検査で拒否される。
- ADR 0025 決定 1 は将来の `Map<K, V>`（オープンアドレス法のハッシュ表、`std.core` の構造体）を素描しているが、`src/stdlib/core_sigil.rs` に構文の試験用に置かれているだけで、型としては登録されていない。本 ADR の `Map<V>` はそれとは別の、キーを文字列に限った最小の部品で、ハッシュ表の `Map<K, V>` が実装される段でその設計と調整する（本 ADR の公開 API は、キーが文字列の場合の部分集合として維持できるようにする）。

### 決定 2: 表現と計算量

- `Map<V>` は、キーの一覧（`List<String>`）と値の一覧（`List<V>`）を同じ位置で対応させて持つ。`Set` は要素の一覧（`List<String>`）を持つ。
- 探索は先頭からの線形探索で、`get`・`contains_key`・`insert` の既存キー・`remove` は要素数に比例する。新しいキーの `insert` も重複の確認で要素数に比例する。CSS 宣言や HTML 属性のような小さい表を想定する。大きな表のためのハッシュ表への置き換えは、決定 1 の将来の `Map<K, V>` で行い、公開 API・順序の保証は変えない。

### 決定 3: 順序の保証

列挙（`keys`・`values`・`to_list`）は**挿入順**（初めて加えた順）を保証する。既存キーへの `insert`（上書き）は位置を変えない。`remove` は残りの順序を変えない。除いたキーを再び加えると末尾になる。ハッシュ表への置き換え後もこの順序を維持する（挿入順の保持を API の約束とする）。

### 決定 4: 破壊的変更と所有権

- `insert`・`remove`・`add` は `&mut self` で**その場で変える**（新しい `Map`・`Set` を返さない。`List.push`・`List.insert` と同じ）。
- `insert` は `key: String` と `value: V` を**受け取って所有する**（移動）。問い合わせ（`get`・`contains_key`・`remove`・`contains`）のキー・要素は `&String` で借りる。
- `get`・`keys`・`values`・`to_list` は**複製を返す**（`Map`・`Set` の中身への参照を返さない）。これは、Sigil で書いたメソッドは場所への参照を返せない規則（ADR 0024 の `Secret.expose` と同じ）と、複製後に元を変えても取り出した値が変わらないことのためである。値の複製には、型の `clone`（ADR 0013 決定 2）を使う。`V` が `clone` できない型（fd を所有する型など）のときは、`List.clone` と同じく単相化の段で拒否される。
- 解放は、含まれる値を `Map`・`Set` の破棄とともに破棄する（構造体のフィールドである `List` の通常の破棄。追加の解放処理は無い）。

### 決定 5: 操作と戻り値

| 型 | 呼び方 | 戻り値 |
| --- | --- | --- |
| `Map<V>` | `Map.new()` | 空の対応表 |
| | `m.len()` / `m.is_empty()` | 組の数 / 空か |
| | `m.insert(key: String, value: V)` | `Bool`: キーが無かったとき `true`（末尾に加える）、既にあったとき `false`（値を置き換える。位置・件数は変わらない） |
| | `m.contains_key(&key)` | `Bool` |
| | `m.get(&key)` | `Option<V>`: 値の複製。不在なら `None` |
| | `m.remove(&key)` | `Option<V>`: 除いた値（元の値）。不在なら `None` で対応表は変わらない |
| | `m.keys()` / `m.values()` | `List<String>` / `List<V>`: 同じ順（挿入順）の複製 |
| `Set` | `Set.new()` | 空の集合 |
| | `s.len()` / `s.is_empty()` | 要素数 / 空か |
| | `s.add(item: String)` | `Bool`: 無かったとき `true`（末尾に加える）、既にあったとき `false`（集合は変わらない） |
| | `s.contains(&item)` | `Bool` |
| | `s.remove(&item)` | `Bool`: あったとき `true`、無かったとき `false`（集合は変わらない） |
| | `s.to_list()` | `List<String>`: 加えた順の複製 |

不在キー・空の表・重複は、パニックや例外ではなく戻り値（`Bool`・`Option`）で表す（`List.get`・`List.remove` の範囲外の扱いと同じ）。`insert`・`add` の `Bool` は、Rust の `HashSet::insert` と同じく「新しく加えたか」を表す。

### 決定 6: キーの比較

キーの一致は `String` の `==`（バイト列の完全一致）である。大文字小文字・前後の空白・Unicode の正規化は区別され、空文字列 `""` は普通のキーである。

## 試験

`tests/map_set_1392.rs`: 空の `Map`・`Set`、不在キーの取得・削除、既存キーの上書き（戻り値・位置・件数）、重複の追加、最後の 1 件の削除と再追加、挿入順と削除後の順序、値が文字列のとき、空文字列・大小文字・空白の区別、複製の独立性、100 件の表、重複除去の典型例を、評価器とネイティブの実行結果の一致（`common::run`）で固定する。`tests/m3_prep.rs` の旧来の「`Set`・`Map` は型でない」の確認を、新しい仕様（`Set`・`Map<V>` は型、型引数の数が違う形は拒否）に更新する。API 索引・`llms-full.txt` を再生成する。

## 範囲外として扱ったもの

キー型・要素型の拡張（`Int` など）、ハッシュ表による高速化、ソートされた列挙、和・積・差などの集合演算、`for` での反復。いずれも本 ADR では決めない。
