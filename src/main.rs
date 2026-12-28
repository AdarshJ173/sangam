#![allow(dead_code, function_casts_as_integer)]
/// As in the standard library, but output that can't be written is an error and not a panic, and a reader that
/// stops early, as `head` does, isn't one.
macro_rules! print {
    ($($t:tt)*) => { crate::say(&format!($($t)*)) };
}
macro_rules! println {
    ($($t:tt)*) => { crate::say(&(format!($($t)*) + "\n")) };
}
fn say(s: &str) {
    use std::io::Write;
    let mut o = std::io::stdout().lock();
    if let Err(e) = o.write_all(s.as_bytes()).and_then(|_| o.flush()) {
        if e.kind() != std::io::ErrorKind::BrokenPipe {
            eprintln!("can't write the output: {}", rt::io_text(&e));
            std::process::exit(1);
        }
    }
}
mod ast;
mod cache;
mod check;
mod diag;
mod emit;
mod hir;
mod ir;
mod lex;
mod link;
mod look;
mod lower;
mod opt;
mod parse;
mod py;
mod regs;
mod rt;
mod run;
mod shape;
mod x64;

use diag::{json_str, Diag};
use hir::*;
use std::process::exit;

const HELP: &str = "sangam: a small, fast language for programs that agents write

  sangam run FILE [ARGS]     compile in memory and run (`-` reads the program from standard input)
  sangam -e 'PROGRAM' [ARGS] run a program given on the command line
  sangam look FILE [FIELD]   show what is in a data file: its fields, their types and values, and how to read it;
                             with FIELD only that one and all that is in it (JSON)
  sangam check FILE          report errors without running
  sangam test FILE [NAME]    run its `test` blocks, or those whose name contains NAME
  sangam fix FILE            apply the suggested fixes, then check again
  sangam plan FILE [ARGS]    show the files a run would read and write, without running
  sangam cache [clear]       show where results are kept, or delete them
  sangam ir FILE             print the optimised intermediate code

Options, before FILE:
  --json      errors as JSON on standard error
  --time      print compile and run time on standard error
  --no-cache  don't reuse or store results of earlier runs
  --threads N use N threads (default: all cores)

Program arguments follow the parameters of `main`, in order or as `--name value`.
Exit codes: 0 ok, 1 compile error, 2 bad command line, 101 stopped while running or a failed test.
";

struct Cx {
    json: bool,
    time: bool,
    threads: usize,
    cache: bool,
    file: String,
    src: String,
}

fn usage(m: &str) -> ! {
    eprintln!("sangam: {}\nrun `sangam help` for the commands", m);
    exit(2)
}

