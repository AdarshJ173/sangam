//! Unpacks gzip files (RFC 1951 and 1952), so that `app.log.gz` reads like `app.log`.

const FAST: usize = 11;

/// A Huffman code. Entries hold `symbol << 4 | length`; longer codes go on in a second table.
struct Code {
    fast: Vec<u16>,
    /// For codes longer than `FAST` bits: first code, first index and count at each length.
    count: [u16; 16],
    symbols: Vec<u16>,
}
impl Code {
    fn new(lens: &[u8]) -> Option<Code> {
        let mut count = [0u16; 16];
        lens.iter().for_each(|l| count[*l as usize] += 1);
        count[0] = 0;
        let mut left = 1i32;
        for c in &count[1..] {
            left = left * 2 - *c as i32;
            if left < 0 {
                return None;
            }
        }
        let mut at = [0u16; 16];
        for i in 1..15 {
            at[i + 1] = at[i] + count[i];
        }
        let mut symbols = vec![0u16; lens.len()];
        let mut fast = vec![0u16; 1 << FAST];
        // Codes in order of length and then symbol.
        let (mut code, mut first) = ([0u32; 16], 0u32);
        for l in 1..16 {
            code[l] = first;
            first = (first + count[l] as u32) << 1;
        }
        for (s, l) in lens.iter().enumerate().filter(|x| *x.1 > 0) {
            let l = *l as usize;
            symbols[at[l] as usize] = s as u16;
            at[l] += 1;
            let c = code[l];
            code[l] += 1;
            if l <= FAST {
                let mut k = (c.reverse_bits() >> (32 - l)) as usize;
                while k < 1 << FAST {
                    fast[k] = (s as u16) << 4 | l as u16;
                    k += 1 << l;
                }
            }
        }
        Some(Code { fast, count, symbols })
    }
}

struct Bits<'a> {
    s: &'a [u8],
    i: usize,
    b: u64,
    n: u32,
}
impl Bits<'_> {
    #[inline(always)]
    fn fill(&mut self) {
        if self.i + 8 <= self.s.len() {
            self.b |= u64::from_le_bytes(self.s[self.i..self.i + 8].try_into().unwrap()) << self.n;
            self.i += ((63 - self.n) >> 3) as usize;
            self.n |= 56;
        } else {
            while self.n <= 56 && self.i < self.s.len() {
                self.b |= (self.s[self.i] as u64) << self.n;
                self.i += 1;
                self.n += 8;
            }
        }
    }
    #[inline(always)]
    fn take(&mut self, n: u32) -> Option<usize> {
        let v = self.b & ((1u64 << n) - 1);
        self.b >>= n;
        self.n = self.n.checked_sub(n)?;
        Some(v as usize)
    }
    #[inline(always)]
    fn symbol(&mut self, c: &Code) -> Option<usize> {
        let e = c.fast[self.b as usize & ((1 << FAST) - 1)];
        if e != 0 {
            let l = e as u32 & 15;
            self.b >>= l;
            self.n = self.n.checked_sub(l)?;
            return Some(e as usize >> 4);
        }
        let (mut code, mut first, mut index) = (0i32, 0i32, 0i32);
        for l in 1..16 {
            code |= self.take(1)? as i32;
            let n = c.count[l] as i32;
            if code - n < first {
                return Some(c.symbols[(index + code - first) as usize] as usize);
            }
            index += n;
            first = (first + n) << 1;
            code <<= 1;
        }
        None
    }
}

const LENS: [(u16, u8); 29] = [
    (3, 0), (4, 0), (5, 0), (6, 0), (7, 0), (8, 0), (9, 0), (10, 0), (11, 1), (13, 1), (15, 1), (17, 1), (19, 2), (23, 2), (27, 2), (31, 2), (35, 3), (43, 3), (51, 3), (59, 3), (67, 4), (83, 4),
    (99, 4), (115, 4), (131, 5), (163, 5), (195, 5), (227, 5), (258, 0),
];

