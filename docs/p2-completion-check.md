# P2 完了条件の検証記録（Issue #941）

- **対象**: [ADR 0038](decisions/0038-p2-scope.md) の各段・P2 全体の完了条件、[ADR 0043](decisions/0043-p2-5-ide.md) 決定 7 の検証表
- **基準コミット**: 本体 `c5b7982`（main、PR #950 マージ直後）。Atelier（`goodnasubi/sigil-atelier-desk`）は現行 main `92e35e6`（2026-12-08、Issue #951 で clone して照合）
- **作成日**: 2026-12-08（JST）
- **作成環境**: Claude Code クラウドセッション。初版（#941）は `goodnasubi/sigil` のみ参照可。Atelier の照合（#951）は公開リポジトリを `git clone` して読み、Node.js v22.23.5 で Atelier の `npm test` を 1 回実行した（Docker は無く、`scripts/docker-test.sh` は未実行）
- **性格**: 条件ごとの現状の照合記録。**P2 の完了を宣言するものではない**。未達項目の実装も行わない

## 1. 照合の方法と限界

- 根拠は「sigil 本体（コード・テスト・CI）」の実在する成果物に限り、ファイル・PR・テストで示す。ADR の文面や PR の題名だけで「満たす」と判定しない。
- 判定の語は次の 4 つ。
  - **満たす（本体）**: 本体のテスト／CI が条件の観測を実際に行う。ただし本記録では CI を再実行していない。根拠は基準コミットでの定義の読解であり、緑の実績は各 PR の CI に依る。
  - **一部**: 条件の一部だけ根拠がある。欠けている部分を明記する。
  - **未達**: 根拠となる成果物が本体に存在しない。
  - **未検証**: 根拠を確認できていない。推測で満たすとしない。
  - **Atelier 側の判定**（Atelier 現行版の実物に対する判定。語は上と同じ「満たす／一部／未達／未検証」で、「満たす」は Atelier の実物（コード・テスト・Dockerfile）が条件の文面どおりであることを指す）。
  - **条件全体の判定**（ADR 0043 決定 7 の条件そのものに対する判定）。決定 7 は `sigil ide` と Sigil 製の IDE を前提とするため、Atelier が満たしても本体に `sigil ide` が無い限り「満たす」にしない。Atelier が条件の文面を満たす行でも、条件全体は「一部」以下で、P2-5 の完了を意味しない。
- **Atelier（`sigil-atelier-desk`）は Issue #951 で現行 main `92e35e6` を読んだ**（初版 #941 では参照範囲外で未検証だった）。根拠は Atelier のコード・テスト・Dockerfile・CI 定義の読解と、ローカルでの `npm test` 1 回（61 件通過）。Atelier の GitHub Actions 実行履歴は、本セッションの GitHub API の参照範囲外で取得できず、**Atelier の CI 実績（緑／赤）は確認していない**。Docker ビルドと `scripts/docker-test.sh` は環境に Docker が無く未実行。本体内の ADR 0081・0083 の記述は自己申告として扱い、下の 3 点は実物で確認した（次節）。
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
| 共通の適合例を Wasm 出力で実ブラウザ実行し、評価器・JS 出力と比較（ADR 0039 決定 6・ADR 0042 決定 7） | `tests/wasm_conformance_browser_953.rs`（Issue #953・#955）。26 事例モジュール（JS／Wasm 共通 25 件＋Wasm のみ 1 件の `wasm_only_float_bits`。算術・Float／String・構造体／列挙型／Option／Result・List／Bytes の基本操作・契約／篩型・契約違反の停止・外部作用 `console.log`（Int・String・Bool・Float・Unit））を（`wasm_only_float_bits` を除き）JS／Wasm 両出力（`--trace-drops`）で実行し、評価器と **出力の列**・値・停止（種類・関数・行・`during`）・破棄の列を完全一致で比較。`host.log` の失敗（例外・Promise・getter の例外・欠落）を言語上の停止（桁あふれ）が後に控える場合も含め、JS と Wasm で失敗の種類・出力・破棄の列が一致することも確認。境界の型不正の拒否、改ざんした `.wasm` の拒否も確認。CI `browser` ジョブ（run 48198947648、job 147946039306、head `6db1734`）で Chromium 159.0.8154.6／Firefox 159.0／WebKit（UA `Version/60.5`）の 3 エンジンを必須指定で通過（#955 時点は run 48177193275、job 147870598538、head `f5dcb83`）。#957 で `console.log` の Float（NaN・±inf・-0.0・非正規化数・最大値・ちょうど半分の桁・指数なしの長い表記）を Wasm の中だけで文字列化し、`console_float` 11 事例（構造体の Float 欄・`List<Float>` の破棄記録を含む）（停止例を含む）の出力・値・停止・破棄が評価器・JS と一致 | 一部：値・出力（Int・Float・Bool・Unit・String の `console.log`）・契約／算術／篩型の停止・破棄・`host.log` 失敗は満たす（本体、CI 実績）。UI／フルスタックでは言語規則上 `console.log` を実行できないため対象外（JS 出力も同じ検査で非対称なし。Issue #963）。集成値の `console.log` は `Displayable` 外で検査器が拒否するため対象外。`String.trim`／`lines` は Wasm でも実行でき、`str_trim_lines` 事例（空・空白のみ・改行のみ・`\r\n`・Unicode 空白・停止時の `List<String>` の破棄を含む。Issue #965）を評価器・JS と比較する（CI `browser` ジョブ（run 48207639341、job 147975551660、head `df34321`）で Chromium／Firefox／WebKit の 3 エンジンを必須指定で通過）。`Bytes` の操作（`as_bytes`・`set`・`slice`・`concat`・`extend`・`from_list`・`to_string_utf8`・`push_*`・`read_u32_be`）も Wasm でも実行でき、`bytes_ops`・`bytes_utf8` 事例を評価器・JS と比較する（Issue #969）。`List.map`／クロージャ（捕捉あり・なし・名前つきの関数。Issue #971）も実行でき、`list_map`・`list_map_heap` 事例を比較する。`List.min`／`max`／`find`／`max_by`／`min_by`／`sum`（Float）も Wasm でも実行でき、`list_agg`・`list_agg_key`・`list_agg_stop` 事例を比較する（Issue #975）。`Option`／`Result` の `unwrap_or`／`map`／`ok_or`／`ok`／`map_err` も Wasm でも実行でき、`opt_res`・`opt_res_heap_stop` 事例を比較する（Issue #978）。`ct_eq` も JS・Wasm の両方で実行でき、`ct_eq` 事例を評価器と比較する（Issue #983。26 事例モジュール全体をCI `browser` ジョブ（run 48256173810、job 148138566551、head `32b72af`）で Chromium／Firefox／WebKit の 3 エンジンを必須指定で通過）。残る未対応（「一部」の理由）: `Path`・`Cell`・`Shared`（JS 出力も未対応で、評価器・JS との比較に含められない。生成前拒否を維持）。`Int` の回転・`ashr` も Wasm でも実行でき、`int_bits`・`int_ashr_range` 事例を評価器・JS と比較し、`Float.to_bits`／`from_bits` は JS 出力が未対応のため `wasm_only_float_bits` 事例を評価器と Wasm だけで比較する（Issue #980） |
| 性能の記録（合否に含めない） | 本体に記録を見当たらない | 未確認 |

