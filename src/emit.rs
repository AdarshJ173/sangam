//! From allocated SSA to machine code.
//!
//! r15 is the thread's context. rax, rdx, xmm14 and xmm15 are scratch and never hold a value between
//! instructions. Integer arguments travel in rdi rsi rcx r8 r9 r10 r11, floats in xmm0-7, the rest in
//! the context; results in rax rdx / xmm14 xmm15 and the context.

use crate::ir::*;
use crate::regs::{alloc, Alloc, Loc};
use crate::rt::ctx;
use crate::x64::*;

const CTX: u8 = 15;
const XA: u8 = 14;
const XB: u8 = 15;
const ARG_I: [u8; 7] = [7, 6, 1, 8, 9, 10, 11];

pub struct Code {
    pub asm: Asm,
    pub entry: Vec<usize>,
}

enum Stub {
    Trap(i64, Option<(V, V)>),
    /// The runtime left a message; note where.
    Rt(i64),
    Bail,
}

struct Em<'a> {
    a: &'a mut Asm,
    f: &'a Func,
    r: Alloc,
    base: i32,
    stubs: Vec<(u32, Stub)>,
    labels: Vec<u32>,
    unwind: u32,
    bail: Option<u32>,
    epilogue: Vec<u8>,
    size: i32,
}

/// One piece of a parallel move.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Src {
    L(Loc),
    I(i64),
    F(i64),
    /// The same constant in every lane.
    B(i64),
}

pub fn emit_all(funcs: &mut [Func], wide: bool) -> Code {
    let mut asm = Asm { old: crate::rt::simd::level() == 0, ..Asm::default() };
    let mut entry = vec![];
    let unwind = asm.label();
    for f in funcs.iter_mut() {
        while asm.b.len() % 16 != 0 {
            asm.u8(0xCC);
        }
        entry.push(asm.b.len());
        if f.order.is_empty() {
            asm.ret();
            continue;
        }
        let r = alloc(f, wide);
        func(&mut asm, f, r, unwind);
    }
    // Leaving after a trap: the entry thunk's frame is where `entry_rsp` says.
    asm.bind(unwind);
    asm.op(&[0xFF], 4, m(CTX, ctx::UNWIND as i32));
    for (p, l) in std::mem::take(&mut asm.fix) {
        let t = asm.labels[l as usize];
        let d = (t as i64 - (p as i64 + 4)) as i32;
        asm.b[p..p + 4].copy_from_slice(&d.to_le_bytes());
    }
    for (p, f) in std::mem::take(&mut asm.calls) {
        let d = (entry[f as usize] as i64 - (p as i64 + 4)) as i32;
        asm.b[p..p + 4].copy_from_slice(&d.to_le_bytes());
    }
    while asm.b.len() % 64 != 0 {
        asm.u8(0xCC);
    }
    let k = asm.b.len();
    for x in std::mem::take(&mut asm.pool) {
        asm.u64(x);
    }
    for (p, after, off) in std::mem::take(&mut asm.kfix) {
        let d = ((k + off as usize) as i64 - (p as i64 + 4 + after as i64)) as i32;
        asm.b[p..p + 4].copy_from_slice(&d.to_le_bytes());
    }
    Code { asm, entry }
}

fn func(a: &mut Asm, f: &Func, r: Alloc, unwind: u32) {
    let saved: Vec<u8> = [3u8, 5, 12, 13, 14].into_iter().filter(|x| r.used >> x & 1 != 0).collect();
    let body = (f.frame as i32 + 7) & !7;
    let mut size = body + r.spill as i32;
    // Return address + saved registers + frame must keep rsp 16-byte aligned at calls.
    if (size + 8 + saved.len() as i32 * 8) % 16 != 0 {
        size += 8;
    }
    for s in &saved {
        a.push(*s);
    }
    if size > 0 {
        a.alu_i(5, Rm::R(RSP), size);
    }
    let labels = f.blocks.iter().map(|_| a.label()).collect();
    let mut e = Em { a, f, r, base: body, stubs: vec![], labels, unwind, bail: None, epilogue: saved, size };
    let calls = f.order.iter().any(|b| f.blocks[*b as usize].insts.iter().any(|v| f.insts[*v as usize].op == Op::Call));
    if calls {
        e.a.alu(7, RSP, m(CTX, ctx::STACK_LIMIT as i32));
        let l = e.stub(Stub::Trap(-1, None));
        e.a.jcc(CC_B, l);
    }
    // Parameters arrive in the calling convention's places.
    let ps = f.blocks[f.order[0] as usize].params.clone();
    let (mut ni, mut nf) = (0, 0);
    let mut mv = vec![];
    let mut late = vec![];
    for p in ps {
        let d = e.r.loc[p as usize];
        if f.insts[p as usize].cl == Cl::F {
            if nf < 8 { mv.push((d, Src::L(Loc::X(nf)), Cl::F)) } else { late.push((d, ctx::ARGS + 256 + nf as usize * 8, Cl::F)) }
            nf += 1;
        } else {
            if ni < 7 { mv.push((d, Src::L(Loc::R(ARG_I[ni])), Cl::I)) } else { late.push((d, ctx::ARGS + ni * 8, Cl::I)) }
            ni += 1;
        }
    }
    e.moves(mv);
    for (d, off, cl) in late {
        match (cl, d) {
            (_, Loc::None) => {}
            (Cl::F, Loc::X(x)) => e.a.movsd_load(x, m(CTX, off as i32)),
            (_, Loc::R(x)) => e.a.mov(x, m(CTX, off as i32)),
            (_, Loc::S(s)) => {
                e.a.mov(RAX, m(CTX, off as i32));
                e.a.mov_mr(M { base: RSP, idx: None, disp: body + s as i32 }, RAX);
            }
            _ => unreachable!(),
        }
    }
    // Blocks that only jump on are never entered: jumps to them go to where they lead.
    let order: Vec<B> = f.order.iter().copied().filter(|b| *b == f.order[0] || e.target(*b) == *b).collect();
    for i in 0..order.len() {
        let b = order[i];
        let next = order.get(i + 1).copied();
        e.a.bind(e.labels[b as usize]);
        for &v in &f.blocks[b as usize].insts {
            e.inst(v);
        }
        e.term(b, next);
    }
    e.finish_stubs();
}

const CC_O: u8 = 0;
const CC_B: u8 = 2;
const CC_AE: u8 = 3;
const CC_E: u8 = 4;
const CC_NE: u8 = 5;
const CC_A: u8 = 7;
fn icc(c: CC) -> u8 {
    match c { CC::Eq => 4, CC::Ne => 5, CC::Lt => 12, CC::Ge => 13, CC::Le => 14, CC::Gt => 15, CC::UGe => 3, CC::ULt => 2 }
}

