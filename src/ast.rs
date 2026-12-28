//! Syntax tree, straight from the parser.

use crate::diag::Span;

#[derive(Clone, Debug)]
pub struct Name {
    pub s: String,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum TyKind {
    Named(String),
    Array(Box<TyX>),
    Map(Box<TyX>, Box<TyX>),
    Tuple(Vec<TyX>),
}
#[derive(Clone, Debug)]
pub struct TyX {
    pub k: TyKind,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BinOp {
    Add, Sub, Mul, Div, Rem,
    Eq, Ne, Lt, Le, Gt, Ge,
    And, Or,
    BitAnd, BitOr, BitXor, Shl, Shr,
    In,
}
impl BinOp {
    pub fn text(self) -> &'static str {
        use BinOp::*;
        match self {
            Add => "+", Sub => "-", Mul => "*", Div => "/", Rem => "%", Eq => "==", Ne => "!=", Lt => "<", Le => "<=", Gt => ">", Ge => ">=",
            And => "&&", Or => "||", BitAnd => "&", BitOr => "|", BitXor => "^", Shl => "<<", Shr => ">>", In => "in",
        }
    }
}

/// How a value in a string is laid out: `{x:>8.2}`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fmt {
    pub dec: Option<u32>,
    pub width: u32,
    /// `<`, `>`, `^`, `0` for zeros in front, or 0: numbers to the right, everything else to the left.
    pub align: u8,
    /// What fills the room, as in `{n:0>2}` and `{s:*^20}`.
    pub fill: u8,
    /// `{x:+.1f}`: a sign in front of positive numbers too.
    pub plus: bool,
    /// `{n:,}`: commas between thousands.
    pub comma: bool,
    /// `{x:.1%}`: a share as a percentage.
    pub percent: bool,
}
#[derive(Clone, Debug)]
pub enum StrPieceX {
    Text(String),
    Expr(Expr, Option<Fmt>),
}

#[derive(Clone, Debug)]
pub enum ExprKind {
    Int(i64),
    Float(f64),
    Bool(bool),
    /// Pieces, and the raw text between the quotes (scan patterns need it).
    Str(Vec<StrPieceX>, String),
    Name(String),
    Bin(BinOp, Box<Expr>, Box<Expr>),
    Neg(Box<Expr>),
    Not(Box<Expr>),
    Call(Box<Expr>, Vec<Arg>),
    Tuple(Vec<Expr>),
    Method(Box<Expr>, Name, Vec<Arg>),
    Index(Box<Expr>, Box<Expr>),
    Slice(Box<Expr>, Option<Box<Expr>>, Option<Box<Expr>>),
    Field(Box<Expr>, Name),
    Struct(Name, Vec<(Name, Expr)>),
    Array(Vec<Expr>),
    Fill(Box<Expr>, Box<Expr>),
    Map(Vec<(Expr, Expr)>),
    /// A type where a value could stand: `json(path, {id: int})`.
    Type(TyX),
    Range(Box<Expr>, Box<Expr>, bool),
    If(Box<Expr>, Box<Expr>, Box<Expr>),
    /// `[e for x in xs if c]`, with one or two loop names.
    Comp(Box<Expr>, Vec<Name>, Box<Expr>, Option<Box<Expr>>),
    /// `{k: v for x in xs if c}`
    MapComp(Box<(Expr, Expr)>, Vec<Name>, Box<Expr>, Option<Box<Expr>>),
}
#[derive(Clone, Debug)]
pub struct Expr {
    pub k: ExprKind,
    pub span: Span,
}
#[derive(Clone, Debug)]
pub struct Arg {
    pub name: Option<Name>,
    pub mutable: Option<Span>,
    pub e: Expr,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssignOp {
    Set, Add, Sub, Mul, Div, Rem, Or, And, Max, Min,
}

#[derive(Clone, Debug)]
pub enum StmtKind {
    Let { mutable: bool, name: Name, ty: Option<TyX>, e: Expr },
    Assign(Expr, AssignOp, Expr),
    Expr(Expr),
    If(Expr, Block, Option<Block>),
    While(Expr, Block),
    /// `for` and `flow` share their syntax.
    For { flow: bool, names: Vec<Name>, it: Expr, body: Block },
    Return(Option<Expr>),
    Break,
    Continue,
    Assert(Expr),
    /// Several that stand for one, as `let a, b = f()` does.
    Group(Vec<Stmt>),
}
#[derive(Clone, Debug)]
pub struct Stmt {
    pub k: StmtKind,
    pub span: Span,
}
#[derive(Clone, Debug)]
pub struct Block {
    pub stmts: Vec<Stmt>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct Param {
    pub name: Name,
    pub mutable: bool,
    pub ty: TyX,
    pub default: Option<Expr>,
}
#[derive(Clone, Debug)]
pub struct Fn {
    pub name: Name,
    pub params: Vec<Param>,
    pub ret: Option<TyX>,
    pub reads: Vec<Expr>,
    pub writes: Vec<Expr>,
    pub body: Block,
    /// Where `reads`/`writes` would be inserted.
    pub sig_end: u32,
    pub whole: Span,
}
#[derive(Clone, Debug)]
pub struct Struct {
    pub name: Name,
    pub fields: Vec<Param>,
}
#[derive(Clone, Debug)]
pub struct Test {
    pub name: String,
    pub span: Span,
    pub body: Block,
}
#[derive(Clone, Debug, Default)]
pub struct Program {
    pub structs: Vec<Struct>,
    pub fns: Vec<Fn>,
    pub tests: Vec<Test>,
    pub consts: Vec<(Name, Expr)>,
    /// Where the structs and constants are.
    pub decls: Vec<Span>,
    /// Statements stood on their own, and `main` is made of them.
    pub script: bool,
}
