//! Syntax tree for the core subset, with an S-expression printer for debugging and tests.

use crate::diag::Span;
use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub struct Ident {
    pub name: String,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    pub items: Vec<Item>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    Import(Import),
    Set(SetDecl),
    Def(DefDecl),
    Let(Let),
}

/// `import a.b;` (qualified: `b.name`) or `import a.b.{x, Y};` (also unqualified).
#[derive(Debug, Clone, PartialEq)]
pub struct Import {
    pub path: Vec<Ident>,
    pub names: Option<Vec<Ident>>,
    pub span: Span,
}

/// A set name, possibly qualified by a module: `Point`, `geo.Point`.
#[derive(Debug, Clone, PartialEq)]
pub struct SetName {
    pub module: Option<Ident>,
    pub name: Ident,
}

impl SetName {
    pub fn span(&self) -> Span {
        match &self.module {
            Some(m) => m.span.to(self.name.span),
            None => self.name.span,
        }
    }
}

/// `set Name := set`
#[derive(Debug, Clone, PartialEq)]
pub struct SetDecl {
    pub name: Ident,
    pub set: SetExpr,
    pub span: Span,
}

/// `def name : A -> B [where N := S, ...] { params |-> body }`
#[derive(Debug, Clone, PartialEq)]
pub struct DefDecl {
    pub name: Ident,
    pub sig: SetExpr,
    pub where_sets: Vec<(Ident, SetExpr)>,
    pub body: Lambda,
    pub span: Span,
}

