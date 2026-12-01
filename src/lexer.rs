//! Source text -> tokens.

use crate::diag::{Diagnostic, Span};

#[derive(Debug, Clone, PartialEq)]
pub enum Tok {
    Int(i64),
    Real(f64),
    Str(String),
    Ident(String),
    // Keywords
    Set,
    Def,
    Let,
    Var,
    Import,
    If,
    Else,
    Match,
    When,
    Where,
    And,
    Or,
    Not,
    In,
    Subset,
    Of,
    As,
    Validate,
    Record,
    True,
    False,
    While,
    For,
    Break,
    Continue,
    // Punctuation
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Comma,
    Semi,
    Dot,
    Colon,
    ColonEq,
    Arrow,
    MapsTo,
    FatArrow,
    Eq,
    PlusEq,
    MinusEq,
    StarEq,
    SlashEq,
    PercentEq,
    // Operators. `>>` is two adjacent `>` tokens, so `List<List<T>>` lexes cleanly.
    EqEq,
    NotEq,
    Lt,
    Le,
    Gt,
    Ge,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Amp,
    Pipe,
    Caret,
    Tilde,
    Shl,
    Eof,
}

impl Tok {
    /// Source text of fixed tokens; empty for literals, identifiers and EOF.
    pub fn text(&self) -> &'static str {
        match self {
            Tok::Set => "set",
            Tok::Def => "def",
            Tok::Let => "let",
            Tok::Var => "var",
            Tok::Import => "import",
            Tok::If => "if",
            Tok::Else => "else",
            Tok::Match => "match",
            Tok::When => "when",
            Tok::Where => "where",
            Tok::And => "and",
            Tok::Or => "or",
            Tok::Not => "not",
            Tok::In => "in",
            Tok::Subset => "subset",
            Tok::Of => "of",
            Tok::As => "as",
            Tok::Validate => "validate",
            Tok::Record => "record",
            Tok::True => "true",
            Tok::False => "false",
            Tok::While => "while",
            Tok::For => "for",
            Tok::Break => "break",
            Tok::Continue => "continue",
            Tok::LParen => "(",
            Tok::RParen => ")",
            Tok::LBrace => "{",
            Tok::RBrace => "}",
            Tok::LBracket => "[",
            Tok::RBracket => "]",
            Tok::Comma => ",",
            Tok::Semi => ";",
            Tok::Dot => ".",
            Tok::Colon => ":",
            Tok::ColonEq => ":=",
            Tok::Arrow => "->",
            Tok::MapsTo => "|->",
            Tok::FatArrow => "=>",
            Tok::Eq => "=",
            Tok::PlusEq => "+=",
            Tok::MinusEq => "-=",
            Tok::StarEq => "*=",
            Tok::SlashEq => "/=",
            Tok::PercentEq => "%=",
            Tok::EqEq => "==",
            Tok::NotEq => "!=",
            Tok::Lt => "<",
            Tok::Le => "<=",
            Tok::Gt => ">",
            Tok::Ge => ">=",
            Tok::Plus => "+",
            Tok::Minus => "-",
            Tok::Star => "*",
            Tok::Slash => "/",
            Tok::Percent => "%",
            Tok::Amp => "&",
            Tok::Pipe => "|",
            Tok::Caret => "^",
            Tok::Tilde => "~",
            Tok::Shl => "<<",
            Tok::Int(_) | Tok::Real(_) | Tok::Str(_) | Tok::Ident(_) | Tok::Eof => "",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub tok: Tok,
    pub span: Span,
}

/// Lexes the whole source. The result always ends with `Tok::Eof`.
pub fn lex(src: &str) -> Result<Vec<Token>, Diagnostic> {
    Lexer {
        src: src.as_bytes(),
        pos: 0,
    }
    .run()
}

/// Like `lex`, with every span shifted by `base` (see `modules::SourceMap`).
pub fn lex_at(src: &str, base: usize) -> Result<Vec<Token>, Diagnostic> {
    let shift = |s: Span| Span::new(s.start + base, s.end + base);
    match lex(src) {
        Ok(mut toks) => {
            for t in &mut toks {
                t.span = shift(t.span);
            }
            Ok(toks)
        }
        Err(d) => Err(Diagnostic {
            span: shift(d.span),
            ..d
        }),
    }
}

struct Lexer<'a> {
    src: &'a [u8],
    pos: usize,
}

