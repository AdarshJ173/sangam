//! Reads JSON Lines straight into typed fields.
//!
//! Records in a log almost always have the same keys in the same order. So the reader remembers the
//! keys of the last record and checks each new key against the remembered one with a single compare;
//! it falls back to a lookup when the guess is wrong. Values nobody asked for are stepped over
//! without being decoded (or checked: a malformed value in an unused field goes unnoticed).

use super::arena::Arena;
use super::simd::*;
use super::value::{new_map, Ops};
use crate::hir::{HExpr, Ty, Types, FLOAT, INT};

#[derive(Debug, Clone)]
pub enum Kind {
    Int,
    Float,
    Bool,
    Str,
    /// Index into `Schemas`.
    Obj(usize),
    /// Array of a scalar or object, with the element's words and whether elements are one byte.
    Arr(Box<Kind>, usize, bool),
    /// Map from strings to a kind, with the value's words.
    Map(Box<Kind>, usize),
}
#[derive(Debug, Clone)]
pub struct Field {
    pub name: String,
    pub kind: Kind,
    /// First output word.
    pub slot: usize,
}
#[derive(Clone, Default)]
pub struct Schema {
    pub name: String,
    pub fields: Vec<Field>,
    pub words: usize,
    /// Fields without a default: all must be present.
    pub required: u64,
    pub defaults: Vec<i64>,
    /// Defaults that need memory of their own: field number, first word, type and value.
    pub late: Vec<(usize, usize, Ty, HExpr)>,
    pub types: Option<&'static Types>,
}

#[derive(Clone, Copy)]
#[repr(C, align(64))]
struct Pred {
    /// `"key":` exactly as it appeared, padded.
    key: [u8; 64],
    len: usize,
    field: i32,
}
pub struct Parser<'a> {
    pub schemas: &'a [Schema],
    pred: Vec<Vec<Pred>>,
    /// Which fields the last whole record had.
    pub seen: u64,
    /// The record that last had a key that is only written like a field's name, and those fields.
    alike: (*const u8, u64),
}

#[derive(Debug)]
pub struct Bad {
    pub at: *const u8,
    pub what: String,
}
type R<T> = Result<T, Bad>;
// Padded, because `same` compares 16 bytes at a time.
static NULL: [u8; 16] = *b"null            ";
static TRUE: [u8; 16] = *b"true            ";
static FALSE: [u8; 16] = *b"false           ";

#[cold]
fn bad<T>(at: *const u8, what: impl Into<String>) -> R<T> {
    Err(Bad { at, what: what.into() })
}

#[inline(always)]
unsafe fn ws(mut p: *const u8) -> *const u8 {
    while *p <= b' ' && *p != 0 {
        p = p.add(1);
    }
    p
}

/// `p` is just past the opening quote. Returns the closing quote and whether there was a backslash.
#[inline(always)]
unsafe fn string_end(p: *const u8, end: *const u8) -> R<(*const u8, bool)> {
    let mut q = find2(p, end, b'"', b'\\');
    if q < end && *q == b'"' {
        return Ok((q, false));
    }
    while q < end {
        if *q == b'"' {
            return Ok((q, true));
        }
        q = find2(q.add(2), end, b'"', b'\\');
    }
    bad(p, "this string has no closing quote")
}

