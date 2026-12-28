//! Recursive-descent parser. After an error it skips to the next statement or item, so one run
//! reports every independent mistake.

use crate::ast::*;
use crate::diag::{Diag, Span};
use crate::lex::{lex, StrPart, Tok, Token};

pub struct Parser<'a> {
    src: &'a str,
    t: Vec<Token>,
    p: usize,
    pub errs: Vec<Diag>,
    /// In a loop or `if` header, `Name {` starts the block and not a struct value.
    no_struct: bool,
    nest: u32,
    /// In a comprehension, `if` after what it goes over starts its condition.
    no_if: bool,
    /// The name of a `lambda` in a sort key, and whether it stands for a map's (key, value).
    lambda: Option<(String, bool)>,
    /// Structs written in place, as in `{str: {n: int, worst: float}}`.
    anon: Vec<Struct>,
    pats: crate::py::Patterns,
    /// How far the line is indented that the statement at hand starts on.
    margin: usize,
    /// In a comprehension, names that stand for a part of what it goes over: `[a for (a, b), n in ..]`.
    alias: Vec<(String, String, i64)>,
}
type R<T> = Result<T, Diag>;

pub fn parse(src: &str) -> (Program, Vec<Diag>) {
    let mut errs = vec![];
    let t = match lex(src, 0, src.len()) {
        Ok(t) => t,
        Err(d) => {
            errs.push(d);
            return (Program::default(), errs);
        }
    };
    let mut p = Parser { src, t, p: 0, errs, no_struct: false, nest: 0, no_if: false, lambda: None, anon: vec![], pats: Default::default(), margin: 0, alias: vec![] };
    let mut prog = p.program();
    prog.structs.append(&mut p.anon);
    (prog, p.errs)
}

const KEYWORDS: &[&str] = &["let", "var", "if", "else", "while", "for", "flow", "in", "return", "break", "continue", "fn", "struct", "test", "assert", "true", "false", "const"];

impl<'a> Parser<'a> {
    fn cur(&self) -> &Tok {
        &self.t[self.p].tok
    }
    fn span(&self) -> Span {
        self.t[self.p].span
    }
    fn prev(&self) -> Span {
        self.t[self.p.saturating_sub(1)].span
    }
    fn at(&self, s: &str) -> bool {
        match self.cur() {
            Tok::P(p) => *p == s,
            Tok::Ident(i) => i == s,
            _ => false,
        }
    }
    fn at_n(&self, n: usize, s: &str) -> bool {
        match self.t.get(self.p + n).map(|t| &t.tok) {
            Some(Tok::P(p)) => *p == s,
            Some(Tok::Ident(i)) => i == s,
            _ => false,
        }
    }
    fn bump(&mut self) {
        if self.p + 1 < self.t.len() {
            self.p += 1;
        }
    }
    fn eat(&mut self, s: &str) -> bool {
        if self.at(s) {
            self.bump();
            true
        } else {
            false
        }
    }
    fn nl(&mut self) {
        while matches!(self.cur(), Tok::Newline) || self.at(";") {
            self.bump();
        }
    }
    fn found(&self) -> String {
        match self.cur() {
            Tok::Newline => "the end of the line".into(),
            Tok::Eof => "the end of the file".into(),
            _ => format!("`{}`", &self.src[self.span().lo as usize..self.span().hi as usize]),
        }
    }
    fn expect(&mut self, s: &'static str, ctx: &str) -> R<()> {
        if self.eat(s) {
            return Ok(());
        }
        let at = Span { lo: self.prev().hi, hi: self.prev().hi };
        // In a list with more on the same line, a comma is what's missing.
        let add = if ctx.starts_with("or `,`") && !matches!(self.cur(), Tok::Newline | Tok::Eof) { "," } else { s };
        Err(Diag::new("E010", self.span(), format!("expected `{}` {}, found {}", s, ctx, self.found())).fix(format!("add `{}`", add), at, add))
    }
    fn name(&mut self, what: &str) -> R<Name> {
        if let Tok::Ident(s) = self.cur() {
            let n = Name { s: s.clone(), span: self.span() };
            // Fields are often named after someone else's JSON, and nothing else can stand there.
            if KEYWORDS.contains(&n.s.as_str()) && !what.starts_with("a field") {
                return Err(Diag::new("E010", n.span, format!("`{}` is a keyword and can't name {}", n.s, what)).fix("use another name", n.span, format!("{}_", n.s)));
            }
            self.bump();
            Ok(n)
        } else {
            Err(Diag::new("E010", self.span(), format!("expected a name for {}, found {}", what, self.found())))
        }
    }

    fn program(&mut self) -> Program {
        let mut pr = Program::default();
        let mut script: Vec<Stmt> = vec![];
        loop {
            self.nl();
            if matches!(self.cur(), Tok::Eof) {
                break;
            }
            let start = self.p;
            if !["fn", "struct", "test", "const", "pub", "import", "use", "from", "def", "function", "func", "class", "enum", "impl", "type", "#"].iter().any(|k| self.at(k)) {
                // Statements on their own are the program.
                if self.at("if") && matches!(&self.t[self.p + 1].tok, Tok::Ident(n) if n == "__name__") {
                    // `if __name__ == "__main__": main()`: `main` runs by itself.
                    if let Err(d) = self.stmt() {
                        self.errs.push(d);
                        self.skip_line();
                    }
                    continue;
                }
                match self.stmt() {
                    Ok(s) => {
                        if !matches!(self.cur(), Tok::Newline | Tok::Eof | Tok::Ident(_)) && !self.at(";") {
                            self.errs.push(Diag::new("E010", self.span(), format!("expected the end of the statement, found {}", self.found())));
                            self.skip_line();
                        }
                        script.push(s);
                    }
                    Err(d) => {
                        self.errs.push(d);
                        if self.p == start {
                            self.bump();
                        }
                        self.skip_line();
                    }
                }
                continue;
            }
            let r = self.item(&mut pr);
            if let Err(d) = r {
                self.errs.push(d);
                if self.p == start {
                    self.bump();
                }
                // Skip to something that can start an item at the left margin.
                while !matches!(self.cur(), Tok::Eof) {
                    let lo = self.span().lo as usize;
                    let margin = lo == 0 || self.src.as_bytes()[lo - 1] == b'\n';
                    if margin && (self.at("fn") || self.at("struct") || self.at("test") || self.at("const")) {
                        break;
                    }
                    self.bump();
                }
            }
        }
        if let (Some(a), Some(b)) = (script.first(), script.last()) {
            let (a, z) = (a.span, a.span.to(b.span));
            if pr.fns.iter().any(|f| f.name.s == "main") {
                self.errs.push(Diag::new("E010", a, "this statement is outside every function, and the program has a `main`").note(None, "move it into `main`, or leave `main` out and write all statements like this"));
                return pr;
            }
            let any = Expr { k: ExprKind::Str(vec![StrPieceX::Text("*".into())], "*".into()), span: a };
            // The checker finds out where it may write.
            let at = Span { lo: a.lo, hi: a.lo };
            pr.fns.push(Fn { name: Name { s: "main".into(), span: at }, params: vec![], ret: None, reads: vec![any], writes: vec![], body: Block { stmts: script, span: z }, sig_end: a.lo, whole: z });
            pr.script = true;
        }
        pr
    }
    /// The fields of a struct, after its `{`.
    fn fields(&mut self) -> R<Vec<Param>> {
        let mut fields = vec![];
        loop {
            self.nl();
            if self.eat("}") {
                break;
            }
            let n = self.name("a field")?;
            // A field without a type has its default's, and is text without one.
            let mut ty = if self.at(",") || self.at("}") || self.at("=") || matches!(self.cur(), Tok::Newline) { TyX { k: TyKind::Named("str".into()), span: n.span } } else {
                self.expect(":", "between a field and its type")?;
                self.ty()?
            };
            let bare = ty.span == n.span;
            let default = if self.eat("=") { Some(self.expr()?) } else { None };
            if let (true, Some(d)) = (bare, &default) {
                let v = if let ExprKind::Neg(x) = &d.k { x } else { d };
                let t = match v.k { ExprKind::Int(_) => "int", ExprKind::Float(_) => "float", ExprKind::Bool(_) => "bool", _ => "str" };
                ty.k = TyKind::Named(t.into());
            }
            fields.push(Param { name: n, mutable: false, ty, default });
            if !self.eat(",") {
                if matches!(self.cur(), Tok::Newline) {
                    continue;
                }
                self.expect("}", "or `,` after a field")?;
                break;
            }
        }
        Ok(fields)
    }

