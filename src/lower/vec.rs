//! The vector version of a numeric `flow` body: up to 32 iterations at once, in groups of 8 lanes.
//!
//! Branches become masks, inner loops run until no lane wants more. Nothing here reports an error:
//! when a lane would stop the program (or meets something only the scalar code does exactly right)
//! the function leaves early and the runtime runs the scalar version of the same chunk instead.
//! That is safe because a chunk hands over its results only at the end.
//!
//! What a value is worth keeping track of: the same in all lanes (`S`, a scalar), counting up by one
//! from lane to lane (`L`), or anything (`X`). Array reads at an `L` index are plain loads.

use super::*;

/// Trap number that means "leave the vector version".
pub const BAIL: i64 = -2;

#[derive(Clone, Debug, PartialEq)]
enum Val {
    S(V),
    L(V),
    /// One vector per group.
    X(Vec<V>),
    /// Bools: one mask per group.
    M(Vec<V>),
}
use Val::*;

/// Anything this file doesn't handle: the flow then has a scalar version only.
struct No;
type R<T> = Result<T, No>;

enum AccKind {
    /// Lanes add up separately, then get added to the start value.
    AddI(V),
    /// Added lane by lane in iteration order.
    AddF,
    MaxI,
    MinI,
    MaxF,
    MinF,
    OrI,
    AndI,
    OrB,
    AndB,
    Slot,
}

struct Vx<'h> {
    l: Lower<'h>,
    /// Groups of 8 lanes.
    u: usize,
    /// Parallel to the scalar lowering's environment; scalar values are kept in both.
    env: Vec<Option<Val>>,
    /// The mask under which each word was declared: writes under it need no blending.
    home: Vec<Vec<V>>,
    /// Which variables of the current function differ between lanes.
    sh: Vec<bool>,
    mask: Vec<V>,
    /// The mask of the whole strip, and how many lanes it has on.
    top: Vec<V>,
    n: V,
    index: Option<VarId>,
    /// The index divided by this gives these: quotient (same in all lanes) and remainder (counting).
    split: Option<(HExpr, V, V)>,
    accs: Vec<(VarId, AccKind)>,
    /// Loops that lanes leave one by one: env slots of the lanes that hit `continue`.
    conts: Vec<Option<usize>>,
    rets: Vec<usize>,
    code: usize,
    /// Env words after the variables: lanes that need the scalar version, as sign bits and as a mask.
    bad_at: usize,
}


fn is_heap(t: &Types, ty: Ty) -> bool {
    !matches!(t.get(ty), T::Int | T::Float | T::Bool)
}

/// Does `b` contain a `break` or `continue` that belongs to the loop around it, or a `return`?
fn leaves(b: &[HS], brk: bool, cont: bool, ret: bool) -> bool {
    b.iter().any(|s| match &s.k {
        SK::Break => brk,
        SK::Continue => cont,
        SK::Return(_) => ret,
        SK::If(_, x, y) => leaves(x, brk, cont, ret) || leaves(y, brk, cont, ret),
        SK::While(_, x) | SK::For(_, x) => leaves(x, false, false, ret),
        _ => false,
    })
}

/// Finds which variables can differ between lanes. Runs until nothing changes.
fn shapes(b: &[HS], ctl: bool, sh: &mut Vec<bool>, ch: &mut bool) {
    let set = |sh: &mut Vec<bool>, v: VarId, x: bool, ch: &mut bool| {
        if x && !sh[v as usize] {
            sh[v as usize] = true;
            *ch = true;
        }
    };
    for s in b {
        match &s.k {
            SK::Let(v, e) => {
                let x = varies(e, sh);
                set(sh, *v, x, ch)
            }
            SK::Assign(p, _, e) => {
                let x = ctl || varies(e, sh);
                set(sh, p.root, x, ch)
            }
            SK::If(c, x, y) => {
                let c = ctl || varies(c, sh);
                shapes(x, c, sh, ch);
                shapes(y, c, sh, ch);
            }
            SK::While(c, x) => {
                let c = ctl || varies(c, sh) || leaves(x, true, true, false);
                shapes(x, c, sh, ch);
            }
            SK::For(It::Range(v, lo, hi), x) => {
                let r = varies(lo, sh) || varies(hi, sh);
                set(sh, *v, r, ch);
                shapes(x, ctl || r || leaves(x, true, true, false), sh, ch);
            }
            _ => {}
        }
    }
}
fn varies(e: &HExpr, sh: &[bool]) -> bool {
    let mut r = false;
    walk(e, &mut |e| match &e.k {
        HK::Var(v) => r |= sh[*v as usize],
        HK::Call(..) => r = true,
        _ => {}
    });
    r
}

/// Tries to build the vector version of `f`; `head` prepares captures and accumulators in `l`.
pub fn flow(mut l: Lower<'_>, f: &Flow, vars: &[Var], ps: &[V]) -> Option<Func> {
    let It::Range(ix, ..) = &f.it else { return None };
    // How many times the index is divided by something fixed: rows and columns of a flat index.
    let mut div: Option<HExpr> = None;
    let mut inner = false;
    let mut ok = true;
    let mut nvar = 0;
    let mut wloop = false;
    deep(&f.body, &mut |s| match &s.k {
        SK::For(It::Range(..), _) => inner = true,
        SK::While(..) => wloop = true,
        SK::Let(..) => nvar += 1,
        SK::Assign(..) | SK::If(..) | SK::Break | SK::Continue | SK::Return(_) => {}
        _ => ok = false,
    }, &mut |e| {
        if let HK::Bin(BinOp::Div | BinOp::Rem, a, b) = &e.k {
            let fixed = match &b.k {
                HK::Var(v) => f.caps.contains(v),
                HK::Int(k) => *k >= 64,
                _ => false,
            };
            if fixed && matches!(a.k, HK::Var(v) if v == *ix) && div.is_none() {
                div = Some((**b).clone());
            }
        }
    });
    if !ok {
        return None;
    }
    // More groups hide the latency of long chains, as long as the values fit in registers.
    let u = if wloop { if nvar <= 6 { 2 } else { 1 } } else if nvar <= 5 { 4 } else if nvar <= 12 { 2 } else { 1 };
    l.bail = true;
    let mut sh = vec![false; vars.len()];
    sh[*ix as usize] = true;
    loop {
        let mut ch = false;
        shapes(&f.body, false, &mut sh, &mut ch);
        if !ch {
            break;
        }
    }
    let bad_at = l.env.len();
    l.env.extend([NONE; 2]);
    let n = l.env.len();
    let mut x = Vx {
        l, u, env: vec![None; n], home: vec![vec![]; n], sh, mask: vec![], top: vec![], n: NONE, index: Some(*ix), split: None, accs: vec![], conts: vec![], rets: vec![], code: 0, bad_at,
    };
    for i in 0..n {
        if x.l.env[i] != NONE {
            x.env[i] = Some(S(x.l.env[i]));
        }
    }
    x.run(f, vars, ps, div).ok()?;
    let mut g = x.l.f;
    g.vector = true;
    Some(g)
}

impl<'h> Vx<'h> {
    // ---- small pieces ----

