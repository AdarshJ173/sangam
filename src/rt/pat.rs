//! Machine code for `scan` patterns.
//!
//! A line's fields hang together in a chain: where one ends says where the next begins. Loading memory
//! at each link would make the processor wait at each link, so three fields at a time are found in bit
//! masks of the next 64 bytes, one mask for each byte that a text begins with. All that a general reader
//! would look up on the way is known here, so a field takes some ten instructions.

use super::scan::Step;
use super::simd;
use crate::hir::*;
use crate::x64::*;

/// Reads the line at `p` into `out`. Gives the line's end; with the top bit set if the line doesn't
/// fit; or 0 if the general reader has to look at it.
pub type LineFn = unsafe extern "C" fn(p: *const u8, end: *const u8, out: *mut i64) -> u64;
pub const MISS: u64 = 1 << 63;

unsafe extern "C" fn int(p: *const u8, n: usize, out: *mut i64) -> u64 {
    simd::int_in(p, n).map(|v| *out = v).is_some() as u64
}
unsafe extern "C" fn float(p: *const u8, n: usize, out: *mut i64) -> u64 {
    simd::float_in(p, n).map(|v| *out = v.to_bits() as i64).is_some() as u64
}

// Where things are kept.
const OUT: u8 = RDX;
/// The line end.
const LINE: u8 = 8;
/// The 64 bytes that the masks are about, and where the current field begins in them.
const W: u8 = 10;
const O: u8 = RBX;
/// The masks of up to three different bytes.
const MASKS: [u8; 3] = [RCX, RDI, RSI];
/// The current field's address and length.
const Q: u8 = 9;
const N: u8 = RAX;
const T: u8 = 11;
const U: u8 = RBP;

const B: u8 = 2;
const AE: u8 = 3;
const E: u8 = 4;
const NE: u8 = 5;
const A: u8 = 7;

