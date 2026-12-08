//! `sigil build --emit wasm`（ADR 0042 決定 1・6。P2-4 段 5）。
//!
//! 生成物は `<name>.wasm` と `<name>.mjs` の組。`.mjs` は ES module で、`.wasm` の SHA-256 を定数に持ち、`load(host)` で
//! `.wasm` を取得して照合してからコンパイルする（不一致なら `failure.kind=host`）。生成前に依存閉包全体を診断し、
//! 生成後に機械検査（import ⊆ 依存閉包の一覧・`memory`/`table` を export しない・決定論・秘密の走査）を行う。
//! 検査のどれかが失敗したら、部分的な出力を残さず、既存の出力も上書きしない。
use super::{generate_report, Options};
use crate::exec::RunError;
use std::fmt;
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub enum WasmCliError {
    /// 構文・型検査のエラー、入口の指定の誤り。
    Run(RunError),
    /// 対応集合の外・生成後検査の違反（診断を 1 件ずつ持つ）。
    Unsupported(Vec<String>),
    /// 生成の不具合・ファイルの入出力の失敗。
    Internal(String),
}

impl fmt::Display for WasmCliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WasmCliError::Run(e) => write!(f, "{e}"),
            WasmCliError::Unsupported(ds) => {
                write!(f, " 出力未対応（出力先 wasm。JS へは切り替えない）:")?;
                for d in ds {
                    write!(f, "\n  - {d}")?;
                }
                Ok(())
            }
            WasmCliError::Internal(m) => write!(f, " 内部エラー（出力先 wasm）: {m}"),
        }
    }
}

impl std::error::Error for WasmCliError {}

/// 生成物の組の置き場所（`out` は `.mjs`、`.wasm` は同じ名前の隣）。
pub fn wasm_path(out: &Path) -> Result<PathBuf, WasmCliError> {
    if out.extension().and_then(|e| e.to_str()) != Some("mjs") {
        return Err(WasmCliError::Run(RunError::Entry(
            "--emit wasm の出力 -o は .mjs のファイル名（同じ名前の .wasm を隣に作る）".into(),
        )));
    }
    if out.file_name().and_then(|n| n.to_str()).is_none() {
        return Err(WasmCliError::Run(RunError::Entry(
            "--emit wasm の出力名は UTF-8 でなければならない".into(),
        )));
    }
    if out.file_stem().is_none_or(|s| s.is_empty()) {
        return Err(WasmCliError::Run(RunError::Entry(
            "--emit wasm の出力名が空".into(),
        )));
    }
    Ok(out.with_extension("wasm"))
}

/// `sigil build --emit wasm [--ui]`。
pub fn build_project(
    root: &Path,
    entry: &Path,
    func: &str,
    out: &Path,
    trace_drops: bool,
    ui: bool,
) -> Result<(), WasmCliError> {
    let wasm_out = wasm_path(out)?;
    let (bytes, text) = generate_pair(root, entry, func, &wasm_out, trace_drops, ui)?;
    write_pair(out, &text, &wasm_out, &bytes)
}

