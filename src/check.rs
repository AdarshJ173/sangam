//! Names, types and the merge rule. Produces `hir`.

use crate::ast::*;
use crate::diag::{Diag, Span};
use crate::hir::*;
use crate::shape::{Shape, Step};
use std::collections::HashMap;

type R<X> = Result<X, Diag>;

struct Sig {
    name: String,
    params: Vec<(String, Ty, bool, Option<Expr>)>,
    ret: Ty,
    span: Span,
}

struct FlowCtx {
    accs: Vec<(VarId, Merge, Span)>,
    reads: Vec<(VarId, Span)>,
    /// The loop's own index over a range, for `out[i] = e`.
    index: Option<VarId>,
    /// Where its body's names begin in `scopes`.
    level: usize,
    /// See `Flow`.
    opens: bool,
    calls: Vec<FnId>,
}

pub struct Checker<'a> {
    src: &'a str,
    pub types: Types,
    struct_ids: HashMap<String, u32>,
    sigs: Vec<Sig>,
    fn_ids: HashMap<String, u32>,
    consts: HashMap<String, Expr>,
    pub errs: Vec<Diag>,
    // Per function:
    vars: Vec<Var>,
    scopes: Vec<Vec<(String, VarId)>>,
    flows: Vec<FlowCtx>,
    looping: Vec<(VarId, Span)>,
    loops: usize,
    ret: Ty,
    cur: u32,
    /// (function, callee, span, inside a flow)
    calls: Vec<(u32, u32, Span, bool)>,
    /// (function, `r`ead / `w`rite / `p`rint, span, text for a fix, inside a flow)
    effects: Vec<(u32, char, Span, Option<String>, bool)>,
    /// The paths that `write` gets, as patterns; and the same for this function's fixed strings.
    outs: Vec<(Span, Option<String>)>,
    texts: HashMap<VarId, Option<String>>,
    /// For variables that start empty and without a type (see `shape.rs`): the types found so far, by where
    /// the `{}` or `[]` is, the variables of this function, everything learned, and whether this check
    /// learned something new.
    written: HashMap<u32, TyX>,
    loose: HashMap<VarId, usize>,
    shapes: Vec<(u32, String, Shape)>,
    scans: Vec<Struct>,
    new: bool,
    /// Variables that a nested block was the first to assign: declared at the start of the function's body, or of
    /// the `flow`'s, which the number names.
    hoisted: Vec<(usize, HS)>,
    /// Variables that were set to what another place holds, where, and variables whose contents change, where.
    copied: HashMap<VarId, (Span, String)>,
    changed: HashMap<VarId, Vec<Span>>,
    sorted: HashMap<VarId, Vec<Span>>,
    /// The next expression stands in `int(..)`: a division of two ints there needs no float in between.
    cut: bool,
    /// `sorted(m.items(), key=..)` leaves equal ones in the order they came, unlike `m.sorted(by: ..)`.
    stable: bool,
}

/// A type written where a value could stand, as in `from_json(text, [Record])`.
fn type_arg(e: &Expr) -> Option<TyX> {
    let k = match &e.k {
        ExprKind::Type(t) => return Some(t.clone()),
        ExprKind::Name(n) => TyKind::Named(n.clone()),
        ExprKind::Array(v) if v.len() == 1 => TyKind::Array(Box::new(type_arg(&v[0])?)),
        ExprKind::Map(v) if v.len() == 1 => TyKind::Map(Box::new(type_arg(&v[0].0)?), Box::new(type_arg(&v[0].1)?)),
        _ => return None,
    };
    Some(TyX { k, span: e.span })
}
/// Puts `with` where `e` uses variable `v`. False when `e` has something in it that isn't looked into.
fn put_for(e: &mut HExpr, v: VarId, with: &HExpr) -> bool {
    match &mut e.k {
        HK::Var(x) => {
            if *x == v {
                *e = with.clone();
            }
            true
        }
        HK::Int(_) | HK::Float(_) | HK::Bool(_) | HK::Str(_) => true,
        HK::Field(a, _) | HK::Neg(a) | HK::Not(a) => put_for(a, v, with),
        HK::Bin(_, a, b) | HK::Index(a, b) | HK::MapGet(a, b) => put_for(a, v, with) & put_for(b, v, with),
        HK::B(_, x) => x.iter_mut().all(|x| put_for(x, v, with)),
        HK::Call(_, x) => x.iter_mut().all(|x| match x {
            HArg::Val(x) => put_for(x, v, with),
            _ => false,
        }),
        HK::If(a, b, c) => put_for(a, v, with) & put_for(b, v, with) & put_for(c, v, with),
        _ => false,
    }
}
fn constant(e: &HExpr) -> bool {
    match &e.k {
        HK::Int(_) | HK::Float(_) | HK::Bool(_) | HK::Str(_) => true,
        HK::Neg(x) => matches!(x.k, HK::Int(_) | HK::Float(_)),
        HK::Array(v) | HK::Struct(v) => v.iter().all(constant),
        HK::Map(v) => v.iter().all(|(a, b)| constant(a) && constant(b)),
        _ => false,
    }
}
pub fn closest<'b>(name: &str, options: impl Iterator<Item = &'b str>) -> Option<String> {
    let dist = |a: &str, b: &str| {
        let (a, b): (Vec<char>, Vec<char>) = (a.to_lowercase().chars().collect(), b.to_lowercase().chars().collect());
        let mut row: Vec<usize> = (0..=b.len()).collect();
        for i in 1..=a.len() {
            let mut prev = row[0];
            row[0] = i;
            for j in 1..=b.len() {
                let c = row[j];
                row[j] = (prev + (a[i - 1] != b[j - 1]) as usize).min(row[j] + 1).min(row[j - 1] + 1);
                prev = c;
            }
        }
        row[b.len()]
    };
    options.map(|o| (dist(name, o), o)).filter(|(d, o)| *d <= 1 + o.len().min(name.len()) / 4).min_by_key(|(d, _)| *d).map(|(_, o)| o.to_string())
}

fn block(s: Vec<HS>, e: HExpr) -> HExpr {
    if s.is_empty() {
        return e;
    }
    let (ty, span) = (e.ty, e.span);
    HExpr { k: HK::Block(s, Box::new(e)), ty, span }
}
/// Is this what Python makes a list of pairs, and we keep as a map: `m.items()`, `c.most_common(3)`?
fn pairs(e: &Expr) -> bool {
    match &e.k {
        ExprKind::Method(_, n, a) => n.s == "items" && a.is_empty() || n.s == "most_common" || n.s == "most common",
        ExprKind::Call(f, a) => matches!(&f.k, ExprKind::Name(n) if n == "sorted" || n == "sorted map" || n == "list") && a.first().is_some_and(|x| pairs(&x.e)),
        ExprKind::Slice(a, ..) => pairs(a),
        _ => false,
    }
}
fn from_the_end(e: &Expr) -> bool {
    matches!(&e.k, ExprKind::Neg(_)) || matches!(e.k, ExprKind::Int(n) if n < 0)
}
fn is_place(e: &Expr) -> bool {
    match &e.k {
        ExprKind::Name(_) => true,
        ExprKind::Field(a, _) | ExprKind::Index(a, _) => is_place(a),
        _ => false,
    }
}
fn same_expr(a: &Expr, b: &Expr) -> bool {
    match (&a.k, &b.k) {
        (ExprKind::Name(x), ExprKind::Name(y)) => x == y,
        (ExprKind::Int(x), ExprKind::Int(y)) => x == y,
        (ExprKind::Field(x, n), ExprKind::Field(y, m)) => n.s == m.s && same_expr(x, y),
        (ExprKind::Index(x, i), ExprKind::Index(y, j)) => same_expr(x, y) && same_expr(i, j),
        (ExprKind::Name(_), _) | (_, ExprKind::Name(_)) => false,
        // Everything but the places in the source.
        (x, y) if std::mem::discriminant(x) == std::mem::discriminant(y) => {
            let text = |k: &ExprKind| {
                let s = format!("{:?}", k);
                let mut o = String::new();
                for (i, p) in s.split("Span {").enumerate() {
                    o += if i == 0 { p } else { p.split_once('}').map_or("", |x| x.1) };
                }
                o
            };
            text(x) == text(y)
        }
        _ => false,
    }
}

/// Other languages' names for the same methods.
fn same_method(n: &str, args: usize) -> Option<&'static str> {
    Some(match (n, args) {
        ("strip", 0) => "trim",
        ("splitlines", 0) => "lines",
        ("index", 1) => "index",
        ("split", 0) => "words",
        ("trim_start", _) => "lstrip",
        ("trim_end", _) => "rstrip",
        ("startswith" | "startsWith", 1) => "starts_with",
        ("endswith" | "endsWith", 1) => "ends_with",
        ("to_lower" | "toLowerCase" | "to_lowercase", 0) => "lower",
        ("to_upper" | "toUpperCase" | "to_uppercase", 0) => "upper",
        ("includes", 1) => "contains",
        ("length" | "size", 0) => "len",
        ("findall", 1) => "find_all",
        ("finditer" | "matchAll", 1) => "find_iter",
        ("match", 1) => "captures",
        _ => return None,
    })
}
fn unpacked(e: HExpr, t: Ty) -> HExpr {
    let span = e.span;
    HExpr { k: HK::B(Bi::Unpack, vec![e, HExpr { k: HK::Int(t as i64), ty: INT, span }]), ty: t, span }
}
fn as_int(e: HExpr) -> HExpr {
    let span = e.span;
    HExpr { k: HK::B(Bi::ToInt, vec![e]), ty: INT, span }
}
/// An int as a float. (Exact up to 2^53.)
fn to_float(mut e: HExpr) -> HExpr {
    // What `round` gives was one already, and needn't fit in an int on the way back.
    if let HK::B(Bi::ToInt, v) = &mut e.k {
        if matches!(v[0].k, HK::B(Bi::Round, _)) {
            return v.pop().unwrap();
        }
    }
    let k = match e.k {
        _ if e.ty == FLOAT => return e,
        HK::Int(i) => HK::Float(i as f64),
        k => HK::B(Bi::ToFloat, vec![HExpr { k, ty: e.ty, span: e.span }]),
    };
    HExpr { k, ty: FLOAT, span: e.span }
}
/// The key of `{name: ...}` or `{"name": ...}`, when it stands for a record's field.
pub fn never_set(d: &HExpr) -> Option<HExpr> {
    let k = match &d.k {
        HK::Int(n @ (i64::MAX | i64::MIN)) => HK::Int(*n),
        HK::Float(x) if x.is_infinite() => HK::Float(*x),
        HK::Neg(x) => match never_set(x)?.k {
            HK::Float(x) => HK::Float(-x),
            _ => return None,
        },
        _ => return None,
    };
    Some(HExpr { k, ty: d.ty, span: d.span })
}
fn field_name(e: &Expr) -> Option<Name> {
    let s = match &e.k {
        ExprKind::Name(n) => n.clone(),
        ExprKind::Str(p, raw) if p.iter().all(|x| matches!(x, StrPieceX::Text(_))) && !raw.is_empty() && raw.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') => raw.clone(),
        _ => return None,
    };
    Some(Name { s, span: e.span })
}
pub fn check(src: &str, p: Program) -> (Hir, Vec<Diag>) {
    let mut shapes: Vec<(u32, String, Shape)> = vec![];
    let mut scans: Vec<Struct> = vec![];
    // What is said about a variable that nothing goes into, unless the program is fine with any type for it.
    let mut empty: Option<(Hir, Vec<Diag>)> = None;
    loop {
        let mut q = p.clone();
        q.structs.extend(scans.iter().cloned());
        let mut c = Checker {
            src, types: Types::default(), struct_ids: HashMap::new(), sigs: vec![], fn_ids: HashMap::new(), consts: HashMap::new(), errs: vec![],
            vars: vec![], scopes: vec![], flows: vec![], looping: vec![], loops: 0, ret: VOID, cur: 0, calls: vec![], effects: vec![], outs: vec![], texts: HashMap::new(),
            written: HashMap::new(), loose: HashMap::new(), shapes, scans, new: false, hoisted: vec![], copied: HashMap::new(), changed: HashMap::new(), sorted: HashMap::new(), cut: false, stable: false,
        };
        for (i, (at, name, s)) in c.shapes.iter().enumerate().filter(|s| s.1 .2.known()) {
            let same = c.shapes[..i].iter().filter(|s| s.1 == *name).count();
            let name = if same > 0 { format!("{}#{}", name, same + 1) } else { name.clone() };
            let t = s.write(&name, Span { lo: *at, hi: *at + 2 }, &mut q.structs);
            c.written.insert(*at, t);
        }
        let h = c.program(q);
        if !c.new {
            let mut errs = c.errs;
            // After another mistake it may only seem so.
            let sure = errs.is_empty();
            for (at, name, s) in c.shapes.iter().filter(|s| sure && !s.2.known()) {
                let (what, how) = if matches!(s, Shape::List(_)) { ("array", format!("var {}: [int] = []", name)) } else { ("map", format!("var {}: {{str: int}} = {{}}", name)) };
                errs.push(Diag::new("E022", Span { lo: *at, hi: *at + 2 }, format!("the type of this empty {} isn't known", what)).note(None, format!("nothing below puts something into it that shows the type; write it: `{}`", how)));
            }
            if let Some(e) = empty {
                return if errs.is_empty() { (h, errs) } else { e };
            }
            if sure && !errs.is_empty() {
                shapes = c.shapes;
                scans = c.scans;
                shapes.iter_mut().for_each(|s| s.2.settle());
                empty = Some((h, errs));
                continue;
            }
            return (h, errs);
        }
        shapes = c.shapes;
        scans = c.scans;
    }
}