    fn item(&mut self, pr: &mut Program) -> R<()> {
        let sp = self.span();
        self.margin = self.indent(sp).0;
        if self.at("pub") {
            return Err(Diag::new("E011", sp, "there is no `pub`: everything in a file is visible").fix("remove `pub`", Span { lo: sp.lo, hi: self.t[self.p + 1].span.lo }, ""));
        }
        if self.eat("struct") {
            let name = self.name("a struct")?;
            self.expect("{", "after the struct's name")?;
            let fields = self.fields()?;
            pr.decls.push(sp.to(self.prev()));
            pr.structs.push(Struct { name, fields });
            return Ok(());
        }
        if self.eat("fn") || self.eat("def") || self.eat("func") {
            let name = self.name("a function")?;
            self.expect("(", "after the function's name")?;
            let mut params = vec![];
            loop {
                self.nl();
                if self.eat(")") {
                    break;
                }
                let mutable = self.eat("mut");
                let n = self.name("a parameter")?;
                if !self.at(":") {
                    return Err(Diag::new("E010", n.span, format!("parameter `{}` needs a type", n.s)).fix("add a type", Span { lo: n.span.hi, hi: n.span.hi }, ": int"));
                }
                self.bump();
                let mutable = self.eat("mut") || mutable;
                let ty = self.ty()?;
                let default = if self.eat("=") { Some(self.expr()?) } else { None };
                params.push(Param { name: n, mutable, ty, default });
                self.nl();
                if !self.eat(",") {
                    self.expect(")", "or `,` after a parameter")?;
                    break;
                }
            }
            let mut ret = if self.eat("->") { Some(self.ty()?) } else { None };
            let sig_end = self.prev().hi;
            let (mut reads, mut writes) = (vec![], vec![]);
            loop {
                let v = if self.eat("reads") {
                    &mut reads
                } else if self.eat("writes") {
                    &mut writes
                } else {
                    break;
                };
                let mut tmp = vec![];
                loop {
                    let old = std::mem::replace(&mut self.no_struct, true);
                    let e = self.expr();
                    self.no_struct = old;
                    tmp.push(e?);
                    if !self.eat(",") {
                        break;
                    }
                    self.nl();
                }
                v.extend(tmp);
            }
            if ret.is_none() && self.eat("->") {
                // `reads` may stand on either side of the result's type.
                ret = Some(self.ty()?);
            }
            let mut body = self.block("the function's body")?;
            for p in params.iter().filter(|p| !p.mutable) {
                own(&p.name, &mut body);
            }
            pr.fns.push(Fn { name, params, ret, reads, writes, body, sig_end, whole: sp.to(self.prev()) });
            return Ok(());
        }
        if self.eat("test") {
            let Tok::Str(parts) = self.cur().clone() else {
                return Err(Diag::new("E010", self.span(), "a test needs a name in quotes").fix("add a name", Span { lo: sp.hi, hi: sp.hi }, " \"works\""));
            };
            let name = parts.iter().map(|p| match p { StrPart::Text(t) => t.clone(), StrPart::Hole(s) => self.src[s.lo as usize..s.hi as usize].to_string() }).collect();
            self.bump();
            let body = self.block("the test")?;
            pr.tests.push(Test { name, span: sp, body });
            return Ok(());
        }
        if self.eat("const") {
            let name = self.name("a constant")?;
            if self.eat(":") {
                self.ty()?;
            }
            self.expect("=", "after the constant's name")?;
            let e = self.expr()?;
            pr.decls.push(sp.to(self.prev()));
            pr.consts.push((name, e));
            return Ok(());
        }
        if self.at("import") || self.at("use") || self.at("from") {
            let py = !self.at("use");
            while py && matches!(self.t.get(self.p + 1).map(|t| &t.tok), Some(Tok::Ident(n)) if crate::py::MODULES.contains(&n.as_str())) {
                self.p += 2;
                if self.at(",") {
                    continue;
                }
                while !matches!(self.cur(), Tok::Newline | Tok::Eof) && !self.at(";") {
                    self.bump();
                }
                return Ok(());
            }
            return Err(Diag::new("E011", sp, "there are no imports: everything built in is already in scope").note(None, "files: `json`, `csv`, `lines`, `scan`, `read`, `write`; numbers: `sqrt`, `min`, `max` and others; arrays, maps and strings have methods"));
        }
        Err(Diag::new("E010", sp, format!("expected `fn`, `struct`, `test` or `const` here, found {}", self.found()))
            .note(None, "statements go inside a function; a program starts at `fn main()`"))
    }

    fn ty(&mut self) -> R<TyX> {
        let s = self.span();
        if self.eat("[") {
            let t = self.ty()?;
            self.expect("]", "after an array's element type")?;
            return Ok(TyX { k: TyKind::Array(Box::new(t)), span: s.to(self.prev()) });
        }
        if self.eat("{") {
            // `{str: int}` is a map; `{path: str, ms: float = 0.0}` and `{path, user}` are records.
            let map = matches!(self.cur(), Tok::Ident(n) if ["int", "str", "bool", "float", "String", "string", "i64", "Int"].contains(&n.as_str())) && !matches!(self.cur(), Tok::Newline);
            if !map && matches!(self.cur(), Tok::Ident(_) | Tok::Newline) {
                let fields = self.fields()?;
                let sp = s.to(self.prev());
                let name: String = self.src[sp.lo as usize..sp.hi as usize].split_whitespace().collect::<Vec<_>>().join(" ");
                if !self.anon.iter().any(|a| a.name.s == name) {
                    self.anon.push(Struct { name: Name { s: name.clone(), span: sp }, fields });
                }
                return Ok(TyX { k: TyKind::Named(name), span: sp });
            }
            let k = self.ty()?;
            if self.at("}") {
                self.bump();
                let sp = s.to(self.prev());
                // `{str}` is a set: a map to `bool`.
                let b = TyX { k: TyKind::Named("bool".into()), span: sp };
                return Ok(TyX { k: TyKind::Map(Box::new(k), Box::new(b)), span: sp });
            }
            self.expect(":", "between a map's key and value types")?;
            let v = self.ty()?;
            self.expect("}", "after a map's value type")?;
            return Ok(TyX { k: TyKind::Map(Box::new(k), Box::new(v)), span: s.to(self.prev()) });
        }
        if self.eat("(") {
            let mut v = vec![self.ty()?];
            while self.eat(",") {
                v.push(self.ty()?);
            }
            self.expect(")", "after a tuple's types")?;
            return Ok(TyX { k: TyKind::Tuple(v), span: s.to(self.prev()) });
        }
        let n = self.name("a type")?;
        let alias = match n.s.as_str() {
            "i64" | "i32" | "u64" | "u32" | "usize" | "Int" | "number" | "integer" => Some("int"),
            "f64" | "f32" | "double" | "Float" => Some("float"),
            "String" | "string" | "text" => Some("str"),
            "boolean" | "Bool" => Some("bool"),
            _ => None,
        };
        if let Some(a) = alias {
            self.errs.push(Diag::new("E012", n.span, format!("there is no type `{}`; use `{}`", n.s, a)).fix(format!("use `{}`", a), n.span, a));
            return Ok(TyX { k: TyKind::Named(a.into()), span: n.span });
        }
        if self.at("<") && matches!(n.s.as_str(), "Vec" | "List" | "Array" | "HashMap" | "Map" | "Option") {
            return Err(Diag::new("E012", n.span, "write arrays as `[T]` and maps as `{K: V}`"));
        }
        Ok(TyX { k: TyKind::Named(n.s), span: n.span })
    }

