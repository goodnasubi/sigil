# AGENTS.md — Sigil の AI エージェント向け作業ルール

すべての AI エージェント（Claude Code・Gemini・Meta Muse・Codex 等）が最初に読む、単体完結の指示書。
詳細は [docs/PARALLEL_DEV.md](docs/PARALLEL_DEV.md)（運用）、[REVIEW.md](REVIEW.md)（レビュー規約）。迷ったらそちらを読む。`check.rs` の分割は完了済みで、計画は [docs/CHECK_SPLIT_PLAN.md](docs/CHECK_SPLIT_PLAN.md) に記録として残す。

**文書の優先順位**: 作業ルールの正はこの文書（AGENTS.md）。`docs/PARALLEL_DEV.md` は補助・履歴（草案 v0.1）で、食い違いがあれば AGENTS.md を優先する（`CLAUDE.md`・`GEMINI.md` は AGENTS.md への入口）。レビュー規約は REVIEW.md が詳細を持つ。

## プロジェクト

Sigil は、AI がコードを書き、人間は仕様だけをレビューする言語。処理系は Rust 製。設計判断は `docs/decisions/` の ADR にある。

## 基本原則

1. 1 エージェント = 1 作業ツリー = 1 ブランチ = 1 PR。作業ツリーを共有しない。
2. 変更は担当レーン内だけ。レーン外は最小限とし、理由を PR に書く。
3. 小さい PR を頻繁に出す。ブランチは 1 日以内に PR にする。
4. 設計判断が要る変更は ADR の PR を先に出す。ADR と食い違う実装を黙って通さない。
5. `main` へ直接 push しない。必ず PR を経由する。
6. レビューは作者と別系統のエージェントが行う。自分の PR を自分で承認しない。
7. サブエージェントには各自の依頼を実行させる（サブエージェントを使う全エージェントに適用。Claude Code に限らない）。モデル選択などの詳細は「トークンの節約」に従う。

## 作業開始の手順

1. **バックログ同期（アンロック・自動起票）**
   - 時機: Issue を選ぶ前と、自分の PR がマージされ Issue がクローズされた直後。後続 Issue の `blocked` 解除と新規起票を行う。
     - Windows (PowerShell): `pwsh -File scripts/sync-issues.ps1`
     - Linux / Cloud (Bash): `bash scripts/sync-issues.sh`
     - `--dry-run` は書き込まず内容だけを表示（まず `--dry-run` で確かめるとよい）。
   - 実行者は一意: その同期で解放・起票される前提 Issue を完了させた PR の作成者だけ。他者は同じタイミングで実行しない。
   - 起票は必ずスクリプト経由。使えない環境で手動起票する場合も、本文末尾に `<!-- backlog-id: <spawn_rules の id> -->` を必ず含める。
   - 同じ `spawn_rules` から重複したら、番号の小さい方を正とする。大きい方を作ったエージェントが、正へのリンクをコメントして自分でクローズする。
2. **タスク確保（排他ロック）**
   - `agent:<agent>` ラベルを排他ロックに使う（`<agent>` は `claude` / `gemini` / `muse` / `codex`。agy はブランチ名の接頭辞に `agy` を使い、ロック用ラベルは `agent:gemini` を使う。Duet はブランチ名の接頭辞に `duet` を使い、ロック用ラベルは `agent:claude` を使う）。
   - 着手前に `gh issue list --state open` と `gh pr list --state open` を確認する。
   - `agent:*` か `blocked` の付いた Issue、および同じ `lane:*` のオープン PR があるレーンの Issue は絶対に取らない（1 レーン同時に 1 PR まで）。
   - 未着手の Issue を選んだら、即座に自分のラベルを付け、ブランチ名をコメントしてロックする:
     ```
     gh issue edit <番号> --add-label "agent:<agent>"
     gh issue comment <番号> --body "着手: `<agent>/<lane>/<番号>-<slug>`"
     ```
   - 2 体がほぼ同時に付けたら、着手コメントの投稿時刻が早い方を正とし、遅い方はラベルを外して手を引く。
   - PR 本文に `Closes #<番号>` を必ず含める。
