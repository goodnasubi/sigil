# DTO 安定性の照合記録（H4 開始条件 3）

- 対象: [ADR 0085](decisions/0085-p2-5-ide-alignment.md) 決定 3 の開始条件 3「DTO が安定」
- 関連: Issue #1003（レーンE）
- 記録日: 2026-12-10
- **結論: 条件 3 は一部のみ成立。司令塔 DTO の「連続 2 段」は未成立。条件 3 全体としても未成立。**

この文書は事実の記録であり、条件の成立を宣言しません。H4 の開始は、4 条件の成立と所有者の明示承認の両方が要ります（ADR 0085 決定 3）。

## 1. 条件の文言（Issue #1003 より）

- spec-diff・check-result の DTO が、工房段 (i)〜(iii-b) を通じて無変更であること。再現手順を記録する。
- 工房 DTO が、(ii) の後 (iii) まで無変更であること。
- 司令塔 DTO は (iii-b) で新設されたため、「連続 2 段」の実績がまだ無い。**未成立と正直に書く**。次の段で破壊的変更なく維持されたときに成立する。

## 2. 根拠と実測

- 出典: Issue #1003 のコメント https://github.com/goodnasubi/sigil/issues/1003#issuecomment-7569740650 に貼られた、sigil-atelier-desk の git log 実測。
- 測定対象: sigil-atelier-desk HEAD `92e35e6`（工房段 (iii-b) の PR #14 マージ `d80bf2d` を含む）。
- 本記録の作成者（Claude Code, クラウド）は Atelier リポジトリを読んでいない。下表の値は上記コメントの転記であり、本体側での再実測ではない。再実測は 3 節の手順で誰でも行える。

| DTO（Atelier のファイル） | 段 | 実測した履歴（`git log --oneline -- <path>`） | 判定 |
| --- | --- | --- | --- |
| spec-diff（`src/spec-diff.mjs`） | 段 2 で導入 | `9db52ea`（段 2 導入）のみ | 導入以降、無変更 |
| check-result（`src/check-result.mjs`） | 段 3 で導入 | `85303cf`（段 3 導入）のみ | 導入以降、無変更 |
| 工房 DTO（`src/workshop-specs.mjs`） | (ii) で導入 | `f0b20f2`（(ii) 導入）、`3abab3b`（「Skip invalid saved workshop specs in listing」: 不正な保存仕様を一覧から飛ばす。既存の欄の形は変えない） | (iii) で非破壊の変更が 1 件。形の変更ではない |
| 司令塔 DTO（`src/coordinator.mjs`） | (iii-b) で新設 | `e9224ca`（(iii-b) 導入）、`830900c`（PR #14 レビュー P1 修正 6 件） | **導入の段のみ。連続 2 段なし** |
| 司令塔 DTO（`src/guardrail.mjs`） | (iii-b) で新設 | 同上（`e9224ca`、`830900c`） | **同上** |
| 司令塔 DTO（`src/archive.mjs`） | (iii-b) で新設 | `e9224ca` のみ | **同上** |

注意:
- 「無変更」は、そのファイルを触るコミットが導入コミット以外に無いという意味。ファイル単位の履歴であり、DTO の形そのものを型比較した結果ではない。
- `3abab3b` を「非破壊」とした判断は、コミット題名と上記コメントの説明に基づく。差分そのものは本体側で読んでいない。
- `830900c` は (iii-b) の PR 内のレビュー修正で、段をまたぐ変更ではない。

## 3. 再現手順

```sh
git clone https://github.com/goodnasubi/sigil-atelier-desk.git
cd sigil-atelier-desk
git checkout 92e35e6
git log --oneline -- src/spec-diff.mjs
git log --oneline -- src/check-result.mjs
git log --oneline -- src/workshop-specs.mjs
git log --oneline -- src/coordinator.mjs src/guardrail.mjs src/archive.mjs
```

期待される結果は 2 節の表の「実測した履歴」。HEAD が進んだ後は、`92e35e6..HEAD` の範囲で `git log --oneline 92e35e6..HEAD -- <path>` を使うと、本記録以降の変更だけが見える。

## 4. 成立の見込み

| 項目 | 状態 | 成立の条件 |
| --- | --- | --- |
| spec-diff・check-result が (i)〜(iii-b) で無変更 | 成立（上記実測のとおり） | — |
| 工房 DTO が (ii) の後 (iii) まで無変更 | 成立（形の変更なし。非破壊の変更が 1 件） | — |
| 司令塔 DTO の連続 2 段 | **未成立** | (iii-b) の次の段で、coordinator・guardrail・archive の DTO が破壊的変更なく維持されること。そのとき `git log --oneline 92e35e6..<次の段のHEAD> -- src/coordinator.mjs src/guardrail.mjs src/archive.mjs` の各コミットが非破壊と確認できれば、本記録を更新して成立とする |

「次の段」が何かは Atelier 側の段計画によるため、本記録では決めない（新しい仕様判断は含めない）。

## 5. この記録がしていないこと

- 条件 3 の成立宣言。
- 設計書と実装の突き合わせ（ADR 0087 の「写しの方針」と同じく未実施）。
- DTO の形そのものの型比較。履歴上の変更有無のみ。
