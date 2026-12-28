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
    Scan { parts: Vec<PatPart>, fields: Vec<(String, Ty, usize)> },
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
                    SrcKind::Scan(p) => Plan::Scan { parts: p.clone(), fields: cols.into_iter().map(|c| (c.0, c.1, c.2)).collect() },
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
    /// CSV: what separates columns, and whether the file goes on after `end`.
    sep: u8,
    pub more: bool,
    /// Files still to read, last first, when used by a plain `for`.
    todo: Vec<Map>,
    json: Parser<'static>,
    /// CSV: for each column of the file, the wanted column it fills, or -1.
    cols: Vec<i32>,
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
        Scanner { out: buf.as_mut_ptr(), at: -1, buf, plan, p: std::ptr::null(), end: std::ptr::null(), todo: vec![], doc: false, sep: b',', more: false, json: Parser::new(sch), cols: vec![], skipped: 0, first_skipped: std::ptr::null(), rec }
    }
    pub fn files(&mut self, mut m: Vec<Map>) {
        m.reverse();
        self.todo = m;
    }
    pub fn range(&mut self, p: *const u8, end: *const u8) {
        self.p = p;
        self.end = end;
    }
    /// Reads a CSV header and says which columns are wanted. Returns the first byte after it.
    pub fn header(&mut self, m: &Map) -> Result<*const u8, String> {
        let b = m.bytes();
        let b0 = if b.starts_with(&[0xEF, 0xBB, 0xBF]) { 3 } else { 0 };
        let Plan::Csv { cols, .. } = self.plan else { return Ok(unsafe { m.ptr.add(b0) }) };
        let e = b.iter().position(|c| *c == b'\n').unwrap_or(b.len());
        let line = String::from_utf8_lossy(&b[b0..e]);
        let line = line.trim_end_matches('\r');
        // Commas, unless the header has none and another separator is there.
        self.sep = [',', '\t', ';', '|'].into_iter().find(|s| split_csv(line, *s).len() > 1).unwrap_or(',') as u8;
        let names: Vec<String> = split_csv(line, self.sep as char);
        self.cols = names.iter().map(|n| cols.iter().position(|c| c.0 == *n || c.0 == n.trim().replace([' ', '-', '.'], "_")).map(|i| i as i32).unwrap_or(-1)).collect();
        for (i, c) in cols.iter().enumerate() {
            if c.3 && !self.cols.contains(&(i as i32)) {
                return Err(format!("the CSV header has no column `{}`; its columns are {}", c.0, names.join(", ")));
            }
        }
        Ok(unsafe { m.ptr.add((e + 1).min(b.len())) })
    }

    /// The next record's words into `out`. `Ok(false)` at the end.
    #[inline(always)]
    pub unsafe fn next(&mut self, a: &mut Arena) -> Result<bool, (String, *const u8)> {
        loop {
            // Blank lines are skipped everywhere but in `lines`.
            if !matches!(self.plan, Plan::Lines(_)) {
                while self.p < self.end && (*self.p <= b' ' || self.doc && *self.p == b',') {
                    self.p = self.p.add(1);
                }
            }
            if self.p < self.end {
                match self.plan {
                    Plan::Json(_, skip) => {
                        let start = self.p;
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
                    Plan::Csv { cols, defaults, skip } => {
                        let start = self.p;
                        match self.csv(cols, defaults, a) {
                            Err(e) if *skip && e.0 != RECUT => {
                                self.step_over(start);
                                continue;
                            }
                            r => return r,
                        }
                    }
                    Plan::Scan { parts, fields } => {
                        let s = self.p;
                        let e = find1(s, self.end, b'\n');
                        self.p = if e < self.end { e.add(1) } else { e };
                        let e2 = if e > s && *e.sub(1) == b'\r' { e.sub(1) } else { e };
                        if self.pattern(parts, fields, s, e2) {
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

    /// Counts the record that starts at `s` as skipped and goes on after its line.
    #[cold]
    #[inline(never)]
    unsafe fn step_over(&mut self, s: *const u8) {
        if self.skipped == 0 {
            self.first_skipped = s;
        }
        self.skipped += 1;
        let e = find1(s, self.end, b'\n');
        self.p = if e < self.end { e.add(1) } else { e };
    }

    #[inline(always)]
    unsafe fn csv(&mut self, cols: &[(String, Ty, usize, bool)], defaults: &[i64], a: &mut Arena) -> Result<bool, (String, *const u8)> {
        std::ptr::copy_nonoverlapping(defaults.as_ptr(), self.out, defaults.len());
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

    #[inline(always)]
    unsafe fn pattern(&mut self, parts: &[PatPart], fields: &[(String, Ty, usize)], s: *const u8, e: *const u8) -> bool {
        let mut q = s;
        let mut i = 0;
        if let Some(PatPart::Text(t)) = parts.first() {
            if (e.offset_from(q) as usize) < t.len() || std::slice::from_raw_parts(q, t.len()) != t.as_bytes() {
                return false;
            }
            q = q.add(t.len());
            i = 1;
        }
        while i < parts.len() {
            let start = q;
            let mut after = e;
            let mut stop = e;
            if let Some(PatPart::Text(t)) = parts.get(i + 1) {
                let t = t.as_bytes();
                let mut c = q;
                loop {
                    c = find1(c, e, t[0]);
                    if c >= e {
                        return false;
                    }
                    if t.len() == 1 || e.offset_from(c) as usize >= t.len() && std::slice::from_raw_parts(c, t.len()) == t {
                        break;
                    }
                    c = c.add(1);
                }
                stop = c;
                after = c.add(t.len());
            }
            if let PatPart::Field(k) = parts[i] {
                let f = &*fields.as_ptr().add(k);
                let o = self.out.add(f.2);
                let len = stop.offset_from(start) as usize;
                if f.1 == STR {
                    *o = start as i64;
                    *o.add(1) = len as i64;
                } else if f.1 == INT {
                    match parse_int(start) {
                        Some((v, x)) if x == stop => *o = v,
                        _ => return false,
                    }
                } else {
                    match parse_float(start) {
                        Some((v, x)) if x == stop => *o = v.to_bits() as i64,
                        _ => return false,
                    }
                }
            }
            q = after;
            i += 2;
        }
        // Text at the end of the pattern must reach the end of the line.
        !matches!(parts.last(), Some(PatPart::Text(_))) || q == e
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
fn split_csv(s: &str, sep: char) -> Vec<String> {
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

/// "file:line: what" plus the start of the offending text.
pub fn locate(ctx: &Ctx, at: *const u8, what: &str) -> String {
    for (path, (m, _)) in ctx.shared.files.lock().unwrap().iter() {
        let (b, e) = (m.ptr as usize, m.ptr as usize + m.len);
        if (at as usize) >= b && (at as usize) <= e {
            let off = at as usize - b;
            let d = m.bytes();
            let line = d[..off].iter().filter(|c| **c == b'\n').count() + 1;
            let ls = d[..off].iter().rposition(|c| *c == b'\n').map(|x| x + 1).unwrap_or(0);
            let end = d[off..].iter().position(|c| *c == b'\n').map(|x| x + off).unwrap_or(d.len());
            let txt = String::from_utf8_lossy(&d[off..end.min(off + 60)]).to_string();
            return format!("{}:{}:{}: {} (at `{}`)", path, line, off - ls + 1, what, txt);
        }
    }
    what.to_string()
}
#[allow(unused)]
fn unused(_: *mut Arr) {}
