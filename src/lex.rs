//! Lexer. Newlines end statements, as in Python or Go, unless the line plainly continues.

use crate::diag::{Diag, Span};

#[derive(Clone, Debug, PartialEq)]
pub enum Tok {
    Ident(String),
    Int(i64),
    Float(f64),
    /// A string literal: pieces of text and `{expression}` holes, given as source spans.
    Str(Vec<StrPart>),
    P(&'static str),
    Newline,
    Eof,
}

#[derive(Clone, Debug, PartialEq)]
pub enum StrPart {
    Text(String),
    Hole(Span),
}

#[derive(Clone, Debug)]
pub struct Token {
    pub tok: Tok,
    pub span: Span,
}

const PUNCT: &[&str] = &[
    "..=", "...", "**", "->", "=>", "==", "!=", "<=", ">=", "+=", "-=", "*=", "/=", "%=", "|=", "&=", "&&", "||", "..", "<<", ">>", "(", ")",
    "[", "]", "{", "}", ",", ":", ";", ".", "+", "-", "*", "/", "%", "<", ">", "=", "!", "?", "|", "&", "^", "~",
];

pub fn lex(src: &str, base: usize, end: usize) -> Result<Vec<Token>, Diag> {
    let mut e = vec![];
    let t = lex_all(src, base, end, &mut e)?;
    if e.is_empty() { Ok(t) } else { Err(e.remove(0)) }
}
/// Like `lex`, but mistakes that can be read past go into `errs`.
pub fn lex_all(src: &str, base: usize, end: usize, errs: &mut Vec<Diag>) -> Result<Vec<Token>, Diag> {
    let b = &src.as_bytes()[..end];
    let mut i = base;
    let mut out: Vec<Token> = Vec::with_capacity((end - base) / 4 + 4);
    let mut depth: Vec<u8> = vec![];
    while i < b.len() {
        let c = b[i];
        match c {
            b' ' | b'\t' | b'\r' => i += 1,
            b'\n' => {
                let nl = !matches!(depth.last(), Some(b'(') | Some(b'['));
                if nl && !matches!(out.last().map(|t| &t.tok), None | Some(Tok::Newline)) {
                    out.push(Token { tok: Tok::Newline, span: Span::new(i, i + 1) });
                }
                i += 1;
            }
            b'/' if b.get(i + 1) == Some(&b'/') => {
                match floor_div(src, i, end, &out) {
                    Some(true) => {
                        out.push(Token { tok: Tok::P("//"), span: Span::new(i, i + 2) });
                        i += 2;
                        continue;
                    }
                    Some(false) => errs.push(Diag::new("E001", Span::new(i, i + 2), "`//` starts a comment here, and this looks like a division").note(None, "write `floor(a / b)` or put the right side in parentheses, `a // (b)`; for a comment, use `#`")),
                    None => {}
                }
                while i < b.len() && b[i] != b'\n' {
                    i += 1;
                }
            }
            b'#' => {
                while i < b.len() && b[i] != b'\n' {
                    i += 1;
                }
            }
            b'0'..=b'9' => {
                let s = i;
                if c == b'0' && matches!(b.get(i + 1), Some(b'x') | Some(b'b')) {
                    let radix = if b[i + 1] == b'x' { 16 } else { 2 };
                    i += 2;
                    let st = i;
                    while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                        i += 1;
                    }
                    let t: String = src[st..i].chars().filter(|&c| c != '_').collect();
                    let v = u64::from_str_radix(&t, radix).map_err(|_| Diag::new("E001", Span::new(s, i), format!("`{}` is not a valid number", &src[s..i])))?;
                    out.push(Token { tok: Tok::Int(v as i64), span: Span::new(s, i) });
                    continue;
                }
                let mut fl = false;
                while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'_') {
                    i += 1;
                }
                if i + 1 < b.len() && b[i] == b'.' && b[i + 1].is_ascii_digit() {
                    fl = true;
                    i += 1;
                    while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'_') {
                        i += 1;
                    }
                }
                if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
                    let mut j = i + 1;
                    if j < b.len() && (b[j] == b'+' || b[j] == b'-') {
                        j += 1;
                    }
                    if j < b.len() && b[j].is_ascii_digit() {
                        fl = true;
                        i = j;
                        while i < b.len() && b[i].is_ascii_digit() {
                            i += 1;
                        }
                    }
                }
                let t: String = src[s..i].chars().filter(|&c| c != '_').collect();
                let sp = Span::new(s, i);
                if fl {
                    out.push(Token { tok: Tok::Float(t.parse().unwrap()), span: sp });
                } else {
                    let v: i64 = t.parse().map_err(|_| Diag::new("E001", sp, format!("`{}` doesn't fit in a 64-bit int", t)))?;
                    out.push(Token { tok: Tok::Int(v), span: sp });
                }
            }
            // `f"..{x}.."` is how Python writes what every string does here.
            b'f' if b.get(i + 1) == Some(&b'"') => i += 1,
            b'r' if src[i + 1..end].trim_start_matches('#').starts_with('"') && b.get(i + 1).is_some_and(|c| matches!(c, b'#' | b'"')) => {
                // `r"..."` and `r#"..."#`: no escapes, no `{values}`, and new lines are allowed.
                let n = src[i + 1..end].bytes().take_while(|c| *c == b'#').count();
                let s = i + n + 2;
                let close = format!("\"{}", "#".repeat(n));
                // As in Python, `\\"` doesn't end the string, and the backslash stays.
                let find = || {
                    let mut at = 0;
                    loop {
                        let e = at + src[s + at..end].find(&close)?;
                        let slashes = src[s..s + e].bytes().rev().take_while(|c| *c == b'\\').count();
                        if n > 0 || slashes % 2 == 0 {
                            return Some(e);
                        }
                        at = e + 1;
                    }
                };
                let Some(e) = find() else {
                    return Err(Diag::new("E002", Span::new(i, s), "this string has no closing quote"));
                };
                out.push(Token { tok: Tok::Str(vec![StrPart::Text(src[s..s + e].to_string())]), span: Span::new(i, s + e + close.len()) });
                i = s + e + close.len();
            }
            b'a'..=b'z' | b'A'..=b'Z' | b'_' => {
                let s = i;
                while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                    i += 1;
                }
                out.push(Token { tok: Tok::Ident(src[s..i].to_string()), span: Span::new(s, i) });
            }
            b'"' => {
                let (parts, e) = lex_str(src, i, b.len())?;
                out.push(Token { tok: Tok::Str(parts), span: Span::new(i, e) });
                i = e;
            }
            _ => {
                let rest = &src[i..b.len()];
                let Some(p) = PUNCT.iter().find(|p| rest.starts_with(**p)) else {
                    let ch = rest.chars().next().unwrap();
                    if ch == '\'' {
                        // Read it as a string and go on, so that other mistakes show in the same run.
                        let line = rest.find('\n').unwrap_or(rest.len());
                        let mut e = 1;
                        while e < line && rest.as_bytes()[e] != b'\'' {
                            e += if rest.as_bytes()[e] == b'\\' { 2 } else { 1 };
                        }
                        if e < line {
                            let sp = Span::new(i, i + e + 1);
                            let inner = &rest[1..e];
                            let new = format!("\"{}\"", inner.replace("\\'", "'").replace('"', "\\\""));
                            errs.push(Diag::new("E001", sp, "strings use double quotes").fix("use double quotes", sp, new));
                            out.push(Token { tok: Tok::Str(vec![StrPart::Text(inner.to_string())]), span: sp });
                            i += e + 1;
                            continue;
                        }
                    }
                    return Err(Diag::new("E001", Span::new(i, i + ch.len_utf8()), format!("unexpected character `{}`", ch)));
                };
                match *p {
                    "(" | "[" | "{" => depth.push(c),
                    ")" | "]" | "}" => {
                        depth.pop();
                    }
                    _ => {}
                }
                // A line that starts with an operator or `.` continues the one before.
                if matches!(*p, "." | "&&" | "||" | "|") {
                    if matches!(out.last().map(|t| &t.tok), Some(Tok::Newline)) {
                        out.pop();
                    }
                }
                out.push(Token { tok: Tok::P(p), span: Span::new(i, i + p.len()) });
                i += p.len();
            }
        }
    }
    out.push(Token { tok: Tok::Newline, span: Span::new(end, end) });
    out.push(Token { tok: Tok::Eof, span: Span::new(end, end) });
    Ok(out)
}

