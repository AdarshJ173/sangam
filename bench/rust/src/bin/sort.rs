fn main() {
    let n = rivals::arg() as usize;
    let mut x = 42i64;
    let mut v: Vec<i64> = (0..n).map(|_| { x = (x * 1103515245 + 12345) % 2147483648; x }).collect();
    rayon::slice::ParallelSliceMut::par_sort_unstable(&mut v[..]);
    let h = v.iter().enumerate().fold(0i64, |h, (i, v)| (h * 31 + v * (i as i64 % 7)) % 1000000007);
    println!("{} {} {} {h}", v[0], v[n / 2], v[n - 1]);
}