/// 生成と生成後検査まで（何も書かない）。`.wasm` のバイト列と `.mjs` の本文を返す。
pub fn generate_pair(
    root: &Path,
    entry: &Path,
    func: &str,
    wasm_out: &Path,
    trace_drops: bool,
    ui: bool,
) -> Result<(Vec<u8>, String), WasmCliError> {
    let opts = crate::effects::Options::default();
    let file = crate::project::link_project(root, entry, &opts)
        .map_err(|e| WasmCliError::Run(crate::exec::link_error(e, false)))?;
    if !file.module.targets.iter().any(|t| t == "browser") {
        return Err(WasmCliError::Unsupported(vec![
            "入口のモジュールの `targets` に `browser` が必要（ADR 0039 決定 1）".into(),
        ]));
    }
    let Some(decl) = file.items.iter().find_map(|i| match i {
        crate::ast::Item::Fn(d) if d.name == func => Some(d),
        _ => None,
    }) else {
        return Err(WasmCliError::Run(RunError::Entry(format!(
            "関数 {func} がない"
        ))));
    };
    let (params, ret) = if ui {
        crate::codegen::js::check_ui_entry(decl)
            .map_err(|m| WasmCliError::Run(RunError::Entry(m)))?;
        (vec![], "u".to_string())
    } else {
        entry_types(decl)?
    };
    let typed = crate::check::typed_with(&file, &opts)
        .map_err(|e| WasmCliError::Run(RunError::Check(e)))?;
    let p = if ui {
        crate::lower::lower_ui(&typed, func)
    } else {
        crate::lower::lower(&typed, func)
    }
    .map_err(|e| WasmCliError::Run(RunError::Unsupported(e.0)))?;
    if let Err(errs) = crate::verify::verify(&p) {
        return Err(WasmCliError::Internal(format!(
            "SIR の検証に失敗: {}",
            errs.join("; ")
        )));
    }
    let gen_opts = Options {
        trace_drops,
        window: !ui,
    };
    let (bytes, hosts) = generate_report(&p, &gen_opts).map_err(|e| match e {
        super::WasmBuildError::Unsupported(ds) => WasmCliError::Unsupported(ds),
        super::WasmBuildError::Internal(m) => WasmCliError::Internal(m),
    })?;
    // 決定論: 同じ入力から同じバイト列。
    let (again, _) =
        generate_report(&p, &gen_opts).map_err(|e| WasmCliError::Internal(e.to_string()))?;
    if again != bytes {
        return Err(WasmCliError::Unsupported(vec![
            "生成後検査: 同じ入力から違うバイト列ができた（決定論の違反）".into(),
        ]));
    }
    post_check(&bytes, &hosts, ui, trace_drops)?;
    let name = wasm_out
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "out.wasm".into());
    let text = loader_text(&name, &bytes, trace_drops, ui, &params, &ret);
    // 生成後走査（サーバー専用のモジュール名・環境変数名・秘密のパターン）。`.wasm` のデータ部も、`.mjs` も対象。
    let mut findings = crate::fullstack::scan_text(&name, &String::from_utf8_lossy(&bytes));
    findings.extend(crate::fullstack::scan_text(
        &name.replace(".wasm", ".mjs"),
        &text,
    ));
    if !findings.is_empty() {
        return Err(WasmCliError::Unsupported(
            findings
                .iter()
                .map(|f| {
                    format!(
                        "生成後走査: {}:{}: {}（成果物は書かない）",
                        f.file, f.line, f.rule
                    )
                })
                .collect(),
        ));
    }
    Ok((bytes, text))
}

/// 入口の型（非 UI）。`Int`・`Float`・`Bool`・`Unit`・`String`・`Bytes`・`List<Int>` だけを境界に通す。
fn entry_types(d: &crate::ast::FnDecl) -> Result<(Vec<String>, String), WasmCliError> {
    use crate::ast::Type;
    fn code(t: &Type) -> Result<&'static str, String> {
        match t {
            Type::Path { path, args } if path.len() == 1 => match (path[0].as_str(), args.len()) {
                ("Int", 0) => Ok("i"),
                ("Float", 0) => Ok("f"),
                ("Bool", 0) => Ok("b"),
                ("Unit", 0) => Ok("u"),
                ("String", 0) => Ok("s"),
                ("Bytes", 0) => Ok("y"),
                ("List", 1) if matches!(&args[0], Type::Path { path, args } if path.len() == 1 && path[0] == "Int" && args.is_empty()) => {
                    Ok("l")
                }
                _ => Err(format!("型 `{}`", path[0])),
            },
            _ => Err("この形の型".into()),
        }
    }
    let name = &d.name;
    if !d.generics.is_empty() {
        return Err(WasmCliError::Unsupported(vec![format!(
            "入口 {name} は総称関数にできない（出力先 wasm）"
        )]));
    }
    let mut diags = vec![];
    let mut ps = vec![];
    for (i, p) in d.params.iter().enumerate() {
        match code(&p.ty) {
            Ok(c) => ps.push(c.to_string()),
            Err(e) => diags.push(format!(
                "入口 {name} の引数 {i}: {e}は Wasm 出力の境界に出せない（Int・Float・Bool・Unit・String・Bytes・List<Int> と UI の入口だけ。篩型の引数も不可。JS へは切り替えない）"
            )),
        }
    }
    let ret = match &d.ret {
        None => "u".to_string(),
        Some(t) => match code(t) {
            Ok(c) => c.to_string(),
            Err(e) => {
                diags.push(format!(
                    "入口 {name} の戻り値: {e}は Wasm 出力の境界に出せない（Int・Float・Bool・Unit・String・Bytes・List<Int> と UI の入口だけ。JS へは切り替えない）"
                ));
                String::new()
            }
        },
    };
    if !diags.is_empty() {
        return Err(WasmCliError::Unsupported(diags));
    }
    Ok((ps, ret))
}

// ---------------------------------------------------------------- 生成後検査

fn uleb(b: &[u8], i: &mut usize) -> Option<u64> {
    let mut v = 0u64;
    let mut sh = 0;
    loop {
        let x = *b.get(*i)?;
        *i += 1;
        v |= u64::from(x & 0x7f) << sh;
        if x & 0x80 == 0 {
            return Some(v);
        }
        sh += 7;
        if sh > 63 {
            return None;
        }
    }
}

fn name_at(b: &[u8], i: &mut usize) -> Option<String> {
    let n = uleb(b, i)? as usize;
    let s = b.get(*i..i.checked_add(n)?)?;
    *i += n;
    String::from_utf8(s.to_vec()).ok()
}

