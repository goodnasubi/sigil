//! 評価器専用の spawn プリミティブと、起こした子の記録（ADR 0089 決定 1・5）。
//!
//! `std.os.process` は、評価器の上では擬似 syscall `SYS_SIGIL_SPAWN` で子を起こす（ネイティブは同じ手順を Sigil で書いた経路を使う。
//! 評価器の `check_syscall` が許す番号は、探査用の `SYS_SIGIL_SPAWN_PROBE` と本体だけ）。`fork` から `execve` までの子の経路は、
//! 確保・ロック・パニックを含まず、`issue_syscall`（インラインの `syscall` 命令）だけを使う。
//!
//! 起こした子の pid と、その標準出力・標準エラーの読み取り fd は、ここで記録する。`wait4`・`kill`・`poll`・`close` の許可表の検証は、
//! この記録にあるものだけを通す。回収（`wait4` が pid を返すか `ECHILD`）で pid を、`close` の成功か `EINTR` で fd を、記録から消す。

use super::call::issue_syscall;
use std::sync::Mutex;

/// 子を起こす擬似 syscall の番号（Linux の番号と衝突しない値）。
pub(super) const SYS_SIGIL_SPAWN: i64 = 0x7001;
/// 環境変数を読む擬似 syscall（評価器の `env` は組み込みで `ENVP` を持たないため。ADR 0089）。
pub(super) const SYS_SIGIL_GETENV: i64 = 0x7002;
/// 評価器の専用経路があるか調べる擬似 syscall（評価器は 0 を返す。ネイティブのカーネルは `-ENOSYS`）。
pub(super) const SYS_SIGIL_SPAWN_PROBE: i64 = 0x7000;

const SYS_READ: i64 = 0;
const SYS_WRITE: i64 = 1;
const SYS_CLOSE: i64 = 3;
const SYS_FCNTL: i64 = 72;
const SYS_FORK: i64 = 57;
const SYS_EXECVE: i64 = 59;
const SYS_WAIT4: i64 = 61;
const SYS_CHDIR: i64 = 80;
const SYS_SETPGID: i64 = 109;
const SYS_EXIT_GROUP: i64 = 231;
const SYS_OPENAT: i64 = 257;
const SYS_DUP3: i64 = 292;
const SYS_PIPE2: i64 = 293;
const SYS_CLOSE_RANGE: i64 = 436;
const O_CLOEXEC: i64 = 0o2000000;
const F_DUPFD_CLOEXEC: i64 = 1030;
const AT_FDCWD: i64 = -100;
const CLOSE_RANGE_CLOEXEC: i64 = 4;
const EINTR: i64 = 4;
const ECHILD: i64 = 10;

#[derive(Default)]
struct Table {
    pids: Vec<i64>,
    fds: Vec<i64>,
}

static TABLE: Mutex<Table> = Mutex::new(Table {
    pids: Vec::new(),
    fds: Vec::new(),
});

fn table() -> std::sync::MutexGuard<'static, Table> {
    TABLE.lock().unwrap_or_else(|e| e.into_inner())
}

pub(super) fn is_child(pid: i64) -> bool {
    table().pids.contains(&pid)
}

pub(super) fn owns_fd(fd: i64) -> bool {
    table().fds.contains(&fd)
}

/// 許可表を通った後の、発行結果に応じた記録の更新（`wait4` が pid を返した、`close` が成功した）。
pub(super) fn after(n: i64, a: [i64; 6], ret: i64) {
    // 回収した（pid が返った）か、回収できる子がもういない（`ECHILD`）。`close` は成功か `EINTR`（Linux では fd は閉じている）。
    if n == SYS_WAIT4 && ((ret > 0 && ret == a[0]) || ret == -ECHILD) {
        table().pids.retain(|&p| p != a[0]);
    } else if n == SYS_CLOSE && (ret == 0 || ret == -EINTR) {
        table().fds.retain(|&f| f != a[0]);
    }
}

/// fd を 3 以上の番号へ移す（`F_DUPFD_CLOEXEC`、元は閉じる）。失敗は `-errno`。
fn high(fd: i64) -> i64 {
    let r = issue_syscall(SYS_FCNTL, [fd, F_DUPFD_CLOEXEC, 3, 0, 0, 0]);
    issue_syscall(SYS_CLOSE, [fd, 0, 0, 0, 0, 0]);
    r
}

fn close_all(fds: &[i64]) {
    for &fd in fds {
        if fd >= 0 {
            issue_syscall(SYS_CLOSE, [fd, 0, 0, 0, 0, 0]);
        }
    }
}

