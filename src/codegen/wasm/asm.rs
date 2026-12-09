//! Wasm バイナリの下回り: LEB128・セクション・命令の組み立て（外部 crate なし）。

pub const I32: u8 = 0x7F;
pub const I64: u8 = 0x7E;
pub const F64: u8 = 0x7C;
/// 結果なしのブロック型。
pub const VOID: u8 = 0x40;

pub fn uleb(out: &mut Vec<u8>, mut v: u64) {
    loop {
        let b = (v & 0x7F) as u8;
        v >>= 7;
        if v == 0 {
            out.push(b);
            return;
        }
        out.push(b | 0x80);
    }
}

pub fn sleb(out: &mut Vec<u8>, mut v: i64) {
    loop {
        let b = (v & 0x7F) as u8;
        v >>= 7;
        let done = (v == 0 && b & 0x40 == 0) || (v == -1 && b & 0x40 != 0);
        if done {
            out.push(b);
            return;
        }
        out.push(b | 0x80);
    }
}

pub fn section(out: &mut Vec<u8>, id: u8, body: &[u8]) {
    out.push(id);
    uleb(out, body.len() as u64);
    out.extend_from_slice(body);
}

pub fn name(out: &mut Vec<u8>, s: &str) {
    uleb(out, s.len() as u64);
    out.extend_from_slice(s.as_bytes());
}

/// 命令の並び。メソッドは `&mut Self` を返して連鎖できる。
#[derive(Default, Clone)]
pub struct Asm {
    pub b: Vec<u8>,
}

macro_rules! plain {
    ($($n:ident = $v:expr),* $(,)?) => { $(pub fn $n(&mut self) -> &mut Self { self.b.push($v); self })* };
}

