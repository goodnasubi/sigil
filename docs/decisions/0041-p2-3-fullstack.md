# 0041: P2-3 フルスタック（ブラウザ／サーバー分離・型付き通信・静的配信）

- **状態**: 承認（[PR #563](https://github.com/goodnasubi/sigil/pull/563#issuecomment-6927299114) は別系統の Codex Cloud によるレビュー承認を経てマージ。起草時の typesafe-ai 正式判定を本文に記録）
- **日付**: 2026-11-17（JST）
- **対象**: [Issue #561](https://github.com/goodnasubi/sigil/issues/561)、レーン E
- **置き換え・補足された記録**: [ADR 0090](0090-ide-client-spec-view.md)（決定 2）。本文は当時の記録として直さない。有効な決定は後の ADR に従う

## 背景

[ADR 0038](0038-p2-scope.md) の三番目の段 P2-3 を、[ADR 0039](0039-p2-1-javascript-output.md) の JavaScript 出力、[ADR 0040](0040-p2-2-ui-model.md) の UI 記述モデル、および P1 のネイティブサーバー基盤（[ADR 0032](0032-p1-http-server.md)・[ADR 0033](0033-p1-framework.md)・[ADR 0037](0037-p1-authentication.md)）の上に具体化する。AI が実装し、人間が仕様だけをレビューする原則（[ADR 0001](0001-vision-and-scope.md)）に従い、ブラウザ／サーバーの境界、型付き要求応答、静的資産配信、および安全保護の規則を明確にする。

起草の基準は `main` の `8c00f60`。0041 は main のファイル・索引およびオープン PR で未使用であることを確認した。本 PR は本 ADR の新規作成と索引追加のみを行う。以下は将来の実装に向けた決定であり、現行の処理系や `sigil spec` に追加された機能を記述するものではない。

## 選択肢と決定

| 判断 | 採用する案 | 他案を採用しない理由 |
|---|---|---|
| プロジェクト構造 | 一つのプロジェクトで `targets browser`／`server`／`bare` を静的検査で厳格分離 | 実行時の動的分岐や環境変数による分離は配信物へのサーバーコード混入を招く。別リポジトリ分割は型と契約の二重管理を生む |
| 通信プロトコル | 同一オリジン HTTP/1.1 の型付き要求応答（POST/GET）。JSON・篩型・上限による境界検証 | 初版から双方向 WebSocket・汎用 RPC・SSR・hydration を必須にすると範囲が過大になり検証が困難になる |
| 静的資産配信 | P1 のネイティブ出力（`std.http`／`std.web`）が HTML／JS をパストラバーサル防止・安全ヘッダ付きで同一オリジン配信 | 外部サーバー（Nginx 等）や Node.js 配信を前提にすると配布単位が単一コンテナで完結せず P1 成果物を生かせない |
| 安全境界 | 受信データは一切信頼せず入口でサイズ・深さ・型・篩型を検査。不正・認証失敗・上限超過は固定エラーで即時拒否。サーバー秘密を配信物から排除 | クライアント側の Sigil UI 検証を信用してサーバー検証を省略すると境界防御が崩れる。診断なしの TCP 切断のみでは原因調査ができない |
| UI との接続 | UI の `update` は純粋に保ち、クライアントプログラムの効果フック（`effect`）から明示的に非同期 HTTP 要求（`client.fetch`／`client.fetch_auth`）を発行し、完了時に結果イベント `E` を UI ループへ送る | `view` 内で直接非同期待機を行うと純粋関数と再描画の規律が崩れる。大域可変変数によるポーリングは効果と所有権を追えなくする |

正式判定の確率は設計の正しさの証明ではない。採用理由は、既存 ADR の型・効果・所有権の規律を維持し、ブラウザ配信物への秘密漏洩を防ぎ、単一コンテナで検証可能な最小のフルスタックを成立させることにある。

## 決定 1: プロジェクト構造と targets による静的境界

一つのプロジェクト内でブラウザコード・サーバーコード・共有コードを記述し、コンパイラが静的に出力先と権限を分離する。

### ターゲットの役割分担

1. `targets bare`（共有コード）:
   - ブラウザとサーバーの双方が依存できる純粋な共通部品。
   - 要求・応答のデータ構造（DTO）、篩型定義、純粋なバリデーション関数、共有ドメインロジック。
   - I/O 効果（`fs.*`, `net.*`, `env`, `dom` 等）を持つ関数、サーバー専用の秘密型、ホスト資源型を含めてはならない。
2. `targets browser`（クライアントコード）:
   - ブラウザ上で実行されるコード。[ADR 0039](0039-p2-1-javascript-output.md) の JS 出力器により `.mjs` にコンパイルされる。
   - [ADR 0040](0040-p2-2-ui-model.md) の UI 定義（`UiNode`, `UiProgram` 等）、クライアント状態、UI 更新ロジック、クライアント通信呼び出し。
   - 許可される効果は `none`、`console`、`dom`、および本 ADR で導入する `net.client` のみ。
3. `targets server`（サーバーコード）:
   - サーバー環境（Linux x86_64）で実行されるコード。P1 のネイティブコンパイラにより単一の ELF バイナリにコンパイルされる。
   - HTTP 要求ハンドラ、ルーティング、DB 接続（`std.db.postgres`）、設定読込（`env`）、認証鍵の管理（`Secret`）、静的資産配信。
   - サーバー専用効果（`fs.*`, `net.server`, `env`, `clock`, `task.*` 等）を使用できる。

### 静的境界の強制と秘密漏洩防止

コンパイラはブラウザ向け成果物の生成前に次の検証を走査し、違反時は生成を即時拒否する。

- **依存閉包の検査**: `targets browser` のモジュールまたはその入口から参照されるすべての依存関係において、`targets server` のモジュールへの直接・間接の依存（`use`）を一切禁止する。
- **効果の隔離**: サーバー専用効果（`fs.*`, `net.server`, `env` 等）を要求する関数がブラウザ向け成果物に含まれていないことを検査する。
- **秘密値の混入排除**: [ADR 0024](0024-crypto-primitives.md) の `Secret<T>` や [ADR 0037](0037-p1-authentication.md) の認証鍵（`SIGIL_AUTH_HMAC_KEY_HEX`）、データベース接続情報等、サーバー専用の環境設定・型がブラウザ成果物に埋め込まれないことを静的に保証する。ビルド出力時にも生成された `.mjs` を走査し、混入を検知した場合はビルドを失敗させる。

## 決定 2: 型付き要求応答と同一オリジン HTTP

ブラウザとサーバー間の通信は、同一オリジン（同一のホスト・ポート）に対する HTTP/1.1 を用いる。通常のローカル関数呼び出しに偽装せず、通信の失敗可能性と効果を型で明示する。

### エンドポイントの宣言

通信は共有コード（`targets bare`）で定義された型付きエンドポイントを介して行う。

```sigil
enum HttpMethod {
  Get,
  Post,
}

struct Endpoint<Req, Resp> {
  path: String,
  method: HttpMethod,
}
```

- `Req` および `Resp` は共有モジュールで定義された所有型とする。借用、関数型、およびホスト資源型（`UiMount`, `TcpConn` 等）を含めてはならない。
- ネットワーク越しに関数ポインタやクロージャを送信する「任意の RPC」は初版に含めない。
- 双方向通信（WebSocket）、サーバーサイドレンダリング（SSR）、およびクライアント hydration は P2-3 の範囲外とし、P2 の初版では扱わない。

### 通信形式と境界検証

- ワイヤフォーマットは厳格な JSON（RFC 8259）に固定する。
- 受信データは構造体へ復元する前に次の上限を検査する:
  - リクエストヘッダ総長: 上限 8 KiB（ADR 0032 準拠）。
  - リクエスト本文サイズ: エンドポイントごとの上限（既定は 64 KiB、最大でも 1 MiB を超えない）。
  - JSON ネストの深さ: 上限 128（ADR 0033 準拠）。
- 復元されたデータに対して篩型の検査（`T.check(...)`）を実行し、静的な表明と実行時契約の整合性を保証する。

## 決定 3: 境界の検証と安全保護（Fail-Closed）

「クライアント側の Sigil UI で入力検証されている」ことを前提とせず、サーバー境界ではすべての要求を受信時に再検証する。

### サーバー境界での検証パイプライン

1. **トランスポート・ヘッダ検査**:
   - 不正な HTTP 構文、過大ヘッダ、不正な Content-Length は [ADR 0032](0032-p1-http-server.md) に従い即座に 400 Bad Request または接続切断（`abort_conn`）とする。
2. **ルーティング**:
   - 登録されていないパス・未許可のメソッドに対する要求は即座に 404 Not Found または 405 Method Not Allowed を返す。
3. **認証検査**:
   - 認証が必要なエンドポイントでは、[ADR 0037](0037-p1-authentication.md) の HMAC ベアラートークン（`Authorization: Bearer sigil1.<payload>.<tag>`）を検証する。
   - 形式不正、署名不一致、期限切れ（`now >= exp`）、対象外の audience はすべて一律で固定の 401 Unauthorized（`WWW-Authenticate: Bearer`）とし、失敗の内部理由や秘密情報を応答に含めない。
4. **入力検証**:
   - JSON の解釈失敗、深さ超過は 400 Bad Request。
   - スキーマ不一致、未定義フィールドの存在、篩型（`T.check`）の失敗は 422 Unprocessable Content を返す。
5. **応答の保護**:
   - 正常応答（200 OK）には `Content-Type: application/json; charset=utf-8`、`X-Content-Type-Options: nosniff`、`Cache-Control: no-store` を付与する。
   - 内部エラー（DB 接続失敗等）は 500 Internal Server Error とし、スタックトレースや内部エラーメッセージをクライアントへ返さない。

## 決定 4: 静的資産配信と P1 ネイティブサーバー

サーバーは外部の配信サーバー（Nginx 等）や Node.js を介さず、P1 ネイティブバイナリ自身が静的資産を同一オリジンで配信する。

### 静的配信の規則

- **配信対象**: ビルド時に生成されたブラウザ成果物（HTML、JS、CSS、SVG 等）。
- **パストラバーサルの完全遮断**:
  - 要求パスに `..`、空セグメント、ヌルバイト（`%00`）、またはパーセント符号化された制御文字が含まれる場合は即座に 400 Bad Request または 404 Not Found として拒否する。
  - 静的資産ディレクトリの外への脱出を静的・動的に完全に防止する。
- **MIME タイプとセキュリティヘッダ**:
  - `.html`: `text/html; charset=utf-8`
  - `.mjs` / `.js`: `text/javascript; charset=utf-8`
  - `.css`: `text/css; charset=utf-8`
  - `.svg`: `image/svg+xml`
  - 全静的応答に `X-Content-Type-Options: nosniff` および `Content-Security-Policy: default-src 'self'; script-src 'self'; style-src 'self'; object-src 'none';` を付与し、XSS や外部リソース読み込みを制限する。
  - （追記。Issue #913）Wasm 出力（ADR 0042）を使うアプリに限る例外として、`.wasm` の MIME タイプと HTML 応答の CSP を、末尾の「補足: 静的配信の CSP と `.wasm`（P2-4 との接続）」で定める。上の規則は、Wasm を使わないアプリでは変わらない。

## 決定 5: 構文・型・標準操作・ABI・ホスト呼び出しの許可一覧

[ADR 0039](0039-p2-1-javascript-output.md) および [ADR 0040](0040-p2-2-ui-model.md) と同じ形式で、P2-3 の初版に含まれる構文・型・標準操作を列挙する。

### 構文と型の許可一覧

| 区分 | 初版に含むもの |
|---|---|
| 宣言 | `module`・`targets`（`browser`／`server`／`bare`）・`use`・公開範囲、関数仕様四節、構造体・列挙型・組、総称型／総称関数、篩型、トレイトと静的解決 |
| クライアント通信型 | `Endpoint<Req, Resp>`、`HttpMethod`、`ClientError`（`NetworkError`／`StatusError(Int)`／`DecodeError`／`InvalidToken` を含む閉じた列挙型） |
| サーバー通信型 | `Route`、`Router`、`HttpRequest`、`HttpResponse`、`AppError`、`AuthIdentity`（ADR 0033 / 0037 準拠） |
| UI 統合 | [ADR 0040](0040-p2-2-ui-model.md) の全 UI 型（`UiNode`, `UiAttr`, `UiTag`, `UiRoot`, `UiMount`, `UiProgram` 等）、フルスタック用クライアントプログラム `ClientProgram<M, E>` |
| 効果 | ブラウザ: `none`, `console`, `dom`, `net.client`。サーバー: `net.server`, `fs.*`, `env`, `clock`, `task.*`, `crypto.*`, `db` |

### 標準操作の許可一覧

#### クライアント側（`std.web.client`、関数の公開名前空間は `client`）

ブラウザ側での非同期 HTTP 要求は、UI の宣言的更新モデルを崩さないよう、純粋な `UiProgram` と効果実行フックを統合した `ClientProgram` および明示的なディスパッチとして提供する。

| 操作 | シグネチャ | 効果・条件 |
|---|---|---|
| 型付き要求 | `client.fetch<Req, Resp, E>(endpoint: &Endpoint<Req, Resp>, req: Req, to_event: fn(Result<Resp, ClientError>) -> E) -> Unit` | `net.client`。非同期公開要求を発行し、完了時に生成したイベント `E` を所有されたマウントのイベントキューへ非同期に投入する |
| 認証付き要求 | `client.fetch_auth<Req, Resp, E>(endpoint: &Endpoint<Req, Resp>, token: &String, req: Req, to_event: fn(Result<Resp, ClientError>) -> E) -> Unit` | `net.client`。`Authorization: Bearer <token>` ヘッダを付与して非同期要求を発行し、完了時に生成したイベント `E` をイベントキューへ投入する。空トークンや不正形式は通信前に `ClientError.InvalidToken` として即時還元 |
| エンドポイント構築 | `client.endpoint<Req, Resp>(path: String, method: HttpMethod) -> Endpoint<Req, Resp>` | `none`。パスとメソッドを束ねる |
| クライアント起動 | `client.mount<M, E>(root: UiRoot, model: M, program: ClientProgram<M, E>) -> Result<UiMount, UiError>` | `dom`。UI プログラムと効果フックを接続して実行を開始する |

##### クライアント側 UI 実行モデルと接続点

ADR 0040 の `UiProgram.update`（`effects none`、戻り値 `Unit`）の純粋性を損なわずに、UI 操作から非同期通信（`net.client`）を開始するため、UI 定義と効果フックを束ねる構造体 `ClientProgram<M, E>` を定義する。

```sigil
struct ClientProgram<M, E> {
  program: UiProgram<M, E>,
  effect: fn(&M, E) -> Unit effects net.client, console,
}
```

1. **イベント駆動の実行サイクル**:
   - UI 操作（ボタンクリックやフォーム送信）または通信完了通知によりイベント `event: E` が発生する。
   - **更新段階（純粋）**: `program.program.update(&mut model, event)`（`effects none`）を実行し、モデル状態を更新する。
   - **描画段階（純粋）**: `program.program.view(&model)`（`effects none`）により仮想木を構築し、DOM 差分を同期反映する。
   - **効果段階（副作用実行）**: 更新後の最新状態 `&model` と発生イベント `event` を引数に `program.effect(&model, event)`（`effects net.client, console`）を実行する。
2. **明示的な通信要求の発行**:
   - `effect` 関数内の分岐（`match event` 等）において、明示的な効果呼び出し文として `client.fetch` または `client.fetch_auth` を呼び出す。
   - 認証が必要なエンドポイント（サーバー側の `server.handle_auth`）に対しては、モデル内に保持された認証トークン `&model.token` を渡して `client.fetch_auth` を呼び出す。これにより [ADR 0037](0037-p1-authentication.md) が要求する `Authorization: Bearer <token>` ヘッダが確実に付与される。
3. **通信結果の UI 還元**:
   - `to_event` 関数（`fn(Result<Resp, ClientError>) -> E effects none`）は結果を UI イベント型 `E` へ変換する純粋関数である。
   - 通信が完了（または通信エラー・401 等の HTTP エラーが発生）すると、`to_event` が実行され、生成されたイベント `E` がマウントのキューへ非同期に投入されて次の実行サイクルが開始される。
   - 通信結果イベントに対する `effect` は何もしない（空文）ため、効果ループは安全に停止する。

#### サーバー側（`std.web.server`、関数の公開名前空間は `server`）

| 操作 | シグネチャ | 効果・条件 |
|---|---|---|
| ルーター生成 | `server.router() -> Router` | `none`。空のルーターを作成 |
| ハンドラ登録 | `server.handle<Req, Resp>(router: &mut Router, ep: Endpoint<Req, Resp>, handler: fn(Req) -> Result<Resp, AppError>) -> Unit` | `none`。型付きハンドラを登録 |
| 認証付き登録 | `server.handle_auth<Req, Resp>(router: &mut Router, ep: Endpoint<Req, Resp>, handler: fn(Req, AuthIdentity) -> Result<Resp, AppError>) -> Unit` | `none`。Bearer 検証成功時のみハンドラを実行 |
| 静的配信登録 | `server.static_dir(router: &mut Router, url_prefix: String, fs_path: String) -> Unit` | `none`。静的アセットディレクトリを紐付け |
| サーバー起動 | `server.serve(router: Router, port: Int) -> Result<Unit, ServerError>` | `net.server, clock, task.spawn, task.suspend, fs.read, env`。P1 ネイティブサーバーを起動 |

### 値・文字列の ABI と破棄

1. **数値と文字列**:
   - ブラウザ側: [ADR 0039](0039-p2-1-javascript-output.md) 決定 2 に従い、`Int` は `BigInt`、`Float` は `Number`、`String` は UTF-8 不変文字列として扱う。
   - サーバー側: x86_64 ネイティブ ABI（64bit 符号付き整数、IEEE 754 倍精度浮動小数、連続バイト列）。
   - 通信境界: JSON への直列化において、数値は RFC 8259 の数値範囲を遵守し、`Int` の絶対値が 2^53 - 1 を超える場合は文字列形式または範囲外エラーとする。
2. **所有値の破棄**:
   - ブラウザ側: 要求完了時およびイベントディスパッチ完了時に、SIR 評価器と同じ順序で明示的に破棄を実行する。
   - サーバー側: 要求ごとに割り当てられたスコープアリーナ（[ADR 0029](0029-scope-arena-allocation.md)）からメモリを確保し、要求処理完了時にアリーナ全体を一括破棄する。

## 決定 6: CLI と生成物

### ビルドコマンド

フルスタックプロジェクトのビルドは次の CLI で行う。

```bash
sigil build --target fullstack
```

ビルドプロセスは次の順序で決定論的に実行される:

1. **共通検証**: `bare` モジュールの構文・型・契約・篩型を検証する。
2. **クライアントビルド**: `browser` コードを検証し、[ADR 0039](0039-p2-1-javascript-output.md) の JS 出力器により `dist/client/app.mjs` を生成する。あわせて最小の `dist/client/index.html`（`app.mjs` を ES module として読み込む）を生成する。
3. **サーバービルド**: `server` コードを検証し、P1 ネイティブコンパイラにより `dist/server/app`（ELF 実行可能バイナリ）を生成する。
4. **生成後走査（秘密検査）**: `dist/client/` 内の全生成物を走査し、サーバー専用モジュール名・環境変数名・秘密鍵パターンが含まれていないことを自動検証する。違反時は成果物を削除してエラーコードで終了する。

### 生成前診断

次の違反を検知した場合、ファイルを書き出さずにエラーを出力する:

- `targets browser` のコードから `targets server` モジュールへの直接・間接の依存。
- `targets browser` でのサーバー専用効果（`fs.*`, `net.server`, `env` 等）の使用。
- `Endpoint<Req, Resp>` における `Req` または `Resp` への非送信可能型（借用、関数型、ホスト資源型）の指定。
- 登録されていないエンドポイントへのクライアント要求発行。

## 決定 7: P2-3 の完了の確かめ方

[ADR 0038](0038-p2-scope.md) 決定 1 に定められた検証基準に基づき、P2-3 の実装完了を次の項目で確かめる。

1. **正常系の疎通**:
   - Sigil UI（フォーム入力またはボタン）の操作から、`ClientProgram.effect` を経由して型付き要求（公開要求 `client.fetch` または Bearer 認証付き要求 `client.fetch_auth`）を発行。
   - P1 コンテナ内のネイティブサーバーが要求を受信し、境界検証（Bearer トークン検証含む）を経てハンドラを実行。
   - 型付き応答がブラウザへ返り、UI の `update` を経て画面が正しく更新されること。
2. **境界防御と拒否の検証**:
   - 不正な入力（型不一致、篩型の違反）を含む要求が、400 Bad Request または 422 Unprocessable Content で拒否されること。
   - 認証失敗（無効な Bearer トークン、期限切れ、異なる audience、トークン欠落）の要求が、401 Unauthorized で拒否され、秘密や詳細が漏洩しないこと。
   - 上限超過（サイズ超過、ネスト超過）が、413 Payload Too Large または 400 Bad Request で拒否されること。
3. **秘密混入防止の検証**:
   - 生成された `dist/client/app.mjs` および静的資産ファイルを自動走査し、サーバー専用コード、DB 接続文字列、HMAC 署名鍵などの秘密情報が一切含まれていないことを自動テストで確認すること。
4. **P1 コンテナでの実行確認**:
   - P1 の最小 Docker コンテナ内でサーバーを起動し、実ブラウザ（Chromium／Firefox／WebKit）または自動化クライアントから同一オリジンで静的配信および API 通信が完結することを確認する。

本 Issue の完了条件は ADR 起草 PR の作成までであり、上記の実装・コンテナ作成・テストは本 PR には含めず、マージ後の実装 Issue で行う。

## 補足: 段 1（静的境界と型・標準操作の土台）の実装メモ（Issue #898）

仕様変更ではなく、決定 1・2・5・6 のうち段 1 の範囲の実装の記録。`client.fetch`／`client.fetch_auth`／`client.mount`・`ClientProgram`・サーバー側の操作・`sigil build --target fullstack`・生成後走査は後段。

- **依存閉包（決定 1）**: 既存の `targets` の包含検査（取り込む側の出力先のすべてで、取り込まれる側が使えること）が、直接・間接の依存を生成前に拒否する。診断に依存元・出力先・依存の経路（`a -> b -> c`）を加えた。
- **効果の隔離（決定 1）**: サーバー専用効果（`fs.*`・`net.server`・`env`・`db`・`process` など）は、効果の表の出力先に従い、`targets` に `browser` または `bare` を持つモジュールで既に拒否される。段 1 では新たな規則を足していない（試験で固定した）。
- **秘密・サーバー専用の型（決定 1）**: `targets` に `browser` を持つ利用者のモジュール（共有コードを含む）で、`Secret` と鍵の型（`HkdfSha*Prk`・`Aes*GcmKey`・`ChaCha20Poly1305Key`・`X25519PrivateKey`・`EcdsaP256PrivateKey`・`EcdhP256PrivateKey`）、および OS 層の型（`File`・`TcpStream`・`PgConfig` など）を名指しすると `TargetMismatch` で拒否する。サーバー専用モジュールでは使える。ビルド出力の走査（生成後走査）と、環境変数名・接続文字列の文字列の検査は後段。
- **型（決定 2・5）**: `HttpMethod`（`Get`／`Post`）、`ClientError`（`NetworkError`／`StatusError(Int)`／`DecodeError`／`InvalidToken`）、`Endpoint<Req, Resp>`（`path: String`、`method: HttpMethod`）を前置きの型として登録した。共有コード（`bare`）にも置ける所有された値で、利用者は同名の型を宣言できない。
- **標準操作（決定 5）**: `client.endpoint<Req, Resp>(path, method) -> Endpoint<Req, Resp>`（効果 `none`）だけを登録した。
- **`Req`／`Resp` の制限（決定 2・6）**: 借用・関数型は型引数の位置に書けない既存の規則で拒否される。関数型・借用を持つ構造体、ホスト資源（`UiMount`・`TcpStream` など）、`Shared`／`Cell`、秘密・鍵の型、`Endpoint` 自身を含む型は `Endpoint` の型引数として拒否する。`client.endpoint` の型引数が推論で決まる場合は、本体の終わりに同じ検査をする。`Bytes` など JSON の表現が未定の中身を見せない型は、段 1 では保守的に拒否する（後段で必要になったら緩める）。
- **総称型・総称関数での具体化（PR #900 レビュー対応）**: `Endpoint<Req, Resp>` の検査は、型を書いた位置だけでなく、総称型の実体化（`Holder<Secret>` のフィールドの `Endpoint<T, Int>`）と、総称関数の呼び出しで具体化した式の型（`make(&s)` の結果）でも、本体の終わりに中身を辿って行う。入れ子の同名の総称型（`Wrap<Wrap<Secret>>`）・再帰する型は、型引数込みで輪だけを止める。
- **トレイト・`impl ... for ...`（同レビュー）**: サーバー専用の型の検査は、トレイト宣言と `impl ... for ...` のシグネチャ・本体にもかける。
- **未対応の明示拒否**: `client.fetch`／`client.fetch_auth`／`client.mount` と `ClientProgram` は検査の時点で「未対応」として拒否する。`Endpoint`・`client.endpoint` を含むプログラムも、検査は通るが生成・実行は拒否する（`std.ui` の段 1 と同じ。代替や空実装を作らない）。

## 補足: SIR の契約変更の中身（Issue #901 の先行 PR）

段 2 の実装が使う表現の追加で、挙動の追加ではない。実装 PR より前はどの実行系も実行せず、未対応として拒否する。

- `ir::Builtin` に `ClientFetch`・`ClientFetchAuth`・`ClientMount`（`client.fetch`・`client.fetch_auth`・`client.mount` と 1 対 1。`ir::CLIENT_OPS`）。効果は `fetch`・`fetch_auth` が `net.client`、`mount` が `dom`（`Builtin::is_dom` は `ClientMount` を含む）。
- `client.endpoint` と `ClientProgram<M, E>` は通常の構造体の構築・型として表し、`Builtin` や `Ty` を足さない。
- `Program::client_use` が上記の操作の呼び出しを検出し、評価器・ネイティブ・freestanding・JS 出力の入口が拒否する。`verify` は形として正しい SIR を受け入れる。

## 補足: 段 2（クライアント側）の実装メモ（Issue #901）

仕様変更ではなく、決定 2・5 のうち段 2 の範囲（`ClientProgram`・`client.mount`・`client.fetch`・`client.fetch_auth`）の実装の記録。サーバー側の操作・境界検証パイプライン・静的配信・`sigil build --target fullstack`・生成後走査は後段で、使うと未対応として拒否する（`server.*` は名前が見つからない、`--target` は未知の指定）。

- **出力**: `ClientProgram`・`client.mount`・`client.fetch`・`client.fetch_auth` は `sigil build --emit js --ui` の出力でだけ生成・実行できる。`--ui` でない出力・ネイティブ・評価器は従来どおり未対応として拒否する。`client.mount` と `client.fetch*` と `ClientProgram` は `targets browser` のモジュールからだけ使える（`client.endpoint` は共有コードでも使える）。
- **実行サイクル（決定 5）**: イベント → `update` → `view`・DOM 差分 → `effect(&model, event)`。`effect` へ渡す `event` は `update` が消費する前の複製。`update`・`view` が失敗した（停止・検査失敗）サイクルでは `effect` を呼ばない。通信の完了は `to_event` で `E` に変換してから同じサイクルを開始する。通信は常にマイクロタスク以降で完了し、Sigil の実行中には届かない。マウントが停止・dispose 済みなら完了は配送せず、発行済みで未完了の要求は `AbortController` で中止する。
- **要求の前検査（この順）**: ① `fetch_auth` のトークンが空・4096 字超・`Authorization: Bearer` に載せられない形（RFC 6750 の b64token 以外）なら通信せず `ClientError.InvalidToken`。② `Req` の直列化に失敗（`Int` の絶対値が 2^53-1 超、非有限の `Float`、孤立サロゲート、深さ 128 超）なら `DecodeError`（要求を作れない）。③ パスが同一オリジンの絶対パス（`/` で始まり `//`・`\`・制御文字を含まない）でなければ `NetworkError`。要求は `credentials: "same-origin"`・`redirect: "error"`・`cache: "no-store"` で発行する。
- **ワイヤ形式（決定 2）**: `Req`・`Resp` は `Int`・`Float`・`Bool`・`String`・`Unit`・`List`・組・構造体・列挙型（`Option`・`Result` を含む）の所有値。`Int` は JSON の数（絶対値 2^53-1 以下。超える値は文字列にせず範囲外として拒否する）、`Unit` は `null`、`List`・組は配列、構造体は欄名の object（欄の過不足を拒否）、列挙型は欄の無い腕が腕名の文字列、欄のある腕が `{ "腕名": [欄...] }`。`POST` は本文に JSON（`Content-Type: application/json`）、`GET` は JSON を `req` クエリ（`encodeURIComponent`、`Unit` なら付けない）で送る。
- **応答の還元（決定 2・5）**: 状態コードが 200 以外は `StatusError(状態コード)`、通信の失敗（例外・拒否・応答の形の不正）は `NetworkError`、本文が 1 MiB 超・JSON として不正・ネスト 128 超・型不一致・未定義の欄や不足する欄・未知の腕・`Int` が 2^53-1 超または整数でない値・**篩型 `T.check` の違反**は `DecodeError`。篩型の検査は入口の引数と同じ `check` 関数を応答の復元の直後に実行し、`check` の中の停止はマウントの停止になる。篩型を持つプログラムで、応答の型が総称の利用者の型を含む場合は、検査を黙って外さず生成を拒否する。
- **レビュー対応（PR #908）**: ① `client.fetch*` の `to_event` の戻り型は、`client.mount` の `ClientProgram<M, E>` の `E` と（篩型の区別も含めて）同じでなければならず、違えば生成前に拒否する。② 応答の型が篩型そのもの、または `List`・`Option`・`Result`・組に包まれた篩型のときは、検査を付けられない（SIR では基底型に消える）ので生成前に拒否する（構造体・列挙型の欄に入れる）。③ 要求は `<base href>` に依存させず、文書の origin を基準にした絶対 URL で発行する（`ui.url` と同じ。origin が決まらなければ `NetworkError`）。パスに `?`・`#` を含むものは `NetworkError`。④ 応答の `Float` は有限な数だけ（`1e999` は `DecodeError`）。⑤ 構造体の直列化は prototype を持たない object を使う（Sigil の識別子は `_` 始まりを書けないので現状は到達しない防御）。⑥ 本文の上限（1 MiB）は UTF-8 のバイト数で数える。応答は全文を読んでから判定するので、巨大な本文へのメモリ上限としては効かない（後段の課題）。⑦ JSON の重複キーは `JSON.parse` の後勝ちで、欄数の検査は通る（後段のサーバー側の解釈器と揃えるのは後段の課題）。⑧ dispose・停止後に完了した応答と、篩型違反で差し替えた元の応答の破棄記録は、`--trace-drops` の対応と合わせて後段に回す。
- **再レビュー対応（PR #908）**: 結果イベントの配送先（どのマウントか）は実行時の文脈で決まり、型だけでは結べない。そこで 1 つのプログラムに `E` の違う `client.mount` が複数あるときは生成前に拒否し（`fetch` の `E` は唯一のマウントの `E` と一致させる）、`E` が総称の型引数のまま（`Param(..)`）の `client.*` も拒否する（別の総称関数の `Param("E")` 同士が偶然一致する穴を塞ぐ）。効果フックの文脈と結ぶ照合は後段の課題。
- **未検証**: 実ブラウザの `fetch`（Chromium・Firefox・WebKit）での疎通、実サーバー（段 3 以降）との結合、`ClientError` の `to_event` へ渡した値の破棄の記録（`--trace-drops`）は本段では確認していない。

## 補足: 段 3（サーバー側）の実装メモ（Issue #909）

- 書き換え: `server.*` は連結後に `project::server::desugar` が通常の Sigil へ書き換える（型ごとの JSON 復号・符号化関数と、経路ごとの包みを生成し、書き換え後の検査は降ろす段階の通常の検査で行う）。ハンドラは名前付きで総称でない関数だけ、`server.handle`／`handle_auth` は文の位置だけ。包みの効果はハンドラの宣言した効果と同じ（clock／console／db／env／random／task の範囲）。
- 線の形式は段 2 と同じ。Float・参照・関数・総称・再帰する型は拒否する（Float は段 3 では未対応。範囲外の報告事項）。
- 境界の検証: 既定の本文上限は 64 KiB で、経路ごとの調整はまだない。GET は `req` クエリ。JSON の深さの上限は P1 の構文解析器の 64（決定 3 の 128 とは異なる）。重複キーは 400。復号失敗は 422、ハンドラの `Err(AppError)` は固定文の応答、符号化の失敗は 500。`handle` は公開、`handle_auth` は Bearer 必須で、検証器は `serve` の起動時に環境から読む。
- 静的配信: `serve` の起動時に読み込む（シンボリックリンクとドットファイルは対象外、ファイル数と大きさに上限がある）。設定の誤りは起動時に fail-closed（終了コード 7）。`serve` の効果は `fs.read` ではなく `fs`。待ち受けたポートは標準出力に 1 行出す。
- `std.web` の OS に触れる部分（静的配信・`serve`）は、ファイル内の「OS 境界」の印より下に置く。経路・ハンドラ側の核が権限を持たない検査は印より上に適用する。
- `Endpoint`・`HttpMethod`・`client.endpoint` は純粋なデータとして、UI ビルド以外でも降ろせる。`client.fetch*`・`mount`・`ClientProgram` は従来どおり UI ビルドだけ。
- fullstack CLI と生成後の走査は段 4。段 3 では未対応のまま。
- 未確認: 実ブラウザと P1 コンテナでの確認（決定 7）。

## 補足: 段 4（fullstack CLI・生成後走査・完了確認）の実装メモ（Issue #911）

決定は変えない。決定 6・7 のうち自動化できる範囲の実装の記録。

- 構文: `sigil build --target fullstack [--root <根>] --client <ファイル> <関数> --server <ファイル> <関数> -o <出力ディレクトリ>`。決定 6 は引数なしの `sigil build --target fullstack` と書くが、既存の `build` は入口（ファイルと関数）を明示する作りで、プロジェクト設定ファイルによる入口の決定は仕様にないため、入口は `--client`（`--emit js --ui` と同じ `fn(UiRoot) -> Result<UiMount, UiError>`）と `--server`（`fn() -> Int`。`server.serve` を呼ぶ）で指す。`--emit`・`--ui`・`--raw-argv`・`--fs-double`・`--trace-drops`・`--trust-base`とは併用できない（`trust-base.list` は従来どおり根から読む）。
- 順序: (1) 生成前診断（両方の入口を `server.*` の書き換え前に結んで検査する）、(2) クライアント（`app.mjs`、`boot.mjs`、`index.html`）、(3) サーバー（`server/app`）、(4) 生成後走査。生成は同じ場所の一時ディレクトリで行い、すべて成功したときだけ `dist` を置き換える。失敗時は既存の `dist` を壊さず、一時ディレクトリも残さない。置き換えは、旧い `dist` を退避名へ移し、新しい `dist` を置けたら捨て、置けなければ戻す。`-o` は、名前のあるディレクトリで、根・現在のディレクトリ・入口のファイルを含まず、空か以前の生成物（`client/` と `server/app`）であるものだけを受け付ける（`.`・`..`・`/`・利用者のファイルのあるディレクトリは、何も書く前に拒否する）。共通検証（`bare` モジュール）は、共有モジュールを両方のビルドが検査することで行う。
- `index.html` は CSP（`script-src 'self'`）に合わせ、インラインのスクリプトを持たず、`boot.mjs`（`mount` を呼ぶだけの小さな ES module）を読み込む。ホストの `fetch` は同一オリジンへ渡す。
- 生成前診断: `targets browser` から `targets server` への依存・browser でのサーバー専用効果・`Endpoint` の非送信可能型は段 1・2 の検査が拒否する（重複する基盤は作らない）。段 4 で足したのは、入口の出力先の検査（クライアントは `browser` のみ、サーバーは `server` のみ）と、未登録エンドポイントへの要求の検査（入口の関数から到達できる `client.fetch`／`fetch_auth` の第 1 引数を静的に読めるものについて、サーバーの入口から到達できる `server.handle`／`handle_auth` の登録にあるかを、メソッド・経路・認証の有無の組で調べる。認証必須の経路への認証なしの `client.fetch` も拒否する。到達可能性は、呼び出しと値として渡される関数の名前を辿って決める。登録の引数を静的に読めないものが 1 つでもあるときはこの診断を行わず、実行時の 404／401 に任せる）。
- 生成後走査: `dist/client/` の全ファイルを行ごとに調べる。対象は、サーバー専用モジュール名（`std.os.net`・`std.os.fs`・`std.os.env`・`std.os.thread`・`std.os.sched`・`std.os.random`・`std.pg`・`std.web`・`std.http`・`std.crypto`）、環境変数名（`SIGIL_AUTH_`・`SIGIL_HTTP_`・`SIGIL_APP_`・`SIGIL_PG_` の接頭辞、`DATABASE_URL`、`PGPASSWORD`）、DB・基盤の接続文字列の方式（`postgres://` ほか）、秘密鍵らしい文字列（PEM の秘密鍵、`AKIA…`、鍵・秘密らしい名前のそばの 32 文字以上の 16 進）。指摘は値を出さず、ファイル・行・規則名だけを出す。違反時は成果物を削除して終了コード 1。照合は大文字小文字を区別せず、引用符・`+`・空白・改行・バックスラッシュを除いた形でも名前の規則を調べる（行 0 で報告）。ただし実行時に組み立てる文字列（関数の戻り値での連結など）は検知できない。走査は最後の層で、主防御は段 1・2 の境界検査である。
- PR #910 のレビュー所見への対応: `static_entries` は 1024 件を超えるディレクトリを無言で切り捨てず、起動を拒否する。静的配信の保持の総量は 64 MiB までとし、超えたら起動を拒否する（P3）。`serve` の効果は固定のままにする: 効果検査は宣言の過大（`EffectExtra`）を拒否するため、入口に `db`・`random` を足せない。ハンドラの効果（clock・console・db・env・random・task の範囲）はハンドラ側の宣言で上限を課し、上限を超える効果のハンドラは登録の時点で拒否する（試験で固定）。入口の効果宣言にハンドラの効果が現れない点は、この形の既知の限界として残す。生成名 `sigil_srv_epN` と同名の利用者のローカル名は、名前の隠蔽の拒否により拒否される（メッセージは生成コードの位置を指す。P3 として残す）。
- 段 3 の報告事項のうち、残るもの: Float 未対応、JSON の深さ 64、本文上限 64 KiB 固定、`serve` の効果が `fs`。
- 完了確認（決定 7）のうち自動化したもの: 疎通（静的配信・型付き API）、境界防御（400・405・404・413・422、認証失敗の 401）、秘密混入防止（走査の正例・負例）。**未確認**: 実ブラウザ（Chromium／Firefox／WebKit）での UI 操作、P1 コンテナ内での起動。クライアントの往復は、`tests/server_e2e_909.rs` が偽の DOM と実サーバーで確かめている。

## 補足: 静的配信の CSP と `.wasm`（P2-4 との接続。Issue #913）

決定 4 の規則への追記であり、決定の趣旨（外部オリジンの禁止、`nosniff`、`'unsafe-eval'` の禁止）は変えない。[ADR 0042](0042-p2-4-wasm-output.md) の「影響と実装前に確定すること」1 が求めた改訂である。実装は P2-4 の実装 Issue で行い、本補足はコードを変えない。

### 規則

1. **`.wasm` の MIME タイプ**: 静的配信の表へ `.wasm` → `application/wasm` を加える（`charset` は付けない）。`X-Content-Type-Options: nosniff` は、ほかの静的応答と同じく付ける。ブラウザの `WebAssembly.instantiateStreaming` は `application/wasm` でないと拒否するため、この MIME は必須である。
2. **`'wasm-unsafe-eval'` を許す条件**: サーバーが起動時に読み込む静的資産の集合（段 3 の保持。決定論的に決まる）に、`.wasm` のファイルが 1 つ以上あるときだけ許す。`.wasm` が無いアプリ（JS 出力のみのアプリを含む）の CSP は、決定 4 のまま一切変えない。`sigil build --target fullstack` が `.wasm` を `dist/client/` に置くのは、Wasm 出力を明示して選んだときだけなので（ADR 0042 決定 2・6）、「Wasm を使う」の判定に、利用者の新しい設定・印・環境変数は要らない。利用者が手で `.wasm` を静的ディレクトリに置いた場合も、同じく Wasm を使う意思の表れとして扱う。
3. **許す形と範囲**: 許すときの CSP は `default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; object-src 'none';`（`script-src` に `'wasm-unsafe-eval'` を 1 つ足すだけ）とし、**`text/html` の応答にだけ**付ける。ページの CSP が、そのページから起こる `WebAssembly.compile`／`instantiate` を決めるためである。HTML 以外の静的応答（`.mjs`・`.wasm`・`.css`・`.svg` など）の CSP は決定 4 のままにする。`.wasm` の取得（`fetch`）は同一オリジンで、`connect-src` が `default-src 'self'` に従うため、追加の許可は要らない。
4. **許さないもの**: `'unsafe-eval'`・`'unsafe-inline'`・外部オリジン・`'strict-dynamic'`・`worker-src` の追加は許さない。`Function`／`eval` を要求する生成物は、ADR 0042 決定 2 で既に禁止している。Web Worker からの Wasm 利用は ADR 0042 の初版の範囲外のため、Worker 用の CSP は定めない（Worker を足すときに改めて決める）。

### 理由と検討した案

- **採用（静的資産の集合に `.wasm` があるとき）**: 起動時の読み込みで決まり、設定の食い違い（印はあるが `.wasm` が無い、その逆）が起きない。fail-closed の既定（許さない）に沿い、Wasm を使わないアプリの攻撃面を増やさない。追加の API・環境変数・ビルドの印がなく、実装が小さい。
- **不採用（ビルドが印のファイルを書き、サーバーが読む）**: 印と実体の食い違いを新たに作る。静的資産の集合が既に実体を表している。
- **不採用（全アプリで常に許す）**: Wasm を使わないアプリにも `'wasm-unsafe-eval'` を開け、決定 4 の「制限する」趣旨に反する。
- **不採用（利用者の設定・環境変数で切り替える）**: 利用者が設定を誤ると、許すべき場面で拒否され、不要な場面で許される。

### 実装の置き場所

ADR 0042 の実装は、出力器の核→値と破棄→UI のホスト層→通信→CLI とフルスタック接続の順に分ける想定である（実装 Issue が最終的に決める）。本補足のコードと試験は、**最後の段「CLI とフルスタック接続」の最初の PR** で変える。`sigil build --target fullstack` が `.wasm` を `dist/client/` に置けるようになる段で初めて、配信側の変更が使われるためである。`.wasm` を配信する別の経路がそれより前に要る場合は、その実装 Issue が前倒しする（変更が小さく、前の段と独立している）。変更の中身は次のとおり。

- `src/stdlib/web.sigil` の `static_mime` に `.wasm` → `application/wasm` を足す。
- 静的資産の集合の読み込み（`load_static`）で `.wasm` の有無を決め、`Router` に持たせる。`static_response` は、`text/html` の応答で、その値が真のときだけ上の CSP を付ける。
- 試験: `.wasm` の MIME と `nosniff`。`.wasm` あり／なしで HTML の CSP が変わること、HTML 以外の CSP が変わらないこと、どの場合も `'unsafe-eval'` を含まないこと。実サーバーでの確認（`tests/server_e2e_909.rs` と `tests/fullstack_911.rs` の形）。
- `sigil build --target fullstack` の生成後走査（段 4）は `.wasm` も走査する（バイナリを行ごとに非 UTF-8 の置換つきで読む現在の方式のままで、サーバー専用の名前が `.wasm` のデータ部に現れれば検知される。誤検知の有無は実装段の試験で確かめる）。
- `sigil spec` の出力（`std.web` の項目）は、上の変更で増減しない見込みである（標準操作の署名を変えない）。

### 判断の手順の記録

- 理念（ADR 0001 の、人間は仕様だけをレビューする原則と、検査保証を弱めないこと）に照らすと、条件は静的に決まり、利用者の設定に依らないことが望ましい。
- 起草時（[#914](https://github.com/goodnasubi/sigil/pull/914)）は判定 API に接続できず、次の 2 問を正式判定に持ち越した。
  - Q1 `'wasm-unsafe-eval'` を許す条件: (a) 静的資産の集合に `.wasm` がある、(b) ビルドが書く印のファイル、(c) 常に許す、(d) 利用者の設定。
  - Q2 CSP を付ける範囲: (a) `text/html` の応答だけ、(b) すべての静的応答。
- 2026-12-11（JST）、[#1083](https://github.com/goodnasubi/sigil/issues/1083) で Codex Cloud から typesafe-ai（`jev-1.13.0`）による正式判定を実施した。両問とも上の規則および既存実装と一致した。[入力 JSON](records/1083-adr0041-csp-input.json)・[応答 JSON](records/1083-adr0041-csp-output.json)。

| 問い | 選択 | 確率 | confidence |
|---|---|---:|---:|
| Q1 許可条件 | 起動時に読み込んだ静的資産に `.wasm` がある場合だけ（`asset_presence`） | 0.84 | 0.79 |
| Q2 適用範囲 | 許可を加えた CSP は `text/html` だけ。他は基準 CSP（`html_only`） | 0.96 | 0.92 |

## 影響

- P1 の `std.http`、`std.web`、および認証基盤をそのまま再利用するため、サーバー側の仕様追加を最小限に抑えられる。
- P2-1（JS 出力）および P2-2（UI モデル）の上に本段が乗ることで、後続の P2-4（Wasm 出力）では通信基盤をそのまま共有できる。
- P2-5（Sigil 製 Web IDE）は、本 ADR で定義されたフルスタック基盤（ネイティブサーバーによる仕様データ配信と UI での表示）を利用して構築される。
- 本 ADR は新たな外部依存や信頼基盤の追加を承認するものではない。P1 の外部公開前の残課題（Issue #547〜#552）は本段でも独立して管理される。

## 正式判定の記録

2026-11-16 の所有者指示に従い、Gemini Decisions は使わず typesafe-ai のみを使用する。

2026-11-17（JST）、agy（Gemini 系統）から `jev-1.13.0` を一度呼び出した。ProjectStructure=strict_targets、Protocol=typed_same_origin、AssetServing=p1_native_server、SecurityBoundary=fail_closed_bounded、UiBridge=event_dispatched_effect が選ばれ、全判断点において確率 1.00、confidence 1.00 であった。判断の分裂はなく、上記案を採用する。

### 入力

```json
{
  "model": "jev-1.13.0",
  "state": "評価軸（固定）: SigilはAIが実装し人間は仕様だけをレビューする言語（ADR 0001）。ADR 0005のP2目標（WebフルスタックG1・IDE G8）、ADR 0038のP2段組み（P2-1 JS→P2-2 UI→P2-3 フルスタック→P2-4 Wasm→P2-5 IDE）を遵守する。ADR 0038決定4により、P2-3は一つのプロジェクトでのbrowser／server／commonの静的分離、型付き要求応答、同一オリジンHTTP、静的資産配信と成果物生成、サーバーはP1のネイティブ出力とし、境界の検証（要求・応答の型と値の検査、入力不正・認証失敗・上限超過の拒否）、サーバー専用の秘密をブラウザ配信物に入れない、SSR・hydration・WebSocket・任意RPCは初版に含めない。ADR 0004の効果完全一致、ADR 0027の最小信頼基盤・明示的権限・曖昧さ削減、ADR 0033のstd.web・既定拒否のルーター・上限保護、ADR 0037のHMAC署名Bearer認証（発行なし・鍵は環境変数・ブラウザに鍵を渡さない）、ADR 0039のJS出力（Node.js不要のES module）、ADR 0040の宣言UI（純粋view・明示的update・所有UiMount）を再利用し、言語の意味・契約・所有権・効果検査を弱めない。P2-3の完了の確かめ方に沿い、P2-1のADR 0039と同じ形で具体的な構文・型・標準操作・数値表現・文字列ABI・所有値の破棄・ホスト呼び出し・CLIを列挙する。",
  "questions": {
    "ProjectStructure": {
      "type": "choice",
      "criteria": {
        "strict_targets": "一つのプロジェクトでtargets browser/server/bareを静的検査で厳格分離。ブラウザ配信物へのサーバーコード・秘密値の混入をビルド時に排除",
        "runtime_split": "実行時に環境変数や動的分岐で切り替え、単一成果物とする",
        "separate_repos": "別プロジェクト・リポジトリとし、型定義を手動またはコード生成で二重管理する"
      }
    },
    "Protocol": {
      "type": "choice",
      "criteria": {
        "typed_same_origin": "同一オリジンHTTP/1.1の型付き要求応答（POST/GET）。JSONと篩型・サイズ上限で境界検証。SSR/hydration/WebSocket/任意RPCは含めない",
        "full_rpc_ws": "双方向WebSocket、汎用RPC、サーバー関数の直接呼び出しを初版から導入する",
        "ssr_hydration": "サーバーサイドレンダリング（SSR）とクライアントhydrationを初版必須にする"
      }
    },
    "AssetServing": {
      "type": "choice",
      "criteria": {
        "p1_native_server": "P1のネイティブ出力（std.http/std.web）が静的資産（HTML/JS）を厳格なパストラバーサル防止・MIME・セキュリティヘッダ付きで同一オリジン配信",
        "separate_server": "外部Webサーバー（Nginx等）やNode.jsを必須とし、P1サーバーはAPI専用とする",
        "unbounded_fs": "任意のローカルファイルシステム参照と動的走査を許す汎用配信"
      }
    },
    "SecurityBoundary": {
      "type": "choice",
      "criteria": {
        "fail_closed_bounded": "受信データは一切信頼せず入口でサイズ・深さ・型・篩型を検査。不正・認証失敗・上限超過は固定エラーで即時拒否。サーバー秘密はSecret保持し配信物から完全排除",
        "client_trust": "クライアントUIで検証済みとしてサーバー側検証を一部省略する",
        "opaque_abort_only": "診断・HTTPエラー応答を返さずTCP切断のみを行う"
      }
    },
    "UiBridge": {
      "type": "choice",
      "criteria": {
        "event_dispatched_effect": "UIのupdateは純粋に保ち、非同期HTTP要求は明示的な効果呼び出しから完了時に結果イベントEをUIループへ送る",
        "async_view": "view関数内で直接fetchを呼び出し非同期待機する",
        "ambient_state": "大域可変変数にサーバー応答を書き込みUIがポーリングする"
      }
    }
  }
}
```

### 応答

```json
{
  "model": "jev-1.13.0",
  "answers": {
    "ProjectStructure": {
      "type": "choice",
      "choice": "strict_targets",
      "confidence": 1.0,
      "probabilities": {
        "strict_targets": 1.0,
        "runtime_split": 0.0,
        "separate_repos": 0.0
      }
    },
    "Protocol": {
      "type": "choice",
      "choice": "typed_same_origin",
      "confidence": 1.0,
      "probabilities": {
        "typed_same_origin": 1.0,
        "full_rpc_ws": 0.0,
        "ssr_hydration": 0.0
      }
    },
    "AssetServing": {
      "type": "choice",
      "choice": "p1_native_server",
      "confidence": 1.0,
      "probabilities": {
        "p1_native_server": 1.0,
        "separate_server": 0.0,
        "unbounded_fs": 0.0
      }
    },
    "SecurityBoundary": {
      "type": "choice",
      "choice": "fail_closed_bounded",
      "confidence": 1.0,
      "probabilities": {
        "fail_closed_bounded": 1.0,
        "client_trust": 0.0,
        "opaque_abort_only": 0.0
      }
    },
    "UiBridge": {
      "type": "choice",
      "choice": "event_dispatched_effect",
      "confidence": 1.0,
      "probabilities": {
        "event_dispatched_effect": 1.0,
        "async_view": 0.0,
        "ambient_state": 0.0
      }
    }
  },
  "usage": {
    "input_tokens": 1699,
    "output_tokens": 246
  }
}
```