impl<'a> Checker<'a> {
    fn text(&self, s: Span) -> &'a str {
        &self.src[s.lo as usize..s.hi as usize]
    }
    fn err<X>(&mut self, r: R<X>) -> Option<X> {
        match r {
            Ok(x) => Some(x),
            Err(d) => {
                // Errors caused by an earlier error carry the code "".
                if !d.code.is_empty() {
                    self.errs.push(d);
                }
                None
            }
        }
    }

    fn program(&mut self, p: Program) -> Hir {
        for (i, s) in p.structs.iter().enumerate() {
            if self.struct_ids.insert(s.name.s.clone(), i as u32).is_some() {
                self.errs.push(Diag::new("E021", s.name.span, format!("there are two structs named `{}`", s.name.s)));
            }
            self.types.structs.push(StructDef { name: s.name.s.clone(), fields: vec![], span: s.name.span });
        }
        for (n, e) in p.consts.clone() {
            self.consts.insert(n.s, e);
        }
        for (i, s) in p.structs.iter().enumerate() {
            let mut fs: Vec<FieldDef> = vec![];
            for f in &s.fields {
                let r = self.ty(&f.ty);
                let ty = self.err(r).unwrap_or(ERR);
                if fs.iter().any(|x| x.name == f.name.s) {
                    self.errs.push(Diag::new("E021", f.name.span, format!("`{}` has two fields named `{}`", s.name.s, f.name.s)));
                    continue;
                }
                fs.push(FieldDef { name: f.name.s.clone(), ty, default: None, span: f.name.span });
            }
            if fs.is_empty() {
                self.errs.push(Diag::new("E021", s.name.span, "a struct needs at least one field"));
            }
            if fs.len() > 60 {
                self.errs.push(Diag::new("E021", s.name.span, "a struct can have at most 60 fields"));
            }
            self.types.structs[i].fields = fs;
        }
        // A struct can't contain itself directly.
        for i in 0..self.types.structs.len() {
            if self.contains(i as u32, i as u32, 0) {
                let s = &self.types.structs[i];
                self.errs.push(Diag::new("E021", s.span, format!("`{}` contains itself; hold it in an array instead", s.name)));
                self.types.structs[i].fields.clear();
            }
        }
        for (i, s) in p.structs.iter().enumerate() {
            for (j, f) in s.fields.iter().enumerate() {
                if let (Some(d), Some(fd)) = (&f.default, self.types.structs[i].fields.get(j)) {
                    let t = fd.ty;
                    let r = self.expr_as(d, t);
                    if let Some(e) = self.err(r) {
                        if !constant(&e) {
                            self.errs.push(Diag::new("E022", d.span, "a field's default must be a constant").note(None, "leave the default out, and give the value where the struct is made"));
                        }
                        self.types.structs[i].fields[j].default = Some(e);
                    }
                }
            }
        }
        for f in &p.fns {
            let mut ps = vec![];
            for q in &f.params {
                let r = self.ty(&q.ty);
                let t = self.err(r).unwrap_or(ERR);
                ps.push((q.name.s.clone(), t, q.mutable, q.default.clone()));
            }
            let ret = match &f.ret {
                Some(t) => {
                    let r = self.ty(t);
                    self.err(r).unwrap_or(ERR)
                }
                None => VOID,
            };
            if self.fn_ids.insert(f.name.s.clone(), self.sigs.len() as u32).is_some() {
                self.errs.push(Diag::new("E021", f.name.span, format!("there are two functions named `{}`", f.name.s)));
            }
            self.sigs.push(Sig { name: f.name.s.clone(), params: ps, ret, span: f.name.span });
        }
        let mut h = Hir::default();
        for (i, f) in p.fns.iter().enumerate() {
            self.start_fn(i as u32, self.sigs[i].ret);
            let ps: Vec<_> = self.sigs[i].params.iter().map(|p| (p.1, p.2)).collect();
            let params: Vec<VarId> = f.params.iter().zip(&ps).map(|(p, (t, m))| self.declare(&p.name, *t, *m)).collect();
            let mut defaults = vec![];
            for (q, (t, _)) in f.params.iter().zip(&ps) {
                defaults.push(match &q.default {
                    Some(e) => {
                        let r = self.expr_as(e, *t);
                        self.err(r)
                    }
                    None => None,
                });
            }
            let acc = |list: &[Expr], me: &mut Self| -> Vec<HExpr> {
                list.iter().filter_map(|e| { let r = me.expr_as(e, STR); me.err(r) }).collect()
            };
            let reads = acc(&f.reads, self);
            let writes = acc(&f.writes, self);
            if f.name.s != "main" && (!f.reads.is_empty() || !f.writes.is_empty()) {
                let sp = f.reads.iter().chain(&f.writes).next().unwrap().span;
                self.errs.push(Diag::new("E040", sp, "only `main` declares `reads` and `writes`; the list covers everything it calls"));
            }
            let mut body = self.body(&f.body);
            if self.ret != VOID && self.ret != ERR && !returns(&f.body) {
                let end = Span { lo: f.body.span.hi - 1, hi: f.body.span.hi };
                self.errs.push(Diag::new("E025", end, format!("`{}` should return {}, but it can reach its end without `return`", f.name.s, self.types.name(self.ret))));
            }
            if f.name.s == "main" {
                h.main = Some(i as u32);
                if self.ret != VOID {
                    self.errs.push(Diag::new("E025", f.name.span, "`main` returns nothing; print the result"));
                }
                for (q, (t, m)) in f.params.iter().zip(&ps) {
                    if !matches!(*t, INT | FLOAT | BOOL | STR | ERR) || *m {
                        self.errs.push(Diag::new("E025", q.name.span, "parameters of `main` come from the command line, so they are int, float, bool or str"));
                    }
                }
            }
            let groups = self.link(&mut body, &params);
            self.shared_changes();
            h.fns.push(HFn { groups, name: f.name.s.clone(), vars: std::mem::take(&mut self.vars), params, ret: self.ret, body, reads, writes, span: f.name.span, whole: f.whole, test: None, defaults });
        }
        for t in &p.tests {
            let id = h.fns.len() as u32;
            self.start_fn(id, VOID);
            let mut body = self.body(&t.body);
            let groups = self.link(&mut body, &[]);
            self.shared_changes();
            h.fns.push(HFn { groups, name: format!("test {}", t.name), vars: std::mem::take(&mut self.vars), params: vec![], ret: VOID, body, reads: vec![], writes: vec![], span: t.span, whole: t.span, test: Some(t.name.clone()), defaults: vec![] });
        }
        let reads = self.check_effects(&p);
        if let (true, Some(m)) = (p.script, h.main) {
            for (s, t) in &self.outs {
                if let Some(t) = t {
                    h.fns[m as usize].writes.push(HExpr { k: HK::Str(t.clone()), ty: STR, span: *s });
                }
            }
        }
        h.types = std::mem::take(&mut self.types);
        // From here on tuples as keys are texts, which `pack` made.
        for i in 0..h.types.t.len() {
            if let T::Map(k, v) = h.types.t[i] {
                if matches!(h.types.t[k as usize], T::Struct(_)) {
                    h.types.t[i] = T::Map(STR, v);
                }
            }
        }
        h.decls = p.decls.clone();
        h.reads = reads;
        h
    }
    fn contains(&self, s: u32, target: u32, d: usize) -> bool {
        d < 64 && self.types.structs[s as usize].fields.iter().any(|f| matches!(self.types.get(f.ty), T::Struct(x) if x == target || self.contains(x, target, d + 1)))
    }
    fn start_fn(&mut self, id: u32, ret: Ty) {
        self.cur = id;
        self.ret = ret;
        self.vars.clear();
        self.scopes = vec![vec![]];
        self.flows.clear();
        self.loose.clear();
        self.texts.clear();
        self.looping.clear();
        self.loops = 0;
    }

    /// Files and printing: `main` must declare what it touches, and a `flow` can only read.
    fn check_effects(&mut self, p: &Program) -> Vec<bool> {
        let n = p.fns.len() + p.tests.len();
        let mut has = vec![[None::<Span>; 4]; n];
        let ix = |c: char| match c { 'r' => 0, 'w' => 1, 't' => 3, _ => 2 };
        for (f, c, s, ..) in &self.effects {
            has[*f as usize][ix(*c)].get_or_insert(*s);
        }
        loop {
            let mut ch = false;
            for (f, g, s, _) in &self.calls {
                for k in 0..4 {
                    if has[*g as usize][k].is_some() && has[*f as usize][k].is_none() {
                        has[*f as usize][k] = Some(*s);
                        ch = true;
                    }
                }
            }
            if !ch {
                break;
            }
        }
        let reads = has.iter().map(|h| h[0].is_some() || h[3].is_some()).collect();
        let mut out = vec![];
        for (_, c, s, _, inflow) in &self.effects {
            if *inflow && !matches!(c, 'r' | 't') {
                out.push(Diag::new("E033", *s, format!("a `flow` can't {}: its iterations run in parallel and may be skipped when their result is already known", if *c == 'p' { "print" } else { "write files" }))
                    .note(None, "collect with `push` or `+=` inside the loop, and do this after it"));
            }
        }
        for (_, g, s, inflow) in &self.calls {
            if *inflow && has[*g as usize][1..3].iter().any(|x| x.is_some()) {
                out.push(Diag::new("E033", *s, format!("`{}` prints or writes files, so it can't be called in a `flow`", self.sigs[*g as usize].name)));
            }
        }
        if let Some((i, m)) = p.fns.iter().enumerate().find(|(_, f)| f.name.s == "main") {
            for (k, word, list) in [(0, "reads", &m.reads), (1, "writes", &m.writes)] {
                if let (Some(s), true) = (has[i][k], list.is_empty()) {
                    let paths: Vec<String> = {
                        let mut v: Vec<String> = vec![];
                        for (f, c, _, t, _) in &self.effects {
                            if ix(*c) == k && *f as usize == i {
                                if let Some(t) = t {
                                    if !v.contains(t) && (t.starts_with('"') && !t.contains('{') || m.params.iter().any(|p| p.name.s == *t)) {
                                        v.push(t.clone())
                                    }
                                }
                            }
                        }
                        v
                    };
                    let text = if paths.is_empty() { "\"*\"".to_string() } else { paths.join(", ") };
                    if p.script {
                        // It may write to the paths that stand in it; `"out/{name}.csv"` allows `out/*.csv`.
                        for (s, _) in self.outs.iter().filter(|o| o.1.is_none()) {
                            out.push(Diag::new("E040", *s, "a program without `main` must show where it writes: this path's beginning isn't written out in it").note(None, "write `\"out/{name}.csv\"` or `\"./{name}.csv\"`, or put the statements in `fn main() writes \"out/*\" { .. }`"));
                        }
                        continue;
                    }
                    let at = Span { lo: m.sig_end, hi: m.sig_end };
                    out.push(Diag::new("E040", s, format!("`main` {} files here but doesn't declare it", if k == 0 { "reads" } else { "writes" }))
                        .fix(format!("declare `{} {}`", word, text), at, format!(" {} {}", word, text)));
                }
            }
        }
        self.errs.extend(out);
        reads
    }

    fn ty(&mut self, t: &TyX) -> R<Ty> {
        Ok(match &t.k {
            TyKind::Named(n) => match n.as_str() {
                "int" => INT,
                "float" => FLOAT,
                "bool" => BOOL,
                "str" => STR,
                _ => match self.struct_ids.get(n) {
                    Some(i) => {
                        let i = *i;
                        self.types.intern(T::Struct(i))
                    }
                    None => {
                        let d = Diag::new("E020", t.span, format!("there is no type `{}`", n));
                        return Err(match closest(n, ["int", "float", "bool", "str"].into_iter().chain(self.struct_ids.keys().map(|s| s.as_str()))) {
                            Some(c) => d.fix(format!("use `{}`", c), t.span, c),
                            None => d,
                        });
                    }
                },
            },
            TyKind::Tuple(v) => {
                let v = v.iter().map(|t| self.ty(t)).collect::<R<Vec<_>>>()?;
                self.anon(None, &v, t.span)
            }
            TyKind::Array(e) => {
                let e = self.ty(e)?;
                self.types.array(e)
            }
            TyKind::Map(k, v) => {
                let kt = self.ty(k)?;
                if !self.is_key(kt) {
                    return Err(Diag::new("E022", k.span, format!("a map key must be int, float, str, bool or a tuple of those, not {}", self.types.name(kt))));
                }
                let v = self.ty(v)?;
                self.types.map(kt, v)
            }
        })
    }

    fn declare(&mut self, n: &Name, ty: Ty, mutable: bool) -> VarId {
        let id = self.vars.len() as VarId;
        self.vars.push(Var { name: n.s.clone(), ty, mutable, span: n.span, depth: self.flows.len() });
        if n.s != "_" {
            self.scopes.last_mut().unwrap().push((n.s.clone(), id));
        }
        id
    }
    fn temp(&mut self, ty: Ty, span: Span) -> VarId {
        self.vars.push(Var { name: "(temporary)".into(), ty, mutable: true, span, depth: self.flows.len() });
        self.vars.len() as VarId - 1
    }
    /// `b = a` gives `b` its own copy. In Python both would be the same list, so a change to one of them shows
    /// in the other: remember it, and say so if there is a change.
    fn copies(&mut self, v: VarId, e: &Expr) {
        fn from(e: &Expr) -> Option<&Expr> {
            match &e.k {
                _ if is_place(e) => Some(e),
                ExprKind::Method(o, n, _) if n.s == "get" && is_place(o) => Some(e),
                ExprKind::If(_, a, b) => from(a).or_else(|| from(b)),
                _ => None,
            }
        }
        let t = self.vars[v as usize].ty;
        if !matches!(self.types.get(t), T::Array(_) | T::Map(..) | T::Struct(_)) || self.is_tuple(t).is_some() {
            return;
        }
        if let Some(p) = from(e) {
            let place = match &p.k {
                ExprKind::Method(o, _, a) => format!("{}[{}]", self.text(o.span), a.first().map_or("", |a| self.text(a.e.span))),
                _ => self.text(p.span).to_string(),
            };
            self.copied.entry(v).or_insert((e.span, place));
        }
    }
    /// Gives lists, maps and records of the function that was just checked their other names, see `link`.
    fn link(&mut self, body: &mut Vec<HS>, params: &[VarId]) -> Vec<VarId> {
        let mut l = crate::link::Link::new(&self.types, &mut self.vars, params.to_vec());
        // With mistakes in it, parts of the body are missing.
        if self.errs.is_empty() {
            l.run(body);
        }
        let (mut errs, groups, copies) = (l.errs, l.groups, l.copies);
        self.errs.append(&mut errs);
        self.copied.retain(|v, _| copies.contains(v));
        groups
    }
    /// Of the variables of the function that was just checked: copies that change, though nothing is written back,
    /// and what was copied and then changes, while the copy is still used.
    fn shared_changes(&mut self) {
        let (copied, changed) = (std::mem::take(&mut self.copied), std::mem::take(&mut self.changed));
        let sorted = std::mem::take(&mut self.sorted);
        let word = |c: char| c.is_alphanumeric() || c == '_';
        let squeezed = std::cell::OnceCell::new();
        let mut found = vec![];
        for (v, (at, place)) in copied {
            let name = self.vars[v as usize].name.clone();
            let note = "the copy is made here; in Python both would be the same one and change together";
            // A loop variable that the body sorts works on a copy; what it goes over shows the order.
            let own = name == place;
            let place = if own {
                let head = self.src[..at.lo as usize].rsplit(['\n', ';', '{']).next().unwrap_or("").trim_start().to_string() + &self.src[at.lo as usize..].split('\n').next().unwrap_or("");
                match head.split_once(" in ") {
                    Some((f, it)) if f.starts_with("for ") => it.split(|c| !word(c)).next().unwrap_or("").to_string(),
                    _ => continue,
                }
            } else {
                place
            };
            if let Some(ch) = changed.get(&v).filter(|_| !own).map(|c| c[0]) {
                // `groups[k] = g` afterwards makes both the same again.
                let all = squeezed.get_or_init(|| self.src.split(['\n', ';', '{', '}']).map(|l| l.split('#').next().unwrap().split_whitespace().collect::<String>()).collect::<Vec<_>>());
                let back = format!("{}={}", place.split_whitespace().collect::<String>(), name);
                if !all.iter().any(|l| *l == back || l.ends_with(&format!(":{}", back))) {
                    found.push(Diag::new("E034", ch, format!("`{}` is a copy of `{}`, so this changes only the copy", name, place)).note(Some(at), note)
                        .note(None, format!("to change `{0}`, write `{0}` here; for a copy on purpose, `{1} = {0}.copy()`", place, name)));
                    continue;
                }
            }
            if let Some(ch) = sorted.get(&v).map(|c| c[0]) {
                let rest = &self.src[ch.hi as usize..];
                let root = place.split(|c| !word(c)).next().unwrap_or("");
                // Its length and the like don't depend on the order, and neither do its other parts.
                let seen = |w: &str| rest.match_indices(w).any(|(i, _)| {
                    let (a, b) = (rest[..i].trim_end(), &rest[i + w.len()..]);
                    !rest[..i].ends_with(|c| word(c) || c == '.') && !b.starts_with(word) && (w == place && !own || !b.starts_with(['.', '[']))
                        && !["len(", "sum(", "max(", "min(", "for", "\"", "'"].iter().any(|f| a.ends_with(f)) && !(b.trim_start().starts_with('=') && !b.trim_start().starts_with("=="))
                });
                if seen(&place) || seen(root) {
                    if own {
                        found.push(Diag::new("E034", ch, format!("`{}` is a copy here, so this doesn't change the order in `{}`", name, place))
                            .note(None, format!("`{}` is used again below; to sort what it holds, go over its keys or places: `for k in {}: {}[k].sort()`", place, place, place)));
                        continue;
                    }
                    found.push(Diag::new("E034", ch, format!("`{}` is a copy of `{}`, so this sorts only the copy", name, place)).note(Some(at), note)
                        .note(None, format!("to sort both, sort `{0}` itself; if only `{1}` is meant, `{1} = sorted({0})`", place, name)));
                    continue;
                }
            }
            if own {
                continue;
            }
            let from = (0..v).rev().find(|x| self.vars[*x as usize].name == place);
            let later = from.and_then(|x| changed.get(&x)).and_then(|c| c.iter().find(|c| c.lo > at.hi));
            if let Some(ch) = later {
                let text = |s: &str, w: &str| s.match_indices(w).filter(|(i, _)| !s[..*i].ends_with(word) && !s[i + w.len()..].starts_with(word)).map(|(i, _)| i + w.len()).collect::<Vec<_>>();
                let between = &self.src[at.hi as usize..ch.lo as usize];
                let new = text(between, &place).into_iter().any(|i| between[i..].trim_start().strip_prefix('=').is_some_and(|r| !r.starts_with('=')));
                if !new && !text(&self.src[ch.hi as usize..], &name).is_empty() {
                    found.push(Diag::new("E034", *ch, format!("`{}` is a copy of `{}`, so this doesn't change `{}`", name, place, name)).note(Some(at), note)
                        .note(None, format!("if that is meant, say so with `{} = {}.copy()`", name, place)));
                }
            }
        }
        found.sort_by_key(|d| d.span.lo);
        self.errs.append(&mut found);
    }
    /// A text with `\0` for what isn't known before the program runs.
    fn target(&self, h: &HExpr) -> Option<String> {
        let s = match &h.k {
            HK::Str(s) => s.clone(),
            HK::Var(v) => return self.texts.get(v).cloned().unwrap_or(Some("\0".into())),
            HK::Bin(BinOp::Add, a, b) => self.target(a)? + &self.target(b)?,
            HK::Interp(v) => {
                let mut s = String::new();
                for p in v {
                    match p {
                        Piece::Text(t) => s += t,
                        Piece::Val(h, None) if h.ty == STR => s += &self.target(h)?,
                        Piece::Val(..) => s.push('\0'),
                    }
                }
                s
            }
            _ => "\0".into(),
        };
        // Signs that mean something in a pattern would allow more than was written.
        (!s.contains('\0') || !s.contains(['*', '?', '[', '{'])).then_some(s)
    }
    fn blank(&self, t: Ty, span: Span) -> HExpr {
        let k = match self.types.get(t) {
            T::Int => HK::Int(0),
            T::Float => HK::Float(0.0),
            T::Bool => HK::Bool(false),
            T::Array(_) => HK::Array(vec![]),
            T::Map(..) => HK::Map(vec![]),
            T::Struct(s) => HK::Struct(self.types.structs[s as usize].fields.iter().map(|f| f.default.clone().unwrap_or_else(|| self.blank(f.ty, span))).collect()),
            _ => HK::Str(String::new()),
        };
        HExpr { k, ty: t, span }
    }
    /// An expression that will be written twice: kept in a variable unless that changes nothing.
    fn twice(&mut self, h: HExpr, s: &mut Vec<HS>) -> HExpr {
        fn plain(h: &HExpr) -> bool {
            match &h.k {
                HK::Var(_) | HK::Int(_) | HK::Float(_) => true,
                HK::Field(a, _) => plain(a),
                HK::Index(a, b) => plain(a) && plain(b),
                _ => false,
            }
        }
        if plain(&h) {
            return h;
        }
        let (ty, span) = (h.ty, h.span);
        let t = self.temp(ty, span);
        s.push(HS { k: SK::Let(t, h), span });
        HExpr { k: HK::Var(t), ty, span }
    }
    /// The place `-e` of `h`, from the end: what `h[-1]` and `h[:-1]` mean by it.
    fn from_end(&mut self, h: &HExpr, e: &Expr) -> R<Option<HExpr>> {
        let n = match &e.k {
            ExprKind::Int(n) if *n < 0 => HExpr { k: HK::Int(n.wrapping_neg()), ty: INT, span: e.span },
            ExprKind::Neg(x) => self.index(x, INT)?,
            _ => return Ok(None),
        };
        let mk = |k| HExpr { k, ty: INT, span: e.span };
        if h.ty == STR {
            return Ok(Some(mk(HK::B(Bi::StrEnd, vec![h.clone(), n]))));
        }
        let len = mk(HK::B(Bi::Len, vec![h.clone()]));
        Ok(Some(mk(HK::Bin(BinOp::Sub, Box::new(len), Box::new(n)))))
    }
    fn lookup(&self, n: &str) -> Option<VarId> {
        self.scopes.iter().rev().find_map(|s| s.iter().rev().find(|(m, _)| m == n).map(|(_, v)| *v))
    }
    fn read_var(&mut self, v: VarId, s: Span) {
        let d = self.vars[v as usize].depth;
        for f in self.flows.iter_mut().skip(d) {
            f.reads.push((v, s));
        }
    }

    /// The struct behind a tuple, or behind a record that is written without a type: `{name: k, n: 3}`.
    fn anon(&mut self, names: Option<&[Name]>, ts: &[Ty], span: Span) -> Ty {
        let name = match names {
            None => format!("({})", ts.iter().map(|t| self.types.name(*t)).collect::<Vec<_>>().join(", ")),
            Some(n) => format!("{{{}}}", n.iter().zip(ts).map(|(n, t)| format!("{}: {}", n.s, self.types.name(*t))).collect::<Vec<_>>().join(", ")),
        };
        if let Some(i) = self.struct_ids.get(&name) {
            return self.types.intern(T::Struct(*i));
        }
        let field = |i: usize| names.map_or(i.to_string(), |n| n[i].s.clone());
        // A variable may need it before this place is reached.
        let fields = ts.iter().enumerate().map(|(i, t)| Param { name: Name { s: field(i), span }, mutable: false, ty: self.written(*t, span), default: None }).collect();
        self.scans.push(Struct { name: Name { s: name.clone(), span }, fields });
        let id = self.types.structs.len() as u32;
        let fields = ts.iter().enumerate().map(|(i, t)| FieldDef { name: field(i), ty: *t, default: None, span }).collect();
        self.types.structs.push(StructDef { name: name.clone(), fields, span });
        self.struct_ids.insert(name, id);
        self.types.intern(T::Struct(id))
    }
    /// A type as it would be written.
    fn written(&self, t: Ty, span: Span) -> TyX {
        let b = |t| Box::new(self.written(t, span));
        TyX { span, k: match self.types.get(t) {
            T::Array(e) => TyKind::Array(b(e)),
            T::Map(k, v) => TyKind::Map(b(k), b(v)),
            _ => TyKind::Named(self.types.name(t)),
        } }
    }
    fn is_tuple(&self, t: Ty) -> Option<Vec<Ty>> {
        match self.types.get(t) {
            T::Struct(s) if self.types.structs[s as usize].name.starts_with('(') => Some(self.types.structs[s as usize].fields.iter().map(|f| f.ty).collect()),
            _ => None,
        }
    }

    /// Can a map have such keys?
    fn is_key(&self, t: Ty) -> bool {
        matches!(t, INT | FLOAT | STR | BOOL | ERR) || self.is_tuple(t).is_some_and(|v| v.iter().all(|t| self.is_key(*t)))
    }
    /// Values that have a text form.
    fn shown(&self, t: Ty, span: Span) -> R<()> {
        fn has(c: &Checker, t: Ty) -> bool {
            match c.types.get(t) {
                T::Map(k, v) => c.is_tuple(k).is_some() || has(c, v),
                T::Array(e) => has(c, e),
                T::Struct(s) => c.types.structs[s as usize].fields.iter().any(|f| has(c, f.ty)),
                _ => false,
            }
        }
        if has(self, t) {
            return Err(Diag::new("E022", span, "a map whose keys are tuples can't be printed whole").note(None, "print it in a loop: `for (a, b), v in m.items(): print(a, b, v)`"));
        }
        Ok(())
    }
    /// What decides the order of a value: a tuple's parts, or the value itself.
    fn parts(&self, h: HExpr) -> Vec<HExpr> {
        let Some(ts) = self.is_tuple(h.ty) else { return vec![h] };
        ts.iter().enumerate().flat_map(|(i, t)| self.parts(HExpr { span: h.span, k: HK::Field(Box::new(h.clone()), i), ty: *t })).collect()
    }
    /// A map keeps a tuple as a text that holds its parts.
    fn pack(&self, h: HExpr) -> HExpr {
        if self.is_tuple(h.ty).is_none() {
            return h;
        }
        let span = h.span;
        HExpr { k: HK::B(Bi::Pack, vec![h]), ty: STR, span }
    }
    fn key(&mut self, e: &Expr, k: Ty) -> R<HExpr> {
        let h = self.index(e, k)?;
        Ok(self.pack(h))
    }
    /// The keys of a map, in an array.
    fn keys(&mut self, m: HExpr, k: Ty) -> HExpr {
        let sp = m.span;
        let ks = self.types.array(k);
        let mk = |k, ty| HExpr { k, ty, span: sp };
        if self.is_tuple(k).is_none() {
            return mk(HK::B(Bi::MapKeys, vec![m]), ks);
        }
        let raw = self.types.array(STR);
        let (x, out) = (self.temp(STR, sp), self.temp(ks, sp));
        let all = mk(HK::B(Bi::MapKeys, vec![m]), raw);
        let to = Place { root: out, proj: vec![], ty: ks, span: sp };
        let push = HS { k: SK::Push(to, unpacked(mk(HK::Var(x), STR), k)), span: sp };
        mk(HK::Block(vec![HS { k: SK::Let(out, mk(HK::Array(vec![]), ks)), span: sp }, HS { k: SK::For(It::Arr(None, x, all), vec![push]), span: sp }], Box::new(mk(HK::Var(out), ks))), ks)
    }

    /// A variable whose type isn't known stands where a `t` is wanted.
    fn told(&mut self, v: VarId, t: Ty) {
        if !matches!(self.types.get(t), T::Map(..) | T::Array(_)) {
            return;
        }
        if let (Some(i), Some(s)) = (self.loose.get(&v).copied(), self.shape(t)) {
            self.new |= self.shapes[i].2.learn(&[], s, None);
        }
    }
    /// Something goes into `l`: if its variable has no written type, what does that say about it?
    fn learn(&mut self, l: &Expr, with: &Expr, start: Option<&'static str>, push: bool) {
        let mut path = vec![];
        let mut e = l;
        let root = loop {
            match &e.k {
                ExprKind::Name(n) => break n,
                ExprKind::Index(a, i) => {
                    path.push(Ok(i));
                    e = a;
                }
                ExprKind::Field(a, f) => {
                    path.push(Err(f));
                    e = a;
                }
                _ => return,
            }
        };
        let Some(i) = self.lookup(root).and_then(|v| self.loose.get(&v).copied()) else { return };
        // The keys and the value are checked again when the statement is.
        let (calls, effects, errs, vars) = (self.calls.len(), self.effects.len(), self.errs.len(), self.vars.len());
        let steps: Option<Vec<Step>> = path.iter().rev().map(|p| match p {
            Ok(k) => match self.shape_of(k)? {
                Shape::Is(t) => Some(Step::Key(t)),
                _ => None,
            },
            Err(f) => Some(Step::Field(f.s.clone())),
        }).collect();
        let leaf = self.shape_of(with);
        self.calls.truncate(calls);
        self.effects.truncate(effects);
        self.errs.truncate(errs);
        self.vars.truncate(vars);
        let (Some(steps), Some(mut leaf)) = (steps, leaf) else { return };
        let start = start.filter(|_| !matches!(&leaf, Shape::Is(TyKind::Named(n)) if n == "str")).map(|s| match (&leaf, s) {
            (Shape::Is(TyKind::Named(n)), "min") if n == "float" => "inf",
            (Shape::Is(TyKind::Named(n)), _) if n == "float" => "-inf",
            (_, "min") => "int_max",
            _ => "int_min",
        });
        if push {
            leaf = Shape::List(Box::new(leaf));
        }
        self.new |= self.shapes[i].2.learn(&steps, leaf, start);
    }
    fn shape_of(&mut self, e: &Expr) -> Option<Shape> {
        match &e.k {
            ExprKind::Map(v) if v.is_empty() => return Some(Shape::Map(None, Box::new(Shape::Unknown))),
            ExprKind::Array(v) if v.is_empty() => return Some(Shape::List(Box::new(Shape::Unknown))),
            _ => {}
        }
        if let Ok(h) = self.expr(e, None) {
            return self.shape(h.ty);
        }
        // `max(best.get(k, 0.0), x)`: some part says what it is.
        match &e.k {
            ExprKind::Call(f, a) if matches!(&f.k, ExprKind::Name(n) if n == "max" || n == "min") => return a.iter().find_map(|x| self.shape_of(&x.e)),
            ExprKind::Method(_, n, a) if n.s == "get" && a.len() == 2 => return self.shape_of(&a[1].e),
            ExprKind::Bin(BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div, a, b) => return self.shape_of(b).or_else(|| self.shape_of(a)),
            ExprKind::If(_, a, b) => return self.shape_of(a).or_else(|| self.shape_of(b)),
            _ => {}
        }
        // `{n: 1, first: day}` isn't a map if that makes no sense, but a record.
        let ExprKind::Map(v) = &e.k else { return None };
        let mut f = vec![];
        for (k, x) in v {
            f.push((field_name(k)?.s, self.shape_of(x)?, None));
        }
        Some(Shape::Rec(f))
    }
    fn shape(&mut self, t: Ty) -> Option<Shape> {
        Some(match self.types.get(t) {
            T::Void | T::Err => return None,
            T::Array(e) => Shape::List(Box::new(self.shape(e)?)),
            T::Map(k, v) => Shape::Map(Some(TyKind::Named(self.types.name(k))), Box::new(self.shape(v)?)),
            k => {
                let name = self.types.name(t);
                if let (T::Struct(s), true) = (k, name.starts_with("scan(")) {
                    // This struct comes up only where the pattern is; the variable needs it before that.
                    if !self.scans.iter().any(|s| s.name.s == name) {
                        let d = &self.types.structs[s as usize];
                        let fields = d.fields.iter().map(|f| Param { name: Name { s: f.name.clone(), span: f.span }, mutable: false, ty: TyX { k: TyKind::Named(self.types.name(f.ty)), span: f.span }, default: None }).collect();
                        self.scans.push(Struct { name: Name { s: name.clone(), span: d.span }, fields });
                    }
                }
                Shape::Is(TyKind::Named(name))
            }
        })
    }

    /// A function's.
    fn body(&mut self, b: &Block) -> Vec<HS> {
        let mut v = self.block(b);
        let mut out = self.starts(0);
        out.append(&mut v);
        out
    }
    fn starts(&mut self, level: usize) -> Vec<HS> {
        let (a, b) = std::mem::take(&mut self.hoisted).into_iter().partition(|h| h.0 == level);
        self.hoisted = b;
        let a: Vec<(usize, HS)> = a;
        a.into_iter().map(|h| h.1).collect()
    }
    /// How often a name stands in the program.
    fn times(&self, n: &str) -> usize {
        let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
        self.src.match_indices(n).filter(|(i, _)| !word(self.src[..*i].chars().next_back()) && !word(self.src[i + n.len()..].chars().next())).count()
    }
    /// `x = 1` with no `x` so far declares it, for the whole function as in Python.
    fn first_set(&mut self, name: &Name, e: &Expr, span: Span, out: &mut Vec<HS>) -> R<()> {
        let level = self.flows.last().map_or(0, |f| f.level);
        let from = out.len();
        let vars = self.vars.len();
        self.stmt(&Stmt { k: StmtKind::Let { mutable: true, name: name.clone(), ty: None, e: e.clone() }, span }, out)?;
        if self.scopes.len() <= level + 2 {
            return Ok(());
        }
        let known = self.scopes.last_mut().unwrap().pop().unwrap();
        self.scopes[level].push(known);
        for h in &mut out[from..] {
            if let SK::Let(v, x) = &h.k {
                let (v, t) = (*v, x.ty);
                if v as usize >= vars && self.vars[v as usize].name == name.s {
                    self.hoisted.push((level, HS { k: SK::Let(v, self.blank(t, span)), span }));
                    let SK::Let(_, x) = std::mem::replace(&mut h.k, SK::Break) else { unreachable!() };
                    h.k = SK::Assign(Place { root: v, proj: vec![], ty: t, span: name.span }, AssignOp::Set, x);
                }
            }
        }
        Ok(())
    }

    fn block(&mut self, b: &Block) -> Vec<HS> {
        self.scopes.push(vec![]);
        let mut out = vec![];
        for s in &b.stmts {
            let r = self.stmt(s, &mut out);
            if self.err(r).is_none() {
                // Keep the name known so that one mistake doesn't cause a chain of errors.
                if let StmtKind::Let { name, .. } = &s.k {
                    if self.scopes.last().unwrap().last().map(|x| &x.0) != Some(&name.s) {
                        self.declare(name, ERR, true);
                    }
                }
            }
        }
        self.scopes.pop();
        out
    }

    fn mismatch(&self, span: Span, want: Ty, got: Ty) -> Diag {
        if want == ERR || got == ERR {
            return Diag::new("", span, "");
        }
        let d = Diag::new("E022", span, format!("expected {}, found {}", self.types.name(want), self.types.name(got)));
        let t = self.text(span);
        let wrap = |f: &str| format!("{}({})", f, t);
        match (want, got) {
            (FLOAT, INT) => d.fix("convert to float", span, wrap("float")),
            (INT, FLOAT) => d.fix("convert to int (drops the fraction)", span, wrap("int")),
            (STR, INT | FLOAT | BOOL) => d.fix("convert to str", span, wrap("str")),
            (INT, STR) => d.fix("parse the number", span, wrap("int")),
            (FLOAT, STR) => d.fix("parse the number", span, wrap("float")),
            _ => d,
        }
    }
    fn want(&self, e: HExpr, t: Ty) -> R<HExpr> {
        if e.ty == t {
            Ok(e)
        } else if (e.ty, t) == (INT, FLOAT) {
            Ok(to_float(e))
        } else {
            Err(self.mismatch(e.span, t, e.ty))
        }
    }
    /// An int where only an int makes sense: an index, an end of a range.
    fn index(&mut self, e: &Expr, t: Ty) -> R<HExpr> {
        let h = self.expr(e, Some(t))?;
        if (h.ty, t) == (FLOAT, INT) {
            let d = Diag::new("E022", e.span, "this needs a whole number, and this is a float");
            // `xs[n / 2]`: as in Python, `/` always gives a float.
            return Err(match &e.k {
                ExprKind::Bin(BinOp::Div, a, b) => d.fix("divide with `//`, which gives an int", Span { lo: a.span.hi, hi: b.span.lo }, " // "),
                _ => d.note(None, "`a // b` divides into whole numbers, and `int(x)` drops the fraction"),
            });
        }
        self.want(h, t)
    }
    /// What decides an `if` or `while`. As in Python, text and collections count as true when they aren't
    /// empty, and numbers when they aren't 0.
    fn cond(&mut self, e: &Expr) -> R<HExpr> {
        let mk = |k| Ok(HExpr { k, ty: BOOL, span: e.span });
        match &e.k {
            ExprKind::Bin(op @ (BinOp::And | BinOp::Or), a, b) => {
                let (a, b) = (self.cond(a)?, self.cond(b)?);
                return mk(HK::Bin(*op, Box::new(a), Box::new(b)));
            }
            ExprKind::Not(a) => {
                let a = self.cond(a)?;
                return mk(HK::Not(Box::new(a)));
            }
            _ => {}
        }
        let h = self.expr(e, Some(BOOL))?;
        self.truth(h)
    }
    fn truth(&mut self, h: HExpr) -> R<HExpr> {
        let sp = h.span;
        let mk = |k| Ok(HExpr { k, ty: BOOL, span: sp });
        let num = |k, ty| Box::new(HExpr { k, ty, span: sp });
        match self.types.get(h.ty) {
            T::Str | T::Array(_) | T::Map(..) => mk(HK::Bin(BinOp::Gt, num(HK::B(Bi::Len, vec![h]), INT), num(HK::Int(0), INT))),
            T::Int => mk(HK::Bin(BinOp::Ne, Box::new(h), num(HK::Int(0), INT))),
            T::Float => mk(HK::Bin(BinOp::Ne, Box::new(h), num(HK::Float(0.0), FLOAT))),
            _ => self.want(h, BOOL),
        }
    }
    fn expr_as(&mut self, e: &Expr, t: Ty) -> R<HExpr> {
        let h = self.expr(e, Some(t))?;
        self.want(h, t)
    }

    fn place(&mut self, e: &Expr) -> R<Place> {
        match &e.k {
            ExprKind::Name(n) => match self.lookup(n) {
                Some(v) => Ok(Place { root: v, proj: vec![], ty: self.vars[v as usize].ty, span: e.span }),
                None => Err(self.unknown(n, e.span)),
            },
            ExprKind::Field(a, f) => {
                let mut p = self.place(a)?;
                let (i, t) = self.field(p.ty, f)?;
                p.proj.push(Proj::Field(i));
                p.ty = t;
                p.span = e.span;
                Ok(p)
            }
            ExprKind::Index(a, i) => {
                let mut p = self.place(a)?;
                match self.types.get(p.ty) {
                    T::Array(t) => {
                        if from_the_end(i) {
                            let h = self.expr(a, None)?;
                            let i = self.from_end(&h, i)?.unwrap();
                            p.proj.push(Proj::Index(i));
                            p.ty = t;
                            p.span = e.span;
                            return Ok(p);
                        }
                        p.proj.push(Proj::Index(self.index(i, INT)?));
                        p.ty = t;
                    }
                    T::Map(k, v) => {
                        p.proj.push(Proj::Key(self.key(i, k)?));
                        p.ty = v;
                    }
                    T::Struct(_) if self.is_tuple(p.ty).is_none() && matches!(i.k, ExprKind::Str(..)) && field_name(i).is_some() => {
                        let (f, t) = self.field(p.ty, &field_name(i).unwrap())?;
                        p.proj.push(Proj::Field(f));
                        p.ty = t;
                    }
                    T::Err => return Err(Diag::new("", e.span, "")),
                    T::Str => return Err(Diag::new("E026", e.span, "strings can't be changed in place; build a new one")),
                    _ => return Err(Diag::new("E022", e.span, format!("{} can't be indexed", self.types.name(p.ty)))),
                }
                p.span = e.span;
                Ok(p)
            }
            _ => Err(Diag::new("E026", e.span, "this isn't something that can be assigned to")),
        }
    }
    /// A place that is about to change.
    fn mut_place(&mut self, e: &Expr) -> R<Place> {
        let p = self.place(e)?;
        let v = &self.vars[p.root as usize];
        if v.ty == ERR {
            return Err(Diag::new("", e.span, ""));
        }
        if !v.mutable {
            let d = Diag::new("E026", e.span, format!("`{}` can't change because it was declared with `let`", v.name));
            let before = Span { lo: v.span.lo.saturating_sub(4), hi: v.span.lo };
            return Err(if self.text(before) == "let " {
                d.note(Some(v.span), "declared here").fix("declare it with `var`", before, "var ")
            } else if self.sigs.get(self.cur as usize).is_some_and(|s| s.params.iter().any(|p| p.0 == v.name)) && v.depth == 0 {
                Diag::new("E026", e.span, format!("`{}` is a parameter, and parameters can't change unless they are declared `mut`", v.name))
                    .note(Some(v.span), "declared here").note(None, "to change only a local copy: `var copy = ...`")
                    .fix("make it `mut` (callers then pass `mut x`)", Span { lo: v.span.lo, hi: v.span.lo }, "mut ")
            } else {
                self.vars[p.root as usize].mutable = true;
                return Ok(p);
            });
        }
        if let Some((_, s)) = self.looping.iter().find(|(r, _)| *r == p.root) {
            return Err(Diag::new("E034", e.span, format!("`{}` can't change while a loop goes over it", v.name)).note(Some(*s), "the loop is here")
                .note(None, "loop over the indexes (`for i in 0..xs.len()`), or collect the changes and make them after the loop"));
        }
        Ok(p)
    }
    fn unknown(&self, n: &str, s: Span) -> Diag {
        let names = self.scopes.iter().flatten().map(|(n, _)| n.as_str()).chain(self.consts.keys().map(|s| s.as_str()));
        let d = Diag::new("E020", s, format!("there is no variable `{}` here", n));
        if crate::py::MODULES.contains(&n) {
            return d.note(None, "there are no modules; `re.search`, `re.findall`, `re.finditer`, `re.sub`, `re.split`, `math.sqrt` and the like work as in Python, other names are built in: `lines`, `json`, `csv`, `read`, `write`, `files`, `time`");
        }
        match closest(n, names) {
            Some(c) => d.fix(format!("use `{}`", c), s, c),
            None => d,
        }
    }
    fn field(&mut self, t: Ty, f: &Name) -> R<(usize, Ty)> {
        match self.types.get(t) {
            T::Struct(s) => {
                let sd = &self.types.structs[s as usize];
                if let Some(i) = sd.fields.iter().position(|x| x.name == f.s) {
                    return Ok((i, sd.fields[i].ty));
                }
                let d = Diag::new("E020", f.span, format!("`{}` has no field `{}`", sd.name, f.s));
                Err(match closest(&f.s, sd.fields.iter().map(|x| x.name.as_str())) {
                    Some(c) => d.fix(format!("use `{}`", c), f.span, c),
                    None => d.note(Some(sd.span), format!("its fields: {}", sd.fields.iter().map(|x| x.name.as_str()).collect::<Vec<_>>().join(", "))),
                })
            }
            T::Err => Err(Diag::new("", f.span, "")),
            _ => {
                let d = Diag::new("E020", f.span, format!("{} has no field `{}`", self.types.name(t), f.s));
                if METHODS.iter().any(|m| *m == f.s) || f.s == "length" || f.s == "size" {
                    let n = if f.s == "length" || f.s == "size" { "len" } else { &f.s };
                    return Err(d.fix("call it as a method", f.span, format!("{}()", n)));
                }
                if let T::Map(STR, _) = self.types.get(t) {
                    return Err(d.fix("it is a map, so take the value by its key", Span { lo: f.span.lo - 1, hi: f.span.hi }, format!("[\"{}\"]", f.s)));
                }
                Err(d)
            }
        }
    }

    /// What a field holds as long as nothing has been merged into it with `min=` or `max=`.
    fn never(&self, t: Ty, i: usize) -> Option<HExpr> {
        let T::Struct(s) = self.types.get(t) else { return None };
        // In a type that the program wrote, the start is its own choice.
        let sd = &self.types.structs[s as usize];
        never_set(sd.fields[i].default.as_ref().filter(|_| sd.name.contains('['))?)
    }

    // ---- the merge rule ----

    /// Notes that `p` is changed by `m` for every enclosing flow that `p` is outside of.
    fn merge(&mut self, p: &Place, m: Merge, what: Span) -> R<()> {
        let depth = self.vars[p.root as usize].depth;
        if depth >= self.flows.len() {
            return Ok(());
        }
        let name = self.vars[p.root as usize].name.clone();
        for fi in depth..self.flows.len() {
            let mut m = m.clone();
            let mut t = self.vars[p.root as usize].ty;
            let mut wraps: Vec<(Option<usize>, usize, bool)> = vec![];
            for (pi, pr) in p.proj.iter().enumerate() {
                match pr {
                    Proj::Field(i) => {
                        let T::Struct(s) = self.types.get(t) else { unreachable!() };
                        wraps.push((Some(*i), self.types.structs[s as usize].fields.len(), false));
                        t = self.types.structs[s as usize].fields[*i].ty;
                    }
                    Proj::Index(ix) => {
                        let own = pi == 0 && m == Merge::Last && matches!(&ix.k, HK::Var(v) if Some(*v) == self.flows[fi].index);
                        if own && p.proj.len() == 1 {
                            m = Merge::Slot;
                        }
                        wraps.push((None, 0, false));
                        let T::Array(e) = self.types.get(t) else { unreachable!() };
                        t = e;
                    }
                    Proj::Key(_) => {
                        wraps.push((None, 0, true));
                        let T::Map(_, v) = self.types.get(t) else { unreachable!() };
                        t = v;
                    }
                }
            }
            if m == Merge::Last && !wraps.iter().any(|w| w.2) {
                let idx = self.flows[fi].index.map(|v| self.vars[v as usize].name.clone());
                let d = Diag::new("E030", what, format!("a `flow` can only merge into `{}`, and `=` overwrites it", name))
                    .note(Some(self.vars[p.root as usize].span), format!("`{}` is declared outside the loop", name))
                    .note(None, "iterations run in parallel, so what one writes the others can't see; use `+=`, `max=`, `min=`, `|=`, `&=` or `push`");
                return Err(match (p.proj.first(), idx) {
                    (Some(Proj::Index(_)), Some(i)) => d.note(None, format!("`{}[{}] = ...` is allowed: each iteration may write the slot of its own index", name, i)),
                    _ => d.note(None, "to keep the best record, hold it in a map: `if r.ms > best[\"all\"].ms { best[\"all\"] = r }`; if each step needs the one before, use `for`"),
                });
            }
            if m == Merge::Last && !wraps.last().is_some_and(|w| w.2) {
                // Threads fill copies of the entry, and one that never sets the field couldn't tell.
                return Err(Diag::new("E030", what, format!("a `flow` can set a whole entry of `{}` with `=`, but not a part of one", name))
                    .note(None, "keep this part in a map of its own (`last[key] = value`), or use `max=` or `min=` if that is what's meant"));
            }
            let mut tree = m;
            for (k, w) in wraps.iter().enumerate().rev() {
                tree = match w {
                    (Some(i), n, _) => {
                        let mut v = vec![Merge::Keep; *n];
                        v[*i] = tree;
                        Merge::Struct(v)
                    }
                    (None, _, true) => Merge::Map(Box::new(tree)),
                    _ if k == 0 && tree == Merge::Slot => tree,
                    _ => Merge::Arr(Box::new(tree)),
                };
            }
            let f = &mut self.flows[fi];
            if let Some(a) = f.accs.iter_mut().find(|a| a.0 == p.root) {
                match join(&a.1, &tree) {
                    Some(j) => a.1 = j,
                    None => {
                        return Err(Diag::new("E031", what, format!("this loop already merges into `{}` in another way", name)).note(Some(a.2), "the first merge is here")
                            .note(None, "one place can only be merged one way in a loop; use a second variable"))
                    }
                }
            } else {
                f.accs.push((p.root, tree, what));
            }
            // Key and index expressions were recorded as reads when they were checked.
        }
        Ok(())
    }

    /// `if e.ms > best[k].ms { best[k] = e }` in a `flow`, with or without `!best.has(k) or` in front, or with
    /// that alone. Reading `best` there does no harm: each chunk finds its own best, and the best of those is
    /// the best of all.
    fn keeps(&mut self, c: &Expr, l: &Expr, r: &Expr, sp: Span) -> R<Option<SK>> {
        let ExprKind::Index(m, k) = &l.k else { return Ok(None) };
        let no = |e: &Expr| match &e.k {
            ExprKind::Not(e) => match &e.k {
                ExprKind::Method(o, n, a) => n.s == "has" && a.len() == 1 && same_expr(o, m) && same_expr(&a[0].e, k),
                ExprKind::Bin(BinOp::In, x, o) => same_expr(o, m) && same_expr(x, k),
                _ => false,
            },
            _ => false,
        };
        let better = match &c.k {
            _ if no(c) => None,
            ExprKind::Bin(BinOp::Or, a, b) if no(a) => Some(&**b),
            ExprKind::Bin(BinOp::Gt | BinOp::Ge | BinOp::Lt | BinOp::Le, ..) => Some(c),
            _ => return Ok(None),
        };
        let mut rule = None;
        if let Some(b) = better {
            let ExprKind::Bin(op @ (BinOp::Gt | BinOp::Ge | BinOp::Lt | BinOp::Le), x, y) = &b.k else { return Ok(None) };
            let of = |e: &Expr| match &e.k {
                ExprKind::Field(o, f) if same_expr(o, l) => Some(f.clone()),
                _ => None,
            };
            let mut less = matches!(op, BinOp::Lt | BinOp::Le);
            let (f, new) = match (of(x), of(y)) {
                (None, Some(f)) => (f, x),
                (Some(f), None) => {
                    less = !less;
                    (f, y)
                }
                _ => return Ok(None),
            };
            // What is compared has to be what is stored in that field.
            let stored = match &r.k {
                ExprKind::Name(_) => matches!(&new.k, ExprKind::Field(o, g) if g.s == f.s && same_expr(o, r)),
                ExprKind::Map(v) => v.iter().any(|(n, x)| field_name(n).is_some_and(|n| n.s == f.s) && same_expr(x, new)),
                ExprKind::Struct(_, v) => v.iter().any(|(n, x)| n.s == f.s && same_expr(x, new)),
                _ => false,
            };
            if !stored {
                return Ok(None);
            }
            rule = Some((f, less, matches!(op, BinOp::Ge | BinOp::Le)));
        }
        self.learn(l, r, None, false);
        let p = self.mut_place(l)?;
        if self.vars[p.root as usize].depth >= self.flows.len() || !matches!(p.proj.last(), Some(Proj::Key(_))) {
            return Ok(None);
        }
        let how = match rule {
            None => Merge::First,
            Some((f, less, equal)) => {
                let (i, t) = self.field(p.ty, &f)?;
                let T::Struct(s) = self.types.get(p.ty) else { return Ok(None) };
                if !matches!(t, INT | FLOAT | STR) {
                    return Ok(None);
                }
                Merge::Best(self.types.structs[s as usize].fields[..i].iter().map(|f| self.types.words(f.ty)).sum(), t, less, equal)
            }
        };
        let seen: Vec<usize> = self.flows.iter().map(|f| f.reads.len()).collect();
        let c = self.expr_as(&first_goes_in(c, l, None), BOOL)?;
        for (f, n) in self.flows.iter_mut().zip(seen) {
            let new = f.reads.split_off(n);
            f.reads.extend(new.into_iter().filter(|r| r.0 != p.root));
        }
        let h = self.expr_as(r, p.ty)?;
        self.merge(&p, how, sp)?;
        Ok(Some(SK::If(c, vec![HS { k: SK::Assign(p, AssignOp::Set, h), span: sp }], vec![])))
    }

    fn stmt(&mut self, s: &Stmt, out: &mut Vec<HS>) -> R<()> {
        let sp = s.span;
        macro_rules! put {
            ($k:expr) => {
                out.push(HS { k: $k, span: sp })
            };
        }
        match &s.k {
            StmtKind::Group(v) => {
                for s in v {
                    let r = self.stmt(s, out);
                    if self.err(r).is_none() {
                        if let StmtKind::Let { name, .. } = &s.k {
                            if self.scopes.last().unwrap().last().map(|x| &x.0) != Some(&name.s) {
                                self.declare(name, ERR, true);
                            }
                        }
                    }
                }
            }
            StmtKind::Let { mutable: true, name, ty: None, e } if matches!(&e.k, ExprKind::Map(v) if v.is_empty()) || matches!(&e.k, ExprKind::Array(v) if v.is_empty()) => {
                let at = e.span.lo;
                let i = self.shapes.iter().position(|s| s.0 == at).unwrap_or_else(|| {
                    let u = Box::new(Shape::Unknown);
                    self.shapes.push((at, name.s.clone(), if matches!(e.k, ExprKind::Map(_)) { Shape::Map(None, u) } else { Shape::List(u) }));
                    self.shapes.len() - 1
                });
                let v = match self.written.get(&at).cloned() {
                    Some(t) => {
                        let t = self.ty(&t)?;
                        let h = self.expr_as(e, t)?;
                        let v = self.declare(name, t, true);
                        put!(SK::Let(v, h));
                        v
                    }
                    None => self.declare(name, ERR, true),
                };
                self.loose.insert(v, i);
            }
            // `g = groups.get(k, [])` before anything says what `groups` holds: what goes into `g` does.
            StmtKind::Let { mutable: true, name, ty: None, e } if matches!(&e.k, ExprKind::Method(_, n, a) if n.s == "get" && a.len() == 2 && matches!(&a[1].e.k, ExprKind::Map(v) if v.is_empty()) | matches!(&a[1].e.k, ExprKind::Array(v) if v.is_empty())) => {
                let at = e.span.lo;
                let i = self.shapes.iter().position(|s| s.0 == at);
                let want = match self.written.get(&at).cloned() {
                    Some(t) => Some(self.ty(&t)?),
                    None => None,
                };
                match self.expr(e, want) {
                    Ok(h) => {
                        if let (Some(i), Some(s)) = (i, self.shape(h.ty)) {
                            self.shapes[i].2 = s;
                        }
                        let v = self.declare(name, h.ty, true);
                        self.copies(v, e);
                        put!(SK::Let(v, h));
                    }
                    Err(d) => {
                        let ExprKind::Method(_, _, a) = &e.k else { unreachable!() };
                        let i = i.unwrap_or_else(|| {
                            let u = Box::new(Shape::Unknown);
                            self.shapes.push((at, name.s.clone(), if matches!(a[1].e.k, ExprKind::Map(_)) { Shape::Map(None, u) } else { Shape::List(u) }));
                            self.shapes.len() - 1
                        });
                        let v = self.declare(name, want.unwrap_or(ERR), true);
                        self.loose.insert(v, i);
                        return Err(d);
                    }
                }
            }
            StmtKind::Let { mutable: true, name, ty: None, e } if matches!(&e.k, ExprKind::Int(_)) => {
                // `var total = 0` turns out to be a float when one is added to it.
                let at = e.span.lo;
                let i = self.shapes.iter().position(|s| s.0 == at).unwrap_or_else(|| {
                    self.shapes.push((at, name.s.clone(), Shape::Is(TyKind::Named("int".into()))));
                    self.shapes.len() - 1
                });
                let t = if matches!(self.shapes[i].2, Shape::Is(TyKind::Named(ref n)) if n == "float") { FLOAT } else { INT };
                let h = self.expr_as(e, t)?;
                let v = self.declare(name, t, true);
                self.loose.insert(v, i);
                put!(SK::Let(v, h));
            }
            StmtKind::Let { mutable, name, ty, e } => {
                let want = match ty {
                    Some(t) => Some(self.ty(t)?),
                    None => None,
                };
                let h = self.expr(e, want)?;
                let h = match want {
                    Some(t) => self.want(h, t)?,
                    None => h,
                };
                if h.ty == VOID {
                    return Err(Diag::new("E022", e.span, "this has no value"));
                }
                let v = self.declare(name, h.ty, *mutable);
                self.copies(v, e);
                if h.ty == STR && !*mutable {
                    let p = self.target(&h);
                    self.texts.insert(v, p);
                }
                put!(SK::Let(v, h));
            }
            StmtKind::Assign(l, op, r) => {
                if let (ExprKind::Name(n), AssignOp::Set) = (&l.k, op) {
                    // A name that comes up only here and is close to another is a slip.
                    let part = |e: &Expr| matches!(&e.k, ExprKind::Name(n) if n.starts_with("part "));
                    let part = part(r) || matches!(&r.k, ExprKind::Index(a, _) if part(a));
                    if self.lookup(n).is_none() && (part || self.times(n) > 1 || closest(n, self.scopes.iter().flatten().map(|(n, _)| n.as_str())).is_none()) {
                        return self.first_set(&Name { s: n.clone(), span: l.span }, r, sp, out);
                    }
                }
                let start = match op {
                    AssignOp::Max => Some("max"),
                    AssignOp::Min => Some("min"),
                    _ => None,
                };
                let one = Expr { k: ExprKind::Float(1.0), span: r.span };
                let count = Expr { k: ExprKind::Int(1), span: r.span };
                let truth = matches!(op, AssignOp::Add | AssignOp::Sub) && matches!(&r.k, ExprKind::Bin(..) | ExprKind::Not(_) | ExprKind::Field(..) | ExprKind::Name(_) | ExprKind::Bool(_) | ExprKind::Method(..) | ExprKind::Call(..)) && {
                    // Only a look at its type: the statement is checked below.
                    let (calls, effects, errs, vars) = (self.calls.len(), self.effects.len(), self.errs.len(), self.vars.len());
                    let b = self.expr(r, None).is_ok_and(|h| h.ty == BOOL);
                    self.calls.truncate(calls);
                    self.effects.truncate(effects);
                    self.errs.truncate(errs);
                    self.vars.truncate(vars);
                    b
                };
                self.learn(l, if *op == AssignOp::Div { &one } else if truth { &count } else { r }, start, false);
                let p = match self.mut_place(l) {
                    Err(d) if d.code.is_empty() => {
                        // The variable's type isn't known; perhaps because of a mistake in this value.
                        self.expr(r, None)?;
                        // Or in a key.
                        let mut e = l;
                        while let ExprKind::Index(o, _) | ExprKind::Field(o, _) = &e.k {
                            if let ExprKind::Index(_, i) = &e.k {
                                self.expr(i, None)?;
                            }
                            e = o;
                        }
                        return Err(d);
                    }
                    p => p?,
                };
                if *op != AssignOp::Set || !p.proj.is_empty() {
                    self.changed.entry(p.root).or_default().push(l.span);
                } else {
                    self.copies(p.root, r);
                }
                if *op == AssignOp::Div && p.ty == INT {
                    return Err(Diag::new("E022", sp, "`/=` gives a float, and this is int").fix("drop the fraction", sp, format!("{0} = int({0} / {1})", self.text(l.span), self.text(r.span))));
                }
                // `x = max(x, e)` and `x = x + e` are merges written the long way.
                if *op == AssignOp::Set && self.vars[p.root as usize].depth < self.flows.len() {
                    let hint = match &r.k {
                        ExprKind::Bin(b, x, y) if same_expr(x, l) => match b {
                            BinOp::Add => Some(("+=", y.span)),
                            BinOp::Sub => Some(("-=", y.span)),
                            BinOp::Mul => Some(("*=", y.span)),
                            BinOp::Or => Some(("|=", y.span)),
                            BinOp::And => Some(("&=", y.span)),
                            _ => None,
                        },
                        ExprKind::Call(f, a) if a.len() == 2 => match &f.k {
                            ExprKind::Name(n) if n == "max" || n == "min" => {
                                let o = if same_expr(&a[0].e, l) { Some(a[1].e.span) } else if same_expr(&a[1].e, l) { Some(a[0].e.span) } else { None };
                                o.map(|o| (if n == "max" { "max=" } else { "min=" }, o))
                            }
                            _ => None,
                        },
                        _ => None,
                    };
                    if let Some((o, rest)) = hint {
                        return Err(Diag::new("E030", sp, format!("a `flow` can only merge into `{}`, and `=` overwrites it", self.vars[p.root as usize].name))
                            .fix(format!("write it as `{}`", o), sp, format!("{} {} {}", self.text(l.span), o, self.text(rest))));
                    }
                }
                let t = p.ty;
                let tn = self.types.name(t);
                let h = if matches!(op, AssignOp::Add | AssignOp::Sub) && matches!(t, INT | FLOAT) {
                    // `yanked += r.yanked`: true counts as 1.
                    let h = self.expr(r, Some(t))?;
                    let h = if h.ty == BOOL { as_int(h) } else { h };
                    self.want(h, t)?
                } else {
                    self.expr_as(r, t)?
                };
                let num = matches!(t, INT | FLOAT);
                let (ok, m) = match op {
                    AssignOp::Set => (true, Merge::Last),
                    AssignOp::Add if t == STR => (true, Merge::Keep),
                    AssignOp::Add | AssignOp::Sub => (num, Merge::Add),
                    AssignOp::Mul => (num, Merge::Mul),
                    AssignOp::Div | AssignOp::Rem => (num, Merge::Keep),
                    AssignOp::Max => (num || t == STR, Merge::Max),
                    AssignOp::Min => (num || t == STR, Merge::Min),
                    AssignOp::Or => (matches!(t, BOOL | INT), Merge::Or),
                    AssignOp::And => (matches!(t, BOOL | INT), Merge::And),
                };
                if matches!(self.types.get(t), T::Array(_)) && *op == AssignOp::Add {
                    let s = self.extend(p, r, sp)?;
                    put!(s);
                    return Ok(());
                }
                if !ok {
                    let d = Diag::new("E022", sp, format!("this operator doesn't work on {}", tn));
                    return Err(if matches!(self.types.get(t), T::Array(_)) && *op == AssignOp::Add {
                        d.fix("use `push`", sp, format!("{}.push({})", self.text(l.span), self.text(r.span)))
                    } else {
                        d
                    });
                }
                if m == Merge::Keep && self.vars[p.root as usize].depth < self.flows.len() {
                    let d = Diag::new("E030", sp, if t == STR { "a `flow` can't append to a string" } else { "`/=` and `%=` depend on the order of the iterations, so a `flow` can't use them on an outside variable" });
                    return Err(if t == STR { d.note(None, "push the pieces to a `[str]` and `join` them after the loop") } else { d });
                }
                if m != Merge::Keep {
                    self.merge(&p, m, sp)?;
                }
                put!(SK::Assign(p, *op, h));
            }
            StmtKind::Expr(e) => {
                if let ExprKind::Method(o, n, a) = &e.k {
                    if let ("add", [k], true) = (n.s.as_str(), &a[..], is_place(o)) {
                        // `seen.add(x)`: a set is a map to true.
                        let at = |k| Expr { k, span: sp };
                        let set = (at(ExprKind::Index(o.clone(), Box::new(k.e.clone()))), at(ExprKind::Bool(true)));
                        self.learn(&set.0, &set.1, None, false);
                        let ty = self.place(o)?.ty;
                        if matches!(self.types.get(ty), T::Map(_, BOOL)) {
                            return self.stmt(&Stmt { k: StmtKind::Assign(set.0, AssignOp::Or, set.1), span: sp }, out);
                        }
                    }
                    if let ("push" | "append", [v]) = (n.s.as_str(), &a[..]) {
                        self.learn(o, &v.e, None, true);
                    }
                    if let Some(k) = self.method_stmt(o, n, a, sp)? {
                        put!(k);
                        return Ok(());
                    }
                }
                if matches!(e.k, ExprKind::Str(..)) {
                    // `"""What the function does."""`
                    return Ok(());
                }
                let h = self.expr(e, None)?;
                if h.ty != VOID && !matches!(h.k, HK::Call(..) | HK::Pop(_)) {
                    return Err(Diag::new("E027", e.span, "this value is computed and then dropped").note(None, "assign it, print it or remove it"));
                }
                put!(SK::Expr(h));
            }
            StmtKind::If(c, t, e) => {
                if let (true, None, [Stmt { k: StmtKind::Assign(l, AssignOp::Set, r), span }]) = (!self.flows.is_empty(), e, &t.stmts[..]) {
                    if let Some(k) = self.keeps(c, l, r, *span)? {
                        put!(k);
                        return Ok(());
                    }
                }
                let mut c = std::borrow::Cow::Borrowed(c);
                for s in &t.stmts {
                    let StmtKind::Assign(l, AssignOp::Set, _) = &s.k else { continue };
                    let (l, f) = match &l.k { ExprKind::Field(o, f) => (&**o, Some(f)), _ => (l, None) };
                    if let ExprKind::Index(m, _) = &l.k {
                        let new = first_goes_in(&c, l, f);
                        if same_expr(&new, &c) {
                            continue;
                        }
                        // Only a look at its type.
                        let (calls, effects, errs, vars) = (self.calls.len(), self.effects.len(), self.errs.len(), self.vars.len());
                        let seen: Vec<usize> = self.flows.iter().map(|f| f.reads.len()).collect();
                        let map = is_place(m) && self.expr(m, None).is_ok_and(|h| matches!(self.types.get(h.ty), T::Map(..)));
                        self.calls.truncate(calls);
                        self.effects.truncate(effects);
                        self.errs.truncate(errs);
                        self.vars.truncate(vars);
                        self.flows.iter_mut().zip(seen).for_each(|(f, n)| f.reads.truncate(n));
                        if map {
                            c = std::borrow::Cow::Owned(new);
                        }
                    }
                }
                let c = self.cond(&c);
                let c = self.err(c);
                let t = self.block(t);
                let e = e.as_ref().map(|b| self.block(b)).unwrap_or_default();
                let c = c.ok_or(Diag::new("", sp, ""))?;
                put!(SK::If(c, t, e));
            }
            StmtKind::While(c, b) => {
                let c = self.cond(c);
                let c = self.err(c);
                self.loops += 1;
                let b = self.block(b);
                self.loops -= 1;
                let c = c.ok_or(Diag::new("", sp, ""))?;
                put!(SK::While(c, b));
            }
            StmtKind::For { flow, names, it, body } => {
                let k = self.for_stmt(*flow, names, it, sp, true, |me| me.block(body))?;
                put!(k);
            }
            StmtKind::Return(e) => {
                if !self.flows.is_empty() {
                    return Err(Diag::new("E032", sp, "a `flow` can't return: every iteration runs").note(None, "merge what you found into a variable, or use `for`"));
                }
                match e {
                    None if self.ret == VOID => put!(SK::Return(None)),
                    None => return Err(Diag::new("E025", sp, format!("this function returns {}", self.types.name(self.ret)))),
                    Some(e) if self.ret == VOID => {
                        return Err(Diag::new("E025", e.span, "this function has no return type").note(None, "write it after the parameters: `fn f() -> int`"));
                    }
                    Some(e) => {
                        let h = self.expr_as(e, self.ret)?;
                        put!(SK::Return(Some(h)));
                    }
                }
            }
            StmtKind::Break | StmtKind::Continue => {
                let br = matches!(s.k, StmtKind::Break);
                if self.loops == 0 {
                    if br && !self.flows.is_empty() {
                        return Err(Diag::new("E032", sp, "a `flow` can't stop early: its iterations run in parallel").note(None, "use `for` to stop at the first match, or merge the match with `min=`"));
                    }
                    if self.flows.is_empty() {
                        return Err(Diag::new("E032", sp, "this isn't inside a loop"));
                    }
                }
                put!(if br { SK::Break } else { SK::Continue });
            }
            StmtKind::Assert(e) => {
                let h = self.expr_as(e, BOOL)?;
                put!(SK::Assert(h));
            }
        }
        Ok(())
    }

    /// Checks a loop header, then the body with `body` (`stays`: a statement, whose names live on after it), and applies the rule for `flow`.
    fn for_stmt(&mut self, flow: bool, names: &[Name], it: &Expr, sp: Span, stays: bool, body: impl FnOnce(&mut Self) -> Vec<HS>) -> R<SK> {
        // The header is evaluated once, outside the loop.
        enum H {
            Range(HExpr, HExpr),
            Arr(HExpr, Ty),
            Map(HExpr, Ty, Ty),
            Src(Source),
        }
        // Python's ways to say it: `enumerate(xs)`, `range(a, b)`, `m.items()`.
        let plain = |e: &Expr, n: &str| matches!(&e.k, ExprKind::Name(x) if x == n);
        let other;
        let counted = matches!(&it.k, ExprKind::Call(f, a) if a.len() == 1 && plain(f, "enumerate"));
        let it = match &it.k {
            ExprKind::Call(f, a) if names.len() == 2 && a.len() == 1 && plain(f, "enumerate") && !self.fn_ids.contains_key("enumerate") => &a[0].e,
            ExprKind::Call(f, a) if matches!(a.len(), 1 | 2) && plain(f, "range") && !self.fn_ids.contains_key("range") => {
                let zero = Expr { k: ExprKind::Int(0), span: it.span };
                let (lo, hi) = if a.len() == 1 { (zero, a[0].e.clone()) } else { (a[0].e.clone(), a[1].e.clone()) };
                other = Expr { k: ExprKind::Range(Box::new(lo), Box::new(hi), false), span: it.span };
                &other
            }
            _ => it,
        };
        // `for v in m.values()` goes over the values themselves, not a copy of them.
        let mut keyless = false;
        let head = match &it.k {
            ExprKind::Method(o, n, a) if n.s == "values" && a.is_empty() && names.len() == 1 && !flow && is_place(o) && !pairs(o) && self.expr(o, None).is_ok_and(|h| matches!(self.types.get(h.ty), T::Map(..))) => {
                let h = self.expr(o, None)?;
                let T::Map(k, v) = self.types.get(h.ty) else { unreachable!() };
                keyless = true;
                H::Map(h, if self.is_tuple(k).is_some() { STR } else { k }, v)
            }
            ExprKind::Range(a, b, inc) => {
                let a = self.index(a, INT)?;
                let mut b = self.index(b, INT)?;
                if *inc {
                    let s = b.span;
                    b = HExpr { k: HK::Bin(BinOp::Add, Box::new(b), Box::new(HExpr { k: HK::Int(1), ty: INT, span: s })), ty: INT, span: s };
                }
                H::Range(a, b)
            }
            _ => {
                if let Some(s) = self.source(it)? {
                    H::Src(s)
                } else {
                    let h = self.expr(it, None)?;
                    match self.types.get(h.ty) {
                        T::Array(e) => H::Arr(h, e),
                        T::Map(k, v) if names.len() == 1 && pairs(it) => H::Map(h, k, v),
                        // One name goes over the keys.
                        T::Map(k, _) if names.len() == 1 => {
                            H::Arr(self.keys(h, k), k)
                        }
                        T::Map(..) if counted && names.len() == 2 => {
                            // Numbered keys, or numbered pairs for `m.items()`.
                            let list = Expr { k: ExprKind::Call(Box::new(Expr { k: ExprKind::Name("list".into()), span: it.span }), vec![Arg { name: None, mutable: None, e: it.clone() }]), span: it.span };
                            let h = self.expr(&list, None)?;
                            let T::Array(e) = self.types.get(h.ty) else { return Err(Diag::new("E022", it.span, "this can't be numbered")) };
                            H::Arr(h, e)
                        }
                        // `for month, place in totals` goes over keys that are pairs, as in Python.
                        T::Map(k, v) if !pairs(it) && self.is_tuple(k).is_some_and(|t| t.len() == names.len()) => {
                            if v != BOOL && names.len() == 2 {
                                return Err(Diag::new("E022", it.span, "this could go over the keys, which are pairs, or over keys and values")
                                    .fix("for keys and values", it.span, format!("{}.items()", self.text(it.span))).note(None, format!("for the keys alone: `{}.keys()`", self.text(it.span))));
                            }
                            H::Arr(self.keys(h, k), k)
                        }
                        T::Map(k, v) => H::Map(h, k, v),
                        T::Err => return Err(Diag::new("", it.span, "")),
                        T::Int => return Err(Diag::new("E022", it.span, "an int isn't something to loop over").fix("loop over a range", it.span, format!("0..{}", self.text(it.span)))),
                        T::Str => {
                            // Its characters.
                            let ks = self.types.array(STR);
                            H::Arr(HExpr { k: HK::B(Bi::StrChars, vec![h]), ty: ks, span: it.span }, STR)
                        }
                        _ => return Err(Diag::new("E022", it.span, format!("{} isn't something to loop over", self.types.name(h.ty)))),
                    }
                }
            }
        };
        // A list of lists comes apart too: each must have as many items as there are names.
        let lists = match &head {
            H::Arr(_, e) if names.len() > 1 && !counted => match self.types.get(*e) {
                T::Array(x) => Some(x),
                _ => None,
            },
            _ => None,
        };
        let apart = match &head {
            H::Arr(_, e) if names.len() > 1 && !counted => self.is_tuple(*e).filter(|t| t.len() == names.len()).or(lists.map(|x| vec![x; names.len()])),
            _ => None,
        };
        let pair = matches!(head, H::Map(..)) && names.len() == 1 && !keyless;
        let no_key = [Name { s: "(key)".into(), span: names[0].span }, names[0].clone()];
        let two_names = [names[0].clone(), Name { s: "the value".into(), span: names[0].span }];
        let whole = [Name { s: "the tuple".into(), span: names[0].span }];
        let parts = names;
        let names = if apart.is_some() { &whole[..] } else if pair { &two_names[..] } else if keyless { &no_key[..] } else { names };
        let want = match head {
            H::Range(..) => 1..=1,
            H::Map(..) => 2..=2,
            _ => 1..=2,
        };
        if !want.contains(&names.len()) {
            let s = names[0].span.to(names.last().unwrap().span);
            return Err(match head {
                H::Map(..) => Diag::new("E022", s, "a map gives a key and a value"),
                H::Range(..) => Diag::new("E022", s, "a range gives one value").fix("name one", s, names[0].s.clone()),
                _ => Diag::new("E022", s, "expected one name, or an index and a value"),
            });
        }
        if flow && matches!(head, H::Map(..)) {
            return Err(Diag::new("E032", it.span, "`flow` goes over ranges, arrays and files, not maps").fix("use `for`", Span { lo: sp.lo, hi: sp.lo + 4 }, "for"));
        }
        if flow {
            self.flows.push(FlowCtx { accs: vec![], reads: vec![], index: None, level: self.scopes.len(), opens: false, calls: vec![] });
        }
        let old_loops = self.loops;
        self.loops = if flow { 0 } else { old_loops + 1 };
        self.scopes.push(vec![]);
        let mut pushed = false;
        let two = names.len() == 2;
        let mut idx = None;
        let mut packed = None;
        let mut lets = vec![];
        // `n = 0` before `for n in ..`: it is the same `n`, which keeps its last value after the loop.
        let before: Vec<Option<VarId>> = parts.iter().map(|n| self.lookup(&n.s).filter(|v| self.vars[*v as usize].mutable && self.vars[*v as usize].depth == self.flows.len())).collect();
        let first_new = self.vars.len();
        if flow && stays {
            let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
            let rest = self.src[sp.hi as usize..].to_string();
            for n in parts.iter().filter(|n| n.s != "_" && self.lookup(&n.s).is_some_and(|v| self.vars[v as usize].name == n.s)).cloned().collect::<Vec<_>>() {
                let next = rest.match_indices(&n.s).find(|(i, _)| !word(rest[..*i].chars().next_back()) && !word(rest[i + n.s.len()..].chars().next()));
                // Read again before anything new goes in.
                if next.is_some_and(|(i, _)| !rest[i + n.s.len()..].trim_start().starts_with('=') && !rest[..i].trim_end().ends_with("for") && !rest[..i].trim_end().ends_with("flow")) {
                    let d = Diag::new("E030", n.span, format!("`{}` has no last value after a `flow`, whose iterations run in parallel", n.s)).note(None, "use `for`, or give the loop's variable another name");
                    self.errs.push(d);
                }
            }
        }
        let hit = match head {
            H::Range(a, b) => {
                let v = self.declare(&names[0], INT, false);
                idx = Some(v);
                It::Range(v, a, b)
            }
            H::Arr(h, e) => {
                if let Some(r) = root_var(&h) {
                    self.looping.push((r, it.span));
                    pushed = true;
                }
                let i = if two { Some(self.declare(&names[0], INT, false)) } else { None };
                idx = i;
                let v = self.declare(&names[two as usize], e, false);
                if let Some(ts) = &apart {
                    for (i, (n, t)) in parts.iter().zip(ts).enumerate() {
                        let x = self.declare(n, *t, false);
                        let whole = HExpr { k: HK::Var(v), ty: e, span: n.span };
                        let k = if lists.is_some() {
                            let int = |i: usize| HExpr { k: HK::Int(i as i64), ty: INT, span: n.span };
                            let all = HExpr { k: HK::B(Bi::Parts, vec![whole, int(parts.len())]), ty: e, span: n.span };
                            HK::Index(Box::new(all), Box::new(int(i)))
                        } else {
                            HK::Field(Box::new(whole), i)
                        };
                        lets.push(HS { k: SK::Let(x, HExpr { k, ty: *t, span: n.span }), span: n.span });
                    }
                }
                It::Arr(i, v, h)
            }
            H::Map(h, k, v) => {
                if let Some(r) = root_var(&h) {
                    self.looping.push((r, it.span));
                    pushed = true;
                }
                let k = if self.is_tuple(k).is_some() {
                    // The map holds it packed.
                    let raw = self.temp(STR, names[0].span);
                    let x = self.declare(&names[0], k, false);
                    let sp = names[0].span;
                    lets.push(HS { k: SK::Let(x, unpacked(HExpr { k: HK::Var(raw), ty: STR, span: sp }, k)), span: sp });
                    packed = Some(raw);
                    x
                } else {
                    self.declare(&names[0], k, false)
                };
                let vt = v;
                let v = self.declare(&names[1], v, false);
                if pair {
                    // `for kv in m.items()`: both in one.
                    let sp = names[0].span;
                    let kt = self.vars[k as usize].ty;
                    let t = self.anon(None, &[kt, vt], sp);
                    let x = self.declare(&names[0], t, false);
                    let part = |v, ty| HExpr { k: HK::Var(v), ty, span: sp };
                    lets.push(HS { k: SK::Let(x, HExpr { k: HK::Struct(vec![part(k, kt), part(v, vt)]), ty: t, span: sp }), span: sp });
                }
                It::Map(packed.unwrap_or(k), v, h)
            }
            H::Src(s) => {
                let i = if two { Some(self.declare(&names[0], INT, false)) } else { None };
                if flow && two {
                    let sp = names[0].span;
                    self.errs.push(Diag::new("E032", sp, "a `flow` over a file has no index, because chunks don't know how many records came before them").note(None, "to number the records, use `for` in place of `flow`; without the index this can stay a `flow`"));
                }
                let v = self.declare(&names[two as usize], s.rec, false);
                It::Src(i, v, s)
            }
        };
        if flow {
            self.flows.last_mut().unwrap().index = idx;
        }
        for (n, old) in parts.iter().zip(before) {
            let new = (first_new..self.vars.len()).rev().find(|v| self.vars[*v].name == n.s);
            let (Some(old), Some(new), false) = (old, new, flow || !stays || n.s == "_") else { continue };
            let (t, u) = (self.vars[old as usize].ty, self.vars[new].ty);
            if t != u {
                if t != ERR && u != ERR {
                    self.errs.push(Diag::new("E022", n.span, format!("`{}` holds {} before the loop, and here it would become {}", n.s, self.types.name(t), self.types.name(u))).note(None, "give the loop's variable another name"));
                }
                continue;
            }
            self.vars[new].name = "(next)".into();
            self.scopes.last_mut().unwrap().retain(|x| x.1 != new as VarId);
            let place = Place { root: old, proj: vec![], ty: t, span: n.span };
            lets.push(HS { k: SK::Assign(place, AssignOp::Set, HExpr { k: HK::Var(new as VarId), ty: t, span: n.span }), span: n.span });
        }
        let mut b = body(self);
        if flow {
            lets.append(&mut self.starts(self.scopes.len() - 1));
        }
        if !lets.is_empty() {
            lets.append(&mut b);
            b = lets;
        }
        self.scopes.pop();
        if pushed {
            self.looping.pop();
        }
        self.loops = old_loops;
        if !flow {
            return Ok(SK::For(hit, b));
        }
        let f = self.flows.pop().unwrap();
        for (v, s) in &f.reads {
            if let Some((_, m, at)) = f.accs.iter().find(|a| a.0 == *v) {
                let name = &self.vars[*v as usize].name;
                let mut d = Diag::new("E030", *s, format!("`{}` can't be read here, because this `flow` merges into it", name)).note(Some(*at), "the merge is here")
                    .note(None, "iterations run in parallel, so a half-merged value has no meaning; read it after the loop");
                if matches!(m, Merge::Max | Merge::Min) {
                    let o = if *m == Merge::Max { "max=" } else { "min=" };
                    d = d.note(None, format!("no `if` is needed around `{}`: it only keeps the better value", o));
                }
                self.errs.push(d);
                break;
            }
        }
        let mut caps: Vec<VarId> = f.reads.iter().map(|r| r.0).filter(|v| (self.vars[*v as usize].depth) <= self.flows.len()).collect();
        caps.sort();
        caps.dedup();
        // Loop variables of this flow have depth len+1, so only true outside variables remain.
        let accs = f.accs.into_iter().map(|a| (a.0, a.1)).collect();
        Ok(SK::Flow(Box::new(Flow { it: hit, body: b, accs, caps, opens: f.opens, calls: f.calls })))
    }

    fn source(&mut self, e: &Expr) -> R<Option<Source>> {
        let ExprKind::Call(f, a) = &e.k else { return Ok(None) };
        let ExprKind::Name(n) = &f.k else { return Ok(None) };
        if self.fn_ids.contains_key(n) {
            return Ok(None);
        }
        let k = match n.as_str() {
            "json" | "csv" | "lines" | "scan" | "blocks" => n.as_str(),
            _ => return Ok(None),
        };
        let usage = match k {
            "lines" => "lines(path)",
            "blocks" => "blocks(path, \"commit \")` with what a block's first line starts with, or a pattern such as `r\"\\d{4}-\"",
            "scan" => "scan(path, \"{ip} {} [{time}] {status:int}\")",
            "csv" => "csv(path, {name, n: int, price: float})` with the columns you need, or with `, skip: true` after them to pass over rows that don't fit",
            _ => "json(path, {name, n: int, user: {id: int}})` with the fields you need, or with `, skip: true` after them to pass over records that don't fit",
        };
        let (mut a, mut skip) = (&a[..], false);
        if let [rest @ .., Arg { name: Some(n), e: Expr { k: ExprKind::Bool(b), .. }, .. }] = a {
            if n.s == "skip" && matches!(k, "json" | "csv") {
                (a, skip) = (rest, *b);
            }
        }
        if a.len() != if k == "lines" { 1 } else { 2 } {
            return Err(Diag::new("E023", e.span, format!("usage: `{}`", usage)));
        }
        let path = Box::new(self.expr_as(&a[0].e, STR)?);
        let inflow = !self.flows.is_empty();
        self.effects.push((self.cur, 'r', e.span, Some(self.text(a[0].e.span).to_string()), inflow));
        self.flows.iter_mut().for_each(|f| f.opens = true);
        match k {
            "lines" => Ok(Some(Source { kind: SrcKind::Lines, path, rec: STR, skip: false })),
            "blocks" => {
                let ExprKind::Str(ps, raw) = &a[1].e.k else {
                    return Err(Diag::new("E023", a[1].e.span, "what a block starts with must be written out as a string").note(None, format!("usage: `{}`", usage)));
                };
                let text = match &ps[..] { [StrPieceX::Text(t)] => t, _ => raw };
                if text.is_empty() || text.contains('\n') {
                    return Err(Diag::new("E023", a[1].e.span, "a block starts with some text on its first line"));
                }
                let (h, _) = self.regex(&Expr { k: ExprKind::Str(vec![StrPieceX::Text(text.clone())], raw.clone()), span: a[1].e.span })?;
                let HK::Str(p) = h.k else { unreachable!() };
                Ok(Some(Source { kind: SrcKind::Blocks(p), path, rec: STR, skip: false }))
            }
            "scan" => {
                let ExprKind::Str(_, raw) = &a[1].e.k else {
                    return Err(Diag::new("E023", a[1].e.span, "the pattern must be written out as a string").note(None, format!("usage: `{}`", usage)));
                };
                let (parts, fields) = self.pattern(raw, a[1].e.span)?;
                let name = format!("scan({})", self.text(a[1].e.span));
                let id = self.struct_ids.get(&name).copied().unwrap_or(self.types.structs.len() as u32);
                if id as usize == self.types.structs.len() {
                    self.types.structs.push(StructDef { name: name.clone(), fields, span: a[1].e.span });
                    self.struct_ids.insert(name, id);
                }
                let rec = self.types.intern(T::Struct(id));
                Ok(Some(Source { kind: SrcKind::Scan(parts), path, rec, skip: true }))
            }
            _ => {
                let Some(t) = type_arg(&a[1].e) else {
                    return Err(Diag::new("E023", a[1].e.span, format!("name the record's struct: `{}`", usage)));
                };
                let t = self.ty(&t)?;
                let T::Struct(s) = self.types.get(t) else {
                    return Err(Diag::new("E022", a[1].e.span, "records are read into a struct").note(None, format!("usage: `{}`", usage)));
                };
                if k == "csv" {
                    let bad = self.types.structs[s as usize].fields.iter().find(|f| !matches!(f.ty, INT | FLOAT | BOOL | STR | ERR)).map(|f| f.span);
                    if let Some(b) = bad {
                        return Err(Diag::new("E022", b, "a CSV column can be int, float, bool or str"));
                    }
                } else if let Some(m) = self.no_json(t) {
                    return Err(Diag::new("E022", a[1].e.span, m));
                }
                Ok(Some(Source { kind: if k == "csv" { SrcKind::Csv } else { SrcKind::Json }, path, rec: t, skip }))
            }
        }
    }
    /// A pattern, with its number of groups. One that is written out is checked now.
    fn regex(&mut self, e: &Expr) -> R<(HExpr, usize)> {
        if let ExprKind::Str(ps, _) = &e.k {
            // `"\\d{4}"` without the `r`: the count isn't a value to put in.
            let count = |t: &str| t.bytes().any(|b| b.is_ascii_digit()) && t.bytes().all(|b| b.is_ascii_digit() || b == b',');
            let s: Option<String> = ps.iter().map(|p| match p {
                StrPieceX::Text(t) => Some(t.clone()),
                StrPieceX::Expr(x, _) => Some(self.text(x.span)).filter(|t| count(t)).map(|t| format!("{{{}}}", t)),
            }).collect();
            if let Some(s) = s {
                return match crate::rt::regex::Regex::new(&s) {
                    Ok(r) => Ok((HExpr { k: HK::Str(s), ty: STR, span: e.span }, r.names.len())),
                    Err(x) => {
                        let near: String = s[x.at.min(s.len())..].chars().take(20).collect();
                        Err(Diag::new("E022", e.span, format!("in this pattern, at `{}`: {}", near, x.what)))
                    }
                };
            }
        }
        Ok((self.expr_as(e, STR)?, 0))
    }
    fn no_json(&self, t: Ty) -> Option<String> {
        match self.types.get(t) {
            T::Map(k, v) => if k == STR { self.no_json(v) } else { Some(format!("a JSON object's keys are strings, so use `{{str: {}}}`", self.types.name(v))) },
            T::Array(e) => self.no_json(e),
            T::Struct(s) => self.types.structs[s as usize].fields.iter().find_map(|f| self.no_json(f.ty)),
            _ => None,
        }
    }
    fn pattern(&mut self, raw: &str, sp: Span) -> R<(Vec<PatPart>, Vec<FieldDef>)> {
        let mut parts = vec![];
        let mut fields: Vec<FieldDef> = vec![];
        let b: Vec<char> = raw.chars().collect();
        let mut i = 0;
        let mut text = String::new();
        while i < b.len() {
            match b[i] {
                '\\' if i + 1 < b.len() => {
                    text.push(match b[i + 1] { 't' => '\t', 'n' => '\n', c => c });
                    i += 2;
                }
                '{' if b.get(i + 1) == Some(&'{') => {
                    text.push('{');
                    i += 2;
                }
                '}' if b.get(i + 1) == Some(&'}') => {
                    text.push('}');
                    i += 2;
                }
                '{' => {
                    let e = b[i..].iter().position(|c| *c == '}').map(|x| x + i).ok_or_else(|| Diag::new("E002", sp, "this pattern has a `{` that is never closed"))?;
                    let h: String = b[i + 1..e].iter().collect();
                    if text.is_empty() && !parts.is_empty() {
                        return Err(Diag::new("E023", sp, "two fields in a row need some text between them to tell where the first ends"));
                    }
                    if !text.is_empty() {
                        parts.push(PatPart::Text(std::mem::take(&mut text)));
                    }
                    let (n, t) = h.split_once(':').map(|(a, b)| (a.trim(), b.trim())).unwrap_or((h.trim(), "str"));
                    let ty = match t {
                        "int" => INT,
                        "float" => FLOAT,
                        "str" => STR,
                        _ => return Err(Diag::new("E023", sp, format!("a pattern field can be int, float or str, not `{}`", t))),
                    };
                    if n.is_empty() || n == "_" {
                        parts.push(PatPart::Skip);
                    } else if fields.iter().any(|f| f.name == n) {
                        return Err(Diag::new("E023", sp, format!("the pattern names `{}` twice", n)));
                    } else {
                        parts.push(PatPart::Field(fields.len()));
                        fields.push(FieldDef { name: n.to_string(), ty, default: None, span: sp });
                    }
                    i = e + 1;
                }
                c => {
                    text.push(c);
                    i += 1;
                }
            }
        }
        if !text.is_empty() {
            parts.push(PatPart::Text(text));
        }
        if fields.is_empty() {
            return Err(Diag::new("E023", sp, "this pattern has no named fields").note(None, "example: \"{ip} {} [{time}] {status:int}\""));
        }
        Ok((parts, fields))
    }

    // ---- methods that change something ----

    fn method_stmt(&mut self, o: &Expr, n: &Name, a: &[Arg], sp: Span) -> R<Option<SK>> {
        let name = match n.s.as_str() {
            "append" if a.len() == 1 && is_place(o) => "push",
            "append" | "add" | "push_back" | "insert" if is_place(o) => {
                let p = self.place(o)?;
                match self.types.get(p.ty) {
                    T::Array(_) if n.s != "insert" => return Err(Diag::new("E024", n.span, format!("arrays have no `{}`", n.s)).fix("use `push`", n.span, "push")),
                    T::Map(..) if a.len() == 2 => {
                        return Err(Diag::new("E024", n.span, format!("maps have no `{}`", n.s)).fix("assign to the key", sp, format!("{}[{}] = {}", self.text(o.span), self.text(a[0].e.span), self.text(a[1].e.span))))
                    }
                    T::Array(_) => "insert",
                    _ => return Ok(None),
                }
            }
            "insert" | "extend" | "push" | "sort" | "reverse" | "clear" | "remove" | "remove at" => n.s.as_str(),
            _ => return Ok(None),
        };
        if !is_place(o) {
            return Err(Diag::new("E026", o.span, format!("`{}` changes its value, so it needs a variable", name)));
        }
        let p = match self.mut_place(o) {
            Err(d) if d.code.is_empty() => {
                for x in a.iter().filter(|_| name == "push") {
                    self.expr(&x.e, None)?;
                }
                return Err(d);
            }
            p => p?,
        };
        // Whatever the method, it changes what `o` holds. Sorting changes only the order, which matters if the
        // first one is looked at again.
        if name == "sort" { &mut self.sorted } else { &mut self.changed }.entry(p.root).or_default().push(o.span);
        let t = self.types.get(p.ty);
        if name != "push" && self.vars[p.root as usize].depth < self.flows.len() {
            return Err(Diag::new("E030", sp, format!("a `flow` can't `{}` an outside variable", name)).note(None, "do it after the loop"));
        }
        let count = |me: &Self, k: usize| if a.len() == k { Ok(()) } else { Err(Diag::new("E023", sp, format!("`{}` takes {} argument{}, not {}", name, k, if k == 1 { "" } else { "s" }, a.len())).note(None, me.text(sp).to_string())) };
        Ok(Some(match (name, t) {
            ("push", T::Array(e)) => {
                count(self, 1)?;
                let v = self.expr_as(&a[0].e, e)?;
                self.merge(&p, Merge::Push, sp)?;
                SK::Push(p, v)
            }
            ("sort", T::Array(e)) => {
                let (v, keys, flip) = self.sort_keys(a, e, sp)?;
                if flip {
                    let s = |k| HS { k, span: sp };
                    let yes = HExpr { k: HK::Bool(true), ty: BOOL, span: sp };
                    return Ok(Some(SK::If(yes, vec![s(SK::Reverse(p.clone())), s(SK::Sort(p.clone(), v, keys)), s(SK::Reverse(p))], vec![])));
                }
                SK::Sort(p, v, keys)
            }
            ("reverse", T::Array(_)) => {
                count(self, 0)?;
                SK::Reverse(p)
            }
            ("clear", T::Array(_) | T::Map(..)) => {
                count(self, 0)?;
                SK::Clear(p)
            }
            ("remove" | "remove at", T::Map(k, _)) => {
                count(self, 1)?;
                let k = self.key(&a[0].e, k)?;
                SK::Remove(p, k)
            }
            ("remove", T::Array(e)) => {
                // As in Python: the first one that equals it. `del xs[i]` goes by place.
                count(self, 1)?;
                let x = self.expr_as(&a[0].e, e)?;
                self.scalar_eq(e, sp)?;
                let whole = self.expr(o, None)?;
                SK::Remove(p, HExpr { k: HK::B(Bi::ArrIndexOf, vec![whole, x]), ty: INT, span: sp })
            }
            ("insert", T::Array(e)) => {
                count(self, 2)?;
                let i = self.index(&a[0].e, INT)?;
                let x = self.expr_as(&a[1].e, e)?;
                {
                    let whole = self.expr(o, None)?;
                    self.insert(p, whole, i, x, sp)
                }
            }
            ("extend", T::Array(_)) => {
                count(self, 1)?;
                return self.extend(p, &a[0].e, sp).map(Some);
            }
            ("remove at", T::Array(_)) => {
                count(self, 1)?;
                let k = self.expr_as(&a[0].e, INT)?;
                SK::Remove(p, k)
            }
            (_, T::Err) => return Err(Diag::new("", sp, "")),
            _ => return Err(Diag::new("E024", n.span, format!("{} has no `{}`", self.types.name(p.ty), name))),
        }))
    }
    /// All of `e` goes to the end of `p`.
    fn extend(&mut self, p: Place, e: &Expr, sp: Span) -> R<SK> {
        let T::Array(t) = self.types.get(p.ty) else { unreachable!() };
        let list = |e: &Expr| Expr { k: ExprKind::Call(Box::new(Expr { k: ExprKind::Name("list".into()), span: e.span }), vec![Arg { name: None, mutable: None, e: e.clone() }]), span: e.span };
        let h = match &e.k {
            ExprKind::Array(_) => self.expr_as(e, p.ty)?,
            _ => {
                let h = self.expr(e, Some(p.ty))?;
                if matches!(self.types.get(h.ty), T::Map(..)) { self.expr(&list(e), None)? } else { h }
            }
        };
        let h = self.want(h, p.ty)?;
        self.merge(&p, Merge::Push, sp)?;
        let (all, x) = (self.temp(p.ty, sp), self.temp(t, sp));
        let mk = |k, ty| HExpr { k, ty, span: sp };
        let push = HS { k: SK::Push(p.clone(), mk(HK::Var(x), t)), span: sp };
        let each = HS { k: SK::For(It::Arr(None, x, mk(HK::Var(all), p.ty)), vec![push]), span: sp };
        let yes = mk(HK::Bool(true), BOOL);
        Ok(SK::If(yes, vec![HS { k: SK::Let(all, h), span: sp }, each], vec![]))
    }
    /// `xs.insert(i, x)`: put at the end, then moved down one by one.
    fn insert(&mut self, p: Place, load: HExpr, i: HExpr, x: HExpr, sp: Span) -> SK {
        let raw = self.temp(INT, sp);
        let given = SK::Let(raw, i);
        let i = HExpr { k: HK::Var(raw), ty: INT, span: sp };
        let (at, new, to) = (self.temp(INT, sp), self.temp(INT, sp), self.temp(x.ty, sp));
        let mk = |k, ty| HExpr { k, ty, span: sp };
        let s = |k| HS { k, span: sp };
        let var = |v, ty| mk(HK::Var(v), ty);
        let bin = |op, a, b, ty| mk(HK::Bin(op, Box::new(a), Box::new(b)), ty);
        let elem = |i: HExpr| Place { proj: p.proj.iter().cloned().chain([Proj::Index(i)]).collect(), ty: x.ty, ..p.clone() };
        let int = |v| var(v, INT);
        let one = || mk(HK::Int(1), INT);
        let len = mk(HK::B(Bi::Len, vec![load.clone()]), INT);
        let clamp = |a, b, how| mk(HK::B(how, vec![a, b]), INT);
        let down = vec![
            s(SK::Assign(elem(int(new)), AssignOp::Set, mk(HK::Index(Box::new(load.clone()), Box::new(bin(BinOp::Sub, int(new), one(), INT))), x.ty))),
            s(SK::Assign(Place { root: new, proj: vec![], ty: INT, span: sp }, AssignOp::Sub, one())),
        ];
        // From the end, and no further than either end, as in Python.
        let from = mk(HK::If(Box::new(bin(BinOp::Lt, i.clone(), mk(HK::Int(0), INT), BOOL)), Box::new(bin(BinOp::Add, i.clone(), len.clone(), INT)), Box::new(i)), INT);
        let ty = x.ty;
        let put = elem(int(at));
        SK::If(mk(HK::Bool(true), BOOL), vec![
            s(given),
            s(SK::Let(to, x)),
            s(SK::Let(at, clamp(clamp(from, len.clone(), Bi::Min), mk(HK::Int(0), INT), Bi::Max))),
            s(SK::Let(new, len)),
            s(SK::Push(p.clone(), var(to, ty))),
            s(SK::While(bin(BinOp::Gt, int(new), int(at), BOOL), down)),
            s(SK::Assign(put, AssignOp::Set, var(to, ty))),
        ], vec![])
    }
    /// `{name: k, n: 3}`
    fn record(&mut self, v: &[(Expr, &Expr)], sp: Span) -> R<HExpr> {
        let names: Vec<Name> = v.iter().map(|x| field_name(&x.0).unwrap()).collect();
        let mut out = vec![];
        for (_, x) in v {
            out.push(self.expr(x, None)?);
        }
        let ts: Vec<Ty> = out.iter().map(|x| x.ty).collect();
        if ts.contains(&VOID) || ts.contains(&ERR) {
            return Err(Diag::new("", sp, ""));
        }
        let t = self.anon(Some(&names), &ts, sp);
        Ok(HExpr { k: HK::Struct(out), ty: t, span: sp })
    }
    fn sort_keys(&mut self, a: &[Arg], e: Ty, sp: Span) -> R<(VarId, Vec<HExpr>, bool)> {
        self.scopes.push(vec![]);
        let it = self.declare(&Name { s: "it".into(), span: sp }, e, false);
        let mut keys = vec![];
        let mut flip = false;
        let mut fail = None;
        let named = |x: &Arg, s: &str| x.name.as_ref().is_some_and(|n| n.s == s);
        let back = a.last().is_some_and(|x| named(x, "reverse") && matches!(x.e.k, ExprKind::Bool(true)));
        let a = if a.last().is_some_and(|x| named(x, "reverse") && matches!(x.e.k, ExprKind::Bool(_))) { &a[..a.len() - 1] } else { a };
        for (i, x) in a.iter().enumerate() {
            if i == 0 && !named(x, "by") {
                fail = Some(Diag::new("E023", x.e.span, "say what to sort by with `by:` and `it`").note(None, "example: `rows.sort(by: -it.count, it.name)`"));
                break;
            }
            match self.expr(&x.e, None) {
                Ok(h) if self.is_key(h.ty) => keys.extend(self.parts(h)),
                Ok(h) => fail = Some(Diag::new("E022", x.e.span, format!("{} has no order; sort by an int, float, bool or str", self.types.name(h.ty)))),
                Err(d) => fail = Some(d),
            }
        }
        self.scopes.pop();
        if let Some(d) = fail {
            return Err(d);
        }
        if back {
            if keys.is_empty() && matches!(e, INT | FLOAT) {
                keys.push(HExpr { k: HK::Var(it), ty: e, span: sp });
            }
            // The other way round, and equal ones still in the order they came: turned over before and after.
            flip = keys.is_empty() || keys.iter().any(|k| !matches!(k.ty, INT | FLOAT));
        }
        if back && !flip {
            keys = keys.into_iter().map(|k| HExpr { ty: k.ty, span: k.span, k: HK::Neg(Box::new(k)) }).collect();
        }
        if let (true, Some(ts)) = (keys.is_empty(), self.is_tuple(e)) {
            // By the first part, then the second, and so on.
            if let Some(t) = ts.iter().find(|t| !self.is_key(**t)) {
                return Err(Diag::new("E022", sp, format!("{} has no order; say what to sort by, as in `by: it[0]`", self.types.name(*t))));
            }
            keys = self.parts(HExpr { k: HK::Var(it), ty: e, span: sp });
        }
        if keys.is_empty() && !matches!(e, INT | FLOAT | STR | BOOL) {
            return Err(Diag::new("E023", sp, format!("{} has no order of its own; say what to sort by", self.types.name(e))).note(None, "example: `rows.sort(by: -it.count, it.name)`"));
        }
        Ok((it, keys, flip))
    }

    /// `m.sorted(by: -it.n)`, `m.top(5)` and `m.first(5)` give a map: its entries keep that order.
    /// `it` is the value and `key` the key, which also decides between equal ones.
    fn map_sorted(&mut self, h: HExpr, k: Ty, v: Ty, m: &str, a: &[Arg], sp: Span) -> R<HExpr> {
        let t = h.ty;
        let ks = self.types.array(k);
        let stable = std::mem::take(&mut self.stable);
        let count = if m == "sorted" || m == "most_common" && a.is_empty() { None } else { Some(self.args(m, a, &[INT], sp)?.remove(0)) };
        if matches!(m, "top" | "most_common") && !matches!(v, INT | FLOAT) {
            return Err(Diag::new("E022", sp, format!("`top` puts the biggest numbers first, and these values are {}", self.types.name(v))).note(None, "say what to go by: `m.sorted(by: -it.count).first(5)`"));
        }
        let ex = |k, ty| HExpr { k, ty, span: sp };
        let at = |r, ty| Place { root: r, proj: vec![], ty, span: sp };
        let (src, keys, out) = (self.temp(t, sp), self.temp(ks, sp), self.temp(t, sp));
        let name = |s: &str| Name { s: s.into(), span: sp };
        self.scopes.push(vec![]);
        let key = self.declare(&name("key"), k, false);
        let it = self.declare(&name("it"), v, false);
        let value = ex(HK::MapGet(Box::new(ex(HK::Var(src), t)), Box::new(self.pack(ex(HK::Var(key), k)))), v);
        let mut by = vec![];
        let mut fail = None;
        let last = a.last().filter(|x| m == "sorted" && x.name.as_ref().is_some_and(|n| n.s == "reverse"));
        let back = last.is_some_and(|x| matches!(x.e.k, ExprKind::Bool(true)));
        let a = if last.is_some() { &a[..a.len() - 1] } else { a };
        for (i, x) in a.iter().enumerate().filter(|_| m == "sorted") {
            if i == 0 && x.name.as_ref().map(|n| n.s.as_str()) != Some("by") {
                fail = Some(Diag::new("E023", x.e.span, "say what to sort by with `by:`; `it` is the value and `key` the key").note(None, "example: `m.sorted(by: -it.count, key)`"));
                break;
            }
            match self.expr(&x.e, None) {
                Ok(mut h) if self.is_key(h.ty) => {
                    if !put_for(&mut h, it, &value) {
                        fail = Some(Diag::new("E022", x.e.span, "this is too much for a sort key; put it in the map first"));
                    }
                    by.extend(self.parts(h))
                }
                Ok(h) => fail = Some(Diag::new("E022", x.e.span, format!("{} has no order; sort by an int, float, bool or str", self.types.name(h.ty)))),
                Err(d) => fail = Some(d),
            }
        }
        self.scopes.pop();
        if let Some(d) = fail {
            return Err(d);
        }
        let mut flip = false;
        if back {
            flip = by.is_empty() || by.iter().any(|k| !matches!(k.ty, INT | FLOAT));
        }
        if back && !flip {
            by = by.into_iter().map(|k| HExpr { ty: k.ty, span: k.span, k: HK::Neg(Box::new(k)) }).collect();
        }
        if matches!(m, "top" | "most_common") {
            by.push(ex(HK::Neg(Box::new(value.clone())), v));
        }
        // As in Python, `most_common` and `sorted` leave equal ones in the order they came.
        if m != "most_common" && !(stable && !by.is_empty()) {
            by.extend(self.parts(ex(HK::Var(key), k)));
        }
        let mut s = vec![SK::Let(src, h), SK::Let(keys, self.keys(ex(HK::Var(src), t), k))];
        if m != "first" {
            if flip {
                s.push(SK::Reverse(at(keys, ks)));
            }
            s.push(SK::Sort(at(keys, ks), key, by));
            if flip {
                s.push(SK::Reverse(at(keys, ks)));
            }
        }
        s.push(SK::Let(out, ex(HK::Map(vec![]), t)));
        let mut list = ex(HK::Var(keys), ks);
        if let Some(n) = count {
            list = ex(HK::B(Bi::ArrFirst, vec![list, n]), ks);
        }
        let each = self.temp(k, sp);
        let to = self.pack(ex(HK::Var(each), k));
        let val = ex(HK::MapGet(Box::new(ex(HK::Var(src), t)), Box::new(to.clone())), v);
        let place = Place { root: out, proj: vec![Proj::Key(to)], ty: v, span: sp };
        s.push(SK::For(It::Arr(None, each, list), vec![HS { k: SK::Assign(place, AssignOp::Set, val), span: sp }]));
        Ok(ex(HK::Block(s.into_iter().map(|k| HS { k, span: sp }).collect(), Box::new(ex(HK::Var(out), t))), t))
    }

    // ---- expressions ----

    pub fn expr(&mut self, e: &Expr, want: Option<Ty>) -> R<HExpr> {
        let cut = std::mem::take(&mut self.cut);
        let sp = e.span;
        let mk = |k, ty| Ok(HExpr { k, ty, span: sp });
        match &e.k {
            ExprKind::Int(i) => {
                if want == Some(FLOAT) {
                    mk(HK::Float(*i as f64), FLOAT)
                } else {
                    mk(HK::Int(*i), INT)
                }
            }
            ExprKind::Float(f) => mk(HK::Float(*f), FLOAT),
            ExprKind::Bool(b) => mk(HK::Bool(*b), BOOL),
            ExprKind::Str(parts, _) => {
                if let [StrPieceX::Text(t)] = &parts[..] {
                    return mk(HK::Str(t.clone()), STR);
                }
                let mut out = vec![];
                for p in parts {
                    match p {
                        StrPieceX::Text(t) => out.push(Piece::Text(t.clone())),
                        StrPieceX::Expr(x, dec) => {
                            if let ExprKind::Name(n) = &x.k {
                                if let Some(t) = n.strip_prefix('\0') {
                                    return Err(Diag::new("E010", x.span, format!("`{}` isn't a valid expression", t)).note(None, "formats are `{x:.2}`, `{n:>6}`, `{n:02}`, `{s:*^9}`, `{x:+.1}`, `{name:<20}` and `{x:>8.2}`; for a plain brace write `{{` or `}}`"));
                                }
                            }
                            let mut h = self.expr(x, None)?;
                            if h.ty == VOID {
                                return Err(Diag::new("E022", x.span, "this has no value"));
                            }
                            if dec.is_some_and(|f| f.dec.is_some()) && h.ty == INT {
                                h = to_float(h);
                            }
                            if dec.is_some_and(|f| f.dec.is_some()) && !matches!(h.ty, FLOAT | STR) {
                                return Err(Diag::new("E022", x.span, format!("`.n` rounds a float, and this is {}", self.types.name(h.ty))));
                            }
                            if let Some(f) = dec {
                                if f.percent || f.comma && h.ty != INT && h.ty != FLOAT {
                                    if !matches!(h.ty, INT | FLOAT) {
                                        return Err(Diag::new("E022", x.span, format!("this format is for numbers, and this is {}", self.types.name(h.ty))));
                                    }
                                    let (ty, span) = (FLOAT, h.span);
                                    h = HExpr { k: HK::Bin(BinOp::Mul, Box::new(to_float(h)), Box::new(HExpr { k: HK::Float(100.0), ty, span })), ty, span };
                                }
                                if let (STR, Some(n)) = (h.ty, f.dec) {
                                    // At most so many characters.
                                    let span = h.span;
                                    h = HExpr { k: HK::B(Bi::StrFirst, vec![h, HExpr { k: HK::Int(n as i64), ty: INT, span }]), ty: STR, span };
                                }
                            }
                            self.shown(h.ty, x.span)?;
                            out.push(Piece::Val(h, *dec));
                        }
                    }
                }
                mk(HK::Interp(out), STR)
            }
            ExprKind::Name(n) => {
                if let Some(v) = self.lookup(n) {
                    self.read_var(v, sp);
                    let t = self.vars[v as usize].ty;
                    if t == ERR {
                        // `total(xs)` says what `xs` holds, if nothing else does.
                        if let Some(t) = want {
                            self.told(v, t);
                        }
                        return Err(Diag::new("", sp, ""));
                    }
                    return mk(HK::Var(v), t);
                }
                if let Some(c) = self.consts.get(n).cloned() {
                    let mut h = self.expr(&c, want)?;
                    h.span = sp;
                    return Ok(h);
                }
                match n.as_str() {
                    "pi" | "PI" => return mk(HK::Float(std::f64::consts::PI), FLOAT),
                    "inf" => return mk(HK::Float(f64::INFINITY), FLOAT),
                    "int_max" => return mk(HK::Int(i64::MAX), INT),
                    "int_min" => return mk(HK::Int(i64::MIN), INT),
                    _ => {}
                }
                Err(self.unknown(n, sp))
            }
            ExprKind::Neg(a) => {
                let a = self.expr(a, want)?;
                if !matches!(a.ty, INT | FLOAT) {
                    return Err(self.op_err(sp, "-", a.ty));
                }
                let t = a.ty;
                mk(HK::Neg(Box::new(a)), t)
            }
            ExprKind::Not(a) => {
                let a = self.cond(a)?;
                mk(HK::Not(Box::new(a)), BOOL)
            }
            ExprKind::Bin(op, a, b) => self.bin(*op, a, b, want, sp, cut),
            ExprKind::Type(_) => Err(Diag::new("E022", sp, "this is a type, and a value is needed here")),
            ExprKind::Range(..) => Err(Diag::new("E022", sp, "a range can only be looped over or used in a slice")),
            ExprKind::Field(a, f) => {
                let h = self.expr(a, None)?;
                let (i, t) = self.field(h.ty, f)?;
                let never = self.never(h.ty, i);
                let h = HExpr { k: HK::Field(Box::new(h), i), ty: t, span: sp };
                match never {
                    // What `min=` starts from isn't a value to go on with.
                    Some(n) => {
                        let what = format!("nothing has reached `{}` here with `{}=`; `.get(\"{}\", 0)` on the record gives another value then", f.s, if matches!(n.k, HK::Int(i64::MAX)) || matches!(n.k, HK::Float(x) if x > 0.0) { "min" } else { "max" }, f.s);
                        mk(HK::B(Bi::WasSet, vec![h, n, HExpr { k: HK::Str(what), ty: STR, span: sp }]), t)
                    }
                    None => Ok(h),
                }
            }
            ExprKind::Index(a, i) if pairs(a) => {
                let name = |s: &str| Name { s: s.into(), span: a.span };
                let list = ExprKind::Comp(Box::new(Expr { k: ExprKind::Name("x".into()), span: a.span }), vec![name("x")], a.clone(), None);
                self.expr(&Expr { k: ExprKind::Index(Box::new(Expr { k: list, span: a.span }), i.clone()), span: sp }, want)
            }
            ExprKind::Index(a, i) => {
                let h = self.expr(a, None)?;
                match self.types.get(h.ty) {
                    T::Struct(_) if self.is_tuple(h.ty).is_some() => {
                        let ts = self.is_tuple(h.ty).unwrap();
                        let ExprKind::Int(n) = i.k else { return Err(Diag::new("E022", i.span, "write out which part of the tuple, as in `t[0]`")) };
                        let k = if n < 0 { n + ts.len() as i64 } else { n } as usize;
                        if k >= ts.len() {
                            return Err(Diag::new("E022", i.span, format!("this tuple has {} parts", ts.len())));
                        }
                        mk(HK::Field(Box::new(h), k), ts[k])
                    }
                    T::Array(t) => {
                        let mut s = vec![];
                        let h = if from_the_end(i) { self.twice(h, &mut s) } else { h };
                        let i = match self.from_end(&h, i)? { Some(i) => i, None => self.index(i, INT)? };
                        Ok(block(s, HExpr { k: HK::Index(Box::new(h), Box::new(i)), ty: t, span: sp }))
                    }
                    T::Map(k, v) => {
                        let i = self.key(i, k)?;
                        mk(HK::MapGet(Box::new(h), Box::new(i)), v)
                    }
                    // `r["name"]` is `r.name`.
                    T::Struct(_) if self.is_tuple(h.ty).is_none() && field_name(i).is_some_and(|_| matches!(i.k, ExprKind::Str(..))) => {
                        let (f, t) = self.field(h.ty, &field_name(i).unwrap())?;
                        mk(HK::Field(Box::new(h), f), t)
                    }
                    T::Str => {
                        let i = self.index(i, INT)?;
                        mk(HK::B(Bi::StrChar, vec![h, i]), STR)
                    }
                    T::Err => Err(Diag::new("", sp, "")),
                    _ => Err(Diag::new("E022", sp, format!("{} can't be indexed", self.types.name(h.ty)))),
                }
            }
            ExprKind::Slice(a, lo, hi) => {
                let h = self.expr(a, None)?;
                if let (T::Map(k, v), None, Some(n)) = (self.types.get(h.ty), lo, hi) {
                    let n = [Arg { name: None, mutable: None, e: (**n).clone() }];
                    return self.map_sorted(h, k, v, "first", &n, sp);
                }
                if !matches!(self.types.get(h.ty), T::Array(_) | T::Str) {
                    return Err(Diag::new("E022", sp, format!("{} can't be sliced", self.types.name(h.ty))));
                }
                let mut s = vec![];
                let h = if [lo, hi].into_iter().flatten().any(|x| from_the_end(x)) { self.twice(h, &mut s) } else { h };
                let mut end = |x: &Option<Box<Expr>>| -> R<Option<Box<HExpr>>> {
                    let Some(x) = x else { return Ok(None) };
                    let v = match self.from_end(&h, x)? {
                        // Fewer elements than that: from the first one.
                        Some(v) if h.ty != STR => HExpr { k: HK::B(Bi::Max, vec![v, HExpr { k: HK::Int(0), ty: INT, span: sp }]), ty: INT, span: sp },
                        Some(v) => v,
                        None => self.index(x, INT)?,
                    };
                    Ok(Some(Box::new(v)))
                };
                let (lo, hi) = (end(lo)?, end(hi)?);
                let t = h.ty;
                Ok(block(s, HExpr { k: HK::Slice(Box::new(h), lo, hi), ty: t, span: sp }))
            }
            ExprKind::Tuple(v) => {
                let to = want.and_then(|t| self.is_tuple(t)).filter(|t| t.len() == v.len());
                let mut out = vec![];
                for (i, x) in v.iter().enumerate() {
                    out.push(match &to {
                        Some(t) => self.expr_as(x, t[i])?,
                        None => self.expr(x, None)?,
                    });
                }
                let ts: Vec<Ty> = out.iter().map(|x| x.ty).collect();
                if ts.contains(&VOID) || ts.contains(&ERR) {
                    return Err(Diag::new("", sp, ""));
                }
                let t = self.anon(None, &ts, sp);
                mk(HK::Struct(out), t)
            }
            ExprKind::Struct(n, fs) => {
                let Some(&s) = self.struct_ids.get(&n.s) else {
                    let d = Diag::new("E020", n.span, format!("there is no struct `{}`", n.s));
                    return Err(match closest(&n.s, self.struct_ids.keys().map(|s| s.as_str())) { Some(c) => d.fix(format!("use `{}`", c), n.span, c), None => d });
                };
                let t = self.types.intern(T::Struct(s));
                let defs: Vec<(String, Ty, Option<HExpr>)> = self.types.structs[s as usize].fields.iter().map(|f| (f.name.clone(), f.ty, f.default.clone())).collect();
                let mut vals: Vec<Option<HExpr>> = vec![None; defs.len()];
                for (f, x) in fs {
                    let (i, ft) = self.field(t, f)?;
                    if vals[i].is_some() {
                        return Err(Diag::new("E021", f.span, format!("`{}` is given twice", f.s)));
                    }
                    vals[i] = Some(self.expr_as(x, ft)?);
                }
                let mut missing = vec![];
                let mut out = vec![];
                for (v, d) in vals.into_iter().zip(defs) {
                    match v.or(d.2) {
                        Some(v) => out.push(v),
                        None => missing.push(d.0),
                    }
                }
                if !missing.is_empty() {
                    let at = Span { lo: sp.hi - 1, hi: sp.hi - 1 };
                    let zero = missing.iter().map(|m| format!("{}: 0", m)).collect::<Vec<_>>().join(", ");
                    let sep = if fs.is_empty() || self.text(Span { lo: sp.lo, hi: sp.hi - 1 }).trim_end().ends_with(',') { "" } else { ", " };
                    return Err(Diag::new("E023", sp, format!("`{}` also needs {}", n.s, missing.iter().map(|m| format!("`{}`", m)).collect::<Vec<_>>().join(", "))).fix("add the missing fields (check the values)", at, format!("{}{} ", sep, zero)));
                }
                mk(HK::Struct(out), t)
            }
            ExprKind::Array(v) => {
                let et = match want.map(|t| self.types.get(t)) {
                    Some(T::Array(e)) => Some(e),
                    _ => None,
                };
                if v.is_empty() {
                    return match et {
                        Some(e) => {
                            let t = self.types.array(e);
                            mk(HK::Array(vec![]), t)
                        }
                        None => Err(Diag::new("E022", sp, "the type of this empty array isn't known").note(None, "write it: `var xs: [int] = []`")),
                    };
                }
                let first = self.expr(&v[0], et)?;
                let t = et.unwrap_or(if first.ty == INT && v[1..].iter().any(|x| matches!(x.k, ExprKind::Float(_)) || !matches!(x.k, ExprKind::Int(_)) && self.expr(x, None).is_ok_and(|h| h.ty == FLOAT)) { FLOAT } else { first.ty });
                let mut out = vec![];
                for (i, x) in v.iter().enumerate() {
                    if i == 0 && first.ty == t {
                        out.push(first.clone());
                    } else {
                        let h = self.expr(x, Some(t))?;
                        if et.is_none() && t != ERR && h.ty != ERR && h.ty != t && (h.ty, t) != (INT, FLOAT) {
                            return Err(Diag::new("E022", x.span, format!("an array holds one type, and these are {} and {}", self.types.name(t), self.types.name(h.ty))).note(None, "keep different things together in a record: `{name: r.name, ms: r.ms}`"));
                        }
                        out.push(self.want(h, t)?);
                    }
                }
                let at = self.types.array(t);
                mk(HK::Array(out), at)
            }
            ExprKind::Fill(x, n) => {
                let et = match want.map(|t| self.types.get(t)) {
                    Some(T::Array(e)) => Some(e),
                    _ => None,
                };
                let x = self.expr(x, et)?;
                let x = match et { Some(t) => self.want(x, t)?, None => x };
                let n = self.expr_as(n, INT)?;
                let t = self.types.array(x.ty);
                mk(HK::Fill(Box::new(x), Box::new(n)), t)
            }
            // `{}` for a record: its defaults, and zero or empty where there is none.
            ExprKind::Map(v) if v.is_empty() && matches!(want.map(|t| self.types.get(t)), Some(T::Struct(_))) => Ok(self.blank(want.unwrap(), sp)),
            ExprKind::Map(v) if !v.is_empty() && matches!(want.map(|t| self.types.get(t)), Some(T::Struct(_))) && v.iter().all(|x| field_name(&x.0).is_some()) => {
                // Where a struct is wanted, `{a: 1}` is one.
                let s = Name { s: self.types.name(want.unwrap()), span: Span { lo: sp.lo, hi: sp.lo + 1 } };
                let f = v.iter().map(|(k, x)| (field_name(k).unwrap(), x.clone())).collect();
                self.expr(&Expr { k: ExprKind::Struct(s, f), span: sp }, want)
            }
            // `{name: k, n: 3}` with a name that isn't a variable is a record, and so is `{name: name, n: n}`:
            // a map from each value to itself would have no use.
            ExprKind::Map(v) if want.is_none_or(|t| t == ERR) && !v.is_empty() && v.iter().all(|x| matches!(x.0.k, ExprKind::Name(_)))
                && (v.iter().any(|x| matches!(&x.0.k, ExprKind::Name(n) if self.lookup(n).is_none() && !self.consts.contains_key(n))) || v.iter().all(|x| same_expr(&x.0, &x.1))) => {
                let v: Vec<_> = v.iter().map(|x| (x.0.clone(), &x.1)).collect();
                self.record(&v, sp)
            }
            // `{"name": "a", "n": 3}` is a record too, if one type doesn't do for all its values.
            ExprKind::Map(v) if want.is_none() && v.len() > 1 && v.iter().all(|x| matches!(x.0.k, ExprKind::Str(..)) && field_name(&x.0).is_some()) && {
                let mut ts = v.iter().map(|x| self.expr(&x.1, None).map_or(ERR, |h| h.ty)).collect::<Vec<_>>();
                ts.dedup();
                ts.len() > 1 && !ts.contains(&ERR) && ts.iter().any(|t| !matches!(*t, INT | FLOAT))
            } => {
                let named = v.iter().map(|(k, x)| (Expr { k: ExprKind::Name(format!("{}", field_name(k).unwrap().s)), span: k.span }, x)).collect::<Vec<_>>();
                self.record(&named, sp)
            }
            ExprKind::Map(v) => {
                let kv = match want.map(|t| self.types.get(t)) {
                    Some(T::Map(k, v)) => Some((k, v)),
                    _ => None,
                };
                if v.is_empty() {
                    return match kv {
                        Some(_) => mk(HK::Map(vec![]), want.unwrap()),
                        None => Err(Diag::new("E022", sp, "the type of this empty map isn't known").note(None, "write it: `var m: {str: int} = {}`")),
                    };
                }
                let (kt, vt) = match kv {
                    Some(x) => x,
                    None => (self.expr(&v[0].0, None)?.ty, self.expr(&v[0].1, None)?.ty),
                };
                if !self.is_key(kt) {
                    return Err(Diag::new("E022", v[0].0.span, format!("a map key must be int, float, str, bool or a tuple of those, not {}", self.types.name(kt))));
                }
                let mut out = vec![];
                for (k, x) in v {
                    out.push((self.key(k, kt)?, self.expr_as(x, vt)?));
                }
                let t = self.types.map(kt, vt);
                mk(HK::Map(out), t)
            }
            ExprKind::If(c, a, b) => {
                let c = self.cond(c)?;
                let mut a = self.expr(a, want)?;
                let b = self.expr(b, Some(a.ty))?;
                if a.ty == INT && b.ty == FLOAT {
                    a = to_float(a);
                }
                let t = a.ty;
                let b = self.want(b, t)?;
                mk(HK::If(Box::new(c), Box::new(a), Box::new(b)), t)
            }
            ExprKind::Comp(x, names, it, cond) => {
                let mut et = match want.map(|t| self.types.get(t)) {
                    Some(T::Array(e)) => Some(e),
                    _ => None,
                };
                // The result's type is only known after the body, so its variable is patched.
                let tmp = self.temp(ERR, sp);
                // Over a file, the elements are independent by construction: run it as a `flow`.
                let flow = self.flows.is_empty() && matches!(&it.k, ExprKind::Call(f, _) if matches!(&f.k, ExprKind::Name(n) if matches!(n.as_str(), "json"|"csv"|"lines"|"scan"|"blocks") && !self.fn_ids.contains_key(n)));
                let mut fail = None;
                let k = self.for_stmt(flow, names, it, sp, false, |me| {
                    let mut inner = || -> R<Vec<HS>> {
                        let c = match cond { Some(c) => Some(me.cond(c)?), None => None };
                        let h = me.expr(x, et)?;
                        let h = match et { Some(t) => me.want(h, t)?, None => h };
                        if h.ty == VOID {
                            return Err(Diag::new("E022", x.span, "this has no value"));
                        }
                        et = Some(h.ty);
                        let at = me.types.array(h.ty);
                        me.vars[tmp as usize].ty = at;
                        let p = Place { root: tmp, proj: vec![], ty: at, span: sp };
                        me.merge(&p, Merge::Push, sp)?;
                        let push = HS { k: SK::Push(p, h), span: sp };
                        Ok(match c { Some(c) => vec![HS { k: SK::If(c, vec![push], vec![]), span: sp }], None => vec![push] })
                    };
                    match inner() {
                        Ok(b) => b,
                        Err(d) => {
                            fail = Some(d);
                            vec![]
                        }
                    }
                })?;
                if let Some(d) = fail {
                    return Err(d);
                }
                let at = self.vars[tmp as usize].ty;
                let init = HS { k: SK::Let(tmp, HExpr { k: HK::Array(vec![]), ty: at, span: sp }), span: sp };
                let last = HExpr { k: HK::Var(tmp), ty: at, span: sp };
                mk(HK::Block(vec![init, HS { k, span: sp }], Box::new(last)), at)
            }
            ExprKind::MapComp(kv, names, it, cond) => {
                let tmp = self.temp(ERR, sp);
                let flow = self.flows.is_empty() && matches!(&it.k, ExprKind::Call(f, _) if matches!(&f.k, ExprKind::Name(n) if matches!(n.as_str(), "json"|"csv"|"lines"|"scan"|"blocks") && !self.fn_ids.contains_key(n)));
                let hint = match want.map(|t| self.types.get(t)) {
                    Some(T::Map(k, v)) => (Some(k), Some(v)),
                    _ => (None, None),
                };
                let mut fail = None;
                let k = self.for_stmt(flow, names, it, sp, false, |me| {
                    let mut inner = || -> R<Vec<HS>> {
                        let c = match cond { Some(c) => Some(me.cond(c)?), None => None };
                        let k = me.expr(&kv.0, hint.0)?;
                        let v = me.expr(&kv.1, hint.1)?;
                        let v = match hint.1 { Some(t) => me.want(v, t)?, None => v };
                        if !me.is_key(k.ty) {
                            return Err(Diag::new("E022", kv.0.span, format!("a map key must be int, float, str, bool or a tuple of those, not {}", me.types.name(k.ty))));
                        }
                        if v.ty == VOID {
                            return Err(Diag::new("E022", kv.1.span, "this has no value"));
                        }
                        me.vars[tmp as usize].ty = me.types.map(k.ty, v.ty);
                        let p = Place { root: tmp, ty: v.ty, proj: vec![Proj::Key(me.pack(k))], span: sp };
                        me.merge(&p, Merge::Last, sp)?;
                        let set = HS { k: SK::Assign(p, AssignOp::Set, v), span: sp };
                        Ok(match c { Some(c) => vec![HS { k: SK::If(c, vec![set], vec![]), span: sp }], None => vec![set] })
                    };
                    inner().unwrap_or_else(|d| {
                        fail = Some(d);
                        vec![]
                    })
                })?;
                if let Some(d) = fail {
                    return Err(d);
                }
                let t = self.vars[tmp as usize].ty;
                let init = HS { k: SK::Let(tmp, HExpr { k: HK::Map(vec![]), ty: t, span: sp }), span: sp };
                let last = HExpr { k: HK::Var(tmp), ty: t, span: sp };
                mk(HK::Block(vec![init, HS { k, span: sp }], Box::new(last)), t)
            }
            ExprKind::Call(f, a) => {
                let ExprKind::Name(n) = &f.k else {
                    return Err(Diag::new("E022", f.span, "only functions can be called"));
                };
                if let Some(&id) = self.fn_ids.get(n) {
                    return self.call(id, a, sp, f.span);
                }
                self.builtin(n, f.span, a, sp, want)
            }
            ExprKind::Method(o, n, a) => self.method(o, n, a, sp),
        }
    }

    fn op_err(&self, sp: Span, op: &str, t: Ty) -> Diag {
        if t == ERR {
            return Diag::new("", sp, "");
        }
        Diag::new("E022", sp, format!("`{}` doesn't work on {}", op, self.types.name(t)))
    }

    fn bin(&mut self, op: BinOp, a: &Expr, b: &Expr, want: Option<Ty>, sp: Span, cut: bool) -> R<HExpr> {
        use BinOp::*;
        let mk = |k, ty| Ok(HExpr { k, ty, span: sp });
        if matches!(op, And | Or) {
            let x = self.expr(a, Some(BOOL))?;
            let y = self.expr(b, Some(x.ty))?;
            if x.ty == y.ty && x.ty != BOOL {
                // `d.package or d.name`: the first unless it is empty or zero.
                let mut s = vec![];
                let ty = x.ty;
                let x = self.twice(x, &mut s);
                let c = self.truth(x.clone())?;
                return Ok(block(s, HExpr { k: if op == Or { HK::If(Box::new(c), Box::new(x), Box::new(y)) } else { HK::If(Box::new(c), Box::new(y), Box::new(x)) }, ty, span: sp }));
            }
            let (x, y) = if y.ty == BOOL { (self.truth(x)?, y) } else { let x = self.want(x, BOOL)?; (x, self.truth(y)?) };
            return mk(HK::Bin(op, Box::new(x), Box::new(y)), BOOL);
        }
        if op == In {
            if let ExprKind::Range(lo, hi, _) = &b.k {
                return Err(Diag::new("E022", sp, "`in` looks in arrays, maps and strings").fix("compare with both ends", sp, format!("({0} >= {1} && {0} < {2})", self.text(a.span), self.text(lo.span), self.text(hi.span))));
            }
            let list;
            let b = match &b.k {
                // `x in ("a", "b")`
                ExprKind::Tuple(v) => {
                    list = Expr { k: ExprKind::Array(v.clone()), span: b.span };
                    &list
                }
                _ => b,
            };
            let y = self.expr(b, None)?;
            return match self.types.get(y.ty) {
                T::Array(e) => {
                    let x = self.expr_as(a, e)?;
                    self.scalar_eq(e, sp)?;
                    mk(HK::B(Bi::ArrContains, vec![y, x]), BOOL)
                }
                T::Map(k, _) => {
                    let x = self.key(a, k)?;
                    mk(HK::B(Bi::MapHas, vec![y, x]), BOOL)
                }
                T::Str => {
                    let x = self.expr_as(a, STR)?;
                    mk(HK::B(Bi::StrContains, vec![y, x]), BOOL)
                }
                _ => Err(self.op_err(sp, "in", y.ty)),
            };
        }
        let arith = matches!(op, Add | Sub | Mul | Div | Rem);
        // Literals take the other side's type, so `x * 2` works for a float `x`.
        let lit = |e: &Expr| matches!(&e.k, ExprKind::Int(_)) || matches!(&e.k, ExprKind::Neg(x) if matches!(x.k, ExprKind::Int(_)));
        let hint = if arith { want.filter(|t| *t == FLOAT) } else { None };
        let (mut x, mut y) = if lit(a) && !lit(b) {
            let y = self.expr(b, hint)?;
            (self.expr(a, Some(y.ty))?, y)
        } else {
            let x = self.expr(a, hint)?;
            let y = self.expr(b, Some(x.ty))?;
            (x, y)
        };
        if matches!(op, Add | Sub | Mul) {
            // True counts as 1.
            match (x.ty, y.ty) {
                (BOOL, INT | FLOAT) => x = as_int(x),
                (INT | FLOAT, BOOL) => y = as_int(y),
                (BOOL, BOOL) => (x, y) = (as_int(x), as_int(y)),
                _ => {}
            }
        }
        // An int becomes a float beside one, and `/` gives a float unless only an int makes sense.
        if matches!((x.ty, y.ty), (INT, FLOAT) | (FLOAT, INT)) || op == Div && !cut && (x.ty, y.ty) == (INT, INT) {
            if let (Div, HK::Int(0)) = (op, &y.k) {
                return Err(Diag::new("E022", sp, "this always divides by zero"));
            }
            x = to_float(x);
            y = to_float(y);
        }
        if x.ty == y.ty {
            let ty = x.ty;
            let set = matches!(self.types.get(ty), T::Map(_, BOOL));
            if op == Add && matches!(self.types.get(ty), T::Array(_)) {
                return mk(HK::B(Bi::ArrConcat, vec![x, y]), ty);
            }
            if set && matches!(op, BitAnd | BitOr | Sub) {
                return mk(HK::B(Bi::SetOp, vec![x, y, HExpr { k: HK::Int(match op { BitAnd => 0, Sub => 1, _ => 2 }), ty: INT, span: sp }]), ty);
            }
        }
        // An all-literal side such as `(1 + 2)` may still be int; the hint handles the common cases.
        let t = x.ty;
        if t != y.ty {
            if t == ERR || y.ty == ERR {
                return Err(Diag::new("", sp, ""));
            }
            if let (Mul, INT, ExprKind::Array(v)) = (op, y.ty, &a.k) {
                if let [x] = &v[..] {
                    // `[0] * n`
                    let e = Expr { k: ExprKind::Fill(Box::new(x.clone()), Box::new(b.clone())), span: sp };
                    return self.expr(&e, want);
                }
            }
            if (op, t, y.ty) == (Mul, STR, INT) {
                return mk(HK::B(Bi::StrRepeat, vec![x, y]), STR);
            }
            let d = Diag::new("E022", sp, format!("`{}` needs the same type on both sides, and these are {} and {}", op.text(), self.types.name(t), self.types.name(y.ty)));
            return Err(match (t, y.ty) {
                (STR, _) if op == Rem => d.note(None, "values go inside the string: `\"{x:.2}\"`, `\"{n:>6}\"`"),
                (STR, INT | FLOAT | BOOL) if op == Add => d.fix("convert the right side to str", b.span, format!("str({})", self.text(b.span))),
                (INT | FLOAT | BOOL, STR) if op == Add => d.fix("convert the left side to str", a.span, format!("str({})", self.text(a.span))),
                _ => d,
            });
        }
        let ok = match op {
            Add => matches!(t, INT | FLOAT | STR),
            Sub | Mul | Div | Rem => matches!(t, INT | FLOAT),
            Eq | Ne => {
                self.scalar_eq(t, sp)?;
                true
            }
            Lt | Le | Gt | Ge => matches!(t, INT | FLOAT | STR),
            _ => matches!(t, INT) || t == BOOL && matches!(op, BitAnd | BitOr | BitXor),
        };
        if !ok {
            return Err(self.op_err(sp, op.text(), t));
        }
        if let (Div | Rem, HK::Int(0)) = (op, &y.k) {
            return Err(Diag::new("E022", sp, "this always divides by zero"));
        }
        let rt = if matches!(op, Eq | Ne | Lt | Le | Gt | Ge) { BOOL } else { t };
        mk(HK::Bin(op, Box::new(x), Box::new(y)), rt)
    }
    /// `==` compares any value without floats' surprises left out: everything but `nothing`.
    fn scalar_eq(&self, t: Ty, sp: Span) -> R<()> {
        if t == VOID || t == ERR {
            return Err(self.op_err(sp, "==", t));
        }
        Ok(())
    }

    fn call(&mut self, id: u32, a: &[Arg], sp: Span, fs: Span) -> R<HExpr> {
        let inflow = !self.flows.is_empty();
        self.calls.push((self.cur, id, sp, inflow));
        self.flows.iter_mut().for_each(|f| f.calls.push(id));
        let sig = &self.sigs[id as usize];
        let (name, ps, ret, ssp) = (sig.name.clone(), sig.params.clone(), sig.ret, sig.span);
        if name == "main" {
            return Err(Diag::new("E023", sp, "`main` can't be called"));
        }
        let mut slots: Vec<Option<&Arg>> = vec![None; ps.len()];
        for (i, x) in a.iter().enumerate() {
            let k = match &x.name {
                Some(n) => ps.iter().position(|p| p.0 == n.s).ok_or_else(|| Diag::new("E023", n.span, format!("`{}` has no parameter `{}`", name, n.s)).note(Some(ssp), "declared here"))?,
                None => i,
            };
            if k >= ps.len() {
                return Err(Diag::new("E023", sp, format!("`{}` takes {} argument{}, not {}", name, ps.len(), if ps.len() == 1 { "" } else { "s" }, a.len())).note(Some(ssp), "declared here"));
            }
            slots[k] = Some(x);
        }
        let mut out = vec![];
        let mut muts: Vec<(VarId, Span)> = vec![];
        for ((pn, pt, pm, def), s) in ps.iter().zip(slots) {
            match s {
                None => match def {
                    Some(d) => out.push(HArg::Val(self.expr_as(&d.clone(), *pt)?)),
                    None => return Err(Diag::new("E023", sp, format!("`{}` needs a value for `{}: {}`", name, pn, self.types.name(*pt))).note(Some(ssp), "declared here")),
                },
                Some(x) if *pm => {
                    let Some(_) = x.mutable else {
                        return Err(Diag::new("E026", x.e.span, format!("`{}` changes this argument, so the call says `mut`", name)).fix("add `mut`", Span { lo: x.e.span.lo, hi: x.e.span.lo }, "mut "));
                    };
                    if let ExprKind::Name(n) = &x.e.k {
                        if let Some(v) = self.lookup(n).filter(|v| self.vars[*v as usize].ty == ERR) {
                            self.told(v, *pt);
                        }
                    }
                    let p = self.mut_place(&x.e)?;
                    self.changed.entry(p.root).or_default().push(x.e.span);
                    if p.ty != *pt {
                        return Err(self.mismatch(x.e.span, *pt, p.ty));
                    }
                    if self.vars[p.root as usize].depth < self.flows.len() {
                        return Err(Diag::new("E030", x.e.span, format!("a `flow` can only merge into `{}`, and passing it as `mut` could do anything", self.vars[p.root as usize].name)).note(None, "return the value and merge it here"));
                    }
                    if muts.iter().any(|m| m.0 == p.root) {
                        return Err(Diag::new("E034", x.e.span, "the same variable is passed as `mut` twice"));
                    }
                    muts.push((p.root, x.e.span));
                    out.push(HArg::Mut(p));
                }
                Some(x) => {
                    if let Some(m) = x.mutable {
                        return Err(Diag::new("E026", m, format!("`{}` doesn't change this argument", name)).fix("remove `mut`", Span { lo: m.lo, hi: x.e.span.lo }, ""));
                    }
                    out.push(HArg::Val(self.expr_as(&x.e, *pt)?));
                }
            }
        }
        for o in &out {
            if let HArg::Val(h) = o {
                if let Some(r) = root_var(h) {
                    if self.types.has_container(h.ty) && muts.iter().any(|m| m.0 == r) {
                        return Err(Diag::new("E034", h.span, format!("`{}` is passed as `mut` in the same call", self.vars[r as usize].name)).note(None, "make a copy first: `let copy = ...`"));
                    }
                }
            }
        }
        let _ = fs;
        Ok(HExpr { k: HK::Call(id, out), ty: ret, span: sp })
    }

    fn args(&mut self, name: &str, a: &[Arg], want: &[Ty], sp: Span) -> R<Vec<HExpr>> {
        if a.len() != want.len() {
            return Err(Diag::new("E023", sp, format!("`{}` takes {} argument{}, not {}", name, want.len(), if want.len() == 1 { "" } else { "s" }, a.len())));
        }
        a.iter().zip(want).map(|(x, t)| self.expr_as(&x.e, *t)).collect()
    }

    fn builtin(&mut self, n: &str, ns: Span, a: &[Arg], sp: Span, want: Option<Ty>) -> R<HExpr> {
        let mk = |b, v, ty| Ok(HExpr { k: HK::B(b, v), ty, span: sp });
        let inflow = !self.flows.is_empty();
        let one = |k: usize| if a.len() == k { Ok(()) } else { Err(Diag::new("E023", sp, format!("`{}` takes {} argument{}, not {}", n, k, if k == 1 { "" } else { "s" }, a.len()))) };
        let fl = |b: Bi| -> Option<Bi> { Some(b) };
        let m1 = match n {
            "sqrt" => fl(Bi::Sqrt), "floor" => fl(Bi::Floor), "ceil" => fl(Bi::Ceil), "round" => fl(Bi::Round), "exp" => fl(Bi::Exp), "ln" | "log" => fl(Bi::Ln),
            "log10" => fl(Bi::Log10), "log2" => fl(Bi::Log2), "sin" => fl(Bi::Sin), "cos" => fl(Bi::Cos), "tan" => fl(Bi::Tan),
            _ => None,
        };
        if n == "round" && a.len() == 2 {
            let ExprKind::Int(d @ 0..=15) = a[1].e.k else { return Err(Diag::new("E023", a[1].e.span, "write the number of digits out")) };
            let x = self.expr_as(&a[0].e, FLOAT)?;
            return mk(Bi::RoundTo, vec![x, HExpr { k: HK::Int(d), ty: INT, span: sp }], FLOAT);
        }
        if let Some(b) = m1 {
            let v = self.args(n, a, &[FLOAT], sp)?;
            let h = HExpr { k: HK::B(b, v), ty: FLOAT, span: sp };
            // As in Python, a rounded number is an int.
            return if n == "round" && want != Some(FLOAT) { mk(Bi::ToInt, vec![h], INT) } else { Ok(h) };
        }
        match n {
            "print" | "eprint" => {
                let mut v = vec![];
                // `print(a, b, sep=", ", end="")`
                let named = |s: &str| a.iter().find(|x| x.name.as_ref().is_some_and(|n| n.s == s));
                let (sep, end) = (named("sep"), named("end"));
                let n = match named("file").map(|x| &x.e) {
                    None => n,
                    Some(Expr { k: ExprKind::Field(m, f), .. }) if matches!(&m.k, ExprKind::Name(m) if m == "sys") && f.s == "stderr" => "eprint",
                    Some(Expr { k: ExprKind::Field(m, f), .. }) if matches!(&m.k, ExprKind::Name(m) if m == "sys") && f.s == "stdout" => n,
                    Some(e) => return Err(Diag::new("E024", e.span, "there are no open files").note(None, "`append(path, text + \"\\n\")` adds to a file, `write(path, \"\\n\".join(lines))` writes it at once")),
                };
                let a: Vec<Arg> = a.iter().filter(|x| !x.name.as_ref().is_some_and(|n| matches!(n.s.as_str(), "sep" | "end" | "file" | "flush"))).cloned().collect();
                for x in &a {
                    let h = self.expr(&x.e, None)?;
                    if h.ty == VOID {
                        return Err(Diag::new("E022", x.e.span, "this has no value"));
                    }
                    self.shown(h.ty, x.e.span)?;
                    v.push(h);
                }
                self.effects.push((self.cur, 'p', sp, None, inflow));
                if sep.is_some() || end.is_some() {
                    let mut part = |x: Option<&Arg>, d: &str| match x {
                        Some(x) => self.expr_as(&x.e, STR),
                        None => Ok(HExpr { k: HK::Str(d.into()), ty: STR, span: sp }),
                    };
                    let (sep, end) = (part(sep, " ")?, part(end, "\n")?);
                    let mut all = vec![];
                    for (i, h) in v.into_iter().enumerate() {
                        if i > 0 {
                            all.push(sep.clone());
                        }
                        all.push(h);
                    }
                    all.push(end);
                    return mk(if n == "print" { Bi::Put } else { Bi::Eput }, all, VOID);
                }
                mk(if n == "print" { Bi::Print } else { Bi::Eprint }, v, VOID)
            }
            "len" => {
                one(1)?;
                let h = self.expr(&a[0].e, None)?;
                if !matches!(self.types.get(h.ty), T::Array(_) | T::Map(..) | T::Str) {
                    return Err(self.op_err(sp, "len", h.ty));
                }
                mk(if h.ty == STR { Bi::Chars } else { Bi::Len }, vec![h], INT)
            }
            "int" | "float" | "str" => {
                one(1)?;
                // `int(r.year or 0)` with a text: 0 if there is none.
                if let (ExprKind::Bin(BinOp::Or, x, d), true) = (&a[0].e.k, n != "str") {
                    let (errs, vars) = (self.errs.len(), self.vars.len());
                    let text = self.expr(x, None).is_ok_and(|h| h.ty == STR);
                    self.errs.truncate(errs);
                    self.vars.truncate(vars);
                    if text {
                        let e = |k| Expr { k, span: sp };
                        let to = |x: &Expr| e(ExprKind::Call(Box::new(e(ExprKind::Name(n.into()))), vec![Arg { name: None, mutable: None, e: x.clone() }]));
                        return self.expr(&e(ExprKind::If(x.clone(), Box::new(to(x)), Box::new(to(d)))), want);
                    }
                }
                self.cut = n == "int";
                let h = self.expr(&a[0].e, None)?;
                let (b, t) = match n {
                    "int" => (Bi::ToInt, INT),
                    "float" => (Bi::ToFloat, FLOAT),
                    _ => (Bi::ToStr, STR),
                };
                if n != "str" && !matches!(h.ty, INT | FLOAT | BOOL | STR) {
                    return Err(self.op_err(sp, n, h.ty));
                }
                if h.ty == t {
                    return Ok(h);
                }
                self.shown(h.ty, a[0].e.span)?;
                mk(b, vec![h], t)
            }
            "abs" => {
                one(1)?;
                let h = self.expr(&a[0].e, want)?;
                if !matches!(h.ty, INT | FLOAT) {
                    return Err(self.op_err(sp, "abs", h.ty));
                }
                let t = h.ty;
                mk(Bi::Abs, vec![h], t)
            }
            "parts of" => {
                // The right side of `a, b = e`.
                let h = self.expr(&a[0].e, None)?;
                let ExprKind::Int(n) = a[1].e.k else { unreachable!() };
                match self.is_tuple(h.ty) {
                    Some(t) if t.len() == n as usize => return Ok(h),
                    Some(t) => return Err(Diag::new("E022", sp, format!("this tuple has {} parts, and {} variables take them", t.len(), n))),
                    None => {}
                }
                if !matches!(self.types.get(h.ty), T::Array(_)) {
                    return Err(Diag::new("E022", sp, format!("{} can't be taken apart into {} variables", self.types.name(h.ty), n)));
                }
                let t = h.ty;
                mk(Bi::Parts, vec![h, HExpr { k: HK::Int(n), ty: INT, span: sp }], t)
            }
            "zip" if a.len() == 2 => {
                let e = |k| Expr { k, span: sp };
                let (mut s, mut names) = (vec![], vec![]);
                self.scopes.push(vec![]);
                for (i, x) in a.iter().enumerate() {
                    let h = self.expr(&x.e, None)?;
                    let n = format!("zip {}", i);
                    let v = self.declare(&Name { s: n.clone(), span: sp }, h.ty, false);
                    s.push(HS { k: SK::Let(v, h), span: sp });
                    names.push(e(ExprKind::Name(n)));
                }
                let arg = |e| Arg { name: None, mutable: None, e };
                let call = |f: &str, a: Vec<Arg>| e(ExprKind::Call(Box::new(e(ExprKind::Name(f.into()))), a));
                let at = |x: &Expr| e(ExprKind::Index(Box::new(x.clone()), Box::new(e(ExprKind::Name("zip at".into())))));
                let n = call("min", names.iter().map(|x| arg(call("len", vec![arg(x.clone())]))).collect());
                let all = ExprKind::Comp(Box::new(e(ExprKind::Tuple(names.iter().map(at).collect()))), vec![Name { s: "zip at".into(), span: sp }], Box::new(e(ExprKind::Range(Box::new(e(ExprKind::Int(0))), Box::new(n), false))), None);
                let r = self.expr(&e(all), None);
                self.scopes.pop();
                Ok(block(s, r?))
            }
            "deepcopy" | "a copy" if a.len() == 1 => {
                let h = self.expr(&a[0].e, want)?;
                let ty = h.ty;
                Ok(HExpr { k: HK::B(if n == "deepcopy" { Bi::Deep } else { Bi::Copy }, vec![h]), ty, span: sp })
            }
            "dict" if a.len() == 1 => {
                let h = self.expr(&a[0].e, want)?;
                if !matches!(self.types.get(h.ty), T::Map(..)) {
                    return Err(Diag::new("E022", a[0].e.span, format!("`dict` copies a map, and this is {}", self.types.name(h.ty))).note(None, "to build one: `{k: v for k, v in pairs}`"));
                }
                let ty = h.ty;
                Ok(HExpr { k: HK::B(Bi::Copy, vec![h]), ty, span: sp })
            }
            "exit" | "quit" if a.len() <= 1 => {
                if !self.flows.is_empty() {
                    return Err(Diag::new("E030", sp, "a `flow` runs in parallel, so it can't end the program; use `for`"));
                }
                let code = match a.first() {
                    None => HExpr { k: HK::Int(0), ty: INT, span: sp },
                    Some(x) => self.expr(&x.e, None)?,
                };
                match code.ty {
                    INT => mk(Bi::Exit, vec![code], VOID),
                    // `sys.exit("no such file")`
                    STR => mk(Bi::Fail, vec![code], VOID),
                    t => Err(Diag::new("E022", a[0].e.span, format!("a program ends with a number or a message, not {}", self.types.name(t)))),
                }
            }
            "median" if a.len() == 1 => {
                let e = |k| Expr { k, span: sp };
                let arg = |e| Arg { name: None, mutable: None, e };
                let call = |f: &str, a: Expr| e(ExprKind::Call(Box::new(e(ExprKind::Name(f.into()))), vec![arg(a)]));
                let xs = || e(ExprKind::Name("sorted list".into()));
                let at = |k: i64| {
                    // (n - k) // 2
                    let n = e(ExprKind::Bin(BinOp::Sub, Box::new(call("len", xs())), Box::new(e(ExprKind::Int(k)))));
                    let half = e(ExprKind::Call(Box::new(e(ExprKind::Name("floor_div".into()))), vec![arg(n), arg(e(ExprKind::Int(2)))]));
                    e(ExprKind::Index(Box::new(xs()), Box::new(half)))
                };
                let sum = e(ExprKind::Bin(BinOp::Add, Box::new(at(1)), Box::new(at(0))));
                let h = self.expr(&call("sorted", a[0].e.clone()), None)?;
                self.scopes.push(vec![]);
                let v = self.declare(&Name { s: "sorted list".into(), span: sp }, h.ty, false);
                let s = vec![HS { k: SK::Let(v, h), span: sp }];
                let r = self.expr(&e(ExprKind::Bin(BinOp::Div, Box::new(sum), Box::new(e(ExprKind::Int(2))))), None);
                self.scopes.pop();
                Ok(block(s, r?))
            }
            // `Counter(xs)`: how often each comes up.
            "counts of" if a.len() == 1 => {
                let h = self.expr(&a[0].e, None)?;
                let h = if h.ty == STR { let t = self.types.array(STR); HExpr { k: HK::B(Bi::StrChars, vec![h]), ty: t, span: sp } } else { h };
                let e = match self.types.get(h.ty) {
                    T::Array(e) if self.is_key(e) => e,
                    T::Map(_, INT) => return Ok(h),
                    _ => return Err(Diag::new("E022", a[0].e.span, format!("`Counter` counts what is in a list, and this is {}", self.types.name(h.ty)))),
                };
                let t = self.types.map(e, INT);
                let ex = |k, ty| HExpr { k, ty, span: sp };
                let (out, x) = (self.temp(t, sp), self.temp(e, sp));
                let to = self.pack(ex(HK::Var(x), e));
                let place = Place { root: out, proj: vec![Proj::Key(to)], ty: INT, span: sp };
                let add = HS { k: SK::Assign(place, AssignOp::Add, ex(HK::Int(1), INT)), span: sp };
                let s = vec![SK::Let(out, ex(HK::Map(vec![]), t)), SK::For(It::Arr(None, x, h), vec![add])];
                Ok(ex(HK::Block(s.into_iter().map(|k| HS { k, span: sp }).collect(), Box::new(ex(HK::Var(out), t))), t))
            }
            "list" if a.len() == 1 => {
                let e = |k| Expr { k, span: sp };
                let x = || e(ExprKind::Name("x".into()));
                let k = ExprKind::Comp(Box::new(x()), vec![Name { s: "x".into(), span: sp }], Box::new(a[0].e.clone()), None);
                self.expr(&e(k), want)
            }
            "bool" if a.len() == 1 => self.cond(&a[0].e),
            "ord" if a.len() == 1 => {
                let v = self.args(n, a, &[STR], sp)?;
                mk(Bi::Ord, v, INT)
            }
            "chr" if a.len() == 1 => {
                let v = self.args(n, a, &[INT], sp)?;
                mk(Bi::Chr, v, STR)
            }
            "divmod" if a.len() == 2 => {
                let e = |k| Expr { k, span: sp };
                let (x, y) = (a[0].e.clone(), a[1].e.clone());
                let div = e(ExprKind::Call(Box::new(Expr { k: ExprKind::Name("floor_div".into()), span: ns }), a.to_vec()));
                self.expr(&e(ExprKind::Tuple(vec![div, e(ExprKind::Bin(BinOp::Rem, Box::new(x), Box::new(y)))])), None)
            }
            "reversed" if a.len() == 1 => {
                let h = self.expr(&a[0].e, None)?;
                let h = if matches!(self.types.get(h.ty), T::Array(_)) { h } else {
                    if h.ty == STR {
                        return mk(Bi::StrTurn, vec![h, HExpr { k: HK::Int(1), ty: INT, span: sp }], STR);
                    }
                    if matches!(h.ty, INT | FLOAT | BOOL) {
                        return Err(Diag::new("E022", a[0].e.span, format!("`reversed` turns an array round, not {}", self.types.name(h.ty))));
                    }
                    let list = Expr { k: ExprKind::Call(Box::new(Expr { k: ExprKind::Name("list".into()), span: ns }), a.to_vec()), span: sp };
                    self.expr(&list, None)?
                };
                let t = h.ty;
                let tmp = self.temp(t, sp);
                let p = Place { root: tmp, proj: vec![], ty: t, span: sp };
                Ok(block(vec![HS { k: SK::Let(tmp, h), span: sp }, HS { k: SK::Reverse(p), span: sp }], HExpr { k: HK::Var(tmp), ty: t, span: sp }))
            }
            "enumerate" if matches!(a.len(), 1 | 2) => {
                let t = self.expr(&a[0].e, None).map_or(ERR, |h| h.ty);
                let list = matches!(self.types.get(t), T::Map(..)).then(|| Expr { span: sp, k: ExprKind::Call(Box::new(Expr { k: ExprKind::Name("list".into()), span: ns }), vec![Arg { name: None, mutable: None, e: a[0].e.clone() }]) });
                let over = list.unwrap_or_else(|| a[0].e.clone());
                let e = |k| Expr { k, span: sp };
                let name = |s: &str| e(ExprKind::Name(s.into()));
                let i = match a.get(1) {
                    Some(n) => e(ExprKind::Bin(BinOp::Add, Box::new(name("at")), Box::new(n.e.clone()))),
                    None => name("at"),
                };
                let names = ["at", "x"].map(|s| Name { s: s.into(), span: sp }).to_vec();
                self.expr(&e(ExprKind::Comp(Box::new(e(ExprKind::Tuple(vec![i, name("x")]))), names, Box::new(e(ExprKind::Call(Box::new(name("enumerate")), vec![Arg { name: None, mutable: None, e: over }]))), None)), want)
            }
            "set" if a.len() == 1 => {
                let e = |k| Expr { k, span: sp };
                let x = || e(ExprKind::Name("x".into()));
                self.expr(&e(ExprKind::MapComp(Box::new((x(), e(ExprKind::Bool(true)))), vec![Name { s: "x".into(), span: sp }], Box::new(a[0].e.clone()), None)), want)
            }
            "any" | "all" if a.len() == 1 => {
                let h = self.expr(&a[0].e, None)?;
                if self.types.get(h.ty) != T::Array(BOOL) {
                    return Err(Diag::new("E022", sp, format!("`{}` needs an array of bool, not {}", n, self.types.name(h.ty))).note(None, format!("`{}(x > 3 for x in xs)`", n)));
                }
                let has = HExpr { k: HK::B(Bi::ArrContains, vec![h, HExpr { k: HK::Bool(n == "any"), ty: BOOL, span: sp }]), ty: BOOL, span: sp };
                Ok(if n == "any" { has } else { HExpr { k: HK::Not(Box::new(has)), ty: BOOL, span: sp } })
            }
            "min" | "max" if a.len() > 1 && a[1].name.as_ref().is_some_and(|x| x.s == "by") => {
                // `max(rows, key=lambda r: r.n)`: the first in that order.
                let e = |k| Expr { k, span: sp };
                let call = |f: &str, a| e(ExprKind::Call(Box::new(Expr { k: ExprKind::Name(f.into()), span: ns }), a));
                let mut all = a.to_vec();
                if n == "max" {
                    all.push(Arg { name: Some(Name { s: "reverse".into(), span: ns }), mutable: None, e: e(ExprKind::Bool(true)) });
                }
                let mut x = call("sorted", all);
                if pairs(&a[0].e) {
                    x = call("list", vec![Arg { name: None, mutable: None, e: x }]);
                }
                self.expr(&e(ExprKind::Method(Box::new(x), Name { s: "first".into(), span: ns }, vec![])), want)
            }
            "min" | "max" => {
                if a.len() < 2 {
                    if let Some(x) = a.first() {
                        let t = self.expr(&x.e, None)?.ty;
                        if matches!(self.types.get(t), T::Map(..)) || matches!(self.types.get(t), T::Array(e) if self.is_tuple(e).is_some()) {
                            // The biggest key, or tuple.
                            let whole = Arg { name: Some(Name { s: "by".into(), span: ns }), mutable: None, e: Expr { k: ExprKind::Name("it".into()), span: x.e.span } };
                            return self.builtin(n, ns, &[x.clone(), whole], sp, want);
                        }
                        return self.method(&x.e, &Name { s: n.into(), span: ns }, &[], sp);
                    }
                    one(2)?;
                }
                let mut v = a.iter().map(|x| self.expr(&x.e, None)).collect::<R<Vec<_>>>()?;
                if want == Some(FLOAT) || v.iter().any(|x| x.ty == FLOAT) {
                    v = v.into_iter().map(|x| self.want(x, FLOAT)).collect::<R<Vec<_>>>()?;
                }
                let mut v = v.into_iter();
                let mut acc = v.next().unwrap();
                let t = acc.ty;
                if t == STR {
                    let mut s = vec![];
                    for y in v {
                        let (x, y) = (self.twice(acc, &mut s), self.want(y, STR)?);
                        let y = self.twice(y, &mut s);
                        let op = if n == "min" { BinOp::Le } else { BinOp::Ge };
                        let c = HExpr { k: HK::Bin(op, Box::new(x.clone()), Box::new(y.clone())), ty: BOOL, span: sp };
                        acc = HExpr { k: HK::If(Box::new(c), Box::new(x), Box::new(y)), ty: STR, span: sp };
                    }
                    return Ok(block(s, acc));
                }
                if !matches!(t, INT | FLOAT) {
                    return Err(self.op_err(sp, n, t));
                }
                for y in v {
                    let y = self.want(y, t)?;
                    acc = HExpr { k: HK::B(if n == "min" { Bi::Min } else { Bi::Max }, vec![acc, y]), ty: t, span: sp };
                }
                Ok(acc)
            }
            "floor_div" => {
                let (mut x, mut y) = (self.expr(&a[0].e, None)?, self.expr(&a[1].e, None)?);
                if !matches!((x.ty, y.ty), (INT | FLOAT, INT | FLOAT)) {
                    return Err(self.op_err(sp, "//", if matches!(x.ty, INT | FLOAT) { y.ty } else { x.ty }));
                }
                let bin = |op, a, b, ty| HExpr { k: HK::Bin(op, Box::new(a), Box::new(b)), ty, span: sp };
                if (x.ty, y.ty) != (INT, INT) {
                    (x, y) = (to_float(x), to_float(y));
                    return mk(Bi::FloorDiv, vec![x, y], FLOAT);
                }
                if let HK::Int(0) = y.k {
                    return Err(Diag::new("E022", sp, "this always divides by zero"));
                }
                // The machine's division cuts toward zero: one less when there is a rest and the signs differ.
                let mut s = vec![];
                let (x, y) = (self.twice(x, &mut s), self.twice(y, &mut s));
                let n = |i| HExpr { k: HK::Int(i), ty: INT, span: sp };
                let rest = bin(BinOp::Ne, bin(BinOp::Rem, x.clone(), y.clone(), INT), n(0), BOOL);
                let signs = bin(BinOp::Lt, bin(BinOp::BitXor, x.clone(), y.clone(), INT), n(0), BOOL);
                let q = bin(BinOp::Div, x, y, INT);
                let less = bin(BinOp::Sub, q.clone(), n(1), INT);
                let e = HK::If(Box::new(bin(BinOp::And, signs, rest, BOOL)), Box::new(less), Box::new(q));
                Ok(block(s, HExpr { k: e, ty: INT, span: sp }))
            }
            "pow" if a.len() == 2 => {
                let (x, y) = (self.expr(&a[0].e, None)?, self.expr(&a[1].e, None)?);
                if !matches!((x.ty, y.ty), (INT | FLOAT, INT | FLOAT)) {
                    return Err(self.op_err(sp, "**", if matches!(x.ty, INT | FLOAT) { y.ty } else { x.ty }));
                }
                let t = x.ty;
                if let HK::Int(2) = y.k {
                    let mut s = vec![];
                    let x = self.twice(x, &mut s);
                    return Ok(block(s, HExpr { k: HK::Bin(BinOp::Mul, Box::new(x.clone()), Box::new(x)), ty: t, span: sp }));
                }
                let below = matches!(y.k, HK::Int(n) if n < 0) || matches!(&y.k, HK::Neg(_));
                if (t, y.ty) == (INT, INT) && !below {
                    return mk(Bi::IntPow, vec![x, y], INT);
                }
                mk(Bi::Pow, vec![to_float(x), to_float(y)], FLOAT)
            }
            "pow" | "atan2" => {
                let v = self.args(n, a, &[FLOAT, FLOAT], sp)?;
                mk(if n == "pow" { Bi::Pow } else { Bi::Atan2 }, v, FLOAT)
            }
            "hash" => {
                one(1)?;
                let h = self.expr(&a[0].e, None)?;
                if !matches!(h.ty, INT | STR) {
                    return Err(self.op_err(sp, "hash", h.ty));
                }
                mk(Bi::Hash, vec![h], INT)
            }
            "to_json" => {
                one(1)?;
                let h = self.expr(&a[0].e, None)?;
                if h.ty == VOID {
                    return Err(self.op_err(sp, n, h.ty));
                }
                self.shown(h.ty, a[0].e.span)?;
                mk(Bi::ToJson, vec![h], STR)
            }
            "from_json" => {
                let t = match a {
                    [_, t] => type_arg(&t.e),
                    _ => None,
                };
                let Some(t) = t else {
                    return Err(Diag::new("E023", sp, "usage: `from_json(text, Record)`; the second part is a type, such as `[Record]` or `{str: int}`"));
                };
                let t = self.ty(&t)?;
                if let Some(m) = self.no_json(t) {
                    return Err(Diag::new("E022", a[1].e.span, m));
                }
                let h = self.expr_as(&a[0].e, STR)?;
                mk(Bi::FromJson, vec![h, HExpr { k: HK::Int(t as i64), ty: INT, span: sp }], t)
            }
            "json_parts" => {
                let v = self.args(n, a, &[STR], sp)?;
                let t = self.types.map(STR, STR);
                mk(Bi::JsonParts, v, t)
            }
            "time" | "time_ms" | "format_time" | "format_time_ms" => {
                let make = n.starts_with("format");
                let unit = if n.ends_with("_ms") { 1 } else { 1000 };
                if a.is_empty() || a.len() > 2 {
                    let u = if make { "format_time(seconds, \"%Y-%m-%d %H:%M:%S\")" } else { "time(text)` or `time(text, \"%d/%b/%Y:%H:%M:%S %z\")" };
                    return Err(Diag::new("E023", sp, format!("usage: `{}`", u)));
                }
                let x = self.expr_as(&a[0].e, if make { INT } else { STR })?;
                let f = match a.get(1) {
                    Some(f) => self.expr_as(&f.e, STR)?,
                    None => HExpr { k: HK::Str(if make { "%Y-%m-%dT%H:%M:%SZ" } else { "" }.into()), ty: STR, span: sp },
                };
                if let HK::Str(s) = &f.k {
                    if let Some(c) = crate::rt::time::unknown(s) {
                        return Err(Diag::new("E022", f.span, format!("a time format has no `%{}`", c)).note(None, "it has %Y %m %d %H %M %S %f (fraction) %z (offset) %b (Dec) %a (Mon) %y %e %I %p %j %s (seconds since 1970) %F %T"));
                    }
                }
                mk(if make { Bi::FormatTime } else { Bi::Time }, vec![x, f, HExpr { k: HK::Int(unit), ty: INT, span: sp }], if make { STR } else { INT })
            }
            "now" | "now_ms" => {
                self.args(n, a, &[], sp)?;
                // What it says isn't in any key, so a `flow` that asks can't be reused.
                self.flows.iter_mut().for_each(|f| f.opens = true);
                self.effects.push((self.cur, 't', sp, None, inflow));
                mk(Bi::Now, vec![HExpr { k: HK::Int(if n == "now" { 1000 } else { 1 }), ty: INT, span: sp }], INT)
            }
            "read" => {
                let v = self.args(n, a, &[STR], sp)?;
                self.effects.push((self.cur, 'r', sp, Some(self.text(a[0].e.span).to_string()), inflow));
                self.flows.iter_mut().for_each(|f| f.opens = true);
                mk(Bi::Read, v, STR)
            }
            "files" => {
                // `files("dir/**", hidden: true)`
                let last = a.last().filter(|x| x.name.as_ref().is_some_and(|n| n.s == "hidden"));
                let mut v = self.args(n, &a[..a.len() - last.is_some() as usize], &[STR], sp)?;
                v.push(match last {
                    Some(x) => self.expr_as(&x.e, BOOL)?,
                    None => HExpr { k: HK::Bool(false), ty: BOOL, span: sp },
                });
                self.effects.push((self.cur, 'r', sp, Some(self.text(a[0].e.span).to_string()), inflow));
                self.flows.iter_mut().for_each(|f| f.opens = true);
                let t = self.types.intern(T::Array(STR));
                mk(Bi::Files, v, t)
            }
            "write" | "append" => {
                let v = self.args(n, a, &[STR, STR], sp)?;
                let to = self.target(&v[0]).filter(|p| !p.is_empty() && !p.starts_with('\0')).map(|p| p.replace('\0', "*"));
                self.outs.push((sp, to));
                self.effects.push((self.cur, 'w', sp, Some(self.text(a[0].e.span).to_string()), inflow));
                mk(if n == "write" { Bi::Write } else { Bi::Append }, v, VOID)
            }
            "fail" | "panic" => {
                let v = self.args(n, a, &[STR], sp)?;
                mk(Bi::Fail, v, VOID)
            }
            "json" | "csv" | "lines" | "scan" | "blocks" => Err(Diag::new("E022", sp, format!("`{}` is a stream of records; loop over it", n)).note(None, "`flow r in json(path, Record) { ... }`, or `[r.field for r in json(path, Record)]` for an array")),
            // As a value, or with a step: the numbers in an array.
            "range" if matches!(a.len(), 1..=3) => {
                let e = |k| Expr { k, span: sp };
                let bin = |op, a: Expr, b: Expr| Expr { k: ExprKind::Bin(op, Box::new(a), Box::new(b)), span: sp };
                let x = || e(ExprKind::Name("range at".into()));
                let lo = if a.len() == 1 { e(ExprKind::Int(0)) } else { a[0].e.clone() };
                let hi = a[(a.len() > 1) as usize].e.clone();
                let step = match a.get(2).map(|s| &s.e.k) {
                    None => Some(1),
                    Some(ExprKind::Int(k)) if *k != 0 => Some(*k),
                    Some(ExprKind::Neg(k)) => if let ExprKind::Int(k @ 1..) = k.k { Some(-k) } else { None },
                    Some(ExprKind::Int(_)) => return Err(Diag::new("E023", a[2].e.span, "a step of 0 goes nowhere")),
                    _ => None,
                };
                let Some(step) = step else {
                    // Known only when it runs.
                    let up = |s: Expr| self_range(&lo, &hi, s, sp);
                    let s = &a[2].e;
                    let neg = e(ExprKind::Neg(Box::new(s.clone())));
                    let down = {
                        // From `lo` down to `hi`: the same steps up from `-lo` to `-hi`.
                        let m = |x: &Expr| e(ExprKind::Neg(Box::new(x.clone())));
                        self_range(&m(&lo), &m(&hi), neg, sp)
                    };
                    let minus = e(ExprKind::Comp(Box::new(e(ExprKind::Neg(Box::new(x())))), vec![Name { s: "range at".into(), span: sp }], Box::new(down), None));
                    let is_up = e(ExprKind::Bin(BinOp::Gt, Box::new(s.clone()), Box::new(e(ExprKind::Int(0)))));
                    return self.expr(&e(ExprKind::If(Box::new(is_up), Box::new(up(s.clone())), Box::new(minus))), want);
                };
                let (up, down) = if step > 0 { (hi, lo.clone()) } else { (lo.clone(), hi) };
                let far = bin(BinOp::Add, bin(BinOp::Sub, up, down), e(ExprKind::Int(step.abs() - 1)));
                let n = e(ExprKind::Call(Box::new(e(ExprKind::Name("int".into()))), vec![Arg { name: None, mutable: None, e: bin(BinOp::Div, far, e(ExprKind::Int(step.abs()))) }]));
                let v = bin(BinOp::Add, lo, bin(BinOp::Mul, x(), e(ExprKind::Int(step))));
                let all = ExprKind::Comp(Box::new(v), vec![Name { s: "range at".into(), span: sp }], Box::new(e(ExprKind::Range(Box::new(e(ExprKind::Int(0))), Box::new(n), false))), None);
                self.expr(&e(all), want)
            }
            "println" => Err(Diag::new("E020", ns, "there is no `println`; `print` ends the line").fix("use `print`", ns, "print")),
            // As in Python, a list of pairs.
            "sorted" if !a.is_empty() && pairs(&a[0].e) && self.expr(&a[0].e, None).is_ok_and(|h| matches!(self.types.get(h.ty), T::Map(..))) => {
                let call = |n: &str, a: Vec<Arg>| Expr { k: ExprKind::Call(Box::new(Expr { k: ExprKind::Name(n.into()), span: ns }), a), span: sp };
                self.expr(&call("list", vec![Arg { name: None, mutable: None, e: call("sorted map", a.to_vec()) }]), want)
            }
            "sorted" | "sorted map" | "sum" if !a.is_empty() => {
                let n = if n == "sorted map" { "sorted" } else { n };
                let rest: Vec<Arg> = a[1..].to_vec();
                if n == "sum" {
                    if let ExprKind::Comp(x, names, it, c) = &a[0].e.k {
                        // `sum(r.ok for r in rows)` counts.
                        if self.expr(&a[0].e, None).is_ok_and(|h| self.types.get(h.ty) == T::Array(BOOL)) {
                            let one = Expr { k: ExprKind::Call(Box::new(Expr { k: ExprKind::Name("int".into()), span: x.span }), vec![Arg { name: None, mutable: None, e: (**x).clone() }]), span: x.span };
                            let e = Expr { k: ExprKind::Comp(Box::new(one), names.clone(), it.clone(), c.clone()), span: sp };
                            return self.method(&e, &Name { s: n.into(), span: ns }, &rest, sp);
                        }
                    }
                }
                let mut from = a[0].e.clone();
                if n == "sorted" && !rest.is_empty() && !pairs(&from) {
                    let t = self.expr(&from, None)?.ty;
                    if matches!(self.types.get(t), T::Map(..)) {
                        // Over a map or a set: its keys.
                        from = Expr { span: from.span, k: ExprKind::Call(Box::new(Expr { k: ExprKind::Name("list".into()), span: ns }), vec![Arg { name: None, mutable: None, e: from }]) };
                    }
                }
                self.stable = n == "sorted";
                let r = self.method(&from, &Name { s: n.into(), span: ns }, &rest, sp);
                self.stable = false;
                let r = r?;
                if let T::Map(k, v) = self.types.get(r.ty) {
                    // A sorted set is an array, and so are the sorted keys of a map.
                    if v == BOOL || !pairs(&a[0].e) {
                        return Ok(self.keys(r, k));
                    }
                }
                Ok(r)
            }
            "open" => Err(Diag::new("E020", ns, "there is no `open`").note(None, "`for line in lines(path)` goes over the lines, `read(path)` gives the whole text, `write(path, text)` makes a file")),
            _ => {
                let d = Diag::new("E020", ns, format!("there is no function `{}`", n));
                Err(match closest(n, self.fn_ids.keys().map(|s| s.as_str()).chain(BUILTINS.iter().copied())) {
                    Some(c) => d.fix(format!("use `{}`", c), ns, c),
                    None if self.struct_ids.contains_key(n) => d.note(None, format!("to make a `{0}`, write `{0} {{ field: value }}`", n)),
                    None => d,
                })
            }
        }
    }

    fn method(&mut self, o: &Expr, n: &Name, a: &[Arg], sp: Span) -> R<HExpr> {
        let renamed;
        let n = match same_method(&n.s, a.len()) {
            Some(s) => {
                renamed = Name { s: s.into(), span: n.span };
                &renamed
            }
            None => n,
        };
        let mk = |b, v, ty| Ok(HExpr { k: HK::B(b, v), ty, span: sp });
        if let ("get", [name, other]) = (n.s.as_str(), a) {
            // `s.get("fastest", 0)` of a record: the other value if nothing was merged into the field.
            if let (Some(f), ExprKind::Str(..), false) = (field_name(&name.e), &name.e.k, matches!(&o.k, ExprKind::Map(v) if v.is_empty())) {
                let h = self.expr(o, None)?;
                if matches!(self.types.get(h.ty), T::Struct(_)) && self.is_tuple(h.ty).is_none() {
                    let (i, t) = self.field(h.ty, &f)?;
                    let y = self.expr_as(&other.e, t)?;
                    let Some(no) = self.never(h.ty, i) else { return Ok(HExpr { k: HK::Field(Box::new(h), i), ty: t, span: sp }) };
                    let mut s = vec![];
                    let x = self.twice(HExpr { k: HK::Field(Box::new(h), i), ty: t, span: sp }, &mut s);
                    let is = HExpr { k: HK::Bin(BinOp::Eq, Box::new(x.clone()), Box::new(no)), ty: BOOL, span: sp };
                    return Ok(block(s, HExpr { k: HK::If(Box::new(is), Box::new(y), Box::new(x)), ty: t, span: sp }));
                }
            }
        }
        if n.s == "copy" && a.is_empty() {
            let h = self.expr(o, None)?;
            let ty = h.ty;
            return Ok(HExpr { k: HK::B(Bi::Copy, vec![h]), ty, span: sp });
        }
        if n.s == "pop" && is_place(o) {
            let p = self.mut_place(o)?;
            self.changed.entry(p.root).or_default().push(o.span);
            if let T::Array(e) = self.types.get(p.ty) {
                if self.vars[p.root as usize].depth < self.flows.len() {
                    return Err(Diag::new("E030", sp, "a `flow` can't `pop` an outside variable"));
                }
                if let [i] = a {
                    // `xs.pop(0)`
                    let n = Name { s: "remove at".into(), span: n.span };
                    let at = Expr { k: ExprKind::Index(Box::new(o.clone()), Box::new(i.e.clone())), span: sp };
                    let h = self.expr(&at, Some(e))?;
                    let x = self.temp(e, sp);
                    let out = self.method_stmt(o, &n, a, sp)?.unwrap();
                    return Ok(block(vec![HS { k: SK::Let(x, h), span: sp }, HS { k: out, span: sp }], HExpr { k: HK::Var(x), ty: e, span: sp }));
                }
                self.args("pop", a, &[], sp)?;
                return Ok(HExpr { k: HK::Pop(Box::new(p)), ty: e, span: sp });
            }
            if let (T::Map(_, v), 1 | 2) = (self.types.get(p.ty), a.len()) {
                let k = Expr { k: ExprKind::Method(Box::new(o.clone()), Name { s: "get".into(), span: n.span }, a.to_vec()), span: sp };
                let at = Expr { k: ExprKind::Index(Box::new(o.clone()), Box::new(a[0].e.clone())), span: sp };
                let h = self.expr(if a.len() == 1 { &at } else { &k }, Some(v))?;
                let x = self.temp(v, sp);
                let out = self.method_stmt(o, &Name { s: "remove".into(), span: n.span }, &a[..1], sp)?.unwrap();
                return Ok(block(vec![HS { k: SK::Let(x, h), span: sp }, HS { k: out, span: sp }], HExpr { k: HK::Var(x), ty: v, span: sp }));
            }
        }
        let h = self.expr(o, None)?;
        let t = h.ty;
        let m = n.s.as_str();
        let with = |me: &mut Self, b: Bi, want: &[Ty], ty: Ty| -> R<HExpr> {
            let mut v = vec![h.clone()];
            v.extend(me.args(m, a, want, sp)?);
            Ok(HExpr { k: HK::B(b, v), ty, span: sp })
        };
        match self.types.get(t) {
            T::Err => return Err(Diag::new("", sp, "")),
            T::Str => {
                let strs = self.types.array(STR);
                return match m {
                    "len" => with(self, Bi::Chars, &[], INT),
                    "byte_len" => with(self, Bi::Len, &[], INT),
                    "matches" | "replace_all" | "sub" | "find_all" | "find_iter" | "captures" | "split_all" => {
                        if a.len() != if matches!(m, "replace_all" | "sub") { 2 } else { 1 } {
                            let u = if matches!(m, "replace_all" | "sub") { "s.replace_all(r\"(\\d+)-(\\d+)\", \"$2-$1\")".to_string() } else { format!("s.{}(r\"\\d+\")", m) };
                            return Err(Diag::new("E023", sp, format!("usage: `{}`", u)));
                        }
                        let (p, groups) = self.regex(&a[0].e)?;
                        let mut v = vec![h, p];
                        let all = self.types.array(strs);
                        let (b, ty) = match m {
                            "matches" => (Bi::ReMatches, BOOL),
                            "captures" => (Bi::ReGroups, strs),
                            "split_all" => (Bi::ReSplit, strs),
                            "replace_all" | "sub" => {
                                v.push(self.expr_as(&a[1].e, STR)?);
                                // In Python's `sub`, `$` is a plain character.
                                v.push(HExpr { k: HK::Int((m == "sub") as i64), ty: INT, span: sp });
                                (Bi::ReReplace, STR)
                            }
                            // Each match with its groups, the whole of it first.
                            "find_iter" => {
                                v.push(HExpr { k: HK::Int(3), ty: INT, span: sp });
                                (Bi::ReFindAll, all)
                            }
                            // As in Python: the match, its one group, or all its groups.
                            _ => {
                                v.push(HExpr { k: HK::Int(groups.min(2) as i64), ty: INT, span: sp });
                                (Bi::ReFindAll, if groups > 1 { all } else { strs })
                            }
                        };
                        mk(b, v, ty)
                    }
                    "first" => with(self, Bi::StrFirst, &[INT], STR),
                    "last" => with(self, Bi::StrLast, &[INT], STR),
                    "contains" => with(self, Bi::StrContains, &[STR], BOOL),
                    "starts_with" => with(self, Bi::StrStarts, &[STR], BOOL),
                    "ends_with" => with(self, Bi::StrEnds, &[STR], BOOL),
                    "find" | "index" => with(self, Bi::StrFind, &[STR], INT),
                    "split" | "rsplit" if a.len() == 2 => {
                        let x = self.expr_as(&a[0].e, STR)?;
                        let ExprKind::Int(n @ 1..) = a[1].e.k else { return Err(Diag::new("E023", a[1].e.span, "write the number of cuts out, as in `s.split(\" \", 1)`")) };
                        let n = HExpr { k: HK::Int(if m == "split" { n } else { -n }), ty: INT, span: sp };
                        mk(Bi::StrSplitN, vec![h, x, n], strs)
                    }
                    "split" | "rsplit" => with(self, Bi::StrSplit, &[STR], strs),
                    "count" => with(self, Bi::StrCount, &[STR], INT),
                    "rfind" => with(self, Bi::StrRFind, &[STR], INT),
                    "title" => with(self, Bi::StrTitle, &[], STR),
                    "capitalize" => {
                        self.args(m, a, &[], sp)?;
                        mk(Bi::StrTurn, vec![h, HExpr { k: HK::Int(0), ty: INT, span: sp }], STR)
                    }
                    "zfill" | "rjust" | "ljust" | "center" if a.len() == 1 || a.len() == 2 && m != "zfill" => {
                        let w = self.expr_as(&a[0].e, INT)?;
                        let fill = match a.get(1) {
                            Some(x) => self.expr_as(&x.e, STR)?,
                            None => HExpr { k: HK::Str(if m == "zfill" { "0" } else { " " }.into()), ty: STR, span: sp },
                        };
                        let how = match m { "zfill" => 0, "rjust" => 1, "ljust" => 2, _ => 3 };
                        mk(Bi::StrPad, vec![h, w, fill, HExpr { k: HK::Int(how), ty: INT, span: sp }], STR)
                    }
                    "strip" | "lstrip" | "rstrip" => {
                        let set = if a.is_empty() { HExpr { k: HK::Str(String::new()), ty: STR, span: sp } } else { self.args(m, a, &[STR], sp)?.remove(0) };
                        let ends = HExpr { k: HK::Int(match m { "strip" => 3, "lstrip" => 1, _ => 2 }), ty: INT, span: sp };
                        mk(Bi::StrStrip, vec![h, set, ends], STR)
                    }
                    "isdigit" | "isnumeric" | "isdecimal" | "isalpha" | "isalnum" | "isupper" | "islower" | "isspace" => {
                        self.args(m, a, &[], sp)?;
                        let k = match m { "isalpha" => 1, "isalnum" => 2, "isupper" => 3, "islower" => 4, "isspace" => 5, _ => 0 };
                        mk(Bi::StrIs, vec![h, HExpr { k: HK::Int(k), ty: INT, span: sp }], BOOL)
                    }
                    // `", ".join(xs)`
                    "join" if a.len() == 1 => {
                        let xs = self.expr(&a[0].e, None)?;
                        if xs.ty == strs {
                            return mk(Bi::ArrJoin, vec![xs, h], STR);
                        }
                        Err(Diag::new("E024", n.span, format!("`join` needs an array of str, not {}", self.types.name(xs.ty))).note(None, "`\", \".join([str(x) for x in xs])`"))
                    }
                    "lines" => with(self, Bi::StrLines, &[], strs),
                    "words" => with(self, Bi::StrWords, &[], strs),
                    "trim" => with(self, Bi::StrTrim, &[], STR),
                    "lower" => with(self, Bi::StrLower, &[], STR),
                    "upper" => with(self, Bi::StrUpper, &[], STR),
                    "replace" => with(self, Bi::StrReplace, &[STR, STR], STR),
                    "repeat" => with(self, Bi::StrRepeat, &[INT], STR),
                    "byte" => with(self, Bi::StrByte, &[INT], INT),
                    "int_or" => with(self, Bi::IntOr, &[INT], INT),
                    "float_or" => with(self, Bi::FloatOr, &[FLOAT], FLOAT),
                    "int" => mk(Bi::ToInt, vec![h], INT),
                    "float" => mk(Bi::ToFloat, vec![h], FLOAT),
                    _ => Err(self.no_method(t, n)),
                };
            }
            T::Array(e) => {
                let num = matches!(e, INT | FLOAT);
                return match m {
                    "len" => with(self, Bi::Len, &[], INT),
                    // Without a count it is the element itself, checked like an index.
                    "first" | "last" if a.is_empty() => {
                        let n = |i| HExpr { k: HK::Int(i), ty: INT, span: sp };
                        let one = HExpr { k: HK::B(if m == "last" { Bi::ArrLast } else { Bi::ArrFirst }, vec![h, n(1)]), ty: t, span: sp };
                        Ok(HExpr { k: HK::Index(Box::new(one), Box::new(n(0))), ty: e, span: sp })
                    }
                    "first" => with(self, Bi::ArrFirst, &[INT], t),
                    "last" => with(self, Bi::ArrLast, &[INT], t),
                    "contains" => with(self, Bi::ArrContains, &[e], BOOL),
                    "index_of" | "index" => with(self, Bi::ArrIndexOf, &[e], INT),
                    "join" if e == STR => with(self, Bi::ArrJoin, &[STR], STR),
                    "sum" if num => with(self, Bi::ArrSum, &[], e),
                    "max" if num || e == STR => with(self, Bi::ArrMax, &[], e),
                    "min" if num || e == STR => with(self, Bi::ArrMin, &[], e),
                    "sorted" => {
                        let (it, keys, flip) = self.sort_keys(a, e, sp)?;
                        let tmp = self.temp(t, sp);
                        let p = Place { root: tmp, proj: vec![], ty: t, span: sp };
                        let mut s = vec![HS { k: SK::Let(tmp, h), span: sp }, HS { k: SK::Sort(p.clone(), it, keys), span: sp }];
                        if flip {
                            s.insert(1, HS { k: SK::Reverse(p.clone()), span: sp });
                            s.push(HS { k: SK::Reverse(p), span: sp });
                        }
                        Ok(HExpr { k: HK::Block(s, Box::new(HExpr { k: HK::Var(tmp), ty: t, span: sp })), ty: t, span: sp })
                    }
                    "sum" | "max" | "min" | "join" => Err(Diag::new("E024", n.span, format!("`{}` works on arrays of {}, not {}", m, if m == "join" { "str" } else { "int or float" }, self.types.name(t)))),
                    "map" | "filter" | "reduce" | "forEach" | "iter" => Err(Diag::new("E024", n.span, format!("there is no `{}`", m)).note(None, "use a comprehension: `[f(x) for x in xs if keep(x)]`, or a loop")),
                    _ => Err(self.no_method(t, n)),
                };
            }
            T::Map(k, v) => {
                let vs = self.types.array(v);
                let with = |me: &mut Self, b: Bi, want: &[Ty], ty: Ty| -> R<HExpr> {
                    let mut all = vec![h.clone()];
                    let v = me.args(m, a, want, sp)?;
                    for (i, x) in v.into_iter().enumerate() {
                        all.push(if i == 0 && want[0] == k { me.pack(x) } else { x });
                    }
                    Ok(HExpr { k: HK::B(b, all), ty, span: sp })
                };
                return match m {
                    "len" => with(self, Bi::Len, &[], INT),
                    "get" if a.len() == 1 => Err(Diag::new("E023", sp, "`get` needs a value to use when the key is missing").fix("add one", Span { lo: sp.hi - 1, hi: sp.hi - 1 }, ", 0")),
                    "get" => with(self, Bi::MapGetOr, &[k, v], v),
                    "has" | "contains" | "contains_key" => with(self, Bi::MapHas, &[k], BOOL),
                    "items" => {
                        self.args(m, a, &[], sp)?;
                        Ok(h)
                    }
                    "keys" => {
                        self.args(m, a, &[], sp)?;
                        Ok(self.keys(h, k))
                    }
                    "values" => with(self, Bi::MapValues, &[], vs),
                    "sorted" | "top" | "most_common" | "first" => self.map_sorted(h, k, v, m, a, sp),
                    _ => Err(self.no_method(t, n)),
                };
            }
            _ => {}
        }
        Err(self.no_method(t, n))
    }
    fn no_method(&self, t: Ty, n: &Name) -> Diag {
        let list: &[&str] = match self.types.get(t) {
            T::Str => STR_METHODS,
            T::Array(_) => &ARR_METHODS[..],
            T::Map(..) => &["len", "get", "has", "keys", "values", "sorted", "top", "first", "remove", "clear"],
            _ => &[],
        };
        let alias = match n.s.as_str() {
            "length" | "size" | "count" => Some("len"),
            "strip" => Some("trim"),
            "toLowerCase" | "to_lower" | "to_lowercase" => Some("lower"),
            "toUpperCase" | "to_upper" | "to_uppercase" => Some("upper"),
            "startswith" | "startsWith" => Some("starts_with"),
            "endswith" | "endsWith" => Some("ends_with"),
            "indexOf" | "index" => Some(if matches!(self.types.get(t), T::Str) { "find" } else { "index_of" }),
            "includes" => Some("contains"),
            "take" => Some("first"),
            "match_all" | "scan" => Some("find_all"),
            "gsub" | "replaceAll" | "replace_re" => Some("replace_all"),
            "is_match" | "test" | "search" => Some("matches"),
            "match" | "groups" | "exec" => Some("captures"),
            _ => None,
        };
        let d = Diag::new("E024", n.span, format!("{} has no method `{}`", self.types.name(t), n.s));
        match alias.filter(|a| list.contains(a)).map(|s| s.to_string()).or_else(|| closest(&n.s, list.iter().copied())) {
            Some(c) => d.fix(format!("use `{}`", c), n.span, c),
            None if list.is_empty() => d,
            None => d.note(None, format!("its methods: {}", list.join(", "))),
        }
    }
}