/// `//` starts a comment, but `a // 60` and `(a - b) // n)` are Python's division. Some(false): can't tell.
fn floor_div(src: &str, i: usize, end: usize, out: &[Token]) -> Option<bool> {
    let line = src[i + 2..end].split('\n').next().unwrap_or("");
    let before = src[..i].rsplit('\n').next().unwrap_or("").trim();
    if before.is_empty() || !matches!(out.last()?.tok, Tok::Ident(_) | Tok::Int(_) | Tok::Float(_) | Tok::P(")" | "]")) {
        return None;
    }
    let t = line.split('#').next().unwrap_or("").trim();
    let t = t.strip_prefix('-').unwrap_or(t);
    let t = t.strip_suffix(" {").unwrap_or(t);
    // A bracket that closes more than was opened after the `//` belongs to the code.
    let mut deep = 0;
    let closes = t.bytes().any(|c| {
        deep += matches!(c, b'(' | b'[' | b'{') as i32 - matches!(c, b')' | b']' | b'}') as i32;
        deep < 0
    });
    // Words that are names of this program, or numbers, are code; other words are prose.
    let known = |w: &str| out.windows(2).any(|p| matches!(&p[0].tok, Tok::Ident(k) if matches!(k.as_str(), "let" | "var" | "for" | "flow" | "const")) && matches!(&p[1].tok, Tok::Ident(n) if n == w));
    let number = t.starts_with(|c: char| c.is_ascii_digit());
    let code = |w: &str| w.starts_with(|c: char| c.is_ascii_digit()) && w.bytes().all(|c| c.is_ascii_digit() || matches!(c, b'_' | b'.')) || matches!(w, "and" | "or" | "if" | "else") || known(w.split('.').next().unwrap_or(""));
    if let Some((inner, _)) = t.strip_prefix('(').and_then(|t| t.split_once(')')) {
        let mut w = inner.split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '.')).filter(|w| !w.is_empty()).peekable();
        return (w.peek().is_some() && w.all(code)).then_some(true);
    }
    let mut words = t.split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '.')).filter(|w| !w.is_empty()).peekable();
    if words.peek().is_none() || !words.clone().all(code) {
        // `(a // 60, name(x))` and `(a - b) // n)` with a name from elsewhere.
        let end = t.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '.')).unwrap_or(t.len());
        let op = t[end..].trim_start();
        if number && ["==", "!=", "<", ">", "%", "*"].iter().any(|o| op.starts_with(o)) {
            return Some(true);
        }
        return (closes && end > 0 && t[end..].trim_start().starts_with([')', ']', '}', ',', '+', '-', '*', '%', ':'])).then_some(true);
    }
    let name = t.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_');
    (number || name).then_some(number || closes)
}

