//! Record sources: JSON Lines, CSV, plain lines and `scan` patterns, read from mapped files.

use super::arena::Arena;
use super::ctx::Ctx;
use super::file::Map;
use super::json::{layout, Field, Kind, Parser, Schema};
use super::simd::*;
use super::value::*;
use crate::hir::*;

pub enum Plan {
    /// With whether to step over records that don't fit.
    Json(Vec<Schema>, bool),
    /// Name, type and slot of each wanted column, whether it is required, and the defaults.
    Csv { cols: Vec<(String, Ty, usize, bool)>, defaults: Vec<i64>, skip: bool },
    /// Only lines holding this text, unless it is empty.
    Lines(Needle),
    Scan(Pattern),
    Blocks(Starts),
}
/// Where blocks of lines start: at a plain text, or at a pattern.
pub enum Starts {
    Text(Needle, Vec<u8>),
    Like(String),
}

pub fn literal(e: &HExpr) -> Option<Vec<i64>> {
    Some(match &e.k {
        HK::Int(i) => vec![*i],
        HK::Float(f) => vec![f.to_bits() as i64],
        HK::Bool(b) => vec![*b as i64],
        HK::Neg(x) => match &x.k {
            HK::Int(i) => vec![i.wrapping_neg()],
            HK::Float(f) => vec![(-f).to_bits() as i64],
            _ => return None,
        },
        HK::Str(s) => {
            let b: &'static [u8] = Box::leak(s.clone().into_bytes().into_boxed_slice());
            vec![b.as_ptr() as i64, b.len() as i64]
        }
        HK::Array(v) if v.is_empty() => vec![0],
        HK::Map(v) if v.is_empty() => vec![0],
        _ => return None,
    })
}

impl Plan {
    pub fn new(t: &Types, k: &SrcKind, rec: Ty, need: &[u8], skip: bool) -> Plan {
        match k {
            SrcKind::Lines => Plan::Lines(Needle::new(need)),
            SrcKind::Blocks(p) => {
                let t = p.strip_prefix('^').unwrap_or(p);
                Plan::Blocks(if t.contains(['\\', '.', '*', '+', '?', '(', ')', '[', ']', '{', '}', '|', '^', '$']) {
                    Starts::Like(format!("^(?:{})", t))
                } else {
                    let mut v = b"\n".to_vec();
                    v.extend(t.as_bytes());
                    Starts::Text(Needle::new(&v), v)
                })
            }
            SrcKind::Json => {
                let mut v = vec![];
                schema(t, rec, &mut v);
                Plan::Json(v, skip)
            }
            SrcKind::Csv | SrcKind::Scan(_) => {
                let T::Struct(s) = t.get(rec) else { unreachable!() };
                let mut slot = 0;
                let mut cols = vec![];
                let mut defaults = vec![];
                for f in &t.structs[s as usize].fields {
                    cols.push((f.name.clone(), f.ty, slot, f.default.is_none()));
                    slot += t.words(f.ty);
                    defaults.extend(f.default.as_ref().and_then(literal).unwrap_or(vec![0; t.words(f.ty)]));
                }
                match k {
                    SrcKind::Scan(p) => Plan::Scan(Pattern::new(p, &cols)),
                    _ => Plan::Csv { cols, defaults, skip },
                }
            }
        }
    }
}
pub fn kind(t: &Types, ty: Ty, out: &mut Vec<Schema>) -> Kind {
    match t.get(ty) {
        T::Int => Kind::Int,
        T::Float => Kind::Float,
        T::Bool => Kind::Bool,
        T::Str => Kind::Str,
        T::Array(e) => {
            let k = kind(t, e, out);
            Kind::Arr(Box::new(k), t.words(e), e == BOOL)
        }
        T::Map(_, v) => {
            let k = kind(t, v, out);
            Kind::Map(Box::new(k), t.words(v))
        }
        T::Struct(_) => Kind::Obj(schema(t, ty, out)),
        _ => unreachable!(),
    }
}
fn schema(t: &Types, ty: Ty, out: &mut Vec<Schema>) -> usize {
    let T::Struct(s) = t.get(ty) else { unreachable!() };
    let sd = &t.structs[s as usize];
    if let Some(i) = out.iter().position(|x| x.name == sd.name) {
        return i;
    }
    let id = out.len();
    out.push(Schema { name: sd.name.clone(), ..Default::default() });
    let (mut fields, mut slot, mut req, mut defaults, mut late) = (vec![], 0, 0u64, vec![], vec![]);
    for (i, f) in sd.fields.iter().enumerate() {
        let k = kind(t, f.ty, out);
        fields.push(Field { name: f.name.clone(), kind: k, slot });
        if f.default.is_none() {
            req |= 1 << i;
        }
        let lit = f.default.as_ref().and_then(literal).filter(|_| !t.has_container(f.ty));
        if let (Some(d), None) = (&f.default, &lit) {
            late.push((i, slot, f.ty, d.clone()));
        }
        defaults.extend(lit.unwrap_or(vec![0; t.words(f.ty)]));
        slot += t.words(f.ty);
    }
    let types = if late.is_empty() { None } else { Some(&*Box::leak(Box::new(t.clone()))) };
    out[id] = Schema { name: sd.name.clone(), fields, words: slot, required: req, defaults, late, types };
    id
}

