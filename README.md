<div align="center">
  <img src="sigil-logo-mint.jpg" alt="Sigil Logo" width="220">
</div>

<p align="center"><a href="docs/en/" hreflang="en" lang="en">English overview</a>（海外の開発者・評価者向けの英語の概要）</p>

# Sigil

> **English summary** — Sigil is a general-purpose programming language designed for AI to write and maintain code while humans review only the specification. Every function declares its intent, preconditions, postconditions and effects, and the compiler rejects code whose inferred effects differ from the declared ones.
>
> Under active development (Rust toolchain); not yet a production-ready replacement for existing languages. Preview binaries (`v0.1.0-preview.1`, unsigned) for Linux x86_64, macOS and Windows x86_64 install with `curl -fsSL https://raw.githubusercontent.com/goodnasubi/sigil/v0.1.0-preview.1/install.sh | sh` (Linux and macOS) or `install.ps1` (Windows), once that Release is published; see "はじめかた" below. Or build from source: `git clone https://github.com/goodnasubi/sigil && cd sigil && cargo build --release`.
>
> Most documents in this repository are in Japanese. AI agents: start with [llms.txt](llms.txt) for a machine-readable summary (what this is, how to try it, constraints, what to read next). The Japanese text below is authoritative.


**人間に代わって AI がコーディングするための開発言語。**

Sigil（シジル）は、Java・React・Node.js に代わる言語を目指して開発する、AI 専用の汎用プログラミング言語です。コードは AI が書き、AI が保守します。人間は **仕様だけ** をレビューします。

プログラムの「約束」を、「保証」に変える言語 — Sigil。

Sigil で作るプログラムは、動き出す前に「自分は何をするか」を約束として書き出します。ファイルを読む、外部と通信する、秘密情報を扱う — ぜんぶ、最初に正直に書く。そしてコンパイラが、その約束と実際の動きが完全に一致していることを確かめます。約束は、コンパイラの確認を通った時点で保証になります。約束にないことは、プログラムにはできません。

Sigil は、AI がプログラムを作る時代のために生まれた言語です。AI がどれだけ速く、たくさん書いても、出来上がるのは保証付きのプログラムだけです。

だから、安心して AI と一緒に作れます。任せても、約束は破られない。確かめるのは、保証の一覧だけ。AI の速さを力に変える、新しい「作るワクワク」が始まります。

## 特徴

- **仕様を一級の構文で書く**: すべての関数は、意図（`intent`）、事前条件（`requires`）、事後条件（`ensures`）、効果（`effects`）を宣言します。
- **宣言と推論の完全一致**: コンパイラがコードから推論した効果と、宣言された効果が完全に一致しなければエラーになります。宣言にない効果は、プログラムには起こせません。
- **情報フローを型で追う**: 秘密情報は `Secret` 型で扱い、表示や出力に使える型とは区別します。漏れる経路は型の段階で閉じられます。
- **機械が読める仕様と診断**: `sigil spec` で仕様を、`sigil check --json` で診断を JSON で取り出せます。言語サーバー（`sigil lsp`）も同じ検査を使います。

## コード例

`examples/04-effects` から抜粋します。

```sigil
// 効果なし: 純粋な計算。
fn add_tax(price: Int, rate_percent: Int) -> Int
  intent "税込み価格を返す"
  requires price >= 0 && rate_percent >= 0
  ensures result >= price
  effects none
{
  return price + price * rate_percent / 100;
}

// 効果あり: ファイルを読み、ログを出す。
fn load_prices(path: Path) -> Result<List<Int>, IoError>
  intent "価格の一覧をファイルから読む"
  requires !path.is_empty()
  ensures none
  effects console, fs.read
{
  console.log(&"loading prices");
  let text = fs.read(&path)?;
  return Ok(text.lines().map(|line| line.parse_int().unwrap_or(0)));
}
```

`load_prices` が宣言している効果は `console` と `fs.read` だけです。本体がネットワーク通信など別の効果を起こそうとすれば、コンパイラが一致しないことを指摘します。

