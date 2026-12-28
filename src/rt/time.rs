//! Dates and clock times as milliseconds since 1970 in UTC, read and written by `strftime` formats.

const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];

/// What `time(text)` tries when no format is given. `05/06/2026` isn't here: it has two readings.
/// Nor is `Dec 31 23:00:00`, which doesn't say the year.
const COMMON: [&str; 17] = [
    "%Y-%m-%dT%H:%M:%S%f%z", "%Y-%m-%d %H:%M:%S%f%z", "%Y-%m-%dT%H:%M%z", "%Y-%m-%d %H:%M%z", "%Y-%m-%d", "%d/%b/%Y:%H:%M:%S %z", "%d/%b/%Y",
    "%a, %d %b %Y %H:%M:%S %z", "%a %b %e %H:%M:%S %Y %z", "%Y-%m-%d %H:%M:%S%f %z", "%Y-%m-%d %H:%M %z", "%a %b %e %H:%M:%S %Z %Y", "%d %b %Y %H:%M:%S %z", "%d %b %Y", "%b %e %Y %H:%M:%S", "%H:%M:%S%f", "%Y/%m/%d %H:%M:%S%f",
];

fn days(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}
fn date(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + (m <= 2) as i64, m, doy - (153 * mp + 2) / 5 + 1)
}
fn month_days(y: i64, m: i64) -> i64 {
    match m {
        2 if y % 4 == 0 && (y % 100 != 0 || y % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// A letter in a format that has no meaning here.
pub fn unknown(f: &str) -> Option<char> {
    let mut it = f.chars();
    while let Some(c) = it.next() {
        if c == '%' {
            match it.next() {
                Some(c) if "YymdeHIMSfpzZbBhaAjsTFDR%".contains(c) => {}
                c => return Some(c.unwrap_or(' ')),
            }
        }
    }
    None
}

fn name(s: &[u8], names: &[&str]) -> Option<(i64, usize)> {
    let n = s.iter().take_while(|b| b.is_ascii_alphabetic()).count();
    let i = names.iter().position(|x| n >= 3 && (n == 3 || n == x.len()) && x.as_bytes()[..n].eq_ignore_ascii_case(&s[..n]))?;
    Some((i as i64, n))
}

pub fn parse(s: &[u8], f: &str) -> Option<i64> {
    let (mut y, mut m, mut d) = (1970, 1, 1);
    let year = f.contains(['Y', 'y', 'F', 'D']);
    let (mut h, mut mi, mut sec, mut ms, mut off) = (0, 0, 0, 0, 0);
    let (mut pm, mut epoch, mut yday) = (None, None, None);
    let mut i = 0;
    let long;
    let f = if f.as_bytes().windows(2).any(|w| w[0] == b'%' && matches!(w[1], b'T' | b'F' | b'D' | b'R')) {
        long = f.replace("%T", "%H:%M:%S").replace("%F", "%Y-%m-%d").replace("%D", "%m/%d/%y").replace("%R", "%H:%M");
        long.as_bytes()
    } else {
        f.as_bytes()
    };
    let mut k = 0;
    let num = |i: &mut usize, most: usize| -> Option<i64> {
        let n = s[*i..].iter().take(most).take_while(|b| b.is_ascii_digit()).count();
        let v = std::str::from_utf8(&s[*i..*i + n]).ok()?.parse().ok()?;
        *i += n;
        Some(v)
    };
    while k < f.len() {
        if f[k] == b' ' {
            // A space takes any number of them, as in `Dec  1`.
            let n = s[i..].iter().take_while(|b| **b == b' ').count();
            if n == 0 && !(f[k + 1..].starts_with(b"%z") && i == s.len()) {
                return None;
            }
            i += n;
            k += 1;
            continue;
        }
        if f[k] != b'%' {
            if s.get(i) != Some(&f[k]) {
                return None;
            }
            i += 1;
            k += 1;
            continue;
        }
        let c = *f.get(k + 1)?;
        k += 2;
        match c {
            b'Y' => {
                let a = i;
                y = num(&mut i, 4)?;
                if i - a != 4 {
                    return None;
                }
            }
            b'y' => {
                y = num(&mut i, 2)?;
                y += if y < 69 { 2000 } else { 1900 };
            }
            b'm' => m = num(&mut i, 2)?,
            b'd' | b'e' => {
                i += (s.get(i) == Some(&b' ')) as usize;
                d = num(&mut i, 2)?;
            }
            b'H' | b'I' => h = num(&mut i, 2)?,
            b'M' => mi = num(&mut i, 2)?,
            b'S' => sec = num(&mut i, 2)?,
            b'j' => yday = Some(num(&mut i, 3)?),
            b's' => epoch = Some(num(&mut i, 18)?),
            b'f' => {
                // `.123`, `,123` or `123` where the format has the point.
                let p = matches!(s.get(i), Some(b'.' | b','));
                if !p && !(i > 0 && matches!(s[i - 1], b'.' | b',')) {
                    continue;
                }
                i += p as usize;
                let a = i;
                while s.get(i).is_some_and(|b| b.is_ascii_digit()) {
                    if i - a < 3 {
                        ms = ms * 10 + (s[i] - b'0') as i64;
                    }
                    i += 1;
                }
                for _ in i - a..3 {
                    ms *= 10;
                }
            }
            b'b' | b'B' | b'h' => {
                let (v, n) = name(&s[i..], &MONTHS)?;
                m = v + 1;
                i += n;
            }
            b'a' | b'A' => i += name(&s[i..], &DAYS)?.1,
            b'p' => {
                let t = s.get(i..i + 2)?.to_ascii_uppercase();
                pm = Some(match &t[..] { b"AM" => false, b"PM" => true, _ => return None });
                i += 2;
            }
            b'z' | b'Z' => {
                match s.get(i) {
                    // Without a zone it is UTC.
                    None => {}
                    Some(b'+' | b'-') if c == b'z' => {
                        let neg = s[i] == b'-';
                        i += 1;
                        let a = num(&mut i, 2)?;
                        i += (s.get(i) == Some(&b':')) as usize;
                        let b = if s.get(i).is_some_and(|b| b.is_ascii_digit()) { num(&mut i, 2)? } else { 0 };
                        off = (a * 60 + b) * if neg { -1 } else { 1 };
                    }
                    Some(b'Z') if s.get(i + 1).is_none_or(|b| !b.is_ascii_alphabetic()) => i += 1,
                    Some(x) if x.is_ascii_alphabetic() => {
                        let n = s[i..].iter().take_while(|b| b.is_ascii_alphabetic()).count();
                        // Other names of zones mean different things in different places.
                        if !matches!(&s[i..i + n], b"UTC" | b"GMT" | b"UT") {
                            return None;
                        }
                        i += n;
                    }
                    _ if c == b'z' => {}
                    _ => return None,
                }
            }
            _ => {
                if s.get(i) != Some(&b'%') {
                    return None;
                }
                i += 1;
            }
        }
    }
    if i != s.len() {
        return None;
    }
    if let Some(e) = epoch {
        return e.checked_mul(1000)?.checked_add(ms);
    }
    if let Some(p) = pm {
        if !(1..=12).contains(&h) {
            return None;
        }
        h = h % 12 + if p { 12 } else { 0 };
    }
    if !(1..=12).contains(&m) || d < 1 || d > month_days(if year { y } else { 1972 }, m) || h > 23 && (h, mi, sec) != (24, 0, 0) || mi > 59 || sec > 60 {
        return None;
    }
    let z = match yday { Some(j) => days(y, 1, 1) + j - 1, None => days(y, m, d) };
    Some((((z * 24 + h) * 60 + mi - off) * 60 + sec) * 1000 + ms)
}

/// The two kinds that fill most logs, `2026-12-01T07:00:00Z` and `01/Dec/2026:07:00:00 +0000`, without
/// going through a format. None for anything a little different.
#[inline(always)]
fn quick(s: &[u8]) -> Option<i64> {
    if s.len() < 19 {
        return None;
    }
    let mut bad = 0u8;
    let mut n2 = |i: usize| {
        let (a, b) = (s[i].wrapping_sub(b'0'), s[i + 1].wrapping_sub(b'0'));
        bad |= (a > 9) as u8 | (b > 9) as u8;
        a as i64 * 10 + b as i64
    };
    let (y, m, d, t, z);
    if s[4] == b'-' {
        if s[7] != b'-' || !matches!(s[10], b'T' | b' ') || s[13] != b':' || s[16] != b':' {
            return None;
        }
        (y, m, d) = (n2(0) * 100 + n2(2), n2(5), n2(8));
        t = (n2(11), n2(14), n2(17));
        z = &s[19..];
    } else if s.len() == 26 && s[2] == b'/' && s[6] == b'/' && s[11] == b':' && s[14] == b':' && s[17] == b':' && s[20] == b' ' {
        m = MONTHS.iter().position(|x| x.as_bytes()[..3] == s[3..6])? as i64 + 1;
        (y, d) = (n2(7) * 100 + n2(9), n2(0));
        t = (n2(12), n2(15), n2(18));
        z = &s[21..];
    } else {
        return None;
    }
    let (mut ms, mut off, mut z) = (0, 0, z);
    if let ([b'.', a, b, c, rest @ ..], b'-') = (z, s[4]) {
        let v = [a, b, c].map(|c| c.wrapping_sub(b'0'));
        bad |= v.iter().any(|v| *v > 9) as u8;
        ms = v[0] as i64 * 100 + v[1] as i64 * 10 + v[2] as i64;
        z = &rest[rest.iter().take_while(|c| c.is_ascii_digit()).count()..];
    }
    match z {
        [] | b"Z" => {}
        [sign @ (b'+' | b'-'), a, b, rest @ ..] => {
            let (c, e) = match rest { [b':', c, e] | [c, e] => (c, e), _ => return None };
            let v = [a, b, c, e].map(|c| c.wrapping_sub(b'0'));
            bad |= v.iter().any(|v| *v > 9) as u8;
            off = (v[0] as i64 * 10 + v[1] as i64) * 60 + v[2] as i64 * 10 + v[3] as i64;
            if *sign == b'-' {
                off = -off;
            }
        }
        _ => return None,
    }
    let (h, mi, sec) = t;
    if bad != 0 || !(1..=12).contains(&m) || d < 1 || d > month_days(y, m) || h > 23 && (h, mi, sec) != (24, 0, 0) || mi > 59 || sec > 60 {
        return None;
    }
    Some((((days(y, m, d) * 24 + h) * 60 + mi - off) * 60 + sec) * 1000 + ms)
}

pub fn guess(s: &[u8], last: &mut usize) -> Option<i64> {
    let s = s.trim_ascii();
    if let Some(t) = quick(s) {
        return Some(t);
    }
    let s = if s.first() == Some(&b'[') && s.last() == Some(&b']') { &s[1..s.len() - 1] } else { s };
    if let Some(t) = parse(s, COMMON[*last]) {
        return Some(t);
    }
    let i = COMMON.iter().position(|f| parse(s, f).is_some())?;
    *last = i;
    parse(s, COMMON[i])
}

fn digits(o: &mut Vec<u8>, v: i64, n: usize) {
    if v < 0 || v >= [0, 10, 100, 1000, 10_000][n] {
        use std::io::Write;
        let _ = write!(o, "{:0n$}", v);
        return;
    }
    let v = v as u32;
    if n == 4 {
        o.extend([(v / 1000) as u8 + b'0', (v / 100 % 10) as u8 + b'0']);
    } else if n == 3 {
        o.push((v / 100) as u8 + b'0');
    }
    o.extend([(v / 10 % 10) as u8 + b'0', (v % 10) as u8 + b'0']);
}

/// Appends a time in format `f` to `o`.
pub fn format(ms: i64, f: &[u8], o: &mut Vec<u8>) {
    let t = ms.div_euclid(1000);
    let (z, s) = (t.div_euclid(86_400), t.rem_euclid(86_400));
    let (y, m, d) = date(z);
    let (h, mi, sec) = (s / 3600, s / 60 % 60, s % 60);
    let wd = (z + 4).rem_euclid(7) as usize;
    let mut it = f.iter().copied();
    while let Some(c) = it.next() {
        if c != b'%' {
            o.push(c);
            continue;
        }
        let c = it.next().unwrap_or(b'%');
        let mut list = |v: [i64; 3], sep: u8| {
            for (i, v) in v.into_iter().enumerate() {
                if i > 0 {
                    o.push(sep);
                }
                digits(o, v, 2);
            }
        };
        match c {
            b'Y' => digits(o, y, 4),
            b'y' => digits(o, y.rem_euclid(100), 2),
            b'm' => digits(o, m, 2),
            b'd' => digits(o, d, 2),
            b'e' => {
                o.push(if d < 10 { b' ' } else { b'0' + (d / 10) as u8 });
                o.push(b'0' + (d % 10) as u8);
            }
            b'H' => digits(o, h, 2),
            b'I' => digits(o, (h + 11) % 12 + 1, 2),
            b'M' => digits(o, mi, 2),
            b'S' => digits(o, sec, 2),
            b'f' => digits(o, ms.rem_euclid(1000), 3),
            b'p' => o.extend(if h < 12 { b"AM" } else { b"PM" }),
            b'z' => o.extend(b"+0000"),
            b'Z' => o.extend(b"UTC"),
            b'b' | b'h' => o.extend(&MONTHS[m as usize - 1].as_bytes()[..3]),
            b'B' => o.extend(MONTHS[m as usize - 1].as_bytes()),
            b'a' => o.extend(&DAYS[wd].as_bytes()[..3]),
            b'A' => o.extend(DAYS[wd].as_bytes()),
            b'j' => digits(o, z - days(y, 1, 1) + 1, 3),
            b's' => o.extend(t.to_string().as_bytes()),
            b'T' => list([h, mi, sec], b':'),
            b'R' => {
                digits(o, h, 2);
                o.push(b':');
                digits(o, mi, 2);
            }
            b'F' => {
                digits(o, y, 4);
                o.push(b'-');
                digits(o, m, 2);
                o.push(b'-');
                digits(o, d, 2);
            }
            b'D' => list([m, d, y.rem_euclid(100)], b'/'),
            c => o.push(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quick_agrees_with_the_formats() {
        let mut x = 88172645463325252u64;
        let mut r = |n: u64| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x % n
        };
        let mut hits = 0;
        for i in 0..200_000 {
            let ms = r(8_000_000_000_000) as i64 - 3_000_000_000_000;
            let mut v = vec![];
            let f: &[u8] = [&b"%Y-%m-%dT%H:%M:%S"[..], b"%Y-%m-%d %H:%M:%S.%f", b"%d/%b/%Y:%H:%M:%S ", b"%FT%T.%f12"][r(4) as usize];
            format(ms, f, &mut v);
            v.extend([&b""[..], b"Z", b"+0530", b"-07:00", b" +01:00", b"+05", b"UTC", b" "][r(8) as usize]);
            if i % 2 == 0 {
                let k = r(v.len() as u64) as usize;
                v[k] = b"0123456789:-/ .+ZTx"[r(19) as usize];
            }
            if let Some(t) = quick(&v) {
                hits += 1;
                assert_eq!(Some(t), COMMON.iter().find_map(|f| parse(&v, f)), "{}", String::from_utf8_lossy(&v));
            }
        }
        assert!(hits > 50_000, "{}", hits);
    }
    #[test]
    fn numbers_are_padded() {
        let mut v = vec![];
        format(-62_135_596_800_000 - 86_400_000 * 366 * 3, b"%Y|%y|%j|%e|%f|%D %R|%I%p|100%%|\xC3\xA9%q", &mut v);
        assert_eq!(String::from_utf8_lossy(&v), "-003|97|364|30|000|12/30/97 00:00|12AM|100%|éq");
        v.clear();
        format(1_798_452_005_007, b"%A %B %d %b %a %s %z %Z %T", &mut v);
        assert_eq!(String::from_utf8_lossy(&v), "Monday December 28 Dec Mon 1798452005 +0000 UTC 10:00:05");
    }
}
