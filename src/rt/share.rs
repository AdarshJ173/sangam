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
struct Leaf {
    key: Hash,
    slot: usize,
    text: bool,
}
/// A field someone asks for, as the list of a file has it.
#[derive(Clone, PartialEq)]
struct Want {
    ty: Ty,
    required: bool,
    name: String,
    /// The default: the word, or the text.
    default: Vec<u8>,
}

pub struct Column {
    slot: usize,
    /// Bytes for each value, 0 for text.
    width: u8,
    data: *const u8,
    text: *const u8,
}
pub struct Columns {
    pub rows: usize,
    pub skipped: u64,
    /// Offset of the first skipped line in the piece.
    pub first: usize,
    pub cols: Vec<Column>,
}
unsafe impl Send for Columns {}

#[derive(Clone, Copy)]
struct Both {
    plan: &'static Plan,
    extra: &'static [Leaf],
    words: usize,
}
struct List {
    path: PathBuf,
    /// Its size when it was last read.
    seen: AtomicU64,
    /// Somebody asked something else about this file.
    on: AtomicBool,
    both: Mutex<Option<Both>>,
}
pub struct Share {
    code: u64,
    own: Vec<Leaf>,
    wants: Vec<Want>,
    /// Records that don't fit are skipped, so what counts as a record depends on all fields together.
    alone: bool,
    lists: Vec<Option<List>>,
    /// Reading other programs' fields as well has failed: only our own from here on.
    failed: AtomicBool,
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
fn bytes(t: Ty, w: &[i64]) -> Vec<u8> {
    if t == STR { unsafe { super::value::str_of(w.as_ptr()) }.to_vec() } else { w[0].to_le_bytes().to_vec() }
}
fn name(set: u64, w: &Want) -> Hash {
    Hash(set, 1).word(w.ty as u64).word(w.required as u64).bytes(w.name.as_bytes()).bytes(&w.default)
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
        let base = Hash(0, 9).bytes(env!("CARGO_PKG_VERSION").as_bytes());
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
            Plan::Scan(p) => (true, base.bytes(b"scan").bytes(p.source.as_bytes()).0),
            _ => return None,
        };
        let mut slot = 0;
        for f in &sd.fields {
            let lit = f.default.as_ref().map(|d| format!("{:?}", d.k)).unwrap_or_default();
            if matches!(f.ty, INT | FLOAT | BOOL | STR) {
                let d = f.default.as_ref().and_then(super::scan::literal);
                if f.default.is_some() && d.is_none() {
                    return None;
                }
                let w = Want { ty: f.ty, required: f.default.is_none(), name: f.name.clone(), default: d.map(|d| bytes(f.ty, &d)).unwrap_or_default() };
                own.push(Leaf { key: name(set, &w), slot, text: f.ty == STR });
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
                own.extend(v.into_iter().map(|(at, text)| Leaf { key: h.word((at - slot) as u64), slot: at, text }));
            }
            slot += t.words(f.ty);
        }
        if own.is_empty() {
            return None;
        }
        let dir = cache::dir()?.join("fields");
        let me = Share { code, own, wants, alone, lists: vec![], failed: AtomicBool::new(false), dir, made: AtomicU64::new(0), used: AtomicU64::new(0) };
        let lists = files.iter().zip(stats).map(|(f, st)| {
            let st = st.as_ref().filter(|_| f.1.len >= WORTH)?;
            let path = cache::dir()?.join("asked").join(Hash(st.w[0], st.w[1]).bytes(f.0.rsplit('/').next()?.as_bytes()).hex());
            me.ask(&path, matches!(plan, Plan::Csv { .. }));
            Some(List { path, seen: AtomicU64::new(0), on: AtomicBool::new(false), both: Mutex::new(None) })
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
                s += &format!("{}{}\t{}\t{}\t{}\t{}\n", me, if csv { "csv" } else { "json" }, w.ty, w.required as u8, hex(w.name.as_bytes()), hex(&w.default));
            }
        }
        if old.len() > 1 << 16 {
            let _ = std::fs::remove_file(path);
        }
        if let Some(d) = path.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        use std::io::Write;
        // One write, so lines of two programs never mix.
        let _ = std::fs::OpenOptions::new().append(true).create(true).open(path).and_then(|mut f| f.write_all(s.as_bytes()));
    }
    /// Whether somebody else has asked about one of the files.
    pub fn wanted(&self, plan: &'static Plan) -> bool {
        self.lists.iter().flatten().any(|l| {
            self.look(l, plan);
            l.on.load(Ordering::Relaxed)
        })
    }
    /// Looks at the list again if it has grown.
    fn look(&self, l: &List, plan: &'static Plan) {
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
        let mut more: Vec<Want> = vec![];
        if !self.alone {
            for x in s.lines() {
                let f: Vec<&str> = x.split('\t').collect();
                let [_, k, ty, req, nm, d] = f[..] else { continue };
                let (Ok(ty), Some(Ok(nm)), Some(default)) = (ty.parse::<Ty>(), unhex(nm).map(String::from_utf8), unhex(d)) else { continue };
                if k != tag || !matches!(ty, INT | FLOAT | BOOL | STR) || (ty != STR && !default.is_empty() && default.len() != 8) {
                    continue;
                }
                if !more.iter().any(|w| w.name == nm) && self.taken(plan).iter().all(|n| *n != nm) && more.len() < 24 {
                    more.push(Want { ty, required: req == "1", name: nm, default });
                }
            }
        }
        *l.both.lock().unwrap() = if more.is_empty() { None } else { Some(self.join(plan, &more)) };
        l.on.store(true, Ordering::Release);
    }
    fn taken(&self, plan: &'static Plan) -> Vec<&'static str> {
        match plan {
            Plan::Json(s, _) => s[0].fields.iter().map(|f| f.name.as_str()).collect(),
            Plan::Csv { cols, .. } => cols.iter().map(|c| c.0.as_str()).collect(),
            _ => vec![],
        }
    }
    /// A plan that reads other programs' fields after ours.
    fn join(&self, plan: &'static Plan, more: &[Want]) -> Both {
        let text = |w: &Want| -> Vec<i64> {
            if w.ty == STR {
                let b: &'static [u8] = w.default.clone().leak();
                vec![b.as_ptr() as i64, b.len() as i64]
            } else {
                vec![w.default[..].try_into().map_or(0, i64::from_le_bytes)]
            }
        };
        let mut extra = vec![];
        let set = |csv: bool| Hash(0, 9).bytes(env!("CARGO_PKG_VERSION").as_bytes()).bytes(if csv { b"csv" } else { b"json" }).0;
        let (p, words) = match plan {
            Plan::Json(s, _) => {
                let mut s = s.clone();
                let r = &mut s[0];
                for w in more.iter().take(64usize.saturating_sub(r.fields.len())) {
                    extra.push(Leaf { key: name(set(false), w), slot: r.words, text: w.ty == STR });
                    if w.required {
                        r.required |= 1 << r.fields.len();
                    }
                    r.fields.push(Field { name: w.name.clone(), kind: match w.ty { INT => Kind::Int, FLOAT => Kind::Float, BOOL => Kind::Bool, _ => Kind::Str }, slot: r.words });
                    let d = text(w);
                    r.words += d.len();
                    r.defaults.extend(d);
                }
                let n = r.words;
                (Plan::Json(s, false), n)
            }
            Plan::Csv { cols, defaults, .. } => {
                let (mut cols, mut defaults) = (cols.clone(), defaults.clone());
                for w in more {
                    extra.push(Leaf { key: name(set(true), w), slot: defaults.len(), text: w.ty == STR });
                    cols.push((w.name.clone(), w.ty, defaults.len(), w.required));
                    defaults.extend(text(w));
                }
                let n = defaults.len();
                (Plan::Csv { cols, defaults, skip: false }, n)
            }
            _ => unreachable!(),
        };
        Both { plan: Box::leak(Box::new(p)), extra: extra.leak(), words }
    }

    fn path(&self, piece: Hash, leaf: &Leaf) -> PathBuf {
        let h = piece.word(leaf.key.0).word(leaf.key.1).hex();
        self.dir.join(&h[..2]).join(&h[2..])
    }
    fn load(&self, piece: Hash) -> Option<Columns> {
        let mut o = Columns { rows: 0, skipped: 0, first: 0, cols: vec![] };
        for (i, l) in self.own.iter().enumerate() {
            let m = Map::raw(&self.path(piece, l).to_string_lossy()).ok()?.0;
            let b = m.bytes();
            if b.len() < 56 {
                return None;
            }
            let w = |i: usize| u64::from_le_bytes(b[i * 8..i * 8 + 8].try_into().unwrap());
            if digest(&b[16..]) != Hash(w(0), w(1)) || i > 0 && w(2) != o.rows as u64 {
                return None;
            }
            (o.rows, o.skipped, o.first) = (w(2) as usize, w(3), w(4) as usize);
            o.cols.push(unsafe { Column { slot: l.slot, width: w(5) as u8, data: m.ptr.add(56), text: m.ptr.add(w(6) as usize) } });
        }
        Some(o)
    }

    /// The fields of one piece of file `f`, from disk, or read now and kept for others. None when nobody
    /// else has asked about the file, or when the piece has an error that only a plain read can report.
    pub unsafe fn piece(&self, f: usize, piece: Hash, plan: &'static Plan, rec: Ty, own_words: usize, start: &dyn Fn(&mut Scanner) -> bool, a: &mut super::arena::Arena) -> Option<Columns> {
        let l = self.lists[f].as_ref()?;
        self.look(l, plan);
        if !l.on.load(Ordering::Acquire) {
            return None;
        }
        if let Some(c) = self.load(piece) {
            self.used.fetch_add(1, Ordering::Relaxed);
            return Some(c);
        }
        let both = *l.both.lock().unwrap();
        let both = both.filter(|_| !self.failed.load(Ordering::Relaxed));
        let mut done = None;
        if let Some(b) = both {
            done = self.read(piece, b.plan, b.extra, b.words, rec, start, a);
            if done.is_none() {
                self.failed.store(true, Ordering::Relaxed);
            }
        }
        done.or_else(|| self.read(piece, plan, &[], own_words, rec, start, a))
    }
    #[allow(clippy::too_many_arguments)]
    unsafe fn read(&self, piece: Hash, plan: &'static Plan, extra: &[Leaf], words: usize, rec: Ty, start: &dyn Fn(&mut Scanner) -> bool, a: &mut super::arena::Arena) -> Option<Columns> {
        match super::simd::level() {
            2 => self.read_2(piece, plan, extra, words, rec, start, a),
            1 => self.read_1(piece, plan, extra, words, rec, start, a),
            _ => self.read_as::<0>(piece, plan, extra, words, rec, start, a),
        }
    }
    #[target_feature(enable = "avx512f,avx512bw,avx512vl,avx2,bmi1,bmi2,popcnt,lzcnt")]
    #[allow(clippy::too_many_arguments)]
    unsafe fn read_2(&self, piece: Hash, plan: &'static Plan, extra: &[Leaf], words: usize, rec: Ty, start: &dyn Fn(&mut Scanner) -> bool, a: &mut super::arena::Arena) -> Option<Columns> {
        self.read_as::<2>(piece, plan, extra, words, rec, start, a)
    }
    #[target_feature(enable = "avx2,bmi1,bmi2,popcnt,lzcnt")]
    #[allow(clippy::too_many_arguments)]
    unsafe fn read_1(&self, piece: Hash, plan: &'static Plan, extra: &[Leaf], words: usize, rec: Ty, start: &dyn Fn(&mut Scanner) -> bool, a: &mut super::arena::Arena) -> Option<Columns> {
        self.read_as::<1>(piece, plan, extra, words, rec, start, a)
    }
    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    unsafe fn read_as<const L: u8>(&self, piece: Hash, plan: &'static Plan, extra: &[Leaf], words: usize, rec: Ty, start: &dyn Fn(&mut Scanner) -> bool, a: &mut super::arena::Arena) -> Option<Columns> {
        let mut s = Scanner::new(plan, words, rec);
        if !start(&mut s) {
            return None;
        }
        let from = s.at_byte();
        let all: Vec<&Leaf> = self.own.iter().chain(extra).collect();
        let mut v: Vec<(Vec<i64>, Vec<u8>)> = all.iter().map(|_| Default::default()).collect();
        let mark = a.ptr;
        let mut rows = 0;
        loop {
            match s.next::<L>(a) {
                Ok(true) => {
                    rows += 1;
                    for (l, (n, t)) in all.iter().zip(&mut v) {
                        let w = *s.out.add(l.slot);
                        if l.text {
                            t.extend_from_slice(std::slice::from_raw_parts(w as *const u8, *s.out.add(l.slot + 1) as usize));
                            n.push(t.len() as i64);
                        } else {
                            n.push(w);
                        }
                    }
                    a.ptr = mark;
                }
                Ok(false) => break,
                Err(_) => {
                    a.ptr = mark;
                    return None;
                }
            }
        }
        if v.iter().any(|x| x.1.len() > u32::MAX as usize) {
            return None;
        }
        let first = if s.skipped > 0 { s.first_skipped as usize - from as usize } else { 0 };
        let mut o = Columns { rows, skipped: s.skipped, first, cols: vec![] };
        for (i, (l, (n, t))) in all.iter().zip(&v).enumerate() {
            let b = pack(rows, s.skipped, first, l.text, n, t);
            let p = self.path(piece, l);
            keep(&p, &b);
            if i < self.own.len() {
                let w = |i: usize| u64::from_le_bytes(b[i * 8..i * 8 + 8].try_into().unwrap());
                let (width, text) = (w(5) as u8, w(6) as usize);
                // The program's own copy; the one on disk may be deleted at any time.
                let m: &'static mut [u8] = if b.len() <= SMALL { super::file::room(b.len()) } else { vec![0; b.len()].leak() };
                m[..b.len()].copy_from_slice(&b);
                o.cols.push(Column { slot: l.slot, width, data: m.as_ptr().add(56), text: m.as_ptr().add(text) });
            }
        }
        self.made.fetch_add(1, Ordering::Relaxed);
        Some(o)
    }
    /// Deletes the oldest when there is too much.
    pub fn done(&self) {
        if self.made.load(Ordering::Relaxed) > 0 {
            cache::trim(&self.dir, MOST);
        }
    }
}

