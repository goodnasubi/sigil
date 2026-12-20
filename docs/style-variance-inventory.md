# 書き方のぶれの棚卸しと寄せ方（U4-1）

改善ロードマップ U4「書き方の正解を一つに寄せる」の第 1 段（2026-12-16 JST）。AI の実測で記録された**書き方のぶれ**（同じ意図が複数の書き方になり、検査で落ちたもの。[失敗の分類](agent-benchmark/failure-classes.md)の `style_variance`）を一覧にし、項目ごとに寄せ方と根拠を付ける。**記録にあるものだけを挙げる**。言語の変更はここでは決めない（ADR が要るものはその旨を書く）。

寄せ方は次の 4 つのどれかで書く。

| 寄せ方 | 意味 |
|---|---|
| 整形 | `sigil fmt` が一つの形に書き直す（[ADR 0009](decisions/0009-lexical-and-grammar.md) の決定 11、[ADR 0010](decisions/0010-fmt-and-m0-addendum.md)） |
| 診断 | `sigil check` が、外れた書き方を落とし、直し方（正しい形）を示す |
| レシピ | [公式レシピ](recipes/README.md)の「書き方のポイント」「よくある誤り」に正しい形を書く（CI で検査・実行される） |
| ADR | 言語・検査の規則を変えないと一つに寄らない。ADR で決める必要がある（本書では決めない） |

## 材料

