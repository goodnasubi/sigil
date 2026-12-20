//! 再開できる実行（ADR 0097 決定 7、Issue #1124）。
//!
//! 入口の関数（既定は `main`）の本体を「伸びていく文の並び」として扱い、**新しい文だけを実行**して、最上位の
//! `let` の値を次の入力へ持ち越す。対話実行では式の表示と旧世代の破棄もこの枠で行う。
//!
//! 形:
//! - 呼び出し側は、入力のたびに**全体のソース**（これまでの文と新しい文を並べた入口の関数）を渡す。検査（型・効果・
//!   所有権）は全体に対して通常どおり行う（検査を省く経路・別の実行器は作らない。ADR 0001・0027）。
//! - 下ろした SIR（`lower::lower_session`）は、前のプログラムの末尾へ**追記**する（`Program::append`）。
//!   既存の関数・型・文字列・停止の地点の番号は変わらない。前の値が持つ番号（関数・型）はそのまま使える。
//! - 最上位の `let` の局所は破棄の登録簿に入らず、評価器の側の入れ物（`Slot`）がこのセッションに残る。
//!   文の終わりでも、停止の巻き戻しでも破棄されない。移動された局所は（SIR の規則どおり）空になる。
//! - 値は評価器のスレッドが持つ（`Val` は `Rc` で、スレッドをまたげない）ので、`Session` は専用のスレッドを持ち、
//!   入力と結果だけをやり取りする。

use super::call::ChunksScope;
use super::value::{new_slot, stack_addr, DEEP, DROP_LOG, STACK_LIMIT, TYPES};
use super::{Carry, Escape, Slot, M};
use crate::exec::{Options, RunError};
use crate::ir::{ty_shape, Program};
use crate::lower::SessionInfo;
use std::rc::Rc;
use std::sync::mpsc::{channel, Receiver, Sender};

/// 1 回の入力（`Session::step`）の結果。
#[derive(Debug)]
pub struct StepOutcome {
    /// このセッションで完了した最上位の文の数（累計）。停止した文は数えない。
    pub done: usize,
    /// この入力で実行した文の数（完了したものだけ）。
    pub ran: usize,
    /// この入力の間の `console` の出力（`capture_console` のとき）。
    pub output: String,
    /// この入力の間の破棄の記録（`trace_drops` のとき）。
    pub drops: Vec<String>,
    /// 検査・下ろし・停止などの失敗。停止（`RunError::Stop`）のあとも、セッションは続けられる。
    pub error: Option<RunError>,
}

/// セッションの終わり（`Session::finish`）の結果。
#[derive(Debug)]
pub struct FinishOutcome {
    /// 終わりまでの出力（`capture_console` のとき）。
    pub output: String,
    /// 終わりの破棄の記録。最上位の `let` を宣言の逆順に破棄する。
    pub drops: Vec<String>,
}

/// 対話入力の世代別の構文木と、文が成功したときだけ行う後処理。
struct Candidate {
    file: crate::ast::File,
    release: Vec<String>,
    display: bool,
}

enum Req {
    Step(String, Option<Box<Candidate>>),
    Program,
    Finish,
}

enum Reply {
    Step(Box<StepOutcome>),
    Program(Box<Option<Program>>),
    Finish(FinishOutcome),
}

