//! Byte searches and number parsing used by every reader. They may read up to 64 bytes past what they look for, so file maps carry a zero page at
//! the end (see `file.rs`).

use std::arch::x86_64::*;

pub fn has_avx512() -> bool {
    use std::sync::OnceLock;
    static H: OnceLock<bool> = OnceLock::new();
    *H.get_or_init(|| {
        std::env::var_os("SANGAM_NO_AVX512").is_none()
            && is_x86_feature_detected!("avx512f")
            && is_x86_feature_detected!("avx512bw")
            && is_x86_feature_detected!("avx512dq")
            && is_x86_feature_detected!("avx512vl")
            && is_x86_feature_detected!("bmi2")
            && is_x86_feature_detected!("pclmulqdq")
    })
}

/// 0: what every x86-64 has, 1: 32-byte vectors, 2: 64-byte vectors. `SANGAM_NO_AVX512` and
/// `SANGAM_NO_AVX2` turn them off, for tests.
pub fn level() -> u8 {
    use std::sync::OnceLock;
    static H: OnceLock<u8> = OnceLock::new();
    *H.get_or_init(|| {
        if has_avx512() {
            2
        } else if std::env::var_os("SANGAM_NO_AVX2").is_none() && is_x86_feature_detected!("avx2") && is_x86_feature_detected!("bmi2") && is_x86_feature_detected!("pclmulqdq") && is_x86_feature_detected!("lzcnt") {
            1
        } else {
            0
        }
    })
}

/// Fetches the cache line some way after `p`. The processor does that by itself, but too late for
/// loops that need only some nanoseconds for a line.
#[inline(always)]
pub fn ahead(p: *const u8) {
    unsafe { _mm_prefetch::<_MM_HINT_T0>(p.wrapping_add(2048) as _) }
}

/// For each byte of `c`, where it stands in the 64 bytes at `p`. `L` is a `level()`.
#[inline(always)]
pub unsafe fn which<const L: u8, const N: usize>(p: *const u8, c: [u8; N]) -> [u64; N] {
    let mut r = [0; N];
    match L {
        2 => {
            let v = _mm512_loadu_si512(p as *const _);
            for i in 0..N {
                r[i] = _mm512_cmpeq_epi8_mask(v, _mm512_set1_epi8(c[i] as i8));
            }
        }
        1 => {
            let (v, w) = (_mm256_loadu_si256(p as *const _), _mm256_loadu_si256(p.add(32) as *const _));
            for i in 0..N {
                let c = _mm256_set1_epi8(c[i] as i8);
                let (a, b) = (_mm256_movemask_epi8(_mm256_cmpeq_epi8(v, c)), _mm256_movemask_epi8(_mm256_cmpeq_epi8(w, c)));
                r[i] = a as u32 as u64 | (b as u32 as u64) << 32;
            }
        }
        _ => {
            for k in 0..4 {
                let v = _mm_loadu_si128(p.add(k * 16) as *const _);
                for i in 0..N {
                    r[i] |= (_mm_movemask_epi8(_mm_cmpeq_epi8(v, _mm_set1_epi8(c[i] as i8))) as u32 as u64) << (k * 16);
                }
            }
        }
    }
    r
}

