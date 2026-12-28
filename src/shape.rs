//! Types of variables that start as `{}` or `[]` without one: `var by = {}` and later `by[d].files += 1`.
//!
//! Each statement that puts something into such a variable says a bit more about its type. When it says
//! something new, the program is checked again from the start with that known, until nothing is new. So the
//! last check sees a program that has its types written out, and nothing after it knows the difference.

use crate::ast::*;
use crate::diag::Span;

#[derive(Clone, Debug)]
pub enum Shape {
    Unknown,
    Is(TyKind),
    Map(Option<TyKind>, Box<Shape>),
    List(Box<Shape>),
    /// A struct nobody wrote down: its fields with their defaults.
    Rec(Vec<(String, Shape, Option<&'static str>)>),
}
/// One step from a variable to the place that changes.
pub enum Step {
    Key(TyKind),
    Field(String),
}

impl Shape {
    pub fn known(&self) -> bool {
        match self {
            Shape::Unknown => false,
            Shape::Is(_) => true,
            Shape::Map(k, v) => k.is_some() && v.known(),
            Shape::List(e) => e.known(),
            Shape::Rec(f) => f.iter().all(|f| f.1.known()),
        }
    }
    /// Nothing goes in, so it can be a map from text to int, or a list of ints.
    pub fn settle(&mut self) {
        match self {
            Shape::Unknown => *self = Shape::Is(TyKind::Named("int".into())),
            Shape::Is(_) => {}
            Shape::Map(k, v) => {
                k.get_or_insert(TyKind::Named("str".into()));
                v.settle();
            }
            Shape::List(e) => e.settle(),
            Shape::Rec(f) => f.iter_mut().for_each(|f| f.1.settle()),
        }
    }
    /// Learns that `leaf` goes where `steps` lead. False when that says nothing new.
    pub fn learn(&mut self, steps: &[Step], leaf: Shape, start: Option<&'static str>) -> bool {
        let Some(s) = steps.first() else {
            return match (&mut *self, leaf) {
                (_, Shape::Unknown) => false,
                // Whole numbers went in first, and now one with a fraction.
                (Shape::Is(TyKind::Named(a)), Shape::Is(TyKind::Named(b))) if a == "int" && b == "float" => {
                    *a = b;
                    true
                }
                (Shape::Unknown, l) => {
                    *self = l;
                    true
                }
                (Shape::List(a), Shape::List(b)) | (Shape::Map(Some(_), a), Shape::Map(None, b)) => a.learn(&[], *b, start),
                (Shape::Map(None, _), l @ Shape::Map(Some(_), _)) => {
                    *self = l;
                    true
                }
                (Shape::Rec(_), Shape::Rec(b)) => {
                    let mut new = false;
                    for (n, t, d) in b {
                        new |= self.learn(&[Step::Field(n)], t, d);
                    }
                    new
                }
                (Shape::Map(_, a), Shape::Map(_, b)) => a.learn(&[], *b, start),
                _ => false,
            };
        };
        let mut new = false;
        if let Shape::Unknown = self {
            *self = match s {
                Step::Key(_) => Shape::Map(None, Box::new(Shape::Unknown)),
                Step::Field(_) => Shape::Rec(vec![]),
            };
            new = true;
        }
        match (self, s) {
            (Shape::Map(k, v), Step::Key(t)) => {
                if k.is_none() {
                    *k = Some(t.clone());
                    new = true;
                }
                v.learn(&steps[1..], leaf, start) | new
            }
            (Shape::List(e), Step::Key(_)) => e.learn(&steps[1..], leaf, start) | new,
            (Shape::Rec(f), Step::Field(x)) => {
                let i = f.iter().position(|f| f.0 == *x).unwrap_or_else(|| {
                    f.push((x.clone(), Shape::Unknown, if steps.len() == 1 { start } else { None }));
                    new = true;
                    f.len() - 1
                });
                f[i].1.learn(&steps[1..], leaf, start) | new
            }
            _ => new,
        }
    }
    /// The type as if it had been written at `span`; structs go to `out`, named after where they are.
    pub fn write(&self, name: &str, span: Span, out: &mut Vec<Struct>) -> TyX {
        let k = match self {
            Shape::Unknown => TyKind::Named("?".into()),
            Shape::Is(k) => k.clone(),
            Shape::Map(k, v) => TyKind::Map(Box::new(TyX { k: k.clone().unwrap_or(TyKind::Named("?".into())), span }), Box::new(v.write(&format!("{}[]", name), span, out))),
            Shape::List(e) => TyKind::Array(Box::new(e.write(&format!("{}[]", name), span, out))),
            Shape::Rec(f) => {
                let fields = f.iter().map(|(n, s, d)| Param {
                    name: Name { s: n.clone(), span },
                    mutable: false,
                    ty: s.write(&format!("{}.{}", name, n), span, out),
                    default: d.map(|d| {
                        let e = |k| Expr { k, span };
                        match d.strip_prefix('-') {
                            Some(d) => e(ExprKind::Neg(Box::new(e(ExprKind::Name(d.into()))))),
                            None => e(ExprKind::Name(d.into())),
                        }
                    }),
                }).collect();
                out.push(Struct { name: Name { s: name.into(), span }, fields });
                TyKind::Named(name.into())
            }
        };
        TyX { k, span }
    }
}
