//! Turns compiled functions into executable memory and runs them.

use crate::emit::emit_all;
use crate::hir::*;
use crate::lower::{program, Options, TrapKind, Unit};
use crate::rt::ctx::{self, Ctx};
use crate::rt::*;
use crate::x64::*;

extern "C" {
    fn mmap(a: *mut u8, len: usize, prot: i32, flags: i32, fd: i32, off: i64) -> *mut u8;
    fn mprotect(a: *mut u8, len: usize, prot: i32) -> i32;
}

pub struct Image {
    pub entry: Vec<usize>,
    pub enter: usize,
    pub unwind: usize,
    pub bytes: usize,
}

/// `enter(ctx, function, a, b, c, d)` calls compiled code and returns 1 if it stopped early.
fn thunk(a: &mut Asm) -> (usize, usize) {
    while a.b.len() % 16 != 0 {
        a.u8(0xCC);
    }
    let enter = a.b.len();
    for r in [3u8, 5, 12, 13, 14, 15] {
        a.push(r);
    }
    a.mov(15, Rm::R(RDI));
    a.op(&[0xFF], 6, m(15, ctx::ENTRY_RSP as i32));
    a.mov_mr(M { base: 15, idx: None, disp: ctx::ENTRY_RSP as i32 }, RSP);
    a.mov(RAX, Rm::R(RSI));
    // (rdx, rcx, r8, r9) become the compiled convention's (rdi, rsi, rcx, r8).
    a.mov(RDI, Rm::R(RDX));
    a.mov(RSI, Rm::R(RCX));
    a.mov(RCX, Rm::R(8));
    a.mov(8, Rm::R(9));
    a.call_r(RAX);
    a.mov_ri(RAX, 0);
    let out = a.label();
    a.jmp(out);
    let unwind = a.b.len();
    a.vzeroupper();
    a.mov_ri(RAX, 1);
    a.bind(out);
    a.mov(RSP, m(15, ctx::ENTRY_RSP as i32));
    a.op(&[0x8F], 0, m(15, ctx::ENTRY_RSP as i32));
    for r in [15u8, 14, 13, 12, 5, 3] {
        a.pop(r);
    }
    a.ret();
    for (p, l) in std::mem::take(&mut a.fix) {
        let d = (a.labels[l as usize] as i64 - (p as i64 + 4)) as i32;
        a.b[p..p + 4].copy_from_slice(&d.to_le_bytes());
    }
    (enter, unwind)
}

pub fn build(u: &mut Unit, wide: bool) -> Image {
    let mut c = emit_all(&mut u.funcs, wide);
    let (enter, unwind) = thunk(&mut c.asm);
    let n = c.asm.b.len();
    if let Some(f) = std::env::var_os("SANGAM_DUMP") {
        let _ = std::fs::write(f, &c.asm.b);
    }
    unsafe {
        let p = mmap(std::ptr::null_mut(), n.max(4096), 3, 0x22, -1, 0);
        assert!(p as isize != -1, "can't map memory for code");
        std::ptr::copy_nonoverlapping(c.asm.b.as_ptr(), p, n);
        assert!(mprotect(p, n.max(4096), 5) == 0, "can't make code executable");
        let p = p as usize;
        Image { entry: c.entry.iter().map(|e| e + p).collect(), enter: enter + p, unwind: unwind + p, bytes: n }
    }
}

/// Makes a piece of code of its own ready to run: labels, constants, memory. Gives its address.
pub fn finish(mut a: Asm) -> Option<usize> {
    for (p, l) in std::mem::take(&mut a.fix) {
        let d = (a.labels[l as usize] as i64 - (p as i64 + 4)) as i32;
        a.b[p..p + 4].copy_from_slice(&d.to_le_bytes());
    }
    a.b.resize(a.b.len().next_multiple_of(64), 0xCC);
    let base = a.b.len();
    for (p, after, off) in std::mem::take(&mut a.kfix) {
        let d = ((base + off as usize) as i64 - (p as i64 + 4 + after as i64)) as i32;
        a.b[p..p + 4].copy_from_slice(&d.to_le_bytes());
    }
    for k in std::mem::take(&mut a.pool) {
        a.u64(k);
    }
    unsafe {
        let p = mmap(std::ptr::null_mut(), a.b.len(), 3, 0x22, -1, 0);
        if p as isize == -1 {
            return None;
        }
        std::ptr::copy_nonoverlapping(a.b.as_ptr(), p, a.b.len());
        (mprotect(p, a.b.len(), 5) == 0).then_some(p as usize)
    }
}

pub struct Failure {
    pub span: crate::diag::Span,
    pub code: &'static str,
    pub msg: String,
}
pub struct Prog {
    pub unit: Unit,
    pub image: Image,
    pub shared: &'static Shared,
    pub main: Option<usize>,
}

