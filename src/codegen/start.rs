//! Linux x86_64 と freestanding x86_64 の起動用の短い機械語（ADR 0025 C-4、ADR 0054 決定 2・7）。
use super::*;
use cranelift_codegen::binemit::Reloc;
use cranelift_module::{ModuleReloc, ModuleRelocTarget};

// mov rdi,rsp; and rsp,-16; call sigil_boot; ud2
pub(super) const START: &[u8] = &[
    0x48, 0x89, 0xe7, 0x48, 0x83, 0xe4, 0xf0, 0xe8, 0, 0, 0, 0, 0x0f, 0x0b,
];
// freestanding の入口 `_start`: RDI（`const struct boot_info *`）を保ったまま 16B 整列して `sigil_boot` を呼び、
// 戻ったらマスク可能割り込みを止めて `hlt` を繰り返す（`docs/boot-contract.md`）。
// and rsp,-16; call sigil_boot; cli; 1: hlt; jmp 1b
pub(super) const FREESTANDING_START: &[u8] = &[
    0x48, 0x83, 0xe4, 0xf0, 0xe8, 0, 0, 0, 0, 0xfa, 0xf4, 0xeb, 0xfd,
];
// cli; 1: hlt; jmp 1b（戻らない停止）
pub(super) const FREESTANDING_HALT: &[u8] = &[0xfa, 0xf4, 0xeb, 0xfd];
// SysV の (番号,rdi,rsi,rdx,r10,r8,r9) へ並べ替え。第 7 引数は戻り番地の次。
const SYSCALL: &[u8] = &[
    0x48, 0x89, 0xf8, 0x48, 0x89, 0xf7, 0x48, 0x89, 0xd6, 0x48, 0x89, 0xca, 0x4d, 0x89, 0xc2, 0x4d,
    0x89, 0xc8, 0x4c, 0x8b, 0x4c, 0x24, 0x08, 0x0f, 0x05, 0xc3,
];
// mov rsp,rdi; mov rdi,rdx; call rsi; ud2（戻らない）。上端は 16B 境界。
const SWITCH: &[u8] = &[0x48, 0x89, 0xfc, 0x48, 0x89, 0xd7, 0xff, 0xd6, 0x0f, 0x0b];

pub(super) fn syscall(cg: &mut Cg<'_>) -> Result<(), CgError> {
    let id =
        cg.m.declare_function("sigil_syscall6", Linkage::Export, &shim_sig(cg.cc, 7, 'p'))
            .map_err(internal)?;
    cg.m.define_function_bytes(id, 1, SYSCALL, &[])
        .map_err(internal)?;
    cg.rt.insert("syscall6", id);
    Ok(())
}

pub(super) fn prepare(cg: &mut Cg<'_>) -> Result<(), CgError> {
    // スタックの下限は、スタックポインタから求める（スレッドごとの領域。`STACK_REGION`）。静的データは持たない。
    let lim =
        cg.m.declare_function(
            "sigil_stack_limit",
            Linkage::Local,
            &shim_sig(cg.cc, 0, 'p'),
        )
        .map_err(internal)?;
    cg.rt.insert("stack_limit", lim);
    cg.define(lim, shim_sig(cg.cc, 0, 'p'), vec![], |fx| fx.start_limit())?;
    Ok(())
}

pub(super) fn define_freestanding(cg: &mut Cg<'_>) -> Result<(), CgError> {
    let halt =
        cg.m.declare_function("sigil_halt", Linkage::Local, &shim_sig(cg.cc, 0, 'v'))
            .map_err(internal)?;
    cg.m.define_function_bytes(halt, 1, FREESTANDING_HALT, &[])
        .map_err(internal)?;
    let boot =
        cg.m.declare_function("sigil_boot", Linkage::Local, &shim_sig(cg.cc, 1, 'v'))
            .map_err(internal)?;
    cg.define(boot, shim_sig(cg.cc, 1, 'v'), vec![], |fx| {
        fx.freestanding_boot(halt)
    })?;
    let start =
        cg.m.declare_function("_start", Linkage::Export, &shim_sig(cg.cc, 1, 'v'))
            .map_err(internal)?;
    cg.m.define_function_bytes(
        start,
        16,
        FREESTANDING_START,
        &[ModuleReloc {
            offset: 5,
            kind: Reloc::X86CallPCRel4,
            name: ModuleRelocTarget::user(0, boot.as_u32()),
            addend: -4,
        }],
    )
    .map_err(internal)?;
    Ok(())
}

