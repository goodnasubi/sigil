# 0034: PostgreSQL クライアント（段階 6-5）

- **状態**: 承認（実装完了。Issue #519）。判断点 A〜G は typesafe-ai 正式判定で決定済み。6-5a〜6-5g の実装・検証完了（補足 A）。
- **日付**: 2026-11-14（JST）
- **起草・判定実行**: Codex Cloud（OpenAI 系統）
- **対象**: PostgreSQL protocol v3 のクライアント／ドライバと接続プール。サーバー実装は対象外。

## 背景と既決事項

[ADR 0018](0018-p1-scope.md) の段階 6-5 を具体化する。既存言語のドライバや libpq を持ち込まず、通信方式を Sigil で実装する。ORM、スキーマ移行、他の DB、レプリケーションは範囲外。

ADR 0018 の所有者決定（2026-10-26）を継承し、再判定しない。

- **判断 4 = A**: PostgreSQL の公式イメージを固定版で CI に入れる。実装時はタグに加えて digest を固定し、使い捨て資格情報と隔離された網で実行する。イメージの具体的な版・digest は後続の CI 準備で記録する。
- **判断 6b = A**: 認証は SCRAM-SHA-256 のみ。通信は平文、DB はサービスと同じ内部の網に置く。TLS、SCRAM-SHA-256-PLUS、`password`、`md5` は扱わない。SCRAM は SQL・結果の暗号化を提供しない。
- 資格情報は呼び出し側が環境変数（`env` 効果）で取得して渡す。ドライバは環境変数を暗黙に読まない。秘密をリポジトリ、ログ、エラー文へ含めない。

### 既存資産と不足する入口

| 資産 | 再利用するもの | 6-5 で必要な差分 |
|---|---|---|
| 6-1、[ADR 0024](0024-crypto-primitives.md) | `Secret`、SHA-256、HMAC、PBKDF2、定数時間照合。現実装の PBKDF2 は `task.suspend` を持つ | SCRAM の属性・base64・鍵導出・証明・署名照合。導出した 32 バイト鍵を HMAC に渡し、短いパスワードを HMAC の公開 API に直接渡さない |
| 5-2、[ADR 0030](0030-p1b-native-concurrency.md) | スレッド、実行の割り当て、epoll、取消、共有の機構 | DB 用の独立したランタイムを作らず、既存の待機・取消・上限を使う |
| 6-3、[ADR 0031](0031-p1-first-wait-ops-and-socket-api.md) | 非ブロッキング I/O、fd 所有・破棄、`raw.io_wait_fd`、期限、評価器とネイティブの共通 Sigil 実装 | 現在は `accept` 側で、outbound `connect` がない。既存 `TcpStream` の読み書きは `net.server`。接続側の所有型・`net.client` の境界を先に追加する |
| 効果と暗号乱数 | `random` カテゴリは既存 | 乱数源の API・実装は未整備。SCRAM nonce の OS 乱数境界が必要 |

これらの不足を「既に使える」と扱わない。本 ADR は新規文書だけで、ソケットや暗号実装の変更は含まない。

## 判断点と正式判定

評価軸は、宣言効果と推論効果の完全一致、信頼基盤を小さく・明示的・列挙可能にすること、守れない層を無くすこと、既決の所有者方針、秘密と資源の保護、検査可能性の順とした。

| 判断点 | 推奨・採用案 A | 代案 B／C | A の確率 / confidence |
|---|---|---|---|
| A: 型の範囲（`Types`） | 小さい明示型表、NULL を分離、未知型はエラー | 無型文字列／全型とバイナリ形式 | 1.00 / 1.00 |
| B: 実行 API（`API`） | 既存の中断モデル、一接続一操作、単一文と Bind | OS 同期ブロック／多重化と二系統 API | 0.99 / 0.98 |
| C: 効果（`Effects`） | 実際の `net.client` 等をすべて伝播 | 全体を Rust builtin／検査例外で `db` へ隠す | 1.00 / 1.00 |
| D: 信頼基盤（`Trust`） | 最小の connect と OS 乱数の境界、上位は単一 Sigil 実装 | libpq 等／弱い nonce と効果の読み替え | 1.00 / 1.00 |
| E: プール（`Pool`） | 排他的 lease、Idle と清掃成功だけ返却、それ以外は閉じる | 非同期 drop で巻戻し／無検査返却 | 0.99 / 0.98 |
| F: 上限（`Bounds`） | 上限付きの結果収集と期限 | 無制限／初期から COPY 等と背景タスク | 1.00 / 1.00 |
| G: SCRAM の初期範囲（`SCRAMProfile`） | ASCII パスワード、厳密な検証と OS nonce | 未正規化 Unicode を完全対応と称す／初期から TLS 等 | 1.00 / 1.00 |

判定は全問 A。最大の次点確率は 0.01 で近接なし。入力・応答の全文は末尾に記録した。所有者は後から確認・覆せる。

## 決定 1: 認証と通信

- StartupMessage は protocol 3.0、ユーザー・DB 名は NUL を含まない UTF-8。クライアント符号化は UTF8 に固定し、応答の符号化も検査する。DSN 文字列を SQL に展開しない。接続先は明示的な IPv4 数値アドレスとポートとし、DNS と Unix ソケットは後続に回す。
- P1 のパスワードは印字可能 ASCII に限定する。非対応は接続前に `UnsupportedCredential`。Unicode パスワードの SASLprep を実装済みと称さない。空パスワードは禁止し、長さは 1024 バイト以下。ユーザー名と DB 名は各 1024 バイト以下。
- SCRAM-SHA-256 以外へのダウングレードをしない。SCRAM の交換をせず到着する `AuthenticationOk`（`trust` 等）も拒否する。
- nonce は OS の暗号乱数 24 バイトを base64 にする。時計・連番・再使用で代用しない。nonce の接頭辞一致とサーバー側の延長、必須属性の欠落・重複、未知の必須拡張、base64 の形を検査する。SCRAM メッセージは 16 KiB 以下、塩は復号後 1024 バイト以下。
- `4096 <= iterations <= 100000` を PBKDF2 呼び出し前に検査し、未検査の入力を `requires` に渡して停止させない。32 バイトの SaltedPassword から鍵を作り、ClientProof の XOR と ServerSignature の照合を ADR 0020 の定数時間検査に登録する。
- server-final の署名照合、`AuthenticationOk`、`ReadyForQuery` の順まで完了して初めて接続成功。認証失敗・署名不一致・順序違反は閉じる。認証用の秘密と中間値を破棄時にゼロ化し、表示 API を持たせない。

既決の認証方式を維持し、Unicode 全体の新しい信頼対象を初期実装に足さないため、この範囲を採る。

## 決定 2: 型と文の実行

パラメータと結果は text 形式（format code 0）に統一する。接続の初期化で固定の設定から `bytea_output=hex` を選び、プール清掃後も再設定する。利用者がこの設定を変えた結果の非 hex 応答は型エラーとして閉じる。バイナリ形式は入れない。

| PostgreSQL 型 / OID | Sigil の値 | 検査 |
|---|---|---|
| bool / 16 | `Bool` | 結果は `t`・`f` のみ |
| int2 / 21、int4 / 23、int8 / 20 | `Int` | 十進の形と各 PostgreSQL 型の範囲。Sigil の桁あふれを起こす前に検査 |
| text / 25、varchar / 1043 | `String` | UTF-8 と長さ。NUL をパラメータで拒否 |
| bytea / 17 | `Bytes` | `bytea_output=hex` を使い、`\x` と偶数桁の hex を検査 |
| SQL NULL | `Option<PgValue>` の `None` | 空文字列・空バイト列と区別。NULL パラメータも型 OID を必須とする |

