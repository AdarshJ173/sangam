//! The checked program: names resolved, every expression typed, sugar removed.

use crate::ast::{AssignOp, BinOp};
use crate::diag::Span;

pub type Ty = u32;
pub const VOID: Ty = 0;
pub const INT: Ty = 1;
pub const FLOAT: Ty = 2;
pub const BOOL: Ty = 3;
pub const STR: Ty = 4;
pub const ERR: Ty = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum T {
    Void, Int, Float, Bool, Str, Err,
    Array(Ty),
    Map(Ty, Ty),
    Struct(u32),
}

/// Machine class of one 8-byte word of a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum W {
    I,
    F,
}

#[derive(Clone, Debug)]
pub struct FieldDef {
    pub name: String,
    pub ty: Ty,
    pub default: Option<HExpr>,
    pub span: Span,
}
#[derive(Clone, Debug)]
pub struct StructDef {
    pub name: String,
    pub fields: Vec<FieldDef>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct Types {
    pub t: Vec<T>,
    pub structs: Vec<StructDef>,
}
impl Default for Types {
    fn default() -> Self {
        Types { t: vec![T::Void, T::Int, T::Float, T::Bool, T::Str, T::Err], structs: vec![] }
    }
}
impl Types {
    pub fn get(&self, t: Ty) -> T {
        self.t[t as usize]
    }
    pub fn intern(&mut self, t: T) -> Ty {
        if let Some(i) = self.t.iter().position(|x| *x == t) {
            return i as Ty;
        }
        self.t.push(t);
        self.t.len() as Ty - 1
    }
    pub fn array(&mut self, e: Ty) -> Ty {
        self.intern(T::Array(e))
    }
    pub fn map(&mut self, k: Ty, v: Ty) -> Ty {
        self.intern(T::Map(k, v))
    }
    pub fn name(&self, t: Ty) -> String {
        match self.get(t) {
            T::Void => "nothing".into(),
            T::Int => "int".into(),
            T::Float => "float".into(),
            T::Bool => "bool".into(),
            T::Str => "str".into(),
            T::Err => "?".into(),
            T::Array(e) => format!("[{}]", self.name(e)),
            T::Map(k, v) => format!("{{{}: {}}}", self.name(k), self.name(v)),
            T::Struct(s) => self.structs[s as usize].name.clone(),
        }
    }
    /// The words a value takes: strings are pointer + length, arrays and maps one pointer, structs
    /// their fields in order.
    pub fn layout(&self, t: Ty, out: &mut Vec<W>) {
        match self.get(t) {
            T::Void | T::Err => {}
            T::Int | T::Bool | T::Array(_) | T::Map(..) => out.push(W::I),
            T::Float => out.push(W::F),
            T::Str => {
                out.push(W::I);
                out.push(W::I)
            }
            T::Struct(s) => {
                for f in &self.structs[s as usize].fields {
                    self.layout(f.ty, out)
                }
            }
        }
    }
    pub fn words(&self, t: Ty) -> usize {
        match self.get(t) {
            T::Void | T::Err => 0,
            T::Str => 2,
            T::Struct(s) => self.structs[s as usize].fields.iter().map(|f| self.words(f.ty)).sum(),
            _ => 1,
        }
    }
    pub fn field_off(&self, s: u32, i: usize) -> usize {
        self.structs[s as usize].fields[..i].iter().map(|f| self.words(f.ty)).sum()
    }
    /// Bytes between array elements. Bools take one byte.
    pub fn stride(&self, t: Ty) -> usize {
        if t == BOOL {
            1
        } else {
            self.words(t) * 8
        }
    }
    /// Does a value hold an array or map (so that copying it needs a deep copy)?
    pub fn has_container(&self, t: Ty) -> bool {
        match self.get(t) {
            T::Array(_) | T::Map(..) => true,
            T::Struct(s) => self.structs[s as usize].fields.iter().any(|f| self.has_container(f.ty)),
            _ => false,
        }
    }
    /// Does a value point into memory at all?
    pub fn has_heap(&self, t: Ty) -> bool {
        match self.get(t) {
            T::Str | T::Array(_) | T::Map(..) => true,
            T::Struct(s) => self.structs[s as usize].fields.iter().any(|f| self.has_heap(f.ty)),
            _ => false,
        }
    }
}

pub type VarId = u32;
pub type FnId = u32;

#[derive(Clone, Debug)]
pub struct Var {
    pub name: String,
    pub ty: Ty,
    pub mutable: bool,
    pub span: Span,
    /// How many `flow` loops enclose the declaration.
    pub depth: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Bi {
    Len, ToInt, ToFloat, ToStr, IntOr, FloatOr,
    Abs, Min, Max, Sqrt, Floor, Ceil, Round, Exp, Ln, Log10, Log2, Sin, Cos, Tan, Atan2, Pow, Hash,
    ArrFirst, ArrLast, ArrContains, ArrIndexOf, ArrJoin, ArrSum, ArrMax, ArrMin, ArrConcat, Parts, SetOp,
    MapGetOr, MapHas, MapKeys, MapValues,
    StrContains, StrStarts, StrEnds, StrFind, StrSplit, StrTrim, StrLower, StrUpper, StrReplace, StrByte, StrLines, StrWords, StrRepeat, StrFirst, StrLast, StrChar, StrEnd, StrCount, StrIs, StrRFind, StrTitle, StrTurn, StrChars, Chars, RoundTo, FloorDiv, WasSet, StrPad, Ord, Chr, StrStrip, StrSplitN, IntPow, ReMatches, ReReplace, ReFindAll, ReGroups, ReSplit,
    ToJson, FromJson, Pack, Unpack, JsonParts, Time, FormatTime, Now, Read, Files, Print, Eprint, Put, Eput, Write, Append, Fail, Exit,
    /// The value itself, not a copy: a list or map gets another name.
    Share,
    /// `xs.copy()`, and `copy.deepcopy(xs)`, which copies what it holds too.
    Copy, Deep,
    /// Of what makes a new list or map: lists and maps in it are the same as before.
    Shallow,
}

#[derive(Clone, Debug)]
pub enum HK {
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(String),
    Var(VarId),
    Bin(BinOp, Box<HExpr>, Box<HExpr>),
    Neg(Box<HExpr>),
    Not(Box<HExpr>),
    Call(FnId, Vec<HArg>),
    Index(Box<HExpr>, Box<HExpr>),
    MapGet(Box<HExpr>, Box<HExpr>),
    Field(Box<HExpr>, usize),
    Struct(Vec<HExpr>),
    Array(Vec<HExpr>),
    Fill(Box<HExpr>, Box<HExpr>),
    Map(Vec<(HExpr, HExpr)>),
    Slice(Box<HExpr>, Option<Box<HExpr>>, Option<Box<HExpr>>),
    If(Box<HExpr>, Box<HExpr>, Box<HExpr>),
    Interp(Vec<Piece>),
    Block(Vec<HS>, Box<HExpr>),
    Pop(Box<Place>),
    B(Bi, Vec<HExpr>),
}
#[derive(Clone, Debug)]
pub enum Piece {
    Text(String),
    Val(HExpr, Option<crate::ast::Fmt>),
}
#[derive(Clone, Debug)]
pub enum HArg {
    Val(HExpr),
    Mut(Place),
}
#[derive(Clone, Debug)]
pub struct HExpr {
    pub k: HK,
    pub ty: Ty,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum Proj {
    Field(usize),
    Index(HExpr),
    Key(HExpr),
}
#[derive(Clone, Debug)]
pub struct Place {
    pub root: VarId,
    pub proj: Vec<Proj>,
    pub ty: Ty,
    pub span: Span,
}

/// One piece of a `scan` pattern: text to match, then the field that runs up to the next text.
#[derive(Clone, Debug, PartialEq)]
pub enum PatPart {
    Text(String),
    Field(usize),
    Skip,
}

#[derive(Clone, Debug)]
pub enum SrcKind {
    Json,
    Csv,
    Lines,
    /// Runs of lines: each starts at a line whose beginning matches this pattern.
    Blocks(String),
    Scan(Vec<PatPart>),
}
#[derive(Clone, Debug)]
pub struct Source {
    pub kind: SrcKind,
    pub path: Box<HExpr>,
    /// The record's type (`str` for lines).
    pub rec: Ty,
    /// Step over records that don't fit, and say how many.
    pub skip: bool,
}

/// How a loop's private copy of an outside variable is merged back.
#[derive(Clone, Debug, PartialEq)]
pub enum Merge {
    /// Not touched.
    Keep,
    Add, Mul, Max, Min, Or, And,
    /// Appended in order.
    Push,
    /// The latest iteration that wrote it wins (map entries only).
    Last,
    /// The first one wins (map entries only).
    First,
    /// The one with the largest or smallest field wins (map entries only): the field's place in words, its
    /// type, whether smaller is better, and whether the later of two equals wins.
    Best(usize, Ty, bool, bool),
    Struct(Vec<Merge>),
    Arr(Box<Merge>),
    Map(Box<Merge>),
    /// `out[i] = e` with the loop's own index: every iteration owns its slot.
    Slot,
}

#[derive(Clone, Debug)]
pub enum It {
    Range(VarId, HExpr, HExpr),
    /// Optional index, element, array.
    Arr(Option<VarId>, VarId, HExpr),
    Map(VarId, VarId, HExpr),
    Src(Option<VarId>, VarId, Source),
}

#[derive(Clone, Debug)]
pub struct Flow {
    pub it: It,
    pub body: Vec<HS>,
    pub accs: Vec<(VarId, Merge)>,
    /// Outside variables the body reads.
    pub caps: Vec<VarId>,
    /// The body opens files itself, or calls these functions, which might.
    pub opens: bool,
    pub calls: Vec<FnId>,
}

#[derive(Clone, Debug)]
pub struct HS {
    pub k: SK,
    pub span: Span,
}
#[derive(Clone, Debug)]
pub enum SK {
    Let(VarId, HExpr),
    Assign(Place, AssignOp, HExpr),
    Push(Place, HExpr),
    /// Array, the variable `it`, and the sort keys (none: the elements themselves).
    Sort(Place, VarId, Vec<HExpr>),
    Reverse(Place),
    Clear(Place),
    Remove(Place, HExpr),
    Expr(HExpr),
    If(HExpr, Vec<HS>, Vec<HS>),
    While(HExpr, Vec<HS>),
    For(It, Vec<HS>),
    Flow(Box<Flow>),
    Return(Option<HExpr>),
    Break,
    Continue,
    Assert(HExpr),
}

#[derive(Clone, Debug)]
pub struct HFn {
    pub name: String,
    pub vars: Vec<Var>,
    pub params: Vec<VarId>,
    pub ret: Ty,
    pub body: Vec<HS>,
    pub reads: Vec<HExpr>,
    pub writes: Vec<HExpr>,
    pub span: Span,
    pub whole: Span,
    /// Set for tests.
    pub test: Option<String>,
    pub defaults: Vec<Option<HExpr>>,
    /// Which variables may hold parts of the same lists and maps: each one's group.
    pub groups: Vec<VarId>,
}

#[derive(Clone, Debug, Default)]
pub struct Hir {
    pub types: Types,
    pub fns: Vec<HFn>,
    pub main: Option<FnId>,
    /// Where the structs and constants are.
    pub decls: Vec<Span>,
    /// Which functions read files, directly or through others.
    pub reads: Vec<bool>,
}
