//! Runs every program under `tests/`: those in `ok` must pass their own tests on 1 thread and on all,
//! and each `//! code line` at the top of those in `err` must be reported, and nothing else.

use std::process::Command;

fn files(d: &str) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(format!("{}/tests/{}", env!("CARGO_MANIFEST_DIR"), d)).unwrap().map(|e| e.unwrap().path().display().to_string()).filter(|p| p.ends_with(".sgm")).collect();
    v.sort();
    assert!(!v.is_empty());
    v
}
/// A path of this process alone, so that several runs of these tests don't meet.
fn tmp(name: &str) -> String {
    let d = format!("/tmp/sangam-{}", std::process::id());
    std::fs::create_dir_all(&d).unwrap();
    format!("{}/{}", d, name)
}
fn sangam(a: &[&str]) -> (i32, String, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_sangam")).args(a).output().unwrap();
    (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stdout).into(), String::from_utf8_lossy(&o.stderr).into())
}

#[test]
fn ok() {
    for (f, t) in [("top.txt", "1\n"), ("a/x.txt", "1\n2\n"), ("a/b/y.txt", "1\n2\n3\n"), ("a/b/z.md", "1\n"), ("a/.hidden/h.txt", "1\n")] {
        let p = format!("{}/{}", tmp("sangam-tree"), f);
        std::fs::create_dir_all(std::path::Path::new(&p).parent().unwrap()).unwrap();
        std::fs::write(p, t).unwrap();
    }
    // Not found by patterns with `**`, or the text would count twice.
    let _ = std::os::unix::fs::symlink("x.txt", tmp("sangam-tree/a/link.txt"));
    for f in files("ok") {
        // What they write goes to a place of this process.
        let src = std::fs::read_to_string(&f).unwrap().replace("/tmp/sangam-", &tmp("sangam-"));
        let f = tmp(std::path::Path::new(&f).file_name().unwrap().to_str().unwrap());
        std::fs::write(&f, src).unwrap();
        if f.contains("script") {
            let (c, o, e) = sangam(&["run", &f]);
            assert!(c == 0, "{}\n{}{}", f, o, e);
        }
        for t in ["1", "4"] {
            let (c, o, e) = sangam(&["test", "--threads", t, &f]);
            assert!(c == 0, "{} on {} threads\n{}{}", f, t, o, e);
        }
        // The same without the wide vector instructions, and with nothing but what every x86-64 has.
        for off in [&["SANGAM_NO_AVX512"][..], &["SANGAM_NO_AVX512", "SANGAM_NO_AVX2"]] {
            let o = Command::new(env!("CARGO_BIN_EXE_sangam")).args(["test", &f]).envs(off.iter().map(|k| (k, "1"))).output().unwrap();
            assert!(o.status.success(), "{} with {:?}\n{}{}", f, off, String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
        }
    }
}

/// A processor that really lacks AVX, BMI and SSE 4 finds instructions that nobody asked about. Needs `qemu-user-static`.
#[test]
fn oldest_processor() {
    let qemu = |cpu: &str, a: &[&str]| Command::new("qemu-x86_64-static").args(["-cpu", cpu, env!("CARGO_BIN_EXE_sangam")]).args(a).output();
    if qemu("kvm64", &["help"]).is_err() {
        return eprintln!("no qemu-x86_64-static here, so this test did nothing");
    }
    let d = format!("{}/sangam-old-cpu-{}", std::env::temp_dir().display(), std::process::id());
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(format!("{}/a.log", d), "10.0.0.7 GET /a/b?c=1 200 0.25 \"some words\"\n".repeat(120_000)).unwrap();
    std::fs::write(format!("{}/a.csv", d), format!("a,b,c\n{}", "1,x,2.5\n22,\"y, z\",-3e2\n".repeat(9_000))).unwrap();
    std::fs::write(format!("{}/a.jsonl", d), "{\"a\":1,\"x\":{\"b\":[1,2,{\"c\":\"}\"}]},\"s\":\"q\\\"\"}\n".repeat(9_000)).unwrap();
    let p = format!("{}/a.sgm", d);
    std::fs::write(&p, r#"struct R { a: int, b: str, c: float }
struct J { a: int, s: str }
fn main(d: str) reads d {
    var h = 1
    var f = 0.5
    for i in 0..9000 {
        let k = i % 61
        h = h ^ (h << k) ^ (i >> (k % 7))
        f = sqrt(abs(f - float(i))) + min(f, 3.5) / 2.25 - max(-f, 1.5) * floor(f) * 0.01 + ceil(f / 3.0) - round(f)
    }
    print(h, f, -f, int(f), f < 2.0, f == f)
    var by: {str: int} = {}
    var n = 0
    flow l in lines(d + "/a.log") {
        n += len(l)
        if l.contains("no such text in any of these lines") { n += 1 }
        for w in l.split(" ") { by[w] += 1 } }
    flow l in scan(d + "/a.log", "{ip} GET {p} {s:int} {t:float} ") {
        by[l.ip] += l.s
        if l.p.matches(r"^/\w+/[a-c]") { n += 1 } }
    var s = 0.0
    for r in csv(d + "/a.csv", R) {
        s += r.c
        by[r.b] += r.a
    }
    flow r in json(d + "/a.jsonl", J) { by[r.s] += r.a }
    var v = [i * 7919 % 100003 for i in 0..50000]
    v.sort()
    print(n, s, by, v[25000])
}
"#).unwrap();
    // Once to read, once more from what the first run has kept.
    let run = |a: &[&str]| Command::new(env!("CARGO_BIN_EXE_sangam")).args(a).env("SANGAM_CACHE", format!("{}/c1", d)).output().unwrap();
    let want = run(&["run", &p, &d]);
    assert!(want.status.success(), "{}", String::from_utf8_lossy(&want.stderr));
    for cpu in ["kvm64", "Nehalem", "SandyBridge", "Haswell"] {
        for _ in 0..2 {
            let got = Command::new("qemu-x86_64-static").args(["-cpu", cpu, env!("CARGO_BIN_EXE_sangam"), "run", &p, &d]).env("SANGAM_CACHE", format!("{}/{}", d, cpu)).output().unwrap();
            assert!(got.status.success() && got.stdout == want.stdout, "{}: {:?}\n{}{}", cpu, got.status, String::from_utf8_lossy(&got.stdout), String::from_utf8_lossy(&got.stderr));
        }
    }
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn err() {
    for f in files("err") {
        let src = std::fs::read_to_string(&f).unwrap();
        let mut want: Vec<(String, usize)> = src.lines().filter_map(|l| l.strip_prefix("//! ")).map(|l| { let mut w = l.split_whitespace(); (w.next().unwrap().into(), w.next().unwrap().parse().unwrap()) }).collect();
        let run = want[0].0.starts_with('R');
        let (c, _, e) = sangam(&["--json", if run { "run" } else { "check" }, &f]);
        assert_eq!(c, if run { 101 } else { 1 }, "{}\n{}", f, e);
        let mut got: Vec<(String, usize)> = e.split("{\"code\":\"").skip(1).map(|p| (p[..4].to_string(), p.split("\"line\":").nth(1).unwrap().split(',').next().unwrap().parse().unwrap())).collect();
        want.sort();
        got.sort();
        assert_eq!(want, got, "{}\n{}", f, e);
    }
}

#[test]
fn declared_directories() {
    let run = |src: &str| sangam(&["-e", src]);
    for ok in ["reads \".\"", "reads \"tests\"", "reads \"./tests/\"", "reads \"tests/ok/*\""] {
        let (c, _, e) = run(&format!("fn main() {} {{ print(read(\"tests/ok/paths.sgm\").len() > 0) }}", ok));
        assert_eq!(c, 0, "{} {}", ok, e);
    }
    for no in ["reads \"test\"", "reads \"tests/err\"", "reads \"tests/ok/p\""] {
        assert_eq!(run(&format!("fn main() {} {{ print(read(\"tests/ok/paths.sgm\")) }}", no)).0, 101, "{}", no);
    }
    assert_eq!(run("fn main() reads \"tests\" { print(read(\"tests/../Cargo.toml\")) }").0, 101);
}

/// Random loops: vector and scalar code must agree. More of them: `python3 tests/fuzz_flows.py 5000`.
#[test]
fn fuzz_flows() {
    fuzz("fuzz_flows.py")
}
/// The same loops turned into Python, which knows nothing of this compiler.
#[test]
fn fuzz_judge() {
    fuzz("fuzz_judge.py")
}
/// Random programs in which lists, maps and records have several names: as in Python, or an error.
#[test]
fn fuzz_names() {
    fuzz("fuzz_names.py")
}
/// Random CSV files, for the indexed and the byte-by-byte reader.
#[test]
fn fuzz_csv() {
    fuzz("fuzz_csv.py")
}
/// Random patterns and lines, for the reader that works on bit masks and the plain one.
#[test]
fn fuzz_scan() {
    fuzz("fuzz_scan.py")
}
/// Different programs over files that change, with stored results and without.
#[test]
fn fuzz_store() {
    fuzz_some("fuzz_store.py", "40")
}
fn fuzz(f: &str) {
    fuzz_some(f, "300")
}
fn fuzz_some(f: &str, count: &str) {
    let f = format!("{}/tests/{}", env!("CARGO_MANIFEST_DIR"), f);
    let Ok(o) = Command::new("python3").args(["-I", &f, count]).env("SANGAM", env!("CARGO_BIN_EXE_sangam")).output() else { return };
    assert!(o.status.success(), "{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
}

#[test]
fn gzip() {
    // `printf 'a 1\nb 2\n' | gzip -n`, twice in one file, as `cat x.gz y.gz` makes.
    let one: &[u8] = &[31, 139, 8, 0, 0, 0, 0, 0, 2, 255, 75, 84, 48, 228, 74, 82, 48, 226, 2, 0, 126, 78, 143, 151, 8, 0, 0, 0];
    let p = &*tmp("gz.log.gz");
    std::fs::write(p, [one, one].concat()).unwrap();
    let src = format!("fn main() reads \"{0}\" {{ var n = 0 flow l in scan(\"{0}\", \"{{}} {{x:int}}\") {{ n += l.x }} print(n, read(\"{0}\").len()) }}", p);
    let (c, o, e) = sangam(&["-e", &src]);
    assert_eq!((c, o.as_str()), (0, "6 16\n"), "{}", e);
    std::fs::write(p, &one[..one.len() - 9]).unwrap();
    let (c, _, e) = sangam(&["-e", &src]);
    assert!(c == 101 && e.contains("cut short"), "{}", e);
}

/// The same without a file, with inner loops, where the number of additions isn't known beforehand.
#[test]
fn shared_results_inside_loops() {
    let p = &*tmp("groups-inner.sgm");
    // `BIG` cancels out in order, but not in another one.
    let src = r#"fn main() {
    var a: {str: int} = {}
    var b: {str: int} = {}
    var c: {int: int} = {}
    var n = 0
    flow i in 0..300000 {
        for j in 0..i % 7 {
            a["k{(i * 31 + j) % 5003}"] += j
            if j == 3 { n += 1 } else { c[i % 11] max= i * j }
        }
        if i % 30000 == 0 { a["big"] += if i / 30000 % 2 == 0 { BIG } else { -BIG } }
    }
    for i in 0..300000 {
        for j in 0..i % 7 { b["k{(i * 31 + j) % 5003}"] += j }
        if i % 30000 == 0 { b["big"] += if i / 30000 % 2 == 0 { BIG } else { -BIG } }
    }
    assert "{a}" == "{b}"
    print(n, c, a["big"], len(a))
}
"#;
    for big in ["7", "9000000000000000000"] {
        std::fs::write(p, src.replace("BIG", big)).unwrap();
        let run = |t: &str| sangam(&["--no-cache", "--threads", t, "run", p]);
        let one = run("1");
        assert_eq!(one.0, 0, "{}", one.2);
        for t in ["2", "3", "4"] {
            assert_eq!(one, run(t), "{} threads", t);
        }
    }
    // Too much in the end, whatever the order.
    std::fs::write(p, "fn main() { var a: {int: int} = {} flow i in 0..100000 { for j in 0..3 { a[i % 3] += 1 << 48 } } print(a) }").unwrap();
    for t in ["1", "4"] {
        let (c, _, e) = sangam(&["--no-cache", "--threads", t, "run", p]);
        assert!(c == 101 && e.contains("R00"), "{} {}", c, e);
    }
    std::fs::remove_file(p).unwrap();
}

/// A thread's chunks share their results where the order of merging can't show. It must not show.
#[test]
fn shared_results() {
    let (d, p) = (&*tmp("groups.txt"), &*tmp("groups.sgm"));
    let mut s = String::new();
    let mut x = 1u64;
    while s.len() < 26 << 20 {
        x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        // Huge numbers that cancel out: added in another order they would overflow.
        let big = if (s.len() >> 22) % 2 == 0 { "4000000000000000000" } else { "-4000000000000000000" };
        let v = if (x >> 40) % 400_000 == 0 { big.to_string() } else { ((x >> 33) % 1000).to_string() };
        s += &format!("k{} {} {}\n", (x >> 20) % 30011, v, (x >> 50) % 97);
    }
    std::fs::write(d, s).unwrap();
    std::fs::write(p, r#"struct S { n: int, hi: int, any: bool = false }
fn main(f: str) reads f {
    var a: {str: S} = {}
    var b: {str: S} = {}
    var c: {int: int} = {}
    var e: {int: int} = {}
    flow r in scan(f, "{k} {v:int} {w:int}") {
        a[r.k].n += r.w
        a[r.k].hi max= r.w
        if r.w % 5 == 0 { a[r.k].any |= r.w > 90 }
        c[r.w * 3] -= r.w
    }
    for r in scan(f, "{k} {v:int} {w:int}") {
        b[r.k].n += r.w
        b[r.k].hi max= r.w
        if r.w % 5 == 0 { b[r.k].any |= r.w > 90 }
        e[r.w * 3] -= r.w
    }
    assert "{a} {c}" == "{b} {e}"
    var g: {str: int} = {}
    flow r in scan(f, "{k} {v:int} {w:int}") { g["all"] += r.v }
    print(g)
}
"#).unwrap();
    let run = |t: &str| sangam(&["--no-cache", "--threads", t, "run", p, d]);
    let one = run("1");
    for t in ["2", "3", "4"] {
        assert_eq!(one, run(t), "{} threads", t);
    }
    assert!(one.0 == 0 || one.2.contains("R002") || one.2.contains("doesn't fit"), "{}", one.2);
    std::fs::remove_file(d).unwrap();
}

/// Patterns over a tree with links, hidden names and enough directories for all threads.
#[test]
fn file_patterns() {
    let d = &*tmp("walk");
    let _ = std::fs::remove_dir_all(d);
    let mut all = vec![];
    for i in 0..60 {
        for s in ["", "/k", "/k/m", "/.h"] {
            let p = format!("{}/d{}{}", d, i, s);
            std::fs::create_dir_all(&p).unwrap();
            for f in ["a.c", "a-b.c", "k.h", ".x"] {
                std::fs::write(format!("{}/{}", p, f), "").unwrap();
                all.push(format!("d{}{}/{}", i, s, f));
            }
        }
        std::os::unix::fs::symlink("..", format!("{}/d{}/up", d, i)).unwrap();
    }
    all.sort();
    let p = &*tmp("walk.sgm");
    std::fs::write(p, "fn main(p: str) reads \"*\" {\n    for f in files(p) { print(f) }\n}\n").unwrap();
    let seen = |f: &&String| !f.contains("/.");
    let check = |pat: &str, want: Vec<&String>| {
        let want: String = want.iter().map(|f| format!("{}/{}\n", d, f)).collect();
        for t in ["1", "4"] {
            assert_eq!(sangam(&["--threads", t, "run", p, &format!("{}/{}", d, pat)]).1, want, "{} on {}", pat, t);
        }
    };
    check("**", all.iter().filter(seen).collect());
    check("**/*.c", all.iter().filter(seen).filter(|f| f.ends_with(".c")).collect());
    check("*/k/*.{h,c}", all.iter().filter(seen).filter(|f| f.matches('/').count() == 2).collect());
    check("d1*/**/m/a*", all.iter().filter(|f| f.starts_with("d1") && f.contains("/m/a")).collect());
    check("**/.x", all.iter().filter(|f| f.ends_with("/.x") && !f.contains(".h/")).collect());
    check("d7/.h/**", all.iter().filter(|f| f.starts_with("d7/.h/") && !f.ends_with(".x")).collect());
    std::fs::remove_dir_all(d).unwrap();
}

/// Past 16 MB of small files, loops that keep no text read each file into the same memory.
/// Text from a file that is stored outside the loop which read it, in every way there is.
#[test]
fn text_outlives_its_file() {
    let d = &*tmp("stays");
    let _ = std::fs::remove_dir_all(d);
    std::fs::create_dir_all(d).unwrap();
    let mut x = 9u64;
    for i in 0..420 {
        let mut s = String::new();
        // One in forty is too big to be read into a buffer.
        for j in 0..if i % 40 == 9 { 12000 } else { 60 + i * 14 } {
            x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            s += &format!("{} w{} file{} {}\n", j, (x >> 40) % 3001, i, "abcdefghijklmnopqrst".split_at((x >> 33) as usize % 20).0);
        }
        std::fs::write(format!("{}/f{:03}.txt", d, i), s).unwrap();
    }
    let p = &*tmp("stays.sgm");
    let body = r#"
struct S { word: str, n: int }
fn find(p: str, what: str) -> str {
    for l in LINES { if l.contains(what) { return l[2..] } }
    return "none"
}
fn into(p: str, mut out: [str], mut last: str, mut seen: {str: int}) {
    for l in LINES {
        let w = l.words()
        if w[0].int() % 37 == 0 { out.push(w[1]) }
        if w[0] == "41" { last = l }
        seen[w[1]] += 1
    }
}
fn work(p: str, other: str) -> str {
    var last = ""
    var both = ""
    var low = "zzz"
    var s = S { word: "", n: 0 }
    var all: [str] = []
    var of: {str: str} = {}
    var count: {str: int} = {}
    var parts: [str] = []
    for l in LINES {
        let w = l.words()
        let n = w[0].int()
        if n % 50 == 7 { both += w[1] }
        if n == 13 { last = l }
        low min= w[1]
        if w[1] > s.word { s.word = w[1] s.n = n }
        if n % 23 == 3 { all.push(l[1..]) of[w[1]] = w[2] }
        count[w[1]] += 1
        if n == 55 { parts = w }
        if n % 1000 == 999 { all[0] = l }
    }
    var out: [str] = []
    var end = ""
    var seen: {str: int} = {}
    into(p, mut out, mut end, mut seen)
    let few = [l for l in LINES if l.contains(" w9")]
    let found = find(p, "w77")
    // Another file where this one was.
    var size = 0
    for l in lines(other) { size += len(l) }
    return "{last} {both} {low} {s} {all} {of} {count.keys().first(9)} {len(count)} {parts} {out} {end} {seen.keys().last()} {found} {few} {size}"
}
"#;
    let main = r#"
fn main(d: str) reads d {
    let ps = files(d + "/f*.txt")
    var a: {str: str} = {}
    var kept: [str] = []
    var n: {str: int} = {}
    var hi = ""
    flow i in 0..len(ps) {
        let p = ps[i]
        a[p] = work(p, ps[(i * 7 + 200) % len(ps)])
        for l in LINES {
            let w = l.words()
            n[w[1]] += 1
            if w[0] == "17" { kept.push(l) }
            hi max= w[1]
        }
    }
    var keys: {str: int} = {}
    var last = ""
    for p in ps {
        for l in LINES { if l.ends_with("rs") { keys[l.words()[1]] += 1 last = l } }
        a[p] += work(p, ps[3])
    }
    print(a, kept, n, hi, keys, last)
}
"#;
    let run = |src: String, t: &str| {
        std::fs::write(p, src).unwrap();
        sangam(&["--no-cache", "--threads", t, "run", p, d])
    };
    // Text of a whole file, which stays.
    let want = run((body.to_string() + main).replace("LINES", "read(p).lines()"), "1");
    assert_eq!(want.0, 0, "{}", want.2);
    for t in ["1", "4"] {
        let got = run((body.to_string() + main).replace("LINES", "lines(p)"), t);
        assert!(got == want, "{} threads: {}", t, got.2);
    }
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn many_files() {
    let d = &*tmp("many");
    let _ = std::fs::remove_dir_all(d);
    std::fs::create_dir_all(d).unwrap();
    let mut x = 7u64;
    for i in 0..700 {
        let mut s = String::from("id,name,n\n");
        // One in fifty is too big to be read into a buffer.
        let rows = if i % 50 == 9 { 14_000 } else { 100 + i * 5 };
        for j in 0..rows {
            x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            s += &format!("{},name{}_{},{}\n", j, i, (x >> 40) % 977, (x >> 33) % 1000);
        }
        std::fs::write(format!("{}/f{:03}.csv", d, i), s).unwrap();
    }
    std::fs::write(format!("{}/z.csv", d), "id,name,n\n1,a,2\n2,b,x\n").unwrap();
    std::fs::write(format!("{}/list.txt", d), (0..700).map(|i| format!("{}/f{:03}.csv\n", d, i)).collect::<String>()).unwrap();
    let p = &*tmp("many.sgm");
    std::fs::write(p, r#"struct R { id: int, name: str, n: int }
fn first(p: str, what: str) -> int {
    var i = 0
    for l in lines(p) {
        if l.contains(what) { return i }
        i += 1
    }
    return -1
}
fn deep(ps: [str], i: int) -> int {
    if i >= len(ps) { return 0 }
    var n = 0
    for l in lines(ps[i]) {
        n += len(l)
        if n > 40 and n < 60 { n += deep(ps, i + 199) }
    }
    return n
}
fn main(d: str) reads d {
    let ps = files(d + "/f*.csv")
    var a: {str: int} = {}
    var early = 0
    var nested = 0
    var longest: [str] = []
    var recursive = 0
    var sum = 0
    flow p in ps {
        var best = ""
        for l in lines(p) {
            if len(l) > len(best) { best = l }
        }
        longest.push(best)
        early += first(p, "_97") + first(p, "nothing like it")
        for r in csv(p, R) {
            sum += r.n
            if r.id > 50 { break }
        }
        for r in csv(p, R) {
            if r.id % 40 == 0 {
                for l in lines(p) {
                    if l.starts_with("{r.id},") { nested += len(l) + r.n }
                    if l.starts_with("90,") { break }
                }
            }
        }
        for r in csv(p, R) { a[r.name[0..5]] += len(r.name) }
    }
    flow i in 0..60 { recursive += deep(ps, i) }
    var ok = true
    for i, p in ps {
        var best = ""
        for l in read(p).lines() {
            if len(l) > len(best) { best = l }
        }
        ok = ok and best == longest[i]
    }
    assert ok
    print("{early} {nested} {recursive} {sum} {a}")
    var n = 0
    for r in csv(d + "/z.csv", R) { n += r.n }
}
"#).unwrap();
    let one = sangam(&["--no-cache", "--threads", "1", "run", p, d]);
    assert!(one.2.contains("z.csv:3:"), "{} {}", one.1, one.2);
    assert_eq!(one, sangam(&["--no-cache", "--threads", "4", "run", p, d]));
    std::fs::remove_dir_all(d).unwrap();
}

/// A mapped file that loses its end while it is read ends the program with an error, whatever it was doing.
#[test]
fn file_gets_shorter() {
    let (log, gate, out) = (tmp("cut.log"), tmp("cut.fifo"), tmp("cut.out"));
    assert!(Command::new("mkfifo").arg(&gate).status().unwrap().success());
    let row = "some words on a line\n";
    // Each program waits for the gate after it has opened the file, and only then reads on.
    for (left, src) in [
        (0, "print(1) var n = 0 for i, l in lines(LOG) { if i == 0 { n += len(read(GATE)) } n += len(l) } print(n)"),
        (row.len() * 1000, "print(1) var n = 0 let t = read(LOG) n += len(read(GATE)) for l in t.lines() { n += len(l) } print(n)"),
        (row.len() * 100_000 + 7, "print(1) var n = 0 let t = read(LOG) n += len(read(GATE)) flow l in lines(LOG) { n += l.words().len() } write(OUT, \"{n}\")"),
        (4096, "print(1) let t = read(LOG) let g = read(GATE) assert t.ends_with(\"line\\n\")"),
    ] {
        std::fs::write(&log, row.repeat(400_000)).unwrap();
        let src = src.replace("LOG", &format!("{:?}", log)).replace("GATE", &format!("{:?}", gate)).replace("OUT", &format!("{:?}", out)).replace(" var ", "\nvar ").replace(" for ", "\nfor ").replace(" flow ", "\nflow ").replace(" print(n)", "\nprint(n)").replace(" let ", "\nlet ").replace(" n += len(read", "\nn += len(read").replace(" write", "\nwrite").replace(" assert", "\nassert");
        let child = Command::new(env!("CARGO_BIN_EXE_sangam")).args(["--no-cache", "-e", &src]).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).spawn().unwrap();
        // Opening the gate waits for the program to be there.
        let mut g = std::fs::OpenOptions::new().write(true).open(&gate).unwrap();
        std::fs::OpenOptions::new().write(true).open(&log).unwrap().set_len(left as u64).unwrap();
        std::io::Write::write_all(&mut g, b"go").unwrap();
        drop(g);
        let o = child.wait_with_output().unwrap();
        let e = String::from_utf8_lossy(&o.stderr);
        assert!(o.status.code() == Some(101) && e.contains("cut.log` became shorter while it was being read"), "{}\n{:?} {}\n{}", src, o.status, e, String::from_utf8_lossy(&o.stdout));
        assert!(!String::from_utf8_lossy(&o.stdout).contains("1\n") || o.stdout == b"1\n");
    }
    assert!(!std::path::Path::new(&out).exists());
}

/// Bytes that aren't valid UTF-8, other encodings and stray white space lose nothing on the way.
#[test]
fn odd_bytes() {
    let d = format!("{}/sangam-odd-{}", std::env::temp_dir().display(), std::process::id());
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let ask = |file: &str, text: &[u8], p: &str| {
        std::fs::write(format!("{}/{}", d, file), text).unwrap();
        let o = std::process::Command::new(env!("CARGO_BIN_EXE_sangam")).args(["--no-cache", "-e", &p.replace("@", &d)]).output().unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        o.stdout
    };
    let log = b"Author: J\xC3\xB6rg <j@x>\nAuthor: J\xF6rg <k@x>\nAuthor: \x80\x80 <l@\xE2\x82>\n";
    for word in ["for", "flow"] {
        let p = format!("var a = {{}}\n{} l in lines(\"@/a.log\") {{ let m = l.captures(r\"^Author: (.*) <(.*)>$\")\nif m {{ a[m[2]] = m[1] }} }}\nfor k, v in a {{ print(k, v) }}", word);
        assert_eq!(ask("a.log", log, &p), b"j@x J\xC3\xB6rg\nk@x J\xF6rg\nl@\xE2\x82 \x80\x80\n");
    }
    assert_eq!(ask("b.log", b"\xFFa\xC3\xB6 z\n", "for l in lines(\"@/b.log\") { print(l.upper(), l.replace_all(\"[^ ]\", \".\"), l.first(3).len()) }"), b"\xFFA\xC3\x96 Z ... . 3\n");
    // An empty or indented first cell belongs to its row.
    let tsv = b"a\tb\tc\n\t1\t2\n x\t\t3\n   \n\t\t\n";
    assert_eq!(ask("c.tsv", tsv, "for r in csv(\"@/c.tsv\", {a, b, c}) { print(\"{r.a}|{r.b}|{r.c}\") }"), b"|1|2\n x||3\n||\n");
    let t = "Name,n\nJ\u{f6}rg,1\n";
    let wide = |b: fn(u16) -> [u8; 2]| [b(0xFEFF).to_vec(), t.encode_utf16().flat_map(b).collect()].concat();
    for (i, b) in [wide(u16::to_le_bytes), wide(u16::to_be_bytes), [b"\xEF\xBB\xBF", t.as_bytes()].concat()].iter().enumerate() {
        let f = format!("e{}.csv", i);
        let p = "for r in csv(\"@/F\", {Name, n: int}) { print(r.Name, r.n) }\nfor l in lines(\"@/F\") { if l.starts_with(\"Name\") { print(l) } }".replace('F', &f);
        assert_eq!(ask(&f, b, &p), "J\u{f6}rg 1\nName,n\n".as_bytes());
    }
    // Lines may end in a carriage return alone, and hidden files are found when asked for.
    assert_eq!(ask("m.csv", b"a,b\r1,x\r2,y\r", "for r in csv(\"@/m.csv\", {a: int, b}): print(r.a, r.b)"), b"1 x\n2 y\n");
    std::fs::create_dir_all(format!("{}/h/.d", d)).unwrap();
    std::fs::write(format!("{}/h/.d/y", d), "").unwrap();
    assert_eq!(ask("h/x", b"", "print(files(\"@/h/**\").len(), files(\"@/h/**\", hidden: true).len(), files(\"@/h/*\", hidden=True).len())"), b"1 2 1\n");
    // A file name can hold any bytes too.
    use std::os::unix::ffi::OsStrExt;
    std::fs::create_dir(format!("{}/n", d)).unwrap();
    std::fs::write(std::path::Path::new(&format!("{}/n", d)).join(std::ffi::OsStr::from_bytes(b"\xF6.txt")), "one\n").unwrap();
    assert_eq!(ask("x", b"", "var n = {}\nflow p in files(\"@/n/*\") { for l in lines(p) { n[l] += p.len() - \"@\".len() } }\nprint(n)\nfor l in lines(\"@/n/*\") { print(l) }"), b"{\"one\":8}\none\n");
    let _ = std::fs::remove_dir_all(&d);
}

/// A misspelled field with a default must not pass in silence; one that is merely rare must.
#[test]
fn misspelled_fields() {
    let d = format!("{}/sangam-miss-{}", std::env::temp_dir().display(), std::process::id());
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(format!("{}/a.jsonl", d), "{\"service\":\"x\",\"in\":{\"deep\":1}}\n".repeat(50) + "{\"service\":\"y\",\"rare\":2}\n").unwrap();
    std::fs::write(format!("{}/a.csv", d), "Unit Price,region\n3,east\n").unwrap();
    let ask = |p: &str| {
        let o = std::process::Command::new(env!("CARGO_BIN_EXE_sangam")).args(["--no-cache", "-e", &p.replace("@", &d)]).output().unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        String::from_utf8(o.stderr).unwrap()
    };
    for word in ["for", "flow"] {
        let e = ask(&format!("var n = 0\n{} r in json(\"@/a.jsonl\", {{servce = \"\", rare = 0}}) {{ n += r.rare }}\nprint(n)", word));
        assert!(e.contains("found no `servce`") && e.contains("did you mean `service`?") && !e.contains("rare"), "{}", e);
        assert_eq!(ask(&format!("var n = 0\n{} r in csv(\"@/a.csv\", {{Unit_Price: int = 0, region = \"\"}}) {{ n += r.Unit_Price }}\nprint(n)", word)), "");
        assert!(ask(&format!("var n = 0\n{} r in csv(\"@/a.csv\", {{price: int = 0}}) {{ n += r.price }}\nprint(n)", word)).contains("it has Unit Price, region"));
    }
    let _ = std::fs::remove_dir_all(&d);
}

/// A program without `main` writes only where its own text says, with any name in the place of a value.
#[test]
fn one_file_per_group() {
    let d = format!("{}/sangam-out-{}", std::env::temp_dir().display(), std::process::id());
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let p = format!("let dir = \"{}\"\nfn save(name: str, n: int) {{ write(\"{}/n_{{name}}.txt\", str(n)) }}\nfor name in [\"a\", \"b\"] {{\n write(\"{{dir}}/{{name}}.csv\", name)\n save(name, 7) }}\nwrite(dir + \"/all.csv\", \"x\")", d, d);
    let (c, _, e) = sangam(&["-e", &p]);
    assert_eq!(c, 0, "{}", e);
    let mut v: Vec<String> = std::fs::read_dir(&d).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
    v.sort();
    assert_eq!(v, ["a.csv", "all.csv", "b.csv", "n_a.txt", "n_b.txt"]);
    // A value can't lead out of there.
    let (c, _, e) = sangam(&["-e", &format!("for name in [\"../x\"] {{ write(\"{}/{{name}}.csv\", name) }}", d)]);
    assert!(c == 101 && e.contains("isn't in the files"), "{}", e);
    let _ = std::fs::remove_dir_all(&d);
}

/// `sangam look` shows what is in a file, and the loop it proposes reads every record of it.
#[test]
fn look() {
    let d = format!("{}/sangam-look-{}", std::env::temp_dir().display(), std::process::id());
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let rows: Vec<String> = (0..40).map(|i| match i % 4 {
        0 => format!(r#"{{"id":{},"user":{{"name":"ann","in":true}},"tags":["a"],"x-y":1.5,"mix":1,"k":{{"a{}":1,"b{}":2}}}}"#, i, i, i),
        1 => format!(r#"{{"id":{},"user":null,"tags":[],"x-y":2,"mix":"q","k":{{"c{}":3}}}}"#, i, i),
        2 => format!(r#"{{"id":{},"tags":["b",null],"x-y":-2e3,"mix":[1],"k":{{"d{}":3}}}}"#, i, i),
        _ => format!(r#"{{"id":{},"user":{{"name":"b\"o","in":false}},"x-y":0,"mix":null,"k":{{}}}}"#, i),
    }).collect();
    let files = [
        ("a.jsonl", rows.join("\n") + "\n", "{id: int, user: {name, in: bool} = {}, tags: [str] = [], x_y: float, mix = \"\", k: {str: int}}"),
        ("a.json", format!("[\n{}\n]\n", rows.join(",\n")), "{id: int, "),
        ("a.csv", "Order ID;who;n;1st\n".to_string() + &"7;\"x;y\";;1\n8;z;2.5;2\n".repeat(20), "{Order_ID: int, who, n = 0.0, _1st: int}"),
    ];
    for (name, text, want) in files {
        let f = format!("{}/{}", d, name);
        std::fs::write(&f, text).unwrap();
        let (c, o, e) = sangam(&["look", &f]);
        assert_eq!(c, 0, "{}", e);
        let line = o.lines().find(|l| l.starts_with("flow r in ")).unwrap();
        assert!(line.contains(want), "{}", o);
        let (c, o, e) = sangam(&["-e", &format!("var n = 0\n{}\nprint(n)", line.replace("{ .. }", "{ n += 1 }"))]);
        assert_eq!((c, o.as_str()), (0, "40\n"), "{}", e);
    }
    std::fs::write(format!("{}/b.log", d), "10:01 start, a\n10:02 stop\n").unwrap();
    let (_, o, _) = sangam(&["look", &format!("{}/b.log", d)]);
    assert!(o.contains("2 lines") && o.contains("10:02 stop"), "{}", o);
    // Most of one object is a list of records: these are looked at, every one, and the loop it prints runs.
    let f = format!("{}/geo.json", d);
    std::fs::write(&f, format!("{{\"type\":\"all\",\"features\":[{}]}}", (0..40).map(|i| if i == 30 { r#"{"id":30,"name":null,"c":[[[2.5]]]}"#.to_string() } else { format!(r#"{{"id":{},"name":"x","c":[[1.5]]}}"#, i) }).collect::<Vec<_>>().join(","))).unwrap();
    let (_, o, e) = sangam(&["look", &f]);
    assert!(o.contains("40 records in its list `features`") && o.contains("null in 1") && o.contains("{features: [{id: int, name = \"\", c: [[str]]}]}"), "{}{}", o, e);
    let line = o.lines().find(|l| l.starts_with("for d in ")).unwrap();
    let (_, o, e) = sangam(&["-e", &format!("var n = 0\n{}\nprint(n)", line.replace("{ .. }", "{ n += r.c[0].len() }"))]);
    assert_eq!(o, "40\n", "{}", e);
    // Rare fields are named, and shown when asked for.
    std::fs::write(format!("{}/d.jsonl", d), (0..3000).map(|i| if i % 500 == 0 { format!("{{\"id\":{},\"in\":{{\"a\":1,\"odd\":{{\"deep\":[{{\"x\":2}}]}}}}}}\n", i) } else { format!("{{\"id\":{},\"in\":{{\"a\":1}}}}\n", i) }).collect::<String>()).unwrap();
    let f = format!("{}/d.jsonl", d);
    let (_, o, e) = sangam(&["look", &f]);
    assert!(o.contains("and in under 1%: odd\n") && o.contains("{id: int, in: {a: int}}"), "{}{}", o, e);
    for field in ["odd", "in.odd", "OD"] {
        let (_, o, e) = sangam(&["look", &f, field]);
        assert!(o.contains("odd: {deep: [{x: int}]}") && !o.contains("id "), "{}{}", o, e);
    }
    let (c, _, e) = sangam(&["look", &f, "nothing"]);
    assert!(c == 101 && e.contains("no field is called `nothing`"), "{}", e);
    // Long text: every line is counted, the shapes come from some of them, and it says so.
    std::fs::write(format!("{}/c.log", d), (0..600_000).map(|i| match i % 3 { 0 => format!("commit {:040x}\n", i * 7919 + 99), 1 => format!("Date: 2026-01-{:02}\n", i % 28 + 1), _ => "\n".into() }).collect::<String>()).unwrap();
    let (_, o, _) = sangam(&["look", &format!("{}/c.log", d)]);
    let end = o.split("The most common shapes of lines, in ").nth(1).unwrap_or_default();
    assert!(o.contains("600000 lines, 200000 blank") && end.contains(" lines taken from all over the file") && end.matches("commit 0").count() == 1 && end.matches("Date: ").count() == 1, "{}", o);
    let _ = std::fs::remove_dir_all(&d);
}

/// The programs in `twins` are Python and Sangam at once.
#[test]
fn twins() {
    if std::process::Command::new("python3").arg("-V").output().is_err() {
        return;
    }
    for e in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/twins")).unwrap() {
        let f = e.unwrap().path();
        let run = |c: &str, a: &[&str]| {
            let o = std::process::Command::new(c).args(a).arg(&f).output().unwrap();
            assert!(o.status.success(), "{} {}\n{}", c, f.display(), String::from_utf8_lossy(&o.stderr));
            String::from_utf8_lossy(&o.stdout).to_string()
        };
        assert_eq!(run(env!("CARGO_BIN_EXE_sangam"), &["--no-cache", "run"]), run("python3", &["-I"]), "{}", f.display());
    }
}

/// A full disk under the output is an error, and a reader that stops early isn't.
#[test]
fn output_that_cannot_be_written() {
    use std::process::{Command, Stdio};
    for n in [3, 300_000] {
        let p = format!("for i in 0..{} {{ print(i) }}", n);
        let run = |out: Stdio| Command::new(env!("CARGO_BIN_EXE_sangam")).args(["-e", &p]).stdout(out).stderr(Stdio::piped()).spawn().unwrap();
        let o = run(std::fs::OpenOptions::new().write(true).open("/dev/full").unwrap().into()).wait_with_output().unwrap();
        assert_eq!(o.status.code(), Some(1), "{} lines", n);
        assert!(String::from_utf8_lossy(&o.stderr).contains("can't write the output"));
        let mut c = run(Stdio::piped());
        drop(c.stdout.take());
        assert!(c.wait().unwrap().success());
    }
    for args in [&["check", "tests/ok/best.sgm"][..], &["test", "tests/ok/best.sgm"], &["help"]] {
        let run = |out: Stdio| Command::new(env!("CARGO_BIN_EXE_sangam")).args(args).stdout(out).stderr(Stdio::piped()).spawn().unwrap();
        let o = run(std::fs::OpenOptions::new().write(true).open("/dev/full").unwrap().into()).wait_with_output().unwrap();
        assert_eq!(o.status.code(), Some(1));
        assert!(String::from_utf8_lossy(&o.stderr).contains("can't write the output"));
        let mut c = run(Stdio::piped());
        drop(c.stdout.take());
        assert!(c.wait().unwrap().success());
    }
}

/// A link inside a declared place doesn't let a program write outside of it, and files that a pattern
/// leaves out for their name are mentioned.
#[test]
fn links_and_hidden() {
    let d = format!("{}/sangam-links-{}", std::env::temp_dir().display(), std::process::id());
    let _ = std::fs::remove_dir_all(&d);
    for s in ["out/deep", "else/.git"] {
        std::fs::create_dir_all(format!("{}/{}", d, s)).unwrap();
    }
    std::fs::write(format!("{}/else/kept", d), "kept").unwrap();
    std::fs::write(format!("{}/else/.x", d), "x").unwrap();
    let link = |to: &str, at: &str| std::os::unix::fs::symlink(format!("{}/{}", d, to), format!("{}/{}", d, at)).unwrap();
    link("else", "out/way");
    link("else/kept", "out/one");
    link("else/new", "out/none");
    link("out", "same");
    let run = |writes: &str, to: &str, how: &str| {
        let p = format!("fn main() writes \"{d}/{writes}\" {{ {how}(\"{d}/{to}\", \"new\") }}", d = d);
        std::fs::write(format!("{}/p.sgm", d), p).unwrap();
        std::process::Command::new(env!("CARGO_BIN_EXE_sangam")).args(["run", &format!("{}/p.sgm", d)]).output().unwrap().status.success()
    };
    for how in ["write", "append"] {
        for w in ["out", "out/*", "out/**"] {
            for to in ["out/one", "out/none", "out/way/kept", "out/way/new"] {
                assert!(!run(w, to, how) || w == "out/*" && to.contains("way"), "{} {} {}", w, to, how);
            }
        }
        assert!(run("out", "out/a", how) && run("out/**", "out/deep/a", how) && run("same", "same/b", how) && run("out/one", "out/one", how));
        assert!(std::fs::read(format!("{}/else/kept", d)).unwrap().ends_with(b"new"));
        std::fs::write(format!("{}/else/kept", d), "kept").unwrap();
    }
    assert!(!std::path::Path::new(&format!("{}/else/new", d)).exists());
    let said = |p: &str| {
        let o = std::process::Command::new(env!("CARGO_BIN_EXE_sangam")).args(["-e", &p.replace('@', &d)]).output().unwrap();
        assert!(o.status.success());
        String::from_utf8_lossy(&o.stderr).to_string()
    };
    assert!(said("print(files(\"@/else/**\"))").contains("leaves out 1 hidden file and 1 hidden folder"));
    assert!(said("for l in lines(\"@/else/*\") { print(l) }").contains("leaves out 1 hidden file;"));
    assert_eq!(said("print(files(\"@/else/**\", hidden: true), files(\"@/else/k*\"))"), "");
    let _ = std::fs::remove_dir_all(&d);
}

/// Names that can't stand in a program as they are, the very name beside one that is written alike, two of
/// the same, and headers that hold more than one kind of separator.
#[test]
fn names_of_columns_and_keys() {
    let d = format!("{}/sangam-names-{}", std::env::temp_dir().display(), std::process::id());
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let ask = |text: &str, ending: &str, p: &str| {
        std::fs::write(format!("{}/f.{}", d, ending), text).unwrap();
        let o = std::process::Command::new(env!("CARGO_BIN_EXE_sangam")).args(["--no-cache", "-e", &p.replace('@', &format!("{}/f.{}", d, ending))]).output().unwrap();
        (o.status.success(), String::from_utf8_lossy(&o.stdout).to_string(), String::from_utf8_lossy(&o.stderr).to_string())
    };
    for word in ["for", "flow"] {
        let csv = |text: &str, fields: &str, show: &str| ask(text, "csv", &if word == "for" { format!("for r in csv(\"@\", {{{}}}) {{ print({}) }}", fields, show) } else { format!("xs = []\nflow r in csv(\"@\", {{{}}}) {{ xs.append(r) }}\nfor r in xs {{ print({}) }}", fields, show) });
        assert_eq!(csv("\"Date/Time\",\"Growth (%)\",2nd,Ort/Straße\n4/1/2014 0:11:00,3.5,x,B\n", "Date_Time, Growth: float, _2nd, Ort_Stra_e", "r.Date_Time, r.Growth, r._2nd, r.Ort_Stra_e").1, "4/1/2014 0:11:00 3.5 x B\n");
        assert_eq!(csv("a b,a_b,a-b\n1,2,3\n", "a_b", "r.a_b").1, "2\n");
        let two = csv("id,v,v\n1,2,3\n", "v", "r.v");
        assert!(!two.0 && two.2.contains("2 columns that fit `v`: `v` (number 2), `v` (number 3)"), "{}", two.2);
        assert!(csv("a b,a-b\n1,2\n", "a_b", "r.a_b").2.contains("`a b` (number 1), `a-b` (number 2)"));
        assert_eq!(csv("id;last, first, middle;v\n1;A, B, C;7\n2;D;8\n", "id, v: int, last_first_middle", "r.id, r.v, r.last_first_middle").1, "1 7 A, B, C\n2 8 D\n");
        assert_eq!(csv("id,\"long\nname\",v\n1,x,7\n", "long_name, v: int", "r.long_name, r.v").1, "x 7\n");
        let js = |text: &str, fields: &str, show: &str| ask(text, "json", &if word == "for" { format!("for r in json(\"@\", {{{}}}) {{ print({}) }}", fields, show) } else { format!("xs = []\nflow r in json(\"@\", {{{}}}) {{ xs.append(r) }}\nfor r in xs {{ print({}) }}", fields, show) });
        let both = "{\"http_method\":\"GET\",\"http.method\":\"POST\"}\n{\"http.method\":\"POST\",\"http_method\":\"GET\"}\n{\"http.method\":\"PUT\"}\n{\"http.method\":\"PUT\",\"http_method\":null}\n";
        let r = js(both, "http_method = \"-\"", "r.http_method");
        assert_eq!((r.1.as_str(), r.2.as_str()), ("GET\nGET\nPUT\n-\n", ""));
        let r = js("{\"a-b\":1,\"a.b\":2}\n", "a_b: int", "r.a_b");
        assert_eq!(r.1, "1\n");
        assert!(r.2.contains("two keys that can be read as `a_b`"));
        assert_eq!(js("{\"Growth (%)\":1.5,\"_id\":7}\n", "Growth: float, id = 0", "r.Growth, r.id").1, "1.5 0\n");
    }
    std::fs::write(format!("{}/f.csv", d), "\"Date/Time\",\"Lat\",Price,Price ($)\n\"4/1/2014 0:11:00\",40.769,1,2\n").unwrap();
    let o = std::process::Command::new(env!("CARGO_BIN_EXE_sangam")).args(["look", &format!("{}/f.csv", d)]).output().unwrap();
    let o = String::from_utf8_lossy(&o.stdout).to_string() + &String::from_utf8_lossy(&o.stderr);
    assert!(o.contains("\"4/1/2014 0:11:00\"") && o.contains("{Date_Time, Lat: float, Price: int}"), "{}", o);
    let _ = std::fs::remove_dir_all(&d);
}
