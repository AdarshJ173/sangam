//! Input files are mapped, with a zero page after the end so that readers may look ahead.

use std::os::fd::AsRawFd;

extern "C" {
    fn mmap(a: *mut u8, len: usize, prot: i32, flags: i32, fd: i32, off: i64) -> *mut u8;
    fn munmap(a: *mut u8, len: usize) -> i32;
    fn madvise(a: *mut u8, len: usize, advice: i32) -> i32;
}

#[derive(Clone, Copy)]
pub struct Map {
    pub ptr: *const u8,
    pub len: usize,
}
unsafe impl Send for Map {}
unsafe impl Sync for Map {}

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
    /// Reads or maps a file. A gzip file is unpacked.
    pub fn open(path: &str, cache: bool) -> std::io::Result<(Map, std::fs::Metadata)> {
        let (m, md) = Self::raw(path)?;
        if !super::gzip::is(m.bytes()) {
            return Ok((m, md));
        }
        // The second program that asks about a big one leaves the unpacked text for the next.
        let kept = if cache && m.len > SMALL { crate::cache::unpacked(&md) } else { None };
        if let Some((p, true)) = &kept {
            if let Ok((m, _)) = Self::raw(&p.to_string_lossy()) {
                return Ok((m, md));
            }
        }
        let mut v = super::gzip::unpack(m.bytes()).map_err(std::io::Error::other)?;
        let len = v.len();
        if let Some((p, _)) = kept {
            crate::cache::keep_unpacked(p, &v);
        }
        v.resize(len + 128, 0);
        Ok((Map { ptr: v.leak().as_ptr(), len }, md))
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
        let f = std::fs::File::open(path)?;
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
            let b = room(len + 128);
            let mut n = 0;
            while n < len {
                match (&f).read(&mut b[n..len]) {
                    Ok(0) => break,
                    Ok(k) => n += k,
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                    Err(e) => return Err(e),
                }
            }
            return Ok((Map { ptr: b.as_ptr(), len: n }, md));
        }
        Ok((Self::map(&f, len)?, md))
    }
    /// Maps a file, with a zero page after its end.
    pub fn map(f: &std::fs::File, len: usize) -> std::io::Result<Map> {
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
            }
            Ok(Map { ptr: base, len })
        }
    }
    fn span(len: usize) -> usize {
        len.next_multiple_of(4096) + 4096
    }
    /// Takes back what `map` made. Nothing may point into it any more.
    pub unsafe fn unmap(self) {
        munmap(self.ptr as *mut u8, Self::span(self.len));
    }
    pub fn bytes(&self) -> &'static [u8] {
        unsafe { std::slice::from_raw_parts(self.ptr, self.len) }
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