/// 再開できる実行のセッション。値を持つ評価器のスレッドと、入力・結果をやり取りする。
pub struct Session {
    tx: Option<Sender<Req>>,
    rx: Receiver<Reply>,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl Session {
    /// セッションを始める。`entry` は伸びていく文の並びを持つ入口の関数の名前（引数なし）。
    pub fn new(opts: Options, entry: &str) -> Session {
        Session::with_std_reuse(opts, entry, true)
    }

    /// `new` と同じで、埋め込み標準モジュールの検査結果の再利用（ADR 0098 決定 2 の案 B）を切り替える。
    /// 再利用の有無で結果が変わらないことを試験で確かめるための入口で、製品の経路は `new`（再利用あり）だけを使う。
    #[doc(hidden)]
    pub fn with_std_reuse(opts: Options, entry: &str, reuse_std: bool) -> Session {
        let (tx, wrx) = channel::<Req>();
        let (wtx, rx) = channel::<Reply>();
        let entry = entry.to_string();
        let stack = opts.stack_bytes;
        let worker = std::thread::Builder::new()
            .stack_size(stack)
            .spawn(move || {
                let mut st = State::new(opts, entry, reuse_std);
                while let Ok(req) = wrx.recv() {
                    let reply = match req {
                        Req::Step(src, candidate) => {
                            Reply::Step(Box::new(st.step(&src, candidate)))
                        }
                        Req::Program => Reply::Program(Box::new(st.program.clone())),
                        Req::Finish => {
                            let _ = wtx.send(Reply::Finish(st.finish()));
                            return;
                        }
                    };
                    if wtx.send(reply).is_err() {
                        return;
                    }
                }
            })
            .ok();
        Session {
            tx: Some(tx),
            rx,
            worker,
        }
    }

    fn call(&mut self, req: Req) -> Option<Reply> {
        self.tx.as_ref()?.send(req).ok()?;
        self.rx.recv().ok()
    }

    /// 新しい入力を渡す。`src` はこれまでの文と新しい文を並べた**全体のソース**。新しい文だけが実行される。
    pub fn step(&mut self, src: &str) -> StepOutcome {
        self.request_step(src, None)
    }

    pub(crate) fn repl_step(
        &mut self,
        src: &str,
        file: crate::ast::File,
        release: Vec<String>,
        display: bool,
    ) -> StepOutcome {
        let candidate = Candidate {
            file,
            release,
            display,
        };
        self.request_step(src, Some(Box::new(candidate)))
    }

    fn request_step(&mut self, src: &str, candidate: Option<Box<Candidate>>) -> StepOutcome {
        match self.call(Req::Step(src.to_string(), candidate)) {
            Some(Reply::Step(o)) => *o,
            _ => StepOutcome {
                done: 0,
                ran: 0,
                output: String::new(),
                drops: vec![],
                error: Some(RunError::Entry("評価器のスレッドが終わっている".into())),
            },
        }
    }

    /// これまでに追記して結んだプログラム（番号の安定の確認用の写し）。
    pub fn program(&mut self) -> Option<Program> {
        match self.call(Req::Program) {
            Some(Reply::Program(p)) => *p,
            _ => None,
        }
    }

    /// セッションを終える。最上位の `let` を宣言の逆順に破棄し、評価器の後始末をする。
    pub fn finish(mut self) -> FinishOutcome {
        let out = match self.call(Req::Finish) {
            Some(Reply::Finish(o)) => o,
            _ => FinishOutcome {
                output: String::new(),
                drops: vec![],
            },
        };
        self.tx = None;
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
        out
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.tx = None;
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
    }
}

/// 完了した最上位の `let`（宣言の順）。
struct Committed {
    local: usize,
    name: String,
    shape: String,
}

struct State {
    opts: Options,
    entry: String,
    program: Option<Program>,
    kept: Vec<Option<Slot>>,
    lets: Vec<Committed>,
    done: usize,
    carry: Option<Carry>,
    /// 異常停止（スタックの枯渇など）の後で続けられない、または明示終了したあとの理由。
    ended: Option<String>,
    /// 完了した `let` のうち、値が移動して空になっているもの（局所の番号と名前）。停止した文が移動した分は、
    /// 次の入力のソースの検査（停止した文を外した全体）に移動の記録がないので、ここで持ち越して拒否する。
    moved: Vec<(usize, String)>,
    /// 完了した文の内容（文ごとの元のソースの文字列）。次の入力で、完了した文が変わっていないことを確かめる。
    sigs: Vec<String>,
    /// 埋め込み標準モジュールの検査結果（ADR 0098 決定 2 の案 B）。`None` は再利用しない（試験が再利用なしの基準を取るためだけに使う）。
    std_cache: Option<crate::project::StdCheckCache>,
}

/// 下ろしたプログラムが、入口の関数を呼ぶ・値として使う（`Callee::Func`・`Const::Fn`・`MakeClosure`）か。
fn calls_entry(p: &Program) -> Option<String> {
    use crate::ir::{Callee, Const, Operand, Rvalue, Stmt, Term};
    let e = p.entry;
    let op = |o: &Operand| matches!(o, Operand::Const(Const::Fn(f)) if *f == e);
    for f in &p.funcs {
        for b in &f.blocks {
            for s in &b.stmts {
                let Stmt::Assign(_, rv) = s else { continue };
                let hit = match rv {
                    Rvalue::MakeClosure(f, _) if *f == e => true,
                    Rvalue::Use(o) | Rvalue::Unary(_, o) | Rvalue::Clone(o, _) => op(o),
                    Rvalue::Binary(_, a, b) => op(a) || op(b),
                    Rvalue::Aggregate(_, os) | Rvalue::MakeClosure(_, os) => os.iter().any(op),
                    _ => false,
                };
                if hit {
                    return Some(format!("関数 {} の中で", f.name));
                }
            }
            if let Term::Call { func, args, .. } = &b.term {
                let direct = matches!(func, Callee::Func(g) if *g == e);
                if direct || args.iter().any(op) {
                    return Some(format!("関数 {} の中で呼んでいる", f.name));
                }
            }
        }
    }
    None
}

/// 値のどこかに空（移動済み）があるか（構造体・列挙の欄を辿る。一部だけ移動した値も含む）。
fn val_has_empty(v: &super::value::Val) -> bool {
    use super::value::Val;
    match v {
        Val::Empty => true,
        Val::Agg(a) => a.f.iter().any(val_has_empty),
        _ => false,
    }
}

/// 入口の関数の最上位の文ごとの、元のソースの文字列（文の始まりから次の文の始まり、最後の文は閉じ波括弧の行の前まで、
/// 前後の空白は除く）。位置（行・桁）そのものではなく文字列で比べるので、前に空行や定義が増えて行がずれても
/// 同じになり、文字列リテラルの中身の違いも見逃さない。位置から文字列を取れないときは構文木の表記で代える。
fn statement_sources(src: &str, body: &crate::ast::Block) -> Vec<String> {
    // 行・桁（1 始まり。桁は文字数）から、ソースの位置（バイト）を求める。
    let offset = |line: u32, col: u32| -> Option<usize> {
        let mut start = 0usize;
        for (i, l) in src.split_inclusive('\n').enumerate() {
            if i + 1 == line as usize {
                let (k, _) = l
                    .char_indices()
                    .nth(col.checked_sub(1)? as usize)
                    .unwrap_or((l.len(), ' '));
                return Some(start + k);
            }
            start += l.len();
        }
        None
    };
    let starts: Vec<Option<usize>> = body
        .stmts
        .iter()
        .map(|st| offset(st.span.line, st.span.col))
        .collect();
    let close_line = offset(body.end_line, 1).unwrap_or(src.len());
    // 最後の文の終わり: 閉じ波括弧が別の行にあればその行の頭、同じ行にあれば本体の閉じ波括弧の位置
    // （本体を `{ let a = 1; }` のように 1 行で書いても、後で文が増えても、同じ文が同じ文字列になるように）。
    // 同じ行の閉じ位置は字句から求める。文字で探すと、行末コメントや文字列の中の `}` を取り違える。
    let tokens = crate::lexer::lex(src).ok().map(|l| l.tokens);
    let last_end = |b: usize, line: u32, col: u32| -> usize {
        if close_line > b {
            return close_line;
        }
        let line_end = src[b..].find('\n').map_or(src.len(), |i| b + i);
        // 最後の文の始まり以降の字句を、波括弧の深さを数えながら進み、深さ 0 で最初の `}` を本体の終わりとする。
        let close = tokens.as_ref().and_then(|ts| {
            let mut depth = 0usize;
            for t in ts
                .iter()
                .filter(|t| (t.span.line, t.span.col) >= (line, col))
            {
                match &t.tok {
                    crate::lexer::Tok::Punct("{") => depth += 1,
                    crate::lexer::Tok::Punct("}") if depth == 0 => {
                        return offset(t.span.line, t.span.col);
                    }
                    crate::lexer::Tok::Punct("}") => depth -= 1,
                    _ => {}
                }
            }
            None
        });
        close
            .filter(|&c| c >= b)
            .unwrap_or_else(|| src[b..line_end].rfind('}').map_or(line_end, |i| b + i))
    };
    body.stmts
        .iter()
        .enumerate()
        .map(|(i, st)| match starts[i] {
            Some(b) => {
                let end = starts
                    .get(i + 1)
                    .copied()
                    .flatten()
                    .unwrap_or_else(|| last_end(b, st.span.line, st.span.col));
                match src.get(b..end) {
                    Some(t) => t.trim().to_string(),
                    None => format!("{st:?}"),
                }
            }
            None => format!("{st:?}"),
        })
        .collect()
}

fn entry_error(m: impl Into<String>) -> RunError {
    RunError::Entry(m.into())
}

impl State {
    fn new(opts: Options, entry: String, reuse_std: bool) -> State {
        let (base, budget) = (stack_addr(), opts.stack_bytes / 4 * 3);
        // `--allow` に当たる効果の許可を鍵に含める（ADR 0098 決定 2）。`Session` は `--root` を持たない。
        let scope = reuse_std.then(|| format!("allow={:?}|root=none", opts.permissions));
        STACK_LIMIT.with(|c| c.set((base, budget)));
        DEEP.with(|d| d.set(false));
        DROP_LOG.with(|l| *l.borrow_mut() = opts.trace_drops.then(Vec::new));
        State {
            opts,
            entry,
            program: None,
            kept: vec![],
            lets: vec![],
            done: 0,
            carry: None,
            ended: None,
            moved: vec![],
            sigs: vec![],
            std_cache: scope.map(crate::project::StdCheckCache::with_scope),
        }
    }