#[repr(C)]
pub struct Scanner {
    /// Compiled code reads the record's words from here.
    pub out: *mut i64,
    /// The record's number within its file, also read by compiled code.
    pub at: i64,
    buf: Vec<i64>,
    pub plan: &'static Plan,
    p: *const u8,
    end: *const u8,
    /// The values are separated by commas or take several lines.
    pub doc: bool,
    /// The pattern that blocks start with, once it is needed.
    like: Option<Box<super::regex::Regex>>,
    /// CSV: what separates columns, and whether the file goes on after `end`.
    sep: u8,
    pub more: bool,
    /// JSON: how far memory has been fetched ahead, less what `ahead` adds.
    far: *const u8,
    /// Files still to read, last first, when used by a plain `for`.
    todo: Vec<Map>,
    /// A file that only this reader uses, with its path, and the buffer it is in unless it is mapped.
    pub own: Option<(Map, Vec<u8>)>,
    pub path: (*const u8, usize),
    /// Where the stack was when the loop began.
    pub frame: usize,
    /// Fields that were read before, and the next row, instead of a source.
    pub kept: Option<(super::share::Columns, usize)>,
    json: Parser<'static>,
    /// CSV: numbers that were left empty in the last row, by column of the plan.
    empty: u64,
    /// CSV: for each column of the file, the wanted column it fills, or -1.
    cols: Vec<i32>,
    /// The wanted ones in file order: how many columns to skip before each, its type, its slot and
    /// whether it may be empty. Then the number of columns after the last one.
    want: Vec<(u32, Ty, usize, bool)>,
    /// Their numbers in the plan, and which columns of the plan the file doesn't have.
    want_id: Vec<u8>,
    absent: u64,
    rest: u32,
    ix: Index,
    pub skipped: u64,
    pub first_skipped: *const u8,
    rec: Ty,
}

const CUT: &str = "this record isn't finished on its line";

/// A chunk ended inside a quoted CSV field, so what follows was read from the wrong place.
pub const RECUT: &str = "\0recut";

/// The end of the first row that ends at or after `to`, for a CSV file read from the row at `p`.
pub unsafe fn row_end(mut p: *const u8, to: *const u8, end: *const u8) -> *const u8 {
    let mut quoted = false;
    loop {
        p = if quoted { find1(p, end, b'"') } else { find2(p, end, b'"', b'\n') };
        if p >= end {
            return end;
        }
        if *p == b'"' {
            quoted = !quoted;
        } else if p.add(1) >= to {
            return p.add(1);
        }
        p = p.add(1);
    }
}

impl Scanner {
    pub fn new(plan: &'static Plan, words: usize, rec: Ty) -> Scanner {
        let mut buf = vec![0i64; words.max(2) + 8];
        let sch: &'static [Schema] = match plan { Plan::Json(s, _) => s, _ => &[] };
        Scanner { out: buf.as_mut_ptr(), at: -1, buf, plan, p: std::ptr::null(), end: std::ptr::null(), todo: vec![], own: None, path: (std::ptr::null(), 0), frame: 0, kept: None, doc: false, like: None, sep: b',', more: false, far: std::ptr::null(), json: Parser::new(sch), empty: 0, cols: vec![], want: vec![], want_id: vec![], absent: 0, rest: 0, ix: Index::none(), skipped: 0, first_skipped: std::ptr::null(), rec }
    }
    pub fn files(&mut self, mut m: Vec<Map>) {
        m.reverse();
        self.todo = m;
    }
    /// Fields of the plan that the last record didn't have, one bit each.
    pub fn missing(&self) -> u64 {
        match self.plan {
            Plan::Json(..) => !self.json.seen,
            _ => self.empty | self.absent,
        }
    }
    pub fn at_byte(&self) -> *const u8 {
        self.p
    }
    pub fn range(&mut self, p: *const u8, end: *const u8) {
        self.p = p;
        self.end = end;
    }
    /// Reads a CSV header and says which columns are wanted. Returns the first byte after it.
    pub fn header(&mut self, m: &Map) -> Result<*const u8, String> {
        let b = m.bytes();
        let b0 = if b.starts_with(&[0xEF, 0xBB, 0xBF]) { 3 } else { 0 };
        if let Plan::Blocks(s) = self.plan {
            // What stands before the first block belongs to none.
            let (p, end) = unsafe { (m.ptr.add(b0), m.ptr.add(b.len())) };
            return Ok(unsafe { if self.starts(s, p, end) { p } else { self.block_end(s, p, end) } });
        }
        let Plan::Csv { cols, .. } = self.plan else { return Ok(unsafe { m.ptr.add(b0) }) };
        let (names, sep, e) = csv_head(&b[b0..]);
        let e = b0 + e;
        self.sep = sep as u8;
        self.cols = vec![-1; names.len()];
        for (i, c) in cols.iter().enumerate() {
            // The very name comes before those that are only written alike.
            let all = |f: &dyn Fn(&str) -> bool| (0..names.len()).filter(|k| f(names[*k].trim())).collect::<Vec<_>>();
            let mut at = all(&|n| n == c.0);
            if at.is_empty() {
                at = all(&|n| alike(n, &c.0));
            }
            match at[..] {
                [] => {}
                [k] => self.cols[k] = i as i32,
                _ => return Err(format!("the CSV header has {} columns that fit `{}`: {}", at.len(), c.0, at.iter().map(|k| format!("`{}` (number {})", names[*k].trim(), k + 1)).collect::<Vec<_>>().join(", "))),
            }
        }
        self.want.clear();
        self.want_id.clear();
        self.absent = 0;
        for i in 0..cols.len().min(64) {
            if !self.cols.contains(&(i as i32)) {
                self.absent |= 1 << i;
            }
        }
        self.rest = 0;
        for k in &self.cols {
            if *k >= 0 {
                self.want_id.push(*k as u8);
            }
            if *k < 0 {
                self.rest += 1;
                continue;
            }
            let c = &cols[*k as usize];
            self.want.push((std::mem::take(&mut self.rest), c.1, c.2, !c.3));
        }
        self.ix = Index::none();
        self.ix.sep = self.sep;
        for (i, c) in cols.iter().enumerate() {
            if c.3 && !self.cols.contains(&(i as i32)) {
                return Err(format!("the CSV header has no column `{}`; its columns are {}", c.0, names.join(", ")));
            }
        }
        Ok(unsafe { m.ptr.add(e) })
    }

