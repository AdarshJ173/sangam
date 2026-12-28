use rustc_hash::FxHashMap as Map;
#[derive(Default, Clone)]
struct S { cases: f64, worst: f64 }
fn main() {
    let m = rivals::map();
    let h = memchr::memchr(b'\n', &m).unwrap();
    let head: Vec<&[u8]> = m[..h].split(|c| *c == b',').collect();
    let at = |n: &str| head.iter().position(|h| *h == n.as_bytes()).unwrap();
    let (p, b, t) = (at("location"), at("new_cases"), at("new_deaths"));
    use rayon::prelude::*;
    let by = rivals::pieces(&m[h + 1..]).into_par_iter().map(|d| {
        let mut by: Map<Vec<u8>, S> = Map::default();
        let mut r = csv::ReaderBuilder::new().has_headers(false).from_reader(d);
        let mut rec = csv::ByteRecord::new();
        while r.read_byte_record(&mut rec).unwrap() {
            let f = |i: usize| std::str::from_utf8(&rec[i]).unwrap();
            if !by.contains_key(&rec[p]) { by.insert(rec[p].to_vec(), S::default()); }
            let s = by.get_mut(&rec[p]).unwrap();
            if !rec[b].is_empty() { s.cases += f(b).parse::<f64>().unwrap() }
            if !rec[t].is_empty() { s.worst = s.worst.max(f(t).parse::<f64>().unwrap()) }
        }
        by
    }).reduce(Map::default, |mut a, b| {
        for (k, v) in b {
            let s = a.entry(k).or_default();
            s.cases += v.cases;
            s.worst = s.worst.max(v.worst);
        }
        a
    });
    let mut v: Vec<_> = by.into_iter().collect();
    v.sort_by(|a, b| b.1.cases.total_cmp(&a.1.cases).then(a.0.cmp(&b.0)));
    for (p, s) in v.iter().take(10) { println!("{:.0} {:.0} {}", s.cases, s.worst, String::from_utf8_lossy(p)) }
}