`PgValue` は上記の型を区別する列挙、`PgParam` は OID と nullable な値を持つ。OID と値の矛盾は送信前に `TypeMismatch`。未知 OID は `UnsupportedType` とし、文字列への暗黙変換をしない。float、numeric、日時、uuid、json、配列、domain、enum は後続 ADR の対象。これにより損失を伴う変換を避け、対応表をテストで列挙できる。

- 拡張 query protocol の unnamed statement／portal を使う。Parse → Bind → Describe portal → Execute → Sync。複数 SQL 文は Parse の単一文制約で拒否する。文字列連結による値の SQL 展開、複数文の Simple Query 公開 API は作らない。
- パラメータ OID を Parse に渡す。値は Bind に分離し、SQL の識別子をパラメータとして扱わない。SQL 自体の信頼性は呼び出し側が担う。
- RowDescription の列数、OID、format、DataRow のフィールド数・符号付き長さ（NULL は -1 のみ）、メッセージ残量、UTF-8 を検査する。長さの加算・確保前に上限を調べる。
- 戻り値は列情報、上限付きの行一覧、CommandComplete のタグ。BEGIN／COMMIT／ROLLBACK のような行のない単一文も同じ入口を使う。公開 prepared statement ハンドル、pipeline、COPY、LISTEN/NOTIFY、ストリーミングは P1 に入れない。
- ErrorResponse、NoticeResponse、ParameterStatus、BackendKeyData など必要な応答を状態機械で区別する。ErrorResponse の表示は SQLSTATE と固定の分類だけにし、サーバーの詳細文・SQL・値を自動で出力しない。通知は上限付きで読み捨て、未知のメッセージ・不正な順序・途中 EOF は閉じる。CancelRequest 用の秘密はログに出さず、P1 では CancelRequest を実装しない。
- 文エラーでは Sync 後の ReadyForQuery を期限内に読む。受信完了を確認できなければ接続を捨てる。自動で SQL を再実行しない。送信後の切断は実行済みか不明になり得るため、成功とも未実行とも断定しないエラーを返す。

## 決定 3: API と効果の境界

新しい `async` 構文や Future 型を増やさず、既存の `task.suspend` モデルに乗せる。`targets server` に限る。以下は API の責務の表で、コンパイルできる実装の宣言ではない。具体的な表への登録と完全一致を後続の検査で確かめる。表の接続・実行は本体の最小効果であり、公開入口はすべて決定 6 の期限で包むため、`clock, task.spawn` も実際の宣言に含める。無期限の入口は公開しない。

| 入口 | 形 | 効果の方針 |
|---|---|---|
| 接続 | `pg.connect(config, limits) -> Result<PgConn, PgError>` | `net.client, random, task.suspend` |
| 実行 | `PgConn.query(&mut self, sql, params, limits) -> Result<PgResult, PgError>` | `net.client, task.suspend` |
| 借出・返却 | `PgPool.acquire` と消費する `PgLease.release` | 待機の `task.suspend`、共有操作の `task.share`、新規接続や清掃で起こす上記の効果を伝播 |
| 純粋な部分 | フレーム解釈、型変換、上限検査 | `none`。PBKDF2 は例外として既存の `task.suspend` |
| 期限を持つ入口 | 接続・query・借出・清掃を `task.timeout` で包む | `clock, task.spawn, task.suspend` と本体の効果を完全に伝播 |

`PgConn` と `PgLease` は複製せず、`Shareable` にしない。`&mut PgConn` の操作は同時に一つだけ。`PgPool` は既存の `Lock`・共有の型の規則で管理し、共有のロックを持ったままネットワークを待たない。型・借用・共有の検査でこの形が表せない場合は、例外を作らず、その実装を止めて ADR を見直す。

**`db` 効果の扱い**: カテゴリは ADR 0004 に存在するが、現状の Sigil の関数に `db` を名目上追加するだけでは完全一致に反する。`trust none` の上位コードから `net.client` や `random` を隠さない。初期実装の `sigil spec` は上の実効果を示し、`db` だけに集約しない。`db` を与えるためだけに全ドライバを builtin や `unchecked` にしない。将来の集約には完全一致を担保する検査規則と別 ADR が必要であり、本 ADR はその例外を許可しない。

## 決定 4: 信頼基盤

- フレーム解釈、型変換、SCRAM の組立と検証、プールの方針は `std.pg` の Sigil 実装にし、`trust none`、`unchecked`・`raw.*` なし。評価器専用の Rust ドライバを作らない。
- **増分はゼロではない**。outbound ソケットを一つ所有する専用の型と非ブロッキング接続、SO_ERROR による接続完了確認、OS の暗号乱数（Linux x86-64 の `getrandom`）が新しい境界になる。fd は中断前に所有型へ包み、失敗・取消・破棄で一度だけ閉じる。接続完了を writable だけで成功と判断しない。
- `socket`・`connect`・`getsockopt`・`getrandom` と既存の読み書き・close の利用箇所、評価器の syscall 許可表、型の破棄と表の登録を後続 PR で列挙する。新しい原始操作を無条件に増やす決定ではなく、既存の `raw.syscall` と待機を優先する。
- 既存 `TcpStream.read/write_all` の `net.server` を呼んで `db` や `net.client` だけと宣言することを禁止する。接続側の操作を `net.client` として列挙し、低水準の中断しない補助処理は共有できるものを共有する。サーバー側の意味と効果を黙って変更しない。
- 乱数失敗を疑似乱数に落とさない。乱数 API は `random` を明示し、部分読みと EINTR を処理する。テストの固定 nonce は公開の本番 API から選べないようにする。
- 新規 `unchecked`・syscall 許可表等は ADR 0018 判断 2 の信頼基盤差分と、ADR 0020 のレビュー関門の対象。CI・CODEOWNERS の変更は人間の作業として分ける。本 ADR の PR にそれらを混ぜない。

プロトコル全体を信頼基盤へ入れる案より差分を列挙しやすく、二重実装の層も増やさないため採る。

### 4-1. 6-5d の先行契約: `Option.take`（Issue #492、2026-11-15 JST）

**状態**: 契約追補の提案。typesafe-ai の正式判定は A（確率 1.00、confidence 1.00）。本追補は API 表・検査器・SIR・評価器・ネイティブの実装を含まず、`Option.take` はまだ利用できない。契約のレビューと実装・試験の完了が 6-5d の先行依存になる。

6-5d の実装で、借用した `PgConn` のまま、同期不明・期限切れでは所有するソケットを直ちに破棄し、同期済みでは同じ接続を再利用するための所有移動が不足すると分かった。`PgConn.stream` を `Option<TcpClient>` として `match &mut c.stream` を検査すると `MatchBorrowForm`（`match` の対象に `&mut` は書けない）、`match c.stream` の腕から `&mut stream` を送受信へ渡すと `BorrowMutOfImmutable`（`stream` は `&TcpClient`）になる。既存表には `Option.take`・`replace` や `List.get_mut`・`pop` がない。これを通すために `match` や借用の検査を緩めない。

`TcpClient.close(&mut self)` と閉じた fd の番兵を追加する案は、破棄で一度だけ閉じる現在の契約に、明示 close・閉鎖後の全操作・破棄との整合を増やす。query を接続消費型に変える案は、文エラーでも接続を返す新しい戻り値と公開 API の変更を要する。既存の fd 契約と決定 3 の排他的な query を保つため、汎用の所有移動だけを先に定める。

