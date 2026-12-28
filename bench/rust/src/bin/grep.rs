fn main() {
    let m = rivals::map();
    let f = memchr::memmem::Finder::new(b" 503 ");
    println!("{}", rivals::fold(&m, || 0i64, |a, l| *a += f.find(l).is_some() as i64, |a, b| a + b));
}
