//! Lists, maps and records behave as in Python: `b = a` and `rows.append(cur)` give the same thing a second name.
//!
//! Lists and maps are one pointer, so there it is enough not to copy. A record lies in its variable's words, so a
//! change to a variable that also stands in a list or map is written there too: `rows.append(cur)` remembers the
//! place, and `cur["files"] += 1` is followed by `rows[place] = cur`. Which places those are is worked out for
//! every point of the function; what can't be kept the same is an error, never a silent difference.

use crate::ast::AssignOp;
use crate::diag::{Diag, Span};
use crate::hir::*;
use crate::lower::{changed, deep, exprs, walk};
use std::collections::{BTreeMap, HashMap, HashSet};

type Key = usize;
type SiteId = u32;

/// What is known of one record variable at one point.
#[derive(Clone, Default, PartialEq)]
struct Now {
    may: Vec<SiteId>,
    must: Vec<SiteId>,
    /// A change can no longer reach every place that Python would change.
    lost: Option<(Span, &'static str)>,
    /// The other name was changed, so this one holds an old state.
    old: Option<Span>,
    /// Of a list or map: which others hold some of the same records, and which bigger one this is a part of.
    twins: Vec<VarId>,
    own: Option<VarId>,
    /// It came out of a list or map, so the same one may be read again.
    read: bool,
}
type State = Option<BTreeMap<VarId, Now>>;

struct Site {
    key: Key,
    root: VarId,
    proj: Vec<Proj>,
    /// The type of the list or map that holds it (that of the record itself if it is a plain variable).
    holder: Ty,
    /// A push: the place is the last one.
    push: bool,
    /// Another one each time: the element of a loop.
    each: bool,
    span: Span,
}

impl Site {
    /// Another variable, not a place in a list or map.
    fn plain(&self) -> bool {
        self.proj.is_empty() && !self.push
    }
}

pub struct Link<'a> {
    pub types: &'a Types,
    pub vars: &'a mut Vec<Var>,
    pub errs: Vec<Diag>,
    /// Which variables may hold parts of the same lists and maps: each one's group.
    pub groups: Vec<u32>,
    /// Variables that got a copy after all.
    pub copies: HashSet<VarId>,
    /// Loop variables over records of a file, and what comes from those.
    files: HashSet<VarId>,
    flow: usize,
    sites: Vec<Site>,
    by_key: HashMap<(Key, u32), SiteId>,
    writes: HashMap<Key, (Vec<SiteId>, Vec<SiteId>)>,
    breaks: Vec<Vec<State>>,
    nexts: Vec<Vec<State>>,
    said: HashSet<(u32, u32)>,
    flags: BTreeMap<(VarId, SiteId), VarId>,
    fresh: Vec<HS>,
    /// Writes that wait until every place is known; in the body, the number stands for one.
    later: Vec<(SiteId, VarId, Option<VarId>, Span)>,
    params: Vec<VarId>,
}

fn key(s: &HS) -> Key {
    s as *const HS as usize
}
fn path(e: &HExpr) -> Option<(VarId, Vec<Proj>, Ty)> {
    match &e.k {
        HK::Var(v) => Some((*v, vec![], e.ty)),
        HK::Field(a, i) => path(a).map(|(r, mut p, h)| {
            p.push(Proj::Field(*i));
            (r, p, h)
        }),
        HK::Index(a, i) => path(a).map(|(r, mut p, _)| {
            p.push(Proj::Index((**i).clone()));
            (r, p, a.ty)
        }),
        HK::MapGet(a, i) => path(a).map(|(r, mut p, _)| {
            p.push(Proj::Key((**i).clone()));
            (r, p, a.ty)
        }),
        _ => None,
    }
}
/// `x = m[k]` where the value also does something first, such as `m.setdefault(k, [])`.
fn tail(e: &HExpr) -> &HExpr {
    match &e.k {
        HK::Block(_, x) => tail(x),
        _ => e,
    }
}
fn only_fields(p: &Place) -> bool {
    p.proj.iter().all(|x| matches!(x, Proj::Field(_)))
}

impl<'a> Link<'a> {
    pub fn new(types: &'a Types, vars: &'a mut Vec<Var>, params: Vec<VarId>) -> Self {
        let n = vars.len() as u32;
        Link {
            types, vars, errs: vec![], groups: (0..n).collect(), copies: HashSet::new(), files: HashSet::new(), flow: 0, sites: vec![], by_key: HashMap::new(),
            writes: HashMap::new(), breaks: vec![], nexts: vec![], said: HashSet::new(), flags: BTreeMap::new(), fresh: vec![], later: vec![], params,
        }
    }
    fn find(&self, mut v: VarId) -> VarId {
        while self.groups[v as usize] != v {
            v = self.groups[v as usize]
        }
        v
    }
    fn join(&mut self, a: VarId, b: VarId) {
        let (a, b) = (self.find(a), self.find(b));
        self.groups[a.max(b) as usize] = a.min(b);
    }
    fn named(&self, v: VarId) -> bool {
        !self.vars[v as usize].name.contains(['(', ' '])
    }
    fn record(&self, t: Ty) -> bool {
        matches!(self.types.get(t), T::Struct(_))
    }

    /// Everything for one function.
    pub fn run(&mut self, body: &mut Vec<HS>) {
        let mut ch = vec![];
        changed(body, &mut ch);
        let ch: HashSet<VarId> = ch.into_iter().collect();
        self.share(body, &ch);
        let parts = std::cell::Cell::new(false);
        deep(body, &mut |s| parts.set(parts.get() || matches!(&s.k, SK::Assign(p, ..) if p.proj.iter().any(|x| matches!(x, Proj::Field(_))))), &mut |e| {
            if let HK::Call(_, a) = &e.k {
                parts.set(parts.get() || a.iter().any(|a| matches!(a, HArg::Mut(p) if only_fields(p))))
            }
        });
        if parts.get() {
            self.block(body, Some(BTreeMap::new()));
            if self.errs.is_empty() && !self.writes.is_empty() {
                self.rewrite(body);
                let mut v = std::mem::take(&mut self.fresh);
                v.append(body);
                *body = v;
            }
        }
        for v in 0..self.groups.len() as u32 {
            self.groups[v as usize] = self.find(v);
        }
    }

