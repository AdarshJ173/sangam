//! Recursive-descent parser. After an error it skips to the next statement or item, so one run
//! reports every independent mistake.

use crate::ast::*;
use crate::diag::{Diag, Span};
use crate::lex::{lex, lex_all, StrPart, Tok, Token};

pub struct Parser<'a> {
    src: &'a str,
    t: Vec<Token>,
    p: usize,
    pub errs: Vec<Diag>,
    /// In a loop or `if` header, `Name {` starts the block and not a struct value.
    no_struct: bool,
    nest: u32,
    /// Structs written in place, as in `{str: {n: int, worst: float}}`.
    anon: Vec<Struct>,
}
type R<T> = Result<T, Diag>;

pub fn parse(src: &str) -> (Program, Vec<Diag>) {
    let mut errs = vec![];
    let t = match lex_all(src, 0, src.len(), &mut errs) {
        Ok(t) => t,
        Err(d) => {
            errs.push(d);
            return (Program::default(), errs);
        }
    };
    let mut p = Parser { src, t, p: 0, errs, no_struct: false, nest: 0, anon: vec![] };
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
            // It may write where a path is written out.
            let mut writes = vec![];
            for (i, t) in self.t.iter().enumerate() {
                if let (Tok::Ident(n), Some(Tok::Str(p))) = (&t.tok, self.t.get(i + 2).map(|t| &t.tok)) {
                    if (n == "write" || n == "append") && self.t[i + 1].tok == Tok::P("(") {
                        if let [StrPart::Text(p)] = &p[..] {
                            writes.push(Expr { k: ExprKind::Str(vec![StrPieceX::Text(p.clone())], p.clone()), span: self.t[i + 2].span });
                        }
                    }
                }
            }
            let at = Span { lo: a.lo, hi: a.lo };
            pr.fns.push(Fn { name: Name { s: "main".into(), span: at }, params: vec![], ret: None, reads: vec![any], writes, body: Block { stmts: script, span: z }, sig_end: a.lo, whole: z });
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
            let body = self.block("the function's body")?;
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
                let new = format!("{{{}: bool}}", &self.src[k.span.lo as usize..k.span.hi as usize]);
                self.errs.push(Diag::new("E012", sp, "there is no set type; a map to `bool` does the same job").fix("use a map", sp, new).note(None, "add with `seen[x] = true`, ask with `seen.has(x)`"));
                let b = TyX { k: TyKind::Named("bool".into()), span: sp };
                return Ok(TyX { k: TyKind::Map(Box::new(k), Box::new(b)), span: sp });
            }
            self.expect(":", "between a map's key and value types")?;
            let v = self.ty()?;
            self.expect("}", "after a map's value type")?;
            return Ok(TyX { k: TyKind::Map(Box::new(k), Box::new(v)), span: s.to(self.prev()) });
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
        if self.at(":") {
            return Err(Diag::new("E010", s, format!("{} goes in braces, not after `:`", what)).fix("use `{`", s, " {"));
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

    fn stmt(&mut self) -> R<Stmt> {
        let s = self.span();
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
            if self.at("(") || self.at("[") || self.at("{") {
                return Err(Diag::new("E010", self.span(), "a `let` names one variable; values can't be taken apart here").note(None, "there are no tuples: write one `let` for each value, or return a struct and use its fields"));
            }
            let name = self.name("a variable")?;
            let ty = if self.eat(":") { Some(self.ty()?) } else { None };
            self.expect("=", "after the variable's name")?;
            let e = self.expr()?;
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
            let paren = self.eat("(");
            let mut names = vec![self.name("the loop variable")?];
            while self.eat(",") {
                names.push(self.name("the loop variable")?);
            }
            if paren {
                self.expect(")", "after the loop's names")?;
            }
            self.expect("in", "after the loop variable")?;
            let it = self.header()?;
            let body = self.block("the loop's body")?;
            return Ok(mk(StmtKind::For { flow, names, it, body }, self.prev()));
        }
        if self.eat("return") {
            let e = if matches!(self.cur(), Tok::Newline) || self.at("}") || self.at(";") { None } else { Some(self.expr()?) };
            return Ok(mk(StmtKind::Return(e), self.prev()));
        }
        if self.eat("break") {
            return Ok(mk(StmtKind::Break, s));
        }
        if self.eat("continue") {
            return Ok(mk(StmtKind::Continue, s));
        }
        if self.eat("assert") {
            let e = self.expr()?;
            return Ok(mk(StmtKind::Assert(e), self.prev()));
        }
        let e = self.expr()?;
        for (t, op) in [("=", AssignOp::Set), ("+=", AssignOp::Add), ("-=", AssignOp::Sub), ("*=", AssignOp::Mul), ("/=", AssignOp::Div), ("%=", AssignOp::Rem), ("|=", AssignOp::Or), ("&=", AssignOp::And)] {
            if self.at(t) {
                self.bump();
                let r = self.expr()?;
                return Ok(mk(StmtKind::Assign(e, op, r), self.prev()));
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
        if let (ExprKind::Name(n), true) = (&e.k, self.at("+") && self.at_n(1, "+")) {
            let _ = n;
            let sp = self.span().to(self.t[self.p + 1].span);
            return Err(Diag::new("E011", sp, "there is no `++`").fix("use `+= 1`", sp, " += 1"));
        }
        Ok(mk(StmtKind::Expr(e), self.prev()))
    }
    fn if_stmt(&mut self) -> R<Stmt> {
        let s = self.span();
        self.expect("if", "")?;
        let c = self.header()?;
        let t = self.block("the `if` body")?;
        // `else` may start the next line.
        let save = self.p;
        self.nl();
        if !self.at("else") && !self.at("elif") {
            self.p = save;
            return Ok(Stmt { k: StmtKind::If(c, t, None), span: s.to(self.prev()) });
        }
        if self.at("elif") {
            let sp = self.span();
            self.errs.push(Diag::new("E011", sp, "write `else if`").fix("use `else if`", sp, "else if"));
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
        let e = self.range();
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
        while let Some((op, pr)) = self.binop() {
            if pr <= min {
                break;
            }
            // `best max= x` and `x += 1` are statements, not operators.
            self.bump();
            self.nl_in_expr();
            let b = self.bin(pr)?;
            if pr == 3 {
                if let ExprKind::Bin(o2, ..) = &a.k {
                    if matches!(o2, BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge) && self.src.as_bytes()[a.span.hi as usize - 1] != b')' {
                        return Err(Diag::new("E011", a.span.to(b.span), "comparisons don't chain; join two of them with `&&`"));
                    }
                }
            }
            let sp = a.span.to(b.span);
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
        self.postfix()
    }
    fn args(&mut self, reads: bool) -> R<Vec<Arg>> {
        let old = std::mem::replace(&mut self.no_struct, false);
        let mut v = vec![];
        loop {
            self.nl();
            if self.eat(")") {
                break;
            }
            let name = if matches!(self.cur(), Tok::Ident(_)) && self.at_n(1, ":") {
                let n = self.name("an argument")?;
                self.bump();
                Some(n)
            } else {
                None
            };
            let ms = self.span();
            let mutable = if self.eat("mut") { Some(ms) } else { None };
            let e = if reads && v.len() == 1 && name.is_none() && (self.at("{") || self.at("[")) {
                let t = self.ty()?;
                Expr { span: t.span, k: ExprKind::Type(t) }
            } else {
                self.expr()?
            };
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
    fn postfix(&mut self) -> R<Expr> {
        let mut e = self.atom()?;
        loop {
            let s = e.span;
            if self.at("(") {
                self.bump();
                let reads = matches!(&e.k, ExprKind::Name(n) if matches!(n.as_str(), "json" | "csv" | "from_json"));
                let a = self.args(reads)?;
                e = Expr { k: ExprKind::Call(Box::new(e), a), span: s.to(self.prev()) };
            } else if self.at("[") {
                self.bump();
                let old = std::mem::replace(&mut self.no_struct, false);
                if self.eat("..") {
                    let b = self.expr()?;
                    self.expect("]", "after an index")?;
                    e = Expr { k: ExprKind::Slice(Box::new(e), None, Some(Box::new(b))), span: s.to(self.prev()) };
                } else {
                    let i = self.expr()?;
                    if self.eat("..") {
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
                    e = Expr { k: ExprKind::Method(Box::new(e), n, a), span: s.to(self.prev()) };
                } else {
                    let sp = s.to(n.span);
                    e = Expr { k: ExprKind::Field(Box::new(e), n), span: sp };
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
                for p in parts {
                    match p {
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
                            let mut sp = Parser { src: self.src, t: sub, p: 0, errs: vec![], no_struct: false, nest: self.nest, anon: vec![] };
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
                Ok(Expr { k: ExprKind::Str(v, raw), span: s })
            }
            Tok::P("(") => {
                self.bump();
                let old = std::mem::replace(&mut self.no_struct, false);
                let e = self.expr()?;
                self.no_struct = old;
                if self.at(",") {
                    return Err(Diag::new("E011", self.span(), "there are no tuples; use a struct with named fields, or two variables"));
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
                loop {
                    self.nl();
                    if self.eat("}") {
                        break;
                    }
                    let k = self.expr()?;
                    self.expect(":", "between a map's key and value")?;
                    self.nl();
                    v.push((k, self.expr()?));
                    self.nl();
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
                        let l = i.to_lowercase();
                        self.errs.push(Diag::new("E011", s, format!("write `{}`", l)).fix(format!("use `{}`", l), s, l.clone()));
                        return Ok(Expr { k: ExprKind::Bool(l == "true"), span: s });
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
    fn array(&mut self, s: Span) -> R<Expr> {
        self.nl();
        if self.eat("]") {
            return Ok(Expr { k: ExprKind::Array(vec![]), span: s.to(self.prev()) });
        }
        let first = self.expr()?;
        while matches!(self.cur(), Tok::Newline) {
            self.bump();
        }
        if self.eat(";") {
            let n = self.expr()?;
            self.expect("]", "after the length")?;
            return Ok(Expr { k: ExprKind::Fill(Box::new(first), Box::new(n)), span: s.to(self.prev()) });
        }
        if self.eat("for") {
            let mut names = vec![self.name("the loop variable")?];
            while self.eat(",") {
                names.push(self.name("the loop variable")?);
            }
            self.expect("in", "after the loop variable")?;
            let it = self.expr()?;
            self.nl();
            let c = if self.eat("if") { Some(Box::new(self.expr()?)) } else { None };
            self.nl();
            self.expect("]", "after the comprehension")?;
            return Ok(Expr { k: ExprKind::Comp(Box::new(first), names, Box::new(it), c), span: s.to(self.prev()) });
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
    let mut f = Fmt { dec: None, width: 0, align: 0 };
    if let Some(a) = s.chars().next().filter(|a| "<>^".contains(*a)) {
        f.align = a as u8;
        s = &s[1..];
    }
    let (w, d) = match s.split_once('.') { Some((w, d)) => (w, Some(d)), None => (s, None) };
    if !w.is_empty() {
        f.width = w.parse().ok().filter(|w| *w <= 10_000)?;
        if w.starts_with('0') && f.width > 0 {
            f.align = b'0';
        }
    } else if f.align != 0 || d.is_none() {
        return None;
    }
    if let Some(d) = d {
        f.dec = Some(d.trim_end_matches('f').parse().ok().filter(|d| *d <= 100)?);
    }
    Some((c, f))
}
