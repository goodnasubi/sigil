# 実ブラウザ試験の検証済み版の記録（Issue #945）

[ADR 0039](decisions/0039-p2-1-javascript-output.md) 決定 4・[ADR 0040](decisions/0040-p2-2-ui-model.md) 決定 7・[ADR 0042](decisions/0042-p2-4-wasm-output.md) 決定 2（決定 7 の 3 エンジン試験にも関わる）は、Chromium／Firefox／WebKit の「最低対応版」を実装時の試験記録に残すことを求めている。本書がその記録の置き場である。

## 1. 用語: 「最低対応版」の意味

本書が記録するのは **CI の実ブラウザ試験が実際に通った版（検証実績）** であり、**対応を約束する下限ではない**。

- 各エンジンについて、下表の版で試験が通ったことだけを主張する。
- それより古い版の動作は **未検証**。ADR 0040 補足の机上見積り（Chromium 67／Firefox 68／Safari 14）は、試験で一度も確認していない見積りのままである。
- 「対応を約束する下限」を決めるには、古い版での実測が別途要る（本書の範囲外）。

## 2. 検証済み版（CI 実績）

| エンジン | 版 | Playwright の配布物 | 実行時の User-Agent（CI ログ） |
|---|---|---|---|
| Chromium | 159.0.8154.6（Chrome Headless Shell） | chromium-headless-shell v1255 | `HeadlessChrome/159.0.8154.6` |
| Firefox | 159.0 | firefox v1572 | `Firefox/159.0`（`rv:159.0`） |
| WebKit | 27.2 | webkit v2388（ubuntu-26.04 ビルド） | `AppleWebKit/605.1.15 … Version/60.5 Safari/605.1.15` |

- **根拠**: GitHub Actions の CI `browser` ジョブ（PR #944 の head `0e537df` に対する実行、run 48137381057、job 147729598236）。版は同ジョブのログの次の行による。
  - 取得: `Downloading Chrome Headless Shell 159.0.8154.6 (playwright chromium-headless-shell v1255)`、`Downloading Firefox 159.0 (playwright firefox v1572)`、`Downloading WebKit 27.2 (playwright webkit v2388)`
  - 起動確認: `Mozilla Firefox 159.0`、試験出力の `実測 User-Agent`（`js_browser_879`・`ui_browser_892`・`ui_browser_894`・`ui_browser_896`・`wasm_browser_943` の各試験が 3 エンジンぶん出力）
- **版の固定**: ブラウザ版は Playwright のパッケージ版に紐づく。`.github/workflows/ci.yml` の `PW_VERSION: "1.65.2"` を npm の `dist.integrity`（sha512）で固定・照合している（PR #885）。Playwright 版を上げるとブラウザ版も変わる。
- **WebKit の読み方**: User-Agent の `Version/60.5` は Playwright の WebKit ビルドが名乗るトークンで、Safari の公開版番号とは対応づけていない。WebKit の版としては Playwright の表記（27.2）を用いる。Safari のどの版に相当するかは本書では **未確認** とし、推測しない。
- **CI ログの保持**: Actions のログは保持期限で消える。消えた後の根拠は `PW_VERSION` の固定値と、各試験が出力する `実測 User-Agent` を CI で再取得して確かめる。

## 3. 試験が確かめた範囲

上の版で、次の試験が 3 エンジンとも必須（`SIGIL_REQUIRE_BROWSERS=chromium,firefox,webkit`。見つからなければ失敗）で通った。

| 試験 | 内容 |
|---|---|
| `tests/js_browser_879.rs` | JS 出力と SIR 評価器の値・停止・破棄列・`console.log` の比較（ADR 0039 決定 6） |
| `tests/ui_browser_892.rs`・`ui_browser_894.rs`・`ui_browser_896.rs` | UI 小アプリ（カウンター・入力検証・一覧更新）の実操作（ADR 0040 決定 7） |
| `tests/wasm_browser_943.rs` | UI 小アプリを JS 出力と Wasm 出力で同じ操作・同じ表示・同じ拒否になることの比較、差し替えた `.wasm` の拒否（ADR 0042 決定 7、UI 小アプリまで） |

未確認のもの: 古い版、OS レベルの IME 入力、実機のモバイルブラウザ、フルスタック小アプリ（型付き要求応答）の実ブラウザ操作、性能の記録。Node.js での成功はこの記録の根拠にしていない。

## 4. 更新の手順

`ci.yml` の `PW_VERSION` を上げたら、同じ PR で本書の §2 を新しい CI ログの値に更新する。CI の実績がない版を書かない。
