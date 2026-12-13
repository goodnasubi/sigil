# 0094: 契約証明器の採用方針（証明済み・反例の扱い、実装段の分割。ADR 0006 決定 5・ADR 0043 決定 1・3、ADR 0085 補足）

- **状態**: 承認（typesafe-ai 正式判定は 2026-12-10 に実施済みで、6 問すべて暫定案と一致。判定対象外だった決定 5 と「空虚な証明」の扱いは、別系統のレビュー承認を経た実装で採用を確認。根拠は末尾に記録）
- **日付**: 2026-12-10（JST）
- **対象**: [Issue #1040](https://github.com/goodnasubi/sigil/issues/1040)、レーン E
- **置き換え・補足の対象**: [ADR 0006](0006-p0-scope-and-bootstrap.md) 決定 5（契約は実行時検査。静的検査は後で加える）、[ADR 0011](0011-type-system-scope.md) 決定 8（篩型の静的証明は見送り）、[ADR 0043](0043-p2-5-ide.md) 決定 1・3（画面 3 の状態の語彙）、[ADR 0085](0085-p2-5-ide-alignment.md) 決定 3・H1、[ADR 0092](0092-ide-verification-view.md)（H4d の検査の単位）
- **決めないこと**: 証明器本体・`src/check_status.rs`・IDE 画面 3 の実装、契約の言語の拡張（ループ不変条件・量化子）、停止性の証明、篩型の条件の静的証明、外部ソルバーの採用（段 6 の別 ADR）、`src/limits.rs`・`.github/CODEOWNERS`・`Cargo.toml` の変更。

## 背景

契約（`requires`・`ensures`）は実行時に検査される（ADR 0006 決定 5）。静的証明器は無く、`sigil check --json` の `ContractVerification` は常に `Unverified`（理由付き。`src/check_status.rs`）で、画面 3 は「証明済み」も「実際の反例」も出せない。P2 完了検証（`docs/p2-completion-check.md`）は、これを P2-5 の完了宣言不可の理由の 1 つとし、「採用する証明器を ADR で決める必要がある」と記録している。

守る前提は 3 つ。

1. **黙って証明済みに読まない**。型検査の合格・証明器の対象外・時間切れ・内部エラーは、どれも「証明済み」ではない（ADR 0043 決定 1）。
2. **契約は実行時にも検査され続ける**。静的証明は実行時検査を弱めず、省かない（ADR 0006。省く最適化は別の判断）。
3. **契約の意味は実行時の評価が決める**（ADR 0006 決定 5「契約の式の意味を先に固める」）。証明器は評価器と食い違ってはならない。

## 判断点と暫定案

### 決定 1: 証明器の形 — 自前の最小証明器から始め、外部ソルバーは信頼しない（暫定）

| 案 | 内容 |
|---|---|
| **A（暫定の採用案）`own_minimal_staged`** | 自前の最小証明器（Rust、依存なし）を、対象を小さな部分集合に絞って作り、段階的に広げる |
| B `external_solver_trusted` | Z3・cvc5 などの外部ソルバーを起動し、その「証明できた」をそのまま採用する |
| C `external_untrusted_checked` | 外部ソルバーは候補を出すだけとし、自前の小さな検証核が証明書または反例を確かめて初めて採用する |

暫定案 A。理由:

- 理念の「trust none・最小信頼基盤・独立検証・既定拒否」に合う。B はソルバーの全体が信頼基盤に入り、ソルバーの不具合が「証明済み」の偽の表示になる。
- 依存を足さない（`Cargo.toml` の依存追加には ADR と単独 PR が要る。既存の方針は依存クレートを足さない）。`FROM scratch` の IDE コンテナ（ADR 0093）に外部バイナリを入れず、`process.run` の許可表（ADR 0088）も広げない。
- 契約の言語を証明器の都合で先に狭めない（ADR 0006 の観点 4）。A は「証明できなければ `Unverified`」と倒すだけで、契約の書き方を制限しない。
- C は将来の拡張として残す（段 6、別 ADR）。そのときも「外部の主張は検証核が確かめるまで `Unverified`」を崩さない。

信頼基盤: 証明核は Rust の小さなモジュールとして**コンパイラの信頼基盤に入る**。大きさを抑え、独立検証として決定 4 の評価器との差分試験を必須にする。

### 決定 2: 証明の対象（段 1）と、証明済みと表示してよい条件（暫定）

**対象**（暫定。正確な文法は段 1 の PR で確定し、`docs/` に残す）: `effects none` の関数の `requires`・`ensures`。式は `Int`・`Bool` の引数・`result`・リテラル、算術（`+ - *`。桁あふれは次の条件で扱う）、比較、`&& || !`、`if` 式、`let`。関数本体は同じ部分集合の式だけで書かれたもの。呼び出しは、呼び出し先の `ensures` を仮定として使う。仮定してよいのは、呼び出し先が `effects none` で、この部分集合の契約を持つ関数のときだけ（契約は実行時にも常に検査され、違反は停止なので、「戻るなら成り立つ」を仮定してよい。ADR 0006 追記の `ensures` の意味と同じ部分正当性）。呼び出し先の `requires` を呼び出し側で示せなくても部分正当性としては成り立つが、「契約違反で停止しない」ことは主張しない。呼び出し先が効果あり・対象外の式を含むときは、その呼び出しを含む契約は対象外にする。段 1 で確定する。

**空虚な証明**: `requires` が充足不能（常に偽）のときは、`ensures` が空虚に証明できても `Passed` にせず、`Unverified`（理由 `VacuousRequires`）にする（段 1 の [対象部分集合の定義](../contract-prover-subset.md)で確定）。

**対象外**（すべて `Unverified`。`Failed` にしない）: ループ・再帰、`List` などの集成値・文字列、`old`（段 1 では持たない）、効果のある関数、契約式が許す範囲外の式。

**証明済み（`Passed`、画面の表記は「証明済み」）と出してよい条件**。次の**すべて**が満たされたときだけ:

1. 対象の契約（その関数の全 `ensures`、`requires` を仮定して）が、証明核によって閉じた（未解決の目標が残らない）。
2. 契約式と関数本体の全構成要素が対象の部分集合の内側にある。
3. `Int` の桁あふれが起こらないことも同じ証明で示されている（評価器では停止になる。示せなければ未証明。証明の意味は部分正当性（戻るなら `ensures` が成り立つ）だが、桁あふれの経路を「戻らない」として見逃さず、読み手が「安全」と誤読しないよう、示せた場合だけ `Passed` にする）。対象の算術は `+ - *` だけなので 0 除算は対象内で起こらない。除算を対象に足すときは、0 除算の不在をこの条件に加える。
4. 決められた探索の上限（時間・ステップ数・式の大きさ）の内側で終わった。上限の種類と理由の分類の対応は固定する: 時間（実時間）の上限は `Timeout`、ステップ数・式の大きさの上限は `ResourceLimit`。
5. 結果が検査した版（決定 4）に結び付いている。

それ以外は `Unverified` とし、`reason` に**分類つきの理由**（`OutOfScope`・`Timeout`・`ResourceLimit`・`Incomplete`（証明核が閉じられなかった）・`ProverError`）を残す。「証明できなかった」を契約の誤りとは読ませない。

状態の語彙は ADR 0043 決定 3 のまま変えない。`ContractVerification` の `Passed` を「証明済み」、`CounterExample` を「反例あり」、`Unverified` を「未検証」と表示する。`TypeCheck`・`EffectCheck` の `Passed` は従来どおり「成功（契約の証明ではない）」で、混同しない。

### 決定 3: 検査の単位 — 契約の結果は項目（関数）単位で持つ（暫定。ADR 0092 決定 1 の拡張）

契約の証明は関数ごとに成否が決まるので、`ContractVerification` はモジュール単位の 1 件のままでは足りない。`sigil check --json` に、契約を持つ項目ごとの結果（`contracts: [{ item, status, reason, counter_example }]`）を**互換の欄の追加**として足し（`format` の版の扱いは段 2 の PR で決める）、モジュール単位の `ContractVerification` は集約とする。

- 集約: 全項目が `Passed` なら `Passed`、1 件でも `CounterExample` なら `CounterExample`、それ以外は `Unverified`（理由は件数の内訳）。契約を持つ項目が 1 件も無いモジュールは `Passed` と言わず `Unverified`（理由 `NoContracts`）。
- **段 2 での確定（`format` と形）**: `contracts` はトップレベルの欄（`{file, item, status, reason, counter_example}` の配列）として足し、既存の欄（`checks` の要素の形を含む）は変えない。欄の追加なので **`format` は 1 のまま**（ADR 0019 決定 1）。理由は `分類: 説明` の形で、分類を先頭で読める。`CounterExample` の集約の `reason` は件数の内訳。契約が `requires` だけの項目は `Unverified`（`NoContracts`）、`impl` の関数は `Unverified`（`OutOfScope`）。
- **段 3 での確定（版への結び付け）**: `contracts` の各要素に `digest`（`sha256:<16 進>`。既存の SHA-256 の実装）と `checked_at`（Unix 秒／null）を足し、トップレベルに `sources: [{file, digest, checked_at}]` を足す（欄の追加。**`format` は 1 のまま**）。ダイジェストは検査（証明器にかけた）ソースの内容。`sigil check --json` は検査のあとにソースを読み直し、内容が違えば（読めなければ）項目をすべて `Stale`、モジュール単位の `ContractVerification` も `Stale` にする（反例・証明済みを別の版のものとして出さない）。検査後に結果を読む側は現在のソースのダイジェストと比べて `Stale` を判断する（`check_status::is_stale`）。サーバーは結果を保存しない。
- ADR 0092 決定 1 の「型検査・効果検査の項目別の状態は持たない」はそのまま（契約の項目別だけを足す。診断の対応づけの規則は変えない）。

### 決定 4: 反例と、検査した版への結び付け（暫定）

- **反例（`CounterExample`）と出してよい条件**: 証明核が見つけた入力が `requires` を満たし、その入力で**評価器が関数を実際に実行して `ensures` が偽になる**ことを確認できたときだけ。評価器で再現できない候補は `CounterExample` にせず `Unverified`（理由 `UnreproducedCandidate`）。独立検証（証明核の主張を信じず、既に信頼している評価器で確かめる）。再現の実行は `effects none` の関数に限り、時間・ステップの上限を持つ。
- **形**: 引数名→値の文字列（`counter_example` は文字列のまま。構造化は後段）。長さの上限を持ち、超えたら切り捨てず `Unverified`（理由 `CounterExampleTooLarge`）。
- **版への結び付け**: 各結果に、検査したソースの内容のダイジェスト（版の識別が目的で、暗号強度は要件にしない。アルゴリズムは段 3 で既存の実装から選ぶ）と、検査の実行時刻（Unix 秒。取れなければ null）を付ける。ADR 0043 決定 3 の `(SnapshotId, ModulePath, ItemName, CheckKind)` に、ダイジェストを足す形。画面は、現在のソースのダイジェストと結果のダイジェストが違えば `Stale` と出す（ADR 0092 の入力欄の変更による `Stale` に加え、同じパスのソース変更を検知できる）。サーバーは要求のたびに検査するので結果を保存しない（キャッシュは決めない）。

### 決定 5: CLI・LSP・IDE は同じ契約状態を共有する（段 4 で採用）

契約状態の導出は `src/check_status.rs`（H1）の 1 か所に置き、CLI（`sigil check --json`）が出す。IDE のサーバーは従来どおりコンパイラを呼んで**そのまま渡す**（自前で導き直さない）。LSP は診断の意味を変えず、hover（ADR 0086）に契約の項目別の状態を足す（`sigil/spec` の名は実装しない）。3 者の一致は、同じ入力で自動比較する試験（段 4）で確かめる。

**段 4 での具体化（実装 #1049）**:

- 表示の語は 1 か所（`ItemStatus::display`）に置き、LSP の hover は `契約の検証: <表示>` の 1 行を、型検査・効果検査を通った文書の、契約を持つ関数・メソッドの**宣言**の hover（カーソルが宣言の上にあり、`SpecItem` の位置 `span` が一致するもの。呼び出しの箇所・本文の中は対象外）の末尾に足す（通っていない文書には付けない。CLI が通ったファイルだけを証明器にかけるのと同じ。本文は `sigil spec` の `text` のまま。`tests/lsp_consistency_999.rs` は本文の一致と、契約の行が契約を持つ項目だけに付くことを確かめる）。IDE のクライアントは同じ語を Sigil で持ち（`ide/client.sigil`）、「証明済み」は `Passed` の項目の行とモジュール単位の `ContractVerification` の `Passed` だけから出す（型検査・効果検査の `Passed` は「成功（契約の証明ではない）」）。3 者の自動比較は段 4 の `tests/ide_contracts_1049.rs`（CLI の `contracts`・IDE の `/api/verification`・LSP の hover を同じ入力で比べる）。
- LSP の hover は開いている文書の内容を証明器にかける。結果は文書の本文のダイジェストと項目名に結び付けて再利用する（本文が変われば別のキーで、古い「証明済み」は出ない。反例・時間切れ・保存済み文書で再現できなかった結果は再利用しない。Issue #1052）。反例の再現はディスクの内容で行うので、未保存の編集があるときは再現できず、候補は `UnreproducedCandidate` の `Unverified` になる（反例を偽って出さない側）。
- **読む側の `digest` 照合は、結果を保持して後で使う読む側では必須**。要求ごとに検査して保存しない読む側（IDE サーバー）は要さない（`docs/json-output.md`）。複数ファイルの読み直しは、そのファイルの検査の直後。

### 決定 6: 実装 PR の分割（段表と各段の完了条件）

各段は 1 PR・**主レーン 1 つ**で、前の段のマージ後に起こす。他のレーンのファイルに触れる必要があるときは最小限にとどめ、理由を PR に書く（AGENTS.md 基本原則 2）。段表の「レーン」欄は、主レーン（太字）と、触れうる他のレーンを表す。実装の PR は本 ADR に反する場合、ADR の修正 PR を先に出す。

| 段 | 内容 | レーン | 完了条件 |
|---|---|---|---|
| 0 | 本 ADR のマージと、正式判定の反映（判定結果表の記入と `records/` への保存は済み） | **E** | 判定結果表を埋め、暫定と異なる決定を修正する。`records/` に入出力を残す |
| 1 | 契約の対象の部分集合の文法・意味を `docs/` に定義し、証明核（内部 API のみ。CLI・JSON に出さない）を実装する | **B5** | 証明できる例・できない例（対象外・桁あふれ・0 除算・時間切れ）。**評価器との差分試験**（乱数入力で、証明済みの契約が評価器で破れない。反例が評価器で再現できる）。`cargo clippy -D warnings`、既存の試験は変更なしで通る |
| 2 | `check_status` と `sigil check --json` に、項目別の契約の結果（決定 3）を出す | **B5**（出力の整形で D1 に最小限） | 既存の「契約検証は常に `Unverified`」の試験を、証明できる・できない・対象外の例に更新する。`Passed` が出る条件（決定 2 の 5 つ）の**負例が全部 `Unverified`**。`format` の扱いを記録する |
| 3 | 版への結び付け（ダイジェスト・時刻）と、ソース変更による `Stale` | **B5**（出力の整形で D1 に最小限） | 同じパスの内容変更で結果が `Stale` になる試験。ダイジェストが同じなら同じ結果 |
| 4 | IDE 画面 3 の表示（証明済み・反例・理由の分類・項目単位）と、CLI・LSP・IDE の一致試験 | **E** | `--client js`・`--client wasm` の同一表示。「証明済み」が `Passed` 以外から出ないこと。3 者の自動比較 |
| 5 | P2-5 画面 3 と P2 全体の完了検証の再実施 | **E** | `docs/p2-completion-check.md` の再判定。完了宣言の可否は検証の結果で決める |
| 6（任意） | 外部ソルバーを「候補を出すだけ」の役として足す（決定 1 の C） | 別 ADR | 別 ADR の判定で決める。本 ADR は決めない |

## 影響

- 契約の書き方は変わらない（ADR 0006 の観点 4）。証明できない契約は `Unverified` のままで、実行時検査は残る。
- `src/lib.rs` への追加、`src/check_status.rs`・`sigil check --json` の拡張は段 1〜2 の PR で行う。`Cargo.toml`・`src/limits.rs`・`.github/CODEOWNERS` は変更しない。
- 本 PR（起草）は `docs/` のみで、`sigil spec` の出力・文法・型規則・実行時の挙動を変えない。

## 正式判定の記録

- **状態**: **実施済み**（2026-12-10、見張り側、typesafe-ai `jev-1.13.0`）。6 問すべて起草者の暫定案と一致し、決定内容と段表の変更は無い（レーンの欄と条件の文言は、別系統のレビューの指摘で明確化した）。評価軸は下の案のとおりで、判定の途中で変えていない。
- **入出力**: 原本は見張り側の `~/workspace/goals/sigil-development/hidden_files/typesafe-adr0094-20261210-{input,output}.json`。`docs/decisions/records/typesafe-adr0094-20261210-{input,output}.json` は、その原本の内容の写しで（`state` 全文・トークン数を含む。当初は判定コメントの結果表から再構成した写しを置いていたが、原本の内容へ差し替えた）、判定の入出力を記録として残す。

### 当初の判定対象外 2 点の採用確認

[Issue #1083](https://github.com/goodnasubi/sigil/issues/1083) で、当初の 6 問に含まれなかった 2 点の採用を、別系統のレビュー承認を経てマージされた実装と試験で確認した。正式判定の結果は当初の 6 問分で、所有者は採用した方針を後から見直せる。

- **空虚な証明**。段 1 の [対象部分集合の定義](../contract-prover-subset.md) で暫定案を確定した。[証明核の試験](../../tests/prove_1042.rs)は充足不能な `requires` に対して証明核が `Unverified(VacuousRequires)` を返すことを確かめ、[`check_status` の試験](../../tests/check_contracts_1044.rs)は CLI が使う項目別結果の状態が `Unverified`、理由が `VacuousRequires` になることを確かめる。[段 1 の承認（PR #1043）](https://github.com/goodnasubi/sigil/pull/1043#issuecomment-7587437341)・[段 2 の承認（PR #1045）](https://github.com/goodnasubi/sigil/pull/1045#issuecomment-7588233415)
- **決定 5**。段 4 で CLI と LSP が同じ契約状態の導出を使い、IDE サーバーが CLI の `contracts` を渡す構成を採用した。[`cli_lsp_and_ide_agree_on_every_contract_item`](../../tests/ide_contracts_1049.rs) が同じ入力で CLI・LSP hover・IDE API の項目別の状態を比較する。[段 4 の承認（PR #1050）](https://github.com/goodnasubi/sigil/pull/1050#issuecomment-7590012469)

なお、決定 5 の見出しの「段 5 で採用」は、実際の採用が段 4 だったため「段 4 で採用」に直した（本文の決定の内容は変えていない）。

段 5 では既存の試験記録を使って [完了条件を照合](../p2-completion-check.md) した。[段 5 の承認（PR #1053）](https://github.com/goodnasubi/sigil/pull/1053#issuecomment-7590901582)

### 判定結果（2026-12-10、`jev-1.13.0`）

| 問い | 判定結果 | 確率 | confidence | 暫定案との一致 |
|---|---|---|---:|---|
| `prover_shape` | `own_minimal_staged` | 0.99（`external_untrusted_checked` 0.01、`external_solver_trusted` 0.00） | 0.98 | 一致 |
| `proved_condition` | `all_five_conditions` | 1.00 | 1.00 | 一致 |
| `status_unit` | `per_item_with_module_rollup` | 0.88（`module_only` 0.09、`per_item_all_checks` 0.03） | 0.82 | 一致 |
| `counter_example_policy` | `replay_in_evaluator` | 0.94（`never` 0.06、`trust_prover` 0.00） | 0.91 | 一致 |
| `version_binding` | `source_digest_and_time` | 0.94（`path_only` 0.05、`time_only` 0.01） | 0.91 | 一致 |
| `stages` | `six_stages` | 0.97（`one_pr` 0.02、`three_stages` 0.01） | 0.96 | 一致 |

確率は設計の正しさの証明ではない。採用理由は、理念（trust none・最小信頼基盤・独立検証・既定拒否）と、依存を足さない方針の維持にある。

### 判定にかけた問い

**評価軸（`state` の冒頭に固定する案）**: Sigil は AI がコードを書き人間は仕様だけをレビューする言語である（ADR 0001）。契約状態の表示は、人間が仕様をレビューするときの根拠になるため、偽の「証明済み」は最も重い誤りとする。最小信頼基盤・独立検証・既定拒否（証明できなければ未検証）・契約は実行時にも検査され続けること・依存クレートを足さない方針・評価器との意味の一致を維持する。

| 問い（`choice`） | 採用案（起草者） | 比較案 | 判断の材料・理由 |
|---|---|---|---|
| `prover_shape` 証明器の形 | `own_minimal_staged`（決定 1 の A） | `external_solver_trusted`（B）／`external_untrusted_checked`（C） | 信頼基盤・依存・コンテナの最小構成。B は偽の証明済みの経路が増える。C は検証核が要り、初版には大きい |
| `proved_condition` 証明済みの条件 | `all_five_conditions`（決定 2 の 5 条件すべて） | `solver_closed_only`（証明核が閉じれば足りる）／`type_checked_implies`（型検査合格で足りる） | 偽の証明済みが最も重い誤り。桁あふれは評価器では停止になる |
| `status_unit` 契約結果の単位 | `per_item_with_module_rollup`（決定 3） | `module_only`（H4d のまま）／`per_item_all_checks`（型・効果も項目別） | 契約の証明は関数単位で決まる。型・効果の項目別はコンパイラが持たず（ADR 0092）、別の拡張 |
| `counter_example_policy` 反例の出し方 | `replay_in_evaluator`（評価器で再現できたものだけ） | `trust_prover`（証明核の出力をそのまま）／`never`（反例は出さない） | 独立検証。再現できない候補は未検証に倒す |
| `version_binding` 版への結び付け | `source_digest_and_time`（決定 4） | `time_only`／`path_only`（H4d のまま） | 同じパスのソース変更の検知。保存（キャッシュ）は決めない |
| `stages` 実装段の分割 | `six_stages`（決定 6。段 6 は任意） | `three_stages`（証明核＋連携、表示、完了検証）／`one_pr`（一括） | 各段を単独で試験でき、評価器との差分試験を先に置ける |
