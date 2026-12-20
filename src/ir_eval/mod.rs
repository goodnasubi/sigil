//! SIR の評価器（ADR 0015 の決定 2・5）。`lower` が作った `Program` を、値・出力・破棄の順・停止を観測として返して実行する。
//!
//! 値の持ち方:
//! - 局所はすべて `Slot`（`Rc<RefCell<Val>>`）。組・構造体・列挙型の腕・一覧は `Agg`（フィールドの並び）。
//! - 参照は `Ptr`（スロットと、その中の位置の列）。借用の間は元の値が動かないことを検査器が保証する。
//! - 移動は「読んで元を `Empty` にする」。`Drop` は `Empty` に対して何もしない。破棄は型でなく値の形から行う。
//! - 構造体の破棄は、自分、次にフィールドを宣言の順（`Agg` の `Drop` と `drain`）。移動した部分を持つ構造体は、自分を記録しない（Rust と同じ）。
//! - 複写（`Copy`）は破棄を記録しない写し（`silent`）。`clone` だけが破棄される値を増やす。

mod binary_io;
mod call;
mod expr;
mod permission;
mod process;
mod sched;
mod session;
mod shadow;
#[cfg(test)]
mod try_cond;
mod value;

use crate::ast::{File, Item, Type};
use crate::exec::{Arg, Failure, Options, Outcome, RunError, Stop, StopKind};
use crate::ir::*;
use crate::shared_args::arg_name;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

pub use session::{FinishOutcome, Session, StepOutcome};

use value::{
    list_of, locate, new_slot, show_val, stack_addr, types, with_val_mut, Agg, Ptr, Tag, Val, DEEP,
    DROP_LOG, LOCK_EVENTS, ROOT_EVENTS, STACK_LIMIT, TYPES,
};

type Slot = Rc<RefCell<Val>>;
type E = Box<Stop>;

/// 組み込みの中からの関数呼び出しでも、終了コードは異常停止と別に伝える。
enum Escape {
    Stop(E),
    Exit(u8),
}

impl From<E> for Escape {
    fn from(stop: E) -> Self {
        Self::Stop(stop)
    }
}

// ---------------------------------------------------------------------------
// 評価器

/// 塊の由来。由来違いの `munmap` / `raw.free` は停止する。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Origin {
    /// `raw.alloc` 由来。
    Alloc,
    /// `raw.syscall` の `mmap` 由来。
    Mmap,
}

#[derive(Clone, Copy)]
struct Chunk {
    size: usize,
    align: usize,
    origin: Origin,
}

struct M<'p> {
    p: &'p Program,
    strs: Vec<Rc<str>>,
    out: String,
    capture: bool,
    stdin: Option<&'p [u8]>,
    fs: Option<BTreeMap<String, String>>,
    fs_bytes: Option<&'p BTreeMap<String, Vec<u8>>>,
    fs_bytes_written: BTreeMap<String, Vec<u8>>,
    fs_bytes_deleted: BTreeSet<String>,
    fs_dirs: BTreeSet<String>,
    /// 差し替え下のハンドル用の影の実ファイル層（Issue #590、ADR 0049 補足 B）。
    fs_shadow: shadow::Shadow,
    env: Option<BTreeMap<String, String>>,
    /// 効果の許可（ADR 0096 決定 3）。`Some` のときだけ検査する。
    perms: Option<crate::exec::Permissions>,
    /// 許可の検査用: 開いたディレクトリ等の fd → 実体のパス（ハンドルからの相対 open の対象を求める）。
    fd_paths: RefCell<std::collections::HashMap<i64, std::path::PathBuf>>,
    argv: &'p [String],
    exit_drops: Vec<String>,
    canon: Vec<usize>,
    opt: usize,
    res: usize,
    io: usize,
    binary_io: usize,
    sch: sched::Sched,
    /// 次に積む枠が範囲の本体なら、その範囲の番号。
    pending_scope: Option<usize>,
    /// 大域の静的領域（`Program.globals` と同じ添字。単一スレッド前提、ADR 0025 補足 A-5）。
    globals: Vec<Slot>,
    /// 壁時計取得のテスト用の差し替え（ADR 0037 段階 6-6a）。
    wall_clock: Option<Result<i64, i64>>,
    monotonic_clock: Option<Result<i64, i64>>,
    /// 確保済みチャンクの境界情報（番地 -> 塊。由来タグ付き。ADR 0025 補足 A-3）。
    /// スケジューラ内の全ハンドル（Lock 等）や大域変数が破棄された後に解放されるよう末尾に置く。
    chunks: BTreeMap<usize, Chunk>,
    /// 再開できる実行（`session`）: 枠が戻る・巻き戻るときに取り出す局所の番号と、取り出した枠の局所。
    session_keep: Vec<usize>,
    session_out: Vec<(usize, Slot)>,
}

