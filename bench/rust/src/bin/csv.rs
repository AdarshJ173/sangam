use rustc_hash::FxHashMap as Map;
#[derive(Default, Clone)]
struct S { n: i64, bytes: i64, ms: f64 }
fn main() {
    let m = rivals::map();
    let h = memchr::memchr(b'\n', &m).unwrap();
    let head: Vec<&[u8]> = m[..h].split(|c| *c == b',').collect();
    let at = |n: &str| head.iter().position(|h| *h == n.as_bytes()).unwrap();
    let (p, b, t) = (at("path"), at("bytes"), at("ms"));
    use rayon::prelude::*;
    let by = rivals::pieces(&m[h + 1..]).into_par_iter().map(|d| {
        let mut by: Map<Vec<u8>, S> = Map::default();
        let mut r = csv::ReaderBuilder::new().has_headers(false).from_reader(d);
        let mut rec = csv::ByteRecord::new();
        while r.read_byte_record(&mut rec).unwrap() {
            let f = |i: usize| std::str::from_utf8(&rec[i]).unwrap();
            if !by.contains_key(&rec[p]) { by.insert(rec[p].to_vec(), S::default()); }
            let s = by.get_mut(&rec[p]).unwrap();
            s.n += 1;
            s.bytes += f(b).parse::<i64>().unwrap();
            s.ms += f(t).parse::<f64>().unwrap();
        }
        by
    }).reduce(Map::default, |mut a, b| {
        for (k, v) in b {
            let s = a.entry(k).or_default();
            s.n += v.n;
            s.bytes += v.bytes;
            s.ms += v.ms;
        }
        a
    });
    let mut v: Vec<_> = by.into_iter().collect();
    v.sort_by(|a, b| b.1.bytes.cmp(&a.1.bytes).then(a.0.cmp(&b.0)));
    for (p, s) in v.iter().take(10) { println!("{} {} {} {:.2}", String::from_utf8_lossy(p), s.n, s.bytes, s.ms / s.n as f64) }
}