| 材料 | 何が分かるか | 限界 |
|---|---|---|
| [現状値](agent-benchmark/results/baseline-2026-12-14-claude-sonnet-5-5.md)（Claude / claude-sonnet-5-5、2026-12-14、9 試行） | `style_variance` は B1・B2・C3 の 3 試行。ぶれの種類を「失敗の様子」に 4 つ記述 | どの種類がどの試行で出たかは分けて書かれていない |
| [再測定](agent-benchmark/results/remeasure-2026-12-15-claude-sonnet-5-5.md)（同モデル、2026-12-15、9 試行） | `style_variance` は S1・S3・B1・B2・C3 の 5 試行 | 本文に書き方の記述があるのは S1・S3・B2 だけ。B1・C3 は分類だけで中身の記述が無い |
| [条件B](agent-benchmark/results/condition-b-2026-12-16-muse-spark.md)（Meta / Muse Spark、2026-12-16、27 試行） | `style_variance` は C3 の 2・3 回目の 2 試行。中身は一時値の借用 | 被験モデルが前 2 つと違う。件数を前 2 つと比べない |
| [レシピ](recipes/README.md)の「書き方のポイント」と `mistakes` | 正しい形と、検査で落ちることを CI が固定している誤りの形 | 5 レシピ分だけ |
| [examples の「採用した構文の約束」](../examples/README.md#採用した構文候補-cの約束) | 一つに決めた書き方の規則 | 規則の一覧で、ぶれの記録ではない |
| `sigil fmt` の正規形（ADR 0009 決定 11・ADR 0010） | 整形器が一つの形に寄せる範囲 | 同上 |

3 つの測定記録で `style_variance` が付いた試行は合計 10 件（3 + 5 + 2）。件数は記録ごとの目安で、記録をまたいで足し引きしない（条件・モデルが違う）。

**診断の確認**: 下の表の「いまの状態」の診断は、`main` の `9825d65` から作った sigil で、各ぶれの外れた書き方の小さな例を `sigil check`（`--json` を含む）にかけて確かめた（2026-12-16 JST）。診断コード・`kind`・`recipes` 欄はそのときの出力。

## 一覧

| ID | ぶれ（外れた書き方 → 正しい形） | 根拠（記録） | いまの状態 | 寄せ方 | ADR |
|---|---|---|---|---|---|
| V1 | 呼び出しの引数の借用 `&` を付けない（`console.log(n)`・`out.join(nl)`）→ 呼び出しの位置で `&n`・`&nl` と書く | 現状値「書き方のぶれ」の「借用の書き方（`&x`…）」。再測定 S3「借用の `&` を忘れて外れ、直した」（`join`） | 診断 E3028 `TypeMismatch` が「借用は呼び出しの位置で `&x`・`&mut x` と書く」と示す。レシピ stdin-sum・join-text の書き方のポイントに書いてある。`recipes` 欄は `recipe.file-trim-lines`（`Path` の誤りの例）を指す | 診断（済）・レシピ（済） | 不要 |
| V2 | 一時値をそのまま借りて持つ（`let first = text.lines().get(0);`）→ 先に `let lines = text.lines();` に入れてから借りる | 現状値「一時的な値を `let` に入れてから借りる」。条件B C3 の 2・3 回目 | 診断 E3051 `TempBorrow` が直し方と例を示す。レシピ file-trim-lines の書き方のポイントに書いてある（PR #1289）。同レシピの `mistakes` に例（`let cur = text.lines().get(i);`）を足し、`recipes` 欄は `recipe.file-trim-lines` を指す（Issue #1306） | 診断（済）・レシピ（済） | 不要 |
| V3 | `Option` と `Result` の取り違え（`parse_int` を `Option` の腕で分ける、`read_line()` の `Option` に `trim`）→ `parse_int` は `Result.Ok`・`Result.Err`、`read_line` は `Option.Some` の腕で取り出してから使う | 現状値「`Option` と `Result`（`parse_int` は `Result`）」。再測定 B2「`console.read_line()` の `Option` に `trim`」（記録では型の取り違えとし、幻覚に数えない） | 前者は診断 E3085 `PatternMismatch`（`recipes` 欄 `recipe.config-port`、レシピの `mistakes` に例あり）。後者は E3034 `NoSuchMember`「型 `Option` にメソッド `trim` がない」に、中身の型のメソッドなら `match` で `Option.Some(x)` の腕から取り出してから呼ぶ直し方を続ける（Issue #1304） | 診断（済）・レシピ（済） | 不要 |
| V4 | `console.log` に `Option` をそのまま渡す → `match` で `Option.Some` の中身を取り出して渡す | 現状値「`console.log` に `Option` を渡す」 | 診断 E3072 `ConstraintUnsatisfied`「`Option<String>` は `Displayable` を持たない」に、`match` で `Option.Some(x)` の腕から中身を取り出してから渡す直し方を続ける（Issue #1304）。`recipes` 欄は空 | 診断（済）・レシピ（`match` での取り出しは config-port・stdin-sum にある） | 不要 |
| V5 | `if` を式として書く（`let n = if c { 1 } else { 2 };`）→ 値を選ぶ分岐は `match` | 現状値「`if` が文であること」。再測定 S3 の「式としての `if`」（記録では構文の幻覚として数えた） | 構文エラー E2001 `Unexpected` が「`if` は文であり式ではない。値を選ぶ分岐は `match` で書く」と例付きで示す。examples の約束にある | 診断（済）・文書（約束にあり） | `if` を式にするなら要（ADR 0008 決定 2 の変更。本書では決めない） |
| V6 | 標準の部品を `use std.…` で取り込んで呼ぶ（`use std.core.int_text.to_string;`）→ `use` なしでメソッドとして呼ぶ（`sum.to_string()`） | 再測定 S1「`use std.core.int_text.to_string;` と書いて外れたあと、`sum.to_string()` に直して通った」（`use std…` は幻覚の表にも数えている） | 診断 E3007 `ReservedModuleName` が「標準ライブラリは `use` なしで見える」と示す。レシピ join-text は `n.to_string()` の形 | 診断（済）・レシピ（済） | 不要 |

再測定の B1・C3 は `style_variance` が付いているが、本文に中身の記述が無いため、どの項目に当たるかを決めない（上の表に入れていない）。

## 整形で一つに寄っている書き方

次は `sigil fmt` が一つの形に書き直す（ADR 0009 決定 11、ADR 0010 決定 4・12・13）。測定記録には、これらが原因で落ちた試行の記述は無い。

- 効果の並び: 重複を除き、上位語に畳み（`fs.read, fs.write` → `fs`）、`of(...)` を先にカテゴリを文字の順に並べる（レシピ file-trim-lines の書き方のポイントにも記載）。
- 不要な括弧を除く。複数行の並び（値の `match` の腕など）の最後の要素にカンマを付ける。
- 全ての腕が `return 式;` だけの文の `match` は `return match` に、`|x| { return e; }` は `|x| e` に直す。戻り値の無い関数の末尾の `return;` を除く。

**記録しておく食い違い（[ADR 0103](decisions/0103-canonical-form-enforcement.md) で決定済み）**: [examples の約束](../examples/README.md#採用した構文候補-cの約束)と [ADR 0002](decisions/0002-syntax-family.md) は「正規形以外はコンパイルエラーにする」としていたが、上の確認（`9825d65`）では、不要な括弧のある版・効果の並びが正規形でない版のどちらも `sigil check` は通り、`sigil fmt --check` だけが「正規形でない」と報告した（[ADR 0006](decisions/0006-p0-scope-and-bootstrap.md) の完了条件も `fmt --check` での検出として書いている）。`check` で正規形を強制するか、約束の文言を実物に合わせるかは、**ADR が要る判断**で、本書では決めない。→ ADR 0103 で決定 D（`fmt_only_plus_ci`）を採った（2026-12-16 JST、typesafe-ai 正式判定）。正規形は `sigil fmt` が出力し `sigil fmt --check` が検査する形と定義し直し、`sigil check` では強制しない。リポジトリの中では試験と CI で正規形を守る範囲を広げる（D-2 以降）。examples の約束の文言は D-1（Issue #1310）で決定 D の定義に更新した（ADR 0002 の本文は当時の記録として直さず、ヘッダーに ADR 0103 への参照を足した）。

## 参考: 書き方のぶれに分類されていない近い記録

同じ意図の別の書き方に見えるが、記録では幻覚・道具不足として分類されたもの。本書の一覧には入れず、扱われている場所だけを示す。

| 記録 | 分類 | 扱われている場所 |
|---|---|---|
| 効果の宣言に `env.args`・`env.get`（宣言は `env`）（現状値・再測定） | 幻覚 | レシピ env-args の `mistakes`（E3080 `UnknownEffect`） |
| `for … in`・`loop`（現状値・再測定） | 幻覚 | レシピ stdin-sum の `mistakes`（E1008 `FutureReservedWord`） |
| `String` への `+`・`to_str`・`to_text`（現状値） | 幻覚 | レシピ join-text の `mistakes`。部品は U3-2・U3-3 で追加 |
| 文字列どうしの `==`、`read_line()` の改行の扱い、`Option` 値の作り方（条件B） | 道具不足 | レシピの書き方のポイント（PR #1289） |

## 次段の候補（記録から言えること）

順序は決めない。いずれも言語の変更を伴わない。

1. **診断（V4・V3 の後者）**: `Option` を `Displayable` や `String` のメソッドが要る場所に渡したとき、`match` で取り出す直し方を示す。現状は直し方の無い診断が残る項目はこの 2 つだけ。→ 実施（Issue #1304。文面のみで、`recipes` 欄は E3072 全体に結ばれるため結ばない）。
2. **レシピ（V2）**: file-trim-lines の `mistakes` に一時値の借用の例を足し、E3051 の `recipes` 欄から辿れるようにする。→ 実施（Issue #1306）。`recipes` 欄は E3051 の 3 つの出し方（一時値の参照を `let` で持つ・文の `match` の対象が一時値・`match` の腕の値の参照を外へ出す）すべてに結ばれる。どれも値が破棄された後の借用で、3 つ目もレシピの書き方のポイント（`.clone()` で取り出す）が当たるため結んだ。
3. **再測定**: 条件B で、V1〜V6 が再び出るかを見る。現状値・再測定の 2 記録は各課題 1 試行で、ぶれの頻度は目安にとどまる。
4. **ADR**: 正規形を `check` で強制するか（上の食い違い）。→ 実施（ADR 0103、Issue #1308。決定 D: `check` では強制せず、試験と CI で正規形を守る範囲を広げる。文言の追随は D-1、Issue #1310。試験の追加は D-2 以降）。

## 限界

- ぶれの中身は、測定者が記録に書いた範囲に限る。現状値は種類を試行ごとに分けておらず、再測定の B1・C3 は中身の記述が無い。
- 現状値・再測定は 1 課題 1 試行・1 モデルで、条件B はモデルが違う。どの項目が多いかの順位は付けない。
- 幻覚とぶれの境は測定者の判断で、記録間で揃っていない（V5・V6 は同じ書き方が幻覚としても数えられている）。