    fn drain_drops() -> Vec<String> {
        DROP_LOG.with(|l| {
            l.borrow_mut()
                .as_mut()
                .map(std::mem::take)
                .unwrap_or_default()
        })
    }

    fn fail(&self, error: RunError) -> StepOutcome {
        StepOutcome {
            done: self.done,
            ran: 0,
            output: String::new(),
            drops: vec![],
            error: Some(error),
        }
    }

    /// 全体のソースを検査して下ろす（実行はしない）。
    fn lower(
        &mut self,
        src: &str,
        parsed: Option<crate::ast::File>,
    ) -> Result<(Program, SessionInfo, Vec<String>), RunError> {
        let copts = crate::exec::check_options(&self.opts);
        let file = match (parsed, self.std_cache.as_mut()) {
            (Some(file), Some(cache)) => crate::project::link_entry_cached(file, &copts, cache),
            (Some(file), None) => crate::project::link_entry(file, &copts),
            (None, Some(cache)) => crate::project::link_sources_cached(&[src], &copts, cache),
            (None, None) => crate::project::link_sources(&[src], &copts),
        }
        .map_err(|e| crate::exec::link_error(e, true))?;
        let typed = crate::check::typed_with(&file, &copts).map_err(RunError::Check)?;
        let decl = file.items.iter().find_map(|i| match i {
            crate::ast::Item::Fn(d) if d.name == self.entry => Some(d),
            _ => None,
        });
        let Some(decl) = decl else {
            return Err(entry_error(format!("関数 {} がない", self.entry)));
        };
        if !decl.params.is_empty() {
            return Err(entry_error(format!(
                "再開できる実行の入口 {} は引数を持てない",
                self.entry
            )));
        }
        // 契約（`requires`・`ensures`）は入口の関数の入りと終わりで実行されるが、再開できる実行は文の途中から
        // 入って枠を保ったまま止まるので、実行できない。黙って飛ばさず、契約を持つ入口を拒否する。
        if decl.requires.is_some() || decl.ensures.is_some() {
            return Err(entry_error(format!(
                "再開できる実行の入口 {} は契約（requires・ensures）を持てない",
                self.entry
            )));
        }
        if let Some(perms) = &self.opts.permissions {
            if let Err(m) = super::permission::check_entry(perms, &self.entry, &decl.effects) {
                return Err(RunError::Denied(m));
            }
        }
        let (program, info) = crate::lower::lower_session(&typed, &self.entry)
            .map_err(|e| RunError::Unsupported(e.0))?;
        if let Some(m) = program.client_use() {
            return Err(RunError::Unsupported(format!(
                "`std.web.client` は評価器で実行できない（{m}。ADR 0041）"
            )));
        }
        if let Some(m) = program.ui_use() {
            return Err(RunError::Unsupported(format!(
                "`std.ui` は評価器で実行できない（{m}。ADR 0040）"
            )));
        }
        // 入口の関数の通常の呼び出し（再帰）は、文ごとに止まる入口の本体と食い違うので拒否する。
        if let Some(m) = calls_entry(&program) {
            return Err(entry_error(format!(
                "再開できる実行の入口 {} は呼べない・値として使えない（{m}）",
                self.entry
            )));
        }
        let sigs = statement_sources(src, &decl.body);
        Ok((program, info, sigs))
    }