    /// Whether the line at `p` starts a block.
    unsafe fn starts(&mut self, s: &'static Starts, p: *const u8, end: *const u8) -> bool {
        let e = find1(p, end, b'\n');
        let line = std::slice::from_raw_parts(p, e.offset_from(p) as usize);
        match s {
            Starts::Text(_, t) => line.starts_with(&t[1..]),
            Starts::Like(t) => self.like.get_or_insert_with(|| Box::new(super::regex::Regex::new(t).ok().unwrap())).matches(line),
        }
    }
    /// Where the block that starts at `p` ends: the next line that starts one.
    pub unsafe fn block_end(&mut self, s: &'static Starts, p: *const u8, end: *const u8) -> *const u8 {
        match s {
            Starts::Text(n, _) => {
                let q = n.find(p, end);
                if q < end { q.add(1) } else { end }
            }
            Starts::Like(t) => {
                let r = self.like.get_or_insert_with(|| Box::new(super::regex::Regex::new(t).ok().unwrap()));
                let mut q = p;
                loop {
                    q = find1(q, end, b'\n');
                    if q >= end || q.add(1) >= end {
                        return end;
                    }
                    q = q.add(1);
                    let e = find1(q, end, b'\n');
                    if r.matches(std::slice::from_raw_parts(q, e.offset_from(q) as usize)) {
                        return q;
                    }
                }
            }
        }
    }
    #[inline(always)]
    fn scans(&self) -> bool {
        matches!(self.plan, Plan::Scan(_))
    }
    /// The next record's words into `out`. `Ok(false)` at the end.
    #[inline(always)]
    pub unsafe fn next<const L: u8>(&mut self, a: &mut Arena) -> Result<bool, (String, *const u8)> {
        if let Some((c, i)) = &mut self.kept {
            if *i == c.rows {
                return Ok(false);
            }
            c.row(*i, self.out);
            *i += 1;
            return Ok(true);
        }
        loop {
            // Blank lines are skipped everywhere but in `lines`. White space at the start of a row or line
            // belongs to it; it may even be an empty first column.
            if let Plan::Csv { .. } | Plan::Scan(_) = self.plan {
                while self.p < self.end && *self.p <= b' ' {
                    let mut q = self.p;
                    while q < self.end && *q <= b' ' && *q != b'\n' && (*q != self.sep || self.scans()) {
                        q = q.add(1);
                    }
                    if q < self.end && *q != b'\n' || q > self.p && *self.p != b'\r' && !self.scans() && self.cols.len() == 1 {
                        break;
                    }
                    self.p = q.add((q < self.end) as usize);
                }
            } else if !matches!(self.plan, Plan::Lines(_) | Plan::Blocks(_)) {
                while self.p < self.end && (*self.p <= b' ' || self.doc && *self.p == b',') {
                    self.p = self.p.add(1);
                }
            }
            if self.p < self.end {
                match self.plan {
                    Plan::Json(_, skip) => {
                        let start = self.p;
                        if self.far < start || self.far > start.wrapping_add(1 << 13) {
                            self.far = start;
                        }
                        while self.far < start.wrapping_add(2048) {
                            ahead(self.far);
                            self.far = self.far.wrapping_add(64);
                        }
                        let r = match self.json.object(0, start, self.end, self.out, a) {
                            Ok(q) if self.doc => {
                                self.p = q;
                                return Ok(true);
                            }
                            Ok(q) => {
                                // A line that was cut short must not take the next one with it.
                                let nl = find1(start, q, b'\n');
                                let mut e = q;
                                while e < self.end && *e <= b' ' && *e != b'\n' {
                                    e = e.add(1);
                                }
                                if nl < q {
                                    (CUT.to_string(), nl)
                                } else if e < self.end && *e != b'\n' {
                                    ("each line should hold one JSON object, and something follows this one".into(), e)
                                } else {
                                    self.p = e;
                                    return Ok(true);
                                }
                            }
                            Err(b) => {
                                let nl = find1(start, self.end, b'\n');
                                if !self.doc && b.at > nl { (CUT.to_string(), nl) } else { (b.what, b.at) }
                            }
                        };
                        if !*skip || self.doc {
                            return Err(r);
                        }
                        self.step_over(start);
                        continue;
                    }
                    Plan::Lines(need) => {
                        let mut from = self.p;
                        if need.len() > 0 {
                            from = need.find(self.p, self.end);
                            if from >= self.end {
                                self.p = self.end;
                                continue;
                            }
                            self.p = line_start(self.p, from);
                        }
                        let e = find1(from, self.end, b'\n');
                        let mut n = e.offset_from(self.p) as usize;
                        if n > 0 && *self.p.add(n - 1) == b'\r' {
                            n -= 1;
                        }
                        *self.out = self.p as i64;
                        *self.out.add(1) = n as i64;
                        self.p = if e < self.end { e.add(1) } else { e };
                        return Ok(true);
                    }
                    Plan::Blocks(s) => {
                        let e = self.block_end(s, self.p, self.end);
                        let mut n = e.offset_from(self.p) as usize;
                        while n > 0 && matches!(*self.p.add(n - 1), b'\n' | b'\r') {
                            n -= 1;
                        }
                        *self.out = self.p as i64;
                        *self.out.add(1) = n as i64;
                        self.p = e;
                        return Ok(true);
                    }
                    Plan::Csv { cols, defaults, skip } => {
                        let start = self.p;
                        for (i, d) in defaults.iter().enumerate() {
                            *self.out.add(i) = *d;
                        }
                        if self.ix.at != start {
                            self.ix.start::<L>(start);
                        }
                        if !byte_wise() && self.row::<L>() {
                            return Ok(true);
                        }
                        // Something unusual: read this row byte by byte, which also finds the error
                        // if there is one.
                        self.p = start;
                        self.ix.at = std::ptr::null();
                        match self.csv(cols, defaults, a) {
                            Err(e) if *skip && e.0 != RECUT => {
                                self.step_over(start);
                                continue;
                            }
                            r => return r,
                        }
                    }
                    Plan::Scan(pat) => {
                        let s = self.p;
                        if let Some(f) = pat.code {
                            let r = f(s, self.end, self.out);
                            if r != 0 {
                                self.p = ((r & !super::pat::MISS) as *const u8).add(1);
                                if r & super::pat::MISS == 0 {
                                    return Ok(true);
                                }
                                self.pass(s);
                                continue;
                            }
                        }
                        let (ok, e) = match if pat.few && !byte_wise() { pat.marked::<L>(s, self.end, self.out) } else { None } {
                            Some(x) => x,
                            None => pat.read(s, self.end, self.out),
                        };
                        self.p = if e < self.end { e.add(1) } else { e };
                        if ok {
                            return Ok(true);
                        }
                        self.step_over(s);
                        continue;
                    }
                }
            }
            match self.todo.pop() {
                Some(m) => {
                    self.p = self.header(&m).map_err(|e| (e, m.ptr))?;
                    self.end = m.ptr.add(m.len);
                    if let Plan::Json(..) = self.plan {
                        let l = layout(m.bytes(), None).map_err(|b| (b.what, b.at))?;
                        self.p = m.ptr.add(l.lo);
                        self.end = m.ptr.add(l.hi);
                        self.doc = l.doc;
                    }
                    self.at = -1;
                }
                None => return Ok(false),
            }
        }
    }

