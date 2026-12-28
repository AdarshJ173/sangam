//! x86-64 instruction encoder: just the instructions the compiler uses.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct M {
    pub base: u8,
    /// Index register and scale (1, 8), if any.
    pub idx: Option<(u8, u8)>,
    pub disp: i32,
}
/// Address relative to the next instruction, for the constant pool.
#[derive(Clone, Copy, Debug)]
pub enum Rm {
    R(u8),
    M(M),
    /// Constant pool offset.
    K(u32),
}
pub fn m(base: u8, disp: i32) -> Rm {
    Rm::M(M { base, idx: None, disp })
}

#[derive(Default)]
pub struct Asm {
    pub b: Vec<u8>,
    /// Label positions and uses.
    pub labels: Vec<usize>,
    pub fix: Vec<(usize, u32)>,
    /// Uses of the constant pool: position of the 32-bit field, bytes that follow it, offset.
    pub kfix: Vec<(usize, u32, u32)>,
    pub pool: Vec<u64>,
    /// Calls to other compiled functions.
    pub calls: Vec<(usize, u32)>,
    /// For processors without AVX2 and BMI2: only instructions that every x86-64 has.
    pub old: bool,
}

pub const RAX: u8 = 0;
pub const RCX: u8 = 1;
pub const RDX: u8 = 2;
pub const RBX: u8 = 3;
pub const RSP: u8 = 4;
pub const RBP: u8 = 5;
pub const RSI: u8 = 6;
pub const RDI: u8 = 7;

impl Asm {
    pub fn u8(&mut self, x: u8) {
        self.b.push(x)
    }
    pub fn u32(&mut self, x: u32) {
        self.b.extend_from_slice(&x.to_le_bytes())
    }
    pub fn u64(&mut self, x: u64) {
        self.b.extend_from_slice(&x.to_le_bytes())
    }
    pub fn label(&mut self) -> u32 {
        self.labels.push(usize::MAX);
        self.labels.len() as u32 - 1
    }
    pub fn bind(&mut self, l: u32) {
        self.labels[l as usize] = self.b.len();
    }
    pub fn konst(&mut self, k: u64) -> u32 {
        if let Some(i) = self.pool.iter().position(|x| *x == k) {
            return i as u32 * 8;
        }
        self.pool.push(k);
        self.pool.len() as u32 * 8 - 8
    }

    /// Eight words for a whole vector, aligned to it.
    pub fn konst8(&mut self, k: [u64; 8]) -> u32 {
        if let Some(i) = self.pool.chunks_exact(8).position(|x| *x == k) {
            return i as u32 * 64;
        }
        while self.pool.len() % 8 != 0 {
            self.pool.push(0);
        }
        self.pool.extend_from_slice(&k);
        self.pool.len() as u32 * 8 - 64
    }