    fn e(&mut self, op: Op, cl: Cl, a: V, b: V, c: V, imm: i64) -> V {
        self.l.emit(op, cl, a, b, c, imm)
    }
    fn splat(&mut self, v: V) -> V {
        self.e(Op::Splat, Cl::V, v, NONE, NONE, 0)
    }
    fn si(&mut self, i: i64) -> V {
        let c = self.l.int(i);
        self.splat(c)
    }
    fn sf(&mut self, f: f64) -> V {
        let c = self.l.float(f);
        self.splat(c)
    }
    /// One vector per group.
    fn vecs(&mut self, v: &Val) -> Vec<V> {
        match v {
            S(s) => vec![self.splat(*s); self.u],
            L(b) => (0..self.u).map(|g| self.e(Op::Iota, Cl::V, *b, NONE, NONE, g as i64)).collect(),
            X(x) => x.clone(),
            M(m) => {
                let (o, z) = (self.si(1), self.si(0));
                m.clone().into_iter().map(|m| self.e(Op::Blend, Cl::V, o, z, m, 0)).collect()
            }
        }
    }
    /// A bool as one mask per group.
    fn masks(&mut self, v: &Val) -> Vec<V> {
        match v {
            M(m) => m.clone(),
            S(s) => {
                let z = self.l.int(0);
                let b = self.l.bin(Op::Sub, z, *s);
                vec![self.e(Op::MOf, Cl::M, b, NONE, NONE, 0); self.u]
            }
            _ => unreachable!(),
        }
    }
    fn m2(&mut self, op: Op, a: &[V], b: &[V]) -> Vec<V> {
        a.iter().zip(b).map(|(a, b)| self.e(op, Cl::M, *a, *b, NONE, 0)).collect()
    }
    fn any(&mut self, m: &[V]) -> V {
        let mut x = m[0];
        for y in &m[1..] {
            x = self.e(Op::MOr, Cl::M, x, *y, NONE, 0);
        }
        self.e(Op::MAny, Cl::I, x, NONE, NONE, 0)
    }
    fn none(&mut self) -> Vec<V> {
        let z = self.l.int(0);
        vec![self.e(Op::MOf, Cl::M, z, NONE, NONE, 0); self.u]
    }
    /// Lanes in `m` (within the current mask) need the scalar version.
    fn bad(&mut self, m: V) {
        let Some(M(b)) = self.env[self.bad_at + 1].clone() else { unreachable!() };
        let r = self.e(Op::MOr, Cl::M, b[0], m, NONE, 0);
        self.env[self.bad_at + 1] = Some(M(vec![r]));
    }
    /// The same for lanes whose sign bit is set in `x`, under mask `m`.
    fn bad_sign(&mut self, x: V, m: V) {
        let Some(X(b)) = self.env[self.bad_at].clone() else { unreachable!() };
        let r = self.e(Op::OrM, Cl::V, b[0], x, m, 0);
        self.env[self.bad_at] = Some(X(vec![r]));
    }
    fn check_bad(&mut self) {
        let (Some(X(v)), Some(M(m))) = (self.env[self.bad_at].clone(), self.env[self.bad_at + 1].clone()) else { unreachable!() };
        let zero = {
            let z = self.l.int(0);
            self.e(Op::MOf, Cl::M, z, NONE, NONE, 0)
        };
        let zv = self.si(0);
        let s = if v[0] == zv { zero } else { self.e(Op::VSign, Cl::M, v[0], NONE, NONE, 0) };
        let a = self.e(Op::MOr, Cl::M, s, m[0], NONE, 0);
        if a != zero {
            self.l.raw(Inst { op: Op::Bail, cl: Cl::I, a, b: NONE, c: NONE, imm: 0 });
        }
        self.env[self.bad_at] = Some(X(vec![zv]));
        self.env[self.bad_at + 1] = Some(M(vec![zero]));
    }
    /// Stops the vector version unless `a < b`, unsigned.
    fn need_below(&mut self, a: V, b: V) {
        self.e(Op::Bounds, Cl::I, a, b, NONE, BAIL);
    }
    fn set(&mut self, i: usize, v: Val) {
        self.l.env[i] = if let S(s) = v { s } else { NONE };
        self.env[i] = Some(v);
    }
    fn vary(&mut self, v: Val, ty: Ty) -> Val {
        if ty == BOOL { M(self.masks(&v)) } else { X(self.vecs(&v)) }
    }
    fn blend(&mut self, m: &[V], a: &Val, b: &Val) -> Val {
        match (a, b) {
            (M(a), M(b)) => {
                let x = self.m2(Op::MAnd, a, m);
                let y: Vec<V> = b.iter().zip(m).map(|(b, m)| self.e(Op::MAndNot, Cl::M, *m, *b, NONE, 0)).collect();
                M(self.m2(Op::MOr, &x, &y))
            }
            (X(a), X(b)) => X((0..self.u).map(|g| self.e(Op::Blend, Cl::V, a[g], b[g], m[g], 0)).collect()),
            _ => unreachable!(),
        }
    }

    // ---- control flow ----

    fn flat(v: &Val) -> Vec<V> {
        match v { S(v) | L(v) => vec![*v], X(v) | M(v) => v.clone() }
    }
    fn like(&mut self, b: B, v: &Val) -> Val {
        let cl = |s: &Self, v: V| s.l.f.insts[v as usize].cl;
        match v {
            S(v) => { let c = cl(self, *v); S(self.l.f.param(b, c)) }
            L(_) => L(self.l.f.param(b, Cl::I)),
            X(v) => X(v.iter().map(|_| self.l.f.param(b, Cl::V)).collect()),
            M(v) => M(v.iter().map(|_| self.l.f.param(b, Cl::M)).collect()),
        }
    }
    fn args(&self, set: &[usize]) -> Vec<V> {
        set.iter().flat_map(|i| Self::flat(self.env[*i].as_ref().unwrap())).collect()
    }
    fn adopt(&mut self, set: &[usize], v: &[Val]) {
        for (i, v) in set.iter().zip(v) {
            self.set(*i, v.clone());
        }
    }
    fn params(&mut self, b: B, set: &[usize]) -> Vec<Val> {
        set.iter().map(|i| { let v = self.env[*i].clone().unwrap(); self.like(b, &v) }).collect()
    }
    /// Env words that running `b` may change.
    fn carried(&self, b: &[HS]) -> Vec<usize> {
        let mut vs = vec![];
        changed(b, &mut vs);
        let mut out: Vec<usize> = vs.iter().flat_map(|v| self.l.slot(*v)).filter(|i| self.env[*i].is_some()).collect();
        out.extend([self.bad_at, self.bad_at + 1]);
        out.extend(self.conts.iter().flatten());
        out.sort();
        out.dedup();
        out
    }
    /// Runs `a` only if `c`, and otherwise `b`. Both leave the same kinds of values behind.
    fn fork(&mut self, c: V, set: &[usize], a: impl FnOnce(&mut Self) -> R<Vec<V>>, b: impl FnOnce(&mut Self) -> R<Vec<V>>) -> R<Vec<V>> {
        let (ba, bb, j) = (self.l.new_block(), self.l.new_block(), self.l.new_block());
        self.l.end(Term::Br(c, ba, bb));
        let env0 = (self.env.clone(), self.l.env.clone());
        let ep0 = self.l.epoch;
        let m = self.l.scope();
        self.l.start(ba);
        let ra = a(self)?;
        let mut args = ra.clone();
        args.extend(self.args(set));
        self.l.end(Term::Jmp(j, args));
        self.l.unscope(m);
        self.env = env0.0;
        self.l.env = env0.1;
        let epa = std::mem::replace(&mut self.l.epoch, ep0);
        self.l.start(bb);
        let rb = b(self)?;
        let mut args = rb.clone();
        args.extend(self.args(set));
        self.l.end(Term::Jmp(j, args));
        self.l.unscope(m);
        for i in 0..6 {
            if self.l.epoch[i] != ep0[i] || epa[i] != ep0[i] {
                self.l.epochs += 1;
                self.l.epoch[i] = self.l.epochs;
            }
        }
        let out = ra.iter().map(|v| { let cl = self.l.f.insts[*v as usize].cl; self.l.f.param(j, cl) }).collect();
        let ps = self.params(j, set);
        self.l.start(j);
        self.adopt(set, &ps);
        Ok(out)
    }
    /// Runs `f` unless no lane is on in the current mask.
    fn guarded(&mut self, body: &[HS], f: impl FnOnce(&mut Self) -> R<()>) -> R<()> {
        let set = self.carried(body);
        let c = self.any(&self.mask.clone());
        let m0 = self.mask.clone();
        // The mask may shrink inside (`continue`), so it is merged like a variable.
        let r = self.fork(c, &set, |s| { f(s)?; Ok(s.mask.clone()) }, |_| Ok(m0.clone()))?;
        self.mask = r;
        Ok(())
    }
    /// `pre` has checked that the first round runs. `next` returns the condition for another one.
    fn looped(&mut self, body: &[HS], set: &[usize], extra: Vec<V>, run: impl FnOnce(&mut Self, &[V]) -> R<()>, next: impl FnOnce(&mut Self, &[V]) -> R<(V, Vec<V>)>) -> R<()> {
        let clob = clobbers(self.l.h, body);
        self.l.preload(body, &clob);
        let pre = self.l.cur;
        self.l.depth += 1;
        let header = self.l.new_block();
        let ex: Vec<V> = extra.iter().map(|v| { let cl = self.l.f.insts[*v as usize].cl; self.l.f.param(header, cl) }).collect();
        let ps = self.params(header, set);
        let mut args = extra;
        args.extend(self.args(set));
        self.l.end(Term::Jmp(header, args));
        let m = self.l.scope();
        self.l.bump_all(&clob);
        self.l.start(header);
        self.adopt(set, &ps);
        run(self, &ex)?;
        let (c, nx) = next(self, &ex)?;
        let mut a = nx;
        a.extend(self.args(set));
        let out = self.args(set);
        let back = self.l.new_block();
        self.l.depth -= 1;
        let (o, exit) = (self.l.new_block(), self.l.new_block());
        self.l.depth += 1;
        self.l.end(Term::Br(c, back, o));
        self.l.start(back);
        self.l.end(Term::Jmp(header, a));
        self.l.start(o);
        self.l.end(Term::Jmp(exit, out));
        self.l.unscope(m);
        self.l.depth -= 1;
        self.l.f.loops.push(LoopInfo { pre, header });
        self.l.bump_all(&clob);
        let ps = self.params(exit, set);
        self.l.start(exit);
        self.adopt(set, &ps);
        Ok(())
    }