    #[inline(always)]
    fn pass(&mut self, s: *const u8) {
        if self.skipped == 0 {
            self.first_skipped = s;
        }
        self.skipped += 1;
    }
    /// Counts the record that starts at `s` as skipped and goes on after its line.
    #[cold]
    #[inline(never)]
    unsafe fn step_over(&mut self, s: *const u8) {
        self.pass(s);
        let e = find1(s, self.end, b'\n');
        self.p = if e < self.end { e.add(1) } else { e };
    }

    /// A CSV row by its index of commas and line ends. False if it holds anything out of the ordinary.
    #[inline(always)]
    unsafe fn row<const L: u8>(&mut self) -> bool {
        let end = self.end;
        let mut q = self.p;
        let n = self.want.len();
        self.empty = 0;
        let mut last = false;
        for i in 0..n {
            let (skip, ty, slot, opt) = *self.want.get_unchecked(i);
            if skip > 0 {
                let c = self.ix.comma::<L>(skip, end);
                if c.is_null() {
                    return false;
                }
                q = c.add(1);
            }
            last = i + 1 == n && self.rest == 0;
            let d = if last { self.ix.line::<L>(end) } else { self.ix.comma::<L>(1, end) };
            if d.is_null() {
                return false;
            }
            let mut len = d.offset_from(q) as usize;
            if last && len > 0 && *d.sub(1) == b'\r' {
                len -= 1;
            }
            let o = self.out.add(slot);
            let mut s = q;
            if *q == b'"' && len > 0 {
                // Quotes inside quotes are left to the slow reader.
                if len < 2 || *q.add(len - 1) != b'"' || find1(q.add(1), q.add(len - 1), b'"') != q.add(len - 1) {
                    return false;
                }
                s = q.add(1);
                len -= 2;
            }
            if ty == STR {
                *o = s as i64;
                *o.add(1) = len as i64;
            } else if len == 0 {
                if !opt {
                    return false;
                }
                self.empty |= 1 << (self.want_id[i] & 63);
            } else if ty == INT {
                match int_in(s, len) { Some(v) => *o = v, None => return false }
            } else if ty == FLOAT {
                match float_in(s, len) { Some(v) => *o = v.to_bits() as i64, None => return false }
            } else {
                match number(std::slice::from_raw_parts(s, len), ty) { Some(v) => *o = v, None => return false }
            }
            q = d.add(1);
        }
        if !last {
            if self.rest > 1 && self.ix.comma::<L>(self.rest - 1, end).is_null() {
                return false;
            }
            let d = self.ix.line::<L>(end);
            if d.is_null() {
                return false;
            }
            q = d.add(1);
        }
        self.p = q;
        self.ix.at = q;
        true
    }

