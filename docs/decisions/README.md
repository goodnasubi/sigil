# 設計判断の記録（ADR）

Sigil の設計上の決定を、1 件 1 ファイルで記録します。

## 命名規則

`NNNN-短い題名.md`（例: `0001-vision-and-scope.md`）

## 各 ADR の構成

- **状態**: 提案 / 承認 / 却下 / 置き換え（この 4 語だけを使う。2026-12-12、Issue #1142 B2 の決定）
  - 提案: ADR の PR が `main` にマージされる前。
  - 承認: `main` にマージされた ADR。承認の根拠は、マージ条件（CI が緑 + 別系統のエージェントの承認。AGENTS.md の「レビューとマージ」）を満たした PR の承認記録。セキュリティ関連は CODEOWNERS の承認記録も要る。typesafe-ai 正式判定の実施の有無や、実装の進み（実装完了・M5 完了など）は状態語にせず、状態の行の括弧内の注記か本文に書く。
  - 却下: 検討して採らなかったもの。
  - 置き換え: その ADR の決定がすべて後の ADR に置き換えられたもの。一部の決定だけが置き換えられた・補足されたときは「承認」のままにし、下の「置き換え・補足の記録」に従う。
- **背景**: 何を決める必要があったか
- **選択肢**: 検討した案と、それぞれの利点・欠点
- **決定**: 採用した案と理由
- **影響**: 決定によって変わること

## 置き換え・補足の記録

ある ADR が別の ADR の決定を置き換える・補足するときは、次の 3 か所に相互参照を残す。本文は当時の記録として直さない。

1. 後の ADR のヘッダーに「置き換え・補足の対象: 元の ADR（置き換える決定・補足する決定）」を書く（例: ADR 0083、0085、0086）。
2. 元の ADR のヘッダー（状態・日付・対象の並び）に「置き換え・補足された記録: 後の ADR（何が置き換わったか・補足されたか）」を足す（例: ADR 0043、0081、0031）。足すのは参照の 1 行だけで、元の決定の本文は変えない。対象となる決定番号（決定番号がない場合は対象項目）まで書く。
3. 下の一覧の元の ADR の状態の列に、後の ADR 番号への参照を書く（一覧性を保つため、表のセルには後の ADR 番号と置き換え／補足の区別だけを書き、決定番号の詳細は元の ADR のヘッダーに置く）。

有効な決定は、後の ADR の「置き換え・補足の対象」とその本文に従う。ADR 全体が置き換えられたときだけ、元の ADR の状態を「置き換え」にする。

## ADR と実装を同じ PR に入れた例外

AGENTS.md のとおり、ADR の PR は ADR だけにする（実装を混ぜない）。次の ADR は、過去に実装を同じ PR に入れた**例外**として記録する。遡及して分割はしない。今後は例外を作らない。

| ADR | 例外の記録 |
|---|---|
| [0090](0090-ide-client-spec-view.md)・[0091](0091-ide-spec-diff.md)・[0093](0093-ide-cli-docker.md) | 状態の行に「実装は同じ PR に入っている」と記録済み |
| [0092](0092-ide-verification-view.md) | 状態の行に、実装を ADR と同じ PR（#1023）に入れたと記録済み |
| [0105](0105-string-ops-stage0a.md) | 状態の行に、typesafe-ai 正式判定（確率 0.92、confidence 0.88）により実装と ADR を同じ PR（#1382）に入れたと記録済み |

## 一覧

新しい ADR の番号は、この表に「予約」の行（状態の欄は「提案（予約: Issue #…）」）を足して確保する。

