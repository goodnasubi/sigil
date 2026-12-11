# P2-1 許可一覧と試験事例の対応表（Issue #1085・U-7）

[ADR 0039](decisions/0039-p2-1-javascript-output.md) 決定 1 の「標準操作の許可一覧」の各項目に、正常例と失敗例（または「操作固有の失敗がない」理由）を対応づけた記録。決定 6 の「許可一覧の各機能に正常例と必要な失敗例がある」を逐項で確かめるためのもの。

## 方法と限界

- 対象は `tests/js_emit_861.rs`・`863`・`865`・`867`・`869`・`874`・`877`・`880`・`tests/js_browser_879.rs`。各ファイルの試験ソース（Sigil）に当該操作の呼び出しが現れることを検索で確かめ、該当する試験関数の入力（境界値）を読んで正常例・失敗例を判定した。
- 「正常例」は、評価器と生成 JS の出力・停止・破棄を比べる試験（`*_match_evaluator`）の入力に操作の呼び出しがあること。「失敗例」は、同じ試験の入力に範囲外・空・桁あふれ・不正値が含まれ、停止または失敗側の値を比べていること。
- 呼び出しの出現は文字列検索による。各腕の網羅度（分岐ごとに事例があるか）までは確かめていない。
- Wasm 出力側の対応は本表の対象外（Wasm の事例は `tests/wasm_conformance_browser_953.rs` ほか。`docs/p2-completion-check.md` 参照）。
- 旧名 `String.len` は ADR 0055 で `char_count` へ改名済みで、本表は `char_count` で記す。

## 対応表

