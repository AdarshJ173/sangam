use rustc_hash::FxHashMap as Map;
fn main() {
    let d = std::fs::read(std::env::args().nth(1).unwrap()).unwrap();
    let (mut codes, mut lost) = (Map::<&[u8], i64>::default(), Map::<&[u8], i64>::default());
    for l in d.split(|c| *c == b'\n').filter(|l| !l.is_empty()) {
        let q = memchr::memchr(b'"', l).unwrap();
        let r = &l[q + 1..];
        let e = memchr::memchr(b'"', r).unwrap();
        let code = &r[e + 2..e + 5];
        *codes.entry(code).or_default() += 1;
        if code == b"404" { *lost.entry(r[..e].split(|c| *c == b' ').nth(1).unwrap()).or_default() += 1 }
    }
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    let mut v: Vec<_> = codes.into_iter().collect();
    v.sort();
    for (k, n) in v { println!("{} {n}", text(k)) }
    let mut v: Vec<_> = lost.into_iter().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    for (k, n) in v.iter().take(10) { println!("{n} {}", text(k)) }
}
