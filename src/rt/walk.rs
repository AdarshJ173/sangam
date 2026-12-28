//! Finds the files behind a pattern. Every directory is read once, with the kernel's own listing call,
//! by whichever thread is free. A directory's entries are sorted where they are read, so the whole
//! list comes out in the order of the full paths without comparing full paths.

use super::ctx::Ctx;
use std::sync::{Condvar, Mutex};

extern "C" {
    fn open(p: *const i8, flags: i32, ...) -> i32;
    fn close(fd: i32) -> i32;
    fn syscall(n: i64, ...) -> i64;
}

/// Paths, one after the other in one block of text.
#[derive(Default)]
pub struct Paths {
    pub text: Vec<u8>,
    pub ends: Vec<usize>,
}
impl Paths {
    pub fn iter(&self) -> impl Iterator<Item = &[u8]> {
        (0..self.ends.len()).map(|i| &self.text[if i == 0 { 0 } else { self.ends[i - 1] }..self.ends[i]])
    }
}

/// A part of the pattern between slashes.
enum Part {
    /// `**`
    Deep,
    /// A plain name.
    Name(String),
    /// Text, `*`, text.
    Star(String, String),
    Glob(String),
}
impl Part {
    fn new(p: &str) -> Part {
        if p == "**" {
            Part::Deep
        } else if !p.contains(['*', '?', '[']) {
            Part::Name(p.into())
        } else if p.matches('*').count() == 1 && !p.contains(['?', '[']) {
            let (a, b) = p.split_once('*').unwrap();
            Part::Star(a.into(), b.into())
        } else {
            Part::Glob(p.into())
        }
    }
    fn fits(&self, n: &[u8]) -> bool {
        let dot = |p: &str| p.starts_with('.') || n[0] != b'.';
        match self {
            Part::Deep => n[0] != b'.',
            Part::Name(p) => p.as_bytes() == n,
            Part::Star(a, b) => dot(a) && n.len() >= a.len() + b.len() && n.starts_with(a.as_bytes()) && n.ends_with(b.as_bytes()),
            Part::Glob(p) => dot(p) && super::glob(p, &String::from_utf8_lossy(n)),
        }
    }
}

/// A place in the pattern, and whether a `**` came before it.
type At = (usize, bool);

/// A directory to read: its path with a slash at the end, the places in the pattern where what it
/// holds may continue, and its number.
struct Dir {
    path: Vec<u8>,
    at: Vec<At>,
    id: usize,
}
/// What a directory held: the names, and for each where it ends and the directory behind it, or 0.
#[derive(Default)]
struct List {
    path: Vec<u8>,
    names: Vec<u8>,
    ents: Vec<(u32, u32, usize)>,
}

struct Work {
    todo: Vec<Dir>,
    busy: usize,
    /// Numbers given out so far.
    dirs: usize,
}

struct Walk {
    pat: Vec<Part>,
    /// A plain name after a `*` leads to a directory without its parent being listed, so the parts of
    /// the result can overlap.
    mixed: std::sync::atomic::AtomicBool,
}

const LINK: u8 = 10;
const DIR: u8 = 4;

