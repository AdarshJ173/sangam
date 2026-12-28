//! From the checked program to SSA. Shares common subexpressions as it goes: scopes nest the way
//! blocks dominate each other, so a value found in an outer scope is always available.

use crate::ast::{AssignOp, BinOp};
use crate::check::root_var;
use crate::diag::Span;
use crate::hir::*;
use crate::ir::*;
use crate::rt::ctx;
use crate::rt::f as rf;
use std::collections::HashMap;

mod vec;
pub use vec::BAIL;

#[derive(Clone, Debug)]
pub enum TrapKind {
    Index,
    Overflow(&'static str),
    DivZero,
    Key,
    Stack,
    /// The runtime function already wrote the message.
    Rt,
}
#[derive(Clone, Debug)]
pub struct TrapInfo {
    pub span: Span,
    pub kind: TrapKind,
}

pub struct SrcDesc {
    pub kind: SrcKind,
    pub rec: Ty,
    /// Lines without this text do nothing in the loop's body, so the reader may leave them out.
    pub need: Vec<u8>,
    pub skip: bool,
    /// See `text_stays`.
    pub stays: u8,
}
pub struct FlowDesc {
    /// Index of the scalar version in `Unit::funcs`, and of the vector one.
    pub func: usize,
    pub vfunc: Option<usize>,
    pub accs: Vec<(Ty, Merge)>,
    pub caps: Vec<Ty>,
    pub src: Option<SrcDesc>,
    pub span: Span,
    /// Hash of everything that decides what the body computes, captured values aside.
    pub code: u64,
    /// See `rt::FlowRt::group`.
    pub group: bool,
    /// The body opens files that no key covers.
    pub opens: bool,
    /// Float sums keep one partial per lane so that scalar and vector code agree.
    pub lanes: bool,
}

#[derive(Default)]
pub struct Unit {
    pub funcs: Vec<Func>,
    pub traps: Vec<TrapInfo>,
    pub flows: Vec<FlowDesc>,
    pub srcs: Vec<SrcDesc>,
    pub sorts: Vec<Vec<Ty>>,
}

pub struct Options {
    pub inline: bool,
    pub vector: bool,
}

type Key = (Op, V, V, V, i64, u32);

struct Frame {
    fun: usize,
    /// First env word of each variable.
    off: Vec<u32>,
    /// For an inlined call: where `return` goes.
    ret: Option<B>,
    aliased: Vec<bool>,
    /// In a loop over a file that may give its memory back before text from it is done with.
    loose: bool,
}
struct LoopCtx {
    brk: B,
    cont: B,
    /// Env words that may differ at the loop's edges.
    set: Vec<usize>,
}

pub struct Lower<'h> {
    /// The next new list or map holds the same lists and maps as what it is made from, `Bi::Shallow`.
    flat: bool,
    h: &'h Hir,
    pub u: &'h mut Unit,
    opt: &'h Options,
    f: Func,
    cur: B,
    dead: bool,
    env: Vec<V>,
    frames: Vec<Frame>,
    gvn: HashMap<Key, V>,
    log: Vec<Key>,
    epoch: [u32; 6],
    epochs: u32,
    depth: u32,
    loops: Vec<LoopCtx>,
    /// Inside a flow's own function.
    in_flow: bool,
    /// In a vector version, where every trap means "leave it to the scalar version".
    bail: bool,
    /// Outside ints whose additions are watched, see `ctx::SUMS`.
    sums: Vec<VarId>,
    /// The outside variables that this flow writes.
    accs: Vec<VarId>,
    sizes: &'h [usize],
    /// Which functions might allocate.
    allocs: &'h [bool],
    src: &'h str,
    /// Remainders by powers of two: what was divided, and by what.
    rems: HashMap<V, V>,
}

#[derive(Clone, Copy, PartialEq)]
enum Look {
    Slot = 0,
    Get = 1,
    Find = 2,
    /// Defaults if missing.
    Peek = 3,
}

#[derive(Clone)]
enum Loc {
    Words(Vec<V>),
    Mem { base: V, idx: V, scale: u8, off: i64, any: bool, byte: bool },
}

/// The text a line must contain for a loop over lines to do anything with it: the body is
/// `if line.contains("text") && ... { ... }`, or starts with `if !line.contains("text") { continue }`.
fn needed(s: &Source, ix: Option<VarId>, line: VarId, body: &[HS]) -> Vec<u8> {
    fn first<'a>(c: &'a HExpr, line: VarId, not: bool) -> Option<&'a str> {
        match &c.k {
            HK::Not(a) => first(a, line, !not),
            HK::Bin(BinOp::And, a, _) if !not => first(a, line, not),
            HK::Bin(BinOp::Or, a, _) if not => first(a, line, not),
            HK::B(Bi::StrContains, v) if !not => match (&v[0].k, &v[1].k) {
                (HK::Var(x), HK::Str(t)) if *x == line => Some(t),
                _ => None,
            },
            _ => None,
        }
    }
    let t = match (&s.kind, ix, body) {
        (SrcKind::Lines, None, [HS { k: SK::If(c, _, no), .. }]) if no.is_empty() => first(c, line, false),
        (SrcKind::Lines, None, [HS { k: SK::If(c, yes, no), .. }, ..]) if no.is_empty() && matches!(yes[..], [HS { k: SK::Continue, .. }]) => first(c, line, true),
        _ => None,
    };
    t.filter(|t| !t.contains(['\n', '\r'])).unwrap_or("").as_bytes().to_vec()
}

/// Do the merges of this flow give the same in any order? Then one thread's chunks can share their
/// private results.
fn order_free(t: &Types, vars: &[Var], f: &Flow) -> bool {
    fn exact(t: &Types, ty: Ty, m: &Merge, top: bool) -> bool {
        match (m, t.get(ty)) {
            (Merge::Keep, _) => true,
            (Merge::Add | Merge::Max | Merge::Min | Merge::Or | Merge::And, T::Int) | (Merge::Or | Merge::And, T::Bool) => true,
            (Merge::Struct(v), T::Struct(s)) => v.iter().zip(&t.structs[s as usize].fields).all(|(m, f)| exact(t, f.ty, m, false)),
            (Merge::Map(m), T::Map(_, v)) => top && exact(t, v, m, false),
            _ => false,
        }
    }
    if !f.accs.iter().all(|(v, m)| exact(t, vars[*v as usize].ty, m, true)) || !f.accs.iter().any(|a| matches!(a.1, Merge::Map(_))) {
        return false;
    }
    // Additions are watched where they happen, see `ctx::SUMS`; a flow inside is another function.
    let mut inner = false;
    deep(&f.body, &mut |s| inner |= matches!(&s.k, SK::Flow(_)), &mut |_| {});
    !inner
}

/// Rough size of a body, for inlining. Recursive or large functions are never inlined.
fn size_block(b: &[HS]) -> usize {
    b.iter().map(size_stmt).sum()
}
fn size_place(p: &Place) -> usize {
    1 + p.proj.iter().map(|x| match x { Proj::Field(_) => 0, Proj::Index(e) => 2 + size(e), Proj::Key(e) => 6 + size(e) }).sum::<usize>()
}
fn size_stmt(s: &HS) -> usize {
    match &s.k {
        SK::Let(_, e) => size(e),
        SK::Assign(p, _, e) => size_place(p) + size(e),
        SK::Push(p, e) => 10 + size_place(p) + size(e),
        SK::Expr(e) => size(e),
        SK::If(c, a, b) => 2 + size(c) + size_block(a) + size_block(b),
        SK::While(c, b) => 4 + 2 * size(c) + size_block(b),
        SK::For(It::Range(_, a, b), body) => 6 + size(a) + size(b) + size_block(body),
        SK::For(_, body) => 15 + size_block(body),
        SK::Return(e) => 1 + e.as_ref().map(size).unwrap_or(0),
        SK::Assert(e) => 8 + size(e),
        SK::Break | SK::Continue => 1,
        SK::Flow(_) => 1000,
        _ => 20,
    }
}
fn size(e: &HExpr) -> usize {
    match &e.k {
        HK::Int(_) | HK::Float(_) | HK::Bool(_) | HK::Str(_) | HK::Var(_) => 1,
        HK::Bin(_, a, b) => 1 + size(a) + size(b),
        HK::Neg(a) | HK::Not(a) | HK::Field(a, _) => size(a),
        HK::Call(_, v) => 1000 + v.len(),
        HK::Index(a, b) => 3 + size(a) + size(b),
        HK::MapGet(a, b) => 6 + size(a) + size(b),
        HK::Struct(v) | HK::Array(v) => 2 + v.iter().map(size).sum::<usize>(),
        HK::If(c, a, b) => 2 + size(c) + size(a) + size(b),
        HK::B(_, v) => 3 + v.iter().map(size).sum::<usize>(),
        HK::Block(b, e) => size_block(b) + size(e),
        _ => 15,
    }
}

/// Which variables a body may change (their env words or what they hold).
pub fn changed(b: &[HS], out: &mut Vec<VarId>) {
    fn ex(e: &HExpr, out: &mut Vec<VarId>) {
        walk(e, &mut |e| match &e.k {
            HK::Pop(p) => out.push(p.root),
            HK::Call(_, v) => {
                for a in v {
                    if let HArg::Mut(p) = a {
                        out.push(p.root)
                    }
                }
            }
            HK::Block(b, _) => changed(b, out),
            _ => {}
        })
    }
    for s in b {
        match &s.k {
            SK::Assign(p, ..) | SK::Push(p, _) | SK::Sort(p, ..) | SK::Reverse(p) | SK::Clear(p) | SK::Remove(p, _) => out.push(p.root),
            SK::If(_, a, b) => {
                changed(a, out);
                changed(b, out)
            }
            SK::While(_, b) | SK::For(_, b) => changed(b, out),
            SK::Flow(f) => out.extend(f.accs.iter().map(|a| a.0)),
            _ => {}
        }
        exprs(s, &mut |e| ex(e, out));
    }
}
/// The expressions directly in a statement (not those of nested statements).
pub fn exprs(s: &HS, f: &mut impl FnMut(&HExpr)) {
    let pl = |p: &Place, f: &mut dyn FnMut(&HExpr)| {
        for x in &p.proj {
            if let Proj::Index(e) | Proj::Key(e) = x {
                f(e)
            }
        }
    };
    let it = |i: &It, f: &mut dyn FnMut(&HExpr)| match i {
        It::Range(_, a, b) => {
            f(a);
            f(b)
        }
        It::Arr(_, _, a) | It::Map(_, _, a) => f(a),
        It::Src(_, _, s) => f(&s.path),
    };
    match &s.k {
        SK::Let(_, e) | SK::Expr(e) | SK::Assert(e) => f(e),
        SK::Assign(p, _, e) | SK::Push(p, e) | SK::Remove(p, e) => {
            pl(p, f);
            f(e)
        }
        SK::Sort(p, _, v) => {
            pl(p, f);
            v.iter().for_each(|e| f(e))
        }
        SK::Reverse(p) | SK::Clear(p) => pl(p, f),
        SK::If(c, ..) | SK::While(c, _) => f(c),
        SK::For(i, _) => it(i, f),
        SK::Flow(w) => it(&w.it, f),
        SK::Return(Some(e)) => f(e),
        _ => {}
    }
}
/// Visits an expression and everything in it, but not statements inside comprehensions.
pub fn walk(e: &HExpr, f: &mut impl FnMut(&HExpr)) {
    f(e);
    match &e.k {
        HK::Bin(_, a, b) | HK::Index(a, b) | HK::MapGet(a, b) | HK::Fill(a, b) => {
            walk(a, f);
            walk(b, f)
        }
        HK::Neg(a) | HK::Not(a) | HK::Field(a, _) | HK::Block(_, a) => walk(a, f),
        HK::Call(_, v) => {
            for a in v {
                match a {
                    HArg::Val(e) => walk(e, f),
                    HArg::Mut(p) => {
                        for x in &p.proj {
                            if let Proj::Index(e) | Proj::Key(e) = x {
                                walk(e, f)
                            }
                        }
                    }
                }
            }
        }
        HK::Struct(v) | HK::Array(v) | HK::B(_, v) => v.iter().for_each(|e| walk(e, f)),
        HK::Map(v) => v.iter().for_each(|(a, b)| {
            walk(a, f);
            walk(b, f)
        }),
        HK::Slice(a, b, c) => {
            walk(a, f);
            for x in [b, c].into_iter().flatten() {
                walk(x, f)
            }
        }
        HK::If(a, b, c) => {
            walk(a, f);
            walk(b, f);
            walk(c, f)
        }
        HK::Interp(v) => v.iter().for_each(|p| {
            if let Piece::Val(e, _) = p {
                walk(e, f)
            }
        }),
        _ => {}
    }
}
/// Visits every statement and expression of a body, nested ones included.
pub fn deep(b: &[HS], fs: &mut dyn FnMut(&HS), fe: &mut dyn FnMut(&HExpr)) {
    for s in b {
        fs(s);
        let mut inner: Vec<Vec<HS>> = vec![];
        exprs(s, &mut |e| {
            walk(e, &mut |e| {
                fe(e);
                if let HK::Block(b, _) = &e.k {
                    inner.push(b.clone())
                }
            })
        });
        for b in inner {
            deep(&b, fs, fe);
        }
        match &s.k {
            SK::If(_, a, b) => {
                deep(a, fs, fe);
                deep(b, fs, fe)
            }
            SK::While(_, b) | SK::For(_, b) => deep(b, fs, fe),
            SK::Flow(f) => deep(&f.body, fs, fe),
            _ => {}
        }
    }
}

