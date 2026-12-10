use std::collections::HashSet;

use crate::ast::*;
use crate::error::{Error, ErrorKind};
use crate::parser::parse;

use super::types::{show, Prop, Sig, Ty, TypeDef};
use super::util::contains_ref_outside_fn;
use super::{Ck, Pos, RawInfo, PRELUDE_TYPES, R};

impl Ck {
    pub(super) fn prelude(&mut self) {
        let t = || Ty::Param("T".into());
        let e = || Ty::Param("E".into());
        self.types.insert(
            "Option".into(),
            TypeDef::Enum {
                params: vec!["T".into()],
                variants: vec![("Some".into(), vec![t()]), ("None".into(), vec![])],
            },
        );
        self.types.insert(
            "Result".into(),
            TypeDef::Enum {
                params: vec!["T".into(), "E".into()],
                variants: vec![("Ok".into(), vec![t()]), ("Err".into(), vec![e()])],
            },
        );
        for (n, k, layer) in crate::stdlib::OPAQUE_TYPES {
            self.types.insert((*n).into(), TypeDef::Opaque(*k));
            if *layer == crate::stdlib::Layer::Os {
                self.os_items.types.insert((*n).into());
            }
        }
        // `std.ui` の型（ADR 0040 決定 1）。中身を見せない型・閉じた列挙・関数を保存する入れ物。
        for (n, k) in crate::stdlib::UI_OPAQUE_TYPES {
            self.types.insert((*n).into(), TypeDef::Opaque(*k));
        }
        for (name, arms) in [
            ("UiTag", crate::stdlib::UI_TAG_ARMS),
            ("UiInputKind", crate::stdlib::UI_INPUT_KIND_ARMS),
            ("UiError", crate::stdlib::UI_ERROR_ARMS),
        ] {
            self.types.insert(
                name.into(),
                TypeDef::Enum {
                    params: vec![],
                    variants: arms.iter().map(|a| ((*a).to_string(), vec![])).collect(),
                },
            );
        }
        {
            let node = |p: &str| Ty::Named("UiNode".into(), vec![Ty::Param(p.into())]);
            let none = || Some(vec![]);
            self.types.insert(
                "UiProgram".into(),
                TypeDef::Struct {
                    params: vec!["M".into(), "E".into()],
                    fields: vec![
                        (
                            "view".into(),
                            Ty::Fn(
                                vec![Ty::Ref(false, Box::new(Ty::Param("M".into())))],
                                Box::new(node("E")),
                                none(),
                            ),
                        ),
                        (
                            "update".into(),
                            Ty::Fn(
                                vec![Ty::Ref(true, Box::new(Ty::Param("M".into()))), e()],
                                Box::new(Ty::Unit),
                                none(),
                            ),
                        ),
                    ],
                },
            );
            self.types.insert(
                "UiInputMap".into(),
                TypeDef::Struct {
                    params: vec!["E".into()],
                    fields: vec![("event".into(), Ty::Fn(vec![Ty::Str], Box::new(e()), none()))],
                },
            );
            self.types.insert(
                "UiCheckMap".into(),
                TypeDef::Struct {
                    params: vec!["E".into()],
                    fields: vec![(
                        "event".into(),
                        Ty::Fn(vec![Ty::Bool], Box::new(e()), none()),
                    )],
                },
            );
        }
        // クライアント通信の型（ADR 0041 決定 2・5）。共有コード（`targets bare`）にも置ける所有された値。
        self.types.insert(
            "HttpMethod".into(),
            TypeDef::Enum {
                params: vec![],
                variants: crate::stdlib::HTTP_METHOD_ARMS
                    .iter()
                    .map(|a| ((*a).to_string(), vec![]))
                    .collect(),
            },
        );
        self.types.insert(
            "ClientError".into(),
            TypeDef::Enum {
                params: vec![],
                variants: crate::stdlib::CLIENT_ERROR_ARMS
                    .iter()
                    .map(|a| {
                        let payload = if *a == crate::stdlib::CLIENT_ERROR_PAYLOAD_ARM {
                            vec![Ty::Int]
                        } else {
                            vec![]
                        };
                        ((*a).to_string(), payload)
                    })
                    .collect(),
            },
        );
        self.types.insert(
            "Endpoint".into(),
            TypeDef::Struct {
                params: vec!["Req".into(), "Resp".into()],
                fields: vec![
                    ("path".into(), Ty::Str),
                    ("method".into(), Ty::Named("HttpMethod".into(), vec![])),
                ],
            },
        );
        {
            let e = || Ty::Param("E".into());
            let m = || Ty::Param("M".into());
            self.types.insert(
                "ClientProgram".into(),
                TypeDef::Struct {
                    params: vec!["M".into(), "E".into()],
                    fields: vec![
                        (
                            "program".into(),
                            Ty::Named("UiProgram".into(), vec![m(), e()]),
                        ),
                        (
                            "effect".into(),
                            Ty::Fn(
                                vec![Ty::Ref(false, Box::new(m())), e()],
                                Box::new(Ty::Unit),
                                Some(vec![
                                    super::EffTerm::Cat("net.client".into()),
                                    super::EffTerm::Cat("console".into()),
                                ]),
                            ),
                        ),
                    ],
                },
            );
        }
        self.types.insert(
            "AuthPolicy".into(),
            TypeDef::Enum {
                params: vec![],
                variants: vec![("Required".into(), vec![]), ("Public".into(), vec![])],
            },
        );
        // ADR 0041 決定 5（Issue #909）。型付きハンドラの誤り（固定文の応答に写る）と、`server.serve` の起動の失敗。
        self.types.insert(
            "AppError".into(),
            TypeDef::Enum {
                params: vec![],
                variants: ["BadRequest", "NotFound", "Conflict", "Internal"]
                    .iter()
                    .map(|v| (v.to_string(), vec![]))
                    .collect(),
            },
        );
        self.types.insert(
            "ServerError".into(),
            TypeDef::Enum {
                params: vec![],
                variants: ["Config", "Static", "Bind"]
                    .iter()
                    .map(|v| (v.to_string(), vec![]))
                    .collect(),
            },
        );
        // JSON の腕も利用者が構築・match できる。子は再帰型でなく整数インデックス。
        let list = |t| Ty::Named("List".into(), vec![t]);
        self.types.insert(
            "JsonNode".into(),
            TypeDef::Enum {
                params: vec![],
                variants: vec![
                    ("Null".into(), vec![]),
                    ("Bool".into(), vec![Ty::Bool]),
                    ("Int".into(), vec![Ty::Int]),
                    ("Float".into(), vec![Ty::Float]),
                    ("Str".into(), vec![Ty::Str]),
                    ("Array".into(), vec![list(Ty::Int)]),
                    (
                        "Object".into(),
                        vec![list(Ty::Named("JsonField".into(), vec![]))],
                    ),
                ],
            },
        );
        // 上限付きバイナリ I/O の通常列挙型（ADR 0036 決定 1）。IoError の定義は変更しない。
        self.types.insert(
            "BinaryIoError".into(),
            TypeDef::Enum {
                params: vec![],
                variants: vec![
                    ("InvalidLimit".into(), vec![Ty::Int]),
                    ("InvalidPath".into(), vec![]),
                    ("TooLarge".into(), vec![Ty::Int]),
                    ("UnsupportedFile".into(), vec![]),
                    ("Io".into(), vec![Ty::Named("IoError".into(), vec![])]),
                ],
            },
        );
        // `IoError` の列挙（ADR 0049 決定 1.2・4.1・6.1）。実体は `std.os.fs` の宣言。
        self.types.insert(
            "IoError".into(),
            TypeDef::Enum {
                params: vec![],
                variants: vec![
                    ("NotFound".into(), vec![Ty::Named("Path".into(), vec![])]),
                    (
                        "PermissionDenied".into(),
                        vec![Ty::Named("Path".into(), vec![])],
                    ),
                    ("Other".into(), vec![Ty::Named("Path".into(), vec![])]),
                    (
                        "AlreadyExists".into(),
                        vec![Ty::Named("Path".into(), vec![])],
                    ),
                    (
                        "DirectoryNotEmpty".into(),
                        vec![Ty::Named("Path".into(), vec![])],
                    ),
                    ("Busy".into(), vec![Ty::Named("Path".into(), vec![])]),
                    (
                        "InvalidInput".into(),
                        vec![Ty::Named("Path".into(), vec![])],
                    ),
                    (
                        "LimitExceeded".into(),
                        vec![Ty::Named("Path".into(), vec![])],
                    ),
                    (
                        "NotSameFileSystem".into(),
                        vec![Ty::Named("Path".into(), vec![])],
                    ),
                    (
                        "IsADirectory".into(),
                        vec![Ty::Named("Path".into(), vec![])],
                    ),
                    (
                        "NotADirectory".into(),
                        vec![Ty::Named("Path".into(), vec![])],
                    ),
                    ("InvalidPath".into(), vec![Ty::Named("Path".into(), vec![])]),
                ],
            },
        );
        // `NetError` は腕を `match` できる列挙（ADR 0031 決定 3-3、判断点 B）。表の行（OS 層の印）は残し、
        // 型の定義だけを列挙に置き換える。実体は `std.os.net` の同じ並びの宣言（lower が名前で結ぶ）。
        self.types.insert(
            "NetError".into(),
            TypeDef::Enum {
                params: vec![],
                variants: crate::stdlib::NET_ERROR_ARMS
                    .iter()
                    .map(|a| ((*a).to_string(), vec![]))
                    .collect(),
            },
        );
        // 補正のエラーと適用結果は利用者が検査できる公開型（ADR 0075 決定 2）。
        // 並びは std.os.clock の型宣言と同じ（`CLOCK_ADJUST_ERROR_ARMS`・`CLOCK_SLEW_STATUS_FIELDS`。食い違いは試験が検出する）。
        self.types.insert(
            "ClockAdjustError".into(),
            TypeDef::Enum {
                params: vec![],
                variants: crate::stdlib::CLOCK_ADJUST_ERROR_ARMS
                    .iter()
                    .map(|a| {
                        let payload = if *a == crate::stdlib::CLOCK_ADJUST_ERROR_PAYLOAD_ARM {
                            vec![Ty::Int]
                        } else {
                            vec![]
                        };
                        ((*a).to_string(), payload)
                    })
                    .collect(),
            },
        );
        self.types.insert(
            "ClockSlewStatus".into(),
            TypeDef::Struct {
                params: vec![],
                fields: crate::stdlib::CLOCK_SLEW_STATUS_FIELDS
                    .iter()
                    .map(|f| ((*f).to_string(), Ty::Int))
                    .collect(),
            },
        );
        // 外部プロセス起動の結果とエラー（ADR 0088 決定 1）。並びは std.os.process の型宣言と同じ（`PROCESS_ERROR_ARMS`・
        // `PROCESS_OUTPUT_FIELDS`。食い違いは試験が検出する）。
        self.types.insert(
            "ProcessError".into(),
            TypeDef::Enum {
                params: vec![],
                variants: crate::stdlib::PROCESS_ERROR_ARMS
                    .iter()
                    .map(|a| {
                        let payload = if *a == crate::stdlib::PROCESS_ERROR_PAYLOAD_ARM {
                            vec![Ty::Int, Ty::Bool]
                        } else {
                            vec![]
                        };
                        ((*a).to_string(), payload)
                    })
                    .collect(),
            },
        );
        self.types.insert(
            "ProcessOutput".into(),
            TypeDef::Struct {
                params: vec![],
                fields: vec![
                    ("code".to_string(), Ty::Int),
                    ("stdout".to_string(), Ty::Named("Bytes".into(), vec![])),
                    ("stderr".to_string(), Ty::Named("Bytes".into(), vec![])),
                    ("descendants_killed".to_string(), Ty::Bool),
                ],
            },
        );
        self.types.insert(
            "EnvPair".into(),
            TypeDef::Struct {
                params: vec![],
                fields: vec![
                    ("name".to_string(), Ty::Str),
                    ("value".to_string(), Ty::Str),
                ],
            },
        );
        self.types.insert(
            "RunOptions".into(),
            TypeDef::Struct {
                params: vec![],
                fields: vec![
                    ("cwd".to_string(), Ty::Str),
                    (
                        "env".to_string(),
                        Ty::Named("List".into(), vec![Ty::Named("EnvPair".into(), vec![])]),
                    ),
                    ("timeout_ms".to_string(), Ty::Int),
                    ("max_output".to_string(), Ty::Int),
                ],
            },
        );
        // `AeadError` も腕を `match` できる列挙（ADR 0058 決定 2）。`NetError` と同じ作法で、表の行は残して
        // 型の定義だけを列挙に置き換える。実体は `std.crypto` の同じ並びの宣言（lower が名前で結ぶ）。
        self.types.insert(
            "AeadError".into(),
            TypeDef::Enum {
                params: vec![],
                variants: crate::stdlib::AEAD_ERROR_ARMS
                    .iter()
                    .map(|a| ((*a).to_string(), vec![]))
                    .collect(),
            },
        );
        // `EcdsaP256Error` も腕を `match` できる列挙（ADR 0064 決定 1）。`AeadError` と同じ作法。
        self.types.insert(
            "EcdsaP256Error".into(),
            TypeDef::Enum {
                params: vec![],
                variants: crate::stdlib::ECDSA_P256_ERROR_ARMS
                    .iter()
                    .map(|a| ((*a).to_string(), vec![]))
                    .collect(),
            },
        );
        // `EcdhP256Error` も腕を `match` できる列挙（ADR 0065 決定 1）。`EcdsaP256Error` と同じ作法。
        self.types.insert(
            "EcdhP256Error".into(),
            TypeDef::Enum {
                params: vec![],
                variants: crate::stdlib::ECDH_P256_ERROR_ARMS
                    .iter()
                    .map(|a| ((*a).to_string(), vec![]))
                    .collect(),
            },
        );
        // `UdpReceiveError` も腕を `match` できる列挙（ADR 0057 決定 2）。`NetError` と同じ作法。
        self.types.insert(
            "UdpReceiveError".into(),
            TypeDef::Enum {
                params: vec![],
                variants: crate::stdlib::UDP_RECEIVE_ERROR_ARMS
                    .iter()
                    .map(|a| ((*a).to_string(), vec![]))
                    .collect(),
            },
        );
        // `HttpError`・`HttpProgress` も腕を `match` できる列挙（ADR 0032 決定 2-2・2-3）。`NetError` と同じく、表の行（OS 層の
        // 印）は残し、型の定義だけを列挙に置き換える。実体は `std.http` の同じ並びの宣言（lower が名前で結ぶ）。
        self.types.insert(
            "HttpError".into(),
            TypeDef::Enum {
                params: vec![],
                variants: crate::stdlib::HTTP_ERROR_ARMS
                    .iter()
                    .map(|a| ((*a).to_string(), vec![]))
                    .collect(),
            },
        );
        // PostgreSQL のエラーも詳細文や資格情報を含まない固定の列挙で公開する。
        self.types.insert(
            "PgError".into(),
            TypeDef::Enum {
                params: vec![],
                variants: crate::stdlib::PG_ERROR_ARMS
                    .iter()
                    .map(|a| {
                        (
                            (*a).to_string(),
                            if *a == "SqlState" {
                                vec![Ty::Str]
                            } else {
                                vec![]
                            },
                        )
                    })
                    .collect(),
            },
        );
        self.types.insert(
            "PgValue".into(),
            TypeDef::Enum {
                params: vec![],
                variants: vec![
                    ("Boolean".into(), vec![Ty::Bool]),
                    ("Integer".into(), vec![Ty::Int]),
                    ("Text".into(), vec![Ty::Str]),
                    ("Binary".into(), vec![Ty::Named("Bytes".into(), vec![])]),
                ],
            },
        );
        self.types.insert(
            "HttpProgress".into(),
            TypeDef::Enum {
                params: vec![],
                variants: crate::stdlib::HTTP_PROGRESS_ARMS
                    .iter()
                    .map(|(a, ts)| {
                        let tys = ts
                            .iter()
                            .map(|t| match *t {
                                "Int" => Ty::Int,
                                n => Ty::Named(n.into(), vec![]),
                            })
                            .collect();
                        ((*a).to_string(), tys)
                    })
                    .collect(),
            },
        );
    }

