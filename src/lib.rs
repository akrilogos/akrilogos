//! Front end and LLVM code generation for the Akrilogos language prototype.

pub mod ast;
pub mod checker;
mod codegen;
pub mod diagnostics;
mod formatter;
pub mod lexer;
pub mod parser;

pub use checker::{CheckOptions, UsizeWidth};
pub use codegen::{compile_source, CompileMode};
pub use formatter::format_source;

use ast::Program;
use diagnostics::Diagnostics;
use parser::Parser;

/// Parse and check a source file, returning diagnostics in source order.
pub fn check_source(source: &str) -> Diagnostics {
    check_source_with_options(source, &CheckOptions::default())
}

pub fn check_source_with_options(source: &str, options: &CheckOptions) -> Diagnostics {
    match checked_program(source, options) {
        Ok(_) => Diagnostics::default(),
        Err(diagnostics) => diagnostics,
    }
}

fn checked_program(source: &str, options: &CheckOptions) -> Result<Program, Diagnostics> {
    let mut diagnostics = Diagnostics::default();
    let tokens = lexer::lex(source, &mut diagnostics);
    let program = Parser::new(tokens, &mut diagnostics).parse_program();
    if diagnostics.is_empty() {
        checker::check_with_options(&program, options, &mut diagnostics);
    }
    if diagnostics.is_empty() {
        Ok(program)
    } else {
        diagnostics.sort();
        Err(diagnostics)
    }
}

#[cfg(test)]
mod tests;
