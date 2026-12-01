//! Tokens -> AST. Recursive descent, one function per precedence level
//! (table in docs/LANGUAGE.md, lowest first). Stops at the first error.

use crate::ast::*;
use crate::diag::{Diagnostic, Span};
use crate::lexer::{Tok, Token};

type PResult<T> = Result<T, Diagnostic>;

pub fn parse(tokens: Vec<Token>) -> PResult<Program> {
    Parser {
        toks: tokens,
        pos: 0,
        no_record: false,
    }
    .program()
}

struct Parser {
    toks: Vec<Token>,
    pos: usize,
    /// Set in `if`/`match` heads, where `Name {` starts the block, not a record literal.
    no_record: bool,
}

fn describe(t: &Tok) -> String {
    match t {
        Tok::Int(_) => "integer literal".into(),
        Tok::Real(_) => "real literal".into(),
        Tok::Str(_) => "string literal".into(),
        Tok::Ident(n) => format!("identifier `{n}`"),
        Tok::Eof => "end of file".into(),
        other => format!("`{}`", other.text()),
    }
}

fn binary(op: BinOp, l: Expr, r: Expr) -> Expr {
    let span = l.span.to(r.span);
    Expr {
        kind: ExprKind::Binary(op, Box::new(l), Box::new(r)),
        span,
    }
}

fn unary(op: UnOp, start: Span, e: Expr) -> Expr {
    let span = start.to(e.span);
    Expr {
        kind: ExprKind::Unary(op, Box::new(e)),
        span,
    }
}

fn cmp_op(t: &Tok) -> Option<BinOp> {
    Some(match t {
        Tok::EqEq => BinOp::Eq,
        Tok::NotEq => BinOp::Ne,
        Tok::Lt => BinOp::Lt,
        Tok::Le => BinOp::Le,
        Tok::Gt => BinOp::Gt,
        Tok::Ge => BinOp::Ge,
        _ => return None,
    })
}

fn assign_op(t: &Tok) -> Option<Option<BinOp>> {
    Some(match t {
        Tok::Eq => None,
        Tok::PlusEq => Some(BinOp::Add),
        Tok::MinusEq => Some(BinOp::Sub),
        Tok::StarEq => Some(BinOp::Mul),
        Tok::SlashEq => Some(BinOp::Div),
        Tok::PercentEq => Some(BinOp::Rem),
        _ => return None,
    })
}

/// Assignment targets are a name followed by fields: `x`, `p.x`, `a.b.c`.
fn check_place(e: &Expr) -> PResult<()> {
    match &e.kind {
        ExprKind::Name(_) => Ok(()),
        ExprKind::Field(inner, _) => check_place(inner),
        _ => Err(Diagnostic::new(
            e.span,
            "can only assign to a variable or a field of one",
        )),
    }
}

/// `let` patterns must always match; anything that can fail belongs in `match`.
fn check_irrefutable(p: &Pattern) -> PResult<()> {
    match &p.kind {
        PatKind::Wildcard | PatKind::Bind(_) | PatKind::Typed(..) => Ok(()),
        PatKind::Tuple(ps) => ps.iter().try_for_each(check_irrefutable),
        PatKind::Record(_, fields) => fields
            .iter()
            .filter_map(|(_, p)| p.as_ref())
            .try_for_each(check_irrefutable),
        _ => Err(Diagnostic::new(
            p.span,
            "this pattern can fail; a `let` pattern must always match (use `match`)",
        )),
    }
}

/// Which way a comparison goes, for chains.
fn direction(op: BinOp) -> u8 {
    match op {
        BinOp::Lt | BinOp::Le => 0,
        BinOp::Gt | BinOp::Ge => 1,
        _ => 2,
    }
}

/// Reinterprets the expression left of `|->` as lambda parameters.
fn to_params(e: Expr) -> PResult<Params> {
    let bad = |span| Diagnostic::new(span, "lambda parameters must be a name or a tuple of names");
    match e.kind {
        ExprKind::Name(id) => Ok(Params::Name(id, None)),
        ExprKind::Tuple(items) => items
            .into_iter()
            .map(|i| match i.kind {
                ExprKind::Name(id) => Ok(id),
                _ => Err(bad(i.span)),
            })
            .collect::<PResult<_>>()
            .map(Params::Tuple),
        _ => Err(bad(e.span)),
    }
}

impl Parser {
    // Token helpers

    fn peek(&self) -> &Tok {
        self.peek_at(0)
    }

    fn peek_at(&self, ahead: usize) -> &Tok {
        &self.toks[(self.pos + ahead).min(self.toks.len() - 1)].tok
    }

    fn span(&self) -> Span {
        self.toks[self.pos].span
    }

    /// Span from `start` to the end of the last consumed token.
    fn since(&self, start: Span) -> Span {
        Span::new(start.start, self.toks[self.pos.saturating_sub(1)].span.end)
    }

    fn bump(&mut self) -> Token {
        let t = self.toks[self.pos].clone();
        if self.pos < self.toks.len() - 1 {
            self.pos += 1;
        }
        t
    }

    fn at(&self, t: &Tok) -> bool {
        self.peek() == t
    }

    fn eat(&mut self, t: &Tok) -> bool {
        let found = self.at(t);
        if found {
            self.bump();
        }
        found
    }

    fn error<T>(&self, expected: &str) -> PResult<T> {
        Err(Diagnostic::new(
            self.span(),
            format!("expected {expected}, found {}", describe(self.peek())),
        ))
    }

    /// 2^63 without a `-` in front.
    fn error_at_int_min<T>(&self) -> PResult<T> {
        Err(Diagnostic::new(
            self.span(),
            "integer literal is out of range",
        ))
    }

    fn unsupported<T>(&self, what: &str) -> PResult<T> {
        Err(Diagnostic::new(
            self.span(),
            format!("{what} not supported yet"),
        ))
    }

    fn expect(&mut self, t: Tok) -> PResult<Span> {
        if self.at(&t) {
            Ok(self.bump().span)
        } else {
            self.error(&describe(&t))
        }
    }

    fn ident(&mut self) -> PResult<Ident> {
        match self.peek() {
            Tok::Ident(name) => {
                let name = name.clone();
                let span = self.bump().span;
                Ok(Ident { name, span })
            }
            _ => self.error("an identifier"),
        }
    }