    fn run(&mut self, f: &Flow, vars: &[Var], ps: &[V], div: Option<HExpr>) -> R<()> {
        let (lo, hi) = (ps[1], ps[2]);
        self.code = 0;
        let z = self.si(0);
        self.env[self.bad_at] = Some(X(vec![z]));
        let z = self.none()[0];
        self.env[self.bad_at + 1] = Some(M(vec![z]));
        // How each outside variable is merged.
        for (v, m) in &f.accs {
            let ty = vars[*v as usize].ty;
            let s = self.l.slot(*v);
            if *m == Merge::Slot {
                self.accs.push((*v, AccKind::Slot));
                continue;
            }
            if s.len() != 1 {
                return Err(No);
            }
            let init = self.l.env[s.start];
            let k = match (m, ty) {
                (Merge::Add, INT) => AccKind::AddI(init),
                (Merge::Add, FLOAT) => AccKind::AddF,
                (Merge::Max, INT) => AccKind::MaxI,
                (Merge::Min, INT) => AccKind::MinI,
                (Merge::Max, FLOAT) => AccKind::MaxF,
                (Merge::Min, FLOAT) => AccKind::MinF,
                (Merge::Or, INT) => AccKind::OrI,
                (Merge::And, INT) => AccKind::AndI,
                (Merge::Or, BOOL) => AccKind::OrB,
                (Merge::And, BOOL) => AccKind::AndB,
                _ => return Err(No),
            };
            if matches!(k, AccKind::AddF) {
                // Order matters: one addition per iteration, outside inner loops.
                let mut n = 0;
                deep(&f.body, &mut |s| if matches!(&s.k, SK::Assign(p, ..) if p.root == *v) { n += 1 }, &mut |_| {});
                let direct = |b: &[HS]| {
                    fn go(b: &[HS], v: VarId) -> bool {
                        b.iter().any(|s| match &s.k { SK::Assign(p, ..) => p.root == v, SK::If(_, x, y) => go(x, v) || go(y, v), _ => false })
                    }
                    go(b, *v)
                };
                if n != 1 || !direct(&f.body) {
                    return Err(No);
                }
            }
            match k {
                AccKind::AddI(_) => {
                    let z = self.si(0);
                    self.set(s.start, X(vec![z; self.u]));
                }
                AccKind::AddF | AccKind::OrB | AccKind::AndB => {}
                _ => {
                    let z = self.splat(init);
                    self.set(s.start, X(vec![z; self.u]));
                }
            }
            self.accs.push((*v, k));
        }
        let vl = (self.u * 8) as i64;
        let zero = self.l.int(0);
        // Row lengths under 4 aren't worth it; negative numbers divide differently.
        let d = match &div {
            Some(e) => {
                let d = self.l.expr(e)[0];
                let c = self.l.addi(d, -4);
                let big = self.l.int(1 << 40);
                self.need_below(c, big);
                self.need_below(lo, big);
                Some(d)
            }
            None => None,
        };
        let _ = zero;
        let set = self.carried(&f.body);
        self.looped(&f.body, &set, vec![lo], |s, x| {
            let p = x[0];
            let rem = s.l.bin(Op::Sub, hi, p);
            let k = s.l.int(vl);
            let mut n = s.l.minmax(false, rem, k, INT);
            if let (Some(d), Some(e)) = (d, &div) {
                let q = s.e(Op::Div, Cl::I, p, d, NONE, BAIL);
                let m = s.l.bin(Op::Mul, q, d);
                let r = s.l.bin(Op::Sub, p, m);
                let left = s.l.bin(Op::Sub, d, r);
                n = s.l.minmax(false, n, left, INT);
                s.split = Some((e.clone(), q, r));
            }
            s.n = n;
            // The low n bits.
            let one = s.l.int(1);
            let b = s.l.bin(Op::Shl, one, n);
            let bits = s.l.addi(b, -1);
            s.top = (0..s.u).map(|g| {
                let sh = s.l.int(g as i64 * 8);
                let b = s.l.bin(Op::Shr, bits, sh);
                s.e(Op::MOf, Cl::M, b, NONE, NONE, 0)
            }).collect();
            s.mask = s.top.clone();
            let i = s.l.slot(s.index.unwrap()).start;
            s.set(i, L(p));
            s.block(&f.body)
        }, |s, x| {
            let n = s.n;
            let p = s.l.bin(Op::Add, x[0], n);
            Ok((s.l.bin(Op::ICmp(CC::Lt), p, hi), vec![p]))
        })?;
        // Bring the lanes together.
        let mut out = vec![];
        for (v, k) in std::mem::take(&mut self.accs) {
            for i in self.l.slot(v) {
                let x = self.env[i].clone().unwrap();
                let r = match (&x, &k) {
                    (S(s), _) => *s,
                    (X(x), k) => {
                        let (op, red, cl) = match k {
                            AccKind::AddI(_) => (Op::Add, Op::Add, Cl::I),
                            AccKind::MaxI => (Op::IMax, Op::IMax, Cl::I),
                            AccKind::MinI => (Op::IMin, Op::IMin, Cl::I),
                            AccKind::MaxF => (Op::FMax, Op::FMax, Cl::F),
                            AccKind::MinF => (Op::FMin, Op::FMin, Cl::F),
                            AccKind::OrI => (Op::Or, Op::Or, Cl::I),
                            _ => (Op::And, Op::And, Cl::I),
                        };
                        let mut a = x[0];
                        for b in &x[1..] {
                            a = self.e(op, Cl::V, a, *b, NONE, 0);
                        }
                        let code = match red { Op::Add => 0, Op::IMax => 1, Op::IMin => 2, Op::FMax => 3, Op::FMin => 4, Op::Or => 5, _ => 6 };
                        let r = self.e(Op::VRed(code), cl, a, NONE, NONE, 0);
                        if cl == Cl::F {
                            // Which zero wins depends on the order.
                            let z = self.l.float(0.0);
                            let c = self.e(Op::FCmp(CC::Eq), Cl::I, r, z, NONE, 0);
                            let one = self.l.int(1);
                            self.need_below(c, one);
                        }
                        if let AccKind::AddI(init) = k { self.e(Op::AddT, Cl::I, *init, r, NONE, BAIL) } else { r }
                    }
                    _ => return Err(No),
                };
                out.push(r);
            }
        }
        self.check_bad();
        for (i, v) in out.iter().enumerate() {
            self.l.store(Mem::Own, ps[3], i as i64 * 8, *v);
        }
        self.l.end(Term::Ret(vec![]));
        Ok(())
    }

