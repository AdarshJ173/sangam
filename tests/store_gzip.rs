//! Many gzip files behind one pattern are unpacked by several threads at once, and each text has to be kept
//! under its own file's name.

use std::process::{Command, Stdio};

#[test]
fn many_gzip_files_keep_their_own_text() {
    let dir = std::env::temp_dir().join(format!("sangam-gz-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for k in 0..24 {
        // Numbers that don't pack well, so that every file is large enough to be kept.
        let (mut x, mut s) = (k as u64 + 1, String::new());
        for _ in 0..60_000 {
            x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            s += &format!("f{:02} {:016x}\n", k, x);
        }
        let plain = dir.join(format!("{:02}.log", k));
        std::fs::write(&plain, s).unwrap();
        assert!(Command::new("gzip").arg("-1").arg(&plain).stdin(Stdio::null()).status().unwrap().success());
    }
    // Files that changed a moment ago aren't kept.
    std::thread::sleep(std::time::Duration::from_millis(2500));
    let ask = |i: usize| {
        let p = format!("var n = {{}}\nflow l in lines(\"{}/*.gz\") {{ n[l.first(3)] += 1 + 0 * {} }}\nvar bad = 0\nfor k, v in n {{ if v != 60000 {{ bad += 1 }} }}\nprint(n.len(), bad)", dir.display(), i);
        let o = Command::new(env!("CARGO_BIN_EXE_sangam")).env("SANGAM_CACHE", dir.join("cache")).args(["--threads", "8", "-e", &p]).output().unwrap();
        String::from_utf8_lossy(&o.stdout).to_string()
    };
    let got: Vec<String> = (0..5).map(ask).collect();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(got.iter().all(|x| x == "24 0\n"), "files seen, files with a wrong count: {:?}", got);
}

/// Only the owner may read what is kept, and a kept text that was damaged is made again.
#[test]
fn private_and_whole() {
    use std::os::unix::fs::PermissionsExt;
    let d = format!("{}/sangam-private-{}", std::env::temp_dir().display(), std::process::id());
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let text: String = (0..200_000).map(|i| format!("{{\"n\": {}, \"s\": \"k{}\"}}\n", i, i * 7919 % 1000003)).collect();
    std::fs::write(format!("{}/a.json", d), &text).unwrap();
    assert!(Command::new("gzip").arg("-k").arg(format!("{}/a.json", d)).status().unwrap().success());
    std::thread::sleep(std::time::Duration::from_millis(2500));
    let ask = |k: usize| {
        let p = format!("var n = 0\nvar m = {k}\nflow r in json(\"{d}/a.json.gz\", {{n: int, s}}) {{ n += r.n + r.s.len() * {k} }}\nprint(n + m)", d = d, k = k);
        let go = |args: &[&str]| {
            let o = Command::new(env!("CARGO_BIN_EXE_sangam")).env("SANGAM_CACHE", format!("{}/c", d)).env("SANGAM_SHARE_ALL", "1").args(args).args(["-e", &p]).output().unwrap();
            assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
            o.stdout
        };
        assert_eq!(go(&[]), go(&["--no-cache"]), "{}", k);
    };
    (0..4).for_each(ask);
    let mut kept = 0;
    let mut todo = vec![std::path::PathBuf::from(format!("{}/c", d))];
    while let Some(p) = todo.pop() {
        let m = std::fs::metadata(&p).unwrap();
        assert_eq!(m.permissions().mode() & 0o077, 0, "{}", p.display());
        if m.is_dir() {
            todo.extend(std::fs::read_dir(&p).unwrap().map(|e| e.unwrap().path()));
        } else if p.parent().unwrap().ends_with("unpacked") && m.len() > 0 {
            // One letter of the text changes on the disk.
            let mut b = std::fs::read(&p).unwrap();
            let i = b.len() / 2;
            let i = i + b[i..].iter().position(|c| c.is_ascii_digit()).unwrap();
            b[i] = if b[i] == b'1' { b'2' } else { b'1' };
            std::fs::write(&p, &b).unwrap();
            kept += 1;
        }
    }
    assert_eq!(kept, 1);
    (4..7).for_each(ask);
    let _ = std::fs::remove_dir_all(&d);
}
