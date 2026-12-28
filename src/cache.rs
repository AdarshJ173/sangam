//! Results that outlive a run.
//!
//! A flow's result depends on its code, the values it reads from outside, and its input. The three
//! hashes together name a file under the cache directory. For file input the result so far is stored
//! twice: after the last chunk, and after the last chunk that ends on the fixed grid, so that a file
//! that has only grown continues from there. See `docs/CACHE.md`.

use crate::diag::Span;
use crate::hir::*;
use crate::lex::{lex, Tok};
use crate::rt::arena::Arena;
use crate::rt::value::*;
use std::collections::HashSet;
use std::path::PathBuf;

/// Flows quicker than this aren't worth a file.
pub fn worth() -> std::time::Duration {
    // (The tests store everything.)
    std::time::Duration::from_millis(if std::env::var_os("SANGAM_SHARE_ALL").is_some() { 0 } else { 15 })
}
/// Bigger results aren't stored.
const MAX_STATE: usize = 64 << 20;
/// Oldest files go once the directory is larger than this.
const MAX_TOTAL: u64 = 1 << 30;

/// 128 bits, two independently mixed halves.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Hash(pub u64, pub u64);
impl Hash {
    pub fn word(self, w: u64) -> Hash {
        Hash(mix(self.0 ^ w, 0xa0761d6478bd642f), mix(self.1.rotate_left(23) ^ w, 0x8ebc6af09c88c6e3).wrapping_add(w))
    }
    pub fn bytes(self, b: &[u8]) -> Hash {
        let h = digest(b);
        self.word(b.len() as u64).word(h.0).word(h.1)
    }
    pub fn hex(self) -> String {
        format!("{:016x}{:016x}", self.0, self.1)
    }
}

