# 標準ライブラリの穴の棚卸し（U3-1）

改善ロードマップ U3「標準ライブラリの穴埋め」の第 1 段（Issue #1268、2026-12-15 JST）。穴を勘でなく**記録**から棚卸しし、頻度と危険度で順位を付け、次段（U3-2 以降）の順序を決める。部品そのものはここで実装しない。上位の穴の仕様判断は [ADR 0102](decisions/0102-stdlib-gaps-first-parts.md) に記録した。

**読み方**: 「確定」は、失敗の記録（U0）と、2026-12-15 に `sigil check` で実際に落ちることを確かめた事実の**両方**がある穴。記録が無い穴は「候補」に分け、順位を付けない（確定扱いしない）。

## 材料と、その限界

| 材料 | 何が分かるか | 限界 |
|---|---|---|
| U0 の失敗記録: [現状値](agent-benchmark/results/baseline-2026-12-14-claude-sonnet-5-5.md)・[json](agent-benchmark/results/baseline-2026-12-14-claude-sonnet-5-5.json)（Claude / claude-sonnet-5-5、公開課題 9 試行、2026-12-14） | 幻覚として出た名前（試行ごとに数えた異なる名前の合計 42）。S3 は連結・文字列化の部分で検査を通せず `gave_up` | **1 課題 1 試行・AI は 1 系統**。名前ごとの回数・どの試行で出たかは記録に無い（課題ごとの幻覚の数だけ）。頻度は「出た／出ない」の粒度までしか言えない |
| **U3-5 の再測定**: [再測定](agent-benchmark/results/remeasure-2026-12-15-claude-sonnet-5-5.md)・[json](agent-benchmark/results/remeasure-2026-12-15-claude-sonnet-5-5.json)（Claude / claude-sonnet-5-5、公開課題 9 試行、2026-12-15。部品 3 つが入った状態） | 部品が入ったあとに残った幻覚の名前（試行ごとに数えた異なる名前の合計 19。全体を通した異なる名前は 16 種）。連結・文字列化で止まる試行の有無 | **1 課題 1 試行・AI 1 系統**で、現状値と条件が同じでない（sigil・`llms.txt`・`spec --std` が違う。記録に明記）。頻度は目安 |
| [gaps.md](api-index/gaps.md) の「そもそも標準に無いもの」 | 標準に無いことを `sigil check` で確かめた記録（U2-1・U2-3） | 無いことの記録で、困った頻度の記録ではない |
| レシピ（[docs/recipes/](recipes/README.md)）の回避策 | 現在の書き方と、その中身が検査の外へ出るか | 5 レシピ分だけ |
| [agent-observations.md](agent-observations.md) | 「実在しない API を自信ありげに書く」という**一般的な**傾向（§1） | 個別の名前・回数の記録は無い。個別の穴の根拠にはしない（傾向の裏付けだけ） |
| 2026-12-15 の確認（本段） | 候補の各名前が今も `sigil check` で落ちること（試験 `tests/stdlib_gaps_1268.rs` が固定） | 落ちる＝無い、の確認だけ。困った頻度は分からない |

危険度の基準（回避策の側を見る。**全ての回避策は `trust none` の検査の内側で書ける**ので、「検査を外れる」ものは無い。差は、型・効果の検査が**正しさを見られるか**にある）:

- **高**: 回避策が手書きの論理（桁の取り出しなど）で、間違っても型・効果の検査を通り、出力が静かに狂う。または回避策が入力の範囲を静かに狭める（`requires` で負数を除く等）。
- **中**: 回避策は検査の内側だが、起こりえない誤りの腕（`Err`）を書かされる、または既定値で `None` を静かに埋めるなど、読み手に誤読の余地を残す。
- **低**: 同じ意図を 1 行で書ける既存の部品があり、診断も手がかりを出す。

## 確定した穴（記録あり）と順位

順位は「危険度（高が先）→ U0 で出た頻度 → 他の穴の前提になるか」で付け、そのうえで**追加すると決めたもの（1〜3）を先、追加しないと決めたもの（4〜6）を後**に並べた（順位 3 の `join` は危険度が中〜低で順位 4 の `unwrap`（中）より低いが、追加する側なので先に置いている。次段の順序はこの並びで一意）。