    // ---- lists and maps: one pointer, never copied ----

    /// May what `e` leads to be shared here? Not what a file's loop reuses, nor what lies outside a `flow`.
    fn sharable(&self, root: VarId) -> bool {
        !self.files.contains(&root) && self.vars[root as usize].depth == self.flow && (self.vars[root as usize].mutable || !self.params.contains(&root))
    }
    /// Marks the parts of `e` that go to `to` without a copy. False if one had to stay a copy.
    fn mark(&mut self, e: &mut HExpr, to: VarId) -> bool {
        if !self.types.has_container(e.ty) {
            return true;
        }
        match &mut e.k {
            HK::Struct(v) | HK::Array(v) => v.iter_mut().fold(true, |ok, x| self.mark(x, to) & ok),
            HK::Map(v) => v.iter_mut().fold(true, |ok, x| self.mark(&mut x.1, to) & ok),
            HK::If(_, a, b) => self.mark(a, to) & self.mark(b, to),
            HK::Block(_, x) => self.mark(x, to),
            HK::Var(_) | HK::Field(..) | HK::Index(..) | HK::MapGet(..) | HK::B(Bi::MapGetOr, _) => {
                let root = match &mut e.k {
                    HK::B(_, a) => {
                        self.mark(&mut a[2], to);
                        path(&a[0]).map(|p| p.0)
                    }
                    _ => path(e).map(|p| p.0),
                };
                match root {
                    Some(r) if self.sharable(r) && self.vars[to as usize].depth == self.flow => {
                        self.join(r, to);
                        let x = std::mem::replace(e, HExpr { k: HK::Bool(true), ty: BOOL, span: e.span });
                        *e = HExpr { ty: x.ty, span: x.span, k: HK::B(Bi::Share, vec![x]) };
                        true
                    }
                    // A part of a fresh value.
                    None => true,
                    _ => false,
                }
            }
            // A new list or map with the same things in it.
            HK::Slice(a, ..) => {
                let ok = self.mark(a, to);
                self.shallow(e, ok)
            }
            HK::B(Bi::Copy | Bi::ArrFirst | Bi::ArrLast | Bi::MapValues | Bi::ArrConcat, a) => {
                let ok = a.iter_mut().fold(true, |ok, x| self.mark(x, to) & ok);
                self.shallow(e, ok)
            }
            _ => true,
        }
    }
    fn shallow(&mut self, e: &mut HExpr, ok: bool) -> bool {
        if ok {
            let x = std::mem::replace(e, HExpr { k: HK::Bool(true), ty: BOOL, span: e.span });
            *e = HExpr { ty: x.ty, span: x.span, k: HK::B(Bi::Shallow, vec![x]) };
        }
        // Without that it is a copy all the way down.
        true
    }
    /// Statements inside expressions, such as those of a comprehension.
    fn inside(&mut self, e: &mut HExpr, ch: &HashSet<VarId>) {
        match &mut e.k {
            HK::Block(b, x) => {
                self.share(b, ch);
                self.inside(x, ch)
            }
            HK::Bin(_, a, b) | HK::Index(a, b) | HK::MapGet(a, b) | HK::Fill(a, b) => {
                self.inside(a, ch);
                self.inside(b, ch)
            }
            HK::Neg(a) | HK::Not(a) | HK::Field(a, _) => self.inside(a, ch),
            HK::Call(_, v) => v.iter_mut().for_each(|a| if let HArg::Val(e) = a { self.inside(e, ch) }),
            HK::Struct(v) | HK::Array(v) | HK::B(_, v) => v.iter_mut().for_each(|e| self.inside(e, ch)),
            HK::Map(v) => v.iter_mut().for_each(|(a, b)| {
                self.inside(a, ch);
                self.inside(b, ch)
            }),
            HK::Slice(a, b, c) => [Some(a), b.as_mut(), c.as_mut()].into_iter().flatten().for_each(|x| self.inside(x, ch)),
            HK::If(a, b, c) => [a, b, c].into_iter().for_each(|x| self.inside(x, ch)),
            HK::Interp(v) => v.iter_mut().for_each(|p| if let Piece::Val(e, _) = p { self.inside(e, ch) }),
            _ => {}
        }
    }
    fn share(&mut self, b: &mut [HS], ch: &HashSet<VarId>) {
        for s in b {
            match &mut s.k {
                SK::Let(_, e) | SK::Assign(_, _, e) | SK::Push(_, e) | SK::Expr(e) | SK::If(e, ..) | SK::While(e, _) | SK::Assert(e) | SK::Return(Some(e)) | SK::Remove(_, e) => self.inside(e, ch),
                SK::For(It::Arr(_, _, e) | It::Map(_, _, e), _) => self.inside(e, ch),
                _ => {}
            }
            match &mut s.k {
                SK::Let(v, e) => {
                    let v = *v;
                    // What only passes something on may share it; `sorted(xs)` sorts its own.
                    if self.named(v) || !ch.contains(&v) {
                        if !self.mark(e, v) {
                            self.copies.insert(v);
                        }
                    } else if path(e).is_some_and(|p| self.sharable(p.0)) && self.types.has_container(e.ty) {
                        // `sorted(xs)` sorts its own list of the same things.
                        let r = path(e).unwrap().0;
                        self.join(r, v);
                        let x = std::mem::replace(e, HExpr { k: HK::Bool(true), ty: BOOL, span: e.span });
                        let (ty, span) = (x.ty, x.span);
                        *e = HExpr { ty, span, k: HK::B(Bi::Copy, vec![x]) };
                        self.shallow(e, true);
                    } else {
                        self.mark(e, v);
                    }
                }
                SK::Assign(p, AssignOp::Set, e) => {
                    let r = p.root;
                    if !self.mark(e, r) && p.proj.is_empty() {
                        self.copies.insert(r);
                    }
                }
                SK::Push(p, e) => {
                    self.mark(e, p.root);
                }
                SK::If(_, a, b) => {
                    self.share(a, ch);
                    self.share(b, ch)
                }
                SK::While(_, b) => self.share(b, ch),
                SK::For(it, b) => {
                    self.over(it);
                    self.share(b, ch)
                }
                SK::Flow(f) => {
                    self.flow += 1;
                    self.over(&mut f.it);
                    self.share(&mut f.body, ch);
                    self.flow -= 1;
                }
                _ => {}
            }
        }
    }
    fn over(&mut self, it: &mut It) {
        let (v, e) = match it {
            It::Range(..) => return,
            It::Src(_, v, _) => {
                self.files.insert(*v);
                return;
            }
            It::Arr(_, v, e) | It::Map(_, v, e) => (*v, e),
        };
        if let Some((r, ..)) = path(e) {
            if self.sharable(r) {
                self.join(r, v)
            } else {
                self.files.insert(v);
            }
        } else if self.types.has_container(self.vars[v as usize].ty) && self.vars[v as usize].depth == self.flow {
            self.mark(e, v);
        }
    }