サンプルは [examples/](examples/) にあります（平均値、所有権、効果、並行処理、トレイト、列挙型、HTTP サーバー、PostgreSQL クライアント、ブラウザ向け JS 出力など）。

## はじめかた

入れ方は 2 通りです。試すだけなら配布版（プレビュー）が早く、Rust は要りません。

### 配布版で入れる（プレビュー `v0.1.0-preview.1`）

> **プレビュー版です。** 開発中で、本番での利用は想定していません。配布物は未署名です。導入スクリプトは GitHub の Release（`v0.1.0-preview.1`）から取得するので、その Release の公開後に使えます。

| 環境 | 配布物 |
|---|---|
| Linux x86_64 | `sigil-x86_64-unknown-linux-musl.tar.gz`（静的リンク） |
| macOS Apple Silicon | `sigil-aarch64-apple-darwin.tar.gz` |
| macOS Intel | `sigil-x86_64-apple-darwin.tar.gz`（クロスビルド。実機での動作は未確認） |
| Windows x86_64 | `sigil-x86_64-pc-windows-msvc.zip` |

macOS と Windows で使える機能は Linux より狭いです（下の「対応OS」）。

Linux・macOS:

```bash
curl -fsSL https://raw.githubusercontent.com/goodnasubi/sigil/v0.1.0-preview.1/install.sh | sh
```

Windows（PowerShell）:

```powershell
irm https://raw.githubusercontent.com/goodnasubi/sigil/v0.1.0-preview.1/install.ps1 -OutFile install.ps1
powershell -ExecutionPolicy Bypass -File .\install.ps1
```

