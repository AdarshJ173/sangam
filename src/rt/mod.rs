//! What compiled programs call into.

pub mod arena;
pub mod ctx;
pub mod f;
pub mod file;
pub mod flow;
pub mod gzip;
pub mod json;
pub mod pat;
pub mod regex;
pub mod scan;
pub mod share;
pub mod simd;
pub mod sort;
pub mod time;
pub mod value;
pub mod walk;

use crate::hir::{Merge, Ty, Types};
use std::sync::Mutex;

pub struct FlowRt {
    pub entry: usize,
    pub ventry: usize,
    pub accs: Vec<(Ty, Merge)>,
    pub caps: Vec<Ty>,
    pub plan: Option<scan::Plan>,
    pub rec: Ty,
    pub site: i64,
    pub code: u64,
    /// Set when it doesn't matter in which order results are combined.
    pub group: bool,
    /// Can its result be stored, and has it been?
    pub cached: bool,
    pub seen: bool,
    /// It opens files, and what a chunk keeps of them can be copied so that they can be let go.
    pub lets_go: bool,
}
/// One per run; every thread's context points to it.
pub struct Shared {
    pub types: Types,
    pub flows: Vec<FlowRt>,
    /// A file was read and then appended to, so old text may still point into it.
    pub replaced: std::sync::atomic::AtomicBool,
    /// Every inner loop over records: how to read them, their type, and whether nothing keeps their text.
    pub srcs: Vec<(scan::Plan, Ty, u8)>,
    pub sorts: Vec<Vec<Ty>>,
    pub enter: usize,
    pub unwind: u64,
    pub threads: usize,
    pub stack: u64,
    pub files: Mutex<std::collections::HashMap<String, (file::Map, Option<crate::cache::Stat>)>>,
    pub cache: bool,
    /// Chunks whose results were stored, and chunks that ran.
    pub reused: std::sync::atomic::AtomicUsize,
    pub ran: std::sync::atomic::AtomicUsize,
    /// Chunks that the vector version finished.
    /// Pieces whose fields came from what another program kept.
    pub shared_used: std::sync::atomic::AtomicUsize,
    pub wide: std::sync::atomic::AtomicUsize,
    pub access: std::sync::RwLock<Access>,
    /// Bytes of small files that are kept in memory, and whether anything but a plain file was read.
    pub held: std::sync::atomic::AtomicUsize,
    pub odd: std::sync::atomic::AtomicBool,
    /// Loops whose missing fields were mentioned.
    pub told: Mutex<std::collections::HashSet<usize>>,
}
unsafe impl Sync for Shared {}
unsafe impl Send for Shared {}

