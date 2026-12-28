//! One read, many questions. When a second program asks something else about a file, the fields that
//! programs ask for are kept next to each other on disk, one small file for each piece of the source and
//! each field. Whoever gets to a piece first reads it for everyone; the others load the fields.
//!
//! There is no server and nobody waits. Programs that run at the same time start at different pieces, so
//! they meet each other's results half way. Every kept field is named by what it was made from (the
//! bytes of the piece, the field, how it was read), carries a checksum, and appears in one step under its
//! final name. So a missing or damaged one is only a reason to read the source again.

use super::file::{Map, SMALL};
use super::json::{Field, Kind, Schema};
use super::scan::{Plan, Scanner};
use crate::cache::{self, digest, Hash, Stat};
use crate::hir::*;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;

/// Files smaller than this are read again; it's as fast.
const WORTH: usize = 1 << 20;
const MOST: u64 = 2 << 30;

/// One value of a record: a number, a truth value or a string.
#[derive(Clone)]
struct Leaf {
    key: Hash,
    slot: usize,
    ty: Ty,
    /// For a field of the record itself, its number: records may lack it. Values inside an object are
    /// kept as they came out, defaults included, under a name that covers those.
    field: Option<usize>,
    required: bool,
    default: Vec<i64>,
}
/// A field someone asks for, as the list of a file has it.
#[derive(Clone, PartialEq)]
struct Want {
    ty: Ty,
    name: String,
}

pub struct Column {
    slot: usize,
    /// Bytes for each value, 0 for text.
    width: u8,
    /// For floats kept as whole numbers, what to divide by; otherwise 0.
    tens: f64,
    data: *const u8,
    text: *const u8,
    /// One bit for each record that lacks the field, or null, and what to give then.
    gaps: *const u8,
    default: Vec<i64>,
}
pub struct Columns {
    pub rows: usize,
    pub skipped: u64,
    /// Offset of the first skipped line in the piece.
    pub first: usize,
    pub cols: Vec<Column>,
}
unsafe impl Send for Columns {}

/// How to read a piece for everyone: a plan with our fields first, and what to keep.
#[derive(Clone, Copy)]
struct Both {
    plan: &'static Plan,
    keep: &'static [Leaf],
    words: usize,
}
struct List {
    path: PathBuf,
    /// Its size when it was last read.
    seen: AtomicU64,
    /// Somebody asked something else about this file.
    on: AtomicBool,
    both: Mutex<Option<Both>>,
    /// Fields for others, and those that turned out to be something else.
    more: Mutex<(Vec<Want>, Vec<Want>)>,
    /// The ones among them that are kept already were taken out.
    trimmed: AtomicBool,
}
pub struct Share {
    code: u64,
    own: Vec<Leaf>,
    wants: Vec<Want>,
    /// Records that don't fit are skipped, so what counts as a record depends on all fields together.
    alone: bool,
    set: u64,
    lists: Vec<Option<List>>,
    dir: PathBuf,
    pub made: AtomicU64,
    pub used: AtomicU64,
}

fn leaves(s: &[Schema], k: &Kind, slot: usize, out: &mut Vec<(usize, bool)>) -> bool {
    match k {
        Kind::Int | Kind::Float | Kind::Bool => out.push((slot, false)),
        Kind::Str => out.push((slot, true)),
        Kind::Obj(i) => return s[*i].fields.iter().all(|f| leaves(s, &f.kind, slot + f.slot, out)),
        _ => return false,
    }
    true
}
fn shape(s: &[Schema], k: &Kind) -> String {
    match k {
        Kind::Obj(i) => format!("{{{}}}", s[*i].fields.iter().enumerate().map(|(n, f)| format!("{}:{}:{}", f.name, shape(s, &f.kind), s[*i].required >> n & 1)).collect::<Vec<_>>().join(",")),
        k => format!("{:?}", k),
    }
}
fn name(set: u64, w: &Want) -> Hash {
    Hash(set, 1).word(w.ty as u64).bytes(w.name.as_bytes())
}
fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{:02x}", b)).collect()
}

