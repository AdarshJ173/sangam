#![allow(dead_code)]
mod ast;
mod check;
mod diag;
mod hir;
mod lex;
mod parse;

fn main() {
    let f = std::env::args().nth(1).expect("file");
    let src = std::fs::read_to_string(&f).unwrap();
    let (p, mut e) = parse::parse(&src);
    if e.is_empty() {
        e = check::check(&src, p).1;
    }
    for d in &e {
        print!("{}", diag::render_human(&src, &f, d));
    }
    println!("{} errors", e.len());
}