| 順位 | 穴 | 根拠（U0 の記録） | 現在の回避策 | 危険度 | 判断・次段 |
|---|---|---|---|---|---|
| 1 | `Int` を `String` にする部品が無い（`to_string`） | 幻覚の名前に `Int.to_string`・`to_str`・`to_text`。S3 は文字列化の手段を見つけられず `gave_up`（失敗分類 `missing_part`） | `/` と `%` で桁を取り出し `48 + 桁` を `Bytes` に足す（[recipe.join-text](recipes/join-text/recipe.md) の `append_int`）。`requires n >= 0` で負数を除いている | **高**: 手書きの桁処理で、間違いは型・効果の検査では見えない。負数を扱えない（入力範囲を静かに狭める）。`console.log(&n)` は `Int` を受け取れるが出力専用で文字列にはならない | 追加する。形は ADR 0102 決定 1。**U3-2（実装済み、Issue #1270）**: `Int.to_string`。回避策の桁処理はレシピから除いた |
| 2 | `String` どうしの連結が無い（`+`・`concat`） | 幻覚の名前に `String.concat`・`+`・`append`・`push_str`・`extend`。S3 は連結の部分で検査を通せず `gave_up` | `Bytes.new()` → `out.extend(&text.as_bytes())` → `to_string_utf8()`（`Result<String, String>`）。recipe.join-text | **中**: 検査の内側だが、`String` から作った `Bytes` を `String` に戻すので、起こりえない `Err` の腕を書かされる。連結の意図が 3 行に散る | 追加する（メソッド）。`+` は言語の型規則の変更なので含めない。形は ADR 0102 決定 2。**U3-3（実装済み、Issue #1272）**: `String.concat`。回避策の `Bytes` 経由はレシピから除いた |
| 3 | 文字列の一覧を区切り文字でつなぐ部品が無い（`join`） | 幻覚の名前に `join`・`List.join`（どの試行かは記録に無い） | 順位 2 の `concat` を使う `while` ループ（順位 2 の前は `Bytes` 経由のループ） | **中〜低**: 順位 2 の前提の上で書ける。区切りの付け方（先頭・末尾）の誤りは検査で見えない | 追加する。形は ADR 0102 決定 3。**U3-4（実装済み、Issue #1274）**: `List<String>.join`。着手時に根拠を見直し、結論は変えなかった（ADR 0102 追記） |
| 4 | `Option.unwrap`・`Result.unwrap`（停止する取り出し） | 幻覚の名前に `Option.unwrap`（どの試行かは記録に無い）。無いことは [ADR 0013](decisions/0013-termination-stdlib-and-function-values.md) 決定 2 で**決定済み** | `match`・`unwrap_or`（`Option<&T>` には使えない。[ADR 0012](decisions/0012-ownership-check-and-stdlib.md) 決定 1） | **中**: `unwrap_or(既定値)` は `None` を既定値で静かに埋め、`match` の `None` の腕を書き忘れると診断になる（これは検査が働く側） | **追加しない**（ADR 0013 決定 2 を維持。ADR 0102 決定 4）。穴ではなく**既存の書き方への誘導**の問題（診断・レシピ。U1・U2 の延長で、本段の範囲外）。**U3-5 の再評価**: 再測定で 1 / 9 試行（B1）に出た（診断に直し方は出ない）。頻度・危険度とも変わらず、**維持** |
| 5 | `String.len` | 幻覚の名前に `String.len`。診断が `char_count`・`byte_len` を示し、S3 では `byte_len` に直された | `char_count`（Unicode スカラー値の数、走査）・`byte_len`（バイト数、定数時間）。[ADR 0055](decisions/0055-string-bytes-length-names.md) で改名・決定済み | **低**: 診断が直し方を出す | **追加しない**（別名を作らない。ADR 0055 を維持。ADR 0102 決定 5）。**U3-5 の再評価**: 再測定で 1 / 9 試行（B3）に出たが、診断が `char_count`・`byte_len` を示し次の検査で直った。**維持** |
| 6 | `List.first`・`Path.from` | 幻覚の名前に `List.first`・`Path.from`（回数の記録なし） | `list.get(0)`（`Option<&T>`）・`Path.new(&s)` | **低**: 1 行の代替があり、診断も `NoSuchMember` を返す | 追加しない・順位 6 のまま保留。**U3-5 の再評価**: 再測定で `Path.from` が 2 / 9 試行（B1・C3）、`List.first` が 1 / 9（C3）に出た。標準の名前の幻覚としては残った中で最多だが、いずれも 1 行で直り（`Path.new(&s)`・`get(0)`）、危険度は低いまま。別名を足すと「同じ意図の書き方を 1 つに」（ADR 0002 規則 1）に反するので、**部品は追加しない**。診断が直し方（`Path.new`・`get`）を示さない点が費用なので、**次段の提案は診断側**（下） |

