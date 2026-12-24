# main の CI の失敗に気づく経路（Issue #1033）

## 現状（2026-12-10 時点の実測）

| 層 | 実行する場面 | 内容 | 所要 |
|---|---|---|---|
| `gate`（ci.yml） | Pull Request | 信頼基盤の差分・fmt・clippy・速いテスト（`.config/nextest.toml` の `profile.gate`） | 約 5 分（20 分で打ち切り） |
| `test`（ci.yml） | マージキュー・main への push | 全量の nextest・ネイティブ突き合わせ件数・Docker 互換性 | **約 1.5 時間**（例: main の run 48494930974 は 08:08〜09:34） |
| `container`・`browser`・`ide-container`・`postgres` | Pull Request と main | 個別の確認 | 各 5〜10 分程度 |

Pull Request では全量 `test` が skipped になる。全量が赤くなるのは、マージ後の main の CI でだけで、そこを誰かが見に行かない限り通知されない。2026-12-08 ごろの回帰は、約 2 日間気づかれなかった（Issue #1029、PR #1030）。

## 比較した案

| 案 | 内容 | 採否 | 理由 |
|---|---|---|---|
| (a) main の失敗の通知 | main の CI が失敗したら Issue を作る（復旧したら閉じる）。定期の見直しつき | **採用** | PR の実行時間を増やさず、気づけない期間を「全量の所要＋数分」に縮められる。Issue は担当決めの流れ（見張り）に乗る。取りこぼしは定期の見直しで拾う |
| (b) `gate` の対象を広げる | `profile.gate` に試験を足す | 不採用（継続は別判断） | `gate` はネイティブの実行ファイルを作らない軽い試験に限る方針（nextest.toml の線引き）。今回の 5 件はどれも全量側の試験で、広げると PR が重くなる。回帰の検出は全量が担い、(a) で気づく時間を縮めるのが釣り合う |
| (c) PR でも全量を回す | `test` を PR でも実行 | 不採用 | 全量が約 1.5 時間かかり、PR ごと・push ごとに 1.5 時間待つのは実務に合わない（マージキューが同じ全量を実行する設計 Issue #562 に反する） |

(a) は PR の CI を変えない（追加するワークフローは `pull_request` で動かない）ので、PR の CI の実行時間は増えない（0 分）。

## 実装

- `scripts/main-ci-alert.sh`: 対象の run（既定は main の最新の完了済みの push の run）の結論を見て、
  - `failure`・`timed_out`: 開いている `ci:main-red` の Issue が無ければ作り、あれば未記録の run だけコメントを足す。
  - `success`: 開いている Issue があれば、復旧のコメントを足して閉じる。ただし run のコミットが、Issue に記録されたすべての失敗のコミットと同じか先（compare API で ahead / identical）でなければ閉じない。古いコミットの success run の再実行で、現在の障害を閉じないため。記録が無いときも閉じない。
  - `cancelled` など: 何もしない。
  - Issue の「失敗したジョブ」は `failure`・`timed_out` のジョブ名。run が失敗でも、ジョブが `cancelled`（ランナー未割当で打ち切られた等）だけのときは「キャンセルされたジョブ」に名前を載せ、ジョブの注釈（check-runs annotations）に `The job was not acquired by Runner` とあれば、インフラ要因（コードやテストの失敗ではない）と明記する。注釈の文字列そのものは Issue に書かない（Issue #1375）。
  - `--dry-run` は書き込まず、することを表示する。Issue には run の ID・URL・SHA・失敗したジョブ名だけを書く（コミットメッセージや作者名は書かない）。
- `.github/workflows/main-ci-alert.yml`: `workflow_run`（CI が main で完了）・`schedule`（6 時間ごとの取りこぼしの見直し）・`workflow_dispatch`（`run_id`・`dry_run` を指定できる）。権限は `contents: read`・`actions: read`・`issues: write` だけで、Pull Request のコードは取り出さない。

## 動作の確認

マージ前（この PR で実施）: 過去の失敗 run に対する `--dry-run`。

```
$ scripts/main-ci-alert.sh --run 48494930974 --dry-run
run 48494930974: 結論 failure（aabf5727e90f88890a2558f98db11fd6e9664b0f）
開いている ci:main-red の Issue が無い: 作る
[dry-run] ラベル ci:main-red を用意し、Issue「main の CI が失敗している」を作る
…（失敗したジョブ: test）
```

`gh` を差し替えた試験で、「開いている Issue に未記録の失敗 run を追記する」「記録済みなら何もしない」「success で開いている Issue を閉じる」「success でもコミットが失敗より古い（behind）、または失敗のコミットの記録が無いなら閉じない」「cancelled は何もしない」も確認した。

Issue #1375 の修正の確認: 同じ形の run（portability (macos-latest) だけが `cancelled`、注釈が「ランナー未割当」）に対し、`gh` を差し替えて「開いている Issue が無い」状態にした `--dry-run` で、本文が次の行になることを確かめた（修正前は「失敗したジョブ: （ジョブの結論を取得できなかった）」）。

```
- 失敗したジョブ: （なし）
- キャンセルされたジョブ: portability (macos-latest)（ランナー未割当: GitHub のランナーが確保できなかったインフラ要因で、コードやテストの失敗ではない）
```

マージ後（ワークフローは既定ブランチに載ってから動く）: Actions の「main CI alert」を `workflow_dispatch` で `run_id=48494930974`・`dry_run=true` として実行すると、ログに同じ出力が出る（書き込みなし）。`dry_run=false` にすると実際に Issue が作られるので、確認後は閉じる。以後は main の CI が失敗するたび（または 6 時間以内）に Issue が立つ。

## 限界

- 全量が終わるまで（約 1.5 時間）は通知されない。早く知りたい場合は (b) の見直し（別判断）。
- 通知の先は Issue（リポジトリを見ている人・見張りのポーリング）。メール・チャットへの転送は含めない（外部の秘密が要るため）。
- `Fuzz`・`PostgreSQL` の各ワークフローは対象外（本件は CI の全量 `test`）。