**既知の限界（PR #940）**: ホストの割り当てだけで予備域（reserve）を使い切る経路では、停止の種類より先に Wasm の `unreachable`（`internal` の trap）に当たることがある。#935 で扱った上限と同じ性質。

### P2-5 仕様レビュー IDE（ADR 0043 決定 7）

Atelier の根拠は `92e35e6` 時点のファイル。テストは `npm test`（`node --test test/*.test.mjs`、61 件）。ローカルで 1 回実行し全件通過（CI 実績ではない）。Atelier の画面は静的 JS（`public/app.js`）で、**ブラウザを起動する試験は Atelier に無い**（`test/` に Playwright 等の使用なし。画面の確認はサーバーが返す HTML／JS の文字列検査と DTO 形状の API 試験まで）。

| 条件（ADR 0043 決定 7 の行） | 実物の根拠 | Atelier 側の判定 | 条件全体の判定 |
|---|---|---|---|
| 単一 Docker 配布物 | `Dockerfile`（`rust:1-bookworm` で `sigil` をピン留め版 `d2053e1` からビルドし、`node:22-bookworm-slim` に `sigil` と Node 実装を入れる 2 段構成、非 root、`/workspace` は読み取り専用マウント）。CI `docker` ジョブが `scripts/docker-test.sh` を実行（health・spec・diff・check・405／403・非 root・読み取り専用を確認）。ただし決定 7 は「Node.js 等の追加の外部サービスなしで単独起動」と書く一方、Atelier のイメージは Node.js 実行環境を含み、Sigil 製ではない（ADR 0083 が段 4 を保留） | 一部：Docker で単独起動する配布物はある。Node.js を含む構成で、Docker ジョブの実績（緑）は未確認、ビルドは未実行 | 未達：Sigil 製の IDE を P1 の配布で配るという条件の構成にはなっていない（本体に IDE の配布物なし） |
| 画面 1 仕様表示 | `src/server.mjs` の `/api/spec-tree`・`/api/spec`（`sigil spec --json` を shell なしで実行）、`public/app.js` が型・関数の `requires`／`ensures`／`effects` を表示。`test/server.test.mjs`（DTO 形状）。ソースは表示しない | 一部：`sigil spec --json` の内容の表示はコードと API 試験で確認。画面の描画を実ブラウザで確かめる試験は無く、「正確に表示」の描画面は未確認 | 一部：画面は Atelier のみ。本体に IDE なし |
| 画面 2 仕様差分 | `src/spec-diff.mjs`、`/api/spec-diff`・`/api/snapshots`。2 ディレクトリを相対パスで指定、追加・削除・変更・変更なし・比較不能に分類、リネームは推測しない。`test/spec-diff.test.mjs`（分類、`/api/spec` の出力との一致、走査上限で比較を拒否） | 一部：差分の構造と API は試験で確認。ハイライトの描画は実ブラウザ試験が無く未確認 | 一部：同上 |
| 画面 3 検証結果 | `src/check-result.mjs`（`Passed`／`Failed`／`CounterExample`／`Unverified`／`Stale`）、`/api/check-run`・`/api/check-result`、`public/app.js` の表示語（反例あり・陳腐化）。実機の `sigil check --json` には契約証明の結果が無いため `ContractVerification` は常に `Unverified`。型検査の成功を証明済みにしない。ソース SHA-256 の指紋で陳腐化。`test/check-result.test.mjs`（6 状態の遷移） | 一部：5 状態の識別と「型検査合格を証明済みにしない」はコードと試験で確認。**契約証明済み・反例あり**は、実機が返さないため固定ベクタ（`contracts` 配列）の試験でのみ表現されており、実際の `sigil` 出力では起こらない | 一部：同上。本体の `sigil check` に契約証明の結果 JSON が無い限り、証明済み・反例ありの実機経路は未達 |
| クライアント両出力 `--client js\|wasm` | Atelier のコード・画面・試験に `wasm`・`--client`・`--emit` の記述なし（`src public test README.md Dockerfile` を検索）。Atelier は Sigil のクライアント出力を使わない静的 JS 画面 | 未達：選択の機構が無い | 未達：本体にも `sigil ide` が無い（本体の `--emit js\|wasm` が該当する出力選択） |
| AI 向け LSP の維持 | Atelier は `sigil spec`・`sigil check` を呼ぶだけで、`sigil lsp` の起動・停止・仲介をしない。LSP を阻害するコードも、LSP の稼働を確かめる試験も無い | 未検証：「IDE 稼働中も `sigil lsp` が通常通り動く」ことを確かめる根拠が Atelier に無い（衝突するコードは見当たらないという読解止まり） | 一部：`sigil lsp` は本体にあり試験群がある。IDE 稼働中の動作と CLI／IDE の結果の自動一致は未確認 |
| 安全境界の防御（403／traversal） | `src/security.mjs`（絶対パス・`..`・NULL・バックスラッシュ・`.sigil` 以外・シンボリックリンク脱出を 403）、`sigil` は shell なしで固定オプション、`--trust-base` を受け付けない、GET／HEAD 以外は 405。`test/server.test.mjs`（`..`・絶対パス・NULL・シンボリックリンクで 403、POST／PUT／DELETE で 405）、`test/spec-diff.test.mjs`（スナップショット指定の同種試験）、`scripts/docker-test.sh`（範囲外 403・絶対パス 403・POST 405） | 満たす（Atelier）：コードと試験が条件の文面に対応する（実行は `npm test` 1 回、CI 実績は未確認）。ただし対象は Atelier 自身の API で、注入は shell 非経由と固定オプションの読解による | 一部：Atelier では満たすが、条件は `sigil ide` の安全境界。本体に実装なし |
| 並行・上限の遮断 | `src/security.mjs` の定数（4 並行・30 秒・16 MiB・1,000 ファイル／50 MiB）と `ConcurrencyLimiter`（超過 429）、タイムアウト 504、応答上限 413、走査上限で比較・検査を拒否。`test/server.test.mjs`（5 並行で 4 件 200 と 1 件 429、タイムアウト 504）、`test/spec-diff.test.mjs`（429・504・413）。ADR 0043 決定 4 の値と一致 | 満たす（Atelier）：4 種の遮断がコードと試験に対応（`npm test` 1 回、CI 実績は未確認）。「サーバーがクラッシュしない」ことは各試験が後続の応答を確認する範囲まで | 一部：Atelier では満たすが、本体の `sigil ide` に実装なし（`src/limits.rs` とは別物） |

