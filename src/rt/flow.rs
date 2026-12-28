//! Runs `flow` loops: fixed chunks, any number of threads, merges in chunk order.

use super::arena::Arena;
use super::ctx::Ctx;
use super::file::{populate, Map as FMap};
use super::scan::{locate, Plan, Scanner};
use super::simd::find1;
use super::value::*;
use super::Shared;
use crate::hir::*;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};

/// File chunks. Small enough to spread evenly, large enough that merging doesn't matter.
pub const CHUNK: usize = 4 << 20;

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
            Merge::Max => if f { f64::NEG_INFINITY.to_bits() as i64 } else { i64::MIN },
            Merge::Min => if f { f64::INFINITY.to_bits() as i64 } else { i64::MAX },
            Merge::And => if ty == BOOL { 1 } else { -1 },
            Merge::Last => return self.init(ty, o, a),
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
    pub unsafe fn merge(&self, m: &Merge, ty: Ty, d: *mut i64, s: *const i64) -> bool {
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
                self.copy(ty, s, d, self.arena_of(ty, d), true);
                return true;
            }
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
                    if !self.merge(m, f.ty, d.add(at), s.add(at)) {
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
                        let (mut a, b) = (*dh.data.add(i) as i64, *sh.data.add(i) as i64);
                        self.merge(m, e, &mut a, &b);
                        *dh.data.add(i) = a as u8;
                    } else if !self.merge(m, e, dh.data.add(i * st) as _, sh.data.add(i * st) as _) {
                        return false;
                    }
                }
                return true;
            }
            Merge::Map(m) => {
                let T::Map(k, v) = self.t.get(ty) else { unreachable!() };
                let (dh, sh) = (&mut *(x as *mut Map), &*(y as *const Map));
                let (kw, ew) = (self.t.words(k), self.entry_words(k, v));
                let is = k == STR;
                // A key seen for the first time takes the value as it is, unless the value is a
                // struct whose untouched fields need their defaults.
                let plain = !matches!(**m, Merge::Struct(_));
                for i in 0..sh.used {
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
                    if **m == Merge::Last {
                        self.copy(v, sv, dv, dh.arena, true);
                    } else if !self.merge(m, v, dv, sv) {
                        return false;
                    }
                }
                return true;
            }
        };
        true
    }
    unsafe fn arena_of(&self, ty: Ty, d: *mut i64) -> *mut Arena {
        match self.t.get(ty) {
            T::Array(_) => (*(*d as *const Arr)).arena,
            T::Map(..) => (*(*d as *const Map)).arena,
            _ => unreachable!("`=` merges only happen inside maps"),
        }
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
fn everywhere(sh: &'static Shared, me: &mut Ctx, f: &(dyn Fn(&mut Ctx) + Sync)) {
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
}

type FlowFn = extern "C" fn(*mut Ctx, usize, i64, i64, i64, i64) -> u64;

/// Runs chunks 0..n through `run` and merges their results into `acc`.
unsafe fn drive(ctx: &mut Ctx, id: usize, n: usize, env: i64, acc: *mut i64, quick: bool, arg: &(dyn Fn(&mut Ctx, usize, &mut Option<Box<Scanner>>) -> Result<(i64, i64), String> + Sync)) -> Vec<(u64, usize)> {
    let sh = ctx.shared;
    let fl = &sh.flows[id];
    let ops = Ops { t: &sh.types };
    let words: usize = fl.accs.iter().map(|a| ops.t.words(a.0)).sum();
    let slots: Vec<Mutex<Slot>> = (0..n).map(|_| Mutex::new(Slot::default())).collect();
    let next = AtomicUsize::new(0);
    let stop = AtomicUsize::new(usize::MAX);
    let accp = acc as usize;
    let enter: FlowFn = std::mem::transmute(sh.enter);
    let work = |c: &mut Ctx| {
        let mark = c.arena.ptr;
        let mut sc: Option<Box<Scanner>> = None;
        loop {
            let i = next.fetch_add(1, Ordering::Relaxed);
            if i >= n || i > stop.load(Ordering::Relaxed) {
                break;
            }
            let mine = c.acc.alloc(words * 8) as *mut i64;
            let mut o = 0;
            for (ty, m) in &fl.accs {
                ops.identity(m, *ty, (accp as *const i64).add(o), mine.add(o), &mut c.acc);
                o += ops.t.words(*ty);
            }
            let mut sl = Slot { acc: mine as usize, ..Default::default() };
            match arg(c, i, &mut sc) {
                Err(e) => sl.trap = Some((2, fl.site, 0, 0, Some(e))),
                Ok((a, b)) => {
                    if enter(c, fl.entry, env, a, b, mine as i64) != 0 {
                        sl.trap = Some((c.trapped, c.trap_site, c.trap_a, c.trap_b, c.msg.take()));
                        c.trapped = 0;
                    }
                }
            }
            c.arena.ptr = mark;
            if let Some(s) = &mut sc {
                sl.skipped = std::mem::take(&mut s.skipped);
                sl.first = s.first_skipped as usize;
            }
            if sl.trap.is_some() {
                stop.fetch_min(i, Ordering::Relaxed);
            }
            *slots[i].lock().unwrap() = sl;
        }
    };
    if quick || n == 1 || ctx.worker {
        work(ctx);
    } else {
        everywhere(sh, ctx, &work);
    }
    let mut skipped = vec![];
    for s in slots {
        let s = s.into_inner().unwrap();
        if let Some((k, site, a, b, msg)) = s.trap {
            ctx.trapped = k;
            ctx.trap_a = a;
            ctx.trap_b = b;
            ctx.msg = msg;
            ctx.inner_site = site;
            break;
        }
        let mut o = 0;
        for (ty, m) in &fl.accs {
            if !ops.merge(m, *ty, acc.add(o), (s.acc as *const i64).add(o)) {
                ctx.trap("a sum in this `flow` doesn't fit in an int");
                return skipped;
            }
            o += ops.t.words(*ty);
        }
        skipped.push((s.skipped, s.first));
    }
    ctx.acc.reset();
    skipped
}

pub unsafe extern "C" fn rt_flow_range(ctx: *mut Ctx, id: usize, lo: i64, hi: i64, env: i64, acc: *mut i64) {
    let ctx = &mut *ctx;
    if hi <= lo {
        return;
    }
    let n = (hi - lo) as u64;
    // The split depends on the length alone, never on the machine, so results don't either.
    let chunks = n.min(256);
    let size = n.div_ceil(chunks);
    let chunks = n.div_ceil(size) as usize;
    drive(ctx, id, chunks, env, acc, n <= 1, &|_, i, _| {
        let a = lo + (i as u64 * size) as i64;
        Ok((a, a.saturating_add(size as i64).min(hi)))
    });
}

/// Files behind a path: `-` is standard input, `*` matches within one directory.
pub fn expand(path: &str) -> std::io::Result<Vec<String>> {
    if path == "-" {
        return Ok(vec!["/dev/stdin".into()]);
    }
    if !path.contains('*') {
        return Ok(vec![path.to_string()]);
    }
    let (dir, pat) = match path.rfind('/') { Some(i) => (&path[..i + 1], &path[i + 1..]), None => ("", path) };
    let mut v = vec![];
    for e in std::fs::read_dir(if dir.is_empty() { "." } else { dir })? {
        let n = e?.file_name().to_string_lossy().to_string();
        if super::glob(pat, &n) {
            v.push(format!("{}{}", dir, n));
        }
    }
    v.sort();
    if v.is_empty() {
        return Err(std::io::Error::new(std::io::ErrorKind::NotFound, "no file matches"));
    }
    Ok(v)
}
pub fn open(ctx: &mut Ctx, path: &str) -> Result<Vec<(String, FMap)>, String> {
    let sh = ctx.shared;
    sh.access.lock().unwrap().check(path, false)?;
    let mut out = vec![];
    for p in expand(path).map_err(|e| format!("can't read `{}`: {}", path, super::io_text(&e)))? {
        let mut fs = sh.files.lock().unwrap();
        if let Some((_, m)) = fs.iter().find(|f| f.0 == p) {
            out.push((p, *m));
            continue;
        }
        let m = FMap::open(&p).map_err(|e| format!("can't read `{}`: {}", p, super::io_text(&e)))?;
        fs.push((p.clone(), m));
        out.push((p, m));
    }
    Ok(out)
}

pub unsafe extern "C" fn rt_flow_src(ctx: *mut Ctx, id: usize, p: *const u8, len: usize, env: i64, acc: *mut i64) {
    let ctx = &mut *ctx;
    let path = String::from_utf8_lossy(std::slice::from_raw_parts(p, len)).to_string();
    let files = match open(ctx, &path) {
        Ok(f) => f,
        Err(e) => return ctx.trap(e),
    };
    let sh = ctx.shared;
    let fl = &sh.flows[id];
    let plan: &'static Plan = fl.plan.as_ref().unwrap();
    let words = sh.types.words(fl.rec);
    // (file, first byte, last byte), cut at line ends.
    let mut parts: Vec<(usize, usize, usize)> = vec![];
    for (fi, (_, m)) in files.iter().enumerate() {
        let base = m.ptr as usize;
        let end = base + m.len;
        let mut at = match Scanner::new(plan, words, fl.rec).header(m) {
            Ok(p) => p as usize,
            Err(e) => return ctx.trap(locate(ctx, m.ptr, &e)),
        };
        while at < end {
            let grid = base + ((at - base) / CHUNK + 1) * CHUNK;
            let e = if grid >= end { end } else { (find1((grid - 1) as *const u8, end as *const u8, b'\n') as usize + 1).min(end) };
            parts.push((fi, at, e));
            at = e;
        }
    }
    if parts.is_empty() {
        return;
    }
    let maps: Vec<FMap> = files.iter().map(|f| f.1).collect();
    let sk = drive(ctx, id, parts.len(), env, acc, false, &|c, i, sc| {
        let (f, a, b) = parts[i];
        let s = sc.get_or_insert_with(|| Box::new(Scanner::new(plan, words, fl.rec)));
        s.header(&maps[f]).map_err(|e| locate(c, maps[f].ptr, &e))?;
        populate(a as *const u8, b - a);
        s.range(a as *const u8, b as *const u8);
        Ok((&mut **s as *mut Scanner as i64, 0))
    });
    report_skipped(ctx, sk.iter().map(|s| s.0).sum(), sk.iter().find(|s| s.0 > 0).map(|s| s.1).unwrap_or(0));
}
pub fn report_skipped(ctx: &mut Ctx, n: u64, first: usize) {
    if n > 0 && ctx.trapped == 0 {
        let w = locate(ctx, first as *const u8, "doesn't match the pattern");
        eprintln!("note: `scan` skipped {} line{} that didn't match; the first: {}", n, if n == 1 { "" } else { "s" }, w);
    }
}