/// Where quotes, backslashes, opening and closing brackets stand in the 64 bytes at `p`.
#[inline(always)]
pub unsafe fn structure<const L: u8>(p: *const u8) -> [u64; 4] {
    // `[` and `{`, and `]` and `}`, are the same but for one bit.
    match L {
        2 => {
            let v = _mm512_loadu_si512(p as *const _);
            let w = _mm512_or_si512(v, _mm512_set1_epi8(0x20));
            [_mm512_cmpeq_epi8_mask(v, _mm512_set1_epi8(b'"' as i8)), _mm512_cmpeq_epi8_mask(v, _mm512_set1_epi8(b'\\' as i8)), _mm512_cmpeq_epi8_mask(w, _mm512_set1_epi8(b'{' as i8)), _mm512_cmpeq_epi8_mask(w, _mm512_set1_epi8(b'}' as i8))]
        }
        _ => {
            let [q, s] = which::<L, 2>(p, [b'"', b'\\']);
            let [a, b, c, d] = which::<L, 4>(p, [b'{', b'[', b'}', b']']);
            [q, s, a | b, c | d]
        }
    }
}
/// For each odd one-bit in `x`, ones from it up to the bit before the next.
#[inline(always)]
pub unsafe fn ones_between<const L: u8>(x: u64) -> u64 {
    if L > 0 {
        return _mm_cvtsi128_si64(_mm_clmulepi64_si128(_mm_set_epi64x(0, x as i64), _mm_set1_epi8(-1), 0)) as u64;
    }
    let mut i = x;
    for s in [1, 2, 4, 8, 16, 32] {
        i ^= i << s;
    }
    i
}

/// The digits in the low `n` bytes of `v` (1 to 8) as a number, or None if something isn't a digit.
#[inline(always)]
fn digits(v: u64, n: usize) -> Option<u64> {
    let up = 64 - n as u32 * 8;
    // Zeros in front, then pairs, fours and eights at once.
    let v = v << up | 0x3030303030303030 & (1u64 << up).wrapping_sub(1);
    if v & 0xF0F0F0F0F0F0F0F0 | (v.wrapping_add(0x0606060606060606) & 0xF0F0F0F0F0F0F0F0) >> 4 != 0x3333333333333333 {
        return None;
    }
    let v = (v & 0x0F0F0F0F0F0F0F0F).wrapping_mul(2561) >> 8;
    let v = (v & 0x00FF00FF00FF00FF).wrapping_mul(6553601) >> 16;
    Some((v & 0x0000FFFF0000FFFF).wrapping_mul(42949672960001) >> 32)
}
/// The integer that takes up exactly the `n` bytes at `p`.
#[inline(always)]
pub unsafe fn int_in(p: *const u8, n: usize) -> Option<i64> {
    if n.wrapping_sub(1) < 8 {
        if let Some(v) = digits((p as *const u64).read_unaligned(), n) {
            return Some(v as i64);
        }
    }
    match parse_int(p) {
        Some((v, e)) if e == p.add(n) => Some(v),
        // What follows looks like more of the number, but isn't.
        Some((_, e)) if e > p.add(n) => std::str::from_utf8_unchecked(std::slice::from_raw_parts(p, n)).parse().ok(),
        _ => None,
    }
}
/// The same for a decimal number.
#[inline(always)]
pub unsafe fn float_in(p: *const u8, n: usize) -> Option<f64> {
    if n.wrapping_sub(1) < 8 {
        let v = (p as *const u64).read_unaligned() & (!0 >> (64 - n * 8));
        // Take the point out, if there is one.
        let x = v ^ 0x2E2E2E2E2E2E2E2E;
        let dot = x.wrapping_sub(0x0101010101010101) & !x & 0x8080808080808080;
        if dot == 0 {
            if let Some(v) = digits(v, n) {
                return Some(v as f64);
            }
        } else if n > 1 {
            let at = dot.trailing_zeros() & !7;
            let low = (1u64 << at) - 1;
            if let Some(m) = digits(v & low | (v >> 8) & !low, n - 1) {
                return Some(m as f64 / P10[n - 1 - at as usize / 8]);
            }
        }
    }
    match parse_float(p) {
        Some((v, e)) if e == p.add(n) => Some(v),
        Some((_, e)) if e > p.add(n) => std::str::from_utf8_unchecked(std::slice::from_raw_parts(p, n)).parse().ok(),
        _ => None,
    }
}

