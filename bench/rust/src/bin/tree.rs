use rayon::prelude::*;
use std::path::{Path, PathBuf};
fn walk(d: &Path) -> (i64, i64) {
    let (mut dirs, mut files): (Vec<PathBuf>, Vec<PathBuf>) = (vec![], vec![]);
    for e in std::fs::read_dir(d).unwrap() {
        let e = e.unwrap();
        if e.file_name().as_encoded_bytes()[0] == b'.' { continue }
        let t = e.file_type().unwrap();
        if t.is_dir() { dirs.push(e.path()) }
        if t.is_file() { files.push(e.path()) }
    }
    let f = memchr::memmem::Finder::new("EXPORT_SYMBOL_GPL(");
    let a = files.par_iter().map(|p| {
        let b = std::fs::read(p).unwrap();
        let (mut at, mut k) = (0, 0);
        while let Some(i) = f.find(&b[at..]) {
            k += 1;
            match memchr::memchr(b'\n', &b[at + i..]) { Some(e) => at += i + e + 1, None => break }
        }
        (k, (k > 0) as i64)
    });
    let add = |a: (i64, i64), b: (i64, i64)| (a.0 + b.0, a.1 + b.1);
    let (x, y) = rayon::join(|| a.reduce(|| (0, 0), add), || dirs.par_iter().map(|d| walk(d)).reduce(|| (0, 0), add));
    add(x, y)
}
fn main() {
    let (n, h) = walk(Path::new(&std::env::args().nth(1).unwrap()));
    println!("{n} lines in {h} files");
}