    fn block(&mut self, what: &str) -> R<Block> {
        let s = self.span();
        if self.eat(":") {
            if matches!(self.cur(), Tok::Newline) {
                return self.indented(s, what);
            }
            // `if n > 5: print(n)` on one line.
            let old = std::mem::replace(&mut self.no_struct, false);
            let mut stmts = vec![self.stmt()?];
            while self.eat(";") {
                stmts.push(self.stmt()?);
            }
            self.no_struct = old;
            return Ok(Block { stmts, span: s.to(self.prev()) });
        }
        self.expect("{", &format!("to start {}", what))?;
        let old = std::mem::replace(&mut self.no_struct, false);
        let mut stmts = vec![];
        loop {
            self.nl();
            if self.eat("}") {
                break;
            }
            if matches!(self.cur(), Tok::Eof) {
                self.no_struct = old;
                return Err(Diag::new("E010", s, "this `{` is never closed"));
            }
            let start = self.p;
            match self.stmt() {
                Ok(st) => {
                    // Two statements on one line need nothing between them, as in `{ a += 1  b += 1 }`.
                    if !matches!(self.cur(), Tok::Newline | Tok::Eof | Tok::Ident(_)) && !self.at("}") && !self.at(";") {
                        self.errs.push(Diag::new("E010", self.span(), format!("expected the end of the statement, found {}", self.found())));
                        self.skip_line();
                    }
                    stmts.push(st)
                }
                Err(d) => {
                    self.errs.push(d);
                    if self.p == start {
                        self.bump();
                    }
                    self.skip_line();
                }
            }
        }
        self.no_struct = old;
        Ok(Block { stmts, span: s.to(self.prev()) })
    }
    /// How far the line of this place is indented, and whether the place is the first thing on it.
    fn indent(&self, at: Span) -> (usize, bool) {
        let b = &self.src.as_bytes()[..at.lo as usize];
        let line = &b[b.iter().rposition(|c| *c == b'\n').map_or(0, |i| i + 1)..];
        let blank = line.iter().take_while(|c| matches!(c, b' ' | b'\t')).count();
        (line[..blank].iter().fold(0, |n, c| if *c == b'\t' { (n / 8 + 1) * 8 } else { n + 1 }), blank == line.len())
    }
    /// A block after `:`, as in Python: the lines indented further than the one it belongs to.
    fn indented(&mut self, colon: Span, what: &str) -> R<Block> {
        let base = self.margin;
        let old = std::mem::replace(&mut self.no_struct, false);
        let mut stmts = vec![];
        let mut col = None;
        let r = loop {
            let save = self.p;
            self.nl();
            let (at, first) = self.indent(self.span());
            let end = matches!(self.cur(), Tok::Eof) || self.at("}");
            if first || end {
                if end || at <= base {
                    self.p = save;
                    break if col.is_none() { Err(Diag::new("E010", colon, format!("{} is missing: indent it, or put it in braces", what))) } else { Ok(()) };
                }
                let col = *col.get_or_insert(at);
                if at != col {
                    self.errs.push(Diag::new("E010", self.span(), format!("this line is indented by {}, and the block's first line by {}", at, col)));
                }
            }
            let start = self.p;
            match self.stmt() {
                Ok(st) => {
                    if !matches!(self.cur(), Tok::Newline | Tok::Eof | Tok::Ident(_)) && !self.at("}") && !self.at(";") {
                        self.errs.push(Diag::new("E010", self.span(), format!("expected the end of the statement, found {}", self.found())));
                        self.skip_line();
                    }
                    stmts.push(st)
                }
                Err(d) => {
                    self.errs.push(d);
                    if self.p == start {
                        self.bump();
                    }
                    self.skip_line();
                }
            }
        };
        self.no_struct = old;
        self.margin = base;
        r?;
        Ok(Block { stmts, span: colon.to(self.prev()) })
    }
    fn skip_line(&mut self) {
        let mut d = 0i32;
        while !matches!(self.cur(), Tok::Eof) {
            if d <= 0 && (matches!(self.cur(), Tok::Newline) || self.at("}")) {
                break;
            }
            if self.at("{") {
                d += 1
            }
            if self.at("}") {
                d -= 1
            }
            self.bump();
        }
    }

    fn header(&mut self) -> R<Expr> {
        let old = std::mem::replace(&mut self.no_struct, true);
        let e = self.expr();
        self.no_struct = old;
        e
    }

