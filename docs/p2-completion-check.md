# P2 完了条件の検証記録（Issue #941）

- **対象**: [ADR 0038](decisions/0038-p2-scope.md) の各段・P2 全体の完了条件、[ADR 0043](decisions/0043-p2-5-ide.md) 決定 7 の検証表
- **基準コミット**: `17e1be0`（main、PR #940 マージ直後）
- **作成日**: 2026-12-08（JST）
- **作成環境**: Claude Code クラウドセッション（リポジトリは `goodnasubi/sigil` のみ参照可）
- **性格**: 条件ごとの現状の照合記録。**P2 の完了を宣言するものではない**。未達項目の実装も行わない

## 1. 照合の方法と限界

- 根拠は「sigil 本体（コード・テスト・CI）」の実在する成果物に限り、ファイル・PR・テストで示す。ADR の文面や PR の題名だけで「満たす」と判定しない。
- 判定の語は次の 4 つ。
  - **満たす（本体）**: 本体のテスト／CI が条件の観測を実際に行う。ただし本記録では CI を再実行していない。根拠は基準コミットでの定義の読解であり、緑の実績は各 PR の CI に依る。
  - **一部**: 条件の一部だけ根拠がある。欠けている部分を明記する。
  - **未達**: 根拠となる成果物が本体に存在しない。
  - **未検証**: 根拠が本体の外（Atelier）にあり、本セッションでは読めない。推測で満たすとしない。
- **Atelier（`sigil-atelier-desk`）は未検証**。本セッションの GitHub 参照範囲は `goodnasubi/sigil` のみで、リポジトリ追加も行わない方針とされたため、Atelier のコード・テスト・配布物・現行版は一切確認していない。本体内で Atelier の状態に触れているのは ADR 0081・0083 だけで、それらは自己申告であり独立した根拠ではない。
- 実ブラウザ試験は本記録の環境（Chromium のみ同梱）では 3 エンジン分を再現していない。3 エンジンの実績は CI `browser` ジョブ（`SIGIL_REQUIRE_BROWSERS=chromium,firefox,webkit`）の実行ログに依り、版は [browser-verification.md](browser-verification.md) に記録した（Issue #945 で、定義の読解から実ログへ更新）。
- Node.js での成功をブラウザ対応の根拠にはしていない。

## 2. ADR 0038 決定 1: 段ごとの完了条件

### P2-1 JavaScript 出力（ADR 0039 決定 6）

| 条件 | 根拠 | 判定 |
|---|---|---|
| 許可一覧の各機能に正常例と必要な失敗例 | `tests/js_emit_861.rs`〜`js_emit_880.rs`（PR #862・864・866・868・871・876・878・882） | 満たす（本体）※網羅性の逐項確認は未実施 |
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
| 1 正常系の疎通（UI → 型付き要求 → サーバー → 画面更新） | `tests/fullstack_911.rs`（HTTP クライアントでの疎通、8 件）に加え、`tests/fullstack_browser_949.rs`（Issue #949）が `sigil build --target fullstack --emit js|wasm` の成果物をホストで起動し、実ブラウザで `/index.html`（`boot.mjs` が `mount`）の入力・送信ボタンを操作 → `client.fetch` → サーバー応答 → `update` → 画面更新（`hi ann|42`・`hi bob|0`）を確認。範囲外の年齢（200・-1）は 422 で拒否され画面に `422` と出る。CI `browser` ジョブ（PR #950、run 48150290579、job 147775399799、head `c946403`） で Chromium 159.0.8154.6／Firefox 159.0／WebKit 27.2 の 3 エンジン × JS／Wasm 両出力が通過（版の根拠は [browser-verification.md](browser-verification.md)） | 満たす（本体）：実ブラウザ 3 エンジンで画面更新まで確認。限界: ブラウザとサーバーの間に試験用の中継を挟む（応答は sigil のサーバーのもの）、Bearer 認証経路（`client.fetch_auth`）の実ブラウザ操作は未確認、コンテナ内の実ブラウザ確認は未実施（コンテナ内は #947 の自動化クライアント） |
| 2 境界防御（400/422/401/413、秘密非漏洩） | `tests/fullstack_911.rs`、PR #910 | 満たす（本体） |
| 3 生成物の秘密混入走査 | `tests/fullstack_911.rs`（`scan_flags_server_only_names_secrets_and_connection_strings`） | 満たす（本体） |
| 4 P1 コンテナでサーバー起動し、実ブラウザ／自動化クライアントから同一オリジンで静的配信と API が完結 | `tests/fullstack_container_947.rs`（Issue #947、PR #948）が fullstack 成果物を `FROM scratch`・非 root（65532:65532）のコンテナで起動し、公開した 1 つのポート（同一オリジン）へ自動化クライアント（Rust の TCP クライアント）で、静的配信（`/`・`/index.html`・`/app.mjs`・`/boot.mjs` がホストの生成物とバイト一致、MIME・`nosniff`・CSP）、型付き API の正常応答、境界拒否（400／422／405／404／413）を確認。CI `container` ジョブで実行（run 48142643629、job 147748331720、head `11efe3a`、Docker 29.4.2、`1 passed`）。CSP／MIME は PR #914 で ADR 補足 | 満たす（本体）：自動化クライアントでの確認。**実ブラウザでの確認は含まない**（条件 1 とあわせて候補 3）。Bearer 認証経路（401）はコンテナ内では未確認（`fullstack_911` のホスト上の試験のみ） |

