# 0092: クライアントの検証結果表示（H4d）— 検証結果 API・状態の見せ方・単位（ADR 0085 決定 4 補足）

- **状態**: 承認（実装は [#1023](https://github.com/goodnasubi/sigil/pull/1023) でマージ済み。[正式判定](#正式判定の記録)は H4d 初版の決定と一致）
- **日付**: 2026-12-10（JST）
- **対象**: [Issue #1022](https://github.com/goodnasubi/sigil/issues/1022)（H4d）、レーン E
- **置き換え・補足の対象**: [ADR 0043](0043-p2-5-ide.md) 決定 1（画面 3）・決定 3（検査・検証結果の結び付けと状態モデル）、[ADR 0085](0085-p2-5-ide-alignment.md) 決定 4（H4d）、[ADR 0090](0090-ide-client-spec-view.md)（H4b の作法）、[ADR 0091](0091-ide-spec-diff.md)（H4c）
- **置き換え・補足された記録**: [ADR 0094](0094-contract-prover-adoption.md)（H4d の検査の単位）。本文は当時の記録として直さない。有効な決定は後の ADR に従う
- **決めないこと**: H4e（`sigil ide`・Docker）、Atelier、静的証明器の新設、反例探索。

## 背景

ADR 0043 決定 3 は、結果を `(SnapshotId, ModulePath, ItemName, CheckKind) -> CheckResult`（`status`・`diagnostics`・`counter_example`・`timestamp`）に結び付けると定める。一方 `sigil check --json`（H1。`src/check_status.rs`）は、**ファイル（モジュール）ごとに 3 件**（`TypeCheck`・`EffectCheck`・`ContractVerification`）を返し、`Passed`・`Failed`・`Unverified` だけを使う。「項目（関数）単位の状態は、最初の誤りで止まる検査では作れないため、今は持たない」と明記されている。この Issue は H1 の状態をそのまま使い、自前で導き直さないことを求める。

## 決定 1: 検査の単位はモジュール。項目の行は名前と診断の数だけ（状態を導き直さない）

- 結果はモジュール（スナップショットの中の `.sigil` ファイル。ADR 0091 決定 2 と同じ。相対パスの辞書順、16 個まで）ごとに、`sigil check --json` の `checks` を**そのまま** `CheckResult` として返す。`ItemName` に当たる細かさの状態は作らない。たとえば型検査が `Passed` のモジュールの全項目を「成功」、`Failed` のモジュールの診断が無い項目を「未検証」などと推測して並べない（コンパイラの出力に無い事実を作ることになるため）。
- 項目は `sigil spec --json` の項目（種類・名前）を並べ、**その項目に当たる診断の添字**だけを付ける。診断の行を含む項目は、項目の始まりの行（`span.line`）が診断の行以下で最後のもの（場所の対応づけだけで、状態の推測ではない）。行が不明（0 以下）・項目が無ければ対応づけない。`spec` が通らないモジュールは `items` を空にし、診断と検査の状態はそのまま出す（検査の結果を隠さない）。
- 画面にこの単位を明記する（「検査の単位はモジュールです（項目ごとの状態はコンパイラが持ちません）」）。項目ごとの状態が必要になったら、コンパイラ側（H1）を別 Issue で拡張し、この API の `items` に足す。

## 決定 2: API `GET /api/verification`（閉じた型、H4b・H4c の作法）

- 要求は `req` クエリの JSON `{"dir":<番号>,"snapshot":"<相対パス>"}`（欄の過不足・型の違い・JSON でないものは 400）。
- 応答は閉じた型 `Verification { snapshot, modules: [ModuleVerification { path, results: [CheckResult { kind, status, reason, diagnostic, counter_example, timestamp }], diagnostics: [{ kind, phase, line, col, message, item }], items: [{ kind, name, diagnostics: [Int] }] }] }`。型は `ide/client_dto.sigil` で共有する。
- **状態の語彙は変えない**。`kind` は `TypeCheck`・`EffectCheck`・`ContractVerification`、`status` は `Passed`・`Failed`・`CounterExample`・`Unverified`・`Stale`（ADR 0043 決定 3）。サーバーは `check --json` の値を確かめ、語彙の外・診断の添字が範囲外・形の違いは**黙って通さず 502**（`INVALID_SPEC_JSON`）にする。確かめる形: `checks` が 3 件で `TypeCheck`・`EffectCheck`・`ContractVerification` が 1 件ずつ（現行の H1 は常にこの 3 件。0 件・欠落・重複は「検査されていない」ことを成功と見分けにくくするため通さない）、各検査の `reason`（必須）・`counter_example`（無くてもよい）が null か文字列、`diagnostic`（必須）が null か診断の範囲内の整数、診断の `kind`・`phase`・`message` が文字列、`line`・`col`（必須）が null か整数。値を黙って落とさない。`Unverified` の理由はコンパイラの出力のまま渡し、`ContractVerification` の `Passed` はコンパイラが出さない限り作らない。
- `counter_example` は、コンパイラの検査の項目に `counter_example`（文字列）があればそのまま渡す。今は反例探索が無いので常に None。`timestamp` は、サーバーが検査を実行した時刻（Unix 秒、`std.os.clock` の `unix_seconds`。取れなければ None で、推測値を入れない）。1 回の要求の全結果で同じ値。
- 上限・失敗: 走査は H4a と同じ境界（`..`・絶対パス・リンク・ディレクトリでないものは 403、無いものは 404、1,000 件・50 MiB・深さ 32 は 413）。モジュール 17 個以上は 422（`TOO_MANY_MODULES`）、1 モジュール 501 項目以上は 422（`TOO_MANY_ITEMS`）、`check` の非 0・1 の終了は 422（`SPEC_FAILED`）、本文 1 MiB 以上は切り捨てず 502（`VERIFICATION_TOO_LARGE`。モジュールごとに積み上げて判定し、超えたら残りを組み立てない）。並行 4・30 秒・16 MiB は `process.run` が守る。1 要求あたりの最大は、モジュール 16 個×（`check` と `spec`）の 32 回のコンパイラ実行（直列、各 30 秒まで）。
- 既存の `GET /api/spec`・`/api/workspace`・`/api/spec_view`・`/api/spec_diff` と、`sigil spec --json`・`sigil check --json` の意味は変えない。読み取り専用で、任意コマンドの実行・`--trust-base` の変更・書き込みは受けない。`src/limits.rs`・`.github/CODEOWNERS` は変更しない。

## 決定 3: 画面 3 の見せ方（混同しない）

`ide/client.sigil` に、スナップショットの入力（`#snap-v`）、`#verify` ボタン、`#verify-status`・`#verify-summary`・`#verify-note`・`#verify-lines` を足す（`--client js`／`--client wasm` で同じ表示。`ide/build_stub.sigil` に同じ型のエンドポイントを足す）。

- 状態のラベル: `Passed`（型検査・効果検査）は「成功（Passed。契約の証明ではない）」、`Failed` は「失敗（Failed）」、`CounterExample` は「反例あり（CounterExample）」、`Unverified` は「未検証（Unverified）」（理由つき）、`Stale` は「陳腐化（Stale）」。**「証明済み」は出さない**。`ContractVerification` が `Unverified` のものは常に「未検証」と出る。
- **未実施**: 検査を実行する前は「未実施（まだ検査していません）」と出す（成功・未検証と別の状態）。
- **陳腐化**: 結果を出した後でスナップショットの入力を変えると、その結果は「[陳腐化: 入力が変わったため前回の結果]」と要約の「[陳腐化]」を付けて出す（結果は消さず、古いと分かる形で残す。再検査で消える）。**検査の途中で入力を変えた場合も同じ**: 応答が届いたとき、結果のスナップショットと現在の入力を突き合わせ、違えば陳腐化として出す（古い応答が新しい入力の結果に見えない。連続して検査を押して応答の順序が前後しても、最後に届いた結果は現在の入力と突き合わせて決まる）。サーバーは要求のたびに検査を実行するので、サーバーが `Stale` を作ることはない（コンパイラが出せば、そのまま渡す）。
- 診断は「診断 N: 行 L 桁 C [kind] メッセージ（項目 X）」、項目は「項目 kind name 診断 N 件」。時刻は「時刻(UNIX秒): N」（日時の整形は後段）。
- 失敗は黙らず状態に出す（400・403・404・413・422・429・502・504、形の不一致）。

## 検証

`tests/ide_verify_1022.rs`:
- 実のコンパイラを使うサーバーで、通るモジュール（`Passed`・`Passed`・`Unverified`）、型検査で失敗（`Failed`・`Unverified`（効果検査は完了していない））、効果検査で失敗（`EffectCheck` の `Failed`）、診断と項目の対応づけ、時刻、`ContractVerification` が `Passed` にならず「証明済み」が出ないことを確かめる。
- 偽のコンパイラで、`CounterExample`・`Stale`・反例の保持、語彙の外・診断の添字の範囲外・診断の形違い・種類の語彙違い・値を落とす形違い（`reason`・`diagnostic`・`line` の型違い、検査の件数・種類の過不足）の 502、本文 1 MiB 超（502）・項目 501 個（422）・モジュール 17 個（422）、モジュールが無いスナップショット、`spec` の失敗でも検査の結果を出すこと、`check` の異常終了（422）・JSON でない（502）、要求の形（400）、境界（`..`・絶対パス・空・ファイル・範囲外の `dir` は 403、無いものは 404、POST は 405）、リンクを辿らないことを確かめる。
- Chromium（Playwright）で、`--client js` と `--client wasm` の同じ操作列（未実施の表示・検証結果・入力変更による陳腐化・検査中の入力変更による陳腐化・存在しない・`..`・本文 1 MiB 超）の画面の文字列が一致し、状態の区別（成功・失敗・未検証・未実施・陳腐化）と「証明済みが出ない」ことを確かめる。

H4a〜H4c の試験（`ide_server_1006`・`ide_client_1011`・`ide_diff_1020`）と H2 の契約試験は変更せず通る。**未検証**: Chromium 以外（Firefox・WebKit）の実ブラウザ。

## 現状の制約（後段で扱う）

- 項目ごとの状態は持たない（決定 1）。型検査と効果検査は最初の誤りで止まるので、失敗したモジュールの診断は 1 件だけになる（H1 の仕様）。
- `Stale` はクライアントの入力変更による表示だけで、サーバーは作らない。ファイルの変更の検知・結果の保存（キャッシュ）は持たない。
- 時刻は Unix 秒の数字のまま出す。`dir` は画面で 0 に固定（H4b・H4c と同じ）。
- 比較中・検査中にファイルが書き換わると、表示がずれうる（`check` と `spec` は別実行で非原子的）。

## 正式判定の記録

H4d 初版は、H1 が返す結果の単位と ADR 0043 が想定する項目単位の違いを扱い、API の拒否条件と画面が伝える検査の意味を定める。このため、決定 1〜3 から下表の 5 点を正式判定にかけた。

起草時は実行環境から API に届かなかった。2026-12-11（JST）、[#1083](https://github.com/goodnasubi/sigil/issues/1083) で Codex Cloud から typesafe-ai（`jev-1.13.0`）を実行した。[入力 JSON](records/1083-adr0092-h4d-input.json)・[応答 JSON](records/1083-adr0092-h4d-output.json)。

| 問い | 選択 | 確率 | confidence |
|---|---|---:|---:|
| Q1 検査の単位（決定 1） | モジュール単位の状態を保持し、項目には名前と位置に対応する診断を表示（`module_passthrough`） | 0.75 | 0.62 |
| Q2 API の応答契約（決定 2） | 読み取り専用の GET と閉じた共有 DTO、異常なコンパイラ出力は 502（`closed_and_reject`） | 0.98 | 0.97 |
| Q3 上限と超過時の応答（決定 2） | アクセス境界と実行上限を継承し、件数・サイズの超過を明示的に拒否（`bounded_reject`） | 1.00 | 1.00 |
| Q4 状態表示（決定 3） | H1 の検査種別と状態を保ち、未実施・未検証・失敗を区別。H4d 初版では「証明済み」を表示しない（`faithful_status`） | 1.00 | 1.00 |
| Q5 陳腐化（決定 3） | 応答や保持中の結果と現在の入力を照合し、異なる場合は陳腐化と表示（`show_as_stale`） | 0.77 | 0.66 |

5 問とも [#1023](https://github.com/goodnasubi/sigil/pull/1023) の H4d 初版の決定と一致した。後段での静的証明と契約状態の表示は [ADR 0094](0094-contract-prover-adoption.md) に記録する。
