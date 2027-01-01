# examples

構文の検討に使った記録と、処理系で検査・実行できるサンプルを置きます。

## 構文候補

同じプログラムを 3 つの構文候補で書き、比較しました。[ADR 0002](../docs/decisions/0002-syntax-family.md) で **候補 C を採用** しています。候補 A・B のファイルは比較の記録として残しています。

| 候補 | ファイル | 概要 |
|---|---|---|
| A: S 式 | `a-sexpr.sigil` | すべてを括弧の入れ子で表す。意図・契約・効果も `(intent ...)` などの属性 |
| B: インデント + キーワード | `b-indent.sigil` | 固定順のキーワード行（`intent` / `params` / `requires` …）と字下げでブロックを表す |
| **C: 波括弧 + 契約節（採用）** | `c-brace.sigil` | 一般的な C 系のシグネチャに契約節を付け、本体を `{}` で囲む |

## サンプル

動くコード付きの手順（標準入力・文字列・環境変数と引数・ファイルなど）は [公式レシピ集](../docs/recipes/README.md)、標準ライブラリの名前の引き方は [API 索引](../docs/api-index/README.md) にあります。

| 例 | 内容 | 確認したい点 |
|---|---|---|
| [01-average](01-average/) | 数値列の平均値（純粋関数） | 意図・事前条件・事後条件・効果なしの書き方 |
| [02-read-port](02-read-port/) | 設定ファイルからポート番号を読む | 副作用の宣言、`Result` による失敗、篩型（値の範囲を型に含める） |
| [03-ownership](03-ownership/) | 口座の入金・照会・解約 | 所有権と借用（受け取る / 読む / 書き換える）、参照を二級に限る規則（[ADR 0003](../docs/decisions/0003-ownership-and-borrowing.md)） |
| [04-effects](04-effects/) | 税込み価格の計算・価格ファイルの読み込み | 効果の宣言と一致検査、`of(f)` による引き継ぎ、`state` 効果（[ADR 0004](../docs/decisions/0004-effects.md)） |
| [05-control](05-control/) | 範囲の数の合計・符号・加算する関数 | 文としての `if`・`while`、値を選ぶ `match`、`move` 付きクロージャ（[ADR 0008](../docs/decisions/0008-m0-notation.md)） |
| [06-concurrency](06-concurrency/) | タスクの起動と合流・チャネル・時間切れによる取り消し・`Lock`・`Atomic`（`clone` で共有し、待つタスクと書くタスクを組にする） | `task.scope` / `spawn` / `join`、`move` クロージャのとらえ方、`task` 系の効果（[ADR 0007](../docs/decisions/0007-concurrency-model.md)・[ADR 0026](../docs/decisions/0026-p1a-concurrency.md)） |
| [06-service](06-service/) | P1 完了サンプルのサービス | HTTP/1.1 サーバー、篩型による入力検証、PostgreSQL 読み書き、Bearer 認証、契約違反の隔離（[ADR 0018](../docs/decisions/0018-p1-scope.md)） |
| [07-bytes](07-bytes/) | 種別＋長さ＋本体のバイナリメッセージの組み立てと読み戻し、XOR と回転のチェックサム | `Bytes` の生成・`push`・`push_u32_be`・`extend`・`get`・`read_u32_be`、ビット演算（`&` `\|` `^` `~` `>>`）と `rotr32`（[ADR 0023](../docs/decisions/0023-bytes-and-bitwise.md)） |
| [08-traits](08-traits/) | 図形の面積を題材にしたトレイトの宣言と型ごとの実装、総称の制約越しの呼び出し | `trait` の宣言、`impl トレイト for 型`、総称の制約 `<T: Shape>`（[ADR 0022](../docs/decisions/0022-type-identity-traits-and-function-types.md)） |
| [09-enums](09-enums/) | 注文の状態遷移（受付・支払済・発送済・取消）を題材にした列挙型の構築と分解、状態遷移 | `enum` のバリアント（値の形がバリアントごとに違う）、全バリアントを書き切る `match` の網羅性、値で受け取った列挙型の消費と再構築（[ADR 0008](../docs/decisions/0008-m0-notation.md)） |
| [10-http-server](10-http-server/) | `task.roots` で接続ごとのルートを起動し、`http.serve_conn` で要求を読み応答を送る HTTP/1.1 サーバー（経路 `/`・`/echo`・404） | `http.conn`・`http.serve_conn`・`http.abort_conn`、接続の隔離と上限、名前のハンドラ（[ADR 0032](../docs/decisions/0032-p1-http-server.md)） |
| [11-web-router](11-web-router/) | ソケット無しの Web ルーター | 経路照合・クエリ・篩型・認証差し込み口・前後フック（[ADR 0033](../docs/decisions/0033-p1-framework.md)） |
| [12-bearer-auth](12-bearer-auth/) | Bearer トークン認証 | HMAC-SHA256 署名検証と fail-closed 401 応答（[ADR 0033](../docs/decisions/0033-p1-framework.md)） |
| [13-postgres-client](13-postgres-client/) | PostgreSQL クライアント | 直接接続・単一文クエリ・接続プールと清掃・破棄（[ADR 0034](../docs/decisions/0034-p1-postgresql-client.md)） |
| [14-browser-js](14-browser-js/) | 生成した ES module を HTML から import して `invoke(args, host)` を呼ぶブラウザ利用例（Node.js・npm・Wasm 不要） | `--emit js` の生成物と再生成手順、最低対応ブラウザ（ADR 0039） |
| [15-script-bench](15-script-bench/) | スクリプトとして直接実行する速さの基準 3 種（引数を数える・標準入力を数える・整数の反復）と測定スクリプト | `sigil <ファイル>` と `--allow`、測定の手順と結果（[docs/script-speed-measurement.md](../docs/script-speed-measurement.md)、[ADR 0096](../docs/decisions/0096-p3-1-script-run.md)） |
| [16-repl-bench](16-repl-bench/) | 対話実行（`sigil repl`）の速さの測定スクリプト（空に近い入力・定義を溜めたセッションでの 1 入力・整数の反復。`phases.sh` は 1 入力の固定費の段ごとの内訳） | `sigil repl` の 1 入力の応答の測り方と結果（[docs/repl-speed-measurement.md](../docs/repl-speed-measurement.md)、[ADR 0097](../docs/decisions/0097-p3-2-repl.md)） |
| [17-kagami-proof](17-kagami-proof/) | Kagami Sigil 化 段 0f 実証コード（列幅配分 `spread`・HTML 幅解析 `legacy_width`・行折り返し `wrap_lines`・`Map` 集約） | 段 0a〜0e の新部品（String 操作、`Float.min`/`parse_float`、`List.set`/`sort`、`Map`、`break`/`continue`）の組み合わせと評価器・ネイティブ一致 |
| [18-mnist-154byte](18-mnist-154byte/) | Miles Cranmer さんの154バイト Python MNIST 分類プログラムを Sigil で書き直したもの（683行） | 宣言と、標準ライブラリに無い三角関数・逆フーリエ変換・64ビットあふれ乗算を自前で書く分だけ長くなる対比。テスト1万枚で9,511枚正解、Python 版と判定全一致（実測） |