    fn modrm(&mut self, reg: u8, rm: Rm, imm_len: u32) {
        let r = (reg & 7) << 3;
        match rm {
            Rm::R(x) => self.u8(0xC0 | r | x & 7),
            Rm::K(off) => {
                self.u8(r | 5);
                self.kfix.push((self.b.len(), imm_len, off));
                self.u32(0);
            }
            Rm::M(a) => {
                let small = (-128..128).contains(&a.disp);
                let md = if a.disp == 0 && a.base & 7 != 5 { 0 } else if small { 0x40 } else { 0x80 };
                match a.idx {
                    None if a.base & 7 != 4 => self.u8(md | r | a.base & 7),
                    None => {
                        self.u8(md | r | 4);
                        self.u8(0x24);
                    }
                    Some((i, s)) => {
                        self.u8(md | r | 4);
                        self.u8((s.trailing_zeros() as u8) << 6 | (i & 7) << 3 | a.base & 7);
                    }
                }
                match md {
                    0x40 => self.u8(a.disp as u8),
                    0x80 => self.u32(a.disp as u32),
                    _ => {}
                }
            }
        }
    }
    fn rex(&mut self, w: bool, reg: u8, rm: Rm, force: bool) {
        let (x, b) = match rm {
            Rm::R(r) => (0, r >> 3 & 1),
            Rm::M(a) => (a.idx.map(|i| i.0 >> 3 & 1).unwrap_or(0), a.base >> 3 & 1),
            Rm::K(_) => (0, 0),
        };
        let v = 0x40 | (w as u8) << 3 | (reg >> 3 & 1) << 2 | x << 1 | b;
        if v != 0x40 || force {
            self.u8(v)
        }
    }
    /// 64-bit `op reg, rm`.
    pub fn op(&mut self, op: &[u8], reg: u8, rm: Rm) {
        self.rex(true, reg, rm, false);
        self.b.extend_from_slice(op);
        self.modrm(reg, rm, 0);
    }
    pub fn mov(&mut self, d: u8, s: Rm) {
        if let Rm::R(x) = s {
            if x == d {
                return;
            }
        }
        self.op(&[0x8B], d, s)
    }
    pub fn mov_mr(&mut self, d: M, s: u8) {
        self.op(&[0x89], s, Rm::M(d))
    }
    pub fn mov_mr8(&mut self, d: M, s: u8) {
        self.rex(false, s, Rm::M(d), true);
        self.u8(0x88);
        self.modrm(s, Rm::M(d), 0);
    }
    pub fn mov_mi(&mut self, d: M, i: i32) {
        self.rex(true, 0, Rm::M(d), false);
        self.u8(0xC7);
        self.modrm(0, Rm::M(d), 4);
        self.u32(i as u32);
    }
    pub fn mov_mi8(&mut self, d: M, i: u8) {
        self.rex(false, 0, Rm::M(d), false);
        self.u8(0xC6);
        self.modrm(0, Rm::M(d), 1);
        self.u8(i);
    }
    pub fn movzx8(&mut self, d: u8, s: Rm) {
        self.rex(false, d, s, matches!(s, Rm::R(4..=7)));
        self.b.extend_from_slice(&[0x0F, 0xB6]);
        self.modrm(d, s, 0);
    }
    pub fn mov_ri(&mut self, d: u8, i: i64) {
        if i == 0 {
            // xor r32, r32: also clears the flags, so callers avoid it between a test and its use.
            self.rex(false, d, Rm::R(d), false);
            self.u8(0x31);
            self.modrm(d, Rm::R(d), 0);
        } else {
            self.mov_ri_keep(d, i)
        }
    }
    /// Like `mov_ri` but leaves the flags alone.
    pub fn mov_ri_keep(&mut self, d: u8, i: i64) {
        if (0..=u32::MAX as i64).contains(&i) {
            self.rex(false, 0, Rm::R(d), false);
            self.u8(0xB8 | d & 7);
            self.u32(i as u32);
        } else if i as i32 as i64 == i {
            self.rex(true, 0, Rm::R(d), false);
            self.u8(0xC7);
            self.modrm(0, Rm::R(d), 0);
            self.u32(i as u32);
        } else {
            self.rex(true, 0, Rm::R(d), false);
            self.u8(0xB8 | d & 7);
            self.u64(i as u64);
        }
    }
    /// add 0, or 1, and 4, sub 5, xor 6, cmp 7: `op rm, imm32`.
    pub fn alu_i(&mut self, k: u8, rm: Rm, i: i32) {
        self.rex(true, 0, rm, false);
        if (-128..128).contains(&i) {
            self.u8(0x83);
            self.modrm(k, rm, 1);
            self.u8(i as u8);
        } else {
            self.u8(0x81);
            self.modrm(k, rm, 4);
            self.u32(i as u32);
        }
    }
    /// Same operations, `op reg, rm`.
    pub fn alu(&mut self, k: u8, d: u8, s: Rm) {
        self.op(&[k << 3 | 3], d, s)
    }
    /// Compares 1, 2 or 4 bytes in memory with those of `t`. May use register `r`.
    pub fn cmp_mi(&mut self, a: M, t: &[u8], r: u8) {
        if t.len() == 2 {
            // Two-byte constants are slow to decode.
            self.op(&[0x0F, 0xB7], r, Rm::M(a));
            return self.alu_i(7, Rm::R(r), u16::from_le_bytes([t[0], t[1]]) as i32);
        }
        self.rex(false, 0, Rm::M(a), false);
        self.u8(if t.len() == 1 { 0x80 } else { 0x81 });
        self.modrm(7, Rm::M(a), t.len() as u32);
        self.b.extend_from_slice(t);
    }
    pub fn test(&mut self, a: u8, b: u8) {
        self.op(&[0x85], a, Rm::R(b))
    }
    pub fn imul(&mut self, d: u8, s: Rm) {
        self.op(&[0x0F, 0xAF], d, s)
    }
    pub fn imul_i(&mut self, d: u8, s: Rm, i: i32) {
        self.rex(true, d, s, false);
        self.u8(0x69);
        self.modrm(d, s, 4);
        self.u32(i as u32);
    }
    /// not 2, neg 3, mul 4, imul 5, div 6, idiv 7.
    pub fn un(&mut self, k: u8, rm: Rm) {
        self.rex(true, 0, rm, false);
        self.u8(0xF7);
        self.modrm(k, rm, 0);
    }
    /// shl 4, shr 5, sar 7 by a constant.
    pub fn sh_i(&mut self, k: u8, d: u8, i: u8) {
        self.rex(true, 0, Rm::R(d), false);
        self.u8(0xC1);
        self.modrm(k, Rm::R(d), 0);
        self.u8(i);
    }
    /// shl 1, shr 3, sar 2 by a register (BMI2 shlx, shrx, sarx): `d = s >> c`.
    pub fn shx(&mut self, pp: u8, d: u8, s: Rm, c: u8) {
        if self.old {
            // In rax, which is scratch, with the count in cl for a moment.
            self.mov(RAX, s);
            if c != RCX {
                self.op(&[0x87], c, Rm::R(RCX));
            }
            self.op(&[0xD3], match pp { 1 => 4, 3 => 5, _ => 7 }, Rm::R(RAX));
            if c != RCX {
                self.op(&[0x87], c, Rm::R(RCX));
            }
            return self.mov(d, Rm::R(RAX));
        }
        let (x, b) = match s {
            Rm::R(r) => (0, r >> 3 & 1),
            Rm::M(a) => (a.idx.map(|i| i.0 >> 3 & 1).unwrap_or(0), a.base >> 3 & 1),
            Rm::K(_) => (0, 0),
        };
        self.u8(0xC4);
        self.u8((!(d >> 3) & 1) << 7 | (1 - x) << 6 | (1 - b) << 5 | 2);
        self.u8(0x80 | (!c & 15) << 3 | pp);
        self.u8(0xF7);
        self.modrm(d, s, 0);
    }
    pub fn lea(&mut self, d: u8, a: M) {
        self.op(&[0x8D], d, Rm::M(a))
    }
    pub fn setcc(&mut self, cc: u8, d: u8) {
        self.rex(false, 0, Rm::R(d), d >= 4);
        self.b.extend_from_slice(&[0x0F, 0x90 | cc]);
        self.modrm(0, Rm::R(d), 0);
    }
    pub fn cmov(&mut self, cc: u8, d: u8, s: Rm) {
        self.op(&[0x0F, 0x40 | cc], d, s)
    }
    pub fn jcc(&mut self, cc: u8, l: u32) {
        self.b.extend_from_slice(&[0x0F, 0x80 | cc]);
        self.fix.push((self.b.len(), l));
        self.u32(0);
    }
    pub fn jmp(&mut self, l: u32) {
        self.u8(0xE9);
        self.fix.push((self.b.len(), l));
        self.u32(0);
    }
    pub fn call_fn(&mut self, f: u32) {
        self.u8(0xE8);
        self.calls.push((self.b.len(), f));
        self.u32(0);
    }
    pub fn call_r(&mut self, r: u8) {
        self.rex(false, 0, Rm::R(r), false);
        self.u8(0xFF);
        self.modrm(2, Rm::R(r), 0);
    }
    pub fn push(&mut self, r: u8) {
        self.rex(false, 0, Rm::R(r), false);
        self.u8(0x50 | r & 7);
    }
    pub fn pop(&mut self, r: u8) {
        self.rex(false, 0, Rm::R(r), false);
        self.u8(0x58 | r & 7);
    }
    pub fn ret(&mut self) {
        self.u8(0xC3)
    }

