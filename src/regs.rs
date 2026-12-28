//! Linear-scan register allocation over whole live intervals.

use crate::ir::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Loc {
    None,
    R(u8),
    X(u8),
    K(u8),
    /// Byte offset of a spill slot from the start of the spill area.
    S(u32),
}

pub struct Alloc {
    pub loc: Vec<Loc>,
    pub spill: u32,
    pub used: u16,
    /// Compares emitted together with the branch or select that uses them.
    pub fused: Vec<bool>,
}

/// Saved by the callee, so usable for values that live across calls.
const SAVED: [u8; 5] = [3, 5, 12, 13, 14];
const FREE: [u8; 7] = [1, 6, 7, 8, 9, 10, 11];

pub fn is_const(o: Op) -> bool {
    matches!(o, Op::ConstI | Op::ConstF)
}

#[derive(Clone, Copy)]
struct Iv {
    v: V,
    lo: u32,
    hi: u32,
    w: f32,
    call: bool,
    cl: Cl,
}

pub fn alloc(f: &mut Func, wide: bool) -> Alloc {
    let n = f.insts.len();
    // Bounds checks have done their job of ordering the loads: their value is the index itself.
    let mut same: Vec<V> = (0..n as V).collect();
    for &b in &f.order {
        for &v in &f.blocks[b as usize].insts {
            if f.insts[v as usize].op == Op::Bounds {
                let mut a = f.insts[v as usize].a;
                while same[a as usize] != a {
                    a = same[a as usize];
                }
                same[v as usize] = a;
            }
        }
    }
    let r = |v: &mut V| {
        if *v != NONE {
            *v = same[*v as usize]
        }
    };
    for i in f.insts.iter_mut() {
        if !matches!(i.op, Op::CallRt(_) | Op::Call | Op::VStore(..)) {
            r(&mut i.a);
            r(&mut i.b);
            r(&mut i.c);
        }
    }
    f.pool.iter_mut().for_each(r);
    for b in f.blocks.iter_mut() {
        match &mut b.term {
            Term::Jmp(_, a) | Term::Ret(a) => a.iter_mut().for_each(r),
            Term::Br(c, ..) => r(c),
            _ => {}
        }
    }

    let nb = f.blocks.len();
    let mut pos = vec![usize::MAX; nb];
    for (i, b) in f.order.iter().enumerate() {
        pos[*b as usize] = i;
    }
    // Use counts decide which compares can be fused.
    let mut uses = vec![0u32; n];
    let mut user = vec![(NONE, false); n];
    let mut home = vec![0 as B; n];
    for &b in &f.order {
        for &v in &f.blocks[b as usize].insts {
            home[v as usize] = b;
            let sel = f.insts[v as usize].op == Op::Select;
            let cond = f.insts[v as usize].a;
            f.args(v, |x| {
                uses[x as usize] += 1;
                user[x as usize] = (b, sel && x == cond);
            });
        }
        match &f.blocks[b as usize].term {
            Term::Jmp(_, a) | Term::Ret(a) => a.iter().for_each(|x| {
                uses[*x as usize] += 1;
                user[*x as usize] = (b, false);
            }),
            Term::Br(c, ..) => {
                uses[*c as usize] += 1;
                user[*c as usize] = (b, true);
            }
            _ => {}
        }
    }
    let fused: Vec<bool> = (0..n)
        .map(|v| uses[v] == 1 && user[v].1 && user[v].0 == home[v] && matches!(f.insts[v].op, Op::ICmp(_) | Op::FCmp(CC::Lt | CC::Le | CC::Gt | CC::Ge) | Op::MAny))
        .collect();

    // Positions: two per instruction; uses at the even one, definitions at the odd one.
    let mut start = vec![0u32; nb];
    let mut end = vec![0u32; nb];
    let mut p = 0u32;
    let mut calls = vec![];
    for &b in &f.order {
        start[b as usize] = p;
        p += 2;
        for &v in &f.blocks[b as usize].insts {
            if matches!(f.insts[v as usize].op, Op::CallRt(_) | Op::Call) {
                calls.push(p);
            }
            p += 2;
        }
        end[b as usize] = p;
        p += 2;
    }
    let words = n.div_ceil(64);
    let mut live = vec![0u64; nb * words];
    let mut lo = vec![u32::MAX; n];
    let mut hi = vec![0u32; n];
    let mut wt = vec![0f32; n];
    let mut cur = vec![0u64; words];
    // Last block that jumps back to each header.
    let mut back = vec![0usize; nb];
    for (i, &b) in f.order.iter().enumerate() {
        f.succs(b, |s| {
            if pos[s as usize] <= i {
                back[s as usize] = back[s as usize].max(i)
            }
        });
    }
    // So do vectors with the same constant in every lane: they are broadcast where they are used.
    let consts: Vec<bool> = f.insts.iter().map(|i| is_const(i.op) || i.op == Op::Splat && is_const(f.insts[i.a as usize].op)).collect();
    for (i, &b) in f.order.iter().enumerate().rev() {
        let bu = b as usize;
        cur.iter_mut().for_each(|x| *x = 0);
        f.succs(b, |s| {
            for k in 0..words {
                cur[k] |= live[s as usize * words + k];
            }
        });
        let dep = 8f32.powi(f.blocks[bu].depth.min(8) as i32);
        for k in 0..words {
            let mut x = cur[k];
            while x != 0 {
                let v = k * 64 + x.trailing_zeros() as usize;
                x &= x - 1;
                lo[v] = lo[v].min(start[bu]);
                hi[v] = hi[v].max(end[bu] + 1);
            }
        }
        macro_rules! use_at {
            ($v:expr, $p:expr) => {{
                let mut one = |v: V| {
                    let v = v as usize;
                    if !consts[v] {
                        cur[v / 64] |= 1 << (v % 64);
                        lo[v] = lo[v].min(start[bu]);
                        hi[v] = hi[v].max($p);
                        wt[v] += dep;
                    }
                };
                let v: V = $v;
                if fused[v as usize] {
                    f.args(v, &mut one);
                } else {
                    one(v)
                }
            }};
        }
        match &f.blocks[bu].term {
            Term::Jmp(_, a) | Term::Ret(a) => {
                for &x in a {
                    use_at!(x, end[bu]);
                }
            }
            Term::Br(c, ..) => use_at!(*c, end[bu]),
            _ => {}
        }
        let mut q = end[bu];
        for &v in f.blocks[bu].insts.iter().rev() {
            q -= 2;
            let u = v as usize;
            if fused[u] || consts[u] {
                continue;
            }
            lo[u] = q + 1;
            hi[u] = hi[u].max(q + 1);
            wt[u] += dep;
            cur[u / 64] &= !(1 << (u % 64));
            f.args(v, |x| use_at!(x, q));
        }
        for &v in &f.blocks[bu].params {
            let u = v as usize;
            lo[u] = start[bu] + 1;
            hi[u] = hi[u].max(start[bu] + 1);
            wt[u] += dep;
            cur[u / 64] &= !(1 << (u % 64));
        }
        if back[bu] >= i && back[bu] > 0 || back[bu] == i && f_self_loop(f, b) {
            // Everything live into a loop stays live until its last block ends.
            let e = end[f.order[back[bu]] as usize] + 1;
            for k in 0..words {
                let mut x = cur[k];
                while x != 0 {
                    let v = k * 64 + x.trailing_zeros() as usize;
                    x &= x - 1;
                    hi[v] = hi[v].max(e);
                }
            }
        }
        live[bu * words..(bu + 1) * words].copy_from_slice(&cur);
    }

    let mut ivs: Vec<Iv> = vec![];
    for v in 0..n {
        if lo[v] == u32::MAX || consts[v] || fused[v] || uses[v] == 0 && f.insts[v].op != Op::Param {
            continue;
        }
        let k = calls.partition_point(|c| *c <= lo[v]);
        let call = calls.get(k).is_some_and(|c| *c < hi[v]);
        ivs.push(Iv { v: v as V, lo: lo[v], hi: hi[v], w: wt[v] / (hi[v] - lo[v] + 4) as f32, call, cl: f.insts[v].cl });
    }
    ivs.sort_by_key(|i| i.lo);

    // A value passed to a block parameter would like the parameter's register, and the reverse.
    let mut hint = vec![NONE; n];
    for &b in &f.order {
        if let Term::Jmp(t, a) = &f.blocks[b as usize].term {
            for (p, x) in f.blocks[*t as usize].params.iter().zip(a) {
                if hint[*x as usize] == NONE {
                    hint[*x as usize] = *p;
                }
                if hint[*p as usize] == NONE {
                    hint[*p as usize] = *x;
                }
            }
        }
    }

    let mut loc = vec![Loc::None; n];
    let mut spill = 0u32;
    let mut used = 0u16;
    let mut act: [Vec<Iv>; 3] = [vec![], vec![], vec![]];
    // Bit sets of free registers.
    let mut fr = [0u32; 3];
    for r in SAVED.iter().chain(&FREE) {
        fr[0] |= 1 << r;
    }
    fr[1] = if wide { 0x3FFF_3FFF } else { 0x3FFF };
    fr[2] = 0b0111_1110;
    let reg = |l: Loc| match l {
        Loc::R(r) | Loc::X(r) | Loc::K(r) => r,
        _ => unreachable!(),
    };
    for iv in ivs {
        let c = match iv.cl { Cl::I => 0, Cl::F | Cl::V => 1, Cl::M => 2 };
        for k in 0..3 {
            let (a, f) = (&mut act[k], &mut fr[k]);
            a.retain(|x| {
                let keep = x.hi >= iv.lo;
                if !keep {
                    *f |= 1 << reg(loc[x.v as usize]);
                }
                keep
            });
        }
        let mk = |r: u8| match c { 0 => Loc::R(r), 1 => Loc::X(r), _ => Loc::K(r) };
        let ok: u32 = match (c, iv.call) {
            (0, true) => SAVED.iter().map(|r| 1 << r).sum(),
            (_, true) => 0,
            _ => u32::MAX,
        };
        let new_slot = |spill: &mut u32| {
            let s = if iv.cl == Cl::V { 64 } else { 8 };
            *spill += s;
            Loc::S(*spill - s)
        };
        if ok == 0 {
            loc[iv.v as usize] = new_slot(&mut spill);
            continue;
        }
        let avail = fr[c] & ok;
        if avail != 0 {
            let h = hint[iv.v as usize];
            let want = if h != NONE { match loc[h as usize] { Loc::R(r) | Loc::X(r) | Loc::K(r) => 1u32 << r, _ => 0 } } else { 0 };
            let cheap: u32 = if c == 0 && !iv.call { FREE.iter().map(|r| 1u32 << r).sum() } else { u32::MAX };
            let set = if avail & want != 0 { avail & want } else if avail & cheap != 0 { avail & cheap } else { avail };
            let r = set.trailing_zeros() as u8;
            fr[c] &= !(1 << r);
            loc[iv.v as usize] = mk(r);
            if c == 0 {
                used |= 1 << r;
            }
            act[c].push(iv);
            continue;
        }
        // Give the register to whoever uses it more.
        let vic = act[c].iter().enumerate().filter(|(_, x)| ok >> reg(loc[x.v as usize]) & 1 != 0).min_by(|a, b| a.1.w.total_cmp(&b.1.w)).map(|(i, x)| (i, *x));
        match vic {
            Some((i, x)) if x.w < iv.w => {
                let r = reg(loc[x.v as usize]);
                let s = if x.cl == Cl::V { 64 } else { 8 };
                loc[x.v as usize] = Loc::S(spill);
                spill += s;
                loc[iv.v as usize] = mk(r);
                act[c][i] = iv;
            }
            _ => loc[iv.v as usize] = new_slot(&mut spill),
        }
    }
    Alloc { loc, spill, used, fused }
}
fn f_self_loop(f: &Func, b: B) -> bool {
    let mut s = false;
    f.succs(b, |x| s |= x == b);
    s
}