/// Hash of a block of bytes, 64 at a time.
pub fn digest(b: &[u8]) -> Hash {
    #[target_feature(enable = "avx2")]
    unsafe fn go(b: &[u8]) -> Hash {
        use std::arch::x86_64::*;
        let k = _mm256_set_epi64x(0x1f67b3b7a4a44072u64 as i64, 0x78e5c0cc4ee679cbu64 as i64, 0x2172ffcc7dd05a82u64 as i64, 0x8e2443f7744608b8u64 as i64);
        let k2 = _mm256_set_epi64x(0x4c263a81e69035e0u64 as i64, 0xcb00c391bb52283cu64 as i64, 0xa32e531b8b65d088u64 as i64, 0x4ef90da297486471u64 as i64);
        let (mut x, mut y) = (k2, k);
        let step = |s: __m256i, d: __m256i, k: __m256i| {
            // Multiply the halves of each word, and add the neighbour word so that a zero can't hide it.
            let t = _mm256_xor_si256(d, k);
            let m = _mm256_mul_epu32(t, _mm256_srli_epi64(t, 32));
            let r = _mm256_add_epi64(_mm256_add_epi64(s, m), _mm256_shuffle_epi32(d, 0x4e));
            _mm256_xor_si256(r, _mm256_srli_epi64(r, 47))
        };
        let mut i = 0;
        let n = b.len();
        let p = b.as_ptr();
        let mut round = 0u64;
        while i + 64 <= n {
            // The keys change with the position, so equal blocks can't trade places unnoticed.
            let r = _mm256_set1_epi64x(mix(round, 0x9e3779b97f4a7c15) as i64);
            let end = (i + 4096).min(n);
            let (ka, kb) = (_mm256_xor_si256(k, r), _mm256_add_epi64(k2, r));
            while i + 64 <= end {
                x = step(_mm256_add_epi64(_mm256_slli_epi64(x, 5), _mm256_srli_epi64(x, 59)), _mm256_loadu_si256(p.add(i) as _), ka);
                y = step(_mm256_add_epi64(_mm256_slli_epi64(y, 5), _mm256_srli_epi64(y, 59)), _mm256_loadu_si256(p.add(i + 32) as _), kb);
                i += 64;
            }
            round += 1;
        }
        let mut w = [0u64; 8];
        _mm256_storeu_si256(w.as_mut_ptr() as _, x);
        _mm256_storeu_si256(w.as_mut_ptr().add(4) as _, y);
        let mut h = Hash(n as u64, !(n as u64));
        for v in w {
            h = h.word(v);
        }
        let mut c = [0u8; 8];
        for t in b[i..].chunks(8) {
            c = [0; 8];
            c[..t.len()].copy_from_slice(t);
            h = h.word(u64::from_le_bytes(c));
        }
        let _ = c;
        h.word(1)
    }
    if crate::rt::simd::level() > 0 {
        return unsafe { go(b) };
    }
    plain(b)
}
/// The same as `digest`, for processors without AVX2.
fn plain(b: &[u8]) -> Hash {
    const K: [u64; 4] = [0x8e2443f7744608b8, 0x2172ffcc7dd05a82, 0x78e5c0cc4ee679cb, 0x1f67b3b7a4a44072];
    const K2: [u64; 4] = [0x4ef90da297486471, 0xa32e531b8b65d088, 0xcb00c391bb52283c, 0x4c263a81e69035e0];
    let step = |s: &mut [u64; 4], d: &[u8], k: [u64; 4]| {
        let d: [u64; 4] = std::array::from_fn(|i| u64::from_le_bytes(d[i * 8..i * 8 + 8].try_into().unwrap()));
        for i in 0..4 {
            let t = d[i] ^ k[i];
            let r = s[i].rotate_left(5).wrapping_add((t & 0xffff_ffff) * (t >> 32)).wrapping_add(d[i ^ 1]);
            s[i] = r ^ r >> 47;
        }
    };
    let (mut x, mut y) = (K2, K);
    for (round, part) in b.chunks(4096).enumerate() {
        let r = mix(round as u64, 0x9e3779b97f4a7c15);
        let (ka, kb) = (K.map(|k| k ^ r), K2.map(|k| k.wrapping_add(r)));
        for c in part.chunks_exact(64) {
            step(&mut x, &c[..32], ka);
            step(&mut y, &c[32..], kb);
        }
    }
    let mut h = Hash(b.len() as u64, !(b.len() as u64));
    for v in x.into_iter().chain(y) {
        h = h.word(v);
    }
    for t in b[b.len() / 64 * 64..].chunks(8) {
        let mut c = [0u8; 8];
        c[..t.len()].copy_from_slice(t);
        h = h.word(u64::from_le_bytes(c));
    }
    h.word(1)
}
#[test]
fn digests_agree() {
    let b: Vec<u8> = (0..20_000u64).map(|i| (mix(i, 0x9e3779b97f4a7c15) >> 9) as u8).collect();
    for n in (0..300).chain(4000..4200).chain([8191, 8192, 8193, 20_000]) {
        let (a, p) = (digest(&b[..n]), plain(&b[..n]));
        assert_eq!((a.0, a.1), (p.0, p.1), "{} bytes", n);
    }
}