    /// `impl` の型の名前（`impl<T> List<T>` なら `List`）。標準ライブラリの表の鍵に使う。
    fn impl_type_name(&self, i: &ImplDecl) -> String {
        match &i.ty {
            Type::Path { path, .. } => path.join("."),
            _ => String::new(),
        }
    }

    /// 型 `tn` の `name`（型に付く関数またはメソッド）が OS 層か。型そのものが OS 層でもそう扱う。
    pub(super) fn os_item_type_fn(&self, tn: &str, name: &str) -> bool {
        self.os_items.types.contains(tn)
            || self
                .os_items
                .methods
                .contains(&(tn.to_string(), name.to_string()))
    }

    /// `std.ui` の項目 `name`（型名または `ui.操作`）を、`targets browser` のないモジュールで名指ししたときのエラー
    /// （ADR 0040 決定 1。既存の `targets` の仕組みで、生成の前に拒否する）。標準ライブラリの表を読む間は検査しない。
    pub(super) fn ui_browser_only(&self, name: &str) -> R<()> {
        if self.ui_gate {
            let line = self.span.line;
            self.ui_uses.borrow_mut().push((line, name.to_string()));
        }
        if self.ui_gate && !self.targets.iter().any(|t| t == "browser") {
            return self.err(
                ErrorKind::TargetMismatch,
                format!("`{name}` は標準ライブラリの `std.ui` にあり、`targets browser` を持つモジュールからだけ使える（ADR 0040 決定 1）"),
            );
        }
        Ok(())
    }

