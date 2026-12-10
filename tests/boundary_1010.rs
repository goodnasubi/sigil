//! Issue #1010。コンパイラ側の境界検査（`--root` の外へのリンク・`use` の到達・検査と読みの間の差し替え）。
//! H4a のサーバー（PR #1009）は、許可ディレクトリを `--root` にして `sigil spec --json` を起こす。サーバー側の
//! 検査（`file_status`）と読みの間の競合は、コンパイラ自身が「開いたファイルで実体を確かめる」（ADR 0021 2-2b）ことで
//! 防がれていることを、ここで固定する。外のファイルの中身（`OUTSIDE_SECRET`）はどの出力にも現れない。

#![cfg(unix)]

use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::Command;

const SECRET: &str = "OUTSIDE_SECRET";

fn module(name: &str, intent: &str) -> String {
    format!(
        "module {name}\ntargets bare\ntrust none\n\npub fn f() -> Int\n  intent \"{intent}\"\n  requires none\n  ensures none\n  effects none\n{{\n  return 1;\n}}\n"
    )
}

struct Fx {
    base: PathBuf,
    root: PathBuf,
    outside: PathBuf,
}

fn fx(tag: &str) -> Fx {
    let base =
        std::env::temp_dir().join(format!("sigil_boundary_1010_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("root");
    let outside = base.join("outside");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("o.sigil"), module("o", SECRET)).unwrap();
    std::fs::write(root.join("a.sigil"), module("a", "inside")).unwrap();
    Fx {
        base,
        root,
        outside,
    }
}

fn sigil(root: &Path, args: &[&str]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_sigil"))
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.success(), text)
}

#[test]
fn links_and_dotdot_to_outside_are_rejected_without_leaking() {
    let f = fx("links");
    symlink(f.outside.join("o.sigil"), f.root.join("o.sigil")).unwrap(); // 最終成分のリンク
    symlink(&f.outside, f.root.join("outd")).unwrap(); // ディレクトリのリンク
    for entry in [
        "o.sigil",
        "outd/o.sigil",
        "../outside/o.sigil",
        "outd/../outside/o.sigil",
    ] {
        for cmd in ["spec", "check"] {
            let (ok, text) = sigil(&f.root, &[cmd, "--root", ".", entry]);
            assert!(!ok, "{cmd} {entry} must fail: {text}");
            assert!(!text.contains(SECRET), "{cmd} {entry} leaked: {text}");
        }
        let (ok, text) = sigil(&f.root, &["spec", "--json", "--root", ".", entry]);
        assert!(!ok && !text.contains(SECRET), "spec --json {entry}: {text}");
    }
    // 内側のファイルは通る
    let (ok, text) = sigil(&f.root, &["spec", "--json", "--root", ".", "a.sigil"]);
    assert!(ok && text.contains("\"inside\""), "{text}");
    let _ = std::fs::remove_dir_all(&f.base);
}

/// `use` の到達範囲: `check`・`run` は `use` の先を同じ根の検査つきで読み、根の外へのリンクを拒否する。
/// `spec` は入口のファイルだけを読み、`use` の先を読まない（外のリンクがあっても外の中身は出ない）。
#[test]
fn imports_follow_the_same_boundary_and_spec_does_not_read_them() {
    let f = fx("imports");
    symlink(f.outside.join("o.sigil"), f.root.join("o.sigil")).unwrap();
    std::fs::write(
        f.root.join("imp.sigil"),
        "module imp\ntargets bare\ntrust none\n\nuse o.f;\n\npub fn h() -> Int\n  intent \"外を使う\"\n  requires none\n  ensures none\n  effects none\n{\n  return f();\n}\n",
    )
    .unwrap();
    for args in [
        vec!["check", "--root", ".", "imp.sigil"],
        vec!["run", "--root", ".", "imp.sigil", "h"],
    ] {
        let (ok, text) = sigil(&f.root, &args);
        assert!(!ok, "{args:?} must fail: {text}");
        assert!(
            text.contains("symlink") && !text.contains(SECRET),
            "{args:?}: {text}"
        );
    }
    let (ok, text) = sigil(&f.root, &["spec", "--json", "--root", ".", "imp.sigil"]);
    assert!(ok, "spec reads the entry only: {text}");
    assert!(!text.contains(SECRET), "{text}");
    let _ = std::fs::remove_dir_all(&f.base);
}

