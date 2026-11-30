//! Fréchet compiler.

pub mod ast;
pub mod codegen;
pub mod diag;
pub mod ir;
pub mod lexer;
pub mod parser;

/// Lexes and parses a whole source file.
pub fn parse_source(src: &str) -> Result<ast::Program, diag::Diagnostic> {
    parser::parse(lexer::lex(src)?)
}
