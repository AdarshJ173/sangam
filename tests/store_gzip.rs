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