    /// `k, v`, `(k, v)`, or with parts of their own: `(a, b), n`. Those come with a name for the whole.
    #[allow(clippy::type_complexity)]
    fn loop_names(&mut self) -> R<(Vec<Name>, Vec<(Name, Vec<Name>)>)> {
        let mut items: Vec<Result<Name, (Span, Vec<Name>)>> = vec![];
        loop {
            let at = self.span();
            if self.eat("(") {
                let mut v = vec![self.name("the loop variable")?];
                while self.eat(",") && !self.at(")") {
                    v.push(self.name("the loop variable")?);
                }
                self.expect(")", "after the loop's names")?;
                items.push(Err((at.to(self.prev()), v)));
            } else {
                items.push(Ok(self.name("the loop variable")?));
            }
            if !self.eat(",") {
                break;
            }
        }
        if let [Err((_, v))] = &items[..] {
            return Ok((v.clone(), vec![]));
        }
        let mut inner = vec![];
        let names = items.into_iter().map(|i| match i {
            Ok(n) => n,
            Err((span, v)) => {
                let n = Name { s: format!("parts at {}", span.lo), span };
                inner.push((n.clone(), v));
                n
            }
        }).collect();
        Ok((names, inner))
    }
    fn stmt(&mut self) -> R<Stmt> {
        let s = self.span();
        self.margin = self.indent(s).0;
        let mk = |k, e: Span| Stmt { k, span: s.to(e) };
        if self.at("let") || self.at("var") {
            let mut mutable = self.at("var");
            self.bump();
            if self.at("mut") {
                let m = self.span();
                self.errs.push(Diag::new("E011", s.to(m), "write `var` for a variable that changes").fix("use `var`", s.to(m), "var"));
                self.bump();
                mutable = true;
            }
            let close = if self.eat("(") { Some(")") } else if self.eat("[") { Some("]") } else { None };
            let name = self.name("a variable")?;
            if close.is_some() || self.at(",") {
                let mut names = vec![name];
                while self.eat(",") {
                    names.push(self.name("a variable")?);
                }
                if let Some(c) = close {
                    self.expect(c, "after the variables")?;
                }
                self.expect("=", "after the variables")?;
                let e = self.values()?;
                let to = names.into_iter().map(|n| (n.s != "_").then_some(Expr { span: n.span, k: ExprKind::Name(n.s) })).collect();
                return Ok(take_apart(s.to(self.prev()), to, e, Some(mutable)));
            }
            let ty = if self.eat(":") { Some(self.ty()?) } else { None };
            self.expect("=", "after the variable's name")?;
            let e = self.expr()?;
            self.pats.remove(&name.s);
            if let Some(p) = crate::py::compiled(&e) {
                self.pats.insert(name.s, p);
                return Ok(mk(StmtKind::Group(vec![]), self.prev()));
            }
            return Ok(mk(StmtKind::Let { mutable, name, ty, e }, self.prev()));
        }
        if self.at("if") {
            return self.if_stmt();
        }
        if self.eat("while") {
            let c = self.header()?;
            let b = self.block("the loop's body")?;
            return Ok(mk(StmtKind::While(c, b), self.prev()));
        }
        if self.eat("loop") {
            let b = self.block("the loop's body")?;
            return Ok(mk(StmtKind::While(Expr { k: ExprKind::Bool(true), span: s }, b), self.prev()));
        }
        if self.at("for") || (self.at("flow") && matches!(self.t[self.p + 1].tok, Tok::Ident(_) | Tok::P("("))) {
            let flow = self.at("flow");
            self.bump();
            let (names, inner) = self.loop_names()?;
            self.expect("in", "after the loop variable")?;
            let it = self.header()?;
            let mut body = self.block("the loop's body")?;
            names.iter().chain(inner.iter().flat_map(|g| &g.1)).for_each(|n| own(n, &mut body));
            for (n, parts) in inner.into_iter().rev() {
                let to = parts.into_iter().map(|n| (n.s != "_").then_some(Expr { span: n.span, k: ExprKind::Name(n.s) })).collect();
                body.stmts.insert(0, take_apart(n.span, to, Expr { span: n.span, k: ExprKind::Name(n.s) }, Some(false)));
            }
            return Ok(mk(StmtKind::For { flow, names, it, body }, self.prev()));
        }
        if self.eat("return") {
            let e = if matches!(self.cur(), Tok::Newline) || self.at("}") || self.at(";") { None } else { Some(self.values()?) };
            return Ok(mk(StmtKind::Return(e), self.prev()));
        }
        if self.eat("break") {
            return Ok(mk(StmtKind::Break, s));
        }
        if self.eat("continue") {
            return Ok(mk(StmtKind::Continue, s));
        }
        if self.at("pass") && matches!(self.t[self.p + 1].tok, Tok::Newline | Tok::Eof) {
            self.bump();
            return Ok(mk(StmtKind::Group(vec![]), s));
        }
        if self.at("del") && matches!(self.t[self.p + 1].tok, Tok::Ident(_)) {
            self.bump();
            let e = self.expr()?;
            let ExprKind::Index(o, i) = e.k else { return Err(Diag::new("E010", e.span, "`del` takes something out of an array or a map: `del m[k]`")) };
            let e = Expr { k: ExprKind::Method(o, Name { s: "remove at".into(), span: s }, vec![Arg { name: None, mutable: None, e: *i }]), span: e.span };
            return Ok(mk(StmtKind::Expr(e), self.prev()));
        }
        if self.eat("assert") {
            let e = self.expr()?;
            return Ok(mk(StmtKind::Assert(e), self.prev()));
        }
        let e = self.values()?;
        if let (ExprKind::Tuple(v), true) = (&e.k, self.at("=")) {
            self.bump();
            let r = self.values()?;
            let to = v.iter().map(|e| (!matches!(&e.k, ExprKind::Name(n) if n == "_")).then(|| e.clone())).collect();
            return Ok(take_apart(s.to(self.prev()), to, r, None));
        }
        for (t, op) in [("=", AssignOp::Set), ("+=", AssignOp::Add), ("-=", AssignOp::Sub), ("*=", AssignOp::Mul), ("/=", AssignOp::Div), ("%=", AssignOp::Rem), ("|=", AssignOp::Or), ("&=", AssignOp::And)] {
            if self.at(t) {
                self.bump();
                let mut r = self.values()?;
                if op == AssignOp::Set && self.at("=") {
                    // `a = b = 0`
                    let mut to = vec![e, r];
                    while self.eat("=") {
                        to.push(self.values()?);
                    }
                    r = to.pop().unwrap();
                    // A list or map is one, with several names.
                    let one = matches!(&r.k, ExprKind::Int(_) | ExprKind::Float(_) | ExprKind::Str(..) | ExprKind::Bool(_) | ExprKind::Name(_));
                    let first = to[0].clone();
                    let v = to.into_iter().enumerate().map(|(i, t)| mk(StmtKind::Assign(t, op, if i == 0 || one { r.clone() } else { first.clone() }), self.prev())).collect();
                    return Ok(mk(StmtKind::Group(v), self.prev()));
                }
                if let (ExprKind::Name(n), AssignOp::Set) = (&e.k, op) {
                    self.pats.remove(n);
                    if let Some(p) = crate::py::compiled(&r) {
                        self.pats.insert(n.clone(), p);
                        return Ok(mk(StmtKind::Group(vec![]), self.prev()));
                    }
                }
                return Ok(mk(StmtKind::Assign(e, op, r), self.prev()));
            }
        }
        for (t, f) in [("//=", "floor_div"), ("**=", "pow")] {
            if self.at(t) {
                let at = self.span();
                self.bump();
                let r = self.values()?;
                let r = builtin(f, e.clone(), r, at);
                return Ok(mk(StmtKind::Assign(e, AssignOp::Set, r), self.prev()));
            }
        }
        for (t, op) in [("max", AssignOp::Max), ("min", AssignOp::Min)] {
            if self.at(t) && self.at_n(1, "=") {
                self.bump();
                self.bump();
                let r = self.expr()?;
                return Ok(mk(StmtKind::Assign(e, op, r), self.prev()));
            }
        }
        if self.at("+") && self.at_n(1, "+") {
            self.bump();
            self.bump();
            let one = Expr { k: ExprKind::Int(1), span: self.prev() };
            return Ok(mk(StmtKind::Assign(e, AssignOp::Add, one), self.prev()));
        }
        Ok(mk(StmtKind::Expr(e), self.prev()))
    }
    /// `a, b` is a tuple; one value is itself.
    fn values(&mut self) -> R<Expr> {
        let e = self.expr()?;
        if !self.at(",") {
            return Ok(e);
        }
        let s = e.span;
        let mut v = vec![e];
        while self.eat(",") {
            v.push(self.expr()?);
        }
        Ok(Expr { k: ExprKind::Tuple(v), span: s.to(self.prev()) })
    }
    fn if_stmt(&mut self) -> R<Stmt> {
        let s = self.span();
        self.expect("if", "")?;
        let c = self.header()?;
        let margin = self.margin;
        let braces = self.at("{");
        let t = self.block("the `if` body")?;
        self.margin = margin;
        // `else` may start the next line. After indented lines it belongs to the `if` that it stands under.
        let save = self.p;
        self.nl();
        let (at, first) = self.indent(self.span());
        if !self.at("else") && !self.at("elif") || !braces && first && at != margin {
            self.p = save;
            return Ok(Stmt { k: StmtKind::If(c, t, None), span: s.to(self.prev()) });
        }
        if self.at("elif") {
            self.t[self.p].tok = Tok::Ident("if".into());
        } else {
            self.bump();
        }
        let e = if self.at("if") {
            let i = self.if_stmt()?;
            let sp = i.span;
            Block { stmts: vec![i], span: sp }
        } else {
            self.block("the `else` body")?
        };
        Ok(Stmt { k: StmtKind::If(c, t, Some(e)), span: s.to(self.prev()) })
    }