impl Lexer<'_> {
    fn peek(&self, ahead: usize) -> Option<u8> {
        self.src.get(self.pos + ahead).copied()
    }

    fn run(mut self) -> Result<Vec<Token>, Diagnostic> {
        let mut out = Vec::new();
        loop {
            self.skip_trivia();
            let start = self.pos;
            let Some(c) = self.peek(0) else {
                out.push(Token {
                    tok: Tok::Eof,
                    span: Span::new(start, start),
                });
                return Ok(out);
            };
            let tok = if c.is_ascii_alphabetic() || c == b'_' {
                self.word()
            } else if c.is_ascii_digit() {
                self.number(start)?
            } else if c == b'"' {
                self.string(start)?
            } else {
                self.symbol(start)?
            };
            out.push(Token {
                tok,
                span: Span::new(start, self.pos),
            });
        }
    }

    fn skip_trivia(&mut self) {
        while let Some(c) = self.peek(0) {
            if c == b'#' {
                while self.peek(0).is_some_and(|c| c != b'\n') {
                    self.pos += 1;
                }
            } else if c.is_ascii_whitespace() {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn text(&self, start: usize) -> &str {
        // Only called on ASCII ranges.
        std::str::from_utf8(&self.src[start..self.pos]).unwrap()
    }

    fn word(&mut self) -> Tok {
        let start = self.pos;
        while self
            .peek(0)
            .is_some_and(|c| c.is_ascii_alphanumeric() || c == b'_')
        {
            self.pos += 1;
        }
        match self.text(start) {
            "set" => Tok::Set,
            "def" => Tok::Def,
            "let" => Tok::Let,
            "var" => Tok::Var,
            "import" => Tok::Import,
            "if" => Tok::If,
            "else" => Tok::Else,
            "match" => Tok::Match,
            "when" => Tok::When,
            "where" => Tok::Where,
            "and" => Tok::And,
            "or" => Tok::Or,
            "not" => Tok::Not,
            "in" => Tok::In,
            "subset" => Tok::Subset,
            "of" => Tok::Of,
            "as" => Tok::As,
            "validate" => Tok::Validate,
            "record" => Tok::Record,
            "true" => Tok::True,
            "false" => Tok::False,
            "while" => Tok::While,
            "for" => Tok::For,
            "break" => Tok::Break,
            "continue" => Tok::Continue,
            w => Tok::Ident(w.to_string()),
        }
    }

    fn digits(&mut self) {
        while self.peek(0).is_some_and(|c| c.is_ascii_digit()) {
            self.pos += 1;
        }
    }

    /// `[0-9]+` is int; a `.[0-9]+` fraction and/or an `e[+-]?[0-9]+` exponent makes it real.
    fn number(&mut self, start: usize) -> Result<Tok, Diagnostic> {
        self.digits();
        let mut real = false;
        if self.peek(0) == Some(b'.') && self.peek(1).is_some_and(|c| c.is_ascii_digit()) {
            self.pos += 1;
            self.digits();
            real = true;
        }
        if self.peek(0) == Some(b'e') {
            let sign = usize::from(matches!(self.peek(1), Some(b'+' | b'-')));
            if self.peek(1 + sign).is_some_and(|c| c.is_ascii_digit()) {
                self.pos += 1 + sign;
                self.digits();
                real = true;
            }
        }
        let span = Span::new(start, self.pos);
        let text = self.text(start);
        if real {
            let v: f64 = text
                .parse()
                .map_err(|_| Diagnostic::new(span, "invalid real literal"))?;
            // `real` excludes ±inf, so an overflowing literal is an error.
            if !v.is_finite() {
                return Err(Diagnostic::new(span, "real literal is out of range"));
            }
            Ok(Tok::Real(v))
        } else if text == "9223372036854775808" {
            // 2^63 only fits as `-2^63`; the parser accepts it only after `-`.
            Ok(Tok::Int(i64::MIN))
        } else {
            text.parse()
                .map(Tok::Int)
                .map_err(|_| Diagnostic::new(span, "integer literal is out of range"))
        }
    }

    fn string(&mut self, start: usize) -> Result<Tok, Diagnostic> {
        self.pos += 1;
        let mut s = String::new();
        loop {
            match self.peek(0) {
                None | Some(b'\n') => {
                    return Err(Diagnostic::new(
                        Span::new(start, self.pos),
                        "unterminated string literal",
                    ));
                }
                Some(b'"') => {
                    self.pos += 1;
                    return Ok(Tok::Str(s));
                }
                Some(b'\\') => s.push(self.escape()?),
                Some(c) if !c.is_ascii() => return Err(self.non_ascii()),
                Some(c) => {
                    s.push(c as char);
                    self.pos += 1;
                }
            }
        }
    }

    fn escape(&mut self) -> Result<char, Diagnostic> {
        let start = self.pos;
        self.pos += 1;
        let c = match self.peek(0) {
            Some(b'n') => '\n',
            Some(b'r') => '\r',
            Some(b't') => '\t',
            Some(b'"') => '"',
            Some(b'\\') => '\\',
            Some(b'0') => '\0',
            Some(b'u') => {
                let code = self
                    .src
                    .get(self.pos + 1..self.pos + 5)
                    .filter(|h| h.iter().all(u8::is_ascii_hexdigit))
                    .and_then(|h| u32::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok())
                    .and_then(char::from_u32);
                let Some(c) = code else {
                    let end = (self.pos + 5).min(self.src.len());
                    return Err(Diagnostic::new(
                        Span::new(start, end),
                        "invalid `\\u` escape; expected 4 hex digits of a valid code point",
                    ));
                };
                self.pos += 5;
                return Ok(c);
            }
            _ => {
                let end = (self.pos + 1).min(self.src.len());
                return Err(Diagnostic::new(
                    Span::new(start, end),
                    "invalid escape sequence",
                ));
            }
        };
        self.pos += 1;
        Ok(c)
    }

    fn non_ascii(&self) -> Diagnostic {
        Diagnostic::new(
            Span::new(self.pos, self.pos + 1),
            "non-ASCII character; source text is ASCII (use `\\uXXXX` in strings)",
        )
    }

    fn symbol(&mut self, start: usize) -> Result<Tok, Diagnostic> {
        let c = self.peek(0).unwrap();
        let (tok, len) = match (c, self.peek(1)) {
            (b':', Some(b'=')) => (Tok::ColonEq, 2),
            (b':', _) => (Tok::Colon, 1),
            (b'-', Some(b'>')) => (Tok::Arrow, 2),
            (b'-', Some(b'=')) => (Tok::MinusEq, 2),
            (b'-', _) => (Tok::Minus, 1),
            (b'|', Some(b'-')) if self.peek(2) == Some(b'>') => (Tok::MapsTo, 3),
            (b'|', _) => (Tok::Pipe, 1),
            (b'=', Some(b'>')) => (Tok::FatArrow, 2),
            (b'=', Some(b'=')) => (Tok::EqEq, 2),
            (b'=', _) => (Tok::Eq, 1),
            (b'!', Some(b'=')) => (Tok::NotEq, 2),
            (b'<', Some(b'=')) => (Tok::Le, 2),
            (b'<', Some(b'<')) => (Tok::Shl, 2),
            (b'<', _) => (Tok::Lt, 1),
            (b'>', Some(b'=')) => (Tok::Ge, 2),
            (b'>', _) => (Tok::Gt, 1),
            (b'+', Some(b'=')) => (Tok::PlusEq, 2),
            (b'+', _) => (Tok::Plus, 1),
            (b'*', Some(b'=')) => (Tok::StarEq, 2),
            (b'*', _) => (Tok::Star, 1),
            (b'/', Some(b'=')) => (Tok::SlashEq, 2),
            (b'/', _) => (Tok::Slash, 1),
            (b'%', Some(b'=')) => (Tok::PercentEq, 2),
            (b'%', _) => (Tok::Percent, 1),
            (b'&', _) => (Tok::Amp, 1),
            (b'^', _) => (Tok::Caret, 1),
            (b'~', _) => (Tok::Tilde, 1),
            (b'(', _) => (Tok::LParen, 1),
            (b')', _) => (Tok::RParen, 1),
            (b'{', _) => (Tok::LBrace, 1),
            (b'}', _) => (Tok::RBrace, 1),
            (b'[', _) => (Tok::LBracket, 1),
            (b']', _) => (Tok::RBracket, 1),
            (b',', _) => (Tok::Comma, 1),
            (b';', _) => (Tok::Semi, 1),
            (b'.', _) => (Tok::Dot, 1),
            (b'!', _) => {
                return Err(Diagnostic::new(
                    Span::new(start, start + 1),
                    "unexpected `!`; use `not` for boolean negation",
                ));
            }
            _ if !c.is_ascii() => return Err(self.non_ascii()),
            _ => {
                return Err(Diagnostic::new(
                    Span::new(start, start + 1),
                    format!("unexpected character `{}`", c as char),
                ));
            }
        };
        self.pos += len;
        Ok(tok)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn toks(src: &str) -> Vec<Tok> {
        lex(src).unwrap().into_iter().map(|t| t.tok).collect()
    }

    fn err(src: &str) -> String {
        lex(src).unwrap_err().message
    }

    #[test]
    fn numbers() {
        assert_eq!(
            toks("5 2.75 2.5e10 1e-3 7e"),
            vec![
                Tok::Int(5),
                Tok::Real(2.75),
                Tok::Real(2.5e10),
                Tok::Real(1e-3),
                Tok::Int(7),
                Tok::Ident("e".into()),
                Tok::Eof
            ]
        );
    }

    #[test]
    fn trailing_dot_is_not_a_real() {
        assert_eq!(
            toks("1.x"),
            vec![Tok::Int(1), Tok::Dot, Tok::Ident("x".into()), Tok::Eof]
        );
    }

    #[test]
    fn number_range_errors() {
        assert_eq!(
            err("99999999999999999999"),
            "integer literal is out of range"
        );
        assert_eq!(err("1e400"), "real literal is out of range");
    }

    #[test]
    fn strings_and_escapes() {
        assert_eq!(
            toks(r#""a\n\t\"\\\0\u00e9""#),
            vec![Tok::Str("a\n\t\"\\\0é".into()), Tok::Eof]
        );
        assert_eq!(err("\"abc"), "unterminated string literal");
        assert_eq!(err(r#""\q""#), "invalid escape sequence");
        assert!(err(r#""\u12""#).starts_with("invalid `\\u` escape"));
    }

    #[test]
    fn maximal_munch() {
        assert_eq!(
            toks("|-> | -> -= - := : => == = != <= << < >= > > += *= /= %= %"),
            vec![
                Tok::MapsTo,
                Tok::Pipe,
                Tok::Arrow,
                Tok::MinusEq,
                Tok::Minus,
                Tok::ColonEq,
                Tok::Colon,
                Tok::FatArrow,
                Tok::EqEq,
                Tok::Eq,
                Tok::NotEq,
                Tok::Le,
                Tok::Shl,
                Tok::Lt,
                Tok::Ge,
                Tok::Gt,
                Tok::Gt,
                Tok::PlusEq,
                Tok::StarEq,
                Tok::SlashEq,
                Tok::PercentEq,
                Tok::Percent,
                Tok::Eof
            ]
        );
    }

    #[test]
    fn keywords_identifiers_comments() {
        assert_eq!(
            toks("set Pos # comment\n def _x subset of var while for break continue"),
            vec![
                Tok::Set,
                Tok::Ident("Pos".into()),
                Tok::Def,
                Tok::Ident("_x".into()),
                Tok::Subset,
                Tok::Of,
                Tok::Var,
                Tok::While,
                Tok::For,
                Tok::Break,
                Tok::Continue,
                Tok::Eof
            ]
        );
    }

    #[test]
    fn rejects_non_ascii_and_bang() {
        assert!(err("x → y").starts_with("non-ASCII character"));
        assert!(err("!x").starts_with("unexpected `!`"));
    }

    #[test]
    fn spans() {
        let t = lex("ab |-> 12").unwrap();
        assert_eq!(t[0].span, Span::new(0, 2));
        assert_eq!(t[1].span, Span::new(3, 6));
        assert_eq!(t[2].span, Span::new(7, 9));
    }

    #[test]
    fn string_edge_cases() {
        assert_eq!(toks(r#""""#), vec![Tok::Str(String::new()), Tok::Eof]);
        assert_eq!(err("\"ab\ncd\""), "unterminated string literal");
        // Surrogates aren't valid code points.
        assert!(err(r#""\uD800""#).starts_with("invalid `\\u` escape"));
        assert!(err("\"\u{e9}\"").starts_with("non-ASCII character"));
    }

    #[test]
    fn empty_input_and_eof_span() {
        assert_eq!(toks(""), vec![Tok::Eof]);
        assert_eq!(
            lex("  # only a comment").unwrap(),
            vec![Token {
                tok: Tok::Eof,
                span: Span::new(18, 18)
            }]
        );
    }
}