impl Em<'_> {
    fn stub(&mut self, s: Stub) -> u32 {
        if matches!(s, Stub::Bail | Stub::Trap(crate::lower::BAIL, _)) {
            // One is enough.
            if let Some(l) = self.bail {
                return l;
            }
            let l = self.a.label();
            self.bail = Some(l);
            self.stubs.push((l, Stub::Bail));
            return l;
        }
        let l = self.a.label();
        self.stubs.push((l, s));
        l
    }
    fn finish_stubs(&mut self) {
        for (l, s) in std::mem::take(&mut self.stubs) {
            self.a.bind(l);
            match s {
                Stub::Trap(id, vals) => {
                    if let Some((x, y)) = vals {
                        let r = self.get(x, RAX);
                        self.a.mov_mr(M { base: CTX, idx: None, disp: ctx::TRAP_A as i32 }, r);
                        let r = self.get(y, RAX);
                        self.a.mov_mr(M { base: CTX, idx: None, disp: ctx::TRAP_B as i32 }, r);
                    }
                    self.a.mov_mi(M { base: CTX, idx: None, disp: ctx::TRAP_SITE as i32 }, id as i32);
                    self.a.mov_mi(M { base: CTX, idx: None, disp: ctx::TRAPPED as i32 }, 1);
                }
                Stub::Rt(id) => self.a.mov_mi(M { base: CTX, idx: None, disp: ctx::TRAP_SITE as i32 }, id as i32),
                Stub::Bail => self.a.mov_mi(M { base: CTX, idx: None, disp: ctx::BAILED as i32 }, 1),
            }
            let u = self.unwind;
            self.a.jmp(u);
        }
    }
    fn konst(&self, v: V) -> Option<i64> {
        let i = &self.f.insts[v as usize];
        matches!(i.op, Op::ConstI | Op::ConstF).then_some(i.imm)
    }
    fn imm32(&self, v: V) -> Option<i32> {
        let i = &self.f.insts[v as usize];
        (i.op == Op::ConstI && i.imm as i32 as i64 == i.imm).then_some(i.imm as i32)
    }
    fn slot(&self, s: u32) -> M {
        M { base: RSP, idx: None, disp: self.base + s as i32 }
    }
    fn loc(&self, v: V) -> Loc {
        self.r.loc[v as usize]
    }
    /// The value in some integer register; `t` if it has to be loaded.
    fn get(&mut self, v: V, t: u8) -> u8 {
        if let Some(k) = self.konst(v) {
            self.a.mov_ri_keep(t, k);
            return t;
        }
        match self.loc(v) {
            Loc::R(r) => r,
            Loc::S(s) => {
                let m = self.slot(s);
                self.a.mov(t, Rm::M(m));
                t
            }
            l => unreachable!("{:?} for v{} {:?} in {}", l, v, self.f.insts[v as usize], self.f.dump()),
        }
    }
    /// The value as a register or memory operand.
    fn rm(&mut self, v: V, t: u8) -> Rm {
        match self.loc(v) {
            Loc::S(s) if self.konst(v).is_none() => Rm::M(self.slot(s)),
            _ => Rm::R(self.get(v, t)),
        }
    }
    fn getx(&mut self, v: V, t: u8) -> u8 {
        match self.rmx(v) {
            Rm::R(r) => r,
            x => {
                self.a.movsd_load(t, x);
                t
            }
        }
    }
    fn rmx(&mut self, v: V) -> Rm {
        if let Some(k) = self.konst(v) {
            return Rm::K(self.a.konst(k as u64));
        }
        match self.loc(v) {
            Loc::X(r) => Rm::R(r),
            Loc::S(s) => Rm::M(self.slot(s)),
            l => unreachable!("{:?} v{}", l, v),
        }
    }
    /// Register to compute an integer result in, and the write-back.
    fn dst(&self, v: V) -> u8 {
        match self.loc(v) { Loc::R(r) => r, _ => RAX }
    }
    fn put(&mut self, v: V, r: u8) {
        match self.loc(v) {
            Loc::R(d) => self.a.mov(d, Rm::R(r)),
            Loc::S(s) => {
                let m = self.slot(s);
                self.a.mov_mr(m, r)
            }
            _ => {}
        }
    }
    fn dstx(&self, v: V) -> u8 {
        match self.loc(v) { Loc::X(r) => r, _ => XA }
    }
    fn putx(&mut self, v: V, r: u8) {
        match self.loc(v) {
            Loc::X(d) => self.a.movapd(d, r),
            Loc::S(s) => {
                let m = self.slot(s);
                self.a.movsd_store(m, r)
            }
            _ => {}
        }
    }

    /// Moves values to their places at once; places may overlap with sources.
    fn moves(&mut self, mut mv: Vec<(Loc, Src, Cl)>) {
        mv.retain(|(d, s, _)| *d != Loc::None && Src::L(*d) != *s);
        // Constants and loads into registers nobody reads can wait until the end.
        while !mv.is_empty() {
            if let Some(i) = mv.iter().position(|(d, _, _)| !mv.iter().any(|(_, s, _)| *s == Src::L(*d))) {
                let (d, s, cl) = mv.swap_remove(i);
                self.mov1(d, s, cl);
                continue;
            }
            // A cycle: free one register by copying it to scratch.
            let (_, s, cl) = mv[0];
            let Src::L(l) = s else { unreachable!() };
            let t = match cl { Cl::I => Loc::R(RDX), Cl::M => Loc::K(7), _ => Loc::X(XB) };
            self.mov1(t, s, cl);
            for x in mv.iter_mut() {
                if x.1 == Src::L(l) {
                    x.1 = Src::L(t);
                }
            }
        }
    }
    fn mov1(&mut self, d: Loc, s: Src, cl: Cl) {
        match (d, s, cl) {
            (Loc::R(d), Src::I(i), _) => self.a.mov_ri(d, i),
            (Loc::S(o), Src::I(i) | Src::F(i), Cl::I | Cl::F) => {
                let m = self.slot(o);
                if i as i32 as i64 == i {
                    self.a.mov_mi(m, i as i32)
                } else {
                    self.a.mov_ri(RAX, i);
                    self.a.mov_mr(m, RAX);
                }
            }
            (Loc::X(d), Src::F(k), Cl::F) => {
                if k == 0 && d < 16 {
                    self.a.vex(1, 1, false, 0, 0x57, d, d, Rm::R(d), None)
                } else {
                    let k = self.a.konst(k as u64);
                    self.a.movsd_load(d, Rm::K(k))
                }
            }
            (Loc::R(d), Src::L(Loc::R(s)), _) => self.a.mov(d, Rm::R(s)),
            (Loc::R(d), Src::L(Loc::S(s)), _) => {
                let m = self.slot(s);
                self.a.mov(d, Rm::M(m))
            }
            (Loc::S(d), Src::L(Loc::R(s)), _) => {
                let m = self.slot(d);
                self.a.mov_mr(m, s)
            }
            (Loc::S(d), Src::L(Loc::S(s)), Cl::I | Cl::F | Cl::M) => {
                let (d, s) = (self.slot(d), self.slot(s));
                self.a.mov(RAX, Rm::M(s));
                self.a.mov_mr(d, RAX);
            }
            (Loc::X(d), Src::L(Loc::X(s)), Cl::F) => self.a.movapd(d, s),
            (Loc::X(d), Src::L(Loc::S(s)), Cl::F) => {
                let m = self.slot(s);
                self.a.movsd_load(d, Rm::M(m))
            }
            (Loc::S(d), Src::L(Loc::X(s)), Cl::F) => {
                let m = self.slot(d);
                self.a.movsd_store(m, s)
            }
            // Vectors.
            (Loc::X(d), Src::B(k), _) => self.broadcast(d, k),
            (Loc::S(d), Src::B(k), _) => {
                let m = self.slot(d);
                self.broadcast(XA, k);
                self.vstore(m, XA);
            }
            (Loc::X(d), Src::L(Loc::X(s)), Cl::V) => self.a.evex(1, 1, true, 2, 0x28, d, 255, Rm::R(s), None, 0, false, false, 64),
            (Loc::X(d), Src::L(Loc::S(s)), Cl::V) => {
                let m = self.slot(s);
                self.vload(d, m)
            }
            (Loc::S(d), Src::L(Loc::X(s)), Cl::V) => {
                let m = self.slot(d);
                self.vstore(m, s)
            }
            (Loc::S(d), Src::L(Loc::S(s)), Cl::V) => {
                let (d, s) = (self.slot(d), self.slot(s));
                self.vload(XA, s);
                self.vstore(d, XA);
            }
            (Loc::K(d), Src::L(Loc::K(s)), _) => self.a.vex(0, 1, false, 0, 0x90, d, 255, Rm::R(s), None),
            (Loc::K(d), Src::L(Loc::S(s)), _) => {
                let m = self.slot(s);
                self.a.vex(0, 1, false, 0, 0x90, d, 255, Rm::M(m), None)
            }
            (Loc::S(d), Src::L(Loc::K(s)), _) => {
                let m = self.slot(d);
                self.a.vex(0, 1, false, 0, 0x91, s, 255, Rm::M(m), None)
            }
            x => unreachable!("{:?}", x),
        }
    }
    fn vload(&mut self, d: u8, m: M) {
        self.a.evex(1, 1, true, 2, 0x10, d, 255, Rm::M(m), None, 0, false, false, 64)
    }
    fn vstore(&mut self, m: M, s: u8) {
        self.a.evex(1, 1, true, 2, 0x11, s, 255, Rm::M(m), None, 0, false, false, 64)
    }
    fn src(&self, v: V) -> Src {
        let i = &self.f.insts[v as usize];
        match i.op {
            Op::ConstI => Src::I(i.imm),
            Op::ConstF => Src::F(i.imm),
            Op::Splat if self.vconst(v).is_some() => Src::B(self.vconst(v).unwrap()),
            _ => Src::L(self.loc(v)),
        }
    }

    /// Sets the flags for a condition and returns the condition code that means "true".
    fn cond(&mut self, c: V) -> u8 {
        let i = self.f.insts[c as usize];
        if self.r.fused[c as usize] {
            match i.op {
                Op::ICmp(cc) => return self.icmp(cc, i.a, i.b),
                Op::FCmp(cc) => return self.fcmp(cc, i.a, i.b),
                Op::MAny => {
                    let k = self.getk(i.a, 7);
                    // kortestb k, k
                    self.a.vex(1, 1, false, 0, 0x98, k, 255, Rm::R(k), None);
                    return CC_NE;
                }
                _ => unreachable!(),
            }
        }
        let r = self.get(c, RAX);
        self.a.test(r, r);
        CC_NE
    }
    fn icmp(&mut self, cc: CC, a: V, b: V) -> u8 {
        let (a, b, cc) = if self.konst(a).is_some() && self.konst(b).is_none() && cc != CC::UGe && cc != CC::ULt { (b, a, cc.swap()) } else { (a, b, cc) };
        if let Some(k) = self.imm32(b) {
            if k == 0 && matches!(self.loc(a), Loc::R(_)) && self.konst(a).is_none() && matches!(cc, CC::Eq | CC::Ne | CC::Lt | CC::Ge) {
                let r = self.get(a, RAX);
                self.a.test(r, r);
                return match cc { CC::Lt => 8, CC::Ge => 9, _ => icc(cc) };
            }
            let x = self.rm(a, RAX);
            self.a.alu_i(7, x, k);
        } else {
            let x = self.get(a, RAX);
            let y = self.rm(b, RDX);
            self.a.alu(7, x, y);
        }
        icc(cc)
    }
    fn fcmp(&mut self, cc: CC, a: V, b: V) -> u8 {
        // With the larger side first, "above" is false for NaN.
        let (a, b, r) = match cc { CC::Lt => (b, a, CC_A), CC::Le => (b, a, CC_AE), CC::Gt => (a, b, CC_A), _ => (a, b, CC_AE) };
        let x = self.getx(a, XA);
        let y = self.rmx(b);
        self.a.vex(1, 1, false, 0, 0x2E, x, 255, y, None);
        r
    }

    fn target(&self, mut b: B) -> B {
        // Skip blocks that only jump on.
        for _ in 0..8 {
            let bl = &self.f.blocks[b as usize];
            match &bl.term {
                Term::Jmp(t, a) if bl.insts.iter().all(|v| crate::regs::is_const(self.f.insts[*v as usize].op)) && self.f.blocks[*t as usize].params.iter().zip(a).all(|(p, x)| self.loc(*p) == Loc::None || self.src(*x) == Src::L(self.loc(*p))) => b = *t,
                _ => break,
            }
        }
        b
    }
    fn term(&mut self, b: B, next: Option<B>) {
        match self.f.blocks[b as usize].term.clone() {
            Term::Jmp(t, a) => {
                let mv = self.f.blocks[t as usize].params.iter().zip(&a).map(|(p, x)| (self.loc(*p), self.src(*x), self.f.insts[*p as usize].cl)).collect();
                self.moves(mv);
                let t = self.target(t);
                if Some(t) != next {
                    let l = self.labels[t as usize];
                    self.a.jmp(l);
                }
            }
            Term::Br(c, t, e) => {
                let (tt, te) = (self.target(t), self.target(e));
                if tt == te {
                    if Some(tt) != next {
                        let l = self.labels[tt as usize];
                        self.a.jmp(l);
                    }
                    return;
                }
                let cc = self.cond(c);
                let (lt, le) = (self.labels[tt as usize], self.labels[te as usize]);
                if Some(tt) == next {
                    self.a.jcc(cc ^ 1, le);
                    if Some(tt) != next {
                        self.a.jmp(lt);
                    }
                } else {
                    self.a.jcc(cc, lt);
                    if Some(te) != next {
                        self.a.jmp(le);
                    }
                }
            }
            Term::Ret(v) => {
                let (mut ni, mut nf) = (0usize, 0usize);
                let mut fin = vec![];
                for x in v {
                    if self.f.insts[x as usize].cl == Cl::F {
                        if nf < 2 {
                            fin.push((Loc::X([XA, XB][nf]), self.src(x), Cl::F));
                        } else {
                            let r = self.getx(x, XA);
                            self.a.movsd_store(M { base: CTX, idx: None, disp: (ctx::RETS + 256 + nf * 8) as i32 }, r);
                        }
                        nf += 1;
                    } else {
                        if ni < 2 {
                            fin.push((Loc::R([RAX, RDX][ni]), self.src(x), Cl::I));
                        } else {
                            let r = self.get(x, RAX);
                            self.a.mov_mr(M { base: CTX, idx: None, disp: (ctx::RETS + ni * 8) as i32 }, r);
                        }
                        ni += 1;
                    }
                }
                // Scratch registers are never sources, so any order works.
                for (d, s, c) in fin {
                    self.mov1(d, s, c);
                }
                if self.f.vector {
                    self.a.vzeroupper();
                }
                if self.size > 0 {
                    self.a.alu_i(0, Rm::R(RSP), self.size);
                }
                for s in self.epilogue.clone().iter().rev() {
                    self.a.pop(*s);
                }
                self.a.ret();
            }
            Term::Trap(_) => {
                let u = self.unwind;
                self.a.jmp(u);
            }
            Term::None => {
                // Unreachable end of a block.
                self.a.u8(0x0F);
                self.a.u8(0x0B);
            }
        }
    }

    fn mem(&mut self, base: V, idx: V, scale: u8, disp: i64) -> M {
        let b = self.get(base, RAX);
        if idx == NONE || scale == 0 {
            return M { base: b, idx: None, disp: disp as i32 };
        }
        if let Some(k) = self.imm32(idx) {
            let d = k as i64 * scale as i64 + disp;
            if d as i32 as i64 == d {
                return M { base: b, idx: None, disp: d as i32 };
            }
        }
        let i = self.get(idx, RDX);
        M { base: b, idx: Some((i, scale)), disp: disp as i32 }
    }

    /// `d = a op b` for the two-operand integer instructions.
    fn two(&mut self, v: V, a: V, b: V, commutes: bool, mut op: impl FnMut(&mut Self, u8, V)) {
        let d = self.dst(v);
        let lb = if self.konst(b).is_none() { self.loc(b) } else { Loc::None };
        let (a, b) = if commutes && lb == Loc::R(d) { (b, a) } else { (a, b) };
        let lb = if self.konst(b).is_none() { self.loc(b) } else { Loc::None };
        let t = if lb == Loc::R(d) && self.loc(a) != Loc::R(d) { RAX } else { d };
        match self.src(a) {
            Src::I(k) => self.a.mov_ri(t, k),
            Src::L(Loc::S(s)) => {
                let m = self.slot(s);
                self.a.mov(t, Rm::M(m))
            }
            Src::L(Loc::R(r)) => self.a.mov(t, Rm::R(r)),
            x => unreachable!("{:?}", x),
        }
        op(self, t, b);
        self.put(v, t);
    }
    fn alu2(&mut self, k: u8, d: u8, b: V) {
        if let Some(i) = self.imm32(b) {
            self.a.alu_i(k, Rm::R(d), i)
        } else {
            let y = self.rm(b, RDX);
            self.a.alu(k, d, y)
        }
    }
    fn overflow(&mut self, id: i64) {
        let l = self.stub(Stub::Trap(id, None));
        self.a.jcc(CC_O, l);
    }

    fn inst(&mut self, v: V) {
        let i = self.f.insts[v as usize];
        if self.r.fused[v as usize] {
            return;
        }
        // Results nobody uses need no code, unless the instruction can stop the program or has effects.
        if self.loc(v) == Loc::None && (i.op.pure() || matches!(i.op, Op::Load(..) | Op::Ret(_) | Op::CtxLoad)) {
            return;
        }
        match i.op {
            Op::ConstI | Op::ConstF | Op::Param => {}
            _ if i.cl == Cl::V => self.vinst(v, i),
            Op::Add => {
                let d = self.dst(v);
                let (a, b) = if self.konst(i.a).is_some() { (i.b, i.a) } else { (i.a, i.b) };
                if let (Loc::R(x), Some(k)) = (self.loc(a), self.imm32(b)) {
                    if d != x {
                        self.a.lea(d, M { base: x, idx: None, disp: k });
                    } else {
                        self.a.alu_i(0, Rm::R(d), k);
                    }
                    return self.put(v, d);
                }
                if let (Loc::R(x), Loc::R(y), None) = (self.loc(a), self.loc(b), self.konst(b)) {
                    if d != x && d != y {
                        self.a.lea(d, M { base: x, idx: Some((y, 1)), disp: 0 });
                        return self.put(v, d);
                    }
                }
                self.two(v, a, b, true, |s, d, b| s.alu2(0, d, b))
            }
            Op::Sub => self.two(v, i.a, i.b, false, |s, d, b| s.alu2(5, d, b)),
            Op::And => self.two(v, i.a, i.b, true, |s, d, b| s.alu2(4, d, b)),
            Op::Or => self.two(v, i.a, i.b, true, |s, d, b| s.alu2(1, d, b)),
            Op::Xor => self.two(v, i.a, i.b, true, |s, d, b| s.alu2(6, d, b)),
            Op::AddT => self.two(v, i.a, i.b, true, |s, d, b| {
                s.alu2(0, d, b);
                s.overflow(i.imm)
            }),
            Op::SubT => self.two(v, i.a, i.b, false, |s, d, b| {
                s.alu2(5, d, b);
                s.overflow(i.imm)
            }),
            Op::Mul | Op::MulT => {
                let (a, b) = if self.konst(i.a).is_some() { (i.b, i.a) } else { (i.a, i.b) };
                if let Some(k) = self.imm32(b) {
                    let d = self.dst(v);
                    let x = self.rm(a, RAX);
                    self.a.imul_i(d, x, k);
                    if i.op == Op::MulT {
                        self.overflow(i.imm);
                    }
                    return self.put(v, d);
                }
                self.two(v, a, b, true, |s, d, b| {
                    let y = s.rm(b, RDX);
                    s.a.imul(d, y);
                    if i.op == Op::MulT {
                        s.overflow(i.imm)
                    }
                })
            }
            Op::Neg | Op::NegT => {
                let d = self.dst(v);
                let x = self.rm(i.a, RAX);
                self.a.mov(d, x);
                self.a.un(3, Rm::R(d));
                if i.op == Op::NegT {
                    self.overflow(i.imm);
                }
                self.put(v, d);
            }
            Op::Shl | Op::Sar | Op::Shr => {
                let d = self.dst(v);
                if let Some(k) = self.imm32(i.b) {
                    let x = self.rm(i.a, RAX);
                    self.a.mov(d, x);
                    self.a.sh_i(match i.op { Op::Shl => 4, Op::Shr => 5, _ => 7 }, d, k as u8 & 63);
                } else {
                    let c = self.get(i.b, RDX);
                    let x = self.rm(i.a, RAX);
                    self.a.shx(match i.op { Op::Shl => 1, Op::Shr => 3, _ => 2 }, d, x, c);
                }
                self.put(v, d);
            }
            Op::MulHi => {
                let y = self.rm(i.b, RDX);
                let x = self.rm(i.a, RAX);
                self.a.mov(RAX, x);
                self.a.un(5, y);
                self.put(v, RDX);
            }
            Op::Div | Op::Rem => {
                let mut y = self.rm(i.b, RDX);
                if let Rm::R(RDX) = y {
                    // A constant divisor (only negative or odd cases get here): park it in the frame.
                    let t = M { base: CTX, idx: None, disp: ctx::TMP as i32 };
                    self.a.mov_mr(t, RDX);
                    y = Rm::M(t);
                }
                self.a.alu_i(7, y, 0);
                let z = self.stub(Stub::Trap(i.imm, None));
                self.a.jcc(CC_E, z);
                let x = self.rm(i.a, RAX);
                self.a.mov(RAX, x);
                self.a.alu_i(7, y, -1);
                let (neg, done) = (self.a.label(), self.a.label());
                self.a.jcc(CC_E, neg);
                self.a.u8(0x48);
                self.a.u8(0x99);
                self.a.un(7, y);
                if i.op == Op::Rem {
                    self.a.mov(RAX, Rm::R(RDX));
                }
                self.a.jmp(done);
                self.a.bind(neg);
                if i.op == Op::Div {
                    self.a.un(3, Rm::R(RAX));
                    self.a.jcc(CC_O, z);
                } else {
                    self.a.mov_ri(RAX, 0);
                }
                self.a.bind(done);
                self.put(v, RAX);
            }
            Op::ICmp(cc) => {
                let cc = self.icmp(cc, i.a, i.b);
                self.setcc(v, cc);
            }
            Op::FCmp(cc) => {
                if matches!(cc, CC::Eq | CC::Ne) {
                    let x = self.getx(i.a, XA);
                    let y = self.rmx(i.b);
                    self.a.vex(1, 1, false, 0, 0x2E, x, 255, y, None);
                    // Equal means ZF and not PF (unordered).
                    self.a.setcc(if cc == CC::Eq { 11 } else { 10 }, RAX);
                    self.a.setcc(if cc == CC::Eq { 4 } else { 5 }, RDX);
                    self.a.b.extend_from_slice(if cc == CC::Eq { &[0x20, 0xD0] } else { &[0x08, 0xD0] });
                    let d = self.dst(v);
                    self.a.movzx8(d, Rm::R(RAX));
                    return self.put(v, d);
                }
                let cc = self.fcmp(cc, i.a, i.b);
                self.setcc(v, cc);
            }
            Op::FAdd | Op::FSub | Op::FMul | Op::FDiv | Op::FMin | Op::FMax if i.cl == Cl::F => {
                let (mut a, mut b) = (i.a, i.b);
                if matches!(i.op, Op::FAdd | Op::FMul) && !matches!(self.src(a), Src::L(Loc::X(_))) {
                    std::mem::swap(&mut a, &mut b);
                }
                let x = self.getx(a, XA);
                let y = self.rmx(b);
                let d = self.dstx(v);
                self.a.vex(3, 1, false, 0, fop(i.op), d, x, y, None);
                self.putx(v, d);
            }
            Op::FSqrt if i.cl == Cl::F => {
                let y = self.getx(i.a, XA);
                let d = self.dstx(v);
                self.a.vex(3, 1, false, 0, 0x51, d, y, Rm::R(y), None);
                self.putx(v, d);
            }
            Op::FAbs | Op::FNeg if i.cl == Cl::F => {
                let k = self.a.konst(if i.op == Op::FAbs { !(1 << 63) } else { 1 << 63 });
                self.a.movsd_load(XB, Rm::K(k));
                let x = self.getx(i.a, XA);
                let d = self.dstx(v);
                self.a.vex(1, 1, false, 0, if i.op == Op::FAbs { 0x54 } else { 0x57 }, d, x, Rm::R(XB), None);
                self.putx(v, d);
            }
            Op::FRound(m) if i.cl == Cl::F => {
                let x = self.getx(i.a, XA);
                let d = self.dstx(v);
                self.a.vex(1, 3, false, 0, 0x0B, d, x, Rm::R(x), Some(m | 8));
                self.putx(v, d);
            }
            Op::I2F if i.cl == Cl::F => {
                let x = self.rm(i.a, RAX);
                let d = self.dstx(v);
                self.a.vex(1, 1, false, 0, 0x57, XB, XB, Rm::R(XB), None);
                self.a.vex(3, 1, true, 0, 0x2A, d, XB, x, None);
                self.putx(v, d);
            }
            Op::F2I => {
                let x = self.getx(i.a, XA);
                let d = self.dst(v);
                self.a.vex(3, 1, true, 0, 0x2C, d, 255, Rm::R(x), None);
                // Out of range gives the smallest int, and only that overflows here.
                self.a.alu_i(7, Rm::R(d), 1);
                self.overflow(i.imm);
                self.put(v, d);
            }
            Op::BitsF => {
                let x = self.get(i.a, RAX);
                let d = self.dstx(v);
                self.a.movq_xr(d, x);
                self.putx(v, d);
            }
            Op::BitsI => {
                let x = self.getx(i.a, XA);
                let d = self.dst(v);
                self.a.movq_rx(d, x);
                self.put(v, d);
            }
            Op::Load(_, scale, byte) => {
                let a = self.mem(i.a, i.b, scale, i.imm);
                if i.cl == Cl::F {
                    let d = self.dstx(v);
                    self.a.movsd_load(d, Rm::M(a));
                    self.putx(v, d);
                } else {
                    let d = self.dst(v);
                    if byte { self.a.movzx8(d, Rm::M(a)) } else { self.a.mov(d, Rm::M(a)) }
                    self.put(v, d);
                }
            }
            Op::Store(_, scale, byte) => {
                let mut a = self.mem(i.a, i.b, scale, i.imm);
                if let Some(k) = self.konst(i.c) {
                    if byte {
                        return self.a.mov_mi8(a, k as u8);
                    }
                    if k as i32 as i64 == k {
                        return self.a.mov_mi(a, k as i32);
                    }
                }
                if let Loc::X(x) = self.loc(i.c) {
                    return self.a.movsd_store(a, x);
                }
                if let (Some((RDX, _)), false) = (a.idx, matches!(self.loc(i.c), Loc::R(_)) && self.konst(i.c).is_none()) {
                    self.a.lea(RAX, a);
                    a = M { base: RAX, idx: None, disp: 0 };
                }
                let r = self.get(i.c, RDX);
                if byte { self.a.mov_mr8(a, r) } else { self.a.mov_mr(a, r) }
            }
            Op::Bounds => {
                let l = self.stub(Stub::Trap(i.imm, Some((i.a, i.b))));
                let cc = self.icmp_u(i.a, i.b);
                self.a.jcc(cc, l);
            }
            Op::Frame => {
                let d = self.dst(v);
                self.a.lea(d, M { base: RSP, idx: None, disp: i.imm as i32 });
                self.put(v, d);
            }
            Op::CtxLoad => {
                let d = self.dst(v);
                self.a.mov(d, m(CTX, i.imm as i32));
                self.put(v, d);
            }
            Op::CtxStore => {
                let r = self.get(i.a, RAX);
                self.a.mov_mr(M { base: CTX, idx: None, disp: i.imm as i32 }, r);
            }
            Op::Select if i.cl == Cl::I => {
                let cc = self.cond(i.a);
                let d = self.dst(v);
                // From here on the flags must survive.
                let (yes, no, cc) = if self.src(i.b) == Src::L(Loc::R(d)) { (i.c, i.b, cc ^ 1) } else { (i.b, i.c, cc) };
                match self.src(no) {
                    Src::I(k) => self.a.mov_ri_keep(d, k),
                    _ => {
                        let x = self.rm(no, RAX);
                        self.a.mov(d, x)
                    }
                }
                let y = self.rm(yes, RDX);
                self.a.cmov(cc, d, y);
                self.put(v, d);
            }
            Op::Select if i.cl == Cl::F => {
                let cc = self.cond(i.a);
                let d = self.dstx(v);
                let (yes, no, cc) = if self.src(i.b) == Src::L(Loc::X(d)) { (i.c, i.b, cc ^ 1) } else { (i.b, i.c, cc) };
                let s = self.src(no);
                self.mov_keep(d, s);
                let l = self.a.label();
                self.a.jcc(cc ^ 1, l);
                let s = self.src(yes);
                self.mov_keep(d, s);
                self.a.bind(l);
                self.putx(v, d);
            }
            Op::CallRt(trap) => {
                const R: [u8; 5] = [6, 2, 1, 8, 9];
                let args = self.f.pool_args(&i).to_vec();
                let mv = args.iter().enumerate().map(|(k, x)| (Loc::R(R[k]), self.src(*x), Cl::I)).collect();
                self.moves_call(mv);
                self.a.mov(RDI, Rm::R(CTX));
                if self.f.vector {
                    self.a.vzeroupper();
                }
                self.a.mov_ri_keep(RAX, i.imm);
                self.a.call_r(RAX);
                if trap {
                    self.a.alu_i(7, m(CTX, ctx::TRAPPED as i32), 0);
                    let l = self.stub(Stub::Rt(i.c as i64));
                    self.a.jcc(CC_NE, l);
                }
                self.put(v, RAX);
            }
            Op::Call => {
                let args = self.f.pool_args(&i).to_vec();
                let (mut ni, mut nf) = (0usize, 0usize);
                let mut mv = vec![];
                for x in args {
                    if self.f.insts[x as usize].cl == Cl::F {
                        if nf < 8 {
                            mv.push((Loc::X(nf as u8), self.src(x), Cl::F));
                        } else {
                            let r = self.getx(x, XA);
                            self.a.movsd_store(M { base: CTX, idx: None, disp: (ctx::ARGS + 256 + nf * 8) as i32 }, r);
                        }
                        nf += 1;
                    } else {
                        if ni < 7 {
                            mv.push((Loc::R(ARG_I[ni]), self.src(x), Cl::I));
                        } else {
                            let r = self.get(x, RAX);
                            self.a.mov_mr(M { base: CTX, idx: None, disp: (ctx::ARGS + ni * 8) as i32 }, r);
                        }
                        ni += 1;
                    }
                }
                self.moves(mv);
                self.a.call_fn(i.imm as u32);
            }
            Op::Ret(k) => {
                let k = k as usize;
                if i.cl == Cl::F {
                    if k < 2 {
                        self.putx(v, [XA, XB][k]);
                    } else {
                        let d = self.dstx(v);
                        self.a.movsd_load(d, m(CTX, (ctx::RETS + 256 + k * 8) as i32));
                        self.putx(v, d);
                    }
                } else if k < 2 {
                    self.put(v, [RAX, RDX][k]);
                } else {
                    let d = self.dst(v);
                    self.a.mov(d, m(CTX, (ctx::RETS + k * 8) as i32));
                    self.put(v, d);
                }
            }
            _ => self.vinst(v, i),
        }
    }
    /// Arguments for a runtime call: rdx is a destination here, so cycles break through rax.
    fn moves_call(&mut self, mut mv: Vec<(Loc, Src, Cl)>) {
        mv.retain(|(d, s, _)| Src::L(*d) != *s);
        while !mv.is_empty() {
            if let Some(i) = mv.iter().position(|(d, _, _)| !mv.iter().any(|(_, s, _)| *s == Src::L(*d))) {
                let (d, s, cl) = mv.swap_remove(i);
                self.mov1(d, s, cl);
                continue;
            }
            let s = mv[0].1;
            self.mov1(Loc::R(RAX), s, Cl::I);
            for x in mv.iter_mut() {
                if x.1 == s {
                    x.1 = Src::L(Loc::R(RAX));
                }
            }
        }
    }
    fn mov_keep(&mut self, d: u8, s: Src) {
        match s {
            Src::F(k) => {
                let k = self.a.konst(k as u64);
                self.a.movsd_load(d, Rm::K(k))
            }
            Src::L(Loc::X(x)) => self.a.movapd(d, x),
            Src::L(Loc::S(o)) => {
                let m = self.slot(o);
                self.a.movsd_load(d, Rm::M(m))
            }
            _ => unreachable!(),
        }
    }
    fn icmp_u(&mut self, a: V, b: V) -> u8 {
        if let Some(k) = self.imm32(b) {
            let x = self.rm(a, RAX);
            self.a.alu_i(7, x, k);
            return CC_AE;
        }
        let x = self.get(a, RAX);
        let y = self.rm(b, RDX);
        self.a.alu(7, x, y);
        CC_AE
    }
    fn setcc(&mut self, v: V, cc: u8) {
        self.a.setcc(cc, RAX);
        let d = self.dst(v);
        self.a.movzx8(d, Rm::R(RAX));
        self.put(v, d);
    }
    fn getk(&mut self, v: V, t: u8) -> u8 {
        match self.loc(v) {
            Loc::K(k) => k,
            Loc::S(s) => {
                self.mov1(Loc::K(t), Src::L(Loc::S(s)), Cl::M);
                t
            }
            _ => unreachable!(),
        }
    }

    // ---- 8 lanes ----

    /// The constant that a vector holds in every lane.
    fn vconst(&self, v: V) -> Option<i64> {
        let i = &self.f.insts[v as usize];
        if i.op == Op::Splat { self.konst(i.a) } else { None }
    }
    fn broadcast(&mut self, d: u8, k: i64) {
        if k == 0 {
            self.a.evex(1, 1, true, 2, 0xEF, d, d, Rm::R(d), None, 0, false, false, 64);
        } else {
            let k = self.a.konst(k as u64);
            self.a.evex(1, 2, true, 2, 0x59, d, 255, Rm::K(k), None, 0, false, false, 8);
        }
    }
    /// The vector in some register; `t` if it has to be loaded.
    fn getv(&mut self, v: V, t: u8) -> u8 {
        if let Some(k) = self.vconst(v) {
            self.broadcast(t, k);
            return t;
        }
        match self.loc(v) {
            Loc::X(r) => r,
            Loc::S(s) => {
                let m = self.slot(s);
                self.vload(t, m);
                t
            }
            l => unreachable!("{:?} for v{} {:?} in {}", l, v, self.f.insts[v as usize], self.f.dump()),
        }
    }
    /// Register, memory, or a constant to broadcast.
    fn rmv(&mut self, v: V) -> (Rm, bool) {
        if let Some(k) = self.vconst(v) {
            return (Rm::K(self.a.konst(k as u64)), true);
        }
        match self.loc(v) {
            Loc::S(s) => (Rm::M(self.slot(s)), false),
            _ => (Rm::R(self.getv(v, XB)), false),
        }
    }
    fn putv(&mut self, v: V, r: u8) {
        match self.loc(v) {
            Loc::X(d) if d != r => self.vmov(d, r),
            Loc::S(s) => {
                let m = self.slot(s);
                self.vstore(m, r)
            }
            _ => {}
        }
    }
    fn vmov(&mut self, d: u8, s: u8) {
        if d != s {
            self.a.evex(1, 1, true, 2, 0x28, d, 255, Rm::R(s), None, 0, false, false, 64)
        }
    }
    /// Mask instruction on 8 lanes: `d = a op b`, or `d = op b` with a = 0.
    fn kop(&mut self, op: u8, three: bool, d: u8, a: u8, b: u8) {
        self.a.b.extend_from_slice(&[0xC5, 0x80 | (!a & 15) << 3 | (three as u8) << 2 | 1, op, 0xC0 | d << 3 | b]);
    }
    fn dstk(&self, v: V) -> u8 {
        match self.loc(v) { Loc::K(k) => k, _ => 7 }
    }
    fn putk(&mut self, v: V, k: u8) {
        if let l @ Loc::S(_) = self.loc(v) {
            self.mov1(l, Src::L(Loc::K(k)), Cl::M)
        }
    }
    fn vop(&mut self, v: V, a: V, b: V, pp: u8, map: u8, op: u8, imm: Option<u8>) {
        let x = self.getv(a, XA);
        let (y, bc) = self.rmv(b);
        let d = self.dstx(v);
        self.a.evex(pp, map, true, 2, op, d, x, y, imm, 0, false, bc, 64);
        self.putv(v, d);
    }
    fn vun(&mut self, v: V, a: V, pp: u8, map: u8, op: u8, imm: Option<u8>) {
        let (y, bc) = self.rmv(a);
        let d = self.dstx(v);
        self.a.evex(pp, map, true, 2, op, d, 255, y, imm, 0, false, bc, 64);
        self.putv(v, d);
    }
    fn vinst(&mut self, v: V, i: Inst) {
        match i.op {
            Op::Splat => {
                if self.vconst(v).is_some() {
                    return;
                }
                let d = self.dstx(v);
                if self.f.insts[i.a as usize].cl == Cl::F {
                    let x = self.rmx(i.a);
                    self.a.evex(1, 2, true, 2, 0x19, d, 255, x, None, 0, false, false, 8);
                } else {
                    let x = self.get(i.a, RAX);
                    self.a.evex(1, 2, true, 2, 0x7C, d, 255, Rm::R(x), None, 0, false, false, 8);
                }
                self.putv(v, d);
            }
            Op::Iota => {
                let x = self.get(i.a, RAX);
                let d = self.dstx(v);
                self.a.evex(1, 2, true, 2, 0x7C, d, 255, Rm::R(x), None, 0, false, false, 8);
                let k = self.a.konst8(std::array::from_fn(|l| (i.imm * 8 + l as i64) as u64));
                self.a.evex(1, 1, true, 2, 0xD4, d, d, Rm::K(k), None, 0, false, false, 64);
                self.putv(v, d);
            }
            Op::Add => self.vop(v, i.a, i.b, 1, 1, 0xD4, None),
            Op::Sub => self.vop(v, i.a, i.b, 1, 1, 0xFB, None),
            Op::Mul => self.vop(v, i.a, i.b, 1, 2, 0x40, None),
            Op::And => self.vop(v, i.a, i.b, 1, 1, 0xDB, None),
            Op::Or => self.vop(v, i.a, i.b, 1, 1, 0xEB, None),
            Op::Xor => self.vop(v, i.a, i.b, 1, 1, 0xEF, None),
            Op::IMax => self.vop(v, i.a, i.b, 1, 2, 0x3D, None),
            Op::IMin => self.vop(v, i.a, i.b, 1, 2, 0x39, None),
            Op::FAdd | Op::FSub | Op::FMul | Op::FDiv | Op::FMin | Op::FMax => self.vop(v, i.a, i.b, 1, 1, fop(i.op), None),
            Op::Shl | Op::Shr | Op::Sar => {
                if let Some(k) = self.vconst(i.b) {
                    // The destination goes in the second register field here.
                    let x = self.getv(i.a, XA);
                    let d = self.dstx(v);
                    let (op, ext) = match i.op { Op::Shl => (0x73, 6), Op::Shr => (0x73, 2), _ => (0x72, 4) };
                    self.a.evex(1, 1, true, 2, op, ext, d, Rm::R(x), Some(k as u8 & 63), 0, false, false, 64);
                    return self.putv(v, d);
                }
                self.vop(v, i.a, i.b, 1, 2, match i.op { Op::Shl => 0x47, Op::Shr => 0x45, _ => 0x46 }, None)
            }
            Op::FSqrt => self.vun(v, i.a, 1, 1, 0x51, None),
            Op::FRound(m) => self.vun(v, i.a, 1, 3, 0x09, Some(m | 8)),
            Op::I2F => self.vun(v, i.a, 2, 1, 0xE6, None),
            Op::F2I => self.vun(v, i.a, 1, 1, 0x7A, None),
            Op::FAbs | Op::FNeg => {
                let k = self.a.konst(if i.op == Op::FAbs { !(1 << 63) } else { 1 << 63 });
                let x = self.getv(i.a, XA);
                let d = self.dstx(v);
                self.a.evex(1, 1, true, 2, if i.op == Op::FAbs { 0xDB } else { 0xEF }, d, x, Rm::K(k), None, 0, false, true, 64);
                self.putv(v, d);
            }
            Op::VICmp(cc) | Op::VFCmp(cc) => {
                let k = if i.c == NONE { 0 } else { self.getk(i.c, 7) };
                let x = self.getv(i.a, XA);
                let (y, bc) = self.rmv(i.b);
                let d = self.dstk(v);
                if matches!(i.op, Op::VICmp(_)) {
                    let (op, p) = match cc { CC::Eq => (0x1F, 0), CC::Lt => (0x1F, 1), CC::Le => (0x1F, 2), CC::Ne => (0x1F, 4), CC::Ge => (0x1F, 5), CC::Gt => (0x1F, 6), CC::ULt => (0x1E, 1), CC::UGe => (0x1E, 5) };
                    self.a.evex(1, 3, true, 2, op, d, x, y, Some(p), k, false, bc, 64);
                } else {
                    let p = match cc { CC::Eq => 0, CC::Ne => 4, CC::Lt => 0x11, CC::Le => 0x12, CC::Ge => 0x1D, _ => 0x1E };
                    self.a.evex(1, 1, true, 2, 0xC2, d, x, y, Some(p), k, false, bc, 64);
                }
                self.putk(v, d);
            }
            Op::MAnd | Op::MOr | Op::MXor | Op::MAndNot => {
                let x = self.getk(i.a, 7);
                let y = self.getk(i.b, 0);
                let d = self.dstk(v);
                self.kop(match i.op { Op::MAnd => 0x41, Op::MOr => 0x45, Op::MXor => 0x47, _ => 0x42 }, true, d, x, y);
                self.putk(v, d);
            }
            Op::MNot => {
                let x = self.getk(i.a, 7);
                let d = self.dstk(v);
                self.kop(0x44, false, d, 0, x);
                self.putk(v, d);
            }
            Op::MOf => {
                let d = self.dstk(v);
                if self.konst(i.a) == Some(0) {
                    self.kop(0x47, true, d, d, d);
                } else {
                    let x = self.get(i.a, RAX);
                    // kmovb k, r32
                    self.a.vex(1, 1, false, 0, 0x92, d, 255, Rm::R(x), None);
                }
                self.putk(v, d);
            }
            Op::MAny => {
                let k = self.getk(i.a, 7);
                self.a.vex(1, 1, false, 0, 0x98, k, 255, Rm::R(k), None);
                self.setcc(v, CC_NE);
            }
            Op::VSign => {
                let x = self.getv(i.a, XA);
                let d = self.dstk(v);
                self.a.evex(2, 2, true, 2, 0x39, d, 255, Rm::R(x), None, 0, false, false, 64);
                self.putk(v, d);
            }
            Op::Blend => {
                let k = self.getk(i.c, 7);
                let x = self.getv(i.b, XA);
                let (y, bc) = self.rmv(i.a);
                let d = self.dstx(v);
                self.a.evex(1, 2, true, 2, 0x64, d, x, y, None, k, false, bc, 64);
                self.putv(v, d);
            }
            Op::AddM | Op::OrM | Op::Tern => {
                // The first operand is overwritten, so work aside if the others need the register.
                let d = self.dstx(v);
                let clash = [i.b, i.c].iter().any(|x| *x != NONE && *x != i.a && self.loc(*x) == Loc::X(d));
                let t = if clash { XA } else { d };
                let x = self.getv(i.a, t);
                self.vmov(t, x);
                if i.op == Op::Tern {
                    let b = self.getv(i.b, XB);
                    // Only one scratch register is left, and a spilled third operand needs none.
                    let (c, bc) = self.rmv(i.c);
                    self.a.evex(1, 3, true, 2, 0x25, t, b, c, Some(i.imm as u8), 0, false, bc, 64);
                } else {
                    let k = self.getk(i.c, 7);
                    let (b, bc) = self.rmv(i.b);
                    self.a.evex(1, 1, true, 2, if i.op == Op::AddM { 0xD4 } else { 0xEB }, t, t, b, None, k, false, bc, 64);
                }
                self.putv(v, t);
            }
            Op::VRed(k) => {
                // Halve the vector three times: 512, 256, 128 bits.
                let x = self.getv(i.a, XA);
                self.vmov(XA, x);
                let (pp, map, op) = match k { 0 => (1, 1, 0xD4), 1 => (1, 2, 0x3D), 2 => (1, 2, 0x39), 3 => (1, 1, 0x5F), 4 => (1, 1, 0x5D), 5 => (1, 1, 0xEB), _ => (1, 1, 0xDB) };
                for sh in [4u8, 2, 1] {
                    // valignq: bring the upper lanes down
                    self.a.evex(1, 3, true, 2, 0x03, XB, XA, Rm::R(XA), Some(sh), 0, false, false, 64);
                    self.a.evex(pp, map, true, 2, op, XA, XA, Rm::R(XB), None, 0, false, false, 64);
                }
                if i.cl == Cl::F {
                    self.putx(v, XA);
                } else {
                    let d = self.dst(v);
                    self.a.movq_rx(d, XA);
                    self.put(v, d);
                }
            }
            Op::FSumOrd => {
                let mut s = self.getx(i.a, XB);
                let x = self.getv(i.b, XA);
                let d = match self.loc(v) { Loc::X(r) if r != x => r, _ => XB };
                for l in 0..8u8 {
                    let y = if l == 0 { x } else {
                        self.a.evex(1, 3, true, 2, 0x03, XA, x, Rm::R(x), Some(if x == XA { 1 } else { l }), 0, false, false, 64);
                        XA
                    };
                    self.a.vex(3, 1, false, 0, 0x58, d, s, Rm::R(y), None);
                    s = d;
                }
                self.putx(v, d);
            }
            Op::Bail => {
                let k = self.getk(i.a, 7);
                self.a.vex(1, 1, false, 0, 0x98, k, 255, Rm::R(k), None);
                let l = self.stub(Stub::Bail);
                self.a.jcc(CC_NE, l);
            }
            Op::VLoad(_, scale, byte) => {
                let k = self.getk(i.c, 7);
                let a = self.mem(i.a, i.b, scale, i.imm);
                let d = self.dstx(v);
                if byte {
                    self.a.evex(1, 2, false, 2, 0x32, d, 255, Rm::M(a), None, k, true, false, 8);
                } else {
                    self.a.evex(1, 1, true, 2, 0x10, d, 255, Rm::M(a), None, k, true, false, 64);
                }
                self.putv(v, d);
            }
            Op::VGather(_, scale, _) => {
                // Gathering clears its mask and merges into the destination.
                let k = self.getk(i.c, 7);
                if k != 7 {
                    self.a.vex(0, 1, false, 0, 0x90, 7, 255, Rm::R(k), None);
                }
                let b = self.get(i.a, RAX);
                let x = self.getv(i.b, XB);
                let d = match self.loc(v) { Loc::X(r) if r != x => r, _ => XA };
                self.a.evex(1, 1, true, 2, 0xEF, d, d, Rm::R(d), None, 0, false, false, 64);
                self.a.evex(1, 2, true, 2, 0x91, d, 255, Rm::M(M { base: b, idx: Some((x, scale)), disp: i.imm as i32 }), None, 7, false, false, 8);
                self.putv(v, d);
            }
            Op::VStore(_, scale, byte) => {
                let p = self.f.pool_args(&i).to_vec();
                let k = self.getk(p[3], 7);
                let x = self.getv(p[2], XA);
                let a = self.mem(p[0], p[1], scale, i.imm);
                if byte {
                    self.a.evex(2, 2, false, 2, 0x32, x, 255, Rm::M(a), None, k, false, false, 8);
                } else {
                    self.a.evex(1, 1, true, 2, 0x11, x, 255, Rm::M(a), None, k, false, false, 64);
                }
            }
            _ => unreachable!("v{} {:?}", v, i),
        }
    }
}

fn fop(o: Op) -> u8 {
    match o { Op::FAdd => 0x58, Op::FMul => 0x59, Op::FSub => 0x5C, Op::FMin => 0x5D, Op::FDiv => 0x5E, _ => 0x5F }
}