/// Many files hold numbers as `"42"`.
#[cold]
unsafe fn quoted(p: *const u8, end: *const u8, ty: Ty, out: *mut i64) -> Option<*const u8> {
    if *p != b'"' {
        return None;
    }
    let (q, _) = string_end(p.add(1), end).ok()?;
    *out = super::scan::number(std::slice::from_raw_parts(p.add(1), q.offset_from(p) as usize - 1), ty)?;
    Some(q.add(1))
}
#[inline(always)]
unsafe fn skip_value(p: *const u8, end: *const u8) -> R<*const u8> {
    match *p {
        b'"' => Ok(string_end(p.add(1), end)?.0.add(1)),
        b'{' | b'[' => skip_nested(p, end),
        _ => {
            let mut q = p;
            while !matches!(*q, b',' | b'}' | b']' | b'\n' | 0) {
                q = q.add(1);
            }
            Ok(q)
        }
    }
}
/// The end of the object or array at `p`, found 64 bytes at a time: brackets outside of strings are
/// counted, and only where the count could reach zero is it looked at more closely. Null if it isn't as
/// it should be; then `skip_slowly` says what is wrong.
#[inline(always)]
unsafe fn skip_wide<const L: u8>(p: *const u8, end: *const u8) -> *const u8 {
    let (mut q, mut depth) = (p, 0i64);
    // Whether the last block ended inside a string (all ones), and with a backslash that counts.
    let (mut inside, mut escape) = (0u64, 0u64);
    while q < end {
        let [mut quotes, slashes, open, close] = structure::<L>(q);
        if slashes | escape != 0 {
            // A backslash counts unless an earlier one of its row made it a plain character.
            let s = slashes & !escape;
            let after = s << 1 | escape;
            let even = 0x5555555555555555u64;
            let (row, over) = (s & !even & !after).overflowing_add(s);
            escape = over as u64;
            quotes &= !((even ^ row << 1) & after);
        }
        let text = ones_between::<L>(quotes) ^ inside;
        if slashes & !text != 0 {
            return std::ptr::null();
        }
        inside = (text as i64 >> 63) as u64;
        let (open, mut close) = (open & !text, close & !text);
        let n = close.count_ones() as i64;
        if n >= depth {
            let mut closed = 0;
            while close != 0 {
                let b = close & close.wrapping_neg();
                closed += 1;
                if depth + (open & (b - 1)).count_ones() as i64 == closed {
                    let e = q.add(b.trailing_zeros() as usize + 1);
                    return if e <= end { e } else { std::ptr::null() };
                }
                close ^= b;
            }
        }
        depth += open.count_ones() as i64 - n;
        q = q.add(64);
    }
    std::ptr::null()
}
unsafe fn skip_0(p: *const u8, end: *const u8) -> *const u8 {
    skip_wide::<0>(p, end)
}
#[target_feature(enable = "avx2,bmi1,bmi2,popcnt,lzcnt,pclmulqdq")]
unsafe fn skip_1(p: *const u8, end: *const u8) -> *const u8 {
    skip_wide::<1>(p, end)
}
#[target_feature(enable = "avx2,bmi1,bmi2,popcnt,lzcnt,pclmulqdq,avx512f,avx512bw,avx512dq,avx512vl")]
unsafe fn skip_2(p: *const u8, end: *const u8) -> *const u8 {
    skip_wide::<2>(p, end)
}
#[inline(always)]
unsafe fn skip_nested(p: *const u8, end: *const u8) -> R<*const u8> {
    let q = match level() {
        2 => skip_2(p, end),
        1 => skip_1(p, end),
        _ => skip_0(p, end),
    };
    if q.is_null() || super::scan::byte_wise() { skip_slowly(p, end) } else { Ok(q) }
}
#[inline(never)]
unsafe fn skip_slowly(p: *const u8, end: *const u8) -> R<*const u8> {
    let mut d = 0usize;
    let mut q = p;
    while q < end {
        match *q {
            b'"' => q = string_end(q.add(1), end)?.0,
            b'{' | b'[' => d += 1,
            b'}' | b']' => {
                d -= 1;
                if d == 0 {
                    return Ok(q.add(1));
                }
            }
            _ => {}
        }
        q = q.add(1);
    }
    bad(p, "this value is never closed")
}

