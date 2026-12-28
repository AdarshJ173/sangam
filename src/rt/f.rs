//! Runtime functions, called with the context first.

use super::ctx::Ctx;
use super::file::{Map as File, SMALL};
use super::scan::{locate, Scanner};
use super::value::*;
use crate::hir::*;
pub use super::flow::{rt_flow_range, rt_flow_src};

type C = *mut Ctx;
unsafe fn ops(c: C) -> Ops<'static> {
    Ops { t: &(*c).shared.types, flat: false }
}
/// Set in a type's number: the new list or map holds the same lists and maps as the old one.
pub const FLAT: Ty = 1 << 31;
unsafe fn s<'a>(p: *const u8, n: usize) -> &'a [u8] {
    if n == 0 { &[] } else { std::slice::from_raw_parts(p, n) }
}
unsafe fn text<'a>(p: *const u8, n: usize) -> std::borrow::Cow<'a, str> {
    String::from_utf8_lossy(s(p, n))
}

pub unsafe extern "C" fn rt_alloc(c: C, n: usize) -> *mut u8 {
    (*c).arena.alloc(n)
}
/// For processors that can't round by themselves. `x` and the result are the bits of floats.
pub extern "C" fn rt_round(_: C, how: i64, x: i64) -> i64 {
    let x = f64::from_bits(x as u64);
    match how {
        0 => x.round_ties_even(),
        1 => x.floor(),
        2 => x.ceil(),
        _ => x.trunc(),
    }.to_bits() as i64
}
pub unsafe extern "C" fn rt_copy(c: C, ty: Ty, w: *mut i64, a: *mut super::arena::Arena) {
    let mut o = ops(c);
    if ty & FLAT != 0 {
        let ty = ty & !FLAT;
        o.flat = true;
        *w = match o.t.get(ty) {
            T::Array(e) => slice(&o, c, e, *w as *const Arr, 0, (*(*w as *const Arr)).len) as i64,
            T::Map(k, v) => {
                let (h, n) = (&*(*w as *const Map), new_map(&mut (*c).arena));
                let (kw, ew) = (o.t.words(k), o.entry_words(k, v));
                for i in 0..h.used {
                    let p = h.entry(i, ew);
                    if *p != 0 {
                        let (q, _) = (*n).slot(k == STR, *p.add(1) as i64, if k == STR { *p.add(2) as i64 } else { 0 }, ew, false);
                        o.copy(v, p.add(1 + kw) as *const i64, q.add(1 + kw) as *mut i64, &mut (*c).arena, false);
                    }
                }
                n as i64
            }
            _ => *w,
        };
        return;
    }
    let to = if a.is_null() { &mut (*c).arena as *mut _ } else { a };
    o.copy(ty, w, w, to, !a.is_null() && a != &mut (*c).arena as *mut _);
}

/// The later or the earlier of two texts; empty text is nothing yet. In a flow the new one moves to where the old one is.
pub unsafe extern "C" fn rt_str_better(c: C, kind: i64, holder: *const i64, a: *const i64, b: *mut i64) -> *const u8 {
    let (x, y) = (str_of(a), str_of(b));
    let best = !y.is_empty() && (x.is_empty() || if kind & 1 != 0 { y > x } else { y < x });
    if !best {
        (*c).ret = *a.add(1);
        return *a as *const u8;
    }
    if kind & 2 != 0 {
        let to = if holder.is_null() { &mut (*c).acc as *mut _ } else { *holder.add(3) as *mut super::arena::Arena };
        ops(c).copy(STR, b, b, to, true);
    }
    (*c).ret = *b.add(1);
    *b as *const u8
}

// ---- text output ----

pub unsafe extern "C" fn rt_sink_new(c: C) {
    (*c).sinks.push(Vec::with_capacity(64));
}
pub unsafe extern "C" fn rt_sink_str(c: C) -> *const u8 {
    let v = (*c).sinks.pop().unwrap();
    (*c).string(&v)
}
pub unsafe extern "C" fn rt_sink_std(c: C, err: i64) {
    (*c).to_err = err != 0;
    if err != 0 {
        (*c).sinks.push(vec![]);
    }
}
pub unsafe extern "C" fn rt_sink_line(c: C, line: i64) {
    let c = &mut *c;
    if c.to_err {
        let v = c.sinks.pop().unwrap();
        c.flush();
        eprint!("{}{}", String::from_utf8_lossy(&v), if line != 0 { "\n" } else { "" });
        c.to_err = false;
        return;
    }
    if line != 0 {
        c.out.push(b'\n');
    }
    if c.out.len() > 1 << 16 {
        c.flush();
    }
}
pub unsafe extern "C" fn rt_pad_from(c: C) {
    (*c).pad = (*c).sink().len();
}
pub unsafe extern "C" fn rt_put_percent(c: C) {
    (*c).sink().push(b'%');
}
/// Commas between the thousands of the number written since `rt_pad_from`.
pub unsafe extern "C" fn rt_commas(c: C) {
    let from = (*c).pad;
    let v = (*c).sink();
    let s = from + v[from..].starts_with(b"-") as usize + v[from..].starts_with(b"+") as usize;
    let n = v[s..].iter().take_while(|b| b.is_ascii_digit()).count();
    let mut i = n;
    while i > 3 {
        i -= 3;
        v.insert(s + i, b',');
    }
}
/// Fills what was written since `rt_pad_from` up to `w` characters.
pub unsafe extern "C" fn rt_pad(c: C, w: usize, align: i64) {
    let from = (*c).pad;
    let v = (*c).sink();
    if align >> 16 != 0 && !v[from..].starts_with(b"-") {
        v.insert(from, b'+');
    }
    let (fill, align) = ((align >> 8) as u8, align & 255);
    let n = v[from..].iter().filter(|b| **b as i8 >= -0x40).count();
    let gap = w.saturating_sub(n);
    if align == 3 {
        // After the sign, as in `-07`.
        let at = from + v[from..].starts_with(b"-") as usize + v[from..].starts_with(b"+") as usize;
        v.splice(at..at, std::iter::repeat_n(b'0', gap));
        return;
    }
    let left = match align { 0 => 0, 1 => gap, _ => gap / 2 };
    v.extend(std::iter::repeat_n(fill, gap));
    v[from..].rotate_right(left);
}
pub unsafe extern "C" fn rt_put_str(c: C, p: *const u8, n: usize) {
    (*c).sink().extend_from_slice(s(p, n));
}
pub unsafe extern "C" fn rt_put_int(c: C, i: i64) {
    put_int((*c).sink(), i)
}
pub unsafe extern "C" fn rt_put_float(c: C, b: u64, dec: i64) {
    put_float((*c).sink(), f64::from_bits(b), dec)
}
pub unsafe extern "C" fn rt_put_val(c: C, ty: Ty, w: *const i64) {
    let o = ops(c);
    o.show(ty, w, (*c).sink())
}

// ---- strings ----