| 操作 | 正常例 | 失敗例（または操作固有の失敗の有無） |
|---|---|---|
| `.clone()` | `tests/js_emit_865.rs` `moves_clones_and_stops_with_live_aggregates_match_evaluator`、`js_emit_867.rs` `list_update_nesting_clone_and_moves_match_evaluator`、`js_browser_879.rs` | 操作固有の失敗なし（生存する集成値の破棄を伴う停止との組は 865 の同試験） |
| `to_float` | `js_emit_863.rs` `to_float_rounding_boundaries_match_evaluator`、`js_emit_869.rs` | 操作固有の失敗なし（丸め境界を比較） |
| `to_int` | `js_emit_865.rs` `to_int_and_parse_int_boundaries_match_evaluator` | 範囲外・非有限は `None`（失敗側の値を比較） |
| `Int.min_value` | `js_emit_869.rs` `int_rotations_and_arithmetic_shift_match_evaluator`（値を固定） | 操作固有の失敗なし |
| `Int.rotl`／`rotr`／`rotr32` | 同上 | 幅の不正値は 64 ビット扱い（試験で境界を比較）。停止なし |
| `Int.ashr` | 同上 | `js_emit_869.rs` `arithmetic_shift_out_of_range_stops_like_the_evaluator`（`Overflow` の停止を比較） |
| `String.char_count` | `js_emit_863.rs` `string_literals_and_char_count_match_evaluator`、`string_operations_match_evaluator` | 操作固有の失敗なし |
| `String.is_empty` | `js_emit_863.rs` `string_operations_match_evaluator` | 操作固有の失敗なし |
| `String.trim` | `js_emit_863.rs` `string_operations_match_evaluator`、`js_browser_879.rs` | 操作固有の失敗なし（Unicode 空白は文字列サンプルに含む） |
| `String.lines` | `js_emit_867.rs` `lines_and_as_bytes_match_evaluator` | 操作固有の失敗なし（CRLF・末尾の空行を比較） |
| `String.parse_int` | `js_emit_865.rs` `to_int_and_parse_int_boundaries_match_evaluator`、`js_emit_869.rs` | 不正形式・範囲外は `Err(ParseError)`（865 の期待値） |
| `String.as_bytes` | `js_emit_867.rs` `lines_and_as_bytes_match_evaluator`、`js_emit_877.rs` | 操作固有の失敗なし |
| `List.new`／`push`／`len`／`is_empty` | `js_emit_867.rs` `list_basic_operations_match_evaluator` ほか全段 | 操作固有の失敗なし |
| `List.get` | `js_emit_867.rs` `list_basic_operations_match_evaluator` | 範囲外は `None`（添字に `i64::MIN`・`-1`・`i64::MAX` を含む） |
| `List.get_mut` | `js_emit_867.rs` `list_update_nesting_clone_and_moves_match_evaluator` | 範囲外は `None`（添字 `-1`・長さ・`i64::MAX` を含む） |
| `List.map` | `js_emit_869.rs` `list_higher_order_operations_match_evaluator` | 操作固有の失敗なし（クロージャ内の停止は 869 の高階の試験） |
| `List.find` | 同上 | 見つからない場合は `None` |
| `List.max_by`／`min_by` | `js_emit_869.rs` `max_by_and_min_by_match_evaluator` | 空の一覧（長さ 0）を入力に含み、評価器と比較する。停止の種類までは読み切っていない |
| `List.sum` | `js_emit_867.rs` `list_basic_operations_match_evaluator` | `list_sum_overflow_is_a_stop_like_the_evaluator`（`Overflow` の停止） |
| `List.min`／`max` | `js_emit_867.rs` `list_basic_operations_match_evaluator` | 空の一覧で `StdRequiresViolated` の停止を比較（`list_min`・`list_max`） |
| `Option.is_some`／`is_none`／`take`／`unwrap_or`／`map`／`ok_or` | `js_emit_865.rs` `option_and_result_operations_match_evaluator`、`js_emit_869.rs` `option_and_result_higher_order_operations_match_evaluator` | `None` 側を同じ試験で比較。操作固有の停止なし |
| `Result.is_ok`／`is_err`／`unwrap_or`／`ok`／`map`／`map_err` | 同上 | `Err` 側を同じ試験で比較。操作固有の停止なし |
| `Bytes.new`／`with_capacity`／`from_list`／`len`／`is_empty`／`push`／`concat`／`extend` | `js_emit_867.rs` `bytes_operations_match_evaluator` | `from_list` は 0〜255 外の要素（-1・256・`i64::MIN`）を入力に含む |
| `Bytes.get`／`set`／`slice` | 同上 | 範囲外の添字・開始／終了・値（-1・256 ほか）を入力に含み、停止または `None` を比較 |
| `Bytes.to_string_utf8` | `js_emit_867.rs` `bytes_operations_match_evaluator` | `utf8_decoding_errors_match_evaluator_text`（不正 UTF-8 の `Err` 文言を比較） |
| `Bytes.push_u16_be`／`push_u32_be`／`push_u64_be`／`push_u32_le` | `js_emit_867.rs` `bytes_operations_match_evaluator`、`js_browser_879.rs`（`push_u32_be`） | 値の範囲外は入力に含む（`EDGE`） |
| `Bytes.read_u32_be` | `js_emit_867.rs` `bytes_operations_match_evaluator`（`bytes_read`） | 範囲外のオフセット（`i64::MIN`・-1・長さ超・`i64::MAX`）を入力に含み `None` を比較 |
| `console.log<T: Displayable>` | 全ファイル。`js_emit_865.rs` `console_log_of_aggregates_matches_the_evaluator_format`、`js_emit_867.rs` `console_log_of_list_and_bytes_matches_the_evaluator_format`、`js_emit_861.rs` `missing_or_invalid_host_log_is_rejected_before_running` | ホストの `log` の欠落・例外・Promise・再入は `js_emit_861.rs` `host_log_that_throws_returns_promise_or_reenters_is_a_host_failure` |

## 拒否の負例（ADR 0039 決定 5・6「拒否」）

- `js_emit_861.rs`: `unsupported_types_and_operations_are_rejected_before_writing`、`server_only_effects_are_rejected_before_writing`、`unsupported_diagnostic_names_function_chain_and_target`、`unsupported_entry_signature_is_rejected`、`entry_without_browser_target_is_rejected`。
- 各段の `operations_outside_stage*_are_rejected_before_writing`・`unsupported_helper_is_reported_with_the_call_chain`・`unsupported_rejected_before_output`（`863`・`865`・`867`・`869`・`874`・`877`）、`js_emit_880.rs` `unsupported_forms_stay_rejected_before_output`。

## 判定

- 標準操作の許可一覧の全項目に、評価器と生成 JS を比較する正常例がある（出現を検索で確認、主な試験の入力を読んで確認）。
- 操作固有の失敗がある操作（`to_int`・`parse_int`・`ashr`・`List.sum`・`List.min`／`max`・`List.get`／`get_mut`・`Bytes.from_list`／`get`／`set`／`slice`／`to_string_utf8`／`read_u32_be`・`console.log` のホスト失敗）には失敗例がある。`List.max_by`／`min_by` は空の一覧を入力に含み評価器と比較するが、停止の種類までは読み切っていない。
- したがって U-7（P1-4）は、**項目の対応は確認済み**。ただし分岐ごとの網羅度は、出現の検索と主な入力の確認に留まる限界を残す。