- スクリプトは、対象の配布物と `checksums.txt` を取得し、SHA-256 が一致したときだけ `sigil` を置きます。置き場所の既定は Linux・macOS が `~/.local/bin`、Windows が `%LOCALAPPDATA%\sigil\bin` で、`SIGIL_INSTALL_DIR` で変えられます。PATH に無ければ、追加するよう表示します。
- 実行前に中身を読めます: `curl -fsSL https://raw.githubusercontent.com/goodnasubi/sigil/v0.1.0-preview.1/install.sh | less`。`SIGIL_DRY_RUN=1` を付けると、取得も配置もせず対象だけを表示します。
- スクリプトを使わない場合は、[Releases](https://github.com/goodnasubi/sigil/releases) から配布物と `checksums.txt` を直接取得し、照合してから展開してください。各配布物には GitHub の来歴証明（artifact attestation）が付いています。
- 未署名なので、ブラウザで取得した配布物を開くと、macOS や Windows が警告を出すことがあります。
- 入ったことは `sigil --version` で確かめられます。

### ソースからビルドする

処理系は Rust で書かれています。配布物の無い環境や、`main` の最新を使うときはソースからビルドします。

必要なもの:

- Rust の stable ツールチェーン（[rustup](https://rustup.rs/) で入れる。CI も stable を使います）
- C コンパイラ（`cc`）。Rust のリンクと、`sigil build` によるネイティブ出力（Linux x86-64 のみ）に使います
- Git

```bash
git clone https://github.com/goodnasubi/sigil
cd sigil
cargo build --release
# 実行ファイルは target/release/sigil。以降の例は sigil で呼べる前提なので PATH に通す
export PATH="$PWD/target/release:$PATH"
```

初回のビルドは依存クレートの取得を含めて数分かかります。

### 最初のプログラム

小さなプログラムで試せます。好きな作業用ディレクトリに `hello.sigil` を作ります。ファイル名とモジュール名は対応させます（`hello.sigil` には `module hello`）。

```sigil
module hello
  targets server
  trust none

fn greet() -> Int
  intent "挨拶として 42 を返す"
  requires none
  ensures result == 42
  effects none
{
  return 42;
}
```

`hello.sigil` を置いたディレクトリで実行します。モジュールを探す根（`--root`）の既定は現在のディレクトリで、根の外にあるファイルは扱えません。

```bash
sigil fmt hello.sigil          # 正規形に整形する
sigil check hello.sigil        # 検査する（hello.sigil: ok と表示される）
sigil run hello.sigil greet    # 実行すると 42 が表示される
sigil spec hello.sigil         # 人間がレビューする仕様を表示する
```

効果の宣言と実物の一致は `sigil check`（と `run` の前の検査）がコンパイル時に確かめます。実行時の許可は形で異なります。スクリプト実行（`sigil <ファイル> [引数]`）と `sigil repl` は、すべての効果を既定で拒否し、`--allow` で与えたものだけを許します。`sigil run` には、プロセスの起動を除いて実行時の許可の検査がまだありません（既定拒否への拡張は別の作業として予定。[ADR 0096](docs/decisions/0096-p3-1-script-run.md) の B3）。上の `greet` は効果の無い計算なので、どちらでも結果は同じです。

コマンドの一覧と使い方は、引数なしで `sigil` を実行すると表示されます。サンプルの動かし方は [examples/README.md](examples/README.md) の「実行のしかた」にあります（`examples/` の下のファイルはそのままでは実行できず、根の下へ複製して使います）。

## 対応OS（Linux・macOS・Windows）

主な対象は Linux x86_64 です。macOS と Windows は、次の範囲だけ対応しています（Issue #1353。fs・net・process などの互換層は含めません）。

| 機能 | Linux x86_64 | macOS・Windows |
|---|---|---|
| `check`・`fmt`・`spec`・`lsp` | 使える | 使える |
| `run`（純粋計算・`console.log`・`fs.read` など） | 使える | 使える |
| `run`（`std.os.*`＝OS の syscall を直接使う操作を含むもの） | 使える | **未対応**。黙って失敗せず、「このOSでは `std.os.*` は未対応」と表示して止まる（終了コード 1） |
| `run --fs-double`（影ファイル層） | 使える | macOS は影の領域の作成までで、ハンドル経由の同期・状態・ロック・パス解決など本物の syscall を要る操作は**未対応**（「未対応」の `IoError.Other` で明示的に拒否し、黙って失敗しない。macOS 実機では未検証）。Windows は**未対応**（所有者だけの権限を再現できないため、権限を緩めて続けず止まる） |
| `build`（ネイティブの実行ファイル） | 使える | **未対応**（OS別の案内つきで止まる。`--emit js` / `--emit wasm` は使える） |

- `fmt` の書き戻しは、読み込み後に対象が差し替えられていないかを照合してから行います。Unix では長さ・更新時刻・dev/inode で照合します。
  Windows など Unix 以外では、ファイル ID の照合は行わず、長さと更新時刻だけで照合します（長さも更新時刻も変えずに別のファイルへ差し替えられた場合は検知できません。
  Windows でファイル ID まで照合するかは今後の判断です）。
- Windows では、IDE のキャッシュは `%LOCALAPPDATA%\sigil\ide`（なければ `%APPDATA%`）に置きます。LSP はドライブ付きのパス（`file:///C:/...`）に対応し、
  UNC パス（`\\server\share`）は未対応です。
- CI の `portability`（ubuntu・windows・macos）で、コンパイラのビルドと、代表サンプルのスモーク（`tests/portability_smoke_1353.rs`）を毎回確かめます。
  `check`・`fmt`・`spec`・`lsp`（initialize・診断の応答・shutdown）と、純粋計算・`console.log`・`fs.read` の `run` について、終了コードと標準出力
  （改行コードと区切り文字の差は正規化）が 3 OS で同じ期待値に一致することを確認します。`std.os.*` を使う `run` と `build`（ネイティブ）は、
  Linux x86_64 以外で「未対応」の明示エラーで止まることも自動で確認します。全テストを 3 OS で回すものではありません（評価器の互換層は対象外）。
  macOS の runner は Apple Silicon（arm64）で、macOS Intel は CI の対象外です（コンパイルは A0 の実測で確認済み）。

## ステータス

言語の核（P0）は完了しています。構文解析・整形（`sigil fmt`）、型と効果と所有権の検査、仕様の表示（`sigil spec`）、SIR 評価器による実行（`sigil run`）、Cranelift によるネイティブ出力（`sigil build`）、言語サーバーが動きます。

現在は P1（サーバー向けの実用化）と、標準ライブラリを Sigil 自身で書き直して Rust 製ランタイムへの依存を無くす作業（段階3）を進めています。設計判断の記録は [docs/decisions/](docs/decisions/) の ADR にあります。

## 目標

- **AI が書き手**: 人間の書きやすさではなく、AI が意図を曖昧さなく表現でき、誤りを機械的に検出できることを優先します。
- **人間は仕様だけを見る**: 意図・事前条件・事後条件・効果をコードから取り出して人間に示し、コードがそれを満たすことを処理系が検証します。
- **フロントエンドからバックエンドまで 1 言語**: ブラウザの UI、サーバー、その間の通信を同じ言語で書きます。
- **独自の実行方式**: コンパイラと実行環境を独自に作ります。サーバー向けにはネイティブコード、ブラウザ向けには WebAssembly と JavaScript を出力する想定です。
- **Python から呼び出せる**: Sigil で書いた関数・型を Python から呼び出せるようにします。
- **Rust と同等のメモリ安全性**: 解放後の使用・ヌル参照・データ競合などのメモリ不具合を、コンパイル時に排除します。

## 長期目標

最終的には、Sigil で次のものを置き換えられるようにすることを目指します（[ADR 0005](docs/decisions/0005-long-term-goals.md)）。

| 段階 | 内容 |
|---|---|
| P0 | 言語の核（コンパイラ・検査・仕様の表示・標準ライブラリの最小部分・言語サーバー）。**完了** |
| P1 | サーバーと Docker コンテナでのリリース |
| P2 | Web フルスタックと IDE |
| P3 | Python の置き換えと Python 連携 |
| P4 | データベース・リポジトリ管理 |
| P5 | コンテナ管理 |
| P6 | OS |
| P7 | ブラウザ（P3〜P6 と並行して進められる） |

置き換えの対象は、Next.js や Spring のようなフレームワーク、Python、データベース、Git、コンテナ基盤、OS、IDE、Web ブラウザです。

各段階の進み具合と Sigil 一族の部品群の状態は、完了・使える状態・進行中・計画のみに分けて [ロードマップ](docs/roadmap/) にまとめています。一族のリポジトリの説明文・topics・ライセンス・CI の棚卸し（#1179）の残項目は [一族の棚卸しの現状表](docs/sigil-family-status-1179.md) にあります。

## 設計の柱

1. **仕様の明示**: 関数や単位ごとに、意図・前提・事後条件・効果を一級の構文として書く。
2. **機械的検証**: 型・所有権・契約・効果の検査で、誤りを実行前に検出する。
3. **決定的な表現**: 同じ意味を複数の書き方で表せないようにする（正規化可能な構文）。
4. **人間の可読性より検証可能性**: 人間が読むのは仕様であり、コード本体の読みやすさは優先しない。

詳細は [docs/DESIGN.md](docs/DESIGN.md)、安全設計の原則は [ADR 0027](docs/decisions/0027-ai-era-security-design-principles.md) を参照してください。

## 防衛・安全保障分野への提案（非公式）

政府が決めた防衛・安全保障とサイバーセキュリティの方針に対して、Sigil が貢献できる範囲と限界を、公式資料へのリンク付きで整理しました: [防衛・安全保障のソフトウェア基盤に Sigil ができること](docs/defense/)。政府機関とは関係のない、非公式の提案ページです。

## 位置づけと名称の調査

競合・代替との比較（差別化できる点と弱い点）と、製品名の商標・名称衝突の一次調査の要約を、Issue への導線付きで置いています: [位置づけと製品名の調査（要約）](docs/research/positioning-and-naming-1180-1181.md)。商標の部分は公開情報による一次調査で、法的助言ではありません。結論・差別化できる点と弱い点・リスクが高い名前と出典を Issue 本文から転記したものは [位置づけと製品名の調査（結論と出典）](docs/research/positioning-and-naming-conclusions-1180-1181.md) にあります。

## リポジトリ構成

```
.
├── src/          コンパイラ本体（字句・構文・検査・コード生成・LSP）と標準ライブラリ（src/stdlib/。core / os）
├── examples/     サンプルプログラム
├── tests/        テスト
├── docs/         設計文書と ADR（docs/decisions/）
├── ide/          Sigil 製の IDE のソース
├── docker/       コンテナの定義
├── tools/        Sigil 製の補助ツール
├── assets/       画像（アバターなど）
└── scripts/      開発用スクリプト
```

## Sigil 一族のアバター

Sigil 本体と関連リポジトリ（全23件）には、それぞれマスコットのアバターがあります。画風は、柔らかいぬいぐるみ風の 3D マスコット（ドット目・小さな口・ピンクの頬、パステル基調）で統一しています。4つの画風案の中から所有者が選んだ「案2」です。モチーフは各リポジトリの役割に合わせています。

<table>
<tr><td align="center"><a href="https://github.com/goodnasubi/sigil"><img src="assets/avatars/muse/sigil.png" width="110" alt="sigil"></a><br><a href="https://github.com/goodnasubi/sigil">sigil</a></td><td align="center"><a href="https://github.com/goodnasubi/sigil-db"><img src="assets/avatars/muse/sigil-db.png" width="110" alt="sigil-db"></a><br><a href="https://github.com/goodnasubi/sigil-db">sigil-db</a></td><td align="center"><a href="https://github.com/goodnasubi/sigil-git"><img src="assets/avatars/muse/sigil-git.png" width="110" alt="sigil-git"></a><br><a href="https://github.com/goodnasubi/sigil-git">sigil-git</a></td><td align="center"><a href="https://github.com/goodnasubi/sigil-container"><img src="assets/avatars/muse/sigil-container.png" width="110" alt="sigil-container"></a><br><a href="https://github.com/goodnasubi/sigil-container">sigil-container</a></td><td align="center"><a href="https://github.com/goodnasubi/sigil-os"><img src="assets/avatars/muse/sigil-os.png" width="110" alt="sigil-os"></a><br><a href="https://github.com/goodnasubi/sigil-os">sigil-os</a></td></tr>
<tr><td align="center"><a href="https://github.com/goodnasubi/sigix"><img src="assets/avatars/muse/sigix.png" width="110" alt="sigix"></a><br><a href="https://github.com/goodnasubi/sigix">sigix</a></td><td align="center"><a href="https://github.com/goodnasubi/sigil-shield-tls"><img src="assets/avatars/muse/sigil-shield-tls.png" width="110" alt="sigil-shield-tls"></a><br><a href="https://github.com/goodnasubi/sigil-shield-tls">sigil-shield-tls</a></td><td align="center"><a href="https://github.com/goodnasubi/sigil-stash-kv"><img src="assets/avatars/muse/sigil-stash-kv.png" width="110" alt="sigil-stash-kv"></a><br><a href="https://github.com/goodnasubi/sigil-stash-kv">sigil-stash-kv</a></td><td align="center"><a href="https://github.com/goodnasubi/sigil-herald-queue"><img src="assets/avatars/muse/sigil-herald-queue.png" width="110" alt="sigil-herald-queue"></a><br><a href="https://github.com/goodnasubi/sigil-herald-queue">sigil-herald-queue</a></td><td align="center"><a href="https://github.com/goodnasubi/sigil-rune-auth"><img src="assets/avatars/muse/sigil-rune-auth.png" width="110" alt="sigil-rune-auth"></a><br><a href="https://github.com/goodnasubi/sigil-rune-auth">sigil-rune-auth</a></td></tr>
<tr><td align="center"><a href="https://github.com/goodnasubi/sigil-argus-observe"><img src="assets/avatars/muse/sigil-argus-observe.png" width="110" alt="sigil-argus-observe"></a><br><a href="https://github.com/goodnasubi/sigil-argus-observe">sigil-argus-observe</a></td><td align="center"><a href="https://github.com/goodnasubi/sigil-atlas-dns"><img src="assets/avatars/muse/sigil-atlas-dns.png" width="110" alt="sigil-atlas-dns"></a><br><a href="https://github.com/goodnasubi/sigil-atlas-dns">sigil-atlas-dns</a></td><td align="center"><a href="https://github.com/goodnasubi/sigil-raven-mail"><img src="assets/avatars/muse/sigil-raven-mail.png" width="110" alt="sigil-raven-mail"></a><br><a href="https://github.com/goodnasubi/sigil-raven-mail">sigil-raven-mail</a></td><td align="center"><a href="https://github.com/goodnasubi/sigil-orchestra"><img src="assets/avatars/muse/sigil-orchestra.png" width="110" alt="sigil-orchestra"></a><br><a href="https://github.com/goodnasubi/sigil-orchestra">sigil-orchestra</a></td><td align="center"><a href="https://github.com/goodnasubi/sigil-summon-functions"><img src="assets/avatars/muse/sigil-summon-functions.png" width="110" alt="sigil-summon-functions"></a><br><a href="https://github.com/goodnasubi/sigil-summon-functions">sigil-summon-functions</a></td></tr>
<tr><td align="center"><a href="https://github.com/goodnasubi/sigil-aegis-waf"><img src="assets/avatars/muse/sigil-aegis-waf.png" width="110" alt="sigil-aegis-waf"></a><br><a href="https://github.com/goodnasubi/sigil-aegis-waf">sigil-aegis-waf</a></td><td align="center"><a href="https://github.com/goodnasubi/sigil-seer-preempt"><img src="assets/avatars/muse/sigil-seer-preempt.png" width="110" alt="sigil-seer-preempt"></a><br><a href="https://github.com/goodnasubi/sigil-seer-preempt">sigil-seer-preempt</a></td><td align="center"><a href="https://github.com/goodnasubi/sigil-beacon-intel"><img src="assets/avatars/muse/sigil-beacon-intel.png" width="110" alt="sigil-beacon-intel"></a><br><a href="https://github.com/goodnasubi/sigil-beacon-intel">sigil-beacon-intel</a></td><td align="center"><a href="https://github.com/goodnasubi/sigil-forge-attest"><img src="assets/avatars/muse/sigil-forge-attest.png" width="110" alt="sigil-forge-attest"></a><br><a href="https://github.com/goodnasubi/sigil-forge-attest">sigil-forge-attest</a></td><td align="center"><a href="https://github.com/goodnasubi/sigil-hourglass-time"><img src="assets/avatars/muse/sigil-hourglass-time.png" width="110" alt="sigil-hourglass-time"></a><br><a href="https://github.com/goodnasubi/sigil-hourglass-time">sigil-hourglass-time</a></td></tr>
<tr><td align="center"><a href="https://github.com/goodnasubi/sigil-vigil-ops"><img src="assets/avatars/muse/sigil-vigil-ops.png" width="110" alt="sigil-vigil-ops"></a><br><a href="https://github.com/goodnasubi/sigil-vigil-ops">sigil-vigil-ops</a></td><td align="center"><a href="https://github.com/goodnasubi/sigil-lantern-stream"><img src="assets/avatars/muse/sigil-lantern-stream.png" width="110" alt="sigil-lantern-stream"></a><br><a href="https://github.com/goodnasubi/sigil-lantern-stream">sigil-lantern-stream</a></td><td align="center"><a href="https://github.com/goodnasubi/sigil-agora-post"><img src="assets/avatars/muse/sigil-agora-post.png" width="110" alt="sigil-agora-post"></a><br><a href="https://github.com/goodnasubi/sigil-agora-post">sigil-agora-post</a></td></tr>
</table>

他の画風（ポップアート、agy 版、Codex 版）の試作サンプルと、画風の仕様・再生成の手順は画風ガイド [assets/avatars/STYLE-GUIDE.md](assets/avatars/STYLE-GUIDE.md) にあります。

## 信頼性とガバナンス（調達・技術評価向け）

AI 生成コードへの人間の統制、安全上限と信頼基盤、供給網と監査可能性、テストと CI、ライセンス、未実装・未認証の事項を、証拠へのリンク付きで整理しました: [Sigil の信頼性とガバナンス](docs/trust/)。取得していない認証や既知の課題も、そのまま記載しています。

## 開発に参加する

Issue と Pull Request で開発しています。AI エージェントが作業するときのルールは [AGENTS.md](AGENTS.md) にあります。

## ライセンス

MIT License。詳細は [LICENSE](LICENSE) を参照してください。