**まとめ**: Atelier 側では「安全境界」「並行・上限の遮断」は満たす、「単一 Docker 配布物」「画面 1〜3」は一部、「クライアント両出力」は未達、「AI 向け LSP の維持」は未検証。条件全体では、本体に `sigil ide` も Sigil 製の IDE も無いため、**満たす行は 1 つも無く、P2-5 は未達のまま**である。Atelier が満たす行があることを P2-5 の完了と読んではならない。

### ADR 0083 の主張の確認（Atelier `92e35e6`）

| ADR 0083 の主張 | 実物 | 確認結果 |
|---|---|---|
| 読み取り専用の仕様画面が稼働 | `/api/spec-tree`・`/api/spec`・`/api/spec-diff`・`/api/check-run` が GET で動き、`public/` が画面を配信、書き込みは 405（試験あり）。ただし**現行は読み取り専用ではない**：工房段 (ii)〜(iii-b) で `/api/workshop-specs`・`/api/workshop/instructions`・`/api/coordinator/seats/spawn`（見習い CLI の起動）・`/api/archive/*` が追加され、仕様の保存や CLI 実行を受け付ける（README「暫定構成」）。画面の描画は実ブラウザ試験が無く未確認 | 一部：仕様表示・差分・検証の API は実在し試験もある。「読み取り専用」は ADR 0083 自身が置き換えた決定で、現行 Atelier は書き込み・実行系を含む。「稼働」を実ブラウザ・実コンテナで確認したわけではない |
| 段 0〜3 完了 | 段 1（仕様表示）・段 2（仕様差分）・段 3（検証結果）と Docker 配布（`Dockerfile`、`docker` ジョブ）の成果物がコード・試験・README に実在。段 0 の内容は Atelier 側に独立した成果物が無く、確認できない | 一部：段 1〜3 は成果物を確認。段 0 は確認できない。完了判定は ADR 0081 の段表基準での自己申告で、CI 実績は未確認 |
| 段 4（Sigil 化）保留 | README が「段4で ADR 0043 の Sigil 製構成へ移行」と書き、現行は Node.js 実装（`package.json` `engines` node>=22、依存なし）。Sigil で書かれた Atelier のコードは無い | 確認：Atelier は Node.js 実装のままで、Sigil 化は未実施。保留の意思決定そのもの（ADR 0083）は本体側の記述 |