3. ブランチは最新の `main` から、名前 `<agent>/<lane>/<issue番号>-<slug>` で作る（Duet の直接依頼など Issue の無い作業では、`<agent>/<lane>/<slug>` の形も可）。Issue の無い作業では、2 のラベル付け・着手コメントと `Closes #<番号>` は不要。4 の作業ツリー名は `<短いパス>/sigil-<agent>-<slug>` のように `<issue>` を `<slug>` で代用する。
4. ローカルでは独立した作業ツリーを作る。
   ```
   git fetch origin
   git worktree add <短いパス>/sigil-<agent>-<issue> -b <agent>/<lane>/<issue>-<slug> origin/main
   ```
   - Windows では短いパスを使う（例: `C:\w\sigil-codex-123`）。
   - `CARGO_TARGET_DIR` は作業ツリーごとに分け、`CARGO_BUILD_JOBS` で CPU 使用を抑える。
   - クラウドでは `git worktree` は不要。
5. クラウドでは、こまめにコミットして push する。

## コミットメッセージ

全コミットの末尾に、作者エージェントをトレーラーで記録する。

```
<日本語の件名（1 行）>

<本文（任意）>

Agent: claude
Agent-Model: <モデル名>
Agent-Env: cloud
```

- `Agent:` は必須。値は `claude` / `gemini` / `muse` / `codex` / `antigravity`（agy の `Agent:` は `antigravity`、Duet の `Agent:` は `claude`。Duet は Claude 系統のため、Claude 作 PR の別系統レビューには使えない。それ以外はブランチ名の `<agent>` と同じ）。
- `Agent-Model:` は必須。自分が動いているモデルの識別名を、その実行環境で名乗っている名前のまま書く（例: `claude-sonnet-5-5-medium`、`gemini-4-argon-medium`、`gpt-oss-120b-medium`）。正確な識別名が分からないときは、判明している最も具体的な名前を書く。
- `Agent-Env:` は必須。値は `local-windows` / `cloud` / `cloud-shell` / `remote` / `htch-runtime`（クマの実行環境）。
- トレーラーは本文と空行 1 行をあけ、末尾にまとめる。
- 人間の手作業コミットには付けない（`Agent:` が無いコミット = 人間）。
- 他のエージェントから引き継いで追加コミットする場合は、そのコミットを書いたエージェント自身の名前を書く。
- rebase・squash でトレーラーを失わない。squash では含まれる全エージェントの `Agent:` 行を残す。
- 確認: `git log --format='%h %(trailers:key=Agent,valueonly) %s'`

## PR を出す前の確認（ローカルは最小限、全量は CI）

`.sigil` を書いたり直したりしたら、まず `sigil fmt <ファイル>` で整形し、次に `sigil check <ファイル>` で検査する。
正規形の検査は `sigil fmt --check` が担い、`sigil check` は正規形でないこと自体を理由にエラーとしない（ADR 0103 決定 D）。

```
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test --test <変更範囲のテスト>
```

- 全量の `cargo test` はローカルで回さない。CI に任せる。
- `CAP_SYS_TIME` を持つ環境（root の `CapBnd` を含む）では、時計補正の試験（`tests/stdlib_clock_816.rs`・`tests/stdlib_clock_adjust_native_816.rs`）は意図的に `assert` で失敗する（ホストの時計を変えないための安全側の挙動）。権限のある開発機や特権付きの CI コンテナで全量を流して落ちたら、試験の不具合ではなく環境の権限が原因なので、権限を外して（`setpriv --bounding-set=-sys_time` など）流し直す。
- `origin/main` にリベースしてから実行する。
- ツールチェーンが無い環境ではローカル確認を省略してよい。その場合は PR に「ローカル確認なし・CI に委任」と書く。
- `scripts/*.sh` は bash 用で、Windows では Git Bash か WSL でのみ動く。ネイティブ出力は Linux x86-64 のみ。Windows ではその確認を CI に任せる。

## レーン（担当ファイル）

| レーン | 担当ファイル |
|---|---|
| A1 構文 | `lexer`, `parser`, `ast` の追加 |
| A2 整形・仕様 | `fmt`, `spec`, `json` |
| B1 型・解決 | `check/{types,unify,resolve,generics}` |
| B2 トレイト | `check/{traits,register,items}` |
| B3 所有権 | `check/ownership`, `borrow` |
| B4 式・文 | `check/{stmt,expr,pattern,closure,call}`, `exhaustive` |
| B5 効果・契約 | `check/{effects,fn_check}`, `effects`, `verify` |
| C1 SIR | `lower`, `ir`, `ir_eval` |
| C2 ネイティブ | `codegen/**`, `codegen.rs`, `native` |
| D1 ツール | `lsp/**`, `lsp.rs`, `project`, `modpath`, `main` |
| D2 標準ライブラリ | `stdlib` |
| E 文書 | `docs/**`, `examples/**`, `tests/**`（テスト基盤用または横断テスト用の新規ファイルのみ。変更に伴う新規テストファイルは、その変更のレーンの PR に含めてよい） |

