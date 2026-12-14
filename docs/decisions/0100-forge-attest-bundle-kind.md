# 0100: 連携束（`karakuri-bundle`）の `artifact_kind`（ADR 0076 補足）

- **状態**: 提案（[Issue #1240](https://github.com/goodnasubi/sigil/issues/1240)。ADR 0076 は署名・検証の信頼基盤（[ADR 0020](0020-p1-security-addendum.md)）に属するため**要承認**。所有者の承認があるまでマージしない。typesafe-ai 正式判定は 2026-12-15 に実施済み。末尾に記録）
- **日付**: 2026-12-15（JST）
- **対象**: [Issue #1240](https://github.com/goodnasubi/sigil/issues/1240)、レーン E
- **置き換え・補足の対象**: [ADR 0076](0076-forge-attest.md)（署名・検証部品。決定 2.1 の `artifact_kind` と初版の署名対象種別を補足する。本文は直さない）
- **関連**: Karakuri の ADR 0004（sigil-karakuri-stage リポジトリ `docs/decisions/0004-karakuri-stage4-atelier-forge-attest.md`、決定 4。ペイロード対応の正本）

## 背景

Karakuri 段 4 は、仕様・検査結果・マニフェストの 3 ファイルから成る連携束（`karakuri-bundle` v1）を作り、マニフェスト `bundle.json` に 1 つの forge-attest 証明（`bundle.json.attest.json`）を付ける（Karakuri ADR 0004 決定 4）。ADR 0076 は初版の署名対象種別を「ネイティブ実行バイナリ」「コンテナイメージ・配布アーカイブ」「ソース・マニフェスト・依存ロック表」の 3 つとしており、連携束をどの `artifact_kind` で署名するかが未決だった。Karakuri ADR 0004 は要求だけを置き、決定は ADR 0076 側に委ねている。

確認した現状（ADR 0076 本文と Issue #1240 の記録による。sigil-forge-attest リポジトリは本セッションから読めないため、実装側は Issue の記録に依る）:

- 証明エンベロープ v1 の `artifact_kind` は識別子文字列（64 文字以内）で、閉じた列挙ではない。
- メトリクスのラベル `norm_kind` は固定 7 値（`native-binary`・`container-image`・`archive`・`source-bundle`・`manifest`・`dep-lock`・`release-bundle`）で、これ以外は `other` に集約される。
- ペイロードの `source_commit` は hex 40 文字の必須項目で、`dependencies` は「依存名・出所・SHA-256」の一覧である。

## 決定 1　`artifact_kind` は新しい識別子 `karakuri-bundle` を足す

連携束の証明は `artifact_kind` = `karakuri-bundle` とする。

- 既存の `manifest`（ソース・マニフェスト・依存ロック表）や `release-bundle` として扱わない。連携束のマニフェストは、同じ束の 2 ファイル（`spec.json`・`check-result.json`）のダイジェストを束ねる別の性質のもので、依存ロック表やリリース束とは検証の前提が違う（束の結び付けの確認が先に要る）。同じ種別名にすると、種別名だけで検証の前提を読み取れなくなる。
- エンベロープ v1 の形・項目・上限は変えない。`artifact_kind` は閉じた列挙でないため、識別子を 1 つ足すだけで済む。ADR 0076 の既存決定（署名方式・鍵保管・結果 7 分類・失敗時の扱い・CI 3 段階）は変えない。
- 識別子は小文字英数字とハイフンだけで、64 文字以内の固定文字列とする（現行の 15 文字）。

## 決定 2　ペイロード対応は Karakuri ADR 0004 決定 4 を正とし、束との一致は消費側が確かめる

対応の項目は次のとおり固定する（Karakuri ADR 0004 決定 4 の表現を、検証が必要とする形へ具体化したもの）。

| ペイロードの項目 | 連携束での値 |
|---|---|
| `artifact_kind` | `karakuri-bundle` |
| `artifact_sha256` | `bundle.json` の SHA-256 |
| `artifact_name` | 仕様名（`bundle.json` の `spec_name`） |
| `artifact_version` | 仕様のダイジェスト（`spec_digest`） |
| `source_repo`・`source_commit` | `bundle.json` の `source.repo`・`source.commit`（`source` が空の束は署名しない。決定 3） |
| `built_at` | **署名ジョブが署名した時刻**（UTC RFC 3339）。決定 2.1 のとおり。束の作成時刻ではない |
| `dependencies` | 決定 4 のとおり |

**`built_at` の意味**: `bundle.json` v1 に作成時刻の欄は無く（Karakuri `docs/spec-format.md` §6.2。形式は変えない）、署名ジョブは束を作るジョブと分離している。署名側は束だけから作成時刻を導けないため、`built_at` は forge-attest の CI 雛形と同じく署名時に付ける時刻とし、意味は「作成」ではなく「署名」とする。束の作成時刻を証明が保証することはない。

**束との一致の確認（消費側の義務）**: 証明が `bundle.json` の SHA-256 に合っていても、別の束・別の種別の正規の証明を添えただけの束は forge-attest の検証を通り得る（現行の `verify --kind` は観測・メトリクス用の任意引数で、ペイロードの `artifact_kind` との照合には使われない）。したがって、連携束の証明を使う側（Karakuri の CI の検証ゲート、Atelier）は、forge-attest の検証が `Verified` を返したあとに、次の一致を確かめる。

1. ペイロードの `artifact_kind` が `karakuri-bundle` である。
2. `artifact_name` が `spec_name`、`artifact_version` が `spec_digest`、`source_repo`・`source_commit` が `source.repo`・`source.commit` と一致する（いずれも `bundle.json` の値）。
3. `dependencies` が決定 4 の一覧と一致する。

1 つでも合わなければ、結果は `PolicyError` と同じ扱い（`warn` でも遮断）とする。この確認は Karakuri 側の仕様の補足（Karakuri ADR 0004 決定 5 への追記、sigil-karakuri-stage 側の別 Issue）で規範として足す必要がある。forge-attest 側で `verify` が種別を照合するようになった場合は、その照合に置き換えてよい（決定 5）。

証明の対象は `bundle.json` のバイト列だけである。`spec.json`・`check-result.json` は、マニフェストが列挙する SHA-256 を通して間接的に結ばれる。この結び付けは Karakuri 側の束の検証が確かめ、forge-attest は確かめない。

## 決定 3　`source` が空の束は署名しない

`source`（リポジトリ・コミット）が空の束には、署名側が署名を拒否する。結果として検証側では `Unsigned` になり、ADR 0076 決定 3 の扱い（`enforce` では遮断、`warn` では期限付きで警告のみ）に従う。次はしない。

- 全て 0 などの代用コミットを入れて署名を許すこと（出所を偽る）。
- `source_commit` を任意項目に緩めること（エンベロープ v1 の変更になる。本追補の範囲外）。

## 決定 4　`dependencies` の写し方: 固定名の 3 件だけを載せ、SHA-256 を持たない依存は載せない

現行の forge-attest の依存は `name`・`source`・`pin`・`sha256` の 4 欄で、検証は各依存について許可表（`source_prefix` と `pins`）・ロック表・実測ハッシュの 3 点を照合し、1 つでも欠ければ `UnverifiedDependency` になる（レビューでの静的確認による。forge-attest の実装は本セッションから読めていない）。値を署名側が発明しないよう、次のとおり固定する。識別子の文字集合（英数字と `. _ / @ + : -`）に収まらない日本語・空白を含む値（仕様名など）は依存の欄に使わない。

| 依存 | `name` | `source` | `pin` | `sha256` |
|---|---|---|---|---|
| 書き出し器 | `karakuri-exporter` | `bundle.json` の `source.repo` | `source.commit`（hex 40 文字） | `generator.exporter.sha256` |
| チェッカ | `karakuri-checker` | 同上 | 同上 | `generator.checker.sha256` |
| 仕様 | `karakuri-spec` | `karakuri-bundle/spec.json`（固定の識別子） | `spec-v` + `generator.spec_version`（現行 `spec-v3`） | `spec_digest` |

- 書き出し器・チェッカの `source`・`pin` は、束を作った Karakuri のソース（`source`）であり、Sigil 処理系ではない（バイナリは Karakuri のソースを Sigil 処理系でビルドしたもの。SHA-256 が成果物を固定し、`source`・`pin` は Karakuri 側の出所を申告する）。許可表には `karakuri-exporter`・`karakuri-checker` の取得元の接頭辞とピンを登録する（運用側の作業。所有者または forge-attest 側）。
- 仕様の `sha256` に入れる `spec_digest` は、`digest` 欄を除いた正規 JSON のハッシュで、`spec.json` ファイル自体の SHA-256 とは別物である。実測値（`--measured`）は、ファイルのハッシュではなく、`spec.json` から `spec_digest` を再計算した値を渡す（再計算の定義は Karakuri の `docs/spec-format.md`）。ロック表の行と実測値は束ごとに同じ `spec.json` から作るため、この照合が確かめるのは束の内部の整合であり、仕様の独立した出所ではない。
- 載せない: ビルド成果物の SHA-256 を持たない依存（参照実装、Sigil 処理系の固定コミット）。代用の 0 値も、新しいダイジェストの定義も置かない。参照実装の識別子はマニフェストの `generator.reference_impl` に入っており、マニフェストの SHA-256 を通して証明に含まれる。Sigil 処理系の固定コミットは束に入っておらず、証明に含まれない。

載せない範囲は ADR 0076 の依存チェック（決定 4）の対象外であり、証明が保証しないこととして限界に明記する。将来、これらの依存がビルド成果物の SHA-256 を持つようになった時点で、別 ADR で足す。

## 決定 5　forge-attest 側の実装追随は必須としない

- 検証器は `artifact_kind` を識別子として扱うため、新しい識別子の追加に検証器の変更は要らない見込みである（静的確認のみ、実行時は**未確認**）。
- `verify` がペイロードの `artifact_kind` を `--kind` と照合するかどうかは forge-attest 側の実装次第である。照合する変更は必須としないが、入れるなら決定 2 の消費側の確認の 1 を置き換えられる。
- メトリクスの `norm_kind` は `other` への集約のままとする。連携束の検証件数は `other` に混ざり、連携束だけの件数は取れない。typesafe-ai 判定は `other` 集約を採った（確率 0.80、confidence 0.60 と低め）ので、連携束の運用量が増え、`other` では不足と分かった時点で、forge-attest 側が `norm_kind` に 1 値を足す（固定・有界のまま 8 値）別 PR を起こす。その場合の追随内容は本 ADR が置いた識別子 `karakuri-bundle` をそのまま使うことである。
- したがって、本 ADR の時点では forge-attest 側に起票は要らない。別系統レビューは現行コードの静的確認で「エンベロープの読み取りは識別子の形と 64 文字上限だけを見る」ことを確かめた（実行時の確認は未実施）。実署名の前に、この確認結果と実行時の確認を **Karakuri Issue #37 に記録する**（記録先をここで固定する）。

## 限界（保証しないこと・未検証の範囲）

- 証明は `bundle.json` の完全性と、信頼束に登録され有効期間内で未失効の鍵による署名であることだけを保証する。仕様が正しいこと・検査が十分なこと・署名鍵を持つ CI 基盤の非侵害は保証しない（ADR 0076 決定 6.1）。検査結果の 3 値（`verified`／`counterexample`／`unverified`）と証明は独立である。
- 参照実装・Sigil 処理系の固定コミットは、証明のペイロードの `dependencies` に含まれない（決定 4）。
- sigil-forge-attest の実装は本セッションから読めていない。決定 5 の見込みと決定 4 の 4 欄・3 点照合の記述は、別系統レビューの静的確認（動的検証なし）に依る。
- `built_at` は署名時刻であり、束の作成時刻ではない（決定 2）。
- 決定 2 の「束との一致の確認」は、Karakuri 側の仕様に規範として足すまで、実装・試験が存在しない。
- 本 ADR は種別と対応の決定だけで、実装・署名・鍵の作成や配置・信頼束の変更はしない。

## 影響

- Karakuri 段 4-3（sigil-karakuri-stage Issue #37）は、実署名の手順で `artifact_kind` = `karakuri-bundle` と決定 2・4 のペイロードを使える。実署名には、鍵・保護された環境・信頼束（所有者の承認）と、forge-attest 側の確認（決定 5）が引き続き要る。
- ADR 0076 の本文は直さない。ヘッダーに補足の記録を足し、下の一覧に本 ADR を載せる。

## 判断の記録（理念 → typesafe-ai 正式判定）

評価軸は ADR 0001・0005・0027（明示的な契約・fail-closed・最小の信頼基盤・過大な保証をしない）と、所有者方針（ADR 0076 の既存決定は変えない。追補は最小の追加）に固定した。1 回だけ実施し、軸を変えての再実施はしていない。Gemini Decisions は使っていない。

- **判定日時**: 2026-12-15（JST）
- **モデル**: `jev-1.13.0`
- **入力**: [typesafe-forge-attest-bundle-kind-20261215-input.json](records/typesafe-forge-attest-bundle-kind-20261215-input.json)
- **出力**: [typesafe-forge-attest-bundle-kind-20261215-output.json](records/typesafe-forge-attest-bundle-kind-20261215-output.json)
- **結論**: 4 問すべて、決定 1・3・4 は起草者の採用案と一致した。決定 5 の `norm_kind` は起草時の想定（`add_norm_kind`）と異なり `other_bucket` が選ばれたため、判定に従って決定 5 を「追随は必須としない」にした。

| 問い | 選択 | 確率 | confidence |
|---|---|---|---|
| `kind` | `new_kind_karakuri_bundle` | 0.91（`reuse_manifest` 0.08 / `reuse_release_bundle` 0.01） | 0.86 |
| `empty_source` | `refuse_signing_unsigned` | 0.99（`relax_source_commit` 0.01 / `allow_zero_commit` 0.00） | 0.98 |
| `dependencies_without_hash` | `list_hashed_only` | 0.97（`source_tree_digest` 0.03 / `placeholder_hash` 0.00） | 0.96 |
| `metrics_follow_up` | `other_bucket` | 0.80（`add_norm_kind` 0.20） | 0.60 |

判定の対象外: 決定 2 の `built_at`・消費側の一致確認、決定 4 の 4 欄の写し方（`name`・`source`・`pin`・`sha256` の固定値）は、別系統レビュー（PR #1241）の指摘で足した細目であり、typesafe-ai の判定にかけていない。判定は再実施しない（軸を変えての再実施をしない方針）。種別・空 `source`・SHA-256 を持たない依存の扱い・追随の要否の 4 問の結論は変わらない。

覆す条件: 連携束を `manifest` と同じ検証の流れで扱う運用が必要になったとき（決定 1）。`other` では連携束の観測が足りなくなったとき（決定 5）。