/// Which kinds of memory a body may write: `Hdr`, `I`, `F`, `P`, `Any`, `Own`.
fn clobbers(h: &Hir, b: &[HS]) -> [bool; 6] {
    let mut c = [false; 6];
    let all = [true, true, true, true, true, false];
    let c2 = std::cell::RefCell::new(&mut c);
    deep(
        b,
        &mut |s| match &s.k {
            SK::Assign(p, ..) => {
                let mut c = c2.borrow_mut();
                if p.proj.iter().any(|x| matches!(x, Proj::Key(_))) {
                    **c = all;
                } else if p.proj.iter().any(|x| matches!(x, Proj::Index(_))) {
                    for (_, m) in kinds(&h.types, p.ty) {
                        c[m as usize] = true;
                    }
                }
            }
            SK::Push(..) | SK::Sort(..) | SK::Reverse(..) | SK::Clear(..) | SK::Remove(..) | SK::Flow(_) => **c2.borrow_mut() = all,
            _ => {}
        },
        &mut |e| match &e.k {
            HK::Pop(_) => **c2.borrow_mut() = all,
            HK::Call(_, v) if v.iter().any(|a| matches!(a, HArg::Mut(_))) => **c2.borrow_mut() = all,
            _ => {}
        },
    );
    c
}

/// Class and memory kind of each word of a value.
pub fn kinds(t: &Types, ty: Ty) -> Vec<(Cl, Mem)> {
    fn go(t: &Types, ty: Ty, o: &mut Vec<(Cl, Mem)>) {
        match t.get(ty) {
            T::Int | T::Bool => o.push((Cl::I, Mem::I)),
            T::Float => o.push((Cl::F, Mem::F)),
            T::Str => {
                o.push((Cl::I, Mem::P));
                o.push((Cl::I, Mem::P))
            }
            T::Array(_) | T::Map(..) => o.push((Cl::I, Mem::P)),
            T::Struct(s) => t.structs[s as usize].fields.iter().for_each(|f| go(t, f.ty, o)),
            _ => {}
        }
    }
    let mut o = vec![];
    go(t, ty, &mut o);
    o
}

/// Does running this body leave newly made strings, arrays or map entries reachable from outside it?
fn escapes(h: &Hir, vars: &[Var], b: &[HS], inside: &mut Vec<VarId>) -> bool {
    let e = std::cell::Cell::new(false);
    let mut lets = vec![];
    let mut bad = false;
    deep(
        b,
        &mut |s| match &s.k {
            SK::Let(v, _) => lets.push(*v),
            SK::For(i, _) => match i {
                It::Range(v, ..) => lets.push(*v),
                It::Arr(a, v, _) | It::Src(a, v, _) => {
                    lets.push(*v);
                    lets.extend(*a)
                }
                It::Map(a, v, _) => {
                    lets.push(*v);
                    lets.push(*a)
                }
            },
            SK::Return(Some(x)) => bad |= h.types.has_heap(x.ty),
            SK::Flow(_) => bad = true,
            _ => {}
        },
        &mut |_| {},
    );
    inside.extend(&lets);
    if bad {
        return true;
    }
    // What a variable inside shares with one outside can be reached there.
    let fun = h.fns.iter().find(|f| std::ptr::eq(&f.vars[..], vars));
    if let Some(g) = fun.map(|f| &f.groups) {
        let out: std::collections::HashSet<VarId> = (0..g.len() as VarId).filter(|v| !inside.contains(v) || fun.unwrap().params.contains(v)).map(|v| g[v as usize]).collect();
        inside.retain(|v| !out.contains(&g[*v as usize]) || !h.types.has_container(vars[*v as usize].ty));
    }
    deep(
        b,
        &mut |s| match &s.k {
            SK::Assign(p, ..) if !inside.contains(&p.root) => e.set(e.get() || h.types.has_heap(p.ty) || p.proj.iter().any(|x| matches!(x, Proj::Key(_)))),
            SK::Push(p, _) if !inside.contains(&p.root) => e.set(true),
            _ => {}
        },
        &mut |x| {
            if let HK::Call(_, v) = &x.k {
                e.set(e.get() || v.iter().any(|a| matches!(a, HArg::Mut(p) if !inside.contains(&p.root) && h.types.has_heap(vars[p.root as usize].ty))))
            }
        },
    );
    e.get()
}
/// Can what a loop's body has read from its file be reached after the loop? 2: no. 1: only as single texts,
/// which are copied where they are stored. 0: perhaps. What goes into the results of a flow, `accs`, is copied anyway.
fn text_stays(h: &Hir, vars: &[Var], b: &[HS], accs: &[VarId]) -> u8 {
    let mut lets = vec![];
    escapes(h, vars, b, &mut lets);
    let heap = |t: Ty| if t == STR { 1 } else if h.types.has_heap(t) { 0 } else { 2 };
    let o = std::cell::Cell::new(2);
    let least = |x: u8| o.set(x.min(o.get()));
    let other = |p: &Place| !lets.contains(&p.root) && !accs.contains(&p.root);
    deep(
        b,
        &mut |s| match &s.k {
            SK::Flow(_) => least(0),
            SK::Return(Some(x)) => least(heap(x.ty)),
            SK::Assign(p, ..) if other(p) => {
                least(heap(p.ty));
                if p.proj.iter().any(|x| matches!(x, Proj::Key(k) if k.ty == STR)) {
                    least(1)
                }
            }
            SK::Push(p, e) if other(p) => {
                least(heap(e.ty));
                if p.proj.iter().any(|x| matches!(x, Proj::Key(k) if k.ty == STR)) {
                    least(1)
                }
            }
            _ => {}
        },
        &mut |x| {
            if let HK::Call(_, v) = &x.k {
                if v.iter().any(|a| matches!(a, HArg::Mut(p) if !lets.contains(&p.root) && h.types.has_heap(vars[p.root as usize].ty))) {
                    least(0)
                }
            }
        },
    );
    o.get()
}
/// Might running this body allocate?
fn allocates(b: &[HS], fns: &[bool]) -> bool {
    let e = std::cell::Cell::new(false);
    deep(
        b,
        &mut |s| {
            if matches!(s.k, SK::Push(..) | SK::Sort(..) | SK::Flow(_)) || matches!(&s.k, SK::Assign(p, op, _) if p.proj.iter().any(|x| matches!(x, Proj::Key(_))) || (*op == AssignOp::Add && p.ty == STR)) {
                e.set(true)
            }
        },
        &mut |x| {
            if matches!(x.k, HK::Interp(_) | HK::Array(_) | HK::Fill(..) | HK::Map(_) | HK::Slice(..) | HK::Block(..))
                || matches!(&x.k, HK::Call(f, _) if fns[*f as usize])
                || matches!(&x.k, HK::Bin(BinOp::Add, a, _) if a.ty == STR)
                || matches!(&x.k, HK::B(b, _) if !matches!(b, Bi::Len | Bi::Abs | Bi::Min | Bi::Max | Bi::Sqrt | Bi::Floor | Bi::Ceil | Bi::Round))
            {
                e.set(true)
            }
        },
    );
    e.get()
}

pub fn program(h: &Hir, opt: &Options, src: &str) -> Unit {
    let mut u = Unit::default();
    u.traps.push(TrapInfo { span: Span::default(), kind: TrapKind::Rt });
    let sizes: Vec<usize> = h.fns.iter().enumerate().map(|(i, f)| {
        if f.test.is_some() {
            return 9999;
        }
        // Calls make a function large, but not those of itself: these are unrolled up to a limit.
        let mut own = 0;
        deep(&f.body, &mut |_| {}, &mut |e| own += matches!(&e.k, HK::Call(g, _) if *g as usize == i) as usize);
        (size_block(&f.body) + f.params.len()).saturating_sub(own * 997)
    }).collect();
    let mut allocs = vec![false; h.fns.len()];
    loop {
        let next: Vec<bool> = h.fns.iter().map(|f| allocates(&f.body, &allocs)).collect();
        if next == allocs {
            break;
        }
        allocs = next;
    }
    // Flow bodies become functions of their own, numbered after the program's functions.
    u.funcs = vec![Func::default(); h.fns.len()];
    for i in 0..h.fns.len() {
        let mut l = Lower::new(h, &mut u, opt, &sizes, &allocs, src);
        l.function(i, src);
        let f = l.f;
        u.funcs[i] = f;
    }
    for f in u.funcs.iter_mut() {
        crate::opt::run(f);
    }
    u
}

