use std::io::Write;
use std::process::ExitCode;

const USAGE: &str = "使い方:\n  sigil [run と同じオプション] [--allow <効果>[=<値>]]... <ファイル> [引数...]  検査のあと main を実行する（効果は既定で全拒否。--allow は console・env.args・env.get=<名前>・fs.read=<パス>・fs.write=<パス>・net.client=<宛先:ポート>・net.server=<宛先:ポート>・process.exit・process=<絶対パス>・clock・random。process は SIGIL_PROCESS_ALLOW も許すときだけ動く。許可を与えるのは --allow だけ）（戻り値は標準出力へ出さず、Int なら下位 8 ビットを終了コードにし、Unit などは 0。異常停止は 70、検査・読み込みの失敗は 1、使い方の誤りは 2）\n  sigil repl [--trace-drops] [--root <根>] [--trust-base <モジュール>]... [--allow <効果>[=<値>]]...  標準入力から定義（fn・let）と式を 1 つずつ読み、定義は検査に通ったときだけセッションに加え（再定義は全体の再検査が通るときだけ）、式は検査のあと評価して値を標準出力へ出す（継続行は構文として完結するまで読む。効果は既定で全拒否で、許可は起動時の --allow だけ。値は標準出力、検査の誤りと停止は標準エラー。EOF で終わるとき失敗した入力が無ければ 0、あれば最初の失敗の種別（検査・構文 1、停止 70）、使い方の誤りは 2、process.exit(n) は n）\n  sigil parse <ファイル>...        字句解析と構文解析だけを行い、最初のエラーを表示する\n  sigil fmt [--check] <ファイル>... 正規形に整形する（--check は書き換えず、最初の違反を表示して 1 で終わる）\n  sigil spec [--json] [--root <根>] <ファイル>    （--root の既定は現在のディレクトリ。trust base の許可は検査しない）仕様（モジュール・型・関数のシグネチャと 4 節）を日本語で表示する（利用者のモジュールだけ。埋め込みの std は出さない）\n  sigil spec [--json] --std        処理系に埋め込んだ標準モジュール（確保器 std.os.alloc など）の仕様を表示する\n  sigil check [--json] [--root <根>] [--trust-base <モジュール>]... <ファイル>...        （--root の既定は現在のディレクトリ。`use` を辿る）構文解析のあと型検査を行い、最初の型エラー・効果のエラー・移動のエラー・借用のエラー・クロージャと契約の式のエラーを表示する\n  sigil ide [--allow-dir <ディレクトリ>]... [--port <ポート>] [--host <アドレス>] [--client js|wasm]        IDE（仕様表示・仕様差分・検証結果）を起動する（既定は 127.0.0.1:8080・js・現在のディレクトリだけ許可。境界と上限は H4a のサーバーが持つ）\n  sigil lsp [--trust-base <モジュール>]...        言語サーバー（LSP）を標準入出力で動かし、診断を返す\n  sigil run [--root <根>] [--raw-argv] [--trace-drops] [--trust-base <モジュール>]... [--fs-double 仮のパス=実ファイル]... <ファイル> <関数> [引数...] `use` で辿れるモジュールを結んで検査のあと関数を実行する（--root の既定は現在のディレクトリ。引数は true/false・整数・小数・[a,b,...]・それ以外は文字列）。異常停止は終了コード 70。--raw-argv は仮引数のない入口で、引数を型変換せず env.args() に渡す\n  sigil build --python [--root <根>] [--trust-base <モジュール>]... [--response-limit <関数>=<バイト数>]... <ファイル> <関数>... -o <出力ディレクトリ>  Python 束縛を <出力ディレクトリ>（Python のパッケージ名）に作る（libsigil.so・__init__.py・_worker.py。全入口の検査が通ったときだけ生成し、既にある出力先は上書きしない）。応答上限は入口ごとに既定 1 MiB。束縛できるのは console 効果のない入口で、値は Int・Bool・Unit・Float・String・Bytes（複製）と List・組・構造体・列挙型（取っ手で返す）。篩型は基底型で運び、Python の例外は契約・Err・上限・停止ごとに分かれる\n  sigil build --target fullstack [--emit js|wasm] [--root <根>] --client <ファイル> <関数> --server <ファイル> <関数> -o <出力ディレクトリ>  クライアント（`--emit js --ui` 相当）とサーバー（ネイティブ）を作り、生成後に秘密の混入を走査する（<出力>/client/app.mjs・boot.mjs・index.html と <出力>/server/app。全部成功したときだけ置き換える）\n  sigil build [--emit js|wasm|native] [--ui] [--root <根>] [--trace-drops] [--raw-argv] [--trust-base <モジュール>]... <ファイル> <関数> -o <出力> `use` で辿れるモジュールを結んで実行ファイルを作る（--root の既定は現在のディレクトリ。無指定と `--emit native` はネイティブの実行ファイルで cc が要る）。`--emit js` なら ES module（.mjs）を作る（`targets browser` の入口。引数は生成物の invoke(args, host) で渡す。--trace-drops を付けた生成物は host.traceDrop を要求する。--emit js では --root・--trace-drops・--ui 以外の指定は不可。`--emit js --ui` は入口 `fn(UiRoot) -> Result<UiMount, UiError>`（効果 dom）から `mount(rootElement, host)` を export する module を作る）。`--emit wasm [--ui]` は <出力>.mjs（`load(host)` を export する ES module。.wasm の SHA-256 を持つ）と同じ名前の .wasm を作る（-o は .mjs。--root・--trace-drops・--ui 以外の指定は不可。非 UI の入口の引数・戻り値は、スカラー・String・Bytes・List・組・構造体・列挙型（Option・Result を含む）で、JS 出力と同じ値の表現。引数の篩型は入口の実行前に条件を検査する。関数値などの対応外は生成前に拒否し JS へは切り替えない。Node.js での成功はブラウザ対応を意味しない）。未知の出力器・重複／矛盾した指定・不正な入口は終了コード 1、成功は 0。失敗時に部分的な出力を残さず、既存の出力も上書きしない\n  sigil test --ct [--root <根>] [--manifest <Sigil.toml>] [--no-clif]  Sigil.toml の [testing.constant_time] の対象を、静的検査（R1〜R6）と CLIF 検査にかける（`verify --ct` は別名）";

