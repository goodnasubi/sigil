//! 再開できる実行（ADR 0097 決定 7、Issue #1124）。
//!
//! 入口の関数（既定は `main`）の本体を「伸びていく文の並び」として扱い、**新しい文だけを実行**して、最上位の
//! `let` の値を次の入力へ持ち越す。評価器の単体の道具で、`sigil repl` の入力処理からは使わない（P3-2c が使う）。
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

enum Req {
    Step(String),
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
        let (tx, wrx) = channel::<Req>();
        let (wtx, rx) = channel::<Reply>();
        let entry = entry.to_string();
        let stack = opts.stack_bytes;
        let worker = std::thread::Builder::new()
            .stack_size(stack)
            .spawn(move || {
                let mut st = State::new(opts, entry);
                while let Ok(req) = wrx.recv() {
                    let reply = match req {
                        Req::Step(src) => Reply::Step(Box::new(st.step(&src))),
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
        match self.call(Req::Step(src.to_string())) {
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

fn entry_error(m: impl Into<String>) -> RunError {
    RunError::Entry(m.into())
}

impl State {
    fn new(opts: Options, entry: String) -> State {
        let (base, budget) = (stack_addr(), opts.stack_bytes / 4 * 3);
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
    fn lower(&self, src: &str) -> Result<(Program, SessionInfo), RunError> {
        let copts = crate::exec::check_options(&self.opts);
        let file = crate::project::link_sources(&[src], &copts)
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
        Ok((program, info))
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

    /// 停止した文が移動した `let` の値を、これから実行する文（完了済みより後）が使わないことを確かめる。
    /// 局所の使用は、各ブロックの `Place { base: N, .. }` の出現で見る（演算数・右辺・終端のどれでも同じ形で出る）。
    fn check_moved(&self, p: &Program, info: &SessionInfo) -> Result<(), RunError> {
        use crate::ir::Stmt;
        if self.moved.is_empty() {
            return Ok(());
        }
        let Some(&from) = info.marks.get(self.done) else {
            return Ok(());
        };
        let func = &p.funcs[p.entry];
        // 局所の使用は、`Place { base: N, .. }` の出現で見る（演算数・右辺・終端のどれでも同じ形で出る）。
        // 局所全体への代入（`a = ...`）は再初期化なので、その後は使える。代入の右辺は代入より先に見る。
        let mut live: Vec<&(usize, String)> = self.moved.iter().collect();
        let hit = |live: &[&(usize, String)], text: &str| {
            live.iter()
                .find(|(local, _)| text.contains(&format!("base: {local},")))
                .map(|(_, name)| name.clone())
        };
        let mut bad = None;
        'blocks: for b in &func.blocks[from..] {
            for s in &b.stmts {
                match s {
                    Stmt::Assign(place, rv) => {
                        bad = hit(&live, &format!("{rv:?}"));
                        if bad.is_none() && !place.proj.is_empty() {
                            bad = hit(&live, &format!("{place:?}"));
                        }
                        if bad.is_some() {
                            break 'blocks;
                        }
                        if place.proj.is_empty() {
                            live.retain(|(local, _)| *local != place.base);
                        }
                    }
                    s => {
                        bad = hit(&live, &format!("{s:?}"));
                        if bad.is_some() {
                            break 'blocks;
                        }
                    }
                }
            }
            bad = hit(&live, &format!("{:?}", b.term));
            if bad.is_some() {
                break;
            }
        }
        match bad {
            Some(name) => Err(entry_error(format!(
                "`{name}` は停止した文で移動済み（移動した値は以降の入力で使えない。ADR 0097 決定 2）"
            ))),
            None => Ok(()),
        }
    }

    fn step(&mut self, src: &str) -> StepOutcome {
        if let Some(why) = &self.ended {
            return self.fail(entry_error(format!("セッションは続けられない: {why}")));
        }
        let (newp, info) = match self.lower(src) {
            Ok(x) => x,
            Err(e) => return self.fail(e),
        };
        if let Err(e) = self.check_prefix(&newp, &info) {
            return self.fail(e);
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
            Some(p) => p.append(newp).entry,
        };
        let program = self.program.take().expect("プログラムがある");
        let out = self.run_new(&program, entry, &info);
        self.program = Some(program);
        out
    }

    fn run_new(&mut self, program: &Program, entry: usize, info: &SessionInfo) -> StepOutcome {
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
        // 直近に実行した文の前に、値が入っていた持ち越しの局所（停止した文が移動したものを知るため）。
        let mut nonempty_before: Vec<usize> = vec![];
        let n = info.marks.len();
        for i in self.done..n {
            m.session_keep = info
                .lets
                .iter()
                .filter(|l| l.stmt <= i)
                .map(|l| l.local)
                .collect();
            m.session_out.clear();
            nonempty_before = self
                .kept
                .iter()
                .enumerate()
                .filter(|(_, s)| {
                    s.as_ref()
                        .is_some_and(|s| !matches!(&*s.borrow(), super::value::Val::Empty))
                })
                .map(|(id, _)| id)
                .collect();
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
                        error = Some(RunError::Stop(stop));
                        break;
                    }
                },
                Err(Escape::Stop(stop)) => {
                    // プロセス全体の停止（スタックの枯渇・確保器の枠の中の停止）も、枠が巻き戻しで戻っていれば
                    // 通常の停止と同じく続けられる。枠が取り消しで失われた（局所を取り出せていない）ときだけ終える。
                    if !complete {
                        self.ended = Some(format!("{stop}"));
                    }
                    error = Some(RunError::Stop(stop));
                    break;
                }
                Err(Escape::Exit(code)) => {
                    self.ended = Some(format!("終了コード {code} で明示終了した"));
                    error = Some(RunError::Exit(code));
                    break;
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
        // 移動済みの控え: 前から残るもののうち今も空のもの、と、停止した文が移動したもの
        // （停止した文の前は値が入っていて、今は空）。完了した文の移動は、次の入力の全体の検査が知っている。
        let is_empty = |kept: &Vec<Option<Slot>>, id: usize| {
            kept.get(id)
                .and_then(Option::as_ref)
                .is_some_and(|s| matches!(&*s.borrow(), super::value::Val::Empty))
        };
        let mut moved: Vec<(usize, String)> = std::mem::take(&mut self.moved)
            .into_iter()
            .filter(|(id, _)| is_empty(&self.kept, *id))
            .collect();
        if error.is_some() {
            for c in &self.lets {
                if nonempty_before.contains(&c.local)
                    && is_empty(&self.kept, c.local)
                    && !moved.iter().any(|(id, _)| *id == c.local)
                {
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
