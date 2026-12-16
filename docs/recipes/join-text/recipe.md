# 文字列と整数をつないで出力する

- 識別子: `recipe.join-text`
- 題材: 文字列の連結と整数の文字列化
- 必要な許可: `console`

## 何ができるか

標準入力の 1 行の整数を読み、「合計: 42 件」のように文字列と整数をつないだ 1 行を出力する。

## コード

`main.sigil` の全文（このブロックは `scripts/recipes.py sync` が作る。手で直さない）。

<!-- code:begin -->
```sigil
module main
  targets server
  trust none

pub fn main() -> Int
  intent "標準入力の 1 行の整数 n を読み、「合計: n 件」のように文字列と整数を空白でつないだ 1 行を出力する（負数も扱う）。不正な入力なら何も出力せず終了コード 1 で終わる"
  requires none
  ensures none
  effects console
{
  match console.read_line() {
    Option.Some(line) => {
      match line.trim().parse_int() {
        Result.Ok(n) => {
          let digits = n.to_string();
          let mut parts = List.new();
          parts.push("合計:");
          parts.push(digits);
          parts.push("件");
          let text = parts.join(&" ");
          console.log(&text);
          return 0;
        }
        Result.Err(e) => {
          console.err(&"整数でない");
          return 1;
        }
      }
    }
    Option.None => {
      console.err(&"入力が無い");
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
  意図: 標準入力の 1 行の整数 n を読み、「合計: n 件」のように文字列と整数を空白でつないだ 1 行を出力する（負数も扱う）。不正な入力なら何も出力せず終了コード 1 で終わる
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
cd docs/recipes/join-text
# main.sigil を編集したら、検査の前に sigil fmt main.sigil を実行する
sigil check main.sigil
# 整数をつなぐ
printf '42
' | sigil --allow console main.sigil
```

動作の確認に使う条件（`scripts/recipes.py check` が全件を実行する）:

| ケース | 引数 | 標準入力 | 環境変数 | 許可 | 期待する終了コード | 期待する標準出力 |
|---|---|---|---|---|---|---|
| 整数をつなぐ | なし | '42\n' | なし | （既定） | 0 | '合計: 42 件\n' |
| 0 | なし | '0\n' | なし | （既定） | 0 | '合計: 0 件\n' |
| 負の数 | なし | '-5\n' | なし | （既定） | 0 | '合計: -5 件\n' |
| Int の最小値 | なし | '-9223372036854775808\n' | なし | （既定） | 0 | '合計: -9223372036854775808 件\n' |
| 桁の多い数 | なし | '1000000\n' | なし | （既定） | 0 | '合計: 1000000 件\n' |
| 整数でない入力（失敗の例） | なし | 'abc\n' | なし | （既定） | 1 | '' |
<!-- run:end -->

## 書き方のポイント

- 文字列の一覧を区切り文字でつなぐのは `parts.join(&" ")`（`List<String>` の `join`。効果なし・失敗しない。空の一覧は空文字列、要素 1 つは区切りなし。区切りの付け方（先頭・末尾）を手で書かずに済む）。
- `String` どうしをつなぐのは `a.concat(&b)`（効果なし・失敗しない。`a` の直後に `b` を続けた新しい `String` を返し、引数は変えない。多バイト文字も妥当なまま）。`+` は数だけで、`String` には使えない。
- 文字列の内容が等しいかは、所有する `String` どうしを `a == b`、文字列リテラルとなら `a == "abc"` と書いて比べる。両辺に `&` は付けない。比較後も `a` と `b` を使える。
- `Int` を `String` にするのは `n.to_string()`（効果なし・失敗しない。負数は先頭に `-`、`Int.min_value()` も正しく出る。`console.log(&n)` と同じ表記）。他の言語の `to_str`・`to_text` は無い。
- 画面に出すだけなら、つなげずに `console.log(&n)` で `Int` をそのまま出せる。
- 引数を書き換える関数は `&mut` で受け取り、呼び出しも `&mut out` と書く。

## よくある誤りとその診断

下の例は `mistakes/` に置いてあり、`sigil check` が必ず表の診断コードで落ちる（診断コードの一覧は [../diagnostic-codes.md](../diagnostic-codes.md)）。

<!-- mistakes:begin -->
| 誤り | 診断コード | `kind` | 直し方 | 例 |
|---|---|---|---|---|
| `+` で `String` どうしをつなぐ（`+` は数だけ） | `E3029` | `OperandTypes` | 2 つなら `a.concat(&b)`、一覧を区切り文字でつなぐなら `parts.join(&" ")` を使う（どちらも新しい `String` を返し、引数は変わらない） | [mistakes/plus-concat/main.sigil](mistakes/plus-concat/main.sigil) |
| `Int` を `String` にするメソッドを他の言語の名前（`to_str`・`to_text` など）で呼ぶ。標準の名前は `to_string` | `E3034` | `NoSuchMember` | `n.to_string()` を使う（全ての `Int` で正しい 10 進の文字列を返す）。出力だけなら `console.log(&n)` は `Int` をそのまま受け取る | [mistakes/int-to-string/main.sigil](mistakes/int-to-string/main.sigil) |
<!-- mistakes:end -->