fn read_text(path: &str) -> Result<String, String> {
    sigil::modpath::read_source(std::path::Path::new(path))
}

fn read(path: &str) -> Option<String> {
    match read_text(path) {
        Ok(s) => Some(s),
        Err(e) => {
            eprintln!("{path}: 読めない: {e}");
            None
        }
    }
}

use sigil::shared_args::parse_arg;

/// 異常停止の終了コード（ADR 0006 の M3 の記録）。種類によらず同じ値。
const EXIT_ABNORMAL_STOP: u8 = 70;

fn done(failed: bool) -> ExitCode {
    if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    match args.first().map(String::as_str) {
        Some("parse") if args.len() > 1 => {
            let mut failed = false;
            for path in &args[1..] {
                let Some(src) = read(path) else {
                    failed = true;
                    continue;
                };
                match sigil::parse(&src) {
                    Ok(_) => println!("{path}: ok"),
                    Err(e) => {
                        eprintln!("{path}:{e}");
                        failed = true;
                    }
                }
            }
            done(failed)
        }
        Some("fmt") => {
            let check = args.get(1).map(String::as_str) == Some("--check");
            let files = &args[if check { 2 } else { 1 }..];
            if files.is_empty() {
                eprintln!("{USAGE}");
                return ExitCode::from(2);
            }
            let mut failed = false;
            for path in files {
                // 書き戻しの照合用に、読む前の状態を控える
                let stamp = sigil::fmt::Stamp::take(std::path::Path::new(path));
                let Some(src) = read(path) else {
                    failed = true;
                    continue;
                };
                if check {
                    match sigil::fmt::check(&src) {
                        Ok(None) => println!("{path}: ok"),
                        Ok(Some(d)) => {
                            eprintln!(
                                "{path}:{}: 正規形でない\n  実際: {}\n  正規: {}",
                                d.line, d.found, d.expected
                            );
                            failed = true;
                        }
                        Err(e) => {
                            eprintln!("{path}:{e}");
                            failed = true;
                        }
                    }
                } else {
                    match sigil::fmt::format(&src) {
                        Ok(out) => {
                            if out != src {
                                let written = stamp.and_then(|st| {
                                    sigil::fmt::write_atomic_if_unchanged(
                                        std::path::Path::new(path),
                                        &out,
                                        &st,
                                    )
                                });
                                if let Err(e) = written {
                                    eprintln!("{path}: 書けない: {e}");
                                    failed = true;
                                    continue;
                                }
                                println!("{path}: 整形した");
                            } else {
                                println!("{path}: 変更なし");
                            }
                        }
                        Err(e) => {
                            eprintln!("{path}:{e}");
                            failed = true;
                        }
                    }
                }
            }
            done(failed)
        }
        Some("check") if args.len() > 1 => {
            let mut trust_base: Vec<String> = vec![];
            let mut json = false;
            let mut root: Option<String> = None;
            let mut i = 1;
            loop {
                match args.get(i).map(String::as_str) {
                    Some("--root") => {
                        let Some(r) = args.get(i + 1) else {
                            eprintln!("--root にはディレクトリが要る");
                            return ExitCode::from(2);
                        };
                        root = Some(r.clone());
                        i += 2;
                    }
                    Some("--trust-base") => {
                        let Some(m) = args.get(i + 1) else {
                            eprintln!("--trust-base にはモジュール名が要る");
                            return ExitCode::from(2);
                        };
                        trust_base.push(m.clone());
                        i += 2;
                    }
                    Some("--json") => {
                        json = true;
                        i += 1;
                    }
                    _ => break,
                }
            }
            if args.len() <= i {
                eprintln!("{USAGE}");
                return ExitCode::from(2);
            }
            let root_dir = root_dir(root.as_deref());
            match sigil::project::load_trust_base_file(&root_dir) {
                Ok(modules) => {
                    for m in modules {
                        if !trust_base.contains(&m) {
                            trust_base.push(m);
                        }
                    }
                }
                Err(e) => {
                    eprintln!("{e}");
                    return ExitCode::FAILURE;
                }
            }
            let copts = sigil::effects::Options {
                trust_base,
                // `sigil check` は、独立な宣言の誤りを宣言ごとに 1 件までまとめて返す（ADR 0019 の追記 U1-4）。
                all_errors: true,
                ..Default::default()
            };
            let mut failed = false;
            let mut diagnostics = vec![];
            // 入力ファイルごとの検査の結果（`checks`。Issue #995）。
            let mut outcomes: Vec<(String, sigil::check_status::Outcome)> = vec![];
            // 通ったファイルの契約の項目別の結果（`contracts`。ADR 0094 決定 3）。
            let mut contract_items: Vec<(String, sigil::check_status::FileContracts)> = vec![];
            for path in &args[i..] {
                let src = match read_text(path) {
                    Ok(s) => s,
                    Err(e) if json => {
                        // 読めないファイルも診断にする（ADR 0019 決定 2。位置は null）。
                        diagnostics.push(sigil::diag::read_error_json(
                            path.as_str(),
                            &format!("読めない: {e}"),
                        ));
                        outcomes.push((
                            path.clone(),
                            sigil::check_status::Outcome::Unread {
                                diagnostic: diagnostics.len() - 1,
                            },
                        ));
                        failed = true;
                        continue;
                    }
                    Err(e) => {
                        eprintln!("{path}: 読めない: {e}");
                        failed = true;
                        continue;
                    }
                };
                let (file_path, checked) = match sigil::project::check_project(
                    &root_dir,
                    std::path::Path::new(path),
                    &copts,
                ) {
                    Ok(()) => (path.clone(), Ok(())),
                    Err(sigil::project::ProjectError::Diag { file, error }) => {
                        (file.display().to_string(), Err(error))
                    }
                    Err(sigil::project::ProjectError::Read { file, msg }) => {
                        let f = file.display().to_string();
                        if json {
                            diagnostics.push(sigil::diag::read_error_json(
                                f.as_str(),
                                &format!("読めない: {msg}"),
                            ));
                            outcomes.push((
                                path.clone(),
                                sigil::check_status::Outcome::Unread {
                                    diagnostic: diagnostics.len() - 1,
                                },
                            ));
                        } else {
                            eprintln!("{f}: 読めない: {msg}");
                        }
                        failed = true;
                        continue;
                    }
                };
                match checked {
                    Ok(()) if !json => println!("{path}: ok"),
                    Ok(()) => {
                        outcomes.push((path.clone(), sigil::check_status::Outcome::Passed));
                        // 通ったファイルだけを証明器にかける。構文は検査を通っているので読める。
                        let checked_at = sigil::check_status::now_unix();
                        let items = match sigil::parser::parse(&src) {
                            Ok(file) => sigil::check_status::contract_items(
                                &file,
                                &sigil::prove::Options::default(),
                                &mut |name, inputs| {
                                    sigil::check_status::reproduces_in_project(
                                        &root_dir,
                                        std::path::Path::new(path),
                                        name,
                                        inputs,
                                    )
                                },
                            ),
                            Err(_) => vec![],
                        };
                        // 検査のあとにソースを読み直し、検査した版（`src`）と違えば `Stale`（ADR 0094 決定 4）。
                        let now_src = read_text(path).ok();
                        contract_items.push((
                            path.clone(),
                            sigil::check_status::FileContracts::bind(
                                items,
                                &src,
                                now_src.as_deref(),
                                checked_at,
                            ),
                        ));
                    }
                    Err(e) if json => {
                        // 範囲の終端のために、診断のファイル（`use` で辿った別のモジュールのこともある）の本文を読む。
                        let diag_src = if file_path == *path {
                            Some(src.clone())
                        } else {
                            read_text(&file_path).ok()
                        };
                        // 同じファイルの独立な宣言の診断は、宣言の順に続けて返す（先頭の診断に続きが付く）。
                        let mut items = vec![];
                        for d in e.all() {
                            diagnostics.push(d.to_json_in(&file_path, diag_src.as_deref()));
                            items.push((d.kind.clone(), diagnostics.len() - 1));
                        }
                        outcomes.push((
                            path.clone(),
                            if items.len() == 1 {
                                sigil::check_status::Outcome::Failed {
                                    kind: e.kind.clone(),
                                    diagnostic: items[0].1,
                                }
                            } else {
                                sigil::check_status::Outcome::FailedAll { items }
                            },
                        ));
                        failed = true;
                    }
                    Err(e) => {
                        for d in e.all() {
                            eprintln!("{file_path}:{d}");
                        }
                        failed = true;
                    }
                }
            }
            if json {
                let checks: Vec<sigil::json::Value> = outcomes
                    .iter()
                    .flat_map(|(f, o)| {
                        let fc = contract_items
                            .iter()
                            .find(|(cf, _)| cf == f)
                            .map(|(_, v)| v);
                        sigil::check_status::checks_for_with(f, o, fc)
                    })
                    .collect();
                let sources: Vec<sigil::json::Value> = contract_items
                    .iter()
                    .map(|(f, v)| sigil::check_status::source_entry(f, v))
                    .collect();
                let contracts: Vec<sigil::json::Value> = contract_items
                    .iter()
                    .flat_map(|(f, v)| sigil::check_status::contract_entries(f, v))
                    .collect();
                let out = sigil::json::obj(vec![
                    ("format", 1i64.into()),
                    ("ok", (!failed).into()),
                    ("diagnostics", sigil::json::Value::Arr(diagnostics)),
                    // 欄の追加（ADR 0019 決定 1: 欄を足すときは `format` を上げない）。
                    ("checks", sigil::json::Value::Arr(checks)),
                    // 契約を持つ項目ごとの結果（ADR 0094 決定 3 / 段 2。欄の追加なので `format` は 1 のまま）。
                    ("contracts", sigil::json::Value::Arr(contracts)),
                    // 契約を検査したファイルごとの版（ダイジェスト・時刻。ADR 0094 決定 4 / 段 3。欄の追加）。
                    ("sources", sigil::json::Value::Arr(sources)),
                ]);
                let _ = writeln!(std::io::stdout(), "{out}");
            }
            done(failed)
        }
        Some("ide") => sigil::ide::run(&args[1..]),
        Some("lsp") => {
            let mut trust_base = vec![];
            let mut i = 1;
            while args.get(i).map(String::as_str) == Some("--trust-base") {
                let Some(m) = args.get(i + 1) else {
                    eprintln!("--trust-base にはモジュール名が要る");
                    return ExitCode::from(2);
                };
                trust_base.push(m.clone());
                i += 2;
            }
            if i < args.len() {
                eprintln!("{USAGE}");
                return ExitCode::from(2);
            }
            let stdin = std::io::stdin();
            let code = sigil::lsp::serve(stdin.lock(), std::io::stdout().lock(), trust_base);
            ExitCode::from(code as u8)
        }
        Some("spec") if args.len() >= 2 => {
            let mut json = false;
            let mut std_mode = false;
            let mut root: Option<&str> = None;
            let mut i = 1;
            loop {
                match args.get(i).map(String::as_str) {
                    Some("--json") => {
                        json = true;
                        i += 1;
                    }
                    Some("--std") => {
                        std_mode = true;
                        i += 1;
                    }
                    Some("--root") => {
                        let Some(r) = args.get(i + 1) else {
                            eprintln!("--root にはディレクトリが要る");
                            return ExitCode::from(2);
                        };
                        root = Some(r);
                        i += 2;
                    }
                    _ => break,
                }
            }
            if std_mode {
                // `--std` は埋め込みの標準モジュールの仕様。ファイルと `--root` は取らない（補足 C-2）。
                if args.len() != i || root.is_some() {
                    eprintln!("{USAGE}");
                    return ExitCode::from(2);
                }
                let opts = sigil::effects::Options::default();
                let result = if json {
                    sigil::spec::std_json(&opts).map(|v| format!("{v}\n"))
                } else {
                    sigil::spec::std_text(&opts)
                };
                return match result {
                    Ok(out) => {
                        print!("{out}");
                        ExitCode::SUCCESS
                    }
                    Err(e) => {
                        eprintln!("std:{e}");
                        ExitCode::FAILURE
                    }
                };
            }
            if args.len() != i + 1 {
                eprintln!("{USAGE}");
                return ExitCode::from(2);
            }
            let path = &args[i];
            // 入口は `check`・`run` と同じ `modpath::load` の確認で読む（開いたファイルから読み、同じ開いたファイルで実体が根の下か
            // 確かめる。読んだ本文と確認した実体が別のファイルにならない。Issue #1010）。
            let src = match sigil::modpath::spec_source(
                &root_dir(root),
                std::path::Path::new(path),
                &mut || {},
            ) {
                Ok(s) => s,
                Err(sigil::modpath::LoadError::Io(m)) => {
                    eprintln!("{path}: 読めない: {m}");
                    return ExitCode::FAILURE;
                }
                Err(sigil::modpath::LoadError::Lang(e)) => {
                    eprintln!("{path}:{e}");
                    return ExitCode::FAILURE;
                }
            };
            let result = if json {
                sigil::spec::extract(&src).map(|s| format!("{}\n", s.to_json()))
            } else {
                sigil::spec::spec(&src)
            };
            match result {
                Ok(out) => {
                    print!("{out}");
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("{path}:{e}");
                    ExitCode::FAILURE
                }
            }
        }
        Some("repl") => repl(&args[1..]),
        Some("run") if args.len() >= 3 => run(&args[1..], None),
        // 定数時間の検査（ADR 0061 決定 3）。`verify --ct` は別名。
        Some("test" | "verify") if args[1..].iter().any(|a| a == "--ct") => {
            ExitCode::from(sigil::ct::run::cli(&args[1..]))
        }
        Some("build") => {
            // 不正な指定は終了コード 1（ADR 0039 決定 5）。usage の表示だけでは終わらせない。
            let mut trace = false;
            let mut raw_argv = false;
            let mut fs_double = false;
            let mut trust_base: Vec<String> = vec![];
            let mut root: Option<String> = None;
            let mut python = false;
            let mut limits = std::collections::BTreeMap::new();
            let mut emit: Option<String> = None;
            let mut ui = false;
            let mut target: Option<String> = None;
            let mut client: Option<(String, String)> = None;
            let mut server: Option<(String, String)> = None;
            let mut rest: Vec<&String> = args[1..].iter().collect();
            loop {
                match rest.first().map(|s| s.as_str()) {
                    Some("--python") => {
                        if python {
                            eprintln!("--python が重複している");
                            return ExitCode::FAILURE;
                        }
                        python = true;
                        rest.remove(0);
                    }
                    Some("--response-limit") => {
                        let Some((name, size)) = rest
                            .get(1)
                            .and_then(|v| v.split_once('='))
                            .filter(|(name, _)| !name.is_empty())
                        else {
                            eprintln!("--response-limit には <関数>=<バイト数> が要る");
                            return ExitCode::FAILURE;
                        };
                        let Ok(bytes) = size.parse::<u64>() else {
                            eprintln!("{name} の応答上限が不正（{size}）");
                            return ExitCode::FAILURE;
                        };
                        if limits.insert(name, bytes).is_some() {
                            eprintln!("{name} の応答上限が重複している");
                            return ExitCode::FAILURE;
                        }
                        rest.drain(..2);
                    }
                    Some("--emit") => {
                        let Some(v) = rest.get(1).map(|s| s.to_string()) else {
                            eprintln!("--emit には js・wasm・native のどれかが要る");
                            return ExitCode::FAILURE;
                        };
                        if let Some(prev) = &emit {
                            eprintln!("--emit が重複している（{prev} と {v}）");
                            return ExitCode::FAILURE;
                        }
                        if v != "js" && v != "native" && v != "wasm" {
                            eprintln!("未知の出力器 --emit {v}（js・wasm・native）");
                            return ExitCode::FAILURE;
                        }
                        emit = Some(v);
                        rest.drain(..2);
                    }
                    Some("--target") => {
                        let Some(v) = rest.get(1).map(|s| s.to_string()) else {
                            eprintln!("--target には fullstack が要る");
                            return ExitCode::FAILURE;
                        };
                        if target.is_some() {
                            eprintln!("--target が重複している");
                            return ExitCode::FAILURE;
                        }
                        if v != "fullstack" {
                            eprintln!("未知の --target {v}（fullstack）");
                            return ExitCode::FAILURE;
                        }
                        target = Some(v);
                        rest.drain(..2);
                    }
                    Some(which @ ("--client" | "--server")) => {
                        let which = which.to_string();
                        let (Some(f), Some(func)) = (rest.get(1), rest.get(2)) else {
                            eprintln!("{which} には <ファイル> <関数> が要る");
                            return ExitCode::FAILURE;
                        };
                        let slot = if which == "--client" {
                            &mut client
                        } else {
                            &mut server
                        };
                        if slot.is_some() {
                            eprintln!("{which} が重複している");
                            return ExitCode::FAILURE;
                        }
                        *slot = Some((f.to_string(), func.to_string()));
                        rest.drain(..3);
                    }
                    Some("--raw-argv") => {
                        raw_argv = true;
                        rest.remove(0);
                    }
                    Some("--ui") => {
                        if ui {
                            eprintln!("--ui が重複している");
                            return ExitCode::FAILURE;
                        }
                        ui = true;
                        rest.remove(0);
                    }
                    Some("--trace-drops") => {
                        trace = true;
                        rest.remove(0);
                    }
                    Some("--trust-base") => {
                        let Some(v) = rest.get(1) else {
                            eprintln!("--trust-base にはモジュール名が要る");
                            return ExitCode::FAILURE;
                        };
                        trust_base.push(v.to_string());
                        rest.drain(..2);
                    }
                    Some("--fs-double") => {
                        if rest.len() < 2 {
                            eprintln!("--fs-double には 仮のパス=実ファイル が要る");
                            return ExitCode::FAILURE;
                        }
                        fs_double = true;
                        rest.drain(..2);
                    }
                    Some("--root") => {
                        let Some(v) = rest.get(1) else {
                            eprintln!("--root には根のパスが要る");
                            return ExitCode::FAILURE;
                        };
                        if let Some(prev) = &root {
                            eprintln!("--root が重複している（{prev} と {v}）");
                            return ExitCode::FAILURE;
                        }
                        root = Some(v.to_string());
                        rest.drain(..2);
                    }
                    Some(other) if other.starts_with("--") => {
                        eprintln!("build の未知の指定 {other}");
                        eprintln!("{USAGE}");
                        return ExitCode::FAILURE;
                    }
                    _ => break,
                }
            }
            if python {
                if target.is_some()
                    || client.is_some()
                    || server.is_some()
                    || emit.is_some()
                    || ui
                    || trace
                    || raw_argv
                    || fs_double
                {
                    eprintln!(
                        "--python と併用できるのは --root・--trust-base・--response-limit だけ"
                    );
                    return ExitCode::FAILURE;
                }
                return match python_precheck(&root_dir(root.as_deref()), trust_base, &rest, limits)
                {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(e) => {
                        eprintln!("{e}");
                        ExitCode::FAILURE
                    }
                };
            }
            if !limits.is_empty() {
                eprintln!("--response-limit は --python でだけ使える");
                return ExitCode::FAILURE;
            }
            if target.is_some() {
                // `--target fullstack`（ADR 0041 決定 6）。入口は `--client`・`--server` で指す。
                if matches!(emit.as_deref(), Some("native"))
                    || ui
                    || raw_argv
                    || fs_double
                    || trace
                    || !trust_base.is_empty()
                {
                    eprintln!("--target fullstack は --emit native・--ui・--raw-argv・--fs-double・--trace-drops・--trust-base と併用できない（--emit js|wasm はクライアントの出力の選択）");
                    return ExitCode::FAILURE;
                }
                let (Some(c), Some(s)) = (client, server) else {
                    eprintln!("--target fullstack には --client <ファイル> <関数> と --server <ファイル> <関数> が要る");
                    return ExitCode::FAILURE;
                };
                if rest.len() != 2 || rest[0].as_str() != "-o" {
                    eprintln!("--target fullstack には -o <出力ディレクトリ> だけが要る");
                    eprintln!("{USAGE}");
                    return ExitCode::FAILURE;
                }
                let plan = sigil::fullstack::Plan {
                    root: root_dir(root.as_deref()),
                    client: (std::path::PathBuf::from(c.0), c.1),
                    server: (std::path::PathBuf::from(s.0), s.1),
                    dist: std::path::PathBuf::from(rest[1].as_str()),
                    client_wasm: emit.as_deref() == Some("wasm"),
                };
                return match sigil::fullstack::build(&plan) {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(e) => {
                        eprintln!("{e}");
                        ExitCode::FAILURE
                    }
                };
            }
            if client.is_some() || server.is_some() {
                eprintln!("--client・--server は --target fullstack でだけ使える");
                return ExitCode::FAILURE;
            }
            let n = rest.len();
            if n != 4 || rest[n - 2].as_str() != "-o" {
                eprintln!("build には <ファイル> <関数> -o <出力> が要る");
                eprintln!("{USAGE}");
                return ExitCode::FAILURE;
            }
            let out = rest[n - 1].clone();
            let func = rest[n - 3].clone();
            let file = rest[0];
            let root_dir = root_dir(root.as_deref());
            if ui && !matches!(emit.as_deref(), Some("js") | Some("wasm")) {
                eprintln!(
                    "--ui は --emit js か --emit wasm でだけ使える（ネイティブ出力は未対応。ADR 0040 決定 6）"
                );
                return ExitCode::FAILURE;
            }
            if emit.as_deref() == Some("wasm") {
                // Wasm 出力も `--root`・`--trace-drops`・`--ui` だけを受け付ける（ADR 0042 決定 6）。
                if raw_argv || fs_double || !trust_base.is_empty() {
                    eprintln!(
                        "--emit wasm は --raw-argv・--fs-double・--trust-base と併用できない"
                    );
                    return ExitCode::FAILURE;
                }
                return match sigil::codegen::wasm::cli::build_project(
                    &root_dir,
                    std::path::Path::new(file),
                    &func,
                    std::path::Path::new(&out),
                    trace,
                    ui,
                ) {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(
                        e @ sigil::codegen::wasm::cli::WasmCliError::Run(
                            sigil::exec::RunError::Module { .. },
                        ),
                    ) => {
                        eprintln!("{e}");
                        ExitCode::FAILURE
                    }
                    Err(e) => {
                        eprintln!("{file}:{e}");
                        ExitCode::FAILURE
                    }
                };
            }
            if emit.as_deref() == Some("js") {
                // JS 出力は `--root` と `--trace-drops` だけを受け付ける（ADR 0039 決定 5。矛盾する指定は 1 で終わる）。
                if raw_argv || fs_double || !trust_base.is_empty() {
                    eprintln!("--emit js は --raw-argv・--fs-double・--trust-base と併用できない");
                    return ExitCode::FAILURE;
                }
                let build_js = if ui {
                    sigil::codegen::js::build_ui_project
                } else {
                    sigil::codegen::js::build_project
                };
                return match build_js(
                    &root_dir,
                    std::path::Path::new(file),
                    &func,
                    std::path::Path::new(&out),
                    trace,
                ) {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(sigil::codegen::js::JsBuildError::Run(
                        e @ sigil::exec::RunError::Module { .. },
                    )) => {
                        eprintln!("{e}");
                        ExitCode::FAILURE
                    }
                    Err(e) => {
                        eprintln!("{file}:{e}");
                        ExitCode::FAILURE
                    }
                };
            }
            if fs_double {
                eprintln!("build では --fs-double は使えない（sigil run の指定）");
                return ExitCode::FAILURE;
            }
            match sigil::project::load_trust_base_file(&root_dir) {
                Ok(modules) => {
                    for m in modules {
                        if !trust_base.contains(&m) {
                            trust_base.push(m);
                        }
                    }
                }
                Err(e) => {
                    eprintln!("{e}");
                    return ExitCode::FAILURE;
                }
            }
            let opts = sigil::codegen::Opts {
                trace_drops: trace,
                trust_base,
            };
            let build = if raw_argv {
                sigil::native::build_project_raw_argv
            } else {
                sigil::native::build_project
            };
            match build(
                &root_dir,
                std::path::Path::new(file),
                &func,
                &opts,
                std::path::Path::new(&out),
            ) {
                Ok(()) => ExitCode::SUCCESS,
                Err(sigil::native::BuildError::Run(e @ sigil::exec::RunError::Module { .. })) => {
                    eprintln!("{e}");
                    ExitCode::FAILURE
                }
                Err(e) => {
                    eprintln!("{file}:{e}");
                    ExitCode::FAILURE
                }
            }
        }
        // 使い方と版（Issue #1170）。引数がこの 1 語だけのときに限る。入口のファイルの名前は `.sigil` で終わる必要があり
        // （ADR 0021。`help`・`--help` などは入口になれない）ので、`sigil <ファイル> [引数...]` のスクリプト実行
        // （ADR 0096）とはぶつからない。後ろに引数があるときは従来どおりファイルとして扱う。
        Some("--help" | "-h" | "help") if args.len() == 1 => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Some("--version" | "version") if args.len() == 1 => {
            println!("sigil {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        // 引数が足りないサブコマンドにも従来どおり使い方を表示する。
        None | Some("parse" | "check" | "spec" | "run" | "test" | "verify") => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
        Some(_) => run(&args, Some("main")),
    }
}

/// `--allow 種類[=値]` を許可に足す（ADR 0096 決定 3）。種類は次のとおり。
/// `console`・`env.args`・`env.get=<名前>`・`fs.read=<パス>`・`fs.write=<パス>`・`net.client=<宛先:ポート>`・
/// `net.server=<宛先:ポート>`（宛先は IP アドレスか `localhost`、ポートは数または `*`）・`process.exit`・
/// `process=<絶対パス>`・`clock`・`random`。
fn parse_allow(p: &mut sigil::exec::Permissions, spec: &str) -> Result<(), String> {
    let (kind, value) = match spec.split_once('=') {
        Some((k, v)) => (k, Some(v)),
        None => (spec, None),
    };
    let flag = |b: &mut bool| match value {
        None => {
            *b = true;
            Ok(())
        }
        Some(_) => Err(format!("{kind} は値を取らない")),
    };
    let need = || match value {
        Some(v) if !v.is_empty() => Ok(v),
        _ => Err(format!("{kind}=<値> の形で値が要る")),
    };
    let path = || -> Result<std::path::PathBuf, String> {
        let v = need()?;
        sigil::exec::Permissions::resolve_path(v).ok_or_else(|| format!("パス {v} を解決できない"))
    };
    let net = || -> Result<String, String> {
        let v = need()?;
        let (host, port) = v.rsplit_once(':').ok_or("宛先:ポート の形が要る")?;
        let host = host.trim_start_matches('[').trim_end_matches(']');
        if host != "localhost" && host.parse::<std::net::IpAddr>().is_err() {
            return Err(format!("宛先 {host} は IP アドレスか localhost"));
        }
        if port != "*" && port.parse::<u16>().is_err() {
            return Err(format!("ポート {port} は数か *"));
        }
        Ok(v.to_string())
    };
    match kind {
        "console" => flag(&mut p.console),
        "env.args" => flag(&mut p.env_args),
        "env.get" => {
            p.env_names.push(need()?.to_string());
            Ok(())
        }
        "fs.read" => {
            p.fs_read.push(path()?);
            Ok(())
        }
        "fs.write" => {
            p.fs_write.push(path()?);
            Ok(())
        }
        "net.client" => {
            p.net_client.push(net()?);
            Ok(())
        }
        "net.server" => {
            p.net_server.push(net()?);
            Ok(())
        }
        "process.exit" => flag(&mut p.process_exit),
        "process" => {
            let v = need()?;
            // 絶対パスかは OS の規則で判定する（Windows は `C:\...`、Unix は `/...`）。
            // 正規化はしない（許可表との照合は従来どおり文字列の完全一致）。
            if !std::path::Path::new(v).is_absolute() {
                return Err("process は絶対パス".into());
            }
            p.process.push(v.to_string());
            Ok(())
        }
        "clock" => flag(&mut p.clock),
        "random" => flag(&mut p.random),
        _ => Err("知らない種類（console・env.args・env.get・fs.read・fs.write・net.client・net.server・process.exit・process・clock・random）".into()),
    }
}

/// 実行指定行（1 行目の `#!`）に、許可や信頼基盤を広げる旗（`--allow`・`--trust-base`）が書かれていれば、その旗を返す。
/// 許可はファイルの中に書かない（ADR 0096 決定 3）。直接実行（`./file`）では OS が実行指定行の引数を `sigil` に渡すので、
/// `sigil` がファイルの 1 行目を見て拒否する（Issue #1151 の B1）。旗は空白区切りの語として見る（`--allow=...` の形も同じ旗とみなす）。
fn shebang_widening_flag(src: &str) -> Option<&'static str> {
    let first = src.lines().next()?;
    if !first.starts_with("#!") {
        return None;
    }
    // `env -S` は実行指定行の引用符（`"`・`'`）とエスケープ（`\`）を外してから `sigil` へ渡すので、
    // `"--allow"` や `--al\low` も旗になる。語から引用符とバックスラッシュを取り除いて比べる（Codex P1）。
    // `env -S` は `${名前}` を環境変数の値（未設定なら空）に展開する（`--${X}allow` は `--allow` になる。Codex P1）。
    // 展開の結果は読み取れないので、実行指定行に `${` が書かれていれば、旗の有無によらず拒否する（安全側）。
    if first.contains("${") {
        return Some("${…}（変数の展開）");
    }
    // `\_` は引用符の外では引数の区切りになる（`--allow\_console` は `--allow` と `console` の 2 語。Codex P1）。
    // 区切りとして扱うために、空白へ置き換えてから語に分ける。
    let first = first.replace("\\_", " ");
    let words: Vec<String> = first
        .split_whitespace()
        .map(|w| {
            w.chars()
                .filter(|c| !matches!(c, '"' | '\'' | '\\'))
                .collect()
        })
        .collect();
    ["--allow", "--trust-base"].into_iter().find(|flag| {
        words
            .iter()
            .any(|w| w == flag || w.strip_prefix(*flag).is_some_and(|r| r.starts_with('=')))
    })
}

/// 入口の戻り値の型が `Int`、または `Int` を基底にした篩型（`type Small = Int where ...`。連鎖も可）か。
/// スクリプトの形では、この型の戻り値だけが終了コードになる（ADR 0096 決定 2。Issue #1151 の B4）。
/// 実行の前に、検査へ渡したのと同じソースから決める（実行のあとにファイルを読み直さない。Issue #1151 の A6）。
fn entry_returns_int(src: &str, func: &str) -> bool {
    let Ok(file) = sigil::parse(src) else {
        return false;
    };
    let mut ty = file.items.iter().find_map(|i| match i {
        sigil::ast::Item::Fn(d) if d.name == func => d.ret.clone(),
        _ => None,
    });
    // 篩型の連鎖を基底までたどる（循環は検査が弾くが、念のため深さを区切る）。
    for _ in 0..32 {
        let Some(sigil::ast::Type::Path { path, args }) = &ty else {
            return false;
        };
        if !args.is_empty() || path.len() != 1 {
            return false;
        }
        if path[0] == "Int" {
            return true;
        }
        let next = file.items.iter().find_map(|i| match i {
            sigil::ast::Item::Type(t) if t.name == path[0] => Some(t.base.clone()),
            _ => None,
        });
        ty = next;
    }
    false
}

/// スクリプトの形の終了コード。`Int` 系の戻り値は下位 8 ビット（`exit` と同じ）、それ以外は 0。
fn script_exit_code(returns_int: bool, value: &str) -> ExitCode {
    match value.parse::<i128>() {
        Ok(n) if returns_int => ExitCode::from((n & 0xff) as u8),
        _ => ExitCode::SUCCESS,
    }
}

fn run(args: &[String], default_func: Option<&str>) -> ExitCode {
    // テスト用の差し替え（ADR 0004 の規則 7）。`--fs-double 仮のパス=実ファイル` で、
    // `fs.read(&仮のパス)` が実ファイルの内容を返す。指定がなければ実ファイルを読み書きする。同じ仮のパスの重複指定は使い方の誤り（終了コード 2）。
    let mut doubles: Vec<(String, String)> = vec![];
    let mut trace = false;
    let mut raw_argv = false;
    let mut trust_base: Vec<String> = vec![];
    let mut root: Option<String> = None;
    let mut permissions = sigil::exec::Permissions::default();
    let mut i = 0;
    while matches!(
        args.get(i).map(String::as_str),
        Some(
            "--fs-double" | "--trace-drops" | "--trust-base" | "--root" | "--raw-argv" | "--allow"
        )
    ) {
        if args[i] == "--allow" {
            // 効果の許可（ADR 0096 決定 3）はスクリプトの形だけ。`sigil run` は許可の検査をしない従来の実行のまま。
            if default_func.is_none() {
                eprintln!("--allow はスクリプトの形（sigil [--allow ...] <ファイル> [引数...]）だけで使える");
                return ExitCode::from(2);
            }
            let Some(spec) = args.get(i + 1) else {
                eprintln!("--allow には 種類[=値] が要る");
                return ExitCode::from(2);
            };
            if let Err(m) = parse_allow(&mut permissions, spec) {
                eprintln!("--allow {spec}: {m}");
                return ExitCode::from(2);
            }
            i += 2;
            continue;
        }
        if args[i] == "--raw-argv" {
            raw_argv = true;
            i += 1;
            continue;
        }
        if args[i] == "--root" {
            let Some(r) = args.get(i + 1) else {
                eprintln!("--root にはディレクトリが要る");
                return ExitCode::from(2);
            };
            root = Some(r.clone());
            i += 2;
            continue;
        }
        if args[i] == "--trace-drops" {
            trace = true;
            i += 1;
            continue;
        }
        if args[i] == "--trust-base" {
            let Some(m) = args.get(i + 1) else {
                eprintln!("--trust-base にはモジュール名が要る");
                return ExitCode::from(2);
            };
            trust_base.push(m.clone());
            i += 2;
            continue;
        }
        let Some((k, v)) = args.get(i + 1).and_then(|a| a.split_once('=')) else {
            eprintln!("--fs-double には 仮のパス=実ファイル が要る");
            return ExitCode::from(2);
        };
        if doubles.iter().any(|(d, _)| d == k) {
            eprintln!("--fs-double の仮のパス {k} が重複している");
            return ExitCode::from(2);
        }
        doubles.push((k.to_string(), v.to_string()));
        i += 2;
    }
    // 影ファイル層は所有者だけの権限（0700）の領域を前提にするので、Unix 以外では使えない。権限を緩めて続けず、実行前に止める。
    if !doubles.is_empty() && !cfg!(unix) {
        eprintln!(
            "--fs-double はこのOSでは未対応（所有者だけの権限の領域を再現できないため、権限を緩めて続けず止める。Linux x86_64 でのみ完全に使える。macOS は影の領域の作成までで、ハンドルの同期・状態・ロックなどの本物の syscall は未対応）"
        );
        return ExitCode::from(1);
    }
    let (path, func, argv) = match (&args[i..], default_func) {
        ([path, argv @ ..], Some(func)) => (path, func, argv),
        ([path, func, argv @ ..], None) => (path, func.as_str(), argv),
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    // スクリプトの形では、ファイル自身が実行指定行で許可や信頼基盤を広げることを許さない（ADR 0096 決定 3。Issue #1151 の B1）。
    // 直接実行（`./file`）でも `sigil <file>` でも、旗が実際に渡ったかによらず、ファイルに書かれていれば拒否する。
    if default_func.is_some() {
        if let Some(flag) = read_text(path)
            .ok()
            .and_then(|src| shebang_widening_flag(&src))
        {
            eprintln!(
                "{path}: 実行指定行（1 行目の #!）に {flag} は書けない。許可はファイルの中に書かず、`sigil` を起動するときの旗で与える"
            );
            return ExitCode::from(2);
        }
    }
    let root_dir = root_dir(root.as_deref());
    let returns_int =
        default_func.is_some() && read_text(path).is_ok_and(|src| entry_returns_int(&src, func));
    match sigil::project::load_trust_base_file(&root_dir) {
        Ok(modules) => {
            for m in modules {
                if !trust_base.contains(&m) {
                    trust_base.push(m);
                }
            }
        }
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    }
    let mut opts = sigil::exec::Options {
        trace_drops: trace,
        trust_base,
        argv: argv.to_vec(),
        raw_argv,
        // スクリプトの形は必ず許可を検査する（指定が無ければ全拒否）。許可はこの旗だけで広がる。
        permissions: default_func.map(|_| permissions),
        ..Default::default()
    };
    if !doubles.is_empty() {
        let mut m = std::collections::BTreeMap::new();
        for (k, v) in doubles {
            let Some(text) = read(&v) else {
                return ExitCode::FAILURE;
            };
            m.insert(k, text);
        }
        opts.fs_files = Some(m);
    }
    let call = if raw_argv {
        vec![]
    } else {
        match argv
            .iter()
            .map(|a| parse_arg(a))
            .collect::<Result<Vec<_>, _>>()
        {
            Ok(c) => c,
            Err(m) => {
                eprintln!("{path}: 入口の指定が誤り: {m}");
                return ExitCode::FAILURE;
            }
        }
    };
    // 実行は SIR の評価器で行う（ADR 0017）。`sigil build` の実行ファイルと同じ lowering を通る。
    let show_drops = |drops: &[String]| {
        for d in drops {
            eprintln!("drop: {d}");
        }
    };
    match sigil::ir_eval::run_project_with(
        &root_dir,
        std::path::Path::new(path),
        func,
        &call,
        &opts,
    ) {
        Ok(out) => {
            show_drops(&out.drops);
            if default_func.is_some() {
                // スクリプトの形（ADR 0096 決定 2）。戻り値は標準出力へ出さず、`Int` なら終了コードにする
                // （`exit` と同じく下位 8 ビット）。`Unit` などそれ以外は 0。
                return script_exit_code(returns_int, &out.value);
            }
            // 標準出力が閉じていても（Broken pipe など）パニックせず、黙って終える。
            let _ = writeln!(std::io::stdout(), "{}", out.value);
            ExitCode::SUCCESS
        }
        Err(f) => match f.error {
            sigil::exec::RunError::Exit(code) => {
                show_drops(&f.drops);
                ExitCode::from(code)
            }
            sigil::exec::RunError::Stop(s) => {
                show_drops(&f.drops);
                eprintln!("{path}: {s}");
                ExitCode::from(EXIT_ABNORMAL_STOP)
            }
            // 効果の許可がない拒否は、停止として報告する（ADR 0096 決定 3）。実行は始まっていない。
            sigil::exec::RunError::Denied(m) => {
                eprintln!("{path}: 効果の許可がない:\n{m}");
                ExitCode::from(EXIT_ABNORMAL_STOP)
            }
            e @ sigil::exec::RunError::Module { .. } => {
                eprintln!("{e}");
                ExitCode::FAILURE
            }
            e => {
                eprintln!("{path}:{e}");
                ExitCode::FAILURE
            }
        },
    }
}

/// `sigil repl [--trace-drops] [--root <根>] [--trust-base <モジュール>]... [--allow <効果>]...`（ADR 0097、P3-2a）。
/// 入力は標準入力。効果の許可は起動時の `--allow` だけ（既定は全拒否）。
fn repl(args: &[String]) -> ExitCode {
    let mut trace_drops = false;
    let mut root: Option<String> = None;
    let mut trust_base: Vec<String> = vec![];
    let mut permissions = sigil::exec::Permissions::default();
    let mut i = 0;
    while i < args.len() {
        let flag = args[i].as_str();
        if flag == "--trace-drops" {
            trace_drops = true;
            i += 1;
            continue;
        }
        if !matches!(flag, "--root" | "--trust-base" | "--allow") {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
        let Some(v) = args.get(i + 1) else {
            eprintln!("{flag} には値が要る");
            return ExitCode::from(2);
        };
        match flag {
            "--root" => root = Some(v.clone()),
            "--trust-base" => trust_base.push(v.clone()),
            _ => {
                if let Err(m) = parse_allow(&mut permissions, v) {
                    eprintln!("--allow {v}: {m}");
                    return ExitCode::from(2);
                }
            }
        }
        i += 2;
    }
    match sigil::project::load_trust_base_file(&root_dir(root.as_deref())) {
        Ok(modules) => {
            for m in modules {
                if !trust_base.contains(&m) {
                    trust_base.push(m);
                }
            }
        }
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    }
    let opts = sigil::exec::Options {
        trace_drops,
        trust_base,
        // 対話の入力は標準入力から読むので、評価される側の標準入力は空（EOF）にして入力を奪わせない。
        // 出力は値の表示と順に並べるため、捕捉して書き出す。
        stdin_bytes: Some(Vec::new()),
        capture_console: true,
        // 許可はこの旗だけで広がる（既定は全拒否）。
        permissions: Some(permissions),
        ..Default::default()
    };
    let stdin = std::io::stdin();
    let code = sigil::repl::run_session(
        stdin.lock(),
        &mut std::io::stdout(),
        &mut std::io::stderr(),
        &opts,
    );
    ExitCode::from(code)
}

// ADR 0099 決定 7 の P3-3a（生成前検査）と P3-3b（共有ライブラリと子プロセスの束縛の生成）。
// 全入口の検査が済むまで何も生成しない。
fn python_precheck(
    root: &std::path::Path,
    mut trust_base: Vec<String>,
    args: &[&String],
    mut limits: std::collections::BTreeMap<&str, u64>,
) -> Result<(), String> {
    use sigil::project::{link_project, python, ProjectError};
    const DEFAULT_RESPONSE_LIMIT: u64 = 1024 * 1024;

    let n = args.len();
    if n < 4 || args[n - 2] != "-o" {
        return Err("--python には <ファイル> <関数>... -o <出力ディレクトリ> が要る".into());
    }
    let file = args[0];
    let entries: Vec<_> = args[1..n - 2]
        .iter()
        .map(|name| {
            let limit = limits
                .remove(name.as_str())
                .unwrap_or(DEFAULT_RESPONSE_LIMIT);
            (name.as_str(), limit)
        })
        .collect();
    if let Some(name) = limits.keys().next() {
        return Err(format!("応答上限を指定した {name} が入口にない"));
    }
    trust_base.extend(sigil::project::load_trust_base_file(root)?);
    let opts = sigil::effects::Options {
        trust_base,
        ..Default::default()
    };
    let linked = link_project(root, std::path::Path::new(file), &opts).map_err(|e| match e {
        ProjectError::Read { file, msg } => format!("{}: {msg}", file.display()),
        ProjectError::Diag { file, error } => format!("{}: {error}", file.display()),
    })?;
    let spec = python::precheck(&linked, &entries)?;
    let out = std::path::Path::new(args[n - 1].as_str());
    sigil::project::python_build::generate(&linked, &spec, opts.trust_base, out)?;
    println!(
        "Python 束縛を生成した: {}（libsigil.so・__init__.py・_worker.py。入口 {}）",
        out.display(),
        spec.iter()
            .map(|e| e.name.as_str())
            .collect::<Vec<_>>()
            .join("・")
    );
    Ok(())
}

/// `--root`（指定がなければ現在のディレクトリ。ADR 0021 の 2-2c）。
fn root_dir(root: Option<&str>) -> std::path::PathBuf {
    match root {
        Some(r) => std::path::PathBuf::from(r),
        None => std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from(".")),
    }
}
