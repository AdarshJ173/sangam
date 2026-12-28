//! Memory. Each thread owns a large reserved address range and allocates by moving a pointer;
//! freeing is moving it back. Pages are only backed by memory once touched.

extern "C" {
    fn mmap(a: *mut u8, len: usize, prot: i32, flags: i32, fd: i32, off: i64) -> *mut u8;
    fn madvise(a: *mut u8, len: usize, advice: i32) -> i32;
}

pub const RESERVE: usize = 1 << 38;

#[repr(C)]
pub struct Arena {
    pub ptr: *mut u8,
    pub base: *mut u8,
    pub end: *mut u8,
    /// Strings with room to grow, newest first: start, length, room. See `rt_concat`.
    pub grow: [(usize, usize, usize); 4],
    /// End of the highest of them. Handing out memory below it means they were given back.
    pub guard: *mut u8,
    /// The long string whose characters were counted last: start and length. See `Long`.
    pub long: (usize, usize),
}
unsafe impl Send for Arena {}

impl Arena {
    pub fn new() -> Arena {
        // PROT_READ|PROT_WRITE, MAP_PRIVATE|MAP_ANONYMOUS|MAP_NORESERVE
        let mut size = RESERVE;
        loop {
            let p = unsafe { mmap(std::ptr::null_mut(), size, 3, 0x2 | 0x20 | 0x4000, -1, 0) };
            if p as isize != -1 {
                // From a few megabytes on, ask for pages of 2 MB: fewer to fetch, and lookups all over a
                // large map find their page at once.
                let from = (p as usize + (4 << 20)).next_multiple_of(2 << 20);
                unsafe { madvise(from as *mut u8, p as usize + size - from, 14) };
                return Arena { ptr: p, base: p, end: unsafe { p.add(size) }, grow: Default::default(), guard: p, long: (0, 0) };
            }
            size /= 2;
            if size < 1 << 24 {
                eprintln!("sangam: can't reserve address space");
                std::process::exit(70);
            }
        }
    }
    #[inline(always)]
    pub fn alloc(&mut self, n: usize) -> *mut u8 {
        let n = (n + 7) & !7;
        let p = self.ptr;
        if n > self.end as usize - p as usize {
            eprintln!("sangam: out of memory: one step asked for {} bytes", n);
            std::process::exit(70);
        }
        if p < self.guard {
            self.forget();
        }
        self.ptr = unsafe { p.add(n) };
        p
    }
    #[cold]
    fn forget(&mut self) {
        self.grow = Default::default();
        self.long = (0, 0);
        self.guard = self.base;
    }
    pub fn copy(&mut self, s: &[u8]) -> *mut u8 {
        let p = self.alloc(s.len());
        unsafe { std::ptr::copy_nonoverlapping(s.as_ptr(), p, s.len()) };
        p
    }
    pub fn owns(&self, p: *const u8) -> bool {
        p >= self.base as *const u8 && p < self.end as *const u8
    }
    /// Gives everything back, and returns the pages to the system when there are many.
    pub fn reset(&mut self) {
        let used = self.ptr as usize - self.base as usize;
        if used > 64 << 20 {
            unsafe { madvise(self.base, used, 4) };
        }
        self.ptr = self.base;
    }
}