    /// 前に完了した最上位の `let` が、新しく下ろした入口の関数でも同じ局所・同じ名前・同じ型の形であることを確かめる。
    fn check_prefix(&self, p: &Program, info: &SessionInfo) -> Result<(), RunError> {
        if info.marks.len() < self.done {
            return Err(entry_error(format!(
                "文の数が減った（完了済み {}、今回 {}）。完了した文は変えられない",
                self.done,
                info.marks.len()
            )));
        }
        let func = &p.funcs[p.entry];
        for c in &self.lets {
            let ok = info.lets.iter().any(|l| l.local == c.local)
                && func
                    .locals
                    .get(c.local)
                    .is_some_and(|l| l.name == c.name && ty_shape(&l.ty, &p.types) == c.shape);
            if !ok {
                return Err(entry_error(format!(
                    "完了した `let {}` の局所が変わった（完了した文は変えられない）",
                    c.name
                )));
            }
        }
        Ok(())
    }

    /// 停止した文が（一部でも）移動した `let` の値を、これから実行する文（完了済みより後）が使わないことを確かめる。
    /// 局所の使用は、各ブロックの `Place { base: N, .. }` の出現で見る（演算数・右辺・終端のどれでも同じ形で出る）。
    /// 局所全体への代入は、最上位の文として置かれたもの（`a = ...;`。`SessionInfo.reinit`）だけを再初期化と見なし、
    /// その文の後から使える。分岐の中の代入は実行されないことがあるので、使用として拒否する。
    fn check_moved(&self, p: &Program, info: &SessionInfo) -> Result<(), RunError> {
        use crate::ir::Stmt;
        if self.moved.is_empty() {
            return Ok(());
        }
        let func = &p.funcs[p.entry];
        let mut live: Vec<&(usize, String)> = self.moved.iter().collect();
        let hit = |live: &[&(usize, String)], text: &str| {
            live.iter()
                .find(|(local, _)| text.contains(&format!("base: {local},")))
                .map(|(_, name)| name.clone())
        };
        for s in self.done..info.marks.len() {
            let end = info.marks.get(s + 1).copied().unwrap_or(func.blocks.len());
            let reinit: Vec<usize> = info
                .reinit
                .iter()
                .filter(|r| r.stmt == s)
                .map(|r| r.local)
                .collect();
            let mut bad = None;
            'blocks: for b in &func.blocks[info.marks[s]..end] {
                for st in &b.stmts {
                    bad = match st {
                        Stmt::Assign(place, rv) => {
                            let skip = place.proj.is_empty() && reinit.contains(&place.base);
                            hit(&live, &format!("{rv:?}")).or_else(|| {
                                (!skip).then(|| hit(&live, &format!("{place:?}"))).flatten()
                            })
                        }
                        st => hit(&live, &format!("{st:?}")),
                    };
                    if bad.is_some() {
                        break 'blocks;
                    }
                }
                bad = hit(&live, &format!("{:?}", b.term));
                if bad.is_some() {
                    break;
                }
            }
            if let Some(name) = bad {
                return Err(entry_error(format!(
                    "`{name}` は停止した文で移動済み（移動した値は以降の入力で使えない。ADR 0097 決定 2）"
                )));
            }
            live.retain(|(local, _)| !reinit.contains(local));
            if live.is_empty() {
                break;
            }
        }
        Ok(())
    }

