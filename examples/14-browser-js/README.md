# 14-browser-js: ブラウザ利用例（ADR 0039 決定 4）

Sigil のソース `app/main.sigil` から生成した ES module `counter.mjs` を、
手書きの `index.html` の `<script type="module">` から import して
`invoke(args, host)` を呼ぶ最小の利用例です。
実行に Node.js・npm・Wasm は要りません。DOM 描画の仕組みは作らず、
結果の表示は HTML 側の数行だけです。

## 実行のしかた

ES module は `file://` からは読み込めない（ブラウザの CORS 制限）ため、
静的 HTTP サーバーでこのディレクトリを配信して開きます。たとえば:

```bash
cd examples/14-browser-js
python3 -m http.server 8000
# ブラウザで http://127.0.0.1:8000/ を開く
```

表示は次のとおりです（`invoke([10n], host)` の `console.log` 記録と戻り値）。

```text
log: 55
value: 55
```

## 生成物の再生成

`counter.mjs` は生成物です。手で編集せず、リポジトリの根から次で再生成します。

```bash
sigil build --emit js --root examples/14-browser-js \
  examples/14-browser-js/app/main.sigil main \
  -o examples/14-browser-js/counter.mjs
```

生成物が古くなっていないことは `tests/js_browser_879.rs` が
再生成結果との一致で固定し、同じ試験が実ブラウザでこの `index.html` の
import 実行も確認します。

## 対応ブラウザ

生成物が要求するのは ES modules・BigInt・Uint8Array・厳格な UTF-8 変換
（`TextEncoder`／`TextDecoder`）です。最低対応版は、BigInt を備える
Chromium 67・Firefox 68・Safari（WebKit）14 とします（要求機能からの
机上の見積もりで、古い版での実機確認はしていません）。
実ブラウザでの比較試験（Chromium／Firefox／WebKit と SIR 評価器の一致）は
`tests/js_browser_879.rs` と CI の `browser` ジョブで行います。
