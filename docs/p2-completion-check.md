# P2 完了条件の検証記録（Issue #1026・再判定 Issue #1051・完了宣言 Issue #1091）

- **対象**: [ADR 0038](decisions/0038-p2-scope.md) の各段・P2 全体の完了条件、[ADR 0043](decisions/0043-p2-5-ide.md) 決定 7 の全 8 行
- **基準コミット**: `28cb5a4b46fe963044e105ad817ac3e08670d043`（2026-12-11 JST 時点の `origin/main`。[PR #1090](https://github.com/goodnasubi/sigil/pull/1090)＝Issue #1089（U-8）のマージ）。前回の基準は `f3c31167f3292eb2a37bf0d7a9dcd2c20701637b`（[PR #1050](https://github.com/goodnasubi/sigil/pull/1050)＝ADR 0094 段 4 のマージ直後）、初版は `0f305ae285c12d27f08736c979d6b23a5058d981`（[PR #1025](https://github.com/goodnasubi/sigil/pull/1025) マージ直後）
- **作成日**: 初版 2026-12-10（JST、Issue #1026）／再判定 2026-12-11（JST、Issue #1051。ADR 0094 段 5）／完了宣言 2026-12-11（JST、Issue #1091）
- **作成環境**: 初版 Codex Cloud／再判定・完了宣言 Claude Code（クラウドコンテナ）
- **結論**: **P2 完了を宣言する**（Issue #1091。見張りが判断の手順〔理念 → typesafe-ai jev-1.13.0〕で「宣言可能」と決定、確率 0.71・confidence 0.56。[決定記録](https://github.com/goodnasubi/sigil/issues/1091#issuecomment-7611281411)）。根拠は 3 つ。(1) 安全確認・承認の照合が**確認済み 55・未確認 0・該当なし 7**（[照合記録](p2-safety-approval-audit.md)。U-1〜U-10 を全て解消）。(2) ADR 0043 決定 7 の **P2-5 の 8 行がすべて「満たす」**（§2）。(3) main の全量 CI（`test` を含む）は、基準の直前の main `f403dfc`（Issue #1087 の記録更新までを含む）で成功を確認した（§1。最新の基準コミット `28cb5a4` の run は §1 に記した確定状況のとおり）。**この宣言は、残る限界を隠さずに行う**。完了条件のうち「一部」の 3 項（§3 の 2・3・4）は §4 の「既知の限界」として明示し、PR #1090 のレビュー指摘（P2 ×4）は宣言条件に含めず後続扱いとする（確率 0.87・confidence 0.74。§4）。宣言時点では Wasm の入口割り当て枯渇の回復を通常入口の試験範囲に限った。Issue #1096 の UI・通信経路を含む確認範囲は §2 P2-4 と §4.3 に記す。ADR 本文の決定は変えない。

## 0. 前回（`0f305ae`）からの変更点

| 項目 | 前回 | 今回 | 根拠 |
|---|---|---|---|
| P2-5 画面 3 検証結果 | 一部 | **満たす** | 証明核（#1043）・項目別結果（#1045）・版への結び付けと `Stale`（#1048）・画面 3 の表示と一致試験（#1050）。§2 の該当行 |
| P2-5 AI 向け LSP の維持 | 一部 | **満たす**（Issue #1055） | CLI・LSP・IDE の契約状態の自動比較（#1050）と、IDE 稼働中に診断・hover まで通す試験（`tests/ide_lsp_coexist_1055.rs`） |
| P2-5 画面 1 仕様表示 | 一部 | **満たす**（Issue #1060） | 運用上の限界 3 点（番号 0 固定・起動時スナップショット・走査上限）を「仕様として残す」と決め、画面に常時表示し、試験で固定した（`tests/ide_screen1_limits_1060.rs`）。§2・§3 |
| P2-5 その他 5 行 | 満たす | 満たす | 再実行で通過（§1）。IDE のブラウザ試験は PR #1059 以後 CI の `browser` ジョブで実行される（§1） |
| コンテナへ直接接続するブラウザ操作（§4 候補 5） | 未検証 | 試験を追加（Issue #1066） | `tests/container_direct_browser_1066.rs`。中継を挟まず、Chromium が公開ポートへ直接接続（IDE 3 画面・フルスタック通常・Bearer、js・wasm）。手元実行は 3 件成功。CI の `browser` ジョブでも、PR #1067 の head `d1c7ad9` で 3 件とも成功（§1 の job 149419120767） |
| main の全量 `test`（§4 候補 7、Issue #1068・#1091） | 段 1 の `7650599` だけ成功を確認。段 2〜4 を含む main は未確認 | 段 2〜4 を含む `30fd9e0` で成功（2434 件）。Issue #1087 までを含む main `f403dfc` でも**成功**（2441 件成功・40 件スキップ）。最新の基準 main `28cb5a4` も成功（2444 件成功・40 件スキップ。run 48722563908、§1・4.4） | run 48591697519・job 149346535516、run 48706416565・job 149726881893（§1） |
| 安全確認・承認の全件照合（Issue #1081、追補 #1083〜#1089） | 未検証 | Issue #1081 の照合時点は確認済み 42・未確認 13・該当なし 7。Issue #1083 の追補後は確認済み 46・未確認 9・該当なし 7。Issue #1085 の追補後は確認済み 49・未確認 6・該当なし 7（U-5・U-7・U-10 を解消）。Issue #1087 の追補（U-1 の所有者追認、U-9 の Firefox・WebKit の IDE 試験）後は確認済み 54・未確認 1・該当なし 7。Issue #1089 の追補（U-8）後は確認済み 55・未確認 0・該当なし 7 | [安全確認・承認の照合記録](p2-safety-approval-audit.md) §3 に追補結果を記録 |
| P2 全体 6 項 | 未達 1／一部 4／満たす 1 | **満たす 4／一部 2／未達 0**（Issue #1091 で再判定） | §3。一部の 2 項と項 4 の直接照合は §4 の既知の限界として明示 |
| P2 完了宣言 | 宣言不可 | **宣言する**（Issue #1091） | 冒頭の結論、§4 |
| P2-1〜P2-4 | 前回の判定 | 据え置き | 基準以後、これらの実装・試験の変更は #1031（HTTP 接続の異常停止）・#1032（標準署名の型引数の衝突）の局所修正のみ。`browser` ジョブは #1050 の head と main `266dd05` で成功 |

## 1. 照合の方法と限界

基準コミットのコード・試験・CI 定義を読み、GitHub Actions のジョブ結果と既存の実行記録を照合した。再判定では、加えて基準コミットの `main`（作業ブランチは `main` から作成）で次を**手元（Linux コンテナ、Chromium）で実行して通過を確認した**（`cargo test --release`）。
`ide_server_1006`（11）・`ide_client_1011`（4）・`ide_diff_1020`（6）・`ide_verify_1022`（3）・`ide_workspace_1038`（3）・`ide_cli_1024`（8）・`ide_request_limit_1028`（1）・`ide_contracts_1049`（4）・`lsp_consistency_999`（5）・`check_contracts_1044`（9）・`check_binding_1047`（6）・`check_status_995`（6）・`json_contract_997`（7）・`prove_1042`（13）。いずれも失敗 0。括弧内は通過した件数。

CI の結果は次のとおり。ジョブ結果と、各試験がどの条件で実行されるかを区別する。
- [PR #1050 の run 48572313581](https://github.com/goodnasubi/sigil/actions/runs/48572313581)（head `890fa6d`）: `changes`・`gate`・`browser`・`container`・`ide-container` が成功（全量 `test` は Pull Request ではスキップ。マージキューと main だけで実行する）。
- main `266dd05`（段 3 のマージ）の [run 48566766241](https://github.com/goodnasubi/sigil/actions/runs/48566766241): `browser`・`container`・`ide-container` と全量 `test`（[job 149250190594](https://github.com/goodnasubi/sigil/actions/runs/48566766241/job/149250190594)、nextest 2426 件実行・2426 件成功・37 件スキップ）が**成功**。
- main `2cb31e1`（PR #1054 のマージ）の [run 48585323318](https://github.com/goodnasubi/sigil/actions/runs/48585323318): 全量 `test`（[job 149301323903](https://github.com/goodnasubi/sigil/actions/runs/48585323318/job/149301323903)、2433 件実行・2433 件成功・37 件スキップ）は**成功**。run の結論は `failure`: `browser` ジョブ（[job 149301323435](https://github.com/goodnasubi/sigil/actions/runs/48585323318/job/149301323435)）が `playwright install --with-deps` の apt 取得失敗（`Unable to locate package ...`、「実ブラウザの導入」ステップ）で落ちたもので、差分の試験の失敗ではない（§5。修正は範囲外）。
- main `30fd9e0`（PR #1057 のマージ）の [run 48591697519](https://github.com/goodnasubi/sigil/actions/runs/48591697519): `browser`・`container`・`ide-container` と全量 `test`（[job 149346535516](https://github.com/goodnasubi/sigil/actions/runs/48591697519/job/149346535516)、nextest **2434 件実行・2434 件成功**・37 件スキップ、3505.7 秒）がすべて**成功**。`30fd9e0` は ADR 0094 の段 1〜5（PR #1043・#1045・#1048・#1050・#1053）と PR #1054・#1057 を祖先に持つ（`git merge-base --is-ancestor` で確認）。**段 2〜4 を含む main の全量 `test` の成功は、この run で確認した**。
- 取り消された run（後続の push による取り消しで、成否は**確認できていない**。成功には数えない）: `f3c3116`（[run 48575027353](https://github.com/goodnasubi/sigil/actions/runs/48575027353)）、`d2e2a5e`（[run 48579409535](https://github.com/goodnasubi/sigil/actions/runs/48579409535)）、`edd6698`（[run 48603042194](https://github.com/goodnasubi/sigil/actions/runs/48603042194)）、`8a80653`（[run 48615253672](https://github.com/goodnasubi/sigil/actions/runs/48615253672)）、`693f108`（[run 48619110806](https://github.com/goodnasubi/sigil/actions/runs/48619110806)）。`f3c3116`（段 4）の変更は、上の `2cb31e1`・`30fd9e0` の全量 `test` に含まれる。
- main `942c7b2`（PR #1067 のマージ）の run 48627141179 は、2026-12-11 04:24 JST の照会時点で待機中だった。後続の main の run で上書きされる位置づけのため、成功には数えず、確定した結果は次の 2 つで確かめる。
- main `f403dfc`（PR #1086 のマージ。Issue #1085 まで）の [run 48706416565](https://github.com/goodnasubi/sigil/actions/runs/48706416565): `browser`・`container`・`ide-container` と全量 `test`（[job 149726881893](https://github.com/goodnasubi/sigil/actions/runs/48706416565/job/149726881893)、nextest **2441 件実行・2441 件成功**・40 件スキップ、2942.1 秒）がすべて**成功**。
- 最新の基準コミット main `28cb5a4`（PR #1090 のマージ。Issue #1089＝U-8 を含む）の [run 48722563908](https://github.com/goodnasubi/sigil/actions/runs/48722563908): 2026-12-11 07:19 UTC（16:19 JST）に確定し、**全ジョブが成功**（`test` の job [149774427724](https://github.com/goodnasubi/sigil/actions/runs/48722563908/job/149774427724) は nextest 2444 件成功・40 件スキップ・5036.4 秒、`browser`・`ide-container`・`container` も成功、`changes`・`gate` は skipped）。詳細は 4.4。
- main の全量 CI が失敗した run は、§5 に原因を記録した。

IDE の Chromium 試験は、基準コミット（`f3c3116`）の時点では CI の `browser` ジョブの対象ではなく、全量 `test` ジョブのランナーには Playwright が無いため読み飛ばされる設計だった（`SIGIL_REQUIRE_BROWSERS` を設定しない限り失敗しない）。その後、PR #1059（Issue #1058）で `ide_client_1011`・`ide_diff_1020`・`ide_verify_1022`・`ide_workspace_1038`・`ide_cli_1024`・`ide_contracts_1049` が、PR #1063（Issue #1062）で `ide_screen1_limits_1060` が `browser` ジョブの Chromium ステップ（`SIGIL_REQUIRE_BROWSERS=chromium`）の対象になった。PR #1067 の head `d1c7ad9` の `browser` ジョブ（[job 149419120767](https://github.com/goodnasubi/sigil/actions/runs/48620990873/job/149419120767)）で、これらと `container_direct_browser_1066`（3 件）が実行され成功したことをログで確認した。ただし、全量 `test` ジョブでは今も読み飛ばされる。IDE の Firefox・WebKit の表示は、PR #1088（Issue #1087）で `browser` ジョブの対象に加わり、`ide_*` の 7 試験ファイルが両エンジンで成功した（[run 48709181472](https://github.com/goodnasubi/sigil/actions/runs/48709181472)・[job 149727951575](https://github.com/goodnasubi/sigil/actions/runs/48709181472/job/149727951575)、head `7a997ee`）。

- **満たす** — 条件を満たす成果物と検証の根拠がある。
- **一部** — 条件の一部を確認し、残る範囲がある。
- **未達** — 必要な成果物が欠けているか、完了条件の不成立を確認した。
- **未検証** — 対象の実行・記録を確認できていない。

Atelier の照合は [Issue #951 時点の記録（Atelier `92e35e6`）](https://github.com/goodnasubi/sigil/blob/0f305ae285c12d27f08736c979d6b23a5058d981/docs/p2-completion-check.md#adr-0083-の主張の確認atelier-92e35e6) を参照。今回は [ADR 0085 決定 3](decisions/0085-p2-5-ide-alignment.md) に従い、Sigil 本体の IDE を照合する。

## 2. ADR 0038 決定 1: 段ごとの完了条件

### P2-1 JavaScript 出力（ADR 0039 決定 6）

| 条件 | 根拠 | 判定 |
|---|---|---|
| 許可一覧の各機能に正常例と必要な失敗例 | `tests/js_emit_861.rs`〜`js_emit_880.rs`（PR #862・864・866・868・871・876・878・882） | 満たす（本体）。許可一覧の各標準操作と正常例・失敗例の対応は [対応表](p2-js-allowlist-correspondence.md)（Issue #1085）で確認した（分岐ごとの網羅度は主な試験の入力を読んだ範囲） |
| SIR 評価器との値・契約・停止・破棄・外部作用の比較 | `tests/js_browser_879.rs`、`tests/js_emit_8*.rs` | 満たす（本体） |
| Chromium／Firefox／WebKit での比較 | CI `browser` ジョブ（`.github/workflows/ci.yml`、Playwright を sha512 固定、PR #885）が `js_browser_879` を 3 エンジン必須で実行 | 満たす（本体）。検証済み版は [browser-verification.md](browser-verification.md)（Chromium 159.0.8154.6／Firefox 159.0／WebKit 27.2、CI 実績） |
| Node.js・Wasm なしで小さいブラウザ利用例を import 実行 | `examples/14-browser-js/`（`counter.mjs`の鮮度検査あり） | 満たす（本体） |

### P2-2 UI モデル（ADR 0040 決定 7）

| 条件 | 根拠 | 判定 |
|---|---|---|
| カウンター・入力検証・一覧更新を実ブラウザで操作 | `tests/ui_browser_892.rs`・`ui_browser_894.rs`・`ui_browser_896.rs`、`tests/ui_programs_896/`（PR #891〜#897） | 満たす（本体） |
| 効果検査の負例・安全な表示・寿命とホスト・核の一致 | `tests/ui_stage1_883.rs`〜`ui_stage6_896.rs`、`ui_check_887.rs`、`ui_sir_contract_889.rs` | 満たす（本体） |
| 3 エンジンの最低対応版の記録 | [browser-verification.md](browser-verification.md)（Issue #945）。Playwright 1.65.2 固定と CI `browser` ジョブのログ（run 48137381057）から Chromium 159.0.8154.6／Firefox 159.0／WebKit 27.2 を記録。意味は「CI で通った版（検証実績）」で、対応を約束する下限ではない | 満たす（本体）：版の記録あり。ただし検証済み版より古い版（ADR の机上見積り Chromium 67／Firefox 68／Safari 14 を含む）はすべて未検証 |
| composition（IME）の取り消し等の後続修正 | PR #902・#904・#906 | 満たす（本体） |

### P2-3 フルスタック（ADR 0041 決定 7）

| 条件 | 根拠 | 判定 |
|---|---|---|
| 1 正常系の疎通（UI → 型付き要求 → サーバー → 画面更新） | `tests/fullstack_911.rs`（HTTP クライアントでの疎通、8 件）に加え、`tests/fullstack_browser_949.rs`（Issue #949）が `sigil build --target fullstack --emit js\|wasm` の成果物をホストで起動し、実ブラウザで `/index.html`（`boot.mjs` が `mount`）の入力・送信ボタンを操作 → `client.fetch` → サーバー応答 → `update` → 画面更新（`hi ann\|42`・`hi bob\|0`）を確認。範囲外の年齢（200・-1）は 422 で拒否され画面に `422` と出る。CI `browser` ジョブ（PR #950、run 48150290579、job 147775399799、head `c946403`） で Chromium 159.0.8154.6／Firefox 159.0／WebKit 27.2 の 3 エンジン × JS／Wasm 両出力が通過（版の根拠は [browser-verification.md](browser-verification.md)） | 満たす（本体）：実ブラウザ 3 エンジンで画面更新まで確認。限界: ブラウザとサーバーの間に試験用の中継を挟む（応答は sigil のサーバーのもの）。Bearer 認証経路（`client.fetch_auth`）の実ブラウザ操作は `tests/fullstack_bearer_browser_1001.rs`（Issue #1001）で確認（正しいトークンの画面更新、署名違い・期限切れ・audience 違いの 401 が画面に `401`、形式不正・空の通信前 `InvalidToken`、直接要求の 401 と `WWW-Authenticate: Bearer`、生成物に鍵・トークンが無いこと）。CI `browser` ジョブ（PR #1002、run 48319250380、job 148357085175、head `c5bc02d`）で Chromium 159.0.8154.6／Firefox 159.0／WebKit 27.2 の 3 エンジン × JS／Wasm 両出力が通過（ホスト: `1 passed`、コンテナ: Docker 29.4.2 で `1 passed`）。コンテナ内の実ブラウザ確認は条件 4 |
| 2 境界防御（400/422/401/413、秘密非漏洩） | `tests/fullstack_911.rs`、PR #910 | 満たす（本体） |
| 3 生成物の秘密混入走査 | `tests/fullstack_911.rs`（`scan_flags_server_only_names_secrets_and_connection_strings`） | 満たす（本体） |
| 4 P1 コンテナでサーバー起動し、実ブラウザ／自動化クライアントから同一オリジンで静的配信と API が完結 | `tests/fullstack_container_947.rs`（Issue #947、PR #948）が fullstack 成果物を `FROM scratch`・非 root（65532:65532）のコンテナで起動し、公開した 1 つのポート（同一オリジン）へ自動化クライアント（Rust の TCP クライアント）で、静的配信（`/`・`/index.html`・`/app.mjs`・`/boot.mjs` がホストの生成物とバイト一致、MIME・`nosniff`・CSP）、型付き API の正常応答、境界拒否（400／422／405／404／413）を確認。CI `container` ジョブで実行（run 48142643629、job 147748331720、head `11efe3a`、Docker 29.4.2、`1 passed`）。CSP／MIME は PR #914 で ADR 補足 | 満たす（本体）：自動化クライアントでの確認。実ブラウザでの確認は `tests/fullstack_bearer_browser_1001.rs` の `#[ignore]` 試験（Issue #1001）が、同じ成果物を `FROM scratch`・非 root（65532:65532、鍵と audience は `docker run -e` で渡しイメージに入れない）のコンテナで起動し、静的配信と認証つき API（Bearer の正常系・401）を 3 エンジン × JS／Wasm 両出力で確認。CI `browser` ジョブ（PR #1002、run 48319250380、job 148357085175、head `c5bc02d`）で Chromium 159.0.8154.6／Firefox 159.0／WebKit 27.2 の 3 エンジン × JS／Wasm 両出力が通過（ホスト: `1 passed`、コンテナ: Docker 29.4.2 で `1 passed`）。**限界（未確認として残す）**: ブラウザは試験の中継サーバー（1 つのオリジン）のページを開き、`Authorization` を含む要求をコンテナの公開ポートへ中継する。この 1001 の試験としては、ブラウザがコンテナの公開ポートへ**直接**つながる形ではない（静的配信・API・認証の応答はコンテナ内のサーバーのもの）。直接接続と、認証なしの通常経路のコンテナ内の実ブラウザ操作は、Issue #1066 の `tests/container_direct_browser_1066.rs`（中継を持たない。Chromium、js・wasm、手元実行の記録）で確認した |

### P2-4 Wasm 出力（ADR 0042 決定 7）

| 条件 | 根拠 | 判定 |
|---|---|---|
| 値・契約・停止・破棄・外部作用の 3 実行一致（共通適合例の流用） | `tests/wasm_emit_915.rs`・`wasm_emit_917.rs`・`wasm_boundary_925.rs`・`wasm_refined_926.rs`（PR #916・918・925・928〜934） | 満たす（本体）。ただし実行は Node.js 系が中心（下の行を参照） |
| Wasm と JS の実ブラウザ（3 エンジン）での実行 | `tests/wasm_browser_943.rs`（Issue #943）が `--emit wasm --ui` と `--emit js --ui` の生成物を実ブラウザの ES module として読み込み、カウンター・update オーバーフロー停止・入力検証・一覧更新の同一操作列を実行して期待値と JS／Wasm 間の一致を比較。CI `browser` ジョブの対象に追加済み（`SIGIL_REQUIRE_BROWSERS=chromium,firefox,webkit`）。CI `browser` ジョブ（PR #944、run 48137381057）で Chromium 159.0.8154.6／Firefox 159.0／WebKit 27.2 の 3 エンジンとも通過（版の根拠は [browser-verification.md](browser-verification.md)） | 満たす（本体）：UI 小アプリを 3 エンジンで JS／Wasm 同一操作比較済み。フルスタック小アプリは下の行で別途確認 |
| 解放の完全性（生きているブロック数 0） | `tests/wasm_emit_917.rs` ほか | 満たす（本体）※根拠の逐項確認は未実施 |
| 停止（スタック枯渇・`memory.grow` 失敗・`internal` の区別） | `tests/wasm_exhaust_935.rs`（PR #936）、`wasm_ui_entry_reset_939.rs`（PR #940）、`tests/wasm_boundary_exhaust_1089.rs`（Issue #1089）、`tests/wasm_ui_boundary_exhaust_1096.rs`（Issue #1096） | 満たす（本体）。通常入口 3 形（`start`・`start_with_prefix`・`start_refined`）の引数変換と、Issue #1096 の UI 文字列入力・通信応答の境界変換で、`ResourceExhausted` と解放を代表例で確認した。同じインスタンス・入口での再実行は試験でインスタンスを固定した通常入口の確認に限る。UI・通信経路は停止時にマウントを閉じる（§4.3） |
| 生成物（validate・import/export・ハッシュ不一致・決定性） | `tests/wasm_cli_923.rs` | 満たす（本体） |
| 拒否（未対応区分・黙って JS へ切り替えない） | `tests/wasm_cli_923.rs`、`wasm_emit_9*.rs` | 満たす（本体） |
| 小アプリを同じソースから JS／Wasm の両方で生成し実ブラウザで同じ操作 | 上記 `tests/wasm_browser_943.rs`（UI 小アプリ 3 種＋停止例）。Wasm 固有の拒否として `.wasm` を 1 バイト足すと SHA-256 不一致で `mount` が失敗（`ok=false`）することも実ブラウザで確認。P2-3 の型付き要求応答の小アプリは `tests/fullstack_browser_949.rs`（Issue #949）が JS／Wasm 両出力を同一操作列で実行し、画面の表示テキストと HTTP ステータス（200／422／400／405）の一致を比較。Wasm 版は `index.html` の CSP が `'wasm-unsafe-eval'` を許し `/app.wasm` が `application/wasm`、JS 版は許さず `.wasm` は 404。CI `browser` ジョブ（PR #950、run 48150290579、job 147775399799、head `c946403`） で 3 エンジン通過 | 満たす（本体）：UI 小アプリ（#943）とフルスタック小アプリ（#949）を 3 エンジンの実ブラウザで JS／Wasm 同一操作比較済み（CI 実績）。限界は P2-3 条件 1 と同じ |
| 共通の適合例を Wasm 出力で実ブラウザ実行し、評価器・JS 出力と比較（ADR 0039 決定 6・ADR 0042 決定 7） | `tests/wasm_conformance_browser_953.rs`（Issue #953・#955）。31 事例モジュール（`float_bits` を含めすべて JS／Wasm 共通。算術・Float／String・構造体／列挙型／Option／Result・List／Bytes の基本操作・契約／篩型・契約違反の停止・外部作用 `console.log`（Int・String・Bool・Float・Unit））を JS／Wasm 両出力（`--trace-drops`）で実行し、評価器と **出力の列**・値・停止（種類・関数・行・`during`）・破棄の列を完全一致で比較。`host.log` の失敗（例外・Promise・getter の例外・欠落）を言語上の停止（桁あふれ）が後に控える場合も含め、JS と Wasm で失敗の種類・出力・破棄の列が一致することも確認。境界の型不正の拒否、改ざんした `.wasm` の拒否も確認。CI `browser` ジョブ（run 48198947648、job 147946039306、head `6db1734`）で Chromium 159.0.8154.6／Firefox 159.0／WebKit（UA `Version/60.5`）の 3 エンジンを必須指定で通過（#955 時点は run 48177193275、job 147870598538、head `f5dcb83`）。#957 で `console.log` の Float（NaN・±inf・-0.0・非正規化数・最大値・ちょうど半分の桁・指数なしの長い表記）を Wasm の中だけで文字列化し、`console_float` 11 事例（構造体の Float 欄・`List<Float>` の破棄記録を含む）（停止例を含む）の出力・値・停止・破棄が評価器・JS と一致 | 一部：値・出力（Int・Float・Bool・Unit・String の `console.log`）・契約／算術／篩型の停止・破棄・`host.log` 失敗は満たす（本体、CI 実績）。UI／フルスタックでは言語規則上 `console.log` を実行できないため対象外（JS 出力も同じ検査で非対称なし。Issue #963）。集成値の `console.log` は `Displayable` 外で検査器が拒否するため対象外。`String.trim`／`lines` は Wasm でも実行でき、`str_trim_lines` 事例（空・空白のみ・改行のみ・`\r\n`・Unicode 空白・停止時の `List<String>` の破棄を含む。Issue #965）を評価器・JS と比較する（CI `browser` ジョブ（run 48207639341、job 147975551660、head `df34321`）で Chromium／Firefox／WebKit の 3 エンジンを必須指定で通過）。`Bytes` の操作（`as_bytes`・`set`・`slice`・`concat`・`extend`・`from_list`・`to_string_utf8`・`push_*`・`read_u32_be`）も Wasm でも実行でき、`bytes_ops`・`bytes_utf8` 事例を評価器・JS と比較する（Issue #969）。`List.map`／クロージャ（捕捉あり・なし・名前つきの関数。Issue #971）も実行でき、`list_map`・`list_map_heap` 事例を比較する。`List.min`／`max`／`find`／`max_by`／`min_by`／`sum`（Float）も Wasm でも実行でき、`list_agg`・`list_agg_key`・`list_agg_stop` 事例を比較する（Issue #975）。`Option`／`Result` の `unwrap_or`／`map`／`ok_or`／`ok`／`map_err` も Wasm でも実行でき、`opt_res`・`opt_res_heap_stop` 事例を比較する（Issue #978）。`ct_eq` も JS・Wasm の両方で実行でき、`ct_eq` 事例を評価器と比較する（Issue #983。26 事例モジュール全体をCI `browser` ジョブ（run 48256173810、job 148138566551、head `32b72af`）で Chromium／Firefox／WebKit の 3 エンジンを必須指定で通過）。`Shared<Cell<T>>`・`Cell<T>`・`Shared<T>`（`T` は Int・Float・Bool・String。局所の値としてだけ）も JS・Wasm の両方で実行でき、`shared_cell` 事例を評価器と比較する（Issue #983・第 2 段）。`Shared`／`Cell` の中身が構造体・列挙型・一覧でも実行でき、`shared_cell_aggregate` 事例を評価器と比較する（Issue #983・第 3 段）。`Shared`／`Cell` を構造体の欄・一覧の要素・クロージャの捕捉に持つ形も実行でき、`shared_cell_fields` 事例を評価器と比較する（第 4 段）。入れ子の `Shared`／`Cell` も実行でき、`shared_cell_nested` 事例を評価器と比較する（Issue #988）。入口の境界に箱を出す形は ADR 0084 決定 2 により生成前拒否を維持する（残りの「一部」の理由ではなく、決定済みの対象外）、`Path`（言語規則で `targets browser` に出せないため対象外。下の第 2 段の項）。`Int` の回転・`ashr` も Wasm でも実行でき、`int_bits`・`int_ashr_range` 事例を評価器・JS と比較し、`Float.to_bits`／`from_bits` は `float_bits` 事例の ±0.0・±inf・非正規化数・最大有限値・NaN を評価器・JS・Wasm で比較する（Issue #1070）。NaN は NaN 同士を比較し、符号・ペイロードの一致は求めない |
| 性能の記録（合否に含めない） | §4 項目 6 に `float_bits` の JS／Wasm 比較を記録 | 計測済み（初版の合否条件外） |

**既知の限界**。境界側の回復は通常入口 3 形と UI・通信経路の代表例を試験で確認した。公開 `invoke` は呼び出しごとにインスタンスを作る。UI・通信経路では失敗したマウントでのイベント配送が終了する（§4.3）。言語内の単一の大きな割り当て（巨大な値の `clone` など）や、予備域に収まらない破棄用の作業スタックは内部 trap の範囲に残る。[ADR 0042](decisions/0042-p2-4-wasm-output.md) を参照。

### P2-5 仕様レビュー IDE（ADR 0043 決定 7）

| 条件 | 最新 main の根拠 | 判定 |
|---|---|---|
| 単一 Docker 配布物 | H4e（PR #1025）の `docker/ide/Dockerfile` は musl 静的リンクの `sigil` と事前生成した JS／Wasm キャッシュを `FROM scratch` に収め、非 root で起動する。`tests/ide_container_1024.rs` はイメージをビルド・起動し、ホストの HTTP クライアントで既定 JS の静的配信と 3 画面の API を確認する。マウントなしの起動も試す（[PR #1025 の CI `ide-container`](https://github.com/goodnasubi/sigil/actions/runs/48499396539/job/148989876366)）。 | **満たす**。単一コンテナの単独起動を確認（再判定: PR #1050 の head と main `266dd05` の `ide-container` が成功。画面 3 の契約表示を含む現行のクライアントでビルド・起動できる）。実ブラウザからコンテナに直接つなぐ操作（`--client js` と `--client wasm` の両方）は Issue #1066 の `tests/container_direct_browser_1066.rs` で行う（手元実行の記録。CI の実行結果は §0 の注記を参照）。`--read-only` での起動は未検証。 |
| 画面 1 仕様表示 | H4a（PR #1009）の `/api/spec` と H4b（PR #1013）の `/api/spec_view` は `ide/server.sigil` から `sigil spec --json` を呼び、後者は表示用 DTO に詰め替える。`ide/client.sigil` の `view` はパス入力、モジュール名、項目と検査の一覧を表示する。Issue #1038 で、サーバーに型付きの `GET /api/workspace_view?req={"dir":<番号>}`（起動時のスナップショットで、通常ファイルだけ。リンクは載らない）を足し、クライアントに「ワークスペース」ボタンと階層ツリー（`.sigil` ファイルをディレクトリの入れ子で表示し、選んだファイルを既存の `/api/spec_view` へつなぐ）を足した。`tests/ide_client_1011.rs` は実コンパイラ出力の関数・契約の文字列とエラー表示を、`tests/ide_workspace_1038.rs` は 2 階層以上・複数モジュールの階層表示、選んだモジュールの項目・契約（`Unverified`）の表示、空・モジュールの無いワークスペース、リンク・許可ディレクトリ外・`.sigil` 以外が載らないこと、欄の検査（400）・範囲外の番号（403）・非 GET（405）を、Chromium で `--client js` と `--client wasm` の同一表示として確認する（PR #1038 の手元実行記録）。 | **満たす**（Issue #1060）。パス指定の表示と、ワークスペースの階層からの選択は動く。運用上の限界 3 点は**仕様として残す**と決め、利用者に見える形にした。(1) 画面は許可ディレクトリの番号 0 だけを表示する（API の `dir` は他の番号も受け付けるが、画面から選ぶ UI は無い。許可ディレクトリの範囲外は 403 のまま）。(2) 階層は起動時のスナップショットで、起動後のファイルの増減は反映しない（反映するにはサーバーを再起動する。ADR 0043 決定 2 のスナップショットの扱いと同じ）。(3) 階層に出すのは `.sigil` だけで、走査の上限（1,000 件・50 MiB・深さ 32）を超えるワークスペースでは、サーバーが起動時に終了値 3 で止まり、階層は出ない（上限は ADR 0043 の安全境界で、緩めない）。3 点は `ide/client.sigil` が `#tree-note` に常時表示し、`tests/ide_screen1_limits_1060.rs` が、複数の許可ディレクトリでの番号 0 だけの表示と注記（`--client js` と `--client wasm` の同一表示、Chromium）、起動後の追加・削除が API の応答に出ないこと、深さの上限超過で終了値 3 になること、範囲外の番号が 403 になることを固定する（Issue #1060 の手元実行記録）。契約の証明済み・実反例の表示は画面 3 の条件で、下の行で扱う。 |
| 画面 2 仕様差分 | H4c（PR #1021）の `/api/spec_diff` は指定した二つのディレクトリにある仕様をモジュール・項目・欄単位で比較し、`ide/client.sigil` が追加・削除・変更と変更前後の値を表示する。`tests/ide_diff_1020.rs` は実コンパイラで追加・削除・変更・リネームの扱いを、偽のコンパイラで span を除くツリー全体の比較を、Chromium で表示を確認する（PR #1021 の実行記録）。 | **満たす**。指定した二版の構造差分を表示する。ディレクトリの内容は比較中に固定されない。 |
| 画面 3 検証結果 | ADR 0094 段 1〜4。①証明核 `src/prove/`（PR #1043、`docs/contract-prover-subset.md`、`tests/prove_1042.rs`）。②`src/check_status.rs` と `sigil check --json` の `contracts`（項目別。`Passed` は決定 2 の 5 条件を満たすものだけ、`CounterExample` は評価器で再現できたものだけ、それ以外は分類つきの `Unverified`。PR #1045、`tests/check_contracts_1044.rs`）。③版への結び付け（`digest`・`checked_at`、検査中のソース変更は `Stale`。PR #1048、`tests/check_binding_1047.rs`）。④画面 3（`/api/verification` は `contracts` をコンパイラの出力のまま通し、形が想定と違えば 502。クライアントは項目ごとに「証明済み」「反例あり（反例つき）」「未検証（理由の分類）」「陳腐化」を出し、「証明済み」は `Passed` の項目からだけ出る。型検査・効果検査の `Passed` は「成功（契約の証明ではない）」）と、CLI・LSP hover・IDE の項目別状態の自動比較（PR #1050、`tests/ide_contracts_1049.rs`、`tests/ide_verify_1022.rs`）。ADR 0094 決定 5 の補足（読む側の `digest` 照合は、結果を保持して後で使う読む側では必須。IDE サーバーは要求ごとに検査して保存しないので要しない）は `docs/json-output.md`。 | **満たす**。ADR 0043 決定 7 の 5 状態（型検査合格・契約証明済み・反例あり・未検証・陳腐化）が識別され、型検査合格は証明済みと表示されない（負例: `Unverified`・`CounterExample`・`Stale`・型検査と効果検査の `Passed` から「証明済み」が出ない）。反例は評価器で再現できたものだけ。限界: ①証明器の対象は小さい部分集合（ループ・`old`・再帰・除算・`impl` の関数などは `Unverified`（`OutOfScope`）。「満たす」は表示と識別の条件で、多くの契約が証明されるという意味ではない）。②IDE のブラウザ表示（js/wasm 同一表示）は CI の `browser` ジョブで Chromium・Firefox・WebKit の 3 エンジンで実行される（Issue #1058・#1087。§1）。③LSP の hover の反例の再現はディスクの内容で行うため、未保存の編集があると `UnreproducedCandidate` の `Unverified` になる（反例を偽らない側）。hover の項目同定と同期証明は [Issue #1052](https://github.com/goodnasubi/sigil/issues/1052)。 |
| クライアント両出力 `--client js\|wasm` | H4e の `src/ide.rs` は `--client` を検査し、選んだ出力をサーバーに渡す。`tests/ide_cli_1024.rs` の `flags_take_effect` が Wasm の配信を、`three_screens_render_identically_for_js_and_wasm` が同じ Chromium 操作で 3 画面の DOM と Wasm の MIME を確認する（PR #1025 の手元実行記録、時刻は比較対象外）。 | **満たす**。ホスト上の Chromium で両出力を照合（再判定でも `ide_cli_1024`・`ide_client_1011`・`ide_diff_1020`・`ide_verify_1022`・`ide_workspace_1038`・`ide_contracts_1049` の js／wasm 同一表示が手元で通過）。IDE の js／wasm 同一表示は CI の `browser` ジョブで Chromium・Firefox・WebKit の 3 エンジンとも成功した（Issue #1087、§1）。限界: ブラウザからコンテナに直接つなぐ形は Chromium だけ（Issue #1066）。 |
| AI 向け LSP の維持 | H3（PR #1000）の `tests/lsp_consistency_999.rs` は `sigil check --json` と LSP 診断、`sigil spec --json` の `text` と `textDocument/hover` の一致を確認する（PR #1050 で、hover の末尾の契約の行は型検査・効果検査を通った文書の契約を持つ関数だけに付くよう更新）。`tests/ide_contracts_1049.rs` の `cli_lsp_and_ide_agree_on_every_contract_item` は、同じ入力で CLI の `contracts`・IDE の `/api/verification` の `contracts`・LSP の hover の契約の行の項目別状態が一致することを確認し、`lsp_hover_adds_no_contract_line_for_a_file_that_fails_the_checks` は検査を通らないファイルで hover が「証明済み」を出さないことを確認する。H4e の `lsp_keeps_working_while_the_ide_runs` は IDE の HTTP 応答と、同時起動した LSP の `initialize` 応答を確認する。Issue #1055 の `tests/ide_lsp_coexist_1055.rs` は、`sigil ide` の稼働中に `sigil lsp` を起動して文書を開き、型誤りの版・直した版の診断（種類・行・文言は `sigil check --json` と一致）と hover（型誤りの版は契約の行なし、直した版は「証明済み（Passed）」で IDE の `contracts` と一致）を取り、IDE を起動しない基準の結果と一致すること、LSP の操作の間も IDE の API が応答し、前後で `/api/verification` の応答が変わらないことを確認する。 | **満たす**（Issue #1055 の再判定）。CLI・LSP・IDE の契約状態の自動比較と、IDE 稼働中の診断・hover の試験（上記）が揃った。試験は Playwright を要さず、全量 `test` ジョブで実行される（main `f403dfc` の全量 `test` が成功、§1）。限界: IDE の画面をブラウザで操作しながらの LSP の同時操作は対象外。 |
| 安全境界の防御 | `ide/server.sigil` は許可先を検査し、固定のコンパイラをシェルを介さず起動する。`tests/ide_server_1006.rs` はパス・リンク・不正な許可番号・非 GET・起動時の `--trust-base` の拒否と固定引数を、`ide_client_1011`・`ide_diff_1020`・`ide_verify_1022` は各 API／静的配信の境界を確認する。H4e の外部待ち受けとコンテナでも拒否を試す。 | **満たす**（試験対象のパス・コマンド境界）。コンテナでは `/workspace` への明示的な読み取り専用マウントで照合した。 |
| 並行・上限の遮断 | H4a の `tests/ide_server_1006.rs` はネイティブサーバーで同時解析 4 件を通し 5 件目を即時 429 とする。評価器では単一コンパイラ実行の時間切れを 504、出力超過を 502 とし、出力超過後は再び 200 を返すことを確認する。起動時走査の 1,000 件／50 MiB と、各画面 API の 1 MiB 未満の応答制限にも負例がある。Issue #1028 の `tests/ide_request_limit_1028.rs` は要求全体の期限超過で 504（`ANALYSIS_TIMEOUT`）、直後の別要求で 200、`/api/spec` の最終 JSON は 16 MiB ちょうどなら 200、1 バイト超えると 502（`RESPONSE_TOO_LARGE`）になることを検証する。 | **満たす**（ネイティブサーバー）。`/api/spec`・`/api/spec_view`・`/api/spec_diff`・`/api/verification` は、ハンドラーの入口で単調時計による 30 秒の期限を設定する。解析処理を 30 秒のタスク期限で囲い、コンパイラには残り時間を渡す。応答を返す前にも期限を確認する。Docker の試験範囲は起動・配信・パス境界まで。 |

H4b〜H4e の Chromium 操作の根拠は、各 PR の手元実行記録と上記テストの検査内容。基準コミット（`f3c3116`）の `.github/workflows/ci.yml` の `browser` ジョブは IDE のテストを実行対象に含めていなかったため、その時点の緑は IDE のブラウザ操作実績に数えなかった。PR #1059 以後は `browser` ジョブが IDE のテストを実行する（上の §1。§4 の候補 4 は対応済み）。`ide-container` はブラウザを介さず HTTP までを確認する。

## 3. ADR 0038「P2 全体の完了条件」

ADR 本文の 4 項を、従来の記録と同じ 6 つの観点で判定する。本文 1 を成果物・両出力、本文 4 を検証記録・P1 残課題に分けた。Issue #1091 の再判定で、未達 0・一部 2・満たす 4 になった（項 4 は PR #1093 で改訂した ADR 0038 の文面で判定）。

| # | 条件 | 判定と根拠 |
|---|---|---|
| 1 | 各段の成果物と完了条件（本文 1） | **満たす（本体）**。P2-1〜P2-5 の成果物は存在する。P2-1〜P2-4 は §2 の各行を満たし、P2-5 は §2 の 8 行がすべて満たす（画面 1 は Issue #1060、停止の区別は Issue #1089 で満たすに変わった）。Issue #1096 で確認した Wasm の停止時の解放は、通常入口・UI・通信経路の測定ケースに限る（§2 P2-4、§4.2、§4.3）。 |
| 2 | 同じ UI／フルスタック適合例と共通の検査・意味論（本文 1） | **一部（既知の限界として宣言に含める）**。`wasm_browser_943`・`fullstack_browser_949`・`fullstack_bearer_browser_1001` が同じソースの両出力を実ブラウザで比較。`wasm_conformance_browser_953` が SIR 評価器と値・停止・破棄・出力を比較する（[基準直前の browser ジョブ](https://github.com/goodnasubi/sigil/actions/runs/48499396539/job/148989876398)）。`float_bits` は JS／Wasm 共通の適合例に移行した（Issue #1070）。許可一覧の照合結果は §4 項目 6。ブラウザからコンテナの公開ポートへの直接接続は、Issue #1066 の `tests/container_direct_browser_1066.rs` で IDE・フルスタック（通常・Bearer）の js・wasm を確認した（Chromium だけ）。残る差: `ui.display` は JS が Float・Unit も扱い Wasm は Int・Bool・String に限る。`UiNode<Int>`（整数イベント）は Wasm が明示的に拒否する（§4 項目 6）。 |
| 3 | P1 配布形態の IDE、3 画面の一連の操作、両出力の選択（本文 2） | **一部（既知の限界として宣言に含める）**。`docker/ide/Dockerfile` の起動と 3 API の疎通は [PR #1025 の ide-container](https://github.com/goodnasubi/sigil/actions/runs/48499396539/job/148989876366) で確認し、以後の main でも `ide-container` は成功している。両出力の同一表示は `ide_cli_1024` ほかが CI の `browser` ジョブで Chromium・Firefox・WebKit の 3 エンジンで通る（Issue #1058・#1087）。コンテナへ直接つないだ両出力のブラウザ操作は Issue #1066 の `tests/container_direct_browser_1066.rs`（Chromium）で確認した。契約証明済み・実際の反例を版に結び付ける経路は ADR 0094 段 1〜4（画面 3 は満たす）。残る限界: コンテナへ直接つなぐブラウザ試験は Chromium だけ。`--read-only` での起動は未検証。 |
| 4 | LSP 診断・仕様参照を維持し、CLI・LSP・IDE の契約の項目別の検査結果の一致を自動確認（本文 3。Issue #1091 の ADR 改訂 PR #1093 で範囲を確定） | **満たす（改訂後の ADR 0038 の文面。直接照合も #1094 で追加）**。`lsp_consistency_999` が CLI と LSP、`ide_contracts_1049` が CLI・IDE・LSP hover の契約の項目別状態、`ide_lsp_coexist_1055` が IDE 稼働中の LSP の診断・hover を確認する。直接照合は Issue #1094（PR #1095、main `4c1e6cb`）で `ide_cli_direct_1094`（5 件）が入った。IDE の `/api/spec` の `spec` と `sigil spec --json`、`/api/spec_view` の表示用の欄と `sigil spec --json` から組み立てた値、`checks`（型検査・効果検査の状態）と `sigil check --json` を直接比較し、型検査・効果検査は成功例と失敗例（`TypeMismatch`・`EffectMissing` が実際に返る）を含み、IDE が出力を加工すると照合が失敗することも確かめる。限界: 診断の本文（行・列・メッセージ）は IDE の API に出ないので、比べるのは検査の状態まで。PR #1095 の CI では `test` ジョブが skipped のため、この 5 件の全量 `test` ジョブでの実行結果は未確認（§4.4）。H3 の照合の内訳は [LSP の検証記録](lsp-consistency.md)。 |
| 5 | 適合・境界拒否・ブラウザ操作・コンテナ統合の検証記録と必要な安全確認・承認（本文 4） | **満たす**。上記のテストと CI 実績、[ブラウザ実績](browser-verification.md)、[DTO 照合記録](dto-stability-record.md)、[H4e のレビュー承認](https://github.com/goodnasubi/sigil/pull/1025#issuecomment-7579401950) がある。[H4 開始](https://github.com/goodnasubi/sigil/issues/1003#issuecomment-7563766203) と [`process.run` の導入](https://github.com/goodnasubi/sigil/issues/1007#issuecomment-7571078547) について所有者の明示承認を確認した。個別 ADR が求める安全確認・承認を [照合記録](p2-safety-approval-audit.md) で Issue #1081〜#1089 を通じて照合し、要求 62 件のうち **確認済み 55・未確認 0・該当なし 7**（U-1〜U-10 を全て解消。経過は Issue #1081 の時点で確認済み 42・未確認 13、#1083 で 46・9、#1085 で 49・6、#1087 で 54・1、#1089 で 55・0）。関連 PR 117 件には全件に別系統のレビュー承認があり、H4 の開始、ADR 0088 のマージ、PR #1009 のマージには所有者の明示承認の記録もある。CODEOWNERS 対象の PR 6 件は、マージ時点の承認記録が無かったが、所有者が 2026-12-11 に追認した（Issue #1083 コメント 7607858440）。main の全量 `test` は、Issue #1087 までを含む `f403dfc` で成功を確認した（§1）。 |
| 6 | P1 公開前の #547〜#552 を P2 開始を理由に解決済みと扱わない（本文 4） | **満たす**。[ADR 0038](decisions/0038-p2-scope.md) の別管理に従い、[#547](https://github.com/goodnasubi/sigil/issues/547)〜[#552](https://github.com/goodnasubi/sigil/issues/552) の状態は各 Issue の判断に委ねる。[公開前の追跡 #659](https://github.com/goodnasubi/sigil/issues/659) は照会時もオープン。本宣言は P1 公開前の残課題の解決を意味しない。 |

## 4. 完了宣言と次段候補

### 4.1 P2 完了宣言（Issue #1091）

**P2 の完了を宣言する。** 判断の手順（理念 → typesafe-ai 正式判定 jev-1.13.0）で、見張りが「宣言可能」と決めた（確率 0.71・confidence 0.56。入出力は見張り側 `hidden_files/typesafe-p2-declaration-20261211-{input,output}.json`、[決定記録](https://github.com/goodnasubi/sigil/issues/1091#issuecomment-7611281411)）。判定の評価軸は、ADR 0001 の理念（人間が仕様だけをレビューする）と、未検証を未検証のまま正直に記録することである。

宣言の根拠:

1. **安全確認・承認の照合**: 要求 62 件が確認済み 55・未確認 0・該当なし 7（[照合記録](p2-safety-approval-audit.md)。Issue #1081 から #1089 で U-1〜U-10 を全て解消）。
2. **P2-5 の 8 行**: ADR 0043 決定 7 の全 8 行が「満たす」（§2。Issue #1060・#1055・#1050 まで。IDE の 3 画面は CI の `browser` ジョブで Chromium・Firefox・WebKit の 3 エンジン）。
3. **P2 全体の完了条件 6 項**: 未達 0・一部 2・満たす 4（§3。項 4 は改訂後の ADR 0038 の文面で「満たす」、直接照合は既知の限界）。「一部」の 2 項は 4.2 の既知の限界として明示する。
4. **main の全量 CI**: `test` を含む全ジョブが、Issue #1087 までを含む main `f403dfc` で成功した（§1。2441 件成功）。最新の基準コミット `28cb5a4` の run は §1・4.4 のとおり。

**ADR 0038 完了条件 3 の改訂**: 宣言記録側で条件を免除せず、ADR だけの別 PR [#1093](https://github.com/goodnasubi/sigil/pull/1093)（Issue #1091 関連、main `d41115d` にマージ）で、条件 3 を「契約の項目別の検査結果の一致」を必須とし、IDE の仕様表示・型検査・効果検査と CLI の直接の自動照合を既知の限界・後続とする形に改訂し、その直接照合の試験は後続の Issue #1094（PR #1095）で追加した（ADR 0038「補足: 完了条件 3 の改訂」）。本記録の §3 項 4 と 4.2 は改訂後の ADR の文面に合わせてある。

この宣言は、P1 公開前の残課題（[#547](https://github.com/goodnasubi/sigil/issues/547)〜[#552](https://github.com/goodnasubi/sigil/issues/552)、追跡 [#659](https://github.com/goodnasubi/sigil/issues/659)）の解決を意味しない（ADR 0038 の別管理のまま）。ADR 本文の決定は変えない。

### 4.2 既知の限界（宣言に含めたまま残す）

- **両出力の差**: `ui.display` は JS が Float・Unit も扱い、Wasm は Int・Bool・String に限る。`UiNode<Int>`（整数イベント）は JS で生成できるが、Wasm は所有ヒープ値のイベントだけを受け付け、明示的に拒否する（§4 項目 6）。UI／クライアント境界の値表現に関わる差で、黙って JS へ切り替えない（ADR 0038 決定 2）。
- **コンテナ直接ブラウザ試験は Chromium だけ**: `tests/container_direct_browser_1066.rs`。IDE の同一表示は 3 エンジンだが、ブラウザがコンテナの公開ポートへ直接つなぐ形は Chromium のみ。`--read-only` での起動は未検証。
- **CLI と IDE の直接自動照合の範囲（改訂後の ADR 0038 完了条件 3）**: 直接照合は Issue #1094（PR #1095）で追加した（`tests/ide_cli_direct_1094.rs`。§3 項 4）。残る限界は、IDE の API が診断の本文（行・列・メッセージ）を返さないため、比べるのが検査の状態までであること。追加した 5 件の全量 `test` ジョブでの成功は、PR の CI が `test` を skipped にするため未確認で、main の全量 CI の確定後に確かめる（§4.4）。ADR 0038 の改訂（PR #1093）で必須範囲から外れた部分であり、免除を本記録が行うものではない。
- **Wasm 内部 trap の残範囲**: 巨大な値の `clone`、`ui_clone`、予備域に収まらない破棄用の作業スタックは内部 trap に残る（[ADR 0042](decisions/0042-p2-4-wasm-output.md)）。境界変換からの回復は、メモリの上限を初期ページ数に固定した Node.js の代表例で確認した（§4.3）。UI・通信経路では停止後のマウントの再利用はできない。
- **証明器の対象**: 契約の証明器は小さい部分集合を対象とする（ループ・`old`・再帰・除算・`impl` の関数などは `Unverified`）。「満たす」は表示と識別の条件で、多くの契約が証明されるという意味ではない（§2 画面 3）。
- **根拠の逐項確認**: P2-4 の「解放の完全性」の根拠の逐項確認は未実施。P2-1 の許可一覧の対応は [対応表](p2-js-allowlist-correspondence.md) で確認したが、分岐ごとの網羅度までは確かめていない。
- **ブラウザの版**: 検証済み版より古いブラウザは未検証で、最低対応版は「CI で通った版」の意味（[browser-verification.md](browser-verification.md)）。

### 4.3 PR #1090 のレビュー指摘（P2 ×4）の後続扱い

[PR #1090（Issue #1089＝U-8）の Claude 系統レビュー](https://github.com/goodnasubi/sigil/pull/1090#issuecomment-7610752641)は「条件付き承認（P0／P1 なし、P2 ×4）」で、見張りが P2 を後続・任意扱いとして承認した。見張りの判定（確率 0.87・confidence 0.74）で、この 4 件は**宣言条件に含めず後続扱い**とする。

| 指摘 | 内容 | 本記録での扱い |
|---|---|---|
| P2-1 | UI・通信経路（`resultBlock`・`clientRefineW`・UI の文字列入力）の枯渇は試験で固定されていない。試験は通常入口の 3 形だけ | Issue #1096 で、`resultBlock`・`clientRefineW`・UI の文字列入力の境界変換での `ResourceExhausted`、停止箇所 `<ui>` を確認した。通信の 2 経路で変換途中のブロックを逆順に解放し、いずれの経路でも `dispose` と試験用ブロックの解放後に生存ブロックとハンドルが 0 になる |
| P2-2 | UI で枯渇した後の挙動（マウントの閉じ方、入力ハンドラの関数値の破棄）が未確認 | 文字列変換は入力ハンドラを呼ぶ前に失敗するため、関数値 `h.a.v` は描画木が保持する。`uiFail` はマウントを `failed` にし、リスナーを解除して root を空にする。木を片付けるときに `uiDropAttrs` が `h.a.v` を 0 にして関数値を破棄する。入力ハンドラが呼ばれず、関数値の破棄が 1 回で、解除済みのコールバックを発火しても配送されず、`dispose` を繰り返しても片付けが重複しないことを確認した。同じ root への再マウントは新しいインスタンスで成功する |
| P2-3 | 試験が実行環境のメモリ配置に依存する（`start_refined` の「17 個の大きな要素」）。初期ページ数 34 の確認は元の試験では `start` のみ。同一インスタンスでの再実行は試験の差し替えによる | `start_refined` の試験コメントに静的データ・予備域の変更時に確認する定数を記した。初期ページ数は通常入口 3 形すべてで 34 を検査する。同じインスタンス・入口での再実行は試験の差し替えにより固定した測定ケースであり、公開 `invoke` は毎回新しいインスタンスを生成する |
| P2-4 | 細部（任意）。`host_alloc` 内の `F_ALLOC` が `unreachable` になったとき `G_SOFT` が 3 のまま戻らない件、予備域の消費の定量 | `host_alloc` のサイズ検査が `F_ALLOC` のサイズ階級上限による trap を防ぐ。メモリが足りないときは `G_SOFT = 3` の経路で 0 を返し、`host_alloc` が `G_SOFT` を 0 に戻す。想定外の trap ではリセットが飛ばされるが、呼び出しは `internal` になり、通常入口では次回は新しいインスタンス、UI・通信ではマウントが停止する。予備域は 16 ページ（1,048,576 バイト）。境界の割り当てでは初回の破棄用作業域 4,096 バイトを残すため、使える予備域の上限は 1,044,480 バイト（割り当て器の設定から算出）。変換に成功して Wasm に渡した値が予備域を占めている間は、その後の破棄で使える予備域が減る |

後続 Issue の起票は見張り側で行い、上の 4 件は [Issue #1096](https://github.com/goodnasubi/sigil/issues/1096) で扱った。ADR 0038 完了条件 3 の改訂は PR #1093 で完了した。直接照合の試験は Issue #1094（PR #1095）で追加済み。残る後続の実装は本記録の範囲外で、P2 の完了条件には含めない。

### 4.4 最新 main の全量 CI の確定結果の確認

確認時点（2026-12-11、UTC 05:4x）で、`test` を含む全ジョブの成功が確定している最新の main は `f403dfc`（§1。run 48706416565・job 149726881893）。`28cb5a4`（PR #1090 のマージ）の run 48722563908 は確定し、成功した（下の確定結果）。その後の main は、`d41115d`（PR #1093、ADR 0038 完了条件 3 の改訂。ADR だけの変更）と `4c1e6cb`（PR #1095、Issue #1094 の直接照合の試験 `tests/ide_cli_direct_1094.rs` の追加）で、`28cb5a4` との差は文書と試験の追加だけ。

- 確定結果: main `28cb5a4` の [run 48722563908](https://github.com/goodnasubi/sigil/actions/runs/48722563908) は `completed`／`success`（`test`［job 149774427724］成功 = 2444 件成功・40 件スキップ・5036.4 秒、`browser`・`ide-container`・`container` 成功、`changes`・`gate` は skipped）。run のログと job の結論で確認した。
- 未確認: `4c1e6cb`（PR #1095 のマージ）の全量 `test`。`ide_cli_direct_1094` の 5 件は PR の CI では `test` が skipped のため、全量 `test` での成功はこの run には含まれない。main の該当 run の確定後に確かめる。

### 4.5 これまでの経過

Issue #1051 の再判定は、P2-5・P2 全体とも完了宣言不可だった（当時は画面 3・LSP・画面 1 の判定と安全確認・承認の照合が残っていた）。その後 Issue #1055・#1058・#1060・#1066・#1068・#1070・#1081〜#1089 で順に解消し、本節の宣言（Issue #1091）に至った。以下は当時の次段候補の一覧で、各項の対応状況を更新して残す。

前回の候補 1（IDE の要求全体の上限）は Issue #1028 で、候補 2（仕様の階層表示と検証画面の契約状態）は Issue #1038 と ADR 0094 段 1〜4 で対応済み。実装の追加は本記録の範囲外で、次の項は対応済みか、4.2 の既知の限界・4.3 の後続扱いとして整理した（Issue の起票は見張り側）。

1. **IDE 稼働中の LSP の診断・hover の試験（対応済み、Issue #1055）**。`tests/ide_lsp_coexist_1055.rs`。
2. **画面 1 の運用上の限界（対応済み、Issue #1060）**。番号 0 固定・起動時スナップショット・走査上限の 3 点は、すべて「仕様として残す」と決めた（§2 画面 1 行）。根拠は、(1) 画面 1 の条件は仕様表示で、複数の許可ディレクトリから選ぶ操作を含まない（API の `dir` は複数対応済み）、(2) 階層は比較・検証の対象を固定するスナップショットで（ADR 0043 決定 2）、要求ごとの再走査は上限を毎回消費し `/api/workspace` と `/api/workspace_view` の同一性も崩す、(3) 走査上限は ADR 0043 決定 4 の安全境界で緩めず、起動時に検査が通らなければ待ち受けない現行の扱いは「黙って切り捨てない」と合致する。ADR への正式な記録は、ADR だけの別 PR で行う（AGENTS.md「ADR」）。直す場合の案（画面からの許可ディレクトリの選択、再走査の明示操作、上限超過を階層だけの明示エラーにする）は、必要になった時点で別 Issue とする。
3. **LSP hover の P3**。[Issue #1052](https://github.com/goodnasubi/sigil/issues/1052)（項目同定、hover ごとの同期証明）。完了宣言の可否には直接かからない。
4. **IDE のブラウザ試験を CI に載せる（対応済み、Issue #1058・PR #1059）**。`ide_*` と `ide_contracts_1049` を `browser` ジョブの Chromium ステップの対象にした（§1）。Firefox／WebKit の IDE 表示は Issue #1087（PR #1088）で `browser` ジョブの対象に加え、3 エンジンで成功した。
5. **コンテナへ直接接続するブラウザ試験（対応済み、Issue #1066）**。`tests/container_direct_browser_1066.rs`。IDE の 3 画面とフルスタック（通常・Bearer）の両出力を、試験の中継を挟まず、コンテナの公開ポートへ Chromium が直接接続して操作する（ブラウザの全要求のオリジンがその公開ポートだけであることも確かめる）。CI の `browser` ジョブが `#[ignore]` 試験を明示実行する。限界: Chromium だけ（Firefox・WebKit は対象外）、ホストのループバックへの公開だけ。
6. **P2-4 の適合差（Issue #1070）**。JS 出力に `Float.to_bits`／`Float.from_bits` を追加し、共通事例で評価器・JS・Wasm を比較する。符号付き i64 と binary64 のビットを再解釈し、NaN の符号・ペイロードは ADR 0039／0042 の比較どおり保証しない。

   - **生成前の許可一覧**。JS の `src/codegen/js.rs` と Wasm の `src/codegen/wasm/gen.rs` の標準操作分岐を照合した。Float の二操作に加え、Wasm にだけあった `String.byte_len` を JS に追加した。残る差として、`ui.display` は JS が Float・Unit も扱う一方で、Wasm は Int・Bool・String に限る。また、整数イベントを持つ `UiNode<Int>` は JS で生成できるが、Wasm では所有ヒープ値のイベントだけを受け付ける。いずれも UI／クライアント境界の値表現に関わる差として記録した。入口の `targets browser` と型・効果検査、UI の入口検査は両出力で共用する。通常入口では `console`、箱の操作では `state`、UI では `dom`、クライアントの通信では `net.client` の扱いを照合した。通常入口の値はスカラー・文字列・バイト列・集成値を扱い、借用・関数値・`Shared`／`Cell` を含む境界値は両方が拒否する。ソースと代表例の照合であり、型や効果の組み合わせは網羅していない。

   - **メモリの予備域**。`wasm_exhaust_935` は、言語内の回復経路がある割り当て失敗で `ResourceExhausted` と停止位置、破棄を確認する。`wasm_ui_entry_reset_939` は、予備域が残っている場合の復帰を確認する。Codex Cloud の Node.js v24.22.1 で、Wasm メモリの最大ページ数を初期と同じ 34 ページ（1 ページは 64 KiB）に制限し、入口 `start(xs: List<String>) -> Int` に 60,000 ASCII バイトの文字列を 20 個渡した。JS は `20n` を返し、修正前の Wasm は入口実行前のホスト側割り当てで `failure.kind=internal`（`unreachable`）を返した。Issue #1089 の `tests/wasm_boundary_exhaust_1089.rs` は同じ測定ケースで、境界での `ResourceExhausted`、解放後の `live_blocks = 0`、インスタンスを試験で固定した場合の同じ入口での後続呼び出しの成功を確認する。
   - **性能（合否条件外）**。2026-12-11 JST に Codex Cloud（Debian 13、x86-64 Xeon Platinum 8573C、ヘッドレス Chromium 156.0.8078.79）で共通の `float_bits` を `--trace-drops` なしで生成し、最小正の非正規化数と最大正の非正規化数のビット列を渡した。各呼び出しで返り値を検証した。起動時間はキャッシュを無効にした localhost HTTP からの ES module の import、Wasm の `load()`、初回の `invoke()` を含む 31 回の中央値。ブラウザ自体の起動時間は計測外。実行時間はロード後の公開 `invoke()` 500 回を 1 組とした 21 組の中央値。Wasm は呼び出しごとにインスタンス化するため、その時間も含む。各計測の冒頭 3 組を除外し、実行順を交互にした。

     | 指標 | JS | Wasm |
     |---|---:|---:|
     | 未圧縮の生成物サイズ | 34,844 B | 25,992 B（`.mjs` 20,844 B ＋ `.wasm` 5,148 B） |
     | 起動時間 | 13.6 ms | 27.7 ms |
     | 実行時間（500 回） | 10.6 ms | 325.5 ms |

7. **main の全量 `test` の確認（対応済み、Issue #1068・#1091）**。段 2〜4 を含む `30fd9e0`（run 48591697519、job 149346535516、2434 件成功）と、Issue #1087 までを含む `f403dfc`（run 48706416565、job 149726881893、2441 件成功・40 件スキップ）で全量 `test` が成功した（§1）。最新の基準コミット `28cb5a4` の run は 4.4 のとおり確定待ち。
8. **CI の `browser` ジョブの安定性**。`playwright install --with-deps` の apt（`fonts-unifont` ほか）が見つからず失敗する run が 1 日に 2 回あった（§5）。インフラ起因と思われる。

## 5. 範囲外で確認した点

- [ADR 索引の 0043 行](decisions/README.md) は当初「正式判定は未実施」と記載していた。Issue #1083 で [ADR 0043 本文](decisions/0043-p2-5-ide.md)の正式判定の記録に合わせた。
- [ブラウザ検証記録](browser-verification.md) のフルスタックの記述は #945 時点の範囲。後続の #950・#1002 の成果は本記録の P2-3 に反映した。
- 前回の記録で原因未確認だった main の全量 `test` の失敗（[run 48489382027](https://github.com/goodnasubi/sigil/actions/runs/48489382027/job/148970454336)・[run 48484035329](https://github.com/goodnasubi/sigil/actions/runs/48484035329)）は、その後 Issue #1029（PR #1030）で回帰が修正された。以後、main の全量 CI は `ccc5d59`・`cc93f01`・`7650599` の run で成功している（他は後続の push による取り消し）。
- main `2cb31e1`（[run 48585323318](https://github.com/goodnasubi/sigil/actions/runs/48585323318)）の `browser` ジョブ（[job 149301323435](https://github.com/goodnasubi/sigil/actions/runs/48585323318/job/149301323435)）も、同じ `playwright install --with-deps` の apt 取得失敗（`Unable to locate package ...`）で落ちた。全量 `test` は成功していた。インフラ起因の再発として記録する（提案 8 の範囲。修正はしない）。
- main `723f1d0`（[run 48548565347](https://github.com/goodnasubi/sigil/actions/runs/48548565347)）の失敗は `browser` ジョブの `playwright install --with-deps` で、apt が `fonts-unifont` を見つけられなかったもの（[job 149164372043](https://github.com/goodnasubi/sigil/actions/runs/48548565347/job/149164372043)）。PR #1050 の最初の push の run でも同じ症状が出たが、次の push の run（48572313581）では成功した。差分とは無関係のインフラ起因とみられる（§4 候補 8）。
