#![allow(dead_code)]
mod rt;
use rt::*;
use std::sync::atomic::*;
fn main() {
    let path = std::env::args().nth(1).unwrap();
    let th: usize = std::env::args().nth(2).unwrap().parse().unwrap();
    let t0 = std::time::Instant::now();
    let m = file::Map::open(&path).unwrap();
    use json::*;
    let schemas = vec![Schema { name: "Req".into(), words: 4, required: 7, defaults: vec![0; 4],
        fields: vec![Field { name: "path".into(), kind: Kind::Str, slot: 0 }, Field { name: "status".into(), kind: Kind::Int, slot: 2 }, Field { name: "ms".into(), kind: Kind::Float, slot: 3 }] }];
    let next = AtomicUsize::new(0);
    let ch = 4 << 20;
    let data = m.bytes();
    let bound = |i: usize| { let p = i * ch; if p == 0 { 0 } else if p >= data.len() { data.len() } else { unsafe { let e = data.as_ptr().add(data.len()); simd::find1(data.as_ptr().add(p - 1), e, b'\n').offset_from(data.as_ptr()) as usize + 1 }.min(data.len()) } };
    let (mut n, mut errs) = (0u64, std::collections::HashMap::<&[u8], (u64, f64)>::new());
    std::thread::scope(|s| {
        let hs: Vec<_> = (0..th).map(|_| s.spawn(|| {
            let mut p = Parser::new(&schemas);
            let mut a = arena::Arena::new();
            let mut cnt = 0u64;
            let mut hm = std::collections::HashMap::<&[u8], (u64, f64)>::new();
            loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i * ch >= data.len() { break; }
                let (lo, hi) = (bound(i), bound(i + 1));
                unsafe {
                    if std::env::var_os("POP").is_some() { file::populate(data.as_ptr().add(lo), hi - lo); }
                    let mut q = data.as_ptr().add(lo);
                    let e = data.as_ptr().add(hi);
                    let mut out = [0i64; 4];
                    while q < e {
                        q = p.object(0, q, e, out.as_mut_ptr(), &mut a).unwrap();
                        while q < e && *q <= b' ' { q = q.add(1); }
                        cnt += 1;
                        if out[2] >= 500 {
                            let k = std::slice::from_raw_parts(out[0] as *const u8, out[1] as usize);
                            let x = hm.entry(k).or_default();
                            x.0 += 1; x.1 = x.1.max(f64::from_bits(out[3] as u64));
                        }
                    }
                }
            }
            (cnt, hm)
        })).collect();
        for h in hs { let (c, hm) = h.join().unwrap(); n += c; for (k, v) in hm { let x = errs.entry(k).or_default(); x.0 += v.0; x.1 = x.1.max(v.1); } }
    });
    let tot: u64 = errs.values().map(|v| v.0).sum();
    println!("{} records, {} errors in {} paths, {:.0} ms", n, tot, errs.len(), t0.elapsed().as_secs_f64() * 1e3);
}