pub unsafe extern "C" fn rt_concat(c: C, a: *const u8, an: usize, b: *const u8, bn: usize) -> *const u8 {
    let c = &mut *c;
    let n = an + bn;
    c.ret = n as i64;
    if an > 0 && a.add(an) == c.tail as *const u8 && c.arena.owns(a) && (c.arena.ptr as usize) < c.tail as usize + 8 {
        // `a` is the newest string: grow it where it is.
        let need = (a as usize + n + 7) & !7;
        if need > c.arena.ptr as usize {
            c.arena.alloc(need - c.arena.ptr as usize);
        }
        std::ptr::copy(b, c.tail, bn);
        c.tail = c.tail.add(bn);
        return a;
    }
    if an >= 64 {
        // Something was made after `a`, as in `s += "{i},"`. Move it once to a place with room, so
        // that building a long string stays linear. Shorter views of it never see the difference.
        if let Some(g) = c.arena.grow.iter_mut().find(|g| g.0 == a as usize && g.1 == an && g.2 >= n) {
            g.1 = n;
            std::ptr::copy(b, a.add(an) as *mut u8, bn);
            return a;
        }
        let p = c.arena.alloc(2 * n);
        std::ptr::copy_nonoverlapping(a, p, an);
        std::ptr::copy_nonoverlapping(b, p.add(an), bn);
        c.arena.grow.rotate_right(1);
        c.arena.grow[0] = (p as usize, n, 2 * n);
        c.arena.guard = c.arena.guard.max(p.add(2 * n));
        return p;
    }
    let p = c.arena.alloc(n);
    std::ptr::copy_nonoverlapping(a, p, an);
    std::ptr::copy_nonoverlapping(b, p.add(an), bn);
    c.tail = p.add(n);
    p
}
pub unsafe extern "C" fn rt_str_eq(_: C, a: *const u8, an: usize, b: *const u8, bn: usize) -> i64 {
    str_eq(a, an, b, bn) as i64
}
pub unsafe extern "C" fn rt_str_cmp(_: C, a: *const u8, an: usize, b: *const u8, bn: usize) -> i64 {
    s(a, an).cmp(s(b, bn)) as i64
}
pub unsafe extern "C" fn rt_str_slice(c: C, p: *const u8, n: usize, lo: i64, hi: i64) -> *const u8 {
    if lo < 0 || hi < 0 {
        (*c).trap(format!("a piece of a string can't start or end at {}; `s[-3:]` counts from the end when the minus is written out", lo.min(hi)));
        return p;
    }
    // As in Python, what is past the end is left out, and places count characters.
    let h = std::slice::from_raw_parts(p, n);
    let c = &mut *c;
    let (lo, hi) = (place(c, h, lo), place(c, h, hi));
    c.ret = hi.saturating_sub(lo) as i64;
    p.add(lo)
}
/// Where the character starts that byte `i` is in the middle of. None for a broken one.
fn inside(h: &[u8], i: usize) -> Option<usize> {
    (i.saturating_sub(3)..i).rev().find(|k| std::str::from_utf8(&h[*k..h.len().min(*k + 4)]).map_or_else(|e| e.valid_up_to(), str::len) > 0).filter(|k| k + width(h[*k]) > i)
}
fn width(b: u8) -> usize {
    [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 2, 2, 3, 4][b as usize >> 4]
}
/// Where the characters of one long string are, so that a loop over its places doesn't count them from
/// the start each time. Good for as long as the string's memory is (`Arena::long`, `file::changed`).
#[derive(Default)]
pub struct Long {
    /// Nothing but ASCII: places and bytes are the same.
    plain: bool,
    /// Where every 128th character starts, and how many there are.
    starts: Vec<usize>,
    count: usize,
    files: u64,
}
const LONG: usize = 2048;
const STEP: usize = 128;
fn long<'a>(c: &'a mut Ctx, h: &[u8]) -> Option<&'a Long> {
    if h.len() < LONG {
        return None;
    }
    let (at, files) = ((h.as_ptr() as usize, h.len()), super::file::changed(false));
    let mine = c.arena.owns(h.as_ptr());
    if c.arena.long != at || !mine && c.long.files != files {
        c.long.starts.clear();
        c.long.plain = h.is_ascii();
        c.long.count = h.len();
        c.long.files = files;
        if !c.long.plain {
            let (mut n, mut i) = (0, 0);
            while i < h.len() {
                if n % STEP == 0 {
                    c.long.starts.push(i);
                }
                i += char_at(h, i);
                n += 1;
            }
            c.long.count = n;
        }
        if mine {
            c.arena.guard = c.arena.guard.max(unsafe { h.as_ptr().add(h.len()) } as *mut u8);
        }
        c.arena.long = at;
    }
    Some(&c.long)
}
fn white(c: &[u8]) -> bool {
    std::str::from_utf8(c).is_ok_and(|s| s.chars().all(char::is_whitespace))
}
fn count(h: &[u8]) -> usize {
    if h.is_ascii() {
        return h.len();
    }
    h.utf8_chunks().map(|c| c.valid().bytes().filter(|b| b & 0xC0 != 0x80).count() + c.invalid().len()).sum()
}
/// How many characters. Each byte that belongs to none counts as one.
fn chars(c: &mut Ctx, h: &[u8]) -> i64 {
    long(c, h).map_or_else(|| count(h), |l| l.count) as i64
}
/// Which character starts at byte `k`.
fn which(c: &mut Ctx, h: &[u8], k: usize) -> i64 {
    match long(c, h) {
        Some(l) if l.plain => k as i64,
        Some(l) => {
            let i = l.starts.partition_point(|s| *s <= k).saturating_sub(1);
            (i * STEP + count(&h[l.starts[i]..k])) as i64
        }
        None => count(&h[..k]) as i64,
    }
}
/// Where character `n` starts, or the end.
fn place(c: &mut Ctx, h: &[u8], n: i64) -> usize {
    let n = n.max(0) as usize;
    let (mut at, mut left) = match long(c, h) {
        Some(l) if l.plain => return n.min(h.len()),
        Some(l) if n >= l.count => return h.len(),
        Some(l) => (l.starts[n / STEP], n % STEP),
        None if h.is_ascii() => return n.min(h.len()),
        None => (0, n),
    };
    while left > 0 && at < h.len() {
        at += char_at(h, at);
        left -= 1;
    }
    at
}
/// How many bytes the character at `i` has.
fn char_at(h: &[u8], i: usize) -> usize {
    let w = width(h[i]).min(h.len() - i);
    if w > 1 && std::str::from_utf8(&h[i..i + w]).is_ok() { w } else { 1 }
}
/// Where the `n`th character from the end starts.
fn from_end(h: &[u8], n: i64) -> Option<usize> {
    if n > 64 && h.is_ascii() {
        return h.len().checked_sub(n as usize);
    }
    let mut i = h.len();
    for _ in 0..n {
        i = i.checked_sub(1)?;
        if h[i] & 0xC0 == 0x80 {
            i = inside(h, i).unwrap_or(i);
        }
    }
    Some(i)
}

// ---- arrays and maps ----

