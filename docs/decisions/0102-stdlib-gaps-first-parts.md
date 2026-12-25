# 0102: 標準ライブラリの穴埋めの最初の部品（`Int.to_string`・`String.concat`・`join`。U3-1）

- **状態**: 提案（[Issue #1268](https://github.com/goodnasubi/sigil/issues/1268)。typesafe-ai 正式判定は実施済み（実装環境にキーが無かったため、入力を [records/](records/typesafe-u3-1-stdlib-gaps-20261215-input.json) に保存し、別系統レビュー（クマ）が実行。5 問とも本 ADR の決定と一致。うち整数の文字列化と `join` は接戦）。実装は別段 U3-2 以降）
- **日付**: 2026-12-15（JST）
- **対象**: [Issue #1268](https://github.com/goodnasubi/sigil/issues/1268)、レーン D2
- **置き換え・補足の対象**: [ADR 0013](0013-termination-stdlib-and-function-values.md) 決定 2（標準ライブラリの一覧）に部品を足す補足。0013 の「停止する取り出しを置かない」と [ADR 0055](0055-string-bytes-length-names.md) の長さの名前は**変えない**。0013・0055 の本文は直さない。
- **置き換え・補足された記録**: [ADR 0105](0105-string-ops-stage0a.md)（候補として留保していた `String` 操作 8 種の公開仕様を補足）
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

2026-12-15 に実施（モデル `jev-1.13.0`）。入力: [records/typesafe-u3-1-stdlib-gaps-20261215-input.json](records/typesafe-u3-1-stdlib-gaps-20261215-input.json)。結果: [records/typesafe-u3-1-stdlib-gaps-20261215-output.json](records/typesafe-u3-1-stdlib-gaps-20261215-output.json)（応答の原本は見張り側に保存。リポジトリのファイルは [PR #1269 のレビューコメント](https://github.com/goodnasubi/sigil/pull/1269#issuecomment-7733470701) からの**転記**で、ファイル内に明記。原本が得られたら置き換える）。

| 問い | 判定 | 確率 | confidence | 決定との一致 |
|---|---|---|---|---|
| IntToString | method（`Int.to_string` を足す） | 0.52（none 0.47、display_fn 0.01） | 0.28 | 一致（決定 1）。**接戦** |
| Concat | method（`String.concat` を足す） | 0.64（none 0.33、operator 0.03） | 0.46 | 一致（決定 2） |
| Join | list_join（`join` を足す） | 0.52（none 0.48） | 0.04 | 一致（決定 3）。**ほぼ同点** |
| Unwrap | absent（足さない） | 0.99 | 0.98 | 一致（決定 4） |
| StringLen | absent（別名を足さない） | 0.95 | 0.90 | 一致（決定 5） |

5 問とも選択は決定と一致し、結論は変えない。ただし決定 1（文字列化）と決定 3（`join`）は「足さない」との差が小さい（confidence 0.28・0.04）。したがって U3-2・U3-4 の着手時と U3-5 の再測定で、この 2 つは根拠（U0 の記録）を見直し、足さない場合の回避策（recipe.join-text）で十分かを確かめる。確率は証明でなく設計判断の補助である。

## 追記: 決定 1 の実装（U3-2、Issue #1270、2026-12-15）

`Int.to_string` を実装した。決定の内容（形・意味・効果 `none`・失敗しない）は変えていない。実装の選び方だけを記録する。

- **実装方式**: 新しい組み込み（`Builtin`）を足さず、`std.core.int_text.to_string`（普通の Sigil の関数。`Bytes` に ASCII の数字を足して `String` にする。新しい埋め込みモジュール。`std.core.int` は回転の分岐なしの約束（試験が分岐の語を禁じる）なので分けた）を足し、`Int.to_string` の呼び出しを lowering がこの関数の呼び出しに直す。組み込みにすると評価器・ネイティブ・Wasm・JS・定数時間検査の規則のすべてに実装が要るが、普通の関数なら全ての出力先で同じ関数の意味になる。組み込み表（`src/stdlib.rs`）には利用側のシグネチャ `to_string(self: Int) -> String`（効果 `none`）を足した。
- **最小値**: 桁は `% 10`・`/ 10`（0 へ向かって切り捨てる除算）で、負数のまま 0 から遠ざかる向きに取り出し、符号は最後に付ける。`0 - n` を使わないので、`Int.min_value()` でも桁あふれしない。
- **起こりえない腕**: `String` は ASCII だけから作るので、内部の `to_string_utf8` の `Err` の腕は通らない（`Bytes` の取り出しの `None` の腕も同じ）。公開の形に `Result` や異常停止は出ない。腕は空の文字列などで閉じてあり、試験が全ての出力先で全ての桁を通すことで、通らないことの裏付けにしている。
- **検査**: 評価器・ネイティブ・生成 JS・生成 Wasm で、`i64::to_string` および `console.log(&n)` と同じ出力（`tests/int_to_string_1270.rs`）。

## 追記: 決定 2 の実装（U3-3、Issue #1272、2026-12-15）

`String.concat` を実装した。決定の内容（形 `concat(self: &String, other: &String) -> String`・効果 `none`・失敗しない・`+` は足さない）は変えていない。実装の選び方だけを記録する。

- **実装方式**: U3-2 と同じく、新しい組み込み（`Builtin`）を足さず、`std.core.string_text.concat`（普通の Sigil の関数。新しい埋め込みモジュール。`as_bytes` の `Bytes` を `Bytes.concat` でつなぎ `to_string_utf8` で `String` に戻す）を足し、lowering が `String.concat` の呼び出しをこの関数の呼び出しに直す。`ast.rs`・`ir.rs`（契約ファイル）には触れない。組み込み表には利用側のシグネチャを足した。
- **意味**: どちらも妥当な UTF-8 なので連結も妥当で、内部の `Err` の腕は通らない（空の文字列で閉じてある）。引数は借用で、変わらない。
- **割り当ての失敗**: 新しい失敗の種類は作らない。連結は `Bytes` の割り当てと `String` の生成（既存の `as_bytes`・`to_string_utf8` と同じ経路）だけを使うので、扱いは新しい文字列を作る既存の操作と同じ。
- **検査**: 評価器・ネイティブ・生成 JS・生成 Wasm で、空文字列・ASCII・多バイト文字・連鎖・引数不変が同じ結果になる（`tests/string_concat_1272.rs`）。

## 追記: 決定 3 の根拠の見直しと実装（U3-4、Issue #1274、2026-12-15）

### 着手時の根拠の見直し（結論は変えない）

`join` の判定は接戦だった（`list_join` 0.52／`none` 0.48、confidence 0.04）。着手時に、棚卸し（`docs/stdlib-gaps-inventory.md` 順位 3）の根拠を見直した。

- U0 の記録で `join`・`List.join` は幻覚の名前に出ている（どの試行かは記録に無い）。頻度は少ない。**足さない案の根拠は、回避策で書けること**。
- 回避策は U3-3 の後は `while` ループ（添字・先頭の判定・`concat` の繰り返し）で、要素の最初と最後の区切りの付け方を毎回手で書く。誤り（先頭に余分な区切り、末尾の取りこぼし）は型・効果の検査では見えず、読み手が追って確かめるしかない。同じ意図に書き方が分かれる（ADR 0002 規則 1 の側に寄せたい）。
- 追加の費用は小さい。`String.concat` と同じく普通の Sigil の関数で、新しい `Builtin`・契約ファイルの変更・言語規則の変更を要しない。誤用（`List<Int>` など）は型エラーのまま。
- したがって、足さない案（回避策で十分）より、足す案のほうが「検査を緩めず、書き方を 1 つに保つ」規則に合う。差は小さいが、結論は変えず、決定 3 を実装する。
- 見直しの結果が逆だった場合は実装せず Issue へコメントする手順だったが、該当しない。

### 実装可能性の確認（形は変えない）

`List<String>` だけに付く `impl` を組み込み表で書けるかを確かめた。**書けた**（`IMPLS` に `List<String>` の見出しの項を足す。`<T> List<T>` の項とは別）。`List<Int>` の `join` や、区切りの型違い・引数の数違いは型エラーのまま（`tests/list_join_1274.rs`）。したがって `String` 側の関数への形の変更は行わず、決定 3 の形 `join(self: &List<String>, sep: &String) -> String`（効果 `none`）のまま実装した。

### 実装の選び方

- **実装方式**: U3-2・U3-3 と同じく新しい `Builtin` を足さず、`std.core.string_text.join`（普通の Sigil の関数。`Bytes` に要素と区切りのバイト列を足し `String` に戻す。`String.concat` と同じ新モジュール）を足し、lowering が `List<String>.join` の呼び出しをその関数の呼び出しに直す。`ast.rs`・`ir.rs` には触れない。
- **意味**: 空の一覧は空文字列、要素 1 つは区切りなし。区切りは要素の間にだけ入る。空の要素・空の区切りも正しい。引数は借用で変わらない。失敗しない（`Bytes` の取り出しの `None` の腕と `to_string_utf8` の `Err` の腕は到達しない）。割り当ては既存の `as_bytes`・`to_string_utf8` と同じ経路だけを通り、新しい失敗の種類は作らない。
- **検査**: 評価器・ネイティブ・生成 JS・生成 Wasm で同じ結果になる（`tests/list_join_1274.rs`）。

## 追記: 部品が入った状態の再測定と、決定 1・3 の根拠の再確認（U3-5、Issue #1276、2026-12-15）

U3-2〜U3-4 の部品（`Int.to_string`・`String.concat`・`List<String>` の `join`）が入った `main`（`e4ac5e1`）で、U0 の公開課題集（`public-v1`）を[最初の現状値](../agent-benchmark/results/baseline-2026-12-14-claude-sonnet-5-5.md)と同じ手順で取り直した（[記録](../agent-benchmark/results/remeasure-2026-12-15-claude-sonnet-5-5.md)）。決定の内容は変えない。**1 課題 1 試行・AI 1 系統で、現状値と sigil 本体・`llms.txt`・`spec --std` が違う（部品だけの効果とは言えない）**。数値は目安であり、判断の根拠は下の「どの試行で何が起きたか」に置く。

### 結果の要点

- 連結・整数の文字列化で止まった試行は **0 件**（現状値は S3 が `gave_up`・`missing_part`）。最終的な成功は 9 / 9（現状値 8 / 9）、初回成功は 2 / 9 のまま（C1・C2）。幻覚（試行ごとに数えた異なる名前の合計）は 42 → 19。現状値で出ていた `Int.to_string`・`String.concat`・`append`・`push_str`・`extend`・`List.join` は、実在しない名前としては出なくなった。
- 9 試行のどれにも、`Bytes` 経由の連結・桁の手書きは**出てこなかった**。ただし、整数の文字列化が要った課題は実質 S1、`join` が要った課題は実質 S3 で、「出てこなかった」の分母は多くない（下）。

### 決定 1（`Int.to_string`）の根拠の再確認 — 妥当（維持）

接戦だった（0.52／`none` 0.47、confidence 0.28）。再測定の S1 は、検査の途中で `sigil spec --std` から `std.core.int_text.to_string` を見つけ、`sum.to_string()` で通した。足さなかった場合の回避策（`/`・`%` で桁を取り出して `Bytes` に足す）は、整数の文字列化が要った試行（実質 S1 の 1 件）では現れなかった（ほかの試行は文字列化を要しないので、「9 試行のどこにも」とは言えず、分母は 1）。回避策は検査の外で正しさが崩れやすい（負数・最小値）ことが U3-2 の根拠だったが、AI が自力で手書きに向かうより先に、標準の名前が見つかる形になった。したがって、**足した判断は妥当だった**（回避策で十分、とは言えない）。残る留意点: S1 の発見は 445KB の `spec --std` の出力を読んだ結果で、索引・レシピ経由ではない（`llms.txt` のリンク先は読めない条件だった）。

### 決定 3（`join`）の根拠の再確認 — 妥当（維持）

ほぼ同点だった（0.52／`none` 0.48、confidence 0.04）。再測定の S3 は、5 回目の検査に出した版で**自分から** `List<String>` の `join` を呼び（借用の `&` を忘れて外れ、直した）、最終版は `out.join(&nl)` で通った。現状値では `join`・`List.join` が幻覚の名前として出ていたので、AI が最初に思いつく名前と実在する部品の名前が一致した形になる。`join` を足さなかった場合の回避策（`while` ループで区切りを手で付ける）は、`join` が要った試行（実質 S3 の 1 件）では現れなかった（分母は 1）。したがって、**足した判断は妥当だった**。ただし、`join` を使った試行は 1 件（S3）だけで、頻度の裏付けとしては弱い。`String.concat` を使った試行は 0 件で、決定 2 の効果を示す記録は得られていない（連結が要る課題が `join` や `console.log` で足りたため）。

### 順位 4〜6・候補の再評価

同じ基準（危険度 → 頻度 → 前提になるか。[棚卸し](../stdlib-gaps-inventory.md)）で、再測定の記録に名前が出たものだけを見直した。

| 名前 | 再測定での出方 | 結論 |
|---|---|---|
| `Option.unwrap`（順位 4） | 1 / 9（B1） | 決定 4 を維持（追加しない）。診断に `match`・`unwrap_or` が出ないのは診断の領域 |
| `String.len`（順位 5） | 1 / 9（B3）。診断が `char_count`・`byte_len` を示し、次の検査で直った | 決定 5 を維持（別名を足さない） |
| `Path.from`・`List.first`（順位 6） | 2 / 9（B1・C3）・1 / 9（C3）。標準の名前の幻覚では残った中で最多。いずれも 1 行で直る | 部品は追加しない（別名は ADR 0002 規則 1 に反する）。順位 6 のまま保留。診断が `Path.new`・`get` を示さない点を、診断側の次段の提案として棚卸しに記録 |
| `String.new()`（新規） | 1 / 9（S3） | 候補に加える。順位なし（空の文字列は `""` で書ける） |
| `console.read_all()`・`stdin.read_all()`（新規） | 1 / 9（S2、報告より） | 候補に加える。順位なし（`read_line` の繰り返しが [recipe.stdin-sum](../recipes/stdin-sum/recipe.md) にある。標準入出力の部品で `String` の部品ではない） |
| `String.contains`・`split`・`starts_with`・`replace`・`to_upper`・`substring`・`Float.to_string` | **0 / 9** | 記録に出なかったので、確定扱いせず候補のまま |

新しい部品を追加する判断にはならなかった。次段の提案は部品でなく**診断**（U1 の延長）で、棚卸しの「U3-5 のあとの次段の提案」に記録した。
