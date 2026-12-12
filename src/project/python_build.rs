//! Python 束縛の生成（ADR 0099 決定 1〜4・6、P3-3b・P3-3c）。共有ライブラリ `libsigil.so`・`__init__.py`・
//! `_worker.py` を作る。値の符号化は入口ごとに生成する Sigil のコード（`python_sigil`）が行い、公開記号
//! `sigil_py_v1` の要求の検査・取っ手の台帳・応答の組み立ては C の皮（`python_template/stub.c`）が行う。
//! Sigil の関数は `sigil_py_enter`（専用スタックで呼ぶ）を経て動く。console 効果は許可（決定 5）を満たしたときだけ、呼び出しの間 stdin・stdout・stderr を結ぶ（P3-3d）。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::ast::File;
use crate::codegen::{self, Opts};

use super::python::{python_name, Entry};
use super::python_classes;
use super::python_types::{Kind, Types};

/// 要求の版（ADR 0099 決定 1）。生成仕様とは別に、先頭の u32 で運ぶ。
pub const PROTOCOL_VERSION: u32 = 1;

/// 子が応答用に最初に確保する大きさの上限（確保できない値で子が起動時に落ちないようにする）。
pub const MAX_RESPONSE_LIMIT: u64 = 256 * 1024 * 1024;

const INIT_PY: &str = include_str!("python_template/__init__.py");
const WORKER_PY: &str = include_str!("python_template/_worker.py");
const STUB_C: &str = include_str!("python_template/stub.c");

/// 入口の型の計画。型の表と、入口ごとの引数・戻りの型の番号。
pub struct Plan {
    pub types: Types,
    /// 入口ごとの（引数の型の番号, 戻り値の型の番号）。
    pub sigs: Vec<(Vec<usize>, usize)>,
    /// 入口ごとの成功値の型の番号（最上位が Result なら Ok 側）と Err 側の型の番号（なければ None）。
    pub ok: Vec<(usize, Option<usize>)>,
}

pub fn plan(file: &File, entries: &[Entry]) -> Result<Plan, String> {
    let mut types = Types::default();
    let mut sigs = Vec::new();
    let mut ok = Vec::new();
    let none = HashMap::new();
    for e in entries {
        let wrap = |m: String| format!("入口 `{}`: {m}", e.name);
        let params = e
            .params
            .iter()
            .map(|(_, t)| types.resolve(file, t, &none).map_err(&wrap))
            .collect::<Result<Vec<_>, _>>()?;
        let ret = types.resolve(file, &e.ret, &none).map_err(&wrap)?;
        let info = &types.items[ret];
        let pair = if info.decl == "Result" && matches!(info.kind, Kind::Enum { .. }) {
            (info.generic_args[0], Some(info.generic_args[1]))
        } else {
            (ret, None)
        };
        sigs.push((params, ret));
        ok.push(pair);
    }
    Ok(Plan { types, sigs, ok })
}

/// 生成した Python 側と C 側が同じバイト列を使う生成仕様（ダイジェストの元）。
pub fn spec_bytes(entries: &[Entry], plan: &Plan) -> Vec<u8> {
    let mut s = format!("sigil-python-spec {PROTOCOL_VERSION}\n");
    for (i, t) in plan.types.items.iter().enumerate() {
        s.push_str(&format!("type {i} {} {:?}\n", t.sigil, t.kind));
    }
    for (i, (e, (params, ret))) in entries.iter().zip(&plan.sigs).enumerate() {
        s.push_str(&format!(
            "entry {i} {} params={params:?} ret={ret} limit={} console={}\n",
            e.name, e.response_limit, e.console
        ));
    }
    s.into_bytes()
}

fn digest(spec: &[u8]) -> [u8; 32] {
    let hex = crate::codegen::wasm::cli::sha256_hex(spec);
    let mut out = [0u8; 32];
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap_or(0);
    }
    out
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// 束縛できる入口か（名前と上限の検査。効果は console だけが許される。入口の抽出側で他の効果は拒否済み）。
pub fn check_supported(entries: &[Entry]) -> Result<(), String> {
    for e in entries {
        // 生成するメソッドは `Session` の本体に置くので、内部の名前・公開のメンバー・予定のメンバーと衝突させない。
        if e.name.starts_with('_') || matches!(e.name.as_str(), "close" | "stdout" | "stderr") {
            return Err(format!(
                "入口 `{}` は Session の内部・公開のメンバーと衝突するので使えない（先頭が `_` の名前と close・stdout・stderr は不可）",
                e.name
            ));
        }
        if e.response_limit > MAX_RESPONSE_LIMIT {
            return Err(format!(
                "入口 `{}` の応答上限 {} は大きすぎる（{MAX_RESPONSE_LIMIT} バイト以下）",
                e.name, e.response_limit
            ));
        }
    }
    Ok(())
}