/// Seven words (checksum, rows, skipped lines, width, where text starts) and the values.
fn pack(rows: usize, skipped: u64, first: usize, text: bool, n: &[i64], t: &[u8]) -> Vec<u8> {
    let (lo, hi) = n.iter().fold((0i64, 0i64), |(a, b), x| (a.min(*x), b.max(*x)));
    let width = if text { 4 } else { [1, 2, 4].into_iter().find(|w| lo >= -1 << (w * 8 - 1) && hi < 1 << (w * 8 - 1)).unwrap_or(8usize) };
    let mut b = vec![0u8; 56];
    b.reserve(n.len() * width + t.len() + 16);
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
    for (i, w) in [rows as u64, skipped, first as u64, if text { 0 } else { width as u64 }, at as u64].into_iter().enumerate() {
        b[16 + i * 8..24 + i * 8].copy_from_slice(&w.to_le_bytes());
    }
    let h = digest(&b[16..]);
    b[..8].copy_from_slice(&h.0.to_le_bytes());
    b[8..16].copy_from_slice(&h.1.to_le_bytes());
    b
}
fn keep(p: &PathBuf, b: &[u8]) {
    static N: AtomicU64 = AtomicU64::new(0);
    if p.exists() {
        return;
    }
    let d = p.parent().unwrap();
    let t = d.join(format!(".{}-{}.tmp", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    if std::fs::write(&t, b).is_err() && (std::fs::create_dir_all(d).is_err() || std::fs::write(&t, b).is_err()) || std::fs::rename(&t, p).is_err() {
        let _ = std::fs::remove_file(&t);
    }
}

impl Columns {
    /// Puts row `i` where compiled code looks for a record.
    #[inline(always)]
    pub unsafe fn row(&self, i: usize, out: *mut i64) {
        for c in &self.cols {
            let o = out.add(c.slot);
            match c.width {
                0 => {
                    let p = (c.data as *const u32).add(i);
                    let (a, b) = (p.read_unaligned() as usize, p.add(1).read_unaligned() as usize);
                    *o = c.text.add(a) as i64;
                    *o.add(1) = (b - a) as i64;
                }
                1 => *o = *(c.data as *const i8).add(i) as i64,
                2 => *o = (c.data as *const i16).add(i).read_unaligned() as i64,
                4 => *o = (c.data as *const i32).add(i).read_unaligned() as i64,
                _ => *o = (c.data as *const i64).add(i).read_unaligned(),
            }
        }
    }
}
