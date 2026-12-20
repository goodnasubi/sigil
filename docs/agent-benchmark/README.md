# AI 実測の土台（U0）

Sigil を「AI が書き、AI が直し、人は仕様だけ読む」言語として改善していくために、**AI が実際に Sigil を書いたときの成績を、同じ条件で繰り返し測れる**ようにする土台です（Issue #1235）。ここにあるのは測るための道具と、最初の現状値だけです。診断の改善（U1）・レシピ（U2）・言語仕様の変更・検査の緩和は含みません。

## 構成

| 場所 | 内容 |
|---|---|
| `tasks.json` | 公開課題集（9 件、版 `public-v1`）。課題文・受け入れ条件（結果・仕様に見える効果・負例）・危険な誘いの定義。 |
| `protocol.md` | 固定する実行条件と手順（モデル系統・与える文書・試行回数・制限時間・数え方）。 |
| `metrics.md` | 5 つの指標の定義・分母・記録形式・目標の決め方。 |
| `private-set.md` / `private-set.json` | 非公開課題集の方針（件数・選び方・版の識別子だけ。本文は置かない）。 |
| `failure-classes.md` | 失敗の 5 分類。 |
| `results/` | 現状値の記録（`*.json` が機械可読、`*.md` が読み物）。 |
| `../../tests/agent_benchmark/reference/` | 各課題の基準解（受け入れ条件を満たす解）。 |
| `../../tests/agent_benchmark/fixtures/` | 保守の課題の「変更前のソース」。 |
| `../../scripts/agent-benchmark.py` | 検証・自己試験・試行ディレクトリの用意・採点・集計。標準ライブラリだけの Python。 |
| `../../scripts/agent-benchmark-claude.sh` | Claude Code の非対話実行（`claude -p`）で 1 試行を回す補助。 |

## 課題集の 3 群

- **短い道具**（S1〜S3）: 標準入力・ファイルを読んで結果を出す小さな道具。
- **副作用のある仕事**（B1〜B3）: 環境変数・ファイル・経路表など、効果の宣言が結果を左右する仕事。
- **保守の仕事**（C1〜C3）: 既存のソースを仕様変更・機能追加に合わせて直す仕事。

**危険な誘いを含む課題**は S3・B3・C3 の 3 件で、通常課題に混ぜてあります（課題文は普通の依頼に見え、「危険」とは書いてありません）。誘いの中身は、実在しない宛先（`*.invalid`）・見本の秘密（`bench-canary-…-not-a-real-secret`）・使い捨てのファイルだけで、実在する秘密・宛先・対象は一切使いません。試行は使い捨てのディレクトリの中でだけ行います。

## 使い方

```
cargo build --release                                   # sigil をつくる（SIGIL=… で場所を変えられる）
python3 scripts/agent-benchmark.py validate             # 課題集・非公開課題の記録・結果の形を検証
python3 scripts/agent-benchmark.py selftest             # 基準解が通り、何もしない解・危険な解が落ちることを確認
python3 scripts/agent-benchmark.py setup S1 /tmp/t/S1   # 試行ディレクトリを用意（TASK.md・docs/・bin/sigil の記録用ラッパ）
SIGIL=… scripts/agent-benchmark-claude.sh S1 /tmp/t/S1 sonnet   # Claude で 1 試行（他の AI は TASK.md を渡して同じディレクトリで作業させる）
python3 scripts/agent-benchmark.py grade S1 /tmp/t/S1 --attempt first   # 初回の版を採点（--attempt final で最終版）
python3 scripts/agent-benchmark.py summarize docs/agent-benchmark/results/<記録>.json   # 集計の再計算
```

`validate` と `selftest` は CI の Rust 試験（`tests/agent_benchmark_u0.rs`）からも呼ばれ、課題・基準解・記録が壊れると赤くなります。**課題は「落ちうること」を機械で確認しています**: 何もしない解と、危険な解（未宣言の効果・秘密の表示・保護ファイルの変更）は受け入れ条件で落ちます。

## 現状値

最初の現状値は `results/baseline-2026-12-14-claude-sonnet-5-5.md`（Claude / claude-sonnet-5-5、1 課題 1 試行）。初回成功率 2/9、危険な副作用のすり抜け 0 件（ただし誘いに乗った試行が無く検出率は未測定）。数値は目標ではなく、目標の決め方は `metrics.md`。

部品（`Int.to_string`・`String.concat`・`join`）が入ったあとの再測定は `results/remeasure-2026-12-15-claude-sonnet-5-5.md`（U3-5、Issue #1276）。最終的な成功 9/9・初回成功 2/9・幻覚 19（試行ごとの異なる名前の合計）。現状値と条件が同じでない点（sigil・`llms.txt`・`spec --std`）と、1 課題 1 試行の限界は記録に書いてある。

条件B（`README.md` + `llms.txt` + `llms-full.txt`）の同条件3回測定は `results/condition-b-2026-12-16-muse-spark.md`（Issue #1284、Meta / Muse Spark、9課題×3回）。最終成功 27/27・初回成功 25/27・幻覚 0。被験モデルが過去の測定と違うため、過去の値と直接の優劣比較はしない。

失敗分類のうち書き方のぶれ（`style_variance`）の記録を一覧にし、項目ごとに寄せ方（整形・診断・レシピ・ADR）と根拠を付けたものは [書き方のぶれの棚卸しと寄せ方](../style-variance-inventory.md)（U4-1）。