| 項目 | 契約 |
|---|---|
| 層・入口 | Core 層の `Option<T>.take(self: &mut Option<T>) -> Option<T>` |
| 4 節 | intent: 所有値を取り出して元を `None` にする。`requires none`、`ensures none`、`effects none` |
| `Some(v)` | `v` の所有権を戻り値の `Some(v)` に移し、元を `None` にする。複製せず、取り出した値をここで破棄しない |
| `None` | 元を `None` のまま保ち、`None` を返す。繰り返しても同じ |
| 型の性質 | `T` に `Copyable`・`Cloneable`・`Sendable`・`Shareable` 等の追加制約を要求しない。取り出しても `T` 自体の性質は変わらない |
| 借用 | 通常の排他的な可変借用を要求する。元または中身への借用が生きている間は取り出せない。戻り値は所有値であり、受け手の借用を延長するための新しい参照を作らない |
| 中断・失敗 | 所有移動と `None` への置換の間に中断・ユーザーコード呼び出し・OS I/O・確保を挟まない。途中状態を取消に見せない。`Result` へ失敗を追加しない |
| 破棄 | 元の後続の破棄は `None` だけを破棄する。戻り値の破棄・取消・異常停止では、移した `T` を通常の順序で一度だけ破棄する。`TcpClient` の既存 close と待機登録解除の順序を変えない |
| 評価器・ネイティブ | 同じ所有移動と元の初期化を実装する。共有された写しや `silent` な影を所有値として返さない。Rust 製の query や fd の複製で代替しない |

後続実装では `PgConn` が `Option<TcpClient>` を一つ持ち、query は `take` した接続を期限付きの子へ所有させる。入力の検査も同じ期限に含める。成功または文エラー後に `ReadyForQuery` を確認できた場合だけ、結果と所有する接続を戻して元へ格納する。同期不明・期限切れ・取消では子の通常の破棄が閉じ、元は `None` のままになる。FD を取り出す API、非同期 drop、自動再接続・再実行は追加しない。

**実装時の検証条件**:

- `Some`・`None`・繰り返し、非複製型、構造体フィールド、入れ子の `Option` を評価器とネイティブで突き合わせる。
- 取り出した値が元の再代入・破棄の後も一つの所有値として生きること、戻り値の通常破棄・取消・異常停止で一度だけ破棄されることを確認する。
- 借用中の `take`、共有借用からの `take`、取り出し前の中身と戻り値の二重所有を負試験で拒否する。元の `Option` は `None` として参照・再代入できる。共有・複製不可の `TcpClient` が `take` によって共有・複製可能にならないことを確認する。
- 外部相手に閉鎖を観測させ、取り出した接続の読み書き中断点で取消・期限切れを起こす。元の破棄と fd 番号の再利用を挟んでも二重 close がないこと、評価器/native 1・4 workers の結果と資源回収が一致することを確認する。
- 型・効果の表、所有移動の lowering、SIR・破棄の変更は信頼基盤差分として列挙して別系統のレビューを受ける。新しい syscall・許可表・`unchecked` をこの契約から自動的に許可しない。

Issue #492 の単一文実装・突き合わせテストは作業用 patch に退避し、本追補の独立 PR を先に作成した時点で停止する。6-5d の完了や実装試験の成功を意味しない。

## 決定 5: プールと取消

- プールは最大数を明示して遅延接続する。接続中・貸出中・清掃中も接続枠に数え、借出待機にも上限を持たせる。共有状態の破損は `LockBroken` として失敗し、壊れた接続を貸さない。
- lease が接続を排他所有する。正常な明示的 release だけが返却の機会を持つ。利用者へ fd や内部の接続を複製する入口を出さない。
- **返却条件は ReadyForQuery の I（idle）かつ `DISCARD ALL` の成功と、その後の ReadyForQuery I の確認**。これで前の借り手の SET や prepared statement 等のセッション状態を次へ持ち越さない。清掃中は貸し出さない。
- T（transaction）・E（failed transaction）、途中送信、同期状態不明、文の取消、期限切れ、ルート異常停止、清掃失敗は返却せず閉じる。トランザクションの途中での返却は、ADR 0018 決定 7 の選択肢のうち「捨てる」を採る。暗黙 ROLLBACK は送らない。
- drop は待機・通信・非同期清掃をせず閉じ、枠を回収する。待たない破棄と既存の取り消し順序を守る。SQL の実行結果が不明な接続を自動で再接続・再実行しない。

### 6-5e の先行契約追補: 中断しない容量枠の所有と回収（Issue #499）

**状態**: 契約追補の提案（2026-11-15 JST）。typesafe-ai の正式判定は A（確率 1.00、confidence 1.00）。この追補は未実装であり、既存の API 表・型検査・SIR・評価器・ネイティブを変更しない。契約のレビューと、後続の実装・正負試験が完了するまで、6-5e 本体は停止する。所有者レビュー必須、マージは行わない。

#### 不足する所有の部品

接続・借出待機の数を `Atomic` や `Lock` 内の整数で管理しても、加算後の取消・異常停止では通常の減算コードに到達しない。現在の言語に利用者が定義できる自動破棄のフックはなく、`Option.take` は値の所有を移すだけで共有カウンタを減らさない。接続の `TcpClient` は閉じられるが、容量の回収を任意の Sigil 関数へ委ねることはできない。

既存の自動回収する持ち手も、契約を変えずには代用できない。

- `LockGuard` は取消・異常停止の巻き戻しで `Lock` を壊し、以後は `LockBroken` を返す（ADR 0026 決定 4、`src/ir_eval/sched.rs` の `settle_locks`）。正常な枠を他ルートで再利用する持ち手とは異なる。さらに `Sendable` を持たない（`src/check/unify.rs`）。共有状態の保護には引き続き既存の `Lock` と破損契約を用いる。
- `RootSlot` は `RootGroup` の範囲に縛られ、構造体のフィールドやタスク間移動には使えない（ADR 0031 決定 4-1、`src/check/unify.rs`）。DB の枠のために別ルートや背景タスクを起動したり、この制約を緩めたりしない。
- チャネルへの返送は `task.suspend` を持ち、破棄からは呼べない。返却用の背景タスクを作っても、取り消された利用者から回収の通知を送る問題が残る。

#### 最小の汎用契約

Core 層に次の不透明型と入口を定める。名前と効果は後続実装の契約であり、この文書の追加で利用可能にはならない。

| 入口 | intent | requires / ensures | effects |
|---|---|---|---|
| `Capacity.new(limit: Int) -> Option<Capacity>` | 明示上限の空の容量管理を作る | `none` / `none` | `none` |
| `Capacity.try_acquire(self: &Capacity) -> Option<CapacityPermit>` | 空きがある場合だけ一枠の所有を渡す | `none` / `none` | `task.share` |

- `new` は `1 <= limit && limit <= 4096` の場合だけ `Some` を返し、範囲外は `None`。上限は生成後に変更できない。割当失敗の扱いは既存の確保器契約に従い、隠れた無制限の待機列を作らない。
- `try_acquire` は競合する呼出しに対して不可分に空きを検査・予約する。空きがなければ直ちに `None`、あれば一枠だけを所有する `Some(permit)`。待機・利用者コード・通信・中断を挟まず、枠の予約と持ち手の成立の間に取消を見せない。公平性・待機・期限をこの入口は保証しない。
- `Capacity` は `Sendable`・`Shareable` で、`clone` は同じ容量実体を指す写しを作る（`Atomic` と同様）。`Copyable` は持たない。`CapacityPermit` は `Sendable` のみで、`Copyable`・`Cloneable`・`Shareable` を持たず、通常の構造体・`Option` 等に所有してタスク間で移動できる。内部の整数や解放関数を利用者へ出さない。
- permit の通常破棄・取消・ルート異常停止は、その一枠をちょうど一度返す。移動元の破棄は返さず、移動先だけが返す。`LockGuard` の破損状態とは独立し、permit の所有者が停止しても容量を壊さない。共有状態を保護する `Lock` の破損検出をこの契約で迂回しない。
- 破棄は待機登録・通信・確保・利用者コールバック・非同期清掃を行わず、待たずに完了する。必要な内部の不可分操作だけを行い、既存の取消順序（待機登録解除の後で所有値を破棄）を保つ。型に公開の `release` や `forget` を設けず、二重返却を防ぐ。
- permit は対応する容量実体の生存を保つ。最後の `Capacity` の写しが先に破棄されても、生きている permit は安全に返却でき、最後の持ち手の後に実体を回収する。permit と別の容量を取り違えない。