    /// Items separated by commas (trailing comma allowed), then `close`.
    fn comma_list<T>(
        &mut self,
        close: Tok,
        mut item: impl FnMut(&mut Self) -> PResult<T>,
    ) -> PResult<Vec<T>> {
        let mut out = Vec::new();
        while !self.at(&close) {
            out.push(item(self)?);
            if !self.eat(&Tok::Comma) {
                break;
            }
        }
        self.expect(close)?;
        Ok(out)
    }

    fn with_records<T>(
        &mut self,
        allow: bool,
        f: impl FnOnce(&mut Self) -> PResult<T>,
    ) -> PResult<T> {
        let saved = std::mem::replace(&mut self.no_record, !allow);
        let result = f(self);
        self.no_record = saved;
        result
    }

    // Declarations

    fn program(&mut self) -> PResult<Program> {
        let mut items = Vec::new();
        while !self.at(&Tok::Eof) {
            items.push(match self.peek() {
                Tok::Set => Item::Set(self.set_decl()?),
                Tok::Def => Item::Def(self.def_decl()?),
                Tok::Let => {
                    let l = self.let_()?;
                    self.expect(Tok::Semi)?;
                    Item::Let(l)
                }
                Tok::Var => {
                    return Err(Diagnostic::new(
                        self.span(),
                        "`var` is only allowed inside a block; use `let` at the top level",
                    ));
                }
                Tok::LBracket => return self.unsupported("attributes are"),
                Tok::Import => Item::Import(self.import()?),
                _ => {
                    return self.error("`set`, `def`, `let` or `import` (statements go in `main`)");
                }
            });
        }
        Ok(Program { items })
    }

    /// `import a.b;` or `import a.b.{x, y};`
    fn import(&mut self) -> PResult<Import> {
        let start = self.expect(Tok::Import)?;
        let mut path = vec![self.ident()?];
        let mut names = None;
        while self.eat(&Tok::Dot) {
            if self.eat(&Tok::LBrace) {
                names = Some(self.comma_list(Tok::RBrace, Self::ident)?);
                break;
            }
            path.push(self.ident()?);
        }
        self.expect(Tok::Semi)?;
        Ok(Import {
            path,
            names,
            span: self.since(start),
        })
    }

    /// `Name` or `module.Name`, after the first identifier.
    fn set_name_after(&mut self, first: Ident) -> PResult<SetName> {
        if self.eat(&Tok::Dot) {
            Ok(SetName {
                module: Some(first),
                name: self.ident()?,
            })
        } else {
            Ok(SetName {
                module: None,
                name: first,
            })
        }
    }

    /// `module.Name {` starts a qualified record literal or pattern.
    fn at_qualified_record(&self) -> bool {
        self.at(&Tok::Dot)
            && matches!(self.peek_at(1), Tok::Ident(_))
            && *self.peek_at(2) == Tok::LBrace
    }

    fn set_decl(&mut self) -> PResult<SetDecl> {
        let start = self.expect(Tok::Set)?;
        let name = self.ident()?;
        if self.at(&Tok::Lt) {
            return self.unsupported("parameterized sets are");
        }
        self.expect(Tok::ColonEq)?;
        let set = self.set_expr()?;
        Ok(SetDecl {
            name,
            set,
            span: self.since(start),
        })
    }

    fn def_decl(&mut self) -> PResult<DefDecl> {
        let start = self.expect(Tok::Def)?;
        let name = self.ident()?;
        if self.at(&Tok::Lt) {
            return self.unsupported("generic functions are");
        }
        self.expect(Tok::Colon)?;
        let sig = self.set_expr()?;
        if !matches!(sig.kind, SetKind::Function(..)) {
            return Err(Diagnostic::new(
                sig.span,
                "a `def` signature must be a function type `A -> B`",
            ));
        }
        let mut where_sets = Vec::new();
        if self.eat(&Tok::Where) {
            loop {
                let n = self.ident()?;
                self.expect(Tok::ColonEq)?;
                where_sets.push((n, self.set_expr()?));
                if !self.eat(&Tok::Comma) || self.at(&Tok::LBrace) {
                    break;
                }
            }
        }
        self.expect(Tok::LBrace)?;
        let body = self.with_records(true, Self::expr)?;
        let span = body.span;
        let ExprKind::Lambda(body) = body.kind else {
            return Err(Diagnostic::new(
                span,
                "a function body must be `params |-> expr`",
            ));
        };
        self.expect(Tok::RBrace)?;
        Ok(DefDecl {
            name,
            sig,
            where_sets,
            body,
            span: self.since(start),
        })
    }

    /// `let` or `var` binding, without the `;`.
    fn let_(&mut self) -> PResult<Let> {
        let Token { tok, span: start } = self.bump();
        debug_assert!(matches!(tok, Tok::Let | Tok::Var));
        let pat = self.pattern()?;
        check_irrefutable(&pat)?;
        self.expect(Tok::Eq)?;
        let value = self.expr()?;
        Ok(Let {
            mutable: tok == Tok::Var,
            pat,
            value,
            span: self.since(start),
        })
    }

    // Sets

    /// `atom [-> set]`, right-associative.
    fn set_expr(&mut self) -> PResult<SetExpr> {
        let lhs = self.set_atom()?;
        if !self.eat(&Tok::Arrow) {
            return Ok(lhs);
        }
        let rhs = self.set_expr()?;
        let span = lhs.span.to(rhs.span);
        Ok(SetExpr {
            kind: SetKind::Function(Box::new(lhs), Box::new(rhs)),
            span,
        })
    }

    fn set_atom(&mut self) -> PResult<SetExpr> {
        let start = self.span();
        let kind = match self.peek() {
            Tok::Ident(_) => {
                let id = self.ident()?;
                let name = self.set_name_after(id)?;
                if self.at(&Tok::Lt) || self.at(&Tok::LParen) {
                    return self.unsupported("set parameters and set operations are");
                }
                SetKind::Named(name)
            }
            Tok::LParen => {
                self.bump();
                let mut sets = self.comma_list(Tok::RParen, Self::set_expr)?;
                match sets.len() {
                    0 => {
                        return Err(Diagnostic::new(
                            self.since(start),
                            "empty product; use `Unit`",
                        ));
                    }
                    1 => return Ok(sets.pop().unwrap()),
                    _ => SetKind::Product(sets),
                }
            }
            Tok::LBrace => {
                self.bump();
                if !matches!((self.peek(), self.peek_at(1)), (Tok::Ident(_), Tok::In)) {
                    return self.unsupported("enumerated sets are");
                }
                let var = self.ident()?;
                self.bump();
                let base = self.set_expr()?;
                self.expect(Tok::Colon)?;
                let pred = self.with_records(true, Self::expr)?;
                self.expect(Tok::RBrace)?;
                SetKind::Predicate {
                    var,
                    base: Box::new(base),
                    pred: Box::new(pred),
                }
            }
            Tok::Record => {
                self.bump();
                self.expect(Tok::LBrace)?;
                SetKind::Record(self.comma_list(Tok::RBrace, |p| {
                    let n = p.ident()?;
                    p.expect(Tok::Colon)?;
                    Ok((n, p.set_expr()?))
                })?)
            }
            _ => return self.error("a set"),
        };
        Ok(SetExpr {
            kind,
            span: self.since(start),
        })
    }