順位 1・2 は、U0 で唯一 `gave_up` になった S3 の記録が名指しする部品（連結・文字列化）。順位 3 は同じ系統の名前が幻覚に出たもの。順位 4〜6 は、記録は有るが**既存の書き方に寄せる**ほうが規則に合う（同じ意図の書き方を 1 つに保つ、ADR 0002 の規則 1）。

## 候補（記録なし。確定扱いしない）

今日の `sigil check` で無いことは確かめ（未実装のものは `tests/stdlib_gaps_1268.rs` が無いことを固定。順位 4〜6 の `Result.unwrap`・`expect`・`Path.from` と下の未実装候補も同じ試験の対象）が、U0 の失敗記録に名前が出ておらず、困った頻度は分からない。順位は付けない。

| 候補 | 確かめたこと |
|---|---|
| `String.contains`・`split`・`starts_with`・`replace`・`to_upper`・`substring` | 2026-12-15 時点ではいずれも `NoSuchMember`。**Kagami 段 0a（実装済み、Issue #1381・[ADR 0105](decisions/0105-string-ops-stage0a.md)）**: `ends_with`・`to_lower` を合わせた `String` 操作 8 種を標準ライブラリに追加（`tests/stdlib_gaps_1268.rs` も無いことの固定から在ることの固定へ更新） |
| `Float.to_string` | `NoSuchMember`。表示の形式（桁・指数）が未決（[ADR 0012](decisions/0012-ownership-check-and-stdlib.md) の繰り延べ）。**追加済み**（Kagami 段 0b、Issue #1383・[ADR 0106](decisions/0106-float-ops-stage0b.md)。往復する最短の 10 進、指数表記なし） |
| `String.new()`（空の `String` を作る） | `UnknownName`（名前 `String` が見つからない）。U3-5 の再測定で 1 / 9 試行（S3）。空の文字列は `""` で書ける。**候補のまま**（頻度 1 試行） |
| `console.read_all()`・`stdin.read_all()`（標準入力を全部読む） | `UnknownName`（名前 `console` が見つからない）。U3-5 の再測定で 1 / 9 試行（S2、報告より）。行ごとに `console.read_line()` を繰り返す書き方が [recipe.stdin-sum](recipes/stdin-sum/recipe.md) にある。**候補のまま**（頻度 1 試行。標準入出力の部品で、`String` の部品ではない） |

扱い: U3-5（再測定）の記録で名前が出たものだけを、同じ基準で順位に加える。**U3-5 の結果**: `String.contains`・`split`・`starts_with`・`replace`・`to_upper`・`substring`・`Float.to_string` は再測定の 9 試行に**1 件も出なかった**ので、確定扱いせず候補のまま残す。新しく名前が出た `String.new()`・`console.read_all()` は上の表に加えたが、1 試行ずつで、順位は付けない。U0 の公開課題集は文字列の加工を深く問わないため、「記録が無い」ことは「困らない」ことを意味しない。その後、Kagami（P7）の段 0a（Issue #1381・[ADR 0105](decisions/0105-string-ops-stage0a.md)、2026-12-25）で `String.contains`・`starts_with`・`ends_with`・`split`・`substring`・`replace`・`to_lower`・`to_upper` の 8 種を実装した（未実装の候補として残るのは `Float.to_string`・`String.new()`・`console.read_all()`／`stdin.read_all()`）。

## 範囲外として区別したもの

