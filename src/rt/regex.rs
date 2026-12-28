//! Regular expressions, in time linear in the text.
//!
//! A pattern becomes a small program over bytes. Searching runs it as an automaton whose states are made
//! the first time they are needed: one pass forward finds where the leftmost match ends, one pass back
//! from there finds where it starts. Groups are then read out of that piece alone.
//!
//! Syntax: `. [a-z] [^a-z] \d \w \s \D \W \S \b \B ^ $ (..) (?:..) (?<name>..) | * + ? {m,n}`, a `?`
//! after a repeat for the shortest, and `(?i) (?m) (?s)` in front. `\d \w \s` mean ASCII, `.` and
//! `[^..]` take whole characters. A byte that isn't valid UTF-8 counts as one character, which `.`, `[^..]`,
//! `\W`, `\D` and `\S` match. Back references and look-around are errors: they can't be linear.

use std::collections::HashMap;

#[derive(Clone, Debug)]
enum Node {
    Empty,
    /// Sorted, separate ranges of characters.
    Set(Vec<(u32, u32)>),
    Cat(Vec<Node>),
    Alt(Vec<Node>),
    /// Body, least, most, longest first.
    Rep(Box<Node>, u32, Option<u32>, bool),
    Group(Box<Node>, usize),
    Look(Look),
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Look {
    TextStart,
    TextEnd,
    LineStart,
    LineEnd,
    Word,
    NotWord,
}
#[derive(Clone, Debug)]
enum Inst {
    Byte(u8, u8, u32),
    /// An ASCII character of this set, or else on to the third.
    Plain([u64; 2], u32, u32),
    /// Try the first, then the second.
    Split(u32, u32),
    Jump(u32),
    Save(usize, u32),
    Look(Look, u32),
    Match,
}

pub struct Error {
    pub at: usize,
    pub what: String,
}

struct Parse<'a> {
    s: &'a str,
    i: usize,
    names: Vec<Option<String>>,
    fold: bool,
    multi: bool,
    dot_all: bool,
    depth: usize,
}
const MAX: u32 = 0x10FFFF;
const DIGIT: &[(u32, u32)] = &[(48, 57)];
const WORD: &[(u32, u32)] = &[(48, 57), (65, 90), (95, 95), (97, 122)];
const SPACE: &[(u32, u32)] = &[(9, 13), (32, 32)];

fn tidy(mut v: Vec<(u32, u32)>) -> Vec<(u32, u32)> {
    v.sort();
    let mut o: Vec<(u32, u32)> = vec![];
    for (a, b) in v {
        match o.last_mut() {
            Some(l) if a <= l.1.saturating_add(1) => l.1 = l.1.max(b),
            _ => o.push((a, b)),
        }
    }
    o
}
fn not(v: &[(u32, u32)]) -> Vec<(u32, u32)> {
    let (mut o, mut at) = (vec![], 0);
    for (a, b) in tidy(v.to_vec()) {
        if a > at {
            o.push((at, a - 1));
        }
        at = b + 1;
    }
    if at <= MAX {
        o.push((at, MAX));
    }
    o
}

