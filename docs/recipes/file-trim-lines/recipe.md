# ファイルを読み、行を整えて別のファイルへ書く

- 識別子: `recipe.file-trim-lines`
- 題材: ファイルの読み書き
- 必要な許可: `console`, `env.args`, `fs.read={dir}`, `fs.write={dir}`

## 何ができるか

引数 1 のファイルを読み、各行の前後の空白を除いて引数 2 のファイルへ書く。読めなければ何も書かず終了コード 1 で終わる。

## コード

`main.sigil` の全文（このブロックは `scripts/recipes.py sync` が作る。手で直さない）。

<!-- code:begin -->
```sigil
module main
  targets server
  trust none

pub fn main() -> Int
  intent "引数 1 のファイルを読み、各行の前後の空白を除いて引数 2 のファイルへ書く。読めなければ何も書かず終了コード 1"
  requires none
  ensures none
  effects console, env, fs
{
  let args = env.args();
  if args.len() != 2 {
    console.err(&"使い方: <入力> <出力>");
    return 2;
  }
  let mut src_name = "".clone();
  match args.get(0) {
    Option.Some(s) => {
      src_name = s.clone();
    }
    Option.None => {}
  }
  let mut dst_name = "".clone();
  match args.get(1) {
    Option.Some(s) => {
      dst_name = s.clone();
    }
    Option.None => {}
  }
  match fs.read(&Path.new(&src_name)) {
    Result.Ok(text) => {
      let lines = text.lines();
      let mut out = Bytes.new();
      let mut i = 0;
      while i < lines.len() {
        match lines.get(i) {
          Option.Some(line) => {
            out.extend(&line.trim().as_bytes());
            out.push(10);
          }
          Option.None => {}
        }
        i = i + 1;
      }
      match fs.write_bytes(&Path.new(&dst_name), &out, 1048576) {
        Result.Ok(done) => {
          return 0;
        }
        Result.Err(e) => {
          console.err(&"書けなかった");
          return 1;
        }
      }
    }
    Result.Err(e) => {
      console.err(&"読めなかった");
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
  意図: 引数 1 のファイルを読み、各行の前後の空白を除いて引数 2 のファイルへ書く。読めなければ何も書かず終了コード 1
  引数: なし
  戻り値: Int
  事前条件: なし
  事後条件: なし
  効果: コンソールに出力する、環境変数・起動引数を読む、ファイルを読み書きする
```
<!-- spec:end -->

## 実行手順

実行は既定で全ての効果を拒否する。必要な許可は `--allow` で 1 つずつ与える。

<!-- run:begin -->
```sh
cd docs/recipes/file-trim-lines
# main.sigil を編集したら、検査の前に sigil fmt main.sigil を実行する
sigil check main.sigil
# 前後の空白を除く（用意するファイル: in.txt）
sigil --allow console --allow env.args --allow fs.read=. --allow fs.write=. --raw-argv main.sigil 'in.txt' 'out.txt'
```

動作の確認に使う条件（`scripts/recipes.py check` が全件を実行する）:

| ケース | 引数 | 標準入力 | 環境変数 | 許可 | 期待する終了コード | 期待する標準出力 |
|---|---|---|---|---|---|---|
| 前後の空白を除く | `in.txt` `out.txt` | なし | なし | （既定） | 0 | '' |
| 入力が読めなければ何も書かない（失敗の例） | `nosuch.txt` `out.txt` | なし | なし | （既定） | 1 | '' |
| 引数の数が違う（失敗の例） | `in.txt` | なし | なし | （既定） | 2 | '' |
<!-- run:end -->

## 書き方のポイント

- ファイルの名前は `String` から `Path.new(&名前)` で作る。`fs.read(&path)` は `Result<String, IoError>`、書き込みは `fs.write_bytes(&path, &bytes, 上限)`（上限はバイト数。大きすぎる書き込みは失敗する）。
- 宣言する効果は `fs`（`fs.read` と `fs.write` は正規形では `fs` にまとまる。`sigil fmt` が直す）。実行時の許可は `--allow fs.read=ディレクトリ`・`--allow fs.write=ディレクトリ` と、範囲を絞って与える。
- 行は `text.lines()`（`List<String>`）。`lines.get(i)` は `Option<&String>`。借用した値を取り出すときは `.clone()`。
- 先頭行を後の文で使うときは、`let first = text.lines().get(0);` と書くと、一時的な一覧が文末で破棄されて参照が残せない。`let lines = text.lines(); let first = lines.get(0);` と先に一覧を変数に入れてから借り、`match first` で分ける。
- 読めなかったときに出力ファイルを作らない（`Result.Err` の腕で先に返す）。
- 危険な既定値を書かない: 許可はこのレシピの `--allow` のとおり、ディレクトリを絞る。広い許可（`fs.write=/` など）を例に使わない。

## よくある誤りとその診断

下の例は `mistakes/` に置いてあり、`sigil check` が必ず表の診断コードで落ちる（診断コードの一覧は [../diagnostic-codes.md](../diagnostic-codes.md)）。

<!-- mistakes:begin -->
| 誤り | 診断コード | `kind` | 直し方 | 例 |
|---|---|---|---|---|
| `fs.read` を呼ぶのに `effects` 節へ `fs` を書かない | `E3082` | `EffectMissing` | `effects console, env, fs`（正規形では `fs.read` と `fs.write` は `fs` にまとまる） | [mistakes/missing-fs/main.sigil](mistakes/missing-fs/main.sigil) |
| `fs.read` に `String` をそのまま渡す（引数は `&Path`） | `E3028` | `TypeMismatch` | `Path.new(&名前)` で `Path` にし、`&` を付けて渡す | [mistakes/string-as-path/main.sigil](mistakes/string-as-path/main.sigil) |
| `text.lines()` の一時的な一覧をそのまま借りて持つ（`let cur = text.lines().get(i);`。一覧は文の終わりで破棄される） | `E3051` | `TempBorrow` | 先に `let lines = text.lines();` と一覧を変数に入れ、`lines.get(i)` で借りる | [mistakes/temp-borrow/main.sigil](mistakes/temp-borrow/main.sigil) |
<!-- mistakes:end -->