    #[inline(never)]
    unsafe fn csv(&mut self, cols: &[(String, Ty, usize, bool)], defaults: &[i64], a: &mut Arena) -> Result<bool, (String, *const u8)> {
        std::ptr::copy_nonoverlapping(defaults.as_ptr(), self.out, defaults.len());
        self.empty = 0;
        let mut q = self.p;
        let sep = self.sep;
        let n = self.cols.len();
        for i in 0..n {
            let k = *self.cols.as_ptr().add(i);
            let start = q;
            // Numbers are read in place; the check after them catches quotes and junk.
            let mut done = false;
            if k >= 0 {
                let c = &*cols.as_ptr().add(k as usize);
                let o = self.out.add(c.2);
                if c.1 == INT {
                    if let Some((v, e)) = parse_int(q) {
                        if (*e == sep || matches!(*e, b'\n' | b'\r')) || e >= self.end {
                            *o = v;
                            q = e;
                            done = true;
                        }
                    }
                } else if c.1 == FLOAT {
                    if let Some((v, e)) = parse_float(q) {
                        if (*e == sep || matches!(*e, b'\n' | b'\r')) || e >= self.end {
                            *o = v.to_bits() as i64;
                            q = e;
                            done = true;
                        }
                    }
                }
            }
            if !done {
                let (s, len);
                if *q == b'"' {
                    let s0 = q.add(1);
                    let mut e = s0;
                    let mut dbl = false;
                    loop {
                        e = find1(e, self.end, b'"');
                        if e >= self.end {
                            // The file was cut inside a field: the cuts have to be chosen with care.
                            return Err((if self.more { RECUT } else { "this quoted field is never closed" }.into(), start));
                        }
                        if *e.add(1) == b'"' {
                            dbl = true;
                            e = e.add(2);
                            continue;
                        }
                        break;
                    }
                    let raw = std::slice::from_raw_parts(s0, e.offset_from(s0) as usize);
                    q = e.add(1);
                    if dbl && k >= 0 {
                        let d = a.alloc(raw.len());
                        let mut m = 0;
                        let mut j = 0;
                        while j < raw.len() {
                            *d.add(m) = raw[j];
                            m += 1;
                            j += if raw[j] == b'"' { 2 } else { 1 };
                        }
                        s = d as *const u8;
                        len = m;
                    } else {
                        s = s0;
                        len = raw.len();
                    }
                } else {
                    let e = find2(q, self.end, sep, b'\n');
                    s = q;
                    let mut l = e.offset_from(q) as usize;
                    q = e;
                    if l > 0 && *q == b'\n' && *s.add(l - 1) == b'\r' {
                        l -= 1;
                    }
                    len = l;
                }
                if k >= 0 {
                    let c = &cols[k as usize];
                    let o = self.out.add(c.2);
                    let t = std::slice::from_raw_parts(s, len);
                    if c.1 == STR {
                        *o = s as i64;
                        *o.add(1) = len as i64;
                    } else if len == 0 {
                        if c.3 {
                            return Err((format!("column `{}` is empty here, and the field has no default", c.0), start));
                        }
                        self.empty |= 1 << (k & 63);
                    } else {
                        match number(t, c.1) {
                            Some(v) => *o = v,
                            None => return Err((format!("column `{}` should be {}; read it as `str` and use `int_or` if some rows hold other text", c.0, if c.1 == INT { "a whole number" } else if c.1 == FLOAT { "a number" } else { "true or false" }), start)),
                        }
                    }
                }
            }
            if q < self.end && *q == b'\r' {
                q = q.add(1);
            }
            if i + 1 < n {
                if q >= self.end || *q != sep {
                    return Err((format!("this row has {} columns and the header has {}", i + 1, n), self.p));
                }
                q = q.add(1);
            }
        }
        if q < self.end {
            if *q != b'\n' {
                return Err((format!("this row has more than the header's {} columns", n), self.p));
            }
            q = q.add(1);
        }
        self.p = q;
        Ok(true)
    }
}

/// Tests set `SANGAM_SLOW_CSV` to read every row byte by byte and compare.
#[inline(always)]
pub fn byte_wise() -> bool {
    use std::sync::OnceLock;
    static H: OnceLock<bool> = OnceLock::new();
    *H.get_or_init(|| std::env::var_os("SANGAM_SLOW_CSV").is_some())
}

/// Where the commas and line ends of a CSV file are, 64 bytes at a time, leaving out those in quotes.
struct Index {
    /// Where the next row starts, if this index is at that point.
    at: *const u8,
    base: *const u8,
    sep: u8,
    commas: u64,
    lines: u64,
    /// All ones when the next block starts inside quotes.
    inside: u64,
    /// 1 if the block before ended in a comma, line end or quote; and if it ended by closing a quote.
    edge: u64,
    closed: u64,
}
impl Index {
    fn none() -> Index {
        Index { at: std::ptr::null(), base: std::ptr::null(), sep: b',', commas: 0, lines: 0, inside: 0, edge: 0, closed: 0 }
    }
    #[inline(always)]
    unsafe fn start<const L: u8>(&mut self, p: *const u8) {
        self.inside = 0;
        self.edge = 1;
        self.closed = 0;
        self.block::<L>(p);
    }
    /// Reads the block at `p`. False, and an empty index, if quotes need a closer look.
    #[inline(always)]
    unsafe fn block<const L: u8>(&mut self, p: *const u8) -> bool {
        self.base = p;
        ahead(p);
        let [c, n, q] = which::<L, 3>(p, [self.sep, b'\n', b'"']);
        if q | self.inside | self.closed == 0 {
            self.commas = c;
            self.lines = n;
            self.edge = (c | n) >> 63;
            return true;
        }
        // Ones from each opening quote up to its closing one.
        let mut i = q;
        for s in [1, 2, 4, 8, 16, 32] {
            i ^= i << s;
        }
        let i = i ^ self.inside;
        self.inside = ((i as i64) >> 63) as u64;
        self.commas = c & !i;
        self.lines = n & !i;
        let (open, close) = (q & i, q & !i);
        // Quotes open at the start of a field and close at its end; two in a row stand for one.
        let marks = self.commas | self.lines | q;
        let before = marks << 1 | self.edge;
        let after = close << 1 | self.closed;
        let [r] = which::<L, 1>(p, [b'\r']);
        self.edge = marks >> 63;
        self.closed = close >> 63;
        if open & !before | after & !(marks | r) != 0 {
            // Nothing here, and nothing after it either.
            self.commas = 0;
            self.lines = 0;
            self.base = (usize::MAX - 128) as *const u8;
            return false;
        }
        true
    }
    /// Passes `k` commas of the same line and returns the last one, or null.
    #[inline(always)]
    unsafe fn comma<const L: u8>(&mut self, mut k: u32, end: *const u8) -> *const u8 {
        loop {
            // Those before the line end.
            let c = self.commas & (self.lines & self.lines.wrapping_neg()).wrapping_sub(1);
            if k == 1 && c != 0 {
                self.commas &= self.commas - 1;
                return self.base.add(c.trailing_zeros() as usize);
            }
            let n = c.count_ones();
            if n >= k {
                let mut m = c;
                for _ in 1..k {
                    m &= m - 1;
                }
                let b = m.trailing_zeros();
                self.commas &= !1u64 << b;
                return self.base.add(b as usize);
            }
            k -= n;
            let p = self.base.wrapping_add(64);
            if self.lines != 0 || p >= end || !self.block::<L>(p) {
                return std::ptr::null();
            }
        }
    }
    /// The line end, or null if a comma comes first.
    #[inline(always)]
    unsafe fn line<const L: u8>(&mut self, end: *const u8) -> *const u8 {
        loop {
            if self.lines != 0 {
                let b = self.lines & self.lines.wrapping_neg();
                if self.commas & (b - 1) != 0 {
                    return std::ptr::null();
                }
                let p = self.base.add(b.trailing_zeros() as usize);
                self.lines ^= b;
                return if p < end { p } else { std::ptr::null() };
            }
            let p = self.base.wrapping_add(64);
            if self.commas != 0 || p >= end || !self.block::<L>(p) {
                return std::ptr::null();
            }
        }
    }
}