#### 6-5e への結線と検証責務

プールは接続枠用と借出待機枠用に別の容量実体を持つ。プール API では ADR の上限（接続 16・待機 64）以下だけを許し、設定超過・待機枠不足は `PgError.LimitExceeded`、借出 30 秒以下の期限切れは `PgError.Timeout` に写す。上記の 4096 は汎用部品の上限であり、DB 上限を拡大しない。

接続中・idle 保管中・貸出中・清掃中は同じ接続 permit を接続と一緒に保持する。借出待機中だけ待機 permit を保持し、成功・失敗・取消のすべてで返す。接続を捨てる経路では、所有するソケットを閉じた後に接続 permit を返し、まだ生きた fd の枠を先に貸さない。接続や待機の所有値と permit を切り離した中断点を設けない。idle 接続の取り出し・挿入は既存の `Lock` で保護し、`LockBroken` は失敗として伝える。清掃・query・借出の待機は既存の中断機構と期限を使い、プールを Rust の別実装にしない。

後続実装では少なくとも次を評価器とネイティブ（1・4 workers）で突き合わせる。

- 境界値・満杯・複数実体の独立性・共有 clone・競合取得で上限を超えないこと。permit の移動・入れ子・再代入・通常破棄で一度だけ回収すること。
- permit の複製・共有・二重所有を負試験で拒否し、所有のタスク間移動を正試験で通すこと。最後の容量の写しを先に破棄しても漏れ・解放後参照がないこと。
- 接続・認証・部分送信・受信・借出・清掃の各中断点で期限切れと取消を起こし、fd・接続枠・待機枠を回収すること。ルート異常停止後も他ルートが枠を使え、共有状態の `LockBroken` は隠されないこと。
- `DISCARD ALL` と ReadyForQuery I、`bytea_output=hex` 再設定がすべて成功した明示 release だけで再利用し、T/E・同期不明・清掃失敗では fd を閉じてから枠を返すこと。

型・効果の登録、所有移動と破棄の lowering／SIR、容量の不可分操作と生存管理、評価器・ネイティブの取消・破棄への結線は信頼基盤差分として列挙し、所有者および別系統のレビューを受ける。新規 syscall・許可表・`unchecked` を本契約で自動的に承認しない。現時点の差分はこの契約文書のみで、信頼基盤の実装差分はない。

## 決定 6: 資源の上限と確認

| 項目 | P1 の既定・最大 |
|---|---|
| backend/frontend の一メッセージ | 1 MiB（wire のタグと長さ欄も含む） |
| 一回の結果 | wire 累積 4 MiB、10000 行、256 列 |
| SQL とパラメータ | wire の一メッセージ制限内、SQL 64 KiB 以下、256 パラメータ以下 |
| pool 接続数 / 借出待機数 | 16 / 64 |
| 接続・認証 / 一操作 / 清掃 / 借出 | 10 秒 / 30 秒 / 5 秒 / 30 秒 |
| PBKDF2 の反復 | 4096〜100000 |

初期 API はこれ以下に狭める設定だけを許す。超過は `LimitExceeded`、期限切れは明示的な timeout の結果とし、接続は閉じる。メッセージ数だけを変えて無限に待たせる応答にも、操作全体の期限と wire 累積上限が働く。結果の複製・復号後の値には wire 長から導く明示的なメモリ上限を実装で設け、列ごとのバッファを無制限に残さない。全プールの最悪値は接続上限を掛けて数え、値として取得できるようにする。隠れたログ出力は追加しない。

[ADR 0020](0020-p1-security-addendum.md) の公開前関門を完了条件に含める。

- 純粋部分: 分割受信・結合受信、長さ -1／不正負数／切詰め／桁あふれ、未知 OID、NULL と空、SQLSTATE、SCRAM の署名不一致と downgrade、反復・塩・nonce の上限を単体試験する。
- 暗号: RFC 7677 等の既知ベクタ、ClientProof と ServerSignature の定数時間検査の表への登録、SIR と最適化後 IR の検査、秘密の表示禁止とゼロ化。正負両方の対照を持つ。
- 外部の模擬サーバーから同じ応答列を与え、評価器とネイティブで結果・エラー・閉じた接続を突き合わせる。模擬サーバーは製品ドライバの別実装にしない。
- 固定版 PostgreSQL で SCRAM 接続、全対応型・NULL・Bind の分離、文エラー後の同期、commit／rollback、プールの再利用とセッション清掃を試験する。悪い署名等は模擬サーバーで試す。
- 期限切れと取消を接続・認証・部分送信・受信・借出・清掃の各中断点で起こし、fd・接続枠・待機枠の漏れ、T/E 状態の返却、他のルートへの混入を検査する。
- protocol/SCRAM の解釈へ、既存のクレートを足さない方式でファジングを追加する。独立レビューの指摘を解消してから公開する。

## 後続 Issue の切り方

| 段 | 範囲 | 依存・完了条件 |
|---|---|---|
| 6-5a | 接続側ソケットと暗号乱数の境界 | 本 ADR。所有・破棄・効果・syscall 許可表の列挙、取消、評価器/native の突合せ。契約変更が要れば先に独立 PR。信頼基盤差分のレビュー必須 |
| 6-5b | 純粋な protocol v3 フレームと型変換 | 本 ADR。型表と境界値、分割受信、上限、ファジング。`trust none` を確認 |
| 6-5c | SCRAM と Startup、最小接続 | a・b。既知ベクタ、定数時間検査、server-final と ready までの順序、資格情報の拒否試験 |
| 6-5d | 単一文 Parse/Bind/Execute、結果とエラー同期、期限 | c。全型、NULL、取消と結果不明の区別、外部相手との突合せ |
| 6-5e | プールと lease、清掃、取消時の破棄 | d。容量と待機の上限、DISCARD ALL、T/E の閉鎖、セッション分離、全枠の回収 |
| 6-5f | 固定版 PostgreSQL の CI 準備 | 本 ADR。人間が workflow を変更し、タグ/digest・使い捨て資格情報・隔離網を記録。判断 4 を実現し d/e の実サーバー試験を CI に載せる |
| 6-5g | 統合・サンプル・公開前確認・完了記録 | a〜f。ADR 0020 の関門、信頼基盤の増分と残存制限、`sigil spec` の実効果、native-report、P1 サービスへの接続を記録 |

本 PR では後続 Issue を直接起票しない。ADR マージ後に、マージした PR の作成者が `scripts/sync-issues.sh --dry-run` で既存の backlog 規則を確認し、同スクリプトの起票経路に上記の段と依存を反映する。規則の追加が必要なら、別の範囲の PR で行い、既存の自動起票と重複させない。最初は a・b・f が着手可能、c は a/b 待ち、d→e→g の順とする。f の workflow は人間に依頼する。ADR の確定前に実装・信頼基盤の変更へ着手しない。

### 追記（2026-11-15）: 6-5f の workflow 担当の変更

