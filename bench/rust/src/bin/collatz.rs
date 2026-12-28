use rayon::prelude::*;
fn main() {
    let b = (1..rivals::arg()).into_par_iter().map(|i| {
        let (mut x, mut s) = (i, 0i64);
        while x != 1 { x = if x % 2 == 0 { x / 2 } else { 3 * x + 1 }; s += 1 }
        s * 100000000 + i
    }).max().unwrap();
    println!("{} {}", b / 100000000, b % 100000000);
}