fn limits(b: &[u8], i: &mut usize) -> Option<()> {
    let f = *b.get(*i)?;
    *i += 1;
    uleb(b, i)?;
    if f & 1 != 0 {
        uleb(b, i)?;
    }
    Some(())
}

/// import（`module.name`）と export（`name`, 種類）の一覧。
type Imports = Vec<(String, String)>;
type Exports = Vec<(String, u8)>;

fn read_io(bytes: &[u8]) -> Option<(Imports, Exports)> {
    if bytes.get(0..8)? != b"\0asm\x01\0\0\0" {
        return None;
    }
    let mut i = 8;
    let (mut imps, mut exps) = (vec![], vec![]);
    while i < bytes.len() {
        let id = bytes[i];
        i += 1;
        let size = uleb(bytes, &mut i)? as usize;
        let end = i.checked_add(size)?;
        let sec = bytes.get(..end)?;
        match id {
            2 => {
                let mut j = i;
                let n = uleb(sec, &mut j)?;
                for _ in 0..n {
                    let m = name_at(sec, &mut j)?;
                    let f = name_at(sec, &mut j)?;
                    let kind = *sec.get(j)?;
                    j += 1;
                    match kind {
                        0 => {
                            uleb(sec, &mut j)?;
                        }
                        1 => {
                            j += 1;
                            limits(sec, &mut j)?;
                        }
                        2 => limits(sec, &mut j)?,
                        3 => j += 2,
                        _ => return None,
                    }
                    imps.push((m, f));
                }
            }
            7 => {
                let mut j = i;
                let n = uleb(sec, &mut j)?;
                for _ in 0..n {
                    let f = name_at(sec, &mut j)?;
                    let kind = *sec.get(j)?;
                    j += 1;
                    uleb(sec, &mut j)?;
                    exps.push((f, kind));
                }
            }
            _ => {}
        }
        i = end;
    }
    Some((imps, exps))
}

fn post_check(
    bytes: &[u8],
    hosts: &[String],
    ui: bool,
    trace_drops: bool,
) -> Result<(), WasmCliError> {
    let bad = |m: String| WasmCliError::Unsupported(vec![format!("生成後検査: {m}")]);
    let Some((imps, exps)) = read_io(bytes) else {
        return Err(WasmCliError::Internal(
            "生成後検査: 生成した .wasm の import／export を読めない".into(),
        ));
    };
    let mut diags = vec![];
    for (m, f) in &imps {
        let ok = match m.as_str() {
            "sigil_host" => (ui && f == "memory") || hosts.iter().any(|h| h == f),
            "sigil_debug" => trace_drops && (f == "trace_byte" || f == "trace_end"),
            _ => false,
        };
        if !ok {
            diags.push(format!("import `{m}.{f}` が依存閉包の一覧にない"));
        }
    }
    for (f, kind) in &exps {
        if *kind == 1 || *kind == 2 {
            diags.push(format!(
                "`{f}` が {} を export している（memory／table は export しない）",
                if *kind == 1 { "table" } else { "memory" }
            ));
        }
    }
    if diags.is_empty() {
        Ok(())
    } else {
        Err(bad(diags.join("; ")))
    }
}

// ---------------------------------------------------------------- SHA-256

pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut m = data.to_vec();
    m.push(0x80);
    while m.len() % 64 != 56 {
        m.push(0);
    }
    m.extend(((data.len() as u64) * 8).to_be_bytes());
    for chunk in m.chunks(64) {
        let mut w = [0u32; 64];
        for (i, c) in chunk.chunks(4).enumerate() {
            w[i] = u32::from_be_bytes([c[0], c[1], c[2], c[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let mut v = h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7]
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(maj);
            v = [
                t1.wrapping_add(t2),
                v[0],
                v[1],
                v[2],
                v[3].wrapping_add(t1),
                v[4],
                v[5],
                v[6],
            ];
        }
        for i in 0..8 {
            h[i] = h[i].wrapping_add(v[i]);
        }
    }
    h.iter().map(|x| format!("{x:08x}")).collect()
}

// ---------------------------------------------------------------- .mjs

fn loader_text(
    wasm_name: &str,
    bytes: &[u8],
    trace_drops: bool,
    ui: bool,
    params: &[String],
    ret: &str,
) -> String {
    let ps = params
        .iter()
        .map(|p| format!("\"{p}\""))
        .collect::<Vec<_>>()
        .join(", ");
    let (host, body, ui_export) = if ui {
        let host = super::ui_host_module()
            .replace("export function mountWasm", "function mountWasm")
            .replace("export class HostFailure", "class HostFailure");
        let body = "function invokeWasm() {\n  return ldEntryFail(\"この生成物は UI の入口（mount を使う）\");\n}\n\nfunction mountEntry(module, rootElement, host) {\n  return mountWasm(module, rootElement, host);\n}\n".to_string();
        let ex = "export async function mount(rootElement, host) {\n  const l = await load(host);\n  return l.mount(rootElement, host);\n}\n";
        (host, body, ex)
    } else {
        let body = include_str!("../wasm_invoke.js").to_string();
        (String::new(), body, "")
    };
    let sha = sha256_hex(bytes);
    let url_name = percent_encode(wasm_name);
    let params = format!("[{ps}]");
    let text = fill(
        include_str!("../wasm_loader.js"),
        &[
            ("SHA", &sha),
            ("WASM", &url_name),
            ("TRACE", if trace_drops { "true" } else { "false" }),
            ("PARAMS", &params),
            ("RET", ret),
            ("BODY", &body),
            ("UI_EXPORT", ui_export),
        ],
    );
    if host.is_empty() {
        text
    } else {
        format!("{host}\n{text}")
    }
}

/// URL の 1 要素として安全な形（英数字と `-._~` 以外を `%XX` にする）。JS の文字列の中でも特殊な文字が残らない。
fn percent_encode(name: &str) -> String {
    let mut o = String::new();
    for b in name.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            o.push(b as char);
        } else {
            o.push_str(&format!("%{b:02X}"));
        }
    }
    o
}