impl Walk {
    fn read(&self, d: &Dir, buf: &mut [u64], out: &mut List, new: &mut Vec<Dir>) {
        // The places that a name in this directory can be matched against.
        let mut at: Vec<At> = vec![];
        for (mut i, mut deep) in d.at.iter().copied() {
            loop {
                if !at.contains(&(i, deep)) {
                    match &self.pat[i] {
                        Part::Name(p) if i + 1 < self.pat.len() => {
                            self.mixed.store(true, std::sync::atomic::Ordering::Relaxed);
                            let mut path = d.path.clone();
                            path.extend(p.as_bytes());
                            path.push(b'/');
                            new.push(Dir { path, at: vec![(i + 1, deep)], id: 0 });
                        }
                        _ => at.push((i, deep)),
                    }
                }
                if !matches!(self.pat[i], Part::Deep) || i + 1 == self.pat.len() {
                    break;
                }
                (i, deep) = (i + 1, true);
            }
        }
        if at.is_empty() {
            return;
        }
        let mut z = d.path.clone();
        if z.is_empty() {
            z.push(b'.');
        }
        z.push(0);
        // Read only, a directory, closed when another program starts.
        let fd = unsafe { open(z.as_ptr() as _, 0o2200000) };
        if fd < 0 {
            return;
        }
        loop {
            let n = unsafe { syscall(217, fd as i64, buf.as_mut_ptr(), buf.len() * 8) };
            if n <= 0 {
                break;
            }
            let b = unsafe { std::slice::from_raw_parts(buf.as_ptr() as *const u8, n as usize) };
            let mut o = 0;
            while o < b.len() {
                let e = &b[o..o + u16::from_le_bytes([b[o + 16], b[o + 17]]) as usize];
                o += e.len();
                let name = &e[19..];
                let name = &name[..name.iter().position(|c| *c == 0).unwrap_or(name.len())];
                if name == b"." || name == b".." || name.is_empty() {
                    continue;
                }
                self.entry(d, &at, name, e[18], out, new);
            }
        }
        unsafe { close(fd) };
    }
    fn entry(&self, d: &Dir, at: &[At], name: &[u8], mut kind: u8, out: &mut List, new: &mut Vec<Dir>) {
        let full = || {
            use std::os::unix::ffi::OsStringExt;
            std::path::PathBuf::from(std::ffi::OsString::from_vec([&d.path[..], name].concat()))
        };
        if kind == 0 {
            // Some file systems don't say in the list.
            kind = match full().symlink_metadata() {
                Ok(m) if m.is_dir() => DIR,
                Ok(m) if m.is_symlink() => LINK,
                _ => 8,
            };
        }
        let mut below: Vec<At> = vec![];
        let mut hit = false;
        for (i, deep) in at.iter().copied() {
            let p = &self.pat[i];
            if !p.fits(name) {
                continue;
            }
            let last = i + 1 == self.pat.len();
            if matches!(p, Part::Deep) {
                if kind == DIR {
                    below.push((i, true));
                } else {
                    hit |= last && kind != LINK;
                }
                continue;
            }
            // Links aren't followed below `**`: they can lead in circles, and a file would count twice.
            if deep && kind == LINK {
                continue;
            }
            let dir = kind == DIR || kind == LINK && full().is_dir();
            if dir && !last {
                below.push((i + 1, deep));
            }
            hit |= !dir && last;
        }
        if !hit && below.is_empty() {
            return;
        }
        let a = out.names.len() as u32;
        // The path has to be text.
        match std::str::from_utf8(name) {
            Ok(_) => out.names.extend(name),
            Err(_) => out.names.extend(String::from_utf8_lossy(name).as_bytes()),
        }
        let mut id = 0;
        if !below.is_empty() {
            // Sorted as they stand in the full path.
            out.names.push(b'/');
            id = new.len() + 1;
            new.push(Dir { path: [&d.path[..], &out.names[a as usize..]].concat(), at: below, id });
        }
        out.ents.push((a, out.names.len() as u32, id));
    }

