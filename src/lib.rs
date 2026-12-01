//! Fréchet compiler.

pub mod ast;
pub mod codegen;
pub mod diag;
pub mod hir;
pub mod ir;
pub mod lexer;
pub mod modules;
pub mod parser;
pub mod sema;
pub mod sets;

/// Lexes and parses a whole source file.
pub fn parse_source(src: &str) -> Result<ast::Program, diag::Diagnostic> {
    parser::parse(lexer::lex(src)?)
}
