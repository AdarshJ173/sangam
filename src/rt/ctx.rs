//! The per-thread context that compiled code keeps in r15.

use super::arena::Arena;
use super::Shared;
use std::mem::offset_of;

#[repr(C)]
pub struct Ctx {
    /// Temporary memory: moved back at the end of loops and functions whose results don't need it.
    pub arena: Arena,
    /// Where a flow's private results grow, until they are merged.
    pub acc: Arena,
    pub entry_rsp: u64,
    pub unwind: u64,
    pub stack_limit: u64,
    /// Set when the program must stop; `trap_site` says where.
    pub trapped: u64,
    pub inner_site: i64,
    pub trap_site: i64,
    pub trap_a: i64,
    pub trap_b: i64,
    pub bailed: u64,
    pub flag: i64,
    pub ret: i64,
    pub tmp: i64,
    /// The sizes of all numbers that a flow added to outside ints, as the bits of a float: no order of the
    /// additions can overflow while this is small. (Constants up to 65536 aren't counted: there would
    /// have to be 2^45 of them.)
    pub sums: i64,
    pub args: [i64; 64],
    pub rets: [i64; 64],
    // Only the runtime uses what follows.
    pub shared: &'static Shared,
    pub msg: Option<String>,
    pub notes: Vec<String>,
    pub sinks: Vec<Vec<u8>>,
    pub out: Vec<u8>,
    pub to_err: bool,
    /// Exact end of the last string made, so that `s += x` can grow it in place.
    pub tail: *mut u8,
    pub worker: bool,
    /// Where the text being padded starts.
    pub pad: usize,
    /// One reader for each type that `from_json` makes.
    pub readers: Vec<(crate::hir::Ty, super::json::Kind, super::json::Parser<'static>)>,
    pub regexes: Vec<(Vec<u8>, super::regex::Regex)>,
    /// Which common time format matched last.
    pub clock: usize,
    /// For each type, a value nobody has written to.
    pub blanks: Vec<(crate::hir::Ty, *mut u64)>,
    /// Readers in use, the innermost last, and one for lines that is free.
    pub scanners: Vec<Box<super::scan::Scanner>>,
    pub idle: Option<Box<super::scan::Scanner>>,
    /// Memory to read small files into.
    pub bufs: Vec<Vec<u8>>,
    /// Map keys may be text in such memory, so new ones are copied.
    pub copy_keys: bool,
    pub long: super::f::Long,
    /// For text that is put together before its length is known.
    pub text: Vec<u8>,
}

pub const ARENA: usize = offset_of!(Ctx, arena);
pub const UNWIND: usize = offset_of!(Ctx, unwind);
pub const ENTRY_RSP: usize = offset_of!(Ctx, entry_rsp);
pub const STACK_LIMIT: usize = offset_of!(Ctx, stack_limit);
pub const TRAPPED: usize = offset_of!(Ctx, trapped);
pub const TRAP_SITE: usize = offset_of!(Ctx, trap_site);
pub const TRAP_A: usize = offset_of!(Ctx, trap_a);
pub const TRAP_B: usize = offset_of!(Ctx, trap_b);
pub const BAILED: usize = offset_of!(Ctx, bailed);
pub const FLAG: usize = offset_of!(Ctx, flag);
pub const RET: usize = offset_of!(Ctx, ret);
pub const SUMS: usize = offset_of!(Ctx, sums);
pub const TMP: usize = offset_of!(Ctx, tmp);
pub const ARGS: usize = offset_of!(Ctx, args);
pub const RETS: usize = offset_of!(Ctx, rets);
/// Offset of "entries used" in a map header (includes removed ones).
pub const MAP_USED: usize = 16;

impl Ctx {
    pub fn new(shared: &'static Shared, worker: bool) -> Box<Ctx> {
        let here = &shared as *const _ as u64;
        Box::new(Ctx {
            arena: Arena::new(), acc: Arena::new(), entry_rsp: 0, unwind: shared.unwind, stack_limit: here.saturating_sub(shared.stack), trapped: 0, inner_site: 0, trap_site: 0, trap_a: 0, trap_b: 0,
            bailed: 0, flag: 0, ret: 0, tmp: 0, sums: 0, args: [0; 64], rets: [0; 64], shared, msg: None, notes: vec![], sinks: vec![], out: vec![], to_err: false,
            tail: std::ptr::null_mut(), worker, readers: vec![], regexes: vec![], blanks: vec![], clock: 0, scanners: vec![], idle: None, bufs: vec![], copy_keys: false, long: Default::default(), text: vec![], pad: 0,
        })
    }
    /// Forgets one run's memory and half-built text before the next.
    pub fn reset(&mut self) {
        self.arena.reset();
        self.acc.reset();
        self.sinks.clear();
        self.scanners.clear();
        self.to_err = false;
        self.tail = std::ptr::null_mut();
    }
    /// The innermost reader isn't needed any more.
    pub fn drop_scanner(&mut self) {
        let Some(mut s) = self.scanners.pop() else { return };
        if let Some((m, b)) = s.own.take() {
            if b.is_empty() {
                unsafe { m.unmap() };
            } else {
                self.bufs.push(b);
            }
        }
        if matches!(s.plan, super::scan::Plan::Lines(_)) && s.kept.is_none() {
            self.idle = Some(s);
        }
    }
    /// Stops the program with a message; compiled code checks after the call.
    #[cold]
    pub fn trap(&mut self, m: impl Into<String>) {
        if self.trapped == 0 {
            self.trapped = 2;
            self.msg = Some(m.into());
        }
    }
    /// The compiled form of a pattern. Each thread makes its own the first time.
    pub fn regex(&mut self, p: &[u8]) -> Option<&'static mut super::regex::Regex> {
        let i = match self.regexes.iter().position(|r| r.0 == p) {
            Some(i) => i,
            None => {
                let s = String::from_utf8_lossy(p);
                match super::regex::Regex::new(&s) {
                    Ok(r) => {
                        if self.regexes.len() >= 32 {
                            self.regexes.remove(0);
                        }
                        self.regexes.push((p.to_vec(), r));
                        self.regexes.len() - 1
                    }
                    Err(e) => {
                        self.trap(format!("in the pattern `{}`, at byte {}: {}", s, e.at, e.what));
                        return None;
                    }
                }
            }
        };
        // Used and let go of within one call from compiled code.
        Some(unsafe { &mut *(&mut self.regexes[i].1 as *mut _) })
    }
    pub fn sink(&mut self) -> &mut Vec<u8> {
        match self.sinks.last_mut() {
            Some(s) => s,
            None => &mut self.out,
        }
    }
    pub fn flush(&mut self) {
        use std::io::Write;
        if !self.out.is_empty() {
            let mut o = std::io::stdout().lock();
            match o.write_all(&self.out).and_then(|_| o.flush()) {
                // A reader that has seen enough, as `head` does, isn't an error.
                Err(e) if e.kind() != std::io::ErrorKind::BrokenPipe => {
                    eprintln!("can't write the output: {}", super::io_text(&e));
                    std::process::exit(1);
                }
                _ => {}
            }
            self.out.clear();
        }
    }
    pub fn string(&mut self, s: &[u8]) -> *const u8 {
        let p = self.arena.copy(s);
        self.tail = unsafe { p.add(s.len()) };
        self.ret = s.len() as i64;
        p
    }
}