fn main() {
    // Deep recursion needs more stack than the system gives the first thread.
    std::thread::Builder::new().stack_size(256 << 20).spawn(start).expect("can't start a thread").join().ok();
    exit(134)
}
fn start() {
    let mut a: std::collections::VecDeque<String> = std::env::args().skip(1).collect();
    let mut cx = Cx { json: false, time: false, threads: std::thread::available_parallelism().map(|x| x.get()).unwrap_or(1), cache: std::env::var_os("SANGAM_NO_CACHE").is_none(), file: String::new(), src: String::new() };
    let mut cmd = String::new();
    while let Some(x) = a.pop_front() {
        match x.as_str() {
            "--json" => cx.json = true,
            "--time" => cx.time = true,
            "--no-cache" => cx.cache = false,
            "--threads" => cx.threads = a.pop_front().and_then(|n| n.parse().ok()).filter(|n| *n > 0 && *n <= 1024).unwrap_or_else(|| usage("`--threads` needs a number from 1 to 1024")),
            "help" | "--help" | "-h" if cmd.is_empty() => {
                print!("{}", HELP);
                exit(0)
            }
            "version" | "--version" | "-V" if cmd.is_empty() => {
                println!("sangam {}", env!("CARGO_PKG_VERSION"));
                exit(0)
            }
            "-e" if cmd.is_empty() || cmd == "run" => {
                cmd = "run".into();
                cx.src = a.pop_front().unwrap_or_else(|| usage("`-e` needs a program"));
                cx.file = "-e".into();
                break;
            }
            "cache" if cmd.is_empty() => {
                let d = cache::dir().unwrap_or_default();
                if a.pop_front().as_deref() == Some("clear") {
                    for x in ["flows", "files", "unpacked", "fields", "asked"] {
                        let _ = std::fs::remove_dir_all(d.join(x));
                    }
                    exit(0)
                }
                println!("{}", d.display());
                exit(0)
            }
            "look" if cmd.is_empty() => {
                let Some(f) = a.front() else { usage("`look` needs a file") };
                cx.src = look::program(f).unwrap_or_else(|e| usage(&e));
                cx.file = "look".into();
                cmd = "run".into();
                break;
            }
            "run" | "check" | "test" | "fix" | "plan" | "ir" if cmd.is_empty() => cmd = x,
            _ if cmd.is_empty() && (x == "-" || x.ends_with(".sgm")) => {
                cmd = "run".into();
                cx.file = x;
                break;
            }
            _ if cmd.is_empty() => usage(&format!("there is no command `{}`", x)),
            _ => {
                cx.file = x;
                break;
            }
        }
    }
    if cmd.is_empty() {
        print!("{}", HELP);
        exit(2);
    }
    if cx.file.is_empty() {
        usage(&format!("`{}` needs a file", cmd));
    }
    if cx.file != "-e" && cx.src.is_empty() {
        let r = if cx.file == "-" { std::io::read_to_string(std::io::stdin()) } else { std::fs::read_to_string(&cx.file) };
        cx.src = r.unwrap_or_else(|e| usage(&format!("can't read `{}`: {}", cx.file, rt::io_text(&e))));
    }
    let args: Vec<String> = a.into();
    match cmd.as_str() {
        "check" => {
            compile(&cx);
            if cx.json { println!("{{\"ok\":true,\"errors\":[]}}") } else { println!("ok") }
        }
        "fix" => fix(cx),
        "ir" => {
            for f in lower::program(&compile(&cx), &OPT, &cx.src).funcs {
                println!("{}", f.dump());
            }
        }
        "plan" => plan(&cx, &args),
        "test" => test(&cx, args.first().map(|s| s.as_str()).unwrap_or("")),
        _ => run_main(&cx, &args),
    }
    exit(0)
}

const OPT: lower::Options = lower::Options { inline: true, vector: true };

fn frontend(src: &str) -> (Hir, Vec<Diag>) {
    let (p, e) = parse::parse(src);
    // Mistakes the lexer read past don't hide the ones after them.
    if e.iter().all(|d| d.code == "E001" && d.fix.is_some()) {
        let (h, more) = check::check(src, p);
        (h, e.into_iter().chain(more).collect())
    } else {
        (Hir::default(), e)
    }
}
fn report(cx: &Cx, e: &[Diag]) {
    if cx.json {
        eprintln!("{}", diag::render_json(&cx.src, &cx.file, e));
    } else {
        for d in e {
            eprint!("{}", diag::render_human(&cx.src, &cx.file, d));
        }
    }
}
fn compile(cx: &Cx) -> Hir {
    let (h, mut e) = frontend(&cx.src);
    if e.is_empty() {
        return h;
    }
    e.sort_by_key(|d| d.span.lo);
    report(cx, &e);
    exit(1)
}

