//! 実行の入出力の型（ADR 0018 の PR 1-5。インタプリタの削除で `interp` から残した部分）。
//!
//! 実行そのものは SIR の評価器（`ir_eval`）とネイティブの実行ファイルが行う。ここには、両方が共有する
//! 異常停止の報告（`Stop`・`StopKind`・`Clause`）、実行の結果（`Outcome`・`Failure`・`RunError`）、
//! 実行の設定（`Options`）を置く。

use crate::ast::*;
use crate::error::Error;
use std::fmt;

/// 異常停止のときのプロセスの終了コード（種類によらず 1 つ。`EX_SOFTWARE`）。ADR 0006 の M3 の記録を参照。
pub const STOP_EXIT_CODE: u8 = 70;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Clause {
    Requires,
    Ensures,
}

impl fmt::Display for Clause {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Clause::Requires => "requires",
            Clause::Ensures => "ensures",
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StopKind {
    /// 呼び出し側が `requires` を破った。
    RequiresViolated,
    /// 実装が `ensures` を破った。
    EnsuresViolated,
    /// 標準の関数の `requires` 違反（空の一覧の `min` など）。
    StdRequiresViolated,
    Overflow,
    DivisionByZero,
    StackExhausted,
    /// 資源（線形メモリ）の枯渇（Wasm 出力の `memory.grow` の失敗。ADR 0042 の `memory.grow` 失敗の節、Issue #935）。
    ResourceExhausted,
}

/// 異常停止の報告（種類と位置。ADR 0013 の決定 1）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stop {
    pub kind: StopKind,
    /// 停止したときに実行していた関数。
    pub func: String,
    /// 停止したときに実行していた文（契約の式なら、その節）の行。
    pub line: u32,
    /// 契約の式の評価中に起きた停止なら、その契約を持つ関数と節。契約違反ではなく「評価中の異常停止」である。
    pub during: Option<(String, Clause)>,
    pub detail: String,
}

impl fmt::Display for Stop {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let during = self
            .during
            .as_ref()
            .map(|(func, clause)| (func.as_str(), *clause));
        f.write_str(&crate::report::stop_message(
            self.kind,
            &self.func,
            self.line,
            during,
            &self.detail,
        ))
    }
}

pub use crate::shared_args::Arg;
#[derive(Debug)]
pub enum RunError {
    /// 構文または型検査のエラー（実行の前に止める）。
    Check(Error),
    /// 複数のモジュールを辿る実行・組み立てで、あるファイルのモジュールに起きた構文・型検査のエラー。
    Module {
        file: std::path::PathBuf,
        error: Error,
    },
    Stop(Box<Stop>),
    /// プログラムが指定した終了コード。ホストのプロセスは終了しない。
    Exit(u8),
    /// 現在の範囲にない機能（`fs`・`Shared` など）。
    Unsupported(String),
    /// 入口の指定の誤り（関数がない・引数の数が違う）。
    Entry(String),
    /// 効果の許可がない（ADR 0096 決定 3）。実行の前に分かる拒否。実行は始まっていない。
    Denied(String),
}

impl fmt::Display for RunError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RunError::Check(e) => write!(f, "{e}"),
            RunError::Module { file, error } => write!(f, "{}:{error}", file.display()),
            RunError::Stop(s) => write!(f, "{s}"),
            RunError::Exit(code) => write!(f, " 終了コード {code}"),
            RunError::Unsupported(m) => write!(f, " 未対応: {m}"),
            RunError::Entry(m) => write!(f, " 入口の指定が誤り: {m}"),
            RunError::Denied(m) => write!(f, " 効果の許可がない: {m}"),
        }
    }
}

/// 実行の成功。`value` は戻り値の表示（文字列は引用符付き）、`output` は `console.log` の出力。
#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    pub value: String,
    pub output: String,
    /// `Options::trace_drops` のときの、構造体の値の破棄の記録（破棄の順に、破棄の時点の表示）。
    pub drops: Vec<String>,
}

/// 戻り値を得ずに終了した実行。実行中に捕捉した出力があれば `output` に残る。
#[derive(Debug)]
pub struct Failure {
    pub error: RunError,
    pub output: String,
    /// `Outcome::drops` と同じ。明示終了や異常停止までに破棄した値も含む。
    pub drops: Box<[String]>,
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.error)
    }
}