上の表に載っていないファイルの担当（機能別の割り当て。2026-12-12、Issue #1142 B6 の決定）:

| 対象 | 担当 |
|---|---|
| `check/{mod,util,tests}.rs`、`check_status` | B 群。`check/mod.rs`・`check/util.rs` は共有（追加のみ・小さい PR、どの B レーンも触れる）。`check/tests.rs` は触る検査の B レーン。`check_status`（`sigil check --json` の検査の種類ごとの状態）は B5 |
| `prove/**`（契約証明器） | B5 |
| `ct/**`（定数時間検査） | B5（`tests/ct_rules.rs` は通常のテスト。下の注記のとおり CODEOWNERS 対象外） |
| `diag.rs`、`diag_recipes.rs`（診断） | B5 |
| `exec`, `repl`, `report`, `fullstack`, `ide`, `ui_check` | D1 |
| `shared/**` | 共有。各レーンが使う共通部で、追加のみ・小さい PR（`lib.rs` と同じ扱い） |
| リポジトリ直下の `ide/`（Sigil 製の IDE のソース）、`docker/`、`tools/` | D1 |
| `editors/**`（エディタ拡張。TextMate 文法・VS Code 拡張） | D1 |
| `scripts/**` | E（運用スクリプト）。`scripts/trust-base-diff.sh` は CODEOWNERS 対象で、下の CODEOWNERS 対象全般の注記に従う |
| `assets/**`、ルート直下の文書（`README.md` 等）、サイト本体（`index.html`、`llms.txt`、`llms-full.txt`） | E |
| `.config/`、`.devcontainer/`、`.github/PULL_REQUEST_TEMPLATE.md`（開発環境・CI 設定） | E |
| `templates/**`、`.github/ISSUE_TEMPLATE/**`、直下の `install.sh`／`install.ps1`（プレビュー配布まわり） | E |
| `.github/workflows/**`、直下の設定ファイル（`.gitignore`・`.gitattributes`・`.dockerignore`）、ロゴ画像（`sigil-logo-mint.jpg`・`sigil-logo-orange.jpg`） | E |
| `src/lib.rs`、`src/error.rs` | 共有（追加のみ・小さい PR、どのレーンも触れる） |
| `trust-base.list` | 下の CODEOWNERS 対象全般の注記に従う（CODEOWNERS 対象。人間の承認が要る） |

どれにも当てはまらない新しいファイルは、機能が近いレーンへ置き、迷ったら Issue にコメントして確認する。

## 触ってはいけない・特別な扱いのファイル

| ファイル | 規則 |
|---|---|
| `.github/workflows/**` | エージェントが通常の PR 手続き（CI が緑 + 別系統のエージェントの承認）で変更できる |
| `.github/CODEOWNERS` | 原則として人間のみ変更する。所有者が個別の作業について委任した場合は、その範囲に限りエージェントが変更できる（最初の適用例: 2026-11-22 の Issue #550 への委任） |
| `src/stdlib/http_limits.sigil`（上限の既定値） | 所有者承認必須（CODEOWNERS 対象）。エージェントは PR を作成できるが、マージには所有者承認の記録が要る（2026-12-12 の所有者の決定、Issue #1142 B4） |
| `src/ast.rs`, `src/ir.rs` | 契約変更。変更だけの小さい PR を単独で出し、`contract-change` ラベルを付ける |
| `Cargo.toml`, `Cargo.lock` | 依存の追加は ADR が必要。単独の PR にする |
| `src/lib.rs`, `src/error.rs` | 追加のみ。1 エントリ 1 行、アルファベット順、他の変更を混ぜない |

- CODEOWNERS 対象（`.github/CODEOWNERS` に載る全パス）は「所有者承認必須」であり、一律に「人間のみ変更」ではない。エージェントは PR を作成できるが、マージには所有者承認の記録（下の「レビューとマージ」）が要る。例外は `.github/CODEOWNERS` 自体で、上の表のとおり（Issue #1142 B5）。
- 過去の ADR や記録に、`src/limits.rs` を人間専用・人間のみとする記述がある。これは上限の既定値の予定のパス（実在しない）による当時の記述で、現行の対象と扱いは上の表のとおり（`src/stdlib/http_limits.sigil`、所有者承認必須）。
- `tests/ct_rules.rs` は CODEOWNERS の対象外。通常のテストファイルとして扱い、新規作成・変更とも通常の PR 手続きによる。
- テストは原則、新しいファイル（`tests/<機能>.rs`）を足す。既存テストファイルへの追記はそのレーンの担当だけ。新規テストファイルのレーン扱いはレーン表Eのとおり。
- 依存クレートは足さない方針（JSON も自前実装）。