- 数値計算・ML の部品（`sqrt`・`exp`・テンソル等）: [ADR 0095](decisions/0095-p3-scope.md) で別 ADR に送られている。
- `for … in`・`loop`（予約語の誤用）・効果の宣言での `env.args`・`env.get`: 標準ライブラリの穴ではなく、言語の書き方と宣言の誤り。診断・レシピ（[recipe.env-args](recipes/env-args/recipe.md)）の領域。
- 診断から API 索引への導線は **Issue #1296 で実施済み**。下の「診断から引けるレシピと API 索引」を参照。
- 再測定で見えた診断の材料不足（部品の追加ではなく診断の領域。U3-5 は修正しない。**Issue #1278 で実施済み**。下の「診断側の対応」）: `Path.from`・`List.first` の診断が直し方（`Path.new`・`get`）を示さない。`Option.unwrap` の診断が `match`・`unwrap_or` を示さない。`console.read_all` のような存在しないメンバーが「名前 `console` が見つからない」と出て、存在しないのがメンバーであることが分かりにくい（S2 の AI が「誤誘導で数回余計にかかった」と報告）。いずれも U1 の延長として別 Issue で扱う案。

## 次段の順序（一意）

| 段 | 対象（部品＋レシピ＋試験の組） |
|---|---|
| **U3-2**（実装済み、Issue #1270） | `Int.to_string`。レシピ recipe.join-text の `append_int` を置き換え、負数と `Int.min_value` を含む試験 |
| **U3-3**（実装済み、Issue #1272） | `String.concat`。recipe.join-text の `append_text` を置き換え |
| **U3-4**（実装済み、Issue #1274） | 文字列の一覧の `join`（U3-3 の後）。recipe.join-text を `join` で書く |
| **U3-5**（実装済み、Issue #1276） | 部品が入った状態で U0 を取り直し（公開課題集の版を変えない）、候補・順位 4〜6 を再評価。記録だけで、部品は足さない |

### U3-5 のあとの次段の提案（実装はしない）

- **部品の追加は提案しない**。再測定で連結・文字列化で止まる試行は 0 件になり、残った標準の名前の幻覚（`Path.from`・`List.first`・`Option.unwrap`・`String.len`・`String.new`・`console.read_all`）は、別名を足さず、**診断が直し方を示す**方向（U1 の延長）が規則に合う。起票するなら診断の Issue（**実施済み**: Issue #1278。下の「診断側の対応」）。
- 数値の判断（初回成功率・幻覚数の目標）には、**同じ条件で 3 回以上の繰り返し**が要る（[metrics.md](agent-benchmark/metrics.md)）。再測定は 1 回なので、改善の大きさは断定しない。
- 再測定の `llms.txt` のリンク先（レシピ・API 索引）は AI が読めなかった。索引・レシピが AI に届いた条件での測定は別の段で扱う。**届く形は Issue #1282 で用意した**（生成物 `llms-full.txt`、`scripts/agent-benchmark.py setup --with-llms-full`。[protocol.md](agent-benchmark/protocol.md) の条件 B）。測定そのものは別の段。

### 診断側の対応（実施済み、Issue #1278）

部品・別名は足さず、診断の文面だけで直し方を示した（`String.len` の案内と同じ形。`src/check/call.rs` の `member_guidance`）。試験は `tests/diagnostic_hints_1278.rs`。

- `Path.from(&s)` → 「`Path` に `from` は無い。文字列から作るには `Path.new(&s)`」
- `l.first()` → 「`List` に `first` は無い。先頭の要素は `get(0)`（`Option<&T>`。空なら `None`）」
- `o.unwrap()`・`o.expect(…)`（`Option`・`Result`）→ 「…は無い。値の取り出しは `match`、既定値があるなら `unwrap_or`」
- `console.read_all()` のように名前空間はあるが関数が無い呼び出し → 種別 `NoSuchMember`（従来は `UnknownName`）、「名前空間 `console` に関数 `read_all` は無い（`console` 自体はある）。ある関数: …」。存在しない名前そのもの（`nosuch`）は従来どおり `UnknownName`。

範囲外として扱ったもの: `Int.parse` 等、記録に無い幻覚名への案内（記録が出てから判断する）、`diag_recipes` への導線の追加。

#1278 の残件（Issue #1280 で実施済み）: `String.new()` →「`String` に `new` は無い。空文字列は `""`」（種別 `NoSuchMember`。従来は `UnknownName`）、値として参照する `console.read_all` も呼び出し形と同じ「名前空間 `console` に関数 `read_all` は無い」、`src/lower/expr.rs` の `len` 案内文の重複は `member_guidance` を呼ぶ形に一本化（文面は変えない）。

