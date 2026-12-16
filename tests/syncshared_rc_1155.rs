//! #1155: `SyncShared`・`Atomic` の写しと破棄を複数ワーカーで競わせても、参照の数が壊れない。
//!
//! 参照の数を原子的でなく増減していたため、ワーカー 4 で数が狂い、塊の漏れ（`sigil_blocks` が 0 でない）、
//! 二重解放の停止（終了コード 70）、早すぎる解放の後の読み出し（`pg_pool_499` の SIGSEGV）が起きた。
mod common;
use common::native::{scratch, try_build};
use std::process::Command;

const SOURCE: &str = r#"module app.main
  targets server
  trust none
fn churn(s: &SyncShared<Lock<Int>>, a: &Atomic<Int>, n: Int) -> Int
  intent "共有の持ち手を写しては捨てる"
  requires none
  ensures none
  effects none
{
  let mut i = 0;
  while i < n { let c = s.clone(); let d = a.clone(); i = i + 1; }
  return 1;
}
pub fn main(n: Int) -> Int
  intent "複数ワーカーで SyncShared と Atomic の写しと破棄を競わせ、最後に中身を使う"
  requires none
  ensures none
  effects task.spawn, task.suspend, task.share
{
  let shared = SyncShared.new(Lock.new(7));
  let counter = Atomic.new(5);
  let total = task.scope(|scope| {
    let s0 = shared.clone();
    let a0 = counter.clone();
    let h0 = scope.spawn(move || { return churn(&s0, &a0, n); });
    let s1 = shared.clone();
    let a1 = counter.clone();
    let h1 = scope.spawn(move || { return churn(&s1, &a1, n); });
    let s2 = shared.clone();
    let a2 = counter.clone();
    let h2 = scope.spawn(move || { return churn(&s2, &a2, n); });
    let s3 = shared.clone();
    let a3 = counter.clone();
    let h3 = scope.spawn(move || { return churn(&s3, &a3, n); });
    let s4 = shared.clone();
    let a4 = counter.clone();
    let h4 = scope.spawn(move || { return churn(&s4, &a4, n); });
    let s5 = shared.clone();
    let a5 = counter.clone();
    let h5 = scope.spawn(move || { return churn(&s5, &a5, n); });
    let s6 = shared.clone();
    let a6 = counter.clone();
    let h6 = scope.spawn(move || { return churn(&s6, &a6, n); });
    let s7 = shared.clone();
    let a7 = counter.clone();
    let h7 = scope.spawn(move || { return churn(&s7, &a7, n); });
    return h0.join() + h1.join() + h2.join() + h3.join() + h4.join() + h5.join() + h6.join() + h7.join();
  });
  if total != 8 { return 10; }
  if counter.load() != 5 { return 11; }
  let r = shared.borrow();
  match r.acquire() { Ok(g) => { return 0; } Err(e) => { return 12; } }
}
"#;

#[test]
fn sync_shared_and_atomic_clones_race_across_four_workers() {
    let dir = scratch("syncshared-rc-1155");
    let exe = dir.join("churn");
    try_build(&[SOURCE], "main", &exe, false).unwrap();
    // 修正前はワーカー 4 の 6 回中 6 回で漏れか終了コード 70 になった（同じ回数・同じ数のタスク）。
    for run in 0..4 {
        let out = Command::new(&exe)
            .env("SIGIL_WORKERS", "4")
            .env("SIGIL_RT_LIVE", "1")
            .arg("100000")
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            out.status.success(),
            "run={run}: status={} stderr={stderr}",
            out.status
        );
        assert_eq!(
            String::from_utf8_lossy(&out.stdout).trim(),
            "0",
            "run={run}"
        );
        assert!(
            stderr.contains("live: sigil_blocks=0"),
            "run={run}: stderr={stderr}"
        );
    }
    std::fs::remove_dir_all(dir).unwrap();
}