    /// ADR 0041 決定 5 のクライアント通信の型・標準操作を使った位置を記録する（生成・実行は後段まで拒否する）。
    /// 標準ライブラリの表を読む間は記録しない。
    pub(super) fn client_use(&self, name: &str) {
        if self.ui_gate {
            let line = self.span.line;
            self.client_uses.borrow_mut().push((line, name.to_string()));
        }
    }

    /// `server.*` は `targets server` を持つモジュールからだけ使える（ADR 0041 決定 1・5）。
    pub(super) fn server_only(&self, name: &str) -> R<()> {
        if self.ui_gate && !(!self.targets.is_empty() && self.targets.iter().all(|t| t == "server"))
        {
            return self.err(
                ErrorKind::TargetMismatch,
                format!("`{name}` は ADR 0041 決定 5 のサーバー側の標準操作で、`targets server` だけのモジュールからだけ使える（browser・bare の出力先を持つモジュールでは使えない）"),
            );
        }
        Ok(())
    }

    /// `fetch`・`fetch_auth`・`mount`・`ClientProgram` は `targets browser` を持つモジュールからだけ使える（ADR 0041 決定 1・5）。
    pub(super) fn client_browser_only(&self, name: &str) -> R<()> {
        if self.ui_gate && !self.targets.iter().any(|t| t == "browser") {
            return self.err(
                ErrorKind::TargetMismatch,
                format!("`{name}` は ADR 0041 決定 5 のクライアント通信で、`targets browser` を持つモジュールからだけ使える"),
            );
        }
        Ok(())
    }