各段は、部品の追加・組み込み表の更新・`surface-names.tsv` と索引の再生成・レシピ・試験・[gaps.md](api-index/gaps.md) の「そもそも標準に無いもの」の更新を 1 組で行う。安全性の上限（`src/limits.rs` 等）には触れない。

### 診断から引けるレシピと API 索引（Issue #1296）

変更前の `sigil check --json` の `recipes` は次の 7 組に対応していた（生成表 [diag_recipes.rs](../src/diag_recipes.rs)、試験 [diagnostic_recipes_1264](../tests/diagnostic_recipes_1264.rs)）。表の識別子から各レシピの本文を開ける。

| コード | `kind` | `recipes` |
|---|---|---|
| E1008 | `FutureReservedWord` | [recipe.stdin-sum](recipes/stdin-sum/recipe.md) |
| E3028 | `TypeMismatch` | [recipe.file-trim-lines](recipes/file-trim-lines/recipe.md) |
| E3029 | `OperandTypes` | [recipe.join-text](recipes/join-text/recipe.md) |
| E3034 | `NoSuchMember` | [recipe.join-text](recipes/join-text/recipe.md)・[recipe.stdin-sum](recipes/stdin-sum/recipe.md) |
| E3080 | `UnknownEffect` | [recipe.env-args](recipes/env-args/recipe.md) |
| E3082 | `EffectMissing` | `env` → [recipe.env-args](recipes/env-args/recipe.md)、`fs` → [recipe.file-trim-lines](recipes/file-trim-lines/recipe.md)、`console` → [recipe.stdin-sum](recipes/stdin-sum/recipe.md) |
| E3085 | `PatternMismatch` | [recipe.config-port](recipes/config-port/recipe.md) |

E3082 は `missingEffects` の名前かドットの前のカテゴリで絞る。対応が無い場合（例 E3002 `UnknownName`）は空配列。E3034 は受け手やメンバーを問わず同じ 2 件で、個々の直し方に対応するレシピや索引の項目までは分からなかった。

そこで [ADR 0019](decisions/0019-m6-machine-spec-and-language-server.md) の U2-2 に従い、`recipe.json` の `mistakes` から決まる `recipes` は変更せず、直し方を示す文面の末尾に [API 索引](api-index/std-index.md) のパスと検索名を添えた。これで通常出力と JSON の `message` のどちらからも引ける。診断は 1 件 1 行のまま、位置も変えない。

| E3034 の対象 | 索引の「利用側が書く名前」 |
|---|---|
| `Path.from`・`List.first` | 順に `Path.new`・`List.get` |
| `Option`・`Result` の `unwrap`・`expect` | 型に応じて `Option.unwrap_or`・`Result.unwrap_or` |
| `String.len` | `String.char_count`・`String.byte_len` |
| `Bytes.len`・`Secret.len` | 順に `Bytes.byte_len`・`Secret.byte_len` |
| `console.read_all`（呼び出し・値参照） | `console.read_line`（1 行の読み取り） |

`String.new` の直し方は文字列リテラルなので索引を付けない。表にないメンバーにも検索名を推測して付けない。[diagnostic_hints_1278](../tests/diagnostic_hints_1278.rs) で実際の診断と索引を照合し、索引の名前を意図的に変えると不一致になることも確かめる。生成物の鮮度は `scripts/recipes.py check` と `scripts/api-index.py check` で検査する。

## 変更履歴

- 2026-12-15: 初版（Issue #1268）。
- 2026-12-15: U3-2〜U3-4 の実装済みを反映（Issue #1270・#1272・#1274）。
- 2026-12-15: U3-5（Issue #1276）。再測定を記録し、順位 4〜6・候補を再評価（維持）、次段の提案を追記。
- 2026-12-15: 診断側の対応を実施（Issue #1278）。
- 2026-12-16: 診断側の残件を実施（Issue #1280）。
- 2026-12-16: 再測定で AI に届かなかったレシピ・API 索引の実体を `llms-full.txt` で届く形にした（Issue #1282）。
- 2026-12-16: 診断とレシピの対応を棚卸しし、API 索引への導線を追加（Issue #1296）。
- 2026-12-25: Kagami 段 0a（Issue #1381・PR #1382・ADR 0105）で実装された `String` 操作 8 種（候補にあった `contains`・`split`・`starts_with`・`replace`・`to_upper`・`substring` と `ends_with`・`to_lower`）を反映（Issue #1384）。
