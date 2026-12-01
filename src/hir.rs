//! Resolved tree: the output of semantic analysis and the input to lowering
//! (phase 3).
//!
//! - Every expression carries its set.
//! - Every name is resolved: variables are `VarId`s into `Program::vars`
//!   (unique per binding, so shadowed names never collide), functions are
//!   `DefId`s, built-ins are `Builtin`s.
//! - Runtime membership checks are explicit `Check` nodes; conversions are
//!   `Convert`. Nothing else checks or converts implicitly.
//! - Sugar is gone: `f(a, b)` is a call with a tuple argument, `x += e` is
//!   `x = x + e`.

use crate::ast::{BinOp, UnOp};
use crate::diag::Span;
use crate::sets::Set;
use std::fmt::Write;

pub type VarId = usize;
pub type DefId = usize;

#[derive(Debug)]
pub struct Program {
    pub vars: Vec<Var>,
    pub defs: Vec<Def>,
    /// Top-level `let`s of every module, in evaluation order: pure
    /// constants, evaluated before `main`.
    pub globals: Vec<Global>,
    /// The root file's `def main : Unit -> Unit`, if it has one. Running the
    /// program evaluates `globals`, then calls `main(unit)` (A14).
    pub main: Option<DefId>,
}

#[derive(Debug)]
pub struct Var {
    pub name: String,
    pub set: Set,
    pub mutable: bool,
    pub span: Span,
}

/// `def name : domain -> codomain { param |-> body }`
#[derive(Debug)]
pub struct Def {
    pub name: String,
    pub domain: Set,
    pub codomain: Set,
    pub param: Pattern,
    pub body: Expr,
    pub span: Span,
}

/// A top-level `let pat = value;`.
#[derive(Debug)]
pub struct Global {
    pub pat: Pattern,
    pub value: Expr,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Builtin {
    Sqrt,
    Log,
    Exp,
    Sin,
    Cos,
    Erf,
    Abs,
    Floor,
    Ceil,
    Round,
    /// Prints any value without functions, as source text. `main` only.
    Print,
    /// Read one line from stdin; panic on bad input. `main` only.
    ReadReal,
    ReadInt,
    ReadLine,
}

impl Builtin {
    pub const ALL: [Builtin; 14] = [
        Builtin::Sqrt,
        Builtin::Log,
        Builtin::Exp,
        Builtin::Sin,
        Builtin::Cos,
        Builtin::Erf,
        Builtin::Abs,
        Builtin::Floor,
        Builtin::Ceil,
        Builtin::Round,
        Builtin::Print,
        Builtin::ReadReal,
        Builtin::ReadInt,
        Builtin::ReadLine,
    ];

    /// IO: allowed only in `main` (A14).
    pub fn is_io(self) -> bool {
        matches!(
            self,
            Builtin::Print | Builtin::ReadReal | Builtin::ReadInt | Builtin::ReadLine
        )
    }

    pub fn name(self) -> &'static str {
        match self {
            Builtin::Sqrt => "sqrt",
            Builtin::Log => "log",
            Builtin::Exp => "exp",
            Builtin::Sin => "sin",
            Builtin::Cos => "cos",
            Builtin::Erf => "erf",
            Builtin::Abs => "abs",
            Builtin::Floor => "floor",
            Builtin::Ceil => "ceil",
            Builtin::Round => "round",
            Builtin::Print => "print",
            Builtin::ReadReal => "read_real",
            Builtin::ReadInt => "read_int",
            Builtin::ReadLine => "read_line",
        }
    }
}

