//! Input files are mapped, with a zero page after the end so that readers may look ahead.

use std::os::fd::AsRawFd;

extern "C" {
    fn mmap(a: *mut u8, len: usize, prot: i32, flags: i32, fd: i32, off: i64) -> *mut u8;
    fn munmap(a: *mut u8, len: usize) -> i32;
    fn madvise(a: *mut u8, len: usize, advice: i32) -> i32;
    fn sigaction(sig: i32, new: *const Action, old: *mut Action) -> i32;
    fn __errno_location() -> *mut i32;
}

// ---- files that get shorter while they are read ----
//
// A log that is cut while it is mapped (`logrotate` does so with `copytruncate`) has no pages behind its new end, and
// touching one raises SIGBUS. The handler puts zeros there, so that whatever is running can come to its end, and writes
// down which file it was. Before anything is made of what was read, `cut` is asked, and the program stops with an error.

/// What `sigaction` takes on x86-64 Linux.
#[repr(C)]
struct Action {
    f: usize,
    mask: [u64; 16],
    flags: i32,
    restorer: usize,
}
/// Address, length and name of each mapped file.
static MAPS: std::sync::Mutex<Vec<(usize, usize, String)>> = std::sync::Mutex::new(vec![]);
/// Address of the first one that was cut.
static CUT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

extern "C" fn on_bus_error(_: i32, info: *const u8, _: *const u8) {
    use std::sync::atomic::Ordering::Relaxed;
    unsafe {
        let errno = *__errno_location();
        let at = *(info.add(16) as *const usize);
        // Whoever holds the lock isn't this thread: it isn't held while a file's text is touched.
        let maps = loop {
            match MAPS.try_lock() {
                Ok(m) => break Some(m),
                Err(std::sync::TryLockError::WouldBlock) => std::hint::spin_loop(),
                Err(_) => break None,
            }
        };
        let hit = maps.and_then(|m| m.iter().find(|m| at >= m.0 && at < m.0 + m.1.next_multiple_of(4096)).map(|m| (m.0, m.1)));
        let page = at & !4095;
        let done = hit.is_some_and(|(base, len)| mmap(page as *mut u8, (base + len).next_multiple_of(4096) - page, 1, 0x32, -1, 0) as usize == page);
        if let (true, Some((base, _))) = (done, hit) {
            let _ = CUT.compare_exchange(0, base, Relaxed, Relaxed);
        } else {
            // Something else: let it happen again, and end the program as it would have.
            sigaction(7, &Action { f: 0, mask: [0; 16], flags: 0, restorer: 0 }, std::ptr::null_mut());
        }
        *__errno_location() = errno;
    }
}
fn note_map(base: usize, len: usize, name: &str) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    // SA_SIGINFO | SA_ONSTACK | SA_RESTART
    ONCE.call_once(|| unsafe {
        sigaction(7, &Action { f: on_bus_error as *const () as usize, mask: [0; 16], flags: 0x4 | 0x0800_0000 | 0x1000_0000, restorer: 0 }, std::ptr::null_mut());
    });
    MAPS.lock().unwrap().push((base, len, name.into()));
}
/// The error, if a file that this program reads has become shorter in the meantime.
#[inline]
pub fn cut() -> Option<String> {
    let base = CUT.load(std::sync::atomic::Ordering::Relaxed);
    if base == 0 {
        return None;
    }
    let m = MAPS.lock().unwrap();
    let name = m.iter().find(|m| m.0 == base).map(|m| m.2.clone()).unwrap_or_default();
    Some(format!("`{}` became shorter while it was being read; run this again, or read a copy", name))
}

#[derive(Clone, Copy)]
pub struct Map {
    pub ptr: *const u8,
    pub len: usize,
}
unsafe impl Send for Map {}
unsafe impl Sync for Map {}