### P2-4 Wasm 出力（ADR 0042 決定 7）

| 条件 | 根拠 | 判定 |
|---|---|---|
| 値・契約・停止・破棄・外部作用の 3 実行一致（共通適合例の流用） | `tests/wasm_emit_915.rs`・`wasm_emit_917.rs`・`wasm_boundary_925.rs`・`wasm_refined_926.rs`（PR #916・918・925・928〜934） | 満たす（本体）。ただし実行は Node.js 系が中心（下の行を参照） |
| Wasm と JS の実ブラウザ（3 エンジン）での実行 | `tests/wasm_browser_943.rs`（Issue #943）が `--emit wasm --ui` と `--emit js --ui` の生成物を実ブラウザの ES module として読み込み、カウンター・update オーバーフロー停止・入力検証・一覧更新の同一操作列を実行して期待値と JS／Wasm 間の一致を比較。CI `browser` ジョブの対象に追加済み（`SIGIL_REQUIRE_BROWSERS=chromium,firefox,webkit`）。CI `browser` ジョブ（PR #944、run 48137381057）で Chromium 159.0.8154.6／Firefox 159.0／WebKit 27.2 の 3 エンジンとも通過（版の根拠は [browser-verification.md](browser-verification.md)） | 満たす（本体）：UI 小アプリを 3 エンジンで JS／Wasm 同一操作比較済み。フルスタック小アプリは範囲外で未達 |
| 解放の完全性（生きているブロック数 0） | `tests/wasm_emit_917.rs` ほか | 満たす（本体）※根拠の逐項確認は未実施 |
| 停止（スタック枯渇・`memory.grow` 失敗・`internal` の区別） | `tests/wasm_exhaust_935.rs`（PR #936）、`wasm_ui_entry_reset_939.rs`（PR #940） | 一部：下記「既知の限界」あり |
| 生成物（validate・import/export・ハッシュ不一致・決定性） | `tests/wasm_cli_923.rs` | 満たす（本体） |
| 拒否（未対応区分・黙って JS へ切り替えない） | `tests/wasm_cli_923.rs`、`wasm_emit_9*.rs` | 満たす（本体） |
| 小アプリを同じソースから JS／Wasm の両方で生成し実ブラウザで同じ操作 | 上記 `tests/wasm_browser_943.rs`（UI 小アプリ 3 種＋停止例）。Wasm 固有の拒否として `.wasm` を 1 バイト足すと SHA-256 不一致で `mount` が失敗（`ok=false`）することも実ブラウザで確認。P2-3 の型付き要求応答の小アプリは `tests/fullstack_browser_949.rs`（Issue #949）が JS／Wasm 両出力を同一操作列で実行し、画面の表示テキストと HTTP ステータス（200／422／400／405）の一致を比較。Wasm 版は `index.html` の CSP が `'wasm-unsafe-eval'` を許し `/app.wasm` が `application/wasm`、JS 版は許さず `.wasm` は 404。CI `browser` ジョブ（PR #950、run 48150290579、job 147775399799、head `c946403`） で 3 エンジン通過 | 満たす（本体）：UI 小アプリ（#943）とフルスタック小アプリ（#949）を 3 エンジンの実ブラウザで JS／Wasm 同一操作比較済み（CI 実績）。限界は P2-3 条件 1 と同じ |
| 性能の記録（合否に含めない） | 本体に記録を見当たらない | 未確認 |