    // ---- statements ----

    fn block(&mut self, b: &[HS]) -> R<()> {
        for s in b {
            self.stmt(s)?;
        }
        Ok(())
    }
    fn stmt(&mut self, s: &HS) -> R<()> {
        self.code += 1;
        if self.code > 400 {
            return Err(No);
        }
        match &s.k {
            SK::Let(v, e) => {
                let ty = self.l.var(*v).ty;
                if is_heap(self.l.t(), ty) {
                    return Err(No);
                }
                let mut x = self.ex(e)?;
                if self.l.var(*v).mutable {
                    if self.sh[*v as usize] {
                        x = self.vary(x, ty);
                    } else if !matches!(x, S(_)) {
                        return Err(No);
                    }
                }
                let i = self.l.slot(*v).start;
                self.set(i, x);
                self.home[i] = self.mask.clone();
                Ok(())
            }
            SK::Assign(p, op, e) => self.assign(p, *op, e, s.span),
            SK::If(c, a, b) => self.if_(c, a, b),
            SK::While(c, body) => self.while_(c, body),
            SK::For(It::Range(v, a, b), body) => self.for_(*v, a, b, body),
            SK::Break => {
                if self.conts.is_empty() {
                    return Err(No);
                }
                self.mask = self.none();
                Ok(())
            }
            SK::Continue => {
                match self.conts.last() {
                    None if self.rets.is_empty() => {}
                    Some(Some(i)) => {
                        let i = *i;
                        let Some(M(c)) = self.env[i].clone() else { unreachable!() };
                        let m = self.mask.clone();
                        let r = self.m2(Op::MOr, &c, &m);
                        self.set(i, M(r));
                    }
                    // A counted loop that all lanes run together: they are back next round.
                    Some(None) => {}
                    _ => return Err(No),
                }
                self.mask = self.none();
                Ok(())
            }
            SK::Return(e) => {
                let Some(&i) = self.rets.last() else { return Err(No) };
                if let Some(e) = e {
                    let x = self.ex(e)?;
                    let x = self.vary(x, e.ty);
                    let old = self.env[i].clone().unwrap();
                    let m = self.mask.clone();
                    let r = if m == self.home[i] { x } else { self.blend(&m, &x, &old) };
                    self.set(i, r);
                }
                self.mask = self.none();
                Ok(())
            }
            _ => Err(No),
        }
    }

    fn if_(&mut self, c: &HExpr, a: &[HS], b: &[HS]) -> R<()> {
        let c = self.ex(c)?;
        let m0 = self.mask.clone();
        if let S(c) = c {
            if let Some(k) = self.l.const_of(c) {
                return self.block(if k != 0 { a } else { b });
            }
            let whole: Vec<HS> = a.iter().chain(b).cloned().collect();
            let set = self.carried(&whole);
            let m1 = m0.clone();
            self.mask = self.fork(c, &set, |s| { s.block(a)?; let m = s.mask.clone(); s.mask = m1; Ok(m) }, |s| { s.block(b)?; Ok(s.mask.clone()) })?;
            if !leaves(&whole, true, true, true) {
                self.mask = m0;
            }
            return Ok(());
        }
        let M(c) = c else { return Err(No) };
        let ma = self.m2(Op::MAnd, &m0, &c);
        let mb: Vec<V> = c.iter().zip(&m0).map(|(c, m)| self.e(Op::MAndNot, Cl::M, *c, *m, NONE, 0)).collect();
        let mut kept = true;
        let mut after = vec![];
        for (m, x) in [(ma, a), (mb, b)] {
            if x.is_empty() {
                after.push(m);
                continue;
            }
            self.mask = m.clone();
            let loops = std::cell::Cell::new(false);
            deep(x, &mut |s| loops.set(loops.get() || matches!(s.k, SK::While(..) | SK::For(..))), &mut |e| loops.set(loops.get() || matches!(e.k, HK::Call(..))));
            if loops.get() || size_block(x) > 30 {
                self.guarded(x, |s| s.block(x))?;
                kept &= !leaves(x, true, true, true);
            } else {
                self.block(x)?;
                kept &= self.mask == m;
            }
            after.push(self.mask.clone());
        }
        self.mask = if kept { m0 } else { self.m2(Op::MOr, &after[0], &after[1]) };
        Ok(())
    }

    /// Lets the loop's lanes leave one by one, or runs it for all of them together when every lane
    /// goes round the same number of times.
    fn while_(&mut self, c: &HExpr, body: &[HS]) -> R<()> {
        if leaves(body, false, false, true) {
            return Err(No);
        }
        let whole: Vec<HS> = body.iter().cloned().chain([HS { k: SK::Expr(c.clone()), span: c.span }]).collect();
        if !varies(c, &self.sh) && !leaves(body, true, true, false) {
            if self.mask != self.top || !self.rets.is_empty() {
                // With no lane on, a loop that would never end might be entered.
                return Err(No);
            }
            let S(c0) = self.ex(c)? else { return Err(No) };
            let set = self.carried(&whole);
            self.fork(c0, &set, |s| {
                s.looped(&whole, &set, vec![], |s, _| s.block(body), |s, _| {
                    let S(c) = s.ex(c)? else { return Err(No) };
                    Ok((c, vec![]))
                })?;
                Ok(vec![])
            }, |_| Ok(vec![]))?;
            return Ok(());
        }
        let m0 = self.mask.clone();
        let c0 = self.ex(c)?;
        let c0 = self.masks(&c0);
        let live = self.m2(Op::MAnd, &c0, &m0);
        self.leave(&whole, body, live, |_| Ok(()), |s, m| {
            s.mask = m.to_vec();
            let c = s.ex(c)?;
            Ok(s.masks(&c))
        })?;
        self.mask = m0;
        Ok(())
    }
    /// A loop that lanes leave when `cond` turns false for them.
    fn leave(&mut self, whole: &[HS], body: &[HS], live: Vec<V>, first: impl FnOnce(&mut Self) -> R<()>, cond: impl FnOnce(&mut Self, &[V]) -> R<Vec<V>>) -> R<()> {
        let any = self.any(&live);
        let set = self.carried(whole);
        self.fork(any, &set, |s| {
            s.looped(whole, &set, live, |s, m| {
                s.mask = m.to_vec();
                first(s)?;
                let c = leaves(body, false, true, false).then(|| {
                    s.l.env.push(NONE);
                    s.env.push(None);
                    s.home.push(vec![]);
                    s.env.len() - 1
                });
                if let Some(i) = c {
                    let z = s.none();
                    s.set(i, M(z));
                }
                s.conts.push(c);
                s.block(body)?;
                s.conts.pop();
                if let Some(i) = c {
                    let Some(M(c)) = s.env[i].clone() else { unreachable!() };
                    let m = s.mask.clone();
                    s.mask = s.m2(Op::MOr, &m, &c);
                    s.env.truncate(i);
                    s.l.env.truncate(i);
                    s.home.truncate(i);
                }
                Ok(())
            }, |s, _| {
                let m = s.mask.clone();
                let c = cond(s, &m)?;
                let m = s.m2(Op::MAnd, &c, &m);
                // A lane that went wrong might never finish.
                s.check_bad();
                Ok((s.any(&m), m))
            })?;
            Ok(vec![])
        }, |_| Ok(vec![]))?;
        Ok(())
    }
    fn for_(&mut self, v: VarId, a: &HExpr, b: &HExpr, body: &[HS]) -> R<()> {
        if leaves(body, false, false, true) {
            return Err(No);
        }
        let (lo, hi) = (self.ex(a)?, self.ex(b)?);
        let i = self.l.slot(v).start;
        let m0 = self.mask.clone();
        if let (S(lo), S(hi), false) = (&lo, &hi, leaves(body, true, false, false)) {
            let c = self.l.bin(Op::ICmp(CC::Lt), *lo, *hi);
            let set = self.carried(body);
            let m1 = m0.clone();
            self.fork(c, &set, |s| {
                s.looped(body, &set, vec![*lo], |s, x| {
                    s.set(i, S(x[0]));
                    // `continue` just waits for the next round.
                    s.conts.push(None);
                    s.block(body)?;
                    s.conts.pop();
                    s.mask = m1;
                    Ok(())
                }, |s, x| {
                    let i2 = s.l.addi(x[0], 1);
                    Ok((s.l.bin(Op::ICmp(CC::Lt), i2, *hi), vec![i2]))
                })?;
                Ok(vec![])
            }, |_| Ok(vec![]))?;
            self.mask = m0;
            return Ok(());
        }
        // Each lane counts for itself.
        let (x, y) = (self.vecs(&lo), self.vecs(&hi));
        let live: Vec<V> = (0..self.u).map(|g| self.e(Op::VICmp(CC::Lt), Cl::M, x[g], y[g], m0[g], 0)).collect();
        self.l.env.push(NONE);
        self.env.push(None);
        self.home.push(vec![]);
        let k = self.env.len() - 1;
        self.set(k, X(x));
        self.conts.push(Some(k));
        let r = self.leave(body, body, live, |s| {
            let c = s.env[k].clone().unwrap();
            s.set(i, c);
            Ok(())
        }, |s, m| {
            let Some(X(c)) = s.env[k].clone() else { unreachable!() };
            let one = s.si(1);
            let c: Vec<V> = c.iter().map(|c| s.e(Op::Add, Cl::V, *c, one, NONE, 0)).collect();
            s.set(k, X(c.clone()));
            Ok((0..s.u).map(|g| s.e(Op::VICmp(CC::Lt), Cl::M, c[g], y[g], m[g], 0)).collect())
        });
        self.conts.pop();
        self.env.truncate(k);
        self.l.env.truncate(k);
        self.home.truncate(k);
        self.mask = m0;
        r
    }

