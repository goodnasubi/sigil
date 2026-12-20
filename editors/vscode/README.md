# Sigil — VS Code 拡張（シンタックスハイライト）

`.sigil` ファイルのシンタックスハイライトを提供する最小構成の VS Code 拡張。
文法本体は `syntaxes/sigil.tmLanguage.json`（TextMate 文法、scopeName は `source.sigil`）。

## 使い方

VS Code でこのフォルダを拡張として読み込む（`code --extensionDevelopmentPath=editors/vscode`、
またはこのフォルダを `~/.vscode/extensions/` 配下へ置く）。

## 文法の範囲

キーワード・コメント・文字列・数値・効果カテゴリは、処理系の字句解析
（`src/lexer.rs`）と ADR 0009（字句と文法）、効果表（`src/effects.rs`）に合わせている。
将来予約語（`async` など、字句エラーになる語）は不正な語として表示する。

## GitHub Linguist への登録について

この文法は、将来 GitHub Linguist へ「Sigil」言語として登録申請する際の必須部品を
先に用意したもの。登録には文法のほかにサンプルコードと使用実績
（過去 1 年に公開リポジトリで 2,000 ファイル以上、作者分は差し引かれる）が必要で、
現状は実績不足のため申請していない。申請時はこのフォルダを文法リポジトリとして
切り出し、Linguist の `script/add-grammar` で取り込む形を想定する。

## ライセンス

MIT（リポジトリ直下の `LICENSE` と同じ）。Linguist が受け付けるライセンスである。
文法リポジトリとして切り出す際は、直下の `LICENSE` を同梱する。