/// One field of a pattern and the text that ends it.
pub struct Step {
    /// `VOID` for `{}`.
    pub ty: Ty,
    pub slot: usize,
    /// The text after the field; empty for the rest of the line.
    pub text: Vec<u8>,
    /// Its first eight bytes as a number, and which bits of that count.
    head: u64,
    mask: u64,
    /// Which of the pattern's `first` bytes the text starts with; 3 for the rest of the line.
    kind: usize,
    /// The text can't start inside a number, so a number is read first and the text expected after it.
    direct: bool,
}
pub struct Pattern {
    /// The pattern as it was written, to tell it from others.
    pub source: String,
    prefix: Vec<u8>,
    /// The first bytes of all texts, if there are at most three different ones, and a line end.
    first: [u8; 4],
    few: bool,
    steps: Vec<Step>,
    /// The pattern ends in text, which must end the line.
    closed: bool,
    /// Machine code that reads a line.
    code: Option<super::pat::LineFn>,
}
impl Pattern {
    fn new(p: &[PatPart], cols: &[(String, Ty, usize, bool)]) -> Pattern {
        let source = format!("{:?}", p);
        let mut p = p;
        let mut prefix = vec![];
        if let Some((PatPart::Text(t), rest)) = p.split_first() {
            prefix = t.as_bytes().to_vec();
            p = rest;
        }
        let closed = p.is_empty() || matches!(p.last(), Some(PatPart::Text(_)));
        let steps = p.chunks(2).map(|c| {
            let (ty, slot) = match c[0] { PatPart::Field(k) => (cols[k].1, cols[k].2), _ => (VOID, 0) };
            let text = match c.get(1) { Some(PatPart::Text(t)) => t.as_bytes().to_vec(), _ => vec![] };
            let mut h = [0u8; 8];
            let n = text.len().min(8);
            h[..n].copy_from_slice(&text[..n]);
            let direct = text.first().is_none_or(|c| !matches!(c, b'0'..=b'9' | b'.' | b'-' | b'+' | b'e' | b'E'));
            Step { ty, slot, head: u64::from_le_bytes(h), mask: if n == 8 { !0 } else { (1 << (n * 8)) - 1 }, text, direct, kind: 3 }
        }).collect();
        let mut steps: Vec<Step> = steps;
        let mut first = [b'\n'; 4];
        let mut n = 0;
        for s in steps.iter_mut().filter(|s| !s.text.is_empty()) {
            s.kind = first[..n.min(3)].iter().position(|c| *c == s.text[0]).unwrap_or_else(|| {
                if n < 3 {
                    first[n] = s.text[0];
                }
                n += 1;
                n - 1
            });
        }
        let code = if byte_wise() { None } else { super::pat::compile(&prefix, &steps, closed, level()) };
        Pattern { source, prefix, steps, closed, first, few: n <= 3, code }
    }
    /// Does the text of `s` stand at `q`, inside the line? A line end is never part of it.
    #[inline(always)]
    unsafe fn at(s: &Step, q: *const u8, end: *const u8) -> bool {
        (q as *const u64).read_unaligned() & s.mask == s.head && q.add(s.text.len()) <= end && (s.text.len() <= 8 || std::slice::from_raw_parts(q.add(8), s.text.len() - 8) == &s.text[8..])
    }
    /// Where each of the `first` bytes stands in 128 bytes. (A closure wouldn't get the caller's vectors.)
    #[inline(always)]
    unsafe fn look<const L: u8>(&self, q: *const u8) -> [u128; 4] {
        let (a, b) = (which::<L, 4>(q, self.first), which::<L, 4>(q.add(64), self.first));
        let mut r = [0; 4];
        for i in 0..4 {
            r[i] = a[i] as u128 | (b[i] as u128) << 64;
        }
        r
    }
    /// Like `read`, but looks for the ends of fields in bit masks of 128 bytes at a time. Most lines
    /// fit. Going from one field to the next then takes a few steps on bits and no memory access.
    /// `None` if the line needs `read` after all.
    #[inline(always)]
    unsafe fn marked<const L: u8>(&self, p: *const u8, end: *const u8, out: *mut i64) -> Option<(bool, *const u8)> {
        let m = self.look::<L>(p);
        let nl = m[3];
        if nl == 0 || p.add(nl.trailing_zeros() as usize) >= end || !self.prefix.is_empty() {
            return None;
        }
        let e = p.add(nl.trailing_zeros() as usize);
        // Only this line's bytes, the line end included.
        let line = nl ^ (nl - 1);
        let mut o = 0u32;
        for s in &self.steps {
            let k = (m[s.kind] | nl) & line & (!0u128 << o);
            let c = k.trailing_zeros();
            let (q, mut c2) = (p.add(o as usize), p.add(c as usize));
            if s.kind < 3 {
                if c2 == e {
                    return Some((false, e));
                }
                if !Self::at(s, c2, end) {
                    return None;
                }
            } else if c > o && *c2.sub(1) == b'\r' {
                c2 = c2.sub(1);
            }
            let len = c2.offset_from(q) as usize;
            let w = out.add(s.slot);
            if s.ty == STR {
                *w = q as i64;
                *w.add(1) = len as i64;
            } else if s.ty == INT {
                match int_in(q, len) { Some(v) => *w = v, None => return Some((false, e)) }
            } else if s.ty == FLOAT {
                match float_in(q, len) { Some(v) => *w = v.to_bits() as i64, None => return Some((false, e)) }
            }
            o = c + s.text.len() as u32;
        }
        let q = p.add(o as usize);
        Some((!self.closed || q == e || q.add(1) == e && *q == b'\r', e))
    }
    /// Reads the line at `p` into `out`. Says whether it matched, and where the line ends.
    #[inline(never)]
    unsafe fn read(&self, p: *const u8, end: *const u8, out: *mut i64) -> (bool, *const u8) {
        let mut q = p;
        let n = self.prefix.len();
        if n > 0 {
            if p.add(n) > end || std::slice::from_raw_parts(p, n) != &self.prefix[..] {
                return (false, find1(p, end, b'\n'));
            }
            q = q.add(n);
        }
        for s in &self.steps {
            let start = q;
            let mut num = 0i64;
            let mut stop = std::ptr::null();
            if !s.direct && !s.text.is_empty() {
                // Found by its end, below.
            } else if s.ty == INT {
                match parse_int(q) {
                    Some((v, x)) => (num, stop) = (v, x),
                    None => return (false, find1(q, end, b'\n')),
                }
            } else if s.ty == FLOAT {
                match parse_float(q) {
                    Some((v, x)) => (num, stop) = (v.to_bits() as i64, x),
                    None => return (false, find1(q, end, b'\n')),
                }
            }
            if s.text.is_empty() {
                // The rest of the line.
                let e = find1(q, end, b'\n');
                let e2 = if e > q && *e.sub(1) == b'\r' { e.sub(1) } else { e };
                if s.ty == STR {
                    *out.add(s.slot) = start as i64;
                    *out.add(s.slot + 1) = e2.offset_from(start) as i64;
                } else if s.ty != VOID {
                    *out.add(s.slot) = num;
                    if stop != e2 {
                        return (false, e);
                    }
                }
                return (true, e);
            }
            if s.direct && !stop.is_null() {
                if stop >= end || !Self::at(s, stop, end) {
                    return (false, find1(q, end, b'\n'));
                }
                *out.add(s.slot) = num;
                q = stop.add(s.text.len());
                continue;
            }
            let c0 = s.text[0];
            let mut c = q;
            loop {
                c = find2(c, end, c0, b'\n');
                if c >= end || *c == b'\n' {
                    return (false, c);
                }
                if Self::at(s, c, end) {
                    break;
                }
                c = c.add(1);
            }
            if s.ty == STR {
                *out.add(s.slot) = start as i64;
                *out.add(s.slot + 1) = c.offset_from(start) as i64;
            } else if s.ty != VOID {
                let n = c.offset_from(start) as usize;
                match if s.ty == INT { int_in(start, n) } else { float_in(start, n).map(|v| v.to_bits() as i64) } {
                    Some(v) => *out.add(s.slot) = v,
                    None => return (false, find1(c, end, b'\n')),
                }
            }
            q = c.add(s.text.len());
        }
        // Text at the end of the pattern must reach the end of the line.
        let e = find1(q, end, b'\n');
        (!self.closed || q == e || q.add(1) == e && *q == b'\r', e)
    }
}