/// The code a flow's result depends on: its own text and that of every function it can reach, all
/// constants and structs, without comments or layout, and the types around it.
pub fn code_hash(h: &Hir, f: &Flow, vars: &[Var], sp: Span, src: &str) -> u64 {
    let mut out = Hash(1, 2).word(build_id());
    let mut words: HashSet<String> = HashSet::new();
    let mut todo = vec![sp];
    let mut seen = vec![false; h.fns.len()];
    let text = |sp: Span, out: &mut Hash, words: &mut HashSet<String>| {
        for t in lex(src, sp.lo as usize, sp.hi as usize).unwrap_or_default() {
            if matches!(t.tok, Tok::Newline | Tok::Eof) {
                continue;
            }
            let s = &src[t.span.lo as usize..t.span.hi as usize];
            *out = out.bytes(s.as_bytes());
            for w in s.split(|c: char| !(c.is_alphanumeric() || c == '_')) {
                words.insert(w.to_string());
            }
        }
    };
    for sp in &h.decls {
        text(*sp, &mut out, &mut words);
    }
    // What the text leaves open, such as a pattern that `p = re.compile(..)` names somewhere else: which
    // values and built-in functions came out of it.
    let made = |b: &[HS], out: &mut Hash| {
        crate::lower::deep(b, &mut |_| {}, &mut |e| match &e.k {
            HK::Str(_) | HK::Int(_) | HK::Float(_) | HK::Bool(_) => *out = out.bytes(format!("{:?}", e.k).as_bytes()),
            HK::B(b, _) => *out = out.bytes(format!("{:?}", b).as_bytes()),
            _ => {}
        })
    };
    made(&f.body, &mut out);
    while let Some(sp) = todo.pop() {
        text(sp, &mut out, &mut words);
        for (i, g) in h.fns.iter().enumerate() {
            if !seen[i] && g.test.is_none() && words.contains(&g.name) {
                seen[i] = true;
                todo.push(g.whole);
                made(&g.body, &mut out);
            }
        }
    }
    for v in f.caps.iter().chain(f.accs.iter().map(|a| &a.0)) {
        let v = &vars[*v as usize];
        out = out.bytes(v.name.as_bytes()).bytes(h.types.name(v.ty).as_bytes());
    }
    for (_, m) in &f.accs {
        out = out.bytes(format!("{:?}", m).as_bytes());
    }
    out.0
}
/// Another build of the compiler may compute something else.
pub fn build_id() -> u64 {
    use std::os::unix::fs::MetadataExt;
    std::env::current_exe().and_then(std::fs::metadata).map(|m| mix(m.size() ^ 77, m.mtime_nsec() as u64 ^ (m.mtime() as u64) << 20)).unwrap_or(0)
}

pub fn dir() -> Option<PathBuf> {
    let get = |k| std::env::var_os(k).filter(|v| !v.is_empty());
    let base = get("SANGAM_CACHE").map(PathBuf::from).or_else(|| get("XDG_CACHE_HOME").map(|d| PathBuf::from(d).join("sangam"))).or_else(|| get("HOME").map(|d| PathBuf::from(d).join(".cache/sangam")))?;
    Some(base)
}

