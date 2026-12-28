//! What the parallel file jobs share: a mapped file cut at line ends, one piece per task.
use rayon::prelude::*;
pub fn pieces(d: &[u8]) -> Vec<&[u8]> {
    let mut v = vec![];
    let mut at = 0;
    while at < d.len() {
        let mut e = (at + (4 << 20)).min(d.len());
        if e < d.len() {
            e = memchr::memchr(b'\n', &d[e..]).map(|i| e + i + 1).unwrap_or(d.len());
        }
        v.push(&d[at..e]);
        at = e;
    }
    v
}
pub fn map() -> memmap2::Mmap {
    let f = std::fs::File::open(std::env::args().nth(1).unwrap()).unwrap();
    unsafe { memmap2::Mmap::map(&f).unwrap() }
}
pub fn fold<'a, T: Send>(d: &'a [u8], init: impl Fn() -> T + Sync + Send, each: impl Fn(&mut T, &'a [u8]) + Sync + Send, merge: impl Fn(T, T) -> T + Sync + Send) -> T {
    pieces(d).into_par_iter().fold(&init, |mut a, p| {
        let mut at = 0;
        for e in memchr::memchr_iter(b'\n', p).chain((!p.ends_with(b"\n")).then_some(p.len())) {
            each(&mut a, &p[at..e]);
            at = e + 1;
        }
        a
    }).reduce(&init, merge)
}
pub fn arg() -> i64 {
    std::env::args().nth(1).unwrap().parse().unwrap()
}