pub fn number(t: &[u8], ty: Ty) -> Option<i64> {
    let s = std::str::from_utf8(t).ok()?.trim();
    match ty {
        INT => s.parse::<i64>().ok(),
        FLOAT => s.parse::<f64>().ok().map(|f| f.to_bits() as i64),
        _ => match s {
            "true" | "True" | "TRUE" | "1" => Some(1),
            "false" | "False" | "FALSE" | "0" => Some(0),
            _ => None,
        },
    }
}
/// How a name with signs in it is written in a program: `Date/Time` is `Date_Time`, `Growth (%)` is `Growth`,
/// `2nd` is `_2nd`.
pub fn spell(n: &str) -> String {
    let sign = |c: char| !c.is_ascii_alphanumeric() && c != '_';
    let mut o = String::new();
    let mut last = false;
    for c in n.trim_matches(sign).chars() {
        if !sign(c) {
            o.push(c);
        } else if !last {
            o.push('_');
        }
        last = sign(c);
    }
    if o.starts_with(|c: char| c.is_ascii_digit()) {
        o.insert(0, '_');
    }
    o
}
/// Whether the field `f` can stand for the name `n`: by `spell`, or with a `_` for every sign.
pub fn alike(n: &str, f: &str) -> bool {
    spell(n) == f || n.len() == f.len() && n.bytes().zip(f.bytes()).all(|(x, y)| if x.is_ascii_alphanumeric() { x == y } else { y == b'_' })
}
/// The columns' names, what separates them, and where the first row starts. The separator is the one that cuts
/// the first rows into as many pieces as the header, or else the first of these that the header holds.
pub fn csv_head(b: &[u8]) -> (Vec<String>, char, usize) {
    let row = |at: usize| unsafe { row_end(b.as_ptr().add(at), b.as_ptr().add(at), b.as_ptr().add(b.len())).offset_from(b.as_ptr()) as usize };
    let mut e = row(0);
    if e - b.iter().position(|c| *c == b'\n').map_or(b.len(), |i| i + 1) > 4096 {
        // A quote that is never closed.
        e = b.iter().position(|c| *c == b'\n').map_or(b.len(), |i| i + 1);
    }
    let text = |r: &[u8]| String::from_utf8_lossy(r).trim_end_matches(['\n', '\r']).to_string();
    let head = text(&b[..e]);
    let can: Vec<(char, usize)> = [',', '\t', ';', '|'].into_iter().map(|s| (s, split_csv(&head, s).len())).filter(|x| x.1 > 1).collect();
    let mut best = can.first().copied().unwrap_or((',', 1));
    if can.len() > 1 {
        let mut rows = vec![];
        let mut at = e;
        while at < b.len() && rows.len() < 20 && at < e + (1 << 16) {
            let n = row(at);
            rows.push(text(&b[at..n.min(at + (1 << 16))]));
            at = n;
        }
        let fit = |c: &(char, usize)| rows.iter().filter(|r| split_csv(r, c.0).len() == c.1).count();
        for c in &can[1..] {
            if fit(c) > fit(&best) {
                best = *c;
            }
        }
    }
    (split_csv(&head, best.0), best.0, e)
}
pub fn split_csv(s: &str, sep: char) -> Vec<String> {
    let mut v = vec![];
    let mut cur = String::new();
    let mut q = false;
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '"' if q && it.peek() == Some(&'"') => {
                cur.push('"');
                it.next();
            }
            '"' => q = !q,
            c if c == sep && !q => v.push(std::mem::take(&mut cur)),
            c => cur.push(c),
        }
    }
    v.push(cur);
    v
}

