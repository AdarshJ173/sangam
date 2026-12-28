//! Runs `flow` loops: fixed chunks, any number of threads, merges in chunk order.

use super::arena::Arena;
use super::ctx::Ctx;
use super::file::{populate, Map as FMap, Texts};
use super::scan::{locate, Plan, Scanner};
use super::simd::find1;
use super::value::*;
use super::{FlowRt, Shared};
use crate::cache::{self, Hash};
use crate::hir::*;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};

/// Where the file chunk that starts at `at` ends, before moving on to a line end. Chunks are small at
/// first, so that small files spread over the cores, and larger later, so that there are fewer
/// results to merge. Fixed by position alone: appending to a file never moves a boundary.
pub fn grid(at: usize) -> usize {
    let size = if at < 64 << 20 { 4 << 20 } else { 8 << 20 };
    (at / size + 1) * size
}

impl Ops<'_> {
    /// The value that merging leaves unchanged. `from` is the outside value, for array lengths.
    pub unsafe fn identity(&self, m: &Merge, ty: Ty, from: *const i64, o: *mut i64, a: *mut Arena) {
        let f = ty == FLOAT;
        *o = match m {
            Merge::Keep => {
                if from.is_null() {
                    return self.init(ty, o, a);
                }
                std::ptr::copy_nonoverlapping(from, o, self.t.words(ty));
                return;
            }
            Merge::Add | Merge::Or => 0,
            Merge::Mul => if f { 1f64.to_bits() as i64 } else { 1 },
            Merge::Max | Merge::Min if ty == STR => return self.init(ty, o, a),
            Merge::Max => if f { f64::NEG_INFINITY.to_bits() as i64 } else { i64::MIN },
            Merge::Min => if f { f64::INFINITY.to_bits() as i64 } else { i64::MAX },
            Merge::And => if ty == BOOL { 1 } else { -1 },
            Merge::Last | Merge::First | Merge::Best(..) => return self.init(ty, o, a),
            Merge::Push => {
                let T::Array(e) = self.t.get(ty) else { unreachable!() };
                new_arr(a, 0, 0, self.t.stride(e)) as i64
            }
            Merge::Map(v) => {
                let h = new_map(a);
                (*h).merge = &**v;
                h as i64
            }
            Merge::Slot => *from,
            Merge::Struct(v) => {
                let T::Struct(s) = self.t.get(ty) else { unreachable!() };
                let mut at = 0;
                for (m, f) in v.iter().zip(&self.t.structs[s as usize].fields) {
                    self.identity(m, f.ty, if from.is_null() { from } else { from.add(at) }, o.add(at), a);
                    at += self.t.words(f.ty);
                }
                return;
            }
            Merge::Arr(m) => {
                let T::Array(e) = self.t.get(ty) else { unreachable!() };
                let st = self.t.stride(e);
                if from.is_null() {
                    *o = new_arr(a, 0, 0, st) as i64;
                    return;
                }
                let h = &*(*from as *const Arr);
                let n = new_arr(a, h.len, h.len, st);
                if matches!(**m, Merge::Add | Merge::Or) {
                    std::ptr::write_bytes((*n).data, 0, h.len * st);
                } else {
                    for i in 0..h.len {
                        if st == 1 {
                            let mut w = 0i64;
                            self.identity(m, e, std::ptr::null(), &mut w, a);
                            *(*n).data.add(i) = w as u8;
                        } else {
                            self.identity(m, e, h.data.add(i * st) as _, (*n).data.add(i * st) as _, a);
                        }
                    }
                }
                n as i64
            }
        };
    }

    /// Merges the private value `s` into `d`. Returns false on integer overflow.
    pub unsafe fn merge(&self, m: &Merge, ty: Ty, d: *mut i64, s: *const i64, a: *mut Arena) -> bool {
        if ty == STR && matches!(m, Merge::Max | Merge::Min) {
            let (x, y) = (str_of(d), str_of(s));
            if !y.is_empty() && (x.is_empty() || if *m == Merge::Max { y > x } else { y < x }) {
                self.copy(ty, s, d, a, true);
            }
            return true;
        }
        let (x, y) = (*d, *s);
        let (fx, fy) = (f64::from_bits(x as u64), f64::from_bits(y as u64));
        let f = ty == FLOAT;
        let fb = |v: f64| v.to_bits() as i64;
        *d = match m {
            Merge::Keep | Merge::Slot => return true,
            Merge::Add if f => fb(fx + fy),
            Merge::Add => match x.checked_add(y) { Some(v) => v, None => return false },
            Merge::Mul if f => fb(fx * fy),
            Merge::Mul => match x.checked_mul(y) { Some(v) => v, None => return false },
            Merge::Max if f => fb(if fx > fy { fx } else { fy }),
            Merge::Max => x.max(y),
            Merge::Min if f => fb(if fx < fy { fx } else { fy }),
            Merge::Min => x.min(y),
            Merge::Or => x | y,
            Merge::And => x & y,
            Merge::Last => {
                self.copy(ty, s, d, a, true);
                return true;
            }
            Merge::First | Merge::Best(..) => unreachable!("these are only for map entries"),
            Merge::Push => {
                let T::Array(e) = self.t.get(ty) else { unreachable!() };
                let (dh, sh) = (&mut *(x as *mut Arr), &*(y as *const Arr));
                let st = self.t.stride(e);
                if sh.len == 0 {
                    return true;
                }
                if dh.len + sh.len > dh.cap {
                    grow(dh, st, dh.len + sh.len);
                }
                if self.t.has_heap(e) {
                    for i in 0..sh.len {
                        self.copy(e, sh.data.add(i * st) as _, dh.data.add((dh.len + i) * st) as _, dh.arena, true);
                    }
                } else {
                    std::ptr::copy_nonoverlapping(sh.data, dh.data.add(dh.len * st), sh.len * st);
                }
                dh.len += sh.len;
                return true;
            }
            Merge::Struct(v) => {
                let T::Struct(st) = self.t.get(ty) else { unreachable!() };
                let mut at = 0;
                for (m, f) in v.iter().zip(&self.t.structs[st as usize].fields) {
                    if !self.merge(m, f.ty, d.add(at), s.add(at), a) {
                        return false;
                    }
                    at += self.t.words(f.ty);
                }
                return true;
            }
            Merge::Arr(m) => {
                let T::Array(e) = self.t.get(ty) else { unreachable!() };
                let st = self.t.stride(e);
                let (dh, sh) = (&*(x as *const Arr), &*(y as *const Arr));
                for i in 0..sh.len.min(dh.len) {
                    if st == 1 {
                        let (mut x, y) = (*dh.data.add(i) as i64, *sh.data.add(i) as i64);
                        self.merge(m, e, &mut x, &y, dh.arena);
                        *dh.data.add(i) = x as u8;
                    } else if !self.merge(m, e, dh.data.add(i * st) as _, sh.data.add(i * st) as _, dh.arena) {
                        return false;
                    }
                }
                return true;
            }
            Merge::Map(m) => {
                return self.merge_entries(m, ty, x as *mut Map, y as *const Map, 0, (*(y as *const Map)).used);
            }
        };
        true
    }
    /// Merges entries `lo..hi` of the private map `s` into `d`.
    unsafe fn merge_entries(&self, m: &Merge, ty: Ty, d: *mut Map, s: *const Map, lo: usize, hi: usize) -> bool {
        let T::Map(k, v) = self.t.get(ty) else { unreachable!() };
        let (dh, sh) = (&mut *d, &*s);
        let (kw, ew) = (self.t.words(k), self.entry_words(k, v));
        let is = k == STR;
        // A key seen for the first time takes the value as it is, unless the value is a struct whose
        // untouched fields need their defaults.
        let plain = !matches!(m, Merge::Struct(_));
        for i in lo..hi {
            let p = sh.entry(i, ew);
            if *p == 0 {
                continue;
            }
            let (q, new) = dh.slot(is, *p.add(1) as i64, if is { *p.add(2) as i64 } else { 0 }, ew, true);
            let (dv, sv) = (q.add(1 + kw) as *mut i64, p.add(1 + kw) as *const i64);
            if new && plain {
                self.copy(v, sv, dv, dh.arena, true);
                continue;
            }
            if new {
                self.fresh(dh, v, dv);
            }
            let takes = match *m {
                Merge::Last => Some(true),
                Merge::First | Merge::Best(..) if new => Some(true),
                Merge::First => Some(false),
                Merge::Best(at, ty, less, equal) => {
                    let (a, b) = (sv.add(at), dv.add(at) as *const i64);
                    let (a, b) = if less { (b, a) } else { (a, b) };
                    Some(match ty {
                        FLOAT => {
                            let (a, b) = (f64::from_bits(*a as u64), f64::from_bits(*b as u64));
                            a > b || equal && a == b
                        }
                        STR => str_of(a) > str_of(b) || equal && str_of(a) == str_of(b),
                        _ => *a > *b || equal && *a == *b,
                    })
                }
                _ => None,
            };
            if let Some(t) = takes {
                if t {
                    self.copy(v, sv, dv, dh.arena, true);
                }
            } else if !self.merge(m, v, dv, sv, dh.arena) {
                return false;
            }
        }
        true
    }
}