impl Share {
    /// None when this question can't use kept fields.
    pub fn new(code: u64, t: &Types, rec: Ty, plan: &Plan, files: &[(String, Map)], stats: &[Option<Stat>]) -> Option<Share> {
        if files.iter().all(|f| f.1.len < WORTH) || files.len() > 1000 {
            return None;
        }
        let T::Struct(sid) = t.get(rec) else { return None };
        let sd = &t.structs[sid as usize];
        let (mut own, mut wants) = (vec![], vec![]);
        // Another build may read the same bytes in another way.
        let base = Hash(0, 9).word(cache::build_id());
        let (alone, set) = match plan {
            Plan::Json(s, skip) => {
                if s[0].late.iter().any(|l| t.has_container(l.2)) {
                    return None;
                }
                let all = s[0].fields.iter().map(|f| format!("{}:{}", f.name, shape(s, &f.kind))).collect::<Vec<_>>().join(",");
                (*skip, if *skip { base.bytes(b"json").bytes(all.as_bytes()).word(s[0].required).0 } else { base.bytes(b"json").0 })
            }
            Plan::Csv { cols, skip, .. } => {
                let all = cols.iter().map(|c| format!("{}:{}:{}", c.0, c.1, c.3)).collect::<Vec<_>>().join(",");
                (*skip, if *skip { base.bytes(b"csv").bytes(all.as_bytes()).0 } else { base.bytes(b"csv").0 })
            }
            // Lines whose fields don't have the right type are left out, so the types say which lines are kept.
            Plan::Scan(p) => (true, sd.fields.iter().fold(base.bytes(b"scan").bytes(p.source.as_bytes()), |h, f| h.word(f.ty as u64)).0),
            _ => return None,
        };
        let mut slot = 0;
        for (n, f) in sd.fields.iter().enumerate() {
            let lit = f.default.as_ref().map(|d| format!("{:?}", d.k)).unwrap_or_default();
            if matches!(f.ty, INT | FLOAT | BOOL | STR) {
                let d = f.default.as_ref().and_then(super::scan::literal);
                if f.default.is_some() && d.is_none() {
                    return None;
                }
                let w = Want { ty: f.ty, name: f.name.clone() };
                own.push(Leaf { key: name(set, &w), slot, ty: f.ty, field: Some(n), required: d.is_none(), default: d.unwrap_or_default() });
                wants.push(w);
            } else {
                // An object inside the record: each value of it, named by the whole shape.
                let Plan::Json(s, _) = plan else { return None };
                let k = &s[0].fields.iter().find(|x| x.name == f.name)?.kind;
                let mut v = vec![];
                if !leaves(s, k, slot, &mut v) {
                    return None;
                }
                let h = Hash(set, 2).bytes(f.name.as_bytes()).bytes(shape(s, k).as_bytes()).bytes(lit.as_bytes()).word(f.default.is_none() as u64);
                own.extend(v.into_iter().map(|(at, text)| Leaf { key: h.word((at - slot) as u64), slot: at, ty: if text { STR } else { INT }, field: None, required: false, default: vec![] }));
            }
            slot += t.words(f.ty);
        }
        if own.is_empty() || sd.fields.len() > 56 {
            return None;
        }
        let dir = cache::dir()?.join("fields");
        let me = Share { code, own, wants, alone, set, lists: vec![], dir, made: AtomicU64::new(0), used: AtomicU64::new(0) };
        // CSV and logs are read at 5 to 10 GB/s, so keeping their fields only pays for large files.
        // (The tests share small ones.)
        let least = if matches!(plan, Plan::Json(..)) || std::env::var_os("SANGAM_SHARE_ALL").is_some() { WORTH } else { 256 << 20 };
        let lists = files.iter().zip(stats).map(|(f, st)| {
            let st = st.as_ref().filter(|_| f.1.len >= least)?;
            let path = cache::dir()?.join("asked").join(Hash(st.w[0], st.w[1]).bytes(f.0.rsplit('/').next()?.as_bytes()).hex());
            me.ask(&path, matches!(plan, Plan::Csv { .. }));
            Some(List { path, seen: AtomicU64::new(0), on: AtomicBool::new(false), both: Mutex::new(None), more: Default::default(), trimmed: AtomicBool::new(false) })
        }).collect();
        Some(Share { lists, ..me })
    }
    /// Puts this question on the file's list, once.
    fn ask(&self, path: &PathBuf, csv: bool) {
        let old = std::fs::read_to_string(path).unwrap_or_default();
        let me = format!("{:016x}\t", self.code);
        if old.lines().any(|l| l.starts_with(&me)) {
            return;
        }
        let mut s = String::new();
        if self.alone || self.wants.is_empty() {
            s += &format!("{}-\n", me);
        } else {
            for w in &self.wants {
                s += &format!("{}{}\t{}\t{}\n", me, if csv { "csv" } else { "json" }, w.ty, hex(w.name.as_bytes()));
            }
        }
        if old.len() > 1 << 16 {
            let _ = std::fs::remove_file(path);
        }
        if let Some(d) = path.parent() {
            let _ = cache::private_dir(d);
        }
        use std::io::Write;
        // One write, so lines of two programs never mix.
        let _ = std::os::unix::fs::OpenOptionsExt::mode(std::fs::OpenOptions::new().append(true).create(true), 0o600).open(path).and_then(|mut f| f.write_all(s.as_bytes()));
    }
    /// Whether somebody else has asked about one of the files.
    pub fn wanted(&self, plan: &'static Plan, files: &[(String, Map)]) -> bool {
        self.lists.iter().zip(files).any(|(l, f)| {
            let Some(l) = l else { return false };
            self.look(l, plan, &f.1);
            l.on.load(Ordering::Relaxed)
        })
    }
    /// Looks at the list again if it has grown.
    fn look(&self, l: &List, plan: &'static Plan, m: &Map) {
        let n = std::fs::metadata(&l.path).map_or(0, |m| m.len());
        if n == l.seen.swap(n, Ordering::Relaxed) {
            return;
        }
        let s = std::fs::read_to_string(&l.path).unwrap_or_default();
        let me = format!("{:016x}", self.code);
        if !s.lines().any(|x| !x.starts_with(&me)) {
            return;
        }
        let tag = if matches!(plan, Plan::Csv { .. }) { "csv" } else { "json" };
        let unhex = |h: &str| -> Option<Vec<u8>> { (0..h.len() / 2).map(|i| u8::from_str_radix(h.get(2 * i..2 * i + 2)?, 16).ok()).collect() };
        let mut more = l.more.lock().unwrap();
        let mut add = |w: Want| {
            if !more.0.iter().chain(&self.wants).chain(&more.1).any(|x| x.name == w.name) && more.0.len() + self.wants.len() < 56 && !self.has(plan, &w.name) {
                more.0.push(w);
            }
        };
        if !self.alone {
            for x in s.lines() {
                let f: Vec<&str> = x.split('\t').collect();
                let [_, k, ty, nm] = f[..] else { continue };
                if let (true, Ok(ty @ (INT | FLOAT | BOOL | STR)), Some(Ok(name))) = (k == tag, ty.parse::<Ty>(), unhex(nm).map(String::from_utf8)) {
                    add(Want { ty, name });
                }
            }
            // Two questions about a file: there will be more, about fields nobody has named yet.
            guess(plan, m.bytes()).into_iter().for_each(&mut add);
        }
        *l.both.lock().unwrap() = Some(self.join(plan, &more.0));
        l.trimmed.store(false, Ordering::Release);
        l.on.store(true, Ordering::Release);
    }
    fn has(&self, plan: &Plan, n: &str) -> bool {
        match plan {
            Plan::Json(s, _) => s[0].fields.iter().any(|f| f.name == n),
            Plan::Csv { cols, .. } => cols.iter().any(|c| c.0 == n),
            _ => false,
        }
    }
    /// A plan that reads other programs' fields after ours, and takes records that lack some.
    fn join(&self, plan: &'static Plan, more: &[Want]) -> Both {
        let mut keep = self.own.clone();
        let mut leaf = |w: &Want, slot: usize, n: usize| keep.push(Leaf { key: name(self.set, w), slot, ty: w.ty, field: Some(n), required: false, default: vec![] });
        let words = |w: &Want| 1 + (w.ty == STR) as usize;
        let (p, words) = match plan {
            Plan::Json(s, skip) if !self.alone => {
                let mut s = s.clone();
                let r = &mut s[0];
                for l in &self.own {
                    if let Some(n) = l.field {
                        r.required &= !(1 << n);
                    }
                }
                for w in more {
                    leaf(w, r.words, r.fields.len());
                    r.fields.push(Field { name: w.name.clone(), kind: match w.ty { INT => Kind::Int, FLOAT => Kind::Float, BOOL => Kind::Bool, _ => Kind::Str }, slot: r.words });
                    r.words += words(w);
                    r.defaults.resize(r.words, 0);
                }
                let n = r.words;
                (Plan::Json(s, *skip), n)
            }
            Plan::Csv { cols, defaults, skip } if !self.alone => {
                let (mut cols, mut defaults) = (cols.clone(), defaults.clone());
                cols.iter_mut().for_each(|c| c.3 = false);
                for w in more {
                    leaf(w, defaults.len(), cols.len());
                    cols.push((w.name.clone(), w.ty, defaults.len(), false));
                    defaults.resize(defaults.len() + words(w), 0);
                }
                let n = defaults.len();
                (Plan::Csv { cols, defaults, skip: *skip }, n)
            }
            _ => return Both { plan, keep: keep.leak(), words: self.own.iter().map(|l| l.slot + 1 + (l.ty == STR) as usize).max().unwrap() },
        };
        Both { plan: Box::leak(Box::new(p)), keep: keep.leak(), words }
    }

