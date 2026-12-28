//! What agents write from habit: Python's `re.search(p, s)`, `math.sqrt(x)`, `Counter()` and the like,
//! turned into this language's own forms while parsing. Only calls whose meaning stays the same are here;
//! for the rest the error says what to write.
use crate::ast::*;
use crate::diag::{Diag, Span};
use std::collections::HashMap;

/// Patterns named with `p = re.compile(..)`.
pub type Patterns = HashMap<String, Expr>;

/// Modules that may be imported: what programs use of them is built in, or gets an error at its use.
pub const MODULES: &[&str] = &["re", "math", "sys", "os", "json", "csv", "gzip", "glob", "collections", "itertools", "functools", "typing", "datetime", "time", "pathlib", "statistics", "operator", "copy", "__future__"];

fn arg(e: Expr) -> Arg {
    Arg { name: None, mutable: None, e }
}
fn text(s: &str, span: Span) -> Expr {
    Expr { k: ExprKind::Str(vec![StrPieceX::Text(s.into())], s.into()), span }
}
fn name(e: &Expr) -> &str {
    match &e.k {
        ExprKind::Name(n) => n,
        _ => "",
    }
}
/// `re.I | re.M` as the letters of `(?im)`.
fn flags(e: &Expr) -> Option<String> {
    Some(match &e.k {
        ExprKind::Field(m, f) if name(m) == "re" => match f.s.as_str() {
            "I" | "IGNORECASE" => "i",
            "M" | "MULTILINE" => "m",
            "S" | "DOTALL" => "s",
            "A" | "ASCII" => "",
            _ => return None,
        }
        .into(),
        ExprKind::Bin(_, a, b) => flags(a)? + &flags(b)?,
        _ => return None,
    })
}
/// The pattern with some text in front and behind.
fn around(p: Expr, before: &str, after: &str) -> Expr {
    if before.is_empty() && after.is_empty() {
        return p;
    }
    let span = p.span;
    match p.k {
        ExprKind::Str(mut v, raw) => {
            v.insert(0, StrPieceX::Text(before.into()));
            v.push(StrPieceX::Text(after.into()));
            Expr { k: ExprKind::Str(v, format!("{}{}{}", before, raw, after)), span }
        }
        k => {
            let add = |a, b| Expr { k: ExprKind::Bin(BinOp::Add, Box::new(a), Box::new(b)), span };
            add(add(text(before, span), Expr { k, span }), text(after, span))
        }
    }
}
/// `re.compile(p, flags)`: the pattern.
pub fn compiled(e: &Expr) -> Option<Expr> {
    let ExprKind::Method(m, n, a) = &e.k else { return None };
    if name(m) != "re" || n.s != "compile" || a.is_empty() || a.len() > 2 {
        return None;
    }
    let f = a.get(1).map_or(Some(String::new()), |f| flags(&f.e))?;
    Some(around(a[0].e.clone(), &if f.is_empty() { f } else { format!("(?{})", f) }, ""))
}