    fn assign(&mut self, p: &Place, op: AssignOp, e: &HExpr, sp: Span) -> R<()> {
        if self.rets.is_empty() {
            if let Some(k) = self.accs.iter().position(|a| a.0 == p.root) {
                return self.merge(k, p, op, e, sp);
            }
        }
        if !p.proj.is_empty() || is_heap(self.l.t(), p.ty) {
            return Err(No);
        }
        let i = self.l.slot(p.root).start;
        let new = self.ex(e)?;
        let old = self.env[i].clone().ok_or(No)?;
        let new = self.combine(op, &old, new, p.ty, sp)?;
        if !self.sh[p.root as usize] {
            if !matches!(new, S(_)) {
                return Err(No);
            }
            self.set(i, new);
            return Ok(());
        }
        let mut new = self.vary(new, p.ty);
        if self.home[i] != self.mask {
            let m = self.mask.clone();
            new = self.blend(&m, &new, &old);
        }
        self.set(i, new);
        Ok(())
    }
    fn combine(&mut self, op: AssignOp, old: &Val, new: Val, ty: Ty, sp: Span) -> R<Val> {
        let b = match op {
            AssignOp::Set => return Ok(new),
            AssignOp::Add => BinOp::Add,
            AssignOp::Sub => BinOp::Sub,
            AssignOp::Mul => BinOp::Mul,
            AssignOp::Div => BinOp::Div,
            AssignOp::Rem => BinOp::Rem,
            AssignOp::Or => BinOp::BitOr,
            AssignOp::And => BinOp::BitAnd,
            AssignOp::Max | AssignOp::Min => return self.minmax(op == AssignOp::Max, old, &new, ty),
        };
        self.bin(b, old, &new, ty, sp)
    }
    /// A merge into a variable outside the flow.
    fn merge(&mut self, k: usize, p: &Place, op: AssignOp, e: &HExpr, sp: Span) -> R<()> {
        let i = self.l.slot(p.root).start;
        let m = self.mask.clone();
        if let AccKind::Slot = self.accs[k].1 {
            let ([Proj::Index(ix)], AssignOp::Set) = (&p.proj[..], op) else { return Err(No) };
            if is_heap(self.l.t(), p.ty) {
                return Err(No);
            }
            let x = self.ex(e)?;
            let L(at) = self.ex(ix)? else { return Err(No) };
            let Some(S(h)) = self.env[i] else { return Err(No) };
            let data = self.l.load(Mem::Hdr, Cl::I, h, 0);
            let len = self.l.load(Mem::Hdr, Cl::I, h, 8);
            let ok = self.inside(at, len, &m);
            let (_, mk) = kinds(self.l.t(), p.ty)[0];
            let byte = p.ty == BOOL;
            let x = self.vecs(&x);
            for g in 0..self.u {
                let (a, b) = self.l.pool(&[data, at, x[g], ok[g]]);
                self.l.raw(Inst { op: Op::VStore(mk, if byte { 1 } else { 8 }, byte), cl: Cl::I, a, b, c: NONE, imm: g as i64 * if byte { 8 } else { 64 } });
            }
            self.l.bump(mk);
            return Ok(());
        }
        if !p.proj.is_empty() {
            return Err(No);
        }
        let x = self.ex(e)?;
        let old = self.env[i].clone().ok_or(No)?;
        let new = match (&self.accs[k].1, op, &old) {
            (AccKind::AddF, AssignOp::Add, S(a)) => {
                let mut a = *a;
                let z = self.sf(-0.0);
                for (g, x) in self.vecs(&x).into_iter().enumerate() {
                    // Adding -0.0 changes nothing, not even the sign of a zero.
                    let x = self.e(Op::Blend, Cl::V, x, z, m[g], 0);
                    a = self.e(Op::FSumOrd, Cl::F, a, x, NONE, 0);
                }
                S(a)
            }
            (AccKind::OrB, AssignOp::Or, S(a)) => {
                let x = self.masks(&x);
                let x = self.m2(Op::MAnd, &x, &m);
                let y = self.any(&x);
                S(self.l.bin(Op::Or, *a, y))
            }
            (AccKind::AndB, AssignOp::And, S(a)) => {
                let x = self.masks(&x);
                let x: Vec<V> = x.iter().zip(&m).map(|(x, m)| self.e(Op::MAndNot, Cl::M, *x, *m, NONE, 0)).collect();
                let y = self.any(&x);
                let one = self.l.int(1);
                let y = self.l.bin(Op::Xor, y, one);
                S(self.l.bin(Op::And, *a, y))
            }
            (AccKind::AddI(_), AssignOp::Add, X(a)) => {
                let a = a.clone();
                let small = matches!(x, S(v) if self.l.const_of(v).is_some_and(|k| k.abs() < 1 << 16));
                let x = self.vecs(&x);
                let mut out = vec![];
                for g in 0..self.u {
                    let r = self.e(Op::AddM, Cl::V, a[g], x[g], m[g], 0);
                    if !small {
                        // Far from the limits, no order of adding can overflow.
                        let (h, w) = (self.si(1 << 57), self.si(1 << 58));
                        let p = self.e(Op::Add, Cl::V, x[g], h, NONE, 0);
                        let q = self.e(Op::Add, Cl::V, r, h, NONE, 0);
                        let o = self.e(Op::Or, Cl::V, p, q, NONE, 0);
                        let b = self.e(Op::VICmp(CC::UGe), Cl::M, o, w, m[g], 0);
                        self.bad(b);
                    }
                    out.push(r);
                }
                X(out)
            }
            (AccKind::MaxI | AccKind::MinI | AccKind::OrI | AccKind::AndI, _, X(_)) => {
                let y = self.combine(op, &old, x, p.ty, sp)?;
                self.blend(&m, &y, &old)
            }
            (AccKind::MaxF | AccKind::MinF, _, X(_)) => {
                let x = X(self.vecs(&x));
                let X(xs) = &x else { unreachable!() };
                for g in 0..self.u {
                    let b = self.e(Op::VFCmp(CC::Ne), Cl::M, xs[g], xs[g], m[g], 0);
                    self.bad(b);
                }
                let y = self.combine(op, &old, x, p.ty, sp)?;
                self.blend(&m, &y, &old)
            }
            _ => return Err(No),
        };
        self.set(i, new);
        Ok(())
    }

