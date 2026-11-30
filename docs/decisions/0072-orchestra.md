# 0072: ワークフロー・オーケストレーション（sigil-orchestra）

- **状態**: 提案（実装の着手・完了、外部公開の承認を意味しない）
- **日付**: 2026-11-30（JST）
- **対象**: [goodnasubi/sigil#800](https://github.com/goodnasubi/sigil/issues/800)、レーン E
- **仕様基準**: sigil の `main`、`7b34fae`
- **範囲**: ADR の起草のみ。実装リポジトリは [goodnasubi/sigil-orchestra](https://github.com/goodnasubi/sigil-orchestra)（[ADR 0044](0044-p4-scope.md) 決定 4 のパターン）。本リポジトリのコンパイラ・標準ライブラリのコード変更は含めない。

## 背景

`sigil-orchestra` は、Sigil 製のワークフロー・オーケストレーション部品（製品名: **Baton**、2026-11-28 決定、組み合わせ3・短さ重視）である。Sigil バックエンドの各部品およびアプリケーションプロセスの実行を指揮するオーケストレーターとして機能する。

先行部品群との関係および前提となる既決事項は次のとおり。

| 部品 | 本 ADR での使い方 |
|---|---|
| sigil-container（[ADR 0053](0053-p5-container-management.md)） | 各部品プロセスおよびコンテナの低レベル隔離・ライフサイクル実行基盤（cgroups/namespaces/chroot） |
| sigil-herald-queue（[ADR 0066](0066-herald-queue.md)） | 長時間ジョブ・非同期タスクの受け皿、ステップ待機イベントの配送基盤 |
| sigil-summon-functions（[ADR 0069](0069-summon-functions.md)） | ワークフローステップにおける短時間・ステートレスな関数実行の委任先 |
| sigil-argus-observe（[ADR 0067](0067-argus-observe.md)） | 実行ログ・メトリクスの送り先（決定 2・3）。およびダッシュボード（総合監視ポータル）へのデータ供給元（クエリ API） |
| sigil-rune-auth（[ADR 0060](0060-rune-auth.md)、検証は [ADR 0037](0037-p1-authentication.md)） | HTTP 入口のトークン検証およびダッシュボード Web UI の運用者認証セッション管理 |
| sigil-db（[ADR 0045](0045-p4-1-database-core.md)）／sigil-stash-kv（[ADR 0059](0059-kv-store.md)） | ワークフロー定義、Run 実行状態、ステップ進捗、部品健全性記録の永続化先 |
| sigix（[ADR 0056](0056-sigix-web-server.md)） | 外部およびクライアントからの HTTP API 受付・ダッシュボード配信のリバースプロキシ先 |
| sigil-raven-mail（[ADR 0071](0071-raven-mail.md)） | ワークフロー完了通知・アラートメール送信の委任先 |

進み先の決定（2026-11-30）: raven-mail 第5段の完了（PR #11 マージ、2026-11-30 01:37 JST）に伴い、typesafe-ai 正式判定（`jev-1.13.0`、2026-11-30 01:44 JST）で `orchestra_next` 確率 1.0／confidence 1.0 と決定した。部品群の実装順序（2026-11-25 再考）に基づき、raven-mail に続く部品として本起草に着手する。

IaC 部品 `sigil-edict-infra` の順序上の位置は、orchestra の実装が進んだ時点で決める（2026-11-25 の再考で確定済みの前提を維持する）。

## 本 ADR で決めないこと

- 実装そのもの（本 ADR の PR がマージされた後の各段で進める）。
- 利用側・連携先部品（herald-queue、summon-functions、argus-observe、rune-auth、sigil-db、stash-kv、sigix、container、raven-mail 等）の内部仕様。
- IaC 部品（sigil-edict-infra）の順序上の位置（orchestra の実装が進んだ段階で判断する）。
- 外部公開の承認（[ADR 0020](0020-p1-security-addendum.md) の G3 で所有者が判断する）。
- Kubernetes 全面互換の巨大分散宣言 API や分散合意アルゴリズム（Raft/Paxos）、自前 CNI/CSI プラグインの実装（単一ノードおよび Sigil バックエンド連携に焦点を絞る）。

## 決定 1 — 持ち方の選択（オーケストレーションの範囲とコンテナ管理との境界）

**プロセスマネージャー兼ワークフローエンジンに特化し、低レベルコンテナ操作は sigil-container に委任する（案 A）。**
リポジトリの説明にある "Container orchestration (Kubernetes-like)" との関係を次の通り整理する。
- 低レベルのコンテナライフサイクル（Linux 名前空間、cgroups、chroot、pivot_root、ルートファイルシステム隔離）は、既存部品 `sigil-container`（ADR 0053）が直接担当する。
- Baton（sigil-orchestra）は、Kubernetes のような過度に複雑な分散合意層や仮想ネットワーク・抽象ストレージプラグイン群を自前で再実装するのではなく、**「Sigil バックエンド部品群およびアプリケーションコンテナの起動・停止・再起動・健全性監視を指揮する指揮役（プロセスマネージャー）」**および**「DAG／順序付きステップに基づく業務ワークフローの実行エンジン」**として位置づける。
- [ADR 0067](0067-argus-observe.md) で決定された「監視対象部品の起動・停止・再起動は sigil-orchestra または手動運用手順に委ねる」という役割を担い、各部品プロセスの宣言的状態（起動順序、依存関係、ヘルスチェック、異常終了時の再起動ポリシー）を維持する。

**自前での分散合意を持たず、段階的開発の原則を守る。**
初版は単一ノード（または独立した複数インスタンス）での高信頼なオーケストレーションに絞る。巨大な分散クラスタ管理（案 B）は、広大な攻撃面と複雑な合意プロトコルを伴い、人間が仕様をレビューできる明示的型付き契約の原則（ADR 0001・0005・0027）に反するため含めない。

## 決定 2 — ワークフローの定義と実行の契約

**ワークフロー定義の契約。**
ワークフローは JSON（または YAML）による明示的・宣言的な型付きデータ構造として定義する。
1. **DAG / ステップ構造**:
   - `workflow_id`: 一意の識別子（英数字・ハイフン、最大 64 文字）。
   - `steps`: ステップ定義のリスト（1 ワークフローあたり**最大 64 ステップ**）。
   - 各ステップの構成:
     - `step_id`: ステップ識別子（ワークフロー内で一意、最大 64 文字）。
     - `depends_on`: 依存するステップ ID のリスト（DAG 循環参照は静的検証で拒否）。
     - `target`: 実行種別と対象（`summon` [関数名], `queue` [キュー名], `http` [URL], `process` [部品名/操作]）。
     - `input`: 前段ステップの出力やワークフロー定義内の定数からの入力マッピング定義。起動時にワークフロー引数は受け付けない（現行 API は実行時引数を受け付けないため、引数ペイロードの上限は設けない）。
     - `timeout_seconds`: ステップ実行の制限時間（既定 30 秒、最大 3600 秒）。
     - `retry`: 再試行ポリシー（最大試行回数 0〜5 回、初期遅延、バックオフ係数）。
2. **定義のサイズ上限**:
   - ワークフロー定義ファイル全体のサイズは**最大 512 KiB**。定義登録時にスキーマ検証および DAG 整合性（到達可能性・循環検出）を静的に検証する。

**実行の開始・停止・再試行の契約。**
- **開始**:
  - HTTP API: 決定 6 の入口を通る `POST /api/v1/runs` で起動する。JSON の `workflow_id` と呼び出し元が指定する `run_id` を受け取り、Run の作成後に `201 Created` を返す。既存の `run_id` は `409 Conflict` とする。ステップ入力は登録済みの定義から解決する。
  - 定時トリガー: Cron/Timer 設定による自動起動。
  - キューイベント: herald-queue からのトリガーメッセージ受信による起動。
- **停止・キャンセル**:
  - `POST /api/v1/runs/{run_id}/cancel`: 協調的中断を指示する。実行中ステップの完了待ちまたは中断シグナル送出を行い、以降のステップ遷移を停止して状態を `Cancelled` に更新する。
- **再試行**:
  - ステップの一時的失敗に対しては、ステップ定義の再試行ポリシーに従い指数バックオフ付きで再試行する（既定値は最大 3 回とし、ADR 0066 決定 2.4 と整合）。
  - 最大再試行回数を超過した場合はステップ失敗（`Failed`）とし、後続ステップの実行を中止して Run 全体を `Failed` とする。

**ステップ間のデータ受け渡しの契約。**
- 前段ステップの出力結果は、JSON 構造体として Run コンテキストに格納される。
- 各ステップの出力サイズは**最大 256 KiB**とし、Run 全体の一時状態バッファは**最大 1 MiB**に制限する。
- 単一 Baton インスタンスの同時収容上限は **16 Run** とする。永続化から復元したものを含め、`Pending`・`Running`・`Paused` を数える。終端状態への遷移で枠を解放する。受付時の上限判定と Run 登録を同じ排他区間で行う。上限に達した場合は `503 Service Unavailable` と `{"error":"run_capacity_exceeded"}` を返し、新しい Run やステップ状態を書き込まない。
- 後続ステップは、型安全な入力式（例: `$.steps.<step_id>.output.<field>`）により前段出力を参照して自身の入力としてバインドする。巨大なバイナリデータは直接コンテキストに含めず、外部ストレージ（sigil-stash-kv 等）のキー参照（URI）として受け渡す。

## 決定 3 — 実行単位との分担

**Baton（sigil-orchestra）が直接実行するもの。**
- ワークフローの進行制御: DAG 依存関係の解決、ステップの順序付け、条件分岐の評価、タイムアウト管理、Run 状態遷移。
- 部品・プロセスのライフサイクル管理: `sigil-container` を呼び出して各部品（sigix, shield-tls, herald-queue, argus-observe 等）を起動・停止・再起動し、ヘルスチェックを行う。
- 総合監視ポータル（ダッシュボード）の Web UI 提供と、`sigil-argus-observe` クエリ API との中継。

**他部品へ委ねるもの。**
- **短時間のステートレス処理**: `sigil-summon-functions`（ADR 0069）に関数実行を委任する。Baton 自身に関数サンドボックスや動的言語ランタイムを内蔵しない。
- **長時間・非同期タスク**: `sigil-herald-queue`（ADR 0066）にジョブを投入し、ワーカーによる処理完了をイベントとして待機する。Baton 自身が永続タスクキューを抱え込まない。
- **メール送信**: `sigil-raven-mail`（ADR 0071）に委ねる。
- **コンテナ低レベル操作**: `sigil-container`（ADR 0053）に委ねる。

## 決定 4 — 状態の扱い

**永続化の保存先。**
- ワークフロー定義、Run 実行状態（`Pending`, `Running`, `Paused`, `Succeeded`, `Failed`, `Cancelled`）、各ステップの進捗（`Pending`, `Running`, `Succeeded`, `Failed`, `Skipped`）、およびステップ入出力スナップショットはすべて `sigil-db`（ADR 0045）に永続化する。
- 整合性が必要な状態遷移（Run の開始、ステップ完了、次ステップへの遷移）は、sigil-db の ACID トランザクションを用いて原子的かつ直列化可能に記録する。
- 一時的な分散ロック、ヘルスチェック結果のキャッシュ、軽量フラグには `sigil-stash-kv`（ADR 0059）を利用することを許容するが、永続的な真実の源泉（Single Source of Truth）は sigil-db とする。

**再起動時の再開（Crash Recovery）。**
- Baton デーモンが再起動または異常終了から復旧した際、起動時に sigil-db を走査し、`Running` 状態の Run を検出する。
- 各 Run のステップ状態を確認し、すでに成功（`Succeeded`）したステップは再実行せず、中断されたステップから安全に再開（Resume）する。
- ステップの実行は少なくとも 1 回（at-least-once）となるため、各ステップ呼び出しには一意の `step_run_id` を付与し、呼び出し先（summon-functions や herald-queue ワーカー）の冪等制御に利用する。

**保持期間とパージ。**
- 完了した Run の実行履歴および入出力データは、有限期間（初版は **30 日間**）保持する。
- 保持期間を超過した履歴は、バックグラウンドの定期タスクにより自動的にパージされ、データベース容量の無制限な増加を防ぐ。

## 決定 5 — 記録の送り先（観測と総合監視ポータル）

**sigil-argus-observe への適合。**
[ADR 0067](0067-argus-observe.md) 決定 2・3 に従うエミッターを用い、NDJSON 形式の構造化ログおよびメトリクスを Argus の収集口へ送出する。要求処理やワークフロー実行はログ送信をブロックせず、バッファ満杯時の欠落は集計して復旧時に報告する。

**ログ。**
- `component`: `sigil-orchestra`。
- イベント: ワークフロー登録・変更、Run 開始・完了・失敗・キャンセル、ステップ開始・完了・失敗・再試行、部品プロセスの起動・停止・再起動・ヘルスチェック異常。
- **秘密・本文・個人情報の除外**:
  - ステップ入出力に含まれる秘密情報、認証資格情報、生個人情報は一切ログに出力しない。
  - 行サイズは最大 64 KiB に制限し、超過分は切り詰める。

**メトリクス。**
- `orchestra_workflow_runs_total`（カウンタ: ワークフロー名、状態ラベル `succeeded`, `failed`, `cancelled`）
- `orchestra_workflow_duration_seconds`（ヒストグラム: ワークフロー全体の実行時間）
- `orchestra_step_duration_seconds`（ヒストグラム: ステップ単位の所要時間、対象タイプラベル）
- `orchestra_active_runs`（ゲージ: 実行中の Run 数）
- `orchestra_component_health`（ゲージ: 指揮下の各部品の死活状態、部品名ラベル）
- `orchestra_component_restarts_total`（カウンタ: 部品自動再起動回数、部品名・理由ラベル）
- `orchestra_telemetry_dropped_total`（カウンタ: 観測ログの欠落数）
- メトリクスラベルは有限集合（ワークフロー名、部品名、状態コード）に限定し、`run_id` などの高カーディナリティ値は除外する。

**ダッシュボード（総合監視ポータル）の役割と argus-observe との関係。**
- ADR 0067 で決定された通り、総合監視ポータルの役割は Baton（sigil-orchestra）のダッシュボードが担う（独立した監視ポータル部品の新設は行わない）。
- Baton のダッシュボードは、`sigil-argus-observe` のクエリ API（直近ログ検索、メトリクス集計、部品状態一覧）を呼び出してシステム全体の健全性・メトリクス・ログを統合可視化する。
- ポータル画面から監視対象部品の起動・停止・再起動指示や、ワークフローの手動実行・キャンセル操作を発行可能とする。

## 決定 6 — 認証と入口

Run の起動は `POST /api/v1/runs`、キャンセルは `POST /api/v1/runs/{run_id}/cancel` を使用する（第4段の API、起動時の応答は決定 2）。

**HTTP 入口。**
- 外部および運用者からのアクセスは、`sigix`（ADR 0056）のリバースプロキシを経由して受ける。
- RESTful API（`/api/v1/...`）およびダッシュボード Web UI を提供する。

**認証と認可の契約。**
- **sigil-rune-auth 連携**:
  - すべての HTTP 要求は `sigil-rune-auth`（ADR 0060、ADR 0037）によるトークン検証を行う。要求する audience は `sigil-orchestra` とする。
  - API 呼び出し: `Authorization: Bearer <token>` によるトークン検証。
  - ダッシュボード Web UI: rune-auth が発行する運用者認証セッションクッキー（またはトークン）を検証する。
- **ロールによる認可制御**:
  - `Viewer`: ダッシュボードの閲覧、ワークフロー定義および Run 状態の照会のみ可能。
  - `Operator`: ワークフロー定義の登録・更新、Run の起動・キャンセル、部品プロセスの起動・停止・再起動が可能。
  - 未認証アクセスは `401 Unauthorized`、権限不足は `403 Forbidden` で即座に拒否する。

## 決定 7 — 実装段の分割と完了条件

ADR のマージ後、独立リポジトリ [goodnasubi/sigil-orchestra](https://github.com/goodnasubi/sigil-orchestra) において次の 5 段階で進める。各段で使用する Sigil コンパイラおよび依存ライブラリは完全なコミット SHA に固定する。

| 段 | 段階名 | 成果物と完了条件 |
|---|---|---|
| **1** | ワークフロー定義とコア状態機械 | ワークフロー定義パーサー（JSON スキーマ検証、ステップ数上限 64、定義サイズ上限 512 KiB）、DAG 依存関係解決器（トポロジカルソート、循環参照検出）、インメモリステップ状態機械。モックステップを用いた単体テストで正常系、依存失敗、タイムアウト、再試行バックオフが正しく遷移することを確認する。 |
| **2** | 永続化とクラッシュ復旧 | `sigil-db` アダプターの実装。ワークフロー定義、Run 状態、ステップ進捗・入出力スナップショットのトランザクション保存。デーモン再起動時の `Running` 状態検出と未完了ステップからの再開（Resume）処理。プロセス強制終了後の復旧を検証する耐久性試験。 |
| **3** | 外部実行連携と部品プロセスマネージャー | `sigil-summon-functions` 呼び出しクライアント、`sigil-herald-queue` ジョブ投入・イベント受信連携、`sigil-container` を用いた部品プロセスの起動・停止・再起動・死活監視ループ。各部品との境界試験および異常終了時の自動再起動ポリシーの検証。 |
| **4** | HTTP 入口・ダッシュボード（総合監視ポータル）・観測 | sigix 経由の RESTful API、`sigil-rune-auth` によるトークン/セッション検証、`sigil-argus-observe` クエリ API 連携による総合監視ポータル（ダッシュボード UI）、および Argus ログ・メトリクスエミッター。認証否定試験、ダッシュボード表示試験、ログ欠落時の挙動確認。 |
| **5** | 負荷・境界試験と配備条件（G2） | 上限境界値（最大ステップ数 64、定義 512 KiB、ステップ出力 256 KiB、並行 Run 数上限）での動作試験。長時間実行ワークフローの耐久試験、30 日履歴パージの動作確認。ADR 0020 G2 基準に基づくセキュリティ実装記録（`docs/pre-publish-record.md`）の作成。 |

## 影響と適合の限界

### 影響
- Sigil バックエンド全体の各部品（sigix, shield-tls, herald-queue, summon-functions, argus-observe 等）が、Baton により統括的にライフサイクル管理（起動順序、死活監視、自動再起動）される。
- 総合監視ポータル（Baton ダッシュボード）を通じて、システム全体のメトリクスとログが一元的に可視化・操作可能となる。
- アプリケーション開発者は、複数ステップからなる一連の非同期処理や関数実行を、型安全かつ冪等に自動化できる。

### 適合の限界
- **単一ノード協調に限定**: 初版は単一ノード（または独立インスタンス）でのオーケストレーションを前提とし、分散 Raft 合意やマルチノード間での分散ロック・自動フェイルオーバーは含まない。
- **コンテナ仮想ネットワーク非提供**: ノードをまたぐ分散仮想オーバーレイネットワーク（Overlay CNI）は提供せず、ノード内通信または標準的なルーティングに委ねる。
- **任意コード実行の排除**: ワークフロー定義内での直接的なスクリプト・コード実行は行わず、必ず summon-functions などの隔離された実行基盤に委任する。

## 脅威と対策（G1）

| 対象 | 脅威 | 対策 |
|---|---|---|
| 入力・定義 | 巨大なワークフロー定義や循環 DAG による CPU/メモリ枯渇 | 定義サイズ最大 512 KiB、ステップ数最大 64。静的トポロジカルソートによる循環参照検出・拒否（決定 2） |
| 入出力データ | 巨大なステップ出力によるメモリ枯渇 | ステップ出力最大 256 KiB、Run 全体 1 MiB 上限。超過時は即座にエラー停止（決定 2） |
| 認証・認可 | 不正アクセスによる部品プロセスの停止や任意ワークフロー起動 | sigix 経由での rune-auth トークン/セッション検証。Viewer / Operator の厳格な権限分離（決定 6） |
| 状態・復旧 | プロセス異常終了によるワークフロー停止・不整合 | sigil-db の ACID トランザクションによる永続化、再起動時の未完了ステップからの再開制御（決定 4） |
| 秘密情報 | ワークフロー定義内の定数やログへの機密情報の混入・漏洩 | 秘密の値は状態やログに出さず、ファイル参照または summon-functions の秘密機構に委任（決定 4・5） |
| 隔離境界 | ワークフローステップからのホスト侵害 | 処理本体は summon-functions や container の隔離環境に委任し、Baton 自体はサンドボックスを持たない（決定 1・3） |

## 人間の判断が要る点

- 正式判定は実施済み（下記。7 問すべてで起草者の採用案が選定された）。判断がつかず所有者への提示が必要な問いはない。
- 本 ADR は `src/limits.rs`・CODEOWNERS・CI の変更を含まず、権限も与えない。

## 正式判定（typesafe-ai）の記録

AGENTS.md の「判断の手順」（理念 → typesafe-ai 正式判定）に従い、起草にあたって判定項目を整理した。

### 固定した評価軸（state）

```text
ADR 0001・0005・0027 の理念に基づき、人間が仕様をレビューできる明示的な型付き契約、メモリ安全性、既存の検証済み部品（herald-queue、summon-functions、argus-observe、rune-auth、sigil-db、stash-kv、sigix、container）の再利用、小さく単独で検証できる実装段階を最優先とする。ADR 0020 の最小権限と資源上限、ADR 0044 決定 4 の仕様と実装のリポジトリ分離を守る。所有者の明示方針: AI がコードを書き人間は仕様だけをレビューする。仕様判断は理念→typesafe-ai 正式判定→判断がつかない場合だけ人間へ提示する。セキュリティ方針は「Sigil では守れない層を、無くしたい」（ADR 0027）。
```

### 判定結果一覧

| 決定 | 問い・テーマ | 採用案（確率） | 比較案（確率） | confidence |
|---|---|---|---|---|
| **決定 1** | 持ち方の選択（オーケストレーションの範囲） | `workflow_and_process_director`（1.00） | `full_k8s_clone`（0.00）<br>`workflow_only`（0.00） | 1.00 |
| **決定 2** | ワークフローの定義と実行の契約 | `typed_dag_and_steps_strict_limits`（1.00） | `freeform_script`（0.00）<br>`loose_limits_dag`（0.00） | 1.00 |
| **決定 3** | 実行単位との分担 | `strict_delegation`（1.00） | `own_function_runner`（0.00）<br>`own_job_queue`（0.00） | 1.00 |
| **決定 4** | 状態の扱い（永続化と再開） | `db_persistence_resume`（1.00） | `memory_only`（0.00）<br>`file_based`（0.00） | 1.00 |
| **決定 5** | 記録の送り先（観測と総合ポータル） | `argus_observe_and_dashboard_portal`（1.00） | `separate_portal_service`（0.00）<br>`own_log_storage`（0.00） | 1.00 |
| **決定 6** | 認証と入口 | `rune_auth_role_based`（1.00） | `no_auth_internal`（0.00）<br>`own_user_db`（0.00） | 1.00 |
| **決定 7** | 実装段の分割 | `five_stages`（1.00） | `single_stage`（0.00）<br>`three_stages`（0.00） | 1.00 |

### 各決定の要点

1. **決定 1（持ち方の選択）**: 低レベルコンテナ操作は `sigil-container` に委任し、Baton は部品プロセスマネージャーおよびワークフロー実行エンジンに特化する（`workflow_and_process_director`）。Kubernetes のような過度に巨大な分散基盤は目指さない。
2. **決定 2（ワークフローの定義と実行の契約）**: DAG/ステップ構造の型付き宣言とし、ステップ数 64、定義 512 KiB、出力 256 KiB 等の厳格な上限を設ける。再試行は指数バックオフ（既定 3 回、ADR 0066 整合）を用いる（`typed_dag_and_steps_strict_limits`）。
3. **決定 3（実行単位との分担）**: 状態機械制御と部品管理に徹し、関数実行は `sigil-summon-functions`、長時間タスクは `sigil-herald-queue`、メール送信は `sigil-raven-mail` に委託する（`strict_delegation`）。
4. **決定 4（状態の扱い）**: ワークフロー状態・ステップ進捗は `sigil-db` の ACID トランザクションで永続化し、クラッシュ時は未完了ステップから冪等に再開する（`db_persistence_resume`）。履歴は 30 日でパージする。
5. **決定 5（記録の送り先）**: `sigil-argus-observe` 適合の構造化ログ・メトリクスを送出し、総合監視ポータルは Baton のダッシュボードが担い Argus のクエリ API と連携する（`argus_observe_and_dashboard_portal`）。
6. **決定 6（認証と入口）**: sigix 経由の HTTP 入口を `sigil-rune-auth` で保護し、Viewer / Operator のロール分離を実施する（`rune_auth_role_based`）。
7. **決定 7（実装段の分割）**: 独立リポジトリにおいて、単独で検証可能な 5 段階で進める（`five_stages`）。

### 判定入出力ファイルの保存場所

判定の入出力 JSON は以下のパスに保存されている（リポジトリ外のファイルとして管理され、リポジトリには含めない）。
- 入力ファイル: `~/workspace/goals/sigil-development/hidden_files/typesafe-orchestra-adr0072-decision<N>-20261130-input.json`（N=1〜7）
- 出力ファイル: `~/workspace/goals/sigil-development/hidden_files/typesafe-orchestra-adr0072-decision<N>-20261130-output.json`（N=1〜7）


### 第5段の補足判定（2026-11-30 JST）

[orchestra #11](https://github.com/goodnasubi/sigil-orchestra/issues/11) の作業開始時点で同時収容上限は未実装。`jev-1.13.0` の正式判定で、16 Run（確率 0.89、confidence 0.83）、HTTP 503（確率 0.67、confidence 0.34）、第4段の起動契約を維持（確率 0.99、confidence 0.98）を選択した。16 Run では一時状態バッファの上限の合計を 16 MiB に抑える。HTTP 503 は利用者ごとの頻度制限ではなく、インスタンス全体の一時的な枠不足を表す。判定の入力と応答は補足 PR に記録する。
