# 引数と環境変数を読む

- 識別子: `recipe.env-args`
- 題材: 環境変数・引数の読み取り（効果の宣言）
- 必要な許可: `console`, `env.args`, `env.get=GREETING`

## 何ができるか

起動引数の個数と、環境変数 `GREETING`（無ければ `hello`）を出力する。環境変数は名前を指定した読み取りだけを許す。

## コード

`main.sigil` の全文（このブロックは `scripts/recipes.py sync` が作る。手で直さない）。

<!-- code:begin -->
```sigil
module main
  targets server
  trust none

pub fn main() -> Int
  intent "引数の個数と、環境変数 GREETING（無ければ hello）を出力する。環境変数は名前を指定した読み取りだけを許す"
  requires none
  ensures none
  effects console, env
{
  let args = env.args();
  console.log(&args.len());
  match env.get(&"GREETING") {
    Option.Some(value) => {
      console.log(&value);
    }
    Option.None => {
      console.log(&"hello");
    }
  }
  return 0;
}
```
<!-- code:end -->

## 仕様表示（効果の一覧）

`sigil spec main.sigil` の出力。人間は、コードを読まずにこれで意図・契約・効果を確かめる。効果は推論と一致しなければ検査が落ちる（書き漏れも余計も誤り）。

<!-- spec:begin -->
```text
モジュール main
  出力先: サーバー
  信頼基盤: いいえ

関数 main（公開）
  意図: 引数の個数と、環境変数 GREETING（無ければ hello）を出力する。環境変数は名前を指定した読み取りだけを許す
  引数: なし
  戻り値: Int
  事前条件: なし
  事後条件: なし
  効果: コンソールに出力する、環境変数・起動引数を読む
```
<!-- spec:end -->

## 実行手順

実行は既定で全ての効果を拒否する。必要な許可は `--allow` で 1 つずつ与える。

<!-- run:begin -->
```sh
cd docs/recipes/env-args
# main.sigil を編集したら、検査の前に sigil fmt main.sigil を実行する
sigil check main.sigil
# 引数 2 個・環境変数あり
GREETING='こんにちは' sigil --allow console --allow env.args --allow env.get=GREETING --raw-argv main.sigil 'a' 'b'
```

動作の確認に使う条件（`scripts/recipes.py check` が全件を実行する）:

| ケース | 引数 | 標準入力 | 環境変数 | 許可 | 期待する終了コード | 期待する標準出力 |
|---|---|---|---|---|---|---|
| 引数 2 個・環境変数あり | `a` `b` | なし | GREETING=こんにちは | （既定） | 0 | '2\nこんにちは\n' |
| 引数なし・環境変数なし | なし | なし | なし | （既定） | 0 | '0\nhello\n' |
| 環境変数の許可が無いと止まる（失敗の例） | なし | なし | なし | `console`, `env.args` | 70 | '0\n' |
<!-- run:end -->

## 書き方のポイント

- 宣言する効果は `env`（読み取りの種類は書かない）。実行時の許可は細かく、`--allow env.args`（引数）・`--allow env.get=名前`（その名前の環境変数だけ）と分ける。許可が無い読み取りは止まる（終了コード 70）。
- 引数を受け取る入口は、型つきの引数（`main(n: Int)`）にするか、仮引数なしの `main` に `--raw-argv` を付けて `env.args()` で読む。このレシピは後者。
- 環境変数は `env.get(&"名前")`（`Option<String>`）。無いときの既定値は `match` の `Option.None` の腕で決める。

## よくある誤りとその診断

下の例は `mistakes/` に置いてあり、`sigil check` が必ず表の診断コードで落ちる（診断コードの一覧は [../diagnostic-codes.md](../diagnostic-codes.md)）。

<!-- mistakes:begin -->
| 誤り | 診断コード | `kind` | 直し方 | 例 |
|---|---|---|---|---|
| `effects` 節に実行時の許可名（`env.args`）を書く。宣言できる効果は `env` | `E3080` | `UnknownEffect` | 宣言は `effects env`。`env.args`・`env.get=名前` は実行時の `--allow` に書く | [mistakes/dotted-effect/main.sigil](mistakes/dotted-effect/main.sigil) |
| `env.args()` を呼ぶのに `effects` 節へ `env` を書かない | `E3082` | `EffectMissing` | `effects console, env` と書く | [mistakes/missing-env/main.sigil](mistakes/missing-env/main.sigil) |
<!-- mistakes:end -->