## 3. ADR 0038「P2 全体の完了条件」

| # | 条件 | 判定 |
|---|---|---|
| 1 | P2-1〜P2-5 の各段が完了 | 未達：P2-3 は条件 1〜4 とも本体の根拠があるが、Bearer 認証経路の実ブラウザ操作とコンテナ内の実ブラウザ確認は未確認。P2-4 は小アプリの実ブラウザ比較に加え、共通の適合例の一部（値・契約／算術／篩型の停止・破棄の列・出力）を Wasm で実ブラウザ実行し評価器・JS と一致を確認済み（#953）。外部作用 `console.log`（Int・String・Bool）の出力の一致も確認済み（#955）。Float の `console.log`（#957）・Unit の `console.log`（#961）も一致を確認済み。`Path`・`Cell`・`Shared` など一部の型・標準操作は Wasm が未対応で、実行しての比較は未確認。UI／フルスタックの `console.log` は言語規則上実行できないため対象外（Issue #963）。P2-5 は条件全体で未達（Atelier 側の満たす行はあるが、本体に `sigil ide` が無い。上記） |
| 2 | JS と Wasm が同じ UI／フルスタック適合例を実行 | 一部：UI 小アプリ（#943）とフルスタック小アプリ（#949）に加え、共通の適合例 26 事例モジュール（JS／Wasm 共通 25 件＋Wasm のみ 1 件。外部作用 `console.log` の Int・String・Bool・Float・Unit を含む）を JS・Wasm 両出力で実ブラウザ実行し、SIR 評価器と出力・値・停止・破棄の完全一致を確認（`tests/wasm_conformance_browser_953.rs`。CI `browser` ジョブ（run 48198947648、job 147946039306、head `6db1734`）で Chromium 159.0.8154.6／Firefox 159.0／WebKit（UA `Version/60.5`）の 3 エンジンを必須指定で通過）。UI／フルスタックでの `console.log` は言語規則上実行できないため対象外（`--ui` 入口の効果は `dom` のみ、`view`／`update` の効果は `none`。JS 出力も同じ検査で非対称なし）。`String.trim`／`lines` は Wasm 対応済みで共通適合例に追加した（#965。CI `browser` ジョブ（run 48207639341、job 147975551660、head `df34321`）で Chromium／Firefox／WebKit の 3 エンジンを必須指定で通過）。`Bytes` の操作（`String.as_bytes`・`with_capacity`・`from_list`・`set`・`slice`・`concat`・`extend`・`to_string_utf8`・`push_u16_be`／`u32_be`／`u64_be`／`u32_le`・`read_u32_be`）は Wasm 対応済みで共通適合例に追加した（#969）。`List.map`／クロージャ（捕捉あり・なし・名前つきの関数）も Wasm 対応済みで共通適合例に追加した（#971）。**満たせていない部分**: 一部の型・標準操作（`Path`・`Cell`・`Shared`）は Wasm 未対応で比較していない（`ct_eq` は #983 で対応済み。26 事例モジュール全体をCI `browser` ジョブ（run 48256173810、job 148138566551、head `32b72af`）で Chromium／Firefox／WebKit の 3 エンジンを必須指定で通過）。`Float` のビット列変換は JS 出力が未対応のため、評価器と Wasm だけの比較（JS との三者比較はしていない）。ADR 0039 決定 6 の許可一覧全体を Wasm で実ブラウザ実行したわけではなく、したがって「一部」のまま |
| 3 | IDE が P1 の Docker/OCI 配布で、仕様表示・二版差分・版に結び付いた検証結果を表示し、出力選択可 | 未達：Atelier（`92e35e6`）には Docker 配布・3 画面があるが、Node.js 実装で Sigil 製ではなく、出力選択（JS／Wasm）が無い。実ブラウザ試験・CI 実績も未確認。本体に IDE なし |
| 4 | LSP の AI 診断・仕様参照の維持、CLI と IDE の結果の自動一致 | 一部：`sigil lsp` は本体にある。Atelier の画面と `sigil spec` の出力の一致は Atelier の試験で確認（`/api/spec-diff` と `/api/spec` の一致）。IDE 稼働中の LSP 維持は未検証 |
| 5 | 段ごとの検証記録（適合・境界拒否・ブラウザ操作・コンテナ統合・安全承認） | 一部：本記録が棚卸しの初回。各段の PR に試験はあるが、まとまった記録は本記録のみ |
| 6 | P1 公開前の残課題 #547〜#552 を解決済みとして扱わない | 本記録は扱っていない（確認対象外） |

