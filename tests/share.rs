//! Programs that share the fields of a file must print what they print alone: different questions,
//! records that don't fit, files that grow, damaged stores, and many processes at once.

use std::process::{Command, Stdio};

/// Six ways to read each kind of file. `$` is where the path goes.
const ASK: [(&str, &str); 18] = [
    ("json", "struct R { k: str, n: int } { flow r in json(p, R) { a[r.k] += float(r.n) } }"),
    ("json", "struct R { n: int, v: float = 0.5, note: str = \"né\" } { flow r in json(p, R) { a[r.note] += r.v + float(r.n % 7) } }"),
    ("json", "struct R { k: str, u: U } struct U { id: int, tag: str = \"t\" } { flow r in json(p, R) { a[r.u.tag + r.k] += float(r.u.id) } }"),
    ("json", "struct R { v: float = 0.5, ok: bool = false } { flow r in json(p, R) { a[\"{r.ok}\"] max= r.v } }"),
    ("json", "struct R { k: str, only: int } { flow r in json(p, R, skip: true) { a[r.k] += float(r.only) } }"),
    ("json", "struct R { big: int = -3, k: str } { flow r in json(p, R) { a[r.k] += float(r.big % 1000) } }"),
    ("csv", "struct R { k: str, n: int } { flow r in csv(p, R) { a[r.k] += float(r.n) } }"),
    ("csv", "struct R { n: int, v: float = 0.5 } { flow r in csv(p, R) { a[\"{r.n % 9}\"] += r.v } }"),
    ("csv", "struct R { note: str, k: str } { flow r in csv(p, R) { a[r.k] += float(r.note.len()) } }"),
    ("csv", "struct R { only: int, k: str } { flow r in csv(p, R, skip: true) { a[r.k] += float(r.only) } }"),
    // Fields that some records lack, with other defaults and other types than the questions before.
    ("json", "struct R { only: int = -7, k: str = \"?\" } { flow r in json(p, R) { a[r.k] += float(r.only) } }"),
    ("json", "struct R { only: float = 0.25, n: float } { flow r in json(p, R) { a[\"x\"] += r.only + r.n } }"),
    ("json", "struct R { only: str = \"none\", note: str = \"\" } { flow r in json(p, R) { a[r.note] += float(r.only.len()) } }"),
    ("json", "struct R { pad: str, big: float = 1.5 } { flow r in json(p, R) { a[\"{r.pad.len() % 5}\"] += r.big } }"),
    ("csv", "struct R { only: str = \"?\", n: float = 2.5 } { flow r in csv(p, R) { a[\"{r.only.len()}\"] += r.n } }"),
    ("csv", "struct R { gone: int = 4, v: float } { flow r in csv(p, R) { a[\"{r.gone}\"] += r.v } }"),
    ("log", " { flow r in scan(p, \"{k} {n:int} {}\") { a[r.k] += float(r.n) } }"),
    ("log", " { flow r in scan(p, \"{k} {n:int} v={v:float} {}\") { a[r.k] += r.v } }"),
];