/// Fields with a default hide a misspelled name: every record gives the default. So say it when the first
/// part of the file holds no such field at all.
pub fn unseen(ctx: &Ctx, plan: &'static Plan, path: &str, m: &Map) {
    let same = |a: &str, b: &str| a.len() == b.len() && a.bytes().zip(b.bytes()).all(|(x, y)| x == y || y == b'_' && !x.is_ascii_alphanumeric());
    let b = &m.bytes()[..m.len.min(64 << 20)];
    let (gone, have): (Vec<&str>, Vec<String>) = match plan {
        Plan::Json(s, _) => {
            // Is there a key like that anywhere, at any depth?
            let is = |f: &str| {
                let head = format!("\"{}", f.split('_').next().unwrap_or(""));
                let mut at = 0;
                loop {
                    let k = super::f::find(&b[at..], head.as_bytes());
                    if k < 0 {
                        return false;
                    }
                    at += k as usize + 1;
                    if b.len() >= at + f.len() + 1 && b[at + f.len()] == b'"' && same(&String::from_utf8_lossy(&b[at..at + f.len()]), f) {
                        return true;
                    }
                }
            };
            let mut gone: Vec<&str> = s[0].fields.iter().enumerate().filter(|(i, _)| s[0].required >> i & 1 == 0).map(|f| f.1.name.as_str()).filter(|f| !is(f)).collect();
            let mut have = vec![];
            if !gone.is_empty() {
                let from = b.iter().position(|c| *c == b'{').unwrap_or(b.len());
                super::share::top(&b[from..b.len().min(from + (1 << 20))], &mut |k, _| {
                    let k = String::from_utf8_lossy(k).into_owned();
                    if have.len() < 200 && !have.contains(&k) {
                        have.push(k);
                    }
                });
                gone.retain(|f| !have.iter().any(|h: &String| alike(h, f)));
            }
            (gone, have)
        }
        Plan::Csv { cols, .. } => {
            let have = csv_head(b).0;
            (cols.iter().filter(|c| !c.3 && !have.iter().any(|h| h.trim() == c.0 || alike(h.trim(), &c.0))).map(|c| c.0.as_str()).collect(), have)
        }
        _ => return,
    };
    if gone.is_empty() || !ctx.shared.told.lock().unwrap().insert(plan as *const Plan as usize) {
        return;
    }
    for f in gone {
        let near = crate::check::closest(f, have.iter().map(|s| s.as_str()));
        let hint = match near {
            Some(n) => format!("did you mean `{}`?", n),
            None => format!("it has {}", have.iter().take(30).map(|s| s.as_str()).collect::<Vec<_>>().join(", ")),
        };
        let part = if m.len > b.len() { "the first 64 MB of " } else { "" };
        eprintln!("note: found no `{}` in {}{}, so its default is used; {}", f, part, path, hint);
    }
}

/// "file:line: what" plus the start of the offending text.
pub fn locate(ctx: &Ctx, at: *const u8, what: &str) -> String {
    for s in &ctx.scanners {
        if let Some((m, _)) = &s.own {
            let path = unsafe { std::slice::from_raw_parts(s.path.0, s.path.1) };
            if let Some(t) = place(&String::from_utf8_lossy(path), *m, at, what) {
                return t;
            }
        }
    }
    if let Some(t) = super::file::Texts::with(|t| t.files.iter().find_map(|(path, m)| place(path, *m, at, what))) {
        return t;
    }
    let fs = ctx.shared.files.lock().unwrap();
    fs.iter().find_map(|(path, (m, _))| place(path, *m, at, what)).unwrap_or(what.to_string())
}
fn place(path: &str, m: Map, at: *const u8, what: &str) -> Option<String> {
    {
        let (b, e) = (m.ptr as usize, m.ptr as usize + m.len);
        if (at as usize) >= b && (at as usize) <= e {
            let off = at as usize - b;
            let d = m.bytes();
            let line = d[..off].iter().filter(|c| **c == b'\n').count() + 1;
            let ls = d[..off].iter().rposition(|c| *c == b'\n').map(|x| x + 1).unwrap_or(0);
            let end = d[off..].iter().position(|c| *c == b'\n').map(|x| x + off).unwrap_or(d.len());
            let txt = String::from_utf8_lossy(&d[off..end.min(off + 60)]).to_string();
            return Some(format!("{}:{}:{}: {} (at `{}`)", path, line, off - ls + 1, what, txt));
        }
    }
    None
}
#[allow(unused)]
fn unused(_: *mut Arr) {}