| 番号 | 題名 | 状態 |
|---|---|---|
| [0001](0001-vision-and-scope.md) | 言語の目標と範囲 | 承認 |
| [0002](0002-syntax-family.md) | 構文の基本形 | 承認。ADR 0103 が補足 |
| [0003](0003-ownership-and-borrowing.md) | 所有権と借用の規則 | 承認 |
| [0004](0004-effects.md) | 効果（副作用）の扱い | 承認。ADR 0088 が補足 |
| [0005](0005-long-term-goals.md) | 長期目標と段階計画 | 承認 |
| [0006](0006-p0-scope-and-bootstrap.md) | P0 の範囲と実装の始め方 | 承認。ADR 0084・0094・0103 が補足 |
| [0007](0007-concurrency-model.md) | 並行処理のモデル | 承認。ADR 0084・0088 が補足 |
| [0008](0008-m0-notation.md) | M0 の前に決める表記 | 承認。ADR 0103 が補足 |
| [0009](0009-lexical-and-grammar.md) | 字句と文法の全体仕様 | 承認。ADR 0103・0108 が補足 |
| [0010](0010-fmt-and-m0-addendum.md) | 正規形と M0 の細目 | 承認 |
| [0011](0011-type-system-scope.md) | 型システムの範囲（M1 の前） | 承認。ADR 0094 が補足 |
| [0012](0012-ownership-check-and-stdlib.md) | 所有権の検査の範囲と標準ライブラリの細目（M2 の前） | 承認 |
| [0013](0013-termination-stdlib-and-function-values.md) | 停止の扱い・標準ライブラリの正式な一覧・関数の値の渡し方（M3 の前） | 承認。ADR 0102・0105・0106・0107 が補足 |
| [0014](0014-core-and-os-split.md) | 標準ライブラリの核と OS 依存部分の分割（M4） | 承認 |
| [0015](0015-m5-native-output.md) | M5 の範囲と、ネイティブ出力のコンパイラ構成 | 承認 |
| [0016](0016-trust-base-declaration.md) | 信頼基盤（`trust base`）の宣言方法と、検査を外した箇所の契約の書き方 | 承認 |
| [0017](0017-run-on-sir-evaluator.md) | `sigil run` の実行器と、インタプリタの破棄の順序の食い違いの扱い | 承認 |
| [0018](0018-p1-scope.md) | P1 の範囲・順序・PR の分け方と、P0 から持ち越した項目の扱い | 承認。ADR 0089 が補足 |
| [0019](0019-m6-machine-spec-and-language-server.md) | M6 の仕様の機械向けの形式と、言語サーバー | 承認 |
| [0020](0020-p1-security-addendum.md) | P1 のセキュリティの追補（定数時間・ファジング・公開前のレビュー・DoS の上限） | 承認 |
| [0021](0021-module-unit-and-visibility.md) | モジュールの単位と公開の範囲 | 承認 |
| [0022](0022-type-identity-traits-and-function-types.md) | 型の同一性、利用者のトレイト、関数の型をフィールド・戻り値に置くこと | 承認（マージ済み） |
| [0023](0023-bytes-and-bitwise.md) | Bytes 型とビット演算 | 承認（マージ済み） |
| [0024](0024-crypto-primitives.md) | 暗号の基本部品（SHA-256・HMAC・PBKDF2・定数時間比較・秘密値の保護） | 承認 |
| [0025](0025-runtime-replacement.md) | ランタイムの置き換え（原始操作・大域状態・確保器・標準ライブラリの Sigil 実装） | 承認（マージ済み）。ADR 0088・0089 が補足 |
| [0026](0026-p1a-concurrency.md) | 並行処理 P1-a（SIR 評価器での構造化並行処理・性質の手付け・要求の隔離） | 承認（マージ済み） |
| [0027](0027-ai-era-security-design-principles.md) | AI が書く前提の安全設計原則（攻撃側 AI の実証知見に基づく） | 承認 |
| [0028](0028-task-suspend-on-bare.md) | bare における task.suspend の許可（task.yield の協調点） | 承認 |
| [0029](0029-scope-arena-allocation.md) | 生成コードの値の確保にスコープアリーナ（データスタック）を導入する検討 | 承認 |
| [0030](0030-p1b-native-concurrency.md) | 並行処理 P1-b（ネイティブ出力での状態機械の変換・実行の割り当て・epoll・スレッドの作成・原子的な操作） | 承認（マージ済み） |
| [0031](0031-p1-first-wait-ops-and-socket-api.md) | 最初の待ちの操作とソケット API の形（fd／期限で中断する操作・TCP の最小 API・複数ルートの入口・段階 6 の PR 分割） | 承認（予約: Issue #369）。範囲は ADR 0057 が変更 |
| [0032](0032-p1-http-server.md) | HTTP/1.1 サーバー（範囲・API・`task.roots` の上の接続の処理・上限の入口・密輸の規則・ファジング・PR 分割。PR 6-3g） | 承認（判断点 A〜I は決定済み。Issue #407） |
| [0033](0033-p1-framework.md) | サーバーアプリケーションのフレームワーク（目的・範囲・既存 ADR からの持ち越し事項・脅威と対策・判断点 A〜K・実装段分け案。段階 6-4） | 承認（判断点 A〜K は決定済み・6-4a〜6-4g 実装完了。Issue #445・#490） |
| [0034](0034-p1-postgresql-client.md) | PostgreSQL クライアント（段階 6-5） | 承認（実装完了。判断点 A〜G は決定済み・6-5a〜6-5g 実装完了。Issue #446・#519） |
| [0035](0035-p1-container-image-tool.md) | P1 のコンテナイメージの道具（段階 6-2） | 承認（判断点 A〜C 決定済み。Issue #447）。ADR 0093 が補足 |
| [0036](0036-bounded-binary-io.md) | 上限付きバイナリ I/O（段階 6-2a） | 承認（予約: Issue #453、[PR #457](https://github.com/goodnasubi/sigil/pull/457) で所有者承認を経てマージ済み） |
| [0037](0037-p1-authentication.md) | HMAC ベアラートークンによる認証（段階 6-6） | 承認（予約: Issue #501、細目は正式判定済み） |
| [0038](0038-p2-scope.md) | P2 の範囲（Web フルスタックと仕様レビュー IDE） | 承認（Issue #553、[PR #554](https://github.com/goodnasubi/sigil/pull/554)、範囲は正式判定済み） |
| [0039](0039-p2-1-javascript-output.md) | P2-1 JavaScript 出力 | 承認（Issue #555、[PR #556](https://github.com/goodnasubi/sigil/pull/556)、正式判定を ADR 内に記録）。ADR 0084 が補足 |
| [0040](0040-p2-2-ui-model.md) | P2-2 UI の記述モデル | 承認（Issue #557、[PR #558](https://github.com/goodnasubi/sigil/pull/558)、正式判定を ADR 内に記録） |
| [0041](0041-p2-3-fullstack.md) | P2-3 フルスタック（ブラウザ／サーバー分離・型付き通信・静的配信） | 承認（Issue #561、[PR #563](https://github.com/goodnasubi/sigil/pull/563)、正式判定を ADR 内に記録）。ADR 0090 が補足 |
| [0042](0042-p2-4-wasm-output.md) | P2-4 WebAssembly 出力 | 承認（Issue #565、[PR #566](https://github.com/goodnasubi/sigil/pull/566)、正式判定を ADR 内に記録）。ADR 0084 が補足 |
| [0043](0043-p2-5-ide.md) | P2-5 仕様レビュー IDE | 承認（Issue #567、[PR #568](https://github.com/goodnasubi/sigil/pull/568)、正式判定を ADR 内に記録）。一部の決定は ADR 0083 が置き換え（ADR 0081・0085・0086・0088・0091〜0094 は補足） |
| [0044](0044-p4-scope.md) | P4 の範囲（データベースとリポジトリ管理） | 承認（予約: Issue #571、正式判定を ADR 内に記録） |
| [0045](0045-p4-1-database-core.md) | P4-1 データベースの核 | 承認（予約: Issue #573、正式判定を ADR 内に記録） |
| [0046](0046-p4-2-database-server.md) | P4-2 データベースサーバー | 承認（予約: Issue #578） |
| [0047](0047-p4-3-repository-core.md) | P4-3 リポジトリの核 | 承認（予約: Issue #580、正式判定は未実施・ADR 内に理由と問いを記録） |
| [0048](0048-p4-4-repository-transfer-and-hosting.md) | P4-4 リポジトリの転送とホスティング | 承認（予約: Issue #582、正式判定を ADR 内に記録） |
| [0049](0049-common-fs-boundary.md) | 共通 fs 境界（公開 API・資源・排他ロック・位置 I/O・同期・原子的置換・ファイルモード） | 承認（予約: Issue #584、改訂: Issue #623 は正式判定済み、起草時の本体は未実施・ADR 内に理由と問いを記録） |
| [0050](0050-if-question.md) | 制御構造の条件・対象式における `?` の早期リターン | 承認（予約: Issue #606、正式判定を ADR 内に記録） |
| [0051](0051-ipv6-listen.md) | net.listen における IPv6 数値アドレスの受け付け | 承認（予約: Issue #613、正式判定は未実施・ADR 内に理由と問いを記録） |
| [0052](0052-compression-contract.md) | 圧縮の契約 | 承認（予約: Issue #635、正式判定を ADR 内に記録） |
| [0053](0053-p5-container-management.md) | P5 コンテナ管理 | 承認（予約: Issue #637、正式判定を ADR 内に記録） |
| [0054](0054-p6-os.md) | P6 の OS 本体 | 承認（予約: Issue #641、正式判定を ADR 内に記録） |
| [0055](0055-string-bytes-length-names.md) | String・Bytes の長さの名前（単位を名前で分ける） | 承認（予約: Issue #631、正式判定を ADR 内に記録） |
| [0056](0056-sigix-web-server.md) | sigix: Web サーバー（段階 1 静的配信・段階 2 リバースプロキシ） | 承認（予約: Issue #647） |
| [0057](0057-udp-sockets.md) | UDP ソケットの追加（ADR 0031 の範囲変更） | 承認（予約: Issue #677、正式判定を ADR 内に記録） |
| [0058](0058-tls13-crypto-primitives.md) | TLS 1.3 のための暗号部品 | 承認（予約: Issue #676、正式判定を ADR 内に記録） |
| [0059](0059-kv-store.md) | KV ストア（sigil-stash-kv） | 承認（予約: Issue #723、正式判定を ADR 内に記録） |
| [0060](0060-rune-auth.md) | 認証・セッション管理（sigil-rune-auth） | 承認（予約: Issue #725、正式判定は未実施・問いを ADR 内に記録） |
| [0061](0061-ct-eq-external-registration.md) | 外部モジュールの定数時間検査（ct_eq）の登録方法 | 承認（予約: Issue #727、正式判定は未実施・問いを ADR 内に記録） |
| [0062](0062-os-effects-categories.md) | OS カーネル向け効果カテゴリ（アドレス空間操作・割り込み制御・機器 I/O） | 承認（予約: Issue #744、正式判定は未実施・問いを ADR 内に記録） |
| [0063](0063-shield-tls.md) | TLS 終端（sigil-shield-tls） | 承認（予約: Issue #749、正式判定を ADR 内に記録） |
| [0064](0064-ecdsa-p256.md) | std.crypto の ECDSA P-256 署名 | 承認（予約: Issue #752、正式判定を ADR 内に記録） |
| [0065](0065-ecdh-p256.md) | std.crypto の P-256 ECDH | 承認（予約: Issue #759、正式判定は未実施・問いを ADR 内に記録） |
| [0066](0066-herald-queue.md) | メッセージキュー（sigil-herald-queue） | 承認（予約: Issue #768、問いを ADR 内に記録） |
| [0067](0067-argus-observe.md) | 監視・ログ収集（sigil-argus-observe） | 承認（予約: Issue #771、問いを ADR 内に記録） |
| [0068](0068-aegis-waf.md) | Web アプリケーション・ファイアウォール（sigil-aegis-waf） | 承認（予約: Issue #775、正式判定を ADR 内に記録） |
| [0069](0069-summon-functions.md) | サーバーレス関数実行環境（sigil-summon-functions） | 承認（予約: Issue #785、正式判定を ADR 内に記録） |
| [0070](0070-anima-llm-stage-plan.md) | 自前 LLM 接続層の実装段（sigil-anima-llm） | 承認（マージ済み） |
| [0071](0071-raven-mail.md) | メール配信部品（sigil-raven-mail） | 承認（予約: goodnasubi/sigil-raven-mail#1） |
| [0072](0072-orchestra.md) | ワークフロー・オーケストレーション（sigil-orchestra） | 承認（予約: Issue #800、正式判定を ADR 内に記録） |
| [0073](0073-atlas-dns.md) | DNS サーバー（sigil-atlas-dns） | 承認（予約: Issue #805、typesafe-ai 正式判定は 2026-12-01 03:45 JST に実施済み・7 問すべて採用案と一致。入出力を ADR 内に記録） |
| [0074](0074-hourglass-time.md) | 時刻同期部品（sigil-hourglass-time） | 承認（予約: Issue #808、正式判定を ADR 内に記録。補足: Issue #810 でレビュー推奨 9 件を反映） |
| [0075](0075-stdlib-subsecond-clock-and-adjustment.md) | サブ秒壁時計とホスト時計補正の入口（std.os.clock 拡張） | 承認（予約: Issue #814、しきい値初版値等の typesafe-ai 正式判定は未実施・問いと仮値を ADR 内に記録） |
| [0076](0076-forge-attest.md) | 署名・検証部品（sigil-forge-attest） | 承認（予約: Issue #820、typesafe-ai 正式判定は未実施・問いと理由を ADR 内に記録。補足: ADR 0100） |
| [0077](0077-seer-preempt.md) | 先回り監査部品（sigil-seer-preempt） | 承認（予約: Issue #840、typesafe-ai 正式判定は 2026-12-04 に実施済み・6 問すべて採用案と一致。結果を ADR 内に記録） |
| [0078](0078-beacon-intel.md) | 脅威インテリジェンス共有網部品（sigil-beacon-intel） | 承認（予約: Issue #843、typesafe-ai 正式判定は未実施・問いと材料を ADR 内に記録し見張り側へ委任） |
| [0079](0079-vigil-ops.md) | 障害時の復旧運用部品（sigil-vigil-ops / Mamoru） | 承認（予約: Issue #846、正式判定を ADR 内に記録） |
| [0080](0080-lantern-stream.md) | 動画配信部品（sigil-lantern-stream / Sigil Toro） | 承認（予約: Issue #850、正式判定を ADR 内に記録） |
| [0081](0081-atelier-early-use.md) | Atelier 早期利用の段階計画と先行原型（ADR 0043 補足） | 承認（予約: Issue #854、計画の主要判断は typesafe-ai 正式判定済み）。段表は ADR 0083 が改訂（ADR 0085 は補足） |
| [0082](0082-agora-post.md) | SNS 部品（sigil-agora-post / Sigil Buzz） | 承認（予約: Issue #856、typesafe-ai 正式判定は未実施（環境にキーなし）・問いと暫定案を ADR 内に記録し見張り側へ委任） |
| [0083](0083-atelier-phase2-workshop.md) | Atelier 第 2 フェーズ「工房化」（ADR 0043 の一部決定の置き換え） | 承認（予約: Issue #859、typesafe-ai 正式判定を ADR 内に記録）。ADR 0085・0087 が補足 |
| [0084](0084-shared-cell-nested-and-boundary.md) | Shared／Cell の入れ子と入口境界（JS／Wasm 出力。ADR 0006・0007・0039・0042 補足） | 承認（予約: Issue #988、typesafe-ai 正式判定は 2026-12-09 に実施済み。入出力を records/ に記録） |
| [0085](0085-p2-5-ide-alignment.md) | P2-5 本体側と Atelier の整合（責務分界・置き換え範囲・段 4 の開始条件・本体側の段。ADR 0043・0081・0083 補足） | 承認（予約: Issue #993、typesafe-ai 正式判定済み。入出力を records/ に記録）。ADR 0087・0088・0090〜0094 が補足 |
| [0086](0086-lsp-spec-via-hover.md) | LSP の仕様参照は hover が担う（`sigil/spec` の名は実装しない。ADR 0043 決定 5 補足） | 承認（予約: Issue #999、typesafe-ai 正式判定済み。入出力を records/ に記録） |
| [0087](0087-workshop3-design-record.md) | 工房段 (iii) 設計の確定記録（司令塔の席のインタフェース・ガードレール分類表・記録庫。ADR 0083 決めないこと 3 点・ADR 0085 条件 2 の写し） | 承認（予約: Issue #1003、設計書の確定内容の写しで新しい仕様判断を含まない。置き場所は typesafe-ai 正式判定済み） |
| [0088](0088-process-run-operation.md) | `process.run` 外部プロセス起動の標準操作（シェルなし・許可リスト・上限付き。ADR 0004・0043・0085 補足） | 承認（予約: Issue #1007、typesafe-ai 判定は ADR 内に記録）。ADR 0089・0093 が補足 |
| [0089](0089-process-run-spawn-primitive.md) | `process.run` の起動経路（評価器専用 spawn プリミティブ）と署名・許可表の確定（ADR 0088 補足） | 承認（Issue #1006 / PR #1009）。ADR 0090 が補足 |
| [0090](0090-ide-client-spec-view.md) | クライアントの仕様表示（H4b）— 型付き表示用 API・静的配信・`--client js`／`--client wasm`（ADR 0085 決定 4 補足） | 承認（Issue #1011）。ADR 0091・0092 が補足 |
| [0091](0091-ide-spec-diff.md) | 仕様差分（H4c）— 差分用 API・スナップショットの突き合わせ・画面 2（ADR 0085 決定 4 補足） | 承認（Issue #1020）。ADR 0092 が補足 |
| [0092](0092-ide-verification-view.md) | クライアントの検証結果表示（H4d）— 検証結果 API・状態の見せ方・単位（ADR 0085 決定 4 補足） | 承認（Issue #1022 / PR #1023。H4d 初版の typesafe-ai 正式判定は Issue #1083 で実施済み）。ADR 0094 が補足 |
| [0093](0093-ide-cli-docker.md) | `sigil ide` と IDE 用 Docker（H4e）— 起動の入口・`--host`・クライアントのキャッシュ・最小の Docker 構成（ADR 0043 決定 6・7、ADR 0085 決定 4 補足） | 承認（Issue #1024、typesafe-ai 正式判定済み: adopt_all 0.99） |
| [0094](0094-contract-prover-adoption.md) | 契約証明器の採用方針（証明済み・反例の扱い、実装段の分割。ADR 0006 決定 5・ADR 0043 決定 1・3、ADR 0085 補足） | 承認（Issue #1040。typesafe-ai 正式判定の 6 問は暫定案と一致。判定対象外だった決定 5 と空虚な証明の扱いは実装で採用を確認） |
| [0095](0095-p3-scope.md) | P3 の範囲（Python の置き換えと Python 連携。実行形態の方式・Python 連携の形・実装段の分割。ADR 0005 決定 2 の段階 P3） | 承認（Issue #1098。typesafe-ai 正式判定は実施済み。決定 3 は判定が不一致で、所有者が共有ライブラリと生成束縛で確定） |
| [0096](0096-p3-1-script-run.md) | P3-1 スクリプト実行（入口の書式・引数と終了コード・効果の許可の形・検査結果の再利用・実装段・速さの測り方。ADR 0095 決定 1・2 の具体化） | 承認（Issue #1100。決定 3 の補足（標準入出力・引数の既定許可）は追加の判定が一致して例外なしで確定。typesafe-ai 正式判定は実施済み。決定 3・4 は判定が一致して確定、決定 1・2 は判定が不一致で、所有者が暫定案どおり確定） |
| [0097](0097-p3-2-repl.md) | P3-2 対話実行（入力の単位・セッションの状態・効果の許可・結果の報告・実装段・速さの測り方。ADR 0095 決定 1・2・4 の具体化） | 承認（Issue #1116。typesafe-ai 正式判定は実施済みで、7 問のうち 6 問が暫定案と一致。`ExitCode` は判定が不一致で、所有者が暫定案どおり確定。入出力を records/ に記録）。Issue #1122 で決定 7（値の保持の方式。評価器の再開できる実行、段 P3-2c0）を追加（typesafe-ai 正式判定で案 A に確定、0.86） |
| [0098](0098-repl-per-input-cost-and-check-reuse.md) | 対話実行の入力ごとの固定費と検査結果の再利用（内訳の測り方・再利用の採否と鍵・効果の確かめ方・使い方別の基準。ADR 0096 決定 4・ADR 0097 決定 2・6 の具体化） | 承認（Issue #1137。typesafe-ai 正式判定は実施済みで、4 問とも暫定案と一致。判定で確定。決定 4 の数値は目安） |
| [0099](0099-p3-3-python.md) | P3-3 Python からの呼び出し（共有ライブラリ・生成束縛・境界検査・効果・取っ手・実装段） | 承認（Issue #1157、[PR #1159](https://github.com/goodnasubi/sigil/pull/1159)。typesafe-ai の初回・追加・補足判定の入出力を records/ に記録、保留なし） |
| [0100](0100-forge-attest-bundle-kind.md) | 連携束（`karakuri-bundle`）の `artifact_kind`（ADR 0076 補足） | 提案（Issue #1240。信頼基盤に触れるため要承認。typesafe-ai 正式判定は実施済み、入出力を records/ に記録） |
| [0101](0101-opaque-struct.md) | 構造体単位で中身を閉じる印（`opaque struct`。ADR 0021 決定 4 の改訂） | 提案（Issue #1242。型の不変条件に関わるため要承認。typesafe-ai 正式判定は Issue 起票時に実施済み） |
| [0102](0102-stdlib-gaps-first-parts.md) | 標準ライブラリの穴埋めの最初の部品（`Int.to_string`・`String.concat`・`join`。ADR 0013 決定 2 の補足、U3-1） | 提案（予約: Issue #1268。typesafe-ai 正式判定は実施済みで 5 問とも一致（整数の文字列化と `join` は接戦）。入出力を records/ に記録。実装は U3-2 以降）。ADR 0105 が補足 |
| [0103](0103-canonical-form-enforcement.md) | 正規形を `sigil check` で強制するか（選択肢・AI が書く前提での効果と副作用・移行の手順・実装 PR の分け方。ADR 0002 規則 1 の扱い、U4-4） | 承認（予約: Issue #1308、PR #1309。typesafe-ai 正式判定で決定 D（`check` では強制せず、`fmt --check` を試験と CI で広げる）を採択。入出力を records/ に記録。移行は段 D-1〜D-5。問い 3（標準ライブラリの整形）は決まらず D-4 で別判断） |
| [0104](0104-p7-kagami.md) | Kagami（P7 ブラウザ）の範囲と段割り | 承認（Issue #1331。初版は段 1 のローカル文書のみ。WebMCP の P7 算入は段 5 開始前または P7 完了判定前に補足判断） |
| [0105](0105-string-ops-stage0a.md) | String テキスト操作 8 種（`split`・`contains`・`starts_with`・`ends_with`・`substring`・`replace`・`to_lower`・`to_upper`。ADR 0013 決定 2・ADR 0102 補足、Kagami 段 0a） | 提案（Issue #1381 / PR #1382。typesafe-ai 正式判定（確率 0.92、confidence 0.88）により同 PR に同梱） |
| [0106](0106-float-ops-stage0b.md) | Float 操作 8 種（`floor`・`ceil`・`round`・`min`・`max`・`abs`・`to_string`・`String.parse_float`。ADR 0013 決定 2 補足、Kagami 段 0b） | 提案（Issue #1383。実装は別 PR #1385） |
| [0107](0107-map-set-stage0d.md) | 文字列キーの対応表 `Map<V>` と文字列の集合 `Set`（ADR 0013 決定 2 補足、Kagami 段 0d） | 提案（Issue #1392。実装は別 PR） |
| [0108](0108-break-continue.md) | while ループの `break` / `continue` 文（ADR 0009 決定 4・7 補足、Kagami 段 0e） | 提案（Issue #1396。実装は別 PR） |
| [0109](0109-core-math.md) | 基礎数学関数を標準ライブラリへ入れる（`std.core.math`。ADR 0013 決定 2 補足、ADR 0095 決定 1 の一部） | 提案（予約: Issue #1418。typesafe-ai 正式判定は未実施（起草環境にキーなし）。入力を records/ に記録） |