#[test]
fn trust_base_list_link_to_outside_is_rejected() {
    let f = fx("trust");
    std::fs::write(f.outside.join("list"), format!("{SECRET}\nx.y\n")).unwrap();
    symlink(f.outside.join("list"), f.root.join("trust-base.list")).unwrap();
    let (ok, text) = sigil(&f.root, &["check", "--root", ".", "a.sigil"]);
    assert!(!ok, "{text}");
    assert!(
        text.contains("trust-base.list") && !text.contains(SECRET),
        "{text}"
    );
    let _ = std::fs::remove_dir_all(&f.base);
}

/// 検査と読みの間の差し替え（`load_with_hook` の `between` は、読んだあと・構文解析と実体の再確認の前に呼ばれる）。
#[test]
fn swapping_the_path_between_check_and_read_is_rejected() {
    // 統制: 差し替えなしなら通る
    let f = fx("race");
    std::fs::write(f.root.join("m.sigil"), module("m", "inside")).unwrap();
    assert!(sigil::modpath::load_with_hook(&f.root, &f.root.join("m.sigil"), &mut || {}).is_ok());

    // 1) 読んだあとに、パスを根の外へのリンクへ差し替える → 再確認で拒否
    let mut hook = || {
        std::fs::remove_file(f.root.join("m.sigil")).unwrap();
        symlink(f.outside.join("o.sigil"), f.root.join("m.sigil")).unwrap();
    };
    let r = sigil::modpath::load_with_hook(&f.root, &f.root.join("m.sigil"), &mut hook);
    assert!(
        r.is_err(),
        "swap to outside link after read must be rejected"
    );

    // 2) 根の内側同士の差し替え（開いたファイルと、再確認で解決した実体が別）→ 拒否
    std::fs::write(f.root.join("a1.sigil"), module("m", "first")).unwrap();
    std::fs::write(f.root.join("a2.sigil"), module("m", "second")).unwrap();
    let _ = std::fs::remove_file(f.root.join("m.sigil"));
    symlink(f.root.join("a1.sigil"), f.root.join("m.sigil")).unwrap();
    let mut flip = || {
        std::fs::remove_file(f.root.join("m.sigil")).unwrap();
        symlink(f.root.join("a2.sigil"), f.root.join("m.sigil")).unwrap();
    };
    match sigil::modpath::load_with_hook(&f.root, &f.root.join("m.sigil"), &mut flip) {
        Err(sigil::modpath::LoadError::Lang(e)) => {
            assert!(e.message.contains("変わった"), "{}", e.message)
        }
        other => panic!("expected the identity check to reject: {other:?}"),
    }
    let _ = std::fs::remove_dir_all(&f.base);
}

#[test]
fn spec_entry_read_is_bound_to_the_checked_file() {
    // `sigil spec` の入口の読み（`modpath::spec_source`）も、読んだ本文と確認した実体が同じファイルであること。
    let f = fx("spec_entry");
    std::fs::write(f.root.join("m.sigil"), module("m", "inside")).unwrap();
    let ok = sigil::modpath::spec_source(&f.root, &f.root.join("m.sigil"), &mut || {});
    assert!(ok.is_ok(), "control without a swap: {ok:?}");

    // 外のファイルへのリンクを、開く前から置く → 本文を返さず拒否
    std::fs::remove_file(f.root.join("m.sigil")).unwrap();
    symlink(f.outside.join("o.sigil"), f.root.join("m.sigil")).unwrap();
    let r = sigil::modpath::spec_source(&f.root, &f.root.join("m.sigil"), &mut || {});
    assert!(
        r.is_err(),
        "a link to outside must not return a body: {r:?}"
    );

    // 読んだあとに外へのリンクへ差し替える → 拒否（外の本文は返らない）
    std::fs::remove_file(f.root.join("m.sigil")).unwrap();
    std::fs::write(f.root.join("m.sigil"), module("m", "inside")).unwrap();
    let mut swap = || {
        std::fs::remove_file(f.root.join("m.sigil")).unwrap();
        symlink(f.outside.join("o.sigil"), f.root.join("m.sigil")).unwrap();
    };
    let r = sigil::modpath::spec_source(&f.root, &f.root.join("m.sigil"), &mut swap);
    assert!(r.is_err(), "swap after read must be rejected: {r:?}");
    let _ = std::fs::remove_dir_all(&f.base);
}

