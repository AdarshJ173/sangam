//! Values as the runtime sees them: words in memory plus a type.
//!
//! An array is a pointer to `{data, len, cap, arena}`. A map is a pointer to
//! `{entries, len, used, arena, cap, index, mask}`; its entries are `{hash, key words, value words}`
//! in the order the keys were first seen, and a removed entry has hash 0.

use super::arena::Arena;
use crate::diag::json_str;
use crate::hir::*;

#[repr(C)]
pub struct Arr {
    pub data: *mut u8,
    pub len: usize,
    pub cap: usize,
    pub arena: *mut Arena,
}
#[repr(C)]
pub struct Map {
    pub entries: *mut u64,
    pub len: usize,
    pub used: usize,
    pub arena: *mut Arena,
    pub cap: usize,
    /// Open addressing: high 32 bits of the hash, low 32 bits entry number + 1. Or, when the keys are
    /// ints that lie close together: 32-bit entry numbers + 1 for the `span` keys from `low` on.
    index: *mut u64,
    mask: usize,
    low: i64,
    span: usize,
    /// In a flow's private map: how entries merge, which decides what a new one starts as.
    pub merge: *const Merge,
}

#[inline(always)]
pub fn mix(a: u64, b: u64) -> u64 {
    let r = a as u128 * b as u128;
    r as u64 ^ (r >> 64) as u64
}
const K0: u64 = 0xa0761d6478bd642f;
const K1: u64 = 0xe7037ed1a0b428db;
#[inline(always)]
pub unsafe fn hash_bytes(p: *const u8, n: usize) -> u64 {
    let r8 = |p: *const u8| (p as *const u64).read_unaligned();
    let r4 = |p: *const u8| (p as *const u32).read_unaligned() as u64;
    let (a, b);
    let mut s = K0 ^ n as u64;
    if n <= 16 {
        if n >= 8 {
            a = r8(p);
            b = r8(p.add(n - 8));
        } else if n >= 4 {
            a = r4(p);
            b = r4(p.add(n - 4));
        } else if n > 0 {
            a = (*p as u64) << 16 | (*p.add(n >> 1) as u64) << 8 | *p.add(n - 1) as u64;
            b = 0;
        } else {
            a = 0;
            b = 0;
        }
    } else {
        let mut i = 0;
        while i + 16 < n {
            s = mix(r8(p.add(i)) ^ K1, r8(p.add(i + 8)) ^ s);
            i += 16;
        }
        a = r8(p.add(n - 16));
        b = r8(p.add(n - 8));
    }
    mix(K1 ^ n as u64, mix(a ^ K1, b ^ s))
}
#[inline(always)]
pub unsafe fn str_eq(a: *const u8, an: usize, b: *const u8, bn: usize) -> bool {
    if an != bn {
        return false;
    }
    if an == 0 {
        // Empty strings may point nowhere.
        return true;
    }
    if an <= 16 && (a as usize & 4095) <= 4080 && (b as usize & 4095) <= 4080 {
        // Reading past a string is fine as long as the read stays in its page.
        use std::arch::x86_64::*;
        let m = _mm_movemask_epi8(_mm_cmpeq_epi8(_mm_loadu_si128(a as _), _mm_loadu_si128(b as _))) as u32;
        return (!m & ((1u32 << an) - 1)) == 0;
    }
    a == b || std::slice::from_raw_parts(a, an) == std::slice::from_raw_parts(b, bn)
}
pub unsafe fn str_of<'a>(w: *const i64) -> &'a [u8] {
    let n = *w.add(1) as usize;
    if n == 0 {
        return &[];
    }
    std::slice::from_raw_parts(*w as *const u8, n)
}

