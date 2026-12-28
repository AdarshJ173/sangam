fn main() {
    let mut m = rustc_hash::FxHashMap::<i64, i64>::default();
    let mut x = 1i64;
    for i in 0..rivals::arg() {
        x = (x * 48271 + m.get(&(x % 100003)).copied().unwrap_or(0)) % 2147483647;
        m.insert(x % 100003, i);
    }
    println!("{x} {}", m.len());
}