impl Parse<'_> {
    fn peek(&self) -> Option<char> {
        self.s[self.i..].chars().next()
    }
    fn next(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.i += c.len_utf8();
        Some(c)
    }
    fn eat(&mut self, t: &str) -> bool {
        let y = self.s[self.i..].starts_with(t);
        if y {
            self.i += t.len();
        }
        y
    }
    fn err<T>(&self, at: usize, what: impl Into<String>) -> Result<T, Error> {
        Err(Error { at, what: what.into() })
    }
    fn set(&self, v: Vec<(u32, u32)>) -> Node {
        let mut v = v;
        if self.fold {
            for (a, b) in v.clone() {
                for (lo, hi, d) in [(65u32, 90u32, 32i32), (97, 122, -32)] {
                    let (x, y) = (a.max(lo), b.min(hi));
                    if x <= y {
                        v.push(((x as i32 + d) as u32, (y as i32 + d) as u32));
                    }
                }
                // Other alphabets, for single characters.
                if a == b && a > 127 {
                    let c = char::from_u32(a).unwrap_or('a');
                    v.extend(c.to_lowercase().chain(c.to_uppercase()).map(|c| (c as u32, c as u32)));
                }
            }
        }
        Node::Set(tidy(v))
    }
    fn alt(&mut self) -> Result<Node, Error> {
        self.depth += 1;
        if self.depth > 100 {
            return self.err(self.i, "too many groups inside each other");
        }
        let mut v = vec![];
        loop {
            let mut c = vec![];
            while let Some(x) = self.peek() {
                if x == '|' || x == ')' {
                    break;
                }
                let a = self.atom()?;
                c.push(self.repeat(a)?);
            }
            v.push(if c.len() == 1 { c.pop().unwrap() } else if c.is_empty() { Node::Empty } else { Node::Cat(c) });
            if !self.eat("|") {
                break;
            }
        }
        self.depth -= 1;
        Ok(if v.len() == 1 { v.pop().unwrap() } else { Node::Alt(v) })
    }
    fn repeat(&mut self, mut a: Node) -> Result<Node, Error> {
        loop {
            let at = self.i;
            let (lo, hi) = match self.peek() {
                Some('*') => (0, None),
                Some('+') => (1, None),
                Some('?') => (0, Some(1)),
                Some('{') => {
                    // `{` that starts no count is a plain brace, as in Python.
                    let rest = &self.s[self.i + 1..];
                    let Some(e) = rest.find('}') else { return Ok(a) };
                    let (l, h) = match rest[..e].split_once(',') { Some((l, h)) => (l, Some(h)), None => (&rest[..e], None) };
                    let num = |x: &str| if x.is_empty() || x.len() > 6 || !x.bytes().all(|b| b.is_ascii_digit()) { None } else { x.parse::<u32>().ok() };
                    let lo = if l.is_empty() && h.is_some_and(|h| !h.is_empty()) { Some(0) } else { num(l) };
                    let Some(lo) = lo else { return Ok(a) };
                    let hi = match h {
                        None => Some(lo),
                        Some("") => None,
                        Some(h) => match num(h) { Some(h) => Some(h), None => return Ok(a) },
                    };
                    self.i += e + 2;
                    if hi.is_some_and(|h| h < lo) {
                        return self.err(at, "the most is less than the least here");
                    }
                    if lo > 1000 || hi.is_some_and(|h| h > 1000) {
                        return self.err(at, "a count can be 1000 at most");
                    }
                    (lo, hi)
                }
                _ => return Ok(a),
            };
            if self.i == at {
                self.i += 1;
            }
            let long = !self.eat("?");
            if self.peek() == Some('+') {
                return self.err(self.i, "`++` and `*+` aren't supported");
            }
            a = Node::Rep(Box::new(a), lo, hi, long);
        }
    }
    fn class(&mut self, c: char) -> Option<Vec<(u32, u32)>> {
        Some(match c {
            'd' => DIGIT.to_vec(),
            'w' => WORD.to_vec(),
            's' => SPACE.to_vec(),
            'D' => not(DIGIT),
            'W' => not(WORD),
            'S' => not(SPACE),
            _ => return None,
        })
    }
    /// The character an escape stands for. `c` comes after the backslash.
    fn escape(&mut self, c: char, at: usize) -> Result<u32, Error> {
        Ok(match c {
            'n' => 10,
            't' => 9,
            'r' => 13,
            'f' => 12,
            'v' => 11,
            '0' => 0,
            'x' | 'u' => {
                let n = if c == 'x' { 2 } else { 4 };
                let h = if self.eat("{") {
                    let e = self.s[self.i..].find('}').unwrap_or(0);
                    let h = &self.s[self.i..self.i + e];
                    self.i += e + 1;
                    h
                } else {
                    let h = self.s[self.i..].get(..n).unwrap_or("");
                    self.i += h.len();
                    h
                };
                match u32::from_str_radix(h, 16).ok().filter(|h| *h <= MAX) {
                    Some(h) => h,
                    None => return self.err(at, "expected a character's number in hex, as in `\\x41`"),
                }
            }
            '1'..='9' => return self.err(at, "back references aren't supported: they can take time that grows without limit"),
            c if c.is_ascii_alphabetic() => return self.err(at, format!("there is no `\\{}` here", c)),
            c => c as u32,
        })
    }
    fn atom(&mut self) -> Result<Node, Error> {
        let at = self.i;
        let c = self.next().unwrap();
        Ok(match c {
            '.' => Node::Set(if self.dot_all { vec![(0, MAX)] } else { vec![(0, 9), (11, MAX)] }),
            '^' => Node::Look(if self.multi { Look::LineStart } else { Look::TextStart }),
            '$' => Node::Look(if self.multi { Look::LineEnd } else { Look::TextEnd }),
            '[' => return self.bracket(at),
            '(' => {
                let mut id = None;
                if self.eat("?") {
                    if self.eat("P<") || (!self.s[self.i..].starts_with("<=") && !self.s[self.i..].starts_with("<!") && self.eat("<")) {
                        let e = self.s[self.i..].find('>').unwrap_or(0);
                        let n = self.s[self.i..self.i + e].to_string();
                        if n.is_empty() || !n.chars().all(|c| c.is_alphanumeric() || c == '_') {
                            return self.err(at, "expected a group's name, as in `(?<year>\\d+)`");
                        }
                        self.i += e + 1;
                        self.names.push(Some(n));
                        id = Some(self.names.len());
                    } else if !self.eat(":") {
                        let e = self.s[self.i..].find([')', ':']).unwrap_or(0);
                        let f = &self.s[self.i..self.i + e];
                        if f.is_empty() || !f.chars().all(|c| "ims".contains(c)) {
                            return self.err(at, "`(?` can start `(?:..)`, `(?<name>..)` and the flags `(?i)`, `(?m)`, `(?s)`; look-ahead and look-behind aren't supported");
                        }
                        let old = (self.fold, self.multi, self.dot_all);
                        self.fold |= f.contains('i');
                        self.multi |= f.contains('m');
                        self.dot_all |= f.contains('s');
                        self.i += e;
                        if self.eat(")") {
                            return Ok(Node::Empty);
                        }
                        self.i += 1;
                        let n = self.alt()?;
                        (self.fold, self.multi, self.dot_all) = old;
                        if !self.eat(")") {
                            return self.err(at, "this `(` is never closed");
                        }
                        return Ok(n);
                    }
                } else {
                    self.names.push(None);
                    id = Some(self.names.len());
                }
                let old = (self.fold, self.multi, self.dot_all);
                let n = self.alt()?;
                (self.fold, self.multi, self.dot_all) = old;
                if !self.eat(")") {
                    return self.err(at, "this `(` is never closed");
                }
                match id {
                    Some(i) => Node::Group(Box::new(n), i),
                    None => n,
                }
            }
            '*' | '+' | '?' => return self.err(at, format!("nothing comes before this `{}`; write `\\{}` for the character", c, c)),
            '\\' => {
                let Some(e) = self.next() else { return self.err(at, "nothing follows this backslash") };
                match e {
                    'b' => Node::Look(Look::Word),
                    'B' => Node::Look(Look::NotWord),
                    'A' => Node::Look(Look::TextStart),
                    'z' | 'Z' => Node::Look(Look::TextEnd),
                    _ => match self.class(e) {
                        Some(v) => Node::Set(v),
                        None => {
                            let c = self.escape(e, at)?;
                            self.set(vec![(c, c)])
                        }
                    },
                }
            }
            c => self.set(vec![(c as u32, c as u32)]),
        })
    }
    fn bracket(&mut self, at: usize) -> Result<Node, Error> {
        let neg = self.eat("^");
        let mut v = vec![];
        let mut first = true;
        loop {
            let here = self.i;
            let Some(c) = self.next() else { return self.err(at, "this `[` is never closed") };
            if c == ']' && !first {
                break;
            }
            first = false;
            if c == '[' && self.eat(":") {
                let e = self.s[self.i..].find(":]").unwrap_or(0);
                let n = self.s[self.i..self.i + e].to_string();
                v.extend(match n.as_str() {
                    "alpha" => vec![(65, 90), (97, 122)],
                    "digit" => DIGIT.to_vec(),
                    "alnum" => vec![(48, 57), (65, 90), (97, 122)],
                    "space" => SPACE.to_vec(),
                    "upper" => vec![(65, 90)],
                    "lower" => vec![(97, 122)],
                    "punct" => vec![(33, 47), (58, 64), (91, 96), (123, 126)],
                    "xdigit" => vec![(48, 57), (65, 70), (97, 102)],
                    _ => return self.err(here, "this isn't a class: `[:alpha:]`, `[:digit:]`, `[:alnum:]`, `[:space:]`, `[:upper:]`, `[:lower:]`, `[:punct:]` and `[:xdigit:]` are"),
                });
                self.i += e + 2;
                continue;
            }
            let one = |me: &mut Self, c: char| -> Result<Result<u32, Vec<(u32, u32)>>, Error> {
                if c != '\\' {
                    return Ok(Ok(c as u32));
                }
                let Some(e) = me.next() else { return me.err(here, "nothing follows this backslash") };
                if e == 'b' {
                    return Ok(Ok(8));
                }
                match me.class(e) {
                    Some(v) => Ok(Err(v)),
                    None => me.escape(e, here).map(Ok),
                }
            };
            match one(self, c)? {
                Err(s) => v.extend(s),
                Ok(a) => {
                    let r = &self.s[self.i..];
                    if r.starts_with('-') && !r.starts_with("-]") {
                        self.i += 1;
                        let Some(c) = self.next() else { return self.err(at, "this `[` is never closed") };
                        match one(self, c)? {
                            Ok(b) if b >= a => v.push((a, b)),
                            _ => return self.err(here, "this range is backwards; put `-` last for the character"),
                        }
                    } else {
                        v.push((a, a));
                    }
                }
            }
        }
        let Node::Set(v) = self.set(v) else { unreachable!() };
        Ok(Node::Set(if neg { not(&v) } else { v }))
    }
}