/// The files a program said it would touch.
#[derive(Default)]
pub struct Access {
    pub reads: Vec<String>,
    pub writes: Vec<String>,
}
impl Access {
    /// A link inside a declared place can lead out of it, so writing also looks at where the file really is.
    pub fn may_write(&self, path: &str) -> Result<(), String> {
        self.check(path, true)?;
        if self.writes.iter().any(|p| p == "*" || p == path) {
            return Ok(());
        }
        let real = |p: &str| std::fs::canonicalize(if p.is_empty() { ".".into() } else { file::os(p) }).ok();
        let (dir, name) = path.rsplit_once('/').map(|(d, n)| (if d.is_empty() { "/" } else { d }, n)).unwrap_or(("", path));
        let at = match (real(path), real(dir)) {
            (Some(p), _) => p,
            // A link to a file that isn't there yet: writing would make it.
            (None, _) if std::fs::symlink_metadata(file::os(path)).is_ok() => return Err(format!("`{}` is a link that leads nowhere", path)),
            (None, Some(d)) => d.join(name),
            // No such directory, which writing will say.
            _ => return Ok(()),
        };
        let within = self.writes.iter().flat_map(|p| braces(p)).any(|p| {
            let base = match p.find(['*', '?', '[']) {
                Some(i) => p[..i].rsplit_once('/').map(|(d, _)| if d.is_empty() { "/" } else { d }).unwrap_or(""),
                None => &p,
            };
            real(base).is_some_and(|b| at.starts_with(b))
        });
        if within { Ok(()) } else { Err(format!("`{}` is reached through a link that leads out of what `main` declares: writes {}", path, self.writes.join(", "))) }
    }
    pub fn check(&self, path: &str, write: bool) -> Result<(), String> {
        let list = if write { &self.writes } else { &self.reads };
        // The common case first: something below a declared directory.
        if list.iter().any(|p| !p.is_empty() && !p.contains("..") && path.strip_prefix(p.trim_end_matches('/')).is_some_and(|r| r.starts_with('/'))) && !path.contains("/..") {
            return Ok(());
        }
        let norm = |s: &str| s.strip_prefix("./").unwrap_or(s).to_string();
        // `..` could step out of a directory that a pattern allows, so it may only come first, and as
        // often as in what was declared.
        fn ups(mut p: &str) -> (usize, &str) {
            let mut n = 0;
            loop {
                p = p.trim_start_matches("./");
                match p.strip_prefix("..") {
                    Some(r) if r.is_empty() || r.starts_with('/') => (n, p) = (n + 1, r.trim_start_matches('/')),
                    _ => return (n, p),
                }
            }
        }
        let (up, rest) = ups(path);
        let dots = |p: &str| ups(p).0 != up || rest.split('/').any(|x| x == "..");
        let inside = |p: &str| {
            // A declared directory covers what is in it.
            let p = p.trim_end_matches('/');
            p.is_empty() && path.starts_with('/') || up > 0 && ups(p) == (up, "") || p == "." && !path.starts_with('/') || norm(path).strip_prefix(&norm(p)).is_some_and(|r| r.starts_with('/'))
        };
        if list.iter().any(|p| p == "*" || norm(p) == norm(path) || !dots(p) && (glob(&norm(p), &norm(path)) || inside(p))) {
            return Ok(());
        }
        let w = if write { "writes" } else { "reads" };
        Err(format!("`{}` isn't in the files that `main` declares: {}", path, if list.is_empty() { format!("it has no `{}`", w) } else { format!("{} {}", w, list.join(", ")) }))
    }
}
/// The patterns that `a.{rs,toml}` stands for.
pub fn braces(p: &str) -> Vec<String> {
    if let (Some(a), Some(b)) = (p.find('{'), p.find('}')) {
        if a < b && p[a..b].contains(',') {
            return p[a + 1..b].split(',').flat_map(|x| braces(&format!("{}{}{}", &p[..a], x, &p[b + 1..]))).collect();
        }
    }
    vec![p.to_string()]
}
/// `*` matches any run of characters, `?` one, `[a-z]` and `[!a-z]` one of a set.
pub fn glob(p: &str, s: &str) -> bool {
    if p.contains('{') && s != p {
        let b = braces(p);
        if b.len() > 1 {
            return b.iter().any(|p| glob(p, s));
        }
    }
    let (p, s): (Vec<char>, Vec<char>) = (p.chars().collect(), s.chars().collect());
    // How much of the pattern one character uses, if it matches.
    let one = |i: usize, c: char| -> Option<usize> {
        match p.get(i)? {
            '?' => Some(1),
            '[' => {
                let e = p[i + 1..].iter().skip(1).position(|c| *c == ']')? + i + 2;
                let not = matches!(p[i + 1], '!' | '^');
                let set = &p[i + 1 + not as usize..e];
                let mut k = 0;
                let mut hit = false;
                while k < set.len() {
                    if k + 2 < set.len() && set[k + 1] == '-' {
                        hit |= set[k] <= c && c <= set[k + 2];
                        k += 3;
                    } else {
                        hit |= set[k] == c;
                        k += 1;
                    }
                }
                (hit != not).then_some(e + 1 - i)
            }
            x => (*x == c).then_some(1),
        }
    };
    let (mut i, mut j, mut star, mut m) = (0, 0, usize::MAX, 0);
    while j < s.len() {
        if i < p.len() && p[i] == '*' {
            star = i;
            m = j;
            i += 1;
        } else if let Some(n) = one(i, s[j]) {
            i += n;
            j += 1;
        } else if star != usize::MAX {
            i = star + 1;
            m += 1;
            j = m;
        } else {
            return false;
        }
    }
    p[i..].iter().all(|c| *c == '*')
}
pub fn io_text(e: &std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::NotFound if e.raw_os_error().is_some() => "no such file".into(),
        std::io::ErrorKind::PermissionDenied => "permission denied".into(),
        _ if e.to_string() == "no file matches" => "no file matches".into(),
        _ => e.to_string(),
    }
}