#[allow(dead_code)]
impl Asm {
    pub fn new() -> Asm {
        Asm::default()
    }
    pub fn raw(&mut self, bytes: &[u8]) -> &mut Self {
        self.b.extend_from_slice(bytes);
        self
    }
    pub fn append(&mut self, other: &Asm) -> &mut Self {
        self.b.extend_from_slice(&other.b);
        self
    }
    pub fn i32c(&mut self, v: i32) -> &mut Self {
        self.b.push(0x41);
        sleb(&mut self.b, v as i64);
        self
    }
    pub fn i64c(&mut self, v: i64) -> &mut Self {
        self.b.push(0x42);
        sleb(&mut self.b, v);
        self
    }
    pub fn f64c(&mut self, v: f64) -> &mut Self {
        self.b.push(0x44);
        self.b.extend_from_slice(&v.to_bits().to_le_bytes());
        self
    }
    fn idx(&mut self, op: u8, i: u32) -> &mut Self {
        self.b.push(op);
        uleb(&mut self.b, i as u64);
        self
    }
    pub fn lget(&mut self, i: u32) -> &mut Self {
        self.idx(0x20, i)
    }
    pub fn lset(&mut self, i: u32) -> &mut Self {
        self.idx(0x21, i)
    }
    pub fn ltee(&mut self, i: u32) -> &mut Self {
        self.idx(0x22, i)
    }
    pub fn gget(&mut self, i: u32) -> &mut Self {
        self.idx(0x23, i)
    }
    pub fn gset(&mut self, i: u32) -> &mut Self {
        self.idx(0x24, i)
    }
    pub fn call(&mut self, i: u32) -> &mut Self {
        self.idx(0x10, i)
    }
    pub fn br(&mut self, d: u32) -> &mut Self {
        self.idx(0x0C, d)
    }
    pub fn br_if(&mut self, d: u32) -> &mut Self {
        self.idx(0x0D, d)
    }
    pub fn block(&mut self, bt: u8) -> &mut Self {
        self.b.extend_from_slice(&[0x02, bt]);
        self
    }
    pub fn loop_(&mut self, bt: u8) -> &mut Self {
        self.b.extend_from_slice(&[0x03, bt]);
        self
    }
    pub fn if_(&mut self, bt: u8) -> &mut Self {
        self.b.extend_from_slice(&[0x04, bt]);
        self
    }
    pub fn br_table(&mut self, targets: &[u32], default: u32) -> &mut Self {
        self.b.push(0x0E);
        uleb(&mut self.b, targets.len() as u64);
        for t in targets {
            uleb(&mut self.b, *t as u64);
        }
        uleb(&mut self.b, default as u64);
        self
    }
    fn mem(&mut self, op: u8, off: u32) -> &mut Self {
        self.b.push(op);
        self.b.push(0);
        uleb(&mut self.b, off as u64);
        self
    }
    pub fn i32_load(&mut self, off: u32) -> &mut Self {
        self.mem(0x28, off)
    }
    pub fn i64_load(&mut self, off: u32) -> &mut Self {
        self.mem(0x29, off)
    }
    pub fn f64_load(&mut self, off: u32) -> &mut Self {
        self.mem(0x2B, off)
    }
    pub fn i32_load8_u(&mut self, off: u32) -> &mut Self {
        self.mem(0x2D, off)
    }
    pub fn i32_store(&mut self, off: u32) -> &mut Self {
        self.mem(0x36, off)
    }
    pub fn i64_store(&mut self, off: u32) -> &mut Self {
        self.mem(0x37, off)
    }
    pub fn f64_store(&mut self, off: u32) -> &mut Self {
        self.mem(0x39, off)
    }
    pub fn i32_store8(&mut self, off: u32) -> &mut Self {
        self.mem(0x3A, off)
    }
    pub fn memory_size(&mut self) -> &mut Self {
        self.b.extend_from_slice(&[0x3F, 0]);
        self
    }
    pub fn memory_grow(&mut self) -> &mut Self {
        self.b.extend_from_slice(&[0x40, 0]);
        self
    }
    /// `memory.copy`（dest, src, len の順に積む）。
    pub fn memory_copy(&mut self) -> &mut Self {
        self.b.extend_from_slice(&[0xFC, 0x0A, 0, 0]);
        self
    }
    /// `memory.fill`（dest, value, len の順に積む）。
    pub fn memory_fill(&mut self) -> &mut Self {
        self.b.extend_from_slice(&[0xFC, 0x0B, 0]);
        self
    }
    plain! {
        else_ = 0x05, end = 0x0B, ret = 0x0F, unreachable = 0x00, drop_ = 0x1A, select = 0x1B,
        i32_eqz = 0x45, i32_eq = 0x46, i32_ne = 0x47, i32_lt_s = 0x48, i32_lt_u = 0x49, i32_gt_s = 0x4A,
        i32_gt_u = 0x4B, i32_le_s = 0x4C, i32_le_u = 0x4D, i32_ge_s = 0x4E, i32_ge_u = 0x4F,
        i64_eqz = 0x50, i64_eq = 0x51, i64_ne = 0x52, i64_lt_s = 0x53, i64_lt_u = 0x54, i64_gt_s = 0x55,
        i64_gt_u = 0x56, i64_le_s = 0x57, i64_le_u = 0x58, i64_ge_s = 0x59, i64_ge_u = 0x5A, i32_rem_u = 0x70,
        f64_eq = 0x61, f64_ne = 0x62, f64_lt = 0x63, f64_gt = 0x64, f64_le = 0x65, f64_ge = 0x66,
        i32_clz = 0x67, i32_rotl = 0x77, i32_rotr = 0x78, i64_rotl = 0x89, i64_rotr = 0x8A, i32_add = 0x6A, i32_sub = 0x6B, i32_mul = 0x6C, i32_div_u = 0x6E,
        i32_and = 0x71, i32_or = 0x72, i32_xor = 0x73, i32_shl = 0x74, i32_shr_s = 0x75, i32_shr_u = 0x76,
        i64_add = 0x7C, i64_sub = 0x7D, i64_mul = 0x7E, i64_div_s = 0x7F, i64_rem_s = 0x81,
        i64_and = 0x83, i64_or = 0x84, i64_xor = 0x85, i64_shl = 0x86, i64_shr_s = 0x87, i64_shr_u = 0x88,
        f64_abs = 0x99, f64_neg = 0x9A, f64_trunc = 0x9D, f64_add = 0xA0, f64_sub = 0xA1, f64_mul = 0xA2,
        f64_div = 0xA3, i32_wrap_i64 = 0xA7, i64_extend_i32_u = 0xAD, i64_extend_i32_s = 0xAC,
        f64_convert_i64_s = 0xB9, i64_reinterpret_f64 = 0xBD, f64_reinterpret_i64 = 0xBF,
    }
}