pub unsafe extern "C" fn rt_array(c: C, n: usize, stride: usize) -> *mut Arr {
    new_arr(&mut (*c).arena, n, n, stride)
}
pub unsafe extern "C" fn rt_grow(_: C, h: *mut Arr, stride: usize) {
    grow(h, stride, 0)
}
pub unsafe extern "C" fn rt_fill(c: C, ty: Ty, w: *const i64, n: i64) -> *mut Arr {
    let o = ops(c);
    if n < 0 || n as u64 > 1 << 36 {
        (*c).trap(format!("an array can't have {} elements", n));
        return std::ptr::null_mut();
    }
    let n = n as usize;
    let st = o.t.stride(ty);
    let a: *mut _ = &mut (*c).arena;
    let h = new_arr(a, n, n, st);
    let d = (*h).data;
    if ty == BOOL {
        std::ptr::write_bytes(d, *w as u8, n);
    } else if o.t.has_container(ty) {
        for i in 0..n {
            o.copy(ty, w, d.add(i * st) as *mut i64, a, false);
        }
    } else {
        let k = st / 8;
        for i in 0..n {
            for j in 0..k {
                *(d as *mut i64).add(i * k + j) = *w.add(j);
            }
        }
    }
    h
}
pub unsafe extern "C" fn rt_slice(c: C, ty: Ty, h: *const Arr, lo: i64, hi: i64) -> *mut Arr {
    let mut o = ops(c);
    o.flat = ty & FLAT != 0;
    let ty = ty & !FLAT;
    let T::Array(e) = o.t.get(ty) else { unreachable!() };
    let n = (*h).len as i64;
    if lo < 0 || hi < 0 {
        (*c).trap(format!("a slice can't start or end at {}; `xs[-3:]` counts from the end when the minus is written out", lo.min(hi)));
        return std::ptr::null_mut();
    }
    // As in Python, what is past the end is left out.
    let hi = hi.min(n);
    let lo = lo.min(hi);
    slice(&o, c, e, h, lo as usize, hi as usize)
}
unsafe fn slice(o: &Ops, c: C, e: Ty, h: *const Arr, lo: usize, hi: usize) -> *mut Arr {
    let st = o.t.stride(e);
    let a: *mut _ = &mut (*c).arena;
    let r = new_arr(a, hi - lo, hi - lo, st);
    if o.t.has_container(e) {
        for i in lo..hi {
            o.copy(e, (*h).data.add(i * st) as _, (*r).data.add((i - lo) * st) as _, a, false);
        }
    } else {
        std::ptr::copy_nonoverlapping((*h).data.add(lo * st), (*r).data, (hi - lo) * st);
    }
    r
}
pub unsafe extern "C" fn rt_map(c: C) -> *mut Map {
    new_map(&mut (*c).arena)
}
#[inline(always)]
unsafe fn map_shape(o: &Ops, ty: Ty) -> (Ty, Ty, usize, usize) {
    let T::Map(k, v) = o.t.get(ty) else { unreachable!() };
    let kw = o.t.words(k);
    (k, v, kw, 1 + kw + o.t.words(v))
}
/// `t` holds the map's type, a bit saying that new values are plain zeros, and the entry size.
#[inline(always)]
unsafe fn slot(c: C, t: i64, m: *mut Map, k0: i64, k1: i64, is: bool) -> *mut u64 {
    let ew = (t >> 32) as usize;
    let kw = 1 + is as usize;
    let copy = (*c).copy_keys || (*m).arena != &mut (*c).arena as *mut _;
    let (p, new) = (*m).slot(is, k0, k1, ew, copy);
    (*c).flag = new as i64;
    let vp = p.add(1 + kw);
    if new && t & 1 << 31 == 0 {
        fresh(c, t as u32 & 0x7fff_ffff, m, vp);
    }
    vp
}
#[cold]
#[inline(never)]
unsafe fn fresh(c: C, ty: Ty, m: *mut Map, vp: *mut u64) {
    let o = ops(c);
    let T::Map(_, v) = o.t.get(ty) else { unreachable!() };
    o.fresh(&*m, v, vp as *mut i64);
}
pub unsafe extern "C" fn rt_slot_str(c: C, t: i64, m: *mut Map, k0: i64, k1: i64) -> *mut u64 {
    slot(c, t, m, k0, k1, true)
}
pub unsafe extern "C" fn rt_slot_int(c: C, t: i64, m: *mut Map, k0: i64) -> *mut u64 {
    slot(c, t, m, k0, 0, false)
}
#[inline(always)]
unsafe fn seek(t: i64, m: *const Map, k0: i64, k1: i64, is: bool) -> *mut u64 {
    let ew = (t >> 32) as usize;
    match (*m).find(is, k0, k1, ew) {
        Some(e) => (*m).entry(e, ew).add(2 + is as usize),
        None => std::ptr::null_mut(),
    }
}
pub unsafe extern "C" fn rt_find_str(_: C, t: i64, m: *const Map, k0: i64, k1: i64) -> *mut u64 {
    seek(t, m, k0, k1, true)
}
pub unsafe extern "C" fn rt_find_int(_: C, t: i64, m: *const Map, k0: i64) -> *mut u64 {
    seek(t, m, k0, 0, false)
}
pub unsafe extern "C" fn rt_map_get(c: C, t: i64, m: *const Map, k0: i64, k1: i64) -> *mut u64 {
    let T::Map(k, _) = ops(c).t.get(t as u32 & 0x7fff_ffff) else { unreachable!() };
    let p = seek(t, m, k0, k1, k == STR);
    if p.is_null() {
        let t = if k == STR { format!("\"{}\"", text(k0 as *const u8, k1 as usize)) } else if k == BOOL { (k0 != 0).to_string() } else if k == FLOAT { f64::from_bits(k0 as u64).to_string() } else { k0.to_string() };
        (*c).trap(format!("the map has no key {}; `m.get(key, 0)` gives another value for a missing key, and `m.has(key)` asks", t));
    }
    p
}
/// Like `rt_map_get`, but a missing key reads as a fresh value.
pub unsafe extern "C" fn rt_map_peek(c: C, t: i64, m: *const Map, k0: i64, k1: i64) -> *mut u64 {
    let T::Map(k, v) = ops(c).t.get(t as u32 & 0x7fff_ffff) else { unreachable!() };
    let p = seek(t, m, k0, k1, k == STR);
    if !p.is_null() {
        return p;
    }
    if let Some(b) = (*c).blanks.iter().find(|b| b.0 == v) {
        return b.1;
    }
    let w = Box::leak(vec![0i64; ops(c).t.words(v)].into_boxed_slice()).as_mut_ptr();
    ops(c).init(v, w, Box::leak(Box::new(super::arena::Arena::new_small(1 << 16))));
    (*c).blanks.push((v, w as *mut u64));
    w as *mut u64
}
/// Entry `i` (key words, then value words), or null if it was removed.
pub unsafe extern "C" fn rt_map_at(c: C, ty: Ty, m: *const Map, i: usize) -> *mut u64 {
    let (_, _, _, ew) = map_shape(&ops(c), ty);
    let p = (*m).entry(i, ew);
    if *p == 0 { std::ptr::null_mut() } else { p.add(1) }
}
pub unsafe extern "C" fn rt_clear(c: C, ty: Ty, h: *mut u8) {
    match ops(c).t.get(ty) {
        T::Array(_) => (*(h as *mut Arr)).len = 0,
        _ => (*(h as *mut Map)).clear(),
    }
}
pub unsafe extern "C" fn rt_reverse(c: C, ty: Ty, h: *mut Arr) {
    let o = ops(c);
    let T::Array(e) = o.t.get(ty) else { unreachable!() };
    let st = o.t.stride(e);
    let (d, n) = ((*h).data, (*h).len);
    for i in 0..n / 2 {
        std::ptr::swap_nonoverlapping(d.add(i * st), d.add((n - 1 - i) * st), st);
    }
}
pub unsafe extern "C" fn rt_remove(c: C, ty: Ty, h: *mut u8, k0: i64, k1: i64) {
    let o = ops(c);
    match o.t.get(ty) {
        T::Array(e) => {
            let a = &mut *(h as *mut Arr);
            if k0 as u64 >= a.len as u64 {
                return (*c).trap(format!("index {} is outside the array, which has {} elements", k0, a.len));
            }
            let st = o.t.stride(e);
            let i = k0 as usize;
            std::ptr::copy(a.data.add((i + 1) * st), a.data.add(i * st), (a.len - i - 1) * st);
            a.len -= 1;
        }
        _ => {
            let (k, _, _, ew) = map_shape(&o, ty);
            let m = &mut *(h as *mut Map);
            let is = k == STR;
            m.remove(is, k0, k1, ew);
        }
    }
}
pub unsafe extern "C" fn rt_eq(c: C, ty: Ty, a: *const i64, b: *const i64) -> i64 {
    ops(c).eq(ty, a, b) as i64
}

unsafe fn cmp_key(ty: Ty, a: *const i64, b: *const i64) -> std::cmp::Ordering {
    match ty {
        FLOAT => f64::from_bits(*a as u64).total_cmp(&f64::from_bits(*b as u64)),
        STR => str_of(a).cmp(str_of(b)),
        _ => (*a).cmp(&*b),
    }
}
/// Sorts rows of keys by one number at a time: a key, or eight bytes of a text from `skip` on. Then those
/// that are still equal by the next. `o` is where the first of `tys` lies in a row.
#[allow(clippy::too_many_arguments)]
unsafe fn by_parts(c: &mut Ctx, v: &mut [super::sort::Pair], keys: *const i64, kw: usize, tys: &[Ty], o: usize, skip: usize, compare: &dyn Fn(u32, u32) -> std::cmp::Ordering) {
    let Some((t, rest)) = tys.split_first() else { return };
    let mut longest = 0;
    for p in v.iter_mut() {
        let k = keys.add(p.1 as usize * kw + o);
        p.0 = match *t {
            FLOAT => super::sort::float_key(*k as u64),
            STR => {
                let s = str_of(k);
                longest = longest.max(s.len());
                let s = s.get(skip..).unwrap_or(&[]);
                match s.first_chunk() {
                    Some(b) => u64::from_be_bytes(*b),
                    None => {
                        let mut b = [0u8; 8];
                        b[..s.len()].copy_from_slice(s);
                        u64::from_be_bytes(b)
                    }
                }
            }
            _ => *k as u64 ^ 1 << 63,
        };
    }
    super::sort::sort(c, v);
    if rest.is_empty() && *t != STR {
        return;
    }
    let w = if *t == STR { 2 } else { 1 };
    for r in v.chunk_by_mut(|a, b| a.0 == b.0).filter(|r| r.len() > 1) {
        let len = |p: &super::sort::Pair| *keys.add(p.1 as usize * kw + o + 1);
        if r.len() < 32 || skip > 200 {
            r.sort_by(|a, b| compare(a.1, b.1));
        } else if *t == STR && longest > skip + 8 && r.iter().any(|p| len(p) as usize > skip + 8) {
            by_parts(c, r, keys, kw, tys, o, skip + 8, compare);
        } else if *t == STR && r.iter().any(|p| len(p) != len(&r[0])) {
            // Zero bytes at the end of a text: the shorter one comes first.
            r.sort_by(|a, b| compare(a.1, b.1));
        } else {
            by_parts(c, r, keys, kw, rest, o + w, 0, compare);
        }
    }
}
/// Stable sort. `keys` holds one row of key words per element, or is null to compare the elements.
pub unsafe extern "C" fn rt_sort(c: C, h: *mut Arr, e: Ty, keys: *const i64, id: usize) {
    let o = ops(c);
    let n = (*h).len;
    let st = o.t.stride(e);
    use super::sort::{sort, Float, Int, Pair};
    // The elements themselves are the keys, unless rows of keys were made for them.
    let own = [e];
    let sh: &'static super::Shared = (*c).shared;
    let (tys, keys): (&[Ty], _) = if keys.is_null() { (&own, (*h).data as *const i64) } else { (&sh.sorts[id], keys) };
    if tys.as_ptr() == own.as_ptr() {
        match e {
            INT => return sort(&mut *c, std::slice::from_raw_parts_mut((*h).data as *mut Int, n)),
            FLOAT => return sort(&mut *c, std::slice::from_raw_parts_mut((*h).data as *mut Float, n)),
            BOOL => return std::slice::from_raw_parts_mut((*h).data, n).sort_unstable(),
            _ => {}
        }
    }
    let kw: usize = tys.iter().map(|t| o.t.words(*t)).sum();
    let compare = |a: u32, b: u32| {
        let (mut x, mut y) = (keys.add(a as usize * kw), keys.add(b as usize * kw));
        for t in tys {
            let r = cmp_key(*t, x, y);
            if r.is_ne() {
                return r;
            }
            x = x.add(o.t.words(*t));
            y = y.add(o.t.words(*t));
        }
        std::cmp::Ordering::Equal
    };
    let mut v: Vec<Pair> = (0..n as u32).map(|i| Pair(0, i)).collect();
    if n < 32 {
        v.sort_by(|a, b| compare(a.1, b.1));
    } else {
        by_parts(&mut *c, &mut v, keys, kw, tys, 0, 0, &compare);
    }
    let old = std::slice::from_raw_parts((*h).data, n * st).to_vec();
    for (i, Pair(_, j)) in v.iter().enumerate() {
        std::ptr::copy_nonoverlapping(old.as_ptr().add(*j as usize * st), (*h).data.add(i * st), st);
    }
}