/// Byte ranges, in order, that spell exactly the characters `a..=b` in UTF-8.
fn utf8(a: u32, b: u32, out: &mut Vec<Vec<(u8, u8)>>) {
    for (lo, hi) in [(0, 0x7F), (0x80, 0x7FF), (0x800, 0xD7FF), (0xE000, 0xFFFF), (0x10000, MAX)] {
        let (x, y) = (a.max(lo), b.min(hi));
        if x <= y {
            split(x, y, out);
        }
    }
}
fn split(a: u32, b: u32, out: &mut Vec<Vec<(u8, u8)>>) {
    let enc = |c: u32| char::from_u32(c).unwrap().to_string().into_bytes();
    let n = enc(a).len();
    // Cut so that the continuation bytes of each piece are either equal or all of 80..BF.
    for i in 1..n {
        let m = (1u32 << (6 * i)) - 1;
        if a & !m != b & !m {
            if a & m != 0 {
                split(a, a | m, out);
                return split((a | m) + 1, b, out);
            }
            if b & m != m {
                split(a, (b & !m) - 1, out);
                return split(b & !m, b, out);
            }
        }
    }
    out.push(enc(a).into_iter().zip(enc(b)).collect());
}

struct Prog {
    v: Vec<Inst>,
    start: u32,
}
struct Make {
    v: Vec<Inst>,
    back: bool,
    save: bool,
}
impl Make {
    fn add(&mut self, i: Inst) -> u32 {
        self.v.push(i);
        self.v.len() as u32 - 1
    }
    /// Code for `n` that goes on at `next`. Built from the end, so every target exists.
    fn node(&mut self, n: &Node, next: u32) -> Result<u32, Error> {
        if self.v.len() > 200_000 {
            return Err(Error { at: 0, what: "this pattern is too big: its counts multiply".into() });
        }
        Ok(match n {
            Node::Empty => next,
            Node::Look(l) => self.add(Inst::Look(*l, next)),
            Node::Set(v) => {
                let mut seqs = vec![];
                // Several ranges of ASCII, as in `\w`, are one instruction.
                let mut plain = [0u64; 2];
                if v.iter().filter(|r| r.0 < 128).count() > 1 {
                    for (a, b) in v {
                        (*a..=(*b).min(127)).for_each(|c| plain[c as usize / 64] |= 1 << (c % 64));
                    }
                    v.iter().filter(|r| r.1 > 127).for_each(|(a, b)| utf8((*a).max(128), *b, &mut seqs));
                } else {
                    v.iter().for_each(|(a, b)| utf8(*a, *b, &mut seqs));
                }
                let mut ends = vec![];
                for mut s in seqs {
                    if !self.back {
                        s.reverse();
                    }
                    let mut at = next;
                    for (a, b) in s {
                        at = self.add(Inst::Byte(a, b, at));
                    }
                    ends.push(at);
                }
                let rest = match ends.pop() {
                    // Matches nothing at all.
                    None => self.add(Inst::Byte(1, 0, next)),
                    Some(mut at) => {
                        while let Some(e) = ends.pop() {
                            at = self.add(Inst::Split(e, at));
                        }
                        at
                    }
                };
                if plain == [0; 2] { rest } else { self.add(Inst::Plain(plain, next, rest)) }
            }
            Node::Cat(v) => {
                let mut at = next;
                if self.back {
                    for x in v {
                        at = self.node(x, at)?;
                    }
                } else {
                    for x in v.iter().rev() {
                        at = self.node(x, at)?;
                    }
                }
                at
            }
            Node::Alt(v) => {
                let mut at = self.node(v.last().unwrap(), next)?;
                for x in v[..v.len() - 1].iter().rev() {
                    let a = self.node(x, next)?;
                    at = self.add(Inst::Split(a, at));
                }
                at
            }
            Node::Group(x, i) => {
                if !self.save {
                    return self.node(x, next);
                }
                let e = self.add(Inst::Save(2 * i + 1, next));
                let b = self.node(x, e)?;
                self.add(Inst::Save(2 * i, b))
            }
            Node::Rep(x, lo, hi, long) => {
                let pick = |a, b| if *long { Inst::Split(a, b) } else { Inst::Split(b, a) };
                let mut at = next;
                match hi {
                    None => {
                        let l = self.add(Inst::Jump(0));
                        let b = self.node(x, l)?;
                        self.v[l as usize] = pick(b, next);
                        at = l;
                    }
                    Some(h) => {
                        for _ in *lo..*h {
                            let b = self.node(x, at)?;
                            at = self.add(pick(b, next));
                        }
                    }
                }
                for _ in 0..*lo {
                    at = self.node(x, at)?;
                }
                at
            }
        })
    }
}
fn build(n: &Node, back: bool, save: bool) -> Result<Prog, Error> {
    let mut m = Make { v: vec![Inst::Match], back, save };
    let start = m.node(n, 0)?;
    Ok(Prog { v: m.v, start })
}