    // ---- records: where else does each one stand? ----

    fn site(&mut self, k: Key, n: u32, root: VarId, proj: Vec<Proj>, holder: Ty, push: bool, span: Span) -> SiteId {
        if let Some(s) = self.by_key.get(&(k, n)) {
            return *s;
        }
        self.sites.push(Site { key: k, root, proj, holder, push, each: false, span });
        let id = self.sites.len() as SiteId - 1;
        self.by_key.insert((k, n), id);
        id
    }
    fn say(&mut self, d: Diag) {
        if self.said.insert((d.span.lo, d.span.hi)) {
            self.errs.push(d)
        }
    }
    fn both(a: State, b: State) -> State {
        let (Some(mut a), Some(b)) = (a.clone(), b.clone()) else { return a.or(b) };
        for (v, x) in a.iter_mut() {
            if !b.contains_key(v) {
                x.must.clear()
            }
        }
        for (v, y) in b {
            match a.get_mut(&v) {
                Some(x) => {
                    for s in y.may {
                        if !x.may.contains(&s) {
                            x.may.push(s)
                        }
                    }
                    x.may.sort();
                    x.must.retain(|s| y.must.contains(s));
                    x.lost = x.lost.or(y.lost);
                    x.old = x.old.or(y.old);
                    x.own = x.own.or(y.own);
                    x.read |= y.read;
                    x.twins.extend(y.twins);
                    x.twins.sort();
                    x.twins.dedup();
                }
                None => {
                    a.insert(v, Now { must: vec![], ..y });
                }
            }
        }
        Some(a)
    }
    /// The statement runs again and `s` now means another place, so others that stood there lose it.
    fn taken(st: &mut BTreeMap<VarId, Now>, s: SiteId, by: VarId, at: Span) {
        for (v, x) in st.iter_mut() {
            if *v != by && x.may.contains(&s) {
                x.may.retain(|x| *x != s);
                x.must.retain(|x| *x != s);
                x.lost = Some((at, "this place may be another one by now"));
            }
        }
    }
    fn block(&mut self, b: &[HS], mut st: State) -> State {
        for s in b {
            if st.is_none() {
                break;
            }
            st = self.stmt(s, st);
        }
        st
    }
    fn reads(&mut self, s: &HS, st: &BTreeMap<VarId, Now>) {
        let mut bad = vec![];
        exprs(s, &mut |e| walk(e, &mut |e| {
            if let HK::Var(v) = &e.k {
                if let Some(at) = st.get(v).and_then(|x| x.old) {
                    bad.push((*v, e.span, at))
                }
            }
        }));
        for (v, sp, at) in bad {
            let n = self.vars[v as usize].name.clone();
            if !self.record(self.vars[v as usize].ty) {
                self.say(Diag::new("E034", sp, format!("`{}` still holds the records as they were before the change", n)).note(Some(at), "changed here, in another list or map that got them")
                    .note(None, "a list or map holds its own records here: make the change before they are put into the second one, or go on with the one that was changed"));
                continue;
            }
            self.say(Diag::new("E034", sp, format!("`{}` still holds what it was before the change through its other name", n)).note(Some(at), "changed here")
                .note(None, format!("get it again before this line (`{} = ...`), or say that the old state is meant: `{} = ... .copy()` where it is set", n, n)));
        }
    }
    /// Which records stand in `e`, and where in it.
    fn stored(&self, e: &HExpr, at: Vec<Proj>, out: &mut Vec<(VarId, Vec<Proj>)>) {
        match &e.k {
            HK::B(Bi::Share, v) => self.stored(&v[0], at, out),
            HK::Var(v) if self.record(e.ty) && self.named(*v) => out.push((*v, at)),
            HK::Struct(v) => v.iter().enumerate().for_each(|(i, x)| self.stored(x, at.iter().cloned().chain([Proj::Field(i)]).collect(), out)),
            HK::Array(v) => v.iter().enumerate().for_each(|(i, x)| {
                let i = HExpr { k: HK::Int(i as i64), ty: INT, span: e.span };
                self.stored(x, at.iter().cloned().chain([Proj::Index(i)]).collect(), out)
            }),
            _ => {}
        }
    }
    /// Does a list or map of type `t` hold records (of type `ty`)?
    fn holds(&self, t: Ty, ty: Option<Ty>) -> bool {
        match self.types.get(t) {
            T::Array(e) | T::Map(_, e) => (self.record(e) && ty.is_none_or(|x| x == e)) || self.holds(e, ty),
            T::Struct(s) => self.types.structs[s as usize].fields.iter().any(|f| (self.record(f.ty) && ty.is_none_or(|x| x == f.ty)) || self.holds(f.ty, ty)),
            _ => false,
        }
    }
    /// The lists and maps whose records may be in the value of `e`.
    fn sources(&self, e: &HExpr) -> Vec<VarId> {
        let out = std::cell::RefCell::new(vec![]);
        let see = |e: &HExpr| {
            if let HK::Var(v) = &e.k {
                if self.named(*v) && self.holds(e.ty, None) {
                    out.borrow_mut().push(*v)
                }
            }
        };
        // `r.copy()` is a record of its own.
        let own = std::cell::RefCell::new(vec![]);
        if self.holds(e.ty, None) || self.record(e.ty) {
            let s = HS { k: SK::Expr(e.clone()), span: e.span };
            deep(std::slice::from_ref(&s), &mut |_| {}, &mut |e| {
                if let (HK::B(Bi::Copy | Bi::Deep, x), true) = (&e.k, self.record(e.ty)) {
                    if let Some((r, ..)) = path(&x[0]) {
                        own.borrow_mut().push(r)
                    }
                }
                see(e)
            });
        }
        for r in own.into_inner() {
            let mut o = out.borrow_mut();
            if let Some(i) = o.iter().position(|x| *x == r) {
                o.remove(i);
            }
        }
        out.into_inner()
    }
    /// The biggest list or map that `v` is a part of.
    fn owner(st: &BTreeMap<VarId, Now>, mut v: VarId) -> VarId {
        for _ in 0..8 {
            match st.get(&v).and_then(|x| x.own) {
                Some(o) if o != v => v = o,
                _ => break,
            }
        }
        v
    }
    fn twin(&self, st: &mut BTreeMap<VarId, Now>, a: VarId, b: VarId) {
        let (a, b) = (Self::owner(st, a), Self::owner(st, b));
        for (x, y) in [(a, b), (b, a)] {
            let t = &mut st.entry(x).or_default().twins;
            if !t.contains(&y) {
                t.push(y);
                t.sort()
            }
        }
    }
    /// A record of type `ty` that `r` holds changes. Those in `also` get the change too.
    fn through(&mut self, r: VarId, ty: Ty, also: &[VarId], at: Span, st: &mut BTreeMap<VarId, Now>) {
        let a = Self::owner(st, r);
        let also: Vec<VarId> = also.iter().map(|v| Self::owner(st, *v)).collect();
        for b in st.get(&a).map(|x| x.twins.clone()).unwrap_or_default() {
            if !self.holds(self.vars[b as usize].ty, Some(ty)) && !self.record(self.vars[b as usize].ty) {
                continue;
            }
            if b == a {
                let n = self.vars[a as usize].name.clone();
                self.say(Diag::new("E034", at, format!("`{}` may hold the same record more than once, and in Python this would change all of them", n)).note(None, "put in a copy each time (`.copy()`), or change the records before they are put in"));
            } else if !also.contains(&b) {
                st.entry(b).or_default().old = Some(at);
            }
        }
    }
    /// `v` gets a new value.
    fn set(&mut self, s: &HS, v: VarId, e: &HExpr, st: &mut BTreeMap<VarId, Now>) {
        let t = if let HK::B(Bi::Share, x) = &e.k { &x[0] } else { e };
        if matches!(t.k, HK::Var(a) if a == v) {
            // `x = x`
            return;
        }
        let old = st.remove(&v);
        // Whoever stood in the old `v` does no more.
        for x in st.values_mut() {
            let gone = |s: &SiteId| self.sites[*s as usize].root != v;
            x.may.retain(gone);
            x.must.retain(gone);
        }
        if !self.record(self.vars[v as usize].ty) {
            for x in st.values_mut() {
                x.twins.retain(|t| *t != v);
            }
            if self.holds(self.vars[v as usize].ty, None) {
                let mut now = Now::default();
                let t = tail(e);
                let t = if let HK::B(Bi::Share, x) = &t.k { &x[0] } else { t };
                match path(t) {
                    Some((a, ..)) if a != v && self.named(a) => now.own = Some(Self::owner(st, a)),
                    Some((a, ..)) if a != v => {}
                    Some(_) => now = old.unwrap_or_default(),
                    None => {}
                }
                let new = now.own.is_none();
                st.insert(v, now);
                if new {
                    for u in self.sources(e) {
                        self.twin(st, u, v)
                    }
                }
            }
            let mut inner = vec![];
            self.stored(e, vec![], &mut inner);
            self.stores(s, v, vec![], self.vars[v as usize].ty, false, inner, st);
            return;
        }
        let e = tail(e);
        let e = if let HK::B(Bi::Share | Bi::Shallow, x) = &e.k { &x[0] } else { e };
        let mut now = Now::default();
        match path(e) {
            Some((a, _, _)) if a == v => now = old.unwrap_or_default(),
            Some((a, proj, _)) if proj.is_empty() => {
                if !self.sharable(a) {
                    now.lost = Some((e.span, "it was copied here"));
                    self.copies.insert(v);
                } else {
                    let ty = self.vars[v as usize].ty;
                    let mine = self.site(key(s), 1, a, vec![], ty, false, e.span);
                    let its = self.site(key(s), 0, v, vec![], ty, false, e.span);
                    Self::taken(st, mine, v, s.span);
                    Self::taken(st, its, a, s.span);
                    let x = st.entry(a).or_default();
                    now = x.clone();
                    if now.may != now.must {
                        now.lost = Some((e.span, "it may stand in one of several places"));
                        now.may = now.must.clone();
                    }
                    for (w, i) in [(&mut now, mine), (x, its)] {
                        for l in [&mut w.may, &mut w.must] {
                            if !l.contains(&i) {
                                l.push(i)
                            }
                        }
                    }
                }
            }
            Some((r, proj, holder)) => {
                if self.sharable(r) {
                    let i = self.site(key(s), 0, r, proj, holder, false, e.span);
                    Self::taken(st, i, v, s.span);
                    now = Now { may: vec![i], must: vec![i], read: true, ..now };
                } else {
                    now.lost = Some((e.span, "it was copied here"));
                    self.copies.insert(v);
                }
            }
            None => match &e.k {
                HK::B(Bi::MapGetOr, _) | HK::If(..) => {
                    self.copies.insert(v);
                }
                _ => {
                    let mut inner = vec![];
                    self.stored(e, vec![], &mut inner);
                    self.stores(s, v, vec![], self.vars[v as usize].ty, false, inner, st);
                }
            },
        }
        // `x = rows[0]` from what is already old.
        st.insert(v, now);
    }
    /// Records that go into a list, a map or another record.
    #[allow(clippy::too_many_arguments)]
    fn stores(&mut self, s: &HS, root: VarId, proj: Vec<Proj>, holder: Ty, push: bool, inner: Vec<(VarId, Vec<Proj>)>, st: &mut BTreeMap<VarId, Now>) {
        for (n, (v, more)) in inner.into_iter().enumerate() {
            if self.vars[root as usize].depth != self.flow || self.vars[v as usize].depth != self.flow {
                st.entry(v).or_default().lost = Some((s.span, "a `flow` puts a copy into its result here; change it before that"));
                continue;
            }
            let i = self.site(key(s), n as u32, root, proj.iter().cloned().chain(more).collect(), holder, push, s.span);
            let was = st.entry(v).or_default().clone();
            for x in &was.may {
                let x = &self.sites[*x as usize];
                if !x.plain() {
                    let (r, each) = (x.root, x.each);
                    let (a, b) = (Self::owner(st, r), Self::owner(st, root));
                    // Perhaps this one was put in before.
                    if !each && was.read && st.get(&a).is_some_and(|x| x.twins.contains(&b)) {
                        self.twin(st, b, b)
                    }
                    self.twin(st, r, root)
                }
            }
            if !push {
                self.replaced(root, &proj, holder, v, s.span, st);
            }
            // Other variables for the same record stand there too.
            let mut all = vec![v];
            for x in &was.may {
                let y = &self.sites[*x as usize];
                if y.plain() && !all.contains(&y.root) {
                    if was.must.contains(x) {
                        all.push(y.root)
                    } else {
                        st.entry(y.root).or_default().lost = Some((s.span, "it may have been put in here"));
                    }
                }
            }
            for v in st.keys().copied().collect::<Vec<_>>() {
                if !all.contains(&v) {
                    let mut one = BTreeMap::from([(v, st.remove(&v).unwrap())]);
                    Self::taken(&mut one, i, VarId::MAX, s.span);
                    st.append(&mut one);
                }
            }
            for v in all {
                let x = st.entry(v).or_default();
                if x.may.contains(&i) {
                    x.lost = Some((s.span, "it is put in more than once here, and in Python all of them would be the same one"));
                } else {
                    x.may.push(i);
                    x.may.sort();
                    x.must.push(i);
                    x.must.sort();
                }
            }
        }
    }
    /// `e` is put into `root`: a list or map becomes a part of it, and what holds the same records is a twin.
    fn given(&mut self, root: VarId, e: &HExpr, st: &mut BTreeMap<VarId, Now>) {
        let x = if let HK::B(Bi::Share | Bi::Shallow, x) = &e.k { &x[0] } else { e };
        match (path(x), self.record(e.ty)) {
            (Some((v, p, _)), false) if p.is_empty() && self.holds(e.ty, None) => {
                if Self::owner(st, root) != v {
                    if st.get(&v).is_some_and(|x| x.own.is_some_and(|o| o != root)) {
                        self.twin(st, v, root);
                    }
                    let mine = std::mem::take(&mut st.entry(v).or_default().twins);
                    st.entry(v).or_default().own = Some(root);
                    for t in mine {
                        st.entry(t).or_default().twins.retain(|x| *x != v);
                        self.twin(st, if t == v { root } else { t }, root);
                    }
                }
            }
            (Some((v, p, _)), true) if !p.is_empty() => self.twin(st, v, root),
            (Some((v, ..)), false) if self.holds(e.ty, None) => self.twin(st, v, root),
            (None, _) => {
                for u in self.sources(e) {
                    self.twin(st, u, root)
                }
            }
            _ => {}
        }
    }
    /// Another record takes a place in a list or map, perhaps one where a variable still thinks it stands.
    fn replaced(&self, root: VarId, proj: &[Proj], holder: Ty, by: VarId, at: Span, st: &mut BTreeMap<VarId, Now>) {
        let g = self.find(root);
        let fixed = |p: &[Proj]| match p.last() {
            Some(Proj::Key(HExpr { k: HK::Str(s), .. })) => Some(s.clone()),
            Some(Proj::Index(HExpr { k: HK::Int(n), .. })) => Some(n.to_string()),
            _ => None,
        };
        for (v, x) in st.iter_mut() {
            let hit = *v != by && x.may.iter().any(|s| {
                let s = &self.sites[*s as usize];
                !s.plain() && s.holder == holder && self.find(s.root) == g && (s.push || fixed(&s.proj).is_none() || fixed(proj).is_none() || fixed(&s.proj) == fixed(proj))
            });
            if hit {
                x.lost = Some((at, "another one may take its place here"));
            }
        }
    }
    /// A field of `v` changes.
    fn part(&mut self, k: Key, v: VarId, at: Span, st: &mut BTreeMap<VarId, Now>) {
        let x = st.entry(v).or_default().clone();
        if let Some((sp, why)) = x.lost.or(x.old.map(|s| (s, "changed through its other name here"))) {
            if !self.copies.contains(&v) {
                let n = self.vars[v as usize].name.clone();
                self.say(Diag::new("E034", at, format!("in Python this would also change what `{}` was put into or came from, and here it can't", n)).note(Some(sp), why)
                    .note(None, format!("change `{0}` before it is put in, or put in a copy: `{0}.copy()`", n)));
            }
            return;
        }
        let w = self.writes.entry(k).or_insert_with(|| (vec![], x.must.clone()));
        for s in &x.may {
            if !w.0.contains(s) {
                w.0.push(*s)
            }
        }
        w.1.retain(|s| x.must.contains(s));
        let ty = self.vars[v as usize].ty;
        let told: Vec<VarId> = x.must.iter().map(|s| &self.sites[*s as usize]).filter(|s| s.plain()).map(|s| s.root).collect();
        let roots: Vec<VarId> = x.may.iter().map(|s| self.sites[*s as usize].root).collect();
        for r in roots.iter().copied() {
            self.old(r, ty, &told, v, at, st);
            if !told.contains(&r) {
                self.through(r, ty, &roots, at, st);
            }
        }
    }
    /// Records of type `ty` in what `r` holds have changed: whoever else stands there holds an old state.
    fn old(&self, r: VarId, ty: Ty, told: &[VarId], by: VarId, at: Span, st: &mut BTreeMap<VarId, Now>) {
        let g = self.find(r);
        for (u, x) in st.iter_mut() {
            if *u != by && !told.contains(u) && self.vars[*u as usize].ty == ty && x.may.iter().any(|s| self.find(self.sites[*s as usize].root) == g) {
                x.old = Some(at)
            }
        }
    }
    /// The order or number of what `p` holds changes.
    fn moved(&self, p: &Place, at: Span, st: &mut BTreeMap<VarId, Now>) {
        let g = self.find(p.root);
        for x in st.values_mut() {
            let hit = x.may.iter().any(|s| {
                let s = &self.sites[*s as usize];
                s.holder == p.ty && self.find(s.root) == g
            });
            if hit {
                x.lost = Some((at, "its place changes here"));
            }
        }
    }
    fn effects(&mut self, s: &HS, st: &mut BTreeMap<VarId, Now>) {
        let mut pops = vec![];
        let mut muts = vec![];
        exprs(s, &mut |e| walk(e, &mut |e| match &e.k {
            HK::Pop(p) => pops.push((**p).clone()),
            HK::Call(_, a) => a.iter().for_each(|a| if let HArg::Mut(p) = a { muts.push(p.clone()) }),
            _ => {}
        }));
        for p in pops {
            self.moved(&p, s.span, st)
        }
        for p in muts {
            if self.record(self.vars[p.root as usize].ty) && only_fields(&p) {
                self.part(key(s), p.root, s.span, st)
            } else {
                self.inner(&p, s.span, st)
            }
        }
    }
    /// The type of the record whose field `p` is, below a list or map.
    fn inner(&mut self, p: &Place, at: Span, st: &mut BTreeMap<VarId, Now>) {
        let mut ty = self.vars[p.root as usize].ty;
        let mut below = false;
        let mut hit = vec![];
        for x in &p.proj {
            match (x, self.types.get(ty)) {
                (Proj::Field(i), T::Struct(s)) => {
                    if below {
                        hit.push(ty)
                    }
                    ty = self.types.structs[s as usize].fields[*i].ty
                }
                (_, T::Array(e)) | (_, T::Map(_, e)) => {
                    // What lies in a list that a record holds is shared, whatever holds the record.
                    hit.clear();
                    below = true;
                    ty = e
                }
                _ => return,
            }
        }
        for t in hit {
            self.old(p.root, t, &[], VarId::MAX, at, st);
            self.through(p.root, t, &[], at, st)
        }
    }
    fn stmt(&mut self, s: &HS, st: State) -> State {
        let mut st = st?;
        self.reads(s, &st);
        self.effects(s, &mut st);
        match &s.k {
            SK::Let(v, e) => self.set(s, *v, e, &mut st),
            SK::Assign(p, op, e) => {
                if p.proj.is_empty() {
                    if *op == AssignOp::Set {
                        self.set(s, p.root, e, &mut st)
                    }
                } else {
                    if only_fields(p) {
                        self.part(key(s), p.root, s.span, &mut st)
                    } else {
                        self.inner(p, s.span, &mut st)
                    }
                    if *op == AssignOp::Set {
                        let mut inner = vec![];
                        self.stored(e, vec![], &mut inner);
                        let mut ty = self.vars[p.root as usize].ty;
                        for x in &p.proj[..p.proj.len() - 1] {
                            ty = match (x, self.types.get(ty)) {
                                (Proj::Field(i), T::Struct(s)) => self.types.structs[s as usize].fields[*i].ty,
                                (_, T::Array(e)) | (_, T::Map(_, e)) => e,
                                _ => ty,
                            }
                        }
                        if inner.is_empty() && self.record(p.ty) && !only_fields(p) {
                            self.replaced(p.root, &p.proj, ty, VarId::MAX, s.span, &mut st);
                        }
                        self.given(p.root, e, &mut st);
                        self.stores(s, p.root, p.proj.clone(), ty, false, inner, &mut st);
                    }
                }
            }
            SK::Push(p, e) => {
                let mut inner = vec![];
                self.stored(e, vec![], &mut inner);
                self.given(p.root, e, &mut st);
                self.stores(s, p.root, p.proj.clone(), p.ty, true, inner, &mut st);
            }
            SK::Sort(p, ..) | SK::Reverse(p) | SK::Clear(p) | SK::Remove(p, _) => self.moved(p, s.span, &mut st),
            SK::Return(_) => return None,
            SK::Break => {
                if let Some(b) = self.breaks.last_mut() {
                    b.push(Some(st))
                }
                return None;
            }
            SK::Continue => {
                if let Some(b) = self.nexts.last_mut() {
                    b.push(Some(st))
                }
                return None;
            }
            SK::If(_, a, b) => {
                let x = self.block(a, Some(st.clone()));
                let y = self.block(b, Some(st));
                return Self::both(x, y);
            }
            SK::While(_, b) => return self.looped(s, None, b, st),
            SK::For(it, b) => return self.looped(s, Some(it), b, st),
            SK::Flow(f) => {
                self.flow += 1;
                let r = self.looped(s, Some(&f.it), &f.body, st);
                self.flow -= 1;
                return r;
            }
            SK::Expr(_) | SK::Assert(_) => {}
        }
        Some(st)
    }
    fn looped(&mut self, s: &HS, it: Option<&It>, b: &[HS], st: BTreeMap<VarId, Now>) -> State {
        let mut head: State = Some(st);
        loop {
            self.breaks.push(vec![]);
            self.nexts.push(vec![]);
            let mut inner = head.clone().unwrap();
            match it {
                Some(It::Arr(_, v, e)) | Some(It::Map(_, v, e)) => self.element(s, it.unwrap(), *v, e, &mut inner),
                Some(It::Src(_, v, _)) => {
                    inner.remove(v);
                }
                _ => {}
            }
            let mut end = self.block(b, Some(inner));
            for x in self.nexts.pop().unwrap() {
                end = Self::both(end, x)
            }
            let next = Self::both(head.clone(), end);
            let out = self.breaks.pop().unwrap();
            if next == head {
                return out.into_iter().fold(head, Self::both);
            }
            head = next;
        }
    }
    /// The loop variable is the next one.
    fn element(&mut self, s: &HS, it: &It, v: VarId, e: &HExpr, st: &mut BTreeMap<VarId, Now>) {
        st.remove(&v);
        if !self.record(self.vars[v as usize].ty) {
            if let (Some((r, ..)), true) = (path(e), self.holds(self.vars[v as usize].ty, None)) {
                let own = Some(Self::owner(st, r));
                st.insert(v, Now { own, ..Now::default() });
            }
            return;
        }
        let mut now = Now::default();
        // In a flow, what it goes over lies outside.
        match path(e) {
            Some((r, mut proj, _)) if self.sharable(r) => {
                proj.push(match it {
                    It::Map(k, ..) => Proj::Key(HExpr { k: HK::Var(*k), ty: self.vars[*k as usize].ty, span: e.span }),
                    // Filled in by `rewrite`.
                    _ => Proj::Index(HExpr { k: HK::Int(-1), ty: INT, span: e.span }),
                });
                let i = self.site(key(s), 0, r, proj, e.ty, false, e.span);
                self.sites[i as usize].each = true;
                Self::taken(st, i, v, s.span);
                now = Now { may: vec![i], must: vec![i], ..now };
            }
            p => {
                let mut held = p.is_some();
                walk(e, &mut |x| held |= matches!(x.k, HK::Var(_)) && self.types.has_container(x.ty));
                if held {
                    now.lost = Some((e.span, "the loop goes over copies"));
                }
            }
        }
        st.insert(v, now);
    }

