//! Sorting by a number: counting passes instead of comparisons, on all threads when there is much to
//! sort. The first pass deals the elements out by their highest eight bits, so that what is left are 256
//! independent pieces, which mostly fit into a core's own cache. Equal elements keep their order, so the
//! result never depends on the threads.

use super::ctx::Ctx;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;

pub trait Item: Copy + Send + Sync + 'static {
    fn key(&self) -> u64;
}
const TOP: u64 = 1 << 63;
#[derive(Clone, Copy)]
#[repr(transparent)]
pub struct Int(pub i64);
impl Item for Int {
    #[inline(always)]
    fn key(&self) -> u64 {
        self.0 as u64 ^ TOP
    }
}
/// In the order of `f64::total_cmp`.
#[inline(always)]
pub fn float_key(b: u64) -> u64 {
    b ^ ((b as i64 >> 63) as u64 | TOP)
}
#[derive(Clone, Copy)]
#[repr(transparent)]
pub struct Float(pub u64);
impl Item for Float {
    #[inline(always)]
    fn key(&self) -> u64 {
        float_key(self.0)
    }
}
/// A key and the number of the element it belongs to.
#[derive(Clone, Copy)]
pub struct Pair(pub u64, pub u32);
impl Item for Pair {
    #[inline(always)]
    fn key(&self) -> u64 {
        self.0
    }
}

#[derive(Clone, Copy)]
struct Raw<T>(*mut T);
unsafe impl<T> Send for Raw<T> {}
unsafe impl<T> Sync for Raw<T> {}
impl<T> Raw<T> {
    fn at(&self, i: usize) -> *mut T {
        unsafe { self.0.add(i) }
    }
    unsafe fn part(&self, a: usize, b: usize) -> &'static mut [T] {
        std::slice::from_raw_parts_mut(self.0.add(a), b - a)
    }
}

/// Sorts `a` into `b`, by the lowest `bits` bits of the key less `lo`. `a` is used up.
unsafe fn local<T: Item>(a: &mut [T], b: &mut [T], lo: u64, bits: u32) {
    let n = a.len();
    let passes = bits.div_ceil(8);
    let digit = |x: &T, i: u32| (x.key().wrapping_sub(lo) >> (i * 8)) as usize & 255;
    // Comparing takes about log n steps for each element, a pass about two.
    if n < 200 || passes > 2 + n.ilog2() / 3 {
        a.sort_by_key(|x| x.key());
        return b.copy_from_slice(a);
    }
    if n > 1 << 17 && bits > 8 {
        // Too much for the cache: deal out by the highest bits first, as the whole sort does.
        let shift = bits - 8;
        let part = |x: &T| (x.key().wrapping_sub(lo) >> shift) as usize & 255;
        let mut at = [0usize; 257];
        a.iter().for_each(|x| at[part(x) + 1] += 1);
        (0..256).for_each(|i| at[i + 1] += at[i]);
        let mut to = at;
        for x in a.iter() {
            let d = &mut to[part(x)];
            *b.get_unchecked_mut(*d) = *x;
            *d += 1;
        }
        for i in 0..256 {
            let (s, e) = (at[i], at[i + 1]);
            if s < e {
                a[s..e].copy_from_slice(&b[s..e]);
                local(&mut a[s..e], &mut b[s..e], lo.wrapping_add((i as u64) << shift), shift);
            }
        }
        return;
    }
    let mut count = vec![[0u32; 256]; passes as usize];
    for x in a.iter() {
        for i in 0..passes {
            count[i as usize][digit(x, i)] += 1;
        }
    }
    let (mut from, mut to) = (a, b);
    let mut turned = false;
    for i in 0..passes {
        let c = &mut count[i as usize];
        if c.iter().any(|c| *c as usize == n) {
            continue;
        }
        let mut s = 0;
        for c in c.iter_mut() {
            s += std::mem::replace(c, s);
        }
        for x in from.iter() {
            let d = &mut c[digit(x, i)];
            *to.get_unchecked_mut(*d as usize) = *x;
            *d += 1;
        }
        std::mem::swap(&mut from, &mut to);
        turned = !turned;
    }
    if !turned {
        to.copy_from_slice(from);
    }
}