所有者のルール変更（2026-11-15）により、workflow（`.github/workflows/**`）の実装も AI エージェントが行うことになった（Sigil の理念: AI がコードを書き、人間は仕様だけをレビューする）。これに伴い、段表の 6-5f の行の「人間が workflow を変更し」と本文の「f の workflow は人間に依頼する」は、エージェントが PR で変更し、別系統の承認と CI 緑でマージする形に置き換える。判断 4（固定版 PostgreSQL をタグと digest で固定し、使い捨て資格情報と隔離網で CI 試験する）の内容は変更しない。記録: Issue #510 のルール変更コメント。6-5f の担当は Codex Cloud（OpenAI 系統）。

## 本 PR の影響と制限

追加するのは本ファイルだけ。既存コード、`sigil spec` 出力、依存、CI の差分はない。番号 0034 は最新 main とオープン PR を確認して選んだ。`docs/decisions/README.md` の予約行は「新規 ADR ファイルのみ」という依頼範囲を優先して変更しない。後続の一覧更新時にリンクを反映する。

認証方式と CI は既決方針に従い、残る選択は以下の正式判定に基づく。これはコードの実装済みの保証ではなく、後続 PR が検査・試験・必要なレビューを満たすための契約である。

## 正式判定の入力・応答・決定の記録

2026-11-14（JST）、Codex Cloud から `POST https://api.typesafe.ai/v1/systemone`、モデル `jev-1.13.0` で実行。認証情報・リクエストヘッダーは記録しない。入力は候補と固定評価軸を含む JSON、応答は API が返した JSON 全体。1 回目で A〜F、2 回目で G を判定した。

### 1 回目: A〜F

入力:

```json
{
  "model": "jev-1.13.0",
  "state": "固定評価軸（優先順）: 1. Sigil の理念: 宣言効果と推論効果の完全一致を検査系が担保する。信頼基盤は小さく明示的で列挙可能にし、守れない層・二重の意味実装を無くす。2. 所有者の明示方針: ADR 0018 判断4は固定版PostgreSQLをCIで試験、判断6bはSCRAM-SHA-256のみ、平文の内部網、TLS/password/md5なし。既存言語のDBライブラリ・ORM・サーバー実装なし。新規ADRだけ起草し実装は後続、マージしない。3. 秘密保護、悪意のある応答と取消に対する資源上限、検査可能性。4. 小さいAPIと段階実装。\n状況: Issue #446、PostgreSQL protocol v3クライアントとプール。暗号sha256/hmac/pbkdf2/Secret/ct_eqとtask.suspend/epoll/スレッドは実装済み。既存TCPはaccept/read/writeだけ、効果net.serverでoutbound connectなし。乱数源もなし。既存db効果は定義のみで純粋なSigil関数が効果dbを宣言するだけでは完全一致を満たせない。最小の接続/乱数のOS境界追加を独立PRでレビューし、プロトコル/型/SCRAM/プールはSigilで単一実装・検査下に置く必要がある。認証/CIは既決で再判定しない。以下の各問いは未決で推奨A。候補を評価し選択してください。",
  "questions": {
    "Types": {
      "type": "choice",
      "criteria": {
        "A": "P1はbool/int2/int4/int8/text/varchar/byteaのみ。nullableはOption、OIDと長さ・範囲を検査。全てtext形式、未知OIDはUnsupportedTypeで黙って変換しない。float/numeric/json/date/uuid/array等は後続ADR。",
        "B": "全型を無型のStringで返す。NULL/型の意味は利用者に委ねる。",
        "C": "最初から全組込み型/バイナリ形式/配列/任意型の自動変換を実装。"
      }
    },
    "API": {
      "type": "choice",
      "criteria": {
        "A": "asyncキーワードは増やさず既存の中断モデル。所有するPgConnを&mutで一度に一操作、query(sql,typedParams,limits)を拡張queryプロトコルの単一文として実行、データ値はBind。同期ブロックAPI/多重化/自動再試行なし。",
        "B": "同期OSブロックAPIのみ。各DB操作がスレッドを止める。",
        "C": "共有接続で多重化とパイプライン、同期/非同期API双方を初期実装。"
      }
    },
    "Effects": {
      "type": "choice",
      "criteria": {
        "A": "初期APIは実際に推論できる既存効果を全て見せる。connectはnet.client,random,task.suspend、queryはnet.client,task.suspend、期限付き入口はclock,task.spawn等task.timeoutの効果も伝播、プールはtask.share等も伝播。trust none側でdbを名目だけに追加しない。db効果への集約は完全一致を保てる検査規則と別ADRなしに行わない。",
        "B": "DBの全操作をRust builtinで包んでdb効果だけにする。プロトコル/暗号/プールも信頼基盤に入れる。",
        "C": "trust noneの関数でnet.client/random等を隠し宣言をdbだけにする。検査の例外で通す。"
      }
    },
    "Trust": {
      "type": "choice",
      "criteria": {
        "A": "outbound専用の所有型とconnect/SO_ERROR境界、getrandom由来nonceの最小OS境界だけ追加。net.server型を再利用して効果を隠さない。Sigilプロトコルと暗号部品を評価器/nativeで共用、syscall許可表/unchecked差分は独立審査。DNS/TLS/FFIなし、IPv4数値アドレスを必須にする。",
        "B": "Rust/libpqドライバと乱数クレートを追加し独立実装。",
        "C": "nonceに時計やカウンタだけを使い、既存net.serverソケットAPIをDB効果に読み替える。"
      }
    },
    "Pool": {
      "type": "choice",
      "criteria": {
        "A": "所有するleaseで接続を排他貸出、容量/待機数/期限を上限化。ReadyForQuery Iのみ返却可能。ただしセッション汚染防止に返却前にDISCARD ALL完了も必要。transaction/失敗/取消/部分送信/同期不明/清掃失敗はclose、dropは待たず閉じる。暗黙ROLLBACKと自動再実行なし。",
        "B": "取消でもROLLBACKを非同期dropから送って全接続をプールへ戻す。",
        "C": "ReadyForQueryの状態やセッション変更を検査せず接続を再利用する。"
      }
    },
    "Bounds": {
      "type": "choice",
      "criteria": {
        "A": "初期は結果を上限付きで収集、message 1MiB/結果4MiB/10000行/256列、pool16接続・待機64、接続10秒/操作30秒/清掃5秒、PBKDF2 4096..100000。超過は型付きエラーと接続破棄。ストリーミング/COPY/LISTENは後続。",
        "B": "無上限の結果収集、サーバー指定反復回数にも制限しない。",
        "C": "初期からストリーム・COPY・LISTENと無制限のバックグラウンドタスクを提供。"
      }
    }
  }
}
```

応答:

```json
{
  "model": "jev-1.13.0",
  "answers": {
    "Types": {
      "type": "choice",
      "choice": "A",
      "confidence": 1.0,
      "probabilities": {
        "A": 1.0,
        "B": 0.0,
        "C": 0.0
      }
    },
    "API": {
      "type": "choice",
      "choice": "A",
      "confidence": 0.98,
      "probabilities": {
        "A": 0.99,
        "B": 0.01,
        "C": 0.0
      }
    },
    "Effects": {
      "type": "choice",
      "choice": "A",
      "confidence": 1.0,
      "probabilities": {
        "A": 1.0,
        "B": 0.0,
        "C": 0.0
      }
    },
    "Trust": {
      "type": "choice",
      "choice": "A",
      "confidence": 1.0,
      "probabilities": {
        "A": 1.0,
        "B": 0.0,
        "C": 0.0
      }
    },
    "Pool": {
      "type": "choice",
      "choice": "A",
      "confidence": 0.98,
      "probabilities": {
        "A": 0.99,
        "B": 0.01,
        "C": 0.0
      }
    },
    "Bounds": {
      "type": "choice",
      "choice": "A",
      "confidence": 1.0,
      "probabilities": {
        "A": 1.0,
        "B": 0.0,
        "C": 0.0
      }
    }
  },
  "usage": {
    "input_tokens": 2059,
    "output_tokens": 213
  }
}
```