    // ---- writing the changes to where they belong ----

    fn hidden(&mut self, ty: Ty, sp: Span) -> VarId {
        let v = self.vars.len() as VarId;
        self.vars.push(Var { name: "(place)".into(), ty, mutable: true, span: sp, depth: self.flow });
        self.groups.push(v);
        v
    }
    fn first(&mut self, v: VarId, ty: Ty, sp: Span) {
        let k = match ty {
            INT => HK::Int(0),
            FLOAT => HK::Float(0.0),
            BOOL => HK::Bool(false),
            _ => HK::Str(String::new()),
        };
        self.fresh.push(HS { k: SK::Let(v, HExpr { k, ty, span: sp }), span: sp });
    }
    fn put(v: VarId, ty: Ty, e: HExpr) -> HS {
        let span = e.span;
        HS { k: SK::Assign(Place { root: v, proj: vec![], ty, span }, AssignOp::Set, e), span }
    }
    /// Keeps what the index or key is now, for later.
    fn keep(&mut self, e: &mut HExpr, out: &mut Vec<HS>) {
        if matches!(e.k, HK::Int(_) | HK::Str(_) | HK::Bool(_)) {
            return;
        }
        let v = self.hidden(e.ty, e.span);
        self.first(v, e.ty, e.span);
        let var = HExpr { k: HK::Var(v), ty: e.ty, span: e.span };
        let x = std::mem::replace(e, var);
        out.push(Self::put(v, x.ty, x));
    }
    fn keep_place(&mut self, p: &mut [Proj], out: &mut Vec<HS>) {
        for x in p {
            if let Proj::Index(e) | Proj::Key(e) = x {
                self.keep(e, out)
            }
        }
    }
    fn keep_path(&mut self, e: &mut HExpr, out: &mut Vec<HS>) {
        match &mut e.k {
            HK::B(Bi::Share, v) => self.keep_path(&mut v[0], out),
            HK::Block(b, x) => {
                out.append(b);
                self.keep_path(x, out);
            }
            HK::Field(a, _) => self.keep_path(a, out),
            HK::Index(a, i) | HK::MapGet(a, i) => {
                self.keep_path(a, out);
                self.keep(i, out)
            }
            _ => {}
        }
    }
    fn path_of(e: &HExpr) -> Vec<Proj> {
        let e = if let HK::B(Bi::Share, v) = &e.k { &v[0] } else { e };
        path(tail(e)).map(|p| p.1).unwrap_or_default()
    }
    fn rewrite(&mut self, body: &mut Vec<HS>) {
        let used: HashSet<SiteId> = self.writes.values().flat_map(|w| w.0.iter().copied()).collect();
        // Where it isn't certain that a record stands in a place, a flag says so.
        let sure: Vec<(Key, SiteId)> = self.writes.iter().flat_map(|(k, w)| w.0.iter().filter(|s| !w.1.contains(s)).map(|s| (*k, *s)).collect::<Vec<_>>()).collect();
        let mut who = HashMap::new();
        deep(body, &mut |s| {
            let mut m = vec![];
            exprs(s, &mut |e| walk(e, &mut |e| if let HK::Call(_, a) = &e.k { a.iter().for_each(|a| if let HArg::Mut(p) = a { m.push(p.root) }) }));
            if let SK::Assign(p, ..) = &s.k {
                m.push(p.root)
            }
            who.insert(key(s), m);
        }, &mut |_| {});
        for (k, s) in sure {
            for v in who.get(&k).cloned().unwrap_or_default() {
                if self.flags.contains_key(&(v, s)) {
                    continue;
                }
                let sp = self.sites[s as usize].span;
                let f = self.hidden(BOOL, sp);
                self.vars[f as usize].depth = self.vars[v as usize].depth;
                self.first(f, BOOL, sp);
                self.flags.insert((v, s), f);
            }
        }
        self.redo(body, &used);
        self.fill(body);
    }
    fn fill(&self, b: &mut [HS]) {
        for s in b {
            match &mut s.k {
                SK::Expr(HExpr { k: HK::Int(n), ty: ERR, .. }) => {
                    let (i, v, f, sp) = self.later[*n as usize];
                    let t = self.vars[v as usize].ty;
                    let place = Place { root: self.sites[i as usize].root, proj: self.sites[i as usize].proj.clone(), ty: t, span: sp };
                    let x = HExpr { k: HK::B(Bi::Share, vec![HExpr { k: HK::Var(v), ty: t, span: sp }]), ty: t, span: sp };
                    let w = SK::Assign(place, AssignOp::Set, x);
                    s.k = match f {
                        Some(f) => SK::If(HExpr { k: HK::Var(f), ty: BOOL, span: sp }, vec![HS { k: w, span: sp }], vec![]),
                        None => w,
                    };
                }
                SK::If(_, x, y) => {
                    self.fill(x);
                    self.fill(y)
                }
                SK::While(_, x) | SK::For(_, x) => self.fill(x),
                SK::Flow(f) => self.fill(&mut f.body),
                _ => {}
            }
        }
    }
    fn flag(&self, f: VarId, on: bool, sp: Span) -> HS {
        Self::put(f, BOOL, HExpr { k: HK::Bool(on), ty: BOOL, span: sp })
    }
    fn redo(&mut self, b: &mut Vec<HS>, used: &HashSet<SiteId>) {
        let keys: Vec<Key> = b.iter().map(key).collect();
        for (mut s, k) in std::mem::take(b).into_iter().zip(keys) {
            let sp = s.span;
            let mine: Vec<SiteId> = (0..self.sites.len() as u32).filter(|i| self.sites[*i as usize].key == k && used.contains(i)).collect();
            let (mut after, mut head) = (vec![], vec![]);
            // A new value, or a new list: nothing stands there any more.
            let set = match &s.k {
                SK::Let(v, _) => Some(*v),
                SK::Assign(p, AssignOp::Set, HExpr { k: HK::Var(a), .. }) if p.proj.is_empty() && *a == p.root => None,
                SK::Assign(p, AssignOp::Set, HExpr { k: HK::B(Bi::Share, x), .. }) if p.proj.is_empty() && matches!(x[0].k, HK::Var(a) if a == p.root) => None,
                SK::Assign(p, AssignOp::Set, _) if p.proj.is_empty() => Some(p.root),
                _ => None,
            };
            if let Some(v) = set {
                for ((w, i), f) in self.flags.clone() {
                    if w == v || self.sites[i as usize].root == v {
                        after.push(self.flag(f, false, sp))
                    }
                }
            }
            if !mine.is_empty() {
                let mut before = vec![];
                match &mut s.k {
                    SK::Let(_, e) => {
                        self.keep_path(e, &mut before);
                        let p = Self::path_of(e);
                        self.place(&mine, p);
                    }
                    SK::Assign(p, _, e) if p.proj.is_empty() => {
                        self.keep_path(e, &mut before);
                        let p = Self::path_of(e);
                        self.place(&mine, p);
                    }
                    SK::Assign(p, ..) => {
                        self.keep_place(&mut p.proj, &mut before);
                        self.place(&mine, p.proj.clone());
                    }
                    SK::Push(p, _) => {
                        self.keep_place(&mut p.proj, &mut before);
                        let ix = self.hidden(INT, sp);
                        self.first(ix, INT, sp);
                        let list = self.load(p);
                        let int = |k| HExpr { k, ty: INT, span: sp };
                        let n = int(HK::Bin(crate::ast::BinOp::Sub, Box::new(int(HK::B(Bi::Len, vec![list]))), Box::new(int(HK::Int(1)))));
                        after.push(Self::put(ix, INT, n));
                        self.place(&mine, p.proj.iter().cloned().chain([Proj::Index(int(HK::Var(ix)))]).collect());
                    }
                    SK::For(it, _) => {
                        let e = match it {
                            It::Arr(_, _, e) | It::Map(_, _, e) => e,
                            _ => unreachable!(),
                        };
                        self.keep_path(e, &mut before);
                        let mut p = Self::path_of(e);
                        let e = match it {
                            It::Arr(i, ..) => {
                                let i = *i.get_or_insert_with(|| self.hidden(INT, sp));
                                HExpr { k: HK::Var(i), ty: INT, span: sp }
                            }
                            It::Map(k, ..) => HExpr { k: HK::Var(*k), ty: self.vars[*k as usize].ty, span: sp },
                            _ => unreachable!(),
                        };
                        // The place is still needed when another variable has taken over the record.
                        let v = self.hidden(e.ty, sp);
                        self.first(v, e.ty, sp);
                        let kept = HExpr { k: HK::Var(v), ty: e.ty, span: sp };
                        let at = if matches!(it, It::Map(..)) { Proj::Key(kept) } else { Proj::Index(kept) };
                        head.push(Self::put(v, e.ty, e));
                        p.push(at);
                        self.place(&mine, p);
                    }
                    _ => {}
                }
                b.append(&mut before);
                for ((_, i), f) in self.flags.clone() {
                    if mine.contains(&i) {
                        after.push(self.flag(f, true, sp))
                    }
                }
            }
            if let Some((may, must)) = self.writes.get(&k).cloned() {
                let mut vs = vec![];
                if let SK::Assign(p, ..) = &s.k {
                    vs.push(p.root)
                }
                exprs(&s, &mut |e| walk(e, &mut |e| if let HK::Call(_, a) = &e.k { a.iter().for_each(|a| if let HArg::Mut(p) = a { vs.push(p.root) }) }));
                vs.dedup();
                for i in may {
                    for &v in &vs {
                        let f = if must.contains(&i) { None } else { Some(self.flags[&(v, i)]) };
                        self.later.push((i, v, f, sp));
                        after.push(HS { k: SK::Expr(HExpr { k: HK::Int(self.later.len() as i64 - 1), ty: ERR, span: sp }), span: sp });
                    }
                }
            }
            match &mut s.k {
                SK::If(_, x, y) => {
                    self.redo(x, used);
                    self.redo(y, used)
                }
                SK::While(_, x) | SK::For(_, x) => {
                    self.redo(x, used);
                    x.splice(0..0, head);
                }
                SK::Flow(f) => {
                    self.flow += 1;
                    self.redo(&mut f.body, used);
                    self.flow -= 1;
                }
                _ => {}
            }
            b.push(s);
            b.append(&mut after);
        }
    }
    fn place(&mut self, mine: &[SiteId], base: Vec<Proj>) {
        for i in mine {
            let s = &mut self.sites[*i as usize];
            // After what was worked out for the place itself comes where in the value the record lies.
            s.proj = base.iter().cloned().chain(s.proj.iter().skip(if s.push { base.len() - 1 } else { base.len() }).cloned()).collect();
        }
    }
    fn load(&self, p: &Place) -> HExpr {
        let mut e = HExpr { k: HK::Var(p.root), ty: self.vars[p.root as usize].ty, span: p.span };
        for x in &p.proj {
            let (k, ty) = match (x, self.types.get(e.ty)) {
                (Proj::Field(i), T::Struct(s)) => (HK::Field(Box::new(e), *i), self.types.structs[s as usize].fields[*i].ty),
                (Proj::Index(i), T::Array(t)) => (HK::Index(Box::new(e), Box::new(i.clone())), t),
                (Proj::Key(i), T::Map(_, t)) => (HK::MapGet(Box::new(e), Box::new(i.clone())), t),
                _ => unreachable!(),
            };
            e = HExpr { k, ty, span: p.span };
        }
        e
    }
}