// ---- numbers ----

pub extern "C" fn rt_fmod(_: C, a: u64, b: u64) -> u64 {
    let (a, b) = (f64::from_bits(a), f64::from_bits(b));
    let r = a % b;
    // As in Python, the result has the divisor's sign.
    (if r == 0.0 { 0f64.copysign(b) } else if (r < 0.0) != (b < 0.0) { r + b } else { r }).to_bits()
}
pub fn math(b: i64, x: f64, y: f64) -> f64 {
    match b {
        b if b == Bi::Exp as i64 => x.exp(),
        b if b == Bi::Ln as i64 => x.ln(),
        b if b == Bi::Log10 as i64 => x.log10(),
        b if b == Bi::Log2 as i64 => x.log2(),
        b if b == Bi::Sin as i64 => x.sin(),
        b if b == Bi::Cos as i64 => x.cos(),
        b if b == Bi::Tan as i64 => x.tan(),
        b if b == Bi::Pow as i64 => x.powf(y),
        _ => x.atan2(y),
    }
}
pub extern "C" fn rt_math(_: C, b: i64, x: u64, y: u64) -> u64 {
    math(b, f64::from_bits(x), f64::from_bits(y)).to_bits()
}

// ---- checks ----

pub unsafe extern "C" fn rt_assert(c: C) {
    (*c).trap("this assertion is false");
}
pub unsafe extern "C" fn rt_assert_cmp(c: C, ty: Ty, a: *const i64, b: *const i64, op: i64) {
    let o = ops(c);
    let show = |w| {
        let mut v = vec![];
        o.show(ty, w, &mut v);
        String::from_utf8_lossy(&v).to_string()
    };
    use crate::ast::BinOp::*;
    let t = [Eq, Ne, Lt, Le, Gt, Ge].iter().find(|x| **x as i64 == op).map(|x| x.text()).unwrap_or("?");
    (*c).trap(format!("this assertion is false: {} {} {}", show(a), t, show(b)));
}
pub unsafe extern "C" fn rt_allow(c: C, write: i64, p: *const u8, n: usize) {
    let mut a = (*c).shared.access.write().unwrap();
    let t = text(p, n).to_string();
    if write != 0 { a.writes.push(t) } else { a.reads.push(t) }
}

/// Changes text, and leaves bytes that aren't valid UTF-8 as they are.
fn whole(s: &[u8], f: impl Fn(&str) -> String) -> Vec<u8> {
    let mut v = Vec::with_capacity(s.len());
    for c in s.utf8_chunks() {
        v.extend(f(c.valid()).bytes());
        v.extend_from_slice(c.invalid());
    }
    v
}

// ---- records ----

/// Small files stay in memory up to this many bytes in all, for the next time they are read. After
/// that, a loop that keeps no text reads them into memory that is used again for the next file.
const HELD: usize = 16 << 20;