struct Gen {
    a: Asm,
    wide: bool,
    miss: u32,
    /// Code for what happens less often, kept out of the way.
    rare: Vec<Rare>,
}
enum Rare {
    /// Byte number `k` of `set` isn't in the window any more, or the text after it is another.
    Far { far: u32, next: u32, back: u32, set: Vec<u8>, k: usize },
    Hard { at: u32, back: u32, slot: i32 },
}
fn at(base: u8, disp: i32) -> M {
    M { base, idx: None, disp }
}
fn sum(base: u8, i: u8, disp: i32) -> M {
    M { base, idx: Some((i, 1)), disp }
}
impl Gen {
    /// Loads the 64 bytes at `[p]` for `mask`.
    fn window(&mut self, p: u8) {
        if self.wide {
            // Registers from 16 up leave nothing behind that would slow down other code.
            self.a.evex(3, 1, false, 2, 0x6F, 16, 255, Rm::M(at(p, 0)), None, 0, false, false, 64);
        } else {
            self.y(|a| a.vex(2, 1, false, 0, 0x6F, 0, 255, Rm::M(at(p, 0)), None));
            self.y(|a| a.vex(2, 1, false, 0, 0x6F, 1, 255, Rm::M(at(p, 32)), None));
        }
    }
    /// Where byte `c` stands in them, as bits in register `r`.
    fn mask(&mut self, r: u8, c: u8) {
        let k = self.a.konst8([c as u64 * 0x0101010101010101; 8]);
        if self.wide {
            self.a.evex(1, 1, false, 2, 0x74, 1, 16, Rm::K(k), None, 0, false, false, 64);
            // kmovq r, k1
            self.a.b.extend_from_slice(&[0xC4, 0xE1, 0xFB, 0x93, 0xC1 | r << 3]);
        } else {
            for (x, r) in [(0, r), (1, U)] {
                self.y(|a| a.vex(1, 1, false, 0, 0x74, 2, x, Rm::K(k), None));
                self.y(|a| a.vex(1, 1, false, 0, 0xD7, r, 255, Rm::R(2), None));
            }
            self.a.sh_i(4, U, 32);
            self.a.alu(1, r, Rm::R(U));
        }
    }
    /// The 32-byte form of an instruction.
    fn y(&mut self, f: impl Fn(&mut Asm)) {
        let i = self.a.b.len();
        f(&mut self.a);
        let two = self.a.b[i] == 0xC5;
        self.a.b[i + 2 - two as usize] |= 4;
    }
    /// tzcnt rax, rax
    fn first(&mut self) {
        self.a.b.extend_from_slice(&[0xF3, 0x48, 0x0F, 0xBC, 0xC0]);
    }
    /// Goes to `no` unless `text[from..]` stands at `p + from`.
    fn text(&mut self, p: M, text: &[u8], from: usize, no: u32) {
        let n = text.len();
        let mut i = from;
        while i < n {
            // Four bytes, two or one; a few again if that saves a comparison.
            let (i0, w) = if n - i >= 4 { (i, 4) } else if n >= 4 && n - i > 1 { (n - 4, 4) } else if n - i >= 2 { (i, 2) } else if n >= 2 { (n - 2, 2) } else { (i, 1) };
            self.a.cmp_mi(M { disp: p.disp + i0 as i32, ..p }, &text[i0..i0 + w], U);
            self.a.jcc(NE, no);
            i = i0 + w;
        }
    }
    /// `f(Q, N, out + slot)`; the line doesn't fit if it says 0.
    fn call(&mut self, f: usize, slot: i32) {
        if !self.wide {
            self.a.vzeroupper();
        }
        let keep = [RSI, RDX, LINE, Q, W, RAX, RDI, RCX];
        for r in keep {
            self.a.push(r);
        }
        // The stack, a multiple of 16 before this was called, holds three words more and these eight.
        self.a.alu_i(5, Rm::R(RSP), 8);
        self.a.mov(RDI, Rm::R(Q));
        self.a.mov(RSI, Rm::R(N));
        self.a.alu_i(0, Rm::R(RDX), slot);
        self.a.mov_ri_keep(RAX, f as i64);
        self.a.call_r(RAX);
        self.a.alu_i(0, Rm::R(RSP), 8);
        self.a.mov(T, Rm::R(RAX));
        for r in keep.into_iter().rev() {
            self.a.pop(r);
        }
        self.a.test(T, T);
        self.a.jcc(E, self.miss);
    }
    /// Stores the field of `N` bytes at `Q`.
    fn field(&mut self, ty: Ty, slot: i32) {
        if ty == STR {
            self.a.mov_mr(at(OUT, slot), Q);
            self.a.mov_mr(at(OUT, slot + 8), N);
        } else if ty == FLOAT {
            self.call(float as *const () as usize, slot);
        } else if ty == INT {
            let (hard, back) = (self.a.label(), self.a.label());
            self.rare.push(Rare::Hard { at: hard, back, slot });
            // One to eight digits.
            self.a.mov(T, Rm::R(N));
            self.a.un(3, Rm::R(T));
            self.a.alu_i(7, Rm::R(T), -8);
            self.a.jcc(B, hard);
            // Digits as values, the last one in the top byte, zeros below the first.
            let k = |a: &mut Asm, x: u64| Rm::K(a.konst(x));
            self.a.sh_i(4, T, 3);
            let c = k(&mut self.a, 0x3030303030303030);
            self.a.mov(U, c);
            self.a.alu(6, U, Rm::M(at(Q, 0)));
            self.a.shx(1, U, Rm::R(U), T);
            // Anything above 9 sets a top bit here.
            let c = k(&mut self.a, 0x7676767676767676);
            self.a.mov(T, c);
            self.a.alu(0, T, Rm::R(U));
            self.a.alu(1, T, Rm::R(U));
            let c = k(&mut self.a, 0x8080808080808080);
            self.a.op(&[0x85], T, c);
            self.a.jcc(NE, hard);
            // Pairs, fours, eights.
            self.a.imul_i(U, Rm::R(U), 2561);
            self.a.sh_i(5, U, 8);
            let c = k(&mut self.a, 0x00FF00FF00FF00FF);
            self.a.alu(4, U, c);
            self.a.imul_i(U, Rm::R(U), 6553601);
            self.a.sh_i(5, U, 16);
            let c = k(&mut self.a, 0x0000FFFF0000FFFF);
            self.a.alu(4, U, c);
            let c = k(&mut self.a, 42949672960001);
            self.a.imul(U, c);
            self.a.sh_i(5, U, 32);
            self.a.mov_mr(at(OUT, slot), U);
            self.a.bind(back);
        }
    }
    fn rare(&mut self, r: Rare) {
        match r {
            Rare::Far { far, next, back, set, k } => {
                let (go, look, got) = (self.a.label(), self.a.label(), self.a.label());
                self.a.bind(next);
                self.a.lea(T, sum(W, T, 1));
                self.a.lea(Q, sum(W, O, 0));
                self.a.jmp(go);
                self.a.bind(far);
                // After the window, or after a text that reaches beyond it.
                self.a.lea(T, at(W, 64));
                self.a.lea(Q, sum(W, O, 0));
                self.a.alu(7, T, Rm::R(Q));
                self.a.cmov(B, T, Rm::R(Q));
                self.a.bind(go);
                self.a.bind(look);
                self.a.alu(7, T, Rm::R(LINE));
                self.a.jcc(AE, self.miss);
                self.window(T);
                self.mask(RAX, set[k]);
                self.a.test(RAX, RAX);
                self.a.jcc(NE, got);
                self.a.alu_i(0, Rm::R(T), 64);
                self.a.jmp(look);
                // The window is here now; the field began before it.
                self.a.bind(got);
                self.first();
                for (i, c) in set.iter().enumerate() {
                    self.mask(MASKS[i], *c);
                }
                self.a.mov(W, Rm::R(T));
                self.a.mov(O, Rm::R(Q));
                self.a.alu(5, O, Rm::R(T));
                self.a.alu(5, RAX, Rm::R(O));
                self.a.jmp(back);
            }
            Rare::Hard { at, back, slot } => {
                self.a.bind(at);
                self.call(int as *const () as usize, slot);
                self.a.jmp(back);
            }
        }
    }
    fn leave(&mut self) {
        if !self.wide {
            self.a.vzeroupper();
        }
        self.a.pop(RBP);
        self.a.pop(RBX);
        self.a.ret();
    }
}