    pub fn expr(&mut self) -> R<Expr> {
        self.nest += 1;
        if self.nest > 200 {
            self.nest = 0;
            return Err(Diag::new("E010", self.span(), "this expression is nested too deeply"));
        }
        let no_if = std::mem::take(&mut self.no_if);
        let mut e = self.range();
        if let (false, true, Ok(a)) = (no_if, self.at("if"), &e) {
            // `a if c else b`
            let a = a.clone();
            self.bump();
            let c = self.bin(0)?;
            self.expect("else", "after the condition: `a if c else b`, or `if c { a } else { b }`")?;
            let b = self.expr()?;
            let sp = a.span.to(b.span);
            e = Ok(Expr { k: ExprKind::If(Box::new(c), Box::new(a), Box::new(b)), span: sp });
        }
        self.nest = self.nest.saturating_sub(1);
        e
    }
    fn range(&mut self) -> R<Expr> {
        let a = self.bin(0)?;
        if self.at("..") || self.at("..=") {
            if self.at_n(1, "]") {
                return Ok(a);
            }
            let inc = self.at("..=");
            self.bump();
            let b = self.bin(0)?;
            let sp = a.span.to(b.span);
            return Ok(Expr { k: ExprKind::Range(Box::new(a), Box::new(b), inc), span: sp });
        }
        Ok(a)
    }
    fn binop(&self) -> Option<(BinOp, u8)> {
        use BinOp::*;
        Some(match self.cur() {
            Tok::P(p) => match *p {
                "||" => (Or, 1),
                "&&" => (And, 2),
                "==" => (Eq, 3),
                "!=" => (Ne, 3),
                "<" => (Lt, 3),
                "<=" => (Le, 3),
                ">" => (Gt, 3),
                ">=" => (Ge, 3),
                "|" => (BitOr, 4),
                "^" => (BitXor, 5),
                "&" => (BitAnd, 6),
                "<<" => (Shl, 7),
                ">>" => (Shr, 7),
                "+" => (Add, 8),
                "-" => (Sub, 8),
                "*" => (Mul, 9),
                "/" => (Div, 9),
                "%" => (Rem, 9),
                "//" => (Div, 9),
                _ => return None,
            },
            Tok::Ident(i) => match i.as_str() {
                "or" => (Or, 1),
                "and" => (And, 2),
                "in" => (In, 3),
                _ => return None,
            },
            _ => return None,
        })
    }
    fn bin(&mut self, min: u8) -> R<Expr> {
        let mut a = self.unary()?;
        loop {
            if min < 3 && self.at("not") && self.at_n(1, "in") {
                self.bump();
                self.bump();
                let b = self.bin(3)?;
                let sp = a.span.to(b.span);
                a = Expr { k: ExprKind::Not(Box::new(Expr { k: ExprKind::Bin(BinOp::In, Box::new(a), Box::new(b)), span: sp })), span: sp };
                continue;
            }
            if self.at("+") && self.at_n(1, "+") {
                // `n++`, a statement.
                break;
            }
            let Some((op, pr)) = self.binop() else { break };
            if pr <= min {
                break;
            }
            // `best max= x` and `x += 1` are statements, not operators.
            let floor = self.at("//");
            self.bump();
            self.nl_in_expr();
            let b = self.bin(pr)?;
            if floor {
                let sp = a.span.to(b.span);
                a = builtin("floor_div", a, b, sp);
                continue;
            }
            if pr == 3 {
                let last = match &a.k { ExprKind::Bin(BinOp::And, _, l) => l, _ => &a };
                if let ExprKind::Bin(o2, _, y) = &last.k {
                    if matches!(o2, BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge) && self.src.as_bytes()[a.span.hi as usize - 1] != b')' {
                        // `1 <= x < 10`
                        let (sp, right) = (y.span.to(b.span), y.clone());
                        let whole = a.span.to(b.span);
                        let b = Expr { k: ExprKind::Bin(op, right, Box::new(b)), span: sp };
                        a = Expr { k: ExprKind::Bin(BinOp::And, Box::new(a), Box::new(b)), span: whole };
                        continue;
                    }
                }
            }
            let sp = a.span.to(b.span);
            if let (BinOp::Rem, ExprKind::Str(p, raw)) = (op, &a.k) {
                if let Some(e) = percent(p, raw, &b, sp)? {
                    a = e;
                    continue;
                }
            }
            a = Expr { k: ExprKind::Bin(op, Box::new(a), Box::new(b)), span: sp };
        }
        Ok(a)
    }
    fn nl_in_expr(&mut self) {
        while matches!(self.cur(), Tok::Newline) {
            self.bump();
        }
    }
    fn unary(&mut self) -> R<Expr> {
        let s = self.span();
        if self.eat("-") {
            let e = self.unary()?;
            let sp = s.to(e.span);
            return Ok(match e.k {
                ExprKind::Int(i) => Expr { k: ExprKind::Int(i.wrapping_neg()), span: sp },
                ExprKind::Float(f) => Expr { k: ExprKind::Float(-f), span: sp },
                _ => Expr { k: ExprKind::Neg(Box::new(e)), span: sp },
            });
        }
        if self.eat("!") {
            let e = self.unary()?;
            let sp = s.to(e.span);
            return Ok(Expr { k: ExprKind::Not(Box::new(e)), span: sp });
        }
        if self.eat("not") {
            let e = self.bin(2)?;
            let sp = s.to(e.span);
            return Ok(Expr { k: ExprKind::Not(Box::new(e)), span: sp });
        }
        let a = self.postfix()?;
        if self.eat("**") {
            // Binds tighter than a minus on its left, and to the right first.
            let b = self.unary()?;
            let sp = s.to(b.span);
            return Ok(builtin("pow", a, b, sp));
        }
        Ok(a)
    }
    /// Is there a comma between the parentheses that start here?
    fn tuple_ahead(&self) -> bool {
        let mut d = 0;
        for t in &self.t[self.p..] {
            match &t.tok {
                Tok::P("(" | "[" | "{") => d += 1,
                Tok::P(")" | "]" | "}") => {
                    d -= 1;
                    if d == 0 {
                        return false;
                    }
                }
                Tok::P(",") if d == 1 => return true,
                Tok::Eof => return false,
                _ => {}
            }
        }
        false
    }
    fn args(&mut self, reads: bool) -> R<Vec<Arg>> {
        let old = std::mem::replace(&mut self.no_struct, false);
        let mut v = vec![];
        loop {
            self.nl();
            if self.eat(")") {
                break;
            }
            let name = if matches!(self.cur(), Tok::Ident(_)) && (self.at_n(1, ":") || self.at_n(1, "=")) {
                let mut n = self.name("an argument")?;
                let called = n.s == "key" && self.at("=");
                self.bump();
                if n.s == "key" {
                    n.s = "by".into();
                }
                if n.s == "by" && self.eat("lambda") {
                    // `key=lambda r: (-r.n, r.name)` is `by: -it.n, it.name`.
                    let x = self.name("the lambda's argument")?.s;
                    self.expect(":", "after the lambda's argument")?;
                    let pair = v.first().is_some_and(|a: &Arg| matches!(&a.e.k, ExprKind::Method(_, m, _) if m.s == "items"));
                    let old = self.lambda.replace((x, pair));
                    let tuple = self.at("(") && self.tuple_ahead();
                    if tuple {
                        self.bump();
                    }
                    loop {
                        let e = self.expr()?;
                        v.push(Arg { name: Some(n.clone()), mutable: None, e });
                        if !tuple || !self.eat(",") {
                            break;
                        }
                    }
                    if tuple {
                        self.expect(")", "after the sort keys")?;
                    }
                    self.lambda = old;
                    self.nl();
                    if !self.eat(",") {
                        self.expect(")", "or `,` after an argument")?;
                        break;
                    }
                    continue;
                }
                if called {
                    // `key=len`, `key=c.get`, `key=str.lower`: what it makes of `it`.
                    let e = self.expr()?;
                    let span = e.span;
                    let x = Expr { k: ExprKind::Name("it".into()), span };
                    let arg = |e| vec![Arg { name: None, mutable: None, e }];
                    let k = match e.k {
                        ExprKind::Name(f) => ExprKind::Call(Box::new(Expr { k: ExprKind::Name(f), span }), arg(x)),
                        ExprKind::Field(o, f) if f.s == "get" => ExprKind::Index(o, Box::new(x)),
                        ExprKind::Field(o, f) if matches!(&o.k, ExprKind::Name(n) if n == "str") => ExprKind::Method(Box::new(x), f, vec![]),
                        k => k,
                    };
                    v.push(Arg { name: Some(n), mutable: None, e: Expr { k, span } });
                    self.nl();
                    if !self.eat(",") {
                        self.expect(")", "or `,` after an argument")?;
                        break;
                    }
                    continue;
                }
                Some(n)
            } else {
                None
            };
            let ms = self.span();
            if name.is_none() && self.eat("*") {
                // `print("a", *xs)`: the elements as `print` would put them.
                let xs = self.expr()?;
                let sp = ms.to(self.prev());
                let e = |k| Expr { k, span: sp };
                let x = Name { s: "x".into(), span: sp };
                let one = e(ExprKind::Call(Box::new(e(ExprKind::Name("str".into()))), vec![Arg { name: None, mutable: None, e: e(ExprKind::Name("x".into())) }]));
                let list = e(ExprKind::Comp(Box::new(one), vec![x], Box::new(xs), None));
                let e = e(ExprKind::Method(Box::new(list), Name { s: "join".into(), span: sp }, vec![Arg { name: None, mutable: None, e: e(ExprKind::Str(vec![StrPieceX::Text(" ".into())], " ".into())) }]));
                v.push(Arg { name: None, mutable: None, e });
                self.nl();
                if !self.eat(",") {
                    self.expect(")", "or `,` after an argument")?;
                    break;
                }
                continue;
            }
            let mutable = if self.eat("mut") { Some(ms) } else { None };
            let at = self.p;
            let mut e = if reads && v.len() == 1 && name.is_none() && (self.at("{") || self.at("[")) {
                let t = self.ty()?;
                Expr { span: t.span, k: ExprKind::Type(t) }
            } else {
                self.expr()?
            };
            if v.is_empty() && name.is_none() && self.eat("for") {
                // `sum(r.n for r in rows)`
                let (names, it, c, again) = self.comp_tail(")", at)?;
                if let Some((x, _)) = again {
                    e = x;
                }
                let span = e.span.to(self.prev());
                v.push(Arg { name, mutable, e: Expr { k: ExprKind::Comp(Box::new(e), names, it, c), span } });
                break;
            }
            v.push(Arg { name, mutable, e });
            self.nl();
            if !self.eat(",") {
                self.expect(")", "or `,` after an argument")?;
                break;
            }
        }
        self.no_struct = old;
        Ok(v)
    }
    fn prev_is(&self, s: &str) -> bool {
        matches!(&self.t[self.p - 1].tok, Tok::P(p) if *p == s)
    }
    fn postfix(&mut self) -> R<Expr> {
        let mut e = self.atom()?;
        if let (ExprKind::Name(n), Some((x, pair))) = (&e.k, &self.lambda) {
            if n == x {
                // What a sort key calls `it`, or `key` and `it` for a map.
                let mut to = "it";
                if *pair && self.at("[") && self.at_n(2, "]") {
                    if let Tok::Int(i @ (0 | 1)) = self.t[self.p + 1].tok {
                        to = if i == 0 { "key" } else { "it" };
                        (0..3).for_each(|_| self.bump());
                    }
                }
                e.k = ExprKind::Name(to.into());
            }
        }
        loop {
            let s = e.span;
            if self.at("(") {
                self.bump();
                let reads = matches!(&e.k, ExprKind::Name(n) if matches!(n.as_str(), "json" | "csv" | "from_json"));
                let a = self.args(reads)?;
                let sp = s.to(self.prev());
                e = match &e.k {
                    ExprKind::Name(n) if a.is_empty() && matches!(n.as_str(), "set" | "dict") => Expr { k: ExprKind::Map(vec![]), span: sp },
                    ExprKind::Name(n) if a.is_empty() && n == "list" => Expr { k: ExprKind::Array(vec![]), span: sp },
                    ExprKind::Name(n) if matches!(n.as_str(), "Counter" | "defaultdict" | "OrderedDict") => crate::py::called(n, a, sp)?,
                    _ => Expr { k: ExprKind::Call(Box::new(e), a), span: sp },
                };
            } else if self.at("[") {
                self.bump();
                let old = std::mem::replace(&mut self.no_struct, false);
                if self.at(":") && self.at_n(1, ":") && self.at_n(2, "-") && matches!(self.t.get(self.p + 3).map(|t| &t.tok), Some(Tok::Int(1))) && self.at_n(4, "]") {
                    // `xs[::-1]`
                    self.p += 5;
                    self.no_struct = old;
                    let sp = s.to(self.prev());
                    e = Expr { k: ExprKind::Call(Box::new(Expr { k: ExprKind::Name("reversed".into()), span: sp }), vec![Arg { name: None, mutable: None, e }]), span: sp };
                    continue;
                }
                // `xs[a:b]` as in Python is `xs[a..b]`.
                if self.at(":") && matches!(self.t.get(self.p + 1).map(|t| &t.tok), Some(Tok::P("]"))) {
                    // `xs[:]`
                    self.bump();
                    self.bump();
                    let sp = s.to(self.prev());
                    e = Expr { k: ExprKind::Method(Box::new(e), Name { s: "copy".into(), span: sp }, vec![]), span: sp };
                } else if self.eat("..") || self.eat(":") {
                    let b = self.expr()?;
                    self.expect("]", "after an index")?;
                    e = Expr { k: ExprKind::Slice(Box::new(e), None, Some(Box::new(b))), span: s.to(self.prev()) };
                } else {
                    // `m[a, b]` is `m[(a, b)]`.
                    let i = self.values()?;
                    if self.eat(":") && !self.at("]") {
                        let b = self.expr()?;
                        self.expect("]", "after an index")?;
                        e = Expr { k: ExprKind::Slice(Box::new(e), Some(Box::new(i)), Some(Box::new(b))), span: s.to(self.prev()) };
                    } else if self.eat("..") || self.prev_is(":") {
                        self.expect("]", "after an index")?;
                        e = Expr { k: ExprKind::Slice(Box::new(e), Some(Box::new(i)), None), span: s.to(self.prev()) };
                    } else {
                        self.expect("]", "after an index")?;
                        let sp = s.to(self.prev());
                        e = match i.k {
                            ExprKind::Range(a, b, false) => Expr { k: ExprKind::Slice(Box::new(e), Some(a), Some(b)), span: sp },
                            ExprKind::Range(..) => return Err(Diag::new("E011", i.span, "slices use `a..b`, which leaves out `b`")),
                            _ => Expr { k: ExprKind::Index(Box::new(e), Box::new(i)), span: sp },
                        };
                    }
                }
                self.no_struct = old;
            } else if self.at(".") {
                self.bump();
                if let Tok::Int(_) = self.cur() {
                    return Err(Diag::new("E011", self.span(), "there are no tuples; use a struct with named fields, or two variables"));
                }
                let n = self.name("a field or method")?;
                if self.at("(") {
                    self.bump();
                    let a = self.args(false)?;
                    e = crate::py::rewrite(Expr { k: ExprKind::Method(Box::new(e), n, a), span: s.to(self.prev()) }, &self.pats)?;
                } else {
                    let sp = s.to(n.span);
                    e = crate::py::rewrite(Expr { k: ExprKind::Field(Box::new(e), n), span: sp }, &self.pats)?;
                }
            } else if self.at("?") {
                return Err(Diag::new("E011", self.span(), "there is no `?` operator: a failed operation stops the program with a position").fix("remove `?`", self.span(), ""));
            } else {
                return Ok(e);
            }
        }
    }
    fn atom(&mut self) -> R<Expr> {
        let s = self.span();
        match self.cur().clone() {
            Tok::Int(i) => {
                self.bump();
                Ok(Expr { k: ExprKind::Int(i), span: s })
            }
            Tok::Float(f) => {
                self.bump();
                Ok(Expr { k: ExprKind::Float(f), span: s })
            }
            Tok::Str(parts) => {
                self.bump();
                let mut raw = self.src[s.lo as usize + 1..s.hi as usize - 1].to_string();
                if self.src[s.lo as usize..].starts_with('r') {
                    raw = raw.trim_matches('#').trim_matches('"').replace('\\', "\\\\");
                }
                let mut out = vec![];
                let format = self.at(".") && self.at_n(1, "format") && self.at_n(2, "(");
                for p in parts {
                    match p {
                        StrPart::Hole(h) if format => {
                            let txt = &self.src[h.lo as usize..h.hi as usize];
                            let (n, f) = match format_spec(txt) { Some((c, f)) => (&txt[..c], Some(f)), None => (txt, None) };
                            out.push(StrPieceX::Expr(Expr { k: ExprKind::Name(n.trim().into()), span: h }, f));
                        }
                        StrPart::Text(t) => out.push(StrPieceX::Text(t)),
                        StrPart::Hole(h) => {
                            let txt = &self.src[h.lo as usize..h.hi as usize];
                            if txt.contains(',') && txt.bytes().all(|c| c.is_ascii_alphanumeric() || b",._-".contains(&c)) {
                                // `*.{c,h}` in a path or `[0-9]{2,3}` in a pattern: no expression looks like that.
                                out.push(StrPieceX::Text(format!("{{{}}}", txt)));
                                continue;
                            }
                            let (end, dec) = match format_spec(txt) {
                                Some((c, f)) => (h.lo as usize + c, Some(f)),
                                None => (h.hi as usize, None),
                            };
                            let sub = lex(self.src, h.lo as usize, end)?;
                            let mut sp = Parser { src: self.src, t: sub, p: 0, errs: vec![], no_struct: false, nest: self.nest, no_if: false, lambda: self.lambda.clone(), anon: vec![], pats: self.pats.clone(), margin: self.margin, alias: self.alias.clone() };
                            let e = if matches!(sp.cur(), Tok::Newline | Tok::Eof) { Err(Diag::new("E010", h, "empty `{}` in a string").fix("write plain braces", Span { lo: h.lo - 1, hi: h.hi + 1 }, "{{}}")) } else { sp.expr() };
                            self.anon.append(&mut sp.anon);
                            match e {
                                Ok(e) if matches!(sp.cur(), Tok::Newline | Tok::Eof) => out.push(StrPieceX::Expr(e, dec)),
                                // Leave it to the checker: scan patterns such as "{status:int}" land here.
                                _ => out.push(StrPieceX::Expr(Expr { k: ExprKind::Name(format!("\0{}", txt)), span: h }, None)),
                            }
                        }
                    }
                }
                let mut v: Vec<StrPieceX> = vec![];
                for p in out {
                    match (v.last_mut(), p) {
                        (Some(StrPieceX::Text(a)), StrPieceX::Text(b)) => a.push_str(&b),
                        (_, p) => v.push(p),
                    }
                }
                if format {
                    // `"{} {name:.2f}".format(a, name=b)`
                    (0..3).for_each(|_| self.bump());
                    let args = self.args(false)?;
                    let mut next = 0;
                    for p in &mut v {
                        let StrPieceX::Expr(e, _) = p else { continue };
                        let ExprKind::Name(n) = &e.k else { continue };
                        let x = match n.parse::<usize>() {
                            Ok(i) => args.get(i),
                            _ if n.is_empty() => {
                                next += 1;
                                args.get(next - 1)
                            }
                            _ => args.iter().find(|a| a.name.as_ref().is_some_and(|m| m.s == *n)),
                        };
                        let Some(x) = x else { return Err(Diag::new("E023", e.span, "`format` got no value for this")) };
                        *e = x.e.clone();
                    }
                    return Ok(Expr { k: ExprKind::Str(v, raw), span: s.to(self.prev()) });
                }
                Ok(Expr { k: ExprKind::Str(v, raw), span: s })
            }
            Tok::P("(") => {
                self.bump();
                let old = std::mem::replace(&mut self.no_struct, false);
                let at = self.p;
                let mut e = self.expr()?;
                self.no_struct = old;
                if self.eat("for") {
                    // `(x for x in xs)`
                    let (names, it, c, again) = self.comp_tail(")", at)?;
                    if let Some((x, _)) = again {
                        e = x;
                    }
                    return Ok(Expr { k: ExprKind::Comp(Box::new(e), names, it, c), span: s.to(self.prev()) });
                }
                if self.at(",") {
                    let mut v = vec![e];
                    while self.eat(",") {
                        self.nl();
                        if self.at(")") {
                            break;
                        }
                        v.push(self.expr()?);
                        self.nl();
                    }
                    self.expect(")", "to close the parenthesis")?;
                    return Ok(Expr { k: ExprKind::Tuple(v), span: s.to(self.prev()) });
                }
                self.expect(")", "to close the parenthesis")?;
                Ok(Expr { k: e.k, span: s.to(self.prev()) })
            }
            Tok::P("[") => {
                self.bump();
                let old = std::mem::replace(&mut self.no_struct, false);
                let r = self.array(s);
                self.no_struct = old;
                r
            }
            Tok::P("{") if !self.no_struct => {
                self.bump();
                let mut v = vec![];
                let mut set = false;
                loop {
                    self.nl();
                    if self.eat("}") {
                        break;
                    }
                    let at = self.p;
                    let k = self.expr()?;
                    if (v.is_empty() || set) && matches!(self.cur(), Tok::Newline) {
                        self.nl_in_expr();
                    }
                    if set || v.is_empty() && (self.at(",") || self.at("}") || self.at("for")) {
                        // `{a, b}` is a set: a map to `true`.
                        set = true;
                        let yes = Expr { k: ExprKind::Bool(true), span: k.span };
                        v.push((k, yes));
                    } else {
                        self.expect(":", "between a map's key and value")?;
                        self.nl();
                        v.push((k, self.expr()?));
                    }
                    self.nl();
                    if v.len() == 1 && self.eat("for") {
                        let (names, it, c, again) = self.comp_tail(if set { "} " } else { "}" }, at)?;
                        let kv = match again {
                            Some((k, Some(x))) => (k, x),
                            Some((k, None)) => (k, v.remove(0).1),
                            _ => v.remove(0),
                        };
                        return Ok(Expr { k: ExprKind::MapComp(Box::new(kv), names, it, c), span: s.to(self.prev()) });
                    }
                    if !self.eat(",") {
                        self.expect("}", "or `,` in a map")?;
                        break;
                    }
                }
                Ok(Expr { k: ExprKind::Map(v), span: s.to(self.prev()) })
            }
            Tok::P("|") => Err(Diag::new("E011", s, "there are no closures; use a comprehension `[f(x) for x in xs]`, or `xs.sort(by: it.field)`")),
            Tok::Ident(i) => {
                if (i == "match" || i == "switch") && matches!(self.t[self.p + 1].tok, Tok::Ident(_) | Tok::Int(_) | Tok::Str(_)) {
                    // Skip all of it, so that one mistake is one error.
                    while !self.at("{") && !matches!(self.cur(), Tok::Newline | Tok::Eof) {
                        self.bump();
                    }
                    let mut deep = 0;
                    while !matches!(self.cur(), Tok::Eof) {
                        deep += self.at("{") as i32 - self.at("}") as i32;
                        self.bump();
                        if deep <= 0 {
                            break;
                        }
                    }
                    return Err(Diag::new("E011", s, format!("there is no `{}`", i)).note(None, "write `if x == 1 { a } else if x == 2 { b } else { c }`, which can also be used as a value"));
                }
                match i.as_str() {
                    "true" | "false" => {
                        self.bump();
                        return Ok(Expr { k: ExprKind::Bool(i == "true"), span: s });
                    }
                    "True" | "False" => {
                        self.bump();
                        return Ok(Expr { k: ExprKind::Bool(i == "True"), span: s });
                    }
                    "None" | "null" | "nil" => return Err(Diag::new("E011", s, "there is no null; give the value a default instead")),
                    "if" => {
                        self.bump();
                        let c = self.header()?;
                        let a = self.brace_expr()?;
                        self.nl();
                        if !self.eat("else") {
                            return Err(Diag::new("E010", self.span(), "an `if` used as a value needs an `else`").fix("add an `else`", Span { lo: self.prev().hi, hi: self.prev().hi }, " else { 0 }"));
                        }
                        let b = if self.at("if") { self.atom()? } else { self.brace_expr()? };
                        return Ok(Expr { k: ExprKind::If(Box::new(c), Box::new(a), Box::new(b)), span: s.to(self.prev()) });
                    }
                    _ => {}
                }
                let n = self.name("a value")?;
                if self.at("{") && !self.no_struct && n.s.as_bytes()[0].is_ascii_uppercase() {
                    self.bump();
                    let mut f = vec![];
                    loop {
                        self.nl();
                        if self.eat("}") {
                            break;
                        }
                        let fname = self.name("a field")?;
                        let e = if self.eat(":") { self.expr()? } else { Expr { k: ExprKind::Name(fname.s.clone()), span: fname.span } };
                        f.push((fname, e));
                        self.nl();
                        if !self.eat(",") {
                            self.expect("}", "or `,` after a field")?;
                            break;
                        }
                    }
                    return Ok(Expr { k: ExprKind::Struct(n, f), span: s.to(self.prev()) });
                }
                if let Some((_, whole, i)) = self.alias.iter().rev().find(|a| a.0 == n.s) {
                    let e = |k| Expr { k, span: n.span };
                    return Ok(e(ExprKind::Index(Box::new(e(ExprKind::Name(whole.clone()))), Box::new(e(ExprKind::Int(*i))))));
                }
                Ok(Expr { k: ExprKind::Name(n.s), span: n.span })
            }
            _ => Err(Diag::new("E010", s, format!("expected a value, found {}", self.found()))),
        }
    }
    fn brace_expr(&mut self) -> R<Expr> {
        self.expect("{", "around each side of an `if` value")?;
        let old = std::mem::replace(&mut self.no_struct, false);
        self.nl();
        let e = self.expr()?;
        self.nl();
        self.no_struct = old;
        self.expect("}", "after the value")?;
        Ok(e)
    }
    /// The rest of a comprehension after its `for`. What stands before that, at the token `at`, is read
    /// again if the loop's names say more about it.
    #[allow(clippy::type_complexity)]
    fn comp_tail(&mut self, close: &'static str, at: usize) -> R<(Vec<Name>, Box<Expr>, Option<Box<Expr>>, Option<(Expr, Option<Expr>)>)> {
        let (names, inner) = self.loop_names()?;
        let had = self.alias.len();
        for (n, parts) in inner {
            self.alias.extend(parts.into_iter().enumerate().map(|(i, p)| (p.s, n.s.clone(), i as i64)));
        }
        let again = if self.alias.len() > had {
            let here = std::mem::replace(&mut self.p, at);
            let x = self.expr()?;
            // (`"} "` is a set's, which has no values.)
            let y = if close == "}" {
                self.bump();
                self.nl();
                Some(self.expr()?)
            } else {
                None
            };
            self.p = here;
            Some((x, y))
        } else {
            None
        };
        self.expect("in", "after the loop variable")?;
        self.no_if = true;
        let it = self.expr()?;
        self.nl();
        let c = if self.eat("if") { Some(Box::new(self.expr()?)) } else { None };
        self.nl();
        self.expect(close.trim(), "after the comprehension")?;
        self.alias.truncate(had);
        Ok((names, Box::new(it), c, again))
    }
    fn array(&mut self, s: Span) -> R<Expr> {
        self.nl();
        if self.eat("]") {
            return Ok(Expr { k: ExprKind::Array(vec![]), span: s.to(self.prev()) });
        }
        let at = self.p;
        let mut first = self.expr()?;
        while matches!(self.cur(), Tok::Newline) {
            self.bump();
        }
        if self.eat(";") {
            let n = self.expr()?;
            self.expect("]", "after the length")?;
            return Ok(Expr { k: ExprKind::Fill(Box::new(first), Box::new(n)), span: s.to(self.prev()) });
        }
        if self.eat("for") {
            let (names, it, c, again) = self.comp_tail("]", at)?;
            if let Some((x, _)) = again {
                first = x;
            }
            return Ok(Expr { k: ExprKind::Comp(Box::new(first), names, it, c), span: s.to(self.prev()) });
        }
        let mut v = vec![first];
        while self.eat(",") {
            self.nl();
            if self.at("]") {
                break;
            }
            v.push(self.expr()?);
            self.nl();
        }
        self.expect("]", "or `,` in an array")?;
        Ok(Expr { k: ExprKind::Array(v), span: s.to(self.prev()) })
    }
}