    // Expressions, lowest precedence first

    /// Lambdas (`|->`, lowest) or an `or`-level expression.
    fn expr(&mut self) -> PResult<Expr> {
        // `x : Set |-> body`
        if matches!((self.peek(), self.peek_at(1)), (Tok::Ident(_), Tok::Colon)) {
            let name = self.ident()?;
            self.bump();
            let ty = self.set_expr()?;
            self.expect(Tok::MapsTo)?;
            let start = name.span;
            return self.lambda_body(start, Params::Name(name, Some(ty)));
        }
        let lhs = self.or()?;
        if !self.eat(&Tok::MapsTo) {
            return Ok(lhs);
        }
        let start = lhs.span;
        self.lambda_body(start, to_params(lhs)?)
    }

    fn lambda_body(&mut self, start: Span, params: Params) -> PResult<Expr> {
        let body = self.expr()?;
        let span = start.to(body.span);
        Ok(Expr {
            kind: ExprKind::Lambda(Lambda {
                params,
                body: Box::new(body),
                span,
            }),
            span,
        })
    }

    /// Left-associative binary level.
    fn left_assoc(
        &mut self,
        next: fn(&mut Self) -> PResult<Expr>,
        ops: &[(Tok, BinOp)],
    ) -> PResult<Expr> {
        let mut lhs = next(self)?;
        while let Some((_, op)) = ops.iter().find(|(t, _)| self.at(t)) {
            self.bump();
            let rhs = next(self)?;
            lhs = binary(*op, lhs, rhs);
        }
        Ok(lhs)
    }

    fn or(&mut self) -> PResult<Expr> {
        self.left_assoc(Self::and, &[(Tok::Or, BinOp::Or)])
    }

    fn and(&mut self) -> PResult<Expr> {
        self.left_assoc(Self::not, &[(Tok::And, BinOp::And)])
    }

    fn not(&mut self) -> PResult<Expr> {
        if !self.at(&Tok::Not) {
            return self.cmp();
        }
        let start = self.bump().span;
        let e = self.not()?;
        Ok(unary(UnOp::Not, start, e))
    }

    /// Comparisons chain one way: `a < b <= c`, `a > b >= c`, `a == b == c`.
    fn cmp(&mut self) -> PResult<Expr> {
        let first = self.in_()?;
        let mut rest = Vec::new();
        let mut first_op = None;
        while let Some(op) = cmp_op(self.peek()) {
            let op_span = self.bump().span;
            if let Some(prev) = first_op {
                if op == BinOp::Ne || prev == BinOp::Ne {
                    return Err(Diagnostic::new(
                        op_span,
                        "`!=` cannot be chained; combine the comparisons with `and`",
                    ));
                }
                if direction(op) != direction(prev) {
                    return Err(Diagnostic::new(
                        op_span,
                        "a comparison chain must go one way (`<`/`<=`, `>`/`>=` or `==`); \
                         combine the comparisons with `and`",
                    ));
                }
            }
            first_op.get_or_insert(op);
            rest.push((op, self.in_()?));
        }
        Ok(match rest.len() {
            0 => first,
            1 => {
                let (op, rhs) = rest.pop().unwrap();
                binary(op, first, rhs)
            }
            _ => {
                let span = first.span.to(rest.last().unwrap().1.span);
                Expr {
                    kind: ExprKind::Chain(Box::new(first), rest),
                    span,
                }
            }
        })
    }

    /// `expr in Set`
    /// `expr in Set` and `expr as Set`: membership applies to the whole
    /// term, so `n - 1 as Nat` is `(n - 1) as Nat`.
    fn in_(&mut self) -> PResult<Expr> {
        let mut e = self.bitor()?;
        loop {
            if self.eat(&Tok::In) {
                let set = self.set_expr()?;
                let span = e.span.to(set.span);
                e = Expr {
                    kind: ExprKind::In(Box::new(e), set),
                    span,
                };
            } else if self.eat(&Tok::As) {
                let set = self.set_expr()?;
                let span = e.span.to(set.span);
                e = Expr {
                    kind: ExprKind::As(Box::new(e), set),
                    span,
                };
            } else if self.at(&Tok::Subset) {
                return self.unsupported("`subset of` is");
            } else {
                return Ok(e);
            }
        }
    }

    fn bitor(&mut self) -> PResult<Expr> {
        self.left_assoc(Self::bitxor, &[(Tok::Pipe, BinOp::BitOr)])
    }

    fn bitxor(&mut self) -> PResult<Expr> {
        self.left_assoc(Self::bitand, &[(Tok::Caret, BinOp::BitXor)])
    }

    fn bitand(&mut self) -> PResult<Expr> {
        self.left_assoc(Self::shl, &[(Tok::Amp, BinOp::BitAnd)])
    }

    fn shl(&mut self) -> PResult<Expr> {
        self.left_assoc(Self::shr, &[(Tok::Shl, BinOp::Shl)])
    }

    /// `>>` is two `>` tokens with no space between them.
    fn shr(&mut self) -> PResult<Expr> {
        let mut lhs = self.add()?;
        while self.at(&Tok::Gt)
            && self.peek_at(1) == &Tok::Gt
            && self.toks[self.pos].span.end == self.toks[self.pos + 1].span.start
        {
            self.bump();
            self.bump();
            let rhs = self.add()?;
            lhs = binary(BinOp::Shr, lhs, rhs);
        }
        Ok(lhs)
    }

    fn add(&mut self) -> PResult<Expr> {
        self.left_assoc(
            Self::mul,
            &[(Tok::Plus, BinOp::Add), (Tok::Minus, BinOp::Sub)],
        )
    }