    // ---- expressions ----

    fn same(a: &HExpr, b: &HExpr) -> bool {
        match (&a.k, &b.k) { (HK::Var(x), HK::Var(y)) => x == y, (HK::Int(x), HK::Int(y)) => x == y, _ => false }
    }
    /// Uses only values that are the same in all lanes, and nothing that allocates or loops.
    fn uniform(&self, e: &HExpr) -> bool {
        let mut ok = true;
        walk(e, &mut |x| {
            ok &= match &x.k {
                HK::Var(v) => self.l.slot(*v).all(|i| matches!(self.env[i], Some(S(_)))),
                HK::Int(_) | HK::Float(_) | HK::Bool(_) | HK::Bin(..) | HK::Neg(_) | HK::Not(_) | HK::Field(..) | HK::Index(..) | HK::If(..) => !matches!(&x.k, HK::Bin(_, a, _) if is_heap(self.l.t(), a.ty)),
                HK::B(b, v) => matches!(b, Bi::Len | Bi::Abs | Bi::Min | Bi::Max | Bi::Sqrt | Bi::Floor | Bi::Ceil | Bi::Round | Bi::Exp | Bi::Ln | Bi::Log10 | Bi::Log2 | Bi::Sin | Bi::Cos | Bi::Tan | Bi::Pow | Bi::Atan2) || matches!(b, Bi::ToFloat | Bi::ToInt) && v[0].ty != STR,
                _ => false,
            }
        });
        ok
    }
    fn ex(&mut self, e: &HExpr) -> R<Val> {
        if is_heap(self.l.t(), e.ty) {
            return Err(No);
        }
        if let HK::Var(v) = &e.k {
            let i = self.l.slot(*v).start;
            return self.env[i].clone().ok_or(No);
        }
        if self.uniform(e) {
            return Ok(S(self.l.expr(e)[0]));
        }
        match &e.k {
            HK::Bin(op @ (BinOp::Div | BinOp::Rem), a, b) if matches!(&a.k, HK::Var(v) if Some(*v) == self.index && self.rets.is_empty()) && self.split.as_ref().is_some_and(|s| Self::same(&s.0, b)) => {
                let (_, q, r) = self.split.clone().unwrap();
                Ok(if *op == BinOp::Div { S(q) } else { L(r) })
            }
            HK::Bin(op @ (BinOp::And | BinOp::Or), a, b) => {
                let x = self.ex(a)?;
                let x = self.masks(&x);
                let m0 = self.mask.clone();
                // The right side is only evaluated in lanes where it matters.
                self.mask = if *op == BinOp::And { self.m2(Op::MAnd, &x, &m0) } else { x.iter().zip(&m0).map(|(x, m)| self.e(Op::MAndNot, Cl::M, *x, *m, NONE, 0)).collect() };
                let y = self.ex(b);
                self.mask = m0;
                let y = y?;
                let y = self.masks(&y);
                Ok(M(self.m2(if *op == BinOp::And { Op::MAnd } else { Op::MOr }, &x, &y)))
            }
            HK::Bin(op @ (BinOp::Eq | BinOp::Ne), a, b) if matches!((&a.k, &b.k), (HK::Bin(BinOp::Rem, _, k), HK::Int(0)) if matches!(k.k, HK::Int(k) if k > 1 && (k as u64).is_power_of_two())) && a.ty == INT => {
                let HK::Bin(_, x, k) = &a.k else { unreachable!() };
                let HK::Int(k) = k.k else { unreachable!() };
                let x = self.ex(x)?;
                let (k, z) = (self.si(k - 1), self.si(0));
                Ok(M(self.vecs(&x).into_iter().map(|x| {
                    let l = self.e(Op::And, Cl::V, x, k, NONE, 0);
                    self.e(Op::VICmp(if *op == BinOp::Eq { CC::Eq } else { CC::Ne }), Cl::M, l, z, NONE, 0)
                }).collect()))
            }
            HK::Bin(op, a, b) => {
                let (x, y) = (self.ex(a)?, self.ex(b)?);
                match op {
                    BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => self.compare(*op, &x, &y, a.ty),
                    _ => self.bin(*op, &x, &y, a.ty, e.span),
                }
            }
            HK::Neg(a) => {
                let x = self.ex(a)?;
                if a.ty == FLOAT {
                    return Ok(X(self.vecs(&x).into_iter().map(|x| self.e(Op::FNeg, Cl::V, x, NONE, NONE, 0)).collect()));
                }
                let z = S(self.l.int(0));
                self.bin(BinOp::Sub, &z, &x, INT, e.span)
            }
            HK::Not(a) => {
                let x = self.ex(a)?;
                let x = self.masks(&x);
                Ok(M(x.into_iter().map(|x| self.e(Op::MNot, Cl::M, x, NONE, NONE, 0)).collect()))
            }
            HK::Index(..) | HK::Field(..) => self.element(e),
            HK::If(c, a, b) => {
                let c = self.ex(c)?;
                if let S(c) = c {
                    let c = [self.masks(&S(c))].concat();
                    return self.pick(&c, a, b);
                }
                let c = self.masks(&c);
                self.pick(&c, a, b)
            }
            HK::Call(id, args) => self.call(*id, args, e),
            HK::B(b, v) => self.builtin(*b, v, e),
            _ => Err(No),
        }
    }
    fn pick(&mut self, c: &[V], a: &HExpr, b: &HExpr) -> R<Val> {
        let m0 = self.mask.clone();
        self.mask = self.m2(Op::MAnd, c, &m0);
        let x = self.ex(a);
        self.mask = c.iter().zip(&m0).map(|(c, m)| self.e(Op::MAndNot, Cl::M, *c, *m, NONE, 0)).collect();
        let y = self.ex(b);
        self.mask = m0;
        let (x, y) = (x?, y?);
        let (x, y) = (self.vary(x, a.ty), self.vary(y, a.ty));
        Ok(self.blend(c, &x, &y))
    }
    fn compare(&mut self, op: BinOp, x: &Val, y: &Val, ty: Ty) -> R<Val> {
        if let (S(a), S(b)) = (x, y) {
            return Ok(S(self.l.compare(op, &[*a], &[*b], ty)));
        }
        let cc = match op { BinOp::Eq => CC::Eq, BinOp::Ne => CC::Ne, BinOp::Lt => CC::Lt, BinOp::Le => CC::Le, BinOp::Gt => CC::Gt, _ => CC::Ge };
        if ty == BOOL {
            let (a, b) = (self.masks(x), self.masks(y));
            return match cc {
                CC::Ne => Ok(M(self.m2(Op::MXor, &a, &b))),
                CC::Eq => {
                    let x = self.m2(Op::MXor, &a, &b);
                    Ok(M(x.into_iter().map(|x| self.e(Op::MNot, Cl::M, x, NONE, NONE, 0)).collect()))
                }
                _ => Err(No),
            };
        }
        let (a, b) = (self.vecs(x), self.vecs(y));
        let o = if ty == FLOAT { Op::VFCmp(cc) } else { Op::VICmp(cc) };
        Ok(M((0..self.u).map(|g| self.e(o, Cl::M, a[g], b[g], NONE, 0)).collect()))
    }
    fn minmax(&mut self, max: bool, x: &Val, y: &Val, ty: Ty) -> R<Val> {
        if let (S(a), S(b)) = (x, y) {
            return Ok(S(self.l.minmax(max, *a, *b, ty)));
        }
        let o = match (ty == FLOAT, max) { (true, true) => Op::FMax, (true, _) => Op::FMin, (_, true) => Op::IMax, _ => Op::IMin };
        let (a, b) = (self.vecs(x), self.vecs(y));
        Ok(X((0..self.u).map(|g| self.e(o, Cl::V, a[g], b[g], NONE, 0)).collect()))
    }
    fn bin(&mut self, op: BinOp, x: &Val, y: &Val, ty: Ty, sp: Span) -> R<Val> {
        if let (S(a), S(b)) = (x, y) {
            if ty == FLOAT && op == BinOp::Rem {
                return Err(No);
            }
            return Ok(S(self.l.arith(op, &[*a], &[*b], ty, sp)[0]));
        }
        if ty == FLOAT {
            let o = match op { BinOp::Add => Op::FAdd, BinOp::Sub => Op::FSub, BinOp::Mul => Op::FMul, BinOp::Div => Op::FDiv, _ => return Err(No) };
            let (a, b) = (self.vecs(x), self.vecs(y));
            return Ok(X((0..self.u).map(|g| self.e(o, Cl::V, a[g], b[g], NONE, 0)).collect()));
        }
        if ty == BOOL {
            let o = match op { BinOp::BitAnd => Op::MAnd, BinOp::BitOr => Op::MOr, BinOp::BitXor => Op::MXor, _ => return Err(No) };
            let (a, b) = (self.masks(x), self.masks(y));
            return Ok(M(self.m2(o, &a, &b)));
        }
        if ty != INT {
            return Err(No);
        }
        // Counting plus or minus something fixed still counts.
        let lin = match (op, x, y) {
            (BinOp::Add, L(b), S(s)) | (BinOp::Add, S(s), L(b)) => Some(self.e(Op::AddT, Cl::I, *b, *s, NONE, BAIL)),
            (BinOp::Sub, L(b), S(s)) => Some(self.e(Op::SubT, Cl::I, *b, *s, NONE, BAIL)),
            _ => None,
        };
        if let Some(b) = lin {
            let k = self.l.int(self.u as i64 * 8);
            self.e(Op::AddT, Cl::I, b, k, NONE, BAIL);
            return Ok(L(b));
        }
        let kx = if let S(s) = x { self.l.const_of(*s) } else { None };
        let ky = if let S(s) = y { self.l.const_of(*s) } else { None };
        let (a, b) = (self.vecs(x), self.vecs(y));
        let m = self.mask.clone();
        let u = self.u;
        let mut out = vec![];
        for g in 0..u {
            let (a, b, m) = (a[g], b[g], m[g]);
            let v2 = |s: &mut Self, o: Op, a: V, b: V| s.e(o, Cl::V, a, b, NONE, 0);
            out.push(match op {
                BinOp::Add => {
                    let r = v2(self, Op::Add, a, b);
                    // Overflow shows as a sign that neither side had: (a ^ r) & (b ^ r).
                    let t = self.e(Op::Tern, Cl::V, a, b, r, 0x42);
                    self.bad_sign(t, m);
                    r
                }
                BinOp::Sub => {
                    let r = v2(self, Op::Sub, a, b);
                    // (a ^ b) & (a ^ r)
                    let t = self.e(Op::Tern, Cl::V, a, b, r, 0x18);
                    self.bad_sign(t, m);
                    r
                }
                BinOp::Mul => match (kx, ky) {
                    (Some(k), _) => self.mul_const(b, k, m, true),
                    (_, Some(k)) => self.mul_const(a, k, m, true),
                    _ => {
                        // Too big to be sure means too big.
                        let (fa, fb) = (self.e(Op::I2F, Cl::V, a, NONE, NONE, 0), self.e(Op::I2F, Cl::V, b, NONE, NONE, 0));
                        let p = v2(self, Op::FMul, fa, fb);
                        let p = self.e(Op::FAbs, Cl::V, p, NONE, NONE, 0);
                        let lim = self.sf((1i64 << 62) as f64);
                        let c = self.e(Op::VFCmp(CC::Ge), Cl::M, p, lim, m, 0);
                        self.bad(c);
                        v2(self, Op::Mul, a, b)
                    }
                },
                BinOp::Div | BinOp::Rem => self.div(op == BinOp::Rem, a, b, ky, m),
                BinOp::BitAnd => v2(self, Op::And, a, b),
                BinOp::BitOr => v2(self, Op::Or, a, b),
                BinOp::BitXor => v2(self, Op::Xor, a, b),
                BinOp::Shl | BinOp::Shr => {
                    let o = if op == BinOp::Shl { Op::Shl } else { Op::Sar };
                    let b = match ky {
                        Some(k) => self.si(k & 63),
                        None => {
                            let k = self.si(63);
                            v2(self, Op::And, b, k)
                        }
                    };
                    v2(self, o, a, b)
                }
                _ => return Err(No),
            });
        }
        Ok(X(out))
    }
    fn mul_const(&mut self, a: V, k: i64, m: V, check: bool) -> V {
        if k == 0 {
            return self.si(0);
        }
        if k == 1 {
            return a;
        }
        if check {
            // |a| <= MAX / |k|, as one unsigned comparison.
            let lim = i64::MAX as u64 / k.unsigned_abs();
            let (l, w) = (self.si(lim as i64), self.si((2 * lim + 1) as i64));
            let t = self.e(Op::Add, Cl::V, a, l, NONE, 0);
            let b = self.e(Op::VICmp(CC::UGe), Cl::M, t, w, m, 0);
            self.bad(b);
        }
        let sh = |s: &mut Self, n: u32| {
            let n = s.si(n as i64);
            s.e(Op::Shl, Cl::V, a, n, NONE, 0)
        };
        if k > 0 {
            let u = k as u64;
            if u.is_power_of_two() {
                return sh(self, u.trailing_zeros());
            }
            if (u - 1).is_power_of_two() {
                let t = sh(self, (u - 1).trailing_zeros());
                return self.e(Op::Add, Cl::V, t, a, NONE, 0);
            }
            if (u + 1).is_power_of_two() {
                let t = sh(self, (u + 1).trailing_zeros());
                return self.e(Op::Sub, Cl::V, t, a, NONE, 0);
            }
        }
        let b = self.si(k);
        self.e(Op::Mul, Cl::V, a, b, NONE, 0)
    }
    fn div(&mut self, rem: bool, a: V, b: V, k: Option<i64>, m: V) -> V {
        let e = |s: &mut Self, o: Op, a: V, b: V| s.e(o, Cl::V, a, b, NONE, 0);
        if let Some(k) = k.filter(|k| *k > 0 && (*k as u64).is_power_of_two()) {
            let n = k.trailing_zeros() as i64;
            if n == 0 {
                return if rem { self.si(0) } else { a };
            }
            if rem {
                let l = self.si(k - 1);
                return e(self, Op::And, a, l);
            }
            // Rounds toward zero: negative numbers get k - 1 added first.
            let bias = if n == 1 {
                let c = self.si(63);
                e(self, Op::Shr, a, c)
            } else {
                let (c, d) = (self.si(63), self.si(64 - n));
                let s = e(self, Op::Sar, a, c);
                e(self, Op::Shr, s, d)
            };
            let t = e(self, Op::Add, a, bias);
            let n = self.si(n);
            return e(self, Op::Sar, t, n);
        }
        // Below 2^52 a rounded double quotient, cut off, is exact.
        let (h, w) = (self.si(1 << 52), self.si(1 << 53));
        let t = e(self, Op::Add, a, h);
        let c = self.e(Op::VICmp(CC::UGe), Cl::M, t, w, m, 0);
        self.bad(c);
        if !k.is_some_and(|k| k > 0 && k < 1 << 52) {
            let o = self.si(1);
            let t = e(self, Op::Sub, b, o);
            let c = self.e(Op::VICmp(CC::UGe), Cl::M, t, h, m, 0);
            self.bad(c);
        }
        let (fa, fb) = (self.e(Op::I2F, Cl::V, a, NONE, NONE, 0), match k { Some(k) => self.sf(k as f64), None => self.e(Op::I2F, Cl::V, b, NONE, NONE, 0) });
        let q = e(self, Op::FDiv, fa, fb);
        let q = self.e(Op::F2I, Cl::V, q, NONE, NONE, 0);
        if !rem {
            return q;
        }
        let p = match k { Some(k) => self.mul_const(q, k, m, false), None => e(self, Op::Mul, q, b) };
        let r = e(self, Op::Sub, a, p);
        // The divisor is above zero here, and so is the result.
        let (s, d) = (self.si(63), match k { Some(k) => self.si(k), None => b });
        let s = e(self, Op::Sar, r, s);
        let s = e(self, Op::And, s, d);
        e(self, Op::Add, r, s)
    }

