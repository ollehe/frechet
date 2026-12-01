//! Sets as semantic analysis sees them: names resolved, structure explicit.
//! `set` declarations are aliases (LANGUAGE.md A10), so names don't appear here,
//! except as display names of predicate sets.

use crate::hir::{Expr, VarId};
use std::fmt;
use std::rc::Rc;

#[derive(Debug, Clone)]
pub enum Set {
    Int,
    Real,
    Bool,
    Str,
    Unit,
    Empty,
    Product(Vec<Set>),
    /// Fields sorted by name, so field order doesn't matter.
    Record(Vec<(String, Set)>),
    Function(Box<Set>, Box<Set>),
    Predicate(Rc<Predicate>),
    /// Stands in after an error; compatible with everything, so errors don't cascade.
    Error,
}

/// `{ var in base : pred }`. Each predicate set written in the source is one
/// `Predicate`; aliases share it.
#[derive(Debug)]
pub struct Predicate {
    pub id: usize,
    /// Alias name, or the source form for an anonymous set.
    pub name: String,
    pub base: Set,
    pub var: VarId,
    pub pred: Expr,
}

impl PartialEq for Set {
    fn eq(&self, other: &Set) -> bool {
        use Set::*;
        match (self, other) {
            (Int, Int) | (Real, Real) | (Bool, Bool) | (Str, Str) => true,
            (Unit, Unit) | (Empty, Empty) | (Error, Error) => true,
            (Product(a), Product(b)) => a == b,
            (Record(a), Record(b)) => a == b,
            (Function(a1, b1), Function(a2, b2)) => a1 == a2 && b1 == b2,
            (Predicate(p), Predicate(q)) => p.id == q.id,
            _ => false,
        }
    }
}

impl Set {
    pub fn function(domain: Set, codomain: Set) -> Set {
        Set::Function(Box::new(domain), Box::new(codomain))
    }

    /// The set with all predicates stripped: what operations the value supports.
    pub fn carrier(&self) -> &Set {
        match self {
            Set::Predicate(p) => p.base.carrier(),
            s => s,
        }
    }

    /// `self ⊆ other`, decided syntactically (DESIGN.md, phase 2).
    pub fn subset(&self, other: &Set) -> bool {
        use Set::*;
        if self == other {
            return true;
        }
        match (self, other) {
            (Error, _) | (_, Error) | (Empty, _) => true,
            (Predicate(p), _) => p.base.subset(other),
            (Product(a), Product(b)) => {
                a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.subset(y))
            }
            (Record(a), Record(b)) => {
                a.len() == b.len()
                    && a.iter()
                        .zip(b)
                        .all(|((n, x), (m, y))| n == m && x.subset(y))
            }
            (Function(a1, b1), Function(a2, b2)) => a2.subset(a1) && b1.subset(b2),
            _ => false,
        }
    }

    /// A value of `self` may be in `other`: a runtime check can decide.
    pub fn compatible(&self, other: &Set) -> bool {
        use Set::*;
        if self.subset(other) {
            return true;
        }
        match (self.carrier(), other.carrier()) {
            (Error, _) | (_, Error) => true,
            (Product(a), Product(b)) => {
                a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.compatible(y))
            }
            (Record(a), Record(b)) => {
                a.len() == b.len()
                    && a.iter()
                        .zip(b)
                        .all(|((n, x), (m, y))| n == m && x.compatible(y))
            }
            // Membership of a function can't be checked at runtime.
            (Function(..), Function(..)) => false,
            (a, b) => a == b,
        }
    }

    /// The smallest set containing both, if any.
    pub fn join(&self, other: &Set) -> Option<Set> {
        use Set::*;
        if self.subset(other) {
            return Some(other.clone());
        }
        if other.subset(self) {
            return Some(self.clone());
        }
        match (self, other) {
            (Predicate(p), _) => p.base.join(other),
            (_, Predicate(q)) => self.join(&q.base),
            (Product(a), Product(b)) if a.len() == b.len() => a
                .iter()
                .zip(b)
                .map(|(x, y)| x.join(y))
                .collect::<Option<_>>()
                .map(Product),
            (Record(a), Record(b)) if a.len() == b.len() => a
                .iter()
                .zip(b)
                .map(|((n, x), (m, y))| {
                    if n == m {
                        x.join(y).map(|s| (n.clone(), s))
                    } else {
                        None
                    }
                })
                .collect::<Option<_>>()
                .map(Record),
            _ => None,
        }
    }

    /// The tangent space `T(self)` (A2). `None` for sets containing functions.
    pub fn tangent(&self) -> Option<Set> {
        use Set::*;
        Some(match self {
            Real => Real,
            Int | Bool | Str | Unit | Empty => Unit,
            Product(sets) => Product(sets.iter().map(Set::tangent).collect::<Option<_>>()?),
            Record(fields) => Record(
                fields
                    .iter()
                    .map(|(n, s)| s.tangent().map(|t| (n.clone(), t)))
                    .collect::<Option<_>>()?,
            ),
            Predicate(p) => return p.base.tangent(),
            Function(..) => return None,
            Error => Error,
        })
    }

    /// `==` is defined: no functions inside.
    pub fn has_equality(&self) -> bool {
        match self.carrier() {
            Set::Function(..) => false,
            Set::Product(sets) => sets.iter().all(Set::has_equality),
            Set::Record(fields) => fields.iter().all(|(_, s)| s.has_equality()),
            _ => true,
        }
    }

    pub fn is_error(&self) -> bool {
        matches!(self, Set::Error)
    }
}

impl fmt::Display for Set {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Set::Int => write!(f, "int"),
            Set::Real => write!(f, "real"),
            Set::Bool => write!(f, "bool"),
            Set::Str => write!(f, "string"),
            Set::Unit => write!(f, "Unit"),
            Set::Empty => write!(f, "Empty"),
            Set::Product(sets) => {
                write!(f, "(")?;
                for (i, s) in sets.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{s}")?;
                }
                write!(f, ")")
            }
            Set::Record(fields) => {
                write!(f, "record {{ ")?;
                for (i, (n, s)) in fields.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{n}: {s}")?;
                }
                write!(f, " }}")
            }
            Set::Function(a, b) if matches!(**a, Set::Function(..)) => write!(f, "({a}) -> {b}"),
            Set::Function(a, b) => write!(f, "{a} -> {b}"),
            Set::Predicate(p) => write!(f, "{}", p.name),
            Set::Error => write!(f, "{{error}}"),
        }
    }
}
