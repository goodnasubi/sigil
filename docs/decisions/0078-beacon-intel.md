# 0078: 脅威インテリジェンス共有網部品（sigil-beacon-intel）

- **状態**: 提案（実装の着手・完了、外部公開の承認を意味しない。typesafe-ai 正式判定は起草環境に `TYPESAFE_API_KEY` が無いため未実施。判定にかける問いと材料を末尾に記録し、判定は見張り側へ委ねる）
- **日付**: 2026-12-05（JST）
- **対象**: [Issue #843](https://github.com/goodnasubi/sigil/issues/843)、レーン E
- **仕様基準**: sigil の `main`、`9430b9c`
- **関連**: [ADR 0020](0020-p1-security-addendum.md)（セキュリティ追補・G1〜G3）、[ADR 0027](0027-ai-era-security-design-principles.md)（安全設計原則）、[ADR 0044](0044-p4-scope.md)（仕様と実装の分離）、[ADR 0056](0056-sigix-web-server.md)（Web サーバー）、[ADR 0063](0063-shield-tls.md)（TLS 終端）、[ADR 0066](0066-herald-queue.md)（メッセージキュー）、[ADR 0067](0067-argus-observe.md)（監視・ログ収集）、[ADR 0068](0068-aegis-waf.md)（Web アプリケーション・ファイアウォール）、[ADR 0072](0072-orchestra.md)（オーケストレーション）、[ADR 0074](0074-hourglass-time.md)（時刻同期）、[ADR 0076](0076-forge-attest.md)（署名・検証部品）、[ADR 0077](0077-seer-preempt.md)（先回り監査部品）

## 背景と範囲

攻撃は一つの部品だけを狙うとは限らない。ある部品（`sigix`、`sigil-shield-tls`、`sigil-aegis-waf`、`sigil-seer-preempt` 等）で観測した攻撃元や不審な兆候・攻撃パターンを、脅威として使える指標へ整えて全部品へ共有できれば、他の部品も被害を受ける前に先回りして対処できる。能動的サイバー防御で重視される情報共有を自分たちの部品間で行う部品として、`sigil-beacon-intel`（beacon＝烽火、intel＝脅威インテリジェンス）を定める。

仕様は本リポジトリの ADR で管理し、実装は独立リポジトリ [goodnasubi/sigil-beacon-intel](https://github.com/goodnasubi/sigil-beacon-intel) に置く（[ADR 0044](0044-p4-scope.md) 決定 4）。概念と設計方針は同リポジトリの `docs/concept.md`（2026-11-22 決定）にあり、本 ADR はそれを仕様へ落とす。部品群の実装順序（2026-11-25 再考）で seer-preempt の次が beacon-intel であり、seer-preempt が 2026-12-05 に全 5 段を完了したため起草する。

### 本 ADR で決めないこと

- 実装そのもの（本 ADR の PR がマージされた後の段で進める）。
- 利用者側・連携先部品（`sigil-herald-queue`、`sigil-argus-observe`、`sigil-orchestra`、`sigil-aegis-waf`、`sigil-shield-tls`、`sigil-seer-preempt`、`sigix` 等）の内部仕様。関係と受け渡しの境界契約のみを扱う。
- 製品名（未決定。本 ADR では決めない）。
- 本リポジトリのコンパイラ・標準ライブラリ・`trust base` の変更。
- 外部組織との脅威情報交換プロトコル（STIX/TAXII 等）の初版実装（初版は自前部品間の共有網に絞り、外部交換は後段の拡張点とする）。
- 外部公開の承認（[ADR 0020](0020-p1-security-addendum.md) 決定 3 の G3 で所有者が判断する）。

## 決定 1 — 指標の形式（出所・確からしさ・有効期限・誤検知対策）

誤検知の指標を全部品へ広めると、自分たちのサービスを止める自己 DoS になりかねない。そのため、指標は厳格なスキーマで表現し、**出所・確からしさ・有限の有効期限**を必須とする。

### 1.1 指標スキーマ（`v1`）

| 項目 | 型・制約 | 意味 |
|---|---|---|
| `schema_version` | 文字列 `"v1"` | スキーマ版。未知の版は拒否する |
| `indicator_id` | 文字列（最大 64 文字、英小文字・数字・`-`・`_`） | 指標の一意識別子。冪等な適用と失効の鍵 |
| `kind` | 列挙（`ip` / `cidr` / `host` / `url_pattern` / `tls_fingerprint`） | 指標の種別。未知の種別は拒否する |
| `value` | 文字列（最大 512 バイト、正規化済み） | 指標の値（例: 正規化済み IP、CIDR、ホスト名、パターン） |
| `source_component` | 文字列（許可表に登録済みの部品名） | 観測した出所部品（例: `sigil-aegis-waf`、`sigil-seer-preempt`） |
| `observed_at` | UTC RFC 3339 | 出所部品が観測した時刻 |
| `confidence` | 列挙（`low` / `medium` / `high`） | 指標の確からしさ |
| `action_hint` | 列挙（`observe` / `rate_limit` / `block`） | 受け手への推奨行動（最終的な適用は受け手側のポリシーに従う） |
| `created_at` | UTC RFC 3339 | beacon が指標を受理・生成した時刻 |
| `expires_at` | UTC RFC 3339（**必須・有限上限あり**） | 有効期限。無期限・空・`created_at` 以前は拒否する |
| `evidence_ref` | 文字列（最大 256 バイト） | 根拠となる観測ログ ID または再現記録の参照 |
| `status` | 列挙（`candidate` / `verified` / `distributed` / `rejected` / `revoked` / `expired`） | 指標のライフサイクル状態 |

- **入力サイズ上限（初版の値）**: 1 指標あたり **16 KiB** 以下、保護表（`safelist.json`）および出所許可表は各 **64 KiB** 以下、1 回のバッチ投入は **256 件**以下とする。未知の余剰キー・必須欠落・上限超過は拒否する。
- **CIDR の過大範囲の拒否**: 誤遮断による広域停止を防ぐため、`cidr` 指標は IPv4 で `/24` 未満（例: `/8`、`/16`）、IPv6 で `/48` 未満の広範な指定を初版では拒否する。

### 1.2 確からしさ・有効期限・失効・保護表の規則

- **確からしさと推奨行動の対応**:
  - `low`: `observe`（監視強化）のみ許可。`rate_limit` / `block` は不可。
  - `medium`: `observe` または `rate_limit` まで許可。`block` は不可。
  - `high`: `observe` / `rate_limit` / `block` を許可。ただし `block` は決定 3 の検証役を通過した指標に限る。
- **有効期限（TTL）の上限**:
  - 動的な攻撃元（`ip`・`cidr`）: 既定 **1 時間**、上限 **24 時間**。
  - 攻撃パターン・特徴（`host`・`url_pattern`・`tls_fingerprint`）: 既定 **24 時間**、上限 **7 日**。
  - 時刻判定は [ADR 0074](0074-hourglass-time.md) 決定 5 の UTC 誤差区間 `[下端, 上端]` を用い、期限切れの指標は配布せず、受け手側も適用を自動解除する。
- **即時失効（撤回）**: 誤検知が判明した指標に対し、`revocation` メッセージ（`indicator_id`、`revoked_at`、`reason`）を発行し、同じ配布経路で全部品へ即時配信する。受け手は失効を受け取ったら有効期限前であっても即座に適用を解除する。
- **保護表（`safelist.json`）**: 自前インフラのアドレス・ヘルスチェック元・管理用ホスト等を保護表に登録する。保護表に該当する指標（`cidr` が保護対象を包含する場合を含む）は、確からしさにかかわらず機械的に拒否し、配布しない。

## 決定 2 — 配布の経路（sigil-herald-queue 経由）

指標と失効通知の配布は [ADR 0066](0066-herald-queue.md) の `sigil-herald-queue` を経由する。

```
[各部品 / seer-preempt] --(候補提出)--> [beacon-intel: 検証役]
                                                |
                                  (検証通過 / 失効通知を宛先別に複製投入)
                                                v
                                     [sigil-herald-queue]
                         (beacon.indicators.v1.<component> 専用キュー)
                                     /        |         \
                                    v         v          v
                              [aegis-waf] [shield-tls] [sigix 等]
```

- **配布メッセージとファンアウト（受け手別キューへの複製）**: `sigil-herald-queue`（[ADR 0066](0066-herald-queue.md) 決定 2.2）では、取得したジョブは他ワーカーから不可視となり ACK 後に完全削除されるため、複数部品で単一キューを共用すると全部品への配布および決定 1.2 の全部品への即時失効通知が成立しない。そのため、beacon が登録済みの購読部品一覧（例: `sigil-aegis-waf`、`sigil-shield-tls`、`sigix`）を管理し、検証通過済みの指標（`indicator`）および失効通知（`revocation`）の JSON エンベロープを**受け手部品ごとの専用キュー**（命名例: `beacon.indicators.v1.<component>`）へそれぞれ複製して投入する。各受け手部品は自身の専用キューのみを購読・ACK する。
- **宛先別の配送・再送管理と冪等性**: beacon は `(indicator_id, メッセージ種別, 宛先部品)` 単位で投入状態（未投入・投入済み・再送待ち）を独立管理し、一部宛先への投入失敗が他宛先への配布や失効通知を妨げない境界契約とする。各専用キュー内は `sigil-herald-queue` の at-least-once 配送と DLQ（[ADR 0066](0066-herald-queue.md) 決定 2.4）を前提とし、受け手部品は `indicator_id` と `status`（`revoked` が `distributed` に優先する）で冪等にローカルキャッシュを更新する。
- **受け手側の適用**: 受け取った部品は、`action_hint` と自身の設定ポリシー（`observe` / `enforce` 等）に従って先回りの遮断・レート制限・監視強化を行う。beacon が他部品の実行経路を直接書き換えることはしない。
- **障害時の振る舞い**: `sigil-herald-queue` が一時的に不通、または一部宛先キューへの投入に失敗した場合、beacon は未達の宛先ごとに配布待ち（`revocation` を優先）を保持して再送し、受け手部品は手元の期限内キャッシュのみで継続する（期限切れは自動失効するため、古い誤遮断が残り続けない）。

## 決定 3 — 配布前の検証役

`sigil-seer-preempt`（[ADR 0077](0077-seer-preempt.md)）の「見つけた問題は再現を確認してから扱う」という作法を取り入れ、提出された指標候補をそのまま配布せず、配布前に**検証役（verifier）**を通す。

### 3.1 検証の対象と 2 段階の関門

1. **関門 A — 形式・境界・保護表の検査（全指標に必須）**:
   - スキーマ適合、値域、有効期限の上限内、出所部品の許可表適合、保護表（`safelist.json`）非該当を機械的に検査する。
   - 不適合な候補は即座に `rejected` とし、配布しない。
2. **関門 B — 裏付け・再現の検証（`block` 候補および `high` 確からしさに必須）**:
   - **パターン系（`url_pattern`・`tls_fingerprint` 等）**: 隔離された検証ケース（正常通信のサンプル集と攻撃再現サンプル）に対し、攻撃を検知でき、かつ正常通信を誤遮断しないことを再現確認する。
   - **動的事象系（`ip`・`cidr`・`host`）**: 単一観測の誤爆を防ぐため、(a) 複数の独立した出所部品からの一致、または (b) 明確な観測根拠（`evidence_ref` と規定件数以上の再現ログ）を確認する。

### 3.2 再現・裏付けができない指標の扱い

- **遮断候補（`block`）としての配布は認めない**。
- 再現や裏付けが確認できない候補は、次のいずれかとする:
  1. 形式は正当だが裏付け不足の場合: `confidence: low`・`action_hint: observe`（監視強化のみ）へ格下げして扱うか、保留のまま期限切れ（`expired`）で落とす。
  2. 正常通信の誤遮断が確認された場合・根拠が不正な場合: 即座に `rejected` とし、監査記録へ理由を残す。
- 検証の判定結果（通過・格下げ・却下）はすべて追記専用の監査記録へ残し、人間が後から確認し覆せる形にする。

## 決定 4 — sigil-argus-observe との分担

`docs/concept.md` の方針を仕様として固定する。

| 部品 | 責務 | 持たない責務 |
|---|---|---|
| `sigil-argus-observe` | 各部品のログとメトリクスの**観測した事実**を集約・保持する | 脅威指標の検証、確からしさの判定、遮断向け配布 |
| `sigil-beacon-intel` | 脅威として使える形に整えた**指標**を集約・検証・配布・失効する | 汎用ログ基盤、汎用メトリクス収集、死活監視 |

- **argus → beacon（取り込み）**: argus が収集したログのうち脅威候補となる検知イベント（または各部品が argus へログを出しつつ提出する候補）を、決定 1 の `candidate` 形式で beacon へ渡す。
- **beacon → argus（観測出力）**: beacon 自身の動作ログ（取り込み・検証通過・格下げ・却下・配布・失効）は、[ADR 0067](0067-argus-observe.md) 決定 2・3 の契約（UTF-8 NDJSON、1 行 64 KiB 以下、`component: "sigil-beacon-intel"`）で argus-observe へ出力する。メトリクスは `beacon_indicators_ingested_total`、`beacon_indicators_verified_total`、`beacon_indicators_rejected_total`、`beacon_indicators_revoked_total`、`beacon_active_indicators` とし、生の IP や URL などの高カーディナリティ値はラベルに載せない。

## 決定 5 — 他部品との連携

| 部品 | 関係と受け渡し |
|---|---|
| `sigil-seer-preempt` | 先回り監査で再現確認済みの攻撃パターン・弱点由来の検知候補を beacon へ渡す（`source_component: "sigil-seer-preempt"`、`evidence_ref` に再現記録を紐づけ） |
| `sigil-aegis-waf` | 提出側: 検知した攻撃元・攻撃パターンを候補として提出。受け手側: herald-queue 経由の指標をもとに先回り遮断・レート制限・監視強化を行う |
| `sigil-shield-tls` | 提出側: 不審な TLS ハンドシェイク・接続元を候補として提出。受け手側: 接続元の先回り遮断・監視強化を行う |
| `sigix` | 提出側・受け手側として、不審なリクエスト元の共有と先回り対処に利用する |
| `sigil-orchestra` | 配布状況（有効指標数・検証待ち・却下・失効・最終配布時刻）を構造化 JSON で提供し、総合監視ポータルへ表示する。緊急時の手動失効の入口を連携する |
| `sigil-forge-attest` | 本部品自身のビルド成果物・依存の出所検証を委ねる |
| `sigil-hourglass-time` | 指標の有効期限判定に UTC 誤差区間契約を利用する |

連携先部品が不在でも、本部品の核（指標の検証・保護表照合・状態遷移・失効管理）は単独で動作し、模擬の入力と模擬キューで完結して試験できる設計とする。

## 決定 6 — 実装の形

### 6.1 実装言語と構成

- **純粋な核ライブラリ（Sigil、`effects none`）**:
  - 指標スキーマ（`v1`）の解釈・正規化・サイズ上限検査
  - 保護表（`safelist.json`）と出所許可表の照合（CIDR 包含判定を含む）
  - 確からしさ・有効期限・検証役の判定状態遷移
  - 冪等なマージ・重複排除・失効管理
  - 追記専用の監査記録の生成と検証
- **入口と周辺層（Sigil + 既存の標準ライブラリ）**:
  - `std.os.fs`・`std.json`・`std.net` 等の既存機能を使い、ファイル入出力・CLI・`sigil-herald-queue` への投入を行う薄い層を組む。
  - 本リポジトリのコンパイラ・標準ライブラリ・`trust base` は増やさない。

### 6.2 受け取り・配布の入口

初版は CLI 入口を中心に整備し、後段で常駐サービス（ループバック限定）へ拡張できる構成とする。

- `beacon ingest`: 指標候補を受け取り、関門 A（形式・保護表）を通して登録する。
- `beacon verify`: 登録済み候補に対して関門 B（裏付け・再現検証）を実行し、通過・格下げ・却下を確定する。
- `beacon publish`: 検証通過済みの指標および失効通知を `sigil-herald-queue` へ投入する。
- `beacon revoke`: 誤検知等が判明した指標を即時失効させ、失効通知を生成する。
- `beacon status`: `sigil-orchestra` 向けの配布状況 JSON を出力する。

## 決定 7 — 実装段の分割と完了条件

副作用のない核から始め、検証役、配布経路、他部品連携、公開前検証の 5 段に分ける。前の段の完了条件を満たしてから次へ進める。

| 段 | 依存 | 内容と完了条件 |
|---|---|---|
| 1. 指標と保護表の核 | 本 ADR | 指標スキーマ（`v1`）の解釈・正規化、確からしさ・有効期限上限の検査、保護表（`safelist.json`）・出所許可表の照合（CIDR 包含を含む）、失効と冪等マージ。否定例（期限なし、上限超、過大 CIDR、保護対象該当、未知キー、サイズ超過）を評価器とネイティブの両方で通す |
| 2. 配布前の検証役と監査記録 | 段 1 | 関門 A・B の判定、状態遷移（`candidate → verified → distributed / rejected / revoked / expired`）、裏付けのない `block` 候補の拒否または `observe` 格下げ、追記専用の監査記録。否定例を評価器とネイティブの両方で通す |
| 3. 配布経路（herald-queue 連携）と CLI 通し | 段 2 | `beacon ingest / verify / publish / revoke` の CLI 実装、herald-queue 契約に沿ったエンベロープ生成・投入・冪等再送、誤検知時の即時失効。模擬キューと模擬受け手で、投入→配布→失効解除の通し試験を通す |
| 4. 他部品との連携 | 段 3 | argus-observe 契約（ADR 0067）のログ・メトリクス出力、seer-preempt からの候補取り込み形式、aegis-waf / shield-tls 向け配布プロファイル、orchestra 向け `beacon status` JSON 出力。秘密非出力と高カーディナリティ値のラベル排除を試験する |
| 5. 公開前の検証（G2） | 段 4 | 巨大・壊れた入力（指標・保護表・失効通知）の上限試験、保護表の抜け道点検（IPv4/IPv6 表記揺れ・CIDR 境界等）、誤検知失効の到達確認を行い、G2 記録を本 ADR の補足へ追加する。G3 で所有者へ提示する項目（保護表の運用、検証役の基準、TTL 上限、外部公開の扱い）を整理する。外部公開は [ADR 0020](0020-p1-security-addendum.md) の G3 で所有者が判断する |

## 根拠

- **有限の有効期限と即時失効**: 誤検知によるサービス停止（自己 DoS）を構造的に防ぐため、無期限の指標を禁止し、期限による自動解除と手動の即時失効の二重の安全弁を置く。
- **配布前の検証役**: 単独部品の誤検知が全部品へ増幅されるリスクを抑えるため、seer-preempt と同じく「裏付け・再現のないものは遮断に使わない」を原則とする。
- **herald-queue 経由の非同期配布**: 提出側と受け手側を疎結合にし、一方が一時停止しても他方の可用性を損なわない。
- **argus-observe との明確な分担**: 観測（事実の収集）と共有（脅威指標の検証・配布）を分けることで、責任境界とデータ量・保持期間の設計を単純に保つ。
- **純粋な核と 5 段分割**: forge-attest（ADR 0076）・seer-preempt（ADR 0077）と同じく、副作用のない核を Sigil で固めてから周辺と連携を積むことで、各段を単独で検証できる。

## 脅威と対策（G1）

[ADR 0020](0020-p1-security-addendum.md) の G1 に従い、入力・認証・秘密・サプライチェーン・資源の 5 観点で整理する。

| 観点 | 対象 | 脅威 | 対策（決定） |
|---|---|---|---|
| 入力 | 指標候補・保護表・失効通知のパーサ | 巨大・壊れた入力、過大 CIDR や表記揺れによる保護表回避（自己 DoS） | 厳格なスキーマ検証、サイズ・CIDR 上限、正規化後の保護表照合（決定 1）。段 5 で上限・抜け道試験 |
| 認証 | 指標の提出・失効・配布 | 許可外からの偽指標投入（ポイズニング）、無権限な失効 | 出所許可表による検証、関門 B の裏付け要件、監査記録への実行主体記録（決定 1・3） |
| 秘密 | 観測根拠・ログ・資格情報 | 攻撃ペイロードやログに含まれる利用者トークン・資格情報の漏えい | `evidence_ref` は参照 ID のみとし生ペイロードを指標に含めない、ログへの秘密非出力（決定 1・4） |
| サプライチェーン | 本部品の依存・成果物 | 本部品自身の改ざん | 依存と成果物は `sigil-forge-attest` の検証を通す（決定 5）。信頼基盤を増やさない（決定 6） |
| 資源 | 取り込み・検証・配布キュー | 指標の大量投入（フラッディング）によるキュー・メモリ枯渇 | バッチ件数・1 指標サイズの上限、有効期限による自動失効、高カーディナリティ値のメトリクス排除（決定 1・4） |

## 正式判定の記録

- **状態**: 実施済み（2026-12-05、typesafe-ai jev-1.13.0）。6 問すべて起草者の採用案と一致した。
- **扱い**: 本 ADR の決定 1〜7 は理念（ADR 0027「守れない層を無くす」および `docs/concept.md` の設計方針）に照らして起草した案であり、マージ前に見張り側環境にて下の 6 問について typesafe-ai（`jev-1.13.0`）で正式判定を実施した。

### 判定結果（2026-12-05、typesafe-ai `jev-1.13.0`）

| 問い | 判定結果 | 確率 | confidence | 起草者の採用案との一致 |
|---|---|---:|---:|---|
| `indicator_safety` | `ttl_safelist_revoke` | 1.00 | 1.00 | 採用案と一致 |
| `delivery_path` | `herald_queue` | 1.00 | 1.00 | 採用案と一致 |
| `verifier_gate` | `two_gate_downgrade` | 1.00 | 1.00 | 採用案と一致 |
| `argus_split` | `strict_split` | 1.00 | 1.00 | 採用案と一致 |
| `impl_shape` | `pure_sigil_core_cli` | 1.00 | 1.00 | 採用案と一致 |
| `stages` | `five_stages` | 0.94 | 0.88 | 採用案と一致 |

### 判定にかける問いと材料

| 問い | 採用案（起草者） | 比較案 | 判断の材料・理由 |
|---|---|---|---|
| `indicator_safety` 指標の誤検知対策 | `ttl_safelist_revoke`: 有限 TTL 必須＋保護表（`safelist.json`）＋即時失効＋確からしさ別の推奨行動制限 | `ttl_only`: 有限 TTL のみで保護表や段階制限は持たない / `manual_only`: 全指標を人間が手動承認してから配布 | 保護表と段階制限がないと単一誤検知で自前サービスが止まる。全件手動承認は先回り共有の速さを失う |
| `delivery_path` 配布の経路 | `herald_queue`: `sigil-herald-queue` 経由の非同期配布（冪等キャッシュ＋即時失効） | `direct_push`: beacon が各部品へ直接 HTTP 送信 / `pull_file`: 共有ファイルのみを各部品が定期読み込み | `docs/concept.md` の想定どおり herald-queue を使うことで疎結合と再送・障害耐性を両立できる |
| `verifier_gate` 配布前の検証役 | `two_gate_downgrade`: 関門 A（形式・保護表）＋関門 B（`block` は再現・複数裏付け必須、未確認は `observe` 格下げまたは保留） | `block_without_verify`: 形式が合えば即 `block` 配布 / `reject_all_unverified`: 裏付け不足は `observe` も含め全件却下 | 遮断の誤爆を防ぎつつ、監視強化（`observe`）の兆候共有を活かせる |
| `argus_split` argus-observe との分担 | `strict_split`: argus は観測事実、beacon は指標の検証・配布に分離し、NDJSON 契約で連携 | `merge_into_argus`: argus 内に指標配布機能を取り込む | `docs/concept.md` の分担を固定し、汎用ログ基盤とセキュリティ遮断経路の責務混在を防ぐ |
| `impl_shape` 実装の形 | `pure_sigil_core_cli`: 判定・保護表・状態遷移の核を純粋 Sigil（`effects none`）で書き、CLI 入口から段階的に常駐化 | `daemon_first`: 初版から常駐 HTTP サーバー中心で組む / `script_only`: スクリプトのみで組む | 核を純粋にすれば評価器・ネイティブ両方で厳密に検証でき、forge-attest・seer-preempt と一貫する |
| `stages` 実装段の分割 | `five_stages`: 核→検証役→herald-queue 配布・CLI→他部品連携→公開前検証（G2） | `three_stages`: 核＋検証役、配布＋連携、公開前検証 | 各段を単独で試験でき、直近の ADR 0076・0077 と同じ粒度を保てる |

## 補足: 公開前の検証記録（G2・段 5）

- **実施日時**: 2026-12-05 13:57（JST）
- **対象**: [goodnasubi/sigil-beacon-intel](https://github.com/goodnasubi/sigil-beacon-intel) Issue #9（ブランチ `agy/E/9-stage5-verification`、コミット `f5c94d9`）
- **検証方法**: 隔離環境にて `scripts/check.sh`（評価器・ネイティブ出力の両方）および `scripts/build-beacon.sh` + `python3 tests/distribution.py` を実行し、全試験（`coretest`・`verifiertest`・`stage5test`・CLI 通し 6 試験）がすべて通ることを確認した。

### 点検項目と結果

| 項目 | 対象 | 点検結果と対策 |
|---|---|---|
| 巨大・壊れた入力の上限試験 | `beacon.core` / `beacon.cli` | 指標 16 KiB 超・バッチ 257 件超・保護表 64 KiB 超・出所許可表 64 KiB 超・失効通知 16 KiB 超・壊れた JSON・不正タイムスタンプの拒否を確認。さらに保護表 1024 件・出所許可表 256 件・失効理由 512 バイトの明示上限を追加し、`stage5test.sigil` と `tests/distribution.py` で拒否を確認 |
| 保護表の抜け道点検 | `beacon.network` / `beacon.core` | IPv4 表記揺れ（先頭ゼロ・短縮形・空白・範囲外・不正プレフィックス）、IPv4-mapped IPv6（大文字・展開形・16 進表記）、CIDR ホスト部非ゼロと境界前後アドレス（`/24`, `/32`, `/48`, `/128`）、広範な CIDR（`/0`, `::/48`, `/119`）、IPv6 表記揺れ（省略形・大文字・先頭ゼロ・ゾーン ID・5 桁グループ・二重 `::`）、ドメイン表記揺れ（大文字・末尾ドット・IPv4 文字列の `host`・空白・二重ドット）を点検し、抜け道が無いことを `stage5test.sigil` で確認 |
| 誤検知失効の到達確認 | `beacon.cli` / `tests/distribution.py` | 誤検知の失効通知が購読中の全部品（`sigil-aegis-waf`・`sigil-shield-tls`・`sigil-atlas-dns`・`sigix`）へ到達して適用が解除され、再送された古い指標でも復活しないこと、および Orchestra 向け `status` と Argus 向け `metrics` の整合性を確認 |
| 保持量有界化・集計コスト対策（申し送り 3 件） | `beacon.core` / `beacon.journal` / `beacon.cli` | `Store` へ保持件数上限（既定 4096）と回収経路（`prune_expired` / `prune_expired_candidates`）、`Journal` へ件数上限（既定 10000）と配送記録専用インデックスを導入。`Verifier.summarize` をインクリメンタル集計＋単一走査化し、`status` の最終配布時刻追跡をリプレイ単一パスへ統合 |

### G3（外部公開の判断）へ所有者へ提示する項目

詳細は `sigil-beacon-intel` の `docs/stage5-g3-checklist.md` に整理した。外部公開の承認自体は本記録に含まず、ADR 0020 決定 3 の G3 で所有者が判断する。

1. **保護表（`safelist.json`）の運用**: 自前インフラのアドレス・ヘルスチェック元・管理用ホスト等を PR 経由で登録し、最大 64 KiB・1024 件の上限で運用する。
2. **検証役（verifier）の基準**: 関門 B（`high` / `block` 候補）の通過基準（パターン系は攻撃再現＋正常通信誤検知ゼロ、動的系は複数部品一致または同一根拠の異なる再現ログ 2 件以上）および裏付け不足時の `low` / `observe` 格下げ方針。
3. **有効期限（TTL）上限**: 動的な攻撃元（`ip`・`cidr`）は既定 1 時間・上限 24 時間、攻撃パターン系（`host`・`url_pattern`・`tls_fingerprint`）は既定 24 時間・上限 7 日。
4. **外部公開の扱い**: 初版は自前部品間の共有網に限定し、外部組織との情報交換（STIX/TAXII 等）は含まない。外部公開の可否は G3 で所有者が判断する。

