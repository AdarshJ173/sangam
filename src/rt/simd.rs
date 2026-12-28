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