pub fn unescape(s: &[u8], a: &mut Arena) -> Result<(*const u8, usize), usize> {
    let o = a.alloc(s.len());
    let mut n = 0;
    let mut i = 0;
    let hex = |i: usize| -> Option<u32> { s.get(i..i + 4).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u32::from_str_radix(h, 16).ok()) };
    unsafe {
        while i < s.len() {
            if s[i] != b'\\' {
                *o.add(n) = s[i];
                n += 1;
                i += 1;
                continue;
            }
            let c = *s.get(i + 1).ok_or(i)?;
            i += 2;
            let b = match c {
                b'n' => b'\n',
                b't' => b'\t',
                b'r' => b'\r',
                b'b' => 8,
                b'f' => 12,
                b'"' | b'\\' | b'/' => c,
                b'u' => {
                    let mut u = hex(i).ok_or(i)?;
                    i += 4;
                    if (0xD800..0xDC00).contains(&u) && s.get(i) == Some(&b'\\') && s.get(i + 1) == Some(&b'u') {
                        if let Some(lo) = hex(i + 2).filter(|l| (0xDC00..0xE000).contains(l)) {
                            u = 0x10000 + ((u - 0xD800) << 10) + (lo - 0xDC00);
                            i += 6;
                        }
                    }
                    let mut buf = [0u8; 4];
                    let e = char::from_u32(u).unwrap_or('\u{fffd}').encode_utf8(&mut buf).as_bytes();
                    std::ptr::copy_nonoverlapping(e.as_ptr(), o.add(n), e.len());
                    n += e.len();
                    continue;
                }
                _ => return Err(i),
            };
            *o.add(n) = b;
            n += 1;
        }
    }
    a.ptr = unsafe { o.add((n + 7) & !7) };
    Ok((o, n))
}

#[inline(never)]
unsafe fn fill(s: &Schema, seen: u64, out: *mut i64, a: &mut Arena) {
    for (i, slot, ty, e) in &s.late {
        if seen >> i & 1 == 0 {
            Ops { t: s.types.unwrap(), flat: false }.constant(*ty, e, out.add(*slot), a);
        }
    }
}

/// How the values of a file are laid out.
pub struct Layout {
    /// Where the first value starts, and the end of the last.
    pub lo: usize,
    pub hi: usize,
    /// One array, or values that take several lines, rather than one value on each line.
    pub doc: bool,
    /// For a `doc`: where it can be cut, about `step(offset)` apart. In order, `lo` not included.
    pub cuts: Vec<usize>,
}
/// Looks at how a JSON file starts. An array, and with `split` also several-line values, are walked to
/// their end, so an array that was cut short is an error and never a shorter list.
pub unsafe fn layout(s: &[u8], split: Option<&dyn Fn(usize) -> usize>) -> R<Layout> {
    let base = s.as_ptr();
    let end = base.add(s.len());
    let skip = |mut p: *const u8| {
        while p < end && (*p <= b' ') {
            p = p.add(1);
        }
        p
    };
    let mut p = skip(if s.starts_with(b"\xEF\xBB\xBF") { base.add(3) } else { base });
    let off = |p: *const u8| p as usize - base as usize;
    let mut l = Layout { lo: off(p), hi: s.len(), doc: false, cuts: vec![] };
    if p >= end {
        return Ok(l);
    }
    let arr = *p == b'[';
    if arr {
        let open = p;
        p = skip(p.add(1));
        l.lo = off(p);
        l.doc = true;
        if p < end && *p == b']' {
            l.hi = l.lo;
            return Ok(l);
        }
        let mut next = split.map(|f| f(l.lo)).unwrap_or(usize::MAX);
        while p < end {
            let q = skip(skip_value(p, end)?);
            if q < end && *q == b',' {
                p = skip(q.add(1));
                if off(p) >= next {
                    l.cuts.push(off(p));
                    next = split.unwrap()(off(p));
                }
            } else if q < end && *q == b']' {
                l.hi = off(q);
                let r = skip(q.add(1));
                return if r < end { bad(r, "something follows the array") } else { Ok(l) };
            } else if q < end {
                return bad(q, "expected `,` or `]`");
            } else {
                break;
            }
        }
        return bad(open, "this array is never closed");
    }
    if *p != b'{' {
        return Ok(l);
    }
    let line = find1(p, end, b'\n');
    // A first line that was cut short, in a file with one record on each line.
    let second = skip(line);
    if second < end && s[off(second)..].starts_with(b"{\"") {
        return Ok(l);
    }
    // Most logs: the first line ends the first value.
    match skip_nested(p, end) {
        Ok(q) if q > line => {}
        _ => return Ok(l),
    }
    l.doc = true;
    let Some(split) = split else { return Ok(l) };
    let mut next = split(l.lo);
    while p < end && *p == b'{' {
        if off(p) >= next {
            l.cuts.push(off(p));
            next = split(off(p));
        }
        p = skip(skip_nested(p, end)?);
    }
    Ok(l)
}