pub fn compile(prefix: &[u8], steps: &[Step], closed: bool, level: u8) -> Option<LineFn> {
    // Reading a little past the end of a file is fine, but only a little.
    if level == 0 || prefix.len() > 40 || steps.iter().any(|s| !matches!(s.ty, VOID | STR | INT | FLOAT) || s.text.len() > 40) {
        return None;
    }
    let mut g = Gen { a: Asm::default(), wide: level == 2, miss: 0, rare: vec![] };
    g.miss = g.a.label();
    let miss = g.miss;
    let (again, found, other) = (g.a.label(), g.a.label(), g.a.label());
    g.a.push(RBX);
    g.a.push(RBP);
    g.a.mov(W, Rm::R(RDI));
    // The processor fetches ahead by itself, but not far enough for this speed.
    for d in [2048u32, 2048 + 64] {
        // prefetcht0 [rdi + d]
        g.a.b.extend_from_slice(&[0x0F, 0x18, 0x8F]);
        g.a.u32(d);
    }
    // The line's end. One at the very end of the piece is left to the general reader.
    g.a.bind(again);
    g.window(RDI);
    g.mask(RAX, b'\n');
    g.a.test(RAX, RAX);
    g.a.jcc(NE, found);
    g.a.alu_i(0, Rm::R(RDI), 64);
    g.a.alu(7, RDI, Rm::R(RSI));
    g.a.jcc(AE, other);
    g.a.jmp(again);
    g.a.bind(found);
    g.first();
    g.a.lea(LINE, sum(RDI, RAX, 0));
    g.a.alu(7, LINE, Rm::R(RSI));
    g.a.jcc(AE, other);
    g.text(at(W, 0), prefix, 0, miss);
    if !prefix.is_empty() {
        g.a.alu_i(0, Rm::R(W), prefix.len() as i32);
    }
    // Is the current place `W + O`, or `W` itself?
    let mut fresh = true;
    let mut i = 0;
    while i < steps.len() && !steps[i].text.is_empty() {
        // The next few fields that one window is for.
        let mut set: Vec<u8> = vec![];
        let mut n = 0;
        while i + n < steps.len() && n < 3 && !steps[i + n].text.is_empty() {
            let c = steps[i + n].text[0];
            if !set.contains(&c) {
                set.push(c);
            }
            n += 1;
        }
        if !fresh {
            g.a.alu(0, W, Rm::R(O));
            g.a.alu(7, W, Rm::R(LINE));
            g.a.jcc(A, miss);
        }
        g.window(W);
        for (k, c) in set.iter().enumerate() {
            g.mask(MASKS[k], *c);
        }
        for (j, s) in steps[i..i + n].iter().enumerate() {
            let k = set.iter().position(|c| *c == s.text[0]).unwrap();
            let (far, next, back) = (g.a.label(), g.a.label(), g.a.label());
            if j == 0 {
                g.a.mov_ri(O, 0);
                g.a.mov(RAX, Rm::R(MASKS[k]));
            } else {
                g.a.alu_i(7, Rm::R(O), 63);
                g.a.jcc(A, far);
                g.a.shx(3, RAX, Rm::R(MASKS[k]), O);
            }
            g.a.test(RAX, RAX);
            g.a.jcc(E, far);
            g.first();
            g.a.bind(back);
            g.rare.push(Rare::Far { far, next, back, set: set.clone(), k });
            // The rest of the text. It never holds a line end, so if it starts before that it ends before it.
            g.a.lea(T, sum(O, RAX, 0));
            g.text(sum(W, T, 0), &s.text, 1, next);
            if s.ty != VOID {
                g.a.lea(Q, sum(W, O, 0));
                if s.ty == INT {
                    // `T` and `N` are about to be used for the number.
                    g.a.lea(O, sum(O, RAX, s.text.len() as i32));
                }
                g.field(s.ty, s.slot as i32 * 8);
            }
            if s.ty != INT {
                g.a.lea(O, sum(O, RAX, s.text.len() as i32));
            }
        }
        fresh = false;
        i += n;
    }
    if !fresh {
        g.a.alu(0, W, Rm::R(O));
        g.a.alu(7, W, Rm::R(LINE));
        g.a.jcc(A, miss);
    }
    let hit = g.a.label();
    if let Some(s) = steps.get(i).filter(|s| s.ty != VOID) {
        let plain = g.a.label();
        g.a.mov(Q, Rm::R(W));
        g.a.mov(N, Rm::R(LINE));
        g.a.alu(5, N, Rm::R(Q));
        g.a.jcc(E, plain);
        g.a.cmp_mi(at(LINE, -1), b"\r", U);
        g.a.jcc(NE, plain);
        g.a.alu_i(5, Rm::R(N), 1);
        g.a.bind(plain);
        g.field(s.ty, s.slot as i32 * 8);
    }
    if closed {
        g.a.alu(7, W, Rm::R(LINE));
        g.a.jcc(E, hit);
        g.a.cmp_mi(at(W, 0), b"\r", U);
        g.a.jcc(NE, miss);
        g.a.alu_i(0, Rm::R(W), 1);
        g.a.alu(7, W, Rm::R(LINE));
        g.a.jcc(NE, miss);
    }
    g.a.bind(hit);
    g.a.mov(RAX, Rm::R(LINE));
    g.leave();
    g.a.bind(miss);
    g.a.mov_ri_keep(RAX, MISS as i64);
    g.a.alu(1, RAX, Rm::R(LINE));
    g.leave();
    g.a.bind(other);
    g.a.mov_ri(RAX, 0);
    g.leave();
    for r in std::mem::take(&mut g.rare) {
        g.rare(r);
    }
    crate::run::finish(g.a).map(|p| unsafe { std::mem::transmute::<usize, LineFn>(p) })
}