## 実行のしかた

`sigil run` / `check` / `build` は、モジュールの名前と根からのパスが一致するファイルだけを扱います（根は既定でカレントディレクトリ、`--root <dir>` で変更。[ADR 0021](../docs/decisions/0021-module-unit-and-visibility.md)）。多くのサンプルの `module` の名前（たとえば `examples.control`）は、このリポジトリの配置とは一致しないので、`examples/` の下からそのまま実行はできません。根の下に名前どおりのパスで複製して実行します。`module main` の `06-service`・`11-web-router`・`12-bearer-auth` は、各ディレクトリを根にして直接実行できます（`sigil check --root examples/11-web-router examples/11-web-router/main.sigil`）。

```bash
root=$(mktemp -d)
mkdir -p "$root/examples"
cp examples/05-control/control.sigil "$root/examples/control.sigil"   # module examples.control
# 複製したファイルを編集したら、検査の前に sigil fmt "$root/examples/control.sigil" を実行する
sigil check --root "$root" "$root/examples/control.sigil"
sigil run --root "$root" "$root/examples/control.sigil" sign 5   # 1 を表示
```

サンプルの名前とパスは言語サーバーの試験と `effects.spec` の golden が固定しているので、ファイルは動かさずに複製して使います。

## 採用した構文（候補 C）の約束

- 関数はシグネチャの後に `intent` → `requires` → `ensures` → `effects` の 4 節を、この順にすべて書く。空の節は `none` と書く。
- モジュールの宣言・型の宣言・関数のシグネチャと 4 節が「仕様」であり、人間がレビューするのはこの部分だけ。関数の本体（`{ ... }`）は含まない（[ADR 0008](../docs/decisions/0008-m0-notation.md) の決定 7）。
- ファイルの先頭に `module` の宣言を書き、`targets`（出力先）→ `trust`（信頼基盤か）の 2 節をすべて書く（[ADR 0008](../docs/decisions/0008-m0-notation.md)）。
- 総称型の括弧は `<>`（型の位置だけ）。値を返す関数は `return` で返す。`if`・`while` は文で、値を選ぶ分岐は `match` で書く。脱出するクロージャには `move` を付ける。
- 事後条件の中では戻り値を `result` で、呼び出し前の値を `old(式)` で参照する。篩型（`type T = B where 条件;`）の中では対象の値を `self` で参照し、`T.check(v)` で `Option<T>` に変換する。
- `effects` 節は `of(...)` を先に、カテゴリを文字の順に並べ、下位がそろったら上位に畳む。`targets` も文字の順に並べる。
- 失敗しうる処理は `Result` で返し、`?` で早期に返す。
- コメントは `//` だけ。型・列挙型の値は大文字始まり、関数・変数は小文字の `_` 区切り。文は `;` で終える。比較は連鎖させず、`&&` と `||` を混ぜるときは括弧を付ける。式は途中で折り返さない（[ADR 0009](../docs/decisions/0009-lexical-and-grammar.md)）。
- 正規形は、公式の整形器 `sigil fmt` が出力し、`sigil fmt --check` が検査する形とする。`sigil check` は、正規形でないこと自体を理由にエラーとしない（構文解析が受け付けない形は、これまでどおり構文エラー）。リポジトリの中では、試験と CI で正規形を守る（[ADR 0103](../docs/decisions/0103-canonical-form-enforcement.md) の決定 D。[ADR 0002](../docs/decisions/0002-syntax-family.md) の規則 1 の補足）。

比較の詳細と根拠の限界は [ADR 0002](../docs/decisions/0002-syntax-family.md) を参照してください。

## 次に検討すること

- 篩型の検査を静的に行うか（P0 は実行時検査。[ADR 0006](../docs/decisions/0006-p0-scope-and-bootstrap.md)）
- 処理系ができた段階での、3 候補の生成エラー率の計測
