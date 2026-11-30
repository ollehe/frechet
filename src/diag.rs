//! Source spans and error reporting.

/// Byte range `start..end` in the source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

impl Span {
    pub fn new(start: usize, end: usize) -> Self {
        Span { start, end }
    }

    /// Smallest span covering both.
    pub fn to(self, other: Span) -> Span {
        Span::new(self.start.min(other.start), self.end.max(other.end))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Diagnostic {
    pub span: Span,
    pub message: String,
}

impl Diagnostic {
    pub fn new(span: Span, message: impl Into<String>) -> Self {
        Diagnostic {
            span,
            message: message.into(),
        }
    }

    /// Renders the error with file:line:col and a caret under the span.
    pub fn render(&self, path: &str, src: &str) -> String {
        let start = self.span.start.min(src.len());
        let line_start = src[..start].rfind('\n').map_or(0, |i| i + 1);
        let line_end = src[start..].find('\n').map_or(src.len(), |i| start + i);
        let line_no = src[..start].matches('\n').count() + 1;
        let col = src[line_start..start].chars().count() + 1;
        let width = self.span.end.min(line_end).saturating_sub(start).max(1);
        let gutter = " ".repeat(line_no.to_string().len());
        format!(
            "error: {msg}\n{gutter}--> {path}:{line_no}:{col}\n{gutter} |\n{line_no} | {text}\n{gutter} | {pad}{carets}\n",
            msg = self.message,
            text = &src[line_start..line_end],
            pad = " ".repeat(col - 1),
            carets = "^".repeat(width),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_line_col_and_caret() {
        let src = "set A := real\ndef f : A -> A { x |-> x + }\n";
        let start = src.find('}').unwrap();
        let d = Diagnostic::new(Span::new(start, start + 1), "expected an expression");
        assert_eq!(
            d.render("t.fr", src),
            "error: expected an expression\n --> t.fr:2:28\n  |\n2 | def f : A -> A { x |-> x + }\n  |                            ^\n"
        );
    }
}