/// `after` is called after each block. It may take text away from the front, all but the last 32 KB, which later
/// blocks refer to, and says how much it took.
fn inflate(b: &mut Bits, o: &mut Vec<u8>, after: &mut impl FnMut(&mut Vec<u8>) -> usize) -> Option<()> {
    let mut start = o.len();
    loop {
        start = start.saturating_sub(after(o));
        b.fill();
        let last = b.take(1)? == 1;
        let (lit, dist);
        match b.take(2)? {
            0 => {
                b.take(b.n % 8)?;
                // Give back the whole bytes that were read ahead.
                b.i -= b.n as usize / 8;
                (b.b, b.n) = (0, 0);
                let h = b.s.get(b.i..b.i + 4)?;
                let n = u16::from_le_bytes([h[0], h[1]]);
                if n != !u16::from_le_bytes([h[2], h[3]]) {
                    return None;
                }
                b.i += 4;
                o.extend_from_slice(b.s.get(b.i..b.i + n as usize)?);
                b.i += n as usize;
                if last {
                    return Some(());
                }
                continue;
            }
            1 => {
                let mut l = [8u8; 288];
                l[144..256].fill(9);
                l[256..280].fill(7);
                lit = Code::new(&l)?;
                dist = Code::new(&[5; 30])?;
            }
            2 => {
                let (nl, nd, nc) = (b.take(5)? + 257, b.take(5)? + 1, b.take(4)? + 4);
                let mut l = [0u8; 19];
                for i in &[16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15][..nc] {
                    b.fill();
                    l[*i] = b.take(3)? as u8;
                }
                let c = Code::new(&l)?;
                let mut l: Vec<u8> = Vec::with_capacity(320);
                while l.len() < nl + nd {
                    b.fill();
                    let (v, n) = match b.symbol(&c)? {
                        16 => (*l.last()?, b.take(2)? + 3),
                        17 => (0, b.take(3)? + 3),
                        18 => (0, b.take(7)? + 11),
                        s => (s as u8, 1),
                    };
                    l.resize(l.len() + n, v);
                }
                if l.len() != nl + nd {
                    return None;
                }
                lit = Code::new(&l[..nl])?;
                dist = Code::new(&l[nl..])?;
            }
            _ => return None,
        }
        loop {
            b.fill();
            let mut s = b.symbol(&lit)?;
            if s < 256 {
                o.push(s as u8);
                // There are bits left for another two without filling up.
                s = b.symbol(&lit)?;
                if s < 256 {
                    o.push(s as u8);
                    s = b.symbol(&lit)?;
                    if s < 256 {
                        o.push(s as u8);
                        continue;
                    }
                }
                b.fill();
            }
            if s == 256 {
                break;
            }
            let (base, x) = *LENS.get(s - 257)?;
            let n = base as usize + b.take(x as u32)?;
            let d = b.symbol(&dist)?;
            let d = if d < 4 {
                d + 1
            } else if d < 30 {
                let x = (d as u32 - 2) / 2;
                ((2 + (d & 1)) << x) + 1 + b.take(x)?
            } else {
                return None;
            };
            let at = o.len();
            if d > at - start {
                return None;
            }
            // Eight bytes at a time; what is written past the end is overwritten or cut off.
            o.reserve(n + 16);
            unsafe {
                let p = o.as_mut_ptr();
                if d >= 8 {
                    let mut k = 0;
                    while k < n {
                        std::ptr::copy_nonoverlapping(p.add(at - d + k), p.add(at + k), 8);
                        k += 8;
                    }
                } else {
                    for k in 0..n {
                        *p.add(at + k) = *p.add(at - d + k);
                    }
                }
                o.set_len(at + n);
            }
        }
        if last {
            return Some(());
        }
    }
}

/// `c` is the checksum of what came before, 0 at the start.
fn crc(c: u32, b: &[u8]) -> u32 {
    static T: std::sync::OnceLock<[[u32; 256]; 8]> = std::sync::OnceLock::new();
    let t = T.get_or_init(|| {
        let mut t = [[0u32; 256]; 8];
        for i in 0..256 {
            t[0][i] = (0..8).fold(i as u32, |c, _| if c & 1 == 1 { c >> 1 ^ 0xEDB8_8320 } else { c >> 1 });
        }
        for k in 1..8 {
            for i in 0..256 {
                t[k][i] = t[k - 1][i] >> 8 ^ t[0][t[k - 1][i] as usize & 255];
            }
        }
        t
    });
    let mut c = !c;
    let mut it = b.chunks_exact(8);
    for x in &mut it {
        let l = u32::from_le_bytes(x[..4].try_into().unwrap()) ^ c;
        let b = l.to_le_bytes();
        c = t[7][b[0] as usize] ^ t[6][b[1] as usize] ^ t[5][b[2] as usize] ^ t[4][b[3] as usize] ^ t[3][x[4] as usize] ^ t[2][x[5] as usize] ^ t[1][x[6] as usize] ^ t[0][x[7] as usize];
    }
    for x in it.remainder() {
        c = c >> 8 ^ t[0][(c as u8 ^ x) as usize];
    }
    !c
}