    fn path(&self, piece: Hash, leaf: &Leaf) -> PathBuf {
        self.file(piece, leaf.key)
    }
    fn file(&self, piece: Hash, key: Hash) -> PathBuf {
        let h = piece.word(key.0).word(key.1).hex();
        self.dir.join(&h[..2]).join(&h[2..])
    }
    fn load(&self, piece: Hash) -> Option<Columns> {
        let mut o = Columns { rows: 0, skipped: 0, first: 0, cols: vec![] };
        for (i, l) in self.own.iter().enumerate() {
            let c = self.open(piece, l, l.ty).or_else(|| {
                // Whole numbers in this piece, kept for someone who took the field for an int.
                let w = l.field.filter(|_| l.ty == FLOAT).and_then(|_| self.wants.iter().find(|w| name(self.set, w).0 == l.key.0))?;
                self.open(piece, &Leaf { key: name(self.set, &Want { ty: INT, name: w.name.clone() }), ..l.clone() }, INT)
            })?;
            if i > 0 && c.0 != o.rows {
                return None;
            }
            (o.rows, o.skipped, o.first) = (c.0, c.1, c.2);
            o.cols.push(c.3);
        }
        Some(o)
    }
    fn open(&self, piece: Hash, l: &Leaf, kept: Ty) -> Option<(usize, u64, usize, Column)> {
        let m = Map::raw(&self.path(piece, l).to_string_lossy()).ok()?.0;
        view(m, l, kept)
    }