/// `plan` は 5 語: program, argv, envp, cwd, out（out は 4 語: pid, 標準出力の読み取り fd, 標準エラーの読み取り fd, 失敗の段）。
/// 成功は 0。失敗は `-errno`（失敗の段を out[3] に書く。1 パイプ・2 /dev/null・3 fork・10+子の段（1 setpgid・2 dup3・3 close_range・4 chdir・5 execve））。
/// 検証済みの入力だけが来る（`check_syscall`）。
pub(super) fn spawn(plan: usize) -> i64 {
    let w = |i: usize| unsafe { *((plan + i * 8) as *const i64) };
    let (program, argv, envp, cwd, out) = (w(0), w(1), w(2), w(3), w(4));
    let set_out = |i: i64, v: i64| unsafe { *((out + i * 8) as *mut i64) = v };
    set_out(3, 0);
    // パイプ 3 本と /dev/null。作ったものは、どの失敗でも閉じてから返す。
    let mut p = [[-1i32; 2]; 3];
    for i in 0..3 {
        let r = issue_syscall(SYS_PIPE2, [p[i].as_mut_ptr() as i64, O_CLOEXEC, 0, 0, 0, 0]);
        if r < 0 {
            for q in &p[..i] {
                close_all(&[q[0] as i64, q[1] as i64]);
            }
            set_out(3, 1);
            return r;
        }
    }
    let null_path = b"/dev/null\0";
    let nul = issue_syscall(
        SYS_OPENAT,
        [AT_FDCWD, null_path.as_ptr() as i64, O_CLOEXEC, 0, 0, 0],
    );
    let mut fds = [0i64; 7];
    for (i, f) in fds.iter_mut().enumerate().take(6) {
        *f = p[i / 2][i % 2] as i64;
    }
    fds[6] = nul;
    if nul < 0 {
        close_all(&fds[..6]);
        set_out(3, 2);
        return nul;
    }
    // 3 以上へ移す。
    let mut moved = [0i64; 7];
    for i in 0..7 {
        let r = high(fds[i]);
        if r < 0 {
            close_all(&moved[..i]);
            close_all(&fds[i + 1..]);
            set_out(3, 1);
            return r;
        }
        moved[i] = r;
    }
    let [out_r, out_w, err_r, err_w, ep_r, ep_w, devnull] = moved;
    let pid = issue_syscall(SYS_FORK, [0; 6]);
    if pid == 0 {
        // 子。確保・ロック・パニックを含まない。失敗は errno と段を誤りパイプへ書き、`exit_group` で終わる（戻らない）。
        let mut msg = [0i64; 2];
        macro_rules! fail {
            ($stage:expr, $r:expr) => {{
                msg[0] = $stage;
                msg[1] = -$r;
                issue_syscall(SYS_WRITE, [ep_w, msg.as_ptr() as i64, 16, 0, 0, 0]);
                loop {
                    issue_syscall(SYS_EXIT_GROUP, [127, 0, 0, 0, 0, 0]);
                }
            }};
        }
        let r = issue_syscall(SYS_SETPGID, [0, 0, 0, 0, 0, 0]);
        if r < 0 {
            fail!(1, r);
        }
        for (old, new) in [(out_w, 1), (err_w, 2), (devnull, 0)] {
            let r = issue_syscall(SYS_DUP3, [old, new, 0, 0, 0, 0]);
            if r < 0 {
                fail!(2, r);
            }
        }
        let r = issue_syscall(
            SYS_CLOSE_RANGE,
            [3, u32::MAX as i64, CLOSE_RANGE_CLOEXEC, 0, 0, 0],
        );
        if r < 0 {
            fail!(3, r);
        }
        let r = issue_syscall(SYS_CHDIR, [cwd, 0, 0, 0, 0, 0]);
        if r < 0 {
            fail!(4, r);
        }
        let r = issue_syscall(SYS_EXECVE, [program, argv, envp, 0, 0, 0]);
        fail!(5, r);
    }
    if pid < 0 {
        close_all(&moved);
        set_out(3, 3);
        return pid;
    }
    // 親。二重の setpgid（子が成功していれば失敗は無視）。使わない端を閉じ、誤りパイプを EOF か 1 件読む。
    issue_syscall(SYS_SETPGID, [pid, pid, 0, 0, 0, 0]);
    close_all(&[out_w, err_w, devnull, ep_w]);
    let mut msg = [0i64; 2];
    let n = loop {
        let n = issue_syscall(SYS_READ, [ep_r, msg.as_mut_ptr() as i64, 16, 0, 0, 0]);
        if n != -EINTR {
            break n;
        }
    };
    close_all(&[ep_r]);
    if n == 0 {
        {
            let mut t = table();
            t.pids.push(pid);
            t.fds.push(out_r);
            t.fds.push(err_r);
        }
        set_out(0, pid);
        set_out(1, out_r);
        set_out(2, err_r);
        return 0;
    }
    // 起動に失敗した（子は自分で終わる）。回収して、読み取り端も閉じる。
    loop {
        let mut st = 0i32;
        let r = issue_syscall(SYS_WAIT4, [pid, &mut st as *mut i32 as i64, 0, 0, 0, 0]);
        if r != -EINTR {
            break;
        }
    }
    close_all(&[out_r, err_r]);
    set_out(3, 10 + if n == 16 { msg[0] } else { 0 });
    if n == 16 {
        -msg[1].max(1)
    } else {
        -5 // EIO（誤りパイプが壊れた）
    }
}
