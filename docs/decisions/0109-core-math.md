# 0109: 基礎数学関数を標準ライブラリへ入れる（`std.core.math`）

- **状態**: 提案（[Issue #1418](https://github.com/goodnasubi/sigil/issues/1418)。レビューは Codex Cloud。typesafe-ai 正式判定は未実施（下の「判定の記録」）。実装は後続の段）
- **日付**: 2027-01-03（JST）
- **対象**: [Issue #1418](https://github.com/goodnasubi/sigil/issues/1418)、レーン E（本 ADR）。実装はレーン D2
- **置き換え・補足の対象**: [ADR 0013](0013-termination-stdlib-and-function-values.md) 決定 2（標準ライブラリの一覧）を補足する。[ADR 0095](0095-p3-scope.md) 決定 1 が別の ADR に送った数値計算部品のうち、基礎数学関数の部分を本 ADR が決める（テンソル・自動微分・SIMD／GPU は未決のまま）
- **関連**: [ADR 0011](0011-type-system-scope.md)（`Float` は IEEE 754 binary64。**変えない**）、[ADR 0014](0014-core-and-os-split.md)（核の層）、[ADR 0106](0106-float-ops-stage0b.md)（`Float` 操作。同じ形式）

## 背景

`Float` の標準の操作は丸め・大小・絶対値・文字列化・読み取り（ADR 0106、`src/stdlib/core_float_ops.sigil`）と `to_bits`・`from_bits` などで、三角関数・平方根・冪・指数・対数と定数はない。アニメーション・CAD・音作り・数値計算の作例がどれも必要とする。

所有者は 2027-01-03 に、次を前提として承認した（[Issue #1418](https://github.com/goodnasubi/sigil/issues/1418)）。

- 別リポジトリではなく本体の stdlib に入れる。
- ホストの libm を呼ばず、Sigil で実装する（libm の結果はプラットフォームで違い得る。実行環境なしの出力先には libm がない）。
- 範囲は `sin`・`cos`・`tan`・`asin`・`acos`・`atan`・`atan2`・`sqrt`・`pow`・`exp`・`log` と定数 `pi`・`e`・`tau`。

実装に関わる現状（main `4413a58`）: `Float` のリテラルは 10 進だけで指数表記がない。`sigil spec --std` は埋め込みの関数の `intent` と事後条件を表示する。

## 決定

### 決定 1: 範囲と、将来の別ライブラリとの境界

範囲は上の 11 関数と 3 定数。`std.core.math` に置くのは「`Float` を 1〜2 個受けて `Float` を返す初等関数と定数」で、効果は `none`。

- **`std.core.math` に後から足せるが、本 ADR では足さない**: 双曲線関数、`cbrt`・`hypot`・`log2`・`log10`・`log1p`・`expm1`。足すときは別の ADR。
- **将来の別ライブラリの候補（核の stdlib に入れない）**: 行列・テンソル、統計、FFT、複素数、乱数分布、自動微分。コンテナ型・状態・用途ごとの型を持つものはこちら。

### 決定 2: 置き場所

新しい埋め込みモジュール **`std.core.math`**（`src/stdlib/core_math.sigil`）。

- 採らない案: `std.core.float_ops` の拡張。利用者から見える形は同じだが、係数と `2/pi` の表を持つ大きな実装が丸め・文字列化に混ざり、差分のレビューがしにくい。
- `core_float_ops` と同じく普通の Sigil の関数で書き、lowering が呼び出しに直す（新しい組み込みを足さない）。利用者の `use` は不要（暗黙に結ぶ）。

### 決定 3: 利用者向けの名前

ADR 0106 と同じメソッド形だけにする（同じ意図の書き方を 1 つにする）。定数は `Int.min_value()` と同じ型の関数。

| 呼び方 | シグネチャ | 備考 |
| --- | --- | --- |
| `x.sin()` `x.cos()` `x.tan()` | `(self: Float) -> Float` | 弧度 |
| `x.asin()` `x.acos()` `x.atan()` | `(self: Float) -> Float` | 弧度を返す |
| `y.atan2(x)` | `(self: Float, x: Float) -> Float` | 受け手が y |
| `x.sqrt()` `x.exp()` `x.log()` | `(self: Float) -> Float` | `log` は自然対数 |
| `x.pow(y)` | `(self: Float, y: Float) -> Float` | |
| `Float.pi()` `Float.e()` `Float.tau()` | `() -> Float` | `0x400921fb54442d18`、`0x4005bf0a8b145769`、`0x401921fb54442d18` |

### 決定 4: 定義域外・NaN・無限大・負のゼロ

**IEEE 754 のとおり値で返す。停止も `Result` もない。** `Float` の演算は停止せず NaN・無限大を持つ（ADR 0011）。`min`・`max` などの `Float -> Float` の操作も NaN を伝える（ADR 0106）。`Result`・`Option` を使うのは `parse_float`・`to_int` のように戻り値の型が失敗を表せない場合だけ。

| 関数 | 入力 → 結果 |
| --- | --- |
| 共通 | NaN の入力は NaN（下の `pow` の 2 つは例外）。NaN の符号・ペイロードは保証しない |
| `sin` `tan` | ±0 → 同じ符号の 0。±∞ → NaN |
| `cos` | ±0 → 1。±∞ → NaN |
| `asin` | ±0 → 同じ符号の 0。\|x\| > 1 → NaN |
| `acos` | 1 → +0。\|x\| > 1 → NaN |
| `atan` | ±0 → 同じ符号の 0。±∞ → ±pi/2 |
| `atan2` | `y = ±0`: x が +0 か正なら ±0、-0 か負なら ±pi。`y ≠ 0, x = ±0` は ±pi/2。無限大の組は ±pi/4・±3pi/4・±pi/2・±0・±pi（IEEE 754 の `atan2`）。符号は y に従う |
| `sqrt` | ±0 → 同じ符号の 0。負 → NaN。+∞ → +∞ |
| `exp` | 大きすぎる → +∞。小さすぎる → 非正規数か +0。-∞ → +0 |
| `log` | ±0 → -∞。負（-∞ を含む）→ NaN。+∞ → +∞。1 → +0 |
| `pow` | IEEE 754・C の `pow` と同じ: `pow(x, ±0) = 1` と `pow(+1, y) = 1` は NaN でも 1。`pow(-1, ±∞) = 1`。負の有限の底と整数でない指数は NaN。負のゼロ・無限大の場合は msun の `e_pow.c` の一覧のとおり |

- `pow` の NaN の扱いは ADR 0106 の `min`・`max`（欠損を消さない）と違う。AI が書き慣れた規約（IEEE 754・C・Rust の `powf`）に合わせる。JS の `Math.pow(1, NaN)`（NaN）とは違うが、Sigil は全出力先で上の値を返す。

### 決定 5: 誤差上限の宣言の形

誤差は「参照値（真値を最近接偶数丸めした `Float`）と結果の差の ULP 数」で定義する。

| 関数 | 上限（ULP） |
| --- | --- |
| `sqrt` と定数 | 0（正しく丸める） |
| `sin` `cos` `tan` `asin` `acos` `atan` `exp` `log` | 1 |
| `atan2` `pow` | 2 |

- **書く場所**: 各関数の `intent`（`sigil spec --std` で人間が読める）と本 ADR。
- **`ensures`**: 厳密に成り立ち、実行時に検査できる性質だけを書く。`sin`・`cos` は `result != result || (result >= -1.0 && result <= 1.0)`、`sqrt`・`exp` は `result != result || result >= 0.0`。他は `none`。誤差上限は参照値がないと式にできないので `ensures` に書かない。
- **保証の強さ**: 固定した試験の入力で確かめた上限であり、全入力の証明ではない。`intent` と文書にもそう書く。元にする実装の記述は `exp`・`log` が「1 ULP 未満」、`sin`・`cos`・`tan`・`pow` が「ほぼ正しい丸め」（nearly rounded。数値なし）で、残りに ULP の数値の記述は確認していない。
- 実装中に上限を超える入力が見つかったら、実装を止めて本 ADR の修正 PR を出す（AGENTS.md「ADR」）。

### 決定 6: 実装方針

fdlibm／FreeBSD msun 系の方式（Rust の `libm` 0.2.16 に移植されているもの）を Sigil に書き直す。

| 対象 | 方式 |
| --- | --- |
| `sqrt` | 整数演算で 1 ビットずつ開平し、剰余で丸める |
| `exp` `log` | 引数を `2^k` と小区間に分け、多項式・有理式で近似 |
| `pow` | `log2` を上位・下位の 2 語で求め、`y` を掛けてから `2^z`（`e_pow.c`） |
| `sin` `cos` `tan` | `[-pi/4, pi/4]` の核の多項式。引数縮小は、中くらいの大きさは分割した `pi/2` を引く方式（Cody–Waite）、大きい値は `2/pi` のビット表を使う方式（Payne–Hanek。`e_rem_pio2.c`・`k_rem_pio2.c`） |
| `asin` `acos` `atan` `atan2` | 区間ごとの有理式・多項式。`asin`・`acos` は `sqrt` を使う |

- 引数縮小は有限の全範囲で行う（大きな引数でも上限を変えない）。
- 係数と定数は `Float.from_bits` で書き、ビット列を固定する。
- 表引き中心の方式（Arm／musl の新しい版）は表が大きいので採らない。独自の近似は誤差の根拠を一から作ることになるので採らない。
- **出力先の一致**: 使う演算は `Float` の `+ - * /`（1 演算ごとに最近接偶数丸め）と整数・ビット演算だけ。積和の融合（FMA）、拡張精度、非正規数のゼロ化を前提にしない。NaN を除き、全出力先で結果のビット列が一致することを試験で固定する。
- **ライセンス**: 移植元の Sun Microsystems の表示（この表示を残す条件で自由に利用できる）を `core_math.sigil` のコメントに残す。依存クレートは足さない。

### 決定 7: テストの基準値

- **参照値**: 任意精度の計算（200 ビット以上）で真値を求めて最近接偶数丸めし、入力と参照値の組をビット列（16 進）で試験ファイルに固定する。生成スクリプトを `scripts/` に置く（生成にだけ使う Python の任意精度ライブラリが要る。CI と処理系の依存は増えない）。ホストの libm は参照にしない。
- **境界の固定**: 定義域の端と隣の値、±0、±∞、NaN、最小の非正規数と正規数、最大値、`pi/4`・`pi/2`・`pi` の倍数の近く、`exp` のあふれ・下あふれの境目、大きな引数（`1e22`、`2^1023` 付近、引数縮小が難しい既知の値 `6381956970095103 * 2^797`）。加えて固定種の乱数。
- **一致の確認**: 同じ入力を評価器・ネイティブ・`--emit js`・`--emit wasm` で実行し、(a) 参照値との ULP 差が上限以内、(b) 出力先どうしのビット一致（NaN は NaN どうし）を確かめる。入力は `from_bits` で渡し、10 進の読み取りを挟まない。

### 決定 8: 実装 PR の分割

| 段 | backlog-id | 内容 | レーン | 依存 |
| --- | --- | --- | --- | --- |
| M1 | `sigil-math-m1-base` | `std.core.math` の新設と結合、`pi`・`e`・`tau`、`sqrt`、組み込み表と索引、4 出力先の ULP 試験の土台と参照値の生成スクリプト、検査時間の増え方の実測 | D2 | 本 ADR |
| M2 | `sigil-math-m2-exp-log` | `exp`・`log` | D2 | M1 |
| M3 | `sigil-math-m3-pow` | `pow` | D2 | M2 |
| M4 | `sigil-math-m4-trig` | `sin`・`cos`・`tan` と引数縮小 | D2 | M1 |
| M5 | `sigil-math-m5-inverse-trig` | `asin`・`acos`・`atan`・`atan2` | D2 | M1 |
| M6 | `sigil-math-m6-docs` | レシピ、`llms.txt`・`llms-full.txt`、[不足部品の棚卸し](../stdlib-gaps-inventory.md) の更新 | E | M2〜M5 |

- 同じレーンは 1 本ずつなので、D2 は M1 → M2 → M3 → M4 → M5 の順に出す。
- 各段の完了条件: 段の関数が決定 3〜5 のとおりで、決定 7 の試験が通り、`sigil spec --std` に `intent` と事後条件が出る。
- lowering（`src/lower/**`）などの付随変更は、理由を PR に書いて D2 の段に含める。
- 後続段は、この表の段名・内容・依存を Issue にし、本文末尾に `<!-- backlog-id: … -->` を入れて起票する。

## 影響

- `Float` の組み込み表に 11 のメソッドと 3 の型の関数が増える。既存の関数と意味は変わらない。
- `std.core.math` を暗黙に結ぶので、全プログラムの検査で読むモジュールが 1 つ増える（M1 で実測する）。
- 速さはホストの libm やハードウェアの命令より遅い。再現性と移植性を優先する。
- ADR 0013・0095 の状態の行と一覧には、本 ADR への参照をまだ足していない（本 ADR の PR の範囲は新規の ADR・予約行・判定の入力だけ）。

## 判定の記録

判断の手順のうち、理念に照らした検討は上の各決定のとおり。typesafe-ai の正式判定は、起草環境に `TYPESAFE_API_KEY` がないため**未実施**。問いと評価軸を [records/typesafe-adr0109-math-20270103-input.json](records/typesafe-adr0109-math-20270103-input.json) に保存した。本 ADR の決定は次の暫定案で、判定結果が違う項目はマージ前に直す。

| 問い | 暫定案 | 決定 |
| --- | --- | --- |
| `Placement` | `core_math` | 2 |
| `Naming` | `method` | 3 |
| `DomainError` | `ieee` | 4 |
| `PowNaN` | `ieee_pow` | 4 |
| `BoundDeclaration` | `intent_and_exact_ensures` | 5 |
| `Algorithm` | `msun` | 6 |
| `References` | `committed_mp` | 7 |
| `Stages` | `by_family` | 8 |