    /// VEX or EVEX scalar/packed instruction `d = v op rm`.
    /// `pp`: 0 none, 1 66, 2 F3, 3 F2. `map`: 1 0F, 2 0F38, 3 0F3A. `l`: 0 scalar/128, 2 512.
    /// `n`: bytes of the memory operand, for EVEX's compressed displacement.
    #[allow(clippy::too_many_arguments)]
    pub fn vex(&mut self, pp: u8, map: u8, w: bool, l: u8, op: u8, d: u8, v: u8, rm: Rm, imm: Option<u8>) {
        if self.old {
            return self.sse(pp, map, w, op, d, v, rm, imm);
        }
        let high = d > 15 || v > 15 && v != 255 || matches!(rm, Rm::R(x) if x > 15);
        if l == 2 || high {
            // Every EVEX instruction on doubles has W set.
            return self.evex(pp, map, w || l == 0, l, op, d, v, rm, imm, 0, false, false, if l == 2 { 64 } else { 8 });
        }
        let vv = if v == 255 { 0 } else { v };
        let (x, b) = match rm {
            Rm::R(r) => (0, r >> 3 & 1),
            Rm::M(a) => (a.idx.map(|i| i.0 >> 3 & 1).unwrap_or(0), a.base >> 3 & 1),
            Rm::K(_) => (0, 0),
        };
        if map == 1 && !w && x == 0 && b == 0 {
            self.u8(0xC5);
            self.u8((!(d >> 3) & 1) << 7 | (!vv & 15) << 3 | pp);
        } else {
            self.u8(0xC4);
            self.u8((!(d >> 3) & 1) << 7 | (1 - x) << 6 | (1 - b) << 5 | map);
            self.u8((w as u8) << 7 | (!vv & 15) << 3 | pp);
        }
        self.u8(op);
        self.modrm(d, rm, imm.is_some() as u32);
        if let Some(i) = imm {
            self.u8(i)
        }
    }
    /// The same for a scalar in the encoding from before AVX, where the result replaces the first operand.
    #[allow(clippy::too_many_arguments)]
    fn sse(&mut self, pp: u8, map: u8, w: bool, op: u8, d: u8, v: u8, mut rm: Rm, imm: Option<u8>) {
        // These have one operand; a converted number goes into whatever the register held.
        let one = v == 255 || matches!(op, 0x51 | 0x2A);
        if !one && d != v {
            if matches!(rm, Rm::R(r) if r == d) {
                // xmm14 and xmm15 are scratch, and at most one of them is an operand here.
                let t = if v == 15 { 14 } else { 15 };
                self.movapd(t, d);
                rm = Rm::R(t);
            }
            self.movapd(d, v);
        }
        if pp > 0 {
            self.u8([0, 0x66, 0xF3, 0xF2][pp as usize]);
        }
        self.rex(w, d, rm, false);
        self.u8(0x0F);
        match map {
            2 => self.u8(0x38),
            3 => self.u8(0x3A),
            _ => {}
        }
        self.u8(op);
        self.modrm(d, rm, imm.is_some() as u32);
        if let Some(i) = imm {
            self.u8(i)
        }
    }
    /// EVEX form with mask `k`, zeroing `z` and broadcast `bc`.
    #[allow(clippy::too_many_arguments)]
    pub fn evex(&mut self, pp: u8, map: u8, w: bool, l: u8, op: u8, d: u8, v: u8, rm: Rm, imm: Option<u8>, k: u8, z: bool, bc: bool, n: i32) {
        let v = if v == 255 { 0 } else { v };
        let (x, b, vh) = match rm {
            Rm::R(r) => (r >> 4 & 1, r >> 3 & 1, 0),
            // A vector index (gather) has a fifth bit in V'.
            Rm::M(a) => (a.idx.map(|i| i.0 >> 3 & 1).unwrap_or(0), a.base >> 3 & 1, a.idx.map(|i| i.0 >> 4 & 1).unwrap_or(0)),
            Rm::K(_) => (0, 0, 0),
        };
        let vp = (v >> 4 & 1) | vh;
        self.u8(0x62);
        self.u8((!(d >> 3) & 1) << 7 | (1 - x) << 6 | (1 - b) << 5 | (!(d >> 4) & 1) << 4 | map);
        self.u8((w as u8) << 7 | (!v & 15) << 3 | 4 | pp);
        self.u8((z as u8) << 7 | l << 5 | (bc as u8) << 4 | (1 - vp) << 3 | k);
        self.u8(op);
        let n = if bc { 8 } else { n };
        match rm {
            Rm::M(a) => {
                // disp8 is scaled by the operand size.
                let r = (d & 7) << 3;
                let c = a.disp % n == 0 && (-128..128).contains(&(a.disp / n));
                let md = if a.disp == 0 && a.base & 7 != 5 { 0 } else if c { 0x40 } else { 0x80 };
                match a.idx {
                    None if a.base & 7 != 4 => self.u8(md | r | a.base & 7),
                    None => {
                        self.u8(md | r | 4);
                        self.u8(0x24);
                    }
                    Some((i, s)) => {
                        self.u8(md | r | 4);
                        self.u8((s.trailing_zeros() as u8) << 6 | (i & 7) << 3 | a.base & 7);
                    }
                }
                match md {
                    0x40 => self.u8((a.disp / n) as u8),
                    0x80 => self.u32(a.disp as u32),
                    _ => {}
                }
            }
            _ => self.modrm(d, rm, imm.is_some() as u32),
        }
        if let Some(i) = imm {
            self.u8(i)
        }
    }
    pub fn vzeroupper(&mut self) {
        if self.old {
            return;
        }
        self.b.extend_from_slice(&[0xC5, 0xF8, 0x77]);
    }
    // Scalar double shorthands.
    pub fn movsd_load(&mut self, d: u8, s: Rm) {
        self.vex(3, 1, false, 0, 0x10, d, 255, s, None)
    }
    pub fn movsd_store(&mut self, d: M, s: u8) {
        self.vex(3, 1, false, 0, 0x11, s, 255, Rm::M(d), None)
    }
    pub fn movapd(&mut self, d: u8, s: u8) {
        if d != s {
            // vmovapd; the EVEX form needs W1.
            let w = d > 15 || s > 15;
            self.vex(1, 1, w, 0, 0x28, d, 255, Rm::R(s), None)
        }
    }
    pub fn movq_xr(&mut self, d: u8, s: u8) {
        self.vex(1, 1, true, 0, 0x6E, d, 255, Rm::R(s), None)
    }
    pub fn movq_rx(&mut self, d: u8, s: u8) {
        self.vex(1, 1, true, 0, 0x7E, s, 255, Rm::R(d), None)
    }
}