## 4. 次段の候補（本 Issue では実装しない）

1. **Wasm 出力の実ブラウザ試験**: CI `browser` ジョブに Wasm の UI／フルスタック小アプリを 3 エンジンで追加し、JS 出力と同じ操作・同じ表示・同じ拒否を比較（ADR 0042 決定 7）。
   - 更新（Issue #943）: UI 小アプリ分は `tests/wasm_browser_943.rs` と CI `browser` ジョブで着手済み。UI 小アプリの 3 エンジン CI 実績は確認済み。残りはフルスタック小アプリ（候補 3 と共通）。
   - 更新（Issue #949）: フルスタック小アプリ分も `tests/fullstack_browser_949.rs` と CI `browser` ジョブで 3 エンジン通過（run 48150290579）。候補 1 の残りは、共通の適合例（値・契約・停止の比較）を Wasm で実ブラウザ実行する分のみ。
   - 更新（Issue #953）: 共通の適合例の Wasm 実ブラウザ実行を `tests/wasm_conformance_browser_953.rs` で追加し、CI `browser` ジョブ（run 48167745026、job 147837249053、head `f19d4e7`）で 3 エンジン通過。値・契約／算術／篩型の停止・破棄の列は評価器・JS と一致。**未達成として残る**: 外部作用（`console.log`）は Wasm が未対応で比較できず（拒否の確認のみ）、`String.trim`／`lines`・`List.map`／クロージャ・`Bytes` の一部操作も Wasm 未対応のため含めていない。これらは Wasm 出力側の対応（別の実装課題）が要る。候補 1 は「対応済み」とはしない。
   - 更新（Issue #955）: Wasm 出力が非 UI の入口の `console.log`（Int・Bool・String）を host の `log(text)` 経由で実行できるようになり、`tests/wasm_conformance_browser_953.rs` に外部作用の事例と `host.log` 失敗の場面を追加。CI `browser` ジョブ（run 48177193275、job 147870598538、head `f5dcb83`）で Chromium 159.0.8154.6／Firefox 159.0／WebKit（UA `Version/60.5`）の 3 エンジンを必須指定で通過。**未達成として残る**: `console.log` の Float・集成値と UI／フルスタックの Wasm（生成前に拒否）、`String.trim`／`lines`・`List.map`／クロージャ・`Bytes` の一部操作。候補 1 は「対応済み」とはしない。
   - 更新（Issue #957）: Wasm 出力が `console.log` の Float を、Wasm の中だけで作る最短表記（多倍長整数。host の助けなし。ADR 0042 確認事項 4）で host の `log(text)` へ渡せるようになり、`console_float` 11 事例（構造体の Float 欄・`List<Float>` の破棄記録を含む）を追加。CI `browser` ジョブ（run 48186917872、job 147904544424、head `29430de`）で Chromium 159.0.8154.6／Firefox 159.0／WebKit（UA `Version/60.5`）の 3 エンジンを必須指定で通過。**未達成として残る**: Unit の `console.log`（`&Unit` の借用が未対応）と UI／フルスタックの Wasm での `console.log`（生成前に拒否）、`String.trim`／`lines`・`List.map`／クロージャ・`Bytes` の一部操作。集成値の `console.log` は `Displayable` 外で検査器が拒否する（Wasm 固有ではない）。候補 1 は「対応済み」とはしない。
   - 更新（Issue #961）: Wasm 出力が非 UI の入口の `console.log` の Unit を、評価器・JS 出力と同じ `()` で host の `log(text)` へ渡せるようになり（`&Unit` の借用は読まれない番地を積む最小の対応）、`console_unit` 4 事例（停止例を含む）を追加。UI の Wasm での `console.log` の拒否は `tests/wasm_ui_919.rs` で確認。CI `browser` ジョブ（run 48198947648、job 147946039306、head `6db1734`）で Chromium 159.0.8154.6／Firefox 159.0／WebKit（UA `Version/60.5`）の 3 エンジンを必須指定で通過。**未達成として残る**: UI／フルスタックの Wasm での `console.log`（生成前に拒否）、`String.trim`／`lines`・`List.map`／クロージャ・`Bytes` の一部操作。候補 1 は「対応済み」とはしない。
   - 更新（Issue #963）: UI／フルスタックの Wasm での `console.log` は、`--ui` 入口（`start`）の効果が `dom` のみで、`view`／`update` の効果が `none` のため、言語規則上どの UI／フルスタックのプログラムでも実行できない。JS 出力にも同じ検査があり、JS と Wasm の非対称はない。したがって未達成項目ではなく**対象外**とし、上の記述（#953・#955・#957・#961 の「未達成として残る」のうち該当部分）を置き換える。`tests/wasm_ui_919.rs` の拒否は、入口の効果検査を通らないライブラリ直呼びでだけ到達する防御的な拒否の確認である。**未達成として残る**（「一部」の理由）: `String.trim`／`lines`・`List.map`／クロージャ・`Bytes` の一部操作。候補 1 は「対応済み」とはしない。
   - 更新（Issue #965）: Wasm 出力が `String.trim`（評価器の `char::is_whitespace` と同じ空白判定。U+0009–000D・0020・0085・00A0・1680・2000–200A・2028・2029・202F・205F・3000）と `String.lines`（`\n` で分け、最後の空の行は落とし、行末の `\r` を 1 つ外す）を Wasm の中だけで実行できるようになり、`tests/wasm_conformance_browser_953.rs` に `str_trim_lines` 事例（境界・Unicode 空白・停止時の `List<String>` の破棄）を追加。Wasm が未対応の標準操作は引き続き生成前に拒否する（拒否の確認は `String.as_bytes` で行う）。**未達成として残る**（「一部」の理由）: `List.map`／クロージャ・`Bytes` の一部操作。CI `browser` ジョブ（run 48207639341、job 147975551660、head `df34321`）で Chromium／Firefox／WebKit の 3 エンジンを必須指定で通過。候補 1 は「対応済み」とはしない。
   - 更新（Issue #967）: Wasm 出力の `String` の境界（`wasm_boundary.js`・`wasm_host.js` の `TextDecoder`）が先頭の U+FEFF を落とす、評価器・JS 出力との非対称を直した（`ignoreBOM: true`）。`tests/wasm_conformance_browser_953.rs` に `feff_boundary` 事例（入口の引数・戻り値・`console.log`・`List<String>` の往復、先頭が U+FEFF の文字列）を追加。CI `browser` ジョブ（run 48214113102、job 147997530921、head `674e35f`）で Chromium／Firefox／WebKit の 3 エンジンを必須指定で通過。**未達成として残る**（「一部」の理由）: `List.map`／クロージャ・`Bytes` の一部操作。候補 1 は「対応済み」とはしない。
   - 更新（Issue #969）: Wasm 出力が `Bytes` の操作（`String.as_bytes`・`Bytes.with_capacity`・`from_list`・`set`・`slice`・`concat`・`extend`・`to_string_utf8`・`push_u16_be`／`push_u32_be`／`push_u64_be`／`push_u32_le`・`read_u32_be`）を Wasm の中だけで実行できるようになり、`tests/wasm_conformance_browser_953.rs` に `bytes_ops`（境界・失敗の文言・停止時の破棄）と `bytes_utf8`（非 UTF-8 の文言。途中で切れた・不正な列の長さ 1〜3・有効な範囲の終わりの位置）を追加。失敗の文言は評価器（Rust の `from_utf8` など）・JS 出力と同じ。Wasm が未対応の標準操作は引き続き生成前に拒否する（拒否の確認は `List.map` で行う）。**未達成として残る**（「一部」の理由）: `List.map`／クロージャ。CI `browser` ジョブの run・job・head は PR の CI 完了後に追記する。候補 1 は「対応済み」とはしない。
   - 更新（Issue #971）: Wasm 出力が `List.map`／クロージャ（捕捉あり・捕捉なし・名前つきの関数。結果が `String`・要素が `String`／`List` の場合を含む）を Wasm の中だけで実行できるようになり、`tests/wasm_conformance_browser_953.rs` に `list_map`・`list_map_heap` 事例（停止時の結果の列・捕捉した構造体の破棄の列を含む）を追加。何も捕捉しないクロージャで `types.rs` が panic する問題（PR #970 の範囲外報告）も解消した（環境が `Unit` のクロージャは環境のブロックを作らない）。`--trace-drops` で、要素に構造体を含む一覧の `List.map` は、評価器の写し（破棄を記録しない）と Wasm の複製（記録する）で破棄の記録が食い違うため、生成前に拒否する。生成前拒否の確認は `List.min` と、構造体の一覧の `List.map` で行う。**未達成として残る**（「一部」の理由）: `List.min`／`max`／`find`／`max_by`／`min_by`／`sum`（Float）、`Option`／`Result` の `unwrap_or`／`map`／`ok_or`／`ok`／`map_err`、`Path`・`Cell`・`Shared`・`ct_eq`、`Int` の回転・`ashr`、`Float` のビット列変換（`src/codegen/wasm/gen.rs` の組み込みの分岐を実物で確認）。Issue #971 は「残りは `List.map`／クロージャのみ」としたが、実物ではこれらも未対応のため、候補 1 は「対応済み」とはしない。CI `browser` ジョブ（run 48223536888、job 148029555871、head `d800729`）で Chromium／Firefox／WebKit の 3 エンジンを必須指定で通過。
   - 更新（Issue #975）: Wasm 出力が `List.min`／`max`／`find`／`max_by`／`min_by`／`sum`（Float）を Wasm の中だけで実行できるようになり、`tests/wasm_conformance_browser_953.rs` に `list_agg`（複数要素・空・`String` 要素・捕捉あり／なし・名前つきの関数）・`list_agg_key`（`String`・`Float`（NaN）の鍵、`-0.0` の `sum`、空の一覧の `min`／`max` の `StdRequiresViolated`）・`list_agg_stop`（関数の中の桁あふれ・捕捉した構造体と鍵の破棄の列）を追加。空の一覧の停止は、呼び出しの地点と同じ関数・行・`during` を持つ合成地点（種類 `StdRequiresViolated`）で報告し、評価器と一致する。生成前拒否の確認は `Option.unwrap_or` に切り替えた。**未達成として残る**（「一部」の理由）: `Option`／`Result` の `unwrap_or`／`map`／`ok_or`／`ok`／`map_err`、`Path`・`Cell`・`Shared`・`ct_eq`、`Int` の回転・`ashr`、`Float` のビット列変換。候補 1 は「対応済み」とはしない。CI `browser` ジョブ（run 48228317088、job 148045574730、head `cba2448`）で Chromium／Firefox／WebKit の 3 エンジンを必須指定で通過。
   - 更新（Issue #974）: Wasm 出力の `List.sum`（Int）の桁あふれが、停止の種類 `StackExhausted`（呼び出しの地点の種類）で報告され、評価器・JS 出力の `Overflow` と食い違っていたのを直した。呼び出しの地点と同じ関数・行・`during` を持つ合成地点（種類 `Overflow`）を使う（#975 の合成地点の仕組みを `kind_stop` に一般化。同じ行の呼び出しは呼び出しの地点を共有するので、（呼び出しの地点、種類）で引く。`list_sum_min_same_line` 事例で `sum` と `min`／`max` が同じ行にある両順序を確認）。`tests/wasm_conformance_browser_953.rs` の `list_sum_overflow` 事例（`main` の中で直接・別の関数の中・契約 `requires` の式の中）で、評価器・JS と停止の種類・関数・行・`during` が一致することを確認（修正前は `StackExhausted` で失敗することも確認）。ほかの組み込みで同じ取り違えがないかは、評価器の `builtin_stop` を読んで確認した（Wasm 対応の組み込みで固有の停止を持つのは `List.sum`（Int）・`List.min`／`max` だけで、残りは未対応の `raw.*`・`SyncShared`）。CI `browser` ジョブ（run 48234147953、job 148065070379、head `f497ecb`）で Chromium／Firefox／WebKit の 3 エンジンを必須指定で通過。
   - 更新（Issue #978）: Wasm 出力が `Option`／`Result` の `unwrap_or`／`map`／`ok_or`／`ok`／`map_err` を Wasm の中だけで実行できるようになり、`tests/wasm_conformance_browser_953.rs` に `opt_res`（`Some`／`None`・`Ok`／`Err`・`String` の中身・捕捉あり／なし・名前つきの関数・捕捉した構造体の破棄の列）・`opt_res_heap_stop`（構造体の中身・`Err` の中身の破棄・`map`／`map_err` の関数の中の停止）を追加。ブロックは再利用し（`ok_or` の `Some`、`ok` の `Ok`、`map`／`map_err` の該当しない腕、該当する腕は中身だけを書き換え）、停止時は関数の戻り値（ゼロ）をそのまま書いて破棄できる形に保つ。名前つきの関数を局所に置かず値として直接渡す場合に、関数値の型番号が未登録で生成が panic する既存の問題（`xs.map(named)` も同じ）も、型の登録を足して直した。生成前拒否の確認は `Int.ashr` に切り替えた（`Path` は JS 出力も未対応のため使えない）。**未達成として残る**（「一部」の理由）: `Path`・`Cell`・`Shared`・`ct_eq`、`Int` の回転・`ashr`、`Float` のビット列変換。候補 1 は「対応済み」とはしない。CI `browser` ジョブ（run 48240567471、job 148086448312、head `26550ad`）で Chromium／Firefox／WebKit の 3 エンジンを必須指定で通過。
   - 更新（Issue #980）: Wasm 出力が `Int` の回転（`rotl`／`rotr`／`rotr32`。幅 32 は 32 ビットで回して非負に零拡張、それ以外は 64 ビット。量は下位ビットで負も 2 の補数）・`ashr`（量の範囲検査は lowering 済み。`i64.shr_s`）と `Float.to_bits`／`from_bits`（`reinterpret`）を Wasm の中だけで実行できるようになり、`tests/wasm_conformance_browser_953.rs` に `int_bits`（幅 0・31・32・33・64・負、量 0・31・32・33・63・64・65・負・最大・最小、符号の境界）・`int_ashr_range`（量が 0..64 の外なら `Overflow` 停止）・`wasm_only_float_bits`（NaN・±inf・-0.0・非正規化数・最大／最小・符号ビット・静かでない NaN のビット列）を追加。`Float` のビット列変換は JS 出力が未対応（生成を拒否する）ため、`wasm_only_` の事例として評価器と Wasm だけで値・停止・破棄の列を比べ、JS が生成を拒否することも確かめる（JS が対応したら印を外す）。生成前拒否の確認に使っていた `Int.ashr` は対応済みになり、JS 出力でも生成できて Wasm が拒否する形は `--trace-drops` の要素が構造体の `List.map` だけが残るため、そちらに切り替えた（`tests/js_browser_879.rs` の CLI 試験も同じ）。**未達成として残る**（「一部」の理由）: `Path`・`Cell`・`Shared`・`ct_eq`（いずれも JS 出力も未対応）。候補 1 は「対応済み」とはしない。CI `browser` ジョブ（run 48250569246、job 148119734791、head `0db265a`）で Chromium／Firefox／WebKit の 3 エンジンを必須指定で通過。
   - 更新（Issue #983・第 1 段）: `ct_eq`（`&Bytes` どうしの定数時間比較）を JS 出力（`ctEq`）と Wasm 出力（バイト列の全走査）の両方で実行できるようにした。長さが違えば false、同じ長さなら早期終了せず全バイトの差の OR を取る（評価器と同じ。定数時間性を保つ）。`tests/wasm_conformance_browser_953.rs` に `ct_eq` 事例（同一・先頭／末尾が違う・長さ違い（両順序）・空・UTF-8・NUL を含む）を追加し、評価器・JS・Wasm の値と破棄の列を比較する。**第 1 段に切り分けた理由と残り**: `Path`・`Cell`・`Shared` は意味が重く別段にする。`Path` は評価器の意味が Rust の `std::path`（実行 OS の区切り・成分の正規化。ADR 0006・`src/shared/path.rs`）で、値の使い道（`fs`）はブラウザに無く、型を境界・ホストに出す規則も未定のため、生成前拒否を維持して後続で判断する（黙って劣化させない）。`Cell`／`Shared` は共有所有と内部可変の意味、参照の数え方と破棄の列（`--trace-drops`）を評価器と一致させる設計が要るため後続とする。3 型の生成前拒否（JS・Wasm とも終了コード 1、出力を残さない）は `path_cell_shared_stay_rejected_before_generation_in_js_and_wasm` で固定した。候補 1 は「対応済み」とはしない。CI `browser` ジョブ（run 48256173810、job 148138566551、head `32b72af`）で Chromium／Firefox／WebKit の 3 エンジンを必須指定で通過（初回の head `e9a7d83` は、JS の実行時に `ctEq` が増えて利用例の生成物 `examples/14-browser-js/counter.mjs` が古くなり、`browser_example_generated_module_is_fresh` で失敗したため、再生成した）。
