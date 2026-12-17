# P7 完了条件の検証記録（Kagami、ADR 0104）

- **対象**: [ADR 0104](decisions/0104-p7-kagami.md) の段 1〜4 の完了条件と「信頼境界と検証」。段 5（WebMCP）は [sigil-mirror-pane Issue #16 の決定](https://github.com/goodnasubi/sigil-mirror-pane/issues/16#issuecomment-7783145330)（typesafe-ai jev-1.13.0、確率 0.99・confidence 0.98）により P7 の完了条件に含めず、Kagami 固有の拡張段として §3 に参考で記す。
- **基準コミット**: sigil-mirror-pane `73d3996663d00351afe746af1619b1ac2501b4e5`（2026-12-17 16:51 JST、[PR #18](https://github.com/goodnasubi/sigil-mirror-pane/pull/18) のマージ。段 1〜5 の全段を含む）
- **作成日**: 2026-12-18（JST）
- **作成環境**: Claude Code（クラウドコンテナ）。試験の実行は GitHub Actions（§1）
- **結論**: **段 1〜4 の完了条件をすべて満たす**（§2）。ADR 0005 の P7（G9）が求める HTML・CSS の表示、JS と Sigil の Wasm 出力の実行を、ADR 0104 の最小例の範囲で確認した。Web 全体の互換性は主張しない（ADR 0104）。限界は §4 に明示する。本記録は照合であり、新しい仕様判断を含まない。typesafe-ai の判定は、この環境に API キーが無いため実施していない。

## 1. 照合の方法

基準コミットの試験と README を読み、各完了条件に対応する試験を特定した。試験は sigil-mirror-pane の CI（[PR #19](https://github.com/goodnasubi/sigil-mirror-pane/pull/19) で追加）で、全件をスキップなしで実行した。PR #19 の head `fedb546` は、基準コミットに CI 定義と README の節、画面試験の後始末（ウィンドウを閉じたあと主スレッドで Tk を回収する）だけを足したもので、本体のコードは基準コミットと同じである。

- CI: [run 50093139179](https://github.com/goodnasubi/sigil-mirror-pane/actions/runs/50093139179)（2026-12-18 00:50 JST 完了、成功）。82 件を実行し、失敗・エラー・スキップはいずれも 0 件。
- 初回の実行（[run 50091956970](https://github.com/goodnasubi/sigil-mirror-pane/actions/runs/50091956970)）は、段4b の画面試験の途中で Tcl が異常終了した。先に終わった画面試験の Tk オブジェクトが、試験用 HTTPS サーバーのスレッドで回収されたためで、試験の後始末を直して解消した。本体の不具合ではない（本体はスレッドを使わない）。
- 環境: GitHub Actions `ubuntu-24.04`、CPython 3.12、Node.js 22（公式 Linux x64 版）、Ubuntu の libduktape207、libseccomp、Noto Sans CJK JP、Xvfb。`isolate.c` をビルドした `isolate.node` を使う。
- 合否: `python3 -B -m unittest -v` の最終行が `OK` のときだけ成功とする（スキップ 1 件でも失敗）。

判定の区分は [P2 の検証記録](p2-completion-check.md) と同じ（満たす／一部／未達／未検証）。

## 2. ADR 0104 段ごとの完了条件

| 段 | 完了条件（ADR 0104） | 根拠（sigil-mirror-pane の試験、マージした PR） | 判定 |
|---|---|---|---|
| 1 | 見出し・段落・内部リンク・埋め込み CSS のある文書を開き、指定した文字色と上下の順序が一致し、幅を狭めると行数が増える | `test_kagami.py` の `test_coordinates`・`test_wrap_and_zoom`・`test_css_subset`、`test_viewer.py` の `test_open_resize_zoom`（Tk Canvas 上の文字色・座標、幅 230 px で行が下へ移る、200% 拡大）。PR #4・#5 | 満たす |
| 1 | 内部リンクで、開いた文書のあるフォルダ配下の対象へ移動できる | `test_viewer.py` の `test_follow_links`（配下へ移動・戻る、フォルダ外は理由を示して拒否）、`test_links.py`（正規化・絶対パス・記号リンクの拒否）。PR #6 | 満たす |
| 1 | 外部画像の要求数は 0、JS による本文変更も 0 件 | `test_kagami.py` の `test_no_requests_or_script_changes`（外部 CSS・画像・スクリプトと本文書き換えを含めても配置結果が同じ。通信は seccomp で子を終了させる）、`test_open_resize_zoom` | 満たす |
| 2 | 試験サイトの相対リンクで次のページを表示し、戻ると元の見出しが出る | `test_viewer.py` の `test_https_history_and_origin`、`test_fetch.py` の `test_urls`・`test_redirects`。PR #8・#9 | 満たす |
| 2 | 証明書の検証失敗・混在コンテンツ・平文への降格で本文を表示せず理由を示す | `test_viewer.py` の `test_https_failure_screen`（3 種とも画面を空にし理由を表示）、`test_fetch.py` の `test_real_untrusted_certificate`・`test_mixed*`・`test_redirect_headers` | 満たす |
| 2 | JS は引き続き動かない | `test_https_history_and_origin`（取得した文書のスクリプトで本文が変わらない）、段 3 は既定無効（`test_javascript.py` の `test_disabled`） | 満たす |
| 3 | 許可した試験ページのボタンで DOM 上の数が 0 → 1 になる | `test_javascript.py` の `test_permission`、`test_viewer.py` の `test_counter_screen`。PR #11・#12 | 満たす |
| 3 | 実行を無効にして再読込すると押しても 0 のまま | `test_counter_screen`（許可前・解除して再読込後とも 0） | 満たす |
| 3 | 実行時間の上限で処理を止めた後も別の文書を開ける | `test_viewer.py` の `test_timeout_then_open`（無限ループを 2 秒で止め、理由を表示し、次の文書を表示）、`test_javascript.py` の `test_time_limit` | 満たす |
| 4 | P2 の疎通例と同じ Wasm 出力一式を試験サーバーから読み、Wasm の起動を確認する | `test_wasm_viewer.py`（ループバックの HTTPS サーバーで `fixtures/p2` を配信）、`test_wasm.py` の `test_p2`。`fixtures/p2` は [P2 の試験](../tests/fullstack_browser_949.rs) と同じ手順の build 出力（README 段 4a）。PR #14・#15 | 満たす |
| 4 | 入力・送信で ann と 42 が表示され、年齢 200 では 422 を表示する | `test_wasm_viewer.py` の `test_p2_screen`（`hi ann`／`42`、年齢 200 で `422`／`42`） | 満たす |
| 4 | Wasm を欠く場合は起動失敗を示し、JS 版への切替で成功扱いにしない | `test_wasm_viewer.py` の `test_missing`（`app.wasm` を消すと「Wasm 起動失敗」「欠落」を表示し、ページを作らない）。README 段 4b: 失敗時に段 3 のカウンターへ切り替えない | 満たす |
| 共通 | 各段で入力・操作・期待値を固定した試験を残し、前段の試験も通す | §1 の CI で段 1〜5 の全試験をスキップなしで実行 | 満たす |

## 3. 信頼境界（ADR 0104「信頼境界と検証」）

| 項目 | 根拠 | 判定 |
|---|---|---|
| 内部リンクは開いた文書のフォルダ配下に限る。パスの正規化と記号リンクの扱いを試験で固定 | `test_links.py`（`test_normalize_and_limit`・`test_block_paths`・`test_block_symlinks`）、`test_follow_links` | 満たす |
| HTTPS のみ、Cookie・永続保存状態なし | `test_fetch.py` の `test_no_state_and_size_boundary`、`test_https_history_and_origin`（`Set-Cookie` を受けても別オリジンへ Cookie・Referer・履歴を送らない） | 満たす |
| 文書処理を操作画面から隔離し、別オリジンの試験ページから元の文書や保存状態を読めない | `test_kagami.py` の `test_memory_limit_in_child`（子プロセス・seccomp・RLIMIT_AS）、`test_viewer.py` の `test_counter_origins`、`test_wasm_viewer.py` の `test_origins`、`test_wasm.py` の `test_cross_origin`・`test_isolation`・`test_seccomp` | 満たす |
| JS と Wasm は検証と隔離が成立した場合だけ実行し、許可外のインポートは拒否する | `test_javascript.py` の `test_imports`・`test_no_host_bindings`・`test_missing_library`、`test_wasm.py` の `test_validation`・`test_disabled` | 満たす |
| 入力サイズ・実行時間・メモリの上限を数値で持ち、超過時は理由を表示する | `test_kagami.py` の `test_boundaries`（2 秒・128 MiB・64 KiB）、`test_javascript.py` の `test_limits`・`test_memory_limit`、`test_wasm.py` の `test_total`・`test_memory`・`test_event_timeout`、`test_wasm_viewer.py` の `test_input_limit` | 満たす |
| WebMCP はページの実行許可と分け、明示許可なしに呼び出さない（段 5、P7 の完了条件外） | `test_webmcp.py` の `test_page_execution_permission_is_separate`・`test_deny_and_navigation_do_not_call`、`test_webmcp_viewer.py`。PR #17・#18 | 参考（満たす） |

## 4. 既知の限界

1. **対応範囲は最小例に限る**。ADR 0104 のとおり、Web 全体の互換性は主張しない。CSS は要素名と文字色、JS は固定試験のカウンター、Wasm は P2 の疎通例一式だけ。
2. **対象環境は Linux x86-64 のデスクトップに限る**。段 4 は mseal に対応した Linux 6.10 以降を要する。他の OS では未検証。
3. **通信は試験用の取得関数とループバックの HTTPS サーバーで検証した**。外部サイトには接続していない。証明書の検証は標準の検証を変えず、試験用証明書を取得子だけに信頼させる。
4. **画面の確認は Xvfb の仮想画面に限る**。固定試験に加え、各段の PR（段 1b・3b・5b）の画像も Xvfb 上での撮影で、物理ディスプレイでの表示は未検証である（段 1b の PR #5 にも未実施と明記）。
5. **段 4 の起動資源は文書本文の一致までしか固定しない**。README 段 4b のとおり、許可後に取得する起動資源の版は本文の一致では固定されない。Wasm は SHA-256 とインポートを検査する。
6. **JS エンジンと Node.js の更新は OS とリリース系列に従う**。Duktape は Ubuntu／Debian のパッケージ、Node.js は 22 系 LTS で、Node の実験的 API と内部 API を使う。更新時は CI の再実行で確かめる。
7. **製品名 Kagami の扱いは未判断**。名前の扱いは Issue #1181 で所有者の判断待ちで、この記録は名前を変えない。名前が変わってもリポジトリ（sigil-mirror-pane）と ADR 0104 の対応は変わらない。