    fn step(&mut self, src: &str, candidate: Option<Box<Candidate>>) -> StepOutcome {
        let (parsed, release, display) = match candidate {
            Some(c) => (Some(c.file), c.release, c.display),
            None => (None, vec![], false),
        };
        if let Some(why) = &self.ended {
            return self.fail(entry_error(format!("セッションは続けられない: {why}")));
        }
        let (newp, info, sigs) = match self.lower(src, parsed) {
            Ok(x) => x,
            Err(e) => return self.fail(e),
        };
        if let Err(e) = self.check_prefix(&newp, &info) {
            return self.fail(e);
        }
        // 完了した文の内容も変えられない（変えても再実行しないので、保持した値と全体の検査が食い違う）。
        if let Some(i) = (0..self.done).find(|&i| sigs.get(i) != self.sigs.get(i)) {
            return self.fail(entry_error(format!(
                "完了した {} 文目が変わった（完了した文は変えられない）",
                i + 1
            )));
        }
        if let Err(e) = self.check_moved(&newp, &info) {
            return self.fail(e);
        }
        // 追記（既存の番号は変えない）。
        let entry = match &mut self.program {
            None => {
                let e = newp.entry;
                self.program = Some(newp);
                e
            }
            Some(p) => {
                let old = p.entry;
                p.append_over(newp, Some(old)).entry
            }
        };
        let program = self.program.take().expect("プログラムがある");
        let out = self.run_new(&program, entry, &info, &release, display);
        self.program = Some(program);
        self.sigs = sigs[..self.done.min(sigs.len())].to_vec();
        out
    }

