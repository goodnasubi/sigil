# 標準入力の整数の合計

- 識別子: `recipe.stdin-sum`
- 題材: 標準入力と整数の処理
- 必要な許可: `console`

## 何ができるか

標準入力の各行を整数として読み、合計を 1 行で出力する。空行は無視する。整数でない行があれば、標準出力には何も出さず、標準エラーへ理由を書いて終了コード 1 で終わる。

## コード

`main.sigil` の全文（このブロックは `scripts/recipes.py sync` が作る。手で直さない）。

<!-- code:begin -->
```sigil
module main
  targets server
  trust none

pub fn main() -> Int
  intent "標準入力の各行の整数を合計して出力する。空行は無視し、整数でない行があれば何も出力せず終了コード 1 で終わる"
  requires none
  ensures none
  effects console
{
  let mut sum = 0;
  let mut more = true;
  while more {
    match console.read_line() {
      Option.Some(line) => {
        let text = line.trim();
        if text.byte_len() > 0 {
          match text.parse_int() {
            Result.Ok(n) => {
              sum = sum + n;
            }
            Result.Err(e) => {
              console.err(&"整数でない行がある");
              return 1;
            }
          }
        }
      }
      Option.None => {
        more = false;
      }
    }
  }
  console.log(&sum);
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
  意図: 標準入力の各行の整数を合計して出力する。空行は無視し、整数でない行があれば何も出力せず終了コード 1 で終わる
  引数: なし
  戻り値: Int
  事前条件: なし
  事後条件: なし
  効果: コンソールに出力する
```
<!-- spec:end -->

## 実行手順

実行は既定で全ての効果を拒否する。必要な許可は `--allow` で 1 つずつ与える。

<!-- run:begin -->
```sh
cd docs/recipes/stdin-sum
# main.sigil を編集したら、検査の前に sigil fmt main.sigil を実行する
sigil check main.sigil
# 合計
printf '1
2
3
' | sigil --allow console main.sigil
```

動作の確認に使う条件（`scripts/recipes.py check` が全件を実行する）:

| ケース | 引数 | 標準入力 | 環境変数 | 許可 | 期待する終了コード | 期待する標準出力 |
|---|---|---|---|---|---|---|
| 合計 | なし | '1\n2\n3\n' | なし | （既定） | 0 | '6\n' |
| 空行と負数 | なし | '10\n\n-4\n' | なし | （既定） | 0 | '6\n' |
| 空入力は 0 | なし | なし | なし | （既定） | 0 | '0\n' |
| 整数でない行（失敗の例） | なし | '1\nx\n' | なし | （既定） | 1 | '' |
<!-- run:end -->

## 書き方のポイント

- 標準入力は `console.read_line()`（`Option<String>`、効果は `console`）で 1 行ずつ読む。行末の改行（LF または CRLF）を除いた文字列が `Option.Some` に入る。空行は `Option.Some("")`、入力の終わり（EOF）で読む行がなければ `Option.None`。
- 繰り返しは `while` と `let mut`。`for`・`loop`・`in` は使えない（`in` は予約語）。
- 文字列から整数へは `text.parse_int()`（`Result<Int, ParseError>`）。`match` の腕は `Result.Ok(n)`・`Result.Err(e)` と型名から書く。
- 出力は `console.log(&値)`（`Int` をそのまま受け取る。`&` を付けて借用で渡す）。標準エラーは `console.err(&"…")`。
- 失敗は終了コードで返す（`main` の戻り値の `Int` の下位 8 ビット）。

## よくある誤りとその診断

下の例は `mistakes/` に置いてあり、`sigil check` が必ず表の診断コードで落ちる（診断コードの一覧は [../diagnostic-codes.md](../diagnostic-codes.md)）。

<!-- mistakes:begin -->
| 誤り | 診断コード | `kind` | 直し方 | 例 |
|---|---|---|---|---|
| `String` に存在しないメソッド（`to_int`）を呼ぶ。整数への変換は `parse_int`（戻り値は `Result<Int, ParseError>`） | `E3034` | `NoSuchMember` | `text.parse_int()` を `match` で `Result.Ok`・`Result.Err` に分ける | [mistakes/no-such-method/main.sigil](mistakes/no-such-method/main.sigil) |
| 標準入力を読む・出力するのに `effects` 節へ `console` を書かない | `E3082` | `EffectMissing` | 診断の `suggestions` のとおり `effects console` と書く（効果は推論されず、書き漏れは誤り） | [mistakes/missing-effect/main.sigil](mistakes/missing-effect/main.sigil) |
| 他の言語の `for … in` で繰り返す（`in` は予約語） | `E1008` | `FutureReservedWord` | `while` と `let mut` の添字・フラグで繰り返す | [mistakes/for-in-loop/main.sigil](mistakes/for-in-loop/main.sigil) |
<!-- mistakes:end -->
