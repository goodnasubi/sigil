//! 埋め込み標準モジュールの検査結果の再利用（ADR 0098 決定 2 の案 B、段 R1）。
//!
//! 再利用するのは、埋め込みモジュールの構文解析・検査・名前の解決を終えた結果（`Proj` の `mods`・`order`・`cands`・
//! `embedded`）だけ。利用者のモジュールの検査は毎回行う。入口の `targets` との照合も、検査結果ではなく入口ごとの判定なので
//! 毎回行う（`embedded.rs`）。
//!
//! 再利用してよい理由（ADR 0098 決定 2 の前提。確かめた根拠は Issue #1194 と `tests/std_check_reuse_1194.rs`）:
//! 埋め込みモジュールの検査は、レジストリの原文・`Options`・検査器だけを入力とし、利用者のモジュールを読まない。
//! `visit_embedded_roots` は入口の `visit` より前に呼ばれ、そのとき `Proj` には埋め込みモジュールしか入っていない。
//!
//! 鍵（検査が読む入力すべて）:
//! - 検査器の版（`CARGO_PKG_VERSION`）。
//! - `Options` の全欄（`EffectTable`・`primitives`・`copy_override`・`trust_base`・`raw_ops`・`embedded_extra`・
//!   `embedded_roots`）。暗黙に結ぶ根の一覧は `Options` から決まる（`implicit_roots`）。`Debug` の全文を鍵にするので、
//!   欄が増えて `Debug` に出れば自動で鍵に入る（一致の判定は文字列の全文で、ハッシュの衝突は起きない）。
//! - レジストリ（`stdlib::embedded::EMBEDDED`）の全モジュールの名前と原文のダイジェスト。
//!
//! `--root`・`--allow` は、埋め込みモジュールの検査では読まれない（`--root` は利用者のファイルの探索だけ、`--allow` は
//! 実行の許可で検査には届かない）。鍵に入れないものとその理由は、この一覧に載せたものの補集合として、試験
//! （`tests/std_check_reuse_1194.rs`）で、鍵の各要素を変えると再検査されることを 1 つずつ確かめる。
//!
//! 再利用は検査を省く方向ではない: 保存するのは、同じ鍵で検査をやり直した結果と区別がつかない出力（検査に通った結果）だけで、
//! 失敗は保存しない（失敗は毎回、検査し直して同じ診断を返す）。

use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::OnceLock;

use crate::ast::File;
use crate::effects::Options;
use crate::project::resolve::Cands;

/// 埋め込みモジュールの検査を終えた直後の `Proj` の状態（埋め込みモジュールの分だけ）。
#[derive(Clone)]
pub(super) struct StdSnapshot {
    pub(super) mods: HashMap<String, (PathBuf, File)>,
    pub(super) order: Vec<String>,
    pub(super) cands: HashMap<String, Cands>,
    pub(super) embedded: HashSet<String>,
}

/// 埋め込み標準モジュールの検査結果の置き場。対話実行のセッションが 1 つ持つ（プロセス全体の共有はしない）。
#[derive(Default)]
pub struct StdCheckCache {
    slot: Option<(String, StdSnapshot)>,
    hits: usize,
    misses: usize,
}

impl StdCheckCache {
    pub fn new() -> StdCheckCache {
        StdCheckCache::default()
    }

    /// 再利用した回数（試験用）。
    #[doc(hidden)]
    pub fn hits(&self) -> usize {
        self.hits
    }

    /// 再利用できず、検査し直した回数（試験用）。
    #[doc(hidden)]
    pub fn misses(&self) -> usize {
        self.misses
    }

    pub(super) fn get(&mut self, key: &str) -> Option<StdSnapshot> {
        match &self.slot {
            Some((k, snap)) if k == key => {
                self.hits += 1;
                Some(snap.clone())
            }
            _ => {
                self.misses += 1;
                None
            }
        }
    }

    pub(super) fn put(&mut self, key: String, snap: StdSnapshot) {
        self.slot = Some((key, snap));
    }
}

/// 鍵。上の説明の全要素を 1 つの文字列にする。
pub(super) fn key(opts: &Options) -> String {
    format!(
        "{}|{:016x}|{:?}",
        env!("CARGO_PKG_VERSION"),
        registry_digest(),
        opts
    )
}

/// レジストリの全モジュールの名前と原文のダイジェスト（プロセス内で不変なので 1 回だけ計算する）。
fn registry_digest() -> u64 {
    static DIGEST: OnceLock<u64> = OnceLock::new();
    *DIGEST.get_or_init(|| {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        for (name, src) in crate::stdlib::embedded::EMBEDDED {
            name.hash(&mut h);
            src.hash(&mut h);
        }
        h.finish()
    })
}