fn c_stub(entries: &[Entry], plan: &Plan, digest: &[u8; 32]) -> String {
    let list = |f: &dyn Fn(usize, &Entry) -> String| {
        entries
            .iter()
            .enumerate()
            .map(|(i, e)| f(i, e))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let digest_c = digest
        .iter()
        .map(|b| format!("0x{b:02x}"))
        .collect::<Vec<_>>()
        .join(", ");
    let mut offsets = vec![0usize];
    let mut flat = Vec::new();
    for (params, _) in &plan.sigs {
        flat.extend(params.iter().copied());
        offsets.push(flat.len());
    }
    flat.push(0);
    let join = |v: &[usize]| {
        v.iter()
            .map(|x| x.to_string())
            .collect::<Vec<_>>()
            .join(", ")
    };
    STUB_C
        .replace("@@N@@", &entries.len().to_string())
        .replace("@@DIGEST@@", &digest_c)
        .replace("@@ARITY@@", &list(&|_, e| e.params.len().to_string()))
        .replace(
            "@@LIMIT@@",
            &list(&|_, e| format!("{}ull", e.response_limit)),
        )
        .replace("@@HANDLE_TYPE@@", &list(&|i, _| plan.ok[i].0.to_string()))
        .replace("@@PARAM_OFF@@", &join(&offsets))
        .replace("@@PARAM_TYPE@@", &join(&flat))
        .replace("@@NAMES@@", &list(&|_, e| format!("{:?}", e.name)))
        .replace(
            "@@DECLARED@@",
            &list(&|_, e| (if e.console { "1ull" } else { "0ull" }).to_string()),
        )
}

fn methods(entries: &[Entry], plan: &Plan) -> String {
    let mut s = String::new();
    for (i, e) in entries.iter().enumerate() {
        let sig = e
            .params
            .iter()
            .zip(&plan.sigs[i].0)
            .map(|((n, _), t)| format!("{n}: {}", plan.types.items[*t].sigil))
            .collect::<Vec<_>>()
            .join(", ");
        s.push_str(&format!(
            "    def {name}(self, *args, allow=(), stdin=b\"\"):\n        \"\"\"{name}({sig}) -> {ret}\"\"\"\n        return self._call({i}, args, allow, stdin)\n\n",
            name = e.name,
            ret = plan.types.items[plan.sigs[i].1].sigil
        ));
    }
    s
}

fn init_py(entries: &[Entry], plan: &Plan, spec: &[u8]) -> Result<String, String> {
    let names = python_classes::class_names(&plan.types);
    let table = entries
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let params = plan.sigs[i]
                .0
                .iter()
                .map(|t| format!("{t}, "))
                .collect::<String>();
            let (ok, err) = plan.ok[i];
            format!(
                "({:?}, ({params}), {ok}, {}, {})",
                e.name,
                err.map_or(-1, |t| t as i64),
                e.response_limit
            )
        })
        .collect::<Vec<_>>()
        .join(", ");
    let mut all: Vec<String> = [
        "Session",
        "Handle",
        "SigilContractError",
        "SigilResultError",
        "SigilLimitError",
        "SigilAbortError",
    ]
    .iter()
    .map(|s| format!("{s:?}"))
    .collect();
    all.extend(
        names
            .iter()
            .filter(|n| !n.is_empty())
            .map(|n| format!("{n:?}")),
    );
    Ok(INIT_PY
        .replace("@@ALL@@", &format!("{},", all.join(", ")))
        .replace("@@SPEC_HEX@@", &hex(spec))
        .replace("@@ENTRIES@@", &format!("{table},"))
        .replace(
            "@@CLASSES@@",
            python_classes::class_defs(&plan.types, &names)?.trim_end(),
        )
        .replace(
            "@@TYPES@@",
            &format!("\n{}", python_classes::type_table(&plan.types, &names)),
        )
        .replace("@@TYPE_NAMES@@", &python_classes::type_names(&plan.types))
        .replace("@@METHODS@@", methods(entries, plan).trim_end()))
}