/// Which error a failed `Check` panics with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    /// Arguments, `let`s, assignments and `as`.
    Domain,
    /// Function results.
    Range,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Conversion {
    IntToReal,
    /// Panics unless the value is whole.
    RealToInt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Derivative {
    Tangent,
    Adjoint,
    Gradient,
}

#[derive(Debug, Clone)]
pub struct Expr {
    pub kind: ExprKind,
    pub set: Set,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub enum ExprKind {
    Int(i64),
    Real(f64),
    Bool(bool),
    Str(String),
    Unit,
    Var(VarId),
    Def(DefId),
    Builtin(Builtin),
    Unary(UnOp, Box<Expr>),
    Binary(BinOp, Box<Expr>, Box<Expr>),
    /// `a < b <= c`: `ops[i]` compares `operands[i]` and `operands[i + 1]`.
    /// Each operand is evaluated once.
    Chain(Vec<Expr>, Vec<BinOp>),
    /// `e in Set`: a membership test, `bool`.
    In(Box<Expr>, Set),
    /// The value must be in `self.set`, else panic.
    Check(Box<Expr>, Failure),
    Convert(Box<Expr>, Conversion),
    Call(Box<Expr>, Box<Expr>),
    /// `tangent(f)` etc.; the operand is a `Def`, `Builtin` or `Derivative`.
    Derivative(Derivative, Box<Expr>),
    Tuple(Vec<Expr>),
    /// Fields in the record set's (sorted) order.
    Record(Vec<Expr>),
    /// Field index in the record set's (sorted) order.
    Field(Box<Expr>, usize),
    Block(Block),
    If(Box<Expr>, Block, Option<Box<Expr>>),
    Match(Box<Expr>, Vec<Arm>),
}

/// `{ stmts; result }`; without a result the value is `unit`.
#[derive(Debug, Clone)]
pub struct Block {
    pub stmts: Vec<Stmt>,
    pub result: Option<Box<Expr>>,
}

#[derive(Debug, Clone)]
pub enum Stmt {
    Let(Pattern, Expr),
    Assign(Assign),
    While(Expr, Block),
    For(For),
    Break,
    Continue,
    Expr(Expr),
}

/// `var.path = value`. `path` is field indices; `value` is already checked
/// against the target's set. `rechecks` lists path prefixes whose set is a
/// predicate set and must be checked again after the write.
#[derive(Debug, Clone)]
pub struct Assign {
    pub var: VarId,
    pub path: Vec<usize>,
    pub value: Expr,
    pub rechecks: Vec<(usize, Set)>,
}

/// `for var in [lo, hi) { body }` over `int`s.
#[derive(Debug, Clone)]
pub struct For {
    pub var: VarId,
    pub lo: Expr,
    pub lo_closed: bool,
    pub hi: Expr,
    pub hi_closed: bool,
    pub body: Block,
}

#[derive(Debug, Clone)]
pub struct Arm {
    pub pat: Pattern,
    pub guard: Option<Expr>,
    pub body: Expr,
}

#[derive(Debug, Clone)]
pub struct Pattern {
    pub kind: PatKind,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub enum PatKind {
    Wildcard,
    Bind(VarId),
    Int(i64),
    Real(f64),
    Bool(bool),
    Str(String),
    Tuple(Vec<Pattern>),
    /// Fields in the record set's (sorted) order; unmentioned ones are `Wildcard`.
    Record(Vec<Pattern>),
    /// The value must be in the set: in `match` a test, in `let` a check
    /// that panics with `DomainError`.
    In(Set, Box<Pattern>),
    /// All alternatives bind the same variables.
    Or(Vec<Pattern>),
}

// S-expression printer. Variables print as `name#id`, so resolution is visible.

impl Program {
    pub fn display(&self) -> String {
        let p = Printer {
            vars: &self.vars,
            defs: &self.defs,
        };
        let mut out = String::new();
        for g in &self.globals {
            let _ = writeln!(out, "(let {} {})", p.pat(&g.pat), p.expr(&g.value));
        }
        for d in &self.defs {
            let _ = writeln!(
                out,
                "(def {} (-> {} {}) (lambda {} {}))",
                d.name,
                d.domain,
                d.codomain,
                p.pat(&d.param),
                p.expr(&d.body)
            );
        }
        out
    }
}

struct Printer<'a> {
    vars: &'a [Var],
    defs: &'a [Def],
}

impl Printer<'_> {
    fn var(&self, v: VarId) -> String {
        format!("{}#{v}", self.vars[v].name)
    }

    fn list<T>(&self, items: &[T], f: impl Fn(&T) -> String) -> String {
        items.iter().map(|x| format!(" {}", f(x))).collect()
    }

    fn expr(&self, e: &Expr) -> String {
        match &e.kind {
            ExprKind::Int(v) => v.to_string(),
            ExprKind::Real(v) => format!("{v:?}"),
            ExprKind::Bool(v) => v.to_string(),
            ExprKind::Str(s) => format!("{s:?}"),
            ExprKind::Unit => "unit".into(),
            ExprKind::Var(v) => self.var(*v),
            ExprKind::Def(d) => self
                .defs
                .get(*d)
                .map_or(format!("def#{d}"), |d| d.name.clone()),
            ExprKind::Builtin(b) => b.name().into(),
            ExprKind::Unary(op, x) => format!("({} {})", op.as_str(), self.expr(x)),
            ExprKind::Binary(op, l, r) => {
                format!("({} {} {})", op.as_str(), self.expr(l), self.expr(r))
            }
            ExprKind::Chain(xs, ops) => {
                let mut s = format!("(chain {}", self.expr(&xs[0]));
                for (op, x) in ops.iter().zip(&xs[1..]) {
                    let _ = write!(s, " {} {}", op.as_str(), self.expr(x));
                }
                s + ")"
            }
            ExprKind::In(x, set) => format!("(in {} {set})", self.expr(x)),
            ExprKind::Check(x, fail) => {
                let fail = match fail {
                    Failure::Domain => "domain",
                    Failure::Range => "range",
                };
                format!("(check {} {} {fail})", self.expr(x), e.set)
            }
            ExprKind::Convert(x, c) => {
                let c = match c {
                    Conversion::IntToReal => "int->real",
                    Conversion::RealToInt => "real->int",
                };
                format!("({c} {})", self.expr(x))
            }
            ExprKind::Call(f, a) => format!("(call {} {})", self.expr(f), self.expr(a)),
            ExprKind::Derivative(d, f) => {
                let d = match d {
                    Derivative::Tangent => "tangent",
                    Derivative::Adjoint => "adjoint",
                    Derivative::Gradient => "gradient",
                };
                format!("({d} {})", self.expr(f))
            }
            ExprKind::Tuple(xs) => format!("(tuple{})", self.list(xs, |x| self.expr(x))),
            ExprKind::Record(xs) => format!("(record{})", self.list(xs, |x| self.expr(x))),
            ExprKind::Field(x, i) => format!("(. {} {i})", self.expr(x)),
            ExprKind::Block(b) => self.block(b),
            ExprKind::If(c, t, None) => format!("(if {} {})", self.expr(c), self.block(t)),
            ExprKind::If(c, t, Some(e)) => {
                format!("(if {} {} {})", self.expr(c), self.block(t), self.expr(e))
            }
            ExprKind::Match(x, arms) => {
                format!(
                    "(match {}{})",
                    self.expr(x),
                    self.list(arms, |a| self.arm(a))
                )
            }
        }
    }

    fn arm(&self, a: &Arm) -> String {
        match &a.guard {
            Some(g) => format!(
                "(arm {} (when {}) {})",
                self.pat(&a.pat),
                self.expr(g),
                self.expr(&a.body)
            ),
            None => format!("(arm {} {})", self.pat(&a.pat), self.expr(&a.body)),
        }
    }

    fn block(&self, b: &Block) -> String {
        let mut s = format!("(block{}", self.list(&b.stmts, |st| self.stmt(st)));
        if let Some(r) = &b.result {
            let _ = write!(s, " {}", self.expr(r));
        }
        s + ")"
    }

    fn stmt(&self, s: &Stmt) -> String {
        match s {
            Stmt::Let(p, e) => format!("(let {} {})", self.pat(p), self.expr(e)),
            Stmt::Assign(a) => {
                let mut target = self.var(a.var);
                for i in &a.path {
                    let _ = write!(target, ".{i}");
                }
                let mut s = format!("(= {target} {}", self.expr(&a.value));
                for (len, set) in &a.rechecks {
                    let _ = write!(s, " (recheck {len} {set})");
                }
                s + ")"
            }
            Stmt::While(c, b) => format!("(while {} {})", self.expr(c), self.block(b)),
            Stmt::For(f) => format!(
                "(for {} {}{} {}{} {})",
                self.var(f.var),
                if f.lo_closed { '[' } else { '(' },
                self.expr(&f.lo),
                self.expr(&f.hi),
                if f.hi_closed { ']' } else { ')' },
                self.block(&f.body)
            ),
            Stmt::Break => "(break)".into(),
            Stmt::Continue => "(continue)".into(),
            Stmt::Expr(e) => format!("(do {})", self.expr(e)),
        }
    }

    fn pat(&self, p: &Pattern) -> String {
        match &p.kind {
            PatKind::Wildcard => "_".into(),
            PatKind::Bind(v) => format!("(: {} {})", self.var(*v), self.vars[*v].set),
            PatKind::Int(v) => v.to_string(),
            PatKind::Real(v) => format!("{v:?}"),
            PatKind::Bool(v) => v.to_string(),
            PatKind::Str(s) => format!("{s:?}"),
            PatKind::Tuple(ps) => format!("(tuple{})", self.list(ps, |p| self.pat(p))),
            PatKind::Record(ps) => format!("(record{})", self.list(ps, |p| self.pat(p))),
            PatKind::In(set, p) => format!("(in {set} {})", self.pat(p)),
            PatKind::Or(ps) => format!("(or{})", self.list(ps, |p| self.pat(p))),
        }
    }
}