    /// `targets` に `browser` を持つモジュールで、サーバー専用の型（秘密・鍵・OS 層の資源）を名指ししたときのエラー
    /// （ADR 0041 決定 1 の秘密値の混入排除・効果の隔離。ブラウザ成果物の生成前に拒否する）。
    /// 標準ライブラリの表を読む間と、標準の埋め込みモジュールは検査しない。
    pub(super) fn browser_server_only(&self, name: &str) -> R<()> {
        if !self.ui_gate
            || !self.own_gate
            || !self.module_gate
            || self.embedded
            || !self.targets.iter().any(|t| t == "browser")
        {
            return Ok(());
        }
        let secret = crate::stdlib::SERVER_SECRET_TYPES.contains(&name);
        if secret || self.os_items.types.contains(name) {
            let what = if secret {
                "サーバー専用の秘密・鍵の型"
            } else {
                "サーバー専用の OS 層の型（ファイル・ソケット・DB 接続など）"
            };
            return self.err(
                ErrorKind::TargetMismatch,
                format!("`{name}` は{what}で、`targets browser` を持つモジュール（出力先: ブラウザ成果物）には含められない（ADR 0041 決定 1。サーバー専用の型は `targets server` のモジュールに置き、共有コードには型を持ち込まない）"),
            );
        }
        Ok(())
    }

    /// `Endpoint<Req, Resp>` の `Req`・`Resp` に使えない型（借用・関数型・ホスト資源・秘密）があれば拒否する
    /// （ADR 0041 決定 2・6。型変数が決まっていない・型引数のままの部分は通す）。
    pub(super) fn endpoint_wire_check(&self, args: &[Ty], span: crate::error::Span) -> R<()> {
        for (i, a) in args.iter().enumerate() {
            let which = if i == 0 { "Req" } else { "Resp" };
            let mut seen: Vec<Ty> = Vec::new();
            if let Some(why) = self.wire_problem(a, &mut seen, 0) {
                return Err(crate::error::Error::new(
                    ErrorKind::TypeMismatch,
                    span,
                    format!("`Endpoint` の `{which}` に指定した型 `{}` は送受信できない: {why}（`Req`・`Resp` は共有コードの所有された値の型に限る。ADR 0041 決定 2）", self.sh(a)),
                ));
            }
        }
        Ok(())
    }

    /// 型の中のどこかにある `Endpoint<Req, Resp>`（総称型の実体化・総称関数の呼び出しで具体化したものを含む）の
    /// `Req`・`Resp` を調べる（ADR 0041 決定 2・6）。
    pub(super) fn endpoint_deep_check(&self, t: &Ty, span: crate::error::Span) -> R<()> {
        let mut seen: Vec<Ty> = Vec::new();
        let mut done: Vec<Ty> = Vec::new();
        self.endpoint_deep(t, span, &mut seen, &mut done, 0)
    }

    fn endpoint_deep(
        &self,
        t: &Ty,
        span: crate::error::Span,
        seen: &mut Vec<Ty>,
        done: &mut Vec<Ty>,
        depth: u32,
    ) -> R<()> {
        if depth > 32 {
            if !self.may_contain_endpoint(t) {
                return Ok(());
            }
            // Endpoint を含みうる場合は、深さの上限で検査を打ち切って通さない。
            return Err(crate::error::Error::new(
                ErrorKind::TypeMismatch,
                span,
                "型の入れ子が深すぎて、中の `Endpoint<Req, Resp>` を検査し切れない（入れ子の深さの上限は 32。ADR 0041 決定 2）",
            ));
        }
        match self.zonk(t) {
            Ty::Tuple(ts) => {
                for x in &ts {
                    self.endpoint_deep(x, span, seen, done, depth + 1)?;
                }
                Ok(())
            }
            Ty::Ref(_, i) => self.endpoint_deep(&i, span, seen, done, depth + 1),
            Ty::Fn(ps, r, _) => {
                for x in ps.iter().chain(std::iter::once(&*r)) {
                    self.endpoint_deep(x, span, seen, done, depth + 1)?;
                }
                Ok(())
            }
            Ty::Named(n, args) => {
                let key = Ty::Named(n.clone(), args.clone());
                // 輪（処理中の型）と、検査し終えて問題のなかった型（同じ部分木を指数的に辿り直さない）だけを跳ばす。
                // 深さ超過は `Err` で全体が止まるので、打ち切られた型が「済み」になることはない。
                if seen.contains(&key) || done.contains(&key) {
                    return Ok(());
                }
                seen.push(key.clone());
                let r = self.endpoint_deep_named(&n, &args, span, seen, done, depth);
                seen.pop();
                if r.is_ok() {
                    done.push(key);
                }
                r
            }
            _ => Ok(()),
        }
    }

