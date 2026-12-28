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
    "..=", "...", "**=", "**", "->", "=>", "==", "!=", "<=", ">=", "+=", "-=", "*=", "/=", "%=", "|=", "&=", "&&", "||", "..", "<<", ">>", "(", ")",
    "[", "]", "{", "}", ",", ":", ";", ".", "+", "-", "*", "/", "%", "<", ">", "=", "!", "?", "|", "&", "^", "~",
];

pub fn lex(src: &str, base: usize, end: usize) -> Result<Vec<Token>, Diag> {
    let b = &src.as_bytes()[..end];
    let mut i = base;
    let mut out: Vec<Token> = Vec::with_capacity((end - base) / 4 + 4);
    let mut depth: Vec<u8> = vec![];
    while i < b.len() {
        let c = b[i];
        match c {
            b' ' | b'\t' | b'\r' => i += 1,
            // The line goes on, as in Python.
            b'\\' if src[i + 1..end].trim_start_matches([' ', '\t', '\r']).starts_with('\n') => i = i + 1 + src[i + 1..end].find('\n').unwrap() + 1,
            b'\n' => {
                let nl = !matches!(depth.last(), Some(b'(') | Some(b'['));
                if nl && !matches!(out.last().map(|t| &t.tok), None | Some(Tok::Newline)) {
                    out.push(Token { tok: Tok::Newline, span: Span::new(i, i + 1) });
                }
                i += 1;
            }
            b'/' if b.get(i + 1) == Some(&b'/') => {
                if floor_div(src, i, end, &out)? {
                    let set = b.get(i + 2) == Some(&b'=');
                    out.push(Token { tok: Tok::P(if set { "//=" } else { "//" }), span: Span::new(i, i + 2 + set as usize) });
                    i += 2 + set as usize;
                    continue;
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
            b'f' if matches!(b.get(i + 1), Some(b'"' | b'\'')) => i += 1,
            b'r' if src[i + 1..end].starts_with("'''") || src[i + 1..end].starts_with("\"\"\"") => {
                let s = i + 4;
                let Some(e) = src[s..end].find(&src[i + 1..i + 4]) else {
                    return Err(Diag::new("E002", Span::new(i, s), "this string has no closing quotes"));
                };
                out.push(Token { tok: Tok::Str(vec![StrPart::Text(src[s..s + e].to_string())]), span: Span::new(i, s + e + 3) });
                i = s + e + 3;
            }
            b'r' if b.get(i + 1) == Some(&b'\'') => {
                let s = i + 2;
                let mut e = s;
                while e < b.len() && b[e] != b'\'' && b[e] != b'\n' {
                    e += 1 + (b[e] == b'\\') as usize;
                }
                if b.get(e) != Some(&b'\'') {
                    return Err(Diag::new("E002", Span::new(i, s), "this string has no closing quote"));
                }
                out.push(Token { tok: Tok::Str(vec![StrPart::Text(src[s..e].to_string())]), span: Span::new(i, e + 1) });
                i = e + 1;
            }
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
            b'"' | b'\'' => {
                let (parts, e) = lex_str(src, i, b.len())?;
                out.push(Token { tok: Tok::Str(parts), span: Span::new(i, e) });
                i = e;
            }
            _ => {
                let rest = &src[i..b.len()];
                let Some(p) = PUNCT.iter().find(|p| rest.starts_with(**p)) else {
                    let ch = rest.chars().next().unwrap();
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

/// After a value, `//` always divides, as in Python. A comment that stands there would change the
/// answer without a word, so two words side by side are an error. `#` starts a comment anywhere, and
/// so does `//` at any other place.
fn floor_div(src: &str, i: usize, end: usize, out: &[Token]) -> Result<bool, Diag> {
    match out.last().map(|t| &t.tok) {
        Some(Tok::Ident(w)) => {
            if matches!(w.as_str(), "else" | "return" | "break" | "continue" | "pass" | "loop" | "in" | "and" | "or" | "not" | "if") {
                return Ok(false);
            }
        }
        Some(Tok::Int(_) | Tok::Float(_) | Tok::Str(_) | Tok::P(")" | "]")) => {}
        _ => return Ok(false),
    }
    let line = src[i + 2..end].split('\n').next().unwrap_or("");
    let line = line.split(['#', ';', '"', '\'', ',']).next().unwrap_or("");
    let joins = |w: &str| matches!(w, "and" | "or" | "not" | "in" | "is" | "if" | "else" | "for" | "flow");
    let name = |w: &str| w.chars().all(|c| c.is_alphanumeric() || c == '_') && !joins(w);
    let w: Vec<&str> = line.split_whitespace().collect();
    if w.is_empty() || w.windows(2).any(|w| name(w[0]) && name(w[1])) {
        return Err(Diag::new("E001", Span::new(i, i + 2), "`//` divides here, as in Python").note(None, "a comment after a value starts with `#`"));
    }
    Ok(true)
}

fn lex_str(src: &str, start: usize, end: usize) -> Result<(Vec<StrPart>, usize), Diag> {
    let b = &src.as_bytes()[..end];
    let mut parts = vec![];
    let mut cur: Vec<u8> = vec![];
    let quote = b[start];
    // `\"\"\"` goes over lines.
    let long = b[start..].starts_with(&[quote; 3]);
    let mut i = start + if long { 3 } else { 1 };
    loop {
        if i >= b.len() || b[i] == b'\n' && !long {
            return Err(Diag::new("E002", Span::new(start, i), "this string has no closing quote"));
        }
        match b[i] {
            q if q == quote && long && !b[i..].starts_with(&[quote; 3]) => {
                cur.push(q);
                i += 1;
            }
            b'\\' if long && b.get(i + 1) == Some(&b'\n') => i += 2,
            _ if long && b[i..].starts_with(&[quote; 3]) => {
                i += 3;
                break;
            }
            q if q == quote => {
                i += 1;
                break;
            }
            b'\\' => {
                let e = *b.get(i + 1).unwrap_or(&b' ');
                // As in Python: `\xe9` and `\u00e9`.
                let size = match e { b'x' => 2, b'u' => 4, b'U' => 8, _ => 0 };
                if size > 0 && b.get(i + 2) != Some(&b'{') {
                    let h = src[i..end].get(2..2 + size).filter(|h| h.bytes().all(|c| c.is_ascii_hexdigit()));
                    if let Some(c) = h.and_then(|h| u32::from_str_radix(h, 16).ok()).and_then(char::from_u32) {
                        cur.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
                        i += 2 + size;
                        continue;
                    }
                }
                if matches!(e, b'x' | b'u' | b'U') {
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
                        q @ (b'"' | b'\'') => {
                            i += 1;
                            while i < b.len() && b[i] != q && b[i] != b'\n' {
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
