# 0086: LSP の仕様参照は hover が担う（`sigil/spec` の名は実装しない）

- **状態**: 承認（typesafe-ai 正式判定済み。末尾の「正式判定の記録」を参照）
- **日付**: 2026-12-09（JST）
- **対象**: [Issue #999](https://github.com/goodnasubi/sigil/issues/999)（P2-5 H3、[ADR 0085](0085-p2-5-ide-alignment.md) 決定 4）、レーン D1
- **置き換え・補足の対象**: [ADR 0043](0043-p2-5-ide.md) 決定 5（既存 LSP の維持）。本文は直さず、本 ADR で名の食い違いを確定する

## 背景

ADR 0043 決定 5 は、`sigil lsp` が「診断、仕様参照（`sigil/spec`）、契約・効果情報の提供を行う」と書く。しかし `sigil/spec` という名のメソッドは実装に無い（ADR 0085 の「現状」で確認済み）。実装が仕様を返す形は `textDocument/hover` で、返す文字列は `sigil spec` の塊（`SpecItem::text`）そのもの。契約の正規形（`requires`・`ensures`）と効果を含む。未対応の要求は `-32601` を返す。

## 決定

1. **`sigil/spec` という名のメソッドは実装しない。** LSP の仕様参照の窓口は `textDocument/hover` が担う（ADR 0043 決定 5 の「仕様参照」は hover で満たす）。位置を指定しない一括の取得（モジュール全体の仕様）は、CLI の `sigil spec --json`（欄は [json-output.md](../json-output.md)）が担う。
2. **hover と `sigil spec` の一致を本体の試験で固定する。** 同じ項目で hover の文字列と `sigil spec --json` の `text` が一致すること、LSP の診断と `sigil check --json` の診断（種類・位置・文言）が一致することは `tests/lsp_consistency_999.rs` が確かめる。確認方法は [lsp-consistency.md](../lsp-consistency.md) に置く。
3. **`sigil/spec` を実装しない理由。** 一般の LSP クライアント（エディタ・AI 用ツール）は標準の hover を既に話せる。独自のメソッド名を足すと、実装・試験・クライアント側の対応が増え、hover と二重の窓口になる（重複を作らない）。位置を指定しない用途は CLI が既に担う。

## 覆し方

- 独自のメソッドが要る用途（例: 位置を指定しない項目の一括取得を LSP の接続越しに行う）が実際に出たら、別 Issue で `sigil/spec` を実装する。そのとき本 ADR を「置き換え」にし、`tests/lsp_consistency_999.rs` の `lsp_has_no_sigil_spec_method_and_hover_is_the_spec_window` を更新する（この試験は名が無いことを固定している）。
- 本 ADR の状態を「却下」にすれば、ADR 0043 決定 5 の文言どおり（名の実装）へ戻す判断になる。

## 範囲外

IDE 同居時の起動確認（Atelier 側の Docker 試験。Atelier リポジトリ）、`sigil ide`（H4）、LSP の新しい機能。

## 正式判定の記録

typesafe-ai（`jev-1.13.0`）。入力と応答は [999-typesafe-input.json](records/999-typesafe-input.json)・[999-typesafe-output.json](records/999-typesafe-output.json)。

| 問い | 選ばれた案 | 確率（confidence） | 扱い |
|---|---|---|---|
| `sigil/spec` の扱い | `hover_is_the_window`（採用案）1.0、`implement_custom_method` 0.0、`implement_both_alias` 0.0 | 1.0（1.0） | 採用 |

確率は設計の正しさの証明ではない。