## レビューとマージ

レビューの観点・チェック項目・信頼性チェックリストなどの詳細は [REVIEW.md](REVIEW.md)（origin/main 側）に従う。レビューの読み方は [docs/defect-discovery.md](docs/defect-discovery.md)（不具合発見スキル）が正本であり、レビュー依頼ではこのリポジトリ内パスで参照する。レビュー時は対象 PR のブランチではなく、必ず main 側の REVIEW.md を参照すること。

| 変更の種類 | 人間のレビュー | マージの条件 |
|---|---|---|
| コードのみ（仕様に影響しない） | 不要 | CI が緑 + 別系統のエージェントの承認 |
| 仕様の変更（`sigil spec` の出力・文法・型規則） | 不要。「判断の手順」に従う | CI が緑 + 別系統のエージェントの承認 |
| ADR の追加・変更 | 不要 | CI が緑 + 別系統のエージェントの承認 |
| セキュリティ関連（ADR 0020、CODEOWNERS 対象） | **必須** | CI が緑 + 別系統のエージェントの承認 + CODEOWNERS の承認 |

- CODEOWNERS の承認は、全エージェントと所有者が同じ GitHub アカウントを共有し正式なレビュー承認が使えないため、PR または Issue のコメントへの承認記録（先行承認を含む）をもって行う。
- 人間の承認は、対象の Issue の段階で、範囲を明示して先行して与えることもできる（先行承認）。先行承認がある場合、その範囲内の差分にとどまる PR は、CI が緑で別系統のエージェントの承認が揃えば、改めて人間の承認を得ずにマージしてよい。差分が承認の範囲を超える場合は先行承認は及ばず、改めて人間の承認が必要になる。


## ADR

- ADR の PR は ADR だけにする（実装を混ぜない）。この規則は今後も維持する。
- ADR 0090〜0093 は、ADR と実装を同じ PR に入れた**過去の例外**（[ADR の README](docs/decisions/README.md) の「ADR と実装を同じ PR に入れた例外」に記録）。遡及して分割はしない。今後は例外を作らず、実装が要るときは先に ADR の PR を出す。
- 番号は `docs/decisions/README.md` に「予約」の行を足して確保する。他の PR と重ねない。
- 実装中に ADR との食い違いを見つけたら、実装を止めて ADR の修正 PR を出す。

## 判断の手順

判断が要る場面（仕様の決定・変更・削除、仕様に影響するか迷う場合、その他の作業上の判断）では、次の手順で決める。仕様の変更に人間の事前承認は必須としない。

1. 対象プロジェクトの理念に照らして考える。
2. typesafe-ai で正式判定する。
3. 判定を経ても判断がつかない場合だけ、人間へ提示して判断を仰ぐ。

- 決定と根拠は ADR／Issue に記録し、人間が後から確認し、決定を覆せる状態を保つ。
- 判定 API の呼び出し方法:
  - typesafe-ai: `POST https://api.typesafe.ai/v1/systemone`。ヘッダーは `Authorization: Bearer $TYPESAFE_API_KEY` と `Content-Type: application/json`。本体は `{"model": "jev-1.13.0", "state": "...", "questions": {...}}`。
  - `questions` は辞書形式で渡す（リスト形式だと HTTP 422 になる）。問いの形は `{"type": "choice", "criteria": {"<選択肢id>": "<説明>"}}`。`type` は `choice` のほか `noul`（yes/no の確率）も使える。応答の `answers` に確率と `confidence` が返る。
  - `state` の冒頭に評価軸を固定して書く（プロジェクトの理念と所有者の明示方針を含める）。判定の途中で評価軸を変えてやり直さない。
  - 入力と応答の JSON は記録として残す。
  - 環境ごとの設定: Codex Cloud の sigil 環境では、許可ドメイン `api.typesafe.ai` と環境変数 `TYPESAFE_API_KEY` が設定済み（値は所有者が登録したもので、エージェントは値を読み出したり記録したりしない）。設定はタスク開始時点の環境の版で固定される。キーが無い環境で判定が必要になったら、その時点で所有者へ報告する。
  - 判定は typesafe-ai のみで行う。Gemini Decisions は判定には使わない（2026-11-16 所有者指示）。

## トークンの節約

