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
    })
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
