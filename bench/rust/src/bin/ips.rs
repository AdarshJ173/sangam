use rustc_hash::FxHashMap as Map;
fn num(b: &[u8]) -> i64 { b.iter().fold(0, |a, c| a * 10 + (c - b'0') as i64) }
fn main() {
    let m = rivals::map();
    let by = rivals::fold(&m, Map::<&[u8], i64>::default, |a, l| {
        let sp = memchr::memchr(b' ', l).unwrap();
        let q = memchr::memchr(b'"', l).unwrap();
        let r = &l[q + 1..];
        let e = memchr::memchr(b'"', r).unwrap();
        *a.entry(&l[..sp]).or_default() += num(r[e + 2..].splitn(3, |c| *c == b' ').nth(1).unwrap());
    }, |a, b| {
        let (mut a, b) = if a.len() < b.len() { (b, a) } else { (a, b) };
        for (k, v) in b { *a.entry(k).or_default() += v }
        a
    });
    println!("{} addresses", by.len());
    let mut v: Vec<_> = by.iter().filter(|x| *x.1 > 250000).collect();
    v.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    for (k, n) in v.iter().take(10) { println!("{n} {}", String::from_utf8_lossy(k)) }
}