    /// Lanes of the mask whose index is inside; the others are marked for the scalar version.
    fn inside(&mut self, at: V, len: V, m: &[V]) -> Vec<V> {
        if *m == self.top[..] {
            // The first and the last lane decide.
            self.need_below(at, len);
            let n = self.n;
            let last = self.l.bin(Op::Add, at, n);
            let last = self.l.addi(last, -1);
            self.need_below(last, len);
            return m.to_vec();
        }
        let i = self.vecs(&L(at));
        self.inside_x(&i, len, m)
    }
    fn inside_x(&mut self, i: &[V], len: V, m: &[V]) -> Vec<V> {
        let l = self.splat(len);
        (0..self.u).map(|g| {
            let ok = self.e(Op::VICmp(CC::ULt), Cl::M, i[g], l, m[g], 0);
            let b = self.e(Op::MXor, Cl::M, ok, m[g], NONE, 0);
            self.bad(b);
            ok
        }).collect()
    }
    /// `a[i]`, or a field of it.
    fn element(&mut self, e: &HExpr) -> R<Val> {
        let mut off = 0;
        let mut x = e;
        while let HK::Field(a, i) = &x.k {
            let T::Struct(s) = self.l.t().get(a.ty) else { return Err(No) };
            off += self.l.t().field_off(s, *i) as i64 * 8;
            x = a;
        }
        let HK::Index(a, i) = &x.k else { return Err(No) };
        // An array that this loop also writes isn't read here; the checker sees to that.
        if !self.uniform(a) {
            return Err(No);
        }
        let h = self.l.expr(a)[0];
        let i = self.ex(i)?;
        let data = self.l.load(Mem::Hdr, Cl::I, h, 0);
        let len = self.l.load(Mem::Hdr, Cl::I, h, 8);
        let st = self.l.t().stride(x.ty) as i64;
        let (_, mk) = kinds(self.l.t(), e.ty)[0];
        let byte = st == 1;
        let m = self.mask.clone();
        let mut out = vec![];
        if let (L(at), true) = (&i, st == 8 || byte) {
            let ok = self.inside(*at, len, &m);
            for g in 0..self.u {
                out.push(self.l.emit(Op::VLoad(mk, st as u8, byte), Cl::V, data, *at, ok[g], g as i64 * st * 8));
            }
        } else {
            let i = self.vecs(&i);
            let ok = self.inside_x(&i, len, &m);
            for g in 0..self.u {
                let ix = if st > 8 { self.mul_const(i[g], st, ok[g], false) } else { i[g] };
                out.push(self.l.emit(Op::VGather(mk, if st == 8 { 8 } else { 1 }, byte), Cl::V, data, ix, ok[g], off));
            }
        }
        if e.ty == BOOL {
            let (z, ff) = (self.si(0), self.si(255));
            let out: Vec<V> = out.into_iter().map(|x| if byte { self.e(Op::And, Cl::V, x, ff, NONE, 0) } else { x }).collect();
            return Ok(M(out.into_iter().map(|x| self.e(Op::VICmp(CC::Ne), Cl::M, x, z, NONE, 0)).collect()));
        }
        Ok(X(out))
    }