/// 再開できる実行が、評価器を作り直しても引き継ぐ評価器の状態（ADR 0097 決定 7）。
struct Carry {
    fs: Option<BTreeMap<String, String>>,
    fs_bytes_written: BTreeMap<String, Vec<u8>>,
    fs_bytes_deleted: BTreeSet<String>,
    fs_dirs: BTreeSet<String>,
    fs_shadow: shadow::Shadow,
    fd_paths: RefCell<std::collections::HashMap<i64, std::path::PathBuf>>,
    exit_drops: Vec<String>,
    chunks: BTreeMap<usize, Chunk>,
    sch: sched::Sched,
    globals: Vec<Slot>,
    /// 標準入力の差し替え（`stdin_bytes`）の、まだ読んでいない残りの長さ（読み位置を引き継ぐ。`None` は未開始）。
    stdin_left: Option<usize>,
}

impl<'p> M<'p> {
    /// プログラムと設定から評価器を作る。`carry` があれば、前の評価器の状態（ファイル層・確保した塊・
    /// スケジューラ・大域）を引き継ぐ。大域の初期化は呼び出し側が行う。
    fn build(program: &'p Program, opts: &'p Options, carry: Option<Carry>) -> M<'p> {
        let mut canon = Vec::with_capacity(program.types.len());
        for (i, t) in program.types.iter().enumerate() {
            canon.push(
                program
                    .types
                    .iter()
                    .position(|u| u.name == t.name)
                    .unwrap_or(i),
            );
        }
        let find = |n: &str| program.types.iter().position(|t| t.name == n).unwrap_or(0);
        let fresh = carry.is_none();
        let c = carry.unwrap_or_else(|| Carry {
            fs: opts.fs_files.clone(),
            fs_bytes_written: BTreeMap::new(),
            fs_bytes_deleted: BTreeSet::new(),
            fs_dirs: BTreeSet::new(),
            fs_shadow: shadow::Shadow::default(),
            fd_paths: RefCell::new(std::collections::HashMap::new()),
            exit_drops: Vec::new(),
            chunks: BTreeMap::new(),
            sch: sched::Sched::new(opts.stack_bytes, opts.schedule_seed),
            globals: vec![],
            stdin_left: None,
        });
        let mut m = M {
            p: program,
            strs: program.strings.iter().map(|s| s.as_str().into()).collect(),
            out: String::new(),
            capture: opts.capture_console,
            stdin: opts.stdin_bytes.as_deref().map(|b| match c.stdin_left {
                Some(left) => &b[b.len() - left.min(b.len())..],
                None => b,
            }),
            fs: c.fs,
            fs_bytes: opts.fs_bytes.as_ref(),
            fs_bytes_written: c.fs_bytes_written,
            fs_bytes_deleted: c.fs_bytes_deleted,
            fs_dirs: c.fs_dirs,
            fs_shadow: c.fs_shadow,
            env: opts.env_vars.clone(),
            perms: opts.permissions.clone(),
            fd_paths: c.fd_paths,
            argv: &opts.argv,
            exit_drops: c.exit_drops,
            wall_clock: opts.wall_clock,
            monotonic_clock: opts.monotonic_clock,
            opt: find("Option"),
            res: find("Result"),
            io: find("IoError"),
            binary_io: find("BinaryIoError"),
            canon,
            chunks: c.chunks,
            sch: c.sch,
            pending_scope: None,
            globals: c.globals,
            session_keep: vec![],
            session_out: vec![],
        };
        if fresh {
            if let Some(files) = &opts.fs_files {
                for k in files.keys() {
                    m.record_fs_parent_dirs(k);
                }
            }
            if let Some(files) = &opts.fs_bytes {
                for k in files.keys() {
                    m.record_fs_parent_dirs(k);
                }
            }
        }
        m
    }

    /// 評価器の状態を、次の評価器へ引き継ぐ形で取り出す。
    fn into_carry(self) -> Carry {
        Carry {
            fs: self.fs,
            fs_bytes_written: self.fs_bytes_written,
            fs_bytes_deleted: self.fs_bytes_deleted,
            fs_dirs: self.fs_dirs,
            fs_shadow: self.fs_shadow,
            fd_paths: self.fd_paths,
            exit_drops: self.exit_drops,
            chunks: self.chunks,
            sch: self.sch,
            globals: self.globals,
            stdin_left: self.stdin.map(<[u8]>::len),
        }
    }

    fn stop_at(&self, id: StopId, kind: Option<StopKind>, detail: Option<&str>) -> E {
        let s = &self.p.stop_sites[id];
        Box::new(Stop {
            kind: kind.unwrap_or(s.kind),
            func: s.func.clone(),
            line: s.line,
            during: s.during.clone(),
            detail: detail.map_or_else(|| s.detail.clone(), str::to_string),
        })
    }

    fn after_deep(&self, loc: StopId) -> Result<(), E> {
        if DEEP.with(|d| d.replace(false)) {
            Err(self.stop_at(
                loc,
                Some(StopKind::StackExhausted),
                Some("値の入れ子が深すぎる"),
            ))
        } else {
            Ok(())
        }
    }

    /// 立っている `DEEP`（値の入れ子が深すぎた）を取り下げて、停止にする。
    fn take_deep(&self) -> Option<E> {
        DEEP.with(|d| d.replace(false)).then(|| {
            self.stop_at(
                0,
                Some(StopKind::StackExhausted),
                Some("値の入れ子が深すぎる"),
            )
        })
    }

    fn exec(&mut self, locals: &[Slot], decls: &[Local], s: &Stmt) {
        match s {
            Stmt::Assign(pl, rv) => {
                let v = match rv {
                    // 値型の場所へ参照をそのまま入れると、借用元を破棄したあとに失われる
                    // （腕で束縛した `Int` を直接 `return` する場合など）。参照先を読み取る。
                    Rvalue::Use(op)
                        if pl.proj.is_empty()
                            && !matches!(decls[pl.base].ty, Ty::Ref(_) | Ty::MutRef(_)) =>
                    {
                        self.owned(locals, op)
                    }
                    _ => self.rvalue(locals, rv),
                };
                self.write(locals, pl, v);
            }
            Stmt::Drop(pl) => {
                let (s, p) = locate(locals, pl);
                let old = with_val_mut(&s, &p, |v| match v {
                    Val::Ref(_) | Val::Fn(_) => Val::Empty,
                    _ => std::mem::replace(v, Val::Empty),
                });
                drop(old);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 入口

fn to_val(a: &Arg) -> Val {
    match a {
        Arg::Int(n) => Val::Int(*n),
        Arg::Float(x) => Val::Float(*x),
        Arg::Bool(b) => Val::Bool(*b),
        Arg::Str(s) => Val::Str(s.as_str().into()),
        Arg::List(xs) => list_of(xs.iter().map(to_val).collect()),
    }
}

/// 入口の引数を宣言の型に合わせて値にする（`runtime/core` の `coerce` と同じ規則）。
fn coerce(a: &Arg, ty: &Type) -> Result<Val, String> {
    let ty = match ty {
        Type::Ref { inner, .. } => inner,
        t => t,
    };
    let Type::Path { path, args } = ty else {
        return Ok(to_val(a));
    };
    let name = path.last().map(String::as_str).unwrap_or("");
    let mismatch = || Err(format!("{name} が要るが、{}が渡された", arg_name(a)));
    match (name, a) {
        ("Int", Arg::Int(n)) => Ok(Val::Int(*n)),
        ("Float", Arg::Float(x)) => Ok(Val::Float(*x)),
        ("Float", Arg::Int(n)) => Ok(Val::Float(*n as f64)),
        ("Bool", Arg::Bool(b)) => Ok(Val::Bool(*b)),
        ("String", Arg::Str(x)) => Ok(Val::Str(x.as_str().into())),
        ("Path", Arg::Str(x)) => Ok(Val::Path(x.as_str().into())),
        ("List", Arg::List(xs)) => {
            let elem = args.first();
            let mut items = Vec::with_capacity(xs.len());
            for x in xs {
                items.push(match elem {
                    Some(t) => coerce(x, t)?,
                    None => to_val(x),
                });
            }
            Ok(list_of(items))
        }
        ("Int" | "Float" | "Bool" | "String" | "Path" | "List", _) => mismatch(),
        _ => Ok(to_val(a)),
    }
}

/// ソースの並び（先頭が入口のモジュール。残りは `use` で辿られるモジュール）を結んで、
/// 入口の関数から SIR にする（ネイティブ出力の入口）。
pub fn lower_sources(srcs: &[&str], func: &str) -> Result<Program, RunError> {
    lower_sources_with(srcs, func, &[])
}

/// `lower_sources` に `--trust-base` のモジュール名を渡す版。
pub fn lower_sources_with(
    srcs: &[&str],
    func: &str,
    trust_base: &[String],
) -> Result<Program, RunError> {
    let opts = crate::effects::Options {
        trust_base: trust_base.to_vec(),
        ..Default::default()
    };
    let file =
        crate::project::link_sources(srcs, &opts).map_err(|e| crate::exec::link_error(e, true))?;
    lower_file(&file, func, &opts)
}

/// `lower_sources` に検査の設定をそのまま渡す版（埋め込みモジュールの暗黙の結合など。ADR 0025 補足 A-6）。
pub fn lower_sources_opts(
    srcs: &[&str],
    func: &str,
    opts: &crate::effects::Options,
) -> Result<Program, RunError> {
    let file =
        crate::project::link_sources(srcs, opts).map_err(|e| crate::exec::link_error(e, true))?;
    lower_file(&file, func, opts)
}

/// ファイルの `use` を `root` から辿って結び、入口の関数から SIR にする（`sigil build`）。
pub fn lower_project(
    root: &std::path::Path,
    entry: &std::path::Path,
    func: &str,
    trust_base: &[String],
) -> Result<Program, RunError> {
    let opts = crate::effects::Options {
        trust_base: trust_base.to_vec(),
        ..Default::default()
    };
    let file = crate::project::link_project(root, entry, &opts)
        .map_err(|e| crate::exec::link_error(e, false))?;
    lower_file(&file, func, &opts)
}

fn lower_file(
    file: &File,
    func: &str,
    opts: &crate::effects::Options,
) -> Result<Program, RunError> {
    let typed = crate::check::typed_with(file, opts).map_err(RunError::Check)?;
    let found = file
        .items
        .iter()
        .any(|i| matches!(i, Item::Fn(d) if d.name == func));
    if !found {
        return Err(RunError::Entry(format!("関数 {func} がない")));
    }
    crate::lower::lower(&typed, func).map_err(|e| RunError::Unsupported(e.0))
}

/// 実行の入力。ソースの並び、またはファイル（`root` と入口）。
enum Input<'a> {
    Sources(&'a [&'a str]),
    Project(&'a std::path::Path, &'a std::path::Path),
}

pub fn run(src: &str, func: &str, args: &[Arg]) -> Result<Outcome, Failure> {
    run_sources_with(&[src], func, args, &Options::captured())
}

pub fn run_with(src: &str, func: &str, args: &[Arg], opts: &Options) -> Result<Outcome, Failure> {
    run_sources_with(&[src], func, args, opts)
}

pub fn run_sources(srcs: &[&str], func: &str, args: &[Arg]) -> Result<Outcome, Failure> {
    run_sources_with(srcs, func, args, &Options::captured())
}

pub fn run_sources_with(
    srcs: &[&str],
    func: &str,
    args: &[Arg],
    opts: &Options,
) -> Result<Outcome, Failure> {
    run_input(Input::Sources(srcs), func, args, opts)
}

/// 入口のファイルから `use` を `root` で辿って結び、関数を実行する（`sigil run`）。
pub fn run_project_with(
    root: &std::path::Path,
    entry: &std::path::Path,
    func: &str,
    args: &[Arg],
    opts: &Options,
) -> Result<Outcome, Failure> {
    run_input(Input::Project(root, entry), func, args, opts)
}

/// 複数のルートタスクの実行の結果（ADR 0026 決定 4）。
pub struct RootsOutcome {
    /// ルートタスクごとの結果（引数の組の順）。異常停止したルートタスクは `Err`（他のルートタスクは止まらない）。
    pub roots: Vec<Result<String, Box<Stop>>>,
    pub output: String,
    pub drops: Vec<String>,
}

/// 同じ入口の関数を、引数の組ごとのルートタスクとして 1 つの評価器で実行する（要求ごとのタスクの範囲の隔離）。
///
/// 1 つのルートタスクの異常停止は、そのルートタスクと子のタスクだけを止める。スタックの枯渇と確保器の枠の中の
/// 異常停止は、プロセス全体の停止として `Err(Failure)` で返す。入口の引数の型が `Lock<T>` / `&Lock<T>` なら、
/// 全ルートタスクで共有する 1 つの `Lock` を渡す（初期値は先頭のルートタスクの引数）。
pub fn run_roots_with(
    srcs: &[&str],
    func: &str,
    arg_sets: &[Vec<Arg>],
    opts: &Options,
) -> Result<RootsOutcome, Failure> {
    let input = Input::Sources(srcs);
    in_big_thread(opts, || execute_roots(&input, func, arg_sets, opts))
}

fn in_big_thread<T: Send>(
    opts: &Options,
    f: impl FnOnce() -> Result<T, Failure> + Send,
) -> Result<T, Failure> {
    std::thread::scope(|s| {
        let spawned = std::thread::Builder::new()
            .stack_size(opts.stack_bytes)
            .spawn_scoped(s, f);
        match spawned {
            Ok(h) => h.join().unwrap_or_else(|_| {
                Err(crate::exec::fail(RunError::Entry(
                    "評価器の内部エラー".into(),
                )))
            }),
            Err(e) => Err(crate::exec::fail(RunError::Entry(format!(
                "スレッドを作れない: {e}"
            )))),
        }
    })
}

fn run_input(input: Input, func: &str, args: &[Arg], opts: &Options) -> Result<Outcome, Failure> {
    in_big_thread(opts, || execute(&input, func, args, opts))
}

/// 入口が 1 つのルートタスクの実行。その異常停止は従来どおりプログラム全体の失敗になる。
fn execute(input: &Input, func: &str, args: &[Arg], opts: &Options) -> Result<Outcome, Failure> {
    let mut o = execute_roots(input, func, std::slice::from_ref(&args.to_vec()), opts)?;
    match o.roots.remove(0) {
        Ok(value) => Ok(Outcome {
            value,
            output: o.output,
            drops: o.drops,
        }),
        Err(s) => Err(Failure {
            error: RunError::Stop(s),
            output: o.output,
            drops: o.drops.into_boxed_slice(),
        }),
    }
}

fn execute_roots(
    input: &Input,
    func: &str,
    arg_sets: &[Vec<Arg>],
    opts: &Options,
) -> Result<RootsOutcome, Failure> {
    use crate::exec::fail;
    let copts = crate::exec::check_options(opts);
    let file: File = match input {
        Input::Sources(srcs) => crate::project::link_sources(srcs, &copts)
            .map_err(|e| fail(crate::exec::link_error(e, true)))?,
        Input::Project(root, entry) => crate::project::link_project(root, entry, &copts)
            .map_err(|e| fail(crate::exec::link_error(e, false)))?,
    };
    let typed = crate::check::typed_with(&file, &copts).map_err(|e| fail(RunError::Check(e)))?;
    let decl = file.items.iter().find_map(|i| match i {
        Item::Fn(d) if d.name == func => Some(d),
        _ => None,
    });
    let Some(decl) = decl else {
        return Err(fail(RunError::Entry(format!("関数 {func} がない"))));
    };
    // 効果の許可（ADR 0096 決定 3）。入口の効果の宣言は呼び出し先の効果をすべて含むので、実行の前に
    // カテゴリごとの許可の有無を確かめる。対象（パス・名前・宛先・実行ファイル）は使った時点に確かめる。
    if let Some(perms) = &opts.permissions {
        if let Err(m) = permission::check_entry(perms, func, &decl.effects) {
            return Err(fail(RunError::Denied(m)));
        }
        // 型つきの入口の引数も、コマンドライン引数を読むので `--allow env.args` が要る（Issue #1151 の B2。
        // `env.args()` を呼ぶ入口と同じ扱い）。
        if !decl.params.is_empty() && !perms.env_args {
            return Err(fail(RunError::Denied(format!(
                "入口 {func} は仮引数を宣言している（コマンドライン引数を読む）が、`--allow env.args` の指定がない（既定は全拒否）"
            ))));
        }
    }
    if opts.raw_argv && !decl.params.is_empty() {
        return Err(fail(RunError::Entry(
            "--raw-argv を指定する入口には仮引数を宣言できない".into(),
        )));
    }
    let is_lock = |t: &Type| {
        let t = match t {
            Type::Ref { inner, .. } => inner,
            t => t,
        };
        // 前置きの型は利用者が同名の型で隠せないので、1 区間の `Lock` だけを見る。
        matches!(t, Type::Path { path, .. } if path.len() == 1 && path[0] == "Lock")
    };
    // 共有の `Lock` の引数は、評価器ができてから作る（ここでは場所だけ空けておく）。
    let mut argvs: Vec<Vec<Val>> = Vec::with_capacity(arg_sets.len());
    for args in arg_sets {
        if decl.params.len() != args.len() {
            return Err(fail(RunError::Entry(format!(
                "{func} は引数を {} 個とる（{} 個渡された）",
                decl.params.len(),
                args.len()
            ))));
        }
        let mut argv = Vec::with_capacity(args.len());
        for (p, a) in decl.params.iter().zip(args) {
            if is_lock(&p.ty) {
                argv.push(Val::Empty);
                continue;
            }
            match coerce(a, &p.ty) {
                Ok(v) => argv.push(if matches!(p.ty, Type::Ref { .. }) {
                    Val::Ref(Ptr {
                        slot: new_slot(v),
                        path: vec![],
                    })
                } else {
                    v
                }),
                Err(m) => {
                    return Err(fail(RunError::Entry(format!(
                        "引数 {} の型が合わない: {m}",
                        p.name
                    ))))
                }
            }
        }
        argvs.push(argv);
    }
    let program = match crate::lower::lower(&typed, func) {
        Ok(p) => p,
        Err(e) => return Err(fail(RunError::Unsupported(e.0))),
    };
    drop(typed);
    if let Some(m) = program.client_use() {
        return Err(fail(RunError::Unsupported(format!(
            "`std.web.client` は評価器で実行できない（{m}。ADR 0041）"
        ))));
    }
    if let Some(m) = program.ui_use() {
        return Err(fail(RunError::Unsupported(format!(
            "`std.ui` は評価器で実行できない（{m}。ADR 0040）"
        ))));
    }

    let (base, budget) = (stack_addr(), opts.stack_bytes / 4 * 3);
    STACK_LIMIT.with(|c| c.set((base, budget)));
    DEEP.with(|d| d.set(false));
    DROP_LOG.with(|l| *l.borrow_mut() = opts.trace_drops.then(Vec::new));
    TYPES.with(|t| *t.borrow_mut() = Rc::new(program.types.clone()));
    value::set_fd_types(&program.types);

    let mut m = M::build(&program, opts, None);
    let _chunks_scope = call::ChunksScope::enter(&mut m.chunks);
    m.globals = program
        .globals
        .iter()
        .map(|g| new_slot(m.global_val(&g.ty, &g.init)))
        .collect();
    // 共有の `Lock` を作って、`Lock` の引数に入れる。
    for (pi, p) in decl.params.iter().enumerate() {
        if !is_lock(&p.ty) {
            continue;
        }
        let inner = match &p.ty {
            Type::Ref { inner, .. } => inner,
            t => t,
        };
        let init = match (arg_sets.first(), inner) {
            (Some(args), Type::Path { args: targs, .. }) => match targs.first() {
                Some(t) => coerce(&args[pi], t),
                None => Ok(to_val(&args[pi])),
            },
            _ => Ok(Val::Unit),
        };
        let init = match init {
            Ok(v) => v,
            Err(msg) => {
                return Err(fail(RunError::Entry(format!(
                    "引数 {} の型が合わない: {msg}",
                    p.name
                ))))
            }
        };
        let id = m.sch.new_shared_lock(init);
        for argv in &mut argvs {
            argv[pi] = if matches!(p.ty, Type::Ref { .. }) {
                Val::Ref(Ptr {
                    slot: new_slot(Val::Int(id as i64)),
                    path: vec![],
                })
            } else {
                Val::Int(id as i64)
            };
        }
    }
    let result = m.run_roots(program.entry, argvs, None);
    let output = std::mem::take(&mut m.out);
    let res = match result {
        Ok(rs) => {
            let mut roots = Vec::with_capacity(rs.len());
            let mut deep = None;
            for r in rs {
                roots.push(match r {
                    Ok(v) => {
                        let ts = types();
                        let value = show_val(&ts, &v, true);
                        drop(v);
                        // 結果の破棄で入れ子が深すぎたときは、ルートタスクの結果ではなく全体停止にする。
                        if deep.is_none() {
                            deep = m.take_deep();
                        }
                        Ok(value)
                    }
                    Err(s) => Err(s),
                });
            }
            if let Some(e) = deep {
                Err(Escape::Stop(e))
            } else {
                // 隔離した異常停止の報告は、従来どおり標準エラーに出す（複数のルートタスクのとき。
                // 1 つのときは呼び出し側が失敗として報告する）。
                if roots.len() > 1 && !opts.capture_console {
                    for s in roots.iter().filter_map(|r| r.as_ref().err()) {
                        eprintln!("{s}");
                    }
                }
                Ok(roots)
            }
        }
        Err(s) => Err(s),
    };
    // テスト用: 環境変数 `SIGIL_RT_LIVE` があれば、終わった時点で生きている枠と確保済みの塊の数を
    // 標準エラーに出す（ネイティブのランタイムと同じ流儀。停止の経路での漏れの確認に使う）。
    let exited = matches!(res, Err(Escape::Exit(_)));
    if !exited && std::env::var_os("SIGIL_RT_LIVE").is_some() {
        eprintln!(
            "live: frames={} chunks={}",
            m.sch.live_frames(),
            m.chunks.len()
        );
    }
    m.globals.clear();
    m.sch.clear_handles();
    if exited {
        m.reclaim_exit_chunks();
    }
    drop(_chunks_scope);
    let exit_drops = std::mem::take(&mut m.exit_drops);
    drop(m);
    if exited {
        // 破棄で残った通知は、この実行のロックとルートの番号を持つ。
        LOCK_EVENTS.with(|events| events.borrow_mut().clear());
        ROOT_EVENTS.with(|events| events.borrow_mut().clear());
    }
    let drops = DROP_LOG
        .with(|l| l.borrow_mut().take())
        .unwrap_or(exit_drops);
    match res {
        Ok(roots) => Ok(RootsOutcome {
            roots,
            output,
            drops,
        }),
        Err(escape) => Err(Failure {
            error: match escape {
                Escape::Stop(s) => match call::UNSUPPORTED_OS.with(|m| m.borrow_mut().take()) {
                    Some(message) => RunError::Unsupported(message),
                    None => RunError::Stop(s),
                },
                Escape::Exit(code) => RunError::Exit(code),
            },
            output,
            drops: drops.into_boxed_slice(),
        }),
    }
}

impl M<'_> {
    /// 大域の定数初期値を値にする（`GlobalRef` が指す静的領域の初期状態）。
    fn global_val(&self, ty: &Ty, init: &GlobalInit) -> Val {
        match init {
            GlobalInit::Int(n) => Val::Int(*n),
            GlobalInit::Bool(b) => Val::Bool(*b),
            GlobalInit::AddrNull => Val::Addr(0),
            GlobalInit::Tuple(xs) => {
                let ts = match ty {
                    Ty::Tuple(ts) => ts.clone(),
                    _ => vec![Ty::Unit; xs.len()],
                };
                Val::Agg(Box::new(Agg {
                    tag: Tag::Tuple,
                    f: xs
                        .iter()
                        .zip(&ts)
                        .map(|(x, t)| self.global_val(t, x))
                        .collect(),
                    silent: false,
                }))
            }
            GlobalInit::Struct(xs) => {
                let (tag, fts) = match ty {
                    Ty::Adt(t) => match &self.p.types[*t].kind {
                        TypeKind::Struct { fields } => (
                            Tag::Struct(self.canon[*t]),
                            fields.iter().map(|f| f.1.clone()).collect(),
                        ),
                        _ => (Tag::Struct(self.canon[*t]), vec![Ty::Unit; xs.len()]),
                    },
                    _ => (Tag::Tuple, vec![Ty::Unit; xs.len()]),
                };
                Val::Agg(Box::new(Agg {
                    tag,
                    f: xs
                        .iter()
                        .zip(&fts)
                        .map(|(x, t)| self.global_val(t, x))
                        .collect(),
                    silent: false,
                }))
            }
        }
    }
}