    /// 型引数と型宣言を別々に辿る。型引数の置換で現れる Endpoint は、いずれかに既に書かれている。
    /// 宣言は名前ごとに一度だけ見て、再帰する総称型を実体化せずに調べる。
    fn may_contain_endpoint(&self, t: &Ty) -> bool {
        let mut pending = vec![t];
        let mut names = HashSet::new();
        let mut vars = HashSet::new();
        while let Some(t) = pending.pop() {
            match t {
                Ty::Named(name, args) => {
                    if name == "Endpoint" {
                        return true;
                    }
                    pending.extend(args);
                    if names.insert(name) {
                        match self.types.get(name) {
                            Some(TypeDef::Struct { fields, .. }) if !fields.is_empty() => {
                                pending.extend(fields.iter().map(|(_, ty)| ty));
                            }
                            Some(TypeDef::Enum { variants, .. }) if !variants.is_empty() => {
                                pending.extend(variants.iter().flat_map(|(_, tys)| tys));
                            }
                            Some(TypeDef::Alias(base)) if *base != Ty::Unit => pending.push(base),
                            Some(TypeDef::Opaque(_)) => {}
                            // 仮登録されて中身が空の宣言もあり、Endpoint がないと判断できない。
                            _ => return true,
                        }
                    }
                }
                Ty::Tuple(tys) => pending.extend(tys),
                Ty::Ref(_, ty) => pending.push(ty),
                Ty::Fn(params, ret, _) => {
                    pending.extend(params);
                    pending.push(ret);
                }
                Ty::Var(id) if vars.insert(id) => match &self.subst[*id as usize] {
                    Some(ty) => pending.push(ty),
                    None => return true,
                },
                Ty::Var(_) | Ty::Param(_) | Ty::Int | Ty::Float | Ty::Bool | Ty::Str | Ty::Unit => {
                }
            }
        }
        false
    }

    fn endpoint_deep_named(
        &self,
        n: &str,
        args: &[Ty],
        span: crate::error::Span,
        seen: &mut Vec<Ty>,
        done: &mut Vec<Ty>,
        depth: u32,
    ) -> R<()> {
        if n == "Endpoint" {
            self.endpoint_wire_check(args, span)?;
        }
        for x in args {
            self.endpoint_deep(x, span, seen, done, depth + 1)?;
        }
        if !args.is_empty()
            && matches!(
                self.types.get(n),
                Some(TypeDef::Struct { .. } | TypeDef::Enum { .. })
            )
        {
            for x in self.component_types(n, args) {
                self.endpoint_deep(&x, span, seen, done, depth + 1)?;
            }
        }
        Ok(())
    }

    fn wire_problem(&self, t: &Ty, seen: &mut Vec<Ty>, depth: u32) -> Option<String> {
        if depth > 32 {
            return Some("型の入れ子が深すぎる".into());
        }
        match self.zonk(t) {
            Ty::Int | Ty::Float | Ty::Bool | Ty::Str | Ty::Unit | Ty::Var(_) | Ty::Param(_) => None,
            Ty::Tuple(ts) => ts
                .iter()
                .find_map(|x| self.wire_problem(x, seen, depth + 1)),
            Ty::Ref(..) => Some("借用 `&T`・`&mut T` を含む".into()),
            Ty::Fn(..) => Some("関数型を含む".into()),
            Ty::Named(n, args) => {
                // 輪になった型だけを止める。型引数が違えば別の型として中身を見る（`Wrap<Wrap<Secret>>`）。
                let key = Ty::Named(n.clone(), args.clone());
                if seen.contains(&key) {
                    return None;
                }
                match self.types.get(&n) {
                    Some(TypeDef::Alias(b)) => {
                        seen.push(key.clone());
                        let r = self.wire_problem(b, seen, depth + 1);
                        seen.pop();
                        r
                    }
                    Some(TypeDef::Opaque(_)) => {
                        if matches!(n.as_str(), "List" | "Shared" | "Cell") {
                            // `List<T>` は要素で決まる。共有・内部可変の入れ物は送れない。
                            if n == "List" {
                                return args
                                    .iter()
                                    .find_map(|x| self.wire_problem(x, seen, depth + 1));
                            }
                            return Some(format!("`{n}` は共有・内部可変の資源"));
                        }
                        if matches!(n.as_str(), "JsonValue" | "JsonNode" | "JsonField") {
                            return None;
                        }
                        if crate::stdlib::SERVER_SECRET_TYPES.contains(&n.as_str()) {
                            return Some(format!("`{n}` はサーバー専用の秘密・鍵の型"));
                        }
                        Some(format!(
                            "`{n}` はホスト資源・中身を見せない型で、JSON の値にできない"
                        ))
                    }
                    Some(TypeDef::Struct { .. } | TypeDef::Enum { .. }) => {
                        seen.push(key.clone());
                        let r = self
                            .component_types(&n, &args)
                            .iter()
                            .find_map(|x| self.wire_problem(x, seen, depth + 1));
                        seen.pop();
                        if n == "Endpoint" {
                            return Some("`Endpoint` は通信の宣言で、値として送れない".into());
                        }
                        r.map(|m| format!("`{n}` の中身: {m}"))
                    }
                    None => None,
                }
            }
        }
    }

    /// 核のモジュールで OS 層の項目を名指ししたときのエラー（ADR 0014 の決定 4）。
    pub(super) fn os_in_core<T>(&self, name: &str) -> R<T> {
        self.err(
            ErrorKind::OsItemInCore,
            format!("`{name}` は標準ライブラリの OS 層（std.os）にあり、`targets` に `bare` を持つモジュールからは使えない（このモジュールを OS なしで使わないなら `targets` から `bare` を外す）"),
        )
    }