/// Runs `f(0..n)` on all threads, or here if this is one of them already.
fn each(ctx: &mut Ctx, n: usize, f: &(dyn Fn(usize) + Sync)) {
    if ctx.worker || n < 2 {
        return (0..n).for_each(f);
    }
    let next = AtomicUsize::new(0);
    super::flow::everywhere(ctx.shared, ctx, &|_| loop {
        let i = next.fetch_add(1, Relaxed);
        if i >= n {
            break;
        }
        f(i);
    });
}

pub fn sort<T: Item>(ctx: &mut Ctx, v: &mut [T]) {
    let n = v.len();
    if n < 200 {
        return v.sort_by_key(|x| x.key());
    }
    // The range of keys, and whether there is anything to do.
    let big = n >= 1 << 16;
    let pieces = if big { 16 } else { 1 };
    let size = n.div_ceil(pieces);
    let all = Raw(v.as_mut_ptr());
    let seen = Mutex::new((u64::MAX, 0u64, true));
    each(ctx, pieces, &|i| {
        let a = i * size;
        let p = unsafe { all.part(a, (a + size).min(n)) };
        let (mut lo, mut hi, mut sorted) = (u64::MAX, 0, true);
        let mut last = if a > 0 { unsafe { (*all.at(a - 1)).key() } } else { 0 };
        for x in p.iter() {
            let k = x.key();
            lo = lo.min(k);
            hi = hi.max(k);
            sorted &= last <= k;
            last = k;
        }
        let mut g = seen.lock().unwrap();
        *g = (g.0.min(lo), g.1.max(hi), g.2 & sorted);
    });
    let (lo, hi, sorted) = seen.into_inner().unwrap();
    if sorted {
        return;
    }
    let bits = 64 - (hi - lo).leading_zeros();
    let mut tmp: Vec<T> = Vec::with_capacity(n);
    let t = Raw(tmp.as_mut_ptr());
    if !big {
        unsafe {
            let t = t.part(0, n);
            t.copy_from_slice(v);
            local(t, v, lo, bits);
        }
        return;
    }
    super::file::huge(t.0 as *mut u8, n * std::mem::size_of::<T>());
    let shift = bits.saturating_sub(8);
    let part = |x: &T| ((x.key() - lo) >> shift) as usize;
    let counts: Vec<Mutex<[usize; 256]>> = (0..pieces).map(|_| Mutex::new([0; 256])).collect();
    each(ctx, pieces, &|i| {
        let mut c = [0usize; 256];
        for x in unsafe { all.part(i * size, ((i + 1) * size).min(n)) } {
            c[part(x)] += 1;
        }
        *counts[i].lock().unwrap() = c;
    });
    // Where each piece puts its elements of each part.
    let mut ends = [0usize; 256];
    let mut s = 0;
    for d in 0..256 {
        for c in &counts {
            let mut c = c.lock().unwrap();
            s += std::mem::replace(&mut c[d], s);
        }
        ends[d] = s;
    }
    each(ctx, pieces, &|i| {
        let mut c = *counts[i].lock().unwrap();
        for x in unsafe { all.part(i * size, ((i + 1) * size).min(n)) } {
            let d = &mut c[part(x)];
            unsafe { t.at(*d).write(*x) };
            *d += 1;
        }
    });
    each(ctx, 256, &|d| {
        let (a, b) = (if d > 0 { ends[d - 1] } else { 0 }, ends[d]);
        if a < b {
            unsafe { local(t.part(a, b), all.part(a, b), lo + ((d as u64) << shift), shift) };
        }
    });
}
