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

fn append_text(out: &mut Bytes, text: &String)
  intent "文字列を Bytes の末尾へ足す（String どうしを連結する演算は無いので、Bytes を経由する）"
  requires none
  ensures none
  effects none
{
  out.extend(&text.as_bytes());
}

fn append_int(out: &mut Bytes, n: Int)
  intent "0 以上の整数を 10 進の文字として Bytes の末尾へ足す（Int を String にする関数は無いので、桁を取り出して足す）"
  requires n >= 0
  ensures none
  effects none
{
  let mut div = 1;
  while n / div >= 10 {
    div = div * 10;
  }
  let mut rest = n;
  while div > 0 {
    out.push(48 + rest / div);
    rest = rest % div;
    div = div / 10;
  }
}

pub fn main() -> Int
  intent "標準入力の 1 行の整数 n（0 以上）を読み、「合計: n 件」のように文字列と整数をつないだ 1 行を出力する。不正な入力なら何も出力せず終了コード 1 で終わる"
  requires none
  ensures none
  effects console
{
  match console.read_line() {
    Option.Some(line) => {
      match line.trim().parse_int() {
        Result.Ok(n) => {
          if n < 0 {
            console.err(&"負の数は扱わない");
            return 1;
          }
          let mut out = Bytes.new();
          append_text(&mut out, &"合計: ");
          append_int(&mut out, n);
          append_text(&mut out, &" 件");
          match out.to_string_utf8() {
            Result.Ok(text) => {
              console.log(&text);
              return 0;
            }
            Result.Err(e) => {
              console.err(&"UTF-8 として不正");
              return 1;
            }
          }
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

関数 append_text（非公開）
  意図: 文字列を Bytes の末尾へ足す（String どうしを連結する演算は無いので、Bytes を経由する）
  引数: out を書き換える（Bytes）、text を読む（String）
  戻り値: なし
  事前条件: なし
  事後条件: なし
  効果: なし

関数 append_int（非公開）
  意図: 0 以上の整数を 10 進の文字として Bytes の末尾へ足す（Int を String にする関数は無いので、桁を取り出して足す）
  引数: out を書き換える（Bytes）、n を受け取る（Int）
  戻り値: なし
  事前条件: n >= 0
  事後条件: なし
  効果: なし

関数 main（公開）
  意図: 標準入力の 1 行の整数 n（0 以上）を読み、「合計: n 件」のように文字列と整数をつないだ 1 行を出力する。不正な入力なら何も出力せず終了コード 1 で終わる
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
| 桁の多い数 | なし | '1000000\n' | なし | （既定） | 0 | '合計: 1000000 件\n' |
| 整数でない入力（失敗の例） | なし | 'abc\n' | なし | （既定） | 1 | '' |
<!-- run:end -->

## 書き方のポイント

- `String` どうしをつなぐ `+` や `concat` 相当の関数は、利用側には無い。文字列は `Bytes` を経由してつなぐ: `Bytes.new()` → `out.extend(&text.as_bytes())` → `out.to_string_utf8()`（`Result<String, String>`）。
- `Int` を `String` にする関数も無い（欠けの記録は [../api-index/gaps.md](../api-index/gaps.md)。標準ライブラリの部品の不足で、このレシピは回避の書き方）。桁を `/` と `%` で取り出し、`48 + 桁` を `out.push(…)` で足す。
- 画面に出すだけなら、つなげずに `console.log(&n)` で `Int` をそのまま出せる。
- 引数を書き換える関数は `&mut` で受け取り、呼び出しも `&mut out` と書く。

## よくある誤りとその診断

下の例は `mistakes/` に置いてあり、`sigil check` が必ず表の診断コードで落ちる（診断コードの一覧は [../diagnostic-codes.md](../diagnostic-codes.md)）。

<!-- mistakes:begin -->
| 誤り | 診断コード | `kind` | 直し方 | 例 |
|---|---|---|---|---|
| `+` で `String` どうしをつなぐ（`+` は数だけ） | `E3029` | `OperandTypes` | `Bytes` に `extend(&s.as_bytes())` で足し、最後に `to_string_utf8()` で `String` に戻す | [mistakes/plus-concat/main.sigil](mistakes/plus-concat/main.sigil) |
| `Int` を `String` にするメソッド（`to_string`）を呼ぶ。標準にそのような関数は無い | `E3034` | `NoSuchMember` | 桁を取り出して `Bytes` へ足す（このレシピの `append_int`）。出力だけなら `console.log(&n)` は `Int` をそのまま受け取る | [mistakes/int-to-string/main.sigil](mistakes/int-to-string/main.sigil) |
<!-- mistakes:end -->