### 2 回目: G

入力:

```json
{
  "model": "jev-1.13.0",
  "state": "固定評価軸（優先順）: 1. Sigil の理念: 宣言効果と推論効果の完全一致を検査系が担保する。信頼基盤は小さく明示的で列挙可能にし、守れない層・二重の意味実装を無くす。2. 所有者の明示方針: ADR 0018 判断4は固定版PostgreSQLをCIで試験、判断6bはSCRAM-SHA-256のみ、平文の内部網、TLS/password/md5なし。既存言語のDBライブラリ・ORM・サーバー実装なし。新規ADRだけ起草し実装は後続、マージしない。3. 秘密保護、悪意のある応答と取消に対する資源上限、検査可能性。4. 小さいAPIと段階実装。\n状況: Issue #446、PostgreSQL protocol v3クライアントとプール。暗号sha256/hmac/pbkdf2/Secret/ct_eqとtask.suspend/epoll/スレッドは実装済み。既存TCPはaccept/read/writeだけ、効果net.serverでoutbound connectなし。乱数源もなし。既存db効果は定義のみで純粋なSigil関数が効果dbを宣言するだけでは完全一致を満たせない。最小の接続/乱数のOS境界追加を独立PRでレビューし、プロトコル/型/SCRAM/プールはSigilで単一実装・検査下に置く必要がある。認証/CIは既決で再判定しない。以下の各問いは未決で推奨A。候補を評価し選択してください。\n追加状況: 上記6問は正式判定で全てA。SCRAMのnonce/署名を検査し不正応答は閉じるが、P1の文字列正規化範囲を確定する必要がある。短いASCIIパスワードもPBKDF2では利用可能。hmac_sha256の32バイト以上契約には導出した32バイト鍵だけを渡す。",
  "questions": {
    "SCRAMProfile": {
      "type": "choice",
      "criteria": {
        "A": "P1の資格情報はユーザー/DB名をNULなしUTF-8としてStartupに渡し、パスワードは印字可能ASCIIに限定し非対応は接続前にUnsupportedCredential。Unicode SASLprep完全実装を装わない。SCRAM-SHA-256のみ、PLUS/MD5/password/trustを拒否、nonceはOS暗号乱数24バイト、nonce前方一致と延長・必須属性重複・反復上限・server署名を厳密検査、server-final検証とAuthenticationOkとReadyForQuery後にのみ接続成功。後続ADRでUnicode資格情報拡張。",
        "B": "Unicodeパスワードを正規化せず全て送ってSCRAM完全対応と呼ぶ。",
        "C": "P1からSASLprepのUnicode全表とPLUS/TLSを実装する。"
      }
    }
  }
}
```

応答:

```json
{
  "model": "jev-1.13.0",
  "answers": {
    "SCRAMProfile": {
      "type": "choice",
      "choice": "A",
      "confidence": 1.0,
      "probabilities": {
        "A": 1.0,
        "B": 0.0,
        "C": 0.0
      }
    }
  },
  "usage": {
    "input_tokens": 1160,
    "output_tokens": 41
  }
}
```

### 決定と根拠

全問で選択された A を採用した。A〜F の具体化は決定 2〜6、G は決定 1 に対応する。実効果を隠さず、低水準の差分だけを列挙し、通信・認証・返却の状態を小さな検査可能な範囲に限定できる。代案は無型化・過大な初期範囲・信頼基盤への全体の移動・検査例外・不確かな再利用を招く。最高確率と次点の差は全問 0.98 以上で、近接による所有者への追加判断依頼は不要とした。所有者の既決事項を変更していない。


### 3 回目: 6-5d の所有移動の先行契約（2026-11-15 JST）

固定評価軸で `Option.take`、明示 close、接続消費型 query、契約を提案せず停止する案を比較した。A を採用する。次点は 0.00 で近接せず、所有者の「契約だけの独立 PR を作成し停止」に従う。判定は実装やマージの承認ではない。

入力:

```json
{
  "model": "jev-1.13.0",
  "state": "固定評価軸（優先順）: 1. Sigilの理念: 宣言効果と推論効果の完全一致、所有権と排他的借用で二重close・漏れ・再利用を防ぐ。検査例外や言語ルールの黙示的緩和を作らず、信頼基盤を最小で明示・列挙可能にする。2. 所有者の明示方針: Issue #492はADR0034の単一文query実装だけ、契約変更が必要ならその変更のみ先に独立PRへ分離してIssueへコメントして停止、merge禁止、src/limits.rsおよび.github/workflows変更禁止。3. 既存ADR0031/0034のfd所有値の通常破棄で一度だけclose、timeout時に待機登録を解除してから破棄、PgConnは複製・共有不可、一接続一操作、上位はtrust noneの単一Sigil実装、評価器/native同値を維持する。4. 最小API・段階的な検証可能性。\n状況: 最新main 570c630e、6-5cマージ済み。PgConn.streamは所有するTcpClient。queryは&mut PgConnで一操作30秒、送信後の同期不明/timeoutは即時に閉じる必要がある。PgConn.streamをOption<TcpClient>にして失敗時None代入する案を実際に検査したが、Sigilのmatch &mutは禁止（MatchBorrowForm）、match c.streamは&TcpClientになり送受信に必要な&mut TcpClientへ借りられない（BorrowMutOfImmutable）。Option.take/replace、List.get_mut/popは公開表に存在しない。return &fieldは禁止だがList.getの借用返却は使えるため結果アクセサは解決済み。現在の所有モデルのままOptionから所有TcpClientを取り出す原始APIが不足。query実装差分は退避して停止済み。この判定では契約追補だけを独立ADR PRとし本体実装を混ぜない。\n候補Aの契約: Core層Option<T>.take(self:&mut Option<T>)->Option<T>, 型パラメータTに追加性質制約なし、intentは所有値を取り出し元をNoneへ置換、requires none/ensures none/effects none、一つの中断しない操作、Some(v)ならvの所有を戻り値へ移し元None、NoneならNone、clone/共有/破棄/ユーザーコールバック/OS I/Oを発生させない。既存の排他的借用ルールを適用し中身の借用が生きていれば拒否、戻り値は所有値で入力からの借用を持たない。下位実装では評価器/nativeとも移動とNone初期化を対応させ、戻り値drop/取消/異常停止でvを一度だけ破棄する。queryはtakeしたストリームをtimeout子が所有し、成功または文エラー後ReadyForQuery確認時だけ接続へ戻す。timeout/同期不明は子の所有値破棄で閉じる。現PRは未実装の契約だけ、実装と正負テスト完了後に#492再開。",
  "questions": {
    "OwnershipExtraction": {
      "type": "choice",
      "criteria": {
        "A": "Option.takeの最小汎用所有移動APIをADR0034へ契約追補し独立PRにする。既存fd破棄契約と&mut queryを維持し、検査例外なし。実装は次段、#492をブロックして停止する。",
        "B": "TcpClient.close(&mut self)を追加しfd=-1で無効化。既存の破棄だけでcloseする契約を変更し、評価器/nativeの負fd破棄ガードと閉じた値の全操作契約を増やす。独立ADRで先に決める。",
        "C": "queryの公開APIを接続消費型へ変更し接続と結果を一緒に戻す。既存責務表の&mut queryから変え、文エラー時の接続返却も新しい戻り値で表す。独立ADRで先に決める。",
        "D": "不足を報告して停止するだけにし、所有移動の最小契約提案も作らない。"
      }
    }
  }
}
```