pub unsafe fn new_arr(a: *mut Arena, n: usize, cap: usize, stride: usize) -> *mut Arr {
    let h = (*a).alloc(32) as *mut Arr;
    let data = (*a).alloc(cap * stride);
    *h = Arr { data, len: n, cap, arena: a };
    h
}
#[inline(never)]
pub unsafe fn grow(h: *mut Arr, stride: usize, need: usize) {
    let h = &mut *h;
    let a = &mut *h.arena;
    let cap = (h.cap * 2).max(need).max(4);
    let old = (h.cap * stride + 7) & !7;
    let new = (cap * stride + 7) & !7;
    if h.data as usize + old == a.ptr as usize && old > 0 {
        // Last thing allocated: just take more.
        a.alloc(new - old);
        h.cap = cap;
        return;
    }
    let d = a.alloc(new);
    std::ptr::copy_nonoverlapping(h.data, d, h.len * stride);
    h.data = d;
    h.cap = cap;
}

pub unsafe fn new_map(a: *mut Arena) -> *mut Map {
    let h = (*a).alloc(std::mem::size_of::<Map>()) as *mut Map;
    *h = Map { entries: std::ptr::null_mut(), len: 0, used: 0, arena: a, cap: 0, index: std::ptr::null_mut(), mask: 0, low: 0, span: 0, merge: std::ptr::null() };
    h
}
impl Map {
    #[inline(always)]
    pub unsafe fn entry(&self, i: usize, ew: usize) -> *mut u64 {
        self.entries.add(i * ew)
    }
    #[inline(always)]
    pub fn hash(is_str: bool, k0: i64, k1: i64) -> u64 {
        let h = if is_str { unsafe { hash_bytes(k0 as *const u8, k1 as usize) } } else { mix(k0 as u64 ^ K0, K1) };
        h | 1
    }
    /// Entry number of a key, or None.
    #[inline(always)]
    pub unsafe fn find(&self, is_str: bool, k0: i64, k1: i64, ew: usize) -> Option<usize> {
        if !is_str && self.span > 0 {
            let i = k0.wrapping_sub(self.low) as usize;
            return if i < self.span { (*(self.index as *const u32).add(i) as usize).checked_sub(1) } else { None };
        }
        self.search(is_str, k0, k1, Self::hash(is_str, k0, k1), ew)
    }
    #[inline(always)]
    unsafe fn search(&self, is_str: bool, k0: i64, k1: i64, h: u64, ew: usize) -> Option<usize> {
        if self.cap == 0 {
            return None;
        }
        let mut i = (h >> 7) as usize & self.mask;
        loop {
            let s = *self.index.add(i);
            if s == 0 {
                return None;
            }
            if (s ^ h) >> 32 == 0 {
                let e = (s as u32 - 1) as usize;
                let p = self.entry(e, ew);
                if *p != 0 && if is_str { str_eq(*p.add(1) as *const u8, *p.add(2) as usize, k0 as *const u8, k1 as usize) } else { *p.add(1) as i64 == k0 } {
                    return Some(e);
                }
            }
            i = (i + 1) & self.mask;
        }
    }
    /// Makes room for one more entry, or for a key outside the span, and builds the index anew.
    #[inline(never)]
    unsafe fn rehash(&mut self, is_str: bool, key: i64, ew: usize) {
        let a = &mut *self.arena;
        if self.used == self.cap {
            // Drop removed entries, then make room.
            let cap = (self.len * 2).max(8);
            let e = a.alloc(cap * ew * 8) as *mut u64;
            let mut n = 0;
            for i in 0..self.used {
                let p = self.entry(i, ew);
                if *p != 0 {
                    std::ptr::copy_nonoverlapping(p, e.add(n * ew), ew);
                    n += 1;
                }
            }
            self.entries = e;
            self.used = n;
            self.cap = cap;
        }
        self.span = 0;
        if !is_str {
            let (mut lo, mut hi) = (key, key);
            for i in 0..self.used {
                let p = self.entry(i, ew);
                if *p != 0 {
                    lo = lo.min(*p.add(1) as i64);
                    hi = hi.max(*p.add(1) as i64);
                }
            }
            let n = hi.wrapping_sub(lo) as u64;
            if n < self.cap as u64 * 4 {
                // Some more keys on both sides, so that a map which grows key by key isn't built anew each time.
                let more = n as i64 / 2 + 8;
                self.low = if lo >= 0 && lo <= more { 0 } else { lo.saturating_sub(more / 2) };
                self.span = hi.saturating_add(more).wrapping_sub(self.low) as usize + 1;
            }
        }
        if self.span > 0 {
            self.index = a.alloc(self.span * 4) as *mut u64;
            std::ptr::write_bytes(self.index as *mut u32, 0, self.span);
        } else {
            let m = (self.cap * 2).next_power_of_two();
            self.index = a.alloc(m * 8) as *mut u64;
            std::ptr::write_bytes(self.index, 0, m);
            self.mask = m - 1;
        }
        for i in 0..self.used {
            let p = self.entry(i, ew);
            if *p != 0 {
                self.link(*p, *p.add(1) as i64, i);
            }
        }
    }
    #[inline(always)]
    unsafe fn link(&mut self, h: u64, k: i64, e: usize) {
        if self.span > 0 {
            *(self.index as *mut u32).add(k.wrapping_sub(self.low) as usize) = e as u32 + 1;
            return;
        }
        let mut i = (h >> 7) as usize & self.mask;
        while *self.index.add(i) != 0 {
            i = (i + 1) & self.mask;
        }
        *self.index.add(i) = h >> 32 << 32 | (e as u64 + 1);
    }
    /// Pointer to the entry of a key, made (with zero words) if missing.
    #[inline(always)]
    pub unsafe fn slot(&mut self, is_str: bool, k0: i64, k1: i64, ew: usize, copy_key: bool) -> (*mut u64, bool) {
        if let Some(e) = self.find(is_str, k0, k1, ew) {
            return (self.entry(e, ew), false);
        }
        self.insert(is_str, k0, k1, Self::hash(is_str, k0, k1), ew, copy_key)
    }
    /// Takes out a key. Its entry stays, marked as gone, until there is no more room.
    pub unsafe fn remove(&mut self, is_str: bool, k0: i64, k1: i64, ew: usize) {
        if let Some(e) = self.find(is_str, k0, k1, ew) {
            *self.entry(e, ew) = 0;
            self.len -= 1;
            if self.span > 0 {
                *(self.index as *mut u32).add(k0.wrapping_sub(self.low) as usize) = 0;
            }
        }
    }
    pub unsafe fn clear(&mut self) {
        self.len = 0;
        self.used = 0;
        if self.span > 0 {
            std::ptr::write_bytes(self.index as *mut u32, 0, self.span);
        } else if self.cap > 0 {
            std::ptr::write_bytes(self.index, 0, self.mask + 1);
        }
    }
    #[inline(never)]
    unsafe fn insert(&mut self, is_str: bool, k0: i64, k1: i64, h: u64, ew: usize, copy_key: bool) -> (*mut u64, bool) {
        if self.used == self.cap || self.span > 0 && k0.wrapping_sub(self.low) as usize >= self.span {
            self.rehash(is_str, k0, ew);
        }
        let e = self.used;
        self.used += 1;
        self.len += 1;
        self.link(h, k0, e);
        let p = self.entry(e, ew);
        std::ptr::write_bytes(p, 0, ew);
        *p = h;
        *p.add(1) = if is_str && copy_key { (*self.arena).copy(std::slice::from_raw_parts(k0 as *const u8, k1 as usize)) as u64 } else { k0 as u64 };
        if is_str {
            *p.add(2) = k1 as u64;
        }
        (p, true)
    }
}

