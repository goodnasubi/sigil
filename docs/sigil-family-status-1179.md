# Sigil 一族の棚卸し（#1179）の現状表

- **確認日**: 2026-12-16（UTC 02:40 ごろ。GitHub API で各リポジトリの実物を確認）
- **正本**: [#1179](https://github.com/goodnasubi/sigil/issues/1179) の本文と、2026-12-13 の[進捗コメント](https://github.com/goodnasubi/sigil/issues/1179#issuecomment-7664852643)
- **範囲**: 記録上「対応済み」の H1・H3・M1・M3・M4・L3 の裏取りと、残項目 H2・M2・L1・L2・M5 の現状。リポジトリの設定（説明文・topics・ライセンス）は変えていない。#1179 のクローズは所有者の判断。

## 結論

**残るのは H2・M2・L1・L2・M5 の 5 項目で、いずれも所有者の判断待ち。** H1・H3・M1・M3・M4・L3 は実物でも対応済み。ただし、記録と実物が食い違う点と、小さな取り残しが下の「記録との差」にある。

## 項目ごとの現状

| # | 記録（12-13） | 実物（12-16） | 判定 |
|---|---|---|---|
| H1 aegis-waf の CI 失敗 | 対応済み | Issue #11 はクローズ、PR #12 は 12-12 にマージ。`main` の直近の CI（`c76c24f`）は成功。オープンの Issue・PR なし | 対応済み |
| H2 ライセンス表記 | 所有者判断待ち | `sigil` 本体だけ `LICENSE`（MIT）。ほかの 31 件は `LICENSE` ファイル・API のライセンス・マニフェストの `license` 欄・README の記述のいずれもない（`sigil-karakuri-stage` の README の「ライセンス」は外部形式の取り込みの話で、自身のライセンスではない） | **残り（所有者判断）** |
| H3 CI なし 4 件 | agora-post・lantern-stream は追加済み。vigil-ops PR #14・anima-llm PR #19 は下書き | 4 件とも `ci.yml` があり、`main` の直近の CI は成功。vigil-ops PR #14 と anima-llm PR #19 はどちらも 12-13 にマージ済み | 対応済み（取り残しあり） |
| M1 CI の雛形 | kura-vault は PR #6 マージ済み。relay-mesh は `relay.yml` あり | kura-vault は `ci.yml` があり `main` の CI は成功。relay-mesh の `relay.yml` は `pull_request` だけで動き、`main` での実行は 0 件（PR では成功） | 対応済み（注記あり） |
| M2 説明文が空 | 方針待ちで未着手 | 空のまま: `sigil`・`sigil-agora-post`・`sigil-anima-llm`・`sigil-atelier-desk`・`sigil-lantern-stream` の 5 件 | **残り（所有者判断）** |
| M3 seer-preempt の README | 対応済み | PR #12 は 12-12 にマージ。README は 4,431 バイトに増え、状態・試験の実行方法・CLI の節がある | 対応済み（取り残しあり） |
| M4 README の段階と次の一歩 | mirror-pane・polis-os はマージ済み。kura-vault PR #10 は下書き | mirror-pane・polis-os の README に「現在の段階と次の一歩」節あり。kura-vault PR #10 は 12-13 にマージ済み。relay-mesh の README も更新済み | 対応済み |
| M5 `sigil` #659 の滞留 | 判断待ちで未着手 | オープンのまま、ラベル `lane:E`・`agent:muse`。12-12 の監査コメントでは、レート制限は済み（PR #667）、`/fault` と README の鍵の例の除去は未了（公開版が要る）、記録は一部。#1197 ほか 6 件から参照された | **残り（所有者判断）** |
| L1 topics なし | 方針待ちで未着手 | 32 件すべて topics が 0 個 | **残り（所有者判断）** |
| L2 説明文の言語の混在 | 方針待ちで未着手 | 説明文のある 27 件のうち英語 11 件・日本語 16 件（英語の 11 件は記録と同じ。日本語は新規 3 件の分だけ増えた） | **残り（所有者判断）** |
| L3 構成図 | PR #1175 で対応中 | PR #1175 は 12-12 にマージ済み | 対応済み |

## 記録との差

1. **リポジトリ数**: 記録は 29 件。今は 32 件で、`sigil-karakuri-stage`・`sigil-sumitsubo-line`・`sigil-kugutsu-puppet` の 3 件が増えた（[ロードマップ](roadmap/index.html)も 32 件）。3 件ともライセンス表記と topics がなく、H2・L1 の対象に入る。
2. **下書きとされた PR はマージ済み**: vigil-ops PR #14、anima-llm PR #19、kura-vault PR #10、`sigil` PR #1175。
3. **anima-llm Issue #18 がオープンのまま**: 題名は「CI を追加する（sigil #1179 H3）」。PR #19 のマージで中身は済んでいるが、Issue は閉じていない。
4. **seer-preempt の `scripts/check.sh` の見出しが古い**: 冒頭のコメントが「段 1・段 2 の検査スクリプト」「段 1・段 2 の試験（coretest.sigil・isolationtest.sigil）」のまま。M3 は README だけが対象だったので、M3 の未了ではない。
5. **`main` で CI が動かないリポジトリ**: relay-mesh（`relay.yml`）と新規の sumitsubo-line（`gate.yml`）は `pull_request` だけで動くため、`main` に入った後の状態は CI で見えない。
6. **CI がないリポジトリ**: mirror-pane と polis-os は workflow がない。どちらもルートが README だけの計画段階なので、棚卸し時点の判断（現状は妥当）と変わらない。
7. **M5 は「11-22 以降更新なし」ではない**: 12-12 に監査コメントが付き、ほかの Issue から参照されている。扱いの判断が要る点は変わらない。

## リポジトリ別の実物（2026-12-16）

`CI` は既定ブランチ（`main`）での直近の完了実行。ライセンスは 31 件ともなし（`sigil` だけ MIT）。topics は 32 件とも 0 個。

| リポジトリ | 説明文 | workflow | `main` の直近の CI | README（バイト） | オープンの Issue |
|---|---|---|---|---|---|
| `sigil` | 空 | ci・fuzz・main-ci-alert・postgres | 成功（`fa5ac1f`、12-16） | 17,740 | #659・#1177・#1179・#1180・#1181 |
| `sigix` | 英 | ci | 成功（12-06） | 16,504 | なし |
| `sigil-aegis-waf` | 英 | ci | 成功（12-12） | 7,915 | なし |
| `sigil-agora-post` | 空 | ci | 成功（12-12） | 36,997 | なし |
| `sigil-anima-llm` | 空 | ci | 成功（12-13） | 8,896 | #18 |
| `sigil-argus-observe` | 英 | ci | 成功（11-27） | 11,429 | なし |
| `sigil-atelier-desk` | 空 | ci | 成功（12-14） | 31,275 | なし |
| `sigil-atlas-dns` | 英 | ci | 成功（12-01） | 16,016 | なし |
| `sigil-beacon-intel` | 日 | ci | 成功（12-05） | 9,137 | なし |
| `sigil-container` | 日 | ci | 成功（11-21） | 14,612 | なし |
| `sigil-db` | 日 | ci | 成功（11-21） | 6,041 | なし |
| `sigil-forge-attest` | 日 | ci | 成功（12-03） | 18,568 | なし |
| `sigil-git` | 日 | ci | 成功（11-21） | 18,904 | なし |
| `sigil-herald-queue` | 英 | ci | 成功（11-27） | 10,824 | なし |
| `sigil-hourglass-time` | 日 | ci | 成功（12-02） | 13,914 | なし |
| `sigil-karakuri-stage`（新規） | 日 | bundle-attest・gate | 成功（Bundle attest、12-15） | 9,594 | なし |
| `sigil-kugutsu-puppet`（新規） | 日 | ci | 成功（12-13） | 6,018 | #5・#9 |
| `sigil-kura-vault` | 日 | ci | 成功（12-15） | 49,075 | なし |
| `sigil-lantern-stream` | 空 | ci | 成功（12-12） | 18,151 | なし |
| `sigil-mirror-pane` | 日 | なし | なし | 1,803 | なし |
| `sigil-orchestra` | 英 | ci | 成功（11-30） | 12,297 | なし |
| `sigil-os` | 日 | ci | 成功（11-29） | 2,068 | なし |
| `sigil-polis-os` | 日 | なし | なし | 2,085 | なし |
| `sigil-raven-mail` | 英 | ci | 成功（11-29） | 11,897 | なし |
| `sigil-relay-mesh` | 日 | relay（PR のみ） | `main` での実行なし | 5,345 | なし |
| `sigil-rune-auth` | 英 | ci | 成功（11-24） | 15,996 | なし |
| `sigil-seer-preempt` | 日 | ci | 成功（12-12） | 4,431 | なし |
| `sigil-shield-tls` | 英 | ci | 成功（12-06） | 10,831 | なし |
| `sigil-stash-kv` | 英 | ci | 成功（11-23） | 9,693 | なし |
| `sigil-sumitsubo-line`（新規） | 日 | gate（PR のみ） | `main` での実行なし | 38,837 | なし |
| `sigil-summon-functions` | 英 | ci | 成功（11-29） | 6,887 | なし |
| `sigil-vigil-ops` | 日 | ci | 成功（12-13） | 13,607 | なし |

オープンの PR は 32 件とも 0 件（確認時点）。

## 確認していないこと

- README の内容の正しさ（手順の実行、リンク切れ）。サイズと見出しだけを見た。
- 各 CI が検査している範囲の中身。workflow の有無と直近の実行結果だけを見た。
- `sigil` 本体の `main` で確認時点に実行中だった CI（`9825d65`）の結果。
