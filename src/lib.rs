//! Front end and LLVM code generation for the Akrilogos language prototype.

pub mod ast;
pub mod checker;
mod codegen;
pub mod diagnostics;
mod formatter;
mod generics;
mod incremental;
pub mod lexer;
pub mod parser;
mod platform;
mod project;
mod target;

pub use checker::{CheckOptions, UsizeWidth};
pub use codegen::{compile_source, CompileMode};
pub use formatter::format_source;
pub use incremental::{CheckTrace, IncrementalCache, IncrementalStats};
pub use project::{ExternalPackage, Project};
pub use target::Target;

use ast::Program;
use diagnostics::Diagnostics;
use parser::Parser;

/// Parse and check a source file, returning diagnostics in source order.
pub fn check_source(source: &str) -> Diagnostics {
    check_source_with_options(source, &CheckOptions::default())
}

pub fn check_source_with_options(source: &str, options: &CheckOptions) -> Diagnostics {
    let mut diagnostics = Diagnostics::default();
    let program = parse_source(source, 0, &mut diagnostics);
    if diagnostics.is_empty() {
        checker::check_with_options(&program, options, &mut diagnostics);
    }
    diagnostics.sort();
    diagnostics
}

fn parse_source(source: &str, file: usize, diagnostics: &mut Diagnostics) -> Program {
    let tokens = lexer::lex_file(source, file, diagnostics);
    Parser::new(tokens, diagnostics).parse_program()
}

#[cfg(test)]
mod tests;