impl<'a> Parser<'a> {
    pub fn new(schemas: &'a [Schema]) -> Parser<'a> {
        Parser { schemas, pred: vec![vec![]; schemas.len()], seen: 0, alike: (std::ptr::null(), 0) }
    }

    /// Reads one value of kind `k` at `p` into `out`.
    #[inline(always)]
    unsafe fn value(&mut self, k: *const Kind, p: *const u8, end: *const u8, out: *mut i64, a: &mut Arena) -> R<*const u8> {
        match &*k {
            Kind::Int => match parse_int(p) {
                Some((v, q)) if !matches!(*q, b'.' | b'e' | b'E') => {
                    *out = v;
                    Ok(q)
                }
                _ => {
                    // 12.0 and 1e3 are whole numbers too.
                    if let Some((f, q)) = parse_float(p) {
                        if f.fract() == 0.0 && f.abs() < 9.0e15 {
                            *out = f as i64;
                            return Ok(q);
                        }
                    }
                    quoted(p, end, INT, out).ok_or_else(|| Bad { at: p, what: "expected a whole number".into() })
                }
            },
            Kind::Float => match parse_float(p) {
                Some((v, q)) => {
                    *out = v.to_bits() as i64;
                    Ok(q)
                }
                None => quoted(p, end, FLOAT, out).ok_or_else(|| Bad { at: p, what: "expected a number".into() }),
            },
            Kind::Bool => {
                if same(p, TRUE.as_ptr(), 4) {
                    *out = 1;
                    Ok(p.add(4))
                } else if same(p, FALSE.as_ptr(), 5) {
                    *out = 0;
                    Ok(p.add(5))
                } else {
                    bad(p, "expected true or false")
                }
            }
            Kind::Str => {
                if *p != b'"' {
                    // Numbers, lists and objects come as they are written.
                    let mut q = skip_value(p, end)?;
                    let next = q;
                    while q > p && *q.sub(1) <= b' ' {
                        q = q.sub(1);
                    }
                    if q == p {
                        return bad(p, "expected a value");
                    }
                    *out = p as i64;
                    *out.add(1) = q.offset_from(p) as i64;
                    return Ok(next);
                }
                let s = p.add(1);
                let (q, esc) = string_end(s, end)?;
                let n = q.offset_from(s) as usize;
                if esc {
                    match unescape(std::slice::from_raw_parts(s, n), a) {
                        Ok((o, n)) => {
                            *out = o as i64;
                            *out.add(1) = n as i64;
                        }
                        Err(i) => return bad(s.add(i.min(n)), "bad escape in a string"),
                    }
                } else {
                    *out = s as i64;
                    *out.add(1) = n as i64;
                }
                Ok(q.add(1))
            }
            Kind::Obj(id) => self.nested(*id, p, end, out, a),
            Kind::Arr(e, w, byte) => self.array(&**e, *w, *byte, p, end, out, a),
            Kind::Map(e, w) => self.map(&**e, *w, p, end, out, a),
        }
    }
    #[inline(never)]
    unsafe fn nested(&mut self, id: usize, p: *const u8, end: *const u8, out: *mut i64, a: &mut Arena) -> R<*const u8> {
        self.object(id, p, end, out, a)
    }
    #[inline(never)]
    unsafe fn array(&mut self, e: *const Kind, w: usize, byte: bool, p: *const u8, end: *const u8, out: *mut i64, a: &mut Arena) -> R<*const u8> {
        if *p != b'[' {
            return bad(p, "expected an array");
        }
        let mut items: Vec<i64> = vec![];
        let mut q = ws(p.add(1));
        let mut n = 0usize;
        if *q == b']' {
            q = q.add(1);
        } else {
            loop {
                let at = items.len();
                items.resize(at + w, 0);
                let o = items.as_mut_ptr().add(at);
                q = ws(self.value_dyn(e, q, end, o, a)?);
                n += 1;
                match *q {
                    b',' => q = ws(q.add(1)),
                    b']' => {
                        q = q.add(1);
                        break;
                    }
                    _ => return bad(q, "expected `,` or `]`"),
                }
            }
        }
        let h = a.alloc(32) as *mut i64;
        let d = if byte {
            let d = a.alloc(n);
            for (i, x) in items.iter().enumerate() {
                *d.add(i) = *x as u8;
            }
            d
        } else {
            a.copy(std::slice::from_raw_parts(items.as_ptr() as *const u8, items.len() * 8))
        };
        *h = d as i64;
        *h.add(1) = n as i64;
        *h.add(2) = n as i64;
        *h.add(3) = a as *mut Arena as i64;
        *out = h as i64;
        Ok(q)
    }
    #[inline(never)]
    unsafe fn map(&mut self, e: *const Kind, w: usize, p: *const u8, end: *const u8, out: *mut i64, a: &mut Arena) -> R<*const u8> {
        if *p != b'{' {
            return bad(p, "expected an object");
        }
        let m = new_map(a);
        let mut v = vec![0i64; w];
        let mut q = ws(p.add(1));
        if *q == b'}' {
            q = q.add(1);
        } else {
            loop {
                if *q != b'"' {
                    return bad(q, "expected a key in quotes");
                }
                let mut k = [0i64; 2];
                q = ws(self.value_dyn(&Kind::Str, q, end, k.as_mut_ptr(), a)?);
                if *q != b':' {
                    return bad(q, "expected `:` after a key");
                }
                q = ws(q.add(1));
                q = match self.value_dyn(e, q, end, v.as_mut_ptr(), a) {
                    Ok(q) => ws(q),
                    Err(mut b) => {
                        if !b.what.contains(" for `") {
                            b.what = format!("{} for `{}`", b.what, String::from_utf8_lossy(super::value::str_of(k.as_ptr())));
                        }
                        return Err(b);
                    }
                };
                let (s, _) = (*m).slot(true, k[0], k[1], 3 + w, false);
                std::ptr::copy_nonoverlapping(v.as_ptr(), s.add(3) as *mut i64, w);
                match *q {
                    b',' => q = ws(q.add(1)),
                    b'}' => {
                        q = q.add(1);
                        break;
                    }
                    _ => return bad(q, "expected `,` or `}`"),
                }
            }
        }
        *out = m as i64;
        Ok(q)
    }
    /// Reads `s`, which must hold one value of kind `k` and nothing else.
    pub unsafe fn whole(&mut self, k: &Kind, s: &[u8], out: *mut i64, a: &mut Arena) -> Result<(), (String, usize)> {
        // The reader looks ahead, so the text needs room after it. The result's strings point here.
        let p = a.alloc(s.len() + 64);
        std::ptr::copy_nonoverlapping(s.as_ptr(), p, s.len());
        std::ptr::write_bytes(p.add(s.len()), 0, 64);
        let end = p.add(s.len()) as *const u8;
        let r = self.value_dyn(k, ws(p), end, out, a).and_then(|q| if ws(q) < end { bad(ws(q), "something follows the value") } else { Ok(()) });
        r.map_err(|b| (b.what, (b.at as usize - p as usize).min(s.len())))
    }
    #[inline(never)]
    unsafe fn value_dyn(&mut self, k: *const Kind, p: *const u8, end: *const u8, out: *mut i64, a: &mut Arena) -> R<*const u8> {
        self.value(k, p, end, out, a)
    }

    /// Reads the object at `p`. `end` is the end of the readable data.
    #[inline(always)]
    pub unsafe fn object(&mut self, id: usize, p: *const u8, end: *const u8, out: *mut i64, a: &mut Arena) -> R<*const u8> {
        let schema: *const Schema = &self.schemas[id];
        let schema = &*schema;
        if *p != b'{' {
            return bad(p, format!("expected an object for `{}`", schema.name));
        }
        std::ptr::copy_nonoverlapping(schema.defaults.as_ptr(), out, schema.words);
        let mut seen = 0u64;
        let mut q = ws(p.add(1));
        let mut n = 0usize;
        if *q == b'}' {
            q = q.add(1);
        } else {
            loop {
                let pv: *const Vec<Pred> = &self.pred[id];
                let field;
                if n < (*pv).len() && {
                    let pr = (*pv).as_ptr().add(n);
                    same(q, (*pr).key.as_ptr(), (*pr).len)
                } {
                    let pr = &*(*pv).as_ptr().add(n);
                    field = pr.field;
                    q = q.add(pr.len);
                } else {
                    let (f, r) = self.learn(id, n, q, end)?;
                    field = f;
                    q = r;
                }
                n += 1;
                if *q <= b' ' {
                    q = ws(q);
                }
                let field = if field < -1 { self.like(schema, (-2 - field) as usize, p, seen) } else { field };
                if field >= 0 {
                    let f = &*schema.fields.as_ptr().add(field as usize);
                    let null = *q == b'n' && same(q, NULL.as_ptr(), 4);
                    if null {
                        if schema.required >> field & 1 != 0 {
                            return bad(q, format!("`{}` is null, and `{}.{}` has no default; {}", f.name, schema.name, f.name, give(f)));
                        }
                        q = q.add(4);
                        if seen >> field & 1 != 0 {
                            // It takes the place of an earlier value.
                            let n = schema.fields.get(field as usize + 1).map_or(schema.words, |f| f.slot) - f.slot;
                            std::ptr::copy_nonoverlapping(schema.defaults.as_ptr().add(f.slot), out.add(f.slot), n);
                            seen &= !(1 << field);
                        }
                    } else {
                        q = match self.value(&f.kind, q, end, out.add(f.slot), a) {
                            Ok(q) => q,
                            Err(mut b) => {
                                if !b.what.contains(" for `") {
                                    b.what = format!("{} for `{}.{}`", b.what, schema.name, f.name);
                                }
                                return Err(b);
                            }
                        };
                        seen |= 1 << field;
                    }
                } else {
                    q = skip_value(q, end)?;
                }
                let was = q;
                if *q <= b' ' {
                    q = ws(q);
                }
                if *q == b',' {
                    q = q.add(1);
                    if *q <= b' ' {
                        q = ws(q);
                    }
                    continue;
                }
                if *q == b'}' {
                    q = q.add(1);
                    break;
                }
                // A line that was cut short: point at its end, not at the next line.
                return bad(was, "expected `,` or `}`");
            }
        }
        if !schema.late.is_empty() {
            fill(schema, seen, out, a);
        }
        if schema.required & !seen != 0 {
            let f = &schema.fields[(schema.required & !seen).trailing_zeros() as usize];
            return bad(p, format!("this record has no `{}`, and `{}.{}` has no default; {}", f.name, schema.name, f.name, give(f)));
        }
        if id == 0 {
            self.seen = seen;
        }
        Ok(q)
    }

    /// A key that is only written like the field's name, as `http.method` is like `http_method`: the very name
    /// comes first, wherever it stands in the record, and then the first of these.
    #[cold]
    #[inline(never)]
    unsafe fn like(&mut self, s: &Schema, i: usize, p: *const u8, seen: u64) -> i32 {
        if self.alike.0 != p {
            self.alike = (p, 0);
        }
        if seen >> i & 1 == 0 {
            self.alike.1 |= 1 << i;
            return i as i32;
        }
        static TOLD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if self.alike.1 >> i & 1 != 0 && !TOLD.swap(true, std::sync::atomic::Ordering::Relaxed) {
            eprintln!("note: a record has two keys that can be read as `{}`; the one with that very name is used if there is one, or else the first", s.fields[i].name);
        }
        -1
    }

    /// The guess was wrong: read the key at `q` the slow way and remember it for position `n`.
    #[cold]
    #[inline(never)]
    unsafe fn learn(&mut self, id: usize, n: usize, q: *const u8, end: *const u8) -> R<(i32, *const u8)> {
        if *q != b'"' {
            return bad(q, "expected a key in quotes");
        }
        let (e, esc) = string_end(q.add(1), end)?;
        let raw = std::slice::from_raw_parts(q.add(1), e.offset_from(q.add(1)) as usize);
        let c = ws(e.add(1));
        if *c != b':' {
            return bad(c, "expected `:` after a key");
        }
        let after = c.add(1);
        // `dev_dependencies` also takes `dev-dependencies`: not every key can be a field's name.
        let idx = |k: &[u8]| {
            let f = &self.schemas[id].fields;
            if let Some(i) = f.iter().position(|f| f.name.as_bytes() == k) {
                return i as i32;
            }
            let k = String::from_utf8_lossy(k);
            f.iter().position(|f| super::scan::alike(&k, &f.name)).map_or(-1, |i| -2 - i as i32)
        };
        let field = if esc {
            let mut tmp = Arena::new_small(raw.len() + 16);
            match unescape(raw, &mut tmp) {
                Ok((o, l)) => idx(std::slice::from_raw_parts(o, l)),
                Err(_) => -1,
            }
        } else {
            idx(raw)
        };
        let len = after.offset_from(q) as usize;
        if len <= 64 && n < 256 {
            let mut key = [0u8; 64];
            std::ptr::copy_nonoverlapping(q, key.as_mut_ptr(), len);
            let v = &mut self.pred[id];
            let pr = Pred { key, len, field };
            if n < v.len() {
                v[n] = pr;
            } else if n == v.len() {
                v.push(pr);
            }
        }
        Ok((field, after))
    }
}

impl Arena {
    /// A leaked scratch buffer, for small things that are made once or rarely.
    pub fn new_small(n: usize) -> Arena {
        let b = Box::leak(vec![0u64; n / 8 + 2].into_boxed_slice());
        let p = b.as_mut_ptr() as *mut u8;
        Arena { ptr: p, base: p, end: unsafe { p.add(b.len() * 8) }, grow: Default::default(), guard: p, long: (0, 0) }
    }
}

/// How a field gets a default.
fn give(f: &Field) -> String {
    let d = match f.kind {
        Kind::Int => "0",
        Kind::Float => "0.0",
        Kind::Bool => "false",
        Kind::Str => "\"\"",
        Kind::Arr(..) => return "write `= []` after its type".into(),
        _ => return "write `= {}` after its type".into(),
    };
    format!("write `{} = {}` if it may be absent", f.name, d)
}

/// The members of the object or array in `s`: names, or none in an array, and the JSON text of each value.
/// The error is where it went wrong.
pub fn parts<'a>(s: &'a [u8], f: &mut impl FnMut(Option<&'a [u8]>, &'a [u8])) -> Result<(), usize> {
    let (b, n) = (s.as_ptr(), s.len());
    let end = unsafe { b.add(n) };
    let ws = |mut i: usize| {
        while i < n && s[i] <= b' ' {
            i += 1;
        }
        i
    };
    let mut i = ws(0);
    let close = match s.get(i) {
        Some(b'{') => b'}',
        Some(b'[') => b']',
        _ => return Err(i.min(n)),
    };
    i = ws(i + 1);
    if s.get(i) == Some(&close) {
        return if ws(i + 1) == n { Ok(()) } else { Err(i + 1) };
    }
    loop {
        let mut key = None;
        if close == b'}' {
            if s.get(i) != Some(&b'"') {
                return Err(i.min(n));
            }
            let (q, _) = unsafe { string_end(b.add(i + 1), end) }.map_err(|_| i)?;
            let q = q as usize - b as usize;
            key = Some(&s[i + 1..q]);
            i = ws(q + 1);
            if s.get(i) != Some(&b':') {
                return Err(i.min(n));
            }
            i = ws(i + 1);
        }
        let from = i;
        i = match s.get(i) {
            Some(b'"' | b'{' | b'[') => unsafe { skip_value(b.add(i), end) }.map_err(|_| i)? as usize - b as usize,
            _ => i + s[i.min(n)..].iter().take_while(|c| !matches!(c, b',' | b'}' | b']' | b'\n' | b' ' | b'\t' | b'\r')).count(),
        };
        if i == from {
            return Err(i.min(n));
        }
        f(key, &s[from..i]);
        i = ws(i);
        match s.get(i) {
            Some(b',') => i = ws(i + 1),
            Some(c) if *c == close => return if ws(i + 1) == n { Ok(()) } else { Err(i + 1) },
            _ => return Err(i.min(n)),
        }
    }
}
