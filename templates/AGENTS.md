<!-- 利用するプロジェクトのルートに AGENTS.md として置く。既存のファイルがあれば、この節を追記する。 -->

## Sigil での作業手順

編集前に [llms.txt](https://github.com/goodnasubi/sigil/blob/main/llms.txt) で言語の概要と制約を確認する。
[公式レシピ](https://github.com/goodnasubi/sigil/blob/main/docs/recipes/README.md) から目的に近い例を探し、
[標準ライブラリ API 索引](https://github.com/goodnasubi/sigil/blob/main/docs/api-index/README.md) で名前・型・効果を確認する。
リンク先は main の文書なので、利用中の版との違いに注意する。

### 例と確認手順

`hello.sigil` で挨拶を表示する例。呼び出す関数は `console.log`、宣言する効果は `console`。

```sigil
module hello
  targets server
  trust none

fn greet()
  intent "挨拶を表示する"
  requires none
  ensures none
  effects console
{
  console.log(&"こんにちは");
}
```

編集後は次の順で確認する。実際の作業では `hello.sigil` を変更したファイルのパスに置き換える。

```sh
sigil fmt hello.sigil
sigil check hello.sigil
sigil spec hello.sigil
```

1. 整形後の差分を確認する。
2. 検査で効果の過不足を指摘されたら、呼び出し先まで調べる。検査を通すために宣言を広げない。意図しない処理を取り除き、必要な効果だけを宣言する。
3. 仕様の出力を読み、意図・事前条件・事後条件・効果が依頼内容と合っているか確認してからレビューに渡す。

### 環境と困ったときの確認先

ネイティブ実行ファイルの生成は Linux x86-64 のみ対応。
詰まったら診断文とレシピの「よくある誤りとその診断」を照合する。
[Issues](https://github.com/goodnasubi/sigil/issues) に試行結果を共有するときは、診断文やコードから秘密情報・個人情報を除く。
