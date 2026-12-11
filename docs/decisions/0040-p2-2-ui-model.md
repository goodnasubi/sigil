# 0040: P2-2 UI の記述モデル

- **状態**: 承認（[PR #558](https://github.com/goodnasubi/sigil/pull/558#issuecomment-6924094074) は別系統の Claude によるレビュー承認を経てマージ。typesafe-ai の正式判定を本文に記録）
- **日付**: 2026-11-17（JST）
- **対象**: [Issue #557](https://github.com/goodnasubi/sigil/issues/557)、レーン E

## 背景

[ADR 0038](0038-p2-scope.md) の二番目の段 P2-2 を、[ADR 0039](0039-p2-1-javascript-output.md) の JS 出力の上に具体化する。AI が実装し、人間が仕様だけをレビューする原則（[ADR 0001](0001-vision-and-scope.md)）に従い、表示・状態遷移・作用の境界を仕様で読めるようにする。

起草の基準は `main` の `3748e33`。0040 は main のファイル・索引とオープン PR で未使用を確認した。本 PR は本 ADR の新規作成と索引追加だけである。以下は将来の API・CLI の決定であり、現行の処理系や `sigil spec` の対応機能を意味しない。

## 選択肢と決定

| 判断 | 採用する案 | 他案を採用しない理由 |
|---|---|---|
| 表示 | 純粋な `view` が型付きの木を返し、明示的な `model`・`event`・`update` で更新 | DOM の直接変更を利用者の通常 API にすると状態と表示が乖離する。JSX・React 互換は新しい構文と互換性の責務が増える |
| イベント | 所有されたマウントの中で同期的に一件ずつ更新。保存するコールバックは純粋 | 任意の非同期クロージャや隠れた共有状態は寿命と効果を追えなくする |
| 安全性 | typed DOM、許可一覧、文字列のテキスト表示、入力の明示検証 | HTML／JS 文字列注入と任意属性は、表示値を実行権限に変えてしまう |
| 実装範囲 | P2-1 の核に下記 UI API と `dom` を加える | 通信・共有状態・待機を同時実装すると P2-3 と並行処理の責務を先取りする |

## 決定 1: 構文・型・標準操作の対応集合

新しい JSX 構文・効果カテゴリは加えない。`targets browser`、既存の関数の仕様四節・構造体・列挙型・総称型・篩型、リテラル・一覧・`match`・借用・局所代入・関数値・`move` クロージャを用いる。構文・型・標準操作の核は ADR 0039 決定 1 の許可一覧をそのまま含める（数値／Bool／String／Bytes／List／Option／Result／組／利用者型、契約、標準の文字列・一覧操作、console）。以下だけを追加する。

`std.ui` は browser 専用の標準モジュールとし、関数の公開名前空間は `ui`。`UiRoot` と `UiMount` は複製・比較・共有・送信できない所有資源、`UiNode<E>` と `UiAttr<E>` は所有された宣言値とする。`UiTag`・`UiInputKind`・`UiError` は閉じた列挙型、`UiUrl` は検査済みの不透明な所有文字列。`E` は借用・関数・ホスト資源を含まないイベントの型とする。`M` も借用・ホスト資源を含まない所有型とし、コールバックをモデルに格納しない。関数値を型引数に直接入れない既存規則を維持する。

型名は `Ui` 接頭辞付きの修飾しない名前に統一する（`UiError` もこの規則に含む）。[ADR 0021](0021-module-unit-and-visibility.md) 決定 3 と [ADR 0022](0022-type-identity-traits-and-function-types.md) 決定 1 のソース表記を維持し、一般的な型名と利用者型の衝突を減らす。列挙型の変種は `UiTag.Div`、標準関数は `ui.text` の形で書く。修飾した型名を認める構文は追加せず、ADR 0021／0022 の改訂は行わない。

保存する関数は、既存の関数型をフィールドに置く規則（[ADR 0022](0022-type-identity-traits-and-function-types.md) 決定 3）で次の入れ物に収める。

```sigil
struct UiProgram<M, E> {
  view: fn(&M) -> UiNode<E> effects none,
  update: fn(&mut M, E) -> Unit effects none,
}
struct UiInputMap<E> {
  event: fn(String) -> E effects none,
}
struct UiCheckMap<E> {
  event: fn(Bool) -> E effects none,
}
```

これらは `std.ui` 内の宣言の形であり、利用者も `UiProgram` 等の修飾しない型名で参照する。`UiNode`／`UiAttr` の内部表現は公開しない。借用の捕捉は禁止、保存する `move` クロージャの捕捉値は既存どおり Sendable・Shareable で不変、関数値自体は複製しない。API の対応一覧は次で閉じる。表の型引数・借用は通常の Sigil のもの、`none` は効果なしを表す。

| 操作 | シグネチャ | 効果・条件 |
|---|---|---|
| テキスト | `ui.text<E>(value: String) -> UiNode<E>` | none。HTML として解釈しない |
| 表示への変換 | `ui.display<T: Displayable>(value: &T) -> String` | none。console と同じ標準表示 |
| 要素 | `ui.element<E>(tag: UiTag, attrs: List<UiAttr<E>>, children: List<UiNode<E>>) -> UiNode<E>` | none。属性と子の適合は描画前に検査 |
| 一覧 | `ui.fragment<E>(children: List<UiNode<E>>) -> UiNode<E>` | none。List の `map` やループで作る。key／差分 API は加えない |
| 通常属性 | `ui.id<E>(String)`、`ui.class_name<E>(String)`、`ui.title<E>(String)`、`ui.label_for<E>(String)`、`ui.name<E>(String)`、`ui.placeholder<E>(String)` | すべて `-> UiAttr<E>`、none |
| 型付き属性 | `ui.disabled<E>(Bool)`、`ui.checked<E>(Bool)`、`ui.required<E>(Bool)`、`ui.value<E>(String)`、`ui.input_kind<E>(UiInputKind)`、`ui.href<E>(UiUrl)` | すべて `-> UiAttr<E>`、none |
| クリック／送信 | `ui.on_click<E>(event: E)`、`ui.on_submit<E>(event: E)` | `-> UiAttr<E>`、none。`E` に `Copyable` は要求しない。発火ごとに保存した `E` を標準の `clone` の意味で複製する（改訂 1） |
| 入力／チェック | `ui.on_input<E>(map: UiInputMap<E>)`、`ui.on_check<E>(map: UiCheckMap<E>)` | `-> UiAttr<E>`、none。保存した変換関数の上限は none |
| URL の検査 | `ui.url(value: String) -> Result<UiUrl, UiError>` | none。許可規則は決定 4 |
| 描画開始 | `ui.mount<M,E>(root: UiRoot, model: M, program: UiProgram<M,E>) -> Result<UiMount, UiError>` | dom。成功なら root・model・program を所有、失敗なら消費した値を破棄 |
| 明示終了 | `ui.unmount(mount: UiMount) -> Unit` | dom。登録解除して所有値を破棄 |

引数名を省略した表の単一型引数は `value` を引数名とする。`ui` の全操作は通常どおり intent・requires・ensures・effects を持つ標準操作として登録し、上記は簡略シグネチャである。新しい構文や標準 API は本 PR には実装しない。

`UiTag` の腕は `Div, Span, P, H1, H2, Ul, Ol, Li, Button, Label, Input, Textarea, Form, A`、`UiInputKind` は `Text, Password, Checkbox, Submit, Button`。`UiError` は `InvalidTree, InvalidUrl, LimitExceeded, HostFailure`。任意タグ・任意属性・SVG・custom elements・生の DOM ノード・ファイル入力・contenteditable は未対応。セレクターで任意 DOM を取得する API も設けない。

## 決定 2: 純粋な view と明示的な更新

例えばカウンターは次の形で記述する（新設する ui API を用いた将来の構文例）。

```sigil
module counter
  targets browser
  trust none

struct Model { count: Int }
enum Event { Increment }

fn view(model: &Model) -> UiNode<Event>
  intent "現在値と加算ボタンを表示する"
  requires none
  ensures none
  effects none
{
  return ui.element(UiTag.Div, [], [
    ui.text(ui.display(&model.count)),
    ui.element(UiTag.Button, [ui.on_click(Event.Increment)], [ui.text("増やす")]),
  ]);
}

fn update(model: &mut Model, event: Event) -> Unit
  intent "イベントに応じてカウンターを増やす"
  requires none
  ensures none
  effects none
{
  match event {
    Event.Increment => { model.count = model.count + 1; },
  }
}

fn main(root: UiRoot) -> Result<UiMount, UiError>
  intent "所有された描画領域にカウンターを開始する"
  requires none
  ensures none
  effects dom
{
  return ui.mount(root, Model { count: 0 }, UiProgram { view: view, update: update });
}
```

初期化は `view(&model)`→木の検査→描画。イベント入口は DOM の最小ペイロードをコピーして `E` を作り、`update(&mut model, event)`→`view(&model)`→木の検査→再描画を一件ずつ同期実行する。`&mut M` の変更は既存規則どおり効果ではない。描画器・登録解除・DOM 読み出しを行うイベント入口には `dom` を宣言し、標準操作／生成する入口の効果情報にも残す。純粋な view が DOM の読み出しや I/O を行うことはない。

コールバックの効果上限は `none`。フィールド型への代入で上限を検査し、呼び出し側はそのフィールド型の効果を含めて完全一致検査する。`dom`・`console` を起こす view、`state` を起こす update、効果を持つ入力変換は負例として拒否する。`List.map` 等を経由しても同じである。`console` は通常の入口外の関数では P2-1 同様に利用できるが、この保存コールバックの上限を広げない。

`Shared`／`Cell` を使う書き換えには `state`、通信には `net.client`、応答待ちには `task.suspend`、タスクには既存 `task.*` を要求する規則を維持する。それらを宣言 UI の裏に隠さない。P2-2 の JS 対応集合は `none`・`console`・`dom` に限り、共有状態・通信・待機・タスクの実行 API は生成前に未対応として拒否する。単独所有 model の局所更新で三つの完了例は実現できる。通信を持つ更新や非同期コールバックは P2-3 等の別 ADR で対応集合を広げる。

## 決定 3: イベントの寿命・再描画・破棄

`UiMount` が model・program・現行の木・イベント変換関数と捕捉値・DOM 登録を一意に所有する。DOM Event、target、JS の関数、借用は Sigil に渡さない。input の現在値を妥当性検査した String、checkbox を Bool にコピーする。クリックと submit は保存した E の複製を渡す（複製は標準の `clone` の意味で ui 側が行う。`Copyable` な `E` は暗黙の複製、それ以外は `.clone()` 相当で、複製が起きること自体がこの仕様に現れる。改訂 1）。submit は常に `preventDefault` し、ブラウザの暗黙のフォーム送信を起こさない。on_click は Button、on_submit は Form、on_input は Input(Text/Password)／Textarea、on_check は Input(Checkbox) にだけ許可する。

初版は差分描画・key による同一性を保証しない。木を前順に描画し、更新時は古い登録を解除して root の子を置換する。入力中の操作を成立させるため、フォーカスと選択範囲は root 内の一意な `id` と適合する入力型が新旧で一致するときだけ復元する。value／checked は model から毎回設定し、入力直後に model へ反映する。IME の composition 中は中間 input を配送せず、compositionend の確定値を一回配送し、同じ確定を続く input で二重配送しない。マウント外のフォーカスを変更しない。

描画単位ごとの世代番号を登録に付ける。解除済み／古い世代のイベントは model に届かない。処理中に同じマウントへ再入しない。ホストが同期的に再入したら host failure とし、そのマウントを停止する。ブラウザの通常のイベントループは待機効果の隠蔽ではなく外部入口の呼び出しであり、Sigil の処理中に非同期処理を挟まない。

新しい木を検査してから DOM を変更する。重複 id／不適合属性／上限超過は `InvalidTree`／`LimitExceeded`。初回は Result の Err、イベント中は停止として controller に記録する。update／view の契約違反・算術停止も停止とし、更新済み model をロールバックして継続しない。DOM 例外で一部反映した場合も、イベント登録をすべて解除して root を空にし、停止させる。最初の失敗を cleanup の二次失敗で上書きしない。

`unmount` と controller の dispose は登録解除→DOM の切り離し→現行木と捕捉値・program・model の破棄→UiRoot の権利解放を行う。通常のスコープ終了でも UiMount の組み込み破棄で同じ cleanup を実行する。DOM を取り除く資源破棄には `dom` が必要で、暗黙 Drop の効果も呼び出し側に伝播させ完全一致検査する（メモリ解放自体に効果は加えない）。この契約を表すため必要な SIR の変更は実装前に別の契約変更 PR とする。

所有値の Move／Drop／cleanup、部分移動・逆局所順・欄順・異常停止と `--trace-drops` は ADR 0039 決定 3 を維持する。GC／FinalizationRegistry に登録解除や捕捉値の破棄時点を委ねない。切り離された古いノードの通知・二重 dispose は無害で、破棄を二重実行しない。タブ強制終了／ホストのメモリ枯渇による cleanup 非保証は通常停止と区別する。

## 決定 4: typed DOM・許可属性・URL・HTML/CSS

テキストは `createTextNode`／`textContent`、入力値は DOM の value／checked プロパティで設定する。`<>&"'` を含む値をマークアップやスクリプトとして解釈しない。HTML シリアライズ経路を将来設けるなら文脈に沿って escaping するが、初版に `innerHTML`・`outerHTML`・`insertAdjacentHTML`・`eval`・Function・任意 JS／HTML の文字列入口を設けない。

通常属性は id・class・title、Label の for、フォーム部品の name・placeholder・required・disabled、Input の type／value／checked、Textarea の value、A の href だけ。属性は要素ごとの上記用途に限り、一つの要素で同じ属性・イベントを重複させない。Input は子なし、Textarea は value を使い子なし。Button は常に DOM type=button とし、送信ボタンは Input(Submit) で表す。form の action／method、任意の on*・style・src・srcdoc・data-*・aria-*・target・download は許可しない。属性名を文字列から作る API はない。

`ui.url` は `/` で始まるオリジン内の絶対パス（`//` は不可）または `#` で始まるフラグメントだけを許す。空値、制御文字・空白・バックスラッシュ・不正な %HH、percent decode 後にこれらや先頭 `//` が現れる値、スキーム付き／相対 URL は拒否する。ページの base URL に依存させず、host が渡す document の origin を基準に解決し、同一 origin を再確認する。`javascript:`・`data:`・外部 origin を通さない。href はユーザーのリンク操作による移動だけを許し、自動 fetch・リソース読み込みを追加しない。HTTP の画面遷移と Sigil の `net.client` 操作を混同しない。

配置・装飾は通常の HTML と CSS、許可された class/id で行う。所有者が用意する静的 HTML に root と CSS を置く。ui は CSS 文字列・外部 stylesheet URL を受け取らず、ホストがロードした CSS 自体は信頼境界外である。CSS まで安全に隔離したと主張しない。SSR・hydration・ルーティング・UI ライブラリ互換・自動資産配信は必須にしない。

## 決定 5: 入力検証・数値・文字列 ABI

入力は常に未検証 String／Bool として event に入れ、update で `String.parse_int` と `type Age = Int where self >= 0 && self <= 150;` の `Age.check` 等を Result として処理する。不正入力はモデルのエラー欄に保存して ui.text で表示し、有効な値への更新と分ける。requires／ensures と篩型の実行時検査を省かず、型検査成功を入力条件の証明と表示しない。UI の required/type 表示を検証の根拠にしない。将来サーバーへ送信する際も、受信サーバーで構造・篩型・件数・サイズ・認証を再検証する。UI 検証をサーバーの信頼境界に使わない。

Int は P2-1 と同じ i64 BigInt、検査算術・添字変換を維持する。Float は binary64 Number、NaN／±inf／-0 を維持し、表示は標準 Displayable、入力との変換を DOM／JS の暗黙の Number 変換に任せない。文字列 ABI も ADR 0039 決定 2 を維持し、妥当な UTF-16（Unicode スカラー列）、正規化なし、len はスカラー数、UTF-8 は厳格変換とする。DOM からの孤立サロゲートは置換せず境界失敗にする。補助平面・結合文字・改行をそのまま表示する。

初版のマウント上限は木の深さ 256、UiNode 数 10000、各要素の属性数 32、単一文字列の UTF-8 サイズ 1 MiB、木全体の文字列合計 8 MiB、URL 4096 UTF-8 bytes とする。検査・描画・破棄は深さに応じた明示スタックを使い、JS スタックへの依存を避ける。DOM の選択範囲の UTF-16 添字は JS ホスト内の不透明な値で、Sigil の String.len／Int と混同しない。入力取り込みも割り当て前にサイズを検査する。

## 決定 6: ホスト呼び出し・CLI・診断

P2-1 の通常の `invoke(args, host)` と値 ABI を維持し、UiRoot／UiMount／UiNode／関数値をその汎用境界で受け渡さない。UI 用だけ明示モードを追加する。

```text
sigil build --emit js --ui [--root <根>] [--trace-drops] <ファイル> <関数> -o <出力.mjs>
```

`--ui` の入口は `fn(UiRoot) -> Result<UiMount, UiError>`、effects dom の一つに限定し、引数の型・戻り値・効果を生成前に検査する。生成した module は `mount(rootElement, host)` を export し、一つの空の Element を UiRoot として入口へ渡す。生成モジュールは document を暗黙取得せず、rootElement の ownerDocument だけを使う。rootElement は既存のマウントと重複せず、接続済み・同じ realm・空であることを検査する。html／head／body を root にしない。root の範囲外を変更する権利は渡さない。

戻りは同期 `{ok:true, controller}` または `{ok:false, failure}`。controller は JS 側の `dispose()` と `status()` のみを公開し、Sigil の値を外へ漏らさない。status は running／disposed／failed とコピーした failure 情報、dispose は冪等で同期の結果を返す。失敗の kind は P2-1 の entry／stop／host／internal を維持し、ui の Result の Err は kind=entry と UiError を含める。イベント中の失敗は status に保存し、新しいイベントを拒否する。イベントを任意 JS から注入する API は設けない。

DOM ホスト呼び出しは生成した閉じたアダプター内の createElement・createTextNode・setAttribute（許可一覧のみ）・value/checked 設定・replaceChildren・add/removeEventListener・preventDefault・focus/selection の読み書きだけ。アダプターは DOM Event を保持しない。これらは `dom` の実装で、`foreign` や利用者の trust base を追加しない。ホストの任意コードを Sigil の検査で隔離したことにはしない。Node.js／npm／任意 FFI・動的 import・Wasm を要求しない。`host.log` と `host.traceDrop` は P2-1 と同じ必要時だけの同期能力で、Promise・例外・再入は境界失敗。DOM API からの例外も cleanup に接続する。

通常の --emit js は P2-1 のまま、--emit native と既定 native、--root の解決も維持。native の --ui、未知・重複・矛盾したオプション、不正な入口は終了 1、成功は 0。`sigil run` をブラウザ起動コマンドに変えない。HTML/CSS 自動生成・配信 CLI は足さない。

通常の型・所有権・効果検査と SIR 検証後、生成前に入口・callback・契約・cleanup の依存閉包を走査する。未対応の型／操作／効果は位置・依存元・出力先 js を含めて診断し、部分成果物を残さず既存出力も上書きしない。Shared／Cell・通信・待機、サーバー専用操作、未対応イベントと任意属性をダミー値や別出力への fallback で補わない。UiNode の意味検査は描画前、静的に不正と判定できるものは生成前に診断する。

## 決定 7: P2-2 の完了の確かめ方

| 確認 | 必要な正常例・負例と観測 |
|---|---|
| カウンター | 実ブラウザで複数回クリックし状態と表示が一致。update のオーバーフロー・view の契約違反で停止し、登録と所有値が解放される |
| 入力検証 | 入力→event→parse_int／篩型→成功値またはエラー表示。空・負数・上限超過・巨大値、IME 確定、チェック状態、focus／選択を確認。submit で暗黙通信しない |
| 一覧更新 | model の List を追加・削除・並べ替えて再描画。古い要素のイベントが届かず、新しい要素だけが反応。key 最適化なしでも正しい表示になる |
| 効果検査 | 純粋 view/update/input へ dom／state／console／net.client／task.suspend を入れた負例、dom を欠く描画・イベント入口・暗黙破棄を拒否。余分な宣言も完全一致で拒否 |
| 安全な表示 | `<script>`・`<img onerror=...>`・引用符・&・補助平面・結合文字が文字として表示され、要素やコードにならない。禁止属性・URL・孤立サロゲート・上限超過は DOM 更新前に拒否 |
| 寿命とホスト | 初期化失敗、連続再描画、unmount、二重 dispose、古いイベント、ホスト例外／再入、言語停止時に登録解除と破棄を一回実施。root 外に変更なし |
| 核の一致 | P2-1 の数値・文字列・契約・所有権の比較試験を維持。純粋 update/view の結果（木を標準の型付き構造へ正規化）と破棄列を SIR 側の期待値・実行結果と比較。DOM 統合は実ブラウザで別に検証 |

Chromium／Firefox／WebKit で最低対応版を記録し、同じ三例を Node.js・Wasm なしで操作できることを要求する。UI 操作と拒否例は自動ブラウザ試験、標準操作の全許可一覧は正常例と必要な失敗例で確かめる。表示画面だけや Node.js での成功だけを完了としない。P2-4 で流用できるホスト境界と例を残すが、Wasm の実装を先取りしない。

## 改訂 1: `ui.on_click` / `ui.on_submit` の `E: Copyable` を外す（2026-12-08、Issue #883）

決定 1 の表は `ui.on_click` / `ui.on_submit` に `E: Copyable` を要求していたが、[ADR 0011](0011-type-system-scope.md) 決定 6 は構造体・列挙型に `Copyable` を持たせない（フィールドの追加で移動と複製の意味が黙って変わるのを避けるため）。決定 2 のカウンター例の `enum Event` は `Copyable` にならず、両立しなかった。実装段 1（Issue #883）で判明し、判断の手順（理念→typesafe-ai 正式判定）で決めた: [決定記録コメント](https://github.com/goodnasubi/sigil/issues/883#issuecomment-7500390088)（typesafe-ai jev-1.13.0、候補 1 を 0.97、confidence 0.96）。

- `E: Copyable` の制約を外す。発火ごとの複製は標準の `clone` の意味で行う（決定 1 の表・決定 3 に明記した）。`clone` は関数の型を除くすべての型に付く標準メソッド（[ADR 0013](0013-termination-stdlib-and-function-values.md) 追記）なので、新しい性質・構文は増えない。ペイロードを持つ腕（例: `Event.Select(Int)`）も渡せる。
- ADR 0011 決定 6 は変更しない。決定 2 のカウンター例（`enum Event { Increment }`）はそのまま成立する。
- `E` が借用・関数・ホスト資源を含まない制限（決定 1）は維持する。複製を拒否される所有資源型を `E` に含む場合の拒否は、イベント配送の実装段で扱う（段 1 は登録と検査の土台まで）。
- 複製のコストや `Shared` の所有者増加が `ui.on_click` の見た目から隠れる点は、複製が起きること自体を仕様に明記することで、仕様のレビューに現れる形にした。

## 補足: SIR の契約変更の中身（Issue #889 の先行 PR）

決定 3 の「必要な SIR の変更」を次のとおり実装する（挙動の追加ではなく、後続段が使う表現の追加で、段 3 より前はどの実行系も実行せず未対応として拒否する）。

- `ir::Ty::Ui(UiKind, Vec<Ty>)`（`UiKind` は `Root`・`Mount`・`Node`・`Attr`・`Url`。`Node`・`Attr` はイベントの型 `E` を持つ）。`UiTag`・`UiInputKind`・`UiError` は通常の列挙型として表す（SIR の追加なし）。
- `ir::Builtin` に `ui.*` の 23 操作（決定 1 の表と 1 対 1。`ir::UI_OPS`）。効果 `dom` を持つのは `UiMount`・`UiUnmount` だけ。
- `Ty::Ui(Mount)` を持つ場所への `Stmt::Drop` が、決定 3 の cleanup（登録解除→DOM の切り離し→所有値の破棄→`UiRoot` の権利解放）を行う暗黙の破棄である印。SIR は関数ごとの効果を持たないので、暗黙の破棄の `dom` は検査器が伝播させる（引数・局所の `UiMount` が移動されずに出る地点で `dom` を起こしたものとして数え、宣言と完全一致検査する。`?` による早期の戻りと、`UiMount` を含む一時値の破棄は段 3 以降で扱う）。数え方の契約は次のとおり。
  - 篩型（別名）は基の型へ展開して `UiMount` を持つか調べる。クロージャは境界で区切り、クロージャの引数・式本体の局所の破棄はそのクロージャの `dom`、クロージャの中の `return` は外側の値を数えない。
  - 未移動の場所への代入（フィールド含む）は旧値の破棄として `dom` を数える。
  - `Shared<UiMount>` は複製を落とすたびに数える過剰側の近似（実際の切り離しは最後の持ち主の破棄だけ）。
  - 総称関数・利用者定義の総称メソッド（`impl` の型引数・メソッド自身の型引数・トレイトのメソッド）の型引数に `UiMount` を持つ型は渡せず（標準の入れ物 `List`・`Option` などの組み込みメソッドは除く）（`ConstraintUnsatisfied`）、`UiMount` を持つ値をクロージャに値でとらえさせることもできない（総称・クロージャの破棄が `dom` を隠すため）。
  - 段 3 以降へ残す限界: 標準の入れ物の操作（`List<UiMount>` の `clear` など）が値を捨てる経路、`?` の早期の戻り、一時値の破棄。
  - `verify` は `Ty::Ui` の形（Node・Attr は型引数 1 つ、他は 0 個）を固定し、`Program::ui_use` は大域も走査する。ネイティブの `--raw-argv` 経路も `compile_linux` で `std.ui` を拒否する。
- 評価器・ネイティブ・freestanding・JS 出力は、`Program::ui_use` で入口が拒否する（段 3 で JS 出力が対応する）。`verify` は形として正しい SIR を受け入れる。

## 補足: 段 4（イベント配送・update・再描画）の実装メモ（Issue #892）

決定 2・3 の実装で、文面から一意に決まる範囲の具体化を記録する（仕様の変更ではない）。

- 保存した `E` は木の `on_click`／`on_submit` 属性が所有し、現行の木だけが持つ。発火のたびに標準の `clone` の意味（深い複製）で複製した値を `update` へ渡す。世代を捨てるとき（再描画で置換された旧世代・停止・dispose）に、木に残る `E` を一度だけ破棄する。`view` が返さずに Sigil の局所で捨てた `UiNode`／`UiAttr` の中の `E` は、段 4 では破棄の記録を残さない（`UiNode`・`UiAttr` の破棄記述子を持たないため。後続段で扱う）。
- 世代番号はマウントごとに数え、登録は作られた世代を持つ。置換・停止・dispose で現行世代が進み／無効になるので、解除済みの関数をホストが保持して呼んでも model に届かない。submit の `preventDefault` は世代に関わらず常に呼ぶ。
- イベント中の木の失敗（`InvalidTree`／`LimitExceeded`）は、失敗の kind を P2-1 の四種に保つため `kind: "stop"` とし、`error` に `UiError` の名前を添える。update／view の言語上の停止は P2-1 と同じ `stop` の情報（種類・関数・位置）を持つ。状態は `failed` になり、一度の cleanup（登録解除・root の空化・所有値の破棄）の後、新しいイベントは拒否される。`failed` の後の dispose は何も破棄せず `disposed` にするだけで、二重に破棄しない。
- 再入のうち、同じマウントの処理中に届いたイベント・dispose は、無視して host failure として記録し、処理の区切りで停止する。他のマウントの実行中に届いたイベントは host failure としてそのマウントを停止する。他のマウントの実行中に呼ばれた dispose は、段 3 から変わらず `ok: false`（host failure の結果）を返すだけでそのマウントは止めない（dispose は何も破棄しないので、後で改めて呼べる）。
- `ui.mount` のイベントの型 `E` が借用・関数・共有／可変の入れ物・`std.ui` の型・ホスト資源を（構造体・列挙型・組・List の中を含めて）含む場合は、生成前に位置情報付きで拒否する（決定 1・改訂 1。複製の意味を持てない型を発火ごとの `clone` へ渡さない）。

## 補足: 段 5（入力取り込み・focus・IME）の実装メモ（Issue #894）

決定 1・3・5・6 の実装で、文面から一意に決まる範囲の具体化を記録する（仕様の変更ではない）。

- `ui.on_input`（Input(Text/Password)／Textarea）は DOM の `input`、`ui.on_check`（Input(Checkbox)）は `change` を購読する。属性は変換関数（`UiInputMap`／`UiCheckMap` の唯一の欄）を所有し、世代を捨てるとき一度だけ破棄する。発火時は現在値を検査してから変換関数に渡し、返った `E` を段 4 と同じく一件ずつ同期配送する（変換関数は新しく作る値なので複製は要らない）。
- 値の検査は、UTF-16 の単位数が上限（1 MiB）を超えれば UTF-8 の数え上げの前に拒否し、孤立サロゲートは置換せず境界失敗（`kind: "host"`）にする。上限超過は木の失敗と同じく `kind: "stop"` + `error: "LimitExceeded"` とする。いずれもイベント中の停止（`failed`、登録解除・root の空化・所有値の破棄を一度だけ）で、DOM は更新しない。
- IME: composition 中（`compositionstart` から `compositionend` まで、または `isComposing` が真）の `input` は配送しない。`compositionend` の確定値を一回配送し、続く同じ値の `input` は配送しない（再描画で要素が置き換わるため、古い世代の通知としても届かない）。
- focus・選択範囲: 再描画の前に、現行の木の入力要素（一意な `id` を持つ Input／Textarea）のうち `document.activeElement` と一致するものと、text 系ならその選択範囲（`selectionStart`／`selectionEnd`／`selectionDirection`、UTF-16 添字の不透明な値）を読み、置換後に同じ `id`・同じ要素・同じ入力型の要素があるときだけ `focus({preventScroll: true})` と `setSelectionRange` で戻す。マウント外の focus、木にない要素の focus、不一致の場合は何も変えない。復元中の DOM 例外は停止にする。

## 補足: 段 6（完了段）の実装メモ（Issue #896）

仕様変更ではなく、決定 4・5・7 の実装と完了確認の記録。

- **href の解決（決定 4）**: 実行時に `document.location` の origin・href を基準に絶対化する。`<base href>`・`baseURI` は使わない。解決結果の origin が document の origin と一致しない場合、および origin が不透明（`"null"`、`file://` 等）の場合は、描画の前に `InvalidUrl` で失敗する（DOM を一切作らない）。
- **checkbox（PR #895 レビュー P2(1)）**: `checked` が真偽値でなければ、`false` に丸めず境界失敗（host）にする。
- **composition 直後の `input`（P2(2)）**: `compositionend` で確定値を記録し、同じ要素 id への直後の `input` が同じ値なら一回だけ無視する（旧要素・focus 復元後の新要素のどちらへ届いても二重配送しない）。値が変わった `input` は通常どおり配送する。
- **composition の取り消し（P2(3)）**: 取り消し（Esc 等）と確定は `compositionend` だけでは区別できず（`data` の扱いがブラウザごとに異なる）、ADR の文面から一意に決まらない。現状は「`compositionend` 時点の要素の値を確定値として配送する」。段 7（Issue #899）で方針を決めた（下記）。
- **完了確認（決定 7）**: カウンター（`ui_browser_892`）・入力検証・一覧更新（`ui_browser_896`）の三例を Chromium／Firefox／WebKit の実ブラウザで確認する（CI の browser ジョブ）。最低対応版（Chromium 67／Firefox 68／Safari 14）は机上見積りで、実測した版はジョブログの User-Agent に残る。古い版と OS レベルの IME は未確認。

## 補足: 段 7（composition 取り消しの方針）（Issue #899）

段 6 で記録のみとした P2(3)（composition の取り消し）を、判断の手順（理念 → typesafe-ai 正式判定 `jev-1.13.0`）で決めた。

- **決定**: `compositionend` の時点で要素の値が `compositionstart` 時点の値と同じなら（取り消し、または値を変えない composition）、**配送しない**（再描画もしない）。値が違えば確定として一回配送する（段 5・6 の動作のまま）。`compositionend.data` には依存しない。取り消しの直後に届く同じ値の `input` も一回だけ無視する（P2(2) の二重配送防止と同じ仕組み）。
- **判定**: `skip_unchanged` が確率 0.97、confidence 0.96（他案: 現状維持 0.02、`data` が空なら取り消し 0.01、開始値の強制配送 0.00）。
- **根拠（実測）**: Chromium 158 を CDP の `Input.imeSetComposition` で駆動した。確定は `compositionend.data` が確定文字列で値は確定後の値。取り消しは `data` が空で、値は `compositionstart` 時点の値へ戻る（中間の `input` は配送しないので model は開始時点のまま）。blur は確定として扱われ `data` は確定文字列。Firefox・WebKit の取り消しの実挙動は、この環境に実 IME を駆動する手段がなく**未実測**。そのため、ブラウザ差のある `data` ではなく、値の比較だけに依存する方針にした。取り消しで値が戻らないブラウザがあれば、確定として配送される（取りこぼさない側に倒れる）。
- **試験**: Node の fake DOM（`tests/ui_stage6_896.rs`）で、取り消しの非配送・再描画なし・直後の同じ値の `input` の非配送・次の入力の配送・値を変えない composition・取り消し後の確定の一回配送・空の開始値を確認。実ブラウザ（`tests/ui_browser_896.rs`）では、取り消しで要素が置き換わらないことを確認（イベントはスクリプトからの発火で、OS レベルの IME ではない）。

### 判定の入力

```json
{
  "model": "jev-1.13.0",
  "state": "評価軸（固定）: SigilはAIが実装し人間は仕様だけをレビューする言語（ADR 0001）。ADR 0040 の UI 記述モデルは、入力を『入力→event→update→再描画で表示が model と一致』させ（決定 1・3）、IME は『composition 中の中間 input は配送せず、確定を一回だけ配送し、同じ確定を続く input で二重配送しない』（決定 1・5、実装段 5・6）。仕様を増やさず、黙って状態を壊さず、3 ブラウザ（Chromium・Firefox・WebKit）の差を実測できる範囲でだけ依存し、実測できない差には依存しない。判断対象: composition の取り消し（Esc 等）時の配送。実測（Chromium 158、CDP の Input.imeSetComposition で再現）: 確定では compositionend.data=確定文字列・要素の値=確定後の値。取り消しでは compositionend.data='' ・要素の値は compositionstart 時点の値へ戻る（中間 input は配送しないので model は compositionstart 時点の値のまま）。blur では確定として扱われ data=確定文字列。Firefox・WebKit は環境に実 IME を駆動する手段がなく取り消しの実挙動は未実測（data の扱いがブラウザごとに異なるという一般的な報告はあるが、本リポジトリでは未検証）。現状実装は『compositionend 時点の要素の値を確定値として常に一回配送』で、取り消しでも値が変わっていない update を一回発生させる（model は変わらないが update が呼ばれ、利用者の update が回数等を数える場合に不要な event になる）。",
  "questions": {
    "CancelPolicy": {
      "type": "choice",
      "criteria": {
        "keep_current": "現状維持: compositionend 時点の要素の値を常に確定値として一回配送する。取り消しでも値が未変更の event を一回配送する",
        "skip_unchanged": "compositionend 時点の要素の値が compositionstart 時点の値と同じ（取り消し、または値を変えない composition）なら配送しない。値が違えば確定として一回配送する。compositionend.data には依存しない",
        "data_empty_is_cancel": "compositionend.data が空文字なら取り消しとみなして配送しない。それ以外は確定として配送する（data の扱いがブラウザごとに異なるため、実測していないブラウザでは確定を取りこぼしうる）",
        "force_restore_start": "取り消しを検知したら compositionstart 時点の値を明示的に配送し、要素の値も強制的に戻す"
      }
    }
  }
}
```

### 判定の応答

```json
{
  "model": "jev-1.13.0",
  "answers": {
    "CancelPolicy": {
      "type": "choice",
      "choice": "skip_unchanged",
      "confidence": 0.96,
      "probabilities": {
        "keep_current": 0.02,
        "skip_unchanged": 0.97,
        "data_empty_is_cancel": 0.01,
        "force_restore_start": 0.0
      }
    }
  },
  "usage": {
    "input_tokens": 1154,
    "output_tokens": 60
  }
}
```

## 影響

標準 ui の型と効果付き資源破棄、JS の対応集合・閉じた DOM アダプター・ブラウザ適合試験が必要になる。新しい信頼基盤や依存の包括承認ではない。必要な AST／SIR 契約変更は別 PR とし、契約変更→ADR→実装→サンプル・テストの順を守る。本 Issue は ADR だけの PR 作成で完了し、この検証表の実装は含めない。P2-3 以降や既存 ADR の改訂、P1 の公開前課題 #547〜#552 は本 PR で変更・再起票しない。

## 正式判定の記録

2026-11-16 の所有者指示に従い、Gemini Decisions は使わず typesafe-ai のみを使用した。2026-11-17（JST）、Codex Cloud（OpenAI 系統）から `jev-1.13.0` を二回呼び出した。初回の後、Button は常に type=button、送信は Input(Submit) とするよう許可属性の記述を明確にし、評価軸・質問を変えず最終案を再判定した。

両回とも Model=pure_owned、Safety=typed、Lifetime=owned、Completion=enumerated、各確率・confidence は 1.0。最終案の採用は二回目の結果に基づく。判定は正しさや安全性の証明ではなく、既存の検査規則と上記完了条件を採用理由とする。認証情報を含まない実際の送信 JSON（state は評価時の草稿全文）と応答 JSON を以下に保存する。

### 初回の入力

```json
{
  "model": "jev-1.13.0",
  "state": "評価軸（固定）: SigilはAIが実装し人間は仕様だけをレビューする（ADR0001）。所有者はIssue557でP2-2 UIの個別ADR0040と索引だけを指示し、実装・spec・既存ADR・バックログの変更を禁止。2026-11-16指示により正式判定はtypesafe-aiのみ。ADR0038の純粋view、model/event/update、dom等の実効果、typed DOMとtext escaping、既存state/net.client/task.suspend規則、入力のサーバー再検証、HTML/CSSを守る。ADR0039の核、BigInt i64、binary64、Unicode/UTF8、所有値Drop/cleanupとホスト失敗、明示CLIを維持。新JSXや効果カテゴリを追加せず、既存関数型フィールド規則でnone上限のcallbackを保存。以下草稿の判断がこの理念と指示に沿って明示的で検証可能かを評価する。確率は証明でなく設計判断の補助。\n\n# 0040: P2-2 UI の記述モデル\n\n- **状態**: 提案（typesafe-ai の正式判定を末尾に記録。別系統のレビュー前）\n- **日付**: 2026-11-17（JST）\n- **対象**: [Issue #557](https://github.com/goodnasubi/sigil/issues/557)、レーン E\n\n## 背景\n\n[ADR 0038](0038-p2-scope.md) の二番目の段 P2-2 を、[ADR 0039](0039-p2-1-javascript-output.md) の JS 出力の上に具体化する。AI が実装し、人間が仕様だけをレビューする原則（[ADR 0001](0001-vision-and-scope.md)）に従い、表示・状態遷移・作用の境界を仕様で読めるようにする。\n\n起草の基準は `main` の `3748e33`。0040 は main のファイル・索引とオープン PR で未使用を確認した。本 PR は本 ADR の新規作成と索引追加だけである。以下は将来の API・CLI の決定であり、現行の処理系や `sigil spec` の対応機能を意味しない。\n\n## 選択肢と決定\n\n| 判断 | 採用する案 | 他案を採用しない理由 |\n|---|---|---|\n| 表示 | 純粋な `view` が型付きの木を返し、明示的な `model`・`event`・`update` で更新 | DOM の直接変更を利用者の通常 API にすると状態と表示が乖離する。JSX・React 互換は新しい構文と互換性の責務が増える |\n| イベント | 所有されたマウントの中で同期的に一件ずつ更新。保存するコールバックは純粋 | 任意の非同期クロージャや隠れた共有状態は寿命と効果を追えなくする |\n| 安全性 | typed DOM、許可一覧、文字列のテキスト表示、入力の明示検証 | HTML／JS 文字列注入と任意属性は、表示値を実行権限に変えてしまう |\n| 実装範囲 | P2-1 の核に下記 UI API と `dom` を加える | 通信・共有状態・待機を同時実装すると P2-3 と並行処理の責務を先取りする |\n\n## 決定 1: 構文・型・標準操作の対応集合\n\n新しい JSX 構文・効果カテゴリは加えない。`targets browser`、既存の関数の仕様四節・構造体・列挙型・総称型・篩型、リテラル・一覧・`match`・借用・局所代入・関数値・`move` クロージャを用いる。構文・型・標準操作の核は ADR 0039 決定 1 の許可一覧をそのまま含める（数値／Bool／String／Bytes／List／Option／Result／組／利用者型、契約、標準の文字列・一覧操作、console）。以下だけを追加する。\n\n`std.ui` は browser 専用の標準モジュールとし、公開名は `ui`。`Root` と `Mount` は複製・比較・共有・送信できない所有資源、`Node<E>` と `Attr<E>` は所有された宣言値とする。`Tag`・`InputKind`・`UiError` は閉じた列挙型、`Url` は検査済みの不透明な所有文字列。`E` は借用・関数・ホスト資源を含まないイベントの型とする。`M` も借用・ホスト資源を含まない所有型とし、コールバックをモデルに格納しない。関数値を型引数に直接入れない既存規則を維持する。\n\n保存する関数は、既存の関数型をフィールドに置く規則（[ADR 0022](0022-type-identity-traits-and-function-types.md) 決定 3）で次の入れ物に収める。\n\n```sigil\nstruct Program<M, E> {\n  view: fn(&M) -> Node<E> effects none,\n  update: fn(&mut M, E) -> Unit effects none,\n}\nstruct InputMap<E> {\n  event: fn(String) -> E effects none,\n}\nstruct CheckMap<E> {\n  event: fn(Bool) -> E effects none,\n}\n```\n\nこれらは `std.ui` 内の宣言の形であり、利用者は `ui.Program` 等で参照する。`Node`／`Attr` の内部表現は公開しない。借用の捕捉は禁止、保存する `move` クロージャの捕捉値は既存どおり Sendable・Shareable で不変、関数値自体は複製しない。API の対応一覧は次で閉じる。表の型引数・借用は通常の Sigil のもの、`none` は効果なしを表す。\n\n| 操作 | シグネチャ | 効果・条件 |\n|---|---|---|\n| テキスト | `ui.text<E>(value: String) -> Node<E>` | none。HTML として解釈しない |\n| 表示への変換 | `ui.display<T: Displayable>(value: &T) -> String` | none。console と同じ標準表示 |\n| 要素 | `ui.element<E>(tag: Tag, attrs: List<Attr<E>>, children: List<Node<E>>) -> Node<E>` | none。属性と子の適合は描画前に検査 |\n| 一覧 | `ui.fragment<E>(children: List<Node<E>>) -> Node<E>` | none。List の `map` やループで作る。key／差分 API は加えない |\n| 通常属性 | `ui.id<E>(String)`、`ui.class_name<E>(String)`、`ui.title<E>(String)`、`ui.label_for<E>(String)`、`ui.name<E>(String)`、`ui.placeholder<E>(String)` | すべて `-> Attr<E>`、none |\n| 型付き属性 | `ui.disabled<E>(Bool)`、`ui.checked<E>(Bool)`、`ui.required<E>(Bool)`、`ui.value<E>(String)`、`ui.input_kind<E>(InputKind)`、`ui.href<E>(Url)` | すべて `-> Attr<E>`、none |\n| クリック／送信 | `ui.on_click<E>(event: E)`、`ui.on_submit<E>(event: E)` | `-> Attr<E>`、none。`E: Copyable`、発火ごとにイベントを複製 |\n| 入力／チェック | `ui.on_input<E>(map: InputMap<E>)`、`ui.on_check<E>(map: CheckMap<E>)` | `-> Attr<E>`、none。保存した変換関数の上限は none |\n| URL の検査 | `ui.url(value: String) -> Result<Url, UiError>` | none。許可規則は決定 4 |\n| 描画開始 | `ui.mount<M,E>(root: Root, model: M, program: Program<M,E>) -> Result<Mount, UiError>` | dom。成功なら root・model・program を所有、失敗なら消費した値を破棄 |\n| 明示終了 | `ui.unmount(mount: Mount) -> Unit` | dom。登録解除して所有値を破棄 |\n\n引数名を省略した表の単一型引数は `value` を引数名とする。`ui` の全操作は通常どおり intent・requires・ensures・effects を持つ標準操作として登録し、上記は簡略シグネチャである。新しい構文や標準 API は本 PR には実装しない。\n\n`Tag` の腕は `Div, Span, P, H1, H2, Ul, Ol, Li, Button, Label, Input, Textarea, Form, A`、`InputKind` は `Text, Password, Checkbox, Submit, Button`。`UiError` は `InvalidTree, InvalidUrl, LimitExceeded, HostFailure`。任意タグ・任意属性・SVG・custom elements・生の DOM ノード・ファイル入力・contenteditable は未対応。セレクターで任意 DOM を取得する API も設けない。\n\n## 決定 2: 純粋な view と明示的な更新\n\n例えばカウンターは次の形で記述する（新設する ui API を用いた将来の構文例）。\n\n```sigil\nmodule counter\n  targets browser\n  trust none\n\nstruct Model { count: Int }\nenum Event { Increment }\n\nfn view(model: &Model) -> ui.Node<Event>\n  intent \"現在値と加算ボタンを表示する\"\n  requires none\n  ensures none\n  effects none\n{\n  return ui.element(ui.Tag.Div, [], [\n    ui.text(ui.display(&model.count)),\n    ui.element(ui.Tag.Button, [ui.on_click(Event.Increment)], [ui.text(\"増やす\")]),\n  ]);\n}\n\nfn update(model: &mut Model, event: Event) -> Unit\n  intent \"イベントに応じてカウンターを増やす\"\n  requires none\n  ensures none\n  effects none\n{\n  match event {\n    Event.Increment => { model.count = model.count + 1; },\n  }\n}\n\nfn main(root: ui.Root) -> Result<ui.Mount, ui.UiError>\n  intent \"所有された描画領域にカウンターを開始する\"\n  requires none\n  ensures none\n  effects dom\n{\n  return ui.mount(root, Model { count: 0 }, ui.Program { view: view, update: update });\n}\n```\n\n初期化は `view(&model)`→木の検査→描画。イベント入口は DOM の最小ペイロードをコピーして `E` を作り、`update(&mut model, event)`→`view(&model)`→木の検査→再描画を一件ずつ同期実行する。`&mut M` の変更は既存規則どおり効果ではない。描画器・登録解除・DOM 読み出しを行うイベント入口には `dom` を宣言し、標準操作／生成する入口の効果情報にも残す。純粋な view が DOM の読み出しや I/O を行うことはない。\n\nコールバックの効果上限は `none`。フィールド型への代入で上限を検査し、呼び出し側はそのフィールド型の効果を含めて完全一致検査する。`dom`・`console` を起こす view、`state` を起こす update、効果を持つ入力変換は負例として拒否する。`List.map` 等を経由しても同じである。`console` は通常の入口外の関数では P2-1 同様に利用できるが、この保存コールバックの上限を広げない。\n\n`Shared`／`Cell` を使う書き換えには `state`、通信には `net.client`、応答待ちには `task.suspend`、タスクには既存 `task.*` を要求する規則を維持する。それらを宣言 UI の裏に隠さない。P2-2 の JS 対応集合は `none`・`console`・`dom` に限り、共有状態・通信・待機・タスクの実行 API は生成前に未対応として拒否する。単独所有 model の局所更新で三つの完了例は実現できる。通信を持つ更新や非同期コールバックは P2-3 等の別 ADR で対応集合を広げる。\n\n## 決定 3: イベントの寿命・再描画・破棄\n\n`Mount` が model・program・現行の木・イベント変換関数と捕捉値・DOM 登録を一意に所有する。DOM Event、target、JS の関数、借用は Sigil に渡さない。input の現在値を妥当性検査した String、checkbox を Bool にコピーする。クリックと submit は保存した E の複製を渡す。submit は常に `preventDefault` し、ブラウザの暗黙のフォーム送信を起こさない。on_click は Button、on_submit は Form、on_input は Input(Text/Password)／Textarea、on_check は Input(Checkbox) にだけ許可する。\n\n初版は差分描画・key による同一性を保証しない。木を前順に描画し、更新時は古い登録を解除して root の子を置換する。入力中の操作を成立させるため、フォーカスと選択範囲は root 内の一意な `id` と適合する入力型が新旧で一致するときだけ復元する。value／checked は model から毎回設定し、入力直後に model へ反映する。IME の composition 中は中間 input を配送せず、compositionend の確定値を一回配送し、同じ確定を続く input で二重配送しない。マウント外のフォーカスを変更しない。\n\n描画単位ごとの世代番号を登録に付ける。解除済み／古い世代のイベントは model に届かない。処理中に同じマウントへ再入しない。ホストが同期的に再入したら host failure とし、そのマウントを停止する。ブラウザの通常のイベントループは待機効果の隠蔽ではなく外部入口の呼び出しであり、Sigil の処理中に非同期処理を挟まない。\n\n新しい木を検査してから DOM を変更する。重複 id／不適合属性／上限超過は `InvalidTree`／`LimitExceeded`。初回は Result の Err、イベント中は停止として controller に記録する。update／view の契約違反・算術停止も停止とし、更新済み model をロールバックして継続しない。DOM 例外で一部反映した場合も、イベント登録をすべて解除して root を空にし、停止させる。最初の失敗を cleanup の二次失敗で上書きしない。\n\n`unmount` と controller の dispose は登録解除→DOM の切り離し→現行木と捕捉値・program・model の破棄→Root の権利解放を行う。通常のスコープ終了でも Mount の組み込み破棄で同じ cleanup を実行する。DOM を取り除く資源破棄には `dom` が必要で、暗黙 Drop の効果も呼び出し側に伝播させ完全一致検査する（メモリ解放自体に効果は加えない）。この契約を表すため必要な SIR の変更は実装前に別の契約変更 PR とする。\n\n所有値の Move／Drop／cleanup、部分移動・逆局所順・欄順・異常停止と `--trace-drops` は ADR 0039 決定 3 を維持する。GC／FinalizationRegistry に登録解除や捕捉値の破棄時点を委ねない。切り離された古いノードの通知・二重 dispose は無害で、破棄を二重実行しない。タブ強制終了／ホストのメモリ枯渇による cleanup 非保証は通常停止と区別する。\n\n## 決定 4: typed DOM・許可属性・URL・HTML/CSS\n\nテキストは `createTextNode`／`textContent`、入力値は DOM の value／checked プロパティで設定する。`<>&\"'` を含む値をマークアップやスクリプトとして解釈しない。HTML シリアライズ経路を将来設けるなら文脈に沿って escaping するが、初版に `innerHTML`・`outerHTML`・`insertAdjacentHTML`・`eval`・Function・任意 JS／HTML の文字列入口を設けない。\n\n通常属性は id・class・title、Label の for、フォーム部品の name・placeholder・required・disabled、Input の type／value／checked、Textarea の value、A の href だけ。属性は要素ごとの上記用途に限り、一つの要素で同じ属性・イベントを重複させない。Input は子なし、Textarea は value を使い子なし。Button は明示 Submit 型でない限り DOM type=button とする。form の action／method、任意の on*・style・src・srcdoc・data-*・aria-*・target・download は許可しない。属性名を文字列から作る API はない。\n\n`ui.url` は `/` で始まるオリジン内の絶対パス（`//` は不可）または `#` で始まるフラグメントだけを許す。空値、制御文字・空白・バックスラッシュ・不正な %HH、percent decode 後にこれらや先頭 `//` が現れる値、スキーム付き／相対 URL は拒否する。ページの base URL に依存させず、host が渡す document の origin を基準に解決し、同一 origin を再確認する。`javascript:`・`data:`・外部 origin を通さない。href はユーザーのリンク操作による移動だけを許し、自動 fetch・リソース読み込みを追加しない。HTTP の画面遷移と Sigil の `net.client` 操作を混同しない。\n\n配置・装飾は通常の HTML と CSS、許可された class/id で行う。所有者が用意する静的 HTML に root と CSS を置く。ui は CSS 文字列・外部 stylesheet URL を受け取らず、ホストがロードした CSS 自体は信頼境界外である。CSS まで安全に隔離したと主張しない。SSR・hydration・ルーティング・UI ライブラリ互換・自動資産配信は必須にしない。\n\n## 決定 5: 入力検証・数値・文字列 ABI\n\n入力は常に未検証 String／Bool として event に入れ、update で `String.parse_int` と `type Age = Int where self >= 0 && self <= 150;` の `Age.check` 等を Result として処理する。不正入力はモデルのエラー欄に保存して ui.text で表示し、有効な値への更新と分ける。requires／ensures と篩型の実行時検査を省かず、型検査成功を入力条件の証明と表示しない。UI の required/type 表示を検証の根拠にしない。将来サーバーへ送信する際も、受信サーバーで構造・篩型・件数・サイズ・認証を再検証する。UI 検証をサーバーの信頼境界に使わない。\n\nInt は P2-1 と同じ i64 BigInt、検査算術・添字変換を維持する。Float は binary64 Number、NaN／±inf／-0 を維持し、表示は標準 Displayable、入力との変換を DOM／JS の暗黙の Number 変換に任せない。文字列 ABI も ADR 0039 決定 2 を維持し、妥当な UTF-16（Unicode スカラー列）、正規化なし、len はスカラー数、UTF-8 は厳格変換とする。DOM からの孤立サロゲートは置換せず境界失敗にする。補助平面・結合文字・改行をそのまま表示する。\n\n初版のマウント上限は木の深さ 256、Node 数 10000、各要素の属性数 32、単一文字列の UTF-8 サイズ 1 MiB、木全体の文字列合計 8 MiB、URL 4096 UTF-8 bytes とする。検査・描画・破棄は深さに応じた明示スタックを使い、JS スタックへの依存を避ける。DOM の選択範囲の UTF-16 添字は JS ホスト内の不透明な値で、Sigil の String.len／Int と混同しない。入力取り込みも割り当て前にサイズを検査する。\n\n## 決定 6: ホスト呼び出し・CLI・診断\n\nP2-1 の通常の `invoke(args, host)` と値 ABI を維持し、Root／Mount／Node／関数値をその汎用境界で受け渡さない。UI 用だけ明示モードを追加する。\n\n```text\nsigil build --emit js --ui [--root <根>] [--trace-drops] <ファイル> <関数> -o <出力.mjs>\n```\n\n`--ui` の入口は `fn(ui.Root) -> Result<ui.Mount, ui.UiError>`、effects dom の一つに限定し、引数の型・戻り値・効果を生成前に検査する。生成した module は `mount(rootElement, host)` を export し、一つの空の Element を Root として入口へ渡す。生成モジュールは document を暗黙取得せず、rootElement の ownerDocument だけを使う。rootElement は既存のマウントと重複せず、接続済み・同じ realm・空であることを検査する。html／head／body を root にしない。root の範囲外を変更する権利は渡さない。\n\n戻りは同期 `{ok:true, controller}` または `{ok:false, failure}`。controller は JS 側の `dispose()` と `status()` のみを公開し、Sigil の値を外へ漏らさない。status は running／disposed／failed とコピーした failure 情報、dispose は冪等で同期の結果を返す。失敗の kind は P2-1 の entry／stop／host／internal を維持し、ui の Result の Err は kind=entry と UiError を含める。イベント中の失敗は status に保存し、新しいイベントを拒否する。イベントを任意 JS から注入する API は設けない。\n\nDOM ホスト呼び出しは生成した閉じたアダプター内の createElement・createTextNode・setAttribute（許可一覧のみ）・value/checked 設定・replaceChildren・add/removeEventListener・preventDefault・focus/selection の読み書きだけ。アダプターは DOM Event を保持しない。これらは `dom` の実装で、`foreign` や利用者の trust base を追加しない。ホストの任意コードを Sigil の検査で隔離したことにはしない。Node.js／npm／任意 FFI・動的 import・Wasm を要求しない。`host.log` と `host.traceDrop` は P2-1 と同じ必要時だけの同期能力で、Promise・例外・再入は境界失敗。DOM API からの例外も cleanup に接続する。\n\n通常の --emit js は P2-1 のまま、--emit native と既定 native、--root の解決も維持。native の --ui、未知・重複・矛盾したオプション、不正な入口は終了 1、成功は 0。`sigil run` をブラウザ起動コマンドに変えない。HTML/CSS 自動生成・配信 CLI は足さない。\n\n通常の型・所有権・効果検査と SIR 検証後、生成前に入口・callback・契約・cleanup の依存閉包を走査する。未対応の型／操作／効果は位置・依存元・出力先 js を含めて診断し、部分成果物を残さず既存出力も上書きしない。Shared／Cell・通信・待機、サーバー専用操作、未対応イベントと任意属性をダミー値や別出力への fallback で補わない。Node の意味検査は描画前、静的に不正と判定できるものは生成前に診断する。\n\n## 決定 7: P2-2 の完了の確かめ方\n\n| 確認 | 必要な正常例・負例と観測 |\n|---|---|\n| カウンター | 実ブラウザで複数回クリックし状態と表示が一致。update のオーバーフロー・view の契約違反で停止し、登録と所有値が解放される |\n| 入力検証 | 入力→event→parse_int／篩型→成功値またはエラー表示。空・負数・上限超過・巨大値、IME 確定、チェック状態、focus／選択を確認。submit で暗黙通信しない |\n| 一覧更新 | model の List を追加・削除・並べ替えて再描画。古い要素のイベントが届かず、新しい要素だけが反応。key 最適化なしでも正しい表示になる |\n| 効果検査 | 純粋 view/update/input へ dom／state／console／net.client／task.suspend を入れた負例、dom を欠く描画・イベント入口・暗黙破棄を拒否。余分な宣言も完全一致で拒否 |\n| 安全な表示 | `<script>`・`<img onerror=...>`・引用符・&・補助平面・結合文字が文字として表示され、要素やコードにならない。禁止属性・URL・孤立サロゲート・上限超過は DOM 更新前に拒否 |\n| 寿命とホスト | 初期化失敗、連続再描画、unmount、二重 dispose、古いイベント、ホスト例外／再入、言語停止時に登録解除と破棄を一回実施。root 外に変更なし |\n| 核の一致 | P2-1 の数値・文字列・契約・所有権の比較試験を維持。純粋 update/view の結果（木を標準の型付き構造へ正規化）と破棄列を SIR 側の期待値・実行結果と比較。DOM 統合は実ブラウザで別に検証 |\n\nChromium／Firefox／WebKit で最低対応版を記録し、同じ三例を Node.js・Wasm なしで操作できることを要求する。UI 操作と拒否例は自動ブラウザ試験、標準操作の全許可一覧は正常例と必要な失敗例で確かめる。表示画面だけや Node.js での成功だけを完了としない。P2-4 で流用できるホスト境界と例を残すが、Wasm の実装を先取りしない。\n\n## 影響\n\n標準 ui の型と効果付き資源破棄、JS の対応集合・閉じた DOM アダプター・ブラウザ適合試験が必要になる。新しい信頼基盤や依存の包括承認ではない。必要な AST／SIR 契約変更は別 PR とし、契約変更→ADR→実装→サンプル・テストの順を守る。本 Issue は ADR だけの PR 作成で完了し、この検証表の実装は含めない。P2-3 以降や既存 ADR の改訂、P1 の公開前課題 #547〜#552 は本 PR で変更・再起票しない。\n\n",
  "questions": {
    "Model": {
      "type": "choice",
      "criteria": {
        "pure_owned": "草稿の所有model、純粋view/update/入力変換、dom付き同期描画入口を採用。保存callback上限none、共有状態・通信・待機は規則維持し初版出力では拒否",
        "effectful": "共有状態・通信・非同期callbackも初版UIに含める",
        "mutable_dom": "利用者が直接DOMを変更するモデルを初版にする"
      }
    },
    "Safety": {
      "type": "choice",
      "criteria": {
        "typed": "草稿の閉じたTag/Attr、テキストDOM、限定URL、明示入力検証/サーバー再検証/上限、HTML/CSSの責務分離を採用",
        "raw": "任意属性とHTML/JS文字列も許可",
        "defer": "URL/属性/入力境界は実装者に一任"
      }
    },
    "Lifetime": {
      "type": "choice",
      "criteria": {
        "owned": "草稿のRoot/Mount所有、世代で古いイベント拒否、登録解除と明示cleanup、dom付き資源破棄契約と別契約PR、再入停止を採用",
        "gc": "GC任せで登録と所有値を回収",
        "retain": "古いcallbackを残し任意非同期再入を許す"
      }
    },
    "Completion": {
      "type": "choice",
      "criteria": {
        "enumerated": "草稿の構文/型/操作の閉じた一覧、P2-1値ABI維持、閉じたホスト、明示--uiと三ブラウザ三例/負例を採用",
        "samples": "サンプルが動けばAPIとABI詳細は未確定のまま完了",
        "expand": "P2-3通信やSSRをこのADR/実装で同時に含める"
      }
    }
  }
}
```

### 初回の応答

```json
{
  "model": "jev-1.13.0",
  "answers": {
    "Model": {
      "type": "choice",
      "choice": "pure_owned",
      "confidence": 1.0,
      "probabilities": {
        "pure_owned": 1.0,
        "effectful": 0.0,
        "mutable_dom": 0.0
      }
    },
    "Safety": {
      "type": "choice",
      "choice": "typed",
      "confidence": 1.0,
      "probabilities": {
        "typed": 1.0,
        "raw": 0.0,
        "defer": 0.0
      }
    },
    "Lifetime": {
      "type": "choice",
      "choice": "owned",
      "confidence": 1.0,
      "probabilities": {
        "owned": 1.0,
        "gc": 0.0,
        "retain": 0.0
      }
    },
    "Completion": {
      "type": "choice",
      "choice": "enumerated",
      "confidence": 1.0,
      "probabilities": {
        "enumerated": 1.0,
        "samples": 0.0,
        "expand": 0.0
      }
    }
  },
  "usage": {
    "input_tokens": 9084,
    "output_tokens": 153
  }
}
```

### 最終案の入力

```json
{
  "model": "jev-1.13.0",
  "state": "評価軸（固定）: SigilはAIが実装し人間は仕様だけをレビューする（ADR0001）。所有者はIssue557でP2-2 UIの個別ADR0040と索引だけを指示し、実装・spec・既存ADR・バックログの変更を禁止。2026-11-16指示により正式判定はtypesafe-aiのみ。ADR0038の純粋view、model/event/update、dom等の実効果、typed DOMとtext escaping、既存state/net.client/task.suspend規則、入力のサーバー再検証、HTML/CSSを守る。ADR0039の核、BigInt i64、binary64、Unicode/UTF8、所有値Drop/cleanupとホスト失敗、明示CLIを維持。新JSXや効果カテゴリを追加せず、既存関数型フィールド規則でnone上限のcallbackを保存。以下草稿の判断がこの理念と指示に沿って明示的で検証可能かを評価する。確率は証明でなく設計判断の補助。\n\n# 0040: P2-2 UI の記述モデル\n\n- **状態**: 提案（typesafe-ai の正式判定を末尾に記録。別系統のレビュー前）\n- **日付**: 2026-11-17（JST）\n- **対象**: [Issue #557](https://github.com/goodnasubi/sigil/issues/557)、レーン E\n\n## 背景\n\n[ADR 0038](0038-p2-scope.md) の二番目の段 P2-2 を、[ADR 0039](0039-p2-1-javascript-output.md) の JS 出力の上に具体化する。AI が実装し、人間が仕様だけをレビューする原則（[ADR 0001](0001-vision-and-scope.md)）に従い、表示・状態遷移・作用の境界を仕様で読めるようにする。\n\n起草の基準は `main` の `3748e33`。0040 は main のファイル・索引とオープン PR で未使用を確認した。本 PR は本 ADR の新規作成と索引追加だけである。以下は将来の API・CLI の決定であり、現行の処理系や `sigil spec` の対応機能を意味しない。\n\n## 選択肢と決定\n\n| 判断 | 採用する案 | 他案を採用しない理由 |\n|---|---|---|\n| 表示 | 純粋な `view` が型付きの木を返し、明示的な `model`・`event`・`update` で更新 | DOM の直接変更を利用者の通常 API にすると状態と表示が乖離する。JSX・React 互換は新しい構文と互換性の責務が増える |\n| イベント | 所有されたマウントの中で同期的に一件ずつ更新。保存するコールバックは純粋 | 任意の非同期クロージャや隠れた共有状態は寿命と効果を追えなくする |\n| 安全性 | typed DOM、許可一覧、文字列のテキスト表示、入力の明示検証 | HTML／JS 文字列注入と任意属性は、表示値を実行権限に変えてしまう |\n| 実装範囲 | P2-1 の核に下記 UI API と `dom` を加える | 通信・共有状態・待機を同時実装すると P2-3 と並行処理の責務を先取りする |\n\n## 決定 1: 構文・型・標準操作の対応集合\n\n新しい JSX 構文・効果カテゴリは加えない。`targets browser`、既存の関数の仕様四節・構造体・列挙型・総称型・篩型、リテラル・一覧・`match`・借用・局所代入・関数値・`move` クロージャを用いる。構文・型・標準操作の核は ADR 0039 決定 1 の許可一覧をそのまま含める（数値／Bool／String／Bytes／List／Option／Result／組／利用者型、契約、標準の文字列・一覧操作、console）。以下だけを追加する。\n\n`std.ui` は browser 専用の標準モジュールとし、公開名は `ui`。`Root` と `Mount` は複製・比較・共有・送信できない所有資源、`Node<E>` と `Attr<E>` は所有された宣言値とする。`Tag`・`InputKind`・`UiError` は閉じた列挙型、`Url` は検査済みの不透明な所有文字列。`E` は借用・関数・ホスト資源を含まないイベントの型とする。`M` も借用・ホスト資源を含まない所有型とし、コールバックをモデルに格納しない。関数値を型引数に直接入れない既存規則を維持する。\n\n保存する関数は、既存の関数型をフィールドに置く規則（[ADR 0022](0022-type-identity-traits-and-function-types.md) 決定 3）で次の入れ物に収める。\n\n```sigil\nstruct Program<M, E> {\n  view: fn(&M) -> Node<E> effects none,\n  update: fn(&mut M, E) -> Unit effects none,\n}\nstruct InputMap<E> {\n  event: fn(String) -> E effects none,\n}\nstruct CheckMap<E> {\n  event: fn(Bool) -> E effects none,\n}\n```\n\nこれらは `std.ui` 内の宣言の形であり、利用者は `ui.Program` 等で参照する。`Node`／`Attr` の内部表現は公開しない。借用の捕捉は禁止、保存する `move` クロージャの捕捉値は既存どおり Sendable・Shareable で不変、関数値自体は複製しない。API の対応一覧は次で閉じる。表の型引数・借用は通常の Sigil のもの、`none` は効果なしを表す。\n\n| 操作 | シグネチャ | 効果・条件 |\n|---|---|---|\n| テキスト | `ui.text<E>(value: String) -> Node<E>` | none。HTML として解釈しない |\n| 表示への変換 | `ui.display<T: Displayable>(value: &T) -> String` | none。console と同じ標準表示 |\n| 要素 | `ui.element<E>(tag: Tag, attrs: List<Attr<E>>, children: List<Node<E>>) -> Node<E>` | none。属性と子の適合は描画前に検査 |\n| 一覧 | `ui.fragment<E>(children: List<Node<E>>) -> Node<E>` | none。List の `map` やループで作る。key／差分 API は加えない |\n| 通常属性 | `ui.id<E>(String)`、`ui.class_name<E>(String)`、`ui.title<E>(String)`、`ui.label_for<E>(String)`、`ui.name<E>(String)`、`ui.placeholder<E>(String)` | すべて `-> Attr<E>`、none |\n| 型付き属性 | `ui.disabled<E>(Bool)`、`ui.checked<E>(Bool)`、`ui.required<E>(Bool)`、`ui.value<E>(String)`、`ui.input_kind<E>(InputKind)`、`ui.href<E>(Url)` | すべて `-> Attr<E>`、none |\n| クリック／送信 | `ui.on_click<E>(event: E)`、`ui.on_submit<E>(event: E)` | `-> Attr<E>`、none。`E: Copyable`、発火ごとにイベントを複製 |\n| 入力／チェック | `ui.on_input<E>(map: InputMap<E>)`、`ui.on_check<E>(map: CheckMap<E>)` | `-> Attr<E>`、none。保存した変換関数の上限は none |\n| URL の検査 | `ui.url(value: String) -> Result<Url, UiError>` | none。許可規則は決定 4 |\n| 描画開始 | `ui.mount<M,E>(root: Root, model: M, program: Program<M,E>) -> Result<Mount, UiError>` | dom。成功なら root・model・program を所有、失敗なら消費した値を破棄 |\n| 明示終了 | `ui.unmount(mount: Mount) -> Unit` | dom。登録解除して所有値を破棄 |\n\n引数名を省略した表の単一型引数は `value` を引数名とする。`ui` の全操作は通常どおり intent・requires・ensures・effects を持つ標準操作として登録し、上記は簡略シグネチャである。新しい構文や標準 API は本 PR には実装しない。\n\n`Tag` の腕は `Div, Span, P, H1, H2, Ul, Ol, Li, Button, Label, Input, Textarea, Form, A`、`InputKind` は `Text, Password, Checkbox, Submit, Button`。`UiError` は `InvalidTree, InvalidUrl, LimitExceeded, HostFailure`。任意タグ・任意属性・SVG・custom elements・生の DOM ノード・ファイル入力・contenteditable は未対応。セレクターで任意 DOM を取得する API も設けない。\n\n## 決定 2: 純粋な view と明示的な更新\n\n例えばカウンターは次の形で記述する（新設する ui API を用いた将来の構文例）。\n\n```sigil\nmodule counter\n  targets browser\n  trust none\n\nstruct Model { count: Int }\nenum Event { Increment }\n\nfn view(model: &Model) -> ui.Node<Event>\n  intent \"現在値と加算ボタンを表示する\"\n  requires none\n  ensures none\n  effects none\n{\n  return ui.element(ui.Tag.Div, [], [\n    ui.text(ui.display(&model.count)),\n    ui.element(ui.Tag.Button, [ui.on_click(Event.Increment)], [ui.text(\"増やす\")]),\n  ]);\n}\n\nfn update(model: &mut Model, event: Event) -> Unit\n  intent \"イベントに応じてカウンターを増やす\"\n  requires none\n  ensures none\n  effects none\n{\n  match event {\n    Event.Increment => { model.count = model.count + 1; },\n  }\n}\n\nfn main(root: ui.Root) -> Result<ui.Mount, ui.UiError>\n  intent \"所有された描画領域にカウンターを開始する\"\n  requires none\n  ensures none\n  effects dom\n{\n  return ui.mount(root, Model { count: 0 }, ui.Program { view: view, update: update });\n}\n```\n\n初期化は `view(&model)`→木の検査→描画。イベント入口は DOM の最小ペイロードをコピーして `E` を作り、`update(&mut model, event)`→`view(&model)`→木の検査→再描画を一件ずつ同期実行する。`&mut M` の変更は既存規則どおり効果ではない。描画器・登録解除・DOM 読み出しを行うイベント入口には `dom` を宣言し、標準操作／生成する入口の効果情報にも残す。純粋な view が DOM の読み出しや I/O を行うことはない。\n\nコールバックの効果上限は `none`。フィールド型への代入で上限を検査し、呼び出し側はそのフィールド型の効果を含めて完全一致検査する。`dom`・`console` を起こす view、`state` を起こす update、効果を持つ入力変換は負例として拒否する。`List.map` 等を経由しても同じである。`console` は通常の入口外の関数では P2-1 同様に利用できるが、この保存コールバックの上限を広げない。\n\n`Shared`／`Cell` を使う書き換えには `state`、通信には `net.client`、応答待ちには `task.suspend`、タスクには既存 `task.*` を要求する規則を維持する。それらを宣言 UI の裏に隠さない。P2-2 の JS 対応集合は `none`・`console`・`dom` に限り、共有状態・通信・待機・タスクの実行 API は生成前に未対応として拒否する。単独所有 model の局所更新で三つの完了例は実現できる。通信を持つ更新や非同期コールバックは P2-3 等の別 ADR で対応集合を広げる。\n\n## 決定 3: イベントの寿命・再描画・破棄\n\n`Mount` が model・program・現行の木・イベント変換関数と捕捉値・DOM 登録を一意に所有する。DOM Event、target、JS の関数、借用は Sigil に渡さない。input の現在値を妥当性検査した String、checkbox を Bool にコピーする。クリックと submit は保存した E の複製を渡す。submit は常に `preventDefault` し、ブラウザの暗黙のフォーム送信を起こさない。on_click は Button、on_submit は Form、on_input は Input(Text/Password)／Textarea、on_check は Input(Checkbox) にだけ許可する。\n\n初版は差分描画・key による同一性を保証しない。木を前順に描画し、更新時は古い登録を解除して root の子を置換する。入力中の操作を成立させるため、フォーカスと選択範囲は root 内の一意な `id` と適合する入力型が新旧で一致するときだけ復元する。value／checked は model から毎回設定し、入力直後に model へ反映する。IME の composition 中は中間 input を配送せず、compositionend の確定値を一回配送し、同じ確定を続く input で二重配送しない。マウント外のフォーカスを変更しない。\n\n描画単位ごとの世代番号を登録に付ける。解除済み／古い世代のイベントは model に届かない。処理中に同じマウントへ再入しない。ホストが同期的に再入したら host failure とし、そのマウントを停止する。ブラウザの通常のイベントループは待機効果の隠蔽ではなく外部入口の呼び出しであり、Sigil の処理中に非同期処理を挟まない。\n\n新しい木を検査してから DOM を変更する。重複 id／不適合属性／上限超過は `InvalidTree`／`LimitExceeded`。初回は Result の Err、イベント中は停止として controller に記録する。update／view の契約違反・算術停止も停止とし、更新済み model をロールバックして継続しない。DOM 例外で一部反映した場合も、イベント登録をすべて解除して root を空にし、停止させる。最初の失敗を cleanup の二次失敗で上書きしない。\n\n`unmount` と controller の dispose は登録解除→DOM の切り離し→現行木と捕捉値・program・model の破棄→Root の権利解放を行う。通常のスコープ終了でも Mount の組み込み破棄で同じ cleanup を実行する。DOM を取り除く資源破棄には `dom` が必要で、暗黙 Drop の効果も呼び出し側に伝播させ完全一致検査する（メモリ解放自体に効果は加えない）。この契約を表すため必要な SIR の変更は実装前に別の契約変更 PR とする。\n\n所有値の Move／Drop／cleanup、部分移動・逆局所順・欄順・異常停止と `--trace-drops` は ADR 0039 決定 3 を維持する。GC／FinalizationRegistry に登録解除や捕捉値の破棄時点を委ねない。切り離された古いノードの通知・二重 dispose は無害で、破棄を二重実行しない。タブ強制終了／ホストのメモリ枯渇による cleanup 非保証は通常停止と区別する。\n\n## 決定 4: typed DOM・許可属性・URL・HTML/CSS\n\nテキストは `createTextNode`／`textContent`、入力値は DOM の value／checked プロパティで設定する。`<>&\"'` を含む値をマークアップやスクリプトとして解釈しない。HTML シリアライズ経路を将来設けるなら文脈に沿って escaping するが、初版に `innerHTML`・`outerHTML`・`insertAdjacentHTML`・`eval`・Function・任意 JS／HTML の文字列入口を設けない。\n\n通常属性は id・class・title、Label の for、フォーム部品の name・placeholder・required・disabled、Input の type／value／checked、Textarea の value、A の href だけ。属性は要素ごとの上記用途に限り、一つの要素で同じ属性・イベントを重複させない。Input は子なし、Textarea は value を使い子なし。Button は常に DOM type=button とし、送信ボタンは Input(Submit) で表す。form の action／method、任意の on*・style・src・srcdoc・data-*・aria-*・target・download は許可しない。属性名を文字列から作る API はない。\n\n`ui.url` は `/` で始まるオリジン内の絶対パス（`//` は不可）または `#` で始まるフラグメントだけを許す。空値、制御文字・空白・バックスラッシュ・不正な %HH、percent decode 後にこれらや先頭 `//` が現れる値、スキーム付き／相対 URL は拒否する。ページの base URL に依存させず、host が渡す document の origin を基準に解決し、同一 origin を再確認する。`javascript:`・`data:`・外部 origin を通さない。href はユーザーのリンク操作による移動だけを許し、自動 fetch・リソース読み込みを追加しない。HTTP の画面遷移と Sigil の `net.client` 操作を混同しない。\n\n配置・装飾は通常の HTML と CSS、許可された class/id で行う。所有者が用意する静的 HTML に root と CSS を置く。ui は CSS 文字列・外部 stylesheet URL を受け取らず、ホストがロードした CSS 自体は信頼境界外である。CSS まで安全に隔離したと主張しない。SSR・hydration・ルーティング・UI ライブラリ互換・自動資産配信は必須にしない。\n\n## 決定 5: 入力検証・数値・文字列 ABI\n\n入力は常に未検証 String／Bool として event に入れ、update で `String.parse_int` と `type Age = Int where self >= 0 && self <= 150;` の `Age.check` 等を Result として処理する。不正入力はモデルのエラー欄に保存して ui.text で表示し、有効な値への更新と分ける。requires／ensures と篩型の実行時検査を省かず、型検査成功を入力条件の証明と表示しない。UI の required/type 表示を検証の根拠にしない。将来サーバーへ送信する際も、受信サーバーで構造・篩型・件数・サイズ・認証を再検証する。UI 検証をサーバーの信頼境界に使わない。\n\nInt は P2-1 と同じ i64 BigInt、検査算術・添字変換を維持する。Float は binary64 Number、NaN／±inf／-0 を維持し、表示は標準 Displayable、入力との変換を DOM／JS の暗黙の Number 変換に任せない。文字列 ABI も ADR 0039 決定 2 を維持し、妥当な UTF-16（Unicode スカラー列）、正規化なし、len はスカラー数、UTF-8 は厳格変換とする。DOM からの孤立サロゲートは置換せず境界失敗にする。補助平面・結合文字・改行をそのまま表示する。\n\n初版のマウント上限は木の深さ 256、Node 数 10000、各要素の属性数 32、単一文字列の UTF-8 サイズ 1 MiB、木全体の文字列合計 8 MiB、URL 4096 UTF-8 bytes とする。検査・描画・破棄は深さに応じた明示スタックを使い、JS スタックへの依存を避ける。DOM の選択範囲の UTF-16 添字は JS ホスト内の不透明な値で、Sigil の String.len／Int と混同しない。入力取り込みも割り当て前にサイズを検査する。\n\n## 決定 6: ホスト呼び出し・CLI・診断\n\nP2-1 の通常の `invoke(args, host)` と値 ABI を維持し、Root／Mount／Node／関数値をその汎用境界で受け渡さない。UI 用だけ明示モードを追加する。\n\n```text\nsigil build --emit js --ui [--root <根>] [--trace-drops] <ファイル> <関数> -o <出力.mjs>\n```\n\n`--ui` の入口は `fn(ui.Root) -> Result<ui.Mount, ui.UiError>`、effects dom の一つに限定し、引数の型・戻り値・効果を生成前に検査する。生成した module は `mount(rootElement, host)` を export し、一つの空の Element を Root として入口へ渡す。生成モジュールは document を暗黙取得せず、rootElement の ownerDocument だけを使う。rootElement は既存のマウントと重複せず、接続済み・同じ realm・空であることを検査する。html／head／body を root にしない。root の範囲外を変更する権利は渡さない。\n\n戻りは同期 `{ok:true, controller}` または `{ok:false, failure}`。controller は JS 側の `dispose()` と `status()` のみを公開し、Sigil の値を外へ漏らさない。status は running／disposed／failed とコピーした failure 情報、dispose は冪等で同期の結果を返す。失敗の kind は P2-1 の entry／stop／host／internal を維持し、ui の Result の Err は kind=entry と UiError を含める。イベント中の失敗は status に保存し、新しいイベントを拒否する。イベントを任意 JS から注入する API は設けない。\n\nDOM ホスト呼び出しは生成した閉じたアダプター内の createElement・createTextNode・setAttribute（許可一覧のみ）・value/checked 設定・replaceChildren・add/removeEventListener・preventDefault・focus/selection の読み書きだけ。アダプターは DOM Event を保持しない。これらは `dom` の実装で、`foreign` や利用者の trust base を追加しない。ホストの任意コードを Sigil の検査で隔離したことにはしない。Node.js／npm／任意 FFI・動的 import・Wasm を要求しない。`host.log` と `host.traceDrop` は P2-1 と同じ必要時だけの同期能力で、Promise・例外・再入は境界失敗。DOM API からの例外も cleanup に接続する。\n\n通常の --emit js は P2-1 のまま、--emit native と既定 native、--root の解決も維持。native の --ui、未知・重複・矛盾したオプション、不正な入口は終了 1、成功は 0。`sigil run` をブラウザ起動コマンドに変えない。HTML/CSS 自動生成・配信 CLI は足さない。\n\n通常の型・所有権・効果検査と SIR 検証後、生成前に入口・callback・契約・cleanup の依存閉包を走査する。未対応の型／操作／効果は位置・依存元・出力先 js を含めて診断し、部分成果物を残さず既存出力も上書きしない。Shared／Cell・通信・待機、サーバー専用操作、未対応イベントと任意属性をダミー値や別出力への fallback で補わない。Node の意味検査は描画前、静的に不正と判定できるものは生成前に診断する。\n\n## 決定 7: P2-2 の完了の確かめ方\n\n| 確認 | 必要な正常例・負例と観測 |\n|---|---|\n| カウンター | 実ブラウザで複数回クリックし状態と表示が一致。update のオーバーフロー・view の契約違反で停止し、登録と所有値が解放される |\n| 入力検証 | 入力→event→parse_int／篩型→成功値またはエラー表示。空・負数・上限超過・巨大値、IME 確定、チェック状態、focus／選択を確認。submit で暗黙通信しない |\n| 一覧更新 | model の List を追加・削除・並べ替えて再描画。古い要素のイベントが届かず、新しい要素だけが反応。key 最適化なしでも正しい表示になる |\n| 効果検査 | 純粋 view/update/input へ dom／state／console／net.client／task.suspend を入れた負例、dom を欠く描画・イベント入口・暗黙破棄を拒否。余分な宣言も完全一致で拒否 |\n| 安全な表示 | `<script>`・`<img onerror=...>`・引用符・&・補助平面・結合文字が文字として表示され、要素やコードにならない。禁止属性・URL・孤立サロゲート・上限超過は DOM 更新前に拒否 |\n| 寿命とホスト | 初期化失敗、連続再描画、unmount、二重 dispose、古いイベント、ホスト例外／再入、言語停止時に登録解除と破棄を一回実施。root 外に変更なし |\n| 核の一致 | P2-1 の数値・文字列・契約・所有権の比較試験を維持。純粋 update/view の結果（木を標準の型付き構造へ正規化）と破棄列を SIR 側の期待値・実行結果と比較。DOM 統合は実ブラウザで別に検証 |\n\nChromium／Firefox／WebKit で最低対応版を記録し、同じ三例を Node.js・Wasm なしで操作できることを要求する。UI 操作と拒否例は自動ブラウザ試験、標準操作の全許可一覧は正常例と必要な失敗例で確かめる。表示画面だけや Node.js での成功だけを完了としない。P2-4 で流用できるホスト境界と例を残すが、Wasm の実装を先取りしない。\n\n## 影響\n\n標準 ui の型と効果付き資源破棄、JS の対応集合・閉じた DOM アダプター・ブラウザ適合試験が必要になる。新しい信頼基盤や依存の包括承認ではない。必要な AST／SIR 契約変更は別 PR とし、契約変更→ADR→実装→サンプル・テストの順を守る。本 Issue は ADR だけの PR 作成で完了し、この検証表の実装は含めない。P2-3 以降や既存 ADR の改訂、P1 の公開前課題 #547〜#552 は本 PR で変更・再起票しない。\n\n",
  "questions": {
    "Model": {
      "type": "choice",
      "criteria": {
        "pure_owned": "草稿の所有model、純粋view/update/入力変換、dom付き同期描画入口を採用。保存callback上限none、共有状態・通信・待機は規則維持し初版出力では拒否",
        "effectful": "共有状態・通信・非同期callbackも初版UIに含める",
        "mutable_dom": "利用者が直接DOMを変更するモデルを初版にする"
      }
    },
    "Safety": {
      "type": "choice",
      "criteria": {
        "typed": "草稿の閉じたTag/Attr、テキストDOM、限定URL、明示入力検証/サーバー再検証/上限、HTML/CSSの責務分離を採用",
        "raw": "任意属性とHTML/JS文字列も許可",
        "defer": "URL/属性/入力境界は実装者に一任"
      }
    },
    "Lifetime": {
      "type": "choice",
      "criteria": {
        "owned": "草稿のRoot/Mount所有、世代で古いイベント拒否、登録解除と明示cleanup、dom付き資源破棄契約と別契約PR、再入停止を採用",
        "gc": "GC任せで登録と所有値を回収",
        "retain": "古いcallbackを残し任意非同期再入を許す"
      }
    },
    "Completion": {
      "type": "choice",
      "criteria": {
        "enumerated": "草稿の構文/型/操作の閉じた一覧、P2-1値ABI維持、閉じたホスト、明示--uiと三ブラウザ三例/負例を採用",
        "samples": "サンプルが動けばAPIとABI詳細は未確定のまま完了",
        "expand": "P2-3通信やSSRをこのADR/実装で同時に含める"
      }
    }
  }
}
```

### 最終案の応答

```json
{
  "model": "jev-1.13.0",
  "answers": {
    "Model": {
      "type": "choice",
      "choice": "pure_owned",
      "confidence": 1.0,
      "probabilities": {
        "pure_owned": 1.0,
        "effectful": 0.0,
        "mutable_dom": 0.0
      }
    },
    "Safety": {
      "type": "choice",
      "choice": "typed",
      "confidence": 1.0,
      "probabilities": {
        "typed": 1.0,
        "raw": 0.0,
        "defer": 0.0
      }
    },
    "Lifetime": {
      "type": "choice",
      "choice": "owned",
      "confidence": 1.0,
      "probabilities": {
        "owned": 1.0,
        "gc": 0.0,
        "retain": 0.0
      }
    },
    "Completion": {
      "type": "choice",
      "choice": "enumerated",
      "confidence": 1.0,
      "probabilities": {
        "enumerated": 1.0,
        "samples": 0.0,
        "expand": 0.0
      }
    }
  },
  "usage": {
    "input_tokens": 9091,
    "output_tokens": 153
  }
}
```

## 型名のレビュー対応と正式判定（2026-11-17 JST）

[PR #558 のレビュー指摘](https://github.com/goodnasubi/sigil/pull/558#issuecomment-6923565701) に対し、型名を `Ui` 接頭辞付きの修飾なし名へ統一する案 (a) を採用した。理由は決定 1 のとおり。typesafe-ai（jev-1.13.0）は `prefixed_unqualified` を選び、確率 0.99、confidence 0.98。判定は正しさの証明ではない。Gemini Decisions は使用していない。

上の初回・最終案の入力と応答は、その時点の実記録として変更していない。そこに残る旧型名・修飾名は現行の決定ではなく、型名の決定・表・例は本対応後の本文を参照する。

### 型名判断の入力

```json
{
  "model": "jev-1.13.0",
  "state": "評価軸（固定）: SigilはAIが実装し人間が仕様だけをレビューする言語。書いたものから意味が一つに決まること、既存ADRの整合性、今回の範囲を優先する。所有者はPR #558のhead 73232c89へのレビュー要修正1点だけを対象ブランチで直し、新規PRとマージを行わず、範囲外は報告するよう指定した。対象差分はADR0040と索引一行。ADR0021決定3は名前を一つずつ取り込むU1を採用し、修飾はType.method/列挙変種との区別が難しいとしてU2/U3を却下。ADR0022決定1は型の同一性をモジュールと名前の組にするI2を採用するが、ソースは修飾しない型名のみ、別名と修飾構文は追加しない。既存標準型はHttpResponse/PgConn/AppRequestのように接頭辞を使う。ADR0040はstd.uiの型をNode/Attr/Tag/InputKind/Url/Root/Mount/Program/InputMap/CheckMap/UiErrorとし、例ではui.Nodeやui.Tag.Div等を使っており矛盾する。レビューは(a)型をUi接頭辞付きの修飾なし名に統一して例と表を直す、または(b)修飾型名を認める別判断としてADR0021/0022改訂を明示する、のどちらかを求めた。UI APIの関数ui.text等は標準の名前空間付き関数として維持できる。一般的なNode等と利用者型の衝突は接頭辞で減らせる。修飾構文を足す案は名前解決・構文の設計判断を広げる。既存の正式判定入力/応答は歴史的記録として保持し今回の判断入力/応答を追記する。",
  "questions": {
    "TypeNames": {
      "type": "choice",
      "criteria": {
        "prefixed_unqualified": "(a) UiNode/UiAttr/UiTag/UiInputKind/UiUrl/UiRoot/UiMount/UiProgram/UiInputMap/UiCheckMap/UiErrorへ統一し、決定・表・例を修正する。既存ADRのソース表記を維持し、ui.*関数はそのまま。",
        "qualified_revision": "(b) ui.Node等の修飾型名を認めるためADR0021/0022の改訂を別の判断として明示する。構文と名前解決の新設を伴う。"
      }
    }
  }
}
```

### 型名判断の応答

```json
{
  "model": "jev-1.13.0",
  "answers": {
    "TypeNames": {
      "type": "choice",
      "choice": "prefixed_unqualified",
      "confidence": 0.98,
      "probabilities": {
        "prefixed_unqualified": 0.99,
        "qualified_revision": 0.01
      }
    }
  },
  "usage": {
    "input_tokens": 1025,
    "output_tokens": 41
  }
}
```

## 段 7 追補（Issue #903、PR #902 レビュー P2 のフォローアップ）

- **P2(1) 古い世代の `compositionend`**: 再描画で置き換わった旧要素の `compositionend` が `m.commit` を立てると、新要素への次の同じ値の `input` を黙って捨てうる。`compositionend` の冒頭で `uiEvent` と同じ世代検査（`m.state !== "running" || h.gen !== m.gen`）を行い、古い世代は何も立てずに捨てる。偽 DOM の試験（`stale_generation_compositionend_does_not_swallow_the_next_input`）は修正前の実装で失敗し、修正後に成功する。
- **P2(2) id の無い入力要素**: 判断の手順（理念 → typesafe-ai jev-1.13.0）で **(a) 登録単位の見張り** を採る。取り消しは再描画を伴わないため、直後の同じ値の `input` は同じ登録 `h` へ届く。`h.cancel` に開始時の値を一つ持ち、次の `input` が同じ値なら一回だけ無視する（id の有無によらない）。これで「取り消し直後の同じ値の `input` を一回無視する」という方針文が id 無し要素でも成り立つ。確定後の二重配送防止（`m.commit`、id キー）は従来どおり。試験 `composition_cancel_is_guarded_per_registration_even_without_an_id` は修正前に失敗し、修正後に成功する。取り消し方針そのものは変えない。
- 範囲外（未検証）: Firefox / WebKit の実機での取り消し挙動、OS の IME 実測。

### 追補の判断入力（#903 P2(2)）

```json
{
  "model": "jev-1.13.0",
  "state": "評価軸（固定）: SigilはAIが実装し人間は仕様だけをレビューする言語（ADR 0001）。ADR 0040 の UI 記述モデルは、IME の composition 中の中間 input を配送せず、確定を一回だけ配送し、同じ確定を続く input で二重配送しない（決定 1・5）。仕様を増やさず、方針文と実装を食い違わせず、黙って状態を壊さない。ADR 0040 段 7 の方針: compositionend 時点の要素の値が compositionstart 時点と同じなら（取り消し、値を変えない composition）配送・再描画せず、直後の同じ値の input も一回だけ無視する。compositionend.data には依存しない。判断対象（PR #902 レビュー P2(2)）: 現実装は取り消し直後の input の無視を、model 側の m.commit（要素 id をキーにした一回限りの見張り）で行うため、id の無い入力要素（id は木の検査で必須ではない）では無視が成り立たず、同じ値の input が通常配送される。取り消しは再描画を伴わないので、直後の input は同じ要素（同じ登録 h）へそのまま届く。選択肢 (a): 登録（h）単位の見張りにして、id の有無によらず取り消し直後の同じ値の input を一回無視する（次の本物の入力は配送。実装は h に値を一つ持つ小さな変更で、方針文と実装が一致する）。(b): id 無し要素の制限として ADR 0040 に明記し、取り消し直後の input が配送されうることを仕様側に書く（実装は変えないが、id の有無で挙動が分かれる制限が仕様に残り、確定側の二重配送防止にも同じ id 前提がある）。",
  "questions": {
    "IdLessCancel": {
      "type": "choice",
      "criteria": {
        "per_registration_guard": "(a) 登録（h）単位の見張りにして、id の有無によらず取り消し直後の同じ値の input を一回無視する",
        "document_limitation": "(b) id 無し要素の制限として ADR 0040 に明記し、方針文と実装の食い違いを無くす（実装は変えない）"
      }
    }
  }
}
```

### 追補の判断応答

```json
{
  "model": "jev-1.13.0",
  "answers": {
    "IdLessCancel": {
      "type": "choice",
      "choice": "per_registration_guard",
      "confidence": 1.0,
      "probabilities": {
        "per_registration_guard": 1.0,
        "document_limitation": 0.0
      }
    }
  },
  "usage": {
    "input_tokens": 1017,
    "output_tokens": 41
  }
}
```

## 段 7 追補 2（Issue #905、PR #904 レビューの範囲外観測）

- `compositionstart` 冒頭にも `compositionend`・`uiEvent` と同じ世代検査（`m.state !== "running" || h.gen !== m.gen`）を置いた。古い世代（再描画で置き換わった要素）の通知は `m.commit`（確定側の二重配送防止の見張り）にも `h.cancel` にも触れず捨てる。不変条件「古い世代のイベントは model 側の状態に触れない」が三つの入口で揃った。
- 現行世代の `compositionstart` が `h.cancel` と `m.commit` を消す既存経路（取り消し後に確定へ進む経路）は変えない。取り消し・確定の方針も不変。
- 試験 `stale_generation_compositionstart_does_not_clear_the_commit_guard`（偽 DOM）は修正前の実装で失敗し、修正後に成功する。
- 未検証: 実ブラウザで旧要素へ `compositionstart` が届くか、Firefox / WebKit の実挙動、OS の IME 実測。

## 補足: 最低対応版の記録

決定 7が求めるブラウザの版の記録は [実ブラウザ試験の検証済み版の記録](../browser-verification.md)（Issue #945）を参照する。記録するのは CI で試験が通った版（検証実績）で、対応を約束する下限ではない。
