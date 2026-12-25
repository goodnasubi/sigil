# 0108: while ループの break / continue 文（Kagami 段 0e）

- **状態**: 提案（[Issue #1396](https://github.com/goodnasubi/sigil/issues/1396)。レビューは Codex Cloud。本 ADR は実装 PR に先立って、決めた仕様を記録する。AGENTS.md の「ADR の PR は ADR だけにする」に従い実装とは別の PR にする）
- **日付**: 2026-12-25（JST）
- **対象**: [Issue #1396](https://github.com/goodnasubi/sigil/issues/1396)、レーン A1 主担当（実装）・レーン E（本 ADR）
- **置き換え・補足の対象**: [ADR 0009](0009-lexical-and-grammar.md) 決定 4（将来予約語）・決定 7（文の種類）を補足する。元 ADR の本文は直さない。
- **関連**: [Issue #1396](https://github.com/goodnasubi/sigil/issues/1396)、[ADR 0104](0104-p7-kagami.md)

## 背景

Kagami（`sigil-mirror-pane`）の Sigil 化の段 0（不足部品の追加）の最後の小片 0e。HTML/CSS の字句解析・構文解析・レイアウト探索では、`while` ループの早期脱出と次反復へのスキップが頻出するが、Sigil では `break`・`continue` が ADR 0009 決定 4 で将来予約語（使えば字句エラー）のままになっており、フラグ変数と深い `if` 入れ子で代替するしかなかった。本 ADR で `while` ループに対する `break;` / `continue;` の構文・検査規則・意味論・SIR 表現・PR 分割方針を定める。

## 決定

### 決定 1: 構文・予約語・正規形

- `break`・`continue` を将来予約語（`FUTURE_RESERVED`）から通常キーワード（`KEYWORDS`）へ移す。
- 文として `break;` と `continue;` を追加する（値なし・ラベルなし。セミコロン必須）。
- 対象ループは `while` のみとする（`for`・`loop`・ラベル付きは本 ADR の対象外）。
- 正規形（`sigil fmt`）は 1 行 1 文で `break;` / `continue;` とする。

### 決定 2: 検査規則・関数境界

- `break;`・`continue;` は直近の内側の `while` ループにのみ作用する。
- ループ外での使用、およびループ内にネストされた関数・クロージャ内（関数境界を越える使用）は、実行時ではなく `check` 段階（`Phase::Check`）の診断エラーにする（`src/error.rs` に専用の `ErrorKind` を追加する）。

### 決定 3: 意味論・所有権・借用・資源破棄・効果

- `break;`・`continue;` の直後は到達不能（`dead`）とする。
- `break;` は現在スコープから直近の `while` ループ本体開始スコープまでの生存ローカル変数を宣言の逆順に破棄（`Drop`）し、ループ直後へ抜ける。
- `continue;` は同様に現在スコープから直近の `while` ループ本体開始スコープまでの生存ローカル変数を宣言の逆順に破棄（`Drop`）し、条件式評価へ戻る。
- 所有権・借用フロー検査（`check`）では、`continue;` 時点の状態を次周への合流検査（`MovedInLoop` / `BorrowConflict`）に含め、`break;` 時点の状態をループ出口の状態に合流（`merge`）する。
- 未移動の `UiMount` が `break;` / `continue;` によりループ本体スコープを抜けて暗黙破棄される場合、`return;` と同様に `dom` 効果を要求する。
- 契約証明（`prove`）は `while` と同じく非対象のままにする。

### 決定 4: SIR 表現とバックエンド

- `src/ir.rs` に新命令を追加せず、Lowering（`lower`）で既存の `Term::Goto` と `Stmt::Drop` に展開する。
- 評価器（`ir_eval`）・ネイティブ（x86-64）・Wasm・JS の全バックエンドが SIR 経由で同一の意味に対応する（`codegen/**` の変更は不要）。

### 決定 5: PR 分割方針

- 本 ADR PR（ADR のみ）を先行マージする。
- 実装では `src/ast.rs`（契約変更対象）の変更を伴うため、`AGENTS.md` の契約変更規則（変更だけの小さい単独 PR に `contract-change` ラベルを付ける）に従って進める。

## 試験方針

- `break` / `continue` が `check` を通り、評価器・ネイティブ（および Wasm / JS）で実行結果が一致すること。
- 入れ子 `while` で直近の内側ループのみ脱出・継続すること。
- ループ外での使用、およびループ内クロージャ（関数境界越え）が `check` 段階で診断エラーになること。
- 所有権（ループ内 move + `continue`、ループ内 move + `break` 後の使用）および `sigil fmt` 整形の試験。

## 範囲外

`for` / `loop`、ラベル付き `break` / `continue`、値を返す `break expr;`。いずれも本 ADR では扱わない。