    fn mul(&mut self) -> PResult<Expr> {
        self.left_assoc(
            Self::unary,
            &[
                (Tok::Star, BinOp::Mul),
                (Tok::Slash, BinOp::Div),
                (Tok::Percent, BinOp::Rem),
            ],
        )
    }

    /// Prefix `-` and `~`.
    fn unary(&mut self) -> PResult<Expr> {
        let op = match self.peek() {
            Tok::Minus => UnOp::Neg,
            Tok::Tilde => UnOp::BitNot,
            _ => return self.postfix(),
        };
        let start = self.bump().span;
        // `-9223372036854775808` is the one literal that only exists negated.
        if op == UnOp::Neg && *self.peek() == Tok::Int(i64::MIN) {
            let lit = Expr {
                kind: ExprKind::Int(i64::MIN),
                span: start.to(self.bump().span),
            };
            return self.postfix_tail(lit);
        }
        let e = self.unary()?;
        Ok(unary(op, start, e))
    }

    /// Calls `f(arg)` and field reads `e.field`. `f(a, b)` passes the tuple `(a, b)`.
    fn postfix(&mut self) -> PResult<Expr> {
        let e = self.primary()?;
        self.postfix_tail(e)
    }

    fn postfix_tail(&mut self, mut e: Expr) -> PResult<Expr> {
        loop {
            if self.at(&Tok::LParen) {
                let open = self.bump().span;
                let mut args =
                    self.with_records(true, |p| p.comma_list(Tok::RParen, Self::expr))?;
                let parens = self.since(open);
                let arg = match args.len() {
                    0 => Expr {
                        kind: ExprKind::Name(Ident {
                            name: "unit".into(),
                            span: parens,
                        }),
                        span: parens,
                    },
                    1 => args.pop().unwrap(),
                    _ => Expr {
                        kind: ExprKind::Tuple(args),
                        span: parens,
                    },
                };
                let span = self.since(e.span);
                e = Expr {
                    kind: ExprKind::Call(Box::new(e), Box::new(arg)),
                    span,
                };
            } else if self.eat(&Tok::Dot) {
                let field = self.ident()?;
                let span = e.span.to(field.span);
                e = Expr {
                    kind: ExprKind::Field(Box::new(e), field),
                    span,
                };
            } else {
                return Ok(e);
            }
        }
    }

    fn primary(&mut self) -> PResult<Expr> {
        let start = self.span();
        let kind = match self.peek().clone() {
            Tok::Int(i64::MIN) => return self.error_at_int_min(),
            Tok::Int(v) => {
                self.bump();
                ExprKind::Int(v)
            }
            Tok::Real(v) => {
                self.bump();
                ExprKind::Real(v)
            }
            Tok::Str(s) => {
                self.bump();
                ExprKind::Str(s)
            }
            Tok::True | Tok::False => ExprKind::Bool(self.bump().tok == Tok::True),
            Tok::Ident(_) => {
                let id = self.ident()?;
                let qualified = !self.no_record && self.at_qualified_record();
                if !qualified && (self.no_record || !self.at(&Tok::LBrace)) {
                    ExprKind::Name(id)
                } else {
                    let name = self.set_name_after(id)?;
                    self.bump();
                    let fields = self.with_records(true, |p| {
                        p.comma_list(Tok::RBrace, |p| {
                            let n = p.ident()?;
                            p.expect(Tok::Colon)?;
                            Ok((n, p.expr()?))
                        })
                    })?;
                    ExprKind::Record(name, fields)
                }
            }
            Tok::LParen => {
                self.bump();
                let mut items =
                    self.with_records(true, |p| p.comma_list(Tok::RParen, Self::expr))?;
                match items.len() {
                    0 => {
                        return Err(Diagnostic::new(
                            self.since(start),
                            "empty tuple; the unit value is spelled `unit`",
                        ));
                    }
                    1 => return Ok(items.pop().unwrap()),
                    _ => ExprKind::Tuple(items),
                }
            }
            Tok::LBrace => ExprKind::Block(self.block()?),
            Tok::If => return self.if_(),
            Tok::Match => return self.match_(),
            Tok::LBracket => return self.unsupported("list literals are"),
            Tok::Validate => return self.unsupported("`validate` is"),
            _ => return self.error("an expression"),
        };
        Ok(Expr {
            kind,
            span: self.since(start),
        })
    }

    /// `{ stmt ... [result] }`
    fn block(&mut self) -> PResult<Block> {
        let start = self.expect(Tok::LBrace)?;
        self.with_records(true, |p| {
            let mut stmts = Vec::new();
            let result = loop {
                if p.eat(&Tok::RBrace) {
                    break None;
                }
                let s_start = p.span();
                let kind = match p.peek() {
                    Tok::Let | Tok::Var => {
                        let l = p.let_()?;
                        p.expect(Tok::Semi)?;
                        StmtKind::Let(l)
                    }
                    Tok::While => p.while_()?,
                    Tok::For => p.for_()?,
                    Tok::Break | Tok::Continue => {
                        let kind = if p.bump().tok == Tok::Break {
                            StmtKind::Break
                        } else {
                            StmtKind::Continue
                        };
                        p.expect(Tok::Semi)?;
                        kind
                    }
                    // Block-like expressions end the statement, as in Rust.
                    Tok::If | Tok::Match | Tok::LBrace => {
                        let e = p.primary()?;
                        if p.eat(&Tok::RBrace) {
                            break Some(Box::new(e));
                        }
                        p.eat(&Tok::Semi);
                        StmtKind::Expr(e)
                    }
                    _ => {
                        let e = p.expr()?;
                        if let Some(op) = assign_op(p.peek()) {
                            p.bump();
                            check_place(&e)?;
                            let value = p.expr()?;
                            p.expect(Tok::Semi)?;
                            StmtKind::Assign {
                                target: e,
                                op,
                                value,
                            }
                        } else if p.eat(&Tok::Semi) {
                            StmtKind::Expr(e)
                        } else if p.eat(&Tok::RBrace) {
                            break Some(Box::new(e));
                        } else {
                            return p.error("`;` or `}`");
                        }
                    }
                };
                stmts.push(Stmt {
                    kind,
                    span: p.since(s_start),
                });
            };
            Ok(Block {
                stmts,
                result,
                span: p.since(start),
            })
        })
    }

