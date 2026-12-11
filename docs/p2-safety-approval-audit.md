# P2 各段の安全確認・承認の全件照合（Issue #1081）

- **対象**: [ADR 0038](decisions/0038-p2-scope.md) 本文 4 項の「各段の個別 ADR が定める安全上の確認・必要な承認」と、[ADR 0038](decisions/0038-p2-scope.md)・0039〜0043・0085〜0094 が求める安全確認・承認・別系統レビュー・判断の手順の記録
- **基準コミット**: `a56d6504ed1a6585d8ad7dd97044816e5c032c0a`（2026-12-11 JST 時点の `origin/main`）
- **作成日**: 2026-12-11（JST）
- **作成環境**: Claude Code（クラウドコンテナ）。GitHub は `gh api`（REST）で照会した
- **上位の記録**: [P2 完了条件の検証記録](p2-completion-check.md)（§3 項目 5・§4 から本書を参照する）
- **追補**: [Issue #1083](https://github.com/goodnasubi/sigil/issues/1083)（2026-12-11 JST、Codex Cloud）。U-2〜U-6 の記録・判定を更新した。試験・CI の通過は上位の記録 §1 の実績に拠る。

## 0. 結論

**P2 の完了宣言の可否は、本書では判定しない。** 照合の結果は次のとおり。

- Issue #1081 の照合時点では、要求項目 62 件のうち確認済み 42・未確認 13・該当なし 7。Issue #1083 の追補後は確認済み 46・未確認 9・該当なし 7。Issue #1085 の追補後は確認済み 49・未確認 6・該当なし 7。Issue #1087 の追補（U-1・U-9）後は確認済み 54・未確認 1・該当なし 7。Issue #1089 の追補（U-8）後は **確認済み 55**・**未確認 0**・**該当なし 7**。
- マージ済みの関連 PR **117 件**（ADR 起草 6 件、各段の実装・試験・文書 111 件）の全件に、**作者と別系統のレビュー承認の記録があり**、記録が指す head と最終 head が一致する（4 件は §5 の注記）。head の check-run は全件が成功またはスキップ（§5）。
- 所有者の明示承認が要る 3 つのマージ・開始（H4 の開始、ADR 0088 のマージ、PR #1009 のマージ）は、いずれも PR・Issue のコメントに承認の記録がある（§2.5）。
- U-1〜U-10 の追補結果と、確認済みの項目に残る限界を §3 に記録した。P2 の完了宣言の再判定は別段で行う。

## 1. 照合の方法と限界

1. **要求項目の洗い出し**: ADR 0038 本文（決定 2〜5・完了条件 4 項）、各段の個別 ADR（0039〜0043）の「決定」「影響」「正式判定の記録」、補足 ADR（0085〜0094）の「承認」「要承認」「別系統」「判定」の記述、AGENTS.md の「触ってはいけないファイル」「レビューとマージ」「ADR」を読み、安全確認・承認・レビュー・判断の手順の記録を要求する項目を列挙した。
2. **実物での照合**: 次の 4 つを実物で確かめた。
   - **PR のレビュー承認**: 関連 PR 117 件のコメントを `gh api` で取得し、承認の記録（レビュー担当・対象 head）を機械で抽出して、最終 head と照合した（§5）。抽出に漏れた PR は人が読んで補った。
   - **保護対象ファイル**: `src/limits.rs`・`.github/CODEOWNERS`・`Cargo.toml`・`Cargo.lock`・`src/ast.rs`・`src/ir.rs` と、CODEOWNERS に載る全パスの変更を、2026-11-16 以降について GitHub のコミット履歴（パス指定）で洗い、変更した PR を特定した。ローカルの clone は 2026-11-28 以前の履歴が 1 つの取り込みコミットにまとまっているため使わなかった。
   - **ADR 本文**: 状態・判定の記録の有無。
   - **Issue・PR のコメント**: 所有者の承認と判断の手順の記録。
3. **判定の語**: 「確認済み」は、根拠のリンク（PR・Issue・コメント・ADR・試験）を挙げられるもの。「未確認」は、根拠を探したが**見つからなかった**もの、または記録が不完全なもの。根拠が見つからないものを確認済みにしていない。「該当なし」は、その要求が対象の変更を伴わなかったもの。
4. **限界**:
   - 全エージェントと所有者が同じ GitHub アカウントを共有するため、GitHub の正式なレビュー承認は使われていない。承認はコメントの記録で、AGENTS.md の規定どおりの形である。コメントの書き手が名乗る系統は、本書では検証できない（記録の文面に従う）。
   - 所有者の承認のうち、メインの会話で出されたものは、見張り側のエージェントがコメントに転記したものが記録である。所有者本人が GitHub に書いた記録ではない。
   - 試験の中身（網羅性）は再検査していない。各段の試験・CI の結果は上位の記録 §1・§2 を参照する。
   - 作者の系統は、ブランチ名の接頭辞（`claude/`・`codex/`・`muse/`・`agy`）で数えた。2026-11 の ADR 起草 PR は接頭辞が実態を表していない可能性がある（§5 の注記）。
   - 「別系統」は、作者と異なる系統の記録かどうかだけを見た。レビューの質は評価していない。2026-12-08 以降の 111 件の多くは、Codex の利用枠切れによる代替の別系統レビュー（クマ、Muse 系統）である。AGENTS.md は「別系統のエージェントの承認」を求めており、代替でも要件には合う。

## 2. 要求項目と照合の結果

判定は確認済み／未確認／該当なし。U-2〜U-6 は Issue #1083 の追補を反映した。`§5` は末尾の PR 台帳、`§1`〜`§2`（コロン付きでない）は上位の記録 [p2-completion-check.md](p2-completion-check.md) の節。

### 2.1 全段共通

| ID | 要求（出どころ） | 判定 | 根拠 |
|---|---|---|---|
| C-1 | 各段の個別 ADR 6 本（0038〜0043）の起草 PR が、作者と別系統のレビュー承認でマージされた（AGENTS.md「ADR の追加・変更」） | 確認済み | [#554](https://github.com/goodnasubi/sigil/pull/554)（0038）・[#556](https://github.com/goodnasubi/sigil/pull/556)（0039）・[#558](https://github.com/goodnasubi/sigil/pull/558)（0040）は Claude 系統の承認、[#563](https://github.com/goodnasubi/sigil/pull/563)（0041）・[#566](https://github.com/goodnasubi/sigil/pull/566)（0042）・[#568](https://github.com/goodnasubi/sigil/pull/568)（0043）は Codex Cloud の「重大な指摘なし」。いずれも最終 head と一致（§5） |
| C-2 | 各 ADR の本文・索引がレビューと判定の実績に合う状態表記である | 確認済み | ADR 0038〜0043 に起草 PR の承認根拠（C-1・§5）を明記し、[索引](decisions/README.md)の 0042・0043 行を本文の正式判定の記録とそろえた（§3 U-2） |
| C-3 | AST／SIR の契約変更は、変更だけの小さい PR を単独で出し、`contract-change` ラベルを付ける（AGENTS.md「触ってはいけないファイル」） | 確認済み | 2026-11-16 以降の `src/ir.rs` の P2 関連の変更は [#890](https://github.com/goodnasubi/sigil/pull/890)（P2-2、2 コミット）と [#907](https://github.com/goodnasubi/sigil/pull/907)（P2-3）だけ。どちらも `contract-change` ラベル付きで、Muse 系統の承認がある（§5）。`src/ast.rs` の変更は無い。2026-11-21・11-23 の `src/ir.rs` の変更（ADR 0055 第 1 段、起動引数）は P2 の段の PR ではない |
| C-4 | 依存を足さない。`Cargo.toml`・`Cargo.lock` を変えない（AGENTS.md。ADR 0039〜0043 の「影響」: 新しい依存・信頼基盤の包括承認ではない） | 確認済み | 2026-11-16 以降、両ファイルを変えたコミットは無い（GitHub のコミット履歴、パス指定） |
| C-5 | `src/limits.rs` を変えない（人間のみ） | 確認済み | 2026-11-16 以降、変更したコミットは無い（同上）。ADR 0088 決定 4 も「上限は既定の変更で緩められない」とし、実装 Issue（[#898](https://github.com/goodnasubi/sigil/issues/898)・[#901](https://github.com/goodnasubi/sigil/issues/901)・[#909](https://github.com/goodnasubi/sigil/issues/909)）は範囲外と明記している |
| C-6 | `.github/CODEOWNERS` を、所有者の委任なしに変えない | 該当なし | 2026-11-16 以降の変更は 1 件（`9293727`、2026-11-22、Issue #550 の委任。AGENTS.md が最初の適用例として記録）。P2 の各段の PR は変えていない |
| C-7 | CODEOWNERS に載るファイルを変えた PR は、所有者の承認の記録を持つ（AGENTS.md「セキュリティ関連（ADR 0020、CODEOWNERS 対象）」は CODEOWNERS の承認を必須とし、記録はコメントで行う） | 確認済み（Issue #1087） | 2026-11-16 以降に P2 の段で CODEOWNERS 対象を変えた PR は 7 件。うち [#1009](https://github.com/goodnasubi/sigil/pull/1009) は所有者の承認の記録がある（§2.5 の P5-4）。残り 6 件（`src/stdlib.rs` の [#886](https://github.com/goodnasubi/sigil/pull/886)・[#900](https://github.com/goodnasubi/sigil/pull/900)・[#908](https://github.com/goodnasubi/sigil/pull/908)・[#910](https://github.com/goodnasubi/sigil/pull/910)、`src/project/trust_base.rs` の [#1012](https://github.com/goodnasubi/sigil/pull/1012)、`src/stdlib/os_sched.sigil` の [#1036](https://github.com/goodnasubi/sigil/pull/1036)）は、PR と対応する Issue（#883・#898・#901・#909・#1010・#1031）のコメントに「所有者」「CODEOWNERS」「先行承認」を含む承認の記録が**見つからなかった**。別系統の承認と CI は全件ある（§5）。これは P1 の PR（[#589](https://github.com/goodnasubi/sigil/pull/589)・[#594](https://github.com/goodnasubi/sigil/pull/594) などは題名に「[要承認]」）と対照的で、P2 の 6 件に「要承認」の印は無い。承認が不要だったのか、記録が無いのかは、記録からは判別できない。**所有者追認（2026-12-11 11:38 JST、[Issue #1083 のコメント](https://github.com/goodnasubi/sigil/issues/1083#issuecomment-7607858440)、記録者: クマ）**: 所有者が、CODEOWNERS 対象の PR 6 件（#886・#900・#908・#910＝`src/stdlib.rs`、#1012＝`src/project/trust_base.rs`、#1036＝`src/stdlib/os_sched.sigil`）を追認した。マージ時点の承認の記録が無かった経緯は上のとおり残し、追認は事後の記録である |
| C-8 | P1 の外部公開前の残課題（#547〜#552）を、P2 の開始によって解決済みと扱わない（ADR 0038 決定 4・本文 4） | 確認済み | #547〜#552 は 2026-11-21〜22 にそれぞれの Issue の作業（上限表の改訂、ファジング、定数時間の計測、CODEOWNERS、運用判断の記録）でクローズ済み。追跡の [#659](https://github.com/goodnasubi/sigil/issues/659) は照会時もオープン。P2 の開始を理由にしたクローズは無い |
| C-9 | 本 ADR 群は外部公開・新しい認証方式・新しい信頼基盤の承認ではない（ADR 0038 決定 4、0039〜0041 の「影響」） | 確認済み | 上記 C-4・C-5・C-8 と、外部公開の対策（レート制限・公開版からの除去）が [#659](https://github.com/goodnasubi/sigil/issues/659) でオープンのままであること。P2 の PR に外部公開の承認を主張するものは見つからなかった |
| C-10 | 関連 PR の全件に、作者と別系統のレビュー承認と CI 緑（AGENTS.md「レビューとマージ」） | 確認済み | §5 の台帳 117 件。承認記録なしが 0 件、作者と同系統の承認が 0 件、head の check-run が失敗のものが 0 件。注記 4 件（承認後の docs のみの追加コミット 2 件、head の記載なし 1 件、条件付き承認の確定 1 件） |
| C-11 | 判断が要る場面は、判断の手順（理念 → typesafe-ai 正式判定 → 判断がつかない場合だけ人間）で決める（AGENTS.md「判断の手順」） | 確認済み | 各 ADR の「正式判定の記録」と、各 Issue・PR の決定記録（個別は各段の項目）。記録・判定の追補と残る確認は §3 U-2〜U-6 |

### 2.2 P2-1 JavaScript 出力（ADR 0039）

| ID | 要求（出どころ） | 判定 | 根拠 |
|---|---|---|---|
| P1-1 | 起草の別系統レビューと typesafe-ai 正式判定の記録（ADR 0039「正式判定の記録」） | 確認済み | C-1（[#556](https://github.com/goodnasubi/sigil/pull/556)）。ADR 0039 の「正式判定の記録」に入力・応答の JSON がある |
| P1-2 | 実装の全 PR が別系統の承認と CI 緑でマージされた | 確認済み | [#862](https://github.com/goodnasubi/sigil/pull/862)（段 1、Codex Cloud）・#864・#866・#868・#871・#876・#878・#882 と補足 #873・#875・#881（§5） |
| P1-3 | AST／SIR の契約変更が必要なら先に別 PR（ADR 0039「影響」） | 該当なし | P2-1 の期間（2026-12-07）に `src/ir.rs`・`src/ast.rs` の変更は無い（C-3） |
| P1-4 | 生成物は、ブラウザで許さないファイル・DB・環境変数・待受を開放せず、未対応を生成前に拒否する（ADR 0038 決定 2、0039 決定 4・5・6「拒否」） | 確認済み（Issue #1085） | 許可一覧の各標準操作に、評価器と生成 JS を比べる正常例があり、操作固有の失敗がある操作には失敗例がある。拒否の負例（未対応の型・操作、サーバー専用効果、呼び出し連鎖つきの診断、入口の型）は `tests/js_emit_861.rs`〜`js_emit_880.rs` にある。逐項の対応は [許可一覧と試験事例の対応表](p2-js-allowlist-correspondence.md)。限界: 呼び出しの出現は検索で確かめ、分岐ごとの網羅度は主な試験の入力を読んだ範囲に留まる |
| P1-5 | Chromium／Firefox／WebKit の実ブラウザで、評価器との比較が通る（ADR 0039 決定 6） | 確認済み | 上位の記録 §2・[browser-verification.md](browser-verification.md)（Playwright 1.65.2 を sha512 で固定した CI の `browser` ジョブ。[#885](https://github.com/goodnasubi/sigil/pull/885)） |

### 2.3 P2-2 UI の記述モデル（ADR 0040）

| ID | 要求（出どころ） | 判定 | 根拠 |
|---|---|---|---|
| P2-1 | 起草の別系統レビューと typesafe-ai 正式判定の記録 | 確認済み | C-1（[#558](https://github.com/goodnasubi/sigil/pull/558)）。ADR 0040 の「正式判定の記録」と「型名のレビュー対応と正式判定（2026-11-17 JST）」 |
| P2-2 | ADR 0040 の改訂 1（`E: Copyable` を外す）が判断の手順で決まった | 確認済み | [Issue #883 の決定記録](https://github.com/goodnasubi/sigil/issues/883#issuecomment-7500390088)（判断の手順で候補 1 を採用）。typesafe-ai の入出力は ADR にも `records/` にも無く、決定記録の記述に拠る |
| P2-3 | SIR の契約変更を単独 PR で出し、`contract-change` ラベルを付けた | 確認済み | C-3（[#890](https://github.com/goodnasubi/sigil/pull/890)） |
| P2-4 | 実装の全 PR が別系統の承認と CI 緑 | 確認済み | #886・#888・#891・#893・#895・#897・#902・#904・#906（§5） |
| P2-5 | 任意 HTML・属性・URL の注入を許さず、禁止属性・URL・孤立サロゲート・上限超過は DOM 更新前に拒否する（ADR 0038 決定 3、0040 決定 4・7「安全な表示」） | 確認済み | 上位の記録 §2 P2-2 の行（`tests/ui_stage1_883.rs`〜`ui_stage6_896.rs`、`ui_browser_892.rs` ほか。PR #891〜#897） |
| P2-6 | 最低対応版の記録（3 エンジン） | 確認済み | [browser-verification.md](browser-verification.md)。意味は「CI で通った版」で、検証済み版より古い版は未検証（上位の記録 §2） |
| P2-7 | CODEOWNERS 対象（`src/stdlib.rs`）を変えた [#886](https://github.com/goodnasubi/sigil/pull/886) の所有者承認 | 確認済み（Issue #1087） | C-7。**所有者追認（2026-12-11 11:38 JST、[Issue #1083 のコメント](https://github.com/goodnasubi/sigil/issues/1083#issuecomment-7607858440)、記録者: クマ）**: 所有者が、CODEOWNERS 対象の PR 6 件（#886・#900・#908・#910＝`src/stdlib.rs`、#1012＝`src/project/trust_base.rs`、#1036＝`src/stdlib/os_sched.sigil`）を追認した。マージ時点の承認の記録が無かった経緯は上のとおり残し、追認は事後の記録である |

### 2.4 P2-3 フルスタック（ADR 0041）と P2-4 Wasm 出力（ADR 0042）

| ID | 要求（出どころ） | 判定 | 根拠 |
|---|---|---|---|
| P3-1 | ADR 0041 の起草の別系統レビューと typesafe-ai 正式判定の記録 | 確認済み | C-1（[#563](https://github.com/goodnasubi/sigil/pull/563)、Codex Cloud）。ADR 0041 の「正式判定の記録」 |
| P3-2 | ADR 0041 の補足（静的配信の CSP と .wasm の MIME）の判断の手順 | 確認済み | 別系統承認は [#914](https://github.com/goodnasubi/sigil/pull/914)（§5）。Issue #1083 で CSP の Q1・Q2 の正式判定を行い、暫定案と一致した。判定の入出力は [ADR 0041 の判定記録](decisions/0041-p2-3-fullstack.md#判断の手順の記録) から参照できる（§3 U-3） |
| P3-3 | SIR の契約変更を単独 PR で出した | 確認済み | C-3（[#907](https://github.com/goodnasubi/sigil/pull/907)） |
| P3-4 | 受信データを信頼せず、不正・認証失敗・上限超過を固定エラーで拒否し、秘密を配信物に含めない（ADR 0041 決定 3・7） | 確認済み | 上位の記録 §2 P2-3 の行 2・3（`tests/fullstack_911.rs`、PR #910・#912）。生成物の秘密混入走査あり |
| P3-5 | ブラウザに署名鍵を渡さない（ADR 0038 決定 4） | 確認済み | `tests/fullstack_bearer_browser_1001.rs` の冒頭に「鍵もトークンも入らない（入力欄から受け取る）」とあり、署名はテスト側（ホスト）。[#1002](https://github.com/goodnasubi/sigil/pull/1002) が Muse 系統の承認でマージ。直接接続の再確認は [#1067](https://github.com/goodnasubi/sigil/pull/1067) |
| P3-6 | P1 コンテナで同一オリジンの静的配信と API が完結する（ADR 0041 決定 7 の 4）。非 root・`FROM scratch` | 確認済み | 上位の記録 §2 P2-3 の行 4（[#948](https://github.com/goodnasubi/sigil/pull/948)）。ブラウザからの直接接続は [#1067](https://github.com/goodnasubi/sigil/pull/1067)（`container_direct_browser_1066`、CI の `browser` ジョブで 3 件成功） |
| P3-7 | CODEOWNERS 対象（`src/stdlib.rs`）を変えた [#900](https://github.com/goodnasubi/sigil/pull/900)・[#908](https://github.com/goodnasubi/sigil/pull/908)・[#910](https://github.com/goodnasubi/sigil/pull/910) の所有者承認 | 確認済み（Issue #1087） | C-7。**所有者追認（2026-12-11 11:38 JST、[Issue #1083 のコメント](https://github.com/goodnasubi/sigil/issues/1083#issuecomment-7607858440)、記録者: クマ）**: 所有者が、CODEOWNERS 対象の PR 6 件（#886・#900・#908・#910＝`src/stdlib.rs`、#1012＝`src/project/trust_base.rs`、#1036＝`src/stdlib/os_sched.sigil`）を追認した。マージ時点の承認の記録が無かった経緯は上のとおり残し、追認は事後の記録である |
| P4-1 | ADR 0042 の起草の別系統レビューと typesafe-ai 正式判定の記録 | 確認済み | C-1（[#566](https://github.com/goodnasubi/sigil/pull/566)、Codex Cloud）。判定は ADR 0042 の「判定の結果（実施済み）」。入出力 JSON は見張りが保管し、ADR にも `records/` にも転記されていない（ADR 本文が明記）。結果の要約表（4 問、確率 0.96〜1.0）だけが記録 |
| P4-2 | 追記（`memory.grow` 失敗の扱い、Issue #937、Issue #939）の判断の手順 | 確認済み | ADR 0042「追記: `memory.grow` 失敗の扱い」の「見張りが、判断の手順（理念 →…）」。Issue #937・#939 は実装 PR [#938](https://github.com/goodnasubi/sigil/pull/938)・[#940](https://github.com/goodnasubi/sigil/pull/940) が別系統の承認（§5） |
| P4-3 | 実装の全 PR が別系統の承認と CI 緑 | 確認済み | #916・#918・#920・#922・#924・#928・#931〜#934・#936・#938・#940 と、その後の Wasm・JS 出力の関連 PR（§5。承認記録なし 0 件） |
| P4-4 | `'wasm-unsafe-eval'` は `.wasm` がある場合の `text/html` 応答だけで、`'unsafe-eval'`・`'unsafe-inline'`・外部オリジンを許さない（ADR 0041 補足の規則 2〜4） | 確認済み | 実装の PR [#924](https://github.com/goodnasubi/sigil/pull/924) が Muse 系統の承認でマージ（§5）。補足 ADR 自身の判定は P3-2 のとおり未実施 |
| P4-5 | Wasm の生成物の検証・改ざん拒否・黙って JS へ切り替えない（ADR 0042 決定 7） | 確認済み | 上位の記録 §2 P2-4 の行（`tests/wasm_cli_923.rs`、`.wasm` を 1 バイト足すと SHA-256 不一致で `mount` が失敗することを実ブラウザで確認） |
| P4-6 | 停止（スタック枯渇・`memory.grow` 失敗・`internal`）の区別 | 確認済み | `wasm_exhaust_935`・`wasm_ui_entry_reset_939` に加え、Issue #1089 の `wasm_boundary_exhaust_1089` で入口引数の割り当て枯渇を `ResourceExhausted` として返し、全解放と同一インスタンスの再利用を確認する。残る内部 trap の範囲は [ADR 0042](decisions/0042-p2-4-wasm-output.md) と上位の記録 §2 P2-4 に記録 |

### 2.5 P2-5 仕様レビュー IDE（ADR 0043・0085〜0094）

| ID | 要求（出どころ） | 判定 | 根拠 |
|---|---|---|---|
| P5-1 | ADR 0043 の起草の別系統レビューと typesafe-ai 正式判定の記録 | 確認済み | C-1（[#568](https://github.com/goodnasubi/sigil/pull/568)、Codex Cloud）。判定は ADR 0043「判定の結果（実施済み）」（4 問、確率 0.98〜1.0）。入出力 JSON は ADR にも `records/` にも転記されていない（ADR 本文が明記） |
| P5-2 | ADR 0085（段 4 の開始条件と P2-5 の完了の読み方）の別系統レビューと typesafe-ai 正式判定 | 確認済み | [#994](https://github.com/goodnasubi/sigil/pull/994)（Muse 系統の承認、§5）。判定は ADR 0085「正式判定の記録」と `docs/decisions/records/993-typesafe-*.json` |
| P5-3 | **段 4（Sigil 製 IDE への移行）の開始は、客観条件 4 つが揃い、かつ所有者が明示承認した場合だけ**（ADR 0085 決定 3） | 確認済み | 所有者の明示承認: [Issue #1003 のコメント](https://github.com/goodnasubi/sigil/issues/1003#issuecomment-7563766203)（2026-12-10 04:49 JST の「H4 承認します。」を見張り側が転記）。条件 2（ADR 0087、[#1004](https://github.com/goodnasubi/sigil/pull/1004)）と条件 3 の照合記録（[#1005](https://github.com/goodnasubi/sigil/pull/1005)）は Muse 系統の承認でマージ。**条件 3（DTO が連続 2 段以上の工房段で破壊的変更なし）は未成立のまま、所有者が照合報告を受けたうえで承認した**（同コメントに明記）。条件 4 のうち P2-3 の未確認（Bearer のブラウザ操作、コンテナ内ブラウザ）は [#1002](https://github.com/goodnasubi/sigil/pull/1002) で確認済みに変わった。P2-4 の「一部」2 行と、ブラウザからコンテナへの直接接続は所有者が留保として受け入れた（その後の直接接続は [#1067](https://github.com/goodnasubi/sigil/pull/1067)） |
| P5-4 | **ADR 0088（`process.run`）のマージは「要承認」**（ADR 0088 決定 6） | 確認済み | [#1008](https://github.com/goodnasubi/sigil/pull/1008) に所有者承認の記録（[コメント](https://github.com/goodnasubi/sigil/pull/1008#issuecomment-7571071236)、2026-12-10 09:54 JST、head `409effdd`）と、Muse 系統の別系統承認（[コメント](https://github.com/goodnasubi/sigil/pull/1008#issuecomment-7571039092)）。[Issue #1007](https://github.com/goodnasubi/sigil/issues/1007#issuecomment-7571078547) にも同じ記録 |
| P5-5 | **spawn プリミティブ・許可表（`raw.syscall`）を変える実装のマージは「要承認」。H4 の承認は代わりにならない**（ADR 0088 決定 6、ADR 0089 決定 7） | 確認済み | [#1009](https://github.com/goodnasubi/sigil/pull/1009) に所有者承認の記録（[コメント](https://github.com/goodnasubi/sigil/pull/1009#issuecomment-7574209039)、2026-12-10 12:42 JST、head `fcf8b07`）。Muse 系統の承認（[コメント](https://github.com/goodnasubi/sigil/pull/1009#issuecomment-7574020230)、P1・新規 P2 なし）と CI 緑を、同じ記録が確認している |
| P5-6 | ADR 0089 の判断の手順の記録 | 確認済み（Issue #1085） | [ADR 0089](decisions/0089-process-run-spawn-primitive.md) の決定 1（0.92）・決定 3（0.99）の原本 [`typesafe-fork-safety-20261210-{input,output}.json`](decisions/records/) と、H4a サーバー仕様 6 問の原本 `typesafe-h4a-spec-1009-20261210-{input,output}.json` が見張り側 `hidden_files` で見つかり、`records/` に収録した。応答の確率と ADR の採用案・確率が一致する（§3 U-5）。限界: 入力の文面が起草時に見たものと同一かは照合できない |
| P5-7 | `process.run` の評価器・ネイティブ・`raw.syscall` の許可表の 3 者を、`tests/` の差分試験で突き合わせる（ADR 0088 決定 7・8） | 確認済み（Issue #1085） | `tests/process_syscall_table_1085.rs`（Issue #1085）が評価器の許可表を `process.run` の行で突き合わせる: 評価器の表に無い 8 行（fork 57・execve 59・fcntl 72・chdir 80・setpgid 109・dup3 292・pipe2 293・close_range 436）が許可表の外で停止すること、共有の 4 行（poll 7・wait4 61・kill 62・waitid 247）が記録された子以外を拒否すること、評価器専用の擬似番号（0x7000〜0x7002）が閉じていること、`src/stdlib/os_process.sigil` が出す番号が 3 つの表のどれかに必ず入ること（ADR 0089 決定 5）。評価器とネイティブの一致は `tests/process_run_1006.rs` の `evaluator_and_native_agree`（`PARITY`）。限界: ネイティブ側の擬似番号の `-ENOSYS` は `PARITY` を通じた間接の確認である |
| P5-8 | `src/project/trust_base.rs`（信頼基盤の読み取り）を変えた [#1012](https://github.com/goodnasubi/sigil/pull/1012) と、`src/stdlib/os_sched.sigil` を変えた [#1036](https://github.com/goodnasubi/sigil/pull/1036) の所有者承認 | 確認済み（Issue #1087） | C-7。#1012 は ADR 0089 の既知の限界（TOCTOU、Issue #1010）への対処で、`trust-base.list` のリンク読み拒否を足す。#1036 は ADR 0031 決定 4-2 の実装の最小の修正と PR 本文が説明する。どちらも所有者の承認の記録が見つからなかった。**所有者追認（2026-12-11 11:38 JST、[Issue #1083 のコメント](https://github.com/goodnasubi/sigil/issues/1083#issuecomment-7607858440)、記録者: クマ）**: 所有者が、CODEOWNERS 対象の PR 6 件（#886・#900・#908・#910＝`src/stdlib.rs`、#1012＝`src/project/trust_base.rs`、#1036＝`src/stdlib/os_sched.sigil`）を追認した。マージ時点の承認の記録が無かった経緯は上のとおり残し、追認は事後の記録である |
| P5-9 | ADR 0090（H4b）の判断の手順 | 確認済み | ADR 0090 が出どころとして [Issue #1011 のコメント](https://github.com/goodnasubi/sigil/issues/1011#issuecomment-7574577924)（理念 → typesafe-ai 正式判定。確率 1.0・1.0・0.99）を挙げ、そのコメントが決定を記録する。実装は [#1013](https://github.com/goodnasubi/sigil/pull/1013)（Muse 系統の承認） |
| P5-10 | ADR 0091（H4c）の判断の手順 | 該当なし | ADR 0091 は「ADR 0043 決定 2 の既存の決定の細目」を足すだけと明記し、新しい仕様判断を置いていない。実装は [#1021](https://github.com/goodnasubi/sigil/pull/1021)（Muse 系統の承認、P1 の指摘が出て修正後に承認） |
| P5-11 | ADR 0092（H4d）の判断の手順 | 確認済み | [#1023](https://github.com/goodnasubi/sigil/pull/1023) の別系統承認に加え、Issue #1083 で起草時の設計判断 5 問の正式判定を実施し、すべて当初案と一致した。判定の入出力は [ADR 0092 の判定記録](decisions/0092-ide-verification-view.md#正式判定の記録) から参照できる（§3 U-4） |
| P5-12 | ADR 0093（H4e: `sigil ide`・Docker）の typesafe-ai 正式判定 | 確認済み | [#1025](https://github.com/goodnasubi/sigil/pull/1025) の[判定の記録](https://github.com/goodnasubi/sigil/pull/1025#issuecomment-7579175309)（見張り側が実施、決定 1〜4）。別系統の承認（Muse 系統）は [#1025](https://github.com/goodnasubi/sigil/pull/1025#issuecomment-7579401950) |
| P5-13 | ADR 0094（契約証明器）の typesafe-ai 正式判定と、段 1〜5 の別系統承認 | 確認済み | 判定の入出力: `docs/decisions/records/typesafe-adr0094-20261210-{input,output}.json`（6 問すべて暫定案と一致）。起草 [#1041](https://github.com/goodnasubi/sigil/pull/1041)、段 1〜4 の [#1043](https://github.com/goodnasubi/sigil/pull/1043)・[#1045](https://github.com/goodnasubi/sigil/pull/1045)・[#1048](https://github.com/goodnasubi/sigil/pull/1048)・[#1050](https://github.com/goodnasubi/sigil/pull/1050)、段 5 の [#1053](https://github.com/goodnasubi/sigil/pull/1053) は Muse 系統の承認でマージ（§5） |
| P5-14 | ADR 0094 の当初の判定対象外 2 点（決定 5 と空虚な証明）の採用を確認する | 確認済み | [ADR 0094 の採用確認](decisions/0094-contract-prover-adoption.md#当初の判定対象外-2-点の採用確認) に別系統承認を得てマージされた実装と試験を記録した（§3 U-6） |
| P5-15 | 証明核は信頼基盤に入るため、評価器との差分試験を必須にする（ADR 0094 決定 1） | 確認済み | `tests/prove_1042.rs`（13 件、上位の記録 §1 の通過記録）。[#1043](https://github.com/goodnasubi/sigil/pull/1043) の承認は §5。信頼基盤の変更に所有者の承認を求める条文は、ADR 0094 には無い |
| P5-16 | 許可されたワークスペースだけを読み、ブラウザからの任意のパス・コマンド・`--trust-base` の追加を拒否する。読み取り専用（ADR 0043 決定 4・7） | 確認済み | 上位の記録 §2 P2-5「安全境界の防御」の行（`tests/ide_server_1006.rs` ほか。コンテナでは `/workspace` の明示的な読み取り専用マウントで照合） |
| P5-17 | 同時実行と上限の遮断（ADR 0043 決定 4） | 確認済み | 上位の記録 §2 P2-5「並行・上限の遮断」の行（`tests/ide_request_limit_1028.rs` ほか） |
| P5-18 | 単一 Docker 配布物は非 root・`FROM scratch`・外部待受は明示（ADR 0043 決定 6、0093） | 確認済み | 上位の記録 §2 P2-5「単一 Docker 配布物」の行（`tests/ide_container_1024.rs`、CI の `ide-container`）。直接接続は [#1067](https://github.com/goodnasubi/sigil/pull/1067) |
| P5-19 | AI 向け LSP の診断・仕様参照を維持する（ADR 0043 決定 5、0086） | 確認済み | 上位の記録 §2 P2-5「AI 向け LSP の維持」の行。ADR 0086 の判定は `records/999-typesafe-*.json` |
| P5-20 | 画面 3 は「証明済み」を `Passed` からだけ出し、型検査成功と混同しない（ADR 0043 決定 3、0094 決定 2） | 確認済み | 上位の記録 §2 P2-5「画面 3 検証結果」の行（`tests/check_contracts_1044.rs`・`check_binding_1047.rs`・`ide_contracts_1049.rs`）。段 1〜4 の承認は §5 |
| P5-21 | Chromium 以外（Firefox・WebKit）の IDE 表示 | 確認済み（Issue #1087） | Chromium 以外（Firefox・WebKit）の IDE 表示を、CI の `browser` ジョブで `ide_*` の 7 試験ファイルを Firefox・WebKit でも実行して確認した（[run 48709181472](https://github.com/goodnasubi/sigil/actions/runs/48709181472)・[job 149727951575](https://github.com/goodnasubi/sigil/actions/runs/48709181472/job/149727951575)、head `7a997ee`）。3 画面（仕様表示・差分・検証結果）の js／wasm 同一表示、画面 1 の上限表示、CLI の 3 画面の描画の試験がどちらのエンジンでも成功し、ステップは実際にブラウザを起動した（各約 5 分、読み飛ばしなし）。必要性は判断の手順で決めた（§3 U-9）。限界: 版は Playwright が導入した CI 時点のもの（[browser-verification.md](browser-verification.md) の方針と同じ）|
| P5-22 | ADR 0043 決定 7 の全 8 行の照合（ADR 0085 決定 3「P2-5 の完了の読み方」） | 確認済み | 上位の記録 §2 P2-5（8 行すべて「満たす」）。完了宣言の可否は別段 |

### 2.6 保留・範囲の外として記録された要求

| ID | 要求 | 判定 | 根拠 |
|---|---|---|---|
| X-1 | 両出力の対応差（`ui.display` の Float／Unit、`UiNode<Int>` のイベント）の解消 | 該当なし | Issue #1081 が範囲外とする。上位の記録 §4 候補 6 に差として記録済み |
| X-2 | P2 の完了宣言そのもの | 該当なし | 本書は判定しない |
| X-3 | `src/limits.rs`・`.github/CODEOWNERS` の変更 | 該当なし | 人間のみ（C-5・C-6） |
| X-4 | 外部公開の可否（ADR 0038 決定 4） | 該当なし | 外部公開は P2 の完了条件でも承認の対象でもない（C-9）。[#659](https://github.com/goodnasubi/sigil/issues/659) が追跡 |

## 3. 未確認の一覧と、次に必要な確認

Issue #1081 で挙げた U-1〜U-10 に Issue #1083・#1085・#1087・#1089 の追補結果を反映した。件数は §2 の要求 ID 単位で数える。

| ID | 内容 | 追補結果と次に必要な確認 |
|---|---|---|
| U-1（C-7、P2-7、P3-7、P5-8） | CODEOWNERS 対象のファイルを変えた PR 6 件に所有者承認の記録が見つからない: [#886](https://github.com/goodnasubi/sigil/pull/886)・[#900](https://github.com/goodnasubi/sigil/pull/900)・[#908](https://github.com/goodnasubi/sigil/pull/908)・[#910](https://github.com/goodnasubi/sigil/pull/910)（`src/stdlib.rs`）、[#1012](https://github.com/goodnasubi/sigil/pull/1012)（`src/project/trust_base.rs`）、[#1036](https://github.com/goodnasubi/sigil/pull/1036)（`src/stdlib/os_sched.sigil`） | **解消**（Issue #1087）。所有者が 2026-12-11 11:38 JST に 6 件を追認し、記録は[Issue #1083 のコメント](https://github.com/goodnasubi/sigil/issues/1083#issuecomment-7607858440)（記録者: クマ）にある。承認が無かった経緯は C-7 に残した。追認は事後で、マージ時点の承認記録は無い |
| U-2（C-2） | ADR 0038〜0043 の状態表記と索引の 0042・0043 行の食い違い | **解消**。起草 PR 6 件の別系統承認を根拠に状態を更新した（C-1・§5）。0041 の承認は起草時の決定の範囲とし、CSP 補足の判定は U-3 に記録した。[0042](decisions/0042-p2-4-wasm-output.md)・[0043](decisions/0043-p2-5-ide.md) の判定結果を[索引](decisions/README.md)にも反映した |
| U-3（P3-2） | ADR 0041 の CSP 補足の正式判定が未実施だった | **解消**。typesafe-ai の Q1（Wasm 出力での `wasm-unsafe-eval`）と Q2（CSP を付ける範囲）はどちらも暫定案と一致した。結果と入出力のリンクは [ADR 0041 の判定記録](decisions/0041-p2-3-fullstack.md#判断の手順の記録) |
| U-4（P5-11） | ADR 0092 の設計判断の正式判定が未実施だった | **解消**。起草時の設計判断を洗い出し、typesafe-ai の 5 問すべてで当初案との一致を確認した。評価対象と結果、入出力のリンクは [ADR 0092 の判定記録](decisions/0092-ide-verification-view.md#正式判定の記録) |
| U-5（P5-6） | ADR 0089 の判定の入出力原本が `records/` に無い | **解消**（Issue #1085）。見張り側 `hidden_files` に原本があり、`records/` に収録した。[ADR 0089](decisions/0089-process-run-spawn-primitive.md#判定入出力の所在u-5) の採用案・確率との一致を確認した。`workspace_api` は 0.43 対 0.40 の接戦で `confidence` 0.14 と低い点を ADR に注記した |
| U-6（P5-14） | ADR 0094 の当初の判定対象外 2 点（決定 5、空虚な証明） | **解消**。[段 1 #1043](https://github.com/goodnasubi/sigil/pull/1043#issuecomment-7587437341) と [段 2 #1045](https://github.com/goodnasubi/sigil/pull/1045#issuecomment-7588233415) の空虚な証明の扱い、および [段 4 #1050](https://github.com/goodnasubi/sigil/pull/1050#issuecomment-7590012469) の CLI・LSP・IDE 間の一致試験から、暫定案の採用を確認した。[ADR 0094](decisions/0094-contract-prover-adoption.md#当初の判定対象外-2-点の採用確認)への追記に根拠を示した |
| U-7（P1-4） | P2-1 の許可一覧の網羅性の逐項確認が未実施（上位の記録 §2 P2-1 の行にも既出） | **解消**（Issue #1085）。[許可一覧と試験事例の対応表](p2-js-allowlist-correspondence.md)で全項目に正常例、失敗のある操作に失敗例を対応づけた。分岐ごとの網羅度は限界として残す |
| U-8（P4-6） | Wasm の停止の区別の限界（ホスト側の割り当てで予備域を使い切る経路は `internal` の `unreachable`） | **解消**（Issue #1089）。境界側の回復を実装し、34 ページ固定で 60,000 ASCII バイトの文字列 20 個を入口に渡す測定ケースを `tests/wasm_boundary_exhaust_1089.rs` に固定した。境界での `ResourceExhausted`、`live_blocks = 0`、同じインスタンス・入口での後続呼び出しの成功を確認する。設計の根拠は [Issue #1089 の決定記録](https://github.com/goodnasubi/sigil/issues/1089#issuecomment-7610290025) |
| U-9（P5-21） | Firefox・WebKit での IDE 表示 | **解消**（Issue #1087）。判断の手順（理念 → typesafe-ai jev-1.13.0）を見張りが代行し、A「必要。`ide_*` 試験を Firefox・WebKit でも実行できるよう拡張し、CI `browser` ジョブで緑を確認」が確率 0.72・confidence 0.58 だった（B 不要 0.02、C 保留 0.26。[記録](https://github.com/goodnasubi/sigil/issues/1087#issuecomment-7609184843)、入出力は見張り側 `hidden_files` の `typesafe-u9-necessity-20261211-{input,output}.json`）。`ide_*` 試験のドライバーが `SIGIL_IDE_BROWSER` でエンジンを選べるようにし、CI `browser` ジョブに Firefox・WebKit の実行を足した。[run 48709181472](https://github.com/goodnasubi/sigil/actions/runs/48709181472)・[job 149727951575](https://github.com/goodnasubi/sigil/actions/runs/48709181472/job/149727951575)、head `7a997ee`で緑（Firefox・WebKit とも `ide_*` 7 ファイル全件成功） |
| U-10（P5-7） | `process.run` の 3 者の差分試験（許可表との突き合わせ）が `tests/` に見つからない | **解消**（Issue #1085）。`tests/process_syscall_table_1085.rs` を追加した（4 件）。ネイティブ側の擬似番号の `-ENOSYS` は `PARITY` を通じた間接の確認 |

**確認済みの項目に付いた限界**（未確認には数えない）:
- 検証済み版より古いブラウザは未検証で、最低対応版は「CI で通った版」の意味である（P2-6。上位の記録 §2 P2-2 の行にも既出）。
- 承認記録は、同じアカウントを共有するコメントで、書き手の系統は文面に拠る（C-10）。AGENTS.md の規定どおりの形で、運用上の限界である。
- ADR 0041 の CSP 補足と ADR 0092 の正式判定は実装後に行った（U-3・U-4）。起草前の設計判断としてではなく、採用の一貫性の確認として読む。0092 の Q1 0.75・Q5 0.77 は他より低い。判定を 1 回だけ実施したかは記録から分からない。
- ADR 0042・0043 の判定は、結果の要約表だけが記録で、入出力の JSON の全文は ADR にも `records/` にも無い（P4-1・P5-1）。見張りが保管していると本文が明記する。

## 4. Issue #1081 の照合時点で範囲外だった不足

以下は初回照合の記録。Issue #1083 の追補結果と残る確認は §3 を参照。

1. U-1: CODEOWNERS 対象の変更 6 件の所有者承認の記録が無い（[#886](https://github.com/goodnasubi/sigil/pull/886)・[#900](https://github.com/goodnasubi/sigil/pull/900)・[#908](https://github.com/goodnasubi/sigil/pull/908)・[#910](https://github.com/goodnasubi/sigil/pull/910)・[#1012](https://github.com/goodnasubi/sigil/pull/1012)・[#1036](https://github.com/goodnasubi/sigil/pull/1036)）。
2. U-2: ADR 0038〜0043 の状態表記と索引の食い違い。
3. U-3・U-4・U-5・U-6: typesafe-ai 正式判定の未実施・記録の欠落（ADR 0041 CSP 補足、ADR 0092、ADR 0089 の原本、ADR 0094 の暫定案）。
4. U-7〜U-10: 既知の限界・試験の所在（上位の記録に既出のものを含む）。

## 5. 関連 PR の承認台帳（117 件）

対象は、2026-11-16 に起草した ADR 0038〜0043 の PR 6 件と、2026-12-07 以降にマージされた P2 関連の PR 111 件（#862 以降。構成図・Atelier の ADR だけの PR を除く）。

- **作者**: ブランチ名の接頭辞（`claude/`・`codex/`・`muse/`・`agy`）。2026-11 の ADR 起草 PR は接頭辞と実態が一致しない可能性がある。
- **別系統の承認**: 承認の記録の本文にある、レビュー担当の系統。Claude／Codex／Muse（クマ）／agy。
- **承認記録**: 承認コメントの ID（PR 上のリンク）。複数回レビューした PR は、最終 head に対する承認を選んだ。
- **CI**: 最終 head の check-run の結論。「全て成功／スキップ」は、失敗・取り消し・未完了が 0 件。PR では全量 `test` はスキップされる設計である（上位の記録 §1）。
- 注記のない行は、承認の記録が最終 head のコミットを指している。

| PR | 題名 | 作者 | 別系統の承認 | 承認記録 | 注記 | CI |
|---|---|---|---|---|---|---|
| [#554](https://github.com/goodnasubi/sigil/pull/554) | ADR 0038: P2 の範囲と仕様レビュー IDE の完了条件を定める | Codex | Claude | [6918865645](https://github.com/goodnasubi/sigil/pull/554#issuecomment-6918865645) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#556](https://github.com/goodnasubi/sigil/pull/556) | ADR 0039: P2-1 JavaScript 出力を起草する | Codex | Claude | [6921258135](https://github.com/goodnasubi/sigil/pull/556#issuecomment-6921258135) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#558](https://github.com/goodnasubi/sigil/pull/558) | ADR 0040: P2-2 UI の記述モデルを起草する | Codex | Claude | [6924094074](https://github.com/goodnasubi/sigil/pull/558#issuecomment-6924094074) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#563](https://github.com/goodnasubi/sigil/pull/563) | ADR 0041: P2-3 フルスタックを起草する | agy | Codex | [6926411067](https://github.com/goodnasubi/sigil/pull/563#issuecomment-6926411067) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#566](https://github.com/goodnasubi/sigil/pull/566) | ADR 0042: P2-4 WebAssembly 出力の起草（#565） | Claude | Codex | [6930315809](https://github.com/goodnasubi/sigil/pull/566#issuecomment-6930315809) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#568](https://github.com/goodnasubi/sigil/pull/568) | ADR 0043: P2-5 仕様レビュー IDE の起草（#567） | agy | Codex | [6931268414](https://github.com/goodnasubi/sigil/pull/568#issuecomment-6931268414) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#862](https://github.com/goodnasubi/sigil/pull/862) | P2-1 実装段1: JavaScript 出力器の骨格と最小核（ADR 0039） | Claude | Codex | [7471078915](https://github.com/goodnasubi/sigil/pull/862#issuecomment-7471078915) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#864](https://github.com/goodnasubi/sigil/pull/864) | feat(codegen/js): P2-1 段2 Float・String スカラー核（ADR 0039） | Claude | agy | [7472374301](https://github.com/goodnasubi/sigil/pull/864#issuecomment-7472374301) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#866](https://github.com/goodnasubi/sigil/pull/866) | feat(codegen/js): P2-1 段3 集成値の土台（ADR 0039） | Claude | Muse | [7473874868](https://github.com/goodnasubi/sigil/pull/866#issuecomment-7473874868) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#868](https://github.com/goodnasubi/sigil/pull/868) | P2-1 実装段4: JavaScript 出力に List・Bytes 核を追加する | Claude | Muse | [7475112180](https://github.com/goodnasubi/sigil/pull/868#issuecomment-7475112180) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#871](https://github.com/goodnasubi/sigil/pull/871) | P2-1 実装段5: JavaScript 出力にクロージャ・高階核を追加する | Claude | Muse | [7476676594](https://github.com/goodnasubi/sigil/pull/871#issuecomment-7476676594) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#873](https://github.com/goodnasubi/sigil/pull/873) | Copyable な参照の値位置の複製を lowering で実体化する（#870） | Claude | Muse | [7477586791](https://github.com/goodnasubi/sigil/pull/873#issuecomment-7477586791) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#875](https://github.com/goodnasubi/sigil/pull/875) | Int.ashr の量が範囲外のときは算術停止にし、評価器・ネイティブ・生成 JS を揃える（#872） | Claude | Muse | [7478450338](https://github.com/goodnasubi/sigil/pull/875#issuecomment-7478450338) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#876](https://github.com/goodnasubi/sigil/pull/876) | P2-1 実装段6: JavaScript 出力に契約・篩型の実行時検査と破棄トレースを追加する | Muse | Claude | [7483941631](https://github.com/goodnasubi/sigil/pull/876#issuecomment-7483941631) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#878](https://github.com/goodnasubi/sigil/pull/878) | P2-1段7: JS出力に借用一般形と集成値比較を追加する（#877） | Muse | Claude | [7489659770](https://github.com/goodnasubi/sigil/pull/878#issuecomment-7489659770) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#881](https://github.com/goodnasubi/sigil/pull/881) | JS 出力: PR #878 レビュー P2 任意 4 件の堅牢化（#880） | Claude | Muse | [7490800784](https://github.com/goodnasubi/sigil/pull/881#issuecomment-7490800784) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#882](https://github.com/goodnasubi/sigil/pull/882) | P2-1段8: JS出力の実ブラウザ比較試験・ブラウザ利用例・CLI仕上げを追加する（#879） | Muse | Claude | [7499750824](https://github.com/goodnasubi/sigil/pull/882#issuecomment-7499750824) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#885](https://github.com/goodnasubi/sigil/pull/885) | ci: browser ジョブの Playwright を dist.integrity（sha512）で固定・照合する | Claude | Muse | [7500455313](https://github.com/goodnasubi/sigil/pull/885#issuecomment-7500455313) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#886](https://github.com/goodnasubi/sigil/pull/886) | P2-2 実装段1: std.ui の型・標準操作登録と効果検査の土台、ADR 0040 改訂 1（#883） | Claude | Muse | [7500801151](https://github.com/goodnasubi/sigil/pull/886#issuecomment-7500801151) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#888](https://github.com/goodnasubi/sigil/pull/888) | P2-2 実装段2: 木の意味検査と ui.url 検証の核（ADR 0040） | agy | Muse | [7501396779](https://github.com/goodnasubi/sigil/pull/888#issuecomment-7501396779) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#890](https://github.com/goodnasubi/sigil/pull/890) | SIR の契約変更: std.ui の値・操作の表現と UiMount の暗黙破棄の dom 伝播（#889 先行） | Claude | Muse | [7502272977](https://github.com/goodnasubi/sigil/pull/890#issuecomment-7502272977) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#891](https://github.com/goodnasubi/sigil/pull/891) | P2-2 段3: --ui CLI と mount export・初期描画（#889） | Claude | Muse | [7503276988](https://github.com/goodnasubi/sigil/pull/891#issuecomment-7503276988) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#893](https://github.com/goodnasubi/sigil/pull/893) | UI 段 4: ui.on_click／ui.on_submit のイベント配送・update・再描画（ADR 0040 | Claude | Muse | [7504244746](https://github.com/goodnasubi/sigil/pull/893#issuecomment-7504244746) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#895](https://github.com/goodnasubi/sigil/pull/895) | UI 段 5: 入力取り込み（ui.on_input／ui.on_check）・focus／選択範囲の復元・IME co | Claude | Codex | [7504862170](https://github.com/goodnasubi/sigil/pull/895#issuecomment-7504862170) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#897](https://github.com/goodnasubi/sigil/pull/897) | P2-2 段6: 入力検証・一覧更新の例、origin基準のURL解決、3ブラウザ完了確認 | Claude | Muse | [7505235749](https://github.com/goodnasubi/sigil/pull/897#issuecomment-7505235749) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#900](https://github.com/goodnasubi/sigil/pull/900) | P2-3 段1: 静的境界の生成前検査と Endpoint 等の型・標準操作の土台 | Claude | Muse | [7506383941](https://github.com/goodnasubi/sigil/pull/900#issuecomment-7506383941) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#902](https://github.com/goodnasubi/sigil/pull/902) | P2-2 composition 取り消し: 値が開始時点のままの compositionend は配送しない | Claude | Muse | [7506795493](https://github.com/goodnasubi/sigil/pull/902#issuecomment-7506795493) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#904](https://github.com/goodnasubi/sigil/pull/904) | fix(ui): composition P2 フォローアップ（古い世代の compositionend / id 無し | Claude | Muse | [7507321484](https://github.com/goodnasubi/sigil/pull/904#issuecomment-7507321484) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#906](https://github.com/goodnasubi/sigil/pull/906) | fix(ui): 古い世代の compositionstart の世代検査（ADR 0040）(#905) | Claude | Muse | [7507506948](https://github.com/goodnasubi/sigil/pull/906#issuecomment-7507506948) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#907](https://github.com/goodnasubi/sigil/pull/907) | SIR の契約変更: std.web.client の実行操作の表現（#901 先行 PR、ADR 0041） | Claude | Muse | [7507922318](https://github.com/goodnasubi/sigil/pull/907#issuecomment-7507922318) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#908](https://github.com/goodnasubi/sigil/pull/908) | feat(client): P2-3 段 2 クライアント側（ClientProgram・client.fetch/fe | Claude | Muse | [7509011041](https://github.com/goodnasubi/sigil/pull/908#issuecomment-7509011041) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#910](https://github.com/goodnasubi/sigil/pull/910) | feat(#909): P2-3 段 3 server.* と境界検証・静的配信 | Claude | Muse | [7510319114](https://github.com/goodnasubi/sigil/pull/910#issuecomment-7510319114) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#912](https://github.com/goodnasubi/sigil/pull/912) | feat(#911): P2-3 段 4 fullstack CLI・生成後走査・完了確認 | Claude | Muse | [7511287756](https://github.com/goodnasubi/sigil/pull/912#issuecomment-7511287756) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#914](https://github.com/goodnasubi/sigil/pull/914) | docs(#913): ADR 0041 静的配信の CSP（wasm-unsafe-eval）と .wasm MIME | Claude | Muse | [7511731466](https://github.com/goodnasubi/sigil/pull/914#issuecomment-7511731466) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#916](https://github.com/goodnasubi/sigil/pull/916) | feat(#915): P2-4 段 1 Wasm 出力器の骨格と最小核 | Claude | Muse | [7512936117](https://github.com/goodnasubi/sigil/pull/916#issuecomment-7512936117) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#918](https://github.com/goodnasubi/sigil/pull/918) | feat(wasm): P2-4実装段2 値と破棄（線形メモリ・明示解放・停止の完全報告） | Claude | Muse | [7514109112](https://github.com/goodnasubi/sigil/pull/918#issuecomment-7514109112) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#920](https://github.com/goodnasubi/sigil/pull/920) | feat(codegen): P2-4 実装段3 UIのホスト層 (#919) | Claude | Muse | [7515393062](https://github.com/goodnasubi/sigil/pull/920#issuecomment-7515393062) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#922](https://github.com/goodnasubi/sigil/pull/922) | feat(codegen): P2-4 実装段4 通信（client.fetch・完了通知のホスト層接続）(#921) | Claude | Muse | [7516068623](https://github.com/goodnasubi/sigil/pull/922#issuecomment-7516068623) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#924](https://github.com/goodnasubi/sigil/pull/924) | feat(wasm): CLIとフルスタック接続（--emit wasm・.mjsローダー・CSP/MIME） | Claude | Muse | [7517804184](https://github.com/goodnasubi/sigil/pull/924#issuecomment-7517804184) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#928](https://github.com/goodnasubi/sigil/pull/928) | feat(wasm): 非UI入口の境界型をJS出力と同じ対応集合へ広げる | Claude | Muse | [7518664230](https://github.com/goodnasubi/sigil/pull/928#issuecomment-7518664230) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#931](https://github.com/goodnasubi/sigil/pull/931) | fix(wasm): Unit を欄・要素に持つ集成型の不正な .wasm を修正 (#927) | Claude | Muse | [7519127862](https://github.com/goodnasubi/sigil/pull/931#issuecomment-7519127862) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#932](https://github.com/goodnasubi/sigil/pull/932) | fix(wasm): 入口の境界の検査と書き込みの二重読みをなくす (#929) | Claude | Muse | [7520126971](https://github.com/goodnasubi/sigil/pull/932#issuecomment-7520126971) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#933](https://github.com/goodnasubi/sigil/pull/933) | feat(wasm): 入口の引数の篩型を入口の実行前に check 関数で検査する (#926) | Claude | Muse | [7520871099](https://github.com/goodnasubi/sigil/pull/933#issuecomment-7520871099) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#934](https://github.com/goodnasubi/sigil/pull/934) | feat(wasm): ParseError を入口の引数・戻り値に出せるようにする (#930) | Claude | Muse | [7521389422](https://github.com/goodnasubi/sigil/pull/934#issuecomment-7521389422) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#936](https://github.com/goodnasubi/sigil/pull/936) | feat(wasm): memory.grow の失敗を資源枯渇の停止として cleanup へ入れる (#935) | Claude | Muse | [7523636538](https://github.com/goodnasubi/sigil/pull/936#issuecomment-7523636538) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#938](https://github.com/goodnasubi/sigil/pull/938) | feat(wasm): client.fetch の応答の篩型検査・JS conv の二重読み・検査記述子の共通化 (# | Claude | Muse | [7525063001](https://github.com/goodnasubi/sigil/pull/938#issuecomment-7525063001) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#940](https://github.com/goodnasubi/sigil/pull/940) | fix(wasm): UI 経路の ui_call の入口で G_STOP/G_PRESSURE を戻す (#939) | Claude | Muse | [7525919060](https://github.com/goodnasubi/sigil/pull/940#issuecomment-7525919060) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#942](https://github.com/goodnasubi/sigil/pull/942) | docs(#941): P2 完了条件の検証記録（ADR 0038/0043 と本体・Atelier の照合） | Claude | Muse | [7526978009](https://github.com/goodnasubi/sigil/pull/942#issuecomment-7526978009) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#944](https://github.com/goodnasubi/sigil/pull/944) | test(wasm): Wasm 出力の実ブラウザ試験（3 エンジン、JS 出力と同操作比較）と CI browser  | Claude | Muse | [7528152407](https://github.com/goodnasubi/sigil/pull/944#issuecomment-7528152407) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#946](https://github.com/goodnasubi/sigil/pull/946) | docs(#945): 実ブラウザ試験の検証済み版（3 エンジン）の記録と完了点検記録の更新 | Claude | Muse | [7528490377](https://github.com/goodnasubi/sigil/pull/946#issuecomment-7528490377) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#948](https://github.com/goodnasubi/sigil/pull/948) | test(fullstack): フルスタック成果物の P1 コンテナ内確認試験と CI container ジョブ ( | Claude | Muse | [7529255846](https://github.com/goodnasubi/sigil/pull/948#issuecomment-7529255846) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#950](https://github.com/goodnasubi/sigil/pull/950) | test(fullstack): フルスタック小アプリの実ブラウザ操作試験（JS/Wasm 両出力・3 エンジン同一操作 | Claude | Muse | [7530663434](https://github.com/goodnasubi/sigil/pull/950#issuecomment-7530663434) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#952](https://github.com/goodnasubi/sigil/pull/952) | docs: Atelier現行版を照合しP2完了条件の検証記録を更新（#951） | Claude | Muse | [7531517455](https://github.com/goodnasubi/sigil/pull/952#issuecomment-7531517455) | 記録本文に head の記載なし。PR のコミットは 1 件（`989dd6c7`） | 全て成功／スキップ |
| [#954](https://github.com/goodnasubi/sigil/pull/954) | test: 共通適合例をWasm出力で実ブラウザ実行する試験（#953） | Claude | Muse | [7532408931](https://github.com/goodnasubi/sigil/pull/954#issuecomment-7532408931) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#956](https://github.com/goodnasubi/sigil/pull/956) | feat: Wasm出力で非UI入口のconsole.logをhost.log経由で実行（#955） | Claude | Muse | [7533829269](https://github.com/goodnasubi/sigil/pull/956#issuecomment-7533829269) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#958](https://github.com/goodnasubi/sigil/pull/958) | feat(wasm): console.log の Float を Wasm の中だけで文字列化する (#957) | Claude | Muse | [7534712463](https://github.com/goodnasubi/sigil/pull/958#issuecomment-7534712463) | 承認後に docs のみのコミット 1 件（`2b10113a`、`docs/p2-completion-check.md`） | 全て成功／スキップ |
| [#960](https://github.com/goodnasubi/sigil/pull/960) | fix(native): Float 文字列化の丸めを評価器・JS・Wasm と同じ「ちょうど半分は上へ」に揃える (# | Claude | Muse | [7535333308](https://github.com/goodnasubi/sigil/pull/960#issuecomment-7535333308) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#962](https://github.com/goodnasubi/sigil/pull/962) | feat(wasm): console.log の Unit を Wasm で実行できるようにする (#961) | Claude | Muse | [7536408201](https://github.com/goodnasubi/sigil/pull/962#issuecomment-7536408201) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#964](https://github.com/goodnasubi/sigil/pull/964) | docs: UI／フルスタックの console.log を対象外として p2-completion-check を更新 | Claude | Muse | [7536940797](https://github.com/goodnasubi/sigil/pull/964#issuecomment-7536940797) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#966](https://github.com/goodnasubi/sigil/pull/966) | feat(wasm): String.trim／lines を Wasm で実行できるようにする (#965) | Claude | Muse | [7537531023](https://github.com/goodnasubi/sigil/pull/966#issuecomment-7537531023) | 承認後に docs のみのコミット 1 件（`f980069d`、`docs/p2-completion-check.md`） | 全て成功／スキップ |
| [#968](https://github.com/goodnasubi/sigil/pull/968) | fix(wasm): 境界で先頭の U+FEFF を失わないようにする (#967) | Claude | Muse | [7538618923](https://github.com/goodnasubi/sigil/pull/968#issuecomment-7538618923) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#970](https://github.com/goodnasubi/sigil/pull/970) | feat(wasm): Bytes の一部操作を Wasm で実行できるようにする (#969) | Claude | Codex | [7539015864](https://github.com/goodnasubi/sigil/pull/970#issuecomment-7539015864) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#973](https://github.com/goodnasubi/sigil/pull/973) | feat(wasm): List.map／クロージャを Wasm で実行できるようにする (#971) | Claude | Muse | [7539878845](https://github.com/goodnasubi/sigil/pull/973#issuecomment-7539878845) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#976](https://github.com/goodnasubi/sigil/pull/976) | feat(wasm): List.min/max/find/max_by/min_by/sum(Float) を Was | Claude | Muse | [7540580015](https://github.com/goodnasubi/sigil/pull/976#issuecomment-7540580015) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#977](https://github.com/goodnasubi/sigil/pull/977) | fix(wasm): List.sum(Int) の桁あふれを Overflow の停止として報告する (#974) | Claude | Muse | [7541303662](https://github.com/goodnasubi/sigil/pull/977#issuecomment-7541303662) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#979](https://github.com/goodnasubi/sigil/pull/979) | feat(wasm): Option/Result の unwrap_or/map/ok_or/ok/map_err を | Claude | Muse | [7542392920](https://github.com/goodnasubi/sigil/pull/979#issuecomment-7542392920) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#981](https://github.com/goodnasubi/sigil/pull/981) | fix(ir_eval): Bytes.with_capacity の巨大容量で abort しないようにする (#97 | Muse | Claude | [7543396702](https://github.com/goodnasubi/sigil/pull/981#issuecomment-7543396702) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#982](https://github.com/goodnasubi/sigil/pull/982) | Wasm: Int の回転・ashr と Float のビット列変換に対応する（Issue #980） | Claude | Muse | [7543811278](https://github.com/goodnasubi/sigil/pull/982#issuecomment-7543811278) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#984](https://github.com/goodnasubi/sigil/pull/984) | Wasm・JS: ct_eq を実行できるようにする（Issue #983 第 1 段） | Claude | Muse | [7544724618](https://github.com/goodnasubi/sigil/pull/984#issuecomment-7544724618) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#985](https://github.com/goodnasubi/sigil/pull/985) | feat(codegen): Shared/Cell（スカラ・String の中身）を JS/Wasm で実行（#983 | Claude | Muse | [7546131413](https://github.com/goodnasubi/sigil/pull/985#issuecomment-7546131413) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#986](https://github.com/goodnasubi/sigil/pull/986) | feat(codegen): Shared/Cell の中身が構造体・列挙型・一覧でも JS/Wasm で実行（#983 | Claude | Muse | [7547091865](https://github.com/goodnasubi/sigil/pull/986#issuecomment-7547091865) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#987](https://github.com/goodnasubi/sigil/pull/987) | feat(codegen): Shared/Cell を欄・要素・クロージャ捕捉に持つ形を JS/Wasm で実行（#9 | Claude | Muse | [7548126130](https://github.com/goodnasubi/sigil/pull/987#issuecomment-7548126130) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#989](https://github.com/goodnasubi/sigil/pull/989) | docs(adr): ADR 0084 Shared／Cell の入れ子と入口境界（#988） | Claude | Muse | [7548606937](https://github.com/goodnasubi/sigil/pull/989#issuecomment-7548606937) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#991](https://github.com/goodnasubi/sigil/pull/991) | feat(codegen): 入れ子の Shared/Cell を JS/Wasm で実行（ADR 0084、#988） | Claude | Muse | [7549163954](https://github.com/goodnasubi/sigil/pull/991#issuecomment-7549163954) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#992](https://github.com/goodnasubi/sigil/pull/992) | 循環を含む構造体の --trace-drops の表示を有限にする（Issue #990） | Claude | Muse | [7550067491](https://github.com/goodnasubi/sigil/pull/992#issuecomment-7550067491) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#994](https://github.com/goodnasubi/sigil/pull/994) | ADR 0085: P2-5 本体側と Atelier の整合を確定する（Issue #993） | Claude | Muse | [7550593215](https://github.com/goodnasubi/sigil/pull/994#issuecomment-7550593215) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#996](https://github.com/goodnasubi/sigil/pull/996) | sigil check --json に検査の種類ごとの状態を足す（Issue #995、ADR 0085 H1） | Claude | Muse | [7551342783](https://github.com/goodnasubi/sigil/pull/996#issuecomment-7551342783) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#998](https://github.com/goodnasubi/sigil/pull/998) | spec／check の JSON の欄を文書化し、契約試験で固定する（Issue #997、ADR 0085 H2） | Claude | Muse | [7552149813](https://github.com/goodnasubi/sigil/pull/998#issuecomment-7552149813) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#1000](https://github.com/goodnasubi/sigil/pull/1000) | test/docs: LSP と spec／check の診断・仕様の一致試験と確認方法（P2-5 H3、#999） | Claude | Muse | [7552709680](https://github.com/goodnasubi/sigil/pull/1000#issuecomment-7552709680) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#1002](https://github.com/goodnasubi/sigil/pull/1002) | test/ci: Bearer 認証経路とコンテナ内サーバーの実ブラウザ試験（#1001） | Claude | Muse | [7554120533](https://github.com/goodnasubi/sigil/pull/1002#issuecomment-7554120533) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#1004](https://github.com/goodnasubi/sigil/pull/1004) | docs: ADR 0087 H4条件2の3点（司令塔IF・ガードレール分類表・記録庫）を記録 | Claude | Muse | [7570031227](https://github.com/goodnasubi/sigil/pull/1004#issuecomment-7570031227) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#1005](https://github.com/goodnasubi/sigil/pull/1005) | docs: H4条件3 DTO安定性の照合記録（司令塔DTOの連続2段は未成立） | Claude | Muse | [7570032708](https://github.com/goodnasubi/sigil/pull/1005#issuecomment-7570032708) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#1008](https://github.com/goodnasubi/sigil/pull/1008) | docs: ADR 0088 process.run 外部プロセス起動の標準操作（H4a の前提） | Claude | Muse | [7571039092](https://github.com/goodnasubi/sigil/pull/1008#issuecomment-7571039092) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#1009](https://github.com/goodnasubi/sigil/pull/1009) | H4a: process.run と仕様 JSON API サーバー（ide/server.sigil）途中経過 | Claude | Muse | [7574020230](https://github.com/goodnasubi/sigil/pull/1009#issuecomment-7574020230) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#1012](https://github.com/goodnasubi/sigil/pull/1012) | コンパイラ側境界検査: trust-base.list のリンク読み拒否・競合下試験・ADR 0089 更新 (#101 | Claude | Muse | [7574744522](https://github.com/goodnasubi/sigil/pull/1012#issuecomment-7574744522) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#1013](https://github.com/goodnasubi/sigil/pull/1013) | H4b: クライアントの仕様表示（型付き表示用 API・静的配信・js/wasm 同一表示） (#1011) | Claude | Muse | [7575457979](https://github.com/goodnasubi/sigil/pull/1013#issuecomment-7575457979) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#1017](https://github.com/goodnasubi/sigil/pull/1017) | Wasm 出力: 借用の再借用（&xs・&c）が借用の値を渡すようにする (#1014) | Claude | Muse | [7575667821](https://github.com/goodnasubi/sigil/pull/1017#issuecomment-7575667821) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#1018](https://github.com/goodnasubi/sigil/pull/1018) | 入れ子パターンで参照の中身を取り出すとき移動でなく借用で束縛する（#1016） | Claude | Muse | [7576009221](https://github.com/goodnasubi/sigil/pull/1018#issuecomment-7576009221) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#1019](https://github.com/goodnasubi/sigil/pull/1019) | SIR 検証: ループで移動した値の後始末の破棄を二重破棄と誤判定しない（#1015） | Claude | Muse | [7576780274](https://github.com/goodnasubi/sigil/pull/1019#issuecomment-7576780274) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#1021](https://github.com/goodnasubi/sigil/pull/1021) | H4c: クライアントの仕様差分表示（GET /api/spec_diff・画面 2・js/wasm 同一表示）(#10 | Claude | Muse | [7577517213](https://github.com/goodnasubi/sigil/pull/1021#issuecomment-7577517213) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#1023](https://github.com/goodnasubi/sigil/pull/1023) | H4d: クライアントの検証結果表示（GET /api/verification・画面 3・js/wasm 同一表示）( | Claude | Muse | [7578305040](https://github.com/goodnasubi/sigil/pull/1023#issuecomment-7578305040) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#1025](https://github.com/goodnasubi/sigil/pull/1025) | H4e: sigil ide と IDE 用 Docker（#1024） | Claude | Muse | [7579401950](https://github.com/goodnasubi/sigil/pull/1025#issuecomment-7579401950) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#1027](https://github.com/goodnasubi/sigil/pull/1027) | P2-5 と P2 全体の完了条件を再照合する | Codex | Claude | [7580815902](https://github.com/goodnasubi/sigil/pull/1027#issuecomment-7580815902) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#1030](https://github.com/goodnasubi/sigil/pull/1030) | main CI の全量テストで再現する回帰を修正する (#1029) | Codex | Claude | [7581758440](https://github.com/goodnasubi/sigil/pull/1030#issuecomment-7581758440) | コード読みの承認（7581556264）を、CI 緑の確認後に確定 | 全て成功／スキップ |
| [#1034](https://github.com/goodnasubi/sigil/pull/1034) | IDE の解析要求全体に期限と応答上限を設ける (#1028) | Codex | Claude | [7582303028](https://github.com/goodnasubi/sigil/pull/1034#issuecomment-7582303028) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#1035](https://github.com/goodnasubi/sigil/pull/1035) | 標準署名の型引数 E と利用者の型名の衝突を解消する | Codex | Claude | [7582804098](https://github.com/goodnasubi/sigil/pull/1035#issuecomment-7582804098) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#1036](https://github.com/goodnasubi/sigil/pull/1036) | Issue #1031: ハンドラ異常停止と親の待ちの競合によるサーバーの SIGSEGV を修正 | Claude | Codex | [7583354845](https://github.com/goodnasubi/sigil/pull/1036#issuecomment-7583354845) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#1037](https://github.com/goodnasubi/sigil/pull/1037) | Issue #1033: main の CI の失敗を Issue で知らせる | Claude | Codex | [7584127700](https://github.com/goodnasubi/sigil/pull/1037#issuecomment-7584127700) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#1039](https://github.com/goodnasubi/sigil/pull/1039) | IDE 画面 1 にワークスペース仕様の階層表示を追加する | Claude | Codex | [7585031787](https://github.com/goodnasubi/sigil/pull/1039#issuecomment-7585031787) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#1041](https://github.com/goodnasubi/sigil/pull/1041) | ADR 0094: 契約証明器の採用方針を起草する | Claude | Muse | [7586386326](https://github.com/goodnasubi/sigil/pull/1041#issuecomment-7586386326) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#1043](https://github.com/goodnasubi/sigil/pull/1043) | 契約証明器の核と対象部分集合の定義（ADR 0094 段 1） | Claude | Muse | [7587437341](https://github.com/goodnasubi/sigil/pull/1043#issuecomment-7587437341) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#1045](https://github.com/goodnasubi/sigil/pull/1045) | 契約の項目別の結果を check_status と sigil check --json に出す（ADR 0094 段  | Claude | Muse | [7588233415](https://github.com/goodnasubi/sigil/pull/1045#issuecomment-7588233415) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#1048](https://github.com/goodnasubi/sigil/pull/1048) | 契約の結果を版（ダイジェスト・時刻）に結び付け、Stale を出す（ADR 0094 段 3） | Claude | Muse | [7588785126](https://github.com/goodnasubi/sigil/pull/1048#issuecomment-7588785126) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#1050](https://github.com/goodnasubi/sigil/pull/1050) | IDE画面3の契約の項目別表示とCLI・LSP・IDEの一致試験（ADR 0094 段4） | Claude | Muse | [7590012469](https://github.com/goodnasubi/sigil/pull/1050#issuecomment-7590012469) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#1053](https://github.com/goodnasubi/sigil/pull/1053) | P2 完了条件を main f3c3116 基準で再判定する（ADR 0094 段 5） | Claude | Muse | [7590901582](https://github.com/goodnasubi/sigil/pull/1053#issuecomment-7590901582) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#1054](https://github.com/goodnasubi/sigil/pull/1054) | LSP hover の契約の行: 宣言の位置で同定し、証明結果を版つきで再利用する（#1052） | Claude | Muse | [7591503548](https://github.com/goodnasubi/sigil/pull/1054#issuecomment-7591503548) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#1057](https://github.com/goodnasubi/sigil/pull/1057) | IDE 稼働中の LSP の診断・hover の試験を追加する（#1055） | Claude | Codex | [7592435679](https://github.com/goodnasubi/sigil/pull/1057#issuecomment-7592435679) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#1059](https://github.com/goodnasubi/sigil/pull/1059) | CI の browser ジョブで IDE の Chromium 試験を実行する（#1058） | Codex | Claude | [7593276172](https://github.com/goodnasubi/sigil/pull/1059#issuecomment-7593276172) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#1061](https://github.com/goodnasubi/sigil/pull/1061) | IDE 画面 1 の運用上の限界 3 点を仕様として明示し、画面に表示する（#1060） | Claude | Codex | [7594982999](https://github.com/goodnasubi/sigil/pull/1061#issuecomment-7594982999) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#1063](https://github.com/goodnasubi/sigil/pull/1063) | CI の browser ジョブに IDE 画面1の限界確認テストを追加する | Codex | Claude | [7595513019](https://github.com/goodnasubi/sigil/pull/1063#issuecomment-7595513019) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#1065](https://github.com/goodnasubi/sigil/pull/1065) | ADR 0090 に IDE 画面 1 の運用上の限界を記録する | Codex | Claude | [7596343274](https://github.com/goodnasubi/sigil/pull/1065#issuecomment-7596343274) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#1067](https://github.com/goodnasubi/sigil/pull/1067) | コンテナの公開ポートへ直接接続する実ブラウザ試験を追加する（#1066） | Claude | Codex | [7596941391](https://github.com/goodnasubi/sigil/pull/1067#issuecomment-7596941391) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#1069](https://github.com/goodnasubi/sigil/pull/1069) | main の全量 test の確認結果を完了確認の記録へ記録する（#1068） | Claude | Codex | [7597981411](https://github.com/goodnasubi/sigil/pull/1069#issuecomment-7597981411) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#1072](https://github.com/goodnasubi/sigil/pull/1072) | P2-4 の Float ビット変換を JS と Wasm で揃える | Codex | Muse | [7599301054](https://github.com/goodnasubi/sigil/pull/1072#issuecomment-7599301054) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#1074](https://github.com/goodnasubi/sigil/pull/1074) | browser ジョブの Playwright 依存導入を安定化する | Codex | Muse | [7600074623](https://github.com/goodnasubi/sigil/pull/1074#issuecomment-7600074623) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#1077](https://github.com/goodnasubi/sigil/pull/1077) | コンパイラの出力上限超過を 502 として返す | Codex | Muse | [7601161481](https://github.com/goodnasubi/sigil/pull/1077#issuecomment-7601161481) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
| [#1079](https://github.com/goodnasubi/sigil/pull/1079) | fix(#1078): JS 出力の未対応診断テストの例を差し替える | Codex | Muse | [7604783378](https://github.com/goodnasubi/sigil/pull/1079#issuecomment-7604783378) | 承認時の head が最終 head と一致 | 全て成功／スキップ |