/// Texts that one chunk of a `flow` opened. When the chunk ends, what it keeps is copied and they are let go.
#[derive(Default)]
pub struct Texts {
    pub files: std::collections::HashMap<String, Map>,
    /// Blocks for small files, how many are in use, and how much of the last one is.
    blocks: Vec<Box<[u8]>>,
    n: usize,
    at: usize,
    maps: Vec<Map>,
    own: Vec<Vec<u8>>,
}
const BLOCK: usize = 8 << 20;
thread_local!(static TEXTS: std::cell::RefCell<(bool, Texts)> = Default::default());
impl Texts {
    /// From here on, files this thread opens are the chunk's.
    pub fn begin() {
        TEXTS.with_borrow_mut(|t| t.0 = true);
    }
    pub fn on() -> bool {
        TEXTS.with_borrow(|t| t.0)
    }
    pub fn with<X>(f: impl FnOnce(&mut Texts) -> X) -> X {
        TEXTS.with_borrow_mut(|t| f(&mut t.1))
    }
    /// Ends the chunk. The texts are only let go if nothing points into them.
    pub fn end(free: bool) {
        TEXTS.with_borrow_mut(|(on, t)| {
            *on = false;
            if !free {
                std::mem::forget(std::mem::take(t));
                return;
            }
            for m in t.maps.drain(..) {
                unsafe { m.unmap() };
            }
            changed(true);
            t.own.clear();
            t.files.clear();
            (t.n, t.at) = (0, 0);
        })
    }
    fn room(&mut self, n: usize) -> &'static mut [u8] {
        if self.n == 0 || self.at + n > BLOCK {
            if self.n == self.blocks.len() {
                self.blocks.push(vec![0; BLOCK].into_boxed_slice());
            }
            self.n += 1;
            self.at = 0;
        }
        let b = &mut self.blocks[self.n - 1][self.at..self.at + n];
        self.at += n.next_multiple_of(64);
        unsafe { std::slice::from_raw_parts_mut(b.as_mut_ptr(), n) }
    }
}
/// Text with zeros after it, for the rest of the run or of the chunk.
/// Counts the times that memory for files was given back or filled anew: what was found out about a text
/// in it may no longer hold.
pub fn changed(now: bool) -> u64 {
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    if now { N.fetch_add(1, std::sync::atomic::Ordering::Release) } else { N.load(std::sync::atomic::Ordering::Acquire) }
}
fn hold(mut v: Vec<u8>) -> Map {
    changed(true);
    let len = v.len();
    v.resize(len + 128, 0);
    let ptr = v.as_ptr();
    if Texts::on() {
        Texts::with(|t| t.own.push(v));
    } else {
        v.leak();
    }
    Map { ptr, len }
}

/// A path as text. Linux allows any bytes in a name; one that isn't valid UTF-8 is written as a private
/// character, which `os` turns back.
pub fn name(b: &[u8]) -> String {
    let mut s = String::with_capacity(b.len());
    for c in b.utf8_chunks() {
        s.push_str(c.valid());
        s.extend(c.invalid().iter().map(|b| char::from_u32(0x10FF00 + *b as u32).unwrap()));
    }
    s
}
pub fn os(p: &str) -> std::path::PathBuf {
    use std::os::unix::ffi::OsStringExt;
    let mut v = Vec::with_capacity(p.len());
    for c in p.chars() {
        match c as u32 {
            n @ 0x10FF00..=0x10FFFF => v.push(n as u8),
            _ => v.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes()),
        }
    }
    std::ffi::OsString::from_vec(v).into()
}

/// Files up to this size are copied into memory rather than mapped.
pub const SMALL: usize = 256 << 10;

/// Zeroed memory that is never given back, from a block of its own for each thread.
pub fn room(n: usize) -> &'static mut [u8] {
    thread_local!(static LEFT: std::cell::RefCell<&'static mut [u8]> = const { std::cell::RefCell::new(&mut []) });
    LEFT.with_borrow_mut(|l| {
        if l.len() < n {
            *l = vec![0u8; 8 << 20].leak();
        }
        let (a, b) = std::mem::take(l).split_at_mut(n.next_multiple_of(64));
        *l = b;
        a
    })
}