    fn while_(&mut self) -> PResult<StmtKind> {
        self.expect(Tok::While)?;
        let cond = self.with_records(false, Self::expr)?;
        Ok(StmtKind::While(cond, self.block()?))
    }

    /// `for i in [a, b) { ... }`
    fn for_(&mut self) -> PResult<StmtKind> {
        self.expect(Tok::For)?;
        let var = self.ident()?;
        self.expect(Tok::In)?;
        let start = self.span();
        let lo_closed = match self.peek() {
            Tok::LBracket => true,
            Tok::LParen => false,
            _ => return self.error("an interval such as `[0, n)`"),
        };
        self.bump();
        let (lo, hi) = self.with_records(true, |p| {
            let lo = p.expr()?;
            p.expect(Tok::Comma)?;
            Ok((lo, p.expr()?))
        })?;
        let hi_closed = match self.peek() {
            Tok::RBracket => true,
            Tok::RParen => false,
            _ => return self.error("`]` or `)`"),
        };
        self.bump();
        let range = Interval {
            lo: Box::new(lo),
            lo_closed,
            hi: Box::new(hi),
            hi_closed,
            span: self.since(start),
        };
        Ok(StmtKind::For(var, range, self.block()?))
    }

    fn if_(&mut self) -> PResult<Expr> {
        let start = self.expect(Tok::If)?;
        let cond = self.with_records(false, Self::expr)?;
        let then = self.block()?;
        let else_ = if !self.eat(&Tok::Else) {
            None
        } else if self.at(&Tok::If) {
            Some(Box::new(self.if_()?))
        } else {
            let b = self.block()?;
            let span = b.span;
            Some(Box::new(Expr {
                kind: ExprKind::Block(b),
                span,
            }))
        };
        Ok(Expr {
            kind: ExprKind::If(Box::new(cond), then, else_),
            span: self.since(start),
        })
    }

    fn match_(&mut self) -> PResult<Expr> {
        let start = self.expect(Tok::Match)?;
        let scrutinee = self.with_records(false, Self::expr)?;
        self.expect(Tok::LBrace)?;
        let arms = self.with_records(true, |p| p.comma_list(Tok::RBrace, Self::arm))?;
        Ok(Expr {
            kind: ExprKind::Match(Box::new(scrutinee), arms),
            span: self.since(start),
        })
    }

    fn arm(&mut self) -> PResult<Arm> {
        let pat = self.pattern()?;
        let guard = if self.eat(&Tok::When) {
            Some(self.expr()?)
        } else {
            None
        };
        self.expect(Tok::FatArrow)?;
        let body = self.expr()?;
        let span = pat.span.to(body.span);
        Ok(Arm {
            pat,
            guard,
            body,
            span,
        })
    }

    // Patterns

    fn pattern(&mut self) -> PResult<Pattern> {
        let first = self.pattern_atom()?;
        if !self.at(&Tok::Or) {
            return Ok(first);
        }
        let mut alts = vec![first];
        while self.eat(&Tok::Or) {
            alts.push(self.pattern_atom()?);
        }
        let span = alts[0].span.to(alts[alts.len() - 1].span);
        Ok(Pattern {
            kind: PatKind::Or(alts),
            span,
        })
    }