    pub(super) fn register_impl(&mut self, i: &ImplDecl, own: bool, std: bool) -> R<()> {
        self.span = i.span;
        let (outer, outer_tb) = self.generics(&i.generics, true, std)?;
        self.tparams = outer.iter().map(|(n, _)| n.clone()).collect();
        let ity = self.resolve(&i.ty, Pos::Other);
        self.tparams.clear();
        let tn = match ity? {
            Ty::Named(tn, _) => tn,
            Ty::Str if std => "String".to_string(),
            Ty::Int if std => "Int".to_string(),
            Ty::Float if std => "Float".to_string(),
            _ => {
                return self.err(
                    ErrorKind::TypeMismatch,
                    "`impl` は構造体・列挙型・篩型に付ける",
                )
            }
        };
        let home_impl = self.home_types.contains(&tn.as_str());
        if !std && !home_impl && PRELUDE_TYPES.contains(&tn.as_str()) {
            return self.err(
                ErrorKind::TypeMismatch,
                format!("`impl` は型を宣言したモジュールの中にだけ書ける（標準の型 `{tn}` には付けられない）"),
            );
        }
        for f in &i.fns {
            self.span = f.span;
            let key = (tn.clone(), f.name.clone());
            // 埋め込み標準モジュール（`std.*`）の `impl` は、標準ライブラリの表が
            // 先に登録した宣言の「実体」である（二重宣言ではない。ADR 0024、PR 6-1b:
            // `Secret` のメソッドは表で利用者へ見せ、実体は `std.crypto` が持つ）。
            // 置き換えを許すのは埋め込みモジュールの検査のときだけに限る。
            // また、同じ公開型をシグネチャに含む複数の関数を同時に `use` した場合など、
            // 取り込んだ実装（`!own`）が複数の経路で重複して届いた場合は二重宣言と
            // みなさない（トレイトの `register_impl_for` と同様。Issue #728）。
            if self.methods.contains_key(&key) {
                if !own {
                    continue;
                }
                if !self.embedded {
                    return self.err(
                        ErrorKind::DuplicateDefinition,
                        format!("`{tn}` のメソッド `{}` が二重に宣言されている", f.name),
                    );
                }
            }
            if let Some(TypeDef::Struct { fields, .. }) = self.types.get(&tn) {
                if fields.iter().any(|(n, _)| *n == f.name) {
                    return self.err(
                        ErrorKind::MemberConflict,
                        format!(
                            "`{tn}` のフィールドとメソッドに同じ名前 `{}` は付けられない",
                            f.name
                        ),
                    );
                }
            }
            let sig = self.signature(f, Some((&tn, &i.ty)), &outer, &outer_tb, std)?;
            self.methods.insert(key, sig);
        }
        Ok(())
    }

    /// 関数のシグネチャ。`recv` は `impl` の中のとき（型の名前と、`impl` の型）。`outer` は `impl` の型引数。
    pub(super) fn signature(
        &mut self,
        f: &FnDecl,
        recv: Option<(&str, &Type)>,
        outer: &[(String, Vec<Prop>)],
        outer_tb: &[(String, String)],
        standard: bool,
    ) -> R<Sig> {
        let (own, own_tb) = self.generics(&f.generics, true, standard)?;
        let mut generics = outer.to_vec();
        for (n, ps) in own {
            if generics.iter().any(|(m, _)| *m == n) {
                return self.err(
                    ErrorKind::DuplicateDefinition,
                    format!("型引数 `{n}` が `impl` の型引数と重なっている"),
                );
            }
            generics.push((n, ps));
        }
        let mut trait_bounds = outer_tb.to_vec();
        for tb in own_tb {
            if trait_bounds.iter().any(|(m, _)| *m == tb.0) {
                return self.err(
                    ErrorKind::DuplicateDefinition,
                    format!("型引数 `{}` が `impl` の型引数と重なっている", tb.0),
                );
            }
            trait_bounds.push(tb);
        }
        self.tparams = generics.iter().map(|(n, _)| n.clone()).collect();
        let r = self.signature_in(f, recv, generics, trait_bounds);
        self.tparams.clear();
        r
    }

    pub(super) fn signature_in(
        &mut self,
        f: &FnDecl,
        recv: Option<(&str, &Type)>,
        generics: Vec<(String, Vec<Prop>)>,
        trait_bounds: Vec<(String, String)>,
    ) -> R<Sig> {
        let mut params = vec![];
        let mut seen = HashSet::new();
        for p in &f.params {
            if !seen.insert(p.name.clone()) {
                return self.err(
                    ErrorKind::DuplicateDefinition,
                    format!("引数 `{}` が二重にある", p.name),
                );
            }
            params.push((p.name.clone(), self.resolve(&p.ty, Pos::Param)?));
        }
        let has_self = params.first().is_some_and(|(n, _)| n == "self");
        if has_self {
            let Some((tn, ity)) = recv else {
                return self.err(
                    ErrorKind::TypeMismatch,
                    "`self` を受け手に書けるのは `impl` の中のメソッドだけ",
                );
            };
            let want = self.resolve(ity, Pos::Other)?;
            let inner = match &params[0].1 {
                Ty::Ref(_, i) => (**i).clone(),
                t => t.clone(),
            };
            if inner != want {
                return self.err(
                    ErrorKind::TypeMismatch,
                    format!(
                        "受け手 `self` の型は `{w}`・`&{w}`・`&mut {w}` のどれかでなければならない（`{}` は違う。型 `{tn}`）",
                        show(&params[0].1),
                        w = show(&want),
                    ),
                );
            }
        }
        let ret = match &f.ret {
            None => Ty::Unit,
            Some(t) => self.resolve(t, Pos::Ret)?,
        };
        // 関数の型の中の参照は「参照を返す」ことにはならない（ADR 0022 決定 3 で
        // 関数の型が戻り値に置けるようになったため、外側だけを見る）。
        if contains_ref_outside_fn(&ret) {
            let n = params
                .iter()
                .filter(|(_, t)| contains_ref_outside_fn(t))
                .count();
            if n != 1 {
                return self.err(
                    ErrorKind::RefReturnBorrowCount,
                    format!(
                        "参照を返せるのは、借用の引数（型のどこかに参照を含む引数。受け手を含む）がちょうど 1 つの関数だけだが、{n} 個ある（ADR 0003 の規則 3）"
                    ),
                );
            }
        }
        let effects = self.effect_terms(&f.effects, &params)?;
        Ok(Sig {
            generics,
            trait_bounds,
            params,
            ret,
            effects_none: f.effects.is_empty(),
            effects,
            has_self,
        })
    }