/// `@@KEY@@` を、テンプレートの左から 1 回だけ走査して置き換える。置換した値の中は走査しない（値が `@@…@@` を含んでも
/// 二重に置換されない）。
fn fill(template: &str, vals: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(at) = rest.find("@@") {
        out.push_str(&rest[..at]);
        let after = &rest[at + 2..];
        let hit = vals
            .iter()
            .find(|(k, _)| after.starts_with(k) && after[k.len()..].starts_with("@@"));
        match hit {
            Some((k, v)) => {
                out.push_str(v);
                rest = &after[k.len() + 2..];
            }
            None => {
                out.push_str("@@");
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

// ---------------------------------------------------------------- 書き出し

/// 排他的に（既存のファイルやシンボリックリンクを辿らず）一時ファイルを作って書く。
fn write_new(p: &Path, data: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(p)?;
    f.write_all(data)?;
    f.sync_all()
}

/// 2 つの一時ファイルへ書いてから置き換える。既存の `.wasm` は読み直さず、名前の付け替えで退避する。
/// どこかで失敗したら、一時ファイルを消し、既存の出力を元に戻す。
fn write_pair(
    mjs: &Path,
    mjs_text: &str,
    wasm: &Path,
    wasm_bytes: &[u8],
) -> Result<(), WasmCliError> {
    let pid = std::process::id();
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp = |p: &Path, tag: &str| {
        let n = p
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        p.with_file_name(format!(".{n}.{pid}.{nonce}.{tag}"))
    };
    // 出力先がディレクトリなら、何も書かずに止める（退避の rename で成功扱いにしない）。
    for p in [wasm, mjs] {
        if std::fs::symlink_metadata(p).is_ok_and(|m| m.is_dir()) {
            return Err(WasmCliError::Internal(format!(
                "{} は既存のディレクトリ（出力先に使えない）",
                p.display()
            )));
        }
    }
    let (tm, tw, bw) = (tmp(mjs, "tmp"), tmp(wasm, "tmp"), tmp(wasm, "old"));
    let cleanup = || {
        let _ = std::fs::remove_file(&tm);
        let _ = std::fs::remove_file(&tw);
    };
    let io = |p: &Path, e: std::io::Error| WasmCliError::Internal(format!("{}: {e}", p.display()));
    if let Err(e) = write_new(&tw, wasm_bytes) {
        cleanup();
        return Err(io(&tw, e));
    }
    if let Err(e) = write_new(&tm, mjs_text.as_bytes()) {
        cleanup();
        return Err(io(&tm, e));
    }
    // 既存の `.wasm` は退避する（無ければ何もしない。それ以外の失敗は書き出す前に止める）。
    let had = match std::fs::rename(wasm, &bw) {
        Ok(()) => true,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
        Err(e) => {
            cleanup();
            return Err(io(wasm, e));
        }
    };
    let restore = || {
        let _ = std::fs::remove_file(wasm);
        if had {
            let _ = std::fs::rename(&bw, wasm);
        }
    };
    if let Err(e) = std::fs::rename(&tw, wasm) {
        cleanup();
        restore();
        return Err(io(wasm, e));
    }
    if let Err(e) = std::fs::rename(&tm, mjs) {
        cleanup();
        restore();
        return Err(io(mjs, e));
    }
    if had {
        let _ = std::fs::remove_file(&bw);
    }
    Ok(())
}