pub fn load(h: &Hir, opt: &Options, src: &str, threads: usize, cache: bool) -> Prog {
    let mut u = program(h, opt, src);
    let img = build(&mut u, simd::has_avx512());
    let flows = std::mem::take(&mut u.flows).into_iter().map(|f| FlowRt {
        entry: img.entry[f.func], ventry: f.vfunc.map(|v| img.entry[v]).unwrap_or(0), caps: f.caps, rec: f.src.as_ref().map(|s| s.rec).unwrap_or(VOID),
        plan: f.src.map(|s| scan::Plan::new(&h.types, &s.kind, s.rec, &s.need, s.skip)), site: 0, code: f.code, group: f.group,
        cached: !f.opens && f.accs.iter().all(|a| crate::cache::storable(&a.1)), seen: cache && crate::cache::flow_dir(f.code).is_some_and(|d| d.exists()),
        lets_go: f.opens && f.accs.iter().all(|a| crate::cache::storable(&a.1)),
        accs: f.accs,
    }).collect();
    let shared = Box::leak(Box::new(Shared {
        types: h.types.clone(), flows, srcs: u.srcs.iter().map(|s| (scan::Plan::new(&h.types, &s.kind, s.rec, &s.need, s.skip), s.rec, s.stays)).collect(), sorts: std::mem::take(&mut u.sorts),
        enter: img.enter, unwind: img.unwind as u64, threads, stack: 200 << 20, files: Default::default(), cache, replaced: Default::default(), reused: Default::default(), ran: Default::default(), wide: Default::default(), shared_used: Default::default(), access: Default::default(), held: Default::default(), odd: Default::default(), told: Default::default(),
    }));
    Prog { unit: u, image: img, shared, main: h.main.map(|m| m as usize) }
}

impl Prog {
    /// Runs function `f` with ready-made argument words.
    pub fn call(&self, c: &mut Ctx, f: usize, args: &[(i64, bool)]) -> Result<(), Failure> {
        // Arguments of `main` go through a small stub: put them where the convention wants them.
        let mut a = Asm { old: simd::level() == 0, ..Asm::default() };
        let (mut ni, mut nf) = (0usize, 0usize);
        for (v, fl) in args {
            if *fl {
                a.mov_ri_keep(RAX, *v);
                if nf < 8 { a.movq_xr(nf as u8, RAX) } else { a.mov_mr(M { base: 15, idx: None, disp: (ctx::ARGS + 256 + nf * 8) as i32 }, RAX) }
                nf += 1;
            } else {
                if ni < 7 { a.mov_ri_keep([7u8, 6, 1, 8, 9, 10, 11][ni], *v) } else {
                    a.mov_ri_keep(RAX, *v);
                    a.mov_mr(M { base: 15, idx: None, disp: (ctx::ARGS + ni * 8) as i32 }, RAX);
                }
                ni += 1;
            }
        }
        a.mov_ri_keep(RAX, self.image.entry[f] as i64);
        a.b.extend_from_slice(&[0xFF, 0xE0]);
        let r = unsafe {
            let p = mmap(std::ptr::null_mut(), 4096, 3, 0x22, -1, 0);
            std::ptr::copy_nonoverlapping(a.b.as_ptr(), p, a.b.len());
            mprotect(p, 4096, 5);
            let e: extern "C" fn(*mut Ctx, usize, i64, i64, i64, i64) -> u64 = std::mem::transmute(self.image.enter);
            e(c, p as usize, 0, 0, 0, 0)
        };
        let cut = crate::rt::file::cut();
        if r == 0 {
            // What has been printed was made of a text that isn't all there.
            let Some(msg) = cut else { return Ok(()) };
            c.out.clear();
            return Err(Failure { span: Default::default(), code: "R004", msg });
        }
        let site = if c.inner_site != 0 { c.inner_site } else { c.trap_site };
        let mut f = Failure { span: Default::default(), code: "R000", msg: c.msg.take().unwrap_or_default() };
        if site == -1 {
            f.code = "R010";
            f.msg = "too many nested calls: the stack is full".into();
        } else if let Some(t) = self.unit.traps.get(site as usize) {
            f.span = t.span;
            match &t.kind {
                TrapKind::Index => {
                    f.code = "R001";
                    f.msg = format!("index {} is out of range: there are {} elements", c.trap_a, c.trap_b);
                }
                TrapKind::Overflow(o) => {
                    f.code = "R002";
                    f.msg = match *o { "int" => "this float doesn't fit in an int".into(), o => format!("`{}` overflowed: the result doesn't fit in a 64-bit int", o) };
                }
                TrapKind::DivZero => {
                    f.code = "R003";
                    f.msg = "division by zero".into();
                }
                _ => f.code = "R004",
            }
        }
        if let Some(m) = cut {
            f.code = "R004";
            f.msg = m;
        }
        c.trapped = 0;
        c.trap_site = 0;
        c.inner_site = 0;
        Err(f)
    }
}
