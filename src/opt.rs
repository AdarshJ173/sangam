//! Clean-up between lowering and register allocation: redundant block parameters, loop-invariant
//! code, dead code. Common subexpressions were already shared while lowering.

use crate::ir::*;

pub fn run(f: &mut Func) {
    params(f);
    licm(f);
    dce(f);
}

fn resolve(r: &mut [V], v: V) -> V {
    let mut x = v;
    while r[x as usize] != x {
        r[x as usize] = r[r[x as usize] as usize];
        x = r[x as usize];
    }
    x
}

/// A parameter that always receives the same value is that value.
fn params(f: &mut Func) {
    let n = f.insts.len();
    let mut r: Vec<V> = (0..n as V).collect();
    let mut any = false;
    loop {
        let mut inc: Vec<Vec<V>> = f.blocks.iter().map(|b| vec![NONE; b.params.len()]).collect();
        const MANY: V = u32::MAX - 1;
        for &b in &f.order {
            if let Term::Jmp(t, a) = &f.blocks[b as usize].term {
                let ps = &f.blocks[*t as usize].params;
                for (k, x) in a.iter().enumerate() {
                    let p = resolve(&mut r, ps[k]);
                    let x = resolve(&mut r, *x);
                    let slot = &mut inc[*t as usize][k];
                    if x == p || *slot == x {
                        continue;
                    }
                    *slot = if *slot == NONE { x } else { MANY };
                }
            }
        }
        let mut ch = false;
        for (b, inc) in inc.iter().enumerate() {
            for (k, x) in inc.iter().enumerate() {
                let p = f.blocks[b].params[k];
                if *x < MANY && r[p as usize] == p {
                    r[p as usize] = *x;
                    ch = true;
                }
            }
        }
        if !ch {
            break;
        }
        any = true;
    }
    if !any {
        return;
    }
    let keep: Vec<Vec<bool>> = f.blocks.iter().map(|b| b.params.iter().map(|p| r[*p as usize] == *p).collect()).collect();
    for b in f.blocks.iter_mut() {
        let mut m = |v: &mut V| {
            if *v != NONE {
                *v = resolve(&mut r, *v)
            }
        };
        match &mut b.term {
            Term::Jmp(t, a) => {
                let mut k = 0;
                a.retain(|_| {
                    k += 1;
                    keep[*t as usize][k - 1]
                });
                a.iter_mut().for_each(&mut m);
            }
            Term::Br(c, ..) => m(c),
            Term::Ret(a) => a.iter_mut().for_each(&mut m),
            _ => {}
        }
    }
    for (b, k) in f.blocks.iter_mut().zip(&keep) {
        let mut i = 0;
        b.params.retain(|_| {
            i += 1;
            k[i - 1]
        });
    }
    for i in f.insts.iter_mut() {
        if matches!(i.op, Op::CallRt(_) | Op::Call | Op::VStore(..)) {
            continue;
        }
        for v in [&mut i.a, &mut i.b, &mut i.c] {
            if *v != NONE {
                *v = resolve(&mut r, *v)
            }
        }
    }
    for v in f.pool.iter_mut() {
        *v = resolve(&mut r, *v);
    }
}

fn licm(f: &mut Func) {
    if f.loops.is_empty() {
        return;
    }
    let mut pos = vec![usize::MAX; f.blocks.len()];
    for (i, b) in f.order.iter().enumerate() {
        pos[*b as usize] = i;
    }
    let mut def = vec![0 as B; f.insts.len()];
    for (b, bl) in f.blocks.iter().enumerate() {
        for v in bl.params.iter().chain(&bl.insts) {
            def[*v as usize] = b as B;
        }
    }
    // Inner loops were recorded before the loops around them.
    for l in f.loops.clone() {
        let (h, p) = (pos[l.header as usize], pos[l.pre as usize]);
        if h == usize::MAX || p == usize::MAX {
            continue;
        }
        let d = f.blocks[l.header as usize].depth;
        let mut end = h;
        while end + 1 < f.order.len() && f.blocks[f.order[end + 1] as usize].depth >= d {
            end += 1;
        }
        // Which memory does the loop write?
        let mut wr = [false; 6];
        for &b in &f.order[h..=end] {
            for &v in &f.blocks[b as usize].insts {
                match f.insts[v as usize].op {
                    Op::Store(m, ..) | Op::VStore(m, ..) => wr[m as usize] = true,
                    Op::CallRt(_) | Op::Call => wr = [true; 6],
                    _ => {}
                }
            }
        }
        let inside = |def: &[B], v: V| {
            let q = pos[def[v as usize] as usize];
            q >= h && q <= end
        };
        for k in h..=end {
            let b = f.order[k];
            let list = std::mem::take(&mut f.blocks[b as usize].insts);
            let mut stay = Vec::with_capacity(list.len());
            // Something visible may already have happened, so traps can't move ahead of it.
            let mut seen_call = false;
            for v in list {
                let i = f.insts[v as usize];
                let ok = match i.op {
                    Op::ConstI | Op::ConstF => true,
                    o if o.pure() => true,
                    o if o.traps() => k == h && !seen_call || i.imm == crate::lower::BAIL,
                    Op::Load(m, ..) => k == h && !seen_call && !wr[m as usize],
                    Op::CallRt(_) | Op::Call => {
                        seen_call = true;
                        false
                    }
                    _ => false,
                };
                let mut outer = ok;
                if ok {
                    f.args(v, |x| outer &= !inside(&def, x));
                }
                if outer {
                    f.blocks[l.pre as usize].insts.push(v);
                    def[v as usize] = l.pre;
                } else {
                    stay.push(v);
                }
            }
            f.blocks[b as usize].insts = stay;
        }
    }
}

pub fn dce(f: &mut Func) {
    let mut live = vec![false; f.insts.len()];
    let mut work: Vec<V> = vec![];
    for &b in &f.order {
        let bl = &f.blocks[b as usize];
        for &v in &bl.insts {
            let o = f.insts[v as usize].op;
            if !(o.pure() || matches!(o, Op::Load(..) | Op::VLoad(..) | Op::VGather(..) | Op::Ret(_) | Op::CtxLoad)) {
                work.push(v);
            }
        }
        match &bl.term {
            Term::Br(c, ..) => work.push(*c),
            Term::Ret(a) => work.extend(a),
            _ => {}
        }
    }
    // Block arguments are live when the parameter is; find the incoming ones once.
    let mut inc: Vec<Vec<V>> = vec![vec![]; f.insts.len()];
    for &b in &f.order {
        if let Term::Jmp(t, a) = &f.blocks[b as usize].term {
            for (p, x) in f.blocks[*t as usize].params.iter().zip(a) {
                inc[*p as usize].push(*x);
            }
        }
    }
    while let Some(v) = work.pop() {
        if std::mem::replace(&mut live[v as usize], true) {
            continue;
        }
        f.args(v, |x| work.push(x));
        work.extend(&inc[v as usize]);
    }
    for b in 0..f.blocks.len() {
        if let Term::Jmp(t, a) = &f.blocks[b].term {
            let keep: Vec<bool> = f.blocks[*t as usize].params.iter().map(|p| live[*p as usize]).collect();
            let a2: Vec<V> = a.iter().zip(&keep).filter(|(_, k)| **k).map(|(x, _)| *x).collect();
            f.blocks[b].term = Term::Jmp(*t, a2);
        }
    }
    let entry = f.order[0];
    for b in 0..f.blocks.len() {
        if b as B != entry {
            f.blocks[b].params.retain(|p| live[*p as usize]);
        }
        f.blocks[b].insts.retain(|p| live[*p as usize]);
    }
}