/// What is kept says as much as the files it comes from, so only its owner may read it.
pub fn private_dir(d: &std::path::Path) -> std::io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(d)?;
    // Older versions left it open to others.
    let m = std::fs::metadata(d)?.permissions();
    if m.mode() & 0o077 != 0 {
        std::fs::set_permissions(d, PermissionsExt::from_mode(0o700))?;
    }
    Ok(())
}
pub fn private_file(p: &std::path::Path, parts: &[&[u8]]) -> std::io::Result<()> {
    use std::{io::Write, os::unix::fs::OpenOptionsExt};
    std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(p).and_then(|mut f| parts.iter().try_for_each(|b| f.write_all(b)))
}
fn write(p: PathBuf, b: &[u8]) {
    write_parts(p, &[b])
}
fn write_parts(p: PathBuf, parts: &[&[u8]]) {
    // Made of a file that was cut in the meantime, perhaps.
    if crate::rt::file::cut().is_some() {
        return;
    }
    let Some(d) = p.parent() else { return };
    // Several threads of one process may be here at once, so the process's number isn't enough.
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let t = d.join(format!(".{}-{}.tmp", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    if private_dir(d).is_ok() && private_file(&t, parts).is_ok() && std::fs::rename(&t, &p).is_err() {
        let _ = std::fs::remove_file(&t);
    }
}

// ---- what is known about files ----

#[derive(Clone, PartialEq, Debug)]
pub struct Stat {
    pub w: [u64; 7],
}
impl Stat {
    pub fn of(path: &str) -> Option<Stat> {
        Self::from(&std::fs::metadata(path).ok()?)
    }
    pub fn from(m: &std::fs::Metadata) -> Option<Stat> {
        use std::os::unix::fs::MetadataExt;
        m.is_file().then(|| Stat { w: [m.dev(), m.ino(), m.size(), m.mtime() as u64, m.mtime_nsec() as u64, m.ctime() as u64, m.ctime_nsec() as u64] })
    }
    /// Changed so recently that another change could leave the same timestamps?
    fn fresh(&self) -> bool {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        now < self.w[3].max(self.w[5]) + 2
    }
}
fn stat_path(path: &str, cut: &[(usize, usize)]) -> Option<PathBuf> {
    let c = std::fs::canonicalize(path).ok()?;
    use std::os::unix::ffi::OsStrExt;
    let h = cut.iter().fold(Hash(3, 4).word(build_id()), |h, c| h.word(c.0 as u64).word(c.1 as u64));
    Some(dir()?.join("files").join(h.bytes(c.as_os_str().as_bytes()).hex()))
}
/// The hashes of a file's chunks, if the file is exactly as it was when they were computed.
/// `cut` says where each chunk starts and ends: `csv` leaves out the header that `lines` reads.
pub fn known(path: &str, st: &Stat, cut: &[(usize, usize)]) -> Option<Vec<Hash>> {
    let b = std::fs::read(stat_path(path, cut)?).ok()?;
    let w = words(&b)?;
    let n = *w.get(7)? as usize;
    if w[..7] != st.w || n != cut.len() || w.len() != 8 + n * 2 {
        return None;
    }
    Some((0..n).map(|i| Hash(w[8 + i * 2], w[9 + i * 2])).collect())
}
pub fn remember(path: &str, st: &Stat, cut: &[(usize, usize)], parts: &[Hash]) {
    if st.fresh() || Stat::of(path).as_ref() != Some(st) {
        return;
    }
    let Some(p) = stat_path(path, cut) else { return };
    let mut w: Vec<u64> = st.w.to_vec();
    w.push(parts.len() as u64);
    w.extend(parts.iter().flat_map(|h| [h.0, h.1]));
    write(p, &sealed(&w));
}

/// Words with a checksum in front.
fn sealed(w: &[u64]) -> Vec<u8> {
    let b = unsafe { std::slice::from_raw_parts(w.as_ptr() as *const u8, w.len() * 8) };
    let h = digest(b);
    let mut o = Vec::with_capacity(b.len() + 16);
    o.extend_from_slice(&h.0.to_le_bytes());
    o.extend_from_slice(&h.1.to_le_bytes());
    o.extend_from_slice(b);
    o
}
fn words(b: &[u8]) -> Option<Vec<u64>> {
    if b.len() < 16 || b.len() % 8 != 0 {
        return None;
    }
    let w: Vec<u64> = b.chunks_exact(8).map(|c| u64::from_le_bytes(c.try_into().unwrap())).collect();
    (digest(&b[16..]) == Hash(w[0], w[1])).then(|| w[2..].to_vec())
}

/// Where a gzip file's text is or could be kept, and whether it is there. None the first time it is
/// asked for, and for files that changed a moment ago.
pub fn unpacked(md: &std::fs::Metadata) -> Option<(PathBuf, bool)> {
    let st = Stat::from(md).filter(|s| !s.fresh())?;
    let h = st.w.iter().fold(Hash(3, 5), |h, w| h.word(*w));
    let p = dir()?.join("unpacked").join(h.hex());
    match std::fs::metadata(&p) {
        Ok(m) if m.len() > 0 => Some((p, true)),
        Ok(_) => Some((p, false)),
        Err(_) => {
            write(p, b"");
            None
        }
    }
}
/// The text in a kept file, if it is whole: its length and hash stand behind it.
pub fn whole(b: &[u8]) -> Option<usize> {
    let n = b.len().checked_sub(24)?;
    let w = |i: usize| u64::from_le_bytes(b[n + i * 8..n + i * 8 + 8].try_into().unwrap());
    (w(0) == n as u64 && digest(&b[..n]) == Hash(w(1), w(2))).then_some(n)
}
pub fn keep_unpacked(p: PathBuf, b: &[u8]) {
    const MOST: u64 = 2 << 30;
    if b.len() as u64 > MOST / 2 {
        return;
    }
    let d = p.parent().unwrap();
    let mut v: Vec<_> = std::fs::read_dir(d).into_iter().flatten().flatten().filter_map(|e| e.metadata().ok().map(|m| (m.modified().ok(), m.len(), e.path()))).collect();
    v.sort();
    let mut total = b.len() as u64 + v.iter().map(|x| x.1).sum::<u64>();
    for (_, n, q) in v {
        if total > MOST && std::fs::remove_file(q).is_ok() {
            total -= n;
        }
    }
    let h = digest(b);
    write_parts(p, &[b, &[b.len() as u64, h.0, h.1].map(u64::to_le_bytes).concat()]);
}

// ---- results ----

pub fn flow_dir(code: u64) -> Option<PathBuf> {
    Some(dir()?.join("flows").join(format!("{:016x}", code)))
}
/// Names of the results stored for a flow.
pub fn stored(code: u64) -> HashSet<String> {
    let d = flow_dir(code).and_then(|d| std::fs::read_dir(d).ok());
    d.into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect()
}
/// Extra words (skipped lines and so on) and the accumulators.
pub unsafe fn load(code: u64, key: Hash, ops: &Ops, accs: &[(Ty, Merge)], from: *const i64, a: *mut Arena) -> Option<(Vec<u64>, *mut i64)> {
    let b = std::fs::read(flow_dir(code)?.join(key.hex())).ok()?;
    let w = words(&b)?;
    let n = *w.first()? as usize;
    let extra = w.get(1..1 + n)?.to_vec();
    let mut r = Reader { w: &w, at: 1 + n, ok: true };
    let out = r.all(ops, accs, from, a);
    (r.ok && r.at == w.len()).then_some((extra, out))
}
pub unsafe fn pack(ops: &Ops, accs: &[(Ty, Merge)], acc: *const i64) -> Option<Vec<u64>> {
    let mut w = vec![];
    let mut o = 0;
    for (ty, m) in accs {
        put(ops, m, *ty, acc.add(o), &mut w);
        o += ops.t.words(*ty);
        if w.len() * 8 > MAX_STATE {
            return None;
        }
    }
    Some(w)
}
pub fn save(code: u64, key: Hash, extra: &[u64], body: &[u64]) {
    let Some(d) = flow_dir(code) else { return };
    let mut w = vec![extra.len() as u64];
    w.extend_from_slice(extra);
    w.extend_from_slice(body);
    write(d.join(key.hex()), &sealed(&w));
}
/// What `pack` packed, in memory of its own.
pub unsafe fn unpack(ops: &Ops, accs: &[(Ty, Merge)], w: &[u64], from: *const i64, a: *mut Arena) -> *mut i64 {
    Reader { w, at: 0, ok: true }.all(ops, accs, from, a)
}

/// Containers inside a map entry merge by the entry's rule; everything else is stored as it is.
unsafe fn put(o: &Ops, m: &Merge, ty: Ty, w: *const i64, out: &mut Vec<u64>) {
    if *m == Merge::Keep {
        return;
    }
    match o.t.get(ty) {
        T::Str => {
            let s = str_of(w);
            out.push(s.len() as u64);
            for c in s.chunks(8) {
                let mut b = [0; 8];
                b[..c.len()].copy_from_slice(c);
                out.push(u64::from_le_bytes(b));
            }
        }
        T::Struct(s) => {
            let mut at = 0;
            for (i, f) in o.t.structs[s as usize].fields.iter().enumerate() {
                let fm = if let Merge::Struct(v) = m { &v[i] } else { &Merge::Last };
                put(o, fm, f.ty, w.add(at), out);
                at += o.t.words(f.ty);
            }
        }
        T::Array(e) => {
            let h = &*(*w as *const Arr);
            let st = o.t.stride(e);
            out.push(h.len as u64);
            for i in 0..h.len {
                if st == 1 {
                    out.push(*h.data.add(i) as u64);
                } else {
                    put(o, &Merge::Last, e, h.data.add(i * st) as _, out);
                }
            }
        }
        T::Map(k, v) => {
            let h = &*(*w as *const Map);
            let (kw, ew) = (o.t.words(k), o.entry_words(k, v));
            let vm = if let Merge::Map(x) = m { x } else { &Merge::Last };
            out.push(h.len as u64);
            for i in 0..h.used {
                let p = h.entry(i, ew);
                if *p != 0 {
                    put(o, &Merge::Last, k, p.add(1) as _, out);
                    put(o, vm, v, p.add(1 + kw) as _, out);
                }
            }
        }
        _ => out.push(*w as u64),
    }
}
struct Reader<'a> {
    w: &'a [u64],
    at: usize,
    ok: bool,
}
impl Reader<'_> {
    fn next(&mut self) -> u64 {
        self.at += 1;
        match self.w.get(self.at - 1) {
            Some(x) => *x,
            None => {
                self.ok = false;
                0
            }
        }
    }
    fn count(&mut self) -> usize {
        let n = self.next() as usize;
        if n > self.w.len() * 8 { self.ok = false; 0 } else { n }
    }
    unsafe fn all(&mut self, o: &Ops, accs: &[(Ty, Merge)], from: *const i64, a: *mut Arena) -> *mut i64 {
        let words: usize = accs.iter().map(|x| o.t.words(x.0)).sum();
        let out = (*a).alloc(words * 8) as *mut i64;
        let mut at = 0;
        for (ty, m) in accs {
            self.get(o, m, *ty, from.add(at), out.add(at), a);
            at += o.t.words(*ty);
        }
        out
    }
    unsafe fn get(&mut self, o: &Ops, m: &Merge, ty: Ty, from: *const i64, w: *mut i64, a: *mut Arena) {
        if *m == Merge::Keep {
            return o.identity(m, ty, from, w, a);
        }
        match o.t.get(ty) {
            T::Str => {
                let n = self.count();
                let k = n.div_ceil(8);
                if self.at + k > self.w.len() {
                    self.ok = false;
                    return o.init(ty, w, a);
                }
                *w = (*a).copy(std::slice::from_raw_parts(self.w.as_ptr().add(self.at) as *const u8, n)) as i64;
                *w.add(1) = n as i64;
                self.at += k;
            }
            T::Struct(s) => {
                let mut at = 0;
                for (i, f) in o.t.structs[s as usize].fields.iter().enumerate() {
                    let fm = if let Merge::Struct(v) = m { &v[i] } else { &Merge::Last };
                    self.get(o, fm, f.ty, if from.is_null() { from } else { from.add(at) }, w.add(at), a);
                    at += o.t.words(f.ty);
                }
            }
            T::Array(e) => {
                let n = self.count();
                let st = o.t.stride(e);
                let h = new_arr(a, n, n, st);
                *w = h as i64;
                for i in 0..n {
                    if st == 1 {
                        *(*h).data.add(i) = self.next() as u8;
                    } else {
                        self.get(o, &Merge::Last, e, std::ptr::null(), (*h).data.add(i * st) as _, a);
                    }
                }
            }
            T::Map(k, v) => {
                let h = new_map(a);
                *w = h as i64;
                let vm = if let Merge::Map(x) = m { &**x } else { &Merge::Last };
                if let Merge::Map(_) = m {
                    (*h).merge = vm;
                }
                let (kw, ew) = (o.t.words(k), o.entry_words(k, v));
                for _ in 0..self.count() {
                    let mut kv = [0i64; 2];
                    self.get(o, &Merge::Last, k, std::ptr::null(), kv.as_mut_ptr(), a);
                    if !self.ok {
                        return;
                    }
                    let (p, _) = (*h).slot(k == STR, kv[0], kv[1], ew, false);
                    self.get(o, vm, v, std::ptr::null(), p.add(1 + kw) as _, a);
                }
            }
            _ => *w = self.next() as i64,
        }
    }
}

