mod ast;
mod codegen;
mod ir;
mod lexer;
mod parser;

fn main() {
    print!("{}", codegen::smoke_test());
}