    fn run_new(
        &mut self,
        program: &Program,
        entry: usize,
        info: &SessionInfo,
        release: &[String],
        display: bool,
    ) -> StepOutcome {
        let (base, budget) = (stack_addr(), self.opts.stack_bytes / 4 * 3);
        STACK_LIMIT.with(|c| c.set((base, budget)));
        DEEP.with(|d| d.set(false));
        TYPES.with(|t| *t.borrow_mut() = Rc::new(program.types.clone()));
        super::value::set_fd_types(&program.types);
        let carry = self.carry.take();
        // 評価器の借用はこの関数の中で閉じる。
        let opts: &Options = &self.opts;
        let mut m = M::build(program, opts, carry);
        let _chunks = ChunksScope::enter(&mut m.chunks);
        // 大域は、追記で増えた分だけ初期化する（既存の大域の値は引き継ぐ）。
        for g in program.globals.iter().skip(m.globals.len()) {
            let v = m.global_val(&g.ty, &g.init);
            m.globals.push(new_slot(v));
        }
        let mut ran = 0usize;
        let mut error = None;
        let n = info.marks.len();
        for i in self.done..n {
            m.session_keep = info
                .lets
                .iter()
                .filter(|l| l.stmt <= i)
                .map(|l| l.local)
                .collect();
            m.session_out.clear();
            let preset: Vec<(usize, Slot)> = self
                .kept
                .iter()
                .enumerate()
                .filter_map(|(id, s)| s.as_ref().map(|s| (id, Rc::clone(s))))
                .collect();
            let res = m.run_roots(entry, vec![vec![]], Some((info.marks[i], preset)));
            let outs = std::mem::take(&mut m.session_out);
            // 枠が巻き戻しで戻っていれば、残す局所はすべて取り出せている。
            let complete = outs.len() == m.session_keep.len();
            let committed_up_to = match &res {
                Ok(rs) if matches!(rs.first(), Some(Ok(_))) => i + 1,
                _ => i,
            };
            // 取り出した入れ物を持ち越す。停止した文の `let` は加えない。
            for (id, slot) in outs {
                let stmt = info.lets.iter().find(|l| l.local == id).map(|l| l.stmt);
                if stmt.is_some_and(|s| s < committed_up_to) {
                    if self.kept.len() <= id {
                        self.kept.resize(id + 1, None);
                    }
                    self.kept[id] = Some(slot);
                }
            }
            match res {
                Ok(mut rs) => match rs.remove(0) {
                    Ok(v) => {
                        drop(v);
                        ran += 1;
                    }
                    Err(stop) => {
                        error = Some(super::call::stop_to_run_error(stop));
                        break;
                    }
                },
                Err(Escape::Stop(stop)) => {
                    // プロセス全体の停止（スタックの枯渇・確保器の枠の中の停止）も、枠が巻き戻しで戻っていれば
                    // 通常の停止と同じく続けられる。枠が取り消しで失われた（局所を取り出せていない）ときだけ終える。
                    if !complete {
                        self.ended = Some(format!("{stop}"));
                    }
                    error = Some(super::call::stop_to_run_error(stop));
                    break;
                }
                Err(Escape::Exit(code)) => {
                    self.ended = Some(format!("終了コード {code} で明示終了した"));
                    error = Some(RunError::Exit(code));
                    break;
                }
            }
        }
        // 新しい文が成功したときだけ旧世代、または式の結果を破棄する。
        // 空の入れ物は枠に残し、以降も局所の番号を変えない。
        if ran > 0 && error.is_none() {
            for name in release {
                if let Some(l) = info
                    .lets
                    .iter()
                    .find(|l| program.funcs[entry].locals[l.local].name == *name)
                {
                    if let Some(slot) = &self.kept[l.local] {
                        let mut v = slot.borrow_mut();
                        if display {
                            m.out.push_str(&super::show_val(&program.types, &v, true));
                            m.out.push('\n');
                        }
                        *v = super::value::Val::Empty;
                    }
                }
            }
        }
        let output = std::mem::take(&mut m.out);
        if self.ended.is_some() {
            self.kept.clear();
            m.globals.clear();
            m.sch.clear_handles();
            m.reclaim_exit_chunks();
        }
        // 完了した文の `let` を、宣言の順に控える。
        let func = &program.funcs[entry];
        let new_done = self.done + ran;
        for l in info
            .lets
            .iter()
            .filter(|l| l.stmt >= self.done && l.stmt < new_done)
        {
            let ty = &func.locals[l.local];
            self.lets.push(Committed {
                local: l.local,
                name: ty.name.clone(),
                shape: ty_shape(&ty.ty, &program.types),
            });
        }
        self.done = new_done;
        // 移動済みの控え: 値の一部でも空（移動済み）の完了した `let`。停止した文の移動は次の入力の全体の検査に
        // 記録がないので、停止したときに控える。完了した文の移動は全体の検査が知っているので、停止のない
        // 実行では、前から残っているもののうち今も空のものだけを持ち越す（再初期化で値が入れば外れる）。
        let has_empty = |kept: &Vec<Option<Slot>>, id: usize| {
            kept.get(id)
                .and_then(Option::as_ref)
                .is_some_and(|s| val_has_empty(&s.borrow()))
        };
        let mut moved: Vec<(usize, String)> = std::mem::take(&mut self.moved)
            .into_iter()
            .filter(|(id, _)| has_empty(&self.kept, *id))
            .collect();
        if error.is_some() {
            for c in &self.lets {
                if has_empty(&self.kept, c.local) && !moved.iter().any(|(id, _)| *id == c.local) {
                    moved.push((c.local, c.name.clone()));
                }
            }
        }
        self.moved = moved;
        drop(_chunks);
        self.carry = Some(m.into_carry());

        StepOutcome {
            done: self.done,
            ran,
            output,
            drops: Self::drain_drops(),
            error,
        }
    }

    fn finish(&mut self) -> FinishOutcome {
        let Some(program) = self.program.take() else {
            return FinishOutcome {
                output: String::new(),
                drops: vec![],
            };
        };
        TYPES.with(|t| *t.borrow_mut() = Rc::new(program.types.clone()));
        super::value::set_fd_types(&program.types);
        let carry = self.carry.take();
        let opts: &Options = &self.opts;
        let mut m = M::build(&program, opts, carry);
        let chunks = ChunksScope::enter(&mut m.chunks);
        // 最上位の `let` を宣言の逆順に破棄する（一括の実行の関数の終わりの破棄と同じ並び）。
        for c in self.lets.iter().rev() {
            if let Some(Some(slot)) = self.kept.get_mut(c.local).map(Option::take) {
                let old = std::mem::replace(&mut *slot.borrow_mut(), super::value::Val::Empty);
                drop(old);
                drop(slot);
            }
        }
        self.kept.clear();
        let output = std::mem::take(&mut m.out);
        m.globals.clear();
        m.sch.clear_handles();
        drop(chunks);
        drop(m);
        FinishOutcome {
            output,
            drops: Self::drain_drops(),
        }
    }
}
