//! Stored results must never change an answer. Each case runs a program with the cache and without
//! it and compares, through edits, appends, truncations and several processes at once.

use std::io::Write;
use std::process::Command;

const PROG: &str = r#"
struct R { k: str, n: int, v: float }
struct S { n: int, hi: int, v: float, names: [str] }
const LIMIT = 90
fn odd(n: int) -> bool { return n % 2 == 1 }
fn main(f: str) reads f {
    var by: {str: S} = {}
    var total = 7
    var sum = 0.1
    var last: {int: str} = {}
    flow r in json(f, R) {
        total += r.n
        sum += r.v
        by[r.k].n += 1
        by[r.k].hi max= r.n
        by[r.k].v += r.v
        if r.n > LIMIT && odd(r.n) && by_len(r.k) > 1 { by[r.k].names.push("{r.k}{r.n}") }
        last[r.n % 5] = r.k
    }
    print("{total} {sum} {last}")
    for k, s in by { print("{k} {s.n} {s.hi} {s.v} {s.names.len()} {s.names.first(3)}") }
}
fn by_len(s: str) -> int { return s.len() }
"#;

struct T {
    dir: String,
    seed: u64,
}
impl T {
    fn new(n: &str) -> T {
        let dir = format!("{}/sangam-cache-{}-{}", std::env::temp_dir().display(), n, std::process::id());
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(format!("{}/p.sgm", dir), PROG).unwrap();
        T { dir, seed: 1 }
    }
    fn rows(&mut self, n: usize) -> String {
        let mut s = String::new();
        for _ in 0..n {
            self.seed = self.seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let x = self.seed >> 33;
            s.push_str(&format!("{{\"k\":\"key{}\",\"n\":{},\"v\":{}.{}}}\n", x % 97, x % 101, x % 13, x % 1000));
        }
        s
    }
    fn data(&self) -> String {
        format!("{}/d.jsonl", self.dir)
    }
    fn run(&self, cached: bool, threads: &str) -> (String, usize) {
        let mut c = Command::new(env!("CARGO_BIN_EXE_sangam"));
        c.env("SANGAM_CACHE", format!("{}/cache", self.dir)).args(["--time", "--threads", threads]);
        if !cached {
            c.arg("--no-cache");
        }
        let o = c.args(["run", &format!("{}/p.sgm", self.dir), &self.data()]).output().unwrap();
        let e = String::from_utf8_lossy(&o.stderr).to_string();
        assert!(o.status.success(), "{}", e);
        (String::from_utf8_lossy(&o.stdout).into(), e.split(" run, ").nth(1).unwrap().split(' ').next().unwrap().parse().unwrap())
    }
    /// The cached answer must equal the plain one; returns how many chunks were reused.
    fn same(&self) -> usize {
        let (a, n) = self.run(true, "4");
        let (b, _) = self.run(false, "2");
        assert_eq!(a, b);
        n
    }
    fn append(&self, s: &str) {
        std::fs::OpenOptions::new().append(true).open(self.data()).unwrap().write_all(s.as_bytes()).unwrap();
    }
}
impl Drop for T {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn edits_and_appends() {
    let mut t = T::new("edit");
    let d = t.rows(500_000);
    std::fs::write(t.data(), &d).unwrap();
    assert_eq!(t.same(), 0);
    let all = t.same();
    assert!(all >= 4, "{}", all);
    // More lines: only the end is new.
    let more = t.rows(10);
    t.append(&more);
    assert_eq!(t.same(), all - 1);
    assert_eq!(t.same(), all);
    // A line without its end, then the rest of it.
    t.append("{\"k\":\"key1\",\"n\":3,\"v\":1.5}");
    assert_eq!(t.same(), all - 1);
    let more = t.rows(400_000);
    t.append(&format!("\n{}", more));
    assert_eq!(t.same(), all - 1);
    // One byte changed in the first chunk, same length: everything runs again.
    let mut b = std::fs::read(t.data()).unwrap();
    let i = b.windows(5).position(|w| w == b"\"n\":5").unwrap() + 4;
    b[i] = b'6';
    std::fs::write(t.data(), &b).unwrap();
    assert_eq!(t.same(), 0);
    // Cut short.
    std::fs::write(t.data(), &b[..b.iter().take(3_000_000).rposition(|c| *c == b'\n').unwrap() + 1]).unwrap();
    assert_eq!(t.same(), 0);
    std::fs::write(t.data(), "").unwrap();
    assert_eq!(t.same(), 0);
}

#[test]
fn code_changes() {
    let mut t = T::new("code");
    let d = t.rows(400_000);
    std::fs::write(t.data(), &d).unwrap();
    assert_eq!(t.same(), 0);
    let p = format!("{}/p.sgm", t.dir);
    let edit = |a: &str, b: &str| { assert!(PROG.contains(a)); std::fs::write(&p, PROG.replace(a, b)).unwrap() };
    // Outside the loop: nothing runs again.
    edit("print(\"{total} ", "// a comment\n    print(\"total {total} ");
    assert!(t.same() > 0);
    edit("var total = 7", "var total = 8");
    assert!(t.same() > 0);
    // Things the loop depends on.
    for (a, b) in [("LIMIT = 90", "LIMIT = 91"), ("n % 2 == 1", "n % 2 == 0"), ("return s.len()", "return s.len() - 3"), ("total += r.n", "total += r.n + 1"), ("n: int, v: float }\nstruct S", "n: int, v: float = 1.0 }\nstruct S")] {
        edit(a, b);
        assert_eq!(t.same(), 0, "{}", b);
    }
}

#[test]
fn many_processes() {
    let mut t = T::new("many");
    let d = t.rows(300_000);
    std::fs::write(t.data(), &d).unwrap();
    let want = t.run(false, "4").0;
    for _ in 0..3 {
        std::thread::scope(|s| {
            for _ in 0..12 {
                s.spawn(|| assert_eq!(t.run(true, "2").0, want));
            }
        });
        // Damage everything that was stored: it must be noticed, not used.
        for d in ["flows", "files"] {
            let mut todo = vec![std::path::PathBuf::from(format!("{}/cache/{}", t.dir, d))];
            while let Some(d) = todo.pop() {
                for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
                    if e.path().is_dir() {
                        todo.push(e.path());
                    } else {
                        assert!(!e.file_name().to_string_lossy().ends_with(".tmp"));
                        let mut b = std::fs::read(e.path()).unwrap();
                        let k = b.len() * 2 / 3;
                        b[k] ^= 1;
                        std::fs::write(e.path(), b).unwrap();
                    }
                }
            }
        }
    }
}