    /// The fields of one piece of file `f`, from disk, or read now and kept for others. None when nobody
    /// else has asked about the file, or when the piece has an error that only a plain read can report.
    pub unsafe fn piece(&self, f: usize, m: &Map, piece: Hash, plan: &'static Plan, rec: Ty, start: &dyn Fn(&mut Scanner) -> bool, a: &mut super::arena::Arena) -> Option<Columns> {
        let l = self.lists[f].as_ref()?;
        self.look(l, plan, m);
        if !l.on.load(Ordering::Acquire) {
            return None;
        }
        if let Some(c) = self.load(piece) {
            self.used.fetch_add(1, Ordering::Relaxed);
            return Some(c);
        }
        if !l.trimmed.load(Ordering::Acquire) {
            // Fields that an earlier program kept of this piece it kept of the others too.
            let mut more = l.more.lock().unwrap();
            if !l.trimmed.load(Ordering::Acquire) {
                let there = |w: &Want, ty: Ty| self.file(piece, name(self.set, &Want { ty, name: w.name.clone() })).exists();
                more.0.retain(|w| !(there(w, w.ty) || w.ty == INT && there(w, FLOAT) || w.ty == FLOAT && there(w, INT)));
                *l.both.lock().unwrap() = Some(self.join(plan, &more.0));
                l.trimmed.store(true, Ordering::Release);
            }
        }
        for _ in 0..60 {
            let both = (*l.both.lock().unwrap())?;
            match self.read(piece, both.plan, both.keep, both.words, rec, start, a) {
                Ok(c) => return c,
                Err(e) => {
                    // A field that isn't what someone took it for. Numbers with a point come first; then
                    // it is left out.
                    let mut more = l.more.lock().unwrap();
                    let i = more.0.iter().position(|w| e.contains(&format!(".{}`", w.name)) || e.contains(&format!("column `{}`", w.name)))?;
                    if std::ptr::eq(both.keep, l.both.lock().unwrap().unwrap().keep) {
                        let w = more.0.remove(i);
                        if w.ty == INT {
                            more.0.push(Want { ty: FLOAT, ..w });
                        } else {
                            more.1.push(w);
                        }
                        let b = self.join(plan, &more.0);
                        *l.both.lock().unwrap() = Some(b);
                    }
                }
            }
        }
        None
    }
    #[allow(clippy::too_many_arguments)]
    unsafe fn read(&self, piece: Hash, plan: &'static Plan, all: &[Leaf], words: usize, rec: Ty, start: &dyn Fn(&mut Scanner) -> bool, a: &mut super::arena::Arena) -> Result<Option<Columns>, String> {
        match super::simd::level() {
            2 => self.read_2(piece, plan, all, words, rec, start, a),
            1 => self.read_1(piece, plan, all, words, rec, start, a),
            _ => self.read_as::<0>(piece, plan, all, words, rec, start, a),
        }
    }
    #[target_feature(enable = "avx512f,avx512bw,avx512vl,avx2,bmi1,bmi2,popcnt,lzcnt")]
    #[allow(clippy::too_many_arguments)]
    unsafe fn read_2(&self, piece: Hash, plan: &'static Plan, all: &[Leaf], words: usize, rec: Ty, start: &dyn Fn(&mut Scanner) -> bool, a: &mut super::arena::Arena) -> Result<Option<Columns>, String> {
        self.read_as::<2>(piece, plan, all, words, rec, start, a)
    }
    #[target_feature(enable = "avx2,bmi1,bmi2,popcnt,lzcnt")]
    #[allow(clippy::too_many_arguments)]
    unsafe fn read_1(&self, piece: Hash, plan: &'static Plan, all: &[Leaf], words: usize, rec: Ty, start: &dyn Fn(&mut Scanner) -> bool, a: &mut super::arena::Arena) -> Result<Option<Columns>, String> {
        self.read_as::<1>(piece, plan, all, words, rec, start, a)
    }
    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    unsafe fn read_as<const L: u8>(&self, piece: Hash, plan: &'static Plan, all: &[Leaf], words: usize, rec: Ty, start: &dyn Fn(&mut Scanner) -> bool, a: &mut super::arena::Arena) -> Result<Option<Columns>, String> {
        let mut s = Scanner::new(plan, words, rec);
        if !start(&mut s) {
            return Ok(None);
        }
        let from = s.at_byte();
        let mut v: Vec<(Vec<i64>, Vec<u8>, Vec<u32>)> = all.iter().map(|_| Default::default()).collect();
        let mark = a.ptr;
        let mut rows = 0;
        loop {
            match s.next::<L>(a) {
                Ok(true) => {
                    let gone = s.missing();
                    for (l, (n, t, g)) in all.iter().zip(&mut v) {
                        if l.field.is_some_and(|f| gone >> f & 1 != 0) {
                            g.push(rows as u32);
                            n.push(if l.ty == STR { t.len() as i64 } else { 0 });
                            continue;
                        }
                        let w = *s.out.add(l.slot);
                        if l.ty == STR {
                            t.extend_from_slice(std::slice::from_raw_parts(w as *const u8, *s.out.add(l.slot + 1) as usize));
                            n.push(t.len() as i64);
                        } else {
                            n.push(w);
                        }
                    }
                    rows += 1;
                    a.ptr = mark;
                }
                Ok(false) => break,
                Err(e) => {
                    a.ptr = mark;
                    return Err(e.0);
                }
            }
        }
        if v.iter().any(|x| x.1.len() > u32::MAX as usize) {
            return Ok(None);
        }
        let first = if s.skipped > 0 { s.first_skipped as usize - from as usize } else { 0 };
        let mut o = Columns { rows, skipped: s.skipped, first, cols: vec![] };
        let mut ok = true;
        for (i, (l, (n, t, g))) in all.iter().zip(&v).enumerate() {
            let b = pack(rows, s.skipped, first, l.ty, n, t, g);
            keep(&self.path(piece, l), &b);
            if i < self.own.len() && ok {
                // The program's own copy; the one on disk may be deleted at any time.
                let m: &'static mut [u8] = if b.len() <= SMALL { super::file::room(b.len()) } else { vec![0; b.len()].leak() };
                m[..b.len()].copy_from_slice(&b);
                match view(Map { ptr: m.as_ptr(), len: b.len() }, l, l.ty) {
                    Some(c) => o.cols.push(c.3),
                    // A record lacks a field that has no default: the plain read says where.
                    None => ok = false,
                }
            }
        }
        self.made.fetch_add(1, Ordering::Relaxed);
        Ok(ok.then_some(o))
    }
    /// Deletes the oldest when there is too much.
    pub fn done(&self) {
        if self.made.load(Ordering::Relaxed) > 0 {
            cache::trim(&self.dir, MOST);
        }
    }
}

