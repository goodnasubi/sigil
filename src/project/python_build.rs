//! Python 束縛の生成（ADR 0099 決定 1・2、P3-3b）。共有ライブラリ `libsigil.so`・`__init__.py`・`_worker.py` を作る。
//!
//! 公開する関数はこの段では Int の引数・Int の戻りで効果のないものだけ（値の全種・取っ手・契約検査は P3-3c、
//! console は P3-3d）。ライブラリの公開記号は `sigil_py_v1` だけで、要求の検査は C の薄い皮が行い、
//! Sigil の関数は `sigil_py_enter`（専用スタックで呼ぶ）を経て動く。

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::ast::{File, Type};
use crate::codegen::{self, Opts};

use super::python::{python_name, Entry};

/// 要求の版（ADR 0099 決定 1）。生成仕様とは別に、先頭の u32 で運ぶ。
pub const PROTOCOL_VERSION: u32 = 1;

/// 子が応答用に最初に確保する大きさの上限（確保できない値で子が起動時に落ちないようにする）。
pub const MAX_RESPONSE_LIMIT: u64 = 256 * 1024 * 1024;

const INIT_PY: &str = include_str!("python_template/__init__.py");
const WORKER_PY: &str = include_str!("python_template/_worker.py");

/// 生成した Python 側と C 側が同じバイト列を使う生成仕様（ダイジェストの元）。
pub fn spec_bytes(entries: &[Entry]) -> Vec<u8> {
    let mut s = format!("sigil-python-spec {PROTOCOL_VERSION}\n");
    for (i, e) in entries.iter().enumerate() {
        s.push_str(&format!(
            "entry {i} {} params={} ret=Int limit={}\n",
            e.name,
            e.params.len(),
            e.response_limit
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

fn is_int(t: &Type) -> bool {
    matches!(t, Type::Path { path, args } if path.len() == 1 && path[0] == "Int" && args.is_empty())
}

/// この段で束縛できる入口か（Int の引数と戻りで、効果がない）。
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
        if e.console {
            return Err(format!(
                "入口 `{}` は console 効果を持つ。効果の許可と標準出力の取り込みは P3-3d 以降で、この段では束縛できない",
                e.name
            ));
        }
        if !is_int(&e.ret) || e.params.iter().any(|(_, t)| !is_int(t)) {
            return Err(format!(
                "入口 `{}` は Int の引数と戻りだけが束縛できる。他の型（値の全種・取っ手・契約検査）は P3-3c 以降で、この段では束縛できない",
                e.name
            ));
        }
    }
    Ok(())
}

fn c_stub(entries: &[Entry], digest: &[u8; 32]) -> String {
    let n = entries.len();
    let max_arity = entries
        .iter()
        .map(|e| e.params.len())
        .max()
        .unwrap_or(0)
        .max(1);
    let list = |f: &dyn Fn(&Entry) -> String| entries.iter().map(f).collect::<Vec<_>>().join(", ");
    let digest_c = digest
        .iter()
        .map(|b| format!("0x{b:02x}"))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        r#"#include <stdint.h>

#define N_ENTRIES {n}
#define MAX_ARITY {max_arity}
#define VERSION {PROTOCOL_VERSION}u

static const uint8_t DIGEST[32] = {{{digest_c}}};
static const uint64_t ARITY[N_ENTRIES] = {{{arity}}};
static const uint64_t LIMIT[N_ENTRIES] = {{{limit}}};

extern int64_t sigil_py_enter(uint64_t index, const int64_t *args, int64_t *result);

static uint32_t rd32(const uint8_t *p) {{
    return (uint32_t)p[0] | ((uint32_t)p[1] << 8) | ((uint32_t)p[2] << 16) | ((uint32_t)p[3] << 24);
}}

static uint64_t rd64(const uint8_t *p) {{
    return (uint64_t)rd32(p) | ((uint64_t)rd32(p + 4) << 32);
}}

static void wr32(uint8_t *p, uint32_t v) {{
    for (int i = 0; i < 4; i++) p[i] = (uint8_t)(v >> (8 * i));
}}

static void wr64(uint8_t *p, uint64_t v) {{
    for (int i = 0; i < 8; i++) p[i] = (uint8_t)(v >> (8 * i));
}}

/* 失敗の応答: タグ 1（u32）、種別（u32）、詳細の長さ（u64）、詳細。上限に収まらなければ詳細を捨てる。 */
static int32_t fail(uint8_t *out, uint64_t *written, uint64_t limit, uint32_t kind, const char *detail, uint64_t n) {{
    if (16 + n > limit) {{
        n = 0;
    }}
    wr32(out, 1);
    wr32(out + 4, kind);
    wr64(out + 8, n);
    for (uint64_t i = 0; i < n; i++) out[16 + i] = (uint8_t)detail[i];
    *written = 16 + n;
    return 0;
}}

__attribute__((visibility("default")))
int32_t sigil_py_v1(const uint8_t *req, uint64_t len, uint8_t *out, uint64_t cap, uint64_t *written) {{
    *written = 0;
    if (len < 40 || rd32(req) != VERSION) return 1;
    for (int i = 0; i < 32; i++) {{
        if (req[4 + i] != DIGEST[i]) return 1;
    }}
    uint32_t op = rd32(req + 36);
    const uint8_t *data = req + 40;
    uint64_t dlen = len - 40;
    uint64_t index = 0;
    uint64_t need = 16; /* 開始・終了は固定応答と定型の失敗応答（16 バイト）の大きい方 */
    if (op == 1 || op == 5) {{
        if (dlen != 0) return 1;
    }} else if (op == 2) {{
        if (dlen < 12) return 1;
        uint32_t f = rd32(data);
        if (f >= N_ENTRIES) return 1;
        index = f;
        if (rd64(data + 4) != ARITY[index]) return 1;
        if (dlen != 12 + 12 * ARITY[index]) return 1;
        for (uint64_t i = 0; i < ARITY[index]; i++) {{
            if (rd32(data + 12 + 12 * i) != 1) return 1;
        }}
        need = LIMIT[index];
    }} else {{
        return 1;
    }}
    if (cap < need) return 2;
    if (op != 2) {{
        wr32(out, 0);
        *written = 4;
        return 0;
    }}
    int64_t args[MAX_ARITY] = {{0}};
    for (uint64_t i = 0; i < ARITY[index]; i++) args[i] = (int64_t)rd64(data + 12 + 12 * i + 4);
    int64_t result[2] = {{0, 0}};
    int64_t rc = sigil_py_enter(index, args, result);
    if (rc != 0) return fail(out, written, need, 5, "stack allocation failed", 23);
    if (result[1] != 0) return fail(out, written, need, 6, "sigil runtime stop", 18);
    wr32(out, 0);
    wr64(out + 4, (uint64_t)result[0]);
    *written = 12;
    return 0;
}}
"#,
        arity = list(&|e| format!("{}", e.params.len())),
        limit = list(&|e| format!("{}ull", e.response_limit)),
    )
}

fn methods(entries: &[Entry]) -> String {
    let mut s = String::new();
    for (i, e) in entries.iter().enumerate() {
        let sig = e
            .params
            .iter()
            .map(|(n, _)| format!("{n}: Int"))
            .collect::<Vec<_>>()
            .join(", ");
        s.push_str(&format!(
            "    def {name}(self, *args):\n        \"\"\"{name}({sig}) -> Int\"\"\"\n        return self._call({i}, args)\n\n",
            name = e.name
        ));
    }
    s
}

fn init_py(entries: &[Entry], spec: &[u8]) -> String {
    let table = entries
        .iter()
        .map(|e| format!("({:?}, {}, {})", e.name, e.params.len(), e.response_limit))
        .collect::<Vec<_>>()
        .join(", ");
    INIT_PY
        .replace("@@SPEC_HEX@@", &hex(spec))
        .replace("@@ENTRIES@@", &format!("{table},"))
        .replace("@@METHODS@@", methods(entries).trim_end())
}

fn worker_py(entries: &[Entry], spec: &[u8]) -> String {
    let limits = entries
        .iter()
        .map(|e| e.response_limit.to_string())
        .collect::<Vec<_>>()
        .join(", ");
    let max_arity = entries.iter().map(|e| e.params.len()).max().unwrap_or(0);
    WORKER_PY
        .replace("@@SPEC_HEX@@", &hex(spec))
        .replace("@@LIMITS@@", &format!("{limits},"))
        .replace("@@MAX_ARITY@@", &max_arity.to_string())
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
    dir: &Path,
    out: &Path,
) -> Result<(), String> {
    let obj = codegen::compile_python_lib(p, opts, indices).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("sigil.o"), obj).map_err(|e| format!("オブジェクトを書けない: {e}"))?;
    let digest = digest(&spec_bytes(entries));
    std::fs::write(dir.join("stub.c"), c_stub(entries, &digest))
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
    let typed = crate::check::typed_with(file, &opts).map_err(|e| e.to_string())?;
    let names: Vec<String> = entries.iter().map(|e| e.name.clone()).collect();
    let (program, more) =
        crate::lower::lower_with_entries(&typed, &names[0], &names[1..]).map_err(|e| e.0)?;
    let indices: Vec<usize> = std::iter::once(program.entry).chain(more).collect();

    // 作業は出力先と無関係な一時ディレクトリで行い、成功してから出力先を作る（失敗したときは何も残さない）。
    let work = scratch_dir(&std::env::temp_dir())?;
    let result = (|| {
        let copts = Opts {
            trace_drops: false,
            trust_base,
        };
        let spec = spec_bytes(entries);
        let files = work.join("files");
        std::fs::create_dir(&files).map_err(|e| e.to_string())?;
        build_library(
            &program,
            &copts,
            &indices,
            entries,
            &work,
            &files.join("libsigil.so"),
        )?;
        std::fs::write(files.join("__init__.py"), init_py(entries, &spec))
            .map_err(|e| e.to_string())?;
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
