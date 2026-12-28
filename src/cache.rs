//! Keys and storage for results that outlive a run.

use crate::diag::Span;
use crate::hir::*;

pub fn code_hash(_h: &Hir, _f: &Flow, sp: Span, src: &str) -> u64 {
    let b = src.get(sp.lo as usize..sp.hi as usize).unwrap_or("").as_bytes();
    unsafe { crate::rt::value::hash_bytes(b.as_ptr(), b.len()) }
}
