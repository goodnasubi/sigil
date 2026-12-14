# 0076: 署名・検証部品（sigil-forge-attest）

- **状態**: 承認（実装の着手・完了、外部公開の承認を意味しない。typesafe-ai 正式判定は 2026-12-02 に実施済み、全 6 問とも採用案と一致。結果を末尾に記録）
- **日付**: 2026-12-02（JST）
- **対象**: [Issue #820](https://github.com/goodnasubi/sigil/issues/820)、レーン E
- **仕様基準**: sigil の `main`、`7427ef2`
- **関連**: [ADR 0020](0020-p1-security-addendum.md)（セキュリティ追補・G1〜G3）、[ADR 0024](0024-crypto-primitives.md)（暗号の基本部品）、[ADR 0027](0027-ai-era-security-design-principles.md)（安全設計原則・サプライチェーン層）、[ADR 0044](0044-p4-scope.md)（仕様と実装の分離）、[ADR 0049](0049-common-fs-boundary.md)（共通 fs 境界）、[ADR 0060](0060-rune-auth.md)（認証・セッション管理）、[ADR 0063](0063-shield-tls.md)（TLS 終端）、[ADR 0064](0064-ecdsa-p256.md)（ECDSA P-256 署名）、[ADR 0067](0067-argus-observe.md)（監視・ログ収集）、[ADR 0072](0072-orchestra.md)（オーケストレーション）、[ADR 0074](0074-hourglass-time.md)（時刻同期）
- **置き換え・補足された記録**: [ADR 0100](0100-forge-attest-bundle-kind.md)（決定 2.1 の `artifact_kind` に連携束 `karakuri-bundle` を足す補足）

## 背景と範囲

Sigil は「守れない層を無くす」方針（[ADR 0027](0027-ai-era-security-design-principles.md) 追記）のもと、サプライチェーンの層（依存物やビルド成果物の出所・完全性・配布経路）を検査の内側へ入れる必要がある。作った物に鍛冶場の刻印を押すようにビルド成果物へ署名・検証を施し、依存関係の出所と完全性を確かめる部品を定める。仕様は本リポジトリで管理し、実装は [goodnasubi/sigil-forge-attest](https://github.com/goodnasubi/sigil-forge-attest) に置く（[ADR 0044](0044-p4-scope.md) 決定 4、[部品の構想](https://github.com/goodnasubi/sigil-forge-attest/blob/main/docs/concept.md)）。

hourglass-time（[ADR 0074](0074-hourglass-time.md)）の実装 5 段完了後の typesafe-ai 正式判定（`jev-1.13.0`、`forge_attest_adr` 1.0、confidence 1.0）および部品群の実装順序（2026-11-25 再考）に従い起草する（[Issue #820 の決定記録](https://github.com/goodnasubi/sigil/issues/820#issuecomment-7346245883)）。

### 本 ADR で決めないこと

- 実装そのもの（本 ADR の PR がマージされた後の段で進める）。
- 本リポジトリのコンパイラ・標準ライブラリ・`trust base` の変更（既存の `std.crypto`・`std.os.fs`・`std.json` を再利用し、信頼基盤を増やさない）。
- 利用者側・連携先部品（`sigix`、`sigil-shield-tls`、`sigil-argus-observe`、`sigil-rune-auth`、`sigil-hourglass-time`、`sigil-orchestra` 等）の内部仕様。関係と境界契約のみを扱う。
- 製品名（未決定。本 ADR では決めない）。
- 外部透明性ログ（Rekor 等）や外部 OIDC キーレス署名基盤（Fulcio 等）へのオンライン依存（初版は閉域・自前完結を優先し、将来の拡張点とする）。
- 外部公開の承認（[ADR 0020](0020-p1-security-addendum.md) 決定 3 の G3 で所有者が判断する）。

## 決定 1 — 持ち方の選択（範囲・署名対象・検証の入口）

- **範囲**: **ビルド成果物への署名・検証**と**依存関係の出所・完全性チェック**の**両方**を `sigil-forge-attest` が担う。成果物の証明（attestation）は「出力のダイジェスト」だけでなく「どの入力・依存（ダイジェストと出所）から作られたか」を結びつけて初めてサプライチェーンの連鎖が閉じるため、両者を同一の型・信頼束・ポリシー基盤で扱う。
- **署名対象（初版の成果物種別）**:
  1. **ネイティブ実行バイナリ**（Sigil コンパイラ出力および Sigil バックエンド部品のバイナリ）
  2. **コンテナイメージ・配布アーカイブ**（`sigil-container` のイメージ束・tar 等の配布物）
  3. **ソース・マニフェスト・依存ロック表**（リリース束、`Sigil.toml`、依存ロック表）
- **署名の添付形式（detached attestation）**: 成果物本体の内部へ独自セクションを埋め込まず、成果物とは独立した JSON エンベロープ（例: `<成果物>.attest.json`）として出力・検証する。ファイル形式に依存せず、どの成果物にも同一の検証器とサイズ上限を適用できる。
- **検証の入口（段階的に整備）**:
  1. **純粋な核ライブラリ**（`effects none`）: 証明エンベロープの解釈・正規化・署名検証・鍵の有効性と失効判定・依存許可表の照合・ポリシー判定を提供する。
  2. **CLI（ローカル／CI 実行）**: `forge-attest sign`、`forge-attest verify`、`forge-attest check-deps` の 3 入口で、ファイル入出力・鍵読み込み・構造化結果出力を行う。
  3. **ローカル検証サービス（後段）**: `sigil-orchestra` が起動・停止・再起動を指揮し、一族の部品や利用者が検証結果や信頼束の状態を引ける窓口（必要に応じて `sigix` を前段に置く。初版はループバック限定）。

署名と依存チェックを別部品に分離すると、信頼アンカー・失効一覧・観測形式・ポリシーが二重化し、抜け道が生まれる。核を副作用なしに分離することで、CLI・CI・常駐サービスのすべてが同じ検証意味論を共有できる。

## 決定 2 — 署名の方式と鍵の保管・失効・更新

### 2.1 署名方式とエンベロープ

- **暗号方式**: `std.crypto` の **ECDSA P-256 + SHA-256（RFC 6979 の決定的な nonce、厳格な DER 符号化）**（[ADR 0064](0064-ecdsa-p256.md)）と **SHA-256**（[ADR 0024](0024-crypto-primitives.md)）を採用する。既存の定数時間検査済み標準部品を再利用し、RSA や Ed25519 を新設して信頼基盤を増やさない。対称 MAC（HMAC）は検証者が署名鍵を持つことになり、検証側からの偽造を防げないため不採用とする。
- **ドメイン分離**: 署名・検証の対象バイト列は、固定の文脈接頭辞 `sigil-forge-attest-v1\n` と正規化済みペイロード（キー順・空白なしの決定的な JSON バイト列）の連結とする。他プロトコル（TLS 1.3 の `CertificateVerify` 等）の署名流用を防ぐ。
- **証明エンベロープ（`v1`）の必須項目**:

| 項目 | 型・制約 | 意味 |
|---|---|---|
| `version` | 文字列 `"v1"` | スキーマ版。未知の版は拒否する |
| `alg` | 文字列 `"ecdsa-p256-sha256"` | 署名方式。これ以外は拒否する |
| `key_id` | 小文字 hex 32 文字 | 署名公開鍵（非圧縮 65 バイト）の SHA-256 先頭 16 バイト |
| `payload` | 構造体 | `artifact_kind`、`artifact_name`、`artifact_version`、`artifact_sha256`（hex 64 文字）、`built_at`（UTC RFC 3339）、`source_repo`、`source_commit`（hex 40 文字）、`dependencies`（依存名・出所・SHA-256 の一覧） |
| `signature` | 小文字 hex（最大 144 文字） | 厳格な DER 符号化 ECDSA P-256 署名（最大 72 バイト） |

- **入力サイズ上限（初版の値）**: 証明エンベロープは **256 KiB** 以下、信頼束・失効一覧は各 **512 KiB** 以下、1 証明内の依存エントリは **1,024 件**以下とする。成果物本体の SHA-256 計算はチャンク読み取りとし、上限を超える証明・未知の必須欠落・余剰フィールドの不正は拒否する。

### 2.2 鍵の保管と境界

秘密鍵の漏えいは証明の意味を根底から失わせるため、[ADR 0063](0063-shield-tls.md) 決定 2.2 および [ADR 0049](0049-common-fs-boundary.md) と同じ厳格な保管規則を適用する。

- **ファイル境界**: 秘密鍵ファイルは `Dir` 起点かつ `follow_symlinks(false)` で開き、`File::mode` の下位ビット `0o077`（グループ・その他の権限）が 1 つでも立っていれば読み込みを拒否する。
- **秘密の保護**: 秘密鍵（32 バイトスカラー、PEM / 生バイト）は読み込み後ただちに `Secret` に入れ、`EcdsaP256PrivateKey.from_secret` で消費する。ログ・エラー・標準出力・診断 JSON に秘密鍵や中間値を一切出力しない。
- **配置禁止箇所**: 秘密鍵を環境変数・KV・Git リポジトリ・コンテナイメージ・ビルド成果物・ログに置かない。CI では保護された署名ジョブのみが権限 `0600` の一時マウントファイルとして受け取る。
- **用途スコープの分離**: 鍵ごとに `scope`（`ci-build`、`release`、`policy-sign`）を信頼束に明示し、用途が異なる署名には使わせない。`sigil-rune-auth` のトークン鍵や `sigil-shield-tls` のサーバー証明書鍵とは鍵を共有しない。

### 2.3 鍵の更新（ローテーション）と失効

- **信頼束（`trust-bundle.json`）**: 検証器が信頼する公開鍵の一覧。各エントリに `key_id`、非圧縮公開鍵、`scope`、`not_before`、`not_after`（UTC 秒）、`status`（`active` / `verify_only`）を持つ。
- **無停止ローテーション**:
  1. 新しい公開鍵を `active` として信頼束へ追加し、旧鍵と重複期間（グレース期間：初版既定 **30 日**、設定可能）を設ける。
  2. 署名側を新鍵へ切り替え、旧鍵を `verify_only` に落とす（新規署名は新鍵のみ、既存成果物の検証は旧鍵でも継続）。
  3. 移行完了または旧鍵の `not_after` 到来後、旧鍵を信頼束から外す。
- **失効（`revocations.json`）**: 鍵の漏えい・侵害が疑われた場合、管理用の `policy-sign` 鍵で署名された失効一覧へ `key_id`・`revoked_at`・`reason` を即時追加する。
  - **漏えい時の既定は全面拒否**: 失効一覧に載った `key_id` による署名は、作成時刻にかかわらず**既定で全件拒否**（`RevokedKey`）とする（漏えい時期の遡及断定が困難なため、安全側に倒す）。
  - 失効一覧自身の署名検証に失敗した場合・読み込み不能な場合は、検証器全体を fail-closed（検証不可）とする。
- **時刻判定**: 鍵の `not_before` / `not_after` および失効時刻の比較は、[ADR 0074](0074-hourglass-time.md) 決定 5 の UTC 誤差区間 `[下端, 上端]` を用い、`not_before <= 下端` かつ `上端 <= not_after` を区間全体で満たすときだけ有効とする。時刻を取得できない・未同期のときは検証を成功させない。

## 決定 3 — 検証に失敗した成果物の扱い

[部品の構想](https://github.com/goodnasubi/sigil-forge-attest/blob/main/docs/concept.md)の「止めるのか、知らせるだけにするのかは、対象の重要さによって変わるため、一律には決めない」と、[ADR 0027](0027-ai-era-security-design-principles.md) 決定 3（危険なデフォルトの排除）を両立させるため、検証結果の分類と執行モードを分離してポリシーで明示する。

### 3.1 検証結果の分類

| 結果コード | 意味 | `warn` モードでの扱い | `enforce` モードでの扱い |
|---|---|---|---|
| `Verified` | 署名・ダイジェスト・鍵有効性・依存がすべて適合 | 通過（`INFO`） | 通過（`INFO`） |
| `Unsigned` | 証明ファイルが存在しない | 警告して通過（`WARN`） | **遮断**（`ERROR`） |
| `UnverifiedDependency` | 移行中の未登録・未署名依存を検出 | 警告して通過（`WARN`） | **遮断**（`ERROR`） |
| `ExpiredKey` | 期限切れ鍵による署名（失効ではない） | 警告して通過（`WARN`） | **遮断**（`ERROR`） |
| `InvalidSignature` | 署名不一致または成果物ダイジェスト不一致（改ざん疑い） | **遮断**（`ERROR`） | **遮断**（`ERROR`） |
| `RevokedKey` | 失効済み鍵による署名（漏えい鍵） | **遮断**（`ERROR`） | **遮断**（`ERROR`） |
| `PolicyError` | 信頼束・失効一覧・許可表・時刻の不備 | **遮断**（`ERROR`） | **遮断**（`ERROR`） |

`warn` モードであっても、明らかな改ざん疑い（`InvalidSignature`）・漏えい鍵（`RevokedKey`）・検証基盤自体の不備（`PolicyError`）は通過させない。

### 3.2 対象重要度別の既定値と段階移行

- **既定値（fail-closed）**: ポリシー指定を省略した場合の既定は **`enforce`** とする。特にリリース成果物、本番配備、セキュリティ中核部品（`sigil` 本体、`sigil-shield-tls`、`sigil-rune-auth`、`sigil-hourglass-time`、`sigil-forge-attest` 等）は既定で `enforce` とする。
- **期限付き `warn`（移行期のみ）**: 既存リポジトリへの導入初期に限り、ポリシーファイルに `mode = "warn"`・`expires_at`（最大 90 日先まで）・`reason` を明記した場合だけ `warn` を許可する。期限を過ぎた `warn` ポリシーは自動的に `enforce` へ切り替わり（無期限の放置を構造的に防ぐ）、`WARN` を記録する。
- **段階の進め方**:
  1. **段階 A（棚卸し・観測）**: 対象リポジトリの CI へ検証を組み込み、期限付き `warn` で未署名成果物・未登録依存を `sigil-argus-observe` へ集約しながら署名付与と許可表を整備する。
  2. **段階 B（重要経路の遮断）**: リリースタグ・保護ブランチ・基盤部品を `enforce` に切り替え、開発ブランチのみ期限付き `warn` を残す。
  3. **段階 C（全面遮断）**: 全リポジトリ・配備経路で `enforce` を標準とする。

## 決定 4 — 依存関係の出所チェックと通知契約

### 4.1 出所と完全性の照合

[ADR 0027](0027-ai-era-security-design-principles.md) 決定 4 に従い、依存関係は次の 3 層で検証する。

1. **完全性（ハッシュ照合）**: 依存ロック表に記載された SHA-256 ダイジェストと、取得・展開済みの依存ソース／成果物の実測 SHA-256 が完全一致すること。
2. **出所（許可表照合）**: 署名付きまたは管理された許可表（`dep-allowlist.json`、上限 **512 KiB**）に対し、依存名・許可された取得元（組織／リポジトリ接頭辞）・ピン留めコミット SHA またはリリース版が一致すること。許可表に存在しない依存名や取得元は、実在未確認・slopsquatting の経路として解決・ビルド前に弾く。
3. **署名照合（署名付き依存）**: Sigil 一族の部品や署名付き配布物については、依存側の `*.attest.json` を信頼束と失効一覧で検証し、出所の真正性まで確かめる。

### 4.2 異常検出時の通知先と観測契約（ADR 0067 準拠）

署名のない成果物、署名不正、失効鍵、出所不明・ハッシュ不一致の依存は、セキュリティ侵害・設定破綻の兆候であるため、[ADR 0067](0067-argus-observe.md) 決定 2・3 の契約に沿って `sigil-argus-observe` へ出力する。

- **構造化ログ（UTF-8 NDJSON、1 行 64 KiB 以下）**:
  - 必須フィールド: `ts`（UTC RFC 3339）、`component: "sigil-forge-attest"`、`level`（通過は `INFO`、`warn` 通過は `WARN`、遮断・改ざん疑い・失効鍵・基盤不備は `ERROR`）、`msg`。
  - `fields`: `event`（`artifact_verify` / `dep_check` / `artifact_sign` / `key_reload`）、`result`（決定 3.1 の結果コード）、`policy_mode`（`warn` / `enforce`）、`artifact_kind`、`artifact_name`、`artifact_sha256`、`key_id`、`repo`、`dep_name`。
  - **非出力契約**: 秘密鍵、`Secret` の中身、未検証の生バイト列、認証トークンは一切ログへ出さない。
- **メトリクス（ADR 0067 決定 3、部品接頭辞 `forge_attest_`）**:
  - `component` 正規化規則（`labels["component"] = "sigil-forge-attest"`）に従い、高カーディナリティな値（コミット SHA、ファイルパス、任意の依存名）をラベルに入れない。

| メトリクス名 | 種別 | ラベル（固定・有界） | 用途 |
|---|---|---|---|
| `forge_attest_verifications_total` | Counter | `result`, `policy_mode`, `artifact_kind` | 成果物検証の累積件数 |
| `forge_attest_dependency_checks_total` | Counter | `result`, `policy_mode` | 依存チェックの累積件数 |
| `forge_attest_policy_blocks_total` | Counter | `reason`, `artifact_kind` | 遮断に至った件数 |
| `forge_attest_trusted_keys_active` | Gauge | `scope` | 有効な信頼公開鍵の数 |

- **リポジトリ Issue への通知（補助経路）**: `forge-attest` 自身は GitHub API トークンを持たず（最小権限）、検出結果を構造化診断 JSON として出力する。各リポジトリの CI ワークフローまたは運用手順が、その出力を受けて必要に応じて Issue 起票・通知を行う。

## 決定 5 — CI との連携

各リポジトリの CI パイプラインとは、次の 3 段階で接続する。

| 段階 | 実行タイミング | 実行コマンド | 目的と境界 |
|---|---|---|---|
| 1. 依存チェック | ソース取得直後・ビルド前 | `forge-attest check-deps` | 許可表・ハッシュ・依存署名を照合し、出所不明な依存をコンパイル開始前に止める |
| 2. 署名付与 | 保護ブランチ／リリースのテスト合格後（隔離ジョブ） | `forge-attest sign` | 成果物の SHA-256 とビルド元・依存一覧をまとめた `*.attest.json` を生成する。**PR の未信頼コードを実行するジョブには本番署名鍵を渡さない** |
| 3. 検証ゲート | リリース公開直前・配備／起動前 | `forge-attest verify` | 成果物・`*.attest.json`・信頼束・失効一覧を照合し、署名なし成果物や改ざんを配布・起動前に止める |

- **署名のない成果物の検出点**: 段階 3（リリース公開前・配備前）で必須とし、さらに夜間監査や統合ビルドの段階でも `forge-attest verify` を実行して `Unsigned` を早期に `sigil-argus-observe` へ記録する。
- **結果の受け渡し**:
  1. **終了コード**: `0`（`Verified`、または期限内 `warn` による許容警告）、`1`（検証失敗・ポリシー遮断）、`2`（入力不正・鍵権限違反・時刻未同期等の実行エラー）。
  2. **構造化レポート JSON**: スキーマ版、検証時刻（UTC）、対象名・SHA-256、結果コード、適用ポリシーモード、使用 `key_id`、失敗した依存一覧を含む機械可読出力（後続の CI ステップ・`sigil-orchestra`・Issue 起票スクリプトが消費する）。
  3. **観測出力**: 決定 4.2 の NDJSON ログおよびメトリクス。

## 決定 6 — 他部品との契約（保証すること・保証しないこと）

### 6.1 保証の境界

- **保証すること**:
  - 検証に合格した成果物が、信頼束に登録され有効期間内かつ未失効の鍵で署名されたダイジェストと一致すること（完全性と作成主体の真正性）。
  - 検証に合格した依存一覧が、許可表の取得元と SHA-256 に一致すること。
  - 改ざん・失効鍵・鍵権限違反・設定不備・時刻未同期に対して fail-closed で拒否すること。
- **保証しないこと**:
  - ソースコードの論理的な正当性や脆弱性の不在（コンパイラ検査・レビュー・テスト・ファジングの責務）。
  - 署名鍵を保持する CI 実行基盤やホスト OS 自体の非侵害（侵害発覚後は失効一覧で遮断するが、発覚前の正当鍵による不正署名は暗号的に区別できない）。
  - 実行時の通信暗号化・証明書チェーン検証・ユーザー認証・セッション管理。

### 6.2 連携先部品との分担

| 部品 | 分担と前提とする契約 |
|---|---|
| `sigil-shield-tls`（[ADR 0063](0063-shield-tls.md)） | `shield-tls` は実行時の TLS 1.3 終端と X.509 サーバー証明書の読み込み・鍵一致・有効期間検査を担う。`forge-attest` は X.509 や TLS 検証を代替せず、`shield-tls` の実行時ハンドシェイクは `forge-attest` に依存しない。一方で、`shield-tls` のバイナリ・依存の配布完全性は `forge-attest` が配備前に保証する。秘密鍵ファイルの権限検査（`0o077` 拒否、`follow_symlinks(false)`）・`Secret` 保護・ECDSA P-256（ADR 0064）の利用指針を共有する |
| `sigil-rune-auth`（[ADR 0060](0060-rune-auth.md)、[ADR 0037](0037-p1-authentication.md)） | `rune-auth` はログイン・セッション・短命 HMAC ベアラートークンの発行と検証を担う。`forge-attest` はトークン判定を代替せず、トークン署名鍵（対称鍵）と成果物署名鍵（非対称 ECDSA P-256 鍵）を厳格に分離する。`rune-auth` の毎回のトークン判定はローカル完結で `forge-attest` を呼ばない。`rune-auth` のバイナリ・依存の真正性は `forge-attest` が配備前に保証する |
| `sigil-hourglass-time`（[ADR 0074](0074-hourglass-time.md)） | 鍵の有効期間・失効時刻・`warn` ポリシー期限の判定に、決定 5 の UTC 誤差区間（誤差上限 500 ms 以下）を使う。時刻供給不能時は fail-closed とする |
| `sigil-argus-observe`（[ADR 0067](0067-argus-observe.md)） | 決定 4.2 のログ・メトリクス契約に沿って、未署名・改ざん疑い・失効鍵・出所不明依存を送信する |
| `sigil-orchestra`（[ADR 0072](0072-orchestra.md)） | 検証サービスの起動・停止・再起動を指揮する。また、各部品プロセス・コンテナの起動前ゲートとして `forge-attest verify` の結果を参照できる契約とする（プロセス起動と信頼束・時刻の準備完了を別の状態として扱う） |
| `sigix`（[ADR 0056](0056-sigix-web-server.md)） | 後段のローカル検証サービスを一族の部品・利用者が参照する窓口の前段候補。`sigix` 自体は `forge-attest` の実行時動作に依存しない |

## 決定 7 — 実装段の分割と完了条件

副作用のない純粋な核から始め、鍵・ファイル境界、CI 連携、観測・時刻・サービス統合、公開前検証の 5 段に分ける。実装は前の段の完了条件を満たしてから次へ進める。

| 段 | 依存 | 内容と完了条件 |
|---|---|---|
| 1. 純粋な核 | 本 ADR | 証明エンベロープ（`v1`）の正規化・構文解析・上限検査、ドメイン分離付き ECDSA P-256 署名・検証、信頼束・失効一覧・UTC 誤差区間の判定、依存許可表・ハッシュ照合、ポリシー判定（`warn` 期限切れ含む）。独立計算した固定ベクタと否定例（改ざん・署名不正・失効鍵・期限切れ・ドメイン分離違反・許可表外・サイズ超過）を評価器とネイティブの両方で通す |
| 2. 鍵保管とローカル CLI | 段 1 | `Dir` + `follow_symlinks(false)` + `File::mode`（`0o077` 拒否）による鍵読み取り、`Secret` 保護、成果物のチャンク SHA-256、`forge-attest sign / verify / check-deps` CLI、終了コードと構造化レポート JSON。権限緩すぎ鍵・シンボリックリンク・秘密がログ／エラーに出ないことの否定試験、鍵ローテーション（重複期間・`verify_only`・失効）の往復試験を通す |
| 3. 依存チェックと CI 連携 | 段 2 | 依存ロック表・許可表の実運用形式、CI 3 段階（依存チェック→隔離署名→検証ゲート）のワークフロー雛形と結果受け渡し、`warn` → `enforce` 段階移行の運用試験。模擬 CI で未署名・出所不明依存・ハッシュ不一致の検出と、PR ジョブへ署名鍵が渡らない隔離構成を確認する |
| 4. 観測・時刻・検証サービス | 段 3 | `sigil-argus-observe` 契約（ADR 0067 決定 2・3）の NDJSON ログ・メトリクス、`sigil-hourglass-time`（ADR 0074 決定 5）の誤差区間接続、`sigil-orchestra` 配備前ゲートおよびローカル検証照会サービス（ループバック限定）。ログ・メトリクス正規化、秘密非出力、時刻未同期時の fail-closed、起動と準備完了の分離を試験する |
| 5. 公開前の検証 | 段 4 | 壊れた証明 JSON・巨大入力・不正 DER 署名・大量依存表のファジングと上限試験、`std.crypto` 定数時間境界の確認、G2 記録を本 ADR の補足へ追加する。G3 で所有者へ提示する項目（鍵保管運用、CI 署名ジョブの隔離、`warn` 期限の運用、外部透明性ログの要否）を整理する。外部公開は [ADR 0020](0020-p1-security-addendum.md) の G3 で所有者が判断する |

## 脅威と対策（G1）

[ADR 0020](0020-p1-security-addendum.md) の G1 に従い、入力・認証・秘密・サプライチェーン・資源の 5 観点で脅威と対策を整理する。

| 観点 | 対象 | 脅威 | 対策（決定） |
|---|---|---|---|
| 入力 | 証明エンベロープ・許可表・失効一覧のパーサ | 巨大 JSON・深い入れ子・不正 DER・未知フィールドによるクラッシュや検証回避 | 厳格なスキーマ検証、サイズ上限（証明 256 KiB・信頼束/失効一覧/許可表 512 KiB・依存 1,024 件）、未知の版・方式の拒否（決定 2.1・4.1）。段 5 でファジング |
| 認証 | 署名検証・プロトコル境界 | 他用途（TLS 等）の署名の流用、期限切れ・失効鍵での偽装、未同期時計による期限回避 | ドメイン分離接頭辞 `sigil-forge-attest-v1\n`、用途 `scope` の分離、失効鍵の全面拒否、ADR 0074 の UTC 誤差区間による fail-closed 判定（決定 2.1〜2.3） |
| 秘密 | 署名秘密鍵 | 権限の緩いファイル、シンボリックリンク経由のすり替え、環境変数・ログ・PR ジョブからの鍵漏えい | `follow_symlinks(false)`・`0o077` 拒否、`Secret` による非出力・ゼロ化、環境変数・KV・リポジトリへの配置禁止、PR ジョブと隔離した署名ジョブ（決定 2.2・5） |
| サプライチェーン | 依存関係・移行期ポリシー | 幻覚パッケージ・slopsquatting の混入、ハッシュ差し替え、`warn` モードの無期限放置による検証形骸化 | ビルド前の許可表＋SHA-256＋依存署名チェック、`warn` でも改ざん疑い・失効鍵は即時遮断、`warn` への最大 90 日期限付与と期限切れ時の自動 `enforce` 化（決定 3・4.1） |
| 資源 | 成果物ハッシュ計算・検証サービス | 巨大成果物によるメモリ枯渇、大量検証要求による CPU 枯渇 | 成果物ハッシュのチャンク読み取り、入力・依存件数の有限上限、検証サービスのループバック限定と同時処理上限（決定 1・2.1・4.1・段 4） |

## 正式判定の記録（実施済み）

起草セッション環境（Remote Agents / agy）には `TYPESAFE_API_KEY` が設定されていなかったため起草時点では未実施だったが、PR #821 マージ後に見張りの VM から typesafe-ai による正式判定を実施した。

- **判定日時**: 2026-12-02（JST）
- **モデル**: `jev-1.13.0`
- **実施環境**: 見張りの VM
- **結論**: 6 問すべて ADR 0076 の採用案と一致したため、仕様の改訂は不要とする。

### 判定結果

| 問い | 選択（採用案と一致） | 確率 | confidence |
|---|---|---|---|
| `scope` | `unified_detached` | `unified_detached` 0.71 / `split_components` 0.28 / `embedded_sig` 0.01 | 0.56 |
| `signing_scheme` | `ecdsa_p256_trust_bundle` | `ecdsa_p256_trust_bundle` 1.0 / `add_ed25519` 0.0 / `hmac_shared` 0.0 | 1.0 |
| `failure_policy` | `enforce_default_expiring_warn` | `enforce_default_expiring_warn` 0.71 / `always_enforce` 0.28 / `warn_default` 0.01 | 0.56 |
| `dep_check_and_observe` | `allowlist_and_argus` | `allowlist_and_argus` 0.96 / `hash_only_local` 0.02 / `direct_issue_bot` 0.02 | 0.94 |
| `ci_integration` | `three_gates_isolated_sign` | `three_gates_isolated_sign` 0.83 / `single_post_build` 0.17 / `sign_on_pr` 0.0 | 0.74 |
| `stages` | `five_stages` | `five_stages` 0.71 / `three_stages` 0.29 | 0.42 |

### 判定にかける問いと採用案

| 問い | 採用案（起草者） | 比較案 | 理由 |
|---|---|---|---|
| `scope` 持ち方と範囲 | `unified_detached`: 成果物署名・検証と依存出所チェックの両方を 1 部品で持ち、形式はファイル非依存の detached JSON エンベロープ、核ライブラリ＋CLI＋後段ローカルサービスとする | `split_components`: 成果物署名と依存チェックを別部品に分ける / `embedded_sig`: バイナリ形式ごとの埋め込み署名を採用する | 成果物と依存を同一の証明と信頼束で結ぶことでサプライチェーンの連鎖が閉じる。detached 形式ならバイナリ・アーカイブ・ロック表へ統一適用できる |
| `signing_scheme` 署名方式と鍵運用 | `ecdsa_p256_trust_bundle`: 既存 `std.crypto` の ECDSA P-256 + SHA-256（ADR 0064）＋ドメイン分離＋署名付き信頼束・失効一覧（漏えい時は全面拒否）・重複期間ローテーション | `add_ed25519`: Ed25519 を `std.crypto` に新設して使う / `hmac_shared`: 共有鍵 HMAC で署名・検証する | 既存の定数時間検査済み非対称署名を使い信頼基盤を増やさない。非対称署名により検証側からの偽造を防げる |
| `failure_policy` 検証失敗時の扱い | `enforce_default_expiring_warn`: 既定 `enforce`、移行期のみ期限付き（最大 90 日）`warn` を許し、改ざん疑い・失効鍵は `warn` でも遮断 | `always_enforce`: 初版から例外なく全面遮断 / `warn_default`: 既定を `warn` にして運用者が個別に `enforce` を有効化する | ADR 0027 の安全な既定値と `docs/concept.md` の重要度別・段階移行を両立し、`warn` の無期限放置を構造的に防ぐ |
| `dep_check_and_observe` 依存チェックと観測 | `allowlist_and_argus`: 許可表＋SHA-256＋依存署名の 3 層照合を行い、異常は ADR 0067 契約の NDJSON ログ・固定ラベルメトリクスで `sigil-argus-observe` へ出力する（Issue 起票は CI 側） | `hash_only_local`: ハッシュ照合のみ行い、観測はローカル標準出力に留める / `direct_issue_bot`: `forge-attest` 自身が GitHub トークンを持ち直接 Issue を起票する | ADR 0027 決定 4 の幻覚・slopsquatting 対策と ADR 0067 の統一観測を満たしつつ、部品本体の最小権限（GitHub トークン非保持）を守る |
| `ci_integration` CI との連携 | `three_gates_isolated_sign`: ビルド前の依存チェック、保護ジョブでの隔離署名、配布・配備前の検証ゲートの 3 段階とし、PR ジョブへ本番署名鍵を渡さない | `single_post_build`: ビルド後の 1 箇所だけで依存チェックと署名・検証を行う / `sign_on_pr`: PR ビルドでも同じ署名鍵で署名して検証する | 悪性依存のビルド前遮断と、PR の未信頼コードからの署名鍵隔離を同時に満たせる |
| `stages` 実装段の分割 | `five_stages`: 純粋な核→鍵保管・CLI→依存チェック・CI 連携→観測・時刻・検証サービス→公開前検証（G2・G3 準備）の 5 段 | `three_stages`: 核＋CLI、CI＋観測、公開前の 3 段にまとめる | 先行部品（ADR 0060・0074）と同じく副作用のない核と鍵・ファイル境界を独立に検証でき、各段の PR とレビューを小さく保てる |

<details>
<summary>typesafe-ai 判定用の入力 JSON（実施済み・送信内容）</summary>

```json
{
  "model": "jev-1.13.0",
  "state": "評価軸を固定する。ADR 0001・0005・0027 に従い、AI が実装し人間が仕様をレビューできる明示的な型付き契約、安全な既定値（fail-closed）、既存標準部品の再利用による最小の信頼基盤、小さく独立検証できる実装段を優先する。ADR 0020 の最小権限・資源上限・G1〜G3 ゲート、ADR 0044 決定 4 の仕様と実装の分離、ADR 0049 のファイル境界、ADR 0064 の既存 ECDSA P-256、ADR 0067 決定 2・3 の観測契約、ADR 0074 決定 5 の UTC 誤差区間契約を前提とする。Issue #820 は sigil-forge-attest（ビルド成果物への署名・検証と依存関係の出所・完全性チェック）の ADR 起草のみで、実装と利用側部品の仕様変更は含まない。docs/concept.md の「鍵の保管と失効を先に決める」「検証失敗時の扱いは対象の重要さに応じて段階的に進める」を満たす。",
  "questions": {
    "scope": {
      "type": "choice",
      "criteria": {
        "unified_detached": "ビルド成果物への署名・検証と依存関係の出所・完全性チェックの両方を 1 部品で担い、ファイル非依存の detached JSON エンベロープを採用する。純粋な核ライブラリ＋CLI＋後段ローカル検証サービスの構成とする。",
        "split_components": "成果物署名と依存関係チェックを別の部品に分離し、それぞれ独立の信頼束とポリシーを持たせる。",
        "embedded_sig": "成果物バイナリやアーカイブの内部セクションへ署名を埋め込む方式を初版から採用する。"
      }
    },
    "signing_scheme": {
      "type": "choice",
      "criteria": {
        "ecdsa_p256_trust_bundle": "既存の std.crypto の ECDSA P-256 + SHA-256（ADR 0064）とドメイン分離接頭辞を使い、署名付き信頼束・失効一覧（漏えい時は全面拒否）・重複期間ローテーションで運用する。秘密鍵は 0o077 拒否・follow_symlinks(false)・Secret 保護で扱う。",
        "add_ed25519": "std.crypto に Ed25519 を新しく追加して署名方式とする。",
        "hmac_shared": "共有鍵の HMAC-SHA256 だけで成果物の署名と検証を行う。"
      }
    },
    "failure_policy": {
      "type": "choice",
      "criteria": {
        "enforce_default_expiring_warn": "既定を enforce（遮断）とし、移行期のみ期限付き（最大 90 日）の warn を明示設定で許可する。改ざん疑い（InvalidSignature）と漏えい鍵（RevokedKey）は warn でも即時遮断する。",
        "always_enforce": "移行期を含め初版から例外なくすべて enforce で遮断する。",
        "warn_default": "既定を warn（警告のみ）とし、遮断は運用者が個別に有効化する。"
      }
    },
    "dep_check_and_observe": {
      "type": "choice",
      "criteria": {
        "allowlist_and_argus": "許可表・SHA-256・依存署名の 3 層で照合し、異常検出は ADR 0067 決定 2・3 の NDJSON ログと固定ラベルメトリクスで sigil-argus-observe へ出力する。Issue 起票は構造化レポートを受けた CI 側で行う。",
        "hash_only_local": "依存の SHA-256 照合だけを行い、観測出力はローカルの標準出力に留める。",
        "direct_issue_bot": "forge-attest 本体が GitHub トークンを保持し、検出時に直接各リポジトリへ Issue を起票する。"
      }
    },
    "ci_integration": {
      "type": "choice",
      "criteria": {
        "three_gates_isolated_sign": "ビルド前の依存チェック、保護ブランチの隔離ジョブでの署名付与、配布・配備前の検証ゲートの 3 段階とし、PR ビルドジョブへ本番署名鍵を渡さない。",
        "single_post_build": "ビルド後の 1 箇所だけで依存チェック・署名・検証をまとめて行う。",
        "sign_on_pr": "PR ビルドでも同じ署名鍵で署名し、そのまま検証を通す。"
      }
    },
    "stages": {
      "type": "choice",
      "criteria": {
        "five_stages": "純粋な核→鍵保管とローカル CLI→依存チェックと CI 連携→観測・時刻・検証サービス→公開前検証（G2・G3 準備）の 5 段に分ける。",
        "three_stages": "核＋CLI、CI＋観測、公開前検証の 3 段にまとめる。"
      }
    }
  }
}
```

</details>
