//! Runs every program under `tests/`: those in `ok` must pass their own tests on 1 thread and on all,
//! and each `//! code line` at the top of those in `err` must be reported, and nothing else.

use std::process::Command;

fn files(d: &str) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(format!("{}/tests/{}", env!("CARGO_MANIFEST_DIR"), d)).unwrap().map(|e| e.unwrap().path().display().to_string()).filter(|p| p.ends_with(".sgm")).collect();
    v.sort();
    assert!(!v.is_empty());
    v
}
fn sangam(a: &[&str]) -> (i32, String, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_sangam")).args(a).output().unwrap();
    (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stdout).into(), String::from_utf8_lossy(&o.stderr).into())
}

#[test]
fn ok() {
    for f in files("ok") {
        for t in ["1", "4"] {
            let (c, o, e) = sangam(&["test", "--threads", t, &f]);
            assert!(c == 0, "{} on {} threads\n{}{}", f, t, o, e);
        }
    }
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
