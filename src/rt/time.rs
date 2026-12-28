//! Dates and clock times as milliseconds since 1970 in UTC, read and written by `strftime` formats.

const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];

/// What `time(text)` tries when no format is given. `05/06/2026` isn't here: it has two readings.
const COMMON: [&str; 12] = [
    "%Y-%m-%dT%H:%M:%S%f%z", "%Y-%m-%d %H:%M:%S%f%z", "%Y-%m-%dT%H:%M%z", "%Y-%m-%d %H:%M%z", "%Y-%m-%d", "%d/%b/%Y:%H:%M:%S %z", "%d/%b/%Y", "%b %e %H:%M:%S",
    "%a, %d %b %Y %H:%M:%S %z", "%a %b %e %H:%M:%S %Y", "%H:%M:%S%f", "%Y/%m/%d %H:%M:%S%f",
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
    let (mut h, mut mi, mut sec, mut ms, mut off) = (0, 0, 0, 0, 0);
    let (mut pm, mut epoch, mut yday) = (None, None, None);
    let mut i = 0;
    let f = f.replace("%T", "%H:%M:%S").replace("%F", "%Y-%m-%d").replace("%D", "%m/%d/%y").replace("%R", "%H:%M");
    let f = f.as_bytes();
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
                        if c == b'z' && !matches!(&s[i..i + n], b"UTC" | b"GMT") {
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
    if !(1..=12).contains(&m) || d < 1 || d > month_days(if y == 1970 { 1972 } else { y }, m) || h > 24 || mi > 59 || sec > 60 {
        return None;
    }
    let z = match yday { Some(j) => days(y, 1, 1) + j - 1, None => days(y, m, d) };
    Some((((z * 24 + h) * 60 + mi - off) * 60 + sec) * 1000 + ms)
}

pub fn guess(s: &[u8], last: &mut usize) -> Option<i64> {
    let s = s.trim_ascii();
    let s = if s.first() == Some(&b'[') && s.last() == Some(&b']') { &s[1..s.len() - 1] } else { s };
    if let Some(t) = parse(s, COMMON[*last]) {
        return Some(t);
    }
    let i = COMMON.iter().position(|f| parse(s, f).is_some())?;
    *last = i;
    parse(s, COMMON[i])
}

pub fn format(ms: i64, f: &str) -> String {
    use std::fmt::Write;
    let t = ms.div_euclid(1000);
    let (z, s) = (t.div_euclid(86_400), t.rem_euclid(86_400));
    let (y, m, d) = date(z);
    let (h, mi, sec) = (s / 3600, s / 60 % 60, s % 60);
    let wd = (z + 4).rem_euclid(7) as usize;
    let mut o = String::new();
    let mut it = f.chars();
    while let Some(c) = it.next() {
        if c != '%' {
            o.push(c);
            continue;
        }
        let c = it.next().unwrap_or('%');
        let _ = match c {
            'Y' => write!(o, "{:04}", y),
            'y' => write!(o, "{:02}", y.rem_euclid(100)),
            'm' => write!(o, "{:02}", m),
            'd' => write!(o, "{:02}", d),
            'e' => write!(o, "{:2}", d),
            'H' => write!(o, "{:02}", h),
            'I' => write!(o, "{:02}", (h + 11) % 12 + 1),
            'M' => write!(o, "{:02}", mi),
            'S' => write!(o, "{:02}", sec),
            'f' => write!(o, "{:03}", ms.rem_euclid(1000)),
            'p' => write!(o, "{}", if h < 12 { "AM" } else { "PM" }),
            'z' => write!(o, "+0000"),
            'Z' => write!(o, "UTC"),
            'b' | 'h' => write!(o, "{}", &MONTHS[m as usize - 1][..3]),
            'B' => write!(o, "{}", MONTHS[m as usize - 1]),
            'a' => write!(o, "{}", &DAYS[wd][..3]),
            'A' => write!(o, "{}", DAYS[wd]),
            'j' => write!(o, "{:03}", z - days(y, 1, 1) + 1),
            's' => write!(o, "{}", t),
            'T' => write!(o, "{:02}:{:02}:{:02}", h, mi, sec),
            'R' => write!(o, "{:02}:{:02}", h, mi),
            'F' => write!(o, "{:04}-{:02}-{:02}", y, m, d),
            'D' => write!(o, "{:02}/{:02}/{:02}", m, d, y.rem_euclid(100)),
            c => write!(o, "{}", c),
        };
    }
    o
}