/// `let pat = value`, or `var ...` when `mutable`. `pat` can't fail:
/// names, `_`, `name : Set`, tuples and records of these.
#[derive(Debug, Clone, PartialEq)]
pub struct Let {
    pub mutable: bool,
    pub pat: Pattern,
    pub value: Expr,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SetExpr {
    pub kind: SetKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SetKind {
    /// A set name, including primitives (`real`, `int`, `bool`, ...).
    Named(SetName),
    /// `{ var in base : pred }`
    Predicate {
        var: Ident,
        base: Box<SetExpr>,
        pred: Box<Expr>,
    },
    /// `(A, B, ...)`
    Product(Vec<SetExpr>),
    /// `record { field: A, ... }`
    Record(Vec<(Ident, SetExpr)>),
    /// `A -> B`
    Function(Box<SetExpr>, Box<SetExpr>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ExprKind {
    Int(i64),
    Real(f64),
    Bool(bool),
    Str(String),
    Name(Ident),
    Unary(UnOp, Box<Expr>),
    Binary(BinOp, Box<Expr>, Box<Expr>),
    /// `a < b <= c`: two or more comparisons in one direction. Each operand is evaluated once.
    Chain(Box<Expr>, Vec<(BinOp, Expr)>),
    /// `expr in Set`
    In(Box<Expr>, SetExpr),
    /// `expr as Set`
    As(Box<Expr>, SetExpr),
    /// `f(arg)`. Functions take one argument: `f(a, b)` is `f((a, b))` and `f()` is `f(unit)`.
    Call(Box<Expr>, Box<Expr>),
    Field(Box<Expr>, Ident),
    Tuple(Vec<Expr>),
    /// `Name { field: expr, ... }`
    Record(SetName, Vec<(Ident, Expr)>),
    Block(Block),
    /// `if cond { then } [else <else>]`; `else if` nests another `If`.
    /// Without `else` the value is `unit`.
    If(Box<Expr>, Block, Option<Box<Expr>>),
    Match(Box<Expr>, Vec<Arm>),
    Lambda(Lambda),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnOp {
    Neg,
    Not,
    BitNot,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    Or,
    And,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    BitOr,
    BitXor,
    BitAnd,
    Shl,
    Shr,
    Add,
    Sub,
    Mul,
    Div,
    Rem,
}

/// `{ stmt ... [result] }`. Without a result the value is `unit`.
#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    pub stmts: Vec<Stmt>,
    pub result: Option<Box<Expr>>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Stmt {
    pub kind: StmtKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum StmtKind {
    /// `let` or `var`.
    Let(Let),
    /// `target = value`, or `target op= value` when `op` is set.
    /// `target` is a name followed by zero or more fields.
    Assign {
        target: Expr,
        op: Option<BinOp>,
        value: Expr,
    },
    While(Expr, Block),
    /// `for var in interval { body }`
    For(Ident, Interval, Block),
    Break,
    Continue,
    /// `expr;`, or an `if`/`match`/block without `;`.
    Expr(Expr),
}

/// `[lo, hi]`, `[lo, hi)`, `(lo, hi]` or `(lo, hi)`.
#[derive(Debug, Clone, PartialEq)]
pub struct Interval {
    pub lo: Box<Expr>,
    pub lo_closed: bool,
    pub hi: Box<Expr>,
    pub hi_closed: bool,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Arm {
    pub pat: Pattern,
    pub guard: Option<Expr>,
    pub body: Expr,
    pub span: Span,
}

/// `params |-> body`
#[derive(Debug, Clone, PartialEq)]
pub struct Lambda {
    pub params: Params,
    pub body: Box<Expr>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Params {
    /// `x` or `x : Set`
    Name(Ident, Option<SetExpr>),
    /// `(a, b, ...)`
    Tuple(Vec<Ident>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Pattern {
    pub kind: PatKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PatKind {
    Wildcard,
    /// Lowercase name: binds.
    Bind(Ident),
    /// Capitalized name: matches an enum value by equality.
    Constant(Ident),
    Int(i64),
    Real(f64),
    Bool(bool),
    Str(String),
    Tuple(Vec<Pattern>),
    /// `Name { field, field: pat, ... }`
    Record(SetName, Vec<(Ident, Option<Pattern>)>),
    /// `name : Set`; `name` may be `_`.
    Typed(Ident, SetExpr),
    Or(Vec<Pattern>),
}

impl UnOp {
    pub fn as_str(self) -> &'static str {
        match self {
            UnOp::Neg => "neg",
            UnOp::Not => "not",
            UnOp::BitNot => "~",
        }
    }
}

impl BinOp {
    pub fn as_str(self) -> &'static str {
        match self {
            BinOp::Or => "or",
            BinOp::And => "and",
            BinOp::Eq => "==",
            BinOp::Ne => "!=",
            BinOp::Lt => "<",
            BinOp::Le => "<=",
            BinOp::Gt => ">",
            BinOp::Ge => ">=",
            BinOp::BitOr => "|",
            BinOp::BitXor => "^",
            BinOp::BitAnd => "&",
            BinOp::Shl => "<<",
            BinOp::Shr => ">>",
            BinOp::Add => "+",
            BinOp::Sub => "-",
            BinOp::Mul => "*",
            BinOp::Div => "/",
            BinOp::Rem => "%",
        }
    }
}

// S-expression printer

impl fmt::Display for SetName {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match &self.module {
            Some(m) => write!(f, "{}.{}", m.name, self.name.name),
            None => write!(f, "{}", self.name.name),
        }
    }
}

fn spaced<T: fmt::Display>(items: &[T]) -> String {
    items.iter().map(|x| format!(" {x}")).collect()
}

impl fmt::Display for Program {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        for (i, item) in self.items.iter().enumerate() {
            if i > 0 {
                writeln!(f)?;
            }
            write!(f, "{item}")?;
        }
        Ok(())
    }
}

impl fmt::Display for Item {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Item::Set(s) => write!(f, "(set {} {})", s.name.name, s.set),
            Item::Def(d) => {
                write!(f, "(def {} {}", d.name.name, d.sig)?;
                if !d.where_sets.is_empty() {
                    write!(f, " (where")?;
                    for (n, s) in &d.where_sets {
                        write!(f, " ({} {s})", n.name)?;
                    }
                    write!(f, ")")?;
                }
                write!(f, " {})", d.body)
            }
            Item::Let(l) => write!(f, "{l}"),
            Item::Import(i) => {
                let path: Vec<&str> = i.path.iter().map(|p| p.name.as_str()).collect();
                write!(f, "(import {}", path.join("."))?;
                if let Some(names) = &i.names {
                    for n in names {
                        write!(f, " {}", n.name)?;
                    }
                }
                write!(f, ")")
            }
        }
    }
}

impl fmt::Display for Let {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let kw = if self.mutable { "var" } else { "let" };
        write!(f, "({kw} {} {})", self.pat, self.value)
    }
}

impl fmt::Display for SetExpr {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match &self.kind {
            SetKind::Named(n) => write!(f, "{n}"),
            SetKind::Predicate { var, base, pred } => {
                write!(f, "(pred {} {base} {pred})", var.name)
            }
            SetKind::Product(sets) => write!(f, "(product{})", spaced(sets)),
            SetKind::Record(fields) => {
                write!(f, "(record-set")?;
                for (n, s) in fields {
                    write!(f, " ({} {s})", n.name)?;
                }
                write!(f, ")")
            }
            SetKind::Function(a, b) => write!(f, "(-> {a} {b})"),
        }
    }
}

impl fmt::Display for Expr {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match &self.kind {
            ExprKind::Int(v) => write!(f, "{v}"),
            ExprKind::Real(v) => write!(f, "{v:?}"),
            ExprKind::Bool(v) => write!(f, "{v}"),
            ExprKind::Str(s) => write!(f, "{s:?}"),
            ExprKind::Name(id) => write!(f, "{}", id.name),
            ExprKind::Unary(op, e) => write!(f, "({} {e})", op.as_str()),
            ExprKind::Binary(op, l, r) => write!(f, "({} {l} {r})", op.as_str()),
            ExprKind::In(e, s) => write!(f, "(in {e} {s})"),
            ExprKind::As(e, s) => write!(f, "(as {e} {s})"),
            ExprKind::Chain(first, rest) => {
                write!(f, "(chain {first}")?;
                for (op, e) in rest {
                    write!(f, " {} {e}", op.as_str())?;
                }
                write!(f, ")")
            }
            ExprKind::Call(callee, arg) => write!(f, "(call {callee} {arg})"),
            ExprKind::Field(e, id) => write!(f, "(. {e} {})", id.name),
            ExprKind::Tuple(items) => write!(f, "(tuple{})", spaced(items)),
            ExprKind::Record(name, fields) => {
                write!(f, "(record {name}")?;
                for (n, e) in fields {
                    write!(f, " ({} {e})", n.name)?;
                }
                write!(f, ")")
            }
            ExprKind::Block(b) => write!(f, "{b}"),
            ExprKind::If(c, t, Some(e)) => write!(f, "(if {c} {t} {e})"),
            ExprKind::If(c, t, None) => write!(f, "(if {c} {t})"),
            ExprKind::Match(e, arms) => write!(f, "(match {e}{})", spaced(arms)),
            ExprKind::Lambda(l) => write!(f, "{l}"),
        }
    }
}

impl fmt::Display for Block {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "(block{}", spaced(&self.stmts))?;
        if let Some(r) = &self.result {
            write!(f, " {r}")?;
        }
        write!(f, ")")
    }
}