- GitHub の Issue・PR・コメントの本文を会話や報告に再掲しない。報告は URL と要点だけ、短く。
- 通知（CI 完了、レビュー開始、ready 化など）への応答は、結論と人間の判断が要る点だけ。同じ内容や前回の報告を繰り返さない。
- 文章（報告・コメント・PR 本文・ADR）は端的に。前置き・繰り返し・言い換えを省き、結論と判断が要る点から書く。
- `@codex review` 等の依頼は、同じコメントが投稿済みでないか先に確かめ、重複投稿しない。
- 出力を絞る:
  - `gh api` は `--jq` で必要な項目だけ取る。
  - 長いログ・テスト出力はファイルに書き、末尾か失敗行だけ読む。
  - ファイルは grep で位置を絞り、行範囲を指定して必要な部分だけ読む。同じファイルを繰り返し全文読まない。
- 長いテスト・ビルドはバックグラウンドで実行し、結果をファイルに出す。待つ間に余計なポーリングや確認をしない。
- サブエージェントには範囲を絞った自己完結の指示を渡す:
  - 実務作業（実装・レビュー・改修・テスト・調査・PR 作成・ADR 起草など）はサブエージェントに任せ、メインセッションは調整役に徹する（依頼・結果確認・判断が要る点の報告のみ）。
  - モデルとエフォートは作業に応じて選ぶ。単純・機械的な作業は軽いモデルと低いエフォート、設計判断や競合を伴う実装・レビュー対応は強いモデルと高いエフォート。
  - サブエージェントの再利用は関係のある続きの作業だけ。レビュー・実装・改修などの依頼で前の作業と関連性がないときは、再利用せず新規のサブエージェント（新しいセッション／タスク）で作業させる。
  - 報告は結果・SHA・チェック結果・判断が要る点に絞らせる。
- 作業ツリーの未コミット変更への Stop hook 等の定型警告には、同じ説明を繰り返さず「進行中の作業」と一言で済ませてよい。原因が変わったときだけ説明する。
- この文書（AGENTS.md）自体も日々改善する。重複・冗長・不整合に気づいたエージェントは、規則の実質を変えない範囲で、統合・簡素化を Issue または PR で提案する。

## 利用制限を避ける運用

- 特定のエージェント・モデルへ作業を集中させない。担当の割り振りは利用枠の残りを見て決める。
- 実装担当の選択は、なるべく各系統（Claude／Codex／agy）へ均等になるようにする。枠の残りの都合で偏ったときは、次の割り振りで均す。
- 利用枠の残りの確認は、担当を決める直前に実測して行う。古い測定値では判断しない。
- 枠の残りが少ない系統には、重い作業（大きな差分のレビュー、全量テスト結果の読み取り等）を割り当てず、軽い作業に絞るか別系統へ回す。
- 枠を使い切ったら、同じ系統で粘らず別系統・別モデル群へ切り替えて続ける。
- リセット時刻が近い制限は、急がない作業を後ろへずらして待つ。制限中の系統へは送信しない。
- **Codex の例外（2026-11-19 所有者方針変更）**: Codex は週間枠の残りを理由に重い割り振りを控える運用をやめ、実装・レビューで通常どおり使う。枠が枯渇したときは、上の「枠を使い切ったら、同じ系統で粘らず別系統・別モデル群へ切り替えて続ける」に従う（利用枠のリセットの残数・使用日などの時点で変わる情報は、この規則の文書に書かない。確認は担当を決める直前の実測で行う）。

## 困ったとき

- 他のレーンのファイルを触る必要がある → 最小限の付随変更は理由を PR に書いて含めてよい（基本原則2）。それを超える変更は、その Issue にコメントして依頼する。
- コンフリクト → 先にマージされた側を優先し、後の側がリベースして解消する。
- CI が不安定 → 再実行は 1 回まで。再現するなら Issue を作る。
- 作業を引き継ぐ → ブランチを push し、ブランチ名を Issue に書く。
- 判断できない → 実装せず、まず「判断の手順」に従う。それでも決まらなければ、Issue または PR にコメントして人間に確認する。

## 文書の言語

- README・ADR・コメント・コミットメッセージは日本語で書く。
- GitHub へ投稿するコメント（Issue・PR のコメント、レビューへの返信）と会話での報告も日本語で書く。
- 日付・時刻（ADR の日付・承認日、Issue・PR の記録、報告・コメントの時刻）は日本時間（JST）で書く。UTC は JST に直して読む（例: UTC 15:53 は翌日 00:53 JST）。
