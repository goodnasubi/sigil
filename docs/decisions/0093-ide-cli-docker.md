# 0093: `sigil ide` と IDE 用 Docker（H4e）— 起動の入口・`--host`・クライアントのキャッシュ・最小の Docker 構成（ADR 0043 決定 6・7、ADR 0085 決定 4 補足）

- **状態**: 承認（typesafe-ai 正式判定済み。実装は同じ PR に入っている。判定の結果は「判断の根拠」に記録）
- **日付**: 2026-12-10（JST）
- **対象**: [Issue #1024](https://github.com/goodnasubi/sigil/issues/1024)（H4e）、レーン E
- **置き換え・補足の対象**: [ADR 0043](0043-p2-5-ide.md) 決定 6（`sigil ide` の起動と引数）・決定 7 と「実装前に確定すること」3（Docker イメージの最小構成）、[ADR 0085](0085-p2-5-ide-alignment.md) 決定 4（H4e）、[ADR 0035](0035-p1-container-image-tool.md)（P1 コンテナ）、[ADR 0088](0088-process-run-operation.md)（H4a の上限）
- **決めないこと**: Atelier、Git 操作、静的証明器の新設、P2-5 の完了宣言、`docs/p2-completion-check.md` の変更。

## 背景

H4a〜H4d で、Sigil 製サーバー（`ide/server.sigil`）と 3 画面のクライアントができた。起動は `sigil run --raw-argv ide/server.sigil main --allow-dir <絶対パス> --compiler <絶対パス> [--client-dir <絶対パス>] --port <n>` に、環境変数（`SIGIL_PROCESS_ALLOW`・`SIGIL_WORKERS≥6`）とクライアントの事前ビルド（`sigil build --target fullstack`）を手で揃える必要があり、利用者向けの入口とコンテナ配布物が無い。

## 決定 1: `sigil ide` は Rust の薄い入口。安全境界はサーバーが持ち続ける

`sigil ide [--allow-dir <dir>]... [--port <port>] [--host <host>] [--client <js|wasm>] [--prepare]`（`src/ide.rs`）。

- 既定は `--host 127.0.0.1`・`--port 8080`・`--client js`。`--allow-dir` 無指定は現在のディレクトリだけを許可する（広い範囲を既定で許さない）。`--allow-dir` は存在するディレクトリだけ、`canonicalize` した絶対パスにして渡し、重複は拒否する。`--port` は 0..65535（0 は空きポート）。`--host` は IPv4/IPv6 の数値表記に使う文字（16 進数字・`.`・`:`）だけ。`--client` は `js` か `wasm`。同じ指定の重複・未知の引数・値の欠落は、使い方を出して終了コード 2 で待ち受けない。`--trust-base`・`--compiler`・`--client-dir`・任意コマンドや書き込みの引数は**受け付けない**（H4a の `parse_config` と同じ閉じた集合。境界を広げる経路を入口に作らない）。
- 入口は引数を検査して、サーバー（`ide/server.sigil main`）を **`exec`** で起動する（Unix。シグナルと終了コードがそのまま通る）。コンパイラは自分自身（`current_exe`）、`SIGIL_PROCESS_ALLOW` はそのパスだけ、`SIGIL_WORKERS=8`、`SIGIL_PROCESS_MAX` は外す（ADR 0088 の既定の上限 4 を保つ）。**上限（同時 4・30 秒・16 MiB・1,000 件・50 MiB）はサーバーと `process.run` が持ち、入口は変えない**。`--host` を外部に向けても同じ。
- 既存の起動形（`sigil run … ide/server.sigil main --client-dir …`）は変えない。`sigil ide` はその薄い包みで、`--client-dir` は入口が管理するキャッシュのディレクトリを渡すので重複しない（利用者が `--client-dir` を直接指定したい場合は従来の形を使う。H4a〜H4d の試験はその形のまま通る）。

## 決定 2: `ide/server.sigil` に `--host` を足す（1 回だけ。数値表記のみ）

`parse_config` に `--host <アドレス>`（既定 `127.0.0.1`。1 回だけ）を足す。値は 2〜45 バイトの 16 進数字・`.`・`:` だけ（`.` と `:` の併用＝IPv4 写像は `net.listen` が受け付けないので、入口とサーバーで拒否する。名前解決・空白・NUL・`/` を受け付けない。最終の構文検査は `net.listen`）。`net.listen` の待ち受けにこの値を使う。他の引数の扱い（`--trust-base` の拒否を含む）は変えない。

併せて、起動の失敗（引数・ワーカー数・走査の上限・待ち受けの失敗。値 2・3・6・7）は、従来どおり**値を標準出力へ 1 行出したうえで**、同じ値の終了コードで終わる（従来は終了コード 0 だった。呼び出し側とコンテナのオーケストレーターが失敗を終了コードで見分けられるようにするため。標準出力の内容は変えない。`main` が `serve` を呼び、0 以外なら出力して `process.exit`）。待ち受けに入れば戻らない。

## 決定 3: クライアントのビルドはキャッシュに作り、同梱ソースから展開する

- `ide/*.sigil`（server・client・client_dto・build_stub）は `include_str!` でバイナリに同梱する。インストールした `sigil` 単体で動き、リポジトリの位置に依らない。
- 展開先は `<キャッシュ>/<鍵>/src/ide/*.sigil`。**鍵は同梱ソース・版・実行ファイルの中身（FNV-1a 64 ビット）**で、同じバイナリならコピーしても同じ（コンテナのビルド段と実行段で一致する）。キャッシュの場所は `SIGIL_IDE_CACHE`、無ければ `$XDG_CACHE_HOME/sigil/ide`、`$HOME/.cache/sigil/ide`。**どれも無ければエラー（終了コード 1）で、共有の一時ディレクトリへ黙って落とさない**（予測できる共有の場所に他者が先置きした生成物を、IDE のオリジンで配信しないため。レビュー指摘 P2）。展開・書き込みの前に、鍵のディレクトリ・`src`・`src/ide` がリンクでないディレクトリであることを確かめ、ソースの場所にリンク等があれば辿らずに消してから書く。
- クライアントは `sigil build --target fullstack --emit js|wasm …` を自分自身で実行して `<鍵>/<emit>/client` に作る（一時のディレクトリへ作って `rename`。並行起動は先にできた方を使う。失敗したら部分的な出力を残さず終了コード 1）。主要な生成物（`index.html`・`boot.mjs`・`app.mjs`、wasm は `app.wasm` も）が通常のファイルとして全部揃っていれば再利用し（再ビルドしない）、欠けた・壊れたものは消して作り直す。`--client js` と `--client wasm` は同じクライアントのソースから作るので表示・動作は同じ（`.wasm` は `application/wasm`、`.mjs` は配信される。H4b〜H4d の配信）。
- **`--prepare`（Issue の 4 引数に加える）**: 両方のクライアントをキャッシュへ作って終わる（待ち受けない）。理由: コンテナの実行時イメージは非 root・読み取り専用でも動かしたい（実行時に書き込む・コンパイラのビルド環境を要する形にしない）ので、ビルド時に 1 回作っておく。他の引数と組み合わせても何も待ち受けない。

## 決定 4: Docker の最小構成（ADR 0043「実装前に確定すること」3）

`docker/ide/Dockerfile`（ビルドコンテキストはリポジトリの根。`.dockerignore` で `.git`・`target` を外す）。

- **2 段**。ビルド段（`rust:1-bookworm`）で musl の静的 `sigil` を作り（`cargo build --release --locked --target x86_64-unknown-linux-musl`）、`sigil ide --prepare` で js・wasm のクライアントをキャッシュへ作る。実行段は **`FROM scratch`**（ADR 0035 の P1 コンテナと同じ。シェル・パッケージマネージャー・Node.js・外部 DB を含まない）で、`/sigil`・`/ide-cache`・空の `/workspace` だけを置く。
- **非 root**（`USER 65532:65532`）。キャッシュは作成済みで実行時に書き込まない（読み取り専用でも動く。musl の静的バイナリ・空の環境・読み取り専用のキャッシュ・非 root で、起動・3 画面の API・コンパイラの実行を手元で確認した）。
- `ENV SIGIL_IDE_CACHE=/ide-cache`、`EXPOSE 8080`、`ENTRYPOINT ["/sigil","ide","--host","0.0.0.0","--port","8080","--allow-dir","/workspace"]`。**許可ディレクトリは `/workspace` だけ**で、広い範囲（`/`・ホーム等）は既定で許さない。作業ディレクトリは `-v <ホスト>:/workspace:ro` で**明示的にマウント**する（読み取り専用の推奨）。マウントが無ければ空のディレクトリを見るだけ。`--host 0.0.0.0` はコンテナ内の待ち受けで、公開の範囲は `docker run -p`（例: `127.0.0.1:8080:8080`）で決める。境界（`..`・絶対パス・リンクの拒否）と上限はコンテナ内でも変わらない。
- **PID 1 とシグナル**: `sigil` は PID 1 では既定の SIGTERM の処理が働かないので、実行は `docker run --init`（または Compose の `init: true`）を推奨する。試験は `--init` で `docker stop` が速やかに終わることを確かめる。
- 対象は `x86_64-unknown-linux-musl`（CI の ubuntu）。他のアーキテクチャは追補で足す（Dockerfile のターゲット名を変えるだけ）。ベースイメージの版は `rust:1-bookworm`（1 系の最新）で、ビルド段だけで使う（実行物に入らない）。

## 判断の根拠（理念→typesafe-ai の手順）

- **理念**: 境界を広げる経路を作らない（入口は閉じた引数だけ、書き込み・任意コマンド・`--trust-base` を受けない）／外部サービスに依らず単体で動く（`scratch`・単一バイナリ）／失敗を黙らない（引数の誤り・ビルドの失敗・起動の失敗が終了コードに出る）。
- **typesafe-ai**: 正式判定済み（2026-12-10。PR #1025 のレビュー担当（見張り側）が実施。実装担当の実行環境には API の鍵が無く、呼べなかったため）。モデル jev-1.13.0。評価軸に Sigil の理念（安全境界・上限を広げない、広い範囲を既定で許さない、人間が不幸にならないこと）を含めた。対象は決定 1〜4（`--prepare` の追加、起動失敗の終了コードの変更、Docker 最小構成を含む）と下の代替案（`--prepare` なし／終了コードを従来の 0 のまま／シェル・Node 入りのベース／`sigil ide` を作らない／設計のやり直し）。**結果: 決定 1〜4 をそのまま採用（adopt_all）、確率 0.99、confidence 0.99**（終了コードを従来の 0 のままにする案が 0.01、他は 0.0）。結果の出典は PR #1025 のコメント（見張り側の報告）で、入出力の原本は見張り側が保持する。

### 代替案

| 案 | 採否 | 理由 |
|---|---|---|
| 入口を Sigil で書く | 不採用 | 引数の検査・`exec`・ファイルの展開・自己の起動が要り、現状の標準操作に `exec` が無い。入口は境界を持たない薄い包みなので Rust で足りる |
| `ide/` をリポジトリの相対で参照する | 不採用 | インストールした `sigil` 単体・コンテナで動かない |
| 起動のたびにクライアントを作る | 不採用 | 起動が数十秒遅くなり、読み取り専用のコンテナで動かない |
| glibc のイメージ（distroless 等） | 不採用 | P1（ADR 0035）が `scratch`・静的リンク。外部のベースイメージへ依存しない |
| `/` や `$HOME` を既定で許可 | 不採用 | 広い範囲を既定で許さない（Issue の条件） |
| サーバーの `main` を変えない（起動失敗は終了コード 0） | 不採用 | コンテナのオーケストレーターが失敗を検知できない。標準出力は変えずに終了コードだけを正す |

## 検証

- `tests/ide_cli_1024.rs`: 既定（現在のディレクトリだけ許可・3 画面の配信・`..`・絶対パスの拒否）、`--allow-dir`（複数）・`--port`（明示ポート）・`--host`（`0.0.0.0`）・`--client wasm`（`.wasm` の配信）、不正な引数 18 件の拒否、サーバー側の `--host` 検査、外部公開の `--host 0.0.0.0` でも `..`・絶対パス・リンクの脱出・範囲外の番号・GET 以外を拒否、1,001 件で終了コード 3、IDE の実行中に `sigil lsp` が動く、Chromium で js と wasm の 3 画面の同一表示（Node.js と Playwright が無ければ読み飛ばす。`SIGIL_REQUIRE_BROWSERS` で必須）。
- `tests/ide_container_1024.rs`（`#[ignore]`。CI の `ide-container` ジョブが `docker` で実行）: イメージのビルド、非 root、明示マウントでの起動、クライアントの配信、3 画面の API（`spec_view`・`spec_diff`・`verification`）、コンテナ内の境界の拒否、`docker stop` の速さ、マウント無しで空のディレクトリだけ。**手元の実行環境には Docker デーモンが無く、イメージのビルドと起動は CI で確認する**（musl バイナリ・非 root・読み取り専用キャッシュでの起動は、手元で Docker 無しに確認した）。
- 既存の H2 契約試験・H4a〜H4d の試験・H3 LSP 整合試験は変更なしで通る。