const METHODS: &[&str] = &["len", "contains", "starts_with", "ends_with", "find", "split", "lines", "words", "trim", "lower", "upper", "replace", "repeat", "byte", "int_or", "float_or", "int", "float", "first", "last", "sum", "max", "min", "keys", "values", "pop", "sorted"];
const STR_METHODS: &[&str] = &["len", "contains", "starts_with", "ends_with", "find", "rfind", "count", "split", "rsplit", "split_all", "lines", "words", "trim", "strip", "lower", "upper", "title", "replace", "replace_all", "repeat", "first", "last", "matches", "captures", "find_all", "find_iter", "join", "byte", "int_or", "float_or", "int", "float"];
const ARR_METHODS: &[&str] = &["len", "push", "pop", "first", "last", "contains", "index_of", "join", "sum", "max", "min", "sort", "sorted", "reverse", "clear", "remove"];
const BUILTINS: &[&str] = &["print", "eprint", "len", "int", "float", "str", "abs", "min", "max", "sqrt", "floor", "ceil", "round", "exp", "ln", "log10", "log2", "sin", "cos", "tan", "atan2", "pow", "hash", "to_json", "from_json", "json_parts", "time", "time_ms", "format_time", "now", "read", "files", "write", "append", "fail"];

fn join(a: &Merge, b: &Merge) -> Option<Merge> {
    use Merge::*;
    Some(match (a, b) {
        (Keep, x) | (x, Keep) => x.clone(),
        (Struct(x), Struct(y)) => Struct(x.iter().zip(y).map(|(x, y)| join(x, y)).collect::<Option<Vec<_>>>()?),
        (Arr(x), Arr(y)) => Arr(Box::new(join(x, y)?)),
        (Map(x), Map(y)) => Map(Box::new(join(x, y)?)),
        (x, y) if x == y => x.clone(),
        _ => return None,
    })
}