fn program(body: &str, salt: usize) -> String {
    let i = body.find(" { flow").unwrap();
    format!("{}\nfn main(p: str) reads p {{ var a: {{str: float}} = {{}} {} for k in a.keys().sorted() {{ print(k, a[k], {}) }} }}", &body[..i], body[i + 3..].strip_suffix('}').unwrap(), salt)
}
fn data(kind: &str, from: usize, n: usize) -> String {
    let mut s = String::new();
    for i in from..from + n {
        let (k, v) = (["a", "bb", "", "d\\\"q"][i % 4], (i * 37 % 1000) as f64 / 8.0);
        s += &match kind {
            "json" => {
                let only = if i % 3 == 0 { format!("\"only\":{},", i) } else { String::new() };
                let note = if i % 5 == 0 { "\"note\":\"x\\ny\",".to_string() } else { String::new() };
                format!("{{\"k\":\"{}\",{}\"n\":{},{}\"v\":{},\"ok\":{},\"big\":{},\"u\":{{\"id\":{},\"tag\":\"T{}\"}},\"pad\":\"{}\"}}\n", k, only, i as i64 - 500, note, v, i % 2 == 0, i * 7_777_777_777, i, i % 3, "z".repeat(i % 60))
            }
            "csv" => format!("{},\"{}\",{},\"a,\"\"{}\"\"\n{}\",{}\n", i as i64 - 500, k.replace('\\', "\"").replace("\"\"\"", "\"\""), v, i % 7, "z".repeat(i % 70), if i % 3 == 0 { i.to_string() } else { "none".into() }),
            _ => {
                if i % 11 == 0 { "something else entirely\n".into() } else { format!("k{} {} v={} rest {}\n", i % 4, i, v, "z".repeat(i % 80)) }
            }
        };
    }
    s
}
struct T(String);
impl T {
    fn new(n: &str) -> T {
        let d = format!("{}/sangam-share-{}-{}", std::env::temp_dir().display(), n, std::process::id());
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        T(d)
    }
    fn start(&self, i: usize, salt: usize, alone: bool) -> std::process::Child {
        let (k, b) = ASK[i];
        let mut c = Command::new(env!("CARGO_BIN_EXE_sangam"));
        c.env("SANGAM_SHARE_ALL", "1").env("SANGAM_CACHE", format!("{}/cache", self.0)).arg("--time");
        if alone {
            c.arg("--no-cache");
        }
        c.args(["-e", &program(b, salt), &format!("{}/f.{}", self.0, k)]).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap()
    }
    /// What it prints, its messages, and how many pieces came from kept fields.
    fn ask(&self, i: usize, salt: usize, alone: bool) -> (String, String, usize) {
        read(self.start(i, salt, alone))
    }
    fn write(&self, kind: &str, s: &str) {
        std::fs::write(format!("{}/f.{}", self.0, kind), s).unwrap();
    }
}
fn read(c: std::process::Child) -> (String, String, usize) {
    let o = c.wait_with_output().unwrap();
    let e = String::from_utf8_lossy(&o.stderr).to_string();
    assert!(o.status.success(), "{}", e);
    let (msg, time) = e.rsplit_once("compile ").unwrap();
    let kept = time.split(" from kept fields").next().unwrap().rsplit(' ').next().unwrap().parse().unwrap();
    (String::from_utf8_lossy(&o.stdout).into(), msg.to_string(), kept)
}
impl Drop for T {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
const HEAD: &str = "n,k,v,note,only\n";

#[test]
fn one_after_another() {
    let t = T::new("seq");
    let mut texts = [data("json", 0, 60_000), HEAD.to_string() + &data("csv", 0, 80_000), data("log", 0, 110_000)];
    let mut kept = 0;
    for round in 0..4 {
        for (k, s) in ["json", "csv", "log"].iter().zip(&mut texts) {
            match round {
                // Grown, then changed in the middle, then with every kept field damaged.
                1 => *s += &data(k, 200_000, 9_000),
                2 => {
                    let at = s.find("zzz").unwrap();
                    s.replace_range(at..at + 1, "y");
                }
                _ => {}
            }
            t.write(k, s);
        }
        if round == 3 {
            for d in std::fs::read_dir(format!("{}/cache/fields", t.0)).unwrap().flatten() {
                for (i, f) in std::fs::read_dir(d.path()).unwrap().flatten().enumerate() {
                    let mut b = std::fs::read(f.path()).unwrap();
                    let n = b.len();
                    if i % 2 == 0 { b[n / 2] ^= 1 } else { b.truncate(n / 2) }
                    std::fs::write(f.path(), b).unwrap();
                }
            }
        }
        for i in (0..ASK.len()).chain([0, 1, 7, 17]) {
            // A new salt inside the loop would make another question; outside it, the stored result is used.
            let (a, m, _) = t.ask(i, round, true);
            let (b, n, k) = t.ask(i, round, false);
            assert_eq!((&a, &m), (&b, &n), "round {}, question {}", round, i);
            assert!(!a.is_empty());
            kept += k;
        }
    }
    assert!(kept > 20, "only {} pieces came from kept fields", kept);
}
#[test]
fn all_at_once() {
    let t = T::new("many");
    t.write("json", &data("json", 0, 60_000));
    t.write("csv", &(HEAD.to_string() + &data("csv", 0, 80_000)));
    t.write("log", &data("log", 0, 110_000));
    let want: Vec<_> = (0..ASK.len()).map(|i| t.ask(i, 0, true)).collect();
    for _ in 0..3 {
        let c: Vec<_> = (0..ASK.len()).map(|i| t.start(i, 0, false)).collect();
        for (i, c) in c.into_iter().enumerate() {
            let g = read(c);
            assert_eq!((&g.0, &g.1), (&want[i].0, &want[i].1), "question {}", i);
        }
        let _ = std::fs::remove_dir_all(format!("{}/cache/flows", t.0));
    }
}

/// A field that some records lack is an error for a program that needs it, kept or not.
#[test]
fn missing_stays_an_error() {
    let t = T::new("missing");
    t.write("json", &data("json", 0, 30_000));
    t.write("csv", "a,b\n1,2\n,3\n4,5\n");
    for i in [0, 1, 12, 3] {
        t.ask(i, 0, false);
    }
    for (body, file) in [("struct R { only: int } { flow r in json(p, R) { a[\"x\"] += float(r.only) } }", "json"), ("struct R { a: int } { flow r in csv(p, R) { a[\"x\"] += float(r.a) } }", "csv")] {
        if file == "csv" {
            for b in ["struct R { a: int = 0 } { flow r in csv(p, R) { a[\"x\"] += float(r.a) } }", "struct R { b: int } { flow r in csv(p, R) { a[\"x\"] += float(r.b) } }", "struct R { a: int = 9, b: int } { flow r in csv(p, R) { a[\"x\"] += float(r.a) } }"] {
                let o = run(&t, b, file, false);
                assert!(o.0 && o == run(&t, b, file, true), "{:?}", o);
            }
        }
        let (a, b) = (run(&t, body, file, true), run(&t, body, file, false));
        assert!(!a.0, "{:?}", a);
        assert_eq!(a, b);
    }
}
fn run(t: &T, body: &str, file: &str, alone: bool) -> (bool, String) {
    let mut c = Command::new(env!("CARGO_BIN_EXE_sangam"));
    c.env("SANGAM_SHARE_ALL", "1").env("SANGAM_CACHE", format!("{}/cache", t.0));
    if alone {
        c.arg("--no-cache");
    }
    let o = c.args(["-e", &program(body, 0), &format!("{}/f.{}", t.0, file)]).output().unwrap();
    (o.status.success(), String::from_utf8_lossy(&o.stdout).to_string() + &String::from_utf8_lossy(&o.stderr))
}
/// Two programs with an `int` field leave out the lines whose number has a point. A third one that asks for
/// a `float` must not get their list of lines.
#[test]
fn types_in_a_scan() {
    let t = T::new("types");
    t.write("log", &(0..300_000).map(|i| if i % 3 == 0 { format!("k{} {}.5\n", i % 4, i) } else { format!("k{} {}\n", i % 4, i) }).collect::<String>());
    let q = |body: &str, alone: bool| {
        let mut c = Command::new(env!("CARGO_BIN_EXE_sangam"));
        c.env("SANGAM_SHARE_ALL", "1").env("SANGAM_CACHE", format!("{}/cache", t.0)).arg("--time");
        if alone {
            c.arg("--no-cache");
        }
        read(c.args(["-e", &format!("var n = 0\nvar x = 0.0\nflow r in scan(\"{}/f.log\", {} }}\nprint(n, x)", t.0, body)]).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap()).0
    };
    q("\"{k} {v:int}\") { n += 1; x += float(r.v)", false);
    q("\"{k} {v:int}\") { n += 1; x max= float(r.v)", false);
    let last = "\"{k} {v:float}\") { n += 1; x += r.v";
    let want = q(last, true);
    assert!(want.starts_with("300000 "), "{}", want);
    assert_eq!(q(last, false), want);
}
/// A build that reads files differently must not be given fields that another build has read.
#[test]
fn another_build() {
    let t = T::new("build");
    t.write("json", &data("json", 0, 60_000));
    for salt in 0..3 {
        t.ask(0, salt, false);
        t.ask(1, salt, false);
    }
    // The same program at another time stands for another build, as it does for stored results.
    let exe = format!("{}/sangam", t.0);
    // By another process: a test beside this one that starts a program would inherit the open file, and it couldn't be run.
    assert!(Command::new("cp").args([env!("CARGO_BIN_EXE_sangam"), &exe]).status().unwrap().success());
    let kept = |exe: &str| {
        let c = Command::new(exe).env("SANGAM_SHARE_ALL", "1").env("SANGAM_CACHE", format!("{}/cache", t.0)).args(["--time", "-e", &program("struct R { k: str, n: int } { flow r in json(p, R) { a[r.k] += float(r.n) * 2.0 } }", 9), &format!("{}/f.json", t.0)]).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        read(c).2
    };
    assert_eq!(kept(&exe), 0);
    assert!(kept(env!("CARGO_BIN_EXE_sangam")) > 0);
}
