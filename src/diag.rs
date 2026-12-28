//! Diagnostics: every error carries a code, a span, a message and, where we can work it out, the
//! exact edit that fixes it.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Span {
    pub lo: u32,
    pub hi: u32,
}
impl Span {
    pub fn new(lo: usize, hi: usize) -> Span {
        Span { lo: lo as u32, hi: hi as u32 }
    }
    pub fn to(self, o: Span) -> Span {
        Span { lo: self.lo.min(o.lo), hi: self.hi.max(o.hi) }
    }
}

#[derive(Clone, Debug)]
pub struct Edit {
    pub span: Span,
    pub text: String,
}

#[derive(Clone, Debug)]
pub struct Fix {
    pub title: String,
    pub edits: Vec<Edit>,
}

#[derive(Clone, Debug)]
pub struct Diag {
    pub code: &'static str,
    pub span: Span,
    pub msg: String,
    /// Other places that explain the error, e.g. where a variable was declared.
    pub notes: Vec<(Option<Span>, String)>,
    pub fix: Option<Fix>,
}

impl Diag {
    pub fn new(code: &'static str, span: Span, msg: impl Into<String>) -> Diag {
        Diag { code, span, msg: msg.into(), notes: vec![], fix: None }
    }
    pub fn note(mut self, span: Option<Span>, msg: impl Into<String>) -> Diag {
        self.notes.push((span, msg.into()));
        self
    }
    pub fn fix(mut self, title: impl Into<String>, span: Span, text: impl Into<String>) -> Diag {
        self.fix = Some(Fix { title: title.into(), edits: vec![Edit { span, text: text.into() }] });
        self
    }
}

/// 1-based line and column (in characters) of a byte offset.
pub fn line_col(src: &str, off: usize) -> (usize, usize) {
    let off = off.min(src.len());
    let before = &src.as_bytes()[..off];
    let line = before.iter().filter(|&&b| b == b'\n').count() + 1;
    let start = before.iter().rposition(|&b| b == b'\n').map(|p| p + 1).unwrap_or(0);
    let col = String::from_utf8_lossy(&before[start..]).chars().count() + 1;
    (line, col)
}

fn line_text(src: &str, off: usize) -> &str {
    let off = off.min(src.len());
    let b = src.as_bytes();
    let s = b[..off].iter().rposition(|&c| c == b'\n').map(|p| p + 1).unwrap_or(0);
    let e = b[off..].iter().position(|&c| c == b'\n').map(|p| p + off).unwrap_or(src.len());
    &src[s..e]
}

pub fn json_str(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

pub fn render_human(src: &str, file: &str, d: &Diag) -> String {
    let (l, c) = line_col(src, d.span.lo as usize);
    let text = line_text(src, d.span.lo as usize);
    let width = (d.span.hi.saturating_sub(d.span.lo) as usize).max(1).min(text.len().saturating_sub(c - 1).max(1));
    let pad = format!("{}", l).len();
    let mut o = format!("error[{}]: {}\n{:pad$}--> {}:{}:{}\n", d.code, d.msg, "", file, l, c, pad = pad + 1);
    o.push_str(&format!("{:pad$} |\n{} | {}\n{:pad$} | {}{}\n", "", l, text, "", " ".repeat(c - 1), "^".repeat(width), pad = pad));
    for (sp, m) in &d.notes {
        match sp {
            Some(sp) => {
                let (nl, nc) = line_col(src, sp.lo as usize);
                o.push_str(&format!("  note: {} (line {}, column {}: `{}`)\n", m, nl, nc, line_text(src, sp.lo as usize).trim()))
            }
            None => o.push_str(&format!("  note: {}\n", m)),
        }
    }
    if let Some(f) = &d.fix {
        o.push_str(&format!("  fix: {}\n", f.title));
        for e in &f.edits {
            let old = &src[e.span.lo as usize..e.span.hi as usize];
            if old.is_empty() {
                let (fl, fc) = line_col(src, e.span.lo as usize);
                o.push_str(&format!("       insert `{}` at {}:{}\n", e.text, fl, fc));
            } else {
                o.push_str(&format!("       replace `{}` with `{}`\n", old, e.text));
            }
        }
    }
    o
}

pub fn render_json(src: &str, file: &str, ds: &[Diag]) -> String {
    let mut o = format!("{{\"ok\":{},\"errors\":[", ds.is_empty());
    for (i, d) in ds.iter().enumerate() {
        if i > 0 {
            o.push(',');
        }
        let (l, c) = line_col(src, d.span.lo as usize);
        let (el, ec) = line_col(src, d.span.hi as usize);
        o.push_str(&format!(
            "{{\"code\":{},\"message\":{},\"file\":{},\"line\":{},\"column\":{},\"end_line\":{},\"end_column\":{},\"source\":{},\"notes\":[",
            json_str(d.code), json_str(&d.msg), json_str(file), l, c, el, ec, json_str(line_text(src, d.span.lo as usize))
        ));
        for (j, (sp, m)) in d.notes.iter().enumerate() {
            if j > 0 {
                o.push(',');
            }
            match sp {
                Some(sp) => {
                    let (nl, nc) = line_col(src, sp.lo as usize);
                    o.push_str(&format!("{{\"message\":{},\"line\":{},\"column\":{}}}", json_str(m), nl, nc))
                }
                None => o.push_str(&format!("{{\"message\":{}}}", json_str(m))),
            }
        }
        o.push_str("],\"fix\":");
        match &d.fix {
            None => o.push_str("null"),
            Some(f) => {
                o.push_str(&format!("{{\"title\":{},\"edits\":[", json_str(&f.title)));
                for (j, e) in f.edits.iter().enumerate() {
                    if j > 0 {
                        o.push(',');
                    }
                    o.push_str(&format!("{{\"start\":{},\"end\":{},\"text\":{}}}", e.span.lo, e.span.hi, json_str(&e.text)));
                }
                o.push_str("]}");
            }
        }
        o.push('}');
    }
    o.push_str("]}");
    o
}