    /// Reads directories until none is left.
    fn work(&self, w: &Mutex<Work>, more: &Condvar, lists: &Mutex<Vec<(usize, List)>>, few: usize) {
        let mut buf = vec![0u64; 16 << 10];
        let mut mine = vec![];
        let mut new = vec![];
        let mut g = w.lock().unwrap();
        loop {
            if few > 0 && g.todo.len() >= few {
                break;
            }
            let Some(d) = g.todo.pop() else {
                if g.busy == 0 {
                    more.notify_all();
                    break;
                }
                g = more.wait(g).unwrap();
                continue;
            };
            g.busy += 1;
            drop(g);
            let mut l = List::default();
            self.read(&d, &mut buf, &mut l, &mut new);
            let names = &l.names;
            l.ents.sort_unstable_by(|a, b| names[a.0 as usize..a.1 as usize].cmp(&names[b.0 as usize..b.1 as usize]));
            g = w.lock().unwrap();
            // Entries know their directories by the place in `new`; now they get real numbers.
            let base = g.dirs;
            g.dirs += new.len();
            for e in l.ents.iter_mut().filter(|e| e.2 > 0) {
                e.2 += base;
            }
            for (i, n) in new.iter_mut().enumerate() {
                n.id = base + 1 + i;
            }
            g.busy -= 1;
            if new.len() > 1 || g.busy == 0 {
                more.notify_all();
            }
            g.todo.append(&mut new);
            l.path = d.path;
            mine.push((d.id, l));
        }
        drop(g);
        lists.lock().unwrap().append(&mut mine);
    }
}

/// The files that fit a pattern, sorted. `*` matches within a name and `**` any directories. Hidden
/// names are skipped unless the pattern spells out the dot.
pub fn find(ctx: Option<&mut Ctx>, path: &str) -> Paths {
    let (root, rel) = match path.strip_prefix('/') { Some(r) => ("/", r), None => ("", path) };
    let mut all = Paths::default();
    let pats = super::braces(rel);
    let mut mixed = pats.len() > 1;
    let mut ctx = ctx.filter(|c| !c.worker);
    for p in pats {
        // Plain names at the front need no reading.
        let mut dir = root.to_string();
        let mut rest = &p[..];
        while let Some((a, b)) = rest.split_once('/') {
            if a.contains(['*', '?', '[']) {
                break;
            }
            dir += a;
            dir += "/";
            rest = b;
        }
        let walk = Walk { pat: rest.split('/').map(Part::new).collect(), mixed: false.into() };
        let w = Mutex::new(Work { todo: vec![Dir { path: dir.into(), at: vec![(0, false)], id: 0 }], busy: 0, dirs: 0 });
        let (more, lists) = (Condvar::new(), Mutex::new(vec![]));
        walk.work(&w, &more, &lists, if ctx.is_some() { 8 } else { 0 });
        if !w.lock().unwrap().todo.is_empty() {
            let c = ctx.as_mut().unwrap();
            super::flow::everywhere(c.shared, c, &|_| walk.work(&w, &more, &lists, 0));
        }
        let n = w.lock().unwrap().dirs;
        let mut by: Vec<List> = vec![];
        by.resize_with(n + 1, List::default);
        for (id, l) in lists.into_inner().unwrap() {
            by[id] = l;
        }
        let total = by.iter().map(|l| l.names.len() + l.path.len() * l.ents.len()).sum();
        all.text.reserve(total);
        all.ends.reserve(by.iter().map(|l| l.ents.len()).sum());
        // Directories reached by a plain name have no entry that leads to them.
        let mut led = vec![false; n + 1];
        by.iter().for_each(|l| l.ents.iter().for_each(|e| led[e.2] = true));
        for start in (0..=n).filter(|i| *i == 0 || !led[*i]) {
            let mut stack = vec![(start, 0)];
            while let Some((l, i)) = stack.last_mut() {
                let list = &by[*l];
                let Some(e) = list.ents.get(*i) else {
                    stack.pop();
                    continue;
                };
                *i += 1;
                if e.2 > 0 {
                    stack.push((e.2, 0));
                } else {
                    all.text.extend(&list.path);
                    all.text.extend(&list.names[e.0 as usize..e.1 as usize]);
                    all.ends.push(all.text.len());
                }
            }
        }
        mixed |= walk.mixed.into_inner();
    }
    if mixed {
        let mut v: Vec<&[u8]> = all.iter().collect();
        v.sort_unstable();
        v.dedup();
        let mut o = Paths::default();
        for p in v {
            o.text.extend(p);
            o.ends.push(o.text.len());
        }
        return o;
    }
    all
}