impl fmt::Display for Stmt {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match &self.kind {
            StmtKind::Let(l) => write!(f, "{l}"),
            StmtKind::Assign { target, op, value } => {
                let op = op.map_or("", BinOp::as_str);
                write!(f, "({op}= {target} {value})")
            }
            StmtKind::While(c, body) => write!(f, "(while {c} {body})"),
            StmtKind::For(var, range, body) => write!(f, "(for {} {range} {body})", var.name),
            StmtKind::Break => write!(f, "(break)"),
            StmtKind::Continue => write!(f, "(continue)"),
            StmtKind::Expr(e) => write!(f, "(do {e})"),
        }
    }
}

impl fmt::Display for Interval {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let open = if self.lo_closed { '[' } else { '(' };
        let close = if self.hi_closed { ']' } else { ')' };
        write!(f, "{open}{} {}{close}", self.lo, self.hi)
    }
}

impl fmt::Display for Arm {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match &self.guard {
            Some(g) => write!(f, "(arm {} (when {g}) {})", self.pat, self.body),
            None => write!(f, "(arm {} {})", self.pat, self.body),
        }
    }
}

impl fmt::Display for Lambda {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match &self.params {
            Params::Name(id, None) => write!(f, "(lambda {} {})", id.name, self.body),
            Params::Name(id, Some(ty)) => write!(f, "(lambda (: {} {ty}) {})", id.name, self.body),
            Params::Tuple(ids) => {
                let names: Vec<&str> = ids.iter().map(|i| i.name.as_str()).collect();
                write!(f, "(lambda ({}) {})", names.join(" "), self.body)
            }
        }
    }
}

impl fmt::Display for Pattern {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match &self.kind {
            PatKind::Wildcard => write!(f, "_"),
            PatKind::Bind(id) | PatKind::Constant(id) => write!(f, "{}", id.name),
            PatKind::Int(v) => write!(f, "{v}"),
            PatKind::Real(v) => write!(f, "{v:?}"),
            PatKind::Bool(v) => write!(f, "{v}"),
            PatKind::Str(s) => write!(f, "{s:?}"),
            PatKind::Tuple(ps) => write!(f, "(tuple{})", spaced(ps)),
            PatKind::Record(name, fields) => {
                write!(f, "(record {name}")?;
                for (n, p) in fields {
                    match p {
                        Some(p) => write!(f, " ({} {p})", n.name)?,
                        None => write!(f, " {}", n.name)?,
                    }
                }
                write!(f, ")")
            }
            PatKind::Typed(id, s) => write!(f, "(: {} {s})", id.name),
            PatKind::Or(ps) => write!(f, "(or{})", spaced(ps)),
        }
    }
}