    /// 標準ライブラリの最小部分（`stdlib.rs` の表）を関数とメソッドの表に入れる。
    pub(super) fn register_std(&mut self) -> R<()> {
        let saved = self.span;
        // 表のシグネチャは OS 層の型を名指しする。核の検査（`OsItemInCore`）は利用者のコードにだけかける。
        let core = std::mem::replace(&mut self.core, false);
        // ADR 0033 C1: 利用者側で効果上限付き関数の箱を構築する。
        // 引数位置の関数型を格納する言語拡張は行わない。
        let callbacks = self.std_parse(&format!(
            "module std.web\n targets server\n trust none\n{}",
            crate::stdlib::WEB_CALLBACKS
        ))?;
        for item in callbacks.items {
            if let Item::Struct(s) = item {
                let fields = s
                    .fields
                    .iter()
                    .map(|f| Ok((f.name.clone(), self.resolve(&f.ty, Pos::Placed)?)))
                    .collect::<R<Vec<_>>>()?;
                self.types.insert(
                    s.name,
                    TypeDef::Struct {
                        params: vec![],
                        fields,
                    },
                );
            }
        }
        for (layer, sig, effects) in crate::stdlib::FREE_FNS {
            let (name, s) = self.std_sig(&crate::stdlib::free_source(*layer, sig, effects))?;
            self.fns.insert(name, s);
        }
        for (layer, ns, sig, effects) in crate::stdlib::NAMESPACED_FNS {
            let (name, s) = self.std_sig(&crate::stdlib::free_source(*layer, sig, effects))?;
            let key = format!("{ns}.{name}");
            if *layer == crate::stdlib::Layer::Os {
                self.os_items.fns.insert(key.clone());
            }
            self.fns.insert(key, s);
        }
        for (layer, head, fns) in crate::stdlib::IMPLS {
            let file = self.std_parse(&crate::stdlib::impl_source(*layer, head, fns))?;
            if let Some(Item::Impl(i)) = file.items.first() {
                self.register_impl(i, false, true)?;
                if *layer == crate::stdlib::Layer::Os {
                    let tn = self.impl_type_name(i);
                    for f in &i.fns {
                        self.os_items.methods.insert((tn.clone(), f.name.clone()));
                    }
                }
            }
        }
        // 並行処理の API 部品の登録（ADR 0026 決定 3、PR 4-2c）。
        // 標準ライブラリの表には置かない: 核の行の効果は `bare` で使えるものだけという
        // 不変条件（stdlib の単体テスト）があり、`task.*` の効果と衝突するため、検査器の側で登録する。
        let task_fns: &[(&str, &str)] = &[
            ("scope<T>(f: fn(&Scope) -> T) -> T", "task.suspend, of(f)"),
            (
                "all_ok<T, E>(gs: List<fn() -> Result<T, E>>) -> Result<List<T>, E>",
                "task.spawn, task.suspend, of(gs)",
            ),
            (
                "race<T>(gs: List<fn() -> T>) -> T",
                "task.spawn, task.suspend, of(gs)",
            ),
            (
                "timeout<T>(millis: Int, g: fn() -> T) -> Option<T>",
                "clock, task.spawn, task.suspend, of(g)",
            ),
            ("sleep(millis: Int)", "clock, task.suspend"),
            ("yield()", "task.suspend"),
            ("channel<T>() -> (Sender<T>, Receiver<T>)", "none"),
            // 複数ルートの入口（ADR 0031 決定 4-1、PR 6-3d）。
            (
                "roots<T>(limit: Int, f: fn(&RootGroup) -> T) -> T",
                "task.suspend, of(f)",
            ),
            (
                "roots_grace<T>(limit: Int, grace_ms: Int, f: fn(&RootGroup) -> T) -> T",
                "clock, task.suspend, of(f)",
            ),
        ];
        for (sig, effects) in task_fns {
            let (name, s) = self.std_sig(&crate::stdlib::free_source(
                crate::stdlib::Layer::Core,
                sig,
                effects,
            ))?;
            self.fns.insert(format!("task.{name}"), s);
        }
        // `std.ui` の標準操作（ADR 0040 決定 1）。`dom` を持つ行があり、核の行の「`bare` で使える効果だけ」の
        // 不変条件と衝突するので、`task.*` と同じく検査器の側で登録する。browser 専用の検査は呼び出し側（`ui_browser_only`）。
        let gate = std::mem::replace(&mut self.ui_gate, false);
        for (sig, effects) in crate::stdlib::UI_FNS {
            let (name, s) = self.std_sig(&crate::stdlib::free_source(
                crate::stdlib::Layer::Core,
                sig,
                effects,
            ))?;
            self.fns.insert(format!("ui.{name}"), s);
        }
        self.ui_gate = gate;
        // `client` の標準操作（ADR 0041 決定 5）。段 1 は `endpoint` だけ。名前の使用は呼び出し側で記録する。
        let gate = std::mem::replace(&mut self.ui_gate, false);
        for (sig, effects) in crate::stdlib::CLIENT_FNS {
            let (name, s) = self.std_sig(&crate::stdlib::free_source(
                crate::stdlib::Layer::Core,
                sig,
                effects,
            ))?;
            self.fns.insert(format!("client.{name}"), s);
        }
        self.ui_gate = gate;
        // `server` の標準操作（ADR 0041 決定 5、Issue #909）。`targets server` だけで使える検査は呼び出し側（`server_only`）。
        let gate = std::mem::replace(&mut self.ui_gate, false);
        for (sig, effects) in crate::stdlib::SERVER_FNS {
            let (name, s) = self.std_sig(&crate::stdlib::free_source(
                crate::stdlib::Layer::Core,
                sig,
                effects,
            ))?;
            self.fns.insert(format!("server.{name}"), s);
        }
        self.ui_gate = gate;

        let task_impls: &[(&str, &[(&str, &str)])] = &[
            (
                "RootGroup",
                &[("reserve(self: &RootGroup) -> RootSlot", "task.suspend")],
            ),
            (
                "RootSlot",
                &[(
                    "start<C: Sendable>(self: RootSlot, conn: C, g: fn(&C) -> Unit, on_abort: fn(C) -> Unit)",
                    "task.spawn, of(g), of(on_abort)",
                )],
            ),
            (
                "Scope",
                &[(
                    "spawn<T>(self: &Scope, g: fn() -> T) -> TaskHandle<T>",
                    "task.spawn, of(g)",
                )],
            ),
            (
                "<T> TaskHandle<T>",
                &[("join(self: TaskHandle<T>) -> T", "task.suspend")],
            ),
            (
                "<T> Sender<T>",
                &[(
                    "send(self: &Sender<T>, value: T)",
                    "task.share, task.suspend",
                )],
            ),
            (
                "<T> Receiver<T>",
                &[("recv(self: &Receiver<T>) -> T", "task.share, task.suspend")],
            ),
            (
                "<T> SyncShared<T>",
                &[
                    ("new(value: T) -> SyncShared<T>", "none"),
                    ("borrow(self: &SyncShared<T>) -> &T", "task.share"),
                ],
            ),
            (
                "<T: Copyable> SyncShared<T>",
                &[("get(self: &SyncShared<T>) -> T", "task.share")],
            ),
            ("<T> Lock<T>", &[("new(value: T) -> Lock<T>", "none")]),
            (
                "<T> Lock<T>",
                &[(
                    "acquire(self: &Lock<T>) -> Result<LockGuard<T>, LockBroken>",
                    "task.share, task.suspend",
                )],
            ),
            (
                "<T> LockGuard<T>",
                &[
                    ("get(self: &LockGuard<T>) -> &T", "task.share"),
                    ("get_mut(self: &mut LockGuard<T>) -> &mut T", "task.share"),
                ],
            ),
            ("Capacity", &[("new(limit: Int) -> Option<Capacity>", "none"), ("try_acquire(self: &Capacity) -> Option<CapacityPermit>", "task.share")]),
            ("<T> Atomic<T>", &[("new(value: T) -> Atomic<T>", "none")]),
            (
                "<T: Copyable> Atomic<T>",
                &[("load(self: &Atomic<T>) -> T", "task.share, task.suspend")],
            ),
            (
                "<T> Atomic<T>",
                &[("store(self: &Atomic<T>, value: T)", "task.share")],
            ),
        ];
        for (head, fns) in task_impls {
            let file = self.std_parse(&crate::stdlib::impl_source(
                crate::stdlib::Layer::Core,
                head,
                fns,
            ))?;
            if let Some(Item::Impl(i)) = file.items.first() {
                self.register_impl(i, false, true)?;
            }
        }
        self.core = core;
        self.span = saved;
        Ok(())
    }

