//! Input files are mapped, with a zero page after the end so that readers may look ahead.

use std::os::fd::AsRawFd;

extern "C" {
    fn mmap(a: *mut u8, len: usize, prot: i32, flags: i32, fd: i32, off: i64) -> *mut u8;
    fn madvise(a: *mut u8, len: usize, advice: i32) -> i32;
}

#[derive(Clone, Copy)]
pub struct Map {
    pub ptr: *const u8,
    pub len: usize,
}
unsafe impl Send for Map {}
unsafe impl Sync for Map {}

impl Map {
    pub fn open(path: &str) -> std::io::Result<Map> {
        let f = std::fs::File::open(path)?;
        let md = f.metadata()?;
        if !md.is_file() {
            if md.is_dir() {
                return Err(std::io::Error::other("this is a directory"));
            }
            use std::io::Read;
            let mut v = vec![];
            (&f).read_to_end(&mut v)?;
            let len = v.len();
            v.resize(len + 128, 0);
            let b = Box::leak(v.into_boxed_slice());
            return Ok(Map { ptr: b.as_ptr(), len });
        }
        let len = md.len() as usize;
        unsafe {
            let total = (len + 4095) / 4096 * 4096 + 4096;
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
    pub fn bytes(&self) -> &'static [u8] {
        unsafe { std::slice::from_raw_parts(self.ptr, self.len) }
    }
}

/// Asks for a range's pages in one call instead of a fault every 64 KB.
pub fn populate(p: *const u8, len: usize) {
    let a = p as usize & !4095;
    unsafe { madvise(a as *mut u8, p as usize + len - a, 22) };
}
