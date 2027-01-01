# 例 18: 154バイト MNIST 分類プログラムの Sigil 版

Miles Cranmer さんの154バイト Python 版（重み込み）を Sigil で書き直したものです。

出典:

- 参考にしたショート動画: https://youtube.com/shorts/Mq55J317a00
- 元投稿（Miles Cranmer さん）: https://x.com/MilesCranmer/status/2137236204248764563

## 何をするか

手書き数字の画像（MNIST テスト1万枚）を読み、0〜9 の判定を1行ずつ出力し、最後に正解数を出力します。

仕組みは Python 版と同じです。画像の勾配を2回取って元の画像と掛け、逆フーリエ変換で57個の数に圧縮します。重み570個は57文字の文字列から、文字コードを11〜20乗して64ビットのあふれで生成します。0〜9 のスコアのうち最小のものが答えです。

## 実測（2027-01-02）

- Sigil 版: 683行・19,122バイト（Python 版154バイトの約124倍）
- MNIST テスト1万枚で9,511枚正解（95.11%）。Python 版と判定は10,000/10,000一致
- 長くなる理由: 意図・事前条件・事後条件・効果の宣言、標準ライブラリに無い三角関数と逆フーリエ変換（定数表と分離形の変換で自前実装）、桁あふれで異常停止する `Int` に合わせた64ビットあふれ乗算の組み立て直し

## 入力と実行

入力は `data/test.bin`（カレントディレクトリからの相対パス）です。形式は、画像10000枚（各28x28バイト、画素は0〜255）を並べた後ろに、ラベル10000バイトを並べたバイナリです。このファイルはリポジトリに入れていません。MNIST のテストデータ（t10k-images / t10k-labels）から、ヘッダーを除いた本体をこの順に連結して作ります。

`module mnist154` なので、[examples の実行のしかた](../README.md) のとおり、根の下に名前どおりのパスで複製して実行します。

```bash
root=$(mktemp -d)
cp examples/18-mnist-154byte/mnist154.sigil "$root/mnist154.sigil"
mkdir -p "$root/data"   # ここに data/test.bin を置く
sigil check --root "$root" "$root/mnist154.sigil"
sigil build --root "$root" "$root/mnist154.sigil" main -o "$root/mnist154-native"
(cd "$root" && ./mnist154-native | tail -1)   # 9511 が出れば実測どおり
```