/// `{x:.2}`, `{n:>6}`, `{name:<20}`, `{x:^9.1}`, `{n:6}`: where the format starts, and what it says.
fn format_spec(t: &str) -> Option<(usize, Fmt)> {
    let c = t.rfind(':')?;
    let mut s = t[c + 1..].trim();
    if s.is_empty() || t[c + 1..].starts_with(':') {
        return None;
    }
    let mut f = Fmt { dec: None, width: 0, align: 0, fill: b' ', plus: false, comma: false, percent: false };
    if let [c @ b' '..=b'~', a @ (b'<' | b'>' | b'^'), ..] = s.as_bytes() {
        (f.fill, f.align) = (*c, *a);
        s = &s[2..];
    } else if let Some(a) = s.chars().next().filter(|a| "<>^".contains(*a)) {
        f.align = a as u8;
        s = &s[1..];
    }
    if let Some(r) = s.strip_prefix('+') {
        f.plus = true;
        s = r;
    }
    // Python's letter for the type says nothing new.
    let kind = s.chars().last().filter(|c| "sdf%".contains(*c));
    if kind.is_some() {
        s = &s[..s.len() - 1];
        f.percent = kind == Some('%');
    }
    let (w, d) = match s.split_once('.') { Some((w, d)) => (w, Some(d)), None => (s, None) };
    let w = match w.strip_suffix(',') { Some(w) => { f.comma = true; w } None => w };
    if !w.is_empty() {
        f.width = w.parse().ok().filter(|w| *w <= 10_000)?;
        if w.starts_with('0') && f.width > 0 && f.fill == b' ' {
            f.fill = b'0';
            f.align = if f.align == 0 { b'0' } else { f.align };
        }
    } else if f.align != 0 || d.is_none() && !f.comma && !f.plus && kind.is_none() {
        return None;
    }
    if let Some(d) = d {
        f.dec = Some(d.parse().ok().filter(|d| *d <= 100)?);
    } else if matches!(kind, Some('f' | '%')) {
        f.dec = Some(6);
    }
    Some((c, f))
}