/// The variable a value is part of, if it is one.
pub fn root_var(e: &HExpr) -> Option<VarId> {
    match &e.k {
        HK::Var(v) => Some(*v),
        HK::Field(a, _) | HK::Index(a, _) | HK::MapGet(a, _) => root_var(a),
        _ => None,
    }
}

fn returns(b: &Block) -> bool {
    match b.stmts.last().map(|s| &s.k) {
        Some(StmtKind::Return(_)) => true,
        Some(StmtKind::If(_, a, Some(b))) => returns(a) && returns(b),
        Some(StmtKind::While(c, b)) => matches!(c.k, ExprKind::Bool(true)) && !has_break(b),
        Some(StmtKind::Expr(e)) => matches!(&e.k, ExprKind::Call(f, _) if matches!(&f.k, ExprKind::Name(n) if n == "fail" || n == "panic")),
        _ => false,
    }
}
fn has_break(b: &Block) -> bool {
    b.stmts.iter().any(|s| match &s.k {
        StmtKind::Break => true,
        StmtKind::If(_, a, b) => has_break(a) || b.as_ref().is_some_and(has_break),
        _ => false,
    })
}

/// The numbers from `lo` to `hi` in steps of `step`, which is more than 0.
fn self_range(lo: &Expr, hi: &Expr, step: Expr, span: Span) -> Expr {
    let e = |k| Expr { k, span };
    let bin = |op, a: Expr, b: Expr| e(ExprKind::Bin(op, Box::new(a), Box::new(b)));
    let far = bin(BinOp::Sub, bin(BinOp::Add, bin(BinOp::Sub, hi.clone(), lo.clone()), step.clone()), e(ExprKind::Int(1)));
    let n = e(ExprKind::Call(Box::new(e(ExprKind::Name("int".into()))), vec![Arg { name: None, mutable: None, e: bin(BinOp::Div, far, step.clone()) }]));
    let v = bin(BinOp::Add, lo.clone(), bin(BinOp::Mul, e(ExprKind::Name("range step".into())), step));
    e(ExprKind::Comp(Box::new(v), vec![Name { s: "range step".into(), span }], Box::new(e(ExprKind::Range(Box::new(e(ExprKind::Int(0))), Box::new(n), false))), None))
}