    fn pattern_atom(&mut self) -> PResult<Pattern> {
        let start = self.span();
        let kind = match self.peek().clone() {
            Tok::Int(i64::MIN) => return self.error_at_int_min(),
            Tok::Int(v) => {
                self.bump();
                PatKind::Int(v)
            }
            Tok::Real(v) => {
                self.bump();
                PatKind::Real(v)
            }
            Tok::Str(s) => {
                self.bump();
                PatKind::Str(s)
            }
            Tok::True | Tok::False => PatKind::Bool(self.bump().tok == Tok::True),
            Tok::Minus => {
                self.bump();
                match *self.peek() {
                    Tok::Int(v) => {
                        self.bump();
                        PatKind::Int(v.wrapping_neg())
                    }
                    Tok::Real(v) => {
                        self.bump();
                        PatKind::Real(-v)
                    }
                    _ => return self.error("a number after `-`"),
                }
            }
            Tok::LParen => {
                self.bump();
                let mut ps = self.comma_list(Tok::RParen, Self::pattern)?;
                match ps.len() {
                    0 => return Err(Diagnostic::new(self.since(start), "empty tuple pattern")),
                    1 => return Ok(ps.pop().unwrap()),
                    _ => PatKind::Tuple(ps),
                }
            }
            Tok::Ident(name) => {
                let id = self.ident()?;
                if self.at(&Tok::LBrace) || self.at_qualified_record() {
                    let set = self.set_name_after(id)?;
                    self.expect(Tok::LBrace)?;
                    PatKind::Record(
                        set,
                        self.comma_list(Tok::RBrace, |p| {
                            let n = p.ident()?;
                            let pat = if p.eat(&Tok::Colon) {
                                Some(p.pattern()?)
                            } else {
                                None
                            };
                            Ok((n, pat))
                        })?,
                    )
                } else if self.eat(&Tok::Colon) {
                    PatKind::Typed(id, self.set_expr()?)
                } else if name == "_" {
                    PatKind::Wildcard
                } else if name.starts_with(|c: char| c.is_ascii_uppercase()) {
                    PatKind::Constant(id)
                } else {
                    PatKind::Bind(id)
                }
            }
            _ => return self.error("a pattern"),
        };
        Ok(Pattern {
            kind,
            span: self.since(start),
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::parse_source;

    fn ast(src: &str) -> String {
        match parse_source(src) {
            Ok(p) => p.to_string(),
            Err(d) => panic!("{}", d.render("test", src)),
        }
    }

    /// AST of `let it = <src>;`, without the `let` wrapper.
    fn expr(src: &str) -> String {
        let s = ast(&format!("let it = {src};"));
        s["(let it ".len()..s.len() - 1].to_string()
    }

    fn err(src: &str) -> String {
        parse_source(src).unwrap_err().message
    }

    #[test]
    fn arithmetic_precedence() {
        assert_eq!(expr("1 + 2 * 3 - 4"), "(- (+ 1 (* 2 3)) 4)");
        assert_eq!(expr("(1 + 2) * 3"), "(* (+ 1 2) 3)");
        assert_eq!(expr("-x * y"), "(* (neg x) y)");
        // `as` applies to the whole term, like `in`.
        assert_eq!(expr("-1.0 as Pos"), "(as (neg 1.0) Pos)");
        assert_eq!(expr("~n as Nat"), "(as (~ n) Nat)");
        assert_eq!(expr("n - 1 as Nat"), "(as (- n 1) Nat)");
        assert_eq!(expr("a * b as real"), "(as (* a b) real)");
        assert_eq!(expr("x * (n as real)"), "(* x (as n real))");
        assert_eq!(expr("n as real == y"), "(== (as n real) y)");
        assert_eq!(expr("x as Pos in Small"), "(in (as x Pos) Small)");
        assert_eq!(expr("a / b / c"), "(/ (/ a b) c)");
        assert_eq!(expr("a + b % c * d"), "(+ a (* (% b c) d))");
        assert_eq!(expr("i % 2 == 0"), "(== (% i 2) 0)");
    }

    #[test]
    fn logic_comparison_and_set_precedence() {
        assert_eq!(expr("a or b and c"), "(or a (and b c))");
        assert_eq!(expr("not a == b"), "(not (== a b))");
        assert_eq!(expr("x in Pos == true"), "(== (in x Pos) true)");
        assert_eq!(expr("a + b in Pos"), "(in (+ a b) Pos)");
        assert_eq!(expr("a < b and b <= c"), "(and (< a b) (<= b c))");
    }

    #[test]
    fn negation_binds_tighter_than_cast() {
        assert_eq!(expr("-x as Pos"), "(as (neg x) Pos)");
        assert_eq!(expr("~x as T"), "(as (~ x) T)");
        assert_eq!(expr("f(x) as real"), "(as (call f x) real)");
    }

    #[test]
    fn bitwise_and_shifts() {
        assert_eq!(expr("a | b ^ c & d"), "(| a (^ b (& c d)))");
        assert_eq!(expr("a << b >> c"), "(<< a (>> b c))");
        assert_eq!(expr("a > b"), "(> a b)");
        assert_eq!(
            err("let it = a > > b;"),
            "expected an expression, found `>`"
        );
    }

    #[test]
    fn comparison_chains() {
        assert_eq!(expr("a < b"), "(< a b)");
        assert_eq!(expr("0.0 <= x < 1.0"), "(chain 0.0 <= x < 1.0)");
        assert_eq!(expr("a > b >= c > d"), "(chain a > b >= c > d)");
        assert_eq!(expr("a == b == c"), "(chain a == b == c)");
        assert_eq!(
            expr("0 < x + 1 < 2 and y"),
            "(and (chain 0 < (+ x 1) < 2) y)"
        );
        assert!(err("let it = a < b > c;").starts_with("a comparison chain must go one way"));
        assert!(err("let it = a == b < c;").starts_with("a comparison chain must go one way"));
        assert!(err("let it = a != b != c;").starts_with("`!=` cannot be chained"));
        assert!(err("let it = a < b != c;").starts_with("`!=` cannot be chained"));
    }

    #[test]
    fn postfix_calls_and_fields() {
        assert_eq!(expr("ord.less(3, 5)"), "(call (. ord less) (tuple 3 5))");
        assert_eq!(expr("f(a)(b).c"), "(. (call (call f a) b) c)");
        assert_eq!(expr("f()"), "(call f unit)");
        assert_eq!(expr("f((a, b))"), expr("f(a, b)"));
        assert_eq!(expr("p.x * p.x"), "(* (. p x) (. p x))");
    }

    #[test]
    fn literals_tuples_records() {
        assert_eq!(expr("(1, 2.5, \"s\", true)"), "(tuple 1 2.5 \"s\" true)");
        assert_eq!(
            expr("Point { x: 1.0, y: 2.0 }"),
            "(record Point (x 1.0) (y 2.0))"
        );
        assert_eq!(
            err("let it = ();"),
            "empty tuple; the unit value is spelled `unit`"
        );
    }

    #[test]
    fn lambdas() {
        assert_eq!(expr("x |-> x + 1"), "(lambda x (+ x 1))");
        assert_eq!(expr("(a, b) |-> a + b"), "(lambda (a b) (+ a b))");
        assert_eq!(expr("x |-> y |-> x + y"), "(lambda x (lambda y (+ x y)))");
        assert_eq!(expr("x : real |-> x"), "(lambda (: x real) x)");
        assert!(err("let it = (a, 1) |-> a;").starts_with("lambda parameters must be"));
    }

    #[test]
    fn blocks() {
        assert_eq!(
            expr("{ let x = 1; let y : int = x; x + y }"),
            "(block (let x 1) (let (: y int) x) (+ x y))"
        );
        assert_eq!(expr("{ let x = 1; }"), "(block (let x 1))");
        assert_eq!(expr("{ f(x); y }"), "(block (do (call f x)) y)");
        assert_eq!(expr("{}"), "(block)");
        assert_eq!(
            err("let it = { a b };"),
            "expected `;` or `}`, found identifier `b`"
        );
    }

    #[test]
    fn smallest_integer_literal() {
        assert_eq!(expr("-9223372036854775808"), "-9223372036854775808");
        assert_eq!(
            expr("-9223372036854775808 as real"),
            "(as -9223372036854775808 real)"
        );
        assert_eq!(expr("-9223372036854775807"), "(neg 9223372036854775807)");
        assert_eq!(
            err("let it = 9223372036854775808;"),
            "integer literal is out of range"
        );
        assert_eq!(
            expr("match n { -9223372036854775808 => 1, _ => 0 }"),
            "(match n (arm -9223372036854775808 1) (arm _ 0))"
        );
    }

    #[test]
    fn imports_and_qualified_names() {
        assert_eq!(
            ast("import stats; import finance.options.{bs_call, Market};"),
            "(import stats)\n(import finance.options bs_call Market)"
        );
        assert_eq!(
            ast("def f : geo.Point -> stats.Prob { p |-> geo.Point { x: p.x, y: 0.0 } }"),
            "(def f (-> geo.Point stats.Prob) (lambda p (record geo.Point (x (. p x)) (y 0.0))))"
        );
        // A qualified value is a field read; the checker resolves the module.
        assert_eq!(expr("stats.ncdf(x)"), "(call (. stats ncdf) x)");
        assert_eq!(
            expr("match p { geo.Point { x, y } => x }"),
            "(match p (arm (record geo.Point x y) x))"
        );
        // In an `if` head, `a.b {` is a field read followed by the block.
        assert_eq!(
            expr("if p.ok { 1 } else { 2 }"),
            "(if (. p ok) (block 1) (block 2))"
        );
        assert_eq!(err("import stats"), "expected `;`, found end of file");
        assert_eq!(
            err("print(x);"),
            "expected `set`, `def`, `let` or `import` (statements go in `main`), found identifier `print`"
        );
    }

    #[test]
    fn destructuring_let() {
        assert_eq!(
            expr("{ let (y, dy) = g(x); y }"),
            "(block (let (tuple y dy) (call g x)) y)"
        );
        assert_eq!(
            expr("{ let (y : Pos, (_, gy)) = h(p); gy }"),
            "(block (let (tuple (: y Pos) (tuple _ gy)) (call h p)) gy)"
        );
        assert_eq!(
            expr("{ var Point { x, y: py } = p; x }"),
            "(block (var (record Point x (y py)) p) x)"
        );
        for bad in ["(a, 0)", "Red", "1 or 2", "Point { x: 0.0 }"] {
            assert_eq!(
                err(&format!("let {bad} = e;")),
                "this pattern can fail; a `let` pattern must always match (use `match`)"
            );
        }
    }

    #[test]
    fn var_and_assignment() {
        assert_eq!(
            expr("{ var x : real = 1.0; x = x * 2.0; x }"),
            "(block (var (: x real) 1.0) (= x (* x 2.0)) x)"
        );
        assert_eq!(
            expr("{ p.x += 1.0; a.b.c -= 2; x *= 3; x /= 4; x %= 5; }"),
            "(block (+= (. p x) 1.0) (-= (. (. a b) c) 2) (*= x 3) (/= x 4) (%= x 5))"
        );
        assert_eq!(
            err("let it = { f(x) = 1; };"),
            "can only assign to a variable or a field of one"
        );
        assert_eq!(err("let it = { x = 1 };"), "expected `;`, found `}`");
        // Assignment is a statement, not an expression.
        assert_eq!(err("let it = f(x = 1);"), "expected `)`, found `=`");
        assert_eq!(err("let it = { a = b = 0; };"), "expected `;`, found `=`");
        assert_eq!(
            err("var x = 1;"),
            "`var` is only allowed inside a block; use `let` at the top level"
        );
    }

    #[test]
    fn loops() {
        assert_eq!(
            expr("{ while x > 0 { x -= 1; } x }"),
            "(block (while (> x 0) (block (-= x 1))) x)"
        );
        assert_eq!(
            expr("{ for i in [0, n) { s += i; } }"),
            "(block (for i [0 n) (block (+= s i))))"
        );
        assert_eq!(
            expr("{ for _ in (a, b + 1] { break; } }"),
            "(block (for _ (a (+ b 1)] (block (break))))"
        );
        assert_eq!(
            expr("{ for i in (0, 10) { continue; } for j in [1, 2] {} }"),
            "(block (for i (0 10) (block (continue))) (for j [1 2] (block)))"
        );
        // `p {` starts the loop body, not a record literal.
        assert_eq!(expr("{ while p { } }"), "(block (while p (block)))");
        assert_eq!(
            err("let it = { for i in xs { } };"),
            "expected an interval such as `[0, n)`, found identifier `xs`"
        );
        assert_eq!(
            err("let it = { for i in [0, n} };"),
            "expected `]` or `)`, found `}`"
        );
        assert_eq!(err("let it = { break };"), "expected `;`, found `}`");
    }

    #[test]
    fn block_like_statements() {
        assert_eq!(
            expr("{ if a { x = 1; } y }"),
            "(block (do (if a (block (= x 1)))) y)"
        );
        assert_eq!(
            expr("{ if a { 1 } else { 2 } }"),
            "(block (if a (block 1) (block 2)))"
        );
        assert_eq!(
            expr("{ match a { _ => 1 }; { 2 } }"),
            "(block (do (match a (arm _ 1))) (block 2))"
        );
        // The `if` ends the statement; `(a, b)` is not a call on it.
        assert_eq!(
            expr("{ if c { } (a, b) }"),
            "(block (do (if c (block))) (tuple a b))"
        );
        // Not at the start of a statement, `if` is an ordinary expression.
        assert_eq!(
            expr("{ 1 + if a { 2 } else { 3 } }"),
            "(block (+ 1 (if a (block 2) (block 3))))"
        );
    }

    #[test]
    fn if_else_chain() {
        assert_eq!(
            expr("if a { x } else if b { y } else { z }"),
            "(if a (block x) (if b (block y) (block z)))"
        );
        assert_eq!(expr("if a { x = 1; }"), "(if a (block (= x 1)))");
    }

    #[test]
    fn record_literal_not_allowed_in_if_head() {
        // `p {` starts the then-block, not a record literal.
        assert_eq!(expr("if p { 1 } else { 2 }"), "(if p (block 1) (block 2))");
        assert_eq!(
            expr("if (q == Point { x: 1.0 }) { 1 } else { 2 }"),
            "(if (== q (record Point (x 1.0))) (block 1) (block 2))"
        );
    }

    #[test]
    fn match_patterns() {
        assert_eq!(
            expr("match p { Point { x: 0.0, y } => y, Point { x, y } => x, }"),
            "(match p (arm (record Point (x 0.0) y) y) (arm (record Point x y) x))"
        );
        assert_eq!(
            expr("match r { n : int => 1, _ : Unit => 2 }"),
            "(match r (arm (: n int) 1) (arm (: _ Unit) 2))"
        );
        assert_eq!(
            expr("match t { (First, n) when n > 0 => n, 1 or 2 or -3 => 0, _ => 1 }"),
            "(match t (arm (tuple First n) (when (> n 0)) n) (arm (or 1 2 -3) 0) (arm _ 1))"
        );
    }

    #[test]
    fn set_declarations() {
        assert_eq!(
            ast("set Pos := { x in real : x > 0.0 }"),
            "(set Pos (pred x real (> x 0.0)))"
        );
        assert_eq!(ast("set P := (real, int)"), "(set P (product real int))");
        assert_eq!(
            ast("set Point := record { x: real, y: real, }"),
            "(set Point (record-set (x real) (y real)))"
        );
        assert_eq!(ast("set F := A -> B -> C"), "(set F (-> A (-> B C)))");
        assert_eq!(ast("set G := (A -> B) -> C"), "(set G (-> (-> A B) C))");
    }

    #[test]
    fn def_with_where_clause() {
        let src = "def quantize : Sample -> Bucket
            where
                Sample := { x in real : -1.0 <= x and x <= 1.0 },
                Bucket := { b in int : 0 <= b and b < 256 }
            { x |-> int_floor((x + 1.0) * 128.0) }";
        assert_eq!(
            ast(src),
            "(def quantize (-> Sample Bucket) \
             (where (Sample (pred x real (and (<= (neg 1.0) x) (<= x 1.0)))) \
             (Bucket (pred b int (and (<= 0 b) (< b 256))))) \
             (lambda x (call int_floor (* (+ x 1.0) 128.0))))"
        );
    }

    #[test]
    fn def_errors() {
        assert_eq!(
            err("def pi : real { x |-> 3.14 }"),
            "a `def` signature must be a function type `A -> B`"
        );
        assert_eq!(
            err("def f : A -> B { 1 }"),
            "a function body must be `params |-> expr`"
        );
    }

    #[test]
    fn top_level_let_needs_semicolon() {
        assert_eq!(
            ast("let r : Pos = sqrt(2.0 as Pos);"),
            "(let (: r Pos) (call sqrt (as 2.0 Pos)))"
        );
        assert_eq!(err("let r = 1"), "expected `;`, found end of file");
    }

    #[test]
    fn unsupported_features_are_reported() {
        assert_eq!(
            err("let it = [1, 2];"),
            "list literals are not supported yet"
        );
        assert_eq!(
            err("let it = validate x in Pos;"),
            "`validate` is not supported yet"
        );
        assert_eq!(
            err("let it = A subset of B;"),
            "`subset of` is not supported yet"
        );
        assert_eq!(
            err("set C := { Red, Green }"),
            "enumerated sets are not supported yet"
        );
        assert_eq!(
            err("set P<T> := (T, T)"),
            "parameterized sets are not supported yet"
        );
        assert_eq!(
            err("[io] def f : A -> B { x |-> x }"),
            "attributes are not supported yet"
        );
    }

    #[test]
    fn error_spans_point_at_the_problem() {
        let src = "def f : A -> B {\n    x |-> (x + \n}";
        let d = parse_source(src).unwrap_err();
        assert_eq!(d.message, "expected an expression, found `}`");
        assert_eq!(&src[d.span.start..d.span.end], "}");
    }

    #[test]
    fn records_allowed_again_in_nested_contexts() {
        assert_eq!(
            expr("if f(Point { x: 1.0 }) { 1 } else { 2 }"),
            "(if (call f (record Point (x 1.0))) (block 1) (block 2))"
        );
        assert_eq!(
            expr("if { let p = Point { x: 1.0 }; p.x > 0.0 } { 1 } else { 2 }"),
            "(if (block (let p (record Point (x 1.0))) (> (. p x) 0.0)) (block 1) (block 2))"
        );
        assert_eq!(
            expr("match (Point { x: 1.0 }) { _ => 1 }"),
            "(match (record Point (x 1.0)) (arm _ 1))"
        );
        // Restored after the head, so branches can build records.
        assert_eq!(
            expr("if c { Point { x: 1.0 } } else { Point { x: 2.0 } }"),
            "(if c (block (record Point (x 1.0))) (block (record Point (x 2.0))))"
        );
    }

    #[test]
    fn lambda_body_extends_as_far_as_possible() {
        assert_eq!(expr("x |-> a or b"), "(lambda x (or a b))");
        assert_eq!(
            expr("map(xs, x |-> x * 2)"),
            "(call map (tuple xs (lambda x (* x 2))))"
        );
        assert_eq!(expr("f(x : real |-> x)"), "(call f (lambda (: x real) x))");
    }

    #[test]
    fn trailing_commas() {
        assert_eq!(
            ast("def f : A -> B where C := real, { x |-> x }"),
            "(def f (-> A B) (where (C real)) (lambda x x))"
        );
        assert_eq!(expr("f(1, 2,)"), "(call f (tuple 1 2))");
        assert_eq!(expr("(1, 2,)"), "(tuple 1 2)");
    }

    #[test]
    fn pattern_errors() {
        assert_eq!(
            err("let it = match x { - y => 1 };"),
            "expected a number after `-`, found identifier `y`"
        );
        assert_eq!(err("let it = match x { () => 1 };"), "empty tuple pattern");
        assert_eq!(
            err("let it = match x { => 1 };"),
            "expected a pattern, found `=>`"
        );
    }

    #[test]
    fn set_errors() {
        assert_eq!(err("set U := ()"), "empty product; use `Unit`");
        assert_eq!(
            err("set S := { x in real x > 0.0 }"),
            "expected `:`, found identifier `x`"
        );
        assert_eq!(err("set S := 5"), "expected a set, found integer literal");
    }

    #[test]
    fn unclosed_delimiters() {
        assert_eq!(err("let it = (1, 2;"), "expected `)`, found `;`");
        assert_eq!(err("let it = f(1;"), "expected `)`, found `;`");
        assert_eq!(
            err("def f : A -> B { x |-> x"),
            "expected `}`, found end of file"
        );
        assert_eq!(
            err("let it = match x { 1 => 2"),
            "expected `}`, found end of file"
        );
    }

    #[test]
    fn node_spans_cover_their_source() {
        use crate::ast::{ExprKind, Item};
        let text = |src: &str, s: crate::diag::Span| src[s.start..s.end].to_string();

        let src = "let it = f(a, b) + p.x as real;";
        let Item::Let(l) = &parse_source(src).unwrap().items[0] else {
            panic!()
        };
        assert_eq!(text(src, l.span), "let it = f(a, b) + p.x as real");
        let ExprKind::As(sum, _) = &l.value.kind else {
            panic!()
        };
        assert_eq!(text(src, l.value.span), "f(a, b) + p.x as real");
        let ExprKind::Binary(_, lhs, rhs) = &sum.kind else {
            panic!()
        };
        assert_eq!(text(src, lhs.span), "f(a, b)");
        assert_eq!(text(src, rhs.span), "p.x");

        let src = "def f : A -> B { x |-> if x { 1 } else { 2 } }";
        let Item::Def(d) = &parse_source(src).unwrap().items[0] else {
            panic!()
        };
        assert_eq!(text(src, d.span), src);
        assert_eq!(text(src, d.sig.span), "A -> B");
        assert_eq!(text(src, d.body.span), "x |-> if x { 1 } else { 2 }");
    }
}