fn worker_py(entries: &[Entry], spec: &[u8]) -> String {
    let limits = entries
        .iter()
        .map(|e| e.response_limit.to_string())
        .collect::<Vec<_>>()
        .join(", ");
    WORKER_PY
        .replace("@@SPEC_HEX@@", &hex(spec))
        .replace("@@LIMITS@@", &format!("{limits},"))
}

fn scratch_dir(parent: &Path) -> Result<PathBuf, String> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static SEQ: AtomicUsize = AtomicUsize::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = parent.join(format!(
        ".sigil-python-{}-{nanos}-{}",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir(&dir).map_err(|e| format!("作業ディレクトリを作れない: {e}"))?;
    // `cc` は作業ディレクトリで動かすので、相対の出力先でも指せるように絶対にする。
    std::path::absolute(&dir).map_err(|e| format!("作業ディレクトリの絶対パスを求められない: {e}"))
}

fn run_cc(cmd: &mut Command, what: &str) -> Result<(), String> {
    match cmd.output() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            Err("リンカ cc が見つからない。Python 束縛の生成には cc（gcc か clang）が要る".into())
        }
        Err(e) => Err(format!("cc を実行できない: {e}")),
        Ok(o) if !o.status.success() => Err(format!(
            "{what}に失敗した:\n{}",
            String::from_utf8_lossy(&o.stderr)
        )),
        Ok(_) => Ok(()),
    }
}

/// `libsigil.so` を `dir` に作る。オブジェクトは位置独立で、`cc -shared` で結ぶ。
fn build_library(
    p: &crate::ir::Program,
    opts: &Opts,
    indices: &[usize],
    entries: &[Entry],
    (plan, spec): (&Plan, &[u8]),
    dir: &Path,
    out: &Path,
) -> Result<(), String> {
    let obj = codegen::compile_python_lib(p, opts, indices).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("sigil.o"), obj).map_err(|e| format!("オブジェクトを書けない: {e}"))?;
    let digest = digest(spec);
    std::fs::write(dir.join("stub.c"), c_stub(entries, plan, &digest))
        .map_err(|e| format!("C の皮を書けない: {e}"))?;
    std::fs::write(
        dir.join("exports.map"),
        "{ global: sigil_py_v1; local: *; };\n",
    )
    .map_err(|e| format!("公開記号の指定を書けない: {e}"))?;
    run_cc(
        Command::new("cc")
            .current_dir(dir)
            .args(["-c", "-fPIC", "-O2", "-Wall", "-fvisibility=hidden"])
            .args(["-o", "stub.o", "stub.c"]),
        "C の皮のコンパイル",
    )?;
    run_cc(
        Command::new("cc")
            .current_dir(dir)
            .args(["-shared", "-nostartfiles", "-Wl,--build-id=none"])
            .args(["-Wl,-z,noexecstack", "-Wl,--no-undefined"])
            .args(["-Wl,--version-script=exports.map"])
            .arg("-o")
            .arg(out)
            .args(["stub.o", "sigil.o"]),
        "共有ライブラリのリンク",
    )
}

