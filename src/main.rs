#![allow(dead_code)]
mod ast;
mod diag;
mod lex;
mod parse;

fn main() {
    let f = std::env::args().nth(1).expect("file");
    let src = std::fs::read_to_string(&f).unwrap();
    let (p, e) = parse::parse(&src);
    for d in &e {
        print!("{}", diag::render_human(&src, &f, d));
    }
    println!("{} functions, {} errors", p.fns.len(), e.len());
}
