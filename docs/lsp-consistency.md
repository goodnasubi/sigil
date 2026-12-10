# LSP 維持の確認方法（Issue #999、ADR 0085 決定 4 の H3）

ADR 0043 決定 5 は、AI 向けの窓口として `sigil lsp` を維持する。ここでは「`sigil lsp` が通常どおり動き、`sigil check`／`sigil spec` と同じ結果を返す」ことを、**どこで・何を・どの入力で**確かめるかを定める。仕様参照の名（`sigil/spec`）の扱いは [ADR 0086](decisions/0086-lsp-spec-via-hover.md)。

## 何を確かめるか

| 確かめること | 試験 | 入力 | ずれると |
|---|---|---|---|
| 診断の一致: LSP の `publishDiagnostics` と `sigil check --json` の `diagnostics` が、種類（LSP の `code` ＝ `kind`）・行・列・文言・件数で一致する | `tests/lsp_consistency_999.rs` の `lsp_and_check_agree_on_diagnostics` | 正常、型、効果、字句、構文の各誤り（1 ファイル 1 誤り） | LSP か `check` の片方だけ診断を変えると落ちる |
| 診断の一致（実物） | 同 `lsp_and_check_agree_on_the_repository_examples` | `examples/` の 01・03・05（診断なし） | 例が通らなくなる／片方が診断を出すと落ちる |
| 仕様の一致: 項目ごとに、宣言の名前の上の hover の文字列が `sigil spec --json` の `text` と一致する（契約を持つ関数・メソッドは、末尾に契約の検証の行 `契約の検証: ...` が付くのは、型検査・効果検査を通った文書だけ。通らない文書には付けない。本文は常に一致する） | 同 `lsp_hover_equals_spec_json_text_for_every_item` | 型・構造体・列挙型・トレイト・関数・メソッド（impl・トレイト実装）を全部含む試料 | 片方の定型文・契約の正規形・効果の表示を変えると落ちる |
| 契約の状態の一致（ADR 0094 決定 5）: CLI の `contracts`・IDE の `/api/verification` の `contracts`・LSP の hover の契約の行が、項目ごとに同じ状態（証明済み・反例・未検証と理由） | `tests/ide_contracts_1049.rs` の `cli_lsp_and_ide_agree_on_every_contract_item` | 証明済み・反例あり・未検証（対象外）の 3 項目と、証明済みだけのモジュール | 判定を 1 か所（`src/check_status.rs`）から外れて導くと落ちる |
| 検査を通らない文書: 型誤りのあるファイルでは、証明できる関数の hover にも契約の行を付けない（CLI は通ったファイルだけを証明器にかける） | `tests/ide_contracts_1049.rs` の `lsp_hover_adds_no_contract_line_for_a_file_that_fails_the_checks` | 証明できる関数と型誤りの関数を含むファイル（直すと「証明済み」が付く） | 検査の通過を見ずに証明器を呼ぶと落ちる |
| hover の契約の行の同定と再利用（Issue #1052）: 行はカーソルが宣言の上にあるときだけ付き（呼び出しの箇所・本文の中・契約の無い関数には付かない）、同じ版への繰り返し hover は証明を再実行せず、本文を変えると古い「証明済み」を出さない | `tests/lsp_hover_contract_1052.rs` | 証明できる関数と、それを呼ぶ関数。本文を変えた版・戻した版 | 本文の一致での同定に戻す、再利用のキーに版を含めない、と落ちる |
| 編集の追従: 文書を変えると hover が変えた後の仕様に変わり、同じ文を `sigil spec` に渡したものと一致する | 同 `lsp_hover_follows_the_spec_after_an_edit` | 契約の式を書き換えた版 | LSP が古い仕様を返すと落ちる |
| 名の整理: `sigil/spec` は未対応（`-32601`）で、hover の窓口は生きている | 同 `lsp_has_no_sigil_spec_method_and_hover_is_the_spec_window` | 同上 | 名を実装すると落ちる（ADR 0086 を更新する合図） |

LSP の機能（範囲・UTF-16・枠の上限・上限超過・panic の封じ込め等）の試験は `tests/m6_lsp.rs`・`tests/lsp_carryover_173.rs`・`tests/fuzz_lsp_frame.rs`。`sigil check --json`／`sigil spec --json` の欄の契約は [json-output.md](json-output.md)。

## 実行のしかた

```
cargo test --test lsp_consistency_999
cargo test --test m6_lsp --test lsp_carryover_173
```

全量は CI（`gate`）が回す。LSP の出力を変える変更・`spec` の `text` を変える変更・`check` の診断を変える変更は、この試験が落ちないことを確かめる。落ちたら、意図した変更なら両側を揃え、意図しないなら直す。

## 確かめていないこと

- **IDE 同居時の起動確認**（IDE 稼働中も `sigil lsp` が通常どおり動くこと）: Atelier 側の Docker 試験として別 Issue（Atelier リポジトリ）。本体の試験は、LSP が単独で CLI と一致することまで。
- 診断の列の一致は ASCII の入力で比べる。UTF-16 の位置の変換は `m6_lsp.rs` の `lsp_utf16_positions` が確かめる。
- 診断は 1 ファイルにつき最大 1 件（最初の誤りで止まる）ため、複数件の並びの一致は対象外。