#[derive(Clone)]
pub struct Options {
    /// 実行するスレッドのスタックの大きさ。この 3/4 を使い切ると `StackExhausted` で停止する。
    pub stack_bytes: usize,
    /// 構造体の値が破棄された順序を `drops` に記録する（ADR 0006 の条件 9 のテスト用）。
    pub trace_drops: bool,
    /// `fs.read` のテスト用の差し替え（ADR 0004 の規則 7）。`Some` のとき、`fs.read(&p)` は
    /// この表（パス -> 内容）を引き、ない `p` は `Err(IoError.NotFound(p))` を返す。`fs.write` は表を書き換える。
    /// `None`（既定）のときは実際のファイルを読み書きする。
    pub fs_files: Option<std::collections::BTreeMap<String, String>>,
    /// バイナリ API 専用の差替え表。Some なら実 OS へフォールバックしない。
    /// fs_files と同じパスでも別状態（実 OS では同じファイルを指す）。
    pub fs_bytes: Option<std::collections::BTreeMap<String, Vec<u8>>>,
    /// 標準入力の差し替え。Some のときは渡されたバイト列を使い切ると EOF にする。
    /// None（既定）のときは本物の標準入力を読む。
    pub stdin_bytes: Option<Vec<u8>>,
    /// `env.get` の差し替え。`Some` ならこの表だけを読み、`None` なら実行環境を読む。
    pub env_vars: Option<std::collections::BTreeMap<String, String>>,
    /// 実行ファイル名を除いた、型付き入口へ合わせ込む前の起動引数。
    pub argv: Vec<String>,
    /// 型付きの仮引数を持たない入口で、生の起動引数だけを受け取る。
    pub raw_argv: bool,
    /// `console.log` の出力を `Outcome::output` に溜める（テスト用）。偽（既定）なら本物の標準出力へ書き、`output` は空。
    pub capture_console: bool,
    /// `trust base` の宣言を許すモジュール名（`--trust-base`。ADR 0016）。
    pub trust_base: Vec<String>,
    /// タスクの実行順を乱数の種で攪拌する（テスト用の実行環境。ADR 0007 決定 4、ADR 0026 決定 6）。
    /// `None`（既定）のときは決定的な FIFO で実行する。
    pub schedule_seed: Option<u64>,
    /// 試験用の埋め込みモジュールの追加（`effects::Options::embedded_extra`。ADR 0025 補足 A-6）。
    pub embedded_extra: Vec<(String, String)>,
    /// 暗黙に結ぶ埋め込みモジュール（`effects::Options::embedded_roots`）。
    pub embedded_roots: Vec<String>,
    /// 壁時計取得のテスト用の差し替え（ADR 0037 段階 6-6a）。
    /// `Some(Ok(sec))` なら固定の Unix 秒、`Some(Err(errno))` なら時計取得の失敗を注入する。
    /// `None`（既定）のときは実 OS の clock_gettime を呼ぶ。
    pub wall_clock: Option<Result<i64, i64>>,
    /// 評価器の単調時計のテスト用の差し替え（Issue #779）。
    /// `Some(Ok(nanos))` なら固定のナノ秒、`Some(Err(errno))` なら時計取得の失敗を注入する。
    /// `None`（既定）のときは実 OS の CLOCK_MONOTONIC を読む。
    pub monotonic_clock: Option<Result<i64, i64>>,
    /// 効果の許可（ADR 0096 決定 3）。`Some` のとき、許可の無い効果は実行の前、または使った時点で拒否される
    /// （既定全拒否）。`None` は許可の検査をしない従来の実行（`sigil run`・試験・ビルドの確認）。
    /// スクリプトの形（`sigil <ファイル>`）は必ず `Some` にする。
    pub permissions: Option<Permissions>,
}

