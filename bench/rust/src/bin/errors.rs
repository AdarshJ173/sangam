use rustc_hash::FxHashMap as Map;
use serde::Deserialize;
use std::borrow::Cow;
#[derive(Deserialize)]
struct Req<'a> { #[serde(borrow)] path: Cow<'a, str>, status: i64, ms: f64 }
type S<'a> = (i64, Map<Cow<'a, str>, (i64, f64)>);
fn main() {
    let m = rivals::map();
    let (total, by) = rivals::fold(&m, S::default, |a, l| {
        if l.is_empty() { return }
        let r: Req = serde_json::from_slice(l).unwrap();
        a.0 += 1;
        if r.status >= 500 {
            let s = a.1.entry(r.path).or_insert((0, f64::NEG_INFINITY));
            s.0 += 1;
            s.1 = s.1.max(r.ms);
        }
    }, |mut a, b| {
        a.0 += b.0;
        for (k, v) in b.1 {
            let s = a.1.entry(k).or_insert((0, f64::NEG_INFINITY));
            s.0 += v.0;
            s.1 = s.1.max(v.1);
        }
        a
    });
    println!("{total} requests");
    let mut v: Vec<_> = by.into_iter().collect();
    v.sort_by(|a, b| b.1.0.cmp(&a.1.0).then(a.0.cmp(&b.0)));
    for (p, (n, w)) in v.iter().take(10) { println!("{n} {w:.3} {p}") }
}
