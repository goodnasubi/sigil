# 0075: サブ秒壁時計とホスト時計補正の入口（std.os.clock 拡張）

- **状態**: 提案（しきい値初版値 `adopt_as_first_version`、および付随する設計点 `adjust_effect`=`separate_clock_adjust`・`eval_adjust`=`deny_in_eval` はいずれも 2026-12-02 の typesafe-ai 正式判定で確定済み。詳細は決定 4 を参照）
- **日付**: 2026-12-02（JST）
- **対象**: [Issue #814](https://github.com/goodnasubi/sigil/issues/814)、レーン E
- **仕様基準**: sigil の `main`、`98f1435`
- **関連**: [ADR 0074](0074-hourglass-time.md)（時刻同期部品）、[ADR 0004](0004-effects.md)（効果）、[ADR 0016](0016-trust-base-declaration.md)（信頼基盤）、[ADR 0020](0020-p1-security-addendum.md)（最小権限・G1）

## 背景と範囲

[ADR 0074](0074-hourglass-time.md) 決定 6 の第 4 段「ホスト時計と観測」は、[goodnasubi/sigil-hourglass-time](https://github.com/goodnasubi/sigil-hourglass-time) の PR #8（Issue #7、2026-12-02 マージ）で実装された。ただし完了条件のうち、Sigil 標準ライブラリ（`std.os.clock`）の OS 境界に依存する次の 3 点は hourglass-time リポジトリの範囲では満たせず、typesafe-ai の正式判定（`jev-1.13.0`、`merge_and_followup`、confidence 1.0、2026-12-02 17:31 JST）および範囲切り分け（2026-12-02 17:46 JST、`two_issues_now`）により、ADR 起草（本 Issue #814、レーン E）と標準ライブラリ実装（別 Issue、レーン D2。本 ADR のマージを依存とし、マージまで着手しない）へ切り出した。

1. **サブ秒の壁時計取得の入口がない**: 現行の `src/stdlib/os_clock.sigil` は壁時計が秒単位（`unix_seconds() -> Option<Int>`）のみで、単調時計のみナノ秒（`monotonic_nanos() -> Option<Int>`、`src/stdlib/os_clock.sigil:49`）を提供する。`raw.syscall` は `trust base` の標準ライブラリ内に限られる。
2. **時計補正の入口がない**: Linux の `clock_settime`・`adjtimex` に相当する入口がなく、第 4 段では計画の判断（`hourglass.hostclock.plan`）までを実装・試験した。step・slew の実機確認および発振器誤差上限（500 ppm 仮定）の実機確認は、これらの入口を前提とする。
3. **しきい値初版値の正式判定**: `hourglass/hostclock.sigil` に置いた初版値（step 128 ms・slew 上限 500 ppm・解消目標 64 秒）は、切り出し時点で typesafe-ai の正式判定を経ていなかった（その後 2026-12-02 17:57 JST の正式判定で初版値採用が確定。決定 4 参照）。

本 ADR は次の 4 点を定める。

- サブ秒の壁時計取得と分解能取得の入口の仕様（決定 1）
- `clock_settime`・`adjtimex` に相当する時計補正の入口の仕様と、補正の権限の分離（決定 2）
- 実機での発振器誤差上限の確認および step・slew 実機確認の合格基準（決定 3）
- しきい値初版値および付随設計点の正式判定結果の記録（決定 4）

### 範囲外

- 標準ライブラリへの実装追加（レーン D2、別 Issue。本 ADR のマージまで着手しない）
- hourglass-time 第 4 段本体（PR #8 でマージ済み）
- P2-8（秘密のファイル渡し・ファイルモード取得。`sigil-hourglass-time` の `docs/stage4-p2-triage.md` にて段 5 へ申し送り済み）
- 公開前検証・長時間ファジング・外部公開の承認（ADR 0074 決定 6 の段 5、ADR 0020 の G3）

## 決定 1 — サブ秒の壁時計取得と分解能の入口

`std.os.clock`（公開名 `clock.*`、サーバーターゲット、`trust base`）に、既存の `clock.unix_seconds()`・`clock.monotonic_nanos()` と同じ作法で、サブ秒の壁時計取得と分解能取得の 3 関数を追加する。

| 公開名 | シグネチャ | 効果 | 対象 syscall（Linux x86-64） |
|---|---|---|---|
| `clock.unix_nanos` | `unix_nanos() -> Option<Int>` | `clock` | `clock_gettime(CLOCK_REALTIME = 0, &ts)`（228） |
| `clock.realtime_resolution_nanos` | `realtime_resolution_nanos() -> Option<Int>` | `clock` | `clock_getres(CLOCK_REALTIME = 0, &ts)`（229） |
| `clock.monotonic_resolution_nanos` | `monotonic_resolution_nanos() -> Option<Int>` | `clock` | `clock_getres(CLOCK_MONOTONIC = 1, &ts)`（229） |

### 契約と境界検査

- **`unix_nanos()`**:
  - `timespec`（16 バイト、8 バイト整列。`tv_sec` オフセット 0、`tv_nsec` オフセット 8）を 0 初期化して `clock_gettime(0, ts)` を呼び、戻る前に必ず解放する。
  - 取得失敗（戻り値 != 0）、負の秒（`sec < 0`）、ナノ秒の範囲外（`nsec < 0 || nsec >= 1_000_000_000`）、または符号付き 64 ビット `Int` の上限（`9_223_372_036_854_775_807`、2262-04-11 23:47:16.854775807 UTC）を超える場合は `None` を返す。推測値や 0 で成功させない。
  - 既存の `monotonic_nanos()` と同じ `Option<Int>`（ナノ秒の単一整数）に揃える。`hourglass.ntptime`（1970〜2100 年）および `hourglass.hostclock`（`drift_ppb`・`discontinuity`）と単位・型が一致し、換算の取り違えを防ぐ。
  - 既存の `unix_seconds()` の挙動と範囲（`0..=253402300799`）は変えない。
- **`realtime_resolution_nanos()` / `monotonic_resolution_nanos()`**:
  - `clock_getres(0 または 1, ts)` が返した `timespec` をナノ秒へ換算して返す。
  - 取得失敗、負値、0 以下（分解能 0 は不正）、または `Int` の上限を超える場合は `None` を返す。
  - `hourglass.supply` の量子化誤差および `hourglass.hostclock.oscillator_assumption_holds` の `resolution_ns` 引数に用いる。
- **評価器の許可表（`src/ir_eval/call.rs`）**:
  - `SYS_CLOCK_GETTIME`（228）は既に `CLOCK_REALTIME (0)`・`CLOCK_MONOTONIC (1)`、16 バイト生存領域、未使用引数 0 で許可済みのため、`unix_nanos()` による追加許可は不要。
  - `SYS_CLOCK_GETRES`（229）を `SYS_CLOCK_GETTIME` と同一の制約（`a[0]` は `0` または `1`、`a[1]` は 16 バイト生存領域、`a[2..]` は `0`）で追加し、評価器とネイティブの双方で `std.os.clock` の共通 Sigil 実装を動かす。

## 決定 2 — 時計補正の入口と権限の分離

[ADR 0074](0074-hourglass-time.md) 決定 2・5 に従い、ホスト壁時計の補正は「既定では行わない（`no_adjust_by_default`）」「補正の権限は待ち受けプロセスとは別の補正主体に限る」「step は稼働前のみ、稼働中は slew のみで後退させない」を、**言語の効果・OS プロセス権限・評価器の許可表**の 3 層で強制する。

### 2-1. 効果カテゴリの分離（`clock_adjust` の新設）

[ADR 0004](0004-effects.md)（および ADR 0005 のカテゴリ追加手続き）に従い、サーバー専用の新しい効果カテゴリ **`clock_adjust`** を `EffectTable::standard()` に追加する。

| カテゴリ | 意味 | 使える出力先 |
|---|---|---|
| `clock_adjust` | ホストの壁時計を設定・補正する | サーバー（`Targets::SERVER`）のみ |

- **既存の `clock` と階層化しない理由**: `src/effects.rs` の階層規則では `.` で区切られた下位カテゴリは上位カテゴリに含まれる。もし `clock.adjust` と命名すると、既存の `effects clock`（現在時刻を読む・待つ、`Targets::HOSTED`）を書いている待ち受けプロセス（`ntpd`・`ntsd`・`ntsked`・`sigix`・`web.sigil` 等）すべてが時計補正を包含してしまい、既存互換性を壊さずに分離できない。独立した `clock_adjust` とすることで、既存の `effects clock` の意味を一切変えず、`effects clock` だけを持つモジュールからの補正 API 呼び出しをコンパイルエラーで確実に阻止できる。
- 人間は各バイナリの入口（`main`）の `effects` 節を見るだけで、ホスト時計を書き換えうる主体と、読むだけの待ち受け主体を区別できる。

### 2-2. 公開 API（`std.os.clock` の補正入口）

生の `adjtimex` 構造体や任意のフラグ（`ADJ_SETOFFSET` 等）は公開せず、ADR 0074 決定 2 が許す 2 操作（稼働前の step と稼働中の周波数 slew）だけに絞った型付き入口を公開する。

```sigil
pub enum ClockAdjustError {
  // CAP_SYS_TIME がない（EPERM）
  PermissionDenied,
  // 引数が範囲外またはカーネルが EINVAL を返した
  InvalidArg,
  // slew の速さが上限（±500 ppm）を超えた
  OutOfRange,
  // 評価器または未対応環境（ENOSYS 等）
  Unsupported,
  // その他の負の errno
  Other(Int),
}

pub struct ClockSlewStatus {
  // adjtimex の非負の戻り値（Linux の TIME_OK=0 .. TIME_ERROR=5）
  clock_state: Int,
  // 適用後にカーネルが報告した周波数補正（ppb）
  applied_rate_ppb: Int,
}
```

| 公開名 | シグネチャ | 効果 | 対象 syscall（Linux x86-64） |
|---|---|---|---|
| `clock.step_realtime` | `step_realtime(unix_sec: Int, nsec: Int) -> Result<Unit, ClockAdjustError>` | `clock_adjust` | `clock_settime(CLOCK_REALTIME = 0, &ts)`（227） |
| `clock.slew_realtime` | `slew_realtime(rate_ppb: Int) -> Result<ClockSlewStatus, ClockAdjustError>` | `clock_adjust` | `adjtimex(&tx)`（159） |

#### 各操作の契約と ABI 境界（Linux x86-64）

- **`clock.step_realtime(unix_sec, nsec)`**:
  - **引数検査**: `0 <= unix_sec && unix_sec <= 253402300799`（既存の `unix_seconds()` と同じ有効範囲）かつ `0 <= nsec && nsec < 1_000_000_000`。範囲外は syscall を発行せず `Err(ClockAdjustError.InvalidArg)` を返す。
  - **syscall**: `timespec`（16 バイト、`tv_sec` オフセット 0、`tv_nsec` オフセット 8）を設定し、`clock_settime(0, ts)`（syscall 227）を発行する。終了前に必ず解放する。
  - **運用契約**: 稼働前（`PreService`）の初期補正に限定する。稼働中（`InService`）の呼び出しは禁止（補正主体の状態機械と起動側 `sigil-orchestra` の段分けで強制する）。
- **`clock.slew_realtime(rate_ppb)`**:
  - **引数検査**: `-500_000 <= rate_ppb && rate_ppb <= 500_000`（±500 ppm 以内）。範囲外は syscall を発行せず `Err(ClockAdjustError.OutOfRange)` を返す。これにより壁時計の進み（$1 + \text{rate\_ppb} / 10^9 \ge 0.9995 > 0$）が常に正となり、slew による壁時計の後退を入口で防ぐ。`rate_ppb == 0` は周波数補正の解除（通常速度へ戻す）。
  - **syscall**: Linux x86-64 `struct timex`（208 バイト、8 バイト整列）を 0 初期化し、`modes`（オフセット 0、32 ビット）に `ADJ_FREQUENCY`（`0x2`）のみを設定し、`freq`（オフセット 16、64 ビット符号付き）に `rate_ppb * 65536 / 1000`（Linux の $2^{-16}$ ppm 単位。±500,000 ppb の範囲では `500_000 * 65536 = 32_768_000_000` で 64 ビットに余裕で収まる）を書き込んで `adjtimex(&tx)`（syscall 159）を発行する。`ADJ_SETOFFSET`（`0x100`）による暗黙の step や任意フラグの指定は構造上不可能とする。
  - **戻り値**: 戻り値が負なら errno を `ClockAdjustError`（`-1` (`EPERM`) → `PermissionDenied`、`-22` (`EINVAL`) → `InvalidArg`、`-38` (`ENOSYS`) → `Unsupported`、その他 → `Other(r)`）へ写す。非負なら `tx.freq` を `freq * 1000 / 65536` で ppb へ戻して `Ok(ClockSlewStatus { clock_state: r, applied_rate_ppb })` を返す。終了前に必ず 208 バイト領域を解放する。

### 2-3. 権限分離の 3 層強制

1. **コンパイル時（効果検査）**: 待ち受け・通信プロセス（`ntpd`・`ntsd`・`ntsked`・`ntsq`・`sigix` 等）は `effects` に `clock_adjust` を持たない。補正 API を呼ぶコードはコンパイルエラーで止まる。
2. **実行時（プロセスと OS 権限）**:
   - ネットワーク入力を扱う待ち受けプロセスは非特権ユーザーかつ `CAP_SYS_TIME` なしで起動する（ADR 0074 決定 2）。
   - 壁時計の補正を有効にする場合のみ、別の補正主体プロセス（単一の補正主体）を起動し、`CAP_SYS_TIME` のみを最小権限で付与する（ADR 0020）。
   - 待ち受けプロセスから補正主体へ渡すのは、認証済み・整合済みの測定結果（符号付きオフセットと稼働段階）のみとし、補正主体側でも `hourglass.hostclock.plan` による計画検査（既定無効・`Authority.Corrector`・`PreService` 以外の step 拒否・±500 ppm 上限・許容超過時は `Reacquire`）を再検証してから `step_realtime` / `slew_realtime` を呼ぶ。
3. **評価器・信頼境界（`src/ir_eval/call.rs`・ADR 0016/0018）**:
   - 評価器（`sigil run`）は開発・テスト用の実行系であり、ホスト OS のシステム時計を書き換えるべきではない。よって `SYS_CLOCK_SETTIME`（227）と `SYS_ADJTIMEX`（159）は評価器の `raw.syscall` 許可表へ**追加しない**。評価器から補正 API が呼ばれた場合は実行せず `Err(ClockAdjustError.Unsupported)` を返す（または未許可 syscall として拒否されることを負のテストで検証する）。
   - ネイティブ出力（Linux x86-64）でのみ OS へ発行し、`std.os.clock` の `unchecked` 節に領域サイズ（16 バイト／208 バイト）・ゼロ初期化・解放・範囲検査の前提を明記して、[ADR 0018](0018-p1-scope.md) 判断 2 の信頼基盤レビューの対象とする。

## 決定 3 — 実機での発振器誤差上限の確認と step・slew 実機確認の合格基準

### 3-1. `std.os.clock` を使った自己測定試験（基準 A：OS 境界の健全性と相対整合性）

標準ライブラリの実装 PR（レーン D2）および hourglass-time 側で、`std.os.clock` を使った測定試験を追加する。

- **試験手順**:
  1. `clock.realtime_resolution_nanos()` と `clock.monotonic_resolution_nanos()` を取得する。
  2. `clock.unix_nanos()` と `clock.monotonic_nanos()` を対で読み（`w0`, `m0`）、一定の観測窓 $T$（既定 5 秒以上）を待った後、再び対で読む（`w1`, `m1`）。
  3. 経過時間 `wall_dt = w1 - w0`、`mono_dt = m1 - m0` から相対ドリフト `drift_ppb = (wall_dt - mono_dt) * 10^9 / mono_dt`（桁あふれ回避は `hourglass.hostclock.drift_ppb` と同等）と分解能由来の不確かさ `uncertainty_ppb = ceil(resolution_ns * 10^9 / mono_dt)` を計算する。
- **合格条件（基準 A）**:
  1. `unix_nanos()`・`monotonic_nanos()`・両分解能取得がいずれも `Some` を返すこと。
  2. `realtime_resolution_nanos() <= 1_000_000`（1 ms 以下）かつ `monotonic_resolution_nanos() <= 1_000_000`（1 ms 以下）であること、および複数回の読み取りで `unix_nanos() % 1_000_000_000 != 0` が観測され、秒単位量子化でないこと。
  3. `mono_dt > 0`（単調時計が正に進むこと）かつ壁時計に不連続（外部 step 等）がないこと。
  4. `abs(drift_ppb) + uncertainty_ppb <= 500_000`（500 ppm 以下、`oscillator_assumption_holds` が真）であること。

#### この試験（基準 A）が測るもの・測らないもの

- **測るもの**:
  - 実機 OS から `std.os.clock` を通じてサブ秒精度の壁時計・単調時計および分解能が取得できること。
  - 観測窓の間、単調時計が後退せず、壁時計と単調時計の速さの差（カーネルの `adjtimex` による slew 量を含む相対差）が分解能の不確かさを含めて 500 ppm 以内に収まっていること。
  - 秒単位への切り捨てや不連続な飛びが発生していないこと。
- **測らないもの**:
  - **水晶発振器そのものの絶対周波数誤差（UTC に対する真のドリフト）**。Linux では `CLOCK_REALTIME` と `CLOCK_MONOTONIC` が同一のハードウェアクロックソース（TSC・HPET 等）を共有するため、発振器自体が UTC に対して 500 ppm を超えて狂っていても両者の相対差はほぼ 0 となり検出できない（`sigil-hourglass-time/tools/host_clock_check.py` の注記と同じ）。
  - コンテナ環境におけるホスト側の時刻同期デーモン（`chronyd`・`systemd-timesyncd` 等）による補正の影響の分離。
  - 長時間の温度変化・仮想マシン移行・サスペンド復帰に伴うドリフト変動。

### 3-2. 発振器誤差上限（500 ppm 仮定）の絶対確認（基準 B：実機運用・段 5 の合格基準）

[ADR 0074](0074-hourglass-time.md) 決定 1 のホールドオーバー（15 分間で 500 ppm × 900 秒 = 450 ms 以内）を有効にする実機では、基準 A に加えて次の基準 B を満たすことを確認する。

- **手順**: ホストの時計補正を無効にした状態（free-running、または適用済み slew 量を差し引いて記録できる状態）で、信頼済み外部基準源（NTS 認証済み NTP サーバーまたは独立した基準時計）に対し、観測窓 $T \ge 900$ 秒（15 分、ホールドオーバー上限と同じ長さ）にわたって開始時と終了時のオフセット差 $\Delta\text{offset}$ を測る。
- **各端点の誤差上界と合格条件（基準 B）**:
  - 開始時（`err_start_ns`）および終了時（`err_end_ns`）の各端点の誤差上界には、**往復遅延の半分（片道遅延が非負で測定自体が有効な場合のみ）**・**ローカル時計の分解能**に加えて、**[ADR 0074](0074-hourglass-time.md) 決定 4 が要求する参照時刻源から受け継いだ誤差（NTP 応答の `root delay / 2 + root dispersion`、または独立した基準時計の保証誤差上界）**を必ず含める。参照時計の誤差変動がローカルの発振器ドリフトを相殺して 500 ppm 超の発振器が誤って合格することを防ぐためである。
  - **上界が不明な場合の不合格（fail-closed）**: 参照時刻源の誤差上界が不明（未同期応答、`root delay`・`root dispersion` 等が取得できない・保証できない場合）、または片道遅延が非負でない・測定自体が無効な場合は、基準 B を**合格させない**。
  - 上記すべてが有効に定まったうえで、保守的上界 `(abs(delta_offset_ns) + err_start_ns + err_end_ns) * 10^9 / T_ns <= 500_000`（500 ppm 以下）を満たすことを合格条件とする。
- **確認できない環境の扱い（fail-closed）**: コンテナや共有仮想マシンなどホストの発振器誤差上限を独立に確認できない環境では、基準 A のみでは水晶の絶対誤差を保証しない。ADR 0074 決定 1 に従い「発振器誤差の上限が不明」としてホールドオーバーを行わず、取得途絶時は即時に `未同期` とする。

### 3-3. step・slew の実機確認の合格基準

- **非特権環境（CI・通常実行、必須）**:
  - `CAP_SYS_TIME` を持たないプロセスから `clock.step_realtime`・`clock.slew_realtime` を呼ぶと、引数検査を通過する正当な値に対して `Err(ClockAdjustError.PermissionDenied)` が返ること。
  - 範囲外の引数（`nsec >= 1_000_000_000`、負の `unix_sec`、`|rate_ppb| > 500_000`）は syscall を発行せず `InvalidArg` / `OutOfRange` で拒否されること。
  - `effects clock_adjust` を持たない関数からの呼び出しがコンパイルエラーで止まること。
- **隔離された特権環境（使い捨て VM・試験専用ホスト、またはそれらの内部のコンテナ。段 4 完了・段 5 の実機確認）**:
  - **共有ホスト上の通常コンテナの除外**: Linux の [`time_namespaces(7)`](https://man7.org/linux/man-pages/man7/time_namespaces.7.html) は `CLOCK_REALTIME` を仮想化しないため、`CAP_SYS_TIME` を持つ通常のコンテナで `clock_settime`・`adjtimex` を実行すると、コンテナ内だけでなくホストおよび同一ホスト上の他コンテナの壁時計も変更される。したがって、共有ホスト上のコンテナ（専用コンテナを含む）は VM と同等の隔離環境として認めず、時計変更試験は**使い捨て VM・試験専用ホスト、またはそれらの内部のコンテナに限定する**。
  - `PreService` で `clock.step_realtime` が成功し、直後の `clock.unix_nanos()` に反映されること。
  - `InService` で `clock.slew_realtime(rate_ppb)` が ±500 ppm の範囲内で成功し、`ClockSlewStatus.applied_rate_ppb` が期待値に一致すること、`slew_realtime(0)` で解除できること、および slew 中に `clock.unix_nanos()` が後退しないこと。

## 決定 4 — しきい値初版値（正式判定済み）と判定の記録

`hourglass/hostclock.sigil` に置いた補正計画のしきい値初版値は、2026-12-02 17:57 JST の typesafe-ai 正式判定（`jev-1.13.0`、`adopt_as_first_version`、確率 `0.98`／`0.02`、confidence `0.96`、接戦ではないため抽選なし。[Issue #814 コメント 7340164437](https://github.com/goodnasubi/sigil/issues/814#issuecomment-7340164437)）により確定した。次の値を初版値として本 ADR に記録し、実装の既定値とする。実機確認は別 Issue のフォローアップで検証し、必要なら改訂する。

| 項目 | フィールド（`hostclock.Policy`） | 初版値（正式判定済み） | 根拠 |
|---|---|---|---|
| step しきい値 | `step_threshold_ns` | **128 ms**（`128_000_000` ns） | ntpd（RFC 5905）の既定 step しきい値に倣う。ADR 0074 決定 4 の警告（100 ms）をわずかに超え、供給停止（500 ms）より十分手前で稼働前の初期補正と稼働中の `Reacquire` を切り分ける |
| slew 速度上限 | `max_slew_ppb` | **500 ppm**（`500_000` ppb） | Linux `adjtimex` の標準最大周波数補正範囲かつ ADR 0074 補足のホールドオーバー仮定（500 ppm）と一致。進みが常に $1 \pm 0.0005 > 0$ となり壁時計が後退しない |
| slew 解消目標 | `slew_window_ns` | **64 秒**（`64_000_000_000` ns） | ADR 0074 決定 2 の最小ポーリング間隔（64 秒）と一致させ、次の測定までに小さなずれ（飽和点 $64\text{ s} \times 500\text{ ppm} = 32\text{ ms}$ 以下）を収束させる。32 ms〜128 ms 未満のずれは上限 500 ppm で徐々に解消する（最大 128 ms でも約 256 秒で収束） |

- `policy_ok` の妥当範囲（`step_threshold_ns > 0`、`0 < slew_window_ns <= 3600 秒`、`0 <= max_slew_ppb <= 500_000`）は維持する。

### 正式判定の記録

- **しきい値初版値（確定済み）**: 見張りが typesafe-ai（`jev-1.13.0`、2026-12-02 17:57 JST）で正式判定を実施し、`adopt_as_first_version`（確率 `0.98`／`0.02`、confidence `0.96`）が選ばれた。入出力は `goals/sigil-development/hidden_files/typesafe-hourglass-threshold-first-values-20261202-{input,output}.json` に保存されている。
- **付随設計点 `adjust_effect`・`eval_adjust`（確定済み）**: 見張りが typesafe-ai（`jev-1.13.0`、2026-12-02）で 2 問とも正式判定を実施し、`adjust_effect` は `separate_clock_adjust`（確率 `0.99`／`0.01`／`0.0`、confidence `0.98`）、`eval_adjust` は `deny_in_eval`（確率 `0.99`／`0.01`、confidence `0.98`）が選ばれた。いずれも決定 2 の仕様案（独立した `clock_adjust`、評価器許可表へ追加せずネイティブのみ）と一致しており、決定 2 の改訂は不要。入出力はそれぞれ `typesafe-hourglass-adjust-effect-20261202-{input,output}.json`・`typesafe-hourglass-eval-adjust-20261202-{input,output}.json` に保存されている。

#### 判定結果の記録

| 問い | 採用案 | 判定結果 | 確率 | confidence | 備考 |
|---|---|---|---:|---:|---|
| しきい値初版値 | `adopt_as_first_version`（step 128 ms・slew 上限 500 ppm・解消目標 64 秒） | **確定（2026-12-02 17:57 JST）** | 0.98 | 0.96 | 次点 `0.02`。入出力は `typesafe-hourglass-threshold-first-values-20261202-{input,output}.json` |
| `adjust_effect` 補正の効果分離 | `separate_clock_adjust`（既存の `clock` と独立した `clock_adjust`、server のみ） | **確定（2026-12-02）** | 0.99 | 0.98 | `separate_clock_adjust` `0.99`／`sub_effect_clock_adjust` `0.01`／`reuse_clock` `0.0`。入出力は `typesafe-hourglass-adjust-effect-20261202-{input,output}.json` |
| `eval_adjust` 評価器での補正 syscall | `deny_in_eval`（評価器許可表へ追加せずネイティブのみ発行） | **確定（2026-12-02）** | 0.99 | 0.98 | `deny_in_eval` `0.99`／`allow_in_eval` `0.01`。入出力は `typesafe-hourglass-eval-adjust-20261202-{input,output}.json` |

<details>
<summary>付随設計点の typesafe-ai 判定入力 JSON（2026-12-02 実施分）</summary>

```json
{
  "model": "jev-1.13.0",
  "state": "評価軸を固定する。ADR 0001・0005・0027 に従い、AI が実装し人間が仕様をレビューできる明示的な型付き契約、安全な既定値、既存標準との相互運用、最小の効果と信頼基盤、小さく独立検証できる段を優先する。ADR 0020 の最小権限、ADR 0004 の効果の完全一致検査と既存互換性、ADR 0074（hourglass-time）の決定 1〜6（既定は補正しない、補正権限は待ち受けプロセスと別の補正主体に限る、step は稼働前のみ、稼働中は slew のみで後退させない、誤差上限 500 ms 以下だけ供給、警告 100 ms、最小ポーリング間隔 64 秒、発振器誤差仮定 500 ppm）を前提とする。しきい値初版値（step 128 ms・slew 上限 500 ppm・解消目標 64 秒）は 2026-12-02 17:57 JST の正式判定（adopt_as_first_version、confidence 0.96）で確定済みであり、以下は Issue #814（ADR 0075）に付随する設計点に限る。",
  "questions": {
    "adjust_effect": {
      "type": "choice",
      "criteria": {
        "separate_clock_adjust": "既存の clock（読み取り・待機、hosted）は変えず、独立したサーバー専用効果 clock_adjust を新設する。待ち受けプロセスが持つ effects clock には含まれず、補正呼び出しをコンパイル時に拒否できる。",
        "sub_effect_clock_adjust": "clock.read と clock.adjust に階層分割し、既存コードの effects clock をすべて clock.read へ書き換える。",
        "reuse_clock": "新しい効果を増やさず、既存の clock 効果のまま補正 API を公開し、権限分離は OS の CAP_SYS_TIME だけに委ねる。"
      }
    },
    "eval_adjust": {
      "type": "choice",
      "criteria": {
        "deny_in_eval": "clock_settime (227) と adjtimex (159) は評価器の raw.syscall 許可表に追加せず、評価器では Unsupported で拒否し、ネイティブ出力（Linux x86-64）でのみ OS へ発行する。",
        "allow_in_eval": "評価器の許可表にも clock_settime と adjtimex を追加し、sigil run からもホスト時計を変更できるようにする。"
      }
    }
  }
}
```

</details>

<details>
<summary>付随設計点の typesafe-ai 判定応答 JSON（2026-12-02 確定）</summary>

```json
{
  "model": "jev-1.13.0",
  "answers": {
    "adjust_effect": {
      "type": "choice",
      "choice": "separate_clock_adjust",
      "confidence": 0.98,
      "probabilities": {
        "separate_clock_adjust": 0.99,
        "sub_effect_clock_adjust": 0.01,
        "reuse_clock": 0.0
      }
    },
    "eval_adjust": {
      "type": "choice",
      "choice": "deny_in_eval",
      "confidence": 0.98,
      "probabilities": {
        "deny_in_eval": 0.99,
        "allow_in_eval": 0.01
      }
    }
  }
}
```

</details>

## 脅威と対策（G1）

[ADR 0020](0020-p1-security-addendum.md) の G1 に従い、本 ADR が追加する OS 境界の脅威と対策を整理する。

| 観点 | 対象 | 脅威 | 対策（決定） |
|---|---|---|---|
| 権限 | 待ち受けプロセスからの時計改ざん | ネットワーク入力を処理するプロセスが侵害され、壁時計を巻き戻して期限切れのトークン・証明書を通す | 補正 API に独立効果 `clock_adjust` を要求しコンパイル時に分離する。さらに実行時は別プロセスとし待ち受け側に `CAP_SYS_TIME` を与えない（決定 2） |
| 入力 | `slew_realtime` の速度指定 | 極端な負の速度や `ADJ_SETOFFSET` により稼働中の壁時計が後退・飛躍する | `modes` を `ADJ_FREQUENCY` に固定し、`rate_ppb` を ±500,000 ppb に制限して入口で範囲外を拒否する（決定 2） |
| 入力 | `step_realtime` の時刻指定 | 負の時刻や 64 ビット超過・不正なナノ秒によるカーネル異常・期限計算の桁あふれ | `0..=253402300799` 秒・`0..=999_999_999` ナノ秒を入口で検証し、範囲外は syscall を発行せず `InvalidArg` を返す（決定 2） |
| 実行系 | 開発・試験時の意図しない時計変更 | `sigil run`（評価器）の試験や共有ホスト上の通常コンテナでの `CAP_SYS_TIME` 試験が、ホストや他コンテナの壁時計を書き換える | `clock_settime`・`adjtimex` を評価器許可表へ追加せず `Unsupported` とし（決定 2-3）、特権時計変更試験は使い捨て VM・試験専用ホスト（またはそれらの内部のコンテナ）に限定する（決定 3-3） |
| 検証 | 発振器誤差の過信 | コンテナでの相対比較や、参照時刻源の誤差を含めない測定だけを根拠に水晶誤差 ≤ 500 ppm と誤認し、ホールドオーバーで 500 ms 超過を見逃す | 基準 A（相対整合性）と基準 B（外部基準に対する絶対ドリフト、参照源の `root delay / 2 + root dispersion` 等を含み不明時は不合格）を明確に分け、確認できない環境ではホールドオーバーを無効にする（決定 3） |

## 実装への引き継ぎ（レーン D2、別 Issue）

本 ADR のマージ後、標準ライブラリ実装の別 Issue（レーン D2）で次の順に実装する（本 ADR のマージまで着手しない）。

1. **効果と評価器許可表**: `src/effects.rs` への `clock_adjust`（`Targets::SERVER`）追加、`src/ir_eval/call.rs` への `SYS_CLOCK_GETRES`（229）追加と `SYS_CLOCK_SETTIME`・`SYS_ADJTIMEX` 未許可の負テスト（`tests/raw_syscall_table.rs`）。
2. **標準ライブラリ API（`src/stdlib/os_clock.sigil`・`src/stdlib.rs`・`src/lower/`）**: `unix_nanos`、`realtime_resolution_nanos`、`monotonic_resolution_nanos`、`step_realtime`、`slew_realtime`、`ClockAdjustError`、`ClockSlewStatus` の追加と信頼基盤レビュー（ADR 0018 判断 2）。
3. **試験**: 基準 A の自己測定試験、非特権拒否（`PermissionDenied`）・範囲外拒否（`InvalidArg` / `OutOfRange`）・評価器拒否（`Unsupported`）・効果不足のコンパイルエラー試験。