/// A method call or a field, or what it stands for.
pub fn rewrite(e: Expr, pats: &Patterns) -> Result<Expr, Diag> {
    let span = e.span;
    let mk = |k| Ok(Expr { k, span });
    let (o, n, mut a) = match e.k {
        ExprKind::Method(o, n, a) => (o, n, a),
        ExprKind::Field(o, n) if name(&o) == "math" => {
            return mk(match n.s.as_str() {
                "pi" => ExprKind::Float(std::f64::consts::PI),
                "e" => ExprKind::Float(std::f64::consts::E),
                "inf" => ExprKind::Float(f64::INFINITY),
                _ => ExprKind::Field(o, n),
            })
        }
        k => return mk(k),
    };
    let call = |f: &str, a| mk(ExprKind::Call(Box::new(Expr { k: ExprKind::Name(f.into()), span: n.span }), a));
    let method = |s: Expr, m: &str, a| mk(ExprKind::Method(Box::new(s), Name { s: m.into(), span: n.span }, a));
    let who = name(&o).to_string();
    // The match of a pattern is the array of its groups.
    match (n.s.as_str(), a.len()) {
        ("group", 0) => return mk(ExprKind::Index(o, Box::new(Expr { k: ExprKind::Int(0), span: n.span }))),
        ("group", 1) if !matches!(a[0].e.k, ExprKind::Str(..)) => return mk(ExprKind::Index(o, Box::new(a.remove(0).e))),
        ("groups", 0) => return mk(ExprKind::Slice(o, Some(Box::new(Expr { k: ExprKind::Int(1), span: n.span })), None)),
        _ => {}
    }
    if who == "re" || pats.contains_key(&who) {
        let want = match n.s.as_str() {
            "sub" => 2,
            "search" | "match" | "fullmatch" | "findall" | "finditer" | "split" => 1,
            "escape" if who == "re" => return Err(Diag::new("E024", n.span, "there is no `re.escape`").note(None, "for plain text use `s.contains(t)`, `s.find(t)`, `s.split(t)` or `s.replace(a, b)`")),
            _ => return mk(ExprKind::Method(o, n, a)),
        };
        let mut set = String::new();
        if who == "re" {
            a.retain(|x| {
                let f = if x.name.as_ref().map_or(true, |n| n.s == "flags") { flags(&x.e) } else { None };
                f.map(|f| set += &f).is_none()
            });
        }
        if a.len() != want + (who == "re") as usize || a.iter().any(|x| x.name.is_some()) {
            return mk(ExprKind::Method(o, n, a));
        }
        let p = if who == "re" { a.remove(0).e } else { pats[&who].clone() };
        let set = if set.is_empty() { set } else { format!("(?{})", set) };
        let s = a.pop().unwrap().e;
        let own = match n.s.as_str() {
            "search" | "match" | "fullmatch" => "captures",
            "findall" => "find_all",
            "finditer" => "find_iter",
            "split" => "split_all",
            _ => "sub",
        };
        let p = match n.s.as_str() {
            "match" => around(p, &format!("{}\\A(?:", set), ")"),
            "fullmatch" => around(p, &format!("{}\\A(?:", set), ")\\z"),
            _ => around(p, &set, ""),
        };
        a.insert(0, arg(p));
        return method(s, own, a);
    }
    match (who.as_str(), n.s.as_str(), a.len()) {
        ("math", "floor" | "ceil", 1) => {
            let f = call(&n.s.clone(), a)?;
            call("int", vec![arg(f)])
        }
        ("math", "sqrt" | "exp" | "log2" | "log10" | "sin" | "cos" | "tan" | "atan2" | "pow", _) => call(&n.s.clone(), a),
        ("math", "log", 1) => call("ln", a),
        ("math", "fabs", 1) => call("abs", a),
        ("json", "dumps", 1) => call("to_json", a),
        ("collections", "Counter" | "defaultdict" | "OrderedDict", _) => called(&n.s, a, span),
        ("json", "loads" | "load", _) => Err(Diag::new("E024", span, "say which fields the text has").note(None, "a file of records: `for r in json(path, {name, n: int, tags: [str]})`; one text: `from_json(text, {name, n: int})`")),
        ("csv", "reader" | "DictReader", _) => Err(Diag::new("E024", span, "loop over the file itself").note(None, "`for r in csv(path, {name, n: int})` with the columns you need")),
        ("gzip", "open", _) => Err(Diag::new("E024", span, "a path that ends in .gz is read as what it holds").note(None, "`for line in lines(\"x.gz\")`; `json`, `csv` and `read` do the same")),
        ("glob", "glob", _) => call("files", a.into_iter().take(1).collect()),
        ("datetime", _, _) => Err(Diag::new("E024", span, "times are whole seconds here").note(None, "`time(text)` or `time(text, \"%d/%m/%Y\")` reads one, `format_time(t, \"%Y-%m-%d\")` writes one, `now()` is the current one")),
        ("sys", "exit", _) => call("exit", a),
        ("copy", "deepcopy", 1) => call("deepcopy", a),
        ("copy", "copy", 1) => call("a copy", a),
        ("statistics", "median", 1) => call("median", a),
        ("statistics", "mean" | "fmean", 1) => {
            let x = a.remove(0).e;
            let (s, l) = (call("sum", vec![arg(x.clone())])?, call("len", vec![arg(x)])?);
            mk(ExprKind::Bin(BinOp::Div, Box::new(s), Box::new(l)))
        }
        ("statistics", ..) => Err(Diag::new("E024", span, format!("there is no `statistics.{}`", n.s)).note(None, "`median(xs)`, `sum(xs) / len(xs)`, `xs = sorted(xs)` and `xs[int(0.9 * len(xs))]`")),
        ("os", "getcwd" | "environ" | "system" | "popen", _) => Err(Diag::new("E024", span, "a program can't see the rest of the system").note(None, "it reads and writes files by their path")),
        ("os", "listdir" | "walk", 1) => Err(Diag::new("E024", span, "files come from a pattern").note(None, "`files(\"dir/*\")` for one folder, `files(\"dir/**\")` for all below it")),
        _ if matches!(&o.k, ExprKind::Field(m, p) if name(m) == "os" && p.s == "path") => {
            let last = |s: Expr, sep: &str| {
                let v = method(s, "split", vec![arg(text(sep, span))])?;
                mk(ExprKind::Index(Box::new(v), Box::new(Expr { k: ExprKind::Int(-1), span })))
            };
            match (n.s.as_str(), a.len()) {
                ("basename", 1) => last(a.remove(0).e, "/"),
                ("join", 2..) => method(text("/", span), "join", vec![arg(Expr { k: ExprKind::Array(a.into_iter().map(|x| x.e).collect()), span })]),
                ("exists" | "isfile", 1) => {
                    let n = call("len", vec![arg(call("files", a)?)])?;
                    mk(ExprKind::Bin(BinOp::Gt, Box::new(n), Box::new(Expr { k: ExprKind::Int(0), span })))
                }
                _ => Err(Diag::new("E024", span, format!("there is no `os.path.{}`", n.s)).note(None, "a path is text: `p.split(\"/\")[-1]`, `p.rfind(\".\")`; `files(p)` gives the files that are there")),
            }
        }
        _ => mk(ExprKind::Method(o, n, a)),
    }
}
/// `Counter()` and `defaultdict(int)`: a map gives a missing key's value by itself.
pub fn called(f: &str, a: Vec<Arg>, span: Span) -> Result<Expr, Diag> {
    if f == "Counter" && !a.is_empty() {
        return Ok(Expr { k: ExprKind::Call(Box::new(Expr { k: ExprKind::Name("counts of".into()), span }), a), span });
    }
    Ok(Expr { k: ExprKind::Map(vec![]), span })
}
