# 0089: `process.run` の起動経路（評価器専用 spawn プリミティブ）と署名・許可表の確定（ADR 0088 補足）

- **状態**: 承認（所有者の判断手順による決定を写したもの。実装は本 ADR のレビュー後）
- **日付**: 2026-12-10（JST）
- **対象**: [Issue #1006](https://github.com/goodnasubi/sigil/issues/1006)（H4a）、[PR #1009](https://github.com/goodnasubi/sigil/pull/1009)、レーン E
- **置き換え・補足の対象**: [ADR 0088](0088-process-run-operation.md) 決定 1・3・5・6、ADR 0025 補足 A-3（`raw.syscall` の許可表）、ADR 0018 判断 2
- **置き換え・補足された記録**: [ADR 0090](0090-ide-client-spec-view.md)（H4a のサーバー）。本文は当時の記録として直さない。有効な決定は後の ADR に従う
- **決定の出どころ**: 所有者から受けた判断（理念 → typesafe-ai 正式判定）。決定 1・3 の採用案の確率は、それぞれ 0.92・0.99（原本は `records/` に収録済み。照合は下記参照）。

## 背景

PR #1009 の途中経過で、次の 2 点が未決だった。本 ADR はその決定の記録と、そこから従う確定事項を書く。**本書は決定の記録で、実装は同じ PR #1009 に入っている（`6706d0b` 以降）。**

## 判定入出力の所在（U-5）

[Issue #1083](https://github.com/goodnasubi/sigil/issues/1083) の照合（2026-12-11 JST）では、決定 1・2 の判定入出力の原本を [`records/`](records/) とその取得済み Git 履歴、Codex Cloud の共有領域、[Issue #1006](https://github.com/goodnasubi/sigil/issues/1006)・[Issue #1007](https://github.com/goodnasubi/sigil/issues/1007)・[PR #1009](https://github.com/goodnasubi/sigil/pull/1009) の閲覧可能な記録から探したが、見つからなかった。探せていなかった保管先は、見張り側の `hidden_files`（`~/workspace/goals/sigil-development/hidden_files/`）である。判定の入出力はそこに置かれる運用で、[ADR 0094](0094-contract-prover-adoption.md) の原本もそこにある。以後、原本の所在はまずここを確かめる。

[Issue #1085](https://github.com/goodnasubi/sigil/issues/1085)（2026-12-11 JST）で、見張りが `hidden_files` から次の 2 組を見つけて [Issue #1085 のコメント](https://github.com/goodnasubi/sigil/issues/1085#issuecomment-7608294675)に全文を貼り、`records/` に収録した。

| 原本 | 内容 |
|---|---|
| [`typesafe-fork-safety-20261210-input.json`](records/typesafe-fork-safety-20261210-input.json)・[`-output.json`](records/typesafe-fork-safety-20261210-output.json) | 決定 1（fork の安全性）と決定 3（`process.run` の署名） |
| [`typesafe-h4a-spec-1009-20261210-input.json`](records/typesafe-h4a-spec-1009-20261210-input.json)・[`-output.json`](records/typesafe-h4a-spec-1009-20261210-output.json) | 「H4a サーバーの仕様判断」の 6 問 |

照合の結果（応答の `probabilities` と、本 ADR の採用案・確率の突き合わせ）:

- `fork_safety` は `dedicated_spawn_primitive` が 0.92（`confidence` 0.89）で、決定 1 の確率 0.92 と採用案が一致する。
- `process_run_args` は `restore_opts_record` が 0.99（`confidence` 0.98）で、決定 3 の確率 0.99 と採用案が一致する。ADR 0088 決定 1 のレコード形に戻す採用案である。
- H4a の 6 問は、DTO＝`C_atelier_aligned` 0.99、`workspace_api`＝`A_startup_snapshot` 0.43（`confidence` 0.14）、422 の本文＝`B_fixed_envelope_detail` 0.93、TOCTOU＝`A_compiler_boundary` 0.93、`--compiler`＝`A_keep_h4a` 0.98、`std.http` の読み替え＝`A_approve_reinterpret_h4a` 0.93。いずれも「H4a サーバーの仕様判断」の項 1〜6 の採用案と一致する。

注意として、`workspace_api` は 0.43 対 0.40（`C_no_endpoint`）の接戦で `confidence` が 0.14 と低い。採用案は応答の最大値と一致するが、確率の根拠としては弱い（起動時のスナップショットは、要求ごとの再走査が上限の穴になる理由とともに採られている）。

照合できない範囲: 入力の `state` は原本の文面であり、本 ADR の起草時に見た文面と同一かは照合できない（起草者は手元に原本がないと報告している）。判定はやり直していない。ADR 0088 の判定（[`1007-typesafe-input.json`](records/1007-typesafe-input.json)・[`1007-typesafe-2-input.json`](records/1007-typesafe-2-input.json)）と、[Issue #1006 の案 A/B の判定](https://github.com/goodnasubi/sigil/issues/1006#issuecomment-7570218201)の原本は、本 ADR の決定とは別の判定である。

## 決定 1: 評価器の起動は専用 spawn プリミティブで行う（確率 0.92）

- 評価器は、`fork` を `raw.syscall` で発行しない。**事前に組み立てた計画を受け取って子を起こす、`posix_spawn` 相当の評価器専用プリミティブ**を持つ。子側の経路は、`fork` 後から `execve` までを **async-signal-safe な syscall だけ**で行う（確保・ロック・インタプリタの実行を含まない）。「子の経路を確保なしに限定する」案は採らない。
- **許可リスト・上限・枠の管理・入力検査は Sigil の `std.os.process`**（評価器とネイティブで共通）に置き、プリミティブには**検査済みの入力しか渡らない**。プリミティブ自体は許可判断をしない。

### プリミティブの契約（確定）

**入力（計画）**: ①`program`（NUL 終端の絶対パス）②`argv`・`envp`（NUL 終端文字列の配列。件数・長さは ADR 0088 決定 3 の上限内）③`cwd`（絶対パス）。パイプ・`/dev/null`・エラー用パイプは**プリミティブが内部で作る**（Sigil 側は作らない・開かない）。

**プリミティブの内部の手順**（親の側）: (1) 標準出力用・標準エラー用・エラー用の 3 本のパイプを `pipe2(O_CLOEXEC)` で作り、`/dev/null` を `O_RDONLY|O_CLOEXEC` で開く（`/dev/null` の固定パスはプリミティブの内部の定数で、Sigil から渡せない）。(2) 各 fd を `F_DUPFD_CLOEXEC`（最小値 3）で fd 3 以上へ移す（親の fd 0・1・2 が閉じていても子の `dup3` と衝突しない。ADR 0088 決定 3）。(3) `fork`。(4) **親は子の pid に対して `setpgid(pid, pid)` を呼ぶ**（子の側の呼び出しと二重。親側の失敗は、子が成功していれば無視する）。(5) 親は使わない端（書き込み端・`/dev/null`）を閉じ、**エラー用パイプの読み取り端を EOF か 1 件まで読む**（`execve` 成功で EOF）。(6) EOF なら成功、1 件読めれば失敗（子は自分で `_exit` 済みなので親が `wait4` で回収して pid の記録に残さない）。

**子の側**（手順の順序と、失敗経路）: `setpgid(0, 0)` → `dup3`（標準出力・標準エラー・`/dev/null` を fd 1・2・0 へ）→ 元の fd を閉じる → `close_range(3, ~0, CLOSE_RANGE_CLOEXEC)`（エラー用パイプは除外しない）→ `chdir(cwd)` → `execve`。**どの段が失敗しても**、`errno`（と段の番号）をエラー用パイプへ `write` し、**`_exit` 相当の `exit_group` を直接発行して終わる**。子は Rust・インタプリタへ戻らない（`atexit`・デストラクタ・バッファのフラッシュを走らせない）。

**失敗時の後始末と中断**: どの失敗（`pipe2`・`/dev/null` の `openat`・`F_DUPFD_CLOEXEC`・`fork`、子の起動失敗）でも、**作成した fd はすべて閉じてから返す**（成功時に利用者へ渡す標準出力・標準エラーの読み取り fd だけが開いたまま残る。起動失敗では両方も閉じる）。エラー用パイプの読み取りと、失敗時の `wait4` による回収は、`EINTR` で中断されたら**再試行する**（回収できないまま失敗を返さない。ゾンビと記録の不整合を残さない）。親側の `setpgid` の失敗は、**エラー用パイプを読むまで子の成否が分からないので、それ単独では失敗にしない**（子が成功していれば無視する。決定 1 の手順 (4)(6)）。これらは実装 PR の契約と試験で示す。

**fd は未閉鎖のものだけをちょうど 1 回閉じる**（クマ再レビュー 7572011315）: 後始末は、作成した fd の一覧ではなく、**まだ開いている fd だけ**を閉じる。`F_DUPFD_CLOEXEC` で移した元の fd は移した時点で閉じ済み、親が先に閉じた書き込み端・`/dev/null` は後始末の対象から外す（二重 `close` は、並列に動く評価器で再利用された無関係な fd を閉じうる）。`close` は `EINTR` でも**再試行しない**（Linux では fd が既に閉じている）。エラー用パイプへの書き込みは 16 バイトで `PIPE_BUF` 以下なので**部分書きは起きない**（原子的）。読み取りが 16 バイトでも 0 でもなく返った場合は、`EIO` 相当の起動失敗として扱う（誤りパイプが壊れた場合）。実装（評価器の `spawn`・`spawn_native`）はこの規則に従い、`close_fd` は再試行しない。

**戻り値**: 成功は `(pid, 標準出力の読み取り fd, 標準エラーの読み取り fd)`。失敗は `SpawnFailed` に写す `errno` と段の番号（細目は利用者へ返さない。ADR 0088 決定 1）。エラー用パイプは**プリミティブの中で作って閉じる**（読み取り端の所有者・閉じる責任はプリミティブ。Sigil 側には渡らない）。

**記録のライフサイクル（評価器）**: 評価器は、プリミティブが成功を返した `pid` と 2 つの fd を、**このモジュールが起こした子として記録**する。
- 登録: 成功を返す直前（プリミティブの中）。
- `pid` の削除: `wait4` が**その `pid` を回収して返った**とき（回収と削除を同じ段で行う）。
- fd の削除: その fd に対する `close` が成功したとき。
- `kill(-pid, SIGKILL)` と `wait4(pid)`、`poll`・`read` の fd は、**記録にあるものだけ**を許す。回収後は記録から消えるので、`pid` の再利用で無関係なグループへ `SIGKILL` が届く形は作れない（`pid` は未回収の間は再利用されず、グループが残る間はその番号がグループ番号として再利用されない）。**実装側の規則**: `std.os.process` は、**`kill` を `wait4` による回収の前に行う**（回収後は `kill` が拒否される）。直接の子が既に死んで未回収（ゾンビ）の間も `kill(-pid)` は有効。

## 決定 2: ADR 0088 の残り P2 の確定

- (P2-1) 子の `setpgid`・`dup3`・`close_range`・`chdir` の失敗は、`execve` の失敗と同じ `O_CLOEXEC` のエラー用パイプで親へ伝え、**子の終了コードに写さない**（決定 1 の失敗経路）。親は 1 件読めれば `SpawnFailed`。
- (P2-2) `descendants_killed` が真であるとは、**「プロセスグループへ `SIGKILL` を送り、`kill` が成功（戻り値 0）した」ことだけ**を意味する。孫の死は確認しない。`kill` が `ESRCH`（グループが既に無い）で失敗したときは**偽**（送れていない。回収の前に `kill` する規則（決定 1）により、直接の子が未回収のうちはグループが残っており、通常は成功する）。ドキュメントと試験の文言をこの意味に揃える。

## 決定 3: `process.run` の署名は ADR 0088 決定 1 のとおり（確率 0.99）

```
process.run(program: &String, args: &List<String>, opts: &RunOptions) -> Result<ProcessOutput, ProcessError>
RunOptions { cwd: String, env: List<EnvPair>, timeout_ms: Int, max_output: Int }
EnvPair    { name: String, value: String }
```

PR #1009 の最初の版が入れた平坦な引数は**撤回**し、補足としても追認しない。`RunOptions`・`EnvPair` は構造体として登録した。`tests/stdlib_process_types_1006.rs` は、宣言の欄の名前と型、定数、`ProcessError.Signaled(Int, Bool)`、検査器の登録（構造体の組み立てと欄の読み出しの型）の食い違いを検出する。

## 決定 4: ADR 0088 決定 5 の「単一スレッド」と「マルチスレッド」の食い違いの解消（実測）

- **実測**: `sigil run` で回り続ける関数を実行し、`/proc/<pid>/task` を数えると **2 スレッド**（どちらも名前は `sigil`）。1 つは `in_big_thread`（`ir_eval/mod.rs`。大きなスタックのため）が作った**実行スレッド**、もう 1 つは `join` で待つ main スレッド。
- **実測の範囲**: これは **CLI の評価器（1 つの関数を実行する場合）だけ**の実測。「main は確保器のロックを握らない」はスレッド数と `join` で待つ構造からの**推論**で、確保器のロックそのものの観測ではない。**ネイティブのサーバー構成（複数ワーカー）と、試験ハーネス（複数の評価器が 1 プロセスで並列）では実測していない**。
- 結論: CLI の評価器では Sigil の実行スレッドは 1 つで、ADR 0088 決定 5 の「単一スレッド」は CLI について正しい。試験ハーネス・ライブラリ利用では複数の評価器が並列に動くので、`fork` の子が他スレッドの握るロックを待つ余地がある。決定 1 の専用プリミティブ（子の経路を async-signal-safe に限る）は両方に有効なので維持する。ADR 0088 決定 5 の `Busy` が評価器に到達しないという結論は変わらない。

## 決定 5: `raw.syscall` 許可表の確定行（評価器、ADR 0025 補足 A-3）

プリミティブがパイプ・`/dev/null`・`fork`・`execve` を担うので、評価器の許可表に **`fork`・`execve`・`dup3`・`close_range`・`chdir`・`setpgid`・`exit`・`pipe2`・`fcntl`・`openat`（`/dev/null` の分）は入れない**。`openat` は、現行の許可表の `check_path`（NUL 終端の確認）だけの行を、**追認も変更もしない**（この ADR の範囲外。`/dev/null` はプリミティブが開くので `std.os.process` は `openat` を使わない）。

`std.os.process` が発行する syscall は次のとおり。**新しい行は `poll`・`waitid`・`wait4`・`kill` の 4 行**で、そのほかは**既存の行をそのまま使う**。

| syscall | 区分 | 許可する形（それ以外は異常停止） |
|---|---|---|
| `poll` (7) | 新規 | `nfds` は 0〜2（0 は fd を持たない純粋な待ち。出力が閉じた後の子の終了待ちと、時間切れの測定に使う）。`fds` は生きた `nfds*8` バイトで、**各項の `fd` は記録にあるこの子の標準出力・標準エラーの読み取り fd**、`events` は `POLLIN` のみ。`revents` は 0 で渡す。`timeout` は 0 以上 30,100 以下（ミリ秒） |
| `waitid` (247) | 新規（実装で追加） | `idtype` は `P_PID`（1）、`id` は記録にある子、`options` は `WEXITED\|WNOHANG\|WNOWAIT`（0x1000005）、`infop` は生きた 128 バイト、`rusage` は 0。**回収せずに**子の終了を見る（`kill` を回収の前に行う規則を、猶予の後に守るため） |
| `wait4` (61) | 新規 | `pid` は記録にある子のみ（正の値）。`options` は 0 か `WNOHANG`。`status` は生きた 4 バイト。`rusage` は 0。回収して `pid` が返ったら記録から消す |
| `kill` (62) | 新規 | `sig` は 9 のみ。`pid` は負で、`-pid` が記録にある子のもの |
| `read`・`close` | 既存 | 変更なし（読み取り fd は記録にあるものだけ使う。`close` の成功で記録から消す） |
| `write` (1) | 既存 | 変更なし（`diagnose_once` の標準エラーへの固定文） |
| `clock_gettime` (228) | 既存 | 変更なし（単調時計。評価器の試験用の注入時計があるとそれに従う。実装の既知の限界で、「決めないこと」を参照） |

**評価器専用の擬似 syscall**（カーネルにない番号。評価器の `check_syscall` だけが解釈し、ネイティブのカーネルは `-ENOSYS` を返す）:

| 番号 | 意味 |
|---|---|
| 0x7000 | 専用経路の探査。評価器は 0 を返す。`std.os.process` は 0 のとき擬似 syscall を使い、そうでなければ Sigil で書いたネイティブ経路（`spawn_native`）を使う |
| 0x7001 | 決定 1 の spawn プリミティブ。計画（5 語）・out（4 語）が生きた領域、文字列は NUL 終端、argv は 66 項まで（`argv[0]`・引数 64・NULL）・envp は 17 項まで（16 組・NULL）、program は絶対パスのみ通す |
| 0x7002 | 環境変数の読み取り（名前 1..=256 バイト、バッファ 1..=65536 バイト）。評価器の `env` は組み込みで `std.os.env.get` の `ENVP` を持たないため。参照先は評価器の `env` と同じ（差し替え表があればそれだけ、なければ実環境） |

**ネイティブ**（実装済み）: 評価器の擬似 syscall を使わず、`std.os.process` の `spawn_native` が Sigil で `pipe2`・`openat`（`/dev/null`、固定のパスは arena に書く）・`fcntl`・`fork`・`setpgid`・`dup3`・`close_range`・`chdir`・`execve`・`exit_group` を発行する（決定 1 と同じ順序・同じ失敗の段）。ネイティブの `raw.syscall` は許可表を持たず、信頼基盤（`std.*`、ADR 0025 補足 A-6）の中だけで使える。ネイティブの起動経路の最終形（共通の Rust ランタイムを持たないので、評価器のプリミティブと同じ関数にはできない）は、この二重実装で確定とし、一致を `tests/process_run_1006.rs`（`evaluator_and_native_agree`）で見る。許可表に行を足す変更は、そのつど要承認。

## 決定 6: 結び方と運用

- **結び方**: `std.os.process` は、`std.os.net`・`std.os.clock` と同じく `implicit_roots` に載せ、`targets` 照合から免除する（既存の作法）。ADR 0088 決定 6 の「結ぶのは `process.run` を使うプログラムだけ」は、**「出力に含まれるのは使うプログラムだけ」と読む**。到達できない関数が出力に残らないことの確認は、実装 PR の試験にする（本 ADR では未検証）。
- `std.os.process` の状態の初回作成（`init_state`）は競合しうる。サーバーは待ち受けの前に `process.run` を 1 回、単独で呼んで状態を作る（H4a の PR の要件。`init_state` の契約にも書いた）。
- `abs_ok`（許可リストの項の検査）は、`.` の成分（`/.`、`/a/./b`）も拒否する。

## 決定 7: マージの条件

- PR #1009 は `run` 本体と spawn プリミティブの実装を含むが、**H4a サーバー本体が入り、所有者の承認（要承認）が出るまで draft のまま**。マージの判断は所有者。補足 ADR（本書）だけを先にマージする場合は、`NAMESPACED_FNS` の `process.run` と lower の束縛・`std.os.process` を外した別の差分で行う。
- 本 ADR のマージ、および spawn プリミティブ・許可表を変える実装のマージは「要承認」（ADR 0088 決定 6・信頼基盤）。`src/limits.rs` の変更も要承認。

## 実装で確定した時間配分と記録の後始末（クマ 7572234408）

- **時間配分**: 時間切れの起点は起動の前（`spawn` の呼び出し前）。直接の子の終了を `waitid` で観測したら**期限は見ない**（`Timeout` にしない）。終了から 100 ミリ秒の猶予の後、まだ出力の fd が開いていれば、プロセスグループへ `SIGKILL` を送り（成功なら `descendants_killed` が真）、**溜まっている分をノンブロッキングで読み切る**（進みがなくなったら終える。EOF までは待たない）。終了を観測する前に期限が来たら `Timeout`（その回の読み取りで上限超過が見えれば `OutputTooLarge` が先）。
- **記録の後始末**: `close` は成功か `EINTR` で fd を、`wait4` は回収か `ECHILD`（回収できる子がもういない）で pid を、記録から消す。
- **既知の限界**: `spawn` 自体（誤りパイプの読み待ち）には期限がない（`chdir`・`execve` が止まる環境では全体の上限を超えうる）。時間切れの回で読むのは 1 回分（4,096 バイトずつ）で、それ以上溜まっている分は読み切らない。

## 実装 PR で閉じること（クマ再レビューの残り P2、7571827472）

- `read`・`close` の行（**実装で確定**）: `read` は検証を足さず、`std.os.process` の約束（記録にある fd だけを読む）として残す。`close` は検証を足さず、成功か `EINTR` のとき評価器の記録から fd を消す。`poll` は fd を記録にあるものだけに検証する。`poll` の 2 fd が同一の子の組であることの検証は**しない**（記録は pid と fd を別々に持つ。約束として残す。既知の限界）。
- 照合試験の登録側の型（**実装で確定**）: `stdout`・`stderr`（`Bytes`）、`env` の要素型（`EnvPair`）、`Signaled` の第 2 ペイロード（`Bool`）を、使い方と誤りの拒否で `tests/stdlib_process_types_1006.rs` に追加した。

## 決めないこと

- `clock_gettime`（`CLOCK_MONOTONIC`）を時間切れの測定に使うとき、評価器の試験用の注入時計（`monotonic_clock`）が有効だと、時間切れも注入時計に従う（実時計ではない）。通常の `sigil run` では注入されない。試験で注入するときの扱いは未決（実装の既知の限界）。

## H4a サーバーの配備条件（実装 PR で確定。ADR 0088 決定 5 の具体化）

- `ide/server.sigil` は、環境変数 `SIGIL_WORKERS` が 6 以上（ネイティブのランタイムと同じ受理域: 数字のみ・2147483647 以下。符号付き・範囲外・解析不能は不可。検査は走査とコンパイラの実行より前）（同時起動の上限 4 ＋ accept ＋ 予備 1）でなければ、待ち受けず終了値 7 で終わる。ワーカーが上限以下だと、枠が埋まった間に次の要求を処理するワーカーが残らず、429 ではなく待ち行列になるため（ネイティブで実測: 既定 4 ワーカー・同時 6〜10 件は全件 200、`SIGIL_WORKERS=8` で 4 件 200・超過分は即 429）。
- **この保証はネイティブビルドで動かす配備に限る**。評価器でサーバーを動かすと `process.run` が直列になり、`SIGIL_WORKERS` を満たしても 429 に到達しない（評価器配備は 429 を保証しない開発用）。
- ネイティブの試験（`tests/ide_server_1006.rs`、境界値 `SIGIL_WORKERS=6` で実施）が、同時 5 件目が待たずに 429 になることを確かめる。評価器は `process.run` が直列なので 429 に到達しない。
- 走査上限（1,000 件・50 MiB・深さ 32）は起動時の検査である。起動後の増加は検知しない。
- `std.web` のハンドラは効果の天井に `fs`・`process` が無い（ADR 0033 C1）ため、H4a は `std.http` を直接使う。ADR 0043 の「`std.web`」はこの点で読み替える（逸脱として記録。天井の変更は別の判断）。
- `file_status` の親ディレクトリの一覧読みは 5,000 エントリまで（1 件ごとに数え、超えたら 403。5,001 件目以降の対象は可にならない）。非 UTF-8 のエントリ名を含むディレクトリは `read_entries` が失敗し 403 になる（可用性の限界として記録。安全境界は保たれる）。
- 配備条件を満たさない起動の終了値は 7 で、理由の出力は行わない（終了値だけで切り分ける。標準エラーへ書く手段は確認していない）。
- 起動時の走査は全てのエントリ（通常ファイル・ディレクトリ・シンボリックリンク・FIFO 等）を 1 件として数える（1,000 件の上限に含める。数えない種類の大量配置で走査の時間・保持量が無制限にならないため。上限値は変えないが、リンクやディレクトリを多く含むワークスペースは通常ファイルだけの場合より上限に当たりやすい）。重複する `--allow-dir` の判定は末尾の `/` を 1 つ外して比べる。

## H4a サーバーの仕様判断（PR #1009 comment 7573693350、typesafe-ai 正式判定）

判断の手順（Sigil 理念→typesafe-ai）で決定された内容と、その実装（`ide/server.sigil`）を記録する。

1. **DTO（C: Atelier に合わせた包み）**。成功は `{dir:<番号>, path:<相対パス>, spec:<sigil spec --json の値そのまま>}`、エラーは全て `{error:{code:"UPPER_SNAKE", message:"固定の日本語文"}}`。コードは 403 `FORBIDDEN`・404 `NOT_FOUND`・405 `METHOD_NOT_ALLOWED`・429 `TOO_MANY_REQUESTS`・504 `ANALYSIS_TIMEOUT`・502 `RESPONSE_TOO_LARGE`／`INVALID_SPEC_JSON`・500 `INTERNAL_ERROR`・422 `SPEC_FAILED`。`spec` の内容（`format:1,module,items`）は変えず、標準出力を再直列化せずそのまま埋め込む。標準出力が JSON として解析できなければ 502 `INVALID_SPEC_JSON`。
   - **Atelier の DTO との差**（Atelier 実物 `src/server.mjs`・`src/sigil-runner.mjs`・`src/check-result.mjs` を読んだ決定者の調査による）: Atelier の成功本文にある `provisional:true`・`stage:"stage-1-prototype"`（試作マーカー）は落とす。`workspace:{id,name}`（Atelier 側レジストリの識別子）は、Sigil サーバーの識別子が `--allow-dir` の番号だけなので `dir` に置き換える。Atelier の `GET /api/spec-tree`（`modules:[{path,ok,spec|error}]`）は本 PR では作らず、`GET /api/workspace`（ファイル一覧）で代える。検査結果の DTO（`kind,status,diagnostics,timestamp`）は H4d の範囲。
2. **`GET /api/workspace?dir=<番号>`（A: 起動時走査のスナップショット）**。`{dir,total_files,total_bytes,files:[{path,bytes}]}`。通常ファイルのみ（シンボリックリンク・ディレクトリは含めない）、相対パスのバイト列の辞書順。**契約: 起動後のファイルの増減は反映しない**（要求ごとの再走査は上限の穴になるため採らない）。範囲外の `dir`・省略は 403、GET 以外は 405。上限（エントリ 1,000 件・50 MiB・深さ 32）は起動時の検査のまま。
3. **422 の本文（B）**。`{error:{code:"SPEC_FAILED", message:"固定文", detail:<文字列>}}`。`detail` は標準エラー（空なら標準出力）の先頭最大 4 KiB（UTF-8 として切れる位置まで縮める）を JSON エスケープした文字列。空なら空文字列。
4. **TOCTOU（A: コンパイラ側の境界検査を正とし、H4a では既知の限界）**。`file_status` が確認してからコンパイラがパスで開き直すまでの間に成分がリンクへ差し替えられると、許可範囲外のファイルの仕様が返りうる。また対象ファイルの `use`（import）先がコンパイラのどこまで届くかは未確認で、入口ファイルだけを検査している。直し方は、コンパイラ側で `O_NOFOLLOW` 相当の境界検査（import 先を含む）を行うこと。コンパイラの変更は H4a の範囲外で、Issue #1010 で扱う。fd の受け渡し（B）とスナップショットの複製（C）は採らない。**このサーバーは信頼できないクライアントの同時書き込みがあるワークスペースには置かない**（許可ディレクトリを書き換えられる主体は、そもそも許可範囲の外へ出す意図を持ちうる）。
5. **`--compiler`（A: H4a は現状維持）**。`--compiler`（必須）と `SIGIL_PROCESS_ALLOW` の二重設定は H4a では残す。H4e（`sigil ide`）で、既定を自バイナリにして畳む。
6. **`std.http` の読み替え（決定）**。ADR 0043 の「`std.web`」は、H4a に限り `std.http` の直接使用と読み替える。`std.web` のハンドラは効果の天井（`clock, console, db, env, random, task`）に `fs`・`process` が無く（ADR 0033 C1）、サーバーの目的（ファイルを読みコンパイラを起こす）と両立しないため。`std.web` の天井の変更は別の大きな判断として切り分け、行わない。
- 422 の `detail`: 標準エラーが空、または UTF-8 として解析できなければ標準出力を使い、どちらも使えなければ空文字列にする（置換文字では残さない。診断を丸ごと落とす場合がある）。

## TOCTOU の既知の限界の更新（Issue #1010、コンパイラ側の境界検査の実測）

決定 4 の既知の限界（検査とコンパイラの読みの間の差し替え、`use` 先の到達範囲の未確認）を、Issue #1010 の実測で次のとおり更新する。

- **競合は、コンパイラ自身の確認で防がれている（ADR 0021 2-2b）。** コンパイラは入口のファイルと `use` の先を、パスで確かめてから開き直さず、**開いたファイルから読み、同じ開いたファイルで実体を確かめる**（`modpath::load`: 通常ファイルであること、実体が `--root` の下にあること、確認した実体と開いたファイルが同じ inode であること）。サーバーの `file_status` と読みの間にパスの成分をリンクへ差し替えても、コンパイラは根の外の実体を読み込まない。試験 `tests/boundary_1010.rs` が、読んだあとに根の外へのリンクへ差し替える場合と、根の内側同士で差し替える場合（開いたファイルと再確認した実体が別）を、どちらも拒否として固定する。
- **`use` の到達範囲（実測）**: `sigil check`・`run`・`build` は `use` の先を同じ検査つきで読み、根の外へのリンクを拒否する。`sigil spec`（H4a のサーバーが使う）は**入口のファイルだけを読み、`use` の先を読まない**ので、`use` を通じた根の外の読みは起きない。
- **見つけて直した穴**: `trust-base.list`（根に置く許可一覧）は、存在確認のあと `std::fs::read_to_string` でリンクを辿って読んでいた。根の外へのリンクを読まないよう、`modpath::read_inside_root`（開いたファイルから読み、通常ファイル・実体が根の下・同一性を確かめる）に変えた。`sigil spec` はこのファイルを読まない（trust base の許可は検査しない）。
- **残る限界**: 実体の同一性の確認は Unix の inode による（Unix 以外では確かめられない既知の制約。ADR 0021）。根の下へのハードリンクは、根の外のファイルと同じ inode を指しうるが、リンクの作成には元ファイルへの権限が要る（OS の保護設定に依存）。サーバー側の `file_status` の二重の確認は残るが、境界の正はコンパイラ側である。
- したがって決定 4 の注意書き（同時書き込みのあるワークスペースに置かない）は、**読み出しの境界**については緩められる。ただし許可ディレクトリの中身を書き換えられる主体が、許可範囲内の別のファイルを読ませることは防げない（範囲内の読みは許されている）。
- **`sigil spec` の入口の読み（PR #1012 のレビュー対応）**: 初版では `sigil spec` の入口だけが `modpath::load` を通らず（`read_source` で読んだあとにパスで `verify` していた）、読んだ本文と確認した実体が別のファイルでありうる窓があった。入口も `modpath::spec_source`（`load` と同じ確認）で読むよう直し、入口のパスを外へのリンクと内側の通常ファイルへ切り替え続けながら `sigil spec --json` を繰り返しても外の内容が出ないことを `tests/boundary_1010.rs` で固定する（確率的な試験で、窓を網羅する証明ではない）。
- **`trust-base.list` の読みの挙動変化**: `modpath::read_inside_root` はソースと同じ 1 MiB の上限を持つ（従来は上限なし）。Unix 以外では同一性の確認ができないため、存在する `trust-base.list` は読めずに失敗する（`modpath::load` と同じ fail-closed）。存在しない・リンク切れは従来どおり「一覧なし」、根の中の実体へのリンクは読める（試験で固定）。