**既知の限界（PR #940）**: ホストの割り当てだけで予備域（reserve）を使い切る経路では、停止の種類より先に Wasm の `unreachable`（`internal` の trap）に当たることがある。#935 で扱った上限と同じ性質。

### P2-5 仕様レビュー IDE（ADR 0043 決定 7）

| 条件（ADR 0043 決定 7 の行） | 本体側の根拠 | 判定 |
|---|---|---|
| 単一 Docker 配布物 | 本体に IDE の配布物・Dockerfile なし | Atelier 側：**未検証**。本体：未達 |
| 画面 1 仕様表示 | `sigil spec` は本体にある。IDE 画面は本体になし | Atelier 側：**未検証**（ADR 0083 は読み取り専用の仕様画面が稼働と述べる。未確認） |
| 画面 2 仕様差分 | 本体になし | **未検証** |
| 画面 3 検証結果 | `sigil check` は本体にある。IDE 画面は本体になし | **未検証** |
| クライアント両出力 `--client js\|wasm` | 本体の `--client` はクライアントのソースファイル指定で、ADR 0043 の `--client js\|wasm`（出力形式の選択）に当たるのは `--emit js\|wasm` である。`sigil ide` は存在しない（`src/main.rs` の USAGE に無い） | 本体：未達 |
| AI 向け LSP の維持 | `sigil lsp` が本体にあり、LSP の試験群は `tests/` にある | 一部：IDE 経由の一致（CLI と IDE の結果の自動一致）は**未検証** |
| 安全境界の防御（403／traversal） | 本体の `sigil ide` 未実装。決定 4 の上限（4 並行・30 秒・16 MiB・1,000 ファイル／50 MiB）の実装は本体になし | 本体：未達／Atelier：**未検証** |
| 並行・上限の遮断 | 同上 | 本体：未達／Atelier：**未検証** |

ADR 0043 の実装分割 5 段は、本体側では未着手（`sigil ide`・仕様 JSON API ともに無い）。Atelier は ADR 0083 により別リポジトリの Node 原型として段 0〜3 を完了と述べるが、ADR 0043 決定 7 の「単一 Docker 配布物で Sigil 製の IDE」とは構成が異なる（段 4 の Sigil 化は ADR 0083 で保留）。条件との対応は Atelier 現行版を読まない限り判定できない。

## 3. ADR 0038「P2 全体の完了条件」

| # | 条件 | 判定 |
|---|---|---|
| 1 | P2-1〜P2-5 の各段が完了 | 未達：P2-3 は条件 1〜4 とも本体の根拠があるが、Bearer 認証経路の実ブラウザ操作とコンテナ内の実ブラウザ確認は未確認。P2-4 は小アプリの実ブラウザ比較までは済み、共通の適合例（値・契約・停止の比較）を Wasm で実ブラウザ実行するものは未確認。P2-5 は上記の通り未達・未検証 |
| 2 | JS と Wasm が同じ UI／フルスタック適合例を実行 | 一部：UI 小アプリ（#943）とフルスタック小アプリ（#949）は 3 エンジンの実ブラウザで JS／Wasm の同一操作を比較済み（CI 実績）。ADR 0039 決定 6 の共通の適合例（値・契約・停止・破棄・外部作用の比較表）を Wasm 出力で実ブラウザ実行する試験は本体に見当たらず未確認 |
| 3 | IDE が P1 の Docker/OCI 配布で、仕様表示・二版差分・版に結び付いた検証結果を表示し、出力選択可 | 未検証（Atelier）／本体は未達 |
| 4 | LSP の AI 診断・仕様参照の維持、CLI と IDE の結果の自動一致 | LSP は本体にあり。IDE との自動一致は未検証 |
| 5 | 段ごとの検証記録（適合・境界拒否・ブラウザ操作・コンテナ統合・安全承認） | 一部：本記録が棚卸しの初回。各段の PR に試験はあるが、まとまった記録は本記録のみ |
| 6 | P1 公開前の残課題 #547〜#552 を解決済みとして扱わない | 本記録は扱っていない（確認対象外） |

