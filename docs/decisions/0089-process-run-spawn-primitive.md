# 0089: `process.run` の起動経路（評価器専用 spawn プリミティブ）と署名・許可表の確定（ADR 0088 補足）

- **状態**: 提案（所有者の判断手順による決定を写したもの。実装は本 ADR のレビュー後）
- **日付**: 2026-12-10（JST）
- **対象**: [Issue #1006](https://github.com/goodnasubi/sigil/issues/1006)（H4a）、[PR #1009](https://github.com/goodnasubi/sigil/pull/1009)、レーン E
- **補足の対象**: [ADR 0088](0088-process-run-operation.md) 決定 1・3・5・6、ADR 0025 補足 A-3（`raw.syscall` の許可表）、ADR 0018 判断 2
- **決定の出どころ**: 所有者から受けた判断（理念 → typesafe-ai 正式判定）。判定の確率は (1) 0.92、(2) 0.99。判定の入出力ファイルは、本 ADR の起草者（実装セッション）の手元には無く、`docs/decisions/records/` には置いていない。必要なら判定した側が置く。

## 背景

PR #1009 の途中経過で、次の 2 点が未決だった。本 ADR はその決定の記録と、そこから従う確定事項を書く。**実装（`run` 本体・spawn プリミティブ）は含まない。**

## 決定 1: 評価器の起動は専用 spawn プリミティブで行う（確率 0.92）

- 評価器は、`fork` を `raw.syscall` で発行しない。**事前に組み立てた argv・envp・fd の計画を受け取って子を起こす、`posix_spawn` 相当の評価器専用プリミティブ**を持つ。子側の経路は、`fork` 後から `execve` までを **async-signal-safe な syscall だけ**で行う（確保・ロック・インタプリタの実行を含まない）。
- 「子の経路を確保なしに限定する」案は採らない。
- プリミティブが受け取る計画（インターフェース）: ①`program`（NUL 終端の絶対パス）②`argv`・`envp`（NUL 終端の文字列の配列。件数・長さは ADR 0088 決定 3 の上限内で、呼び出し前に検査済み）③`cwd`（絶対パス）④標準出力・標準エラー用パイプの書き込み端と `/dev/null` の fd（すべて fd 3 以上、`O_CLOEXEC`）⑤エラー用パイプの書き込み端（`O_CLOEXEC`）。返すのは子の pid（成功）か、起動前の失敗（`errno`）。
- 子の順序は ADR 0088 決定 3 のとおり: `setpgid` → `dup3`（fd 1・2・0）→ 元の fd を閉じる → `close_range(3, ~0, CLOSE_RANGE_CLOEXEC)` → `chdir` → `execve`。評価器のプリミティブと、ネイティブの `std.os.process` は、**同じ順序・同じエラー報告**にする。
- 許可リスト・上限・枠の管理は Sigil の `std.os.process`（評価器とネイティブで共通）に置き、プリミティブには**許可済みの入力しか渡らない**。プリミティブ自体は許可判断をしない（二重管理を避ける）。
- ネイティブ側が同じプリミティブを使うか、`fork` を Sigil から発行するかは、**実装 PR のレビューで決める**（本 ADR では決めない）。ネイティブは Rust の確保器を持たないので、子の経路を確保なしにする論拠は評価器より容易だが、未検証。

## 決定 2: ADR 0088 の残り P2 の確定

- (P2-1) `dup3`・`close_range`・`chdir` の `execve` 前の失敗は、`SpawnFailed` と同じ `O_CLOEXEC` のエラー用パイプで親へ伝え、**子の終了コードに写さない**。親は 1 件読めれば `SpawnFailed`（細目は返さない）。
- (P2-2) `descendants_killed` が真であるとは、**「プロセスグループへ `SIGKILL` を送った」ことだけ**を意味する。孫の死は確認しない（確認できない）。ドキュメントと試験の文言をこの意味に揃える。

## 決定 3: `process.run` の署名は ADR 0088 決定 1 のとおり（確率 0.99）

```
process.run(program: &String, args: &List<String>, opts: &RunOptions) -> Result<ProcessOutput, ProcessError>
RunOptions { cwd: String, env: List<EnvPair>, timeout_ms: Int, max_output: Int }
EnvPair    { name: String, value: String }
```

PR #1009 の最初の版が入れた平坦な引数（`env`・`cwd`・`timeout_ms`・`max_output` を個別に取る形）は**撤回**し、補足としても追認しない。`RunOptions`・`EnvPair` は構造体として登録した（`ProcessOutput`・`ProcessError` と同じ作法。`tests/stdlib_process_types_1006.rs` が宣言と定数の食い違いを検出する）。

## 決定 4: ADR 0088 決定 5 の「単一スレッド」と「マルチスレッド」の食い違いの解消（実測）

- **実測**: 評価器のプロセス（`sigil run` で、回り続ける関数を実行）で `/proc/<pid>/task` を数えると **2 スレッド**で、どちらも名前は `sigil`。1 つは `in_big_thread`（`ir_eval/mod.rs`。大きなスタックのため）が作った**実行スレッド**、もう 1 つは `join` で待つ main スレッド。**Sigil のコードを実行するのは実行スレッド 1 つだけ**で、main は `join` で止まっており、確保器のロックを握らない。
- したがって、ADR 0088 決定 5 の「評価器は単一スレッド」は、**CLI（`sigil run`）の実行については正しい**。PR #1009 の本文が書いた「マルチスレッドの Rust プロセス」は、**試験ハーネス（1 つのプロセスで複数の評価器が並列に動く）やライブラリとして呼ぶ場合**に限る。この場合は、他の評価器のスレッドが確保器のロックを握った瞬間に `fork` すると、子で同じロックを待ちうる。
- 結論: CLI の経路ではリスクは小さいが、**ゼロではなく、試験では現れる**。決定 1 の専用プリミティブ（子の経路を async-signal-safe に限る）は、この両方に有効なので維持する。ADR 0088 決定 5 の文言は「CLI の評価器は、Sigil の実行スレッドが 1 つ」と読み替える（`Busy` が評価器で到達しない、という既存の結論は変わらない）。

## 決定 5: `raw.syscall` 許可表の確定行（評価器、ADR 0025 補足 A-3）

プリミティブを使うため、評価器の許可表に **`fork`・`execve`・`dup3`・`close_range`・`chdir`・`setpgid`・`exit` は入れない**（子の経路はプリミティブの中）。`std.os.process` が評価器の上で発行するのは次の行だけ:

| syscall | 許可する形（それ以外は異常停止） |
|---|---|
| `pipe2` (293) | `flags` は `O_CLOEXEC` のみ。`pipefd` は生きた 8 バイト |
| `fcntl` (72) | `cmd` は `F_DUPFD_CLOEXEC` のみ、最小値は 3 |
| `poll` (7) | `nfds` ≤ 3、`fds` は生きた `nfds*8` バイト、`timeout` は 0 以上 30,100 以下（ミリ秒） |
| `wait4` (61) | `pid` はこのモジュールが起こした子として評価器が記録したものだけ、`options` は 0 か `WNOHANG`、`status` は生きた 4 バイト、`rusage` は 0 |
| `kill` (62) | `sig` は 9 のみ、`pid` は負（プロセスグループ）で、評価器が記録した子のグループだけ |
| `openat` (257) | `/dev/null` を読み書きで開く形（既存の `check_path` の範囲で判断。固定文字列の比較は実装 PR で確定） |
| `read`・`close` | 既存の行（変更なし） |

ネイティブの許可表（`fork` を Sigil から発行する場合の追加行を含む）は決定 1 のとおり**実装 PR で確定する**。ここに無い行を足す変更は、そのつど許可表の変更として要承認。

## 決定 6: 運用

- `std.os.process` の状態の初回作成は競合しうる。サーバーは待ち受けの前に `process.run` を 1 回呼んで状態を作る（ADR 0088 補足の注意。H4a の PR の要件にする）。
- 本 ADR のマージ、および spawn プリミティブ・許可表を変える実装のマージは「要承認」（ADR 0088 決定 6・信頼基盤）。`src/limits.rs` の変更も要承認。

## 決めないこと

- ネイティブの起動経路の最終形（決定 1）。
- `openat` の `/dev/null` 判定の具体的な実装（決定 5）。