2. ~~フルスタック成果物のコンテナ内確認~~: **対応済み**（Issue #947、PR #948）。`tests/fullstack_container_947.rs` を CI `container` ジョブ（run 48142643629）で実行し通過。自動化クライアントでの確認で、実ブラウザ操作は含まない（候補 3）。コンテナ内の Bearer 認証経路は未確認で、必要なら別課題。
3. ~~フルスタックの実ブラウザ操作試験~~: **対応済み**（Issue #949、PR #950）。`tests/fullstack_browser_949.rs` を CI `browser` ジョブ（run 48150290579、job 147775399799、head `c946403`）で 3 エンジン × JS／Wasm 両出力で実行し通過。未確認として残るのは、Bearer 認証経路（`client.fetch_auth`）の実ブラウザ操作とコンテナ内の実ブラウザ確認。
4. **PR #940 の既知の限界**: ホスト割り当てのみで予備域を使い切る場合に `unreachable` が先に出る問題。#935 の上限と同性質で、停止の種類を保つ設計の検討が必要。
5. **P2-5 の本体側**: `sigil ide`（`--allow-dir`・`--port`・`--host`・`--client`）、仕様 JSON API、決定 4 の上限、IDE 用 Docker 配布物。着手前に ADR 0083 との整合（置き換え範囲、段 4 保留）を確定する。 Atelier 照合（#951）で、Atelier に無いもの（`--client js|wasm` 相当、Sigil 製構成、LSP 維持の確認）が分かった。
6. ~~Atelier 現行版の照合~~: **対応済み**（Issue #951）。`92e35e6` を実物で読み、上記 P2-5 表を更新。残る未確認は Atelier の CI 実績、Docker ビルド、画面の実ブラウザ表示、LSP 維持。
7. ~~3 エンジンの最低対応版の記録~~: **対応済み**（Issue #945）。[browser-verification.md](browser-verification.md) に検証実績の版を記録。約束する下限（ADR の机上見積りまで遡る古い版の実測）は別課題として残る。
8. **性能記録（Wasm と JS の比較）**: 合否条件ではないが記録は求められている。

## 5. 範囲外で気付いた点（修正していない）

- `docs/decisions/README.md` の 0043 行は「正式判定は未実施」だが、ADR 0043 本文の「状態」節では実施済みとされており、索引が古い。
- 0038・0043 ほか P2 関連 ADR の状態が「提案」のままで、実装の進み具合と乖離している。
- 3 エンジンの実績は CI 定義の読解による。直近の CI 実行結果そのものは本記録で再確認していない。

## 6. 変更していないもの

`src/limits.rs`・`.github/CODEOWNERS` には触れていない。コードの変更はなく、本記録は docs のみの追加である。