/// The words of each parameter of `main`.
fn arguments(h: &Hir, args: &[String]) -> Vec<Vec<i64>> {
    let f = &h.fns[h.main.unwrap() as usize];
    let vars: Vec<&Var> = f.params.iter().map(|p| &f.vars[*p as usize]).collect();
    let show = || {
        let v: Vec<String> = vars.iter().zip(&f.defaults).map(|(v, d)| if d.is_some() { format!("[{}: {}]", v.name, h.types.name(v.ty)) } else { format!("{}: {}", v.name, h.types.name(v.ty)) }).collect();
        if v.is_empty() { "this program takes no arguments".to_string() } else { format!("arguments: {}", v.join(" ")) }
    };
    let mut got: Vec<Option<Vec<i64>>> = vec![None; vars.len()];
    let mut set = |k: usize, s: &str| {
        let v = vars[k];
        got[k] = Some(match v.ty {
            STR => {
                let b: &'static [u8] = Box::leak(s.as_bytes().to_vec().into_boxed_slice());
                vec![b.as_ptr() as i64, b.len() as i64]
            }
            t => vec![rt::scan::number(s.as_bytes(), t).unwrap_or_else(|| usage(&format!("`{}` should be {}, not `{}`; {}", v.name, h.types.name(t), s, show())))],
        });
    };
    let (mut i, mut at) = (0, 0);
    let mut named = vec![false; vars.len()];
    while i < args.len() {
        let s = &args[i];
        i += 1;
        if let Some(n) = s.strip_prefix("--").filter(|n| !n.is_empty()) {
            let (n, val) = match n.split_once('=') { Some((a, b)) => (a, Some(b.to_string())), None => (n, None) };
            let k = vars.iter().position(|v| v.name == n.replace('-', "_")).unwrap_or_else(|| usage(&format!("there is no argument `--{}`; {}", n, show())));
            let val = match val {
                Some(v) => v,
                None if vars[k].ty == BOOL && !args.get(i).is_some_and(|s| s == "true" || s == "false") => "true".into(),
                None => {
                    i += 1;
                    args.get(i - 1).cloned().unwrap_or_else(|| usage(&format!("`--{}` needs a value", n)))
                }
            };
            set(k, &val);
            named[k] = true;
        } else {
            while at < vars.len() && named[at] {
                at += 1;
            }
            if at >= vars.len() {
                usage(&format!("`{}` is one argument too many; {}", s, show()));
            }
            set(at, s);
            at += 1;
        }
    }
    got.into_iter().enumerate().map(|(k, g)| g.or_else(|| f.defaults[k].as_ref().and_then(rt::scan::literal)).unwrap_or_else(|| usage(&format!("missing `{}`; {}", vars[k].name, show())))).collect()
}

fn failed(cx: &Cx, f: run::Failure, what: &str) {
    let mut d = Diag::new(f.code, f.span, f.msg);
    if !what.is_empty() {
        d = d.note(None, what);
    }
    report(cx, &[d]);
}

fn run_main(cx: &Cx, args: &[String]) {
    let t0 = std::time::Instant::now();
    let h = compile(cx);
    let Some(m) = h.main else { usage("this file has no `main`; `sangam test` runs its tests") };
    let words = arguments(&h, args);
    let f = &h.fns[m as usize];
    let args: Vec<(i64, bool)> = f.params.iter().zip(&words).flat_map(|(p, w)| w.iter().map(|x| (*x, f.vars[*p as usize].ty == FLOAT))).collect();
    let pr = run::load(&h, &OPT, &cx.src, cx.threads, cx.cache);
    let t1 = t0.elapsed();
    let mut c = rt::ctx::Ctx::new(pr.shared, false);
    let r = pr.call(&mut c, m as usize, &args);
    c.flush();
    if cx.time {
        eprintln!("compile {:.2} ms, total {:.2} ms, {} bytes of machine code; {} chunks run, {} reused, {} from kept fields, {} in vectors", t1.as_secs_f64() * 1e3, t0.elapsed().as_secs_f64() * 1e3, pr.image.bytes, pr.shared.ran.load(std::sync::atomic::Ordering::Relaxed), pr.shared.reused.load(std::sync::atomic::Ordering::Relaxed), pr.shared.shared_used.load(std::sync::atomic::Ordering::Relaxed), pr.shared.wide.load(std::sync::atomic::Ordering::Relaxed));
    }
    if let Err(f) = r {
        failed(cx, f, "");
        exit(101);
    }
    // Skip giving memory back piece by piece: the process is over.
    exit(0);
}