/// `"%s has %.2f" % (a, b)`, or None if the text has no such places.
fn percent(p: &[StrPieceX], raw: &str, b: &Expr, span: Span) -> R<Option<Expr>> {
    let mut args = match &b.k { ExprKind::Tuple(v) => v.iter().collect(), _ => vec![b] }.into_iter();
    let mut out = vec![];
    let mut any = false;
    for p in p {
        let StrPieceX::Text(t) = p else {
            out.push(p.clone());
            continue;
        };
        let mut text = String::new();
        let mut rest = &t[..];
        while let Some(i) = rest.find('%') {
            text += &rest[..i];
            rest = &rest[i + 1..];
            if let Some(r) = rest.strip_prefix('%') {
                text.push('%');
                rest = r;
                continue;
            }
            let n = rest.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-')).unwrap_or(rest.len());
            let (spec, kind) = (&rest[..n], rest[n..].chars().next());
            let Some(kind @ ('s' | 'd' | 'i' | 'f')) = kind else { return Ok(None) };
            let Some(x) = args.next() else { return Err(Diag::new("E023", span, "there are fewer values than places in the text")) };
            let (align, w) = match spec.strip_prefix('-') { Some(w) => ("<", w), None => (if spec.starts_with(|c: char| c.is_ascii_digit() && c != '0') { ">" } else { "" }, spec) };
            let f = if spec.is_empty() && kind != 'f' { None } else { format_spec(&format!(":{}{}{}", align, w, if kind == 'i' { 'd' } else { kind })).map(|f| f.1) };
            out.push(StrPieceX::Text(std::mem::take(&mut text)));
            out.push(StrPieceX::Expr(x.clone(), f));
            any = true;
            rest = &rest[n + 1..];
        }
        text += rest;
        out.push(StrPieceX::Text(text));
    }
    if !any {
        return Ok(None);
    }
    if args.next().is_some() {
        return Err(Diag::new("E023", span, "there are more values than places in the text"));
    }
    out.retain(|p| !matches!(p, StrPieceX::Text(t) if t.is_empty()));
    Ok(Some(Expr { k: ExprKind::Str(out, raw.into()), span }))
}

