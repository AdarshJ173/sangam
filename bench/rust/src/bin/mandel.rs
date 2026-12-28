use rayon::prelude::*;
fn main() {
    let n = rivals::arg();
    let c: i64 = (0..n * n).into_par_iter().map(|p| {
        let cr = 3.0 * (p % n) as f64 / n as f64 - 2.0;
        let ci = 2.0 * (p / n) as f64 / n as f64 - 1.0;
        let (mut x, mut y, mut i) = (0.0f64, 0.0f64, 0);
        while i < 200 && x * x + y * y <= 4.0 {
            let t = x * x - y * y + cr;
            y = 2.0 * x * y + ci;
            x = t;
            i += 1;
        }
        (i == 200) as i64
    }).sum();
    println!("{c}");
}