/// Eight words (checksum, rows, skipped lines, width, where the text and the gaps start) and the values.
fn pack(rows: usize, skipped: u64, first: usize, ty: Ty, n: &[i64], t: &[u8], gaps: &[u32]) -> Vec<u8> {
    let text = ty == STR;
    let tens = if ty == FLOAT { decimal(n) } else { None };
    let n = tens.as_ref().map_or(n, |t| &t.1);
    let raw = ty == FLOAT && tens.is_none();
    let (lo, hi) = n.iter().fold((0i64, 0i64), |(a, b), x| (a.min(*x), b.max(*x)));
    let width = if text { 4 } else if raw { 8 } else { [1, 2, 4].into_iter().find(|w| lo >= -1 << (w * 8 - 1) && hi < 1 << (w * 8 - 1)).unwrap_or(8usize) };
    let mut b = vec![0u8; HEAD];
    b.reserve(n.len() * width + t.len() + rows / 8 + 16);
    if text {
        b.extend_from_slice(&0u32.to_le_bytes());
    }
    match width {
        1 => b.extend(n.iter().map(|x| *x as u8)),
        2 => n.iter().for_each(|x| b.extend_from_slice(&(*x as i16).to_le_bytes())),
        4 => n.iter().for_each(|x| b.extend_from_slice(&(*x as u32).to_le_bytes())),
        _ => n.iter().for_each(|x| b.extend_from_slice(&x.to_le_bytes())),
    }
    let at = b.len();
    b.extend_from_slice(t);
    let g = b.len();
    if !gaps.is_empty() {
        b.resize(g + rows / 8 + 1, 0);
        gaps.iter().for_each(|i| b[g + *i as usize / 8] |= 1 << (i % 8));
    }
    for (i, w) in [rows as u64, skipped, first as u64, if text { 0 } else { width as u64 | tens.as_ref().map_or(0, |t| t.0 << 8) }, at as u64, if gaps.is_empty() { 0 } else { g as u64 }].into_iter().enumerate() {
        b[16 + i * 8..24 + i * 8].copy_from_slice(&w.to_le_bytes());
    }
    let h = digest(&b[16..]);
    b[..8].copy_from_slice(&h.0.to_le_bytes());
    b[8..16].copy_from_slice(&h.1.to_le_bytes());
    b
}
/// Floats as whole numbers of tenths, hundredths and so on, and how many digits plus one, when dividing
/// gives back each of them exactly. Most numbers in files are like that.
fn decimal(n: &[i64]) -> Option<(u64, Vec<i64>)> {
    let turn = |x: i64, p: f64| {
        let i = (f64::from_bits(x as u64) * p).round();
        (i.abs() < 1e15 && (i as i64 as f64 / p).to_bits() == x as u64).then_some(i as i64)
    };
    let mut d = 0;
    for x in n.iter().step_by(n.len() / 64 + 1) {
        while turn(*x, TENS[d]).is_none() {
            d += 1;
            if d == TENS.len() {
                return None;
            }
        }
    }
    (d..TENS.len()).find_map(|d| n.iter().map(|x| turn(*x, TENS[d])).collect::<Option<Vec<i64>>>().map(|v| (d as u64 + 1, v)))
}
const TENS: [f64; 7] = [1.0, 10.0, 100.0, 1e3, 1e4, 1e5, 1e6];
const HEAD: usize = 64;
/// Checks a kept field and points into it. None if it is damaged or can't serve `l`.
fn view(m: Map, l: &Leaf, kept: Ty) -> Option<(usize, u64, usize, Column)> {
    let b = m.bytes();
    if b.len() < HEAD {
        return None;
    }
    let w = |i: usize| u64::from_le_bytes(b[i * 8..i * 8 + 8].try_into().unwrap());
    if digest(&b[16..]) != Hash(w(0), w(1)) || w(7) > 0 && l.required {
        return None;
    }
    let rows = w(2) as usize;
    let gaps = if w(7) > 0 { unsafe { m.ptr.add(w(7) as usize) } } else { std::ptr::null() };
    let tens = match (w(5) >> 8) as usize {
        _ if l.ty == FLOAT && kept == INT => 1.0,
        0 => 0.0,
        d => *TENS.get(d - 1)?,
    };
    let c = unsafe { Column { slot: l.slot, width: w(5) as u8, tens, data: m.ptr.add(HEAD), text: m.ptr.add(w(6) as usize), gaps, default: l.default.clone() } };
    if l.ty == FLOAT && kept == INT && c.width == 8 {
        let mut x = 0i64;
        for i in 0..rows {
            unsafe { c.whole(i, &mut x) };
            if x.unsigned_abs() > 1 << 53 {
                return None;
            }
        }
    }
    Some((rows, w(3), w(4) as usize, c))
}
fn keep(p: &PathBuf, b: &[u8]) {
    // Made of a file that was cut in the meantime, perhaps.
    if super::file::cut().is_some() {
        return;
    }
    static N: AtomicU64 = AtomicU64::new(0);
    if p.exists() {
        return;
    }
    let d = p.parent().unwrap();
    let t = d.join(format!(".{}-{}.tmp", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    if cache::private_file(&t, b).is_err() && (cache::private_dir(d).is_err() || cache::private_file(&t, b).is_err()) || std::fs::rename(&t, p).is_err() {
        let _ = std::fs::remove_file(&t);
    }
}

impl Column {
    #[inline(always)]
    unsafe fn value(&self, i: usize, o: *mut i64) {
        self.whole(i, o);
        if self.tens != 0.0 {
            *o = (*o as f64 / self.tens).to_bits() as i64;
        }
    }
    #[inline(always)]
    unsafe fn whole(&self, i: usize, o: *mut i64) {
        match self.width {
            0 => {
                let p = (self.data as *const u32).add(i);
                let (a, b) = (p.read_unaligned() as usize, p.add(1).read_unaligned() as usize);
                *o = self.text.add(a) as i64;
                *o.add(1) = (b - a) as i64;
            }
            1 => *o = *(self.data as *const i8).add(i) as i64,
            2 => *o = (self.data as *const i16).add(i).read_unaligned() as i64,
            4 => *o = (self.data as *const i32).add(i).read_unaligned() as i64,
            _ => *o = (self.data as *const i64).add(i).read_unaligned(),
        }
    }
}
impl Columns {
    /// Puts row `i` where compiled code looks for a record.
    #[inline(always)]
    pub unsafe fn row(&self, i: usize, out: *mut i64) {
        for c in &self.cols {
            let o = out.add(c.slot);
            if !c.gaps.is_null() && *c.gaps.add(i / 8) >> (i % 8) & 1 != 0 {
                std::ptr::copy_nonoverlapping(c.default.as_ptr(), o, c.default.len());
            } else {
                c.value(i, o);
            }
        }
    }
}

/// Fields worth keeping though nobody has asked for them, from records all over the file: the smallest
/// ones, up to about a third of the file's size.
fn guess(plan: &Plan, b: &[u8]) -> Vec<Want> {
    let mut lines: Vec<std::borrow::Cow<str>> = vec![];
    for i in 0..16 {
        let part = &b[b.len() / 16 * i..];
        let part = &part[..part.len().min(1 << 17)];
        // Not the first one of a part, which may have been cut, nor the last.
        let mut l: Vec<_> = part.split(|c| *c == b'\n').take(33).collect();
        l.pop();
        lines.extend(l.into_iter().skip((i > 0) as usize).map(String::from_utf8_lossy));
    }
    // Name, type if it is known, and bytes.
    let mut f: Vec<(String, Option<Ty>, usize)> = vec![];
    let mut see = |n: &str, ty: Option<Ty>, len: usize| {
        let n: String = n.trim().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
        match f.iter_mut().find(|x| x.0 == n) {
            Some(x) => {
                x.2 += len;
                x.1 = match (x.1, ty) {
                    (Some(a), Some(b)) if a == b => Some(a),
                    (Some(INT | FLOAT), Some(INT | FLOAT)) => Some(FLOAT),
                    (Some(_), Some(_)) => Some(STR),
                    (a, b) => a.or(b),
                };
            }
            None => f.push((n, ty, len)),
        }
    };
    let number = |t: &str| if t.parse::<i64>().is_ok() { INT } else if t.parse::<f64>().is_ok() { FLOAT } else { STR };
    match plan {
        Plan::Json(..) => {
            for l in &lines {
                let l = l.trim();
                if l.starts_with('{') && l.ends_with('}') {
                    top(l.as_bytes(), &mut |k, v| {
                        let k = String::from_utf8_lossy(k);
                        match v.first() {
                            Some(b'"') => see(&k, Some(STR), v.len() + 2),
                            Some(b't' | b'f') => see(&k, Some(BOOL), 1),
                            Some(b'0'..=b'9' | b'-') => see(&k, Some(number(&String::from_utf8_lossy(v))), 4),
                            _ => {}
                        }
                    });
                }
            }
        }
        Plan::Csv { .. } if !lines.is_empty() => {
            let head = lines[0].trim_end().trim_start_matches('\u{feff}');
            let sep = [',', '\t', ';', '|'].into_iter().find(|s| super::scan::split_csv(head, *s).len() > 1).unwrap_or(',');
            let names = super::scan::split_csv(head, sep);
            for l in &lines[1..] {
                let v = super::scan::split_csv(l.trim_end(), sep);
                if v.len() == names.len() {
                    for (n, v) in names.iter().zip(&v) {
                        match number(v) {
                            _ if v.is_empty() => see(n, None, 4),
                            STR => see(n, Some(STR), v.len() + 4),
                            t => see(n, Some(t), 4),
                        }
                    }
                }
            }
        }
        _ => {}
    }
    f.sort_by_key(|x| x.2);
    let most = lines.iter().map(|l| l.len()).sum::<usize>() / 3;
    let mut sum = 0;
    f.into_iter().filter_map(|(name, ty, n)| {
        let ty = ty?;
        sum += n;
        (sum <= most).then_some(Want { ty, name })
    }).collect()
}
/// The fields of one JSON object: names and raw values.
pub fn top(b: &[u8], f: &mut impl FnMut(&[u8], &[u8])) {
    let (mut i, mut deep, mut from) = (0, 0, 0);
    let mut key: Option<(usize, usize)> = None;
    while i < b.len() {
        match b[i] {
            b'"' => {
                let s = i + 1;
                i = s;
                while i < b.len() && b[i] != b'"' {
                    i += 1 + (b[i] == b'\\') as usize;
                }
                if deep == 1 && key.is_none() {
                    key = Some((s, i.min(b.len())));
                }
            }
            b'{' | b'[' => deep += 1,
            b':' if deep == 1 && from == 0 => from = i + 1,
            c @ (b'}' | b']' | b',') => {
                if deep == 1 {
                    if let (Some((a, z)), true) = (key.take(), from > 0) {
                        f(&b[a..z], b[from..i].trim_ascii());
                    }
                    from = 0;
                }
                deep -= (c != b',') as i32;
            }
            _ => {}
        }
        i += 1;
    }
}
