use rustc_hash::FxHashMap as Map;
fn num(b: &[u8]) -> i64 { b.iter().fold(0, |a, c| a * 10 + (c - b'0') as i64) }
type S<'a> = (Map<i64, i64>, Map<&'a [u8], i64>);
fn main() {
    let m = rivals::map();
    let (st, by) = rivals::fold(&m, S::default, |a, l| {
        let q = memchr::memchr(b'"', l).unwrap();
        let r = &l[q + 1..];
        let sp = memchr::memchr(b' ', r).unwrap();
        let e = memchr::memchr(b'"', r).unwrap();
        let mut t = r[e + 2..].splitn(3, |c| *c == b' ');
        *a.0.entry(num(t.next().unwrap())).or_default() += 1;
        *a.1.entry(&r[..sp]).or_default() += num(t.next().unwrap());
    }, |mut a, b| {
        for (k, v) in b.0 { *a.0.entry(k).or_default() += v }
        for (k, v) in b.1 { *a.1.entry(k).or_default() += v }
        a
    });
    let mut v: Vec<_> = st.into_iter().collect();
    v.sort();
    for (k, n) in v { println!("{k} {n}") }
    let mut v: Vec<_> = by.into_iter().collect();
    v.sort();
    for (k, n) in v { println!("{} {n}", String::from_utf8_lossy(k)) }
}