応答:

```json
{
  "model": "jev-1.13.0",
  "answers": {
    "OwnershipExtraction": {
      "type": "choice",
      "choice": "A",
      "confidence": 1.0,
      "probabilities": {
        "A": 1.0,
        "B": 0.0,
        "C": 0.0,
        "D": 0.0
      }
    }
  },
  "usage": {
    "input_tokens": 1540,
    "output_tokens": 51
  }
}
```

### 4 回目: 6-5e の容量枠の先行契約（2026-11-15 JST）

固定評価軸で最小の容量持ち手・汎用 Drop・プール全体の builtin 化・既存の持ち手の契約変更を比較した。A を採用し、次点は 0.00 で近接なし。これは契約追補の提案であり、実装・マージの承認ではない。Issue #499 の指示に従い、本契約だけの独立 PR を作成して停止する。

入力:

```json
{
  "model": "jev-1.13.0",
  "state": "固定評価軸（優先順）: 1. Sigilの理念: 宣言効果と推論効果の完全一致、所有権による二重解放・漏れの防止、信頼基盤を小さく明示・列挙可能にする。2. 所有者方針: Issue #499はADR0034決定5・6のpool/leaseだけ。契約変更が必要ならその変更だけ独立PRにしてIssueへ日本語でコメントし停止、merge禁止、workflow/limits変更禁止。3. dropは待機・通信・非同期清掃なし。取消とルート異常停止でもfd/接続枠/待機枠を回収し他ルートへ壊れた接続を貸さない。4. 上位protocol/poolはtrust noneの単一Sigil実装を評価器/nativeで共用。\n状況: main6e9c796、6-5d実装済み。公開APIはLock.acquireとAtomic.load/storeとchannel.send/recv。ユーザー定義の破棄フックはない。カウンタを増やした後の取消では減算コードを実行できない。LockGuardをpermit代わりに保持するとtimeout取消でもlockが壊れ（src/ir_eval/sched.rs settle_locks、cancel経路）、他ルートへ枠を再利用できない。LockGuardはSendableでもない。RootSlotは既存のdrop回収だがRootGroupの範囲に縛られ、構造体フィールド/タスク境界で使えず上限付き共有poolに流用できない。\n候補A契約: Core層Capacity.new(limit:Int)->Option<Capacity>、1..4096以外None、effects none。Capacity.try_acquire(self:&Capacity)->Option<CapacityPermit>、effects task.share、中断なし、空きがあれば1枠を所有するpermit、なければNone。CapacityはSendable/Shareable/Cloneable、cloneは同じ実体。PermitはSendableのみで複製/共有不可。permitの通常drop/取消/異常停止は対応する1枠をちょうど一度返し、ユーザーコード/待機/通信/確保なし、Lockの破損状態を変更しない。permitが生きる間容量実体も生存し、容量の最後の持ち手drop後も安全。検査例外なし。poolは接続用/待機用の独立Capacityを持ち、idle接続/接続中/lease/清掃が接続permitを持ち、待機は待機permitを持つ。共有接続リストは別Lockで保護し壊れたらLockBrokenを返す。待機方法や公平性は新契約で保証せず既存task.timeout/yield等で実装する。今回PRは未実装の契約文書だけ、API表/SIR/評価器/nativeへの実装と正負テストは後続。",
  "questions": {
    "CapacityOwnership": {
      "type": "choice",
      "criteria": {
        "A": "汎用のCapacity/CapacityPermitの最小契約をADR0034へ追補して独立PRで停止。drop回収だけを信頼基盤に追加、pool本体はSigil。",
        "B": "汎用ユーザー定義Dropを新規導入。効果/中断/異常停止の言語契約と全破棄経路を変更してpoolの減算を呼ぶ。",
        "C": "pool全体をRust builtinへ移しfd所有/清掃/期限も二重実装する。",
        "D": "RootSlot/LockGuardの範囲・Sendable・poison契約をpoolのため変更する。"
      }
    }
  }
}
```

応答:

```json
{
  "model": "jev-1.13.0",
  "answers": {
    "CapacityOwnership": {
      "type": "choice",
      "choice": "A",
      "confidence": 1.0,
      "probabilities": {
        "A": 1.0,
        "B": 0.0,
        "C": 0.0,
        "D": 0.0
      }
    }
  },
  "usage": {
    "input_tokens": 1338,
    "output_tokens": 51
  }
}
```

## 補足 A: 段階 6-5 完了記録（6-5g、2026-11-15 JST）

段階 6-5（PostgreSQL クライアント）の各段（6-5a〜6-5g）の実装および検証状況を記録する。本節に統合成果、ADR 0020 の関門確認結果（G2 の未完了項目を含む）、信頼基盤の増分と残存制限、`sigil spec` の実効果、`native-report` の結果、および後続（6-6 認証・7-1 総合サービス）への引き継ぎ事項（効果境界の整合等）を記録する。

### A-1. 6-5a〜6-5g の実装成果一覧

| 段 | Issue / PR | 成果と検証 |
|---|---|---|
| **6-5a** | Issue #462 / PR #469 | outbound `net.connect`、fd を所有する `TcpClient` 型、OS 暗号乱数境界（Linux `getrandom`）。`tests/pg_socket_boundary.rs` |
| **6-5b** | Issue #463 / PR #466 | PostgreSQL protocol v3 のメッセージ符号化・復号（`std.pg` の純粋部）。`tests/pg_protocol_463.rs` |
| **6-5c** | Issue #473 / PR #481 | StartupMessage・SCRAM-SHA-256 認証（RFC 7677）、`Option.take` 先行契約。`tests/pg_startup_473.rs`, `tests/pg_scram_473.rs` |
| **6-5d** | Issue #492 / PR #498 | 単一文クエリ実行（Parse/Bind/Describe/Execute/Sync）、型変換（Bool, Int2/4/8, Text, Varchar, Bytea, NULL）、文エラー後の ReadyForQuery 同期維持、結果上限・時間切れ。`tests/pg_query_492.rs` |
| **6-5e** | Issue #499 / PR #506 | 接続プール（`PgPool`）、排他借出（`PgLease`）、`Capacity` / `CapacityPermit` による枠管理、`DISCARD ALL` によるアイドル復帰清掃、異常停止・タイムアウト時の安全な破棄。`tests/pg_pool_499.rs` |
| **6-5f** | Issue #510 / PR #513 | 実 PostgreSQL（`postgres:17.6-bookworm` 固定イメージ・隔離網・使い捨て資格情報）を用いた CI 照合試験。`tests/pg_live_510.rs`, `.github/workflows/postgres.yml`, `docs/POSTGRES_CI.md` |
| **6-5g** | Issue #519 / PR #520（完了記録）・後続PR（サンプル・結合試験） | 6-5a〜6-5f の統合試験（`tests/pg_integration_6_5g.rs`）、最小サンプル（`examples/13-postgres-client/`）、ADR 0020 関門確認、完了記録。 |

### A-2. ADR 0020 の関門確認結果

ADR 0020 決定 3 の関門（G1・G2・G3）に照らして 6-5 の状況を確認した。

1. **G1（脅威と対策の確認）**:
   - 入力: protocol v3 のフレーム長上限（1MiB）、深さ・列数・行数上限（`with_result_bounds`）、NUL 終端・UTF-8 検査を実装。SQL は Parse/Bind でパラメータ分離しインジェクションを防止。
   - 認証: SCRAM-SHA-256 のみ（平文・内部網限定）。反復回数は 4096〜100000 に制限。ServerSignature・ClientProof は定数時間照合（`ct_eq`）で検証。
   - 秘密: パスワードは `Secret` 型で保護し Displayable 非実装、破棄時にゼロクリア。エラーメッセージ（SQLSTATE のみ）やログに秘密・生 SQL・パラメータ値を含めない。
   - 資源: fd 所有型（`TcpClient`）と `CapacityPermit` による二重 close / 資源漏洩防止。各種タイムアウト（connect 5s/10s, query 30s, cleanup 5s, acquire 30s）および接続数・待機数上限を適用。
