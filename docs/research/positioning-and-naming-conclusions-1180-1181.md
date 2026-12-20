# 位置づけと製品名の調査: 結論と出典（#1180・#1181）

> **注意**: 製品名の商標・名称衝突の部分（§2）は、公開情報による**一次調査であり、法的助言ではありません**。商標の類否・登録可能性の判断には、弁理士など専門家の確認が必要です。位置づけの部分（§1）も調査資料であり、決定ではありません。

- 作成日: 2026-12-16（JST）
- 正本: [Issue #1180](https://github.com/goodnasubi/sigil/issues/1180)（競合・代替との位置づけ）と [Issue #1181](https://github.com/goodnasubi/sigil/issues/1181)（製品名 12 件の商標・名称衝突の一次調査）の本文。この文書はその結論・差別化できる点と弱い点・リスクが高い名前・出典を、本文から転記したもの。新しい調査はしていない。食い違いがあれば Issue 本文を正とする。
- 確認日: 両調査とも 2026-12-12（JST）。比較相手の記述、J-PlatPat の出願・登録状況、Web 上の製品の有無は、その日時点のもので、変わることがある。
- 扱わないこと: 商標の法的判断、専門家・商標庁・第三者への連絡、製品名の変更の判断（所有者が判断する）、各 ADR の決定。比較表など本文の詳細は Issue を参照。
- 関連: より短い要約は [位置づけと製品名の調査（要約）](positioning-and-naming-1180-1181.md)（2026-12-13）。

## 1. 競合・代替との位置づけ（#1180）

対象は Sigil 本体と、新部品の Kura（sigil-kura-vault、AI に秘密を見せない実行金庫）・Relay（sigil-relay-mesh、オフライン状況共有）。Kura と Relay は README のみで未実装のため、比較は**将来像**に対するもの。

### 1.1 結論

1. **Kura**: 「秘密を返さずに代わりに実行する」「操作ごとに人間が承認する」「監査を残す」は、それぞれ単独では既存製品にあります（AWS KMS・Vault Transit・Aembit・Arcade／Vault Control Groups・Auth0 の非同期認可／Vault の audit device）。今回確かめた範囲では、**API キーの代理実行・人間の承認・監査を一つにまとめ、AI エージェントを前提にした製品は見当たりませんでした**。ただし現在は README だけの未実装で、差別化は設計上の主張にとどまります。勝ち筋は「Sigil の効果宣言と Secret 型で、Kura の外に秘密が出ないことを言語側でも検査できる」点ですが、まだ実証がありません。
2. **Relay**: 国の基盤（Lアラート、新総合防災情報システム SOBO-WEB）は回線がある前提の中央集約型で、メッシュ製品（Meshtastic、Briar など）は途絶に強いが、自治体業務に要る**署名の強制・監査・優先度・業務上の受領確認**が弱いか、公式文書から確かめられませんでした。その隙間は実在します。一方で、署名・期限・訓練区分・受領通知は OASIS CAP と DTN（RFC 9171/9172）がすでに規格として持っており、**独自形式を作ると弱点になります**。Relay の価値は新方式ではなく「既存規格を自治体運用の形に組み上げ、検証可能に実装すること」に置くのが妥当です。
3. **Sigil 本体**: 「宣言した効果と推論した効果の完全一致」「既定拒否の実行時許可」「契約」は、それぞれ SPARK・Deno・Dafny/Verus に長い先行例があります。Sigil の独自性はそれらを**一つの言語と、AI が書き人間が仕様だけを読む運用に束ねた点**です。最大の弱点は、新しい言語ゆえに LLM の学習データがほぼ無いことで、資料の無い言語では LLM の正答率が大きく落ちるという研究があります。また「仕様だけを人間が見る」は、新言語を作らない Kiro・GitHub Spec Kit も同じ方向を掲げています。

### 1.2 Kura（sigil-kura-vault）

#### 差別化できる点

- **三つを一体で持つ設計**: 秘密を返さない代行・操作単位の人間承認・根拠つき監査を一つの部品にまとめたものは、今回の範囲では見当たらない。Vault は三つとも持つが、代行は暗号操作に限られ、承認は有償版のみ。
- **言語との結合**: Sigil は `Secret` 型を表示不可にし（ADR 0024）、効果を宣言と一致させる（ADR 0004）。「Kura を呼ぶコードが秘密を受け取る経路を持たない」ことをコンパイラで確かめられれば、運用ルールではなく検査で境界を示せる。これは他製品に無い性質だが、Kura の ADR で設計し、実装で示す必要がある。
- **上限と承認条件を仕様として書く**: 「人間は仕様だけをレビューする」という Sigil の運用と、承認条件を人間が決めるという Kura の考えは同じ形をしている。

#### 弱い点・リスク

- **未実装で、実績がゼロ**。比較相手は長期の本番運用と第三者の監査・認証を持つ。Kura が同じ信頼を得るには、少なくとも鍵の保護方式（HSM・KMS との連携の有無）と脅威モデルを ADR で明示する必要がある。
- **自前の暗号・鍵管理は最も危険な領域**。KMS や Vault Transit に鍵を預け、Kura は「承認と代行と監査の層」に絞るほうが安全側で、差別化も保てる。ADR で検討する価値がある。
- **代行の対象が広いほど難しい**。任意の API 呼び出しを代行すると、Kura 自身が強い権限を持つ単一障害点・攻撃対象になる。Aembit や Arcade と同じ課題。
- **競合の動きが速い**。1Password・Auth0・HashiCorp が 2025〜2026 年にエージェント向け機能を相次いで出している。機能の追加ではなく、検査可能性で差を示さないと埋もれる。
- 調べていない競合: Composio、Infisical、Doppler、CyberArk、Akeyless（未確認）。AWS の人間承認機能も未確認。

### 1.3 Relay（sigil-relay-mesh）

#### 差別化できる点

- **隙間は実在する**: 国の基盤は回線前提、メッシュ製品は自治体業務の要件（署名の強制、監査、優先度、業務上の受領確認）が弱い。両者をつなぐ「途絶時に、検証可能な状況報告を、後で監査できる形で届ける」部品は、今回の範囲では見当たらなかった。
- **平時の訓練に使う設計**: CAP の Exercise 区分と組み合わせれば、平時の訓練で使い続け、非常時に初めて触る道具にならない。
- **Sigil の検査で「署名なしでは受理しない」を既定にできる**: Meshtastic のように既定で未署名を受理する設計を、型と効果の検査で避けられる可能性がある（ADR 0027 決定 3 の「危険な既定値の排除」と同じ方針）。

#### 弱い点・リスク

- **未実装で、現場の実績がゼロ**。自治体の採用には、調達・情報セキュリティ方針・既存システム（Lアラート等）との連携・運用者の訓練が要り、技術以外の壁が大きい。
- **物理層を持たない**。Relay は通信方式（LoRa、無線 LAN、衛星など）の上に乗るソフトウェアであり、途絶時に何で運ぶかは別に決める必要がある。この選択を ADR で明示しないと「どこでも動く」という主張が空になる。
- **独自形式は採用の妨げになる**。CAP・DTN・SIP4D-ZIP・Lアラートの形式と相互変換できることが、採用の前提に近い。
- **先行研究との差を示す必要**。NerveNet は国の研究機関が自治体と実証済みで、考え方が近い。何が新しいかを具体的に言えないと、評価の場で弱い。
- 確認できなかったこと: 防災行政無線は東北管内の整備率のみ確認（同報系 69.2%、2026 年 3 月末）。MCA 無線・衛星系（LASCOM など）の自治体利用は公式資料で確かめていない。

### 1.4 Sigil 本体

#### 差別化できる点

- **束ね方が独自**: 効果の一致検査（SPARK 型）・契約（Dafny 型）・所有権（Rust 型）・既定拒否の実行時権限（Deno 型）・表示不可の秘密型を、一つの言語に入れ、さらにブラウザからサーバーまで一言語で出力する組み合わせは、今回の範囲では見当たらない。
- **強制が言語の中にある**: Kiro や Spec Kit の仕様は Markdown で、コードが仕様を守るかは言語外のテストやレビュー頼み。Sigil は仕様（intent／requires／ensures／effects）が構文で、守らなければコンパイルが通らない。
- **部品群（Kura・Relay を含む約 29 リポジトリ）の上で、検査の性質を運用まで延ばそうとしている**点は、言語単体の競合には無い。

#### 弱い点・リスク

- **LLM の学習データがほぼ無い**。arXiv 2606.16827（2026-06）は、資料がほぼ無い言語（論文本文では Gleam と MoonBit）で LLM の生成が大きく落ちることを示し、追加の事前学習が最も効き、数例を示すだけの方法や RAG の効果は限られたと報告している。arXiv 2501.19085 も資料の少ない言語で正答率が下がると報告。「AI が書く言語」にとって直接の逆風で、コンパイラの機械可読な診断による修正ループ（ADR 0027 決定 4）がどこまで補えるかを、測定で示す必要がある。
- **証明の範囲は先行言語より狭い**。契約証明は部分集合で、Dafny・Verus・SPARK・F\* の成熟度とは差がある。
- **採用の実績が無い**。スター 2、リリース 0、外部の貢献者・利用者が見えない。比較相手は企業の本番採用や長期の研究実績を持つ。評価者に対しては、第三者の利用例か、再現可能なベンチマークが必要。
- **置き換え範囲が広すぎる**。長期目標（P1〜P7: フレームワーク・Python・DB・Git・コンテナ・OS・ブラウザ）は、評価者から見ると焦点が定まらない。部品ごとに「どの既存製品の、どの欠点を、何で埋めるか」を示すほうが評価されやすい。
- **新言語を作らない競合が同じ問題を解きに来ている**。既存言語のまま仕様駆動と検証を足す方式（Kiro、Spec Kit、Dafny 経由の生成）は、学習データの問題を持たない。

### 1.5 Issue が挙げた提案（決定ではない）

以下は調査からの提案で、決定ではない。判断は所有者と各 ADR の場で行う。

1. Kura の ADR で、鍵の保護を自前で持つか、KMS・Vault Transit などに預けて「承認・代行・監査の層」に絞るかを決める。
2. Relay の ADR で、メッセージ形式を OASIS CAP 準拠にするか、転送を DTN（RFC 9171/9172）に寄せるか、Lアラート・SIP4D との相互変換をどう扱うかを決め、NerveNet との違いを明記する。
3. Sigil 本体について、LLM が Sigil を書くときの成功率（初回のコンパイル通過率、診断を返した後の修正回数）を測る指標を、既存言語との比較つきで記録する。

## 2. 製品名の商標・名称衝突の一次調査（#1181）

> 公開情報による一次調査であり、法的助言ではない。ここでの「リスク」は一次調査上の見立てで、商標権の侵害や登録の可否を判断したものではない。

### 2.1 結論

製品名 12 件（Sigil、Kura、Relay、Edict、Toro、Buzz、Mamoru、Baton、Scan、Kagami、Atelier、Machi）について、J-PlatPat と一般的な Web 検索で同名・類似名の既存商標・製品の有無を確認しました。

**リスクが高いと見る名前: Kura、Toro、Buzz、Kagami、Atelier。** いずれも第9類または第42類に同一の文字商標が登録済み（または出願中）で、ソフトウェア分野に同名の既存製品もあります。

### 2.2 調査条件

- 確認日: 2026-12-12（JST）
- J-PlatPat 商標検索（[https://www.j-platpat.inpit.go.jp/t0100](https://www.j-platpat.inpit.go.jp/t0100)）
  - 検索対象: 出願・登録情報
  - 「商標(検索用)」= 英字表記とカタカナ表記の OR（例: `KURA クラ`）
  - AND「区分」= `09 42`（J-PlatPat の仕様で、類似群コードが関連する他区分の商標も結果に含まれます）
  - 12 件すべて検索できました。開けなかった区分・名前はありません。
- Web 検索: 一般的な検索エンジン（英語圏中心）で、ソフトウェア分野の同名製品・プロジェクトを確認
- 見ていないもの: 称呼(類似検索)による発音の近い商標、日本以外の商標庁（USPTO・EUIPO・WIPO GBD）、区分 09・42 と無関係な区分の詳細

### 2.3 結果一覧

| 製品名 | 部品 | J-PlatPat（09・42 関連のヒット件数） | 主な衝突 | リスク |
|---|---|---|---|---|
| Kura | sigil-kura-vault（秘密金庫） | 17 件 | 同一文字商標 KURA が 42 類で登録 2 件、09 類で出願 2 件。Eclipse Kura（IoT ソフトウェア） | **高** |
| Toro | sigil-lantern-stream（動画配信） | 14 件 | TORO（The Toro Company）が 09・42 類で登録。トロ（ソニー）が 09 類を含み登録 | **高** |
| Buzz | sigil-agora-post（SNS） | 13 件 | BUZZ（Bumble、09・41・42 類、2025 登録）、BUZZ（ソニー系、09 類）。過去に Google Buzz（SNS） | **高** |
| Kagami | sigil-mirror-pane（ブラウザ） | 7 件 | KAGAMI が 09 類（フリュー）、42 類（2 社）で登録、09 類で出願 1 件。同名の業務ソフト | **高** |
| Atelier | sigil-atelier-desk（IDE） | 55 件 | アトリエ／ATELIER が 09・42 類で複数登録（セーレン、キヤノン、クロバー等）。ゲーム「アトリエ」シリーズ | **高** |
| Relay | sigil-relay-mesh（民生防災） | 18 件 | RELAY が 09 類で登録（Pitney Bowes、Relay Robotics）、relay が 42 類で登録。Meta の Relay（GraphQL フレームワーク） | 中 |
| Baton | sigil-orchestra | 12 件 | baton が 09 類で登録（株式会社baton）。同名のプロジェクト管理 SaaS | 中 |
| Scan | sigil-argus-observe（監視） | 18 件 | 同一の単語商標は 09・42 類に無いが、「〇〇 SCAN」型の結合商標が多数。記述的な語で識別力が弱い | 中 |
| Mamoru | sigil-vigil-ops（障害復旧） | 12 件 | 同一の単語商標は 09・42 類に無いが、42 類にロゴ「Mamoru」、09・42 類に「Wi-Fi マモル」「マルマル マモル」等 | 中 |
| Sigil | 言語本体 | 0 件 | 国内商標の該当なし。ただし同名のプログラミング言語が少なくとも 2 件、EPUB エディタ Sigil あり | 低〜中 |
| Edict | sigil-edict-infra（IaC） | 0 件 | 国内商標の該当なし。和英辞書データ EDICT が日本語処理分野で広く知られる | 低 |
| Machi | sigil-polis-os（汎用 OS） | 11 件 | 同一の単語商標なし。09 類は結合商標 2 件のみ | 低 |

### 2.4 リスクが高い名前の詳細

**Kura**
- J-PlatPat（いずれも生存）: 登録6984865「ｋｕｒａ」42類（個人）／登録7061230「ＫＵＲＡ」12・42類（ミサワホーム）／商願2026-092115「ＫＵＲＡ」09類（株式会社Ｏｎｅ Ｔｈｉｎｇ、審査待ち）／商願2026-129913「ＫＵＲＡ」09・35・41類（個人、審査待ち）。結合商標「ふぉと＼クラ」「プリ＼クラ」も 09 類で登録。
- Web: Eclipse Kura は Eclipse Foundation の IoT エッジ向け Java/OSGi フレームワーク（[eclipse.dev/kura](https://eclipse.dev/kura/)、[GitHub](https://github.com/eclipse/kura)）。

**Toro**
- J-PlatPat: 登録4140101・4140102「ＴＯＲＯ」42類／国際登録1205833「ＴＯＲＯ」09類／国際登録1871475「ＴＯＲＯ」07・09類（審査中）、いずれも The Toro Company。登録4783968「トロ」（ソニー・インタラクティブエンタテインメント、09類を含む、取消／無効審判中）、登録4806582「どこでもいっしょ＼トロ」09類ほか（ソニー）。
- Web: 「トロ」は「どこでもいっしょ」のキャラクターとして知られます（[PlayStation 公式](https://www.playstation.com/ja-jp/games/dokodemoissyo/character/)）。
- 補足: ADR 0080 では「Sigil Toro」と表記していますが、ハウスマークとの結合で衝突が解消するとは限りません。

**Buzz**
- J-PlatPat: 国際登録1774455「ＢＵＺＺ」09・41・42類ほか（Bumble Holding Limited、2025 登録）／登録4978285「ＢＵＺＺ」09・16・28類（ソニー インタラクティブ エンタテインメント ヨーロッパ）／登録6143741「ＢｕＺＺ」09類ほか／国際登録1117399「Ｂｕｚｚ」10・42類（Brainlab）。
- Web: Bumble はつながり探しのアプリを提供しており、SNS と分野が近い（[Bumble For Friends](https://bumble.com/the-buzz/bumble-for-friends)）。Google Buzz は 2011 年に終了した Google の SNS（[Wikipedia](https://en.wikipedia.org/wiki/Google_Buzz)）。

**Kagami**
- J-PlatPat: 登録5288128「ＫＡＧＡＭＩ」09類ほか（フリュー）／登録6071872「ＫＡＧＡＭＩ」42・44類（ＫＡＧＡＭＩ株式会社）／登録6900979「ＫＡＧＡＭＩ」41・42類（ガイドライン株式会社）／商願2026-054298「ＫＡＧＡＭＩ」09・35類（鏡株式会社、審査待ち）。
- Web: 業務ソフトを作るデスクトップアプリ「Kagami」が紹介されています（[WebCatalog](https://webcatalog.io/en/apps/kagami)）。

**Atelier**
- J-PlatPat: 55 件。09・42 類の生存登録の例: 登録5945281「アトリエ」09・42類（セーレン）／登録4343751「アトリエ＼ＡＴＥＬＩＥＲ」09類（キヤノン）／登録6393495「アトリエ＼Ａｔｅｌｉｅｒ」09・42類ほか（クロバー）。「OpenCanvas＼Atelier」（42類、NTTデータ）など結合商標も多数。
- Web: コーエーテクモ（ガスト）のゲーム「アトリエ」シリーズ（[Wikipedia](https://en.wikipedia.org/wiki/Atelier_(video_game_series))）。ゲームソフトは 09 類に属します。

### 2.5 Issue が挙げた次の確認候補（決定ではない）

- 高リスクの 5 件について、正式採用前に弁理士へ相談するか、代替名を検討する。
- 称呼(類似検索)で発音の近い商標を確認する（例: クラー、トーロ、バッズ）。
- 海外展開を見込む名前は WIPO Global Brand Database・USPTO・EUIPO でも確認する。

名前の代案は、この文書では扱わない（採否は所有者が決める）。

## 3. 出典

### 3.1 位置づけの調査（#1180、確認日 2026-12-12 JST）

#### Kura の比較相手
- HashiCorp Vault Transit: https://developer.hashicorp.com/vault/docs/secrets/transit
- HashiCorp Vault leases: https://developer.hashicorp.com/vault/docs/concepts/lease
- HashiCorp Vault audit devices: https://developer.hashicorp.com/vault/docs/audit
- HashiCorp Vault Control Groups（v1.17.x の文書）: https://developer.hashicorp.com/vault/docs/v1.17.x/enterprise/control-groups
- Vault MCP server tools: https://developer.hashicorp.com/vault/ai/mcp-server/reference/server-tools
- Vault MCP server security model: https://developer.hashicorp.com/vault/ai/mcp-server/security-model
- AWS Secrets Manager GetSecretValue: https://docs.aws.amazon.com/secretsmanager/latest/apireference/API_GetSecretValue.html
- AWS Secrets Manager CloudTrail: https://docs.aws.amazon.com/secretsmanager/latest/userguide/cloudtrail_log_entries.html
- AWS KMS CreateKey: https://docs.aws.amazon.com/kms/latest/APIReference/API_CreateKey.html
- 1Password CLI（op run）: https://www.1password.dev/cli/secrets-environment-variables
- 1Password security for AI: https://www.1password.dev/security-for-ai
- 1Password for AI agents（公式ブログ、2026-10-22）: https://1password.com/blog/1password-for-ai-agents
- Auth0 for AI Agents（Token Vault）: https://auth0.com/ai/docs/intro/integrations
- Auth0 for AI Agents（非同期認可）: https://auth0.com/ai/docs/intro/asynchronous-authorization
- Aembit（AI エージェント）: https://docs.aembit.io/get-started/use-cases/ai-agents
- Arcade.dev（ツールの認可）: https://docs.arcade.dev/en/build/create-tools/tool-basics/create-tool-auth

#### Relay の比較相手
- 総務省 Lアラート: https://www.soumu.go.jp/menu_seisaku/ictseisaku/ictriyou/02ryutsu06_03000032.html
- 総務省 資料: https://www.soumu.go.jp/main_content/000650512.pdf
- 総務省 資料: https://www.soumu.go.jp/main_content/001086483.pdf
- 内閣府 新総合防災情報システム: https://www.bousai.go.jp/taisaku/soboweb/index.html
- 内閣府 資料: https://www.bousai.go.jp/kaigirep/kentokai/dataplatform/pdf/jitsumu/r6/dai1kai/siryo2-1.pdf
- 防災科研 SIP4D 資料: https://www.bosai.go.jp/information/kenkyudogaposter/pdf/2025_79.pdf
- NICT NerveNet: https://www.nict.go.jp/out-promotion/other/4otfsk00000onhds-att/nervenet_v1.pdf
- 東北大学 スマホdeリレー: https://www.tohoku.ac.jp/japanese/newimg/pressimg/tohokuuniv-press_20140130_02web.pdf
- 東北総合通信局 防災行政無線: https://www.soumu.go.jp/soutsu/tohoku/tetuduki/bousai.html
- Meshtastic Store & Forward: https://meshtastic.org/docs/configuration/module/store-and-forward-module/
- Meshtastic encryption: https://meshtastic.org/docs/overview/encryption
- Briar: https://briarproject.org/how-it-works/
- Bridgefy SDK: https://pub.dev/documentation/bridgefy/latest/
- goTenna（Forterra）: https://www.forterra.com/gotenna
- TAK（緊急対応）: https://tak.gov/solutions/emergency
- Apple Messages via satellite: https://support.apple.com/en-us/120930
- OASIS CAP 1.2: https://docs.oasis-open.org/emergency/cap/v1.2/CAP-v1.2.html
- RFC 9171: https://www.rfc-editor.org/rfc/rfc9171.html
- RFC 9172: https://www.rfc-editor.org/rfc/rfc9172.html

#### Sigil 本体の比較相手
- Kiro specs: https://kiro.dev/docs/specs/
- Kiro requirements-first: https://kiro.dev/docs/specs/feature-specs/requirements-first/
- GitHub Spec Kit: https://github.github.com/spec-kit/
- GitHub Blog（Spec Kit 発表）: https://blog.github.com/ai-and-ml/generative-ai/spec-driven-development-with-ai-get-started-with-a-new-open-source-toolkit/
- Dafny: https://dafny.org/
- arXiv 2501.06283（LLM と Dafny による検証つき生成）: https://arxiv.org/abs/2501.06283
- AWS（Lean による Cedar の検証）: https://aws.amazon.com/blogs/opensource/lean-into-verified-software-development
- Amazon Science（Cedar の構築）: https://www.amazon.science/publications/how-we-built-cedar-a-verification-guided-approach
- Lean: https://lean-lang.org/about
- F\*: https://fstar-lang.org/
- Verus guide: https://verus-lang.github.io/verus/guide
- Verus README: https://raw.githubusercontent.com/verus-lang/verus/main/README.md
- SPARK subprogram contracts: https://docs.adacore.com/spark2014-docs/html/ug/en/source/subprogram_contracts.html
- Koka: https://koka-lang.github.io/koka/doc/book.html
- Unison abilities: https://unison-lang.org/docs/fundamentals/abilities
- Deno security: https://docs.deno.com/runtime/fundamentals/security
- WASI security: https://wasi.dev/security
- Austral capabilities: https://austral-lang.org/tutorial/capability-based-security
- MoonBit と AI: https://www.moonbitlang.com/blog/moonbit-ai
- Mojo vision: https://mojolang.org/docs/vision/
- arXiv 2501.19085: https://arxiv.org/html/2501.19085v1
- arXiv 2606.16827: https://arxiv.org/abs/2606.16827

#### Sigil 側
- sigil-kura-vault README（`7bce5e7`）、sigil-relay-mesh README（`c94afcb`）
- ADR 0004・0024・0027・0094・0096、README（main `58a62a3`）

### 3.2 製品名の一次調査（#1181、確認日 2026-12-12 JST）

- J-PlatPat 商標検索: https://www.j-platpat.inpit.go.jp/t0100 （出願・登録情報、区分 09・42 関連。登録番号・出願番号は §2.4 に記載）
- 高リスクの 5 件について Issue 本文が挙げた Web 上の出典:
  - Eclipse Kura: https://eclipse.dev/kura/ 、https://github.com/eclipse/kura
  - どこでもいっしょ（トロ）: https://www.playstation.com/ja-jp/games/dokodemoissyo/character/
  - Bumble For Friends: https://bumble.com/the-buzz/bumble-for-friends
  - Google Buzz: https://en.wikipedia.org/wiki/Google_Buzz
  - Kagami（WebCatalog）: https://webcatalog.io/en/apps/kagami
  - アトリエシリーズ: https://en.wikipedia.org/wiki/Atelier_(video_game_series)
- 中・低リスクの名前の出典は Issue #1181 本文の「名前ごとの詳細」にある。