pub struct Ops<'a> {
    pub t: &'a Types,
    /// Copies hold the same lists and maps as what they were made from.
    pub flat: bool,
}
impl Ops<'_> {
    pub fn entry_words(&self, k: Ty, v: Ty) -> usize {
        1 + self.t.words(k) + self.t.words(v)
    }
    /// An array or map that hasn't been written to yet is a null pointer in zeroed memory; give it
    /// an empty body in arena `a`.
    pub unsafe fn init(&self, ty: Ty, w: *mut i64, a: *mut Arena) {
        match self.t.get(ty) {
            T::Array(e) => *w = new_arr(a, 0, 0, self.t.stride(e)) as i64,
            T::Map(..) => *w = new_map(a) as i64,
            T::Str => {
                *w = 1;
                *w.add(1) = 0;
            }
            T::Struct(s) => {
                let mut o = 0;
                for f in &self.t.structs[s as usize].fields {
                    let n = self.t.words(f.ty);
                    match &f.default {
                        Some(d) => self.constant(f.ty, d, w.add(o), a),
                        None => self.init(f.ty, w.add(o), a),
                    }
                    o += n;
                }
            }
            _ => *w = 0,
        }
    }
    /// Builds a default written in the program. The checker lets only constants through.
    pub unsafe fn constant(&self, ty: Ty, e: &HExpr, w: *mut i64, a: *mut Arena) {
        match (&e.k, self.t.get(ty)) {
            (HK::Str(s), _) => {
                *w = s.as_ptr() as i64;
                *w.add(1) = s.len() as i64;
            }
            (HK::Array(v), T::Array(el)) => {
                let st = self.t.stride(el);
                let n = new_arr(a, v.len(), v.len(), st);
                let mut tmp = vec![0i64; self.t.words(el)];
                for (i, x) in v.iter().enumerate() {
                    self.constant(el, x, tmp.as_mut_ptr(), a);
                    std::ptr::copy_nonoverlapping(tmp.as_ptr() as *const u8, (*n).data.add(i * st), st);
                }
                *w = n as i64;
            }
            (HK::Map(v), T::Map(k, val)) => {
                let m = new_map(a);
                let kw = self.t.words(k);
                let mut key = [0i64; 2];
                for (x, y) in v {
                    self.constant(k, x, key.as_mut_ptr(), a);
                    let (p, _) = (*m).slot(k == STR, key[0], key[1], self.entry_words(k, val), true);
                    self.constant(val, y, p.add(1 + kw) as *mut i64, a);
                }
                *w = m as i64;
            }
            (HK::Struct(v), T::Struct(s)) => {
                let mut o = 0;
                for (x, f) in v.iter().zip(&self.t.structs[s as usize].fields) {
                    self.constant(f.ty, x, w.add(o), a);
                    o += self.t.words(f.ty);
                }
            }
            _ => match super::scan::literal(e) {
                Some(d) => std::ptr::copy_nonoverlapping(d.as_ptr(), w, d.len()),
                None => self.init(ty, w, a),
            },
        }
    }
    /// What a new map entry holds before it is first written: defaults, or in a flow's private map
    /// the value that merging leaves unchanged.
    pub unsafe fn fresh(&self, m: &Map, v: Ty, w: *mut i64) {
        if m.merge.is_null() {
            self.init(v, w, m.arena)
        } else {
            self.identity(&*m.merge, v, std::ptr::null(), w, m.arena)
        }
    }
    /// Deep copy into arena `a`. Strings are copied only when `strs` is set.
    pub unsafe fn copy(&self, ty: Ty, s: *const i64, d: *mut i64, a: *mut Arena, strs: bool) {
        if self.flat {
            std::ptr::copy(s, d, self.t.words(ty));
            return;
        }
        match self.t.get(ty) {
            T::Str => {
                let n = *s.add(1);
                *d = if strs { (*a).copy(str_of(s)) as i64 } else { *s };
                *d.add(1) = n;
            }
            T::Array(e) => {
                let h = &*(*s as *const Arr);
                let st = self.t.stride(e);
                let n = new_arr(a, h.len, h.len, st);
                if self.t.has_container(e) || strs && self.t.has_heap(e) {
                    for i in 0..h.len {
                        self.copy(e, h.data.add(i * st) as *const i64, (*n).data.add(i * st) as *mut i64, a, strs);
                    }
                } else {
                    std::ptr::copy_nonoverlapping(h.data, (*n).data, h.len * st);
                }
                *d = n as i64;
            }
            T::Map(k, v) => {
                let h = &*(*s as *const Map);
                let n = new_map(a);
                let (kw, ew) = (self.t.words(k), self.entry_words(k, v));
                let is = k == STR;
                for i in 0..h.used {
                    let p = h.entry(i, ew);
                    if *p != 0 {
                        let (q, _) = (*n).slot(is, *p.add(1) as i64, if is { *p.add(2) as i64 } else { 0 }, ew, strs);
                        self.copy(v, p.add(1 + kw) as *const i64, q.add(1 + kw) as *mut i64, a, strs);
                    }
                }
                *d = n as i64;
            }
            T::Struct(st) => {
                let mut o = 0;
                for f in &self.t.structs[st as usize].fields {
                    self.copy(f.ty, s.add(o), d.add(o), a, strs);
                    o += self.t.words(f.ty);
                }
            }
            _ => *d = *s,
        }
    }
    pub unsafe fn eq(&self, ty: Ty, a: *const i64, b: *const i64) -> bool {
        match self.t.get(ty) {
            T::Str => str_of(a) == str_of(b),
            T::Float => f64::from_bits(*a as u64) == f64::from_bits(*b as u64),
            T::Struct(s) => {
                let mut o = 0;
                self.t.structs[s as usize].fields.iter().all(|f| {
                    let r = self.eq(f.ty, a.add(o), b.add(o));
                    o += self.t.words(f.ty);
                    r
                })
            }
            T::Array(e) => {
                let (x, y) = (&*(*a as *const Arr), &*(*b as *const Arr));
                let st = self.t.stride(e);
                x.len == y.len && (0..x.len).all(|i| if e == BOOL { *x.data.add(i) == *y.data.add(i) } else { self.eq(e, x.data.add(i * st) as _, y.data.add(i * st) as _) })
            }
            T::Map(k, v) => {
                let (x, y) = (&*(*a as *const Map), &*(*b as *const Map));
                let (kw, ew) = (self.t.words(k), self.entry_words(k, v));
                let is = k == STR;
                x.len == y.len && (0..x.used).all(|i| {
                    let p = x.entry(i, ew);
                    *p == 0 || y.find(is, *p.add(1) as i64, if is { *p.add(2) as i64 } else { 0 }, ew).is_some_and(|j| self.eq(v, p.add(1 + kw) as _, y.entry(j, ew).add(1 + kw) as _))
                })
            }
            _ => *a == *b,
        }
    }
    /// JSON text of a value; strings at the top level are written bare by the caller.
    pub unsafe fn show(&self, ty: Ty, w: *const i64, o: &mut Vec<u8>) {
        match self.t.get(ty) {
            T::Int => put_int(o, *w),
            T::Bool => o.extend_from_slice(if *w != 0 { b"true" } else { b"false" }),
            T::Float => {
                let f = f64::from_bits(*w as u64);
                if f.is_finite() { put_float(o, f, -1) } else { o.extend_from_slice(b"null") }
            }
            T::Str => put_json_str(o, str_of(w)),
            T::Array(e) => {
                let h = &*(*w as *const Arr);
                let st = self.t.stride(e);
                o.push(b'[');
                for i in 0..h.len {
                    if i > 0 {
                        o.push(b',');
                    }
                    if e == BOOL {
                        let b = *h.data.add(i) as i64;
                        self.show(e, &b, o)
                    } else {
                        self.show(e, h.data.add(i * st) as _, o)
                    }
                }
                o.push(b']');
            }
            T::Map(k, v) => {
                let h = &*(*w as *const Map);
                let (kw, ew) = (self.t.words(k), self.entry_words(k, v));
                o.push(b'{');
                let mut first = true;
                for i in 0..h.used {
                    let p = h.entry(i, ew);
                    if *p == 0 {
                        continue;
                    }
                    if !std::mem::replace(&mut first, false) {
                        o.push(b',');
                    }
                    if k == STR {
                        self.show(k, p.add(1) as _, o)
                    } else {
                        o.push(b'"');
                        self.show(k, p.add(1) as _, o);
                        o.push(b'"');
                    }
                    o.push(b':');
                    self.show(v, p.add(1 + kw) as _, o);
                }
                o.push(b'}');
            }
            T::Struct(s) => {
                // A tuple is written as an array.
                let tuple = self.t.structs[s as usize].name.starts_with('(');
                let made = self.t.structs[s as usize].name.contains('[');
                o.push(if tuple { b'[' } else { b'{' });
                let mut at = 0;
                for (i, f) in self.t.structs[s as usize].fields.iter().enumerate() {
                    if i > 0 {
                        o.push(b',');
                    }
                    if !tuple {
                        o.extend_from_slice(json_str(&f.name).as_bytes());
                        o.push(b':');
                    }
                    match f.default.as_ref().filter(|_| made).and_then(crate::check::never_set).map(|d| d.k) {
                        // Nothing was merged into it.
                        Some(HK::Int(n)) if n == *w.add(at) => o.extend(b"null"),
                        Some(HK::Float(x)) if x.to_bits() as i64 == *w.add(at) => o.extend(b"null"),
                        _ => self.show(f.ty, w.add(at), o),
                    }
                    at += self.t.words(f.ty);
                }
                o.push(if tuple { b']' } else { b'}' });
            }
            _ => {}
        }
    }
}

