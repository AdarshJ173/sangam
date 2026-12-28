#![allow(dead_code)]
mod ast;
mod cache;
mod check;
mod diag;
mod emit;
mod hir;
mod ir;
mod lex;
mod lower;
mod opt;
mod parse;
mod regs;
mod rt;
mod run;
mod x64;

use hir::*;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let t0 = std::time::Instant::now();
    let (f, rest) = (&a[1], &a[2..]);
    let src = std::fs::read_to_string(f).unwrap();
    let (p, mut e) = parse::parse(&src);
    let mut h = Hir::default();
    if e.is_empty() {
        (h, e) = check::check(&src, p);
    }
    if !e.is_empty() {
        for d in &e {
            eprint!("{}", diag::render_human(&src, f, d));
        }
        std::process::exit(1);
    }
    let opt = lower::Options { inline: true, vector: false };
    if a[0] == "ir" {
        let u = lower::program(&h, &opt, &src);
        for f in u.funcs {
            println!("{}", f.dump());
        }
        return;
    }
    let threads = std::env::var("SANGAM_THREADS").ok().and_then(|s| s.parse().ok()).unwrap_or(std::thread::available_parallelism().map(|x| x.get()).unwrap_or(1));
    let pr = run::load(&h, &opt, &src, threads);
    let t1 = t0.elapsed();
    let mf = &h.fns[h.main.expect("no main") as usize];
    let mut args = vec![];
    for (i, p) in mf.params.iter().enumerate() {
        let v = &mf.vars[*p as usize];
        let w = match rest.get(i) {
            Some(s) if v.ty == STR => vec![s.as_ptr() as i64, s.len() as i64],
            Some(s) => vec![rt::scan::number(s.as_bytes(), v.ty).expect("bad argument")],
            None => rt::scan::literal(mf.defaults[i].as_ref().expect("missing argument")).unwrap(),
        };
        args.extend(w.into_iter().map(|x| (x, v.ty == FLOAT)));
    }
    let mut c = rt::ctx::Ctx::new(pr.shared, false);
    let r = pr.call(&mut c, pr.main.unwrap(), &args);
    c.flush();
    if std::env::var_os("SANGAM_TIME").is_some() {
        eprintln!("compile {:?}, total {:?}, {} bytes of code", t1, t0.elapsed(), pr.image.bytes);
    }
    if let Err(f2) = r {
        eprint!("{}", diag::render_human(&src, f, &diag::Diag::new(f2.code, f2.span, f2.msg)));
        std::process::exit(101);
    }
}