/// 検査済みの `file` から Python 束縛を `out_dir` に作る。失敗したときは何も残さず、既にある出力先は上書きしない。
pub fn generate(
    file: &File,
    entries: &[Entry],
    trust_base: Vec<String>,
    out_dir: &Path,
) -> Result<(), String> {
    check_supported(entries)?;
    let package = out_dir
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| {
            format!(
                "出力先 {} の名前が Python のパッケージ名にできない",
                out_dir.display()
            )
        })?;
    if package.is_empty()
        || package.starts_with(|c: char| c.is_ascii_digit())
        || !package
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
        || !python_name(package)
    {
        return Err(format!(
            "出力先の名前 `{package}` は Python のパッケージ名（英数字と _ で、キーワードでない）にできない"
        ));
    }
    if out_dir.exists() {
        return Err(format!(
            "出力先 {} が既にある（上書きしない）",
            out_dir.display()
        ));
    }
    let opts = crate::effects::Options {
        trust_base: trust_base.clone(),
        ..Default::default()
    };
    let plan = plan(file, entries)?;
    // 符号化の関数と入口ごとの呼び出し関数は Sigil のソースで作り、検査済みのファイルに足して通常の経路で通す。
    let generated = super::python_sigil::generate(&plan.types, entries, &plan.sigs);
    if let Ok(path) = std::env::var("SIGIL_PYTHON_DUMP_GENERATED") {
        let _ = std::fs::write(path, &generated);
    }
    let parsed = crate::parse(&generated).map_err(|e| {
        format!("生成した符号化の Sigil が構文として不正（生成器の不具合）: {e}\n{generated}")
    })?;
    let mut combined = file.clone();
    combined.items.extend(parsed.items);
    let typed = crate::check::typed_with(&combined, &opts).map_err(|e| {
        format!("生成した符号化の Sigil の検査に失敗（束縛できない型か生成器の不具合）: {e}")
    })?;
    let wrappers: Vec<String> = (0..entries.len()).map(|k| format!("py_call{k}")).collect();
    let (program, more) =
        crate::lower::lower_with_entries(&typed, &wrappers[0], &wrappers[1..]).map_err(|e| e.0)?;
    let indices: Vec<usize> = std::iter::once(program.entry).chain(more).collect();

    // 作業は出力先と無関係な一時ディレクトリで行い、成功してから出力先を作る（失敗したときは何も残さない）。
    let work = scratch_dir(&std::env::temp_dir())?;
    let result = (|| {
        let copts = Opts {
            trace_drops: false,
            trust_base,
        };
        let spec = spec_bytes(entries, &plan);
        let init = init_py(entries, &plan, &spec)?;
        let files = work.join("files");
        std::fs::create_dir(&files).map_err(|e| e.to_string())?;
        build_library(
            &program,
            &copts,
            &indices,
            entries,
            (&plan, &spec),
            &work,
            &files.join("libsigil.so"),
        )?;
        std::fs::write(files.join("__init__.py"), init).map_err(|e| e.to_string())?;
        std::fs::write(files.join("_worker.py"), worker_py(entries, &spec))
            .map_err(|e| e.to_string())?;
        install(&files, out_dir)
    })();
    let _ = std::fs::remove_dir_all(&work);
    result
}

/// `files` の 3 ファイルを新しいディレクトリ `out_dir` に置く。`create_dir` は既存の出力先を置き換えないので、
/// 確認から作成までの間に作られた出力先も上書きしない。途中で失敗したら、この呼び出しが作ったものだけ消す。
fn install(files: &Path, out_dir: &Path) -> Result<(), String> {
    // 作る最上位のディレクトリ（まだ無い祖先のうち一番上）。失敗時の後始末の対象。
    let mut top = out_dir;
    while let Some(p) = top.parent() {
        if p.as_os_str().is_empty() || p.exists() {
            break;
        }
        top = p;
    }
    let mut made = false;
    let result = (|| {
        if let Some(p) = out_dir.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(p).map_err(|e| format!("{}: {e}", p.display()))?;
        }
        std::fs::create_dir(out_dir)
            .map_err(|e| format!("出力先 {} を作れない: {e}", out_dir.display()))?;
        made = true;
        for name in ["libsigil.so", "__init__.py", "_worker.py"] {
            std::fs::copy(files.join(name), out_dir.join(name))
                .map_err(|e| format!("出力先に置けない: {e}"))?;
        }
        Ok(())
    })();
    // 後始末は、この呼び出しが作った 3 ファイルと、空のディレクトリだけ消す（同時に作られた他者の中身は残す）。
    if result.is_err() {
        if made {
            for name in ["libsigil.so", "__init__.py", "_worker.py"] {
                let _ = std::fs::remove_file(out_dir.join(name));
            }
        }
        // 出力先を作れなかったとき、作ったのは出力先の祖先だけ（祖先を作っていなければ何も消さない）。
        let mut dir = match (made, top == out_dir) {
            (true, _) => Some(out_dir),
            (false, false) => out_dir.parent(),
            (false, true) => None,
        };
        while let Some(d) = dir {
            if std::fs::remove_dir(d).is_err() || d == top {
                break;
            }
            dir = d.parent();
        }
    }
    result
}