/// What stands on one side of a position.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Side {
    Edge,
    Line,
    Word,
    /// A byte that goes on with a character begun before it.
    Inner,
    Other,
}
fn side(b: Option<u8>) -> Side {
    match b {
        None => Side::Edge,
        Some(b'\n') => Side::Line,
        Some(b) if b.is_ascii_alphanumeric() || b == b'_' => Side::Word,
        Some(0x80..=0xbf) => Side::Inner,
        _ => Side::Other,
    }
}
fn holds(l: Look, a: Side, b: Side) -> bool {
    match l {
        Look::TextStart => a == Side::Edge,
        Look::TextEnd => b == Side::Edge,
        Look::LineStart => matches!(a, Side::Edge | Side::Line),
        Look::LineEnd => matches!(b, Side::Edge | Side::Line),
        Look::Word => (a == Side::Word) != (b == Side::Word),
        // Not between the bytes of one character.
        Look::NotWord => (a == Side::Word) == (b == Side::Word) && b != Side::Inner,
    }
}

const NEW: u32 = u32::MAX;
const HIT: u32 = 1 << 31;
const DEAD: u32 = 0;

/// The automaton. A state is the ordered list of places the program can be at, before looking at
/// what comes next, with the kind of byte behind it. State 0 is where nothing can match any more.
struct Dfa {
    p: Prog,
    back: bool,
    /// Start a new try at every position, after the ones under way.
    float: bool,
    /// Keep going after a match, for the longest.
    longest: bool,
    class: [u8; 256],
    width: usize,
    states: Vec<(Vec<u32>, Side, bool)>,
    ids: HashMap<(Vec<u32>, Side, bool), u32>,
    next: Vec<u32>,
    mark: Vec<u32>,
    round: u32,
    /// The first state for each kind of byte behind it.
    starts: [u32; 5],
}
impl Dfa {
    fn new(p: Prog, back: bool, float: bool, longest: bool) -> Dfa {
        let mut cut = [false; 257];
        for i in &p.v {
            if let Inst::Byte(a, b, _) = i {
                cut[*a as usize] = true;
                cut[*b as usize + 1] = true;
            }
            if let Inst::Plain(v, ..) = i {
                let has = |c: usize| c < 128 && v[c / 64] >> (c % 64) & 1 != 0;
                (1..129).filter(|c| has(*c) != has(c - 1)).for_each(|c| cut[c] = true);
            }
        }
        for (a, b) in [(10, 10), (48, 57), (65, 90), (95, 95), (97, 122), (0x80, 0xbf)] {
            cut[a] = true;
            cut[b + 1] = true;
        }
        let mut class = [0u8; 256];
        let mut n = 0;
        for i in 0..256 {
            if i > 0 && cut[i] {
                n += 1;
            }
            class[i] = n as u8;
        }
        let mark = vec![0; p.v.len()];
        let mut d = Dfa { p, back, float, longest, class, width: n + 2, states: vec![], ids: HashMap::new(), next: vec![], mark, round: 0, starts: [NEW; 5] };
        d.clear();
        d
    }
    fn clear(&mut self) {
        self.states.clear();
        self.ids.clear();
        self.next.clear();
        self.starts = [NEW; 5];
        self.state((vec![], Side::Edge, false));
        self.next.fill(DEAD);
    }
    fn state(&mut self, s: (Vec<u32>, Side, bool)) -> u32 {
        if let Some(i) = self.ids.get(&s) {
            return *i;
        }
        let i = self.states.len() as u32;
        self.next.resize(self.next.len() + self.width, NEW);
        self.states.push(s.clone());
        self.ids.insert(s, i);
        i
    }
    /// The state after byte `b` (none at the end), and whether a match ends before that byte.
    #[cold]
    #[inline(never)]
    fn step(&mut self, s: u32, b: Option<u8>) -> u32 {
        let (mut list, behind, float) = self.states[s as usize].clone();
        if float {
            list.push(self.p.start);
        }
        let ahead = side(b);
        let (l, r) = if self.back { (ahead, behind) } else { (behind, ahead) };
        self.round += 1;
        let mut out = vec![];
        let mut hit = false;
        let mut stack: Vec<u32> = list.into_iter().rev().collect();
        while let Some(pc) = stack.pop() {
            if std::mem::replace(&mut self.mark[pc as usize], self.round) == self.round {
                continue;
            }
            match self.p.v[pc as usize] {
                Inst::Jump(n) | Inst::Save(_, n) => stack.push(n),
                Inst::Split(x, y) => {
                    stack.push(y);
                    stack.push(x);
                }
                Inst::Look(k, n) => {
                    if holds(k, l, r) {
                        stack.push(n)
                    }
                }
                Inst::Plain(v, n, other) => match b {
                    Some(c) if c < 128 && v[c as usize / 64] >> (c % 64) & 1 != 0 => {
                        if !out.contains(&n) {
                            out.push(n)
                        }
                    }
                    _ => stack.push(other),
                },
                Inst::Byte(x, y, n) => {
                    if b.is_some_and(|b| x <= b && b <= y) && !out.contains(&n) {
                        out.push(n)
                    }
                }
                Inst::Match => {
                    hit = true;
                    if !self.longest {
                        // Later tries have lower rank than this match.
                        break;
                    }
                }
            }
        }
        let float = float && !hit;
        let n = if out.is_empty() && !float { DEAD } else { self.state((out, ahead, float)) };
        n | if hit { HIT } else { 0 }
    }
    /// Runs from `at` towards `end` and returns the last place a match ended.
    #[inline]
    fn run(&mut self, h: &[u8], at: usize, end: usize) -> Option<usize> {
        if self.states.len() > 4000 {
            self.clear();
        }
        let behind = if self.back { h.get(at).copied() } else { at.checked_sub(1).map(|i| h[i]) };
        let behind = side(behind);
        let mut s = self.starts[behind as usize];
        if s == NEW {
            s = self.state((if self.float { vec![] } else { vec![self.p.start] }, behind, self.float));
            self.starts[behind as usize] = s;
        }
        let mut found = None;
        let mut i = at;
        loop {
            // The end of the search may not be the end of the text.
            let done = i == end;
            let b = if self.back { i.checked_sub(1).map(|i| h[i]) } else { h.get(i).copied() };
            let c = match b { Some(b) => self.class[b as usize] as usize, None => self.width - 1 };
            let k = s as usize * self.width + c;
            let mut n = self.next[k];
            if n == NEW {
                if self.states.len() > 8000 {
                    // Too many states for this text: start over from this one.
                    let st = self.states[s as usize].clone();
                    self.clear();
                    s = self.state(st);
                    continue;
                }
                n = self.step(s, b);
                self.next[k] = n;
            }
            if n & HIT != 0 {
                found = Some(i);
                n &= !HIT;
            }
            if done || n == DEAD {
                return found;
            }
            s = n;
            if self.back { i -= 1 } else { i += 1 }
        }
    }
}