// ---- threads ----

type Job = &'static (dyn Fn(&mut Ctx) + Sync);
struct Pool {
    m: Mutex<(u64, Option<Job>, usize)>,
    go: Condvar,
    done: Condvar,
    threads: usize,
}
static POOL: OnceLock<Pool> = OnceLock::new();

fn pool(sh: &'static Shared) -> &'static Pool {
    POOL.get_or_init(|| {
        let n = sh.threads.max(1) - 1;
        for _ in 0..n {
            std::thread::Builder::new().stack_size(16 << 20).spawn(move || {
                let mut ctx = Ctx::new(sh, true);
                ctx.stack_limit = &ctx as *const _ as u64 - (15 << 20);
                let mut seen = 0;
                let p = loop {
                    if let Some(p) = POOL.get() {
                        break p;
                    }
                    std::thread::yield_now();
                };
                loop {
                    let job = {
                        let mut g = p.m.lock().unwrap();
                        while g.0 == seen {
                            g = p.go.wait(g).unwrap();
                        }
                        seen = g.0;
                        g.1.unwrap()
                    };
                    job(&mut ctx);
                    let mut g = p.m.lock().unwrap();
                    g.2 -= 1;
                    if g.2 == 0 {
                        p.done.notify_all();
                    }
                }
            }).expect("can't start a thread");
        }
        Pool { m: Mutex::new((0, None, 0)), go: Condvar::new(), done: Condvar::new(), threads: n }
    })
}
/// Runs `f` on every thread, the caller included, and waits for all of them.
pub fn everywhere(sh: &'static Shared, me: &mut Ctx, f: &(dyn Fn(&mut Ctx) + Sync)) {
    let p = pool(sh);
    if p.threads == 0 {
        return f(me);
    }
    // The job can't outlive this call: it returns only after the last thread is done with it.
    let job: Job = unsafe { std::mem::transmute(f) };
    {
        let mut g = p.m.lock().unwrap();
        g.0 += 1;
        g.1 = Some(job);
        g.2 = p.threads;
        p.go.notify_all();
    }
    f(me);
    let mut g = p.m.lock().unwrap();
    while g.2 > 0 {
        g = p.done.wait(g).unwrap();
    }
    g.1 = None;
}

#[derive(Default)]
struct Slot {
    acc: usize,
    trap: Option<(u64, i64, i64, i64, Option<String>)>,
    skipped: u64,
    first: usize,
    /// When a thread's chunks share their result: which entries of each map are new in this one.
    fresh: Vec<(usize, usize)>,
}

type FlowFn = extern "C" fn(*mut Ctx, usize, i64, i64, i64, i64) -> u64;

struct Run {
    /// Skipped lines, and where the first of them is.
    skipped: Vec<(u64, usize)>,
    /// The combined private result.
    tot: *mut i64,
    /// What to store: the result before the last chunk and at the end.
    packed: [Option<Vec<u64>>; 2],
}

/// Runs chunks `from..n` and combines their results in order, after those in `start` if there are
/// any. The outside variables aren't touched yet. None after a trap.
unsafe fn drive(ctx: &mut Ctx, id: usize, from: usize, n: usize, mut start: Option<*mut i64>, env: i64, acc: *mut i64, quick: bool, keep: bool, turn: usize, may_group: bool, arg: &(dyn Fn(&mut Ctx, usize, &mut Option<Box<Scanner>>) -> Result<(i64, i64), String> + Sync)) -> Option<Run> {
    // Workers may remember things about texts in memory that is used again by now.
    super::file::changed(true);
    let sh = ctx.shared;
    let fl = &sh.flows[id];
    let ops = Ops { t: &sh.types, flat: false };
    let words: usize = fl.accs.iter().map(|a| ops.t.words(a.0)).sum();
    let slots: Vec<Mutex<Slot>> = (from..n).map(|_| Mutex::new(Slot::default())).collect();
    let next = AtomicUsize::new(from);
    let stop = AtomicUsize::new(usize::MAX);
    let odd = std::sync::atomic::AtomicBool::new(false);
    let accp = acc as usize;
    let enter: FlowFn = std::mem::transmute(sh.enter);
    let alone = quick || n - from <= 1 || ctx.worker;
    let me = ctx as *mut Ctx as usize;
    // Where order doesn't matter, a thread adds all its chunks to one private result, so that fewer
    // have to be combined. Which chunk a map key first came up in is written down, and the keys end
    // up in the same order as if every chunk had its own. An overflow might depend on the order; the
    // additions are watched, and if they get near one everything runs again chunk by chunk.
    let grouped = !alone && start.is_none() && fl.ventry == 0 && fl.group && may_group && n - from > 4;
    let sums = Mutex::new(0f64);
    let base = ctx.acc.ptr;
    // Offsets of the maps among the accumulators' words.
    let mut tops = vec![];
    let mut o = 0;
    for (ty, m) in &fl.accs {
        if let Merge::Map(_) = m {
            tops.push(o);
        }
        o += ops.t.words(*ty);
    }
    let work = |c: &mut Ctx| {
        c.sums = 0;
        // This thread's shared result, and whether it is from after the wrap to the first chunks.
        let mut group: Option<(*mut i64, bool)> = None;
        if !alone && c as *mut Ctx as usize != me {
            // Nothing from an earlier flow is needed any more.
            c.acc.reset();
        }
        let mark = c.arena.ptr;
        let mut sc: Option<Box<Scanner>> = None;
        loop {
            let k = next.fetch_add(1, Ordering::Relaxed);
            if k >= n {
                break;
            }
            let i = from + (k - from + turn) % (n - from);
            if i > stop.load(Ordering::Relaxed) {
                continue;
            }
            let wrapped = i < from + turn;
            let own = !grouped || keep && i == n - 1;
            let clean = c.acc.ptr;
            let mut mine = match group {
                Some((m, w)) if !own && w == wrapped => m,
                _ => {
                    let mine = c.acc.alloc(words * 8) as *mut i64;
                    let mut o = 0;
                    for (ty, m) in &fl.accs {
                        ops.identity(m, *ty, (accp as *const i64).add(o), mine.add(o), &mut c.acc);
                        o += ops.t.words(*ty);
                    }
                    if !own {
                        group = Some((mine, wrapped));
                    }
                    mine
                }
            };
            let mut sl = Slot { acc: mine as usize, ..Default::default() };
            if !own {
                sl.fresh = tops.iter().map(|o| ((*(*mine.add(*o) as *const Map)).used, 0)).collect();
            }
            // Only if this isn't a flow inside such a chunk.
            let lets_go = fl.lets_go && own && !Texts::on();
            if lets_go {
                Texts::begin();
            }
            match arg(c, i, &mut sc) {
                Err(e) => sl.trap = Some((2, fl.site, 0, 0, Some(e))),
                Ok((a, b)) => {
                    // A flow inside this one enters compiled code again on the same context.
                    let outer = c.entry_rsp;
                    // The vector version leaves without a trace when a chunk isn't simple; so then
                    // do most others, and they aren't tried.
                    let quick = fl.ventry != 0 && !odd.load(Ordering::Relaxed) && {
                        let r = enter(c, fl.ventry, env, a, b, mine as i64) == 0;
                        if r {
                            sh.wide.fetch_add(1, Ordering::Relaxed);
                        } else {
                            c.trapped = 0;
                            c.trap_site = 0;
                            odd.store(true, Ordering::Relaxed);
                        }
                        r
                    };
                    if !quick && enter(c, fl.entry, env, a, b, mine as i64) != 0 {
                        sl.trap = Some((c.trapped, if c.inner_site != 0 { c.inner_site } else { c.trap_site }, c.trap_a, c.trap_b, c.msg.take()));
                        c.trapped = 0;
                        c.inner_site = 0;
                    }
                    c.entry_rsp = outer;
                }
            }
            if lets_go {
                // Text that stays is copied out of the files.
                let kept = if sl.trap.is_none() { cache::pack(&ops, &fl.accs, mine) } else { None };
                if let Some(w) = &kept {
                    c.acc.ptr = clean;
                    mine = cache::unpack(&ops, &fl.accs, w, accp as *const i64, &mut c.acc);
                    sl.acc = mine as usize;
                }
                Texts::end(kept.is_some());
            }
            c.arena.ptr = mark;
            if let Some(s) = &mut sc {
                sl.skipped = std::mem::take(&mut s.skipped);
                sl.first = s.first_skipped as usize;
            }
            if sl.trap.is_some() {
                stop.fetch_min(i, Ordering::Relaxed);
            }
            for (f, o) in sl.fresh.iter_mut().zip(&tops) {
                f.1 = (*(*mine.add(*o) as *const Map)).used;
            }
            *slots[i - from].lock().unwrap() = sl;
        }
        *sums.lock().unwrap() += f64::from_bits(c.sums as u64);
    };
    if alone {
        work(ctx);
    } else {
        everywhere(sh, ctx, &work);
    }
    let mut slots = slots;
    if grouped {
        let mut ok = stop.load(Ordering::Relaxed) == usize::MAX && sums.into_inner().unwrap() < (1u64 << 61) as f64;
        if ok {
            let tot = ctx.acc.alloc(words * 8) as *mut i64;
            let mut o = 0;
            for (ty, m) in &fl.accs {
                ops.identity(m, *ty, acc.add(o), tot.add(o), &mut ctx.acc);
                o += ops.t.words(*ty);
            }
            let mut done: Vec<usize> = vec![];
            for s in slots.iter_mut() {
                let s = s.get_mut().unwrap();
                if s.fresh.is_empty() {
                    continue;
                }
                let mine = s.acc as *mut i64;
                let whole = !done.contains(&s.acc);
                if whole {
                    done.push(s.acc);
                }
                let (mut o, mut k) = (0, 0);
                for (ty, m) in &fl.accs {
                    if let Merge::Map(m) = m {
                        ok &= ops.merge_entries(m, *ty, *tot.add(o) as *mut Map, *mine.add(o) as *const Map, s.fresh[k].0, s.fresh[k].1);
                        k += 1;
                    } else if whole {
                        ok &= ops.merge(m, *ty, tot.add(o), mine.add(o), &mut ctx.acc);
                    }
                    o += ops.t.words(*ty);
                }
                s.acc = 0;
            }
            start = Some(tot);
        }
        if !ok {
            // Exactly as written, then; this also finds the first error if there is one.
            ctx.acc.ptr = base;
            return drive(ctx, id, from, n, None, env, acc, quick, keep, turn, false, arg);
        }
    }
    let mut r = Run { skipped: vec![], tot: start.unwrap_or(std::ptr::null_mut()), packed: [None, None] };
    let last = slots.len().saturating_sub(1);
    for (i, s) in slots.into_iter().enumerate() {
        let s = s.into_inner().unwrap();
        if let Some((k, site, a, b, msg)) = s.trap {
            ctx.trapped = k;
            ctx.trap_a = a;
            ctx.trap_b = b;
            ctx.msg = msg;
            ctx.inner_site = site;
            return None;
        }
        if keep && i == last && !r.tot.is_null() {
            r.packed[0] = cache::pack(&ops, &fl.accs, r.tot);
        }
        // Everyone else is idle now, so the first chunk's copy can grow where it is.
        if s.acc == 0 {
            // Already in.
        } else if r.tot.is_null() {
            r.tot = s.acc as *mut i64;
        } else if !{ let to: *mut Arena = &mut ctx.acc; merge_all(ctx, fl, r.tot, s.acc as *const i64, to) } {
            return None;
        }
        r.skipped.push((s.skipped, s.first));
    }
    if keep && !r.tot.is_null() {
        r.packed[1] = cache::pack(&ops, &fl.accs, r.tot);
    }
    Some(r)
}
unsafe fn merge_all(ctx: &mut Ctx, fl: &FlowRt, d: *mut i64, s: *const i64, to: *mut Arena) -> bool {
    let ops = Ops { t: &ctx.shared.types, flat: false };
    let mut o = 0;
    for (ty, m) in &fl.accs {
        if !ops.merge(m, *ty, d.add(o), s.add(o), to) {
            ctx.trap("a sum in this `flow` doesn't fit in an int");
            return false;
        }
        o += ops.t.words(*ty);
    }
    true
}

/// Hash of the flow's code and everything it reads from outside, apart from its input.
unsafe fn base_key(sh: &'static Shared, fl: &FlowRt, env: *const i64, acc: *const i64) -> Hash {
    let ops = Ops { t: &sh.types, flat: false };
    let mut h = Hash(fl.code, !fl.code);
    let mut o = 0;
    for ty in &fl.caps {
        h = cache::value(&ops, *ty, env.add(o), h);
        o += ops.t.words(*ty);
    }
    o = 0;
    for (ty, m) in &fl.accs {
        h = cache::shape(&ops, m, *ty, acc.add(o), h);
        o += ops.t.words(*ty);
    }
    h
}

pub unsafe extern "C" fn rt_flow_range(ctx: *mut Ctx, id: usize, lo: i64, hi: i64, env: i64, acc: *mut i64) {
    let ctx = &mut *ctx;
    if hi <= lo {
        return;
    }
    let sh = ctx.shared;
    let fl = &sh.flows[id];
    let mark = ctx.acc.ptr;
    let n = (hi - lo) as u64;
    // The split depends on the length alone, never on the machine, so results don't either.
    // Smaller ones where a chunk holds on to the files it opens.
    let chunks = if fl.lets_go { n.min((n / 16).clamp(256, 2048)) } else { n.min(256) };
    let size = n.div_ceil(chunks);
    let chunks = n.div_ceil(size) as usize;
    let on = sh.cache && fl.cached && !ctx.worker;
    let mut key = None;
    if on && fl.seen {
        let k = base_key(sh, fl, env as _, acc).word(lo as u64).word(hi as u64);
        if let Some((_, tot)) = cache::load(fl.code, k, &Ops { t: &sh.types, flat: false }, &fl.accs, acc, &mut ctx.acc) {
            sh.reused.fetch_add(chunks, Ordering::Relaxed);
            { let to: *mut Arena = &mut ctx.arena; merge_all(ctx, fl, acc, tot, to) };
            ctx.acc.ptr = mark;
            return;
        }
        key = Some(k);
    }
    let t0 = on.then(std::time::Instant::now);
    let r = drive(ctx, id, 0, chunks, None, env, acc, n <= 1, false, 0, true, &|_, i, _| {
        let a = lo + (i as u64 * size) as i64;
        Ok((a, a.saturating_add(size as i64).min(hi)))
    });
    if let Some(r) = r {
        sh.ran.fetch_add(chunks, Ordering::Relaxed);
        if t0.is_some_and(|t| t.elapsed() > cache::worth()) {
            let k = key.unwrap_or_else(|| base_key(sh, fl, env as _, acc).word(lo as u64).word(hi as u64));
            if let Some(w) = cache::pack(&Ops { t: &sh.types, flat: false }, &fl.accs, r.tot) {
                cache::save(fl.code, k, &[], &w);
            }
        }
        { let to: *mut Arena = &mut ctx.arena; merge_all(ctx, fl, acc, r.tot, to) };
    }
    ctx.acc.ptr = mark;
}

/// Files behind a path: `-` is standard input, `*` matches within a name and `**` any directories.
/// Hidden names are skipped unless the pattern spells out the dot. Sorted, so runs agree.
pub fn expand(ctx: Option<&mut Ctx>, path: &str) -> std::io::Result<Vec<String>> {
    if path == "-" {
        return Ok(vec!["/dev/stdin".into()]);
    }
    if !path.contains(['*', '?', '[', '{']) || !path.contains('*') && super::file::os(path).exists() {
        return Ok(vec![path.to_string()]);
    }
    let v: Vec<String> = super::walk::find(ctx, path, false).iter().map(|p| super::file::name(p)).collect();
    if v.is_empty() {
        return Err(std::io::Error::new(std::io::ErrorKind::NotFound, "no file matches"));
    }
    Ok(v)
}
/// `path` is about to hold something else, so the next read has to look again. True if it was read.
pub fn forget(sh: &Shared, path: &str) -> bool {
    use std::os::unix::fs::MetadataExt;
    let mut fs = sh.files.lock().unwrap();
    let n = fs.len();
    if n > 0 {
        // It may have been read under another name.
        let real = std::fs::metadata(super::file::os(path)).map(|m| [m.dev(), m.ino()]).ok();
        fs.retain(|f, x| f != path && (real.is_none() || x.1.as_ref().map(|s| [s.w[0], s.w[1]]) != real));
    }
    n > fs.len()
}
/// Replaces a file's contents. Text that was read from it earlier in this run still points into the
/// old file, so that one is left whole and a new one takes its name.
pub fn write(sh: &Shared, path: &str, b: &[u8]) -> std::io::Result<()> {
    let read = forget(sh, path) || sh.replaced.load(Ordering::Relaxed);
    let path = &super::file::os(path);
    match std::fs::canonicalize(path) {
        Ok(real) if read && real.is_file() => {
            let mut tmp = real.clone().into_os_string();
            tmp.push(format!(".{}.tmp", std::process::id()));
            let perm = std::fs::metadata(&real)?.permissions();
            let done = std::fs::write(&tmp, b).and_then(|_| std::fs::set_permissions(&tmp, perm)).and_then(|_| std::fs::rename(&tmp, &real));
            if done.is_err() {
                let _ = std::fs::remove_file(&tmp);
            }
            done
        }
        _ => std::fs::write(path, b),
    }
}
pub fn open(ctx: &mut Ctx, path: &str) -> Result<Vec<(String, FMap)>, String> {
    let sh = ctx.shared;
    sh.access.read().unwrap().check(path, false)?;
    let names = expand(Some(ctx), path).map_err(|e| format!("can't read `{}`: {}", path, super::io_text(&e)))?;
    let one = |p: &String| -> Result<FMap, String> {
        if let Some(f) = sh.files.lock().unwrap().get(p) {
            return Ok(f.0);
        }
        if Texts::on() {
            if let Some(m) = Texts::with(|t| t.files.get(p).copied()) {
                return Ok(m);
            }
        }
        let (m, md) = FMap::open(p, sh.cache).map_err(|e| format!("can't read `{}`: {}", p, super::io_text(&e)))?;
        if !md.is_file() {
            sh.odd.store(true, Ordering::Relaxed);
        } else if m.len <= super::file::SMALL {
            sh.held.fetch_add(m.len, Ordering::Relaxed);
        }
        if md.is_file() && Texts::on() {
            Texts::with(|t| t.files.insert(p.clone(), m));
            return Ok(m);
        }
        // Another thread may have been first; everyone uses the same copy.
        Ok(sh.files.lock().unwrap().entry(p.clone()).or_insert_with(|| (m, cache::Stat::from(&md))).0)
    };
    let maps: Vec<Result<FMap, String>> = if ctx.worker || names.len() < 32 && (names.len() < 2 || !names.iter().any(|n| n.ends_with(".gz"))) {
        names.iter().map(one).collect()
    } else {
        let step = if names.len() < 32 { 1 } else { 8 };
        let next = AtomicUsize::new(0);
        let done: Vec<Mutex<Option<Result<FMap, String>>>> = names.iter().map(|_| Mutex::new(None)).collect();
        everywhere(sh, ctx, &|_| loop {
            let i = next.fetch_add(step, Ordering::Relaxed);
            if i >= names.len() {
                break;
            }
            for k in i..(i + step).min(names.len()) {
                *done[k].lock().unwrap() = Some(one(&names[k]));
            }
        });
        done.into_iter().map(|d| d.into_inner().unwrap().unwrap()).collect()
    };
    names.into_iter().zip(maps).map(|(p, m)| m.map(|m| (p, m))).collect()
}

#[derive(Clone, Copy)]
struct Part {
    file: usize,
    doc: bool,
    lo: usize,
    hi: usize,
}

/// Where the parts of one file start and end in it.
fn cut(m: &FMap, parts: &[Part]) -> Vec<(usize, usize)> {
    parts.iter().map(|p| (p.lo - m.ptr as usize, p.hi - m.ptr as usize)).collect()
}

/// Hash of every part. Files that haven't changed since last time aren't read again.
fn part_hashes(ctx: &mut Ctx, files: &[(String, FMap)], parts: &[Part]) -> Vec<Hash> {
    let sh = ctx.shared;
    let stats: Vec<Option<cache::Stat>> = {
        let fs = sh.files.lock().unwrap();
        // Small files have been read already, so hashing them again beats looking them up.
        files.iter().map(|f| fs.get(&f.0).and_then(|x| x.1.clone()).filter(|_| f.1.len > super::file::SMALL)).collect()
    };
    let mut out: Vec<Option<Hash>> = vec![None; parts.len()];
    let mut at = 0;
    for (i, f) in files.iter().enumerate() {
        let (a, n) = (at, parts[at..].iter().take_while(|p| p.file == i).count());
        at += n;
        if n == 0 {
            continue;
        }
        if let Some(h) = stats[i].as_ref().and_then(|st| cache::known(&f.0, st, &cut(&f.1, &parts[a..at]))) {
            for (k, h) in h.into_iter().enumerate() {
                out[a + k] = Some(h);
            }
        }
    }
    let todo: Vec<usize> = (0..parts.len()).filter(|i| out[*i].is_none()).collect();
    if todo.is_empty() {
        return out.into_iter().map(|x| x.unwrap()).collect();
    }
    let next = AtomicUsize::new(0);
    let done = Mutex::new(vec![]);
    everywhere(sh, ctx, &|_| {
        let mut mine = vec![];
        loop {
            let k = next.fetch_add(1, Ordering::Relaxed);
            let Some(&i) = todo.get(k) else { break };
            let p = parts[i];
            populate(p.lo as *const u8, p.hi - p.lo);
            mine.push((i, cache::digest(unsafe { std::slice::from_raw_parts(p.lo as *const u8, p.hi - p.lo) })));
        }
        done.lock().unwrap().extend(mine);
    });
    for (i, h) in done.into_inner().unwrap() {
        out[i] = Some(h);
    }
    let out: Vec<Hash> = out.into_iter().map(|x| x.unwrap()).collect();
    at = 0;
    for (i, f) in files.iter().enumerate() {
        let n = parts[at..].iter().take_while(|p| p.file == i).count();
        let new = todo.binary_search_by(|t| if *t < at { std::cmp::Ordering::Less } else if *t >= at + n { std::cmp::Ordering::Greater } else { std::cmp::Ordering::Equal }).is_ok();
        at += n;
        if let (Some(st), true) = (&stats[i], new) {
            let h: Vec<Hash> = out[at - n..at].to_vec();
            cache::remember(&f.0, st, &cut(&f.1, &parts[at - n..at]), &h);
        }
    }
    out
}

pub unsafe extern "C" fn rt_flow_src(ctx: *mut Ctx, id: usize, p: *const u8, len: usize, env: i64, acc: *mut i64) {
    flow_src(ctx, id, p, len, env, acc, None)
}
/// `careful` is set on a second try at a CSV file whose quoted fields hold line breaks: the first cut
/// it inside one. It holds the key that the first try would have stored its result under.
unsafe fn flow_src(ctx: *mut Ctx, id: usize, p: *const u8, len: usize, env: i64, acc: *mut i64, careful: Option<Option<Hash>>) {
    let ctx = &mut *ctx;
    let path = super::file::name(std::slice::from_raw_parts(p, len));
    let files = match open(ctx, &path) {
        Ok(f) => f,
        Err(e) => return ctx.trap(e),
    };
    let sh = ctx.shared;
    let fl = &sh.flows[id];
    let ops = Ops { t: &sh.types, flat: false };
    let plan: &'static Plan = fl.plan.as_ref().unwrap();
    let words = sh.types.words(fl.rec);
    if let (false, [(p, m)]) = (ctx.worker, &files[..]) {
        super::scan::unseen(ctx, plan, p, m);
    }
    // Pieces of the files, cut at line ends.
    let mut parts: Vec<Part> = vec![];
    let mut heads = vec![];
    for (fi, (_, m)) in files.iter().enumerate() {
        let base = m.ptr as usize;
        let end = base + m.len;
        let mut at = match Scanner::new(plan, words, fl.rec).header(m) {
            Ok(p) => p as usize,
            Err(e) => return ctx.trap(locate(ctx, m.ptr, &e)),
        };
        heads.push(cache::digest(&m.bytes()[..at - base]));
        if let Plan::Json(..) = plan {
            let l = match super::json::layout(m.bytes(), Some(&|at| grid(at))) {
                Ok(l) => l,
                Err(b) => return ctx.trap(locate(ctx, b.at, &b.what)),
            };
            if l.doc {
                let mut at = l.lo;
                for c in l.cuts.into_iter().chain([l.hi]).filter(|c| *c > l.lo) {
                    parts.push(Part { file: fi, doc: true, lo: base + at, hi: base + c });
                    at = c;
                }
                continue;
            }
        }
        while at < end {
            let grid = base + grid(at - base);
            let e = if grid >= end {
                end
            } else if let Plan::Blocks(s) = plan {
                Scanner::new(plan, words, fl.rec).block_end(s, (grid - 1) as _, end as _) as usize
            } else if careful.is_some() {
                super::scan::row_end(at as _, grid as _, end as _) as usize
            } else { (find1((grid - 1) as *const u8, end as *const u8, b'\n') as usize + 1).min(end) };
            parts.push(Part { file: fi, doc: false, lo: at, hi: e });
            at = e;
        }
    }
    if parts.is_empty() {
        return;
    }
    let mark = ctx.acc.ptr;
    let n = parts.len();
    let on = sh.cache && fl.cached && !ctx.worker;
    // keys[k] names the result of the first k parts.
    let hashes: std::cell::OnceCell<Vec<Hash>> = Default::default();
    let keys = |ctx: &mut Ctx| {
        let hs = hashes.get_or_init(|| part_hashes(ctx, &files, &parts));
        let mut v = vec![base_key(sh, fl, env as _, acc)];
        for (i, h) in hs.iter().enumerate() {
            let mut k = v[i];
            if i == 0 || parts[i].file != parts[i - 1].file {
                k = k.word(heads[parts[i].file].0).word(heads[parts[i].file].1);
            }
            v.push(k.word(h.0).word(h.1));
        }
        v
    };
    let mut ks = None;
    let mut from = 0;
    let mut start = None;
    let (mut skipped, mut first) = (0u64, 0usize);
    if on && fl.seen {
        let k = keys(ctx);
        let have = cache::stored(fl.code);
        for i in (1..=n).rev() {
            if have.contains(&k[i].hex()) {
                if let Some((x, tot)) = cache::load(fl.code, k[i], &ops, &fl.accs, acc, &mut ctx.acc) {
                    from = i;
                    start = Some(tot);
                    skipped = x[0];
                    first = if skipped > 0 { parts[x[1] as usize].lo + x[2] as usize } else { 0 };
                    break;
                }
            }
        }
        ks = Some(k);
    }
    sh.reused.fetch_add(from, Ordering::Relaxed);
    sh.ran.fetch_add(n - from, Ordering::Relaxed);
    let t0 = std::time::Instant::now();
    let maps: Vec<FMap> = files.iter().map(|f| f.1).collect();
    // Fields that other programs have read, or want.
    let share = if sh.cache && !ctx.worker {
        let fs = sh.files.lock().unwrap();
        let st: Vec<Option<cache::Stat>> = files.iter().map(|f| fs.get(&f.0).and_then(|x| x.1.clone())).collect();
        drop(fs);
        super::share::Share::new(fl.code, &sh.types, fl.rec, plan, &files, &st).map(|s| {
            if s.wanted(plan, &files) {
                // Every piece will be asked for by its hash.
                hashes.get_or_init(|| part_hashes(ctx, &files, &parts));
            }
            let mut at = 0;
            let known: Vec<Option<Vec<Hash>>> = files.iter().enumerate().map(|(i, f)| {
                let m = parts[at..].iter().take_while(|p| p.file == i).count();
                at += m;
                st[i].as_ref().filter(|_| m > 0).and_then(|s| cache::known(&f.0, s, &cut(&f.1, &parts[at - m..at])))
            }).collect();
            (s, known, hashes.get().cloned())
        })
    } else {
        None
    };
    let begin: Vec<usize> = (0..files.len()).map(|f| parts.partition_point(|p| p.file < f)).collect();
    // Programs that run at the same time start at different places.
    let turn = if share.is_some() { std::process::id() as usize * 7 % (n - from).max(1) } else { 0 };
    let r = drive(ctx, id, from, n, start, env, acc, false, on, turn, true, &|c, i, sc| {
        let p = parts[i];
        let s = sc.get_or_insert_with(|| Box::new(Scanner::new(plan, words, fl.rec)));
        s.kept = None;
        if let Some((share, known, all)) = &share {
            let h = match (all, &known[p.file]) {
                (Some(k), _) => k[i],
                (_, Some(k)) => k[i - begin[p.file]],
                _ => {
                    populate(p.lo as *const u8, p.hi - p.lo);
                    cache::digest(std::slice::from_raw_parts(p.lo as *const u8, p.hi - p.lo))
                }
            };
            let h = h.word(heads[p.file].0).word(heads[p.file].1).word(p.doc as u64);
            let go = |s: &mut Scanner| {
                let ok = s.header(&maps[p.file]).is_ok();
                s.doc = p.doc;
                s.more = p.hi < maps[p.file].ptr as usize + maps[p.file].len;
                s.range(p.lo as *const u8, p.hi as *const u8);
                ok
            };
            if let Some(k) = share.piece(p.file, &maps[p.file], h, plan, fl.rec, &go, &mut c.arena) {
                s.skipped = k.skipped;
                s.first_skipped = (p.lo + k.first) as *const u8;
                s.kept = Some((k, 0));
                return Ok((&mut **s as *mut Scanner as i64, 0));
            }
        }
        s.header(&maps[p.file]).map_err(|e| locate(c, maps[p.file].ptr, &e))?;
        populate(p.lo as *const u8, p.hi - p.lo);
        s.doc = p.doc;
        s.more = p.hi < maps[p.file].ptr as usize + maps[p.file].len;
        s.range(p.lo as *const u8, p.hi as *const u8);
        Ok((&mut **s as *mut Scanner as i64, 0))
    });
    if let (Some(m), true) = (super::file::cut(), r.is_some()) {
        return ctx.trap(m);
    }
    if let Some((s, ..)) = &share {
        sh.shared_used.fetch_add(s.used.load(Ordering::Relaxed) as usize, Ordering::Relaxed);
        s.done();
    }
    let Some(r) = r else {
        if ctx.msg.as_deref() == Some(super::scan::RECUT) {
            ctx.msg = None;
            ctx.trapped = 0;
            ctx.inner_site = 0;
            ctx.acc.ptr = mark;
            let k = on.then(|| keys(ctx)[n]);
            flow_src(ctx, id, p, len, env, acc, Some(k));
        }
        return;
    };
    let worth = on && from < n && (t0.elapsed() > cache::worth() || from > 0);
    let k = if worth { Some(ks.unwrap_or_else(|| keys(ctx))) } else { None };
    let last = r.skipped.len();
    for (i, (c, f)) in r.skipped.iter().enumerate() {
        if i + 1 == last && from + i > 0 {
            if let (Some(k), Some(w)) = (&k, &r.packed[0]) {
                cache::save(fl.code, k[from + i], &extra(skipped, first, &parts), w);
            }
        }
        if skipped == 0 && *c > 0 {
            first = *f;
        }
        skipped += c;
    }
    if let (Some(k), Some(w)) = (&k, &r.packed[1]) {
        cache::save(fl.code, k[n], &extra(skipped, first, &parts), w);
        cache::prune();
    }
    if let (Some(Some(k)), Some(w), 0) = (careful, &r.packed[1], skipped) {
        // The next run looks here first. (Where a skipped row is counts from other cuts, so not then.)
        cache::save(fl.code, k, &extra(skipped, first, &parts), w);
    }
    { let to: *mut Arena = &mut ctx.arena; merge_all(ctx, fl, acc, r.tot, to) };
    ctx.acc.ptr = mark;
    report_skipped(ctx, skipped, first);
}
fn extra(skipped: u64, first: usize, parts: &[Part]) -> [u64; 3] {
    let k = parts.iter().position(|p| first >= p.lo && first < p.hi).unwrap_or(0);
    [skipped, k as u64, first.saturating_sub(parts[k].lo) as u64]
}
pub fn report_skipped(ctx: &mut Ctx, n: u64, first: usize) {
    if n > 0 && ctx.trapped == 0 {
        let w = locate(ctx, first as *const u8, "this one doesn't fit");
        eprintln!("note: skipped {} line{} that didn't fit; the first: {}", n, if n == 1 { "" } else { "s" }, w);
    }
}