    fn builtin(&mut self, b: Bi, v: &[HExpr], e: &HExpr) -> R<Val> {
        let one = |s: &mut Self, o: Op, x: &Val| X(s.vecs(x).into_iter().map(|x| s.e(o, Cl::V, x, NONE, NONE, 0)).collect());
        match b {
            Bi::Sqrt | Bi::Floor | Bi::Ceil | Bi::Round => {
                let x = self.ex(&v[0])?;
                Ok(one(self, match b { Bi::Sqrt => Op::FSqrt, Bi::Round => Op::FRound(0), Bi::Floor => Op::FRound(1), _ => Op::FRound(2) }, &x))
            }
            Bi::Abs if v[0].ty == FLOAT => {
                let x = self.ex(&v[0])?;
                Ok(one(self, Op::FAbs, &x))
            }
            Bi::Abs => {
                let x = self.ex(&v[0])?;
                let z = S(self.l.int(0));
                let n = self.bin(BinOp::Sub, &z, &x, INT, e.span)?;
                self.minmax(true, &x, &n, INT)
            }
            Bi::Min | Bi::Max => {
                let (x, y) = (self.ex(&v[0])?, self.ex(&v[1])?);
                self.minmax(b == Bi::Max, &x, &y, e.ty)
            }
            Bi::ToFloat if v[0].ty == INT => {
                let x = self.ex(&v[0])?;
                Ok(one(self, Op::I2F, &x))
            }
            Bi::ToInt if v[0].ty == FLOAT => {
                let x = self.ex(&v[0])?;
                let r = one(self, Op::F2I, &x);
                let X(xs) = &r else { unreachable!() };
                let lim = self.si(i64::MIN);
                for g in 0..self.u {
                    let m = self.mask[g];
                    let c = self.e(Op::VICmp(CC::Eq), Cl::M, xs[g], lim, m, 0);
                    self.bad(c);
                }
                Ok(r)
            }
            Bi::ToInt if v[0].ty == BOOL => {
                let x = self.ex(&v[0])?;
                Ok(X(self.vecs(&x)))
            }
            _ => Err(No),
        }
    }

    /// Small functions are lowered in place; `return` turns lanes off until the end.
    fn call(&mut self, id: FnId, args: &[HArg], e: &HExpr) -> R<Val> {
        let f = &self.l.h.fns[id as usize];
        if self.l.sizes[id as usize] > 60 || self.l.frames.len() > 4 || self.l.frames.iter().any(|x| x.fun == id as usize) || has_heap_locals(self.l.h, f, self.l.allocs) || is_heap(self.l.t(), f.ret) {
            return Err(No);
        }
        let mut vals = vec![];
        for a in args {
            let HArg::Val(x) = a else { return Err(No) };
            vals.push(self.ex(x)?);
        }
        let mut sh = vec![false; f.vars.len()];
        for (p, v) in f.params.iter().zip(&vals) {
            sh[*p as usize] = !matches!(v, S(_));
        }
        let early = f.body.split_last().is_some_and(|(_, b)| leaves(b, false, false, true));
        loop {
            let mut ch = false;
            shapes(&f.body, early, &mut sh, &mut ch);
            if !ch {
                break;
            }
        }
        let keep = self.env.len();
        let old = std::mem::replace(&mut self.sh, sh);
        self.l.frame(id as usize, Some(0));
        let conts = std::mem::take(&mut self.conts);
        self.env.resize(self.l.env.len(), None);
        self.home.resize(self.l.env.len(), vec![]);
        for (p, v) in f.params.iter().zip(vals) {
            let i = self.l.slot(*p).start;
            self.set(i, v);
        }
        // The result is one more word.
        self.l.env.push(NONE);
        self.env.push(None);
        let m0 = self.mask.clone();
        self.home.push(m0.clone());
        let ri = self.env.len() - 1;
        let z = if f.ret == FLOAT { self.sf(0.0) } else { self.si(0) };
        let init = if f.ret == BOOL { M(self.none()) } else { X(vec![z; self.u]) };
        self.set(ri, init);
        self.rets.push(ri);
        // `return` inside a branch that is skipped when empty needs the result carried out of it.
        self.conts.push(Some(ri));
        let split = self.split.take();
        let r = self.block(&f.body);
        self.split = split;
        self.conts = conts;
        self.rets.pop();
        self.mask = m0;
        let out = self.env[ri].clone();
        self.l.frames.pop();
        self.env.truncate(keep);
        self.home.truncate(keep);
        self.l.env.truncate(keep);
        self.sh = old;
        r?;
        let _ = e;
        out.ok_or(No)
    }
}