pub(super) fn define(cg: &mut Cg<'_>, thunk: FuncId) -> Result<(), CgError> {
    let run =
        cg.m.declare_function("sigil_run", Linkage::Local, &shim_sig(cg.cc, 1, 'v'))
            .map_err(internal)?;
    cg.define(run, shim_sig(cg.cc, 1, 'v'), vec![], |fx| {
        fx.run_start(thunk)
    })?;
    let switch =
        cg.m.declare_function(
            "sigil_switch_stack",
            Linkage::Local,
            &shim_sig(cg.cc, 3, 'v'),
        )
        .map_err(internal)?;
    cg.m.define_function_bytes(switch, 1, SWITCH, &[])
        .map_err(internal)?;
    // 新しいスレッドの入口（ADR 0030 決定 4）。`std.os.thread` が結ばれているときだけ作る。番地は起動の処理が
    // 大域 `std.os.thread.ENTRY` に書く。スレッドは `sigil_syscall6` の `ret` でここに入る（`std.os.thread` の注記）。
    let thread_entry = if cg.rt.contains_key("thread_main") {
        let mut sig = Signature::new(cg.cc);
        sig.params = vec![AbiParam::new(types::I64), AbiParam::new(types::I64)];
        let id =
            cg.m.declare_function("sigil_thread_entry", Linkage::Local, &sig)
                .map_err(internal)?;
        cg.define(id, sig, vec![], |fx| fx.start_thread_entry())?;
        Some(id)
    } else {
        None
    };
    let mut entry_sig = Signature::new(cg.cc);
    entry_sig.params = vec![
        AbiParam::new(types::I32),
        AbiParam::new(types::I64),
        AbiParam::new(types::I64),
    ];
    entry_sig.returns.push(AbiParam::new(types::I32));
    let entry =
        cg.m.declare_function("sigil_start", Linkage::Local, &entry_sig)
            .map_err(internal)?;
    cg.define(entry, entry_sig, vec![], |fx| {
        fx.start_stack(run, switch, thread_entry)
    })?;
    let boot =
        cg.m.declare_function("sigil_boot", Linkage::Local, &shim_sig(cg.cc, 1, 'v'))
            .map_err(internal)?;
    cg.define(boot, shim_sig(cg.cc, 1, 'v'), vec![], |fx| {
        fx.start_boot(entry)
    })?;
    let start =
        cg.m.declare_function("_start", Linkage::Export, &shim_sig(cg.cc, 0, 'v'))
            .map_err(internal)?;
    cg.m.define_function_bytes(
        start,
        16,
        START,
        &[ModuleReloc {
            offset: 8,
            kind: Reloc::X86CallPCRel4,
            name: ModuleRelocTarget::user(0, boot.as_u32()),
            addend: -4,
        }],
    )
    .map_err(internal)?;
    Ok(())
}

// push rbp; mov rbp,rsp; mov rsp,rdi; mov rdi,rdx; call rsi; mov rsp,rbp; pop rbp; ret
// （`sigil_py_switch(上端, 関数, 引数)`。専用スタックで関数を呼び、戻ったら元のスタックに戻る。ADR 0099 決定 1）
const PY_SWITCH: &[u8] = &[
    0x55, 0x48, 0x89, 0xe5, 0x48, 0x89, 0xfc, 0x48, 0x89, 0xd7, 0xff, 0xd6, 0x48, 0x89, 0xec, 0x5d,
    0xc3,
];

/// Python 束縛の共有ライブラリの入口（ADR 0099 決定 1）。`_start`・thunk は作らず、`sigil_py_enter` だけを置く。
/// `entries` は入口ごとの呼び出し関数（`py_call<k>`）の SIR の番号。
pub(super) fn define_python(cg: &mut Cg<'_>, entries: &[usize]) -> Result<(), CgError> {
    if let Some(t) = &cg.task {
        if let Some(&e) = entries.iter().find(|&&e| t.susp[e]) {
            return Err(CgError::Unsupported(format!(
                "Python 入口 {} は中断しうる関数で、まだ束縛できない",
                cg.p.funcs[e].name
            )));
        }
    }
    let cc = cg.cc;
    let run =
        cg.m.declare_function("sigil_py_run", Linkage::Local, &shim_sig(cc, 1, 'v'))
            .map_err(internal)?;
    let switch =
        cg.m.declare_function("sigil_py_switch", Linkage::Local, &shim_sig(cc, 3, 'v'))
            .map_err(internal)?;
    cg.m.define_function_bytes(switch, 1, PY_SWITCH, &[])
        .map_err(internal)?;
    let flag = cg.m.declare_anonymous_data(true, false).map_err(internal)?;
    let mut dd = DataDescription::new();
    dd.define_zeroinit(8);
    dd.set_align(8);
    cg.m.define_data(flag, &dd).map_err(internal)?;
    let kinds =
        cg.m.declare_anonymous_data(false, false)
            .map_err(internal)?;
    cg.py_kinds = Some(kinds);
    cg.define(run, shim_sig(cc, 1, 'v'), vec![], |fx| {
        fx.py_run(entries, flag, kinds)
    })?;
    // sigil_py_enter(番号, 要求の番地, 要求の長さ, 結果の配列) -> 0（実行した）・1（スタックを確保できない）
    let enter =
        cg.m.declare_function("sigil_py_enter", Linkage::Export, &shim_sig(cc, 4, 'p'))
            .map_err(internal)?;
    cg.define(enter, shim_sig(cc, 4, 'p'), vec![], |fx| {
        fx.py_enter(run, switch)
    })?;
    Ok(())
}