impl<'h> Lower<'h> {
    fn new(h: &'h Hir, u: &'h mut Unit, opt: &'h Options, sizes: &'h [usize], allocs: &'h [bool], src: &'h str) -> Lower<'h> {
        Lower {
            flat: false,
            h, u, opt, f: Func::default(), cur: 0, dead: false, env: vec![], frames: vec![], gvn: HashMap::new(), log: vec![], epoch: [0; 6], epochs: 0, depth: 0,
            loops: vec![], in_flow: false, bail: false, sums: vec![], accs: vec![], sizes, allocs, src, rems: HashMap::new(),
        }
    }
    fn t(&self) -> &'h Types {
        &self.h.types
    }
    fn frame(&mut self, fun: usize, ret: Option<B>) {
        let vars = &self.h.fns[fun].vars;
        let mut off = Vec::with_capacity(vars.len());
        let mut n = self.env.len();
        for v in vars {
            off.push(n as u32);
            n += self.t().words(v.ty);
        }
        self.env.resize(n, NONE);
        self.frames.push(Frame { fun, off, ret, aliased: vec![false; vars.len()], loose: false });
    }
    fn var(&self, v: VarId) -> &'h Var {
        &self.h.fns[self.frames.last().unwrap().fun].vars[v as usize]
    }
    fn slot(&self, v: VarId) -> std::ops::Range<usize> {
        let o = self.frames.last().unwrap().off[v as usize] as usize;
        o..o + self.t().words(self.var(v).ty)
    }
    fn set(&mut self, v: VarId, w: &[V]) {
        let s = self.slot(v);
        self.env[s].copy_from_slice(w);
    }
    fn trap(&mut self, span: Span, kind: TrapKind) -> i64 {
        if self.bail {
            return BAIL;
        }
        self.u.traps.push(TrapInfo { span, kind });
        self.u.traps.len() as i64 - 1
    }

    // ---- building ----

    fn new_block(&mut self) -> B {
        let d = self.depth;
        self.f.block(d)
    }
    fn start(&mut self, b: B) {
        self.f.order.push(b);
        self.cur = b;
        self.dead = false;
    }
    fn end(&mut self, t: Term) {
        if !self.dead {
            self.f.blocks[self.cur as usize].term = t;
            self.dead = true;
        }
    }
    fn raw(&mut self, i: Inst) -> V {
        self.f.insts.push(i);
        let v = self.f.insts.len() as V - 1;
        if !self.dead {
            self.f.blocks[self.cur as usize].insts.push(v);
        }
        v
    }
    fn const_of(&self, v: V) -> Option<i64> {
        let i = &self.f.insts[v as usize];
        (i.op == Op::ConstI).then_some(i.imm)
    }
    fn emit(&mut self, op: Op, cl: Cl, a: V, b: V, c: V, imm: i64) -> V {
        use Op::*;
        if op.pure() || op.traps() {
            if let Some(v) = self.fold(op, a, b, c, imm) {
                return v;
            }
        }
        let (mut a, mut b) = (a, b);
        if matches!(op, Add | Mul | And | Or | Xor | AddT | MulT | FAdd | FMul | MulHi) && a > b {
            std::mem::swap(&mut a, &mut b);
        }
        let key = match op {
            Load(m, ..) | VLoad(m, ..) | VGather(m, ..) => Some((op, a, b, c, imm, self.epoch[m as usize])),
            o if o.traps() => Some((op, a, b, c, 0, 0)),
            o if o.pure() => Some((op, a, b, c, imm, 0)),
            _ => None,
        };
        if let Some(k) = key {
            if let Some(v) = self.gvn.get(&k) {
                return *v;
            }
            let v = self.raw(Inst { op, cl, a, b, c, imm });
            if !self.dead {
                self.gvn.insert(k, v);
                self.log.push(k);
            }
            return v;
        }
        self.raw(Inst { op, cl, a, b, c, imm })
    }
    fn fold(&mut self, op: Op, a: V, b: V, c: V, imm: i64) -> Option<V> {
        use Op::*;
        let ca = if a != NONE { self.const_of(a) } else { None };
        let cb = if b != NONE { self.const_of(b) } else { None };
        let k = |s: &mut Self, v: i64| Some(s.int(v));
        match (op, ca, cb) {
            (Add | AddT, Some(x), Some(y)) => x.checked_add(y).and_then(|v| k(self, v)),
            (Sub | SubT, Some(x), Some(y)) => x.checked_sub(y).and_then(|v| k(self, v)),
            (Mul | MulT, Some(x), Some(y)) => x.checked_mul(y).and_then(|v| k(self, v)),
            (Add | AddT, Some(0), _) => Some(b),
            (Add | AddT | Sub | SubT | Or | Xor | Shl | Sar | Shr, _, Some(0)) => Some(a),
            (Mul | MulT, _, Some(1)) => Some(a),
            (Mul | MulT, Some(1), _) => Some(b),
            (Mul | MulT, _, Some(0)) => k(self, 0),
            (Mul, _, Some(y)) if y > 0 && (y as u64).is_power_of_two() => {
                let s = self.int(y.trailing_zeros() as i64);
                Some(self.emit(Shl, Cl::I, a, s, NONE, 0))
            }
            (And, Some(x), Some(y)) => k(self, x & y),
            (Or, Some(x), Some(y)) => k(self, x | y),
            (Xor, Some(x), Some(y)) => k(self, x ^ y),
            (ICmp(cc), Some(x), Some(y)) => {
                let r = match cc {
                    CC::Eq => x == y,
                    CC::Ne => x != y,
                    CC::Lt => x < y,
                    CC::Le => x <= y,
                    CC::Gt => x > y,
                    CC::Ge => x >= y,
                    CC::UGe => x as u64 >= y as u64,
                    CC::ULt => (x as u64) < y as u64,
                };
                k(self, r as i64)
            }
            (Div, _, Some(1)) => Some(a),
            (Div, _, Some(d)) if d > 1 => Some(self.div_const(a, d)),
            (ICmp(CC::Eq | CC::Ne), _, Some(0)) if self.rems.contains_key(&a) => {
                // Whether there is a rest doesn't depend on its sign.
                let r = self.rems[&a];
                Some(self.emit(op, Cl::I, r, b, NONE, 0))
            }
            (Rem, _, Some(d)) if d > 1 => {
                // As in Python, the result has the divisor's sign.
                if (d as u64).is_power_of_two() {
                    let m = self.int(d - 1);
                    return Some(self.emit(And, Cl::I, a, m, NONE, 0));
                }
                let q = self.div_const(a, d);
                let m = self.emit(Mul, Cl::I, q, b, NONE, 0);
                let r = self.emit(Sub, Cl::I, a, m, NONE, 0);
                let s = self.int(63);
                let s = self.emit(Sar, Cl::I, r, s, NONE, 0);
                let s = self.emit(And, Cl::I, s, b, NONE, 0);
                let v = self.emit(Add, Cl::I, r, s, NONE, 0);
                self.rems.insert(v, r);
                Some(v)
            }
            (Select, Some(x), _) => Some(if x != 0 { b } else { c }),
            (I2F, Some(x), _) if imm == 0 => Some(self.float(x as f64)),
            _ if op == Select && b == c => Some(b),
            _ => None,
        }
    }
    /// Division by a constant as a multiply (Hacker's Delight, 10-1).
    fn div_const(&mut self, a: V, d: i64) -> V {
        let sign = {
            let s = self.int(63);
            self.emit(Op::Shr, Cl::I, a, s, NONE, 0)
        };
        if (d as u64).is_power_of_two() {
            let k = d.trailing_zeros() as i64;
            let s63 = self.int(63);
            let sg = self.emit(Op::Sar, Cl::I, a, s63, NONE, 0);
            let r = self.int(64 - k);
            let bias = self.emit(Op::Shr, Cl::I, sg, r, NONE, 0);
            let t = self.emit(Op::Add, Cl::I, a, bias, NONE, 0);
            let k = self.int(k);
            return self.emit(Op::Sar, Cl::I, t, k, NONE, 0);
        }
        let two63 = 1u128 << 63;
        let ad = d as u128;
        let anc = two63 - 1 - two63 % ad;
        let mut p = 63u32;
        loop {
            p += 1;
            let twop = 1u128 << p;
            if twop > anc * (ad - twop % ad) {
                let m = ((twop + ad - twop % ad) / ad) as u64 as i64;
                let mv = self.int(m);
                let mut q = self.emit(Op::MulHi, Cl::I, a, mv, NONE, 0);
                if m < 0 {
                    q = self.emit(Op::Add, Cl::I, q, a, NONE, 0);
                }
                let s = self.int(p as i64 - 64);
                let q = self.emit(Op::Sar, Cl::I, q, s, NONE, 0);
                return self.emit(Op::Add, Cl::I, q, sign, NONE, 0);
            }
        }
    }
    fn int(&mut self, i: i64) -> V {
        self.emit(Op::ConstI, Cl::I, NONE, NONE, NONE, i)
    }
    fn float(&mut self, f: f64) -> V {
        self.emit(Op::ConstF, Cl::F, NONE, NONE, NONE, f.to_bits() as i64)
    }
    fn bin(&mut self, op: Op, a: V, b: V) -> V {
        let cl = match op {
            Op::FAdd | Op::FSub | Op::FMul | Op::FDiv | Op::FMin | Op::FMax => Cl::F,
            _ => Cl::I,
        };
        self.emit(op, cl, a, b, NONE, 0)
    }
    fn addi(&mut self, a: V, i: i64) -> V {
        let c = self.int(i);
        self.bin(Op::Add, a, c)
    }
    fn load(&mut self, m: Mem, cl: Cl, base: V, off: i64) -> V {
        self.emit(Op::Load(m, 0, false), cl, base, NONE, NONE, off)
    }
    fn store(&mut self, m: Mem, base: V, off: i64, v: V) {
        self.emit(Op::Store(m, 0, false), Cl::I, base, NONE, v, off);
        self.bump(m);
    }
    fn bump(&mut self, m: Mem) {
        self.epochs += 1;
        self.epoch[m as usize] = self.epochs;
    }
    fn bump_all(&mut self, c: &[bool; 6]) {
        for (i, x) in c.iter().enumerate() {
            if *x {
                self.epochs += 1;
                self.epoch[i] = self.epochs;
            }
        }
    }
    /// `n` words of scratch space in the frame; returns its offset.
    fn scratch(&mut self, n: usize) -> i64 {
        let o = self.f.frame;
        self.f.frame += n.max(1) * 8;
        o as i64
    }
    fn addr(&mut self, off: i64) -> V {
        self.emit(Op::Frame, Cl::I, NONE, NONE, NONE, off)
    }
    /// Writes words into scratch space and returns its address.
    fn spill(&mut self, w: &[V]) -> V {
        let o = self.scratch(w.len());
        let a = self.addr(o);
        for (i, v) in w.iter().enumerate() {
            self.store(Mem::Own, a, i as i64 * 8, *v);
        }
        a
    }
    fn unspill(&mut self, a: V, ty: Ty) -> Vec<V> {
        self.bump(Mem::Own);
        kinds(self.t(), ty).into_iter().enumerate().map(|(i, (cl, _))| self.load(Mem::Own, cl, a, i as i64 * 8)).collect()
    }
    fn pool(&mut self, a: &[V]) -> (V, V) {
        let s = self.f.pool.len() as V;
        self.f.pool.extend_from_slice(a);
        (s, a.len() as V)
    }
    /// Calls a runtime function; the context comes first by itself.
    fn rt(&mut self, f: usize, args: &[V], trap: Option<Span>) -> V {
        let (a, b) = self.pool(args);
        let c = match trap {
            Some(s) => self.trap(s, TrapKind::Rt) as V,
            None => 0,
        };
        self.raw(Inst { op: Op::CallRt(trap.is_some()), cl: Cl::I, a, b, c, imm: f as i64 })
    }
    fn ctx_load(&mut self, off: usize) -> V {
        self.raw(Inst { op: Op::CtxLoad, cl: Cl::I, a: NONE, b: NONE, c: NONE, imm: off as i64 })
    }
    fn ctx_store(&mut self, off: usize, v: V) {
        self.raw(Inst { op: Op::CtxStore, cl: Cl::I, a: v, b: NONE, c: NONE, imm: off as i64 });
    }

    fn scope(&mut self) -> usize {
        self.log.len()
    }
    fn unscope(&mut self, m: usize) {
        for k in self.log.drain(m..) {
            self.gvn.remove(&k);
        }
    }

    /// Runs two alternatives and merges the environment (and `n` results).
    fn branch(&mut self, c: V, res: &[Cl], a: impl FnOnce(&mut Self) -> Vec<V>, b: impl FnOnce(&mut Self) -> Vec<V>) -> Vec<V> {
        if let Some(k) = self.const_of(c) {
            return if k != 0 { a(self) } else { b(self) };
        }
        let (ba, bb) = (self.new_block(), self.new_block());
        self.end(Term::Br(c, ba, bb));
        let env0 = self.env.clone();
        let ep0 = self.epoch;
        let m = self.scope();
        self.start(ba);
        let ra = a(self);
        self.unscope(m);
        let (ea, da, ca) = (std::mem::replace(&mut self.env, env0), self.dead, self.cur);
        let epa = std::mem::replace(&mut self.epoch, ep0);
        self.start(bb);
        let rb = b(self);
        self.unscope(m);
        let (db, cb) = (self.dead, self.cur);
        for i in 0..6 {
            if self.epoch[i] != ep0[i] || epa[i] != ep0[i] {
                self.epochs += 1;
                self.epoch[i] = self.epochs;
            }
        }
        match (da, db) {
            (true, true) => {
                self.dead = true;
                return rb;
            }
            (true, false) => return rb,
            (false, true) => {
                self.env = ea;
                self.env.resize(self.env.len(), NONE);
                self.cur = ca;
                self.dead = false;
                // Keep emission order right: continue in a fresh block.
                let j = self.new_block();
                self.end(Term::Jmp(j, vec![]));
                self.start(j);
                return ra;
            }
            _ => {}
        }
        let j = self.new_block();
        let (mut xa, mut xb) = (ra, rb);
        let mut out = vec![];
        for cl in res {
            out.push(self.f.param(j, *cl));
        }
        for i in 0..self.env.len().min(ea.len()) {
            if self.env[i] != ea[i] {
                if ea[i] == NONE || self.env[i] == NONE {
                    self.env[i] = NONE;
                    continue;
                }
                xa.push(ea[i]);
                xb.push(self.env[i]);
                let cl = self.f.insts[ea[i] as usize].cl;
                self.env[i] = self.f.param(j, cl);
            }
        }
        self.f.blocks[ca as usize].term = Term::Jmp(j, xa);
        self.f.blocks[cb as usize].term = Term::Jmp(j, xb);
        self.start(j);
        out
    }

    fn env_at(&self, set: &[usize]) -> Vec<V> {
        set.iter().map(|&i| self.env[i]).collect()
    }
    fn params_for(&mut self, b: B, set: &[usize]) -> Vec<V> {
        set.iter().map(|&i| { let cl = self.f.insts[self.env[i] as usize].cl; self.f.param(b, cl) }).collect()
    }

    /// A loop that has already been entered at least once: `pre` -> header -> ... -> latch.
    /// `next` runs in the latch and returns the condition to go on.
    fn looped(&mut self, body: &[HS], extra: Vec<V>, exit: B, set: Vec<usize>, run: impl FnOnce(&mut Self, &[V]), next: impl FnOnce(&mut Self, &[V]) -> (V, Vec<V>)) {
        let clob = clobbers(self.h, body);
        self.preload(body, &clob);
        let pre = self.cur;
        self.depth += 1;
        let header = self.new_block();
        let ex: Vec<V> = extra.iter().map(|v| { let cl = self.f.insts[*v as usize].cl; self.f.param(header, cl) }).collect();
        let ps = self.params_for(header, &set);
        let mut args = extra;
        args.extend(self.env_at(&set));
        self.end(Term::Jmp(header, args));
        let m = self.scope();
        self.bump_all(&clob);
        self.start(header);
        for (i, p) in set.iter().zip(&ps) {
            self.env[*i] = *p;
        }
        let latch = self.new_block();
        let lp = self.params_for(latch, &set);
        self.loops.push(LoopCtx { brk: exit, cont: latch, set: set.clone() });
        run(self, &ex);
        self.loops.pop();
        let a = self.env_at(&set);
        self.end(Term::Jmp(latch, a));
        // The latch is dominated by the header only, not by the body's inner scopes.
        self.unscope(m);
        let used = self.f.order.iter().any(|&b| matches!(&self.f.blocks[b as usize].term, Term::Jmp(t, _) if *t == latch));
        if used {
            self.start(latch);
            self.bump_all(&clob);
            for (i, p) in set.iter().zip(&lp) {
                self.env[*i] = *p;
            }
            let (c, nx) = next(self, &ex);
            let mut a = nx;
            a.extend(self.env_at(&set));
            let out = self.env_at(&set);
            match self.const_of(c) {
                Some(1) => self.end(Term::Jmp(header, a)),
                Some(0) => self.end(Term::Jmp(exit, out)),
                _ => {
                    let back = self.new_block();
                    self.depth -= 1;
                    let o = self.new_block();
                    self.depth += 1;
                    self.end(Term::Br(c, back, o));
                    self.start(back);
                    self.end(Term::Jmp(header, a));
                    self.start(o);
                    self.end(Term::Jmp(exit, out));
                }
            }
            self.unscope(m);
        }
        self.depth -= 1;
        self.f.loops.push(LoopInfo { pre, header });
        self.bump_all(&clob);
    }
    /// Array headers that the loop only reads are loaded once, before it.
    fn preload(&mut self, body: &[HS], clob: &[bool; 6]) {
        if clob[Mem::Hdr as usize] {
            return;
        }
        let mut vs: Vec<VarId> = vec![];
        let mut ch = vec![];
        changed(body, &mut ch);
        let mut lets = vec![];
        deep(body, &mut |s| if let SK::Let(v, _) = &s.k { lets.push(*v) }, &mut |e| {
            if let HK::Index(a, _) = &e.k {
                if let HK::Var(v) = a.k {
                    vs.push(v)
                }
            }
        });
        vs.sort();
        vs.dedup();
        for v in vs {
            let s = self.slot(v);
            if lets.contains(&v) || s.len() != 1 || self.env[s.start] == NONE || !matches!(self.t().get(self.var(v).ty), T::Array(_)) {
                continue;
            }
            let h = self.env[s.start];
            self.load(Mem::Hdr, Cl::I, h, 0);
            self.load(Mem::Hdr, Cl::I, h, 8);
        }
    }
    /// The env words a loop body may change, for loop-carried parameters.
    fn carried(&self, body: &[HS]) -> Vec<usize> {
        let mut vs = vec![];
        changed(body, &mut vs);
        let mut out: Vec<usize> = vs.iter().flat_map(|v| self.slot(*v)).filter(|&i| self.env[i] != NONE).collect();
        out.sort();
        out.dedup();
        out
    }
    fn exit_block(&mut self, set: &[usize]) -> (B, Vec<V>) {
        let e = self.new_block();
        let p = self.params_for(e, set);
        (e, p)
    }
    fn finish(&mut self, exit: B, ps: Vec<V>, set: &[usize]) {
        let reach = self.f.order.iter().any(|&b| matches!(&self.f.blocks[b as usize].term, Term::Jmp(t, _) if *t == exit));
        if !reach {
            self.dead = true;
            return;
        }
        self.start(exit);
        for (i, p) in set.iter().zip(ps) {
            self.env[*i] = p;
        }
    }

    /// `for i in lo..hi`, tested once before and then at the bottom.
    fn range(&mut self, body: &[HS], lo: V, hi: V, extra_set: &[usize], run: impl FnOnce(&mut Self, V)) {
        let mut set = self.carried(body);
        set.extend(extra_set);
        set.sort();
        set.dedup();
        let (exit, eps) = self.exit_block(&set);
        let c = self.bin(Op::ICmp(CC::Lt), lo, hi);
        let env0 = self.env.clone();
        let mut skip = None;
        match self.const_of(c) {
            Some(0) => return,
            Some(_) => {}
            None => {
                let (pre, sk) = (self.new_block(), self.new_block());
                self.end(Term::Br(c, pre, sk));
                skip = Some(sk);
                self.start(pre);
            }
        }
        let m = self.scope();
        self.looped(body, vec![lo], exit, set.clone(), |s, x| run(s, x[0]), |s, x| {
            let i2 = s.addi(x[0], 1);
            (s.bin(Op::ICmp(CC::Lt), i2, hi), vec![i2])
        });
        self.unscope(m);
        if let Some(sk) = skip {
            self.env = env0;
            self.start(sk);
            let a = self.env_at(&set);
            self.end(Term::Jmp(exit, a));
        }
        self.finish(exit, eps, &set);
    }

    // ---- functions ----

    fn function(&mut self, i: usize, src: &str) {
        let f = &self.h.fns[i];
        self.f.name = f.name.clone();
        self.frame(i, None);
        let e = self.new_block();
        self.start(e);
        for p in &f.params {
            for k in self.slot(*p) {
                let cl = kinds(self.t(), self.var(*p).ty)[k - self.slot(*p).start].0;
                self.env[k] = self.f.param(e, cl);
            }
        }
        self.f.ret = self.ret_classes(i);
        let mut inside = f.params.clone();
        let muts = f.params.iter().any(|p| f.vars[*p as usize].mutable);
        let reset = !muts && !self.t().has_heap(f.ret) && allocates(&f.body, self.allocs) && !escapes(self.h, &f.vars, &f.body, &mut inside) && f.test.is_none();
        let mark = if reset { Some(self.ctx_load(ctx::ARENA)) } else { None };
        let rb = self.new_block();
        let rps: Vec<V> = self.f.ret.clone().into_iter().map(|c| self.f.param(rb, c)).collect();
        self.frames.last_mut().unwrap().ret = Some(rb);
        for (w, list) in [(0, &f.reads), (1, &f.writes)] {
            for e in list {
                let v = self.expr(e);
                let k = self.int(w);
                self.rt(rf::rt_allow as usize, &[k, v[0], v[1]], None);
            }
        }
        self.block(&f.body, src);
        let r = self.return_words(None);
        self.end(Term::Jmp(rb, r));
        self.start(rb);
        if let Some(m) = mark {
            self.ctx_store(ctx::ARENA, m);
        }
        self.end(Term::Ret(rps));
    }
    fn ret_classes(&self, i: usize) -> Vec<Cl> {
        let f = &self.h.fns[i];
        let mut r: Vec<Cl> = kinds(self.t(), f.ret).iter().map(|k| k.0).collect();
        for p in &f.params {
            let v = &f.vars[*p as usize];
            if v.mutable {
                r.extend(kinds(self.t(), v.ty).iter().map(|k| k.0));
            }
        }
        r
    }
    /// What `return` passes: the value, then the final state of every `mut` parameter.
    fn return_words(&mut self, val: Option<Vec<V>>) -> Vec<V> {
        let fun = self.frames.last().unwrap().fun;
        let f = &self.h.fns[fun];
        let mut out = match val {
            Some(v) => v,
            None => kinds(self.t(), f.ret).iter().map(|k| if k.0 == Cl::F { self.float(0.0) } else { self.int(0) }).collect(),
        };
        for p in &f.params {
            if f.vars[*p as usize].mutable {
                out.extend(self.env[self.slot(*p)].iter());
            }
        }
        out
    }

    fn block(&mut self, b: &[HS], src: &str) {
        for (i, s) in b.iter().enumerate() {
            if self.dead {
                return;
            }
            self.stmt(s, &b[i + 1..], src);
        }
    }

    /// Does this expression make a new array or map, rather than name one that lives elsewhere?
    fn fresh(&self, e: &HExpr) -> bool {
        match &e.k {
            HK::Var(_) | HK::Field(..) | HK::Index(..) | HK::MapGet(..) => false,
            HK::If(_, a, b) => self.fresh(a) && self.fresh(b),
            HK::B(Bi::MapGetOr, _) => false,
            _ => true,
        }
    }
    /// The value, copied if it is part of something else: variables never share arrays or maps.
    fn owned(&mut self, e: &HExpr) -> Vec<V> {
        let w = self.expr(e);
        if self.t().has_container(e.ty) && !self.fresh(e) {
            return self.copy(&w, e.ty, None);
        }
        w
    }
    fn copy(&mut self, w: &[V], ty: Ty, arena: Option<V>) -> Vec<V> {
        let a = self.spill(w);
        let t = self.int(ty as i64);
        let ar = arena.unwrap_or_else(|| NONE);
        let ar = if ar == NONE { self.int(0) } else { ar };
        self.rt(rf::rt_copy as usize, &[t, a, ar], None);
        self.unspill(a, ty)
    }
    /// In a flow, what goes into an outside array or map must outlive the iteration.
    fn promote(&mut self, w: Vec<V>, ty: Ty, header: V) -> Vec<V> {
        if self.in_flow && self.t().has_heap(ty) {
            let ar = self.load(Mem::Hdr, Cl::I, header, 24);
            return self.copy(&w, ty, Some(ar));
        }
        w
    }

    fn stmt(&mut self, s: &HS, rest: &[HS], src: &str) {
        match &s.k {
            SK::Let(v, e) => {
                let alias = self.t().has_container(e.ty) && !self.fresh(e) && !self.var(*v).mutable && root_var(e).is_some_and(|r| {
                    !self.var(r).mutable || {
                        let mut c = vec![];
                        changed(rest, &mut c);
                        !c.contains(&r)
                    }
                });
                let w = if alias { self.expr(e) } else { self.owned(e) };
                self.frames.last_mut().unwrap().aliased[*v as usize] = alias;
                self.set(*v, &w);
            }
            SK::Assign(p, op, e) => self.assign(p, *op, e, s.span),
            SK::Push(p, e) => {
                let w = self.owned(e);
                let h = self.place_header(p, s.span);
                let w = self.promote(w, e.ty, h);
                let w = self.keep(w, e.ty);
                self.push(h, &w, e.ty);
            }
            SK::Sort(p, it, keys) => self.sort(p, *it, keys, s.span),
            SK::Reverse(p) | SK::Clear(p) => {
                let h = self.place_header(p, s.span);
                let t = self.int(p.ty as i64);
                self.rt(if matches!(s.k, SK::Clear(_)) { rf::rt_clear as usize } else { rf::rt_reverse as usize }, &[t, h], None);
                self.bump_all(&[true; 6]);
            }
            SK::Remove(p, e) => {
                let k = self.expr(e);
                let h = self.place_header(p, s.span);
                let t = self.int(p.ty as i64);
                let k1 = if k.len() > 1 { k[1] } else { self.int(0) };
                self.rt(rf::rt_remove as usize, &[t, h, k[0], k1], Some(s.span));
                self.bump_all(&[true; 6]);
            }
            SK::Expr(e) => {
                self.expr(e);
            }
            SK::If(c, a, b) => {
                let c = self.expr(c)[0];
                self.branch(c, &[], |s| { s.block(a, src); vec![] }, |s| { s.block(b, src); vec![] });
            }
            SK::While(c, body) => {
                let c0 = self.expr(c)[0];
                // The condition's own assignments (`pop`) count as part of the body.
                let whole: Vec<HS> = body.iter().cloned().chain([HS { k: SK::Expr(c.clone()), span: s.span }]).collect();
                let set = self.carried(&whole);
                let (exit, eps) = self.exit_block(&set);
                let env0 = self.env.clone();
                let mut skip = None;
                match self.const_of(c0) {
                    Some(0) => return,
                    Some(_) => {}
                    None => {
                        let (pre, sk) = (self.new_block(), self.new_block());
                        self.end(Term::Br(c0, pre, sk));
                        skip = Some(sk);
                        self.start(pre);
                    }
                }
                let m = self.scope();
                let mark = self.loop_mark(&whole);
                self.looped(&whole, vec![], exit, set.clone(), |s, _| s.block(body, src), |s, _| {
                    s.loop_reset(mark);
                    (s.expr(c)[0], vec![])
                });
                self.unscope(m);
                if let Some(sk) = skip {
                    self.env = env0;
                    self.start(sk);
                    let a = self.env_at(&set);
                    self.end(Term::Jmp(exit, a));
                }
                self.finish(exit, eps, &set);
            }
            SK::For(it, body) => self.for_(it, body, src),
            SK::Flow(f) => {
                if self.in_flow || self.frames.len() > 1 {
                    self.for_(&f.it, &f.body, src)
                } else {
                    self.flow(f, s.span, src)
                }
            }
            SK::Return(e) => {
                let v = e.as_ref().map(|e| match &e.k {
                    HK::Var(v) if !self.h.fns[self.frames.last().unwrap().fun].params.contains(v) && !self.frames.last().unwrap().aliased[*v as usize] => self.expr(e),
                    _ => self.owned(e),
                });
                let v = match (v, e) {
                    (Some(w), Some(e)) => Some(self.keep(w, e.ty)),
                    (v, _) => v,
                };
                let r = self.return_words(v);
                let b = self.frames.last().unwrap().ret.unwrap();
                self.end(Term::Jmp(b, r));
            }
            SK::Break => {
                let l = self.loops.last().unwrap();
                let (b, a) = (l.brk, self.env_at(&l.set));
                self.end(Term::Jmp(b, a));
            }
            SK::Continue => {
                let l = self.loops.last().unwrap();
                let (b, a) = (l.cont, self.env_at(&l.set));
                self.end(Term::Jmp(b, a));
            }
            SK::Assert(e) => self.assert(e, s.span),
        }
    }
    fn assert(&mut self, e: &HExpr, sp: Span) {
        // Show both sides of a failed comparison.
        if let HK::Bin(op, a, b) = &e.k {
            if matches!(op, BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge) {
                let (x, y) = (self.expr(a), self.expr(b));
                let c = self.compare(*op, &x, &y, a.ty);
                let (tx, op) = (a.ty, *op);
                self.branch(c, &[], |_| vec![], |s| {
                    let (px, py) = (s.spill(&x), s.spill(&y));
                    let t = s.int(tx as i64);
                    let o = s.int(op as i64);
                    s.rt(rf::rt_assert_cmp as usize, &[t, px, py, o], Some(sp));
                    s.end(Term::Trap(0));
                    vec![]
                });
                return;
            }
        }
        let c = self.expr(e)[0];
        self.branch(c, &[], |_| vec![], |s| {
            s.rt(rf::rt_assert as usize, &[], Some(sp));
            s.end(Term::Trap(0));
            vec![]
        });
    }

    /// If nothing an iteration allocates can be reached after it, its memory is given back.
    fn loop_mark(&mut self, body: &[HS]) -> Option<V> {
        let fun = self.frames.last().unwrap().fun;
        if allocates(body, self.allocs) && !escapes(self.h, &self.h.fns[fun].vars, body, &mut vec![]) {
            Some(self.ctx_load(ctx::ARENA))
        } else {
            None
        }
    }
    fn loop_reset(&mut self, m: Option<V>) {
        if let Some(m) = m {
            self.ctx_store(ctx::ARENA, m);
        }
    }

    fn for_(&mut self, it: &It, body: &[HS], src: &str) {
        match it {
            It::Range(v, a, b) => {
                let lo = self.expr(a)[0];
                let hi = self.expr(b)[0];
                let mark = self.loop_mark(body);
                self.range(body, lo, hi, &[], |s, i| {
                    s.set(*v, &[i]);
                    s.block_then_reset(body, mark, src);
                });
            }
            It::Arr(ix, v, a) => {
                let et = self.var(*v).ty;
                let h = self.expr(a)[0];
                let n = self.load(Mem::Hdr, Cl::I, h, 8);
                let z = self.int(0);
                let mark = self.loop_mark(body);
                self.range(body, z, n, &[], |s, i| {
                    if let Some(ix) = ix {
                        s.set(*ix, &[i]);
                    }
                    // The array can't change inside the loop, so the index needs no check.
                    let l = s.elem(h, i, et, None);
                    let w = s.load_loc(&l, et);
                    s.set(*v, &w);
                    s.block_then_reset(body, mark, src);
                });
            }
            It::Map(k, v, m) => {
                let (kt, vt) = (self.var(*k).ty, self.var(*v).ty);
                let h = self.expr(m)[0];
                let n = self.load(Mem::Hdr, Cl::I, h, ctx::MAP_USED as i64);
                let z = self.int(0);
                let t = self.int(m.ty as i64);
                let mark = self.loop_mark(body);
                self.range(body, z, n, &[], |s, i| {
                    let e = s.rt(rf::rt_map_at as usize, &[t, h, i], None);
                    s.branch(e, &[], |s| {
                        s.bump(Mem::Any);
                        let kw = s.load_loc(&Loc::Mem { base: e, idx: NONE, scale: 0, off: 0, any: true, byte: false }, kt);
                        let vw = s.load_loc(&Loc::Mem { base: e, idx: NONE, scale: 0, off: kw.len() as i64 * 8, any: true, byte: false }, vt);
                        s.set(*k, &kw);
                        s.set(*v, &vw);
                        s.block_then_reset(body, mark, src);
                        vec![]
                    }, |_| vec![]);
                });
            }
            It::Src(ix, v, sd) => {
                let p = self.expr(&sd.path);
                let fun = self.frames.last().unwrap().fun;
                let stays = text_stays(self.h, &self.h.fns[fun].vars, body, if self.frames.len() == 1 { &self.accs } else { &[] });
                self.u.srcs.push(SrcDesc { kind: sd.kind.clone(), rec: sd.rec, need: needed(sd, *ix, *v, body), skip: sd.skip, stays });
                let id = self.int(self.u.srcs.len() as i64 - 1);
                let sc = self.rt(rf::rt_src_open as usize, &[id, p[0], p[1]], Some(sd.path.span));
                let mark = self.loop_mark(body);
                let was = self.frames.last().unwrap().loose;
                self.frames.last_mut().unwrap().loose |= stays == 1;
                self.scan_loop(sc, body, sd.rec, *v, *ix, mark, sd.path.span, src);
                self.frames.last_mut().unwrap().loose = was;
            }
        }
    }
    fn block_then_reset(&mut self, body: &[HS], mark: Option<V>, src: &str) {
        self.block(body, src);
        if !self.dead {
            self.loop_reset(mark);
        }
    }
    /// Reads records from an open scanner until it runs out.
    #[allow(clippy::too_many_arguments)]
    fn scan_loop(&mut self, sc: V, body: &[HS], rec: Ty, v: VarId, ix: Option<VarId>, mark: Option<V>, sp: Span, src: &str) {
        let set = self.carried(body);
        let (exit, eps) = self.exit_block(&set);
        let out = self.load(Mem::Own, Cl::I, sc, 0);
        let c0 = self.rt(rf::rt_src_next(), &[sc], Some(sp));
        let env0 = self.env.clone();
        let (pre, sk) = (self.new_block(), self.new_block());
        self.end(Term::Br(c0, pre, sk));
        self.start(pre);
        let m = self.scope();
        self.looped(body, vec![], exit, set.clone(), |s, _| {
            s.bump(Mem::Any);
            let w = s.load_loc(&Loc::Mem { base: out, idx: NONE, scale: 0, off: 0, any: true, byte: false }, rec);
            s.set(v, &w);
            if let Some(ix) = ix {
                let i = s.load(Mem::Any, Cl::I, sc, 8);
                s.set(ix, &[i]);
            }
            s.block(body, src);
        }, |s, _| {
            s.loop_reset(mark);
            (s.rt(rf::rt_src_next(), &[sc], Some(sp)), vec![])
        });
        self.unscope(m);
        self.env = env0;
        self.start(sk);
        let a = self.env_at(&set);
        self.end(Term::Jmp(exit, a));
        self.finish(exit, eps, &set);
    }

    /// The start of a flow's function: its parameters, and captures and accumulators in variables.
    fn flow_head(mut self, fun: usize, name: String, caps: &[VarId], f: &Flow) -> (Self, Vec<V>, i64) {
        let vars = &self.h.fns[fun].vars;
        let l = &mut self;
        l.in_flow = true;
        l.accs = f.accs.iter().map(|a| a.0).collect();
        l.f.name = name;
        l.frame(fun, None);
        let e = l.new_block();
        l.start(e);
        let ps: Vec<V> = (0..4).map(|_| l.f.param(e, Cl::I)).collect();
        let mut o = 0;
        for c in caps {
            let w: Vec<V> = kinds(l.t(), vars[*c as usize].ty).into_iter().map(|(cl, _)| { o += 8; l.load(Mem::Own, cl, ps[0], o - 8) }).collect();
            l.set(*c, &w);
        }
        let arr_at = o;
        let mut o = 0;
        for (a, _) in &f.accs {
            let w: Vec<V> = kinds(l.t(), vars[*a as usize].ty).into_iter().map(|(cl, _)| { o += 8; l.load(Mem::Own, cl, ps[3], o - 8) }).collect();
            l.set(*a, &w);
        }
        (self, ps, arr_at)
    }

    fn flow(&mut self, f: &Flow, sp: Span, src: &str) {
        let fun = self.frames.last().unwrap().fun;
        let vars = &self.h.fns[fun].vars;
        // Everything the body reads travels in one block of words.
        let mut caps: Vec<VarId> = f.caps.iter().copied().filter(|c| !f.accs.iter().any(|a| a.0 == *c)).collect();
        let mut arr = None;
        let (a0, a1) = match &f.it {
            It::Range(_, a, b) => (self.expr(a)[0], self.expr(b)[0]),
            It::Arr(_, _, a) => {
                let h = self.expr(a)[0];
                arr = Some(h);
                (self.int(0), self.load(Mem::Hdr, Cl::I, h, 8))
            }
            It::Src(_, _, s) => {
                let p = self.expr(&s.path);
                (p[0], p[1])
            }
            It::Map(..) => unreachable!(),
        };
        caps.retain(|c| self.env[self.slot(*c)].iter().all(|v| *v != NONE));
        let mut ew = vec![];
        for c in &caps {
            ew.extend(self.env[self.slot(*c)].iter().copied());
        }
        let mut cap_tys: Vec<Ty> = caps.iter().map(|c| vars[*c as usize].ty).collect();
        if let (Some(h), It::Arr(_, _, a)) = (arr, &f.it) {
            ew.push(h);
            cap_tys.push(a.ty);
        }
        let env = self.spill(&ew);
        let mut aw = vec![];
        for (a, _) in &f.accs {
            aw.extend(self.env[self.slot(*a)].iter().copied());
        }
        let acc = self.spill(&aw);

        let id = self.u.flows.len();
        let srcd = match &f.it {
            It::Src(ix, v, s) => Some(SrcDesc { kind: s.kind.clone(), rec: s.rec, need: needed(s, *ix, *v, &f.body), skip: s.skip, stays: 0 }),
            _ => None,
        };
        let is_src = srcd.is_some();
        let group = order_free(self.t(), vars, f);
        self.u.flows.push(FlowDesc {
            func: 0, vfunc: None, accs: f.accs.iter().map(|(v, m)| (vars[*v as usize].ty, m.clone())).collect(), caps: cap_tys, src: srcd, span: sp,
            code: crate::cache::code_hash(self.h, f, vars, sp, self.src), group, lanes: false,
            opens: f.opens || f.calls.iter().any(|g| self.h.reads[*g as usize]),
        });

        // The body, as a function of (env, lo, hi, acc) or (env, scanner, -, acc).
        let name = format!("{} flow {}", self.f.name, id);
        let (mut l, ps, arr_at) = Lower::new(self.h, self.u, self.opt, self.sizes, self.allocs, self.src).flow_head(fun, name.clone(), &caps, f);
        if group {
            l.sums = f.accs.iter().map(|a| a.0).collect();
        }
        let ah = arr.map(|_| l.load(Mem::Own, Cl::I, ps[0], arr_at));
        let mark = if allocates(&f.body, l.allocs) || is_src { Some(l.ctx_load(ctx::ARENA)) } else { None };
        match &f.it {
            It::Range(v, ..) => l.range(&f.body, ps[1], ps[2], &[], |s, i| {
                s.set(*v, &[i]);
                s.block_then_reset(&f.body, mark, src);
            }),
            It::Arr(ix, v, _) => {
                let et = vars[*v as usize].ty;
                l.range(&f.body, ps[1], ps[2], &[], |s, i| {
                    if let Some(ix) = ix {
                        s.set(*ix, &[i]);
                    }
                    let lc = s.elem(ah.unwrap(), i, et, None);
                    let w = s.load_loc(&lc, et);
                    s.set(*v, &w);
                    s.block_then_reset(&f.body, mark, src);
                })
            }
            It::Src(_, v, s) => {
                l.scan_loop(ps[1], &f.body, s.rec, *v, None, mark, s.path.span, src)
            }
            _ => unreachable!(),
        }
        let mut o = 0;
        for (a, _) in &f.accs {
            for i in l.slot(*a) {
                let v = l.env[i];
                l.store(Mem::Own, ps[3], o, v);
                o += 8;
            }
        }
        l.end(Term::Ret(vec![]));
        let bf = l.f;
        self.u.funcs.push(bf);
        self.u.flows[id].func = self.u.funcs.len() - 1;
        if self.opt.vector && !is_src && crate::rt::simd::has_avx512() {
            let (l, ps, _) = Lower::new(self.h, self.u, self.opt, self.sizes, self.allocs, self.src).flow_head(fun, name + ", 8 lanes", &caps, f);
            if let Some(vf) = vec::flow(l, f, vars, &ps) {
                self.u.funcs.push(vf);
                self.u.flows[id].vfunc = Some(self.u.funcs.len() - 1);
            }
        }

        let idv = self.int(id as i64);
        self.rt(if is_src { rf::rt_flow_src as usize } else { rf::rt_flow_range as usize }, &[idv, a0, a1, env, acc], Some(sp));
        self.bump_all(&[true; 6]);
        let mut o = 0;
        for (a, _) in &f.accs {
            let w: Vec<V> = kinds(self.t(), vars[*a as usize].ty).into_iter().map(|(cl, _)| { o += 8; self.load(Mem::Own, cl, acc, o - 8) }).collect();
            self.set(*a, &w);
        }
    }

    // ---- places ----

    /// Element `i` of the array with header `h`; checked when a span is given.
    fn elem(&mut self, h: V, i: V, et: Ty, check: Option<Span>) -> Loc {
        let data = self.load(Mem::Hdr, Cl::I, h, 0);
        let i = match check {
            Some(sp) => {
                let n = self.load(Mem::Hdr, Cl::I, h, 8);
                self.bounds(i, n, sp)
            }
            None => i,
        };
        match self.t().stride(et) {
            1 => Loc::Mem { base: data, idx: i, scale: 1, off: 0, any: false, byte: true },
            8 => Loc::Mem { base: data, idx: i, scale: 8, off: 0, any: false, byte: false },
            s => {
                let c = self.int(s as i64);
                let m = self.bin(Op::Mul, i, c);
                Loc::Mem { base: data, idx: m, scale: 1, off: 0, any: false, byte: false }
            }
        }
    }
    fn bounds(&mut self, i: V, n: V, sp: Span) -> V {
        let t = self.trap(sp, TrapKind::Index);
        self.emit(Op::Bounds, Cl::I, i, n, NONE, t)
    }
    fn load_loc(&mut self, l: &Loc, ty: Ty) -> Vec<V> {
        match l {
            Loc::Words(w) => w.clone(),
            Loc::Mem { base, idx, scale, off, any, byte } => kinds(self.t(), ty)
                .into_iter()
                .enumerate()
                .map(|(k, (cl, m))| self.emit(Op::Load(if *any { Mem::Any } else { m }, *scale, *byte), cl, *base, *idx, NONE, off + k as i64 * 8))
                .collect(),
        }
    }
    fn store_loc(&mut self, l: &Loc, ty: Ty, w: &[V]) {
        let Loc::Mem { base, idx, scale, off, any, byte } = l else { unreachable!() };
        for (k, (_, m)) in kinds(self.t(), ty).into_iter().enumerate() {
            let m = if *any { Mem::Any } else { m };
            self.emit(Op::Store(m, *scale, *byte), Cl::I, *base, *idx, w[k], off + k as i64 * 8);
            self.bump(m);
        }
    }
    fn field_loc(&self, l: Loc, s: u32, i: usize) -> Loc {
        let o = self.t().field_off(s, i);
        match l {
            Loc::Words(w) => {
                let n = self.t().words(self.t().structs[s as usize].fields[i].ty);
                Loc::Words(w[o..o + n].to_vec())
            }
            Loc::Mem { base, idx, scale, off, any, .. } => Loc::Mem { base, idx, scale, off: off + o as i64 * 8, any, byte: false },
        }
    }
    /// Where an expression's value lives, without loading more of it than needed.
    fn loc(&mut self, e: &HExpr) -> Loc {
        match &e.k {
            HK::Var(v) => Loc::Words(self.env[self.slot(*v)].to_vec()),
            HK::Field(a, i) => {
                let l = match &a.k {
                    // `m[k].f` may be read before the key is set, as `m[k].f += 1` may be the first use.
                    HK::MapGet(m, k) => {
                        let h = self.expr(m)[0];
                        let k = self.key(k);
                        let p = self.entry(Look::Peek, m.ty, h, k, Some(e.span));
                        Loc::Mem { base: p, idx: NONE, scale: 0, off: 0, any: true, byte: false }
                    }
                    _ => self.loc(a),
                };
                let T::Struct(s) = self.t().get(a.ty) else { unreachable!() };
                self.field_loc(l, s, *i)
            }
            HK::Index(a, i) => {
                let h = self.expr(a)[0];
                let i = self.expr(i)[0];
                self.elem(h, i, e.ty, Some(e.span))
            }
            HK::MapGet(a, k) => {
                let h = self.expr(a)[0];
                let k = self.key(k);
                let p = self.entry(Look::Get, a.ty, h, k, Some(e.span));
                Loc::Mem { base: p, idx: NONE, scale: 0, off: 0, any: true, byte: false }
            }
            _ => Loc::Words(self.expr(e)),
        }
    }
    /// Pointer to the value stored under a key: made if missing (`Slot`), null if missing (`Find`)
    /// or a trap if missing (`Get`). The same key looked up twice in a row costs one lookup.
    fn entry(&mut self, how: Look, ty: Ty, h: V, k: (V, V), sp: Option<Span>) -> V {
        let T::Map(kt, vt) = self.t().get(ty) else { unreachable!() };
        let id = |l: Look, e: u32| (Op::CallRt(false), h, k.0, k.1, (ty as i64) << 2 | l as i64, e);
        for l in [Look::Slot, Look::Get, Look::Find] {
            if l == how || (l as i64) < 2 && l as i64 <= how as i64 {
                if let Some(v) = self.gvn.get(&id(l, self.epoch[Mem::Hdr as usize])) {
                    let v = *v;
                    if how == Look::Slot {
                        let z = self.int(0);
                        self.ctx_store(ctx::FLAG, z);
                    }
                    return v;
                }
            }
        }
        let ew = 1 + self.t().words(kt) + self.t().words(vt);
        let simple = matches!(vt, INT | FLOAT | BOOL);
        let t = self.int(ty as i64 | (ew as i64) << 32 | (simple as i64) << 31);
        let f = match (how, kt == STR) {
            (Look::Slot, true) => rf::rt_slot_str as usize,
            (Look::Slot, _) => rf::rt_slot_int as usize,
            (Look::Find, true) => rf::rt_find_str as usize,
            (Look::Find, _) => rf::rt_find_int as usize,
            (Look::Get, _) => rf::rt_map_get as usize,
            (Look::Peek, _) => rf::rt_map_peek as usize,
        };
        let p = if kt == STR || matches!(how, Look::Get | Look::Peek) { self.rt(f, &[t, h, k.0, k.1], sp) } else { self.rt(f, &[t, h, k.0], sp) };
        if how == Look::Slot {
            // A new entry may move the others.
            self.bump_all(&[true, false, false, false, true, false]);
        }
        if !self.dead {
            let key = id(how, self.epoch[Mem::Hdr as usize]);
            self.gvn.insert(key, p);
            self.log.push(key);
        }
        p
    }
    fn key(&mut self, k: &HExpr) -> (V, V) {
        let mut w = self.expr(k);
        if k.ty == FLOAT {
            // By its bits; adding 0 makes -0 the same key as 0.
            let z = self.emit(Op::ConstF, Cl::F, NONE, NONE, NONE, 0);
            let v = self.emit(Op::FAdd, Cl::F, w[0], z, NONE, 0);
            w[0] = self.emit(Op::BitsI, Cl::I, v, NONE, NONE, 0);
        }
        (w[0], if w.len() > 1 { w[1] } else { self.int(0) })
    }
    /// Walks to a place that will be written. Map entries are created on the way.
    /// The flag says whether the last step made a new map entry.
    fn place(&mut self, p: &Place) -> (Loc, Option<V>) {
        let mut ty = self.var(p.root).ty;
        let mut l = Loc::Words(self.env[self.slot(p.root)].to_vec());
        let mut new = None;
        for x in &p.proj {
            match x {
                Proj::Field(i) => {
                    let T::Struct(s) = self.t().get(ty) else { unreachable!() };
                    l = self.field_loc(l, s, *i);
                    ty = self.t().structs[s as usize].fields[*i].ty;
                }
                Proj::Index(i) => {
                    let h = self.load_loc(&l, ty)[0];
                    let T::Array(et) = self.t().get(ty) else { unreachable!() };
                    let i = self.expr(i)[0];
                    l = self.elem(h, i, et, Some(p.span));
                    ty = et;
                    new = None;
                }
                Proj::Key(k) => {
                    let h = self.load_loc(&l, ty)[0];
                    let k = self.key(k);
                    let T::Map(_, vt) = self.t().get(ty) else { unreachable!() };
                    let b = self.entry(Look::Slot, ty, h, k, None);
                    l = Loc::Mem { base: b, idx: NONE, scale: 0, off: 0, any: true, byte: false };
                    ty = vt;
                    new = Some(self.ctx_load(ctx::FLAG));
                }
            }
        }
        (l, new)
    }
    /// The header of the array or map at a place.
    fn place_header(&mut self, p: &Place, _sp: Span) -> V {
        let (l, _) = self.place(p);
        self.load_loc(&l, p.ty)[0]
    }
    /// The container whose arena a stored value must live in: the innermost one on the path.
    fn holder(&mut self, p: &Place) -> Option<V> {
        let k = p.proj.iter().rposition(|x| !matches!(x, Proj::Field(_)))?;
        let mut q = p.clone();
        q.proj.truncate(k);
        let mut ty = self.var(p.root).ty;
        for x in &q.proj {
            ty = match (x, self.t().get(ty)) {
                (Proj::Field(i), T::Struct(s)) => self.t().structs[s as usize].fields[*i].ty,
                (_, T::Array(e)) => e,
                (_, T::Map(_, v)) => v,
                _ => unreachable!(),
            };
        }
        q.ty = ty;
        Some(self.place_header(&q, p.span))
    }

    fn assign(&mut self, p: &Place, op: AssignOp, e: &HExpr, sp: Span) {
        let mut w = self.owned(e);
        if p.ty == INT && matches!(op, AssignOp::Add | AssignOp::Sub) && self.frames.len() == 1 && self.sums.contains(&p.root) && self.const_of(w[0]).is_none_or(|k| k.unsigned_abs() > 1 << 16) {
            let x = self.emit(Op::I2F, Cl::F, w[0], NONE, NONE, 0);
            let x = self.emit(Op::FAbs, Cl::F, x, NONE, NONE, 0);
            let o = self.ctx_load(ctx::SUMS);
            let o = self.emit(Op::BitsF, Cl::F, o, NONE, NONE, 0);
            let o = self.emit(Op::FAdd, Cl::F, o, x, NONE, 0);
            let o = self.emit(Op::BitsI, Cl::I, o, NONE, NONE, 0);
            self.ctx_store(ctx::SUMS, o);
        }
        let text = p.ty == STR && matches!(op, AssignOp::Max | AssignOp::Min);
        if self.in_flow && self.t().has_heap(p.ty) && !text {
            if let Some(h) = self.holder(p) {
                w = self.promote(w, p.ty, h);
            }
        }
        // A plain variable or a field of one: only the environment changes.
        if p.proj.iter().all(|x| matches!(x, Proj::Field(_))) {
            let mut ty = self.var(p.root).ty;
            let mut o = self.slot(p.root).start;
            for x in &p.proj {
                if let (Proj::Field(i), T::Struct(s)) = (x, self.t().get(ty)) {
                    o += self.t().field_off(s, *i);
                    ty = self.t().structs[s as usize].fields[*i].ty;
                }
            }
            if op != AssignOp::Set {
                let old: Vec<V> = self.env[o..o + w.len()].to_vec();
                w = if text { self.better(op, &old, &w, NONE) } else { self.combine(op, &old, &w, p.ty, sp) };
            }
            w = self.keep(w, p.ty);
            self.env[o..o + w.len()].copy_from_slice(&w);
            return;
        }
        let h = if text && self.in_flow { self.holder(p) } else { None };
        let (l, new) = self.place(p);
        if text {
            let old = self.load_loc(&l, STR);
            let r = self.better(op, &old, &w, h.unwrap_or(NONE));
            let r = self.keep(r, STR);
            return self.store_loc(&l, STR, &r);
        }
        if op == AssignOp::Set {
            let w = self.keep(w, p.ty);
            return self.store_loc(&l, p.ty, &w);
        }
        let old = self.load_loc(&l, p.ty);
        let mut r = self.combine(op, &old, &w, p.ty, sp);
        // A missing key counts as nothing at all, so the first value simply goes in.
        if let (Some(n), AssignOp::Max | AssignOp::Min | AssignOp::And | AssignOp::Mul) = (new, op) {
            let cl = self.f.insts[r[0] as usize].cl;
            r = vec![self.emit(Op::Select, cl, n, w[0], r[0], 0)];
        }
        let r = self.keep(r, p.ty);
        self.store_loc(&l, p.ty, &r);
    }
    /// Text that is stored where it may outlive the file it was read from, see `text_stays`.
    fn keep(&mut self, w: Vec<V>, ty: Ty) -> Vec<V> {
        if ty != STR || !self.frames.last().unwrap().loose {
            return w;
        }
        vec![self.rt(rf::rt_keep as usize, &[w[0], w[1]], None), w[1]]
    }
    /// The later or the earlier of two texts. In a flow the new one is copied, when it is the better, to where
    /// `holder` keeps its text.
    fn better(&mut self, op: AssignOp, old: &[V], new: &[V], holder: V) -> Vec<V> {
        let (a, b) = (self.spill(old), self.spill(new));
        let kind = self.int((op == AssignOp::Max) as i64 | (self.in_flow as i64) << 1);
        let h = if holder == NONE { self.int(0) } else { holder };
        let r = self.rt(rf::rt_str_better as usize, &[kind, h, a, b], None);
        vec![r, self.ctx_load(ctx::RET)]
    }
    fn combine(&mut self, op: AssignOp, a: &[V], b: &[V], ty: Ty, sp: Span) -> Vec<V> {
        let bop = match op {
            AssignOp::Add => BinOp::Add,
            AssignOp::Sub => BinOp::Sub,
            AssignOp::Mul => BinOp::Mul,
            AssignOp::Div => BinOp::Div,
            AssignOp::Rem => BinOp::Rem,
            AssignOp::Or => BinOp::BitOr,
            AssignOp::And => BinOp::BitAnd,
            AssignOp::Max | AssignOp::Min => return vec![self.minmax(op == AssignOp::Max, a[0], b[0], ty)],
            AssignOp::Set => return b.to_vec(),
        };
        self.arith(bop, a, b, ty, sp)
    }
    fn minmax(&mut self, max: bool, a: V, b: V, ty: Ty) -> V {
        if ty == FLOAT {
            return self.bin(if max { Op::FMax } else { Op::FMin }, a, b);
        }
        let c = self.bin(Op::ICmp(if max { CC::Gt } else { CC::Lt }), a, b);
        self.emit(Op::Select, Cl::I, c, a, b, 0)
    }

    fn push(&mut self, h: V, w: &[V], et: Ty) {
        let n = self.load(Mem::Hdr, Cl::I, h, 8);
        let cap = self.load(Mem::Hdr, Cl::I, h, 16);
        let full = self.bin(Op::ICmp(CC::Ge), n, cap);
        let stride = self.t().stride(et) as i64;
        self.branch(full, &[], |s| {
            let st = s.int(stride);
            s.rt(rf::rt_grow as usize, &[h, st], None);
            s.bump(Mem::Hdr);
            vec![]
        }, |_| vec![]);
        let l = self.elem(h, n, et, None);
        self.store_loc(&l, et, w);
        let n2 = self.addi(n, 1);
        self.store(Mem::Hdr, h, 8, n2);
    }

    fn sort(&mut self, p: &Place, it: VarId, keys: &[HExpr], sp: Span) {
        let T::Array(et) = self.t().get(p.ty) else { unreachable!() };
        let h = self.place_header(p, sp);
        let kts: Vec<Ty> = keys.iter().map(|k| k.ty).collect();
        let nw: usize = kts.iter().map(|k| self.t().words(*k)).sum();
        self.u.sorts.push(kts);
        let id = self.int(self.u.sorts.len() as i64 - 1);
        let mark = self.ctx_load(ctx::ARENA);
        let kh = if keys.is_empty() {
            self.int(0)
        } else {
            // One row of key words per element.
            let n = self.load(Mem::Hdr, Cl::I, h, 8);
            let wn = self.int(nw as i64 * 8);
            let bytes = self.bin(Op::Mul, n, wn);
            let buf = self.rt(rf::rt_alloc as usize, &[bytes], None);
            let z = self.int(0);
            self.range(&[], z, n, &[], |s, i| {
                let l = s.elem(h, i, et, None);
                let w = s.load_loc(&l, et);
                s.set(it, &w);
                let mut o = 0;
                let row = s.bin(Op::Mul, i, wn);
                let base = s.bin(Op::Add, buf, row);
                for k in keys {
                    for v in s.expr(k) {
                        s.store(Mem::Own, base, o, v);
                        o += 8;
                    }
                }
            });
            buf
        };
        let t = self.int(et as i64);
        self.rt(rf::rt_sort as usize, &[h, t, kh, id], None);
        let heapkeys = keys.iter().any(|k| self.t().has_heap(k.ty));
        let _ = heapkeys;
        self.ctx_store(ctx::ARENA, mark);
        self.bump_all(&[true; 6]);
    }

    // ---- expressions ----

    /// Cheap and unable to stop the program, so it can be computed without a branch.
    fn cheap(&self, e: &HExpr) -> bool {
        match &e.k {
            HK::Int(_) | HK::Float(_) | HK::Bool(_) | HK::Var(_) => true,
            HK::Field(a, _) | HK::Not(a) => self.cheap(a),
            HK::Bin(op, a, b) => self.cheap(a) && self.cheap(b) && size(e) < 12 && a.ty != STR && !self.t().has_heap(a.ty) && (a.ty == FLOAT || !matches!(op, BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem | BinOp::Shl | BinOp::Shr)) && !matches!(op, BinOp::In),
            HK::Neg(a) => a.ty == FLOAT && self.cheap(a),
            _ => false,
        }
    }

    pub fn expr(&mut self, e: &HExpr) -> Vec<V> {
        match &e.k {
            HK::Int(i) => vec![self.int(*i)],
            HK::Float(f) => vec![self.float(*f)],
            HK::Bool(b) => vec![self.int(*b as i64)],
            HK::Str(s) => {
                let b: &'static [u8] = Box::leak(s.clone().into_bytes().into_boxed_slice());
                vec![self.int(b.as_ptr() as i64), self.int(b.len() as i64)]
            }
            HK::Var(_) | HK::Field(..) | HK::Index(..) | HK::MapGet(..) => {
                let l = self.loc(e);
                self.load_loc(&l, e.ty)
            }
            HK::Bin(op, a, b) if matches!(op, BinOp::And | BinOp::Or) => {
                let x = self.expr(a)[0];
                if self.cheap(b) {
                    let y = self.expr(b)[0];
                    return vec![self.bin(if *op == BinOp::And { Op::And } else { Op::Or }, x, y)];
                }
                if *op == BinOp::And {
                    self.branch(x, &[Cl::I], |s| s.expr(b), |s| vec![s.int(0)])
                } else {
                    self.branch(x, &[Cl::I], |s| vec![s.int(1)], |s| s.expr(b))
                }
            }
            HK::Bin(op, a, b) => {
                let x = self.expr(a);
                let y = self.expr(b);
                match op {
                    BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => vec![self.compare(*op, &x, &y, a.ty)],
                    _ => self.arith(*op, &x, &y, a.ty, e.span),
                }
            }
            HK::Neg(a) => {
                let x = self.expr(a)[0];
                if a.ty == FLOAT {
                    return vec![self.emit(Op::FNeg, Cl::F, x, NONE, NONE, 0)];
                }
                let t = self.trap(e.span, TrapKind::Overflow("-"));
                vec![self.emit(Op::NegT, Cl::I, x, NONE, NONE, t)]
            }
            HK::Not(a) => {
                let x = self.expr(a)[0];
                let one = self.int(1);
                vec![self.bin(Op::Xor, x, one)]
            }
            HK::Call(f, a) => self.call(*f, a, e),
            HK::Struct(v) => v.iter().flat_map(|x| self.owned(x)).collect(),
            HK::Array(v) => {
                let T::Array(et) = self.t().get(e.ty) else { unreachable!() };
                let ws: Vec<Vec<V>> = v.iter().map(|x| self.owned(x)).collect();
                let n = self.int(v.len() as i64);
                let st = self.int(self.t().stride(et) as i64);
                let h = self.rt(rf::rt_array as usize, &[n, st], None);
                self.bump(Mem::Hdr);
                for (i, w) in ws.iter().enumerate() {
                    let i = self.int(i as i64);
                    let l = self.elem(h, i, et, None);
                    self.store_loc(&l, et, w);
                }
                vec![h]
            }
            HK::Fill(x, n) => {
                let w = self.owned(x);
                let n = self.expr(n)[0];
                let a = self.spill(&w);
                let t = self.int(x.ty as i64);
                vec![self.rt(rf::rt_fill as usize, &[t, a, n], Some(e.span))]
            }
            HK::Map(v) => {
                let h = self.rt(rf::rt_map as usize, &[], None);
                let T::Map(_, vt) = self.t().get(e.ty) else { unreachable!() };
                for (k, x) in v {
                    let k = self.key(k);
                    let w = self.owned(x);
                    let b = self.entry(Look::Slot, e.ty, h, k, None);
                    self.store_loc(&Loc::Mem { base: b, idx: NONE, scale: 0, off: 0, any: true, byte: false }, vt, &w);
                }
                vec![h]
            }
            HK::Slice(a, lo, hi) => {
                let flat = if std::mem::take(&mut self.flat) { rf::FLAT } else { 0 };
                let w = self.expr(a);
                let lo = match lo { Some(x) => self.expr(x)[0], None => self.int(0) };
                let hi = match hi { Some(x) => self.expr(x)[0], None => self.int(i64::MAX) };
                if a.ty == STR {
                    let p = self.rt(rf::rt_str_slice as usize, &[w[0], w[1], lo, hi], Some(e.span));
                    return vec![p, self.ctx_load(ctx::RET)];
                }
                let t = self.int((a.ty | flat) as i64);
                vec![self.rt(rf::rt_slice as usize, &[t, w[0], lo, hi], Some(e.span))]
            }
            HK::If(c, a, b) => {
                let c = self.expr(c)[0];
                let ks = kinds(self.t(), e.ty);
                if ks.len() == 1 && self.cheap(a) && self.cheap(b) {
                    let (x, y) = (self.expr(a)[0], self.expr(b)[0]);
                    return vec![self.emit(Op::Select, ks[0].0, c, x, y, 0)];
                }
                let cls: Vec<Cl> = ks.iter().map(|k| k.0).collect();
                self.branch(c, &cls, |s| s.expr(a), |s| s.expr(b))
            }
            HK::Interp(v) => {
                let vals = self.pieces(v);
                self.rt(rf::rt_sink_new as usize, &[], None);
                self.put_pieces(v, &vals);
                let p = self.rt(rf::rt_sink_str as usize, &[], None);
                vec![p, self.ctx_load(ctx::RET)]
            }
            HK::Block(b, x) => {
                self.block(b, "");
                self.expr(x)
            }
            HK::Pop(p) => {
                let h = self.place_header(p, e.span);
                let n = self.load(Mem::Hdr, Cl::I, h, 8);
                let one = self.int(1);
                let m = self.bin(Op::Sub, n, one);
                let m = self.bounds(m, n, e.span);
                let l = self.elem(h, m, e.ty, None);
                let w = self.load_loc(&l, e.ty);
                self.store(Mem::Hdr, h, 8, m);
                w
            }
            HK::B(Bi::Share, v) => self.expr(&v[0]),
            HK::B(Bi::Copy | Bi::Deep, v) => self.owned(&v[0]),
            HK::B(Bi::Shallow, v) => {
                if let HK::B(Bi::Copy, x) = &v[0].k {
                    let w = self.expr(&x[0]);
                    if w.len() != 1 {
                        return w;
                    }
                    let a = self.spill(&w);
                    let t = self.int((v[0].ty | rf::FLAT) as i64);
                    let z = self.int(0);
                    self.rt(rf::rt_copy as usize, &[t, a, z], None);
                    return self.unspill(a, v[0].ty);
                }
                self.flat = true;
                let w = self.expr(&v[0]);
                self.flat = false;
                w
            }
            HK::B(b, v) => self.builtin(*b, v, e),
        }
    }

    fn compare(&mut self, op: BinOp, x: &[V], y: &[V], ty: Ty) -> V {
        let cc = match op {
            BinOp::Eq => CC::Eq,
            BinOp::Ne => CC::Ne,
            BinOp::Lt => CC::Lt,
            BinOp::Le => CC::Le,
            BinOp::Gt => CC::Gt,
            _ => CC::Ge,
        };
        match ty {
            INT | BOOL => self.bin(Op::ICmp(cc), x[0], y[0]),
            FLOAT => self.emit(Op::FCmp(cc), Cl::I, x[0], y[0], NONE, 0),
            STR if matches!(cc, CC::Eq | CC::Ne) => {
                let r = self.rt(rf::rt_str_eq as usize, &[x[0], x[1], y[0], y[1]], None);
                if cc == CC::Eq {
                    r
                } else {
                    let one = self.int(1);
                    self.bin(Op::Xor, r, one)
                }
            }
            STR => {
                let r = self.rt(rf::rt_str_cmp as usize, &[x[0], x[1], y[0], y[1]], None);
                let z = self.int(0);
                self.bin(Op::ICmp(cc), r, z)
            }
            _ => {
                let (a, b) = (self.spill(x), self.spill(y));
                let t = self.int(ty as i64);
                let r = self.rt(rf::rt_eq as usize, &[t, a, b], None);
                if cc == CC::Eq {
                    r
                } else {
                    let one = self.int(1);
                    self.bin(Op::Xor, r, one)
                }
            }
        }
    }
    fn arith(&mut self, op: BinOp, x: &[V], y: &[V], ty: Ty, sp: Span) -> Vec<V> {
        if ty == STR {
            let p = self.rt(rf::rt_concat as usize, &[x[0], x[1], y[0], y[1]], None);
            return vec![p, self.ctx_load(ctx::RET)];
        }
        let (a, b) = (x[0], y[0]);
        if ty == FLOAT {
            let o = match op {
                BinOp::Add => Op::FAdd,
                BinOp::Sub => Op::FSub,
                BinOp::Mul => Op::FMul,
                BinOp::Div => Op::FDiv,
                _ => {
                    // a - b * trunc(a / b)
                    let (ia, ib) = (self.emit(Op::BitsI, Cl::I, a, NONE, NONE, 0), self.emit(Op::BitsI, Cl::I, b, NONE, NONE, 0));
                    let r = self.rt(rf::rt_fmod as usize, &[ia, ib], None);
                    return vec![self.emit(Op::BitsF, Cl::F, r, NONE, NONE, 0)];
                }
            };
            return vec![self.bin(o, a, b)];
        }
        let (o, k) = match op {
            BinOp::Add => (Op::AddT, TrapKind::Overflow("+")),
            BinOp::Sub => (Op::SubT, TrapKind::Overflow("-")),
            BinOp::Mul => (Op::MulT, TrapKind::Overflow("*")),
            BinOp::Div => (Op::Div, TrapKind::DivZero),
            BinOp::Rem => {
                let t = self.trap(sp, TrapKind::DivZero);
                let r = self.emit(Op::Rem, Cl::I, a, b, NONE, t);
                if self.const_of(b).is_some_and(|d| d > 0) {
                    return vec![r];
                }
                // As in Python, the result has the divisor's sign.
                let (x, s) = (self.bin(Op::Xor, r, b), self.int(63));
                let s = self.bin(Op::Sar, x, s);
                let s = self.bin(Op::And, s, b);
                let t = self.bin(Op::Add, r, s);
                return vec![self.emit(Op::Select, Cl::I, r, t, r, 0)];
            }
            BinOp::BitAnd => return vec![self.bin(Op::And, a, b)],
            BinOp::BitOr => return vec![self.bin(Op::Or, a, b)],
            BinOp::BitXor => return vec![self.bin(Op::Xor, a, b)],
            BinOp::Shl | BinOp::Shr => {
                let m = self.int(63);
                let b = self.bin(Op::And, b, m);
                return vec![self.bin(if op == BinOp::Shl { Op::Shl } else { Op::Sar }, a, b)];
            }
            _ => unreachable!(),
        };
        let t = self.trap(sp, k);
        vec![self.emit(o, Cl::I, a, b, NONE, t)]
    }

    fn call(&mut self, id: FnId, args: &[HArg], e: &HExpr) -> Vec<V> {
        let f = &self.h.fns[id as usize];
        let mut words = vec![];
        let mut muts: Vec<(&Place, Ty)> = vec![];
        for a in args {
            match a {
                HArg::Val(x) => words.push(self.expr(x)),
                HArg::Mut(p) => {
                    let (l, _) = self.place(p);
                    words.push(self.load_loc(&l, p.ty));
                    muts.push((p, p.ty));
                }
            }
        }
        let rets = self.ret_classes(id as usize);
        let nret = self.t().words(f.ret);
        // A small recursive function is unrolled into itself a little, which saves most of its calls.
        let again = self.frames.iter().filter(|x| x.fun == id as usize).count();
        let recursive = again > 0 && (again > 3 || self.sizes[id as usize] > 25);
        let out = if self.opt.inline && self.sizes[id as usize] <= 60 && self.frames.len() < (if again > 0 { 6 } else { 5 }) && !recursive && !has_heap_locals(self.h, f, self.allocs) {
            let j = self.new_block();
            let ps: Vec<V> = rets.iter().map(|c| self.f.param(j, *c)).collect();
            let keep = self.env.len();
            let loops = std::mem::take(&mut self.loops);
            self.frame(id as usize, Some(j));
            for (p, w) in f.params.iter().zip(&words) {
                self.set(*p, w);
            }
            let m = self.scope();
            self.block(&f.body, "");
            let r = self.return_words(None);
            self.end(Term::Jmp(j, r));
            self.unscope(m);
            self.frames.pop();
            self.loops = loops;
            self.env.truncate(keep);
            self.start(j);
            ps
        } else {
            let flat: Vec<V> = words.concat();
            let (a, b) = self.pool(&flat);
            let c = self.raw(Inst { op: Op::Call, cl: rets.first().copied().unwrap_or(Cl::I), a, b, c: NONE, imm: id as i64 });
            let (mut ni, mut nf) = (0u8, 0u8);
            rets.iter().map(|cl| {
                let k = if *cl == Cl::F { &mut nf } else { &mut ni };
                *k += 1;
                let i = *k - 1;
                let _ = c;
                self.raw(Inst { op: Op::Ret(i), cl: *cl, a: NONE, b: NONE, c: NONE, imm: 0 })
            }).collect()
        };
        if !muts.is_empty() {
            self.bump_all(&[true; 6]);
            let mut o = nret;
            for (p, ty) in muts {
                let n = self.t().words(ty);
                let w = out[o..o + n].to_vec();
                o += n;
                if p.proj.iter().all(|x| matches!(x, Proj::Field(_))) {
                    let mut t = self.var(p.root).ty;
                    let mut at = self.slot(p.root).start;
                    for x in &p.proj {
                        if let (Proj::Field(i), T::Struct(s)) = (x, self.t().get(t)) {
                            at += self.t().field_off(s, *i);
                            t = self.t().structs[s as usize].fields[*i].ty;
                        }
                    }
                    self.env[at..at + n].copy_from_slice(&w);
                } else {
                    let (l, _) = self.place(p);
                    self.store_loc(&l, ty, &w);
                }
            }
        }
        let _ = e;
        out[..nret].to_vec()
    }

    fn pieces(&mut self, v: &[Piece]) -> Vec<Vec<V>> {
        v.iter().map(|p| match p { Piece::Text(_) => vec![], Piece::Val(e, _) => self.expr(e) }).collect()
    }
    fn put_pieces(&mut self, v: &[Piece], vals: &[Vec<V>]) {
        for (p, w) in v.iter().zip(vals) {
            match p {
                Piece::Text(t) => {
                    let b: &'static [u8] = Box::leak(t.clone().into_bytes().into_boxed_slice());
                    let (a, n) = (self.int(b.as_ptr() as i64), self.int(b.len() as i64));
                    self.rt(rf::rt_put_str as usize, &[a, n], None);
                }
                Piece::Val(e, f) => {
                    let pad = f.filter(|f| f.width > 0 || f.comma || f.plus);
                    if pad.is_some() {
                        self.rt(rf::rt_pad_from as usize, &[], None);
                    }
                    self.put(e.ty, w, f.and_then(|f| f.dec));
                    if f.is_some_and(|f| f.percent) {
                        self.rt(rf::rt_put_percent as usize, &[], None);
                    }
                    if f.is_some_and(|f| f.comma) {
                        self.rt(rf::rt_commas as usize, &[], None);
                    }
                    if let Some(f) = pad.filter(|f| f.width > 0 || f.plus) {
                        let right = matches!(e.ty, INT | FLOAT);
                        let a = match f.align { b'<' => 0, b'>' => 1, b'^' => 2, b'0' => 3, _ => right as i64 };
                        let (w, a) = (self.int(f.width as i64), self.int(a | (f.fill as i64) << 8 | (f.plus as i64) << 16));
                        self.rt(rf::rt_pad as usize, &[w, a], None);
                    }
                }
            }
        }
    }
    fn put(&mut self, ty: Ty, w: &[V], dec: Option<u32>) {
        match ty {
            STR => {
                self.rt(rf::rt_put_str as usize, &[w[0], w[1]], None);
            }
            INT => {
                self.rt(rf::rt_put_int as usize, &[w[0]], None);
            }
            FLOAT => {
                let b = self.emit(Op::BitsI, Cl::I, w[0], NONE, NONE, 0);
                let d = self.int(dec.map(|d| d as i64).unwrap_or(-1));
                self.rt(rf::rt_put_float as usize, &[b, d], None);
            }
            _ => {
                let a = self.spill(w);
                let t = self.int(ty as i64);
                self.rt(rf::rt_put_val as usize, &[t, a], None);
            }
        }
    }

    fn builtin(&mut self, b: Bi, v: &[HExpr], e: &HExpr) -> Vec<V> {
        let f1 = |s: &mut Self, op: Op| {
            let x = s.expr(&v[0])[0];
            if let (Op::FRound(how), 0) = (op, crate::rt::simd::level()) {
                let x = s.emit(Op::BitsI, Cl::I, x, NONE, NONE, 0);
                let how = s.int(how as i64);
                let r = s.rt(rf::rt_round as usize, &[how, x], None);
                return vec![s.emit(Op::BitsF, Cl::F, r, NONE, NONE, 0)];
            }
            vec![s.emit(op, Cl::F, x, NONE, NONE, 0)]
        };
        match b {
            Bi::Len => {
                let l = self.loc(&v[0]);
                let w = self.load_loc(&l, v[0].ty);
                if v[0].ty == STR {
                    return vec![w[1]];
                }
                vec![self.load(Mem::Hdr, Cl::I, w[0], 8)]
            }
            Bi::Sqrt => f1(self, Op::FSqrt),
            Bi::Round => f1(self, Op::FRound(0)),
            Bi::Floor => f1(self, Op::FRound(1)),
            Bi::Ceil => f1(self, Op::FRound(2)),
            Bi::Abs if v[0].ty == FLOAT => f1(self, Op::FAbs),
            Bi::Abs => {
                let x = self.expr(&v[0])[0];
                let t = self.trap(e.span, TrapKind::Overflow("abs"));
                let n = self.emit(Op::NegT, Cl::I, x, NONE, NONE, t);
                let z = self.int(0);
                let c = self.bin(Op::ICmp(CC::Lt), x, z);
                vec![self.emit(Op::Select, Cl::I, c, n, x, 0)]
            }
            Bi::Min | Bi::Max => {
                let (x, y) = (self.expr(&v[0])[0], self.expr(&v[1])[0]);
                vec![self.minmax(b == Bi::Max, x, y, e.ty)]
            }
            Bi::Exp | Bi::Ln | Bi::Log10 | Bi::Log2 | Bi::Sin | Bi::Cos | Bi::Tan | Bi::Pow | Bi::Atan2 => {
                let mut a = vec![self.int(b as i64)];
                for x in v {
                    let x = self.expr(x)[0];
                    a.push(self.emit(Op::BitsI, Cl::I, x, NONE, NONE, 0));
                }
                if a.len() < 3 {
                    a.push(self.int(0));
                }
                let r = self.rt(rf::rt_math as usize, &a, None);
                vec![self.emit(Op::BitsF, Cl::F, r, NONE, NONE, 0)]
            }
            Bi::ToFloat if v[0].ty != STR => {
                let x = self.expr(&v[0])[0];
                vec![self.emit(Op::I2F, Cl::F, x, NONE, NONE, 0)]
            }
            Bi::ToInt if v[0].ty == FLOAT => {
                let x = self.expr(&v[0])[0];
                let t = self.trap(e.span, TrapKind::Overflow("int"));
                vec![self.emit(Op::F2I, Cl::I, x, NONE, NONE, t)]
            }
            Bi::ToInt if v[0].ty == BOOL => self.expr(&v[0]),
            Bi::StrByte => {
                let w = self.expr(&v[0]);
                let i = self.expr(&v[1])[0];
                let i = self.bounds(i, w[1], e.span);
                vec![self.emit(Op::Load(Mem::P, 1, true), Cl::I, w[0], i, NONE, 0)]
            }
            Bi::Hash if v[0].ty == INT => {
                // splitmix64, cut to a non-negative int
                let mut x = self.expr(&v[0])[0];
                let g = self.int(0x9E3779B97F4A7C15u64 as i64);
                x = self.bin(Op::Add, x, g);
                for (s, m) in [(30, 0xBF58476D1CE4E5B9u64), (27, 0x94D049BB133111EB), (31, 0)] {
                    let s = self.int(s);
                    let t = self.bin(Op::Shr, x, s);
                    x = self.bin(Op::Xor, x, t);
                    if m != 0 {
                        let m = self.int(m as i64);
                        x = self.bin(Op::Mul, x, m);
                    }
                }
                let one = self.int(1);
                vec![self.bin(Op::Shr, x, one)]
            }
            Bi::Print | Bi::Eprint | Bi::Put | Bi::Eput => {
                let vals: Vec<Vec<Vec<V>>> = v.iter().map(|x| match &x.k { HK::Interp(p) => self.pieces(p), _ => vec![self.expr(x)] }).collect();
                let err = self.int(matches!(b, Bi::Eprint | Bi::Eput) as i64);
                self.rt(rf::rt_sink_std as usize, &[err], None);
                for (i, (x, w)) in v.iter().zip(&vals).enumerate() {
                    if i > 0 && matches!(b, Bi::Print | Bi::Eprint) {
                        let sp: &'static [u8] = b" ";
                        let (a, n) = (self.int(sp.as_ptr() as i64), self.int(1));
                        self.rt(rf::rt_put_str as usize, &[a, n], None);
                    }
                    match &x.k {
                        HK::Interp(p) => self.put_pieces(p, w),
                        _ => self.put(x.ty, &w[0], None),
                    }
                }
                let line = self.int(matches!(b, Bi::Print | Bi::Eprint) as i64);
                self.rt(rf::rt_sink_line as usize, &[line], None);
                vec![]
            }
            Bi::ToStr => {
                let w = self.expr(&v[0]);
                self.rt(rf::rt_sink_new as usize, &[], None);
                self.put(v[0].ty, &w, None);
                let p = self.rt(rf::rt_sink_str as usize, &[], None);
                vec![p, self.ctx_load(ctx::RET)]
            }
            Bi::StrContains => {
                let (a, b) = (self.expr(&v[0]), self.expr(&v[1]));
                vec![self.rt(rf::rt_contains as usize, &[a[0], a[1], b[0], b[1]], None)]
            }
            Bi::MapHas => {
                let h = self.expr(&v[0])[0];
                let k = self.key(&v[1]);
                let p = self.entry(Look::Find, v[0].ty, h, k, None);
                let z = self.int(0);
                vec![self.bin(Op::ICmp(CC::Ne), p, z)]
            }
            Bi::MapGetOr => {
                let h = self.expr(&v[0])[0];
                let k = self.key(&v[1]);
                let d = self.expr(&v[2]);
                let p = self.entry(Look::Find, v[0].ty, h, k, None);
                let cls: Vec<Cl> = kinds(self.t(), e.ty).iter().map(|k| k.0).collect();
                let ty = e.ty;
                self.branch(p, &cls, |s| {
                    s.load_loc(&Loc::Mem { base: p, idx: NONE, scale: 0, off: 0, any: true, byte: false }, ty)
                }, |_| d)
            }
            Bi::ArrSum if v[0].ty != ERR && e.ty == FLOAT || matches!(b, Bi::ArrMax | Bi::ArrMin | Bi::ArrSum) => self.generic(b, v, e),
            _ => self.generic(b, v, e),
        }
    }
    /// Everything else goes through one runtime entry point.
    fn generic(&mut self, b: Bi, v: &[HExpr], e: &HExpr) -> Vec<V> {
        let flat = if std::mem::take(&mut self.flat) { rf::FLAT } else { 0 };
        let mut w = vec![];
        for x in v {
            w.extend(self.expr(x));
        }
        let a = self.spill(&w);
        let n = self.t().words(e.ty);
        let o = self.scratch(n);
        let o = self.addr(o);
        let id = self.int(b as i64);
        let t = self.int((v.first().map(|x| x.ty).unwrap_or(VOID) | flat) as i64);
        self.rt(rf::rt_builtin as usize, &[id, t, a, o], Some(e.span));
        if matches!(b, Bi::Fail | Bi::Exit) {
            self.end(Term::Trap(0));
            let d = self.new_block();
            self.start(d);
            self.dead = true;
        }
        self.unspill(o, e.ty)
    }
}

/// Inlined functions skip the memory reset at return, so only simple ones are inlined.
fn has_heap_locals(_h: &Hir, f: &HFn, al: &[bool]) -> bool {
    allocates(&f.body, al)
}
