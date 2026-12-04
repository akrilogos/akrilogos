# Repository Guidelines

## Project Structure

- `src/lib.rs` exposes the Rust compiler library and `src/main.rs` implements the `ak` CLI. The lexer, parser, checker, formatter, LLVM code generation, and native build logic live in `src/`.
- `stdlib/` contains Akrilogos modules (`.ak`) and their C adapters. `bootstrap/lexer.ak` is the bootstrap lexer.
- `src/tests.rs` contains compiler unit tests. `tests/` contains integration tests and `tests/compile_fail/` holds diagnostic fixtures.
- `docs/` describes the language and build behavior. Runnable programs live in `examples/`, performance comparisons in `benchmarks/`, and project artwork in `assets/`.

## Build, Test, and Run

Run these commands from the repository root with stable Rust. Native builds need Clang 15 or newer on `PATH` and system linking tools. CI runs on Linux x86-64.

- `cargo build --locked` builds the debug compiler at `target/debug/ak`.
- `cargo build --release --locked` builds the optimized compiler.
- `target/debug/ak build examples/hello.ak -o target/hello` compiles Hello World after the debug build. Run it with `target/hello`.
- `cargo test --locked` runs the suite. Use `cargo test --locked --test cli` for CLI integration tests or `cargo test --locked rejects_compile_fail_fixtures` for diagnostic fixtures.

## Coding Style

Use four-space indentation. Follow Rust 2021 conventions with `snake_case` for functions and modules and `UpperCamelCase` for types. Check Rust formatting with `cargo fmt --all -- --check`. Use `ak fmt path/to/file.ak` for canonical Akrilogos formatting. It prints the formatted source to stdout.

## Testing Guidelines

Use Rust’s built-in `#[test]` framework and descriptive `snake_case` names, such as `rejects_compile_fail_fixtures`. For checker regressions, use the `accept` and `reject` helpers in `src/tests.rs`. Assert the diagnostic code and source span when testing rejection. Some native tests can skip without Clang, so have it available when validating compiler or standard library changes.

## Commits and Pull Requests

Use short, imperative commit subjects, following examples such as `Add mutable byte views and checked splitting`. A useful PR description summarizes the behavior change, links any related issue, and lists the checks you ran. Include a minimal `.ak` example or CLI output when it makes the change easier to review.