/// A call that an operator stands for.
fn builtin(f: &str, a: Expr, b: Expr, span: Span) -> Expr {
    let arg = |e| Arg { name: None, mutable: None, e };
    Expr { k: ExprKind::Call(Box::new(Expr { k: ExprKind::Name(f.into()), span }), vec![arg(a), arg(b)]), span }
}

/// `a, b = e`: a statement for each part. `new` declares them, as `var` if it is true.
fn take_apart(span: Span, to: Vec<Option<Expr>>, e: Expr, new: Option<bool>) -> Stmt {
    let ex = |k| Expr { k, span: e.span };
    let st = |k| Stmt { k, span };
    let name = |i: usize| format!("part {} of {}", i, span.lo);
    let var = |s: String, e: Expr| st(StmtKind::Let { mutable: false, name: Name { s, span }, ty: None, e });
    let mut out = vec![];
    let parts: Vec<Expr> = match &e.k {
        ExprKind::Tuple(v) if v.len() == to.len() => {
            // All values first, so that `a, b = b, a` swaps.
            v.iter().enumerate().map(|(i, x)| {
                out.push(var(name(i), x.clone()));
                ex(ExprKind::Name(name(i)))
            }).collect()
        }
        _ => {
            let arg = |e| Arg { name: None, mutable: None, e };
            let n = ex(ExprKind::Int(to.len() as i64));
            out.push(var(name(0), ex(ExprKind::Call(Box::new(ex(ExprKind::Name("parts of".into()))), vec![arg(e.clone()), arg(n)]))));
            (0..to.len()).map(|i| ex(ExprKind::Index(Box::new(ex(ExprKind::Name(name(0)))), Box::new(ex(ExprKind::Int(i as i64)))))).collect()
        }
    };
    for (t, x) in to.into_iter().zip(parts) {
        let Some(t) = t else { continue };
        out.push(match (new, &t.k) {
            (Some(mutable), ExprKind::Name(n)) => st(StmtKind::Let { mutable, name: Name { s: n.clone(), span: t.span }, ty: None, e: x }),
            _ => st(StmtKind::Assign(t, AssignOp::Set, x)),
        });
    }
    st(StmtKind::Group(out))
}

/// `line = line.strip()` on a loop variable or parameter: the body then works on its own copy.
fn own(name: &Name, body: &mut Block) {
    fn set(name: &str, b: &Block) -> bool {
        for s in &b.stmts {
            if match &s.k {
                StmtKind::Let { name: n, .. } if n.s == name => return false,
                StmtKind::Assign(Expr { k: ExprKind::Name(n), .. }, op, _) => n == name && *op == AssignOp::Set,
                StmtKind::Expr(Expr { k: ExprKind::Method(o, m, _), .. }) => m.s == "sort" && matches!(&o.k, ExprKind::Name(n) if n == name),
                StmtKind::If(_, a, b) => set(name, a) || b.as_ref().is_some_and(|b| set(name, b)),
                StmtKind::While(_, b) => set(name, b),
                StmtKind::For { names, body, .. } => !names.iter().any(|n| n.s == name) && set(name, body),
                StmtKind::Group(v) => set(name, &Block { stmts: v.clone(), span: b.span }),
                _ => false,
            } {
                return true;
            }
        }
        false
    }
    if set(&name.s, body) {
        let e = Expr { k: ExprKind::Name(name.s.clone()), span: name.span };
        body.stmts.insert(0, Stmt { k: StmtKind::Let { mutable: true, name: name.clone(), ty: None, e }, span: name.span });
    }
}