    /// 原始操作（`raw.名前`）を関数の表に入れる（ADR 0016 の決定 1）。呼べるかどうかは呼ぶ場所で決める。
    pub(super) fn register_raw(&mut self) -> R<()> {
        let saved = self.span;
        let core = std::mem::replace(&mut self.core, false);
        for d in self.raw_defs.clone() {
            if d.premise.trim().is_empty() {
                return self.err(
                    ErrorKind::Unsupported,
                    format!(
                        "原始操作 `{}` の前提の文が空（空にできない。ADR 0016 の決定 1）",
                        d.signature
                    ),
                );
            }
            let src = crate::stdlib::raw_source(d.layer, &d.signature, &d.effects, &d.requires);
            // 検査オプションで外から渡された原始操作も含むため、型名との衝突を検査する。
            let (name, s) = self.std_sig_in(&src, false)?;
            let key = format!("raw.{name}");
            if self.fns.contains_key(&key) {
                return self.err(
                    ErrorKind::DuplicateDefinition,
                    format!("原始操作 `{key}` が二重にある"),
                );
            }
            if d.layer == crate::stdlib::Layer::Os {
                self.os_items.fns.insert(key.clone());
            }
            self.raw_ops.insert(
                key.clone(),
                RawInfo {
                    premise: d.premise.clone(),
                    delegated: d.effects == crate::stdlib::DELEGATED,
                },
            );
            self.fns.insert(key, s);
        }
        self.core = core;
        self.span = saved;
        Ok(())
    }

    /// 原始操作 `key` をいまの場所で使えるか（ADR 0016 の決定 2）。使えなければ `RawOutsideUnchecked`。
    pub(super) fn raw_allowed(&self, key: &str, as_value: bool) -> R<()> {
        let why = if as_value {
            "原始操作は関数の値として使えない（`unchecked` の関数の本体で直接呼ぶ）"
        } else if self.refine || self.contract {
            "契約の式（`requires`・`ensures`・篩型の条件）の中では原始操作を呼べない"
        } else if self.closure_depth > 0 {
            "クロージャの本体の中では原始操作を呼べない（クロージャは関数の外へ持ち出されうる）"
        } else if !self.raw_fn {
            "原始操作は `unchecked` の節を持つ関数の本体でだけ呼べる"
        } else {
            return Ok(());
        };
        self.err(ErrorKind::RawOutsideUnchecked, format!("`{key}`: {why}"))
    }

    fn std_parse(&self, src: &str) -> R<File> {
        crate::parser::parse_std(src).map_err(|e| {
            Error::new(
                ErrorKind::Unsupported,
                self.span,
                format!(
                    "標準ライブラリの表が読めない（処理系の誤り）: {}\n{src}",
                    e.message
                ),
            )
        })
    }

    fn std_sig(&mut self, src: &str) -> R<(String, Sig)> {
        self.std_sig_in(src, true)
    }

    fn std_sig_in(&mut self, src: &str, standard: bool) -> R<(String, Sig)> {
        let file = self.std_parse(src)?;
        let Some(Item::Fn(f)) = file.items.first() else {
            return self.err(ErrorKind::Unsupported, "標準ライブラリの表が読めない");
        };
        let sig = self.signature(f, None, &[], &[], standard)?;
        Ok((f.name.clone(), sig))
    }

    /// 仮の関数（標準ライブラリが入るまでのテスト用）を関数の表に入れる。
    pub(super) fn register_primitives(&mut self) -> R<()> {
        for p in self.prims.clone() {
            let src = format!(
                "module p.p\n  targets server\n  trust none\n\nfn {}\n  intent \"p\"\n  requires none\n  ensures none\n  effects none\n{{\n}}\n",
                p.signature
            );
            let file = parse(&src)?;
            let Some(Item::Fn(f)) = file.items.first() else {
                continue;
            };
            if self.fns.contains_key(&f.name) {
                return self.err(
                    ErrorKind::DuplicateDefinition,
                    format!("仮の関数 `{}` が二重にある", f.name),
                );
            }
            let mut sig = self.signature(f, None, &[], &[], false)?;
            let fx: Vec<Effect> = p
                .effects
                .iter()
                .map(|e| Effect::Category(e.split('.').map(str::to_string).collect()))
                .collect();
            sig.effects = self.effect_terms(&fx, &sig.params)?;
            sig.effects_none = fx.is_empty();
            self.fns.insert(f.name.clone(), sig);
        }
        Ok(())
    }
}