enum Do {
    Go(u32, usize),
    Undo(usize, usize),
}
#[derive(Default)]
struct Room {
    seen: Vec<u64>,
    caps: Vec<usize>,
    stack: Vec<Do>,
}
pub struct Regex {
    ahead: Dfa,
    back: Dfa,
    groups: Prog,
    /// Names of the groups; group 0 is the whole match and isn't listed.
    pub names: Vec<Option<String>>,
    /// Text that every match starts with.
    prefix: Vec<u8>,
    /// Memory for `groups_in`.
    room: std::cell::RefCell<Room>,
    /// Whether anything but ASCII can match, so that broken characters matter.
    wide: bool,
}
/// Text with a proper character, U+FFFD, in place of each byte that isn't valid UTF-8, and where those are.
struct Mended(Vec<u8>, Vec<usize>);
impl Mended {
    /// Where place `i` is in the text as it was.
    fn back(&self, i: usize) -> usize {
        i - 2 * self.1.partition_point(|b| *b < i)
    }
}
fn wide(n: &Node) -> bool {
    match n {
        Node::Set(v) => v.iter().any(|r| r.1 > 127),
        Node::Cat(v) | Node::Alt(v) => v.iter().any(wide),
        Node::Rep(x, ..) | Node::Group(x, _) => wide(x),
        _ => false,
    }
}
impl Regex {
    pub fn new(s: &str) -> Result<Regex, Error> {
        let mut p = Parse { s, i: 0, names: vec![], fold: false, multi: false, dot_all: false, depth: 0 };
        let n = p.alt()?;
        if p.i < s.len() {
            return p.err(p.i, "this `)` closes nothing");
        }
        let mut prefix = vec![];
        lead(&n, &mut prefix);
        Ok(Regex {
            ahead: Dfa::new(build(&n, false, false)?, false, true, false),
            back: Dfa::new(build(&n, true, false)?, true, false, true),
            groups: build(&n, false, true)?,
            names: p.names,
            prefix,
            room: Default::default(),
            wide: wide(&n),
        })
    }
    /// None for text that is fine as it is.
    fn mend(&self, h: &[u8]) -> Option<Mended> {
        if !self.wide || h.is_ascii() || std::str::from_utf8(h).is_ok() {
            return None;
        }
        let mut m = Mended(Vec::with_capacity(h.len() + 64), vec![]);
        for c in h.utf8_chunks() {
            m.0.extend_from_slice(c.valid().as_bytes());
            for _ in c.invalid() {
                m.1.push(m.0.len());
                m.0.extend_from_slice("\u{FFFD}".as_bytes());
            }
        }
        Some(m)
    }
    fn skip(&self, h: &[u8], at: usize) -> Option<usize> {
        if self.prefix.len() < 2 {
            return Some(at);
        }
        let k = super::f::find(&h[at..], &self.prefix);
        (k >= 0).then_some(at + k as usize)
    }
    /// The leftmost match.
    pub fn first(&mut self, h: &[u8]) -> Option<(usize, usize)> {
        match self.mend(h) {
            Some(m) => self.find(&m.0, 0).map(|(s, e)| (m.back(s), m.back(e))),
            None => self.find(h, 0),
        }
    }
    /// The leftmost match at or after `at`.
    fn find(&mut self, h: &[u8], at: usize) -> Option<(usize, usize)> {
        let at = self.skip(h, at)?;
        let e = self.ahead.run(h, at, h.len())?;
        let s = self.back.run(h, e, at).unwrap_or(e);
        Some((s, e))
    }
    pub fn matches(&mut self, h: &[u8]) -> bool {
        let m = self.mend(h);
        let h = m.as_ref().map_or(h, |m| &m.0);
        self.skip(h, 0).is_some_and(|at| self.ahead.run(h, at, h.len()).is_some())
    }
    /// Start and end of each group of the match `s..e`, in pairs. The whole match comes first.
    pub fn groups(&self, h: &[u8], s: usize, e: usize) -> Vec<Option<(usize, usize)>> {
        let Some(mut m) = self.mend(&h[s..e]) else { return self.groups_in(h, s, e) };
        // With the bytes on both sides, which `\b` and `^` look at.
        let k = (s > 0) as usize;
        if k > 0 {
            m.0.insert(0, h[s - 1]);
            m.1.iter_mut().for_each(|i| *i += 1);
        }
        let end = m.0.len();
        m.0.extend(h.get(e));
        self.groups_in(&m.0, k, end).into_iter().map(|g| g.map(|(a, b)| (m.back(a) + s - k, m.back(b) + s - k))).collect()
    }
    fn groups_in(&self, h: &[u8], s: usize, e: usize) -> Vec<Option<(usize, usize)>> {
        let n = self.names.len() + 1;
        let mut out = vec![None; n];
        out[0] = Some((s, e));
        if n == 1 {
            return out;
        }
        // Try choices in order. Nearly always that ends after a few steps; if not, once more, and then
        // never the same place twice.
        let mut room = self.room.borrow_mut();
        if !self.tries(h, s, e, &mut out, &mut room, 200 + 16 * (e - s)) {
            self.tries(h, s, e, &mut out, &mut room, usize::MAX);
        }
        out
    }
    /// False if `left` steps weren't enough.
    fn tries(&self, h: &[u8], s: usize, e: usize, out: &mut [Option<(usize, usize)>], room: &mut Room, mut left: usize) -> bool {
        let n = out.len();
        let w = e - s + 1;
        let careful = left == usize::MAX;
        let Room { seen, caps, stack } = room;
        if careful {
            seen.clear();
            seen.resize((self.groups.v.len() * w).div_ceil(64), 0);
        }
        caps.clear();
        caps.resize(2 * n, usize::MAX);
        stack.clear();
        stack.push(Do::Go(self.groups.start, s));
        while let Some(d) = stack.pop() {
            let (mut pc, mut i) = match d {
                Do::Undo(k, v) => {
                    caps[k] = v;
                    continue;
                }
                Do::Go(pc, i) => (pc, i),
            };
            loop {
                if careful {
                    let k = pc as usize * w + (i - s);
                    if seen[k / 64] >> (k % 64) & 1 != 0 {
                        break;
                    }
                    seen[k / 64] |= 1 << (k % 64);
                } else {
                    left -= 1;
                    if left == 0 {
                        return false;
                    }
                }
                match self.groups.v[pc as usize] {
                    Inst::Jump(n) => pc = n,
                    Inst::Split(a, b) => {
                        stack.push(Do::Go(b, i));
                        pc = a;
                    }
                    Inst::Save(k, n) => {
                        stack.push(Do::Undo(k, caps[k]));
                        caps[k] = i;
                        pc = n;
                    }
                    Inst::Look(l, n) => {
                        if !holds(l, side(i.checked_sub(1).map(|i| h[i])), side(h.get(i).copied())) {
                            break;
                        }
                        pc = n;
                    }
                    Inst::Plain(v, n, other) => {
                        if i < e && h[i] < 128 && v[h[i] as usize / 64] >> (h[i] % 64) & 1 != 0 {
                            i += 1;
                            pc = n;
                        } else {
                            pc = other;
                        }
                    }
                    Inst::Byte(a, b, n) => {
                        if i >= e || h[i] < a || h[i] > b {
                            break;
                        }
                        i += 1;
                        pc = n;
                    }
                    Inst::Match => {
                        if i != e {
                            break;
                        }
                        for g in 1..n {
                            if caps[2 * g] != usize::MAX && caps[2 * g + 1] != usize::MAX {
                                out[g] = Some((caps[2 * g], caps[2 * g + 1]));
                            }
                        }
                        return true;
                    }
                }
            }
        }
        true
    }
    /// Calls `f` with every match from left to right. They never overlap.
    pub fn each(&mut self, h: &[u8], mut f: impl FnMut(&Regex, usize, usize)) {
        match self.mend(h) {
            Some(m) => self.each_in(&m.0, |r, s, e| f(r, m.back(s), m.back(e))),
            None => self.each_in(h, f),
        }
    }
    fn each_in(&mut self, h: &[u8], mut f: impl FnMut(&Regex, usize, usize)) {
        let mut at = 0;
        // An empty match right after another match isn't one.
        let mut last = usize::MAX;
        while at <= h.len() {
            let Some((s, e)) = self.find(h, at) else { return };
            if s == e {
                if s != last {
                    f(self, s, e);
                }
                // On to the next character.
                at = e + 1;
                while at < h.len() && h[at] & 0xC0 == 0x80 {
                    at += 1;
                }
            } else {
                f(self, s, e);
                at = e;
            }
            last = e;
        }
    }
}
/// Collects what a match must start with. False once anything else may follow.
fn lead(n: &Node, o: &mut Vec<u8>) -> bool {
    match n {
        Node::Empty => true,
        Node::Set(v) => match v[..] {
            [(a, b)] if a == b && char::from_u32(a).is_some() => {
                o.extend(char::from_u32(a).unwrap().to_string().bytes());
                true
            }
            _ => false,
        },
        Node::Cat(v) => v.iter().all(|x| lead(x, o)),
        Node::Group(x, _) => lead(x, o),
        Node::Rep(x, lo, hi, _) => {
            for _ in 0..*lo {
                if !lead(x, o) {
                    return false;
                }
            }
            *hi == Some(*lo)
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(p: &str, h: &str) -> Vec<String> {
        let mut v = vec![];
        Regex::new(p).map_err(|e| e.what).unwrap().each(h.as_bytes(), |_, s, e| v.push(h[s..e].to_string()));
        v
    }
    #[test]
    fn basics() {
        assert_eq!(all("a|ab", "abab"), ["a", "a"]);
        assert_eq!(all("ab|a", "abab"), ["ab", "ab"]);
        assert_eq!(all("a+?", "aaa"), ["a", "a", "a"]);
        assert_eq!(all("<.*?>", "<a><b>"), ["<a>", "<b>"]);
        assert_eq!(all(r"\bfoo\b", "foo food foo"), ["foo", "foo"]);
        assert_eq!(all("(?m)^x$", "x\nxx\nx"), ["x", "x"]);
        assert_eq!(all("[^a]", "aéa"), ["é"]);
        assert_eq!(all("x*", "axb"), ["", "x", ""]);
        assert_eq!(all("(?i)ab", "aB AB"), ["aB", "AB"]);
        assert_eq!(all("a{2}", "aa"), ["aa"]);
        assert_eq!(all("a{0,1}", "a"), ["a"]);
        assert_eq!(all("aa{0,1}", "aa"), ["aa"]);
        assert_eq!(all("a{2,3}", "aaaaa"), ["aaa", "aa"]);
        assert_eq!(all("a{,2}b{x}", "aab{x}"), ["aab{x}"]);
    }
    #[test]
    fn broken_characters() {
        let h = b"\xF6a \xC3\xB6b\x80\x80 <x\xE2\x82> 9";
        let mut v = vec![];
        Regex::new(".").ok().unwrap().each(h, |_, s, e| v.push(e - s));
        assert_eq!(v, [1, 1, 1, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1]);
        let mut r = Regex::new(r"(\w)(\W+)<(.*)>").ok().unwrap();
        let (s, e) = r.first(h).unwrap();
        assert_eq!(r.groups(h, s, e), [Some((5, 14)), Some((5, 6)), Some((6, 9)), Some((10, 13))]);
    }
    #[test]
    fn groups() {
        let mut r = Regex::new(r"(\d+)-(?<b>x)?(z|(y))").ok().unwrap();
        let h = b"a 12-y";
        let (s, e) = r.first(h).unwrap();
        assert_eq!(r.groups(h, s, e), [Some((2, 6)), Some((2, 4)), None, Some((5, 6)), Some((5, 6))]);
    }
}