fn lex_str(src: &str, start: usize, end: usize) -> Result<(Vec<StrPart>, usize), Diag> {
    let b = &src.as_bytes()[..end];
    let mut parts = vec![];
    let mut cur: Vec<u8> = vec![];
    let mut i = start + 1;
    loop {
        if i >= b.len() || b[i] == b'\n' {
            return Err(Diag::new("E002", Span::new(start, i), "this string has no closing quote"));
        }
        match b[i] {
            b'"' => {
                i += 1;
                break;
            }
            b'\\' => {
                let e = *b.get(i + 1).unwrap_or(&b' ');
                if e == b'u' {
                    // `\u{e9}`
                    let z = src[i..end].find('}').unwrap_or(0);
                    let Some(c) = src[i..end].get(3..z).filter(|_| b.get(i + 2) == Some(&b'{')).and_then(|h| u32::from_str_radix(h, 16).ok()).and_then(char::from_u32) else {
                        return Err(Diag::new("E002", Span::new(i, i + 2), "write a character's number as `\\u{e9}`"));
                    };
                    cur.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
                    i += z + 1;
                    continue;
                }
                let c = match e {
                    b'n' => b'\n',
                    b't' => b'\t',
                    b'r' => b'\r',
                    b'0' => 0,
                    b'\\' | b'"' | b'{' | b'}' | b'\'' => e,
                    _ if b"dDwWsSbB.+*?()[]|^$-/123456789".contains(&e) => {
                        // A pattern. Raw strings have no escapes, so this only needs an `r`.
                        return Err(Diag::new("E002", Span::new(i, i + 2), "write a pattern as a raw string").fix("put `r` in front", Span::new(start, start), "r"));
                    }
                    _ => {
                        return Err(Diag::new("E002", Span::new(i, i + 2), "unknown escape").note(None, "known escapes: \\u{e9} \\n \\t \\r \\0 \\\\ \\\" \\{ \\}")
                            .fix("escape the backslash", Span::new(i, i + 1), "\\\\"))
                    }
                };
                cur.push(c);
                i += 2;
            }
            b'{' if b.get(i + 1) == Some(&b'{') => {
                cur.push(b'{');
                i += 2;
            }
            b'}' if b.get(i + 1) == Some(&b'}') => {
                cur.push(b'}');
                i += 2;
            }
            b'{' => {
                if !cur.is_empty() {
                    parts.push(StrPart::Text(String::from_utf8(std::mem::take(&mut cur)).unwrap()));
                }
                let s = i + 1;
                let mut d = 1;
                i += 1;
                while i < b.len() && d > 0 && b[i] != b'\n' {
                    match b[i] {
                        b'{' => d += 1,
                        b'}' => d -= 1,
                        b'"' => {
                            i += 1;
                            while i < b.len() && b[i] != b'"' && b[i] != b'\n' {
                                i += 1;
                            }
                        }
                        _ => {}
                    }
                    i += 1;
                }
                if d > 0 {
                    return Err(Diag::new("E002", Span::new(s - 1, i.min(end)), "`{` in a string starts an expression, and this one is never closed")
                        .fix("write a plain brace", Span::new(s - 1, s), "{{"));
                }
                parts.push(StrPart::Hole(Span::new(s, i - 1)));
            }
            c => {
                cur.push(c);
                i += 1;
            }
        }
    }
    if !cur.is_empty() || parts.is_empty() {
        parts.push(StrPart::Text(String::from_utf8(cur).unwrap()));
    }
    Ok((parts, i))
}