pub fn is(b: &[u8]) -> bool {
    b.starts_with(&[0x1f, 0x8b, 8])
}
/// Unpacked text: the last part of it, or all, and a file with what came before and its length.
pub struct Text {
    pub rest: Vec<u8>,
    pub file: Option<(std::fs::File, usize)>,
}
/// Unpacks every member of a gzip file. When the text gets longer than `most`, it goes into the file that `spill`
/// makes, if it can. The system can drop pages of a file when memory runs short, but not those of a program.
pub fn unpack(s: &[u8], most: usize, spill: &dyn Fn() -> Option<std::fs::File>) -> Result<Text, &'static str> {
    use std::io::Write;
    const CUT: &str = "this gzip file is damaged or was cut short";
    let mut o = Vec::with_capacity(s.len().saturating_mul(6).min(most.saturating_add(1 << 20)));
    let mut file: Option<(std::fs::File, usize)> = None;
    let mut most = most;
    let mut full = false;
    // Of this member: its checksum up to a place in `o`, what has been taken from the front of `o` since it began,
    // and where it began, as if nothing had been.
    let (mut sum, mut upto, mut gone, mut at) = (0, 0, 0usize, 0);
    let mut i = 0;
    while is(&s[i..]) {
        let f = *s.get(i + 3).ok_or(CUT)?;
        i += 10;
        if f & 4 != 0 {
            let x = s.get(i..i + 2).ok_or(CUT)?;
            i += 2 + u16::from_le_bytes([x[0], x[1]]) as usize;
        }
        for bit in [8, 16] {
            if f & bit != 0 {
                i += s.get(i..).and_then(|s| s.iter().position(|b| *b == 0)).ok_or(CUT)? + 1;
            }
        }
        i += if f & 2 != 0 { 2 } else { 0 };
        let mut b = Bits { s: s.get(i..).ok_or(CUT)?, i: 0, b: 0, n: 0 };
        inflate(&mut b, &mut o, &mut |o: &mut Vec<u8>| {
            if o.len() <= most || full {
                return 0;
            }
            if file.is_none() {
                let Some(f) = spill() else {
                    most = usize::MAX;
                    return 0;
                };
                file = Some((f, 0));
                most = 8 << 20;
            }
            let k = o.len() - (32 << 10);
            sum = crc(sum, &o[upto..]);
            let (f, n) = file.as_mut().unwrap();
            full = f.write_all(&o[..k]).is_err();
            *n += k;
            gone += k;
            // A new one, as the first may have grown large.
            let mut rest = Vec::with_capacity(16 << 20);
            rest.extend_from_slice(&o[k..]);
            upto = rest.len();
            *o = rest;
            k
        }).ok_or(CUT)?;
        if full {
            return Err(FULL);
        }
        i += b.i - b.n as usize / 8;
        let t = s.get(i..i + 8).ok_or(CUT)?;
        if u32::from_le_bytes(t[..4].try_into().unwrap()) != crc(sum, &o[upto..]) || u32::from_le_bytes(t[4..].try_into().unwrap()) != (gone + o.len() - at) as u32 {
            return Err(CUT);
        }
        i += 8;
        (sum, upto, gone, at) = (0, o.len(), 0, o.len());
    }
    if let Some((f, n)) = &mut file {
        if f.write_all(&o).is_err() {
            return Err(FULL);
        }
        *n += o.len();
        o.clear();
    }
    Ok(Text { rest: o, file })
}
/// There is no room for the file.
pub const FULL: &str = "there is no room on the disk for the unpacked text";
#[test]
fn long_texts_go_into_a_file() {
    use std::io::{Read, Seek, Write};
    let pack = |t: &[u8]| {
        let mut c = std::process::Command::new("gzip").args(["-6", "-n"]).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).spawn().unwrap();
        let mut i = c.stdin.take().unwrap();
        let t = t.to_vec();
        let w = std::thread::spawn(move || i.write_all(&t).unwrap());
        let o = c.wait_with_output().unwrap().stdout;
        w.join().unwrap();
        o
    };
    // Two members, the second smaller than what is held back, and one after it that is long again.
    let mut x = 5u64;
    let mut text = |n: usize| (0..n).map(|_| { x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); format!("{} row {}\n", x >> 50, x >> 61) }).collect::<String>().into_bytes();
    let (a, b, c) = (text(900_000), text(20), text(1_200_000));
    let all = [&a[..], &b, &c].concat();
    let gz = [pack(&a), pack(&b), pack(&c)].concat();
    let name = format!("{}/sangam-gz-{}", std::env::temp_dir().display(), std::process::id());
    let make = || std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(true).open(&name).ok();
    for most in [0, 40 << 10, 1 << 20, 12 << 20, usize::MAX] {
        let t = unpack(&gz, most.max(33 << 10), &make).ok().unwrap();
        let mut got = vec![];
        if let Some((mut f, n)) = t.file {
            f.rewind().unwrap();
            f.read_to_end(&mut got).unwrap();
            assert_eq!(got.len(), n);
        }
        assert!((most == usize::MAX) == got.is_empty());
        got.extend(t.rest);
        assert!(got == all, "{}", most);
    }
    let _ = std::fs::remove_file(&name);
    // Damage in the last member is found although most of it is in the file already, and so is a full disk.
    let mut bad = gz.clone();
    let n = bad.len();
    bad[n - 6] ^= 1;
    assert!(unpack(&bad, 1 << 20, &make).is_err_and(|e| e != FULL));
    let full = || std::fs::OpenOptions::new().write(true).open("/dev/full").ok();
    assert!(unpack(&gz, 1 << 20, &full).is_err_and(|e| e == FULL));
    assert!(unpack(&gz, 1 << 20, &|| None).is_ok_and(|t| t.rest == all));
    let _ = std::fs::remove_file(&name);
}