fn test(cx: &Cx, only: &str) {
    let h = compile(cx);
    let pr = run::load(&h, &OPT, &cx.src, cx.threads, false);
    let (mut ok, mut bad) = (0, 0);
    let mut out = vec![];
    // Tests may read anything; they still can't write outside the temporary directory.
    pr.shared.access.write().unwrap().reads.push("*".into());
    pr.shared.access.write().unwrap().writes.push("/tmp/*".into());
    let mut c = rt::ctx::Ctx::new(pr.shared, false);
    for (i, f) in h.fns.iter().enumerate() {
        let Some(name) = &f.test else { continue };
        if !name.contains(only) {
            continue;
        }
        let r = pr.call(&mut c, i, &[]);
        c.flush();
        c.reset();
        if cx.json {
            out.push(format!("{{\"name\":{},\"ok\":{}}}", json_str(name), r.is_ok()));
        }
        match r {
            Ok(()) => ok += 1,
            Err(f) => {
                bad += 1;
                failed(cx, f, &format!("in test \"{}\"", name));
            }
        }
    }
    if cx.json {
        println!("{{\"passed\":{},\"failed\":{},\"tests\":[{}]}}", ok, bad, out.join(","));
    } else {
        println!("{} passed, {} failed", ok, bad);
    }
    exit(if bad > 0 { 101 } else { 0 });
}

fn plan(cx: &Cx, args: &[String]) {
    let h = compile(cx);
    let Some(m) = h.main else { usage("this file has no `main`") };
    let f = &h.fns[m as usize];
    let words = arguments(&h, args);
    let list = |v: &[HExpr]| -> Vec<String> {
        v.iter().map(|e| match &e.k {
            HK::Str(s) => s.clone(),
            HK::Var(x) => {
                let k = f.params.iter().position(|p| p == x).unwrap();
                String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(words[k][0] as *const u8, words[k][1] as usize) }).to_string()
            }
            _ => cx.src[e.span.lo as usize..e.span.hi as usize].to_string(),
        }).collect()
    };
    let (r, w) = (list(&f.reads), list(&f.writes));
    if cx.json {
        let j = |v: &[String]| v.iter().map(|s| json_str(s)).collect::<Vec<_>>().join(",");
        println!("{{\"reads\":[{}],\"writes\":[{}],\"network\":false,\"processes\":false}}", j(&r), j(&w));
    } else {
        let j = |v: &[String]| if v.is_empty() { "nothing".to_string() } else { v.join(", ") };
        println!("reads:  {}\nwrites: {}\nSangam programs can't use the network or start other programs.", j(&r), j(&w));
    }
}

fn fix(mut cx: Cx) {
    let mut n = 0;
    // One pass can uncover more errors, so go round until nothing changes.
    for _ in 0..20 {
        let (_, e) = frontend(&cx.src);
        let mut edits: Vec<diag::Edit> = vec![];
        for d in &e {
            if let Some(f) = &d.fix {
                if f.edits.iter().all(|x| edits.iter().all(|y| x.span.hi < y.span.lo || x.span.lo > y.span.hi)) {
                    if !cx.json {
                        let (l, _) = diag::line_col(&cx.src, d.span.lo as usize);
                        println!("line {}: {}: {}", l, d.msg, f.title);
                    }
                    edits.extend(f.edits.iter().cloned());
                    n += 1;
                }
            }
        }
        if edits.is_empty() {
            break;
        }
        edits.sort_by_key(|e| std::cmp::Reverse(e.span.lo));
        for e in edits {
            cx.src.replace_range(e.span.lo as usize..e.span.hi as usize, &e.text);
        }
    }
    if n > 0 {
        if cx.file.starts_with('-') {
            print!("{}", cx.src);
        } else if let Err(e) = std::fs::write(&cx.file, &cx.src) {
            usage(&format!("can't write `{}`: {}", cx.file, rt::io_text(&e)));
        }
    }
    let (_, mut e) = frontend(&cx.src);
    e.sort_by_key(|d| d.span.lo);
    if !e.is_empty() {
        report(&cx, &e);
        exit(1);
    }
    if cx.json { println!("{{\"ok\":true,\"applied\":{}}}", n) } else { println!("{} fix{} applied, no errors left", n, if n == 1 { "" } else { "es" }) }
}