/// 実行の開始時に明示する効果の許可（ADR 0096 決定 3）。空は全拒否。許可はプログラムの中には書けない。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Permissions {
    /// 標準出力・標準エラー出力・標準入力（`console`）。
    pub console: bool,
    /// 起動引数を読む（`env.args`）。
    pub env_args: bool,
    /// 読んでよい環境変数の名前（`env.get`）。
    pub env_names: Vec<String>,
    /// 読んでよいファイル・ディレクトリ（`fs.read`。ディレクトリは配下を含む）。
    pub fs_read: Vec<std::path::PathBuf>,
    /// 書いてよいファイル・ディレクトリ（`fs.write`。ディレクトリは配下を含む）。
    pub fs_write: Vec<std::path::PathBuf>,
    /// 接続してよい相手（`net.client`。`IP:ポート`・`localhost:ポート`）。
    pub net_client: Vec<String>,
    /// 待ち受けてよい宛先（`net.server`。`IP:ポート`・`localhost:ポート`）。
    pub net_server: Vec<String>,
    /// 自分を終了する（`process.exit`。他のプロセスの起動は許さない）。
    pub process_exit: bool,
    /// 起動してよい実行ファイル（`process`。絶対パスの完全一致。`SIGIL_PROCESS_ALLOW` も許す場合だけ通る）。
    pub process: Vec<String>,
    /// 時刻を読む・待つ（`clock`）。
    pub clock: bool,
    /// 乱数を得る（`random`）。
    pub random: bool,
}

impl Options {
    /// `console.log` の出力を溜める設定（テスト用）。`run`・`run_sources` はこれを使う。
    pub fn captured() -> Self {
        Options {
            capture_console: true,
            ..Options::default()
        }
    }
}

impl Default for Options {
    fn default() -> Self {
        Options {
            stack_bytes: 256 * 1024 * 1024,
            trace_drops: false,
            fs_files: None,
            fs_bytes: None,
            stdin_bytes: None,
            env_vars: None,
            argv: Vec::new(),
            raw_argv: false,
            capture_console: false,
            trust_base: Vec::new(),
            schedule_seed: None,
            embedded_extra: Vec::new(),
            embedded_roots: Vec::new(),
            wall_clock: None,
            monotonic_clock: None,
            permissions: None,
        }
    }
}

pub(crate) fn fail(error: RunError) -> Failure {
    Failure {
        error,
        output: String::new(),
        drops: Box::default(),
    }
}

/// 結合の失敗を実行の失敗にする。`mem` はソースの並びから結んだとき（ファイルの名前がないので `Check`）、
/// そうでなければファイルから結んだとき（どのファイルの診断かを `Module` に持つ）。
pub(crate) fn link_error(e: crate::project::ProjectError, mem: bool) -> RunError {
    use crate::project::ProjectError;
    match e {
        ProjectError::Diag { file, error } if mem => {
            let _ = file;
            RunError::Check(error)
        }
        ProjectError::Diag { file, error } => RunError::Module { file, error },
        ProjectError::Read { file, msg } => RunError::Entry(format!("{}: {msg}", file.display())),
    }
}

/// 検査器に渡す設定（`--trust-base` を載せる）。
pub(crate) fn check_options(opts: &Options) -> crate::effects::Options {
    crate::effects::Options {
        trust_base: opts.trust_base.clone(),
        embedded_extra: opts.embedded_extra.clone(),
        embedded_roots: opts.embedded_roots.clone(),
        ..Default::default()
    }
}

/// `ensures` の中の `old(e)` の `e`（捕捉する式）を集める。
pub(crate) fn collect_olds<'e>(e: &'e Expr, out: &mut Vec<&'e Expr>) {
    match e {
        Expr::Old(i) => out.push(i),
        Expr::Paren(i) | Expr::Try(i) => collect_olds(i, out),
        Expr::Tuple(es) => es.iter().for_each(|x| collect_olds(x, out)),
        Expr::Unary { expr, .. } => collect_olds(expr, out),
        Expr::Binary { lhs, rhs, .. } => {
            collect_olds(lhs, out);
            collect_olds(rhs, out);
        }
        Expr::Field { expr, .. } => collect_olds(expr, out),
        Expr::Call { callee, args } => {
            collect_olds(callee, out);
            args.iter().for_each(|x| collect_olds(x, out));
        }
        Expr::StructLit { fields, .. } => fields.iter().for_each(|(_, x)| collect_olds(x, out)),
        Expr::Match {
            scrutinee, arms, ..
        } => {
            collect_olds(scrutinee, out);
            arms.iter().for_each(|a| collect_olds(&a.body, out));
        }
        _ => {}
    }
}