## 4. 次段の候補（本 Issue では実装しない）

1. **Wasm 出力の実ブラウザ試験**: CI `browser` ジョブに Wasm の UI／フルスタック小アプリを 3 エンジンで追加し、JS 出力と同じ操作・同じ表示・同じ拒否を比較（ADR 0042 決定 7）。
   - 更新（Issue #943）: UI 小アプリ分は `tests/wasm_browser_943.rs` と CI `browser` ジョブで着手済み。UI 小アプリの 3 エンジン CI 実績は確認済み。残りはフルスタック小アプリ（候補 3 と共通）。
   - 更新（Issue #949）: フルスタック小アプリ分も `tests/fullstack_browser_949.rs` と CI `browser` ジョブで 3 エンジン通過（run 48150290579）。候補 1 の残りは、共通の適合例（値・契約・停止の比較）を Wasm で実ブラウザ実行する分のみ。
2. ~~フルスタック成果物のコンテナ内確認~~: **対応済み**（Issue #947、PR #948）。`tests/fullstack_container_947.rs` を CI `container` ジョブ（run 48142643629）で実行し通過。自動化クライアントでの確認で、実ブラウザ操作は含まない（候補 3）。コンテナ内の Bearer 認証経路は未確認で、必要なら別課題。
3. ~~フルスタックの実ブラウザ操作試験~~: **対応済み**（Issue #949、PR #950）。`tests/fullstack_browser_949.rs` を CI `browser` ジョブ（run 48150290579、job 147775399799、head `c946403`）で 3 エンジン × JS／Wasm 両出力で実行し通過。未確認として残るのは、Bearer 認証経路（`client.fetch_auth`）の実ブラウザ操作とコンテナ内の実ブラウザ確認。
4. **PR #940 の既知の限界**: ホスト割り当てのみで予備域を使い切る場合に `unreachable` が先に出る問題。#935 の上限と同性質で、停止の種類を保つ設計の検討が必要。
5. **P2-5 の本体側**: `sigil ide`（`--allow-dir`・`--port`・`--host`・`--client`）、仕様 JSON API、決定 4 の上限、IDE 用 Docker 配布物。着手前に ADR 0083 との整合（置き換え範囲、段 4 保留）を確定する。
6. **Atelier 現行版の照合**: 権限のある環境で `sigil-atelier-desk` を読み、ADR 0043 決定 7 の 8 行・ADR 0083 の主張を実物で確認し、本記録の「未検証」を更新する。
7. ~~3 エンジンの最低対応版の記録~~: **対応済み**（Issue #945）。[browser-verification.md](browser-verification.md) に検証実績の版を記録。約束する下限（ADR の机上見積りまで遡る古い版の実測）は別課題として残る。
8. **性能記録（Wasm と JS の比較）**: 合否条件ではないが記録は求められている。

## 5. 範囲外で気付いた点（修正していない）

- `docs/decisions/README.md` の 0043 行は「正式判定は未実施」だが、ADR 0043 本文の「状態」節では実施済みとされており、索引が古い。
- 0038・0043 ほか P2 関連 ADR の状態が「提案」のままで、実装の進み具合と乖離している。
- 3 エンジンの実績は CI 定義の読解による。直近の CI 実行結果そのものは本記録で再確認していない。

## 6. 変更していないもの

`src/limits.rs`・`.github/CODEOWNERS` には触れていない。コードの変更はなく、本記録は docs のみの追加である。
