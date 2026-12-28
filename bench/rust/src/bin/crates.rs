use rustc_hash::FxHashMap as Map;
use serde::Deserialize;
use std::borrow::Cow;
#[derive(Deserialize)]
struct V<'a> { #[serde(borrow)] name: Cow<'a, str>, yanked: bool }
type S<'a> = (i64, Map<Cow<'a, str>, (i64, i64)>);
fn main() {
    let m = rivals::map();
    let (total, by) = rivals::fold(&m, S::default, |a, l| {
        if l.is_empty() { return }
        let v: V = sonic_rs::from_slice(l).unwrap();
        a.0 += 1;
        let s = a.1.entry(v.name).or_default();
        s.0 += 1;
        s.1 += v.yanked as i64;
    }, |mut a, b| {
        a.0 += b.0;
        for (k, v) in b.1 {
            let s = a.1.entry(k).or_default();
            s.0 += v.0;
            s.1 += v.1;
        }
        a
    });
    println!("{total} versions of {} crates", by.len());
    let mut v: Vec<_> = by.into_iter().collect();
    v.sort_by(|a, b| b.1.1.cmp(&a.1.1).then(a.0.cmp(&b.0)));
    for (k, (n, y)) in v.iter().take(10) { println!("{y} of {n} {k}") }
}
