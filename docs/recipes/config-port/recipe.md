# 設定ファイルと環境変数からポート番号を決める

- 識別子: `recipe.config-port`
- 題材: Result と Option の扱い・範囲の検査
- 必要な許可: `console`, `env.args`, `env.get=APP_PORT`, `fs.read={dir}`

## 何ができるか

引数 1 を設定ファイルとし、その 1 行目の整数をポート番号（1〜65535）として出力する。環境変数 `APP_PORT` があれば、設定ファイルを読まずにそちらを優先する。不正なら何も出力せず終了コード 1 で終わる。

## コード

`main.sigil` の全文（このブロックは `scripts/recipes.py sync` が作る。手で直さない）。

<!-- code:begin -->
```sigil
module main
  targets server
  trust none

pub fn main() -> Int
  intent "設定ファイル（引数 1）の 1 行目のポート番号を出力する。環境変数 APP_PORT があればそれを優先する。1〜65535 の整数でなければ何も出力せず終了コード 1"
  requires none
  ensures none
  effects console, env, fs.read
{
  let args = env.args();
  if args.len() != 1 {
    console.err(&"使い方: <設定ファイル>");
    return 2;
  }
  let mut text = "".clone();
  match env.get(&"APP_PORT") {
    Option.Some(v) => {
      text = v;
    }
    Option.None => {
      let mut cfg_name = "".clone();
      match args.get(0) {
        Option.Some(s) => {
          cfg_name = s.clone();
        }
        Option.None => {}
      }
      match fs.read(&Path.new(&cfg_name)) {
        Result.Ok(body) => {
          let ls = body.lines();
          match ls.get(0) {
            Option.Some(first) => {
              text = first.clone();
            }
            Option.None => {}
          }
        }
        Result.Err(e) => {
          console.err(&"設定ファイルを読めない");
          return 1;
        }
      }
    }
  }
  match text.trim().parse_int() {
    Result.Ok(port) => {
      if port < 1 || port > 65535 {
        console.err(&"ポート番号が範囲外");
        return 1;
      }
      console.log(&port);
      return 0;
    }
    Result.Err(e) => {
      console.err(&"整数でない");
      return 1;
    }
  }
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
  意図: 設定ファイル（引数 1）の 1 行目のポート番号を出力する。環境変数 APP_PORT があればそれを優先する。1〜65535 の整数でなければ何も出力せず終了コード 1
  引数: なし
  戻り値: Int
  事前条件: なし
  事後条件: なし
  効果: コンソールに出力する、環境変数・起動引数を読む、ファイルを読む
```
<!-- spec:end -->

## 実行手順

実行は既定で全ての効果を拒否する。必要な許可は `--allow` で 1 つずつ与える。

<!-- run:begin -->
```sh
cd docs/recipes/config-port
# main.sigil を編集したら、検査の前に sigil fmt main.sigil を実行する
sigil check main.sigil
# 設定ファイルの値（用意するファイル: cfg.txt）
sigil --allow console --allow env.args --allow env.get=APP_PORT --allow fs.read=. --raw-argv main.sigil 'cfg.txt'
```

動作の確認に使う条件（`scripts/recipes.py check` が全件を実行する）:

| ケース | 引数 | 標準入力 | 環境変数 | 許可 | 期待する終了コード | 期待する標準出力 |
|---|---|---|---|---|---|---|
| 設定ファイルの値 | `cfg.txt` | なし | なし | （既定） | 0 | '8080\n' |
| 環境変数が優先 | `cfg.txt` | なし | APP_PORT=9000 | （既定） | 0 | '9000\n' |
| 範囲外（失敗の例） | `cfg.txt` | なし | なし | （既定） | 1 | '' |
| 整数でない（失敗の例） | `cfg.txt` | なし | なし | （既定） | 1 | '' |
<!-- run:end -->

## 書き方のポイント

- 優先順位は `match env.get(&"APP_PORT")` の `Option.Some`・`Option.None` で書く。ファイルは `Option.None` の腕でだけ読む。
- `parse_int` は `Result`、`env.get` と `List.get` は `Option`。腕の名前（`Result.Ok`・`Option.Some`）が型と合わないと `PatternMismatch`。
- `Option` の値を作るときは、式として `Option.Some(値)` または `Option.None` と書く。`let port = Option.Some(80);` なら `Option<Int>` と推論される。`Option.None` で中身の型が使い方からも決まらないときは `let port: Option<Int> = Option.None;` と型を明記する。
- 範囲の検査は `if port < 1 || port > 65535`。範囲外・整数でない・読めない、のいずれも標準出力に出さず終了コード 1。
- 設定の既定値に危険な値（外へ公開するアドレスでの認証なしの待ち受けなど）を書かない。ここは数を出力するだけ。
- 引数を読む入口なので、実行は `--raw-argv` を付ける。

## よくある誤りとその診断

下の例は `mistakes/` に置いてあり、`sigil check` が必ず表の診断コードで落ちる（診断コードの一覧は [../diagnostic-codes.md](../diagnostic-codes.md)）。

<!-- mistakes:begin -->
| 誤り | 診断コード | `kind` | 直し方 | 例 |
|---|---|---|---|---|
| `parse_int` の戻り値（`Result`）を `Option` のパターンで分ける | `E3085` | `PatternMismatch` | `Result.Ok(n)` と `Result.Err(e)` の 2 つの腕で分ける | [mistakes/result-as-option/main.sigil](mistakes/result-as-option/main.sigil) |
<!-- mistakes:end -->
