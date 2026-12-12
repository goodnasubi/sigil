//! Python 束縛の共有ライブラリの入口（ADR 0099 決定 1）。専用スタックで公開した関数を呼ぶ。
use super::*;
use crate::codegen::STACK_REGION;
use cranelift_module::{DataId, FuncId};

impl Fx<'_, '_> {
    fn py_head(&mut self) -> Vec<Value> {
        let b = self.b.create_block();
        self.b.append_block_params_for_function_params(b);
        self.b.switch_to_block(b);
        self.b.block_params(b).to_vec()
    }

    /// `sigil_py_run(塊)` 専用スタックの上で動く。塊は `[番号, 要求の番地, 要求の長さ, 結果の配列]`。
    /// 番号が入口の個数未満なら、要求を `Bytes` にして呼び出し関数 `entries[番号]` を呼び、応答の `Bytes` を
    /// `結果[0]` に置く。個数ちょうどなら `要求の番地` の `Bytes` を解放する。
    /// 結果は `[値, 停止の状態（0 なら成功）, 停止の報告の番地, その長さ, 停止の種類]`。
    /// 大域は最初の 1 回だけ初期化する。
    pub(crate) fn py_run(&mut self, entries: &[usize], inited: DataId, kinds: DataId) {
        let ps = self.py_head();
        let blk = ps[0];
        let flag = self.data_addr(inited);
        let done = self.ld(flag, 0);
        let init = self.b.create_block();
        let go = self.b.create_block();
        self.b.ins().brif(done, go, NOARGS, init, NOARGS);
        self.b.switch_to_block(init);
        self.init_globals();
        let one = self.ic(1);
        self.st(one, flag, 0);
        self.b.ins().jump(go, NOARGS);
        self.b.switch_to_block(go);
        let k = self.ld(blk, 0);
        let a1 = self.ld(blk, 8);
        let a2 = self.ld(blk, 16);
        let out = self.ld(blk, 24);
        for (j, &e) in entries.iter().enumerate() {
            let hit = self.b.create_block();
            let next = self.b.create_block();
            let c = self.b.ins().icmp_imm_s(IntCC::Equal, k, j as i64);
            self.b.ins().brif(c, hit, NOARGS, next, NOARGS);
            self.b.switch_to_block(hit);
            let req = self.rt("bytes_from_raw", &[a1, a2]);
            let fr = self.cg.m.declare_func_in_func(self.cg.fids[e], self.b.func);
            let inst = self.b.ins().call(fr, &[req]);
            let r = self.b.inst_results(inst).to_vec();
            self.st(r[0], out, 0);
            self.st(r[1], out, 8);
            let stopped = self.b.create_block();
            let finished = self.b.create_block();
            self.b.ins().brif(r[1], stopped, NOARGS, finished, NOARGS);
            self.b.switch_to_block(stopped);
            let base = self.data_addr(self.cg.msg_table);
            let idx = self.b.ins().iadd_imm_s(r[1], -1);
            let off = self.b.ins().imul_imm_s(idx, 16);
            let ent = self.b.ins().iadd(base, off);
            let (mp, ml) = (self.ld(ent, 0), self.ld(ent, 8));
            self.st(mp, out, 16);
            self.st(ml, out, 24);
            let kbase = self.data_addr(kinds);
            let koff = self.b.ins().imul_imm_s(idx, 8);
            let kent = self.b.ins().iadd(kbase, koff);
            let kind = self.ld(kent, 0);
            self.st(kind, out, 32);
            self.b.ins().jump(finished, NOARGS);
            self.b.switch_to_block(finished);
            self.b.ins().return_(&[]);
            self.b.switch_to_block(next);
        }
        // 番号が入口の個数ちょうど: 取っ手の値（`Bytes`）の解放。
        self.rt("bytes_free", &[a1]);
        let z = self.ic(0);
        self.st(z, out, 0);
        self.st(z, out, 8);
        self.b.ins().return_(&[]);
    }

    /// `sigil_py_enter(番号, 要求の番地, 要求の長さ, 結果の配列) -> i64`。専用スタックを確保して `sigil_py_run` を呼ぶ。
    /// 戻りは 0（実行した。停止の有無は結果の配列）、1（スタックを確保できず、実行していない）。
    pub(crate) fn py_enter(&mut self, run: FuncId, switch: FuncId) {
        let ps = self.py_head();
        let blk = self.zero_tmp(32);
        for (i, &v) in ps.iter().enumerate() {
            self.st(v, blk, 8 * i as i32);
        }
        let z = self.ic(0);
        let n = self.ic(9);
        let size = self.ic(2 * STACK_REGION);
        let prot = self.ic(3);
        let flags = self.ic(0x4022);
        let minus = self.ic(-1);
        let mapped = self.rt("syscall6", &[n, z, size, prot, flags, minus, z]);
        let bad = self.b.create_block();
        let protect = self.b.create_block();
        let failed = self
            .b
            .ins()
            .icmp_imm_s(IntCC::UnsignedGreaterThanOrEqual, mapped, -4095);
        self.b.ins().brif(failed, bad, NOARGS, protect, NOARGS);
        self.b.switch_to_block(bad);
        let one = self.ic(1);
        self.b.ins().return_(&[one]);
        self.b.switch_to_block(protect);
        let up = self.b.ins().iadd_imm_s(mapped, STACK_REGION - 1);
        let mask = self.ic(!(STACK_REGION - 1));
        let base = self.b.ins().band(up, mask);
        let n = self.ic(10);
        let page = self.ic(4096);
        let r = self.rt("syscall6", &[n, base, page, z, z, z, z]);
        let failed = self.b.ins().icmp_imm_s(IntCC::SignedLessThan, r, 0);
        let unmap_bad = self.b.create_block();
        let ready = self.b.create_block();
        self.b.ins().brif(failed, unmap_bad, NOARGS, ready, NOARGS);
        self.b.switch_to_block(unmap_bad);
        let n = self.ic(11);
        self.rt("syscall6", &[n, mapped, size, z, z, z, z]);
        let one = self.ic(1);
        self.b.ins().return_(&[one]);
        self.b.switch_to_block(ready);
        let top = self.b.ins().iadd_imm_s(base, STACK_REGION);
        let fr = self.cg.m.declare_func_in_func(run, self.b.func);
        let addr = self.b.ins().func_addr(types::I64, fr);
        let fr = self.cg.m.declare_func_in_func(switch, self.b.func);
        self.b.ins().call(fr, &[top, addr, blk]);
        let n = self.ic(11);
        self.rt("syscall6", &[n, mapped, size, z, z, z, z]);
        let zero = self.ic(0);
        self.b.ins().return_(&[zero]);
    }
}