/// Hash of a value a flow reads from outside.
pub unsafe fn value(o: &Ops, ty: Ty, w: *const i64, mut h: Hash) -> Hash {
    match o.t.get(ty) {
        T::Str => h.bytes(str_of(w)),
        T::Struct(s) => {
            let mut at = 0;
            for f in &o.t.structs[s as usize].fields {
                h = value(o, f.ty, w.add(at), h);
                at += o.t.words(f.ty);
            }
            h
        }
        T::Array(e) => {
            let a = &*(*w as *const Arr);
            let st = o.t.stride(e);
            if o.t.has_heap(e) {
                h = h.word(a.len as u64);
                for i in 0..a.len {
                    h = value(o, e, a.data.add(i * st) as _, h);
                }
                h
            } else {
                h.bytes(if a.len == 0 { &[] } else { std::slice::from_raw_parts(a.data, a.len * st) })
            }
        }
        T::Map(k, v) => {
            let m = &*(*w as *const Map);
            let (kw, ew) = (o.t.words(k), o.entry_words(k, v));
            h = h.word(m.len as u64);
            for i in 0..m.used {
                let p = m.entry(i, ew);
                if *p != 0 {
                    h = value(o, k, p.add(1) as _, h);
                    h = value(o, v, p.add(1 + kw) as _, h);
                }
            }
            h
        }
        _ => h.word(*w as u64),
    }
}
/// Lengths of the outside arrays that private copies are shaped after.
pub unsafe fn shape(o: &Ops, m: &Merge, ty: Ty, w: *const i64, mut h: Hash) -> Hash {
    match (m, o.t.get(ty)) {
        (Merge::Struct(v), T::Struct(s)) => {
            let mut at = 0;
            for (m, f) in v.iter().zip(&o.t.structs[s as usize].fields) {
                h = shape(o, m, f.ty, w.add(at), h);
                at += o.t.words(f.ty);
            }
            h
        }
        (Merge::Arr(m), T::Array(e)) => {
            let a = &*(*w as *const Arr);
            h = h.word(a.len as u64);
            if o.t.has_container(e) {
                let st = o.t.stride(e);
                for i in 0..a.len {
                    h = shape(o, m, e, a.data.add(i * st) as _, h);
                }
            }
            h
        }
        _ => h,
    }
}
/// Slots share the outside array, so there is no private result to store.
pub fn storable(m: &Merge) -> bool {
    match m {
        Merge::Slot => false,
        Merge::Struct(v) => v.iter().all(storable),
        Merge::Arr(m) | Merge::Map(m) => storable(m),
        _ => true,
    }
}

/// Deletes the least recently written files until the rest fits.
pub fn prune() {
    if let Some(d) = dir() {
        trim(&d.join("flows"), MAX_TOTAL);
        trim(&d.join("files"), MAX_TOTAL / 16);
    }
}
/// Deletes the oldest files under `d` when they hold more than `most` bytes.
pub fn trim(d: &std::path::Path, most: u64) {
    let mut v = vec![];
    let mut dirs = vec![d.to_path_buf()];
    while let Some(d) = dirs.pop() {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            match e.metadata() {
                Ok(m) if m.is_dir() => dirs.push(e.path()),
                Ok(m) => v.push((m.modified().ok(), m.len(), e.path())),
                _ => {}
            }
        }
    }
    let mut total: u64 = v.iter().map(|x| x.1).sum();
    if total > most {
        v.sort();
        for (_, n, p) in v {
            if total <= most * 3 / 4 {
                break;
            }
            let _ = std::fs::remove_file(p);
            total -= n;
        }
    }
}
