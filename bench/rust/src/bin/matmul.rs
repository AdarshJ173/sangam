use rayon::prelude::*;
fn main() {
    let n = rivals::arg() as usize;
    let a: Vec<f64> = (0..n * n).map(|i| (i * 7 % 13) as f64 + 0.5).collect();
    let b: Vec<f64> = (0..n * n).map(|i| (i * 5 % 11) as f64 - 2.5).collect();
    let mut c = vec![0.0; n * n];
    // Row order (i, k, j), which is what a Rust programmer would write for speed.
    c.par_chunks_mut(n).enumerate().for_each(|(i, row)| {
        for k in 0..n {
            let x = a[i * n + k];
            for (r, y) in row.iter_mut().zip(&b[k * n..][..n]) { *r += x * y }
        }
    });
    println!("{:.1}", c.iter().sum::<f64>());
}