2. **G2（段階の完了確認）**:
   - 決定 1 の検査: 定数時間照合、秘密の非表示、SQLSTATE・固定エラー分類のみのエラー応答を `tests/pg_query_492.rs` 等で確認済み。
   - 決定 2 の対象の追加と短い実行:
     - PostgreSQL サーバー通信文の解釈（`fuzz_pg_backend`）: `tests/pg_protocol_463.rs` の `short_fuzz_fragmentation` によりフレーム分割・変異・任意バイト列に対する短いファジング実行を確認済み。
     - SCRAM 通信文（`server-first`・`server-final`）の解釈（`fuzz_scram`）: `tests/pg_scram_473.rs` において RFC 7677 固定テストベクトル、フォーマットおよび境界値・異常値の検査は確認されているが、**ADR 0020 決定 2 が要求する SCRAM 通信文のファジング対象（`fuzz_scram`）の追加と短い実行は未実施**。このため G2 のファジング関門については SCRAM 解釈が**未完了項目（残存課題）**として残る（公開前関門 G3 までに実施が必要）。
   - 決定 4 の上限のテスト: 行数上限・バイト数上限（`with_result_bounds`）、接続数・待機数上限（`with_capacity`）、各種タイムアウト（`with_timeout`, `with_timeouts`）を検証済み。
3. **G3（公開前レビューの確認事項）**:
   - 本ドライバは内部網（サービスと同一ネットワーク）専用であり、平文通信前提のためインターネット等への外部直接接続は不可。

### A-3. 信頼基盤の増分と残存制限

1. **信頼基盤の増分**:
   - outbound `net.connect`（非ブロッキングソケット、SO_ERROR による完了確認、fd 所有型 `TcpClient`、`sigil_rt_net_close` シム）
   - OS 暗号乱数境界（Linux x86-64 `getrandom`、`random.bytes`）
   - `Option.take`（所有権移動の最小汎用契約）
   - `Capacity` / `CapacityPermit`（上限付き共有資源の排他枠管理と drop 時の自動返却）
   - 上位のプロトコル解釈・型変換・SCRAM 認証・プール管理（`std.pg`, `std.pg_scram`）はすべて `trust none` の Sigil 実装で、`unchecked` や `raw.*` を含まない。
2. **残存制限**:
   - 通信: 平文通信のみ（TLS、SCRAM-SHA-256-PLUS 非対応）。DB はサービスと同じ内部網に配置する。
   - 認証: SCRAM-SHA-256 のみ（password, md5 非対応）。
   - クエリ: 単一文クエリのみ（prepared statement の外部公開ハンドル、pipeline、ストリーミング、COPY、LISTEN/NOTIFY 非対応）。
   - 運用: ORM、スキーマ移行、レプリケーション、自動リトライ、CancelRequest は非対応。
   - 評価器性能: 評価器での PBKDF2 4096 反復は計算時間を要するため、実接続結合テストでは `fixture()` またはネイティブ実行による検証を基本とする（Issue #484）。
   - 関門・効果境界: G2 関門における SCRAM 通信文のファジング（`fuzz_scram`）は未実施（A-2 参照）。Web ハンドラ（`WEB_CALLBACKS`）の効果上限 `D` と `std.pg` の必要効果（`net.client`）の境界整合は未解決（A-6 参照）。

### A-4. `sigil spec` の実効果

`sigil spec --std` の出力のとおり、`std.pg` および `std.pg_scram` の公開 API は名目上の `db` 単独への集約を行わず、実際の実効果（`net.client, random, clock, task`）を宣言し、推論効果と完全一致している。

- `pg.config(host: String, port: Int, user: String, database: String, password: Secret) -> Result<PgConfig, PgError>`: `effects none`
- `pg.connect(config: PgConfig, limits: &PgConnectLimits) -> Result<PgConn, PgError>`: `effects clock, net.client, random, task.spawn, task.suspend`
- `PgConn.query(self: &mut PgConn, sql: &String, params: &List<PgParam>, limits: &PgQueryLimits) -> Result<PgResult, PgError>`: `effects clock, net.client, task.spawn, task.suspend`
- `pg.pool(config: PgConfig, limits: &PgPoolLimits) -> Result<PgPool, PgError>`: `effects none`
- `PgPool.acquire(self: &PgPool) -> Result<PgLease, PgError>`: `effects clock, net.client, random, task`
- `PgLease.query(self: &mut PgLease, sql: &String, params: &List<PgParam>, limits: &PgQueryLimits) -> Result<PgResult, PgError>`: `effects clock, net.client, task.spawn, task.suspend`
- `PgLease.release(self: PgLease) -> Result<Bool, PgError>`: `effects clock, net.client, task`

### A-5. native-report の結果

`scripts/native-report.sh` による評価器とネイティブ実行ファイルの突き合わせ結果は以下のとおり基準を満たしている。

```
== 突き合わせ / 飛ばし（理由別） ==
突き合わせ 445 件（下限 400）
飛ばし 9 件（上限 10。仕様上ビルドで止める入口引数 0 件は上限の対象外）
      1  コマンドラインで書けない引数
      1  コマンドラインで書けない引数の型
      2  スタックの枯渇（実行ファイルでは枯渇しない）
      5  停止でない失敗
```

### A-6. P1 サービスへの接続と引き継ぎ事項

1. **フレームワーク（段階 6-4）との結合と効果境界の課題**:
   - `PgPool` 型自体は `Cloneable` / `Sendable` / `Shareable` であり、Web サーバーの起動時に初期化して `SyncShared` やクロージャを通じて各接続ルートへ共有可能な設計である。
   - しかし、`std.web` のハンドラ・フック・認証検証器の効果上限 `D`（`src/stdlib.rs:145-158` の `WEB_CALLBACKS`）は `clock, console, db, env, random, task` のみを許容しており、`std.pg` の公開操作（`PgPool.acquire`, `PgLease.query`, `PgLease.release`）が必要とする `net.client` は含まれない（`src/effects.rs` において `db` と `net.client` は独立した別カテゴリ）。
   - そのため、現行の型・効果検査のもとでは要求ハンドラ内から `PgPool.acquire()` や `PgLease.query()` を直接呼び出すと効果検査エラーとなり、そのままではサービス実装へ引き継げない。
   - **未解決の引き継ぎ事項（効果境界の整合）**: 要求ハンドラから PostgreSQL クライアントを呼び出せるようにするための効果境界の整合（`WEB_CALLBACKS` の許容効果に `net.client` を追加するか、`std.pg` 側で `db` 効果へ集約・抽象化するか、あるいはミドルウェア／アダプタ層で効果境界を変換・吸収するか）は未解決であり、後続の段階（6-6 認証・7-1 総合サービス）への引き継ぎ課題とする。
2. **後続（6-6 認証・7-1 総合サービス）への引き継ぎ**:
   - DB 接続情報（ホスト・ポート・ユーザー・DB名・パスワード）は `env.get`（`effects env`）で取得し、`Secret.from_bytes` で安全に包んで `pg.config` へ渡す。
   - 終了シグナル（`net.shutdown_signal()`）受信時は、`task.roots_grace` で Web 要求のドレインが完了した後に、プールの接続を破棄してプロセスを正常終了できる。