pub fn put_int(o: &mut Vec<u8>, i: i64) {
    let mut b = [0u8; 20];
    let mut n = 20;
    let mut u = i.unsigned_abs();
    loop {
        n -= 1;
        b[n] = b'0' + (u % 10) as u8;
        u /= 10;
        if u == 0 {
            break;
        }
    }
    if i < 0 {
        n -= 1;
        b[n] = b'-';
    }
    o.extend_from_slice(&b[n..]);
}
pub fn put_float(o: &mut Vec<u8>, f: f64, dec: i64) {
    use std::io::Write;
    let _ = if dec >= 0 {
        write!(o, "{:.*}", dec as usize, f)
    } else if f != 0.0 && f.is_finite() && (f.abs() >= 1e16 || f.abs() < 1e-4) {
        // `1e+16` and `5e-05`, as Python writes them.
        let s = format!("{:e}", f);
        let (m, e) = s.split_once('e').unwrap();
        let e: i32 = e.parse().unwrap();
        write!(o, "{}e{}{:02}", m, if e < 0 { '-' } else { '+' }, e.abs())
    } else if f.is_infinite() {
        write!(o, "{}", if f > 0.0 { "inf" } else { "-inf" })
    } else {
        // Shortest text that reads back the same, always recognisable as a float.
        let from = o.len();
        let r = write!(o, "{:?}", f);
        // Exactly halfway between two shortest texts: Python takes the even digit.
        if f.abs() >= (1u64 << 45) as f64 && matches!(o.last(), Some(b'1' | b'3' | b'5' | b'7' | b'9')) {
            let d = o[from..].iter().rev().take_while(|b| **b != b'.').count();
            let x = f.abs().fract() * 10f64.powi(d as i32);
            if d < 5 && x.fract() == 0.5 {
                *o.last_mut().unwrap() -= 1;
                if std::str::from_utf8(&o[from..]).ok().and_then(|s| s.parse().ok()) != Some(f) {
                    *o.last_mut().unwrap() += 1;
                }
            }
        }
        r
    };
}
pub fn put_json_str(o: &mut Vec<u8>, s: &[u8]) {
    o.push(b'"');
    let mut from = 0;
    for (i, &c) in s.iter().enumerate() {
        if c >= 0x20 && c != b'"' && c != b'\\' {
            continue;
        }
        o.extend_from_slice(&s[from..i]);
        from = i + 1;
        match c {
            b'"' => o.extend_from_slice(b"\\\""),
            b'\\' => o.extend_from_slice(b"\\\\"),
            b'\n' => o.extend_from_slice(b"\\n"),
            b'\t' => o.extend_from_slice(b"\\t"),
            b'\r' => o.extend_from_slice(b"\\r"),
            _ => o.extend_from_slice(format!("\\u{:04x}", c).as_bytes()),
        }
    }
    o.extend_from_slice(&s[from..]);
    o.push(b'"');
}
