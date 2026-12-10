# 0090: クライアントの仕様表示（H4b）— 型付き表示用 API・静的配信・`--client js`／`--client wasm`（ADR 0085 決定 4 補足）

- **状態**: 提案（所有者の判断手順による決定を写したもの。実装は同じ PR に入っている）
- **日付**: 2026-12-10（JST）
- **対象**: [Issue #1011](https://github.com/goodnasubi/sigil/issues/1011)（H4b）、レーン E
- **補足の対象**: [ADR 0085](0085-p2-5-ide-alignment.md) 決定 4（H4b）、[ADR 0041](0041-p2-3-fullstack-web.md) 決定 2（型付き要求応答・1 MiB 上限）、[ADR 0089](0089-process-run-spawn-primitive.md)（H4a のサーバー）
- **決定の出どころ**: 所有者から受けた判断（Issue #1011 のコメント 7574577924。理念 → typesafe-ai 正式判定。本体案 A 1.0、サイズ上限 1.0、静的配信 0.99）。
- **決めないこと**: H4c（編集）・H4d・H4e（`sigil ide` による起動の一本化と `--compiler` の畳み込み）、Atelier。

## 背景

H4a のサーバーが返す `GET /api/spec` は、`sigil spec --json` の出力をそのまま包む（`kind` で形が変わる配列）。型付きの `client.fetch` は応答を型で厳密に復号し（欄の過不足を拒否、列挙型は `{ "腕": [欄...] }`）、応答の上限は 1 MiB なので、この API をクライアントは読めない。サーバーにはビルド済みクライアントを配る経路もない。

## 決定 1: 型付き表示用エンドポイント `GET /api/spec_view`（案 A）

- 要求は `req` クエリの JSON `{"dir":<番号>,"path":"<相対パス>"}`（ADR 0041 の GET の形）。欄の過不足・型の違い・JSON でないものは 400（`BAD_REQUEST`）。
- 応答は閉じた型 `SpecView {module_name, items:[SpecItem], checks:[CheckView]}`。`SpecItem` は `kind・name・visibility・purpose・params・returns・pre・post・effs・members`（種類ごとに無い欄は `Option` の `None`／空の列）、`CheckView` は `kind・status・reason`。欄の名前は、予約語（`module`・`intent`・`requires`・`ensures`・`effects`）を避けた名前にしている。`text`・`span`・`generics` など表示に要らない欄は出さない。
- サーバーは `sigil spec --json` と `sigil check --json` を（H4a と同じ固定の起動構成・並行 4・30 秒・16 MiB の上限で）実行して詰め替える。`spec` の非 0 終了は 422（`SPEC_FAILED`）、`check` は 0（通過）と 1（診断あり。`Failed`・`Unverified` をそのまま表示する）を結果として扱い、それ以外は 422。コンパイラの出力が JSON でなければ 502。
- **`Unverified` はコンパイラの出力のまま渡す**。契約の検査（`ContractVerification`）は静的証明器が無い間は常に `Unverified`（理由つき）で、サーバーもクライアントも「証明済み」を作らない（クライアントは状態と理由をそのまま表示する）。
- 既存の `GET /api/spec`・`GET /api/workspace` と、`sigil spec --json`・`sigil check --json` の出力の意味は変えない。

## 決定 2: サイズ上限は欄の選択で守り、超えたら黙らず明示的に失敗する

本文が 1 MiB（1,048,576 バイト）未満に収まらなければ、切り捨てず 502（`SPEC_VIEW_TOO_LARGE`、固定の文）で中止する。クライアントは 502 を「解析結果が大きすぎるか、不正です。表示を省略せず中止しました」と表示する。ADR 0041 の 1 MiB 上限と fail-closed は変えず、このエンドポイントだけの例外も作らない。実測では `ide/server.sigil`（約 1,000 行）の `SpecView` は約 22 KiB。

## 決定 3: `--client-dir <絶対パス>` による同一オリジンの静的配信

- H4a のサーバーの起動引数に `--client-dir <絶対パス>`（1 回だけ。相対パス・`..` を含むものは終了値 2 で拒否）を足す。指定がなければ静的配信はしない（`/api/*` 以外は従来どおり 404）。
- 配るのは `GET` だけで（それ以外は 405）、`.html`・`.mjs`・`.wasm` の固定の MIME（`text/html; charset=utf-8`・`text/javascript; charset=utf-8`・`application/wasm`）の表にあるものだけ、配信元の**直下**のファイルだけ（`/` は `index.html`）。安全境界は許可ディレクトリと同じ `file_status`（`..`・絶対パス・NUL・リンク・通常のファイルでないものを拒否）で、読みはリンクを辿らない。上限は 8 MiB（超えれば 413）。
- 応答には `X-Content-Type-Options: nosniff`・`Cache-Control: no-store` と、ADR 0041 と同じ CSP（`default-src 'self'; script-src 'self'; style-src 'self'; object-src 'none'`）を付ける。Wasm の出力（`app.wasm` がある）のときだけ `'wasm-unsafe-eval'` を許す。
- `--client js`／`--client wasm` の選択は、配る成果物の選択（`sigil build --target fullstack --emit js|wasm` の `client/` を `--client-dir` に渡す）。起動の一本化（`sigil ide`）は H4e で、これを畳む。

## 決定 4: クライアントの生成には、生成専用の入口 `ide/build_stub.sigil` を使う

`sigil build --target fullstack` は、クライアントの型付きエンドポイントがサーバーの入口から `server.handle` で登録されていることを生成前に確かめる。H4a のサーバーは `std.http` で直接組む（効果の上限のため `std.web` の Router を使えない。ADR 0089）ので、この確認を満たせない。そこで同じ型のエンドポイントを登録するだけの `ide/build_stub.sigil`（`serve_stub`）を、生成にだけ使う。生成物のうち `server/app` は配備しない（配るのは `client/`）。実際の応答は `ide/server.sigil` が返し、両者の型は `ide/client_dto.sigil` を共有する。

```
sigil build --target fullstack --emit js/wasm --root . --client ide/client.sigil start --server ide/build_stub.sigil serve_stub -o <出力>
sigil run --raw-argv ide/server.sigil main --allow-dir <ワークスペース> --compiler <sigil> --client-dir <出力>/client
```

## 見つけた問題（範囲外のため直さず報告する。実装は回避している）

Wasm 出力（`--emit wasm`）で、JS 出力と結果が食い違う（JS 出力と評価器は正しい）。`ide/client.sigil` はこれを避けて書いてあり、`tests/ide_client_1011.rs` が js と wasm の同一表示を固定する。

1. **借用の渡し直し**: 借用の引数（`xs: &List<String>`）や、`match` で束縛した参照を、そのまま別の関数へ `&xs`・`&c` と渡すと、受け取った側では空・不正な値になる（最小例: `fn join(xs: &List<String>, ...)` の中で `str_at(&xs, i)` が `""` を返す。同じ関数を所有の変数で呼べば正しい）。回避: 借用した値を渡し直さず、所有の複製（`.clone()`）を作るか、呼び出し先を使わずその場で `xs.get(i)` を読む。
2. **JS 出力の SIR 検証**: `let mut out = ""; ... let part = match xs.get(i) { Some(s) => s.clone(), None => "" }; ... out = part;` を含む関数で「すでに破棄したかもしれない値をもう一度破棄している」（SIR の検証失敗、`--emit js --ui` と `--emit wasm --ui`）。回避: 上の書き方をやめた。
3. **ネイティブ（評価器）**: `match nodes.get(i) { Some(JsonNode.Object(fl)) => fl.len(), ... }` のように、入れ子のパターンで取り出した後、元の `List<JsonNode>` の以降の読みが壊れる（欄が引けなくなる）。回避: `match n { JsonNode.Object(flist) => ... }` を 2 段にした補助関数（`obj_len`・`int_node`）。

## 検証

- `tests/ide_client_1011.rs`: 偽のコンパイラで `/api/spec_view` の形・400・403・404・405・422・502（1 MiB 超）・`Unverified`・`Failed` の表示、`--client-dir` の GET 限定・固定 MIME・リンク/`..`/絶対パス/POST の拒否・CSP、起動引数の拒否を固定する。実のコンパイラを使うサーバーを Chromium（Playwright）で操作し、js と wasm で画面の文字列が一致すること、`ContractVerification: Unverified（理由）` が出て「証明済み」が出ないこと、404・403・上限超過（502）が黙らず表示されることを確かめる。
- H4a の安全境界・上限（許可ディレクトリ、並行 4・30 秒・16 MiB・1,000 件・50 MiB、`SIGIL_WORKERS` ≥ 6）は変えていない（`tests/ide_server_1006.rs` が通る）。ブラウザからの任意コマンドの実行・`--trust-base` の変更は受け付けない。
- **未検証**: Chromium 以外（Firefox・WebKit）の実ブラウザ。Node.js／Playwright の無い環境ではブラウザの試験を読み飛ばす（`SIGIL_REQUIRE_BROWSERS` で必須にできる）。

## 現状の制約（後段で扱う）

- 画面は `dir`（許可ディレクトリの番号）を 0 に固定している。`--allow-dir` が複数あるときの 2 件目以降を選ぶ UI は後段（API と DTO は `dir` に対応済み）。**（Issue #1060 の補足を参照: 仕様として残すと決めた。）**
- `spec` と `check` は 2 回の別実行で、間にファイルが書き換わると表示がずれうる（どちらも同じ境界検査を通る。非原子的）。
- 静的配信の 8 MiB 超（413）は試験で固定していない。

## 補足（Issue #1060）: 画面 1 の運用上の限界 3 点は「仕様として残す」

P2-5 の再判定（`docs/p2-completion-check.md`、PR #1053 の提案 2）で残っていた 3 点を、次のとおり決めた。いずれも ADR 0043 の安全境界・スナップショットの扱いと矛盾せず、直すと安全境界か API の拡張に及ぶため、この段では**仕様として明示して残す**。ブラウザからは許可ディレクトリを選ぶ以外の入力を受け付けない原則（ADR 0043 決定 4）は変えない。

| 点 | 決定 | 根拠 | 利用者に見える形 |
| --- | --- | --- | --- |
| 許可ディレクトリは番号 0 に固定 | 残す | 画面 1 の目的は「ワークスペースの仕様表示」で、複数の許可ディレクトリから選ぶ操作は条件に無い。API（`dir`）は複数に対応済みで、選択 UI は需要が出た時点で足せる（API・DTO の変更は不要） | 画面の注記 `#tree-note`、文書 |
| 階層は起動時のスナップショット | 残す | 比較・検証の対象を固定する ADR 0043 決定 2 の扱いと同じ。要求ごとの再走査は上限（1,000 件・50 MiB・深さ 32）を毎回消費し、`/api/workspace` と `/api/workspace_view` の同一性（同じスナップショット）も崩れる | 同上（反映するにはサーバーを再起動する） |
| 走査の上限超過では階層を出さない | 残す | 上限は ADR 0043 の安全境界で、緩めない。起動時に終了値 3 で止める現行の扱いは「黙って切り捨てない」と合致する。階層だけの明示エラーにして起動を続ける案は、起動時に検査（走査・コンパイラ・ワーカー数）が通らなければ待ち受けない現行の方針を変えるので、別途の判断が要る | 同上、起動時の終了値 3 |

固定する試験は `tests/ide_screen1_limits_1060.rs`（番号 0 だけの表示と注記の js・wasm 同一表示、起動後の増減が反映されないこと、深さ超過での終了値 3、範囲外の番号の 403）。直す案（画面からの選択、再走査の明示操作、上限超過を階層の明示エラーにする）は、必要が生じた時点で別 Issue とする。