#[test]
fn spec_never_returns_outside_content_while_the_path_flips() {
    // 反例（PR #1012 レビュー）: 入口のパスを「外のファイルへのリンク」と「根の中の通常ファイル」に切り替え続けながら
    // `sigil spec --json` を何度も起こしても、出力に外の内容（OUTSIDE_SECRET）が現れない。
    let f = fx("flip");
    std::fs::write(f.outside.join("a.sigil"), module("a", SECRET)).unwrap();
    let real = f.root.join("real.sigil");
    std::fs::write(&real, module("a", "inside")).unwrap();
    let entry = f.root.join("a.sigil");
    let _ = std::fs::remove_file(&entry);
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let flipper = {
        let stop = stop.clone();
        let root = f.root.clone();
        let outside = f.outside.join("a.sigil");
        let real = real.clone();
        std::thread::spawn(move || {
            let mut n = 0u64;
            while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                // rename は原子的なので、パスは常にどちらかを指す
                let tmp = root.join("tmp_link");
                let _ = std::fs::remove_file(&tmp);
                let target = if n.is_multiple_of(2) { &outside } else { &real };
                symlink(target, &tmp).unwrap();
                let _ = std::fs::rename(&tmp, root.join("a.sigil"));
                n += 1;
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
        })
    };
    std::thread::sleep(std::time::Duration::from_millis(50));
    let mut leaked = 0;
    let mut passed = 0;
    for _ in 0..120 {
        let (ok, text) = sigil(&f.root, &["spec", "--json", "--root", ".", "a.sigil"]);
        if text.contains(SECRET) {
            leaked += 1;
        }
        if ok {
            passed += 1;
        }
    }
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    flipper.join().unwrap();
    assert_eq!(leaked, 0, "outside content leaked {leaked} times");
    // 内側を指している間は読める（締めすぎない）。切り替えの最中に一度も通らないことは考えにくいが、保証はしない
    eprintln!("flip: passed={passed}/120");
    let _ = std::fs::remove_dir_all(&f.base);
}

#[test]
fn trust_base_list_keeps_legitimate_shapes() {
    // 締めすぎの回帰: 無い・宙ぶらりんのリンクは「一覧なし」、根の中の実体へのリンクは読める。
    // 内容が読まれたかは、未知のモジュール名を書いた一覧で `check` の結果が変わるかではなく、拒否の有無（読めない誤りが出ないこと）で見る。
    let f = fx("tb_ok");
    let (ok, text) = sigil(&f.root, &["check", "--root", ".", "a.sigil"]);
    assert!(ok, "no list: {text}");
    symlink(f.root.join("nowhere.list"), f.root.join("trust-base.list")).unwrap();
    let (ok, text) = sigil(&f.root, &["check", "--root", ".", "a.sigil"]);
    assert!(ok, "dangling link is treated as absent: {text}");
    std::fs::remove_file(f.root.join("trust-base.list")).unwrap();
    std::fs::write(f.root.join("real.list"), "# comment\n").unwrap();
    symlink(f.root.join("real.list"), f.root.join("trust-base.list")).unwrap();
    let (ok, text) = sigil(&f.root, &["check", "--root", ".", "a.sigil"]);
    assert!(ok, "link to a file inside the root is readable: {text}");
    let _ = std::fs::remove_dir_all(&f.base);
}