impl Map {
    /// Does the text need work before it can be read as it is?
    pub fn odd(b: &[u8]) -> bool {
        super::gzip::is(b) || matches!(b, [0xFF, 0xFE, ..] | [0xFE, 0xFF, ..] | [0xEF, 0xBB, 0xBF, ..]) || Self::returns(b)
    }
    /// Lines that end in a carriage return alone, as on old Macs and in what some tools still write.
    fn returns(b: &[u8]) -> bool {
        let e = &b[..b.len().min(1 << 16)];
        let i = e.iter().position(|c| matches!(c, b'\n' | b'\r'));
        i.is_some_and(|i| e[i] == b'\r' && !e[i..].contains(&b'\n')) && !b.contains(&b'\n')
    }
    /// Reads or maps a file. A gzip file is unpacked, UTF-16 becomes UTF-8, and a mark in front that says
    /// how the text is written isn't part of it.
    pub fn open(path: &str, cache: bool) -> std::io::Result<(Map, std::fs::Metadata)> {
        let (m, md) = Self::plain(path, cache)?;
        let wide = |two: fn([u8; 2]) -> u16| {
            let b = &m.bytes()[2..];
            let u = b.chunks_exact(2).map(|c| two([c[0], c[1]]));
            let mut s: String = char::decode_utf16(u).map(|c| c.unwrap_or('\u{FFFD}')).collect();
            if b.len() % 2 > 0 {
                s.push('\u{FFFD}');
            }
            hold(s.into_bytes())
        };
        Ok((match m.bytes() {
            [0xEF, 0xBB, 0xBF, ..] => Map { ptr: unsafe { m.ptr.add(3) }, len: m.len - 3 },
            [0xFF, 0xFE, ..] => wide(u16::from_le_bytes),
            [0xFE, 0xFF, ..] => wide(u16::from_be_bytes),
            b if Self::returns(b) => hold(b.iter().map(|c| if *c == b'\r' { b'\n' } else { *c }).collect()),
            _ => m,
        }, md))
    }
    fn plain(path: &str, cache: bool) -> std::io::Result<(Map, std::fs::Metadata)> {
        let (m, md) = Self::raw(path)?;
        if !super::gzip::is(m.bytes()) {
            return Ok((m, md));
        }
        // The second program that asks about a big one leaves the unpacked text for the next.
        let kept = if cache && m.len > SMALL { crate::cache::unpacked(&md) } else { None };
        if let Some((p, true)) = &kept {
            if let Ok((m, _)) = Self::raw(&p.to_string_lossy()) {
                if let Some(len) = crate::cache::whole(m.bytes()) {
                    return Ok((Map { len, ..m }, md));
                }
            }
        }
        // A long text goes into a file without a name, beside the kept ones or in the temporary directory.
        let spill = || {
            use std::os::unix::fs::OpenOptionsExt;
            let dirs = [crate::cache::dir().filter(|_| cache).map(|d| d.join("unpacked")), Some(std::env::temp_dir())];
            dirs.into_iter().flatten().find_map(|d| {
                static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
                if d.ends_with("unpacked") {
                    crate::cache::private_dir(&d).ok()?;
                }
                let p = d.join(format!(".text-{}-{}.tmp", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
                let f = std::fs::OpenOptions::new().read(true).write(true).create_new(true).mode(0o600).open(&p).ok()?;
                std::fs::remove_file(&p).ok()?;
                Some(f)
            })
        };
        let t = match super::gzip::unpack(m.bytes(), 128 << 20, &spill) {
            Err(super::gzip::FULL) => super::gzip::unpack(m.bytes(), usize::MAX, &|| None),
            t => t,
        }.map_err(std::io::Error::other)?;
        let text = match t.file {
            Some((f, len)) => {
                changed(true);
                let m = Self::map(&f, len, path)?;
                if Texts::on() {
                    Texts::with(|t| t.maps.push(m));
                }
                m
            }
            None => hold(t.rest),
        };
        if let Some((p, _)) = kept {
            crate::cache::keep_unpacked(p, text.bytes());
        }
        Ok((text, md))
    }
    /// Reads to the end of something whose length isn't known.
    pub fn rest(mut f: &std::fs::File) -> std::io::Result<Map> {
        use std::io::Read;
        let mut v = vec![];
        f.read_to_end(&mut v)?;
        let len = v.len();
        v.resize(len + 128, 0);
        Ok(Map { ptr: v.leak().as_ptr(), len })
    }
    pub fn raw(path: &str) -> std::io::Result<(Map, std::fs::Metadata)> {
        let f = std::fs::File::open(os(path))?;
        let md = f.metadata()?;
        if !md.is_file() {
            if md.is_dir() {
                return Err(std::io::Error::other("this is a directory"));
            }
            return Ok((Self::rest(&f)?, md));
        }
        let len = md.len() as usize;
        if len <= SMALL {
            // Copying a small file costs less than mapping it. A length of 0 may be a lie, as in /proc.
            use std::io::Read;
            if len == 0 {
                return Ok((Self::rest(&f)?, md));
            }
            let b = if Texts::on() { Texts::with(|t| t.room(len + 128)) } else { room(len + 128) };
            let mut n = 0;
            while n < len {
                match (&f).read(&mut b[n..len]) {
                    Ok(0) => break,
                    Ok(k) => n += k,
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                    Err(e) => return Err(e),
                }
            }
            b[n..].fill(0);
            return Ok((Map { ptr: b.as_ptr(), len: n }, md));
        }
        let m = Self::map(&f, len, path)?;
        if Texts::on() {
            Texts::with(|t| t.maps.push(m));
        }
        Ok((m, md))
    }
    /// Maps a file, with a zero page after its end.
    pub fn map(f: &std::fs::File, len: usize, name: &str) -> std::io::Result<Map> {
        unsafe {
            let total = Self::span(len);
            let base = mmap(std::ptr::null_mut(), total, 1, 0x22, -1, 0);
            if base as isize == -1 {
                return Err(std::io::Error::last_os_error());
            }
            if len > 0 {
                // MAP_PRIVATE|MAP_FIXED over the front of the reservation.
                if mmap(base, len, 1, 0x2 | 0x10, f.as_raw_fd(), 0) as isize == -1 {
                    return Err(std::io::Error::last_os_error());
                }
                madvise(base, len, 14);
                note_map(base as usize, len, name);
            }
            Ok(Map { ptr: base, len })
        }
    }
    fn span(len: usize) -> usize {
        len.next_multiple_of(4096) + 4096
    }
    /// Takes back what `map` made. Nothing may point into it any more.
    pub unsafe fn unmap(self) {
        changed(true);
        let mut maps = MAPS.lock().unwrap();
        let base = self.ptr as usize;
        // The name of one that was cut is still needed.
        if CUT.load(std::sync::atomic::Ordering::Relaxed) != base {
            if let Some(i) = maps.iter().rposition(|m| m.0 == base) {
                maps.swap_remove(i);
            }
        }
        munmap(self.ptr as *mut u8, Self::span(self.len));
    }
    pub fn bytes(&self) -> &'static [u8] {
        unsafe { std::slice::from_raw_parts(self.ptr, self.len) }
    }
}

/// Asks for large pages behind new memory that is about to be filled.
pub fn huge(p: *mut u8, len: usize) {
    let a = (p as usize).next_multiple_of(1 << 21);
    if len > 4 << 20 {
        unsafe { madvise(a as *mut u8, p as usize + len - a, 14) };
    }
}

/// Asks for a range's pages in one call instead of a fault every 64 KB.
pub fn populate(p: *const u8, len: usize) {
    if len <= SMALL {
        return;
    }
    let a = p as usize & !4095;
    unsafe { madvise(a as *mut u8, p as usize + len - a, 22) };
}