/// `r.ms > best[k].ms` in front of `best[k] = r` is true when nothing is there yet: the first record of a
/// group goes in, also when what it is compared by is below zero.
fn first_goes_in(c: &Expr, l: &Expr, only: Option<&Name>) -> Expr {
    let e = |k| Expr { k, span: c.span };
    match &c.k {
        ExprKind::Bin(op @ (BinOp::And | BinOp::Or), a, b) => e(ExprKind::Bin(*op, Box::new(first_goes_in(a, l, only)), Box::new(first_goes_in(b, l, only)))),
        ExprKind::Bin(BinOp::Gt | BinOp::Ge | BinOp::Lt | BinOp::Le, a, b) if [a, b].iter().any(|x| matches!(&x.k, ExprKind::Field(o, f) if same_expr(o, l) && only.is_none_or(|n| n.s == f.s))) => {
            let ExprKind::Index(m, k) = &l.k else { return c.clone() };
            let has = e(ExprKind::Method(m.clone(), Name { s: "has".into(), span: c.span }, vec![Arg { name: None, mutable: None, e: (**k).clone() }]));
            e(ExprKind::Bin(BinOp::Or, Box::new(e(ExprKind::Not(Box::new(has)))), Box::new(c.clone())))
        }
        _ => c.clone(),
    }
}