macro_rules! finder {
    ($(#[$d:meta])* $name:ident, $($c:ident),+) => {
        $(#[$d])*
        #[inline(always)]
        pub unsafe fn $name(mut p: *const u8, end: *const u8, $($c: u8),+) -> *const u8 {
            // Most strings are short, so 16 bytes at a time with an early exit wins over wider
            // steps (experiments/001).
            while p < end {
                let v = _mm_loadu_si128(p as *const _);
                let mut m = _mm_setzero_si128();
                $(m = _mm_or_si128(m, _mm_cmpeq_epi8(v, _mm_set1_epi8($c as i8)));)+
                let k = _mm_movemask_epi8(m) as u32;
                if k != 0 {
                    let r = p.add(k.trailing_zeros() as usize);
                    return if r < end { r } else { end };
                }
                p = p.add(16);
            }
            end
        }
    };
}
finder!(/** First `a` in `[p, end)`, or `end`. */ find1, a);
finder!(/** First of two bytes in `[p, end)`, or `end`. */ find2, a, b);
finder!(/** First of three bytes in `[p, end)`, or `end`. */ find3, a, b, c);

/// Are the first `n` (at most 64) bytes at `a` and `b` equal? Both must be readable for 64 bytes.
#[inline(always)]
pub unsafe fn same(a: *const u8, b: *const u8, n: usize) -> bool {
    let mut i = 0;
    loop {
        let m = _mm_movemask_epi8(_mm_cmpeq_epi8(_mm_loadu_si128(a.add(i) as *const _), _mm_loadu_si128(b.add(i) as *const _))) as u32 ^ 0xffff;
        if m != 0 {
            return i + m.trailing_zeros() as usize >= n;
        }
        i += 16;
        if i >= n {
            return true;
        }
    }
}

/// Reads a decimal integer. Returns the value and the first byte after it, or `None` if there is no
/// digit or it doesn't fit.
#[inline(always)]
pub unsafe fn parse_int(p: *const u8) -> Option<(i64, *const u8)> {
    let neg = *p == b'-';
    let mut q = p.add(neg as usize);
    let s = q;
    let mut v: u64 = 0;
    loop {
        let d = (*q).wrapping_sub(b'0');
        if d > 9 {
            break;
        }
        v = v.wrapping_mul(10).wrapping_add(d as u64);
        q = q.add(1);
    }
    let n = q.offset_from(s);
    if n == 0 {
        return None;
    }
    if n >= 19 {
        let t = std::str::from_utf8_unchecked(std::slice::from_raw_parts(p, q.offset_from(p) as usize));
        return t.parse::<i64>().ok().map(|v| (v, q));
    }
    Some((if neg { (v as i64).wrapping_neg() } else { v as i64 }, q))
}

const P10: [f64; 23] = [1e0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15, 1e16, 1e17, 1e18, 1e19, 1e20, 1e21, 1e22];

/// Reads a decimal number, correctly rounded.
#[inline(always)]
pub unsafe fn parse_float(p: *const u8) -> Option<(f64, *const u8)> {
    let neg = *p == b'-';
    let mut q = p.add(neg as usize);
    let s = q;
    let mut m: u64 = 0;
    while (*q).wrapping_sub(b'0') <= 9 {
        m = m.wrapping_mul(10).wrapping_add((*q - b'0') as u64);
        q = q.add(1);
    }
    let mut digits = q.offset_from(s);
    let mut exp = 0i64;
    if *q == b'.' {
        q = q.add(1);
        let f = q;
        while (*q).wrapping_sub(b'0') <= 9 {
            m = m.wrapping_mul(10).wrapping_add((*q - b'0') as u64);
            q = q.add(1);
        }
        exp = -(q.offset_from(f) as i64);
        digits += q.offset_from(f);
    }
    if digits == 0 {
        return None;
    }
    if *q == b'e' || *q == b'E' {
        let mut r = q.add(1);
        let en = *r == b'-';
        if *r == b'-' || *r == b'+' {
            r = r.add(1);
        }
        let mut e = 0i64;
        let rs = r;
        while (*r).wrapping_sub(b'0') <= 9 {
            e = (e * 10 + (*r - b'0') as i64).min(99999);
            r = r.add(1);
        }
        if r > rs {
            exp += if en { -e } else { e };
            q = r;
        }
    }
    // Exact when the digits fit in 53 bits and the power of ten is exact (Clinger's fast path).
    if digits <= 18 && m < (1 << 53) && (-22..=22).contains(&exp) {
        let v = if exp < 0 { m as f64 / P10[(-exp) as usize] } else { m as f64 * P10[exp as usize] };
        return Some((if neg { -v } else { v }, q));
    }
    let t = std::str::from_utf8_unchecked(std::slice::from_raw_parts(p, q.offset_from(p) as usize));
    t.parse::<f64>().ok().map(|v| (v, q))
}

/// Start of the line that `q` is in, looking back no further than `p`.
#[inline(always)]
pub unsafe fn line_start(p: *const u8, mut q: *const u8) -> *const u8 {
    let nl = _mm_set1_epi8(b'\n' as i8);
    while q.offset_from(p) >= 16 {
        let m = _mm_movemask_epi8(_mm_cmpeq_epi8(_mm_loadu_si128(q.sub(16) as *const _), nl)) as u32;
        if m != 0 {
            return q.sub(16).add(32 - m.leading_zeros() as usize);
        }
        q = q.sub(16);
    }
    while q > p && *q.sub(1) != b'\n' {
        q = q.sub(1);
    }
    q
}

/// A text to look for in large inputs.
pub struct Needle {
    text: Vec<u8>,
    /// Places in the text of the two bytes to look for first: those likely to be rare.
    at: (usize, usize),
}
impl Needle {
    pub fn new(t: &[u8]) -> Needle {
        // Roughly how common a byte is in logs and source text.
        let common = |c: u8| match c {
            b' ' => 255,
            b'0'..=b'9' => 200,
            b'a'..=b'z' => 100 + b"zqjxkvbgywpfmucdlhrsnioate".iter().position(|x| *x == c).unwrap() as i32 * 5,
            b'/' | b'.' | b',' | b':' | b'"' | b'-' | b'_' | b'=' | b'(' | b')' => 180,
            b'A'..=b'Z' => 90,
            _ => 60,
        };
        let mut i: Vec<usize> = (0..t.len()).collect();
        i.sort_by_key(|i| common(t[*i]));
        // The second byte should differ from the first, or it says less.
        let a = i.first().copied().unwrap_or(0);
        let b = i.iter().copied().find(|x| t[*x] != t[a]).or(i.get(1).copied()).unwrap_or(a);
        Needle { text: t.to_vec(), at: (a, b) }
    }
    pub fn len(&self) -> usize {
        self.text.len()
    }
    /// First place in `[p, end)` where the whole text stands, or `end`.
    #[inline(always)]
    pub unsafe fn find(&self, p: *const u8, end: *const u8) -> *const u8 {
        if has_avx512() { self.find64(p, end) } else { self.find16(p, end) }
    }
    #[inline(always)]
    unsafe fn is(&self, p: *const u8) -> bool {
        let n = self.text.len();
        std::slice::from_raw_parts(p, n) == &self.text[..]
    }
    #[target_feature(enable = "avx512f,avx512bw")]
    unsafe fn find64(&self, mut p: *const u8, end: *const u8) -> *const u8 {
        let (i, j) = self.at;
        let (a, b) = (_mm512_set1_epi8(self.text[i] as i8), _mm512_set1_epi8(self.text[j] as i8));
        let n = self.text.len();
        while p.add(n) <= end {
            let x = _mm512_cmpeq_epi8_mask(a, _mm512_loadu_si512(p.add(i) as *const _));
            let mut m = _mm512_mask_cmpeq_epi8_mask(x, b, _mm512_loadu_si512(p.add(j) as *const _));
            while m != 0 {
                let q = p.add(m.trailing_zeros() as usize);
                if q.add(n) > end {
                    return end;
                }
                if self.is(q) {
                    return q;
                }
                m &= m - 1;
            }
            p = p.add(64);
        }
        end
    }
    unsafe fn find16(&self, mut p: *const u8, end: *const u8) -> *const u8 {
        let (i, j) = self.at;
        let (a, b) = (_mm_set1_epi8(self.text[i] as i8), _mm_set1_epi8(self.text[j] as i8));
        let n = self.text.len();
        while p.add(n) <= end {
            let x = _mm_cmpeq_epi8(a, _mm_loadu_si128(p.add(i) as *const _));
            let y = _mm_cmpeq_epi8(b, _mm_loadu_si128(p.add(j) as *const _));
            let mut m = _mm_movemask_epi8(_mm_and_si128(x, y)) as u32;
            while m != 0 {
                let q = p.add(m.trailing_zeros() as usize);
                if q.add(n) > end {
                    return end;
                }
                if self.is(q) {
                    return q;
                }
                m &= m - 1;
            }
            p = p.add(16);
        }
        end
    }
}

/// Calls `f` with the place of each byte for which `at` sets a bit in the mask of its 16 bytes.
#[inline(always)]
fn marks(h: &[u8], at: impl Fn(__m128i) -> __m128i, mut f: impl FnMut(usize)) {
    unsafe {
        let mut i = 0;
        while i < h.len() {
            let p = h.as_ptr().add(i);
            let left = h.len() - i;
            let x = if left >= 16 || p as usize & 4095 <= 4080 {
                // Bytes after the end may be read, as they are on the same page, but don't count.
                _mm_loadu_si128(p as *const __m128i)
            } else {
                let mut b = [0u8; 16];
                std::ptr::copy_nonoverlapping(p, b.as_mut_ptr(), left);
                _mm_loadu_si128(b.as_ptr() as *const __m128i)
            };
            let mut m = _mm_movemask_epi8(at(x)) as u32;
            if left < 16 {
                m &= (1 << left) - 1;
            }
            while m != 0 {
                f(i + m.trailing_zeros() as usize);
                m &= m - 1;
            }
            i += 16;
        }
    }
}
/// Calls `f` with the place of each `b` in `h`.
#[inline(always)]
pub fn each(h: &[u8], b: u8, f: impl FnMut(usize)) {
    let b = unsafe { _mm_set1_epi8(b as i8) };
    marks(h, |x| unsafe { _mm_cmpeq_epi8(x, b) }, f)
}
/// Calls `f` with the end of each stretch without white space, empty ones too, and the end of `h`.
#[inline(always)]
pub fn words(h: &[u8], mut f: impl FnMut(usize)) {
    marks(h, |x| unsafe {
        let is = |c: u8| _mm_cmpeq_epi8(x, _mm_set1_epi8(c as i8));
        _mm_or_si128(_mm_or_si128(is(b' '), is(b'\t')), _mm_or_si128(is(b'\n'), _mm_or_si128(is(12), is(b'\r'))))
    }, &mut f);
    f(h.len())
}
#[test]
fn cuts() {
    let mut r = 1u64;
    for n in 0..20000 {
        let h: Vec<u8> = (0..n % 71).map(|_| {
            r = r.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            b"a  \t\n\r\x0c\x0b,,b\xff"[(r >> 40) as usize % 12]
        }).collect();
        let (mut v, mut w, mut at) = (vec![], vec![], 0);
        words(&h, |to| {
            if to > at {
                v.push(&h[at..to]);
            }
            at = to + 1;
        });
        each(&h, b',', |i| w.push(i));
        assert_eq!(v, h.split(|b| b.is_ascii_whitespace()).filter(|w| !w.is_empty()).collect::<Vec<_>>());
        assert_eq!(w, (0..h.len()).filter(|i| h[*i] == b',').collect::<Vec<_>>());
    }
}