/// A plain file for one reader alone: in a buffer of this thread if it is small, else mapped. None if
/// it isn't one.
fn once(c: &mut Ctx, path: &[u8], large: bool) -> Result<Option<(File, Vec<u8>)>, String> {
    use std::io::Read;
    if path.iter().any(|c| matches!(c, b'*' | b'?' | b'[' | b'{')) || path == b"-" || c.shared.odd.load(std::sync::atomic::Ordering::Relaxed) || path.starts_with(b"/dev/") || path.starts_with(b"/proc/") {
        return Ok(None);
    }
    let Ok(name) = std::str::from_utf8(path) else { return Ok(None) };
    c.shared.access.read().unwrap().check(name, false)?;
    // What goes wrong here goes wrong again on the usual way, which has the words for it.
    let Ok(mut f) = std::fs::File::open(name) else { return Ok(None) };
    let Ok(md) = f.metadata() else { return Ok(None) };
    if !md.is_file() && !md.is_dir() {
        // A pipe can be read only once, so what it held is kept.
        let m = File::rest(&f).map_err(|e| format!("can't read `{}`: {}", name, super::io_text(&e)))?;
        c.shared.odd.store(true, std::sync::atomic::Ordering::Relaxed);
        c.shared.files.lock().unwrap().entry(name.into()).or_insert((m, crate::cache::Stat::from(&md)));
        return Ok(None);
    }
    if !md.is_file() || md.len() == 0 {
        return Ok(None);
    }
    if md.len() > SMALL as u64 && !large {
        return Ok(None);
    }
    if md.len() > SMALL as u64 {
        let Ok(m) = File::map(&f, md.len() as usize, name) else { return Ok(None) };
        if File::odd(m.bytes()) {
            unsafe { m.unmap() };
            return Ok(None);
        }
        return Ok(Some((m, vec![])));
    }
    super::file::changed(true);
    let mut b = c.bufs.pop().unwrap_or_else(|| vec![0; SMALL + 256]);
    let mut n = 0;
    while n <= SMALL {
        match f.read(&mut b[n..SMALL + 1]) {
            Ok(0) => break,
            Ok(k) => {
                n += k;
                if n as u64 == md.len() {
                    break;
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => {
                n = SMALL + 1;
                break;
            }
        }
    }
    if n > SMALL || File::odd(&b[..n]) {
        c.bufs.push(b);
        return Ok(None);
    }
    b[n..n + 128].fill(0);
    Ok(Some((File { ptr: b.as_ptr(), len: n }, b)))
}

/// Text from a buffer that a reader will use again is copied, any other stays where it is.
pub unsafe extern "C" fn rt_keep(c: C, p: *const u8, n: usize) -> *const u8 {
    let c = &mut *c;
    if c.scanners.iter().any(|s| s.own.as_ref().is_some_and(|(_, b)| b.as_ptr_range().contains(&p))) {
        return c.arena.copy(s(p, n));
    }
    p
}
pub unsafe extern "C" fn rt_src_open(c: C, id: usize, p: *const u8, n: usize) -> *mut Scanner {
    let c = &mut *c;
    let (plan, rec, stays) = &c.shared.srcs[id];
    // Loops that were left early didn't give their readers back. Those of functions that have returned
    // lie deeper on the stack; one of this very loop is from its last time round.
    let here: usize;
    std::arch::asm!("mov {}, rsp", out(reg) here, options(nomem, nostack, preserves_flags));
    while c.scanners.last().is_some_and(|s| s.frame < here || s.frame == here && std::ptr::eq(s.plan, plan)) {
        c.drop_scanner();
    }
    let path = std::slice::from_raw_parts(p, n);
    if *stays > 0 && c.shared.held.load(std::sync::atomic::Ordering::Relaxed) > HELD {
        match once(c, path, *stays == 2) {
            Ok(Some((m, b))) => {
                // From here on new keys are copied, as this buffer will hold other text.
                c.copy_keys |= *stays == 1;
                let mut sc = match c.idle.take() {
                    Some(s) if std::ptr::eq(s.plan, plan) => s,
                    _ => Box::new(Scanner::new(plan, c.shared.types.words(*rec), *rec)),
                };
                sc.at = -1;
                sc.range(std::ptr::null(), std::ptr::null());
                sc.files(vec![m]);
                sc.own = Some((m, b));
                sc.path = (p, n);
                sc.frame = here;
                c.scanners.push(sc);
                return &mut **c.scanners.last_mut().unwrap();
            }
            Ok(None) => {}
            Err(e) => {
                c.trap(e);
                return std::ptr::null_mut();
            }
        }
    }
    match super::flow::open(c, &super::file::name(path)) {
        Ok(f) => {
            if let (false, [(p, m)]) = (c.worker, &f[..]) {
                super::scan::unseen(c, plan, p, m);
            }
            let mut sc = Box::new(Scanner::new(plan, c.shared.types.words(*rec), *rec));
            sc.files(f.into_iter().map(|x| x.1).collect());
            sc.frame = here;
            c.scanners.push(sc);
            &mut **c.scanners.last_mut().unwrap()
        }
        Err(e) => {
            c.trap(e);
            std::ptr::null_mut()
        }
    }
}
#[inline(always)]
unsafe fn src_next<const L: u8>(c: C, sc: *mut Scanner) -> i64 {
    match (*sc).next::<L>(&mut (*c).arena) {
        Ok(b) => {
            (*sc).at += 1;
            if !b {
                if let Some(m) = super::file::cut() {
                    (*c).trap(m);
                    return 0;
                }
            }
            if !b && !(*c).worker && (*sc).skipped > 0 && (*c).scanners.iter().any(|s| std::ptr::eq(&**s, sc)) {
                let (n, f) = (std::mem::take(&mut (*sc).skipped), (*sc).first_skipped as usize);
                super::flow::report_skipped(&mut *c, n, f);
            }
            if !b && (*c).scanners.last().is_some_and(|s| std::ptr::eq(&**s, sc)) {
                (*c).drop_scanner();
            }
            b as i64
        }
        Err((m, at)) => {
            let t = if m == super::scan::RECUT { m } else { locate(&*c, at, &m) };
            (*c).trap(t);
            0
        }
    }
}
unsafe extern "C" fn src_next_0(c: C, sc: *mut Scanner) -> i64 {
    src_next::<0>(c, sc)
}
#[target_feature(enable = "avx2,bmi1,bmi2,popcnt,lzcnt")]
unsafe extern "C" fn src_next_1(c: C, sc: *mut Scanner) -> i64 {
    src_next::<1>(c, sc)
}
#[target_feature(enable = "avx512f,avx512bw,avx512vl,avx2,bmi1,bmi2,popcnt,lzcnt")]
unsafe extern "C" fn src_next_2(c: C, sc: *mut Scanner) -> i64 {
    src_next::<2>(c, sc)
}
/// The record reader for this processor: `src_next(scanner) -> is there one`.
pub fn rt_src_next() -> usize {
    match super::simd::level() {
        2 => src_next_2 as *const () as usize,
        1 => src_next_1 as *const () as usize,
        _ => src_next_0 as *const () as usize,
    }
}

// ---- everything else ----

pub unsafe extern "C" fn rt_builtin(c: C, b: i64, ty: Ty, a: *const i64, o: *mut i64) {
    let mut op = ops(c);
    op.flat = ty & FLAT != 0;
    let ty = ty & !FLAT;
    let bi: Bi = std::mem::transmute(b as u8);
    let c = &mut *c;
    let str1 = || str_of(a);
    let str2 = || str_of(a.add(2));
    macro_rules! out_str {
        ($s:expr) => {{
            let v = $s;
            *o = c.string(v.as_ref()) as i64;
            *o.add(1) = c.ret;
        }};
    }
    let sub = |o: *mut i64, s: &[u8]| {
        *o = s.as_ptr() as i64;
        *o.add(1) = s.len() as i64;
    };
    let strs = |c: &mut Ctx, v: &[&[u8]]| {
        let h = new_arr(&mut c.arena, v.len(), v.len(), 16);
        for (i, s) in v.iter().enumerate() {
            sub(((*h).data as *mut i64).add(i * 2), s);
        }
        h as i64
    };
    match bi {
        Bi::ToInt | Bi::ToFloat => {
            let t = if bi == Bi::ToInt { INT } else { FLOAT };
            match super::scan::number(str1(), t) {
                Some(v) => *o = v,
                None => c.trap(format!("\"{}\" isn't {}", String::from_utf8_lossy(str1()), if t == INT && str1().len() > 18 && str1().trim_ascii().iter().all(|b| b.is_ascii_digit() || *b == b'-') { "a number that an int can hold (up to 9223372036854775807); use `.int_or(0)`, or `float(x)`" } else if t == INT { "a whole number; use `.int_or(0)` for a fallback" } else { "a number; use `.float_or(0.0)` for a fallback" })),
            }
        }
        Bi::IntOr => *o = super::scan::number(str1(), INT).unwrap_or(*a.add(2)),
        Bi::FloatOr => *o = super::scan::number(str1(), FLOAT).unwrap_or(*a.add(2)),
        Bi::Hash => *o = (hash_bytes(*a as *const u8, *a.add(1) as usize) >> 1) as i64,
        Bi::StrContains => *o = (find(str1(), str2()) >= 0) as i64,
        Bi::StrFind => {
            let h = str1();
            let k = find(h, str2());
            *o = if k > 0 { which(c, h, k as usize) } else { k };
        }
        Bi::StrStarts => *o = str1().starts_with(str2()) as i64,
        Bi::StrEnds => *o = str1().ends_with(str2()) as i64,
        Bi::StrTrim => {
            let mut h = str1().trim_ascii();
            // White space beyond ASCII, such as the no-break space.
            while !h.is_empty() && (h[0] >= 0x80 || h[0] == 11) && white(&h[..char_at(h, 0)]) {
                h = h[char_at(h, 0)..].trim_ascii_start();
            }
            while h.last().is_some_and(|b| *b >= 0x80 || *b == 11) {
                let k = from_end(h, 1).unwrap_or(0);
                if !white(&h[k..]) {
                    break;
                }
                h = h[..k].trim_ascii_end();
            }
            sub(o, h)
        }
        Bi::StrLower => out_str!(whole(str1(), |s| s.to_lowercase())),
        Bi::StrUpper => out_str!(whole(str1(), |s| s.to_uppercase())),
        Bi::StrReplace => {
            let (h, x, y) = (str1(), str2(), str_of(a.add(4)));
            if x.is_empty() {
                return sub(o, h);
            }
            let mut v = vec![];
            let mut at = 0;
            loop {
                let k = find(&h[at..], x);
                if k < 0 {
                    break;
                }
                v.extend_from_slice(&h[at..at + k as usize]);
                v.extend_from_slice(y);
                at += k as usize + x.len();
            }
            v.extend_from_slice(&h[at..]);
            out_str!(v)
        }
        Bi::StrRepeat => {
            let n = (*a.add(2)).max(0) as usize;
            out_str!(str1().repeat(n))
        }
        Bi::StrFirst => {
            let h = str1();
            let k = place(c, h, *a.add(2));
            sub(o, &h[..k]);
        }
        Bi::StrLast => {
            let h = str1();
            sub(o, &h[from_end(h, (*a.add(2)).clamp(0, h.len() as i64)).unwrap_or(0)..]);
        }
        Bi::Chars => *o = chars(c, str1()),
        Bi::WasSet => {
            if *a == *a.add(1) {
                return c.trap(String::from_utf8_lossy(str_of(a.add(2))).to_string());
            }
            *o = *a;
        }
        Bi::FloorDiv => {
            // As Python: from the rest, which is exact, and not from the rounded quotient.
            let (x, y) = (f64::from_bits(*a as u64), f64::from_bits(*a.add(1) as u64));
            let r = x % y;
            let mut q = (x - r) / y;
            if r != 0.0 && (r < 0.0) != (y < 0.0) {
                q -= 1.0;
            }
            let f = if q == 0.0 { 0f64.copysign(x / y) } else { q.floor() };
            *o = (if !q.is_finite() { (x / y).floor() } else if q - f > 0.5 { f + 1.0 } else { f }).to_bits() as i64;
        }
        Bi::RoundTo => {
            let (x, d) = (f64::from_bits(*a as u64), *a.add(1) as usize);
            let tens = 10f64.powi(d as i32);
            let y = x * tens;
            // Clearly on one side of the middle, or as exactly as the number is.
            let r = if y.abs() < 1e14 && (y.fract().abs() - 0.5).abs() > 1e-3 { y.round() / tens } else if x.is_finite() { format!("{:.*}", d, x).parse().unwrap() } else { x };
            *o = r.to_bits() as i64;
        }
        Bi::StrChar => {
            let (h, i) = (str1(), *a.add(2));
            let at = if i < 0 { from_end(h, -i) } else { Some(place(c, h, i)).filter(|k| *k < h.len()) };
            match at {
                Some(k) => sub(o, &h[k..k + char_at(h, k)]),
                None => c.trap(format!("character {} is outside this string, which has {}", i, count(h))),
            }
        }
        Bi::StrEnd => *o = (chars(c, str1()) - *a.add(2)).max(0),
        Bi::StrCount => {
            let (h, x) = (str1(), str2());
            let (mut n, mut at) = (0, 0);
            if x.is_empty() {
                n = String::from_utf8_lossy(h).chars().count() as i64 + 1;
            } else {
                loop {
                    let k = find(&h[at..], x);
                    if k < 0 {
                        break;
                    }
                    n += 1;
                    at += k as usize + x.len();
                }
            }
            *o = n;
        }
        Bi::StrIs => {
            let (h, k) = (str1(), *a.add(2));
            let s = String::from_utf8_lossy(h);
            let all = |f: fn(char) -> bool| !s.is_empty() && s.chars().all(f);
            *o = match k {
                0 => all(|c| c.is_ascii_digit()),
                1 => all(char::is_alphabetic),
                2 => all(char::is_alphanumeric),
                3 => s.chars().any(char::is_uppercase) && !s.chars().any(char::is_lowercase),
                4 => s.chars().any(char::is_lowercase) && !s.chars().any(char::is_uppercase),
                _ => all(char::is_whitespace),
            } as i64;
        }
        Bi::StrRFind => {
            let (h, x) = (str1(), str2());
            *o = if x.len() > h.len() { -1 } else { (0..=h.len() - x.len()).rev().find(|i| h[*i..].starts_with(x)).map_or(-1, |i| which(c, h, i)) };
        }
        // `capitalize`, or the characters from the last to the first.
        Bi::StrTurn => {
            let first = *a.add(2) == 0;
            out_str!(whole(str1(), |s| {
                if !first {
                    return s.chars().rev().collect();
                }
                let mut c = s.chars();
                c.next().map_or(String::new(), |x| {
                    let mut u = x.to_uppercase();
                    u.next().into_iter().chain(u.flat_map(char::to_lowercase)).collect::<String>() + &c.as_str().to_lowercase()
                })
            }))
        }
        // As wide as this, with another character on the left (1), the right (2) or both sides (3), or with
        // zeros after the sign (0).
        Bi::StrPad => {
            let (s, w, fill, how) = (str1(), *a.add(2), str_of(a.add(3)), *a.add(5));
            let n = String::from_utf8_lossy(s).chars().count() as i64;
            let k = (w - n).clamp(0, 1 << 30) as usize;
            let left = match how { 0 | 1 => k, 2 => 0, _ => k / 2 + (k & w as usize & 1) };
            let sign = (how == 0 && matches!(s.first(), Some(b'-' | b'+'))) as usize;
            let mut v = Vec::with_capacity(s.len() + k * fill.len());
            v.extend(&s[..sign]);
            (0..left).for_each(|_| v.extend(fill));
            v.extend(&s[sign..]);
            (0..k - left).for_each(|_| v.extend(fill));
            out_str!(v)
        }
        Bi::Ord => {
            let s = String::from_utf8_lossy(str1());
            let mut i = s.chars();
            match (i.next(), i.next()) {
                (Some(ch), None) => *o = ch as i64,
                _ => c.trap(format!("`ord` takes one character, not \"{}\"", s.chars().take(40).collect::<String>())),
            }
        }
        Bi::Chr => match u32::try_from(*a).ok().and_then(char::from_u32) {
            Some(ch) => out_str!(ch.to_string()),
            None => c.trap(format!("no character has the number {}", *a)),
        },
        Bi::StrTitle => out_str!(whole(str1(), |s| {
            let mut up = true;
            let mut r = String::with_capacity(s.len());
            for ch in s.chars() {
                if up {
                    let mut u = ch.to_uppercase();
                    r.extend(u.next());
                    r.extend(u.flat_map(char::to_lowercase))
                } else { r.extend(ch.to_lowercase()) }
                up = !ch.is_alphabetic();
            }
            r
        })),
        // Which characters to take off (none: white space), and from which end: 1 left, 2 right, 3 both.
        Bi::StrStrip => {
            let (mut h, set, ends) = (str1(), str2(), *a.add(4));
            let set: Option<Vec<&[u8]>> = if set.is_empty() { None } else {
                let mut v = vec![];
                let mut i = 0;
                while i < set.len() {
                    let w = char_at(set, i);
                    v.push(&set[i..i + w]);
                    i += w;
                }
                Some(v)
            };
            let has = |c: &[u8]| match &set { Some(s) => s.contains(&c), None => white(c) };
            while ends & 1 != 0 && !h.is_empty() && has(&h[..char_at(h, 0)]) {
                h = &h[char_at(h, 0)..];
            }
            while ends & 2 != 0 && !h.is_empty() {
                let k = from_end(h, 1).unwrap_or(0);
                if !has(&h[k..]) {
                    break;
                }
                h = &h[..k];
            }
            sub(o, h)
        }
        // At most `n` cuts, from the left or, for a negative `n`, from the right.
        Bi::StrSplitN => {
            let (mut h, x, n) = (str1(), str2(), *a.add(4));
            let mut v: Vec<&[u8]> = vec![];
            while !x.is_empty() && (v.len() as i64) < n.abs() {
                let k = if n > 0 { find(h, x) } else if x.len() > h.len() { -1 } else { (0..=h.len() - x.len()).rev().find(|i| h[*i..].starts_with(x)).map_or(-1, |i| i as i64) };
                if k < 0 {
                    break;
                }
                let k = k as usize;
                if n > 0 {
                    v.push(&h[..k]);
                    h = &h[k + x.len()..];
                } else {
                    v.push(&h[k + x.len()..]);
                    h = &h[..k];
                }
            }
            v.push(h);
            if n < 0 {
                v.reverse();
            }
            *o = strs(c, &v);
        }
        Bi::IntPow => {
            let (x, y) = (*a, *a.add(1));
            match u32::try_from(y).ok().and_then(|y| x.checked_pow(y)) {
                Some(v) => *o = v,
                None if y < 0 => c.trap(format!("{} ** {} isn't a whole number; write `float(x) ** y`", x, y)),
                None => match x {
                    0 | 1 => *o = x,
                    -1 => *o = 1 - 2 * (y & 1),
                    _ => c.trap(format!("{} ** {} doesn't fit in a 64-bit int; write `float(x) ** y`", x, y)),
                },
            }
        }
        Bi::ReMatches => {
            if let Some(r) = c.regex(str2()) {
                *o = r.matches(str1()) as i64;
            }
        }
        Bi::ReFindAll => {
            let Some(r) = c.regex(str2()) else { return };
            let h = str1();
            let one = r.names.len() == 1;
            if *a.add(4) < 2 {
                let mut v: Vec<&[u8]> = vec![];
                r.each(h, |r, s, e| {
                    let (s, e) = if one { r.groups(h, s, e)[1].unwrap_or((s, s)) } else { (s, e) };
                    v.push(&h[s..e])
                });
                *o = strs(c, &v);
            } else {
                let mut v = vec![];
                r.each(h, |r, s, e| v.push(r.groups(h, s, e)));
                let d = new_arr(&mut c.arena, v.len(), v.len(), 8);
                for (i, g) in v.iter().enumerate() {
                    let g: Vec<&[u8]> = g[(*a.add(4) < 3) as usize..].iter().map(|g| g.map_or(&b""[..], |(s, e)| &h[s..e])).collect();
                    *((*d).data as *mut i64).add(i) = strs(c, &g);
                }
                *o = d as i64;
            }
        }
        Bi::ReGroups => {
            let Some(r) = c.regex(str2()) else { return };
            let h = str1();
            let v: Vec<&[u8]> = match r.first(h) {
                Some((s, e)) => r.groups(h, s, e).iter().map(|g| g.map_or(&b""[..], |(s, e)| &h[s..e])).collect(),
                None => vec![],
            };
            *o = strs(c, &v);
        }
        Bi::ReSplit => {
            let Some(r) = c.regex(str2()) else { return };
            let h = str1();
            let mut v: Vec<&[u8]> = vec![];
            let mut at = 0;
            r.each(h, |_, s, e| {
                if s < e {
                    v.push(&h[at..s]);
                    at = e;
                }
            });
            v.push(&h[at..]);
            *o = strs(c, &v);
        }
        Bi::ReReplace => {
            let Some(r) = c.regex(str2()) else { return };
            let (h, t, py) = (str1(), str_of(a.add(4)), *a.add(6) != 0);
            // `$1` or `\\1`, `${name}`, and `$$` for a dollar.
            let mut parts: Vec<Result<&[u8], usize>> = vec![];
            let (mut i, mut from) = (0, 0);
            while i < t.len() {
                let named = py && t[i..].starts_with(b"\\g<");
                let slash = named || t[i] == b'\\' && t.get(i + 1).is_some_and(|b| b.is_ascii_digit());
                if (py || t[i] != b'$') && !slash || i + 1 == t.len() {
                    i += 1;
                    continue;
                }
                let brace = named || t[i + 1] == b'{';
                let s = i + 1 + brace as usize + named as usize;
                let n = t[s..].iter().take_while(|b| if brace { **b != b'}' && **b != b'>' } else { b.is_ascii_digit() }).count();
                let name = String::from_utf8_lossy(&t[s..s + n]);
                if t[i + 1] == b'$' {
                    parts.push(Ok(&t[from..=i]));
                    i += 2;
                } else if n == 0 {
                    i += 1;
                    continue;
                } else {
                    let g = match name.parse::<usize>() {
                        Ok(g) if g <= r.names.len() => Some(g),
                        Ok(_) => None,
                        _ => r.names.iter().position(|x| x.as_deref() == Some(&name)).map(|g| g + 1),
                    };
                    let Some(g) = g else {
                        let k = r.names.len();
                        return c.trap(format!("the replacement uses group `{}`, and the pattern has {} group{}; write `$$` for a dollar", name, k, if k == 1 { "" } else { "s" }));
                    };
                    parts.push(Ok(&t[from..i]));
                    parts.push(Err(g));
                    i = s + n + brace as usize;
                }
                from = i;
            }
            parts.push(Ok(&t[from..]));
            let groups = parts.iter().any(|p| p.is_err());
            let mut v: Vec<u8> = vec![];
            let mut at = 0;
            let mut any = false;
            r.each(h, |r, s, e| {
                any = true;
                v.extend_from_slice(&h[at..s]);
                let g = if groups { r.groups(h, s, e) } else { vec![] };
                for p in &parts {
                    match p {
                        Ok(t) => v.extend_from_slice(t),
                        Err(k) => {
                            if let Some((s, e)) = g[*k] {
                                v.extend_from_slice(&h[s..e])
                            }
                        }
                    }
                }
                at = e;
            });
            if !any {
                return sub(o, h);
            }
            v.extend_from_slice(&h[at..]);
            out_str!(v)
        }
        Bi::Time => {
            let (s, f) = (str1(), str2());
            let t = if f.is_empty() { super::time::guess(s, &mut c.clock) } else { super::time::parse(s.trim_ascii(), &String::from_utf8_lossy(f)) };
            match t {
                Some(t) => *o = t.div_euclid(*a.add(4)),
                None => {
                    let zone = |f: &str| f.contains("%Z") && s.split(|b| !b.is_ascii_alphabetic()).any(|w| w.len() > 2 && w.is_ascii() && w.iter().all(u8::is_ascii_uppercase));
                    let year = f.is_empty() && super::time::parse(s.trim_ascii(), "%b %e %H:%M:%S").is_some();
                    let s = String::from_utf8_lossy(&s[..s.len().min(60)]).to_string();
                    if year {
                        return c.trap(format!("\"{}\" doesn't say the year; put it in front, as in `time(\"2026 \" + s, \"%Y %b %d %H:%M:%S\")`", s));
                    }
                    if zone(&String::from_utf8_lossy(f)) {
                        return c.trap(format!("the zone in \"{}\" can't be told from its name: only UTC and GMT are known, or a number as in `+0530` with `%z`", s));
                    }
                    c.trap(if f.is_empty() { format!("can't read \"{}\" as a time; say how it is written, as in `time(s, \"%d/%m/%Y %H:%M\")`", s) } else { format!("\"{}\" isn't written as \"{}\"", s, String::from_utf8_lossy(f)) })
                }
            }
        }
        Bi::FormatTime => {
            let ms = (*a).saturating_mul(*a.add(3));
            let mut v = std::mem::take(&mut c.text);
            v.clear();
            super::time::format(ms, str_of(a.add(1)), &mut v);
            out_str!(&v[..]);
            c.text = v;
        }
        Bi::Now => {
            let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
            *o = t / *a;
        }
        Bi::StrSplit => {
            let (h, x) = (str1(), str2());
            if x.is_empty() {
                return c.trap("`split` needs a separator; `.words()` splits on spaces");
            }
            let r = new_arr(&mut c.arena, 0, 8, 16);
            let put = |w: &[u8]| {
                if (*r).len == (*r).cap {
                    grow(r, 16, (*r).len + 1);
                }
                sub(((*r).data as *mut i64).add((*r).len * 2), w);
                (*r).len += 1;
            };
            let mut at = 0;
            if let [b] = x {
                super::simd::each(h, *b, |to| {
                    put(&h[at..to]);
                    at = to + 1;
                });
            } else {
                loop {
                    let k = find(&h[at..], x);
                    if k < 0 {
                        break;
                    }
                    put(&h[at..at + k as usize]);
                    at += k as usize + x.len();
                }
            }
            put(&h[at..]);
            *o = r as i64;
        }
        Bi::StrLines => {
            let h = str1();
            let mut v: Vec<&[u8]> = h.split(|b| *b == b'\n').map(|l| l.strip_suffix(b"\r").unwrap_or(l)).collect();
            if h.is_empty() || h.ends_with(b"\n") {
                v.pop();
            }
            *o = strs(c, &v);
        }
        Bi::StrWords => {
            // Written straight into the array, which can take more room while it is the newest thing here.
            let h = str1();
            if !h.is_ascii() {
                if let Ok(s) = std::str::from_utf8(h) {
                    if s.chars().any(|c| !c.is_ascii() && c.is_whitespace()) {
                        let v: Vec<&[u8]> = s.split_whitespace().map(str::as_bytes).collect();
                        *o = strs(c, &v);
                        return;
                    }
                }
            }
            let r = new_arr(&mut c.arena, 0, 8, 16);
            let mut at = 0;
            super::simd::words(h, |to| {
                if to > at {
                    if (*r).len == (*r).cap {
                        grow(r, 16, (*r).len + 1);
                    }
                    sub(((*r).data as *mut i64).add((*r).len * 2), &h[at..to]);
                    (*r).len += 1;
                }
                at = to + 1;
            });
            *o = r as i64;
        }
        Bi::StrChars => {
            let s = str1();
            let mut v: Vec<&[u8]> = Vec::with_capacity(s.len());
            for part in s.utf8_chunks() {
                let t = part.valid();
                v.extend(t.char_indices().map(|(i, c)| &t.as_bytes()[i..i + c.len_utf8()]));
                v.extend(part.invalid().chunks(1));
            }
            *o = strs(c, &v);
        }
        Bi::ArrJoin => {
            let h = &*(*a as *const Arr);
            let sep = str_of(a.add(1));
            let mut v = vec![];
            for i in 0..h.len {
                if i > 0 {
                    v.extend_from_slice(sep);
                }
                v.extend_from_slice(str_of((h.data as *const i64).add(i * 2)));
            }
            out_str!(v)
        }
        Bi::Parts => {
            let n = (*(*a as *const Arr)).len as i64;
            if n != *a.add(1) {
                return c.trap(format!("{} variables take these apart, and there {} {}", *a.add(1), if n == 1 { "is" } else { "are" }, n));
            }
            *o = *a;
        }
        Bi::ArrConcat => {
            let T::Array(e) = op.t.get(ty) else { unreachable!() };
            let (x, y) = (&*(*a as *const Arr), &*(*a.add(1) as *const Arr));
            let st = op.t.stride(e);
            let ar: *mut _ = &mut c.arena;
            let r = new_arr(ar, x.len + y.len, x.len + y.len, st);
            for (h, at) in [(x, 0), (y, x.len)] {
                let to = (*r).data.add(at * st);
                if op.t.has_container(e) {
                    for i in 0..h.len {
                        op.copy(e, h.data.add(i * st) as _, to.add(i * st) as _, ar, false);
                    }
                } else {
                    std::ptr::copy_nonoverlapping(h.data, to, h.len * st);
                }
            }
            *o = r as i64;
        }
        // `a & b`, `a - b` and `a | b` of two sets, in the order of `a` and then `b`.
        Bi::SetOp => {
            let (k, _, kw, ew) = map_shape(&op, ty);
            let (x, y) = (&*(*a as *const Map), &*(*a.add(1) as *const Map));
            let r = new_map(&mut c.arena);
            let is = k == STR;
            let how = *a.add(2);
            for (h, second) in [(x, false), (y, true)] {
                if second && how != 2 {
                    break;
                }
                for i in 0..h.used {
                    let p = h.entry(i, ew);
                    if *p == 0 || *p.add(1 + kw) == 0 {
                        continue;
                    }
                    let (k0, k1) = (*p.add(1) as i64, if is { *p.add(2) as i64 } else { 0 });
                    let has = how != 2 && y.find(is, k0, k1, ew).is_some_and(|j| *y.entry(j, ew).add(1 + kw) != 0);
                    if how == 2 || has == (how == 0) {
                        let (q, _) = (*r).slot(is, k0, k1, ew, false);
                        *q.add(1 + kw) = 1;
                    }
                }
            }
            *o = r as i64;
        }
        Bi::ArrFirst | Bi::ArrLast => {
            let T::Array(e) = op.t.get(ty) else { unreachable!() };
            let h = *a as *const Arr;
            let n = (*a.add(1)).clamp(0, (*h).len as i64) as usize;
            let lo = if bi == Bi::ArrFirst { 0 } else { (*h).len - n };
            *o = slice(&op, c, e, h, lo, lo + n) as i64;
        }
        Bi::ArrContains | Bi::ArrIndexOf => {
            let T::Array(e) = op.t.get(ty) else { unreachable!() };
            let h = &*(*a as *const Arr);
            let st = op.t.stride(e);
            let k = (0..h.len).position(|i| if e == BOOL { *h.data.add(i) as i64 == *a.add(1) } else { op.eq(e, h.data.add(i * st) as _, a.add(1)) });
            *o = if bi == Bi::ArrContains { k.is_some() as i64 } else { k.map(|k| k as i64).unwrap_or(-1) };
        }
        Bi::ArrSum | Bi::ArrMax | Bi::ArrMin => {
            let T::Array(e) = op.t.get(ty) else { unreachable!() };
            let h = &*(*a as *const Arr);
            if h.len == 0 && bi != Bi::ArrSum {
                return c.trap("an empty array has no largest or smallest value");
            }
            if e == STR {
                let v = (0..h.len).map(|i| str_of((h.data as *const i64).add(i * 2)));
                sub(o, if bi == Bi::ArrMax { v.max() } else { v.min() }.unwrap());
            } else if e == FLOAT {
                let v = std::slice::from_raw_parts(h.data as *const f64, h.len);
                let r = match bi {
                    Bi::ArrSum => {
                        // What rounding loses is added at the end, as Python does.
                        let (mut s, mut lost) = (0.0f64, 0.0f64);
                        for x in v {
                            let t = s + x;
                            lost += if s.abs() >= x.abs() { (s - t) + x } else { (x - t) + s };
                            s = t;
                        }
                        if lost.is_finite() { s + lost } else { s }
                    }
                    Bi::ArrMax => v.iter().copied().fold(f64::NEG_INFINITY, |a, b| if a > b { a } else { b }),
                    _ => v.iter().copied().fold(f64::INFINITY, |a, b| if a < b { a } else { b }),
                };
                *o = r.to_bits() as i64;
            } else {
                let v = std::slice::from_raw_parts(h.data as *const i64, h.len);
                *o = match bi {
                    Bi::ArrSum => match v.iter().try_fold(0i64, |a, b| a.checked_add(*b)) {
                        Some(x) => x,
                        None => return c.trap("the sum doesn't fit in an int"),
                    },
                    Bi::ArrMax => *v.iter().max().unwrap(),
                    _ => *v.iter().min().unwrap(),
                };
            }
        }
        Bi::MapKeys | Bi::MapValues => {
            let (k, v, kw, ew) = map_shape(&op, ty);
            let m = &*(*a as *const Map);
            let (t, off) = if bi == Bi::MapKeys { (k, 1) } else { (v, 1 + kw) };
            let st = op.t.stride(t);
            let ar: *mut _ = &mut c.arena;
            let h = new_arr(ar, m.len, m.len, st);
            let mut n = 0;
            for i in 0..m.used {
                let p = m.entry(i, ew);
                if *p == 0 {
                    continue;
                }
                if t == BOOL {
                    *(*h).data.add(n) = *p.add(off) as u8;
                } else {
                    op.copy(t, p.add(off) as _, (*h).data.add(n * st) as _, ar, false);
                }
                n += 1;
            }
            *o = h as i64;
        }
        // A tuple as a map's key: its parts one after another, texts with their length in front.
        Bi::Pack => {
            fn put(t: &Types, ty: Ty, a: &mut *const i64, v: &mut Vec<u8>) {
                unsafe {
                    match t.get(ty) {
                        T::Struct(s) => t.structs[s as usize].fields.iter().for_each(|f| put(t, f.ty, a, v)),
                        T::Str => {
                            let s = str_of(*a);
                            v.extend((s.len() as u32).to_le_bytes());
                            v.extend(s);
                            *a = a.add(2);
                        }
                        // The two zeros are one key.
                        T::Float if f64::from_bits(**a as u64) == 0.0 => {
                            v.extend([0; 8]);
                            *a = a.add(1);
                        }
                        _ => {
                            v.extend((**a).to_le_bytes());
                            *a = a.add(1);
                        }
                    }
                }
            }
            let mut v = Vec::with_capacity(64);
            put(op.t, ty, &mut (a as *const i64), &mut v);
            out_str!(v)
        }
        Bi::Unpack => {
            fn get(t: &Types, ty: Ty, s: &mut *const u8, o: &mut *mut i64) {
                unsafe {
                    match t.get(ty) {
                        T::Struct(x) => t.structs[x as usize].fields.iter().for_each(|f| get(t, f.ty, s, o)),
                        T::Str => {
                            let n = (*s as *const u32).read_unaligned() as usize;
                            **o = s.add(4) as i64;
                            *o.add(1) = n as i64;
                            *s = s.add(4 + n);
                            *o = o.add(2);
                        }
                        _ => {
                            **o = (*s as *const i64).read_unaligned();
                            *s = s.add(8);
                            *o = o.add(1);
                        }
                    }
                }
            }
            get(op.t, *a.add(2) as Ty, &mut (*a as *const u8), &mut { o });
        }
        Bi::ToJson => {
            let mut v = vec![];
            op.show(ty, a, &mut v);
            out_str!(v)
        }
        Bi::FromJson => {
            let want = *a.add(2) as Ty;
            let i = c.readers.iter().position(|r| r.0 == want).unwrap_or_else(|| {
                let mut v = vec![];
                let k = super::scan::kind(op.t, want, &mut v);
                c.readers.push((want, k, super::json::Parser::new(Box::leak(v.into_boxed_slice()))));
                c.readers.len() - 1
            });
            let (_, k, p) = &mut c.readers[i];
            if let Err((m, at)) = p.whole(k, str1(), o, &mut c.arena) {
                let s = str1();
                let near = String::from_utf8_lossy(&s[at..s.len().min(at + 40)]).to_string();
                c.trap(if at == s.len() { format!("{} (at the end of the text)", m) } else { format!("{} (at byte {}: `{}`)", m, at, near) });
            }
        }
        Bi::JsonParts => {
            let s = str1();
            let m = super::value::new_map(&mut c.arena);
            let mut n = 0;
            let r = super::json::parts(s, &mut |k, v| {
                let mut b = [0u8; 20];
                let k = k.unwrap_or_else(|| {
                    let mut i = 20;
                    let mut x: usize = n;
                    loop {
                        i -= 1;
                        b[i] = b'0' + (x % 10) as u8;
                        x /= 10;
                        if x == 0 {
                            break;
                        }
                    }
                    n += 1;
                    &b[i..]
                });
                let (p, _) = (*m).slot(true, k.as_ptr() as i64, k.len() as i64, 5, true);
                sub(p.add(3) as *mut i64, v);
            });
            match r {
                Ok(()) => *o = m as i64,
                Err(at) => c.trap(format!("this isn't a JSON object or array (at byte {}: `{}`)", at, String::from_utf8_lossy(&s[at..s.len().min(at + 40)]))),
            }
        }
        Bi::Read => {
            let p = super::file::name(str1());
            match super::flow::open(c, &p) {
                Ok(f) if f.len() == 1 => {
                    sub(o, f[0].1.bytes())
                }
                Ok(_) => c.trap("`read` takes one file; loop over `lines(\"*.txt\")` for many"),
                Err(e) => c.trap(e),
            }
        }
        Bi::Files => {
            let p = super::file::name(str1());
            let hidden = *a.add(2) != 0;
            if let Err(e) = c.shared.access.read().unwrap().check(&p, false) {
                return c.trap(e);
            }
            let v = if p.contains(['*', '?', '[', '{']) && (p.contains('*') || !super::file::os(&p).exists()) {
                super::walk::find(Some(c), &p, hidden)
            } else if super::file::os(&p).exists() {
                super::walk::Paths { ends: vec![p.len()], text: p.into_bytes() }
            } else {
                Default::default()
            };
            let base = c.arena.copy(&v.text);
            let v: Vec<&[u8]> = (0..v.ends.len()).map(|i| {
                let a = if i == 0 { 0 } else { v.ends[i - 1] };
                std::slice::from_raw_parts(base.add(a), v.ends[i] - a)
            }).collect();
            *o = strs(c, &v);
        }
        Bi::Write | Bi::Append => {
            use std::io::Write;
            let p = super::file::name(str1());
            if let Err(e) = c.shared.access.read().unwrap().may_write(&p) {
                return c.trap(e);
            }
            let r = if let Some(m) = super::file::cut() {
                Err(std::io::Error::other(m))
            } else if bi == Bi::Write {
                super::flow::write(c.shared, &p, str2())
            } else {
                if super::flow::forget(c.shared, &p) {
                    c.shared.replaced.store(true, std::sync::atomic::Ordering::Relaxed);
                }
                std::fs::OpenOptions::new().append(true).create(true).open(super::file::os(&p)).and_then(|mut f| f.write_all(str2())) };
            if let Err(e) = r {
                c.trap(format!("can't write `{}`: {}", p, super::io_text(&e)));
            }
        }
        Bi::Exit => {
            c.flush();
            std::process::exit(*a as i32)
        }
        Bi::Fail => c.trap(String::from_utf8_lossy(str1()).to_string()),
        _ => c.trap(format!("internal: {:?} isn't implemented", bi)),
    }
}
/// Compares the first and last byte of `n` at 32 places at a time, then checks the candidates.
pub fn find(h: &[u8], n: &[u8]) -> i64 {
    use std::arch::x86_64::*;
    let (hl, nl) = (h.len(), n.len());
    if nl == 0 {
        return 0;
    }
    if hl < nl {
        return -1;
    }
    let mut i = 0;
    #[target_feature(enable = "avx2")]
    unsafe fn wide(h: &[u8], n: &[u8], i: &mut usize) -> i64 {
        let nl = n.len();
        let (a, z) = (_mm256_set1_epi8(n[0] as i8), _mm256_set1_epi8(n[nl - 1] as i8));
        while *i + nl + 31 <= h.len() {
            let p = h.as_ptr().add(*i);
            let x = _mm256_cmpeq_epi8(a, _mm256_loadu_si256(p as _));
            let y = _mm256_cmpeq_epi8(z, _mm256_loadu_si256(p.add(nl - 1) as _));
            let mut m = _mm256_movemask_epi8(_mm256_and_si256(x, y)) as u32;
            while m != 0 {
                let k = *i + m.trailing_zeros() as usize;
                if &h[k..k + nl] == n {
                    return k as i64;
                }
                m &= m - 1;
            }
            *i += 32;
        }
        -1
    }
    if hl >= nl + 31 && super::simd::level() > 0 {
        let r = unsafe { wide(h, n, &mut i) };
        if r >= 0 {
            return r;
        }
    }
    while i + nl <= hl {
        if h[i] == n[0] && &h[i..i + nl] == n {
            return i as i64;
        }
        i += 1;
    }
    -1
}
pub unsafe extern "C" fn rt_contains(_: C, a: *const u8, an: usize, b: *const u8, bn: usize) -> i64 {
    (find(s(a, an), s(b, bn)) >= 0) as i64
}