fn ask(dir: &str, cached: bool, p: &str) -> String {
    let mut c = Command::new(env!("CARGO_BIN_EXE_sangam"));
    c.env("SANGAM_CACHE", format!("{}/cache", dir)).env("SANGAM_SHARE_ALL", "1");
    if !cached {
        c.arg("--no-cache");
    }
    let o = c.args(["-e", &p.replace('@', dir)]).output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8_lossy(&o.stdout).into()
}

/// The loop reads the same in both programs, and what it means was said elsewhere.
#[test]
fn a_pattern_from_elsewhere() {
    let t = T::new("pattern");
    std::fs::write(format!("{}/a", t.dir), "ab 12\ncd 3\n".repeat(1000)).unwrap();
    for p in [r"\d+", "[a-z]+", r"\d", "(?i)A"] {
        let p = format!("import re\npat = re.compile(r\"{}\")\nn = {{}}\nflow l in lines(\"@/a\"):\n    for x in pat.findall(l): n[x] += 1\nprint(n)", p);
        assert_eq!(ask(&t.dir, true, &p), ask(&t.dir, false, &p), "{}", p);
    }
    let _ = std::fs::remove_dir_all(&t.dir);
}

/// Two programs cut a file at different places. What one found out about the pieces isn't true for the other.
#[test]
fn pieces_cut_in_two_ways() {
    let t = T::new("cuts");
    let (lines, blocks) = ("n = 0\nflow l in lines(\"@/a\"): n += len(l)\nprint(n)", "n = 0\nflow b in blocks(\"@/a\", \"rec \"): n += b.count(\"y\")\nprint(n)");
    // One block goes over the place where the first piece ends, wherever that is.
    let text = |c: &str| format!("rec 1\n{}rec 2\n{}", format!("  {}\n", "x".repeat(97)).repeat(41_950) + &format!("  {}\n", c.repeat(97)).repeat(30_000), "  z\n".repeat(1000));
    let wait = || std::thread::sleep(std::time::Duration::from_millis(2100));
    for c in ["x", "y", "z"] {
        std::fs::write(format!("{}/a", t.dir), text(c)).unwrap();
        wait();
        for p in [lines, blocks, blocks] {
            assert_eq!(ask(&t.dir, true, p), ask(&t.dir, false, p), "{} {}", c, p);
        }
    }
    let _ = std::fs::remove_dir_all(&t.dir);
}

/// `csv` leaves the header out of what it reads and `lines` doesn't, so what is known about the file from
/// one of them says nothing about the first chunk of the other.
#[test]
fn another_header() {
    let t = T::new("header");
    let f = format!("{}/h.csv", t.dir);
    let rows: String = (0..2_000_000).map(|i| format!("n{},{}\n", i % 5, i)).collect();
    let ask = |q: &str, cached: bool| {
        let mut c = Command::new(env!("CARGO_BIN_EXE_sangam"));
        c.env("SANGAM_CACHE", format!("{}/cache", t.dir)).args(["--threads", "2"]);
        if !cached {
            c.arg("--no-cache");
        }
        let o = c.args(["-e", &q.replace('$', &f)]).output().unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        String::from_utf8_lossy(&o.stdout).to_string()
    };
    // Slow enough to be worth storing.
    let lines = "var n = 0\nflow l in lines(\"$\") { if l.matches(r\"^[A-Z]+,\") { n += 1 } }\nprint(n)";
    for (name, want) in [("amount", "0\n"), ("VOLUME", "1\n")] {
        std::fs::write(&f, format!("{},n\n{}", name, rows)).unwrap();
        // Files that changed a moment ago aren't trusted.
        std::thread::sleep(std::time::Duration::from_millis(2500));
        ask(&format!("var n = 0\nflow r in csv(\"$\", {{{}, n: int}}) {{ n += r.n }}\nprint(n)", name), true);
        assert_eq!(ask(lines, false), want);
        assert_eq!(ask(lines, true), want, "with stored results");
    }
}
