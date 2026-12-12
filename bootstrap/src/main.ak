mod source;
mod span;
mod token;
mod diagnostics;
mod lexer;
mod ast;

use diagnostics::diagnostic_at;
use diagnostics::diagnostic_count;
use diagnostics::format_diagnostic;
use diagnostics::format_invalid_utf8;
use lexer::lex;
use source::read_source;
use std::bytes::byte_len;
use std::bytes::clear_bytes;
use std::bytes::empty_byte_buffer;
use std::bytes::release_allocator;
use std::bytes::release_byte_buffer;
use std::bytes::system_allocator;
use std::collections::release_array_list;
use std::io::flush_error;
use std::io::flush_output;
use std::io::release_stderr;
use std::io::release_stdin;
use std::io::release_stdout;
use std::io::write_byte_to;
use std::io::write_error_bytes;
use std::io::write_u32_to;
use std::num::eq_u32;
use token::token_code;
use token::token_count;
use token::token_kind;
use token::token_span;

fn emit_tokens['out, 't](output: &'out Stdout, tokens: &'t ArrayList[u32]) -> bool effects(block, foreign, io, nondeterministic) {
    let count = token_count(tokens);
    var index = 0;
    while less_u32(index, count) {
        let kind = token_kind(tokens, index);
        match token_span(tokens, index) {
            .Invalid { return false; }
            .Range(file, start, end) {
                if kind is .OutOfBounds
                    or !write_u32_to(output, token_code(kind))
                    or !write_byte_to(output, 32)
                    or !write_u32_to(output, start)
                    or !write_byte_to(output, 32)
                    or !write_u32_to(output, end)
                    or !write_byte_to(output, 10) {
                    return false;
                }
            }
        }
        index = add_wrapping_u32(index, 1);
    }
    return flush_output(output);
}

fn write_message['e, 'b](error: &'e Stderr, buffer: &'b ByteBuffer) -> bool effects(block, foreign, io, nondeterministic) {
    return write_error_bytes(error, buffer, 0, byte_len(buffer)) is .Complete;
}

fn emit_diagnostics['e, 'a, 'l, 'd](error: &'e Stderr, allocator: &'a Allocator, file: u32, lines: &'l ArrayList[u32], length: u32, errors: &'d ArrayList[u32]) -> u32 effects(allocate, block, foreign, io, nondeterministic, release) {
    let count = diagnostic_count(errors);
    if eq_u32(count, 0) { return 0; }
    var buffer = empty_byte_buffer();
    var index = 0;
    while less_u32(index, count) {
        clear_bytes(borrow_mut(buffer));
        if !format_diagnostic(borrow_mut(buffer), allocator, file, "<stdin>", lines, length, diagnostic_at(errors, index)) {
            release_byte_buffer(move(buffer));
            return 3;
        }
        if !write_message(error, borrow(buffer)) {
            release_byte_buffer(move(buffer));
            return 4;
        }
        index = add_wrapping_u32(index, 1);
    }
    release_byte_buffer(move(buffer));
    if !flush_error(error) { return 4; }
    return 0;
}

fn run['i, 'o, 'e, 'a](input: &'i Stdin, output: &'o Stdout, error: &'e Stderr, allocator: &'a Allocator) -> u32 effects(allocate, block, foreign, io, nondeterministic, release) {
    match read_source(0, input, allocator) {
        .IoError { return 1; }
        .LimitExceeded { return 2; }
        .AllocationFailed { return 3; }
        .InvalidUtf8(offset) {
            var buffer = empty_byte_buffer();
            var status = 5;
            if !format_invalid_utf8(borrow_mut(buffer), allocator, "<stdin>", offset) {
                status = 3;
            } else if !write_message(error, borrow(buffer)) or !flush_error(error) {
                status = 4;
            }
            release_byte_buffer(move(buffer));
            return status;
        }
        .Ready(file, bytes, lines) {
            let result = lex(file, borrow(bytes), allocator);
            let length = byte_len(borrow(bytes));
            release_byte_buffer(move(bytes));
            var status = 0;
            match move(result) {
                .LimitExceeded { status = 2; }
                .AllocationFailed { status = 3; }
                .Complete(tokens, errors) {
                    if emit_tokens(output, borrow(tokens)) {
                        status = emit_diagnostics(error, allocator, file, borrow(lines), length, borrow(errors));
                    } else {
                        status = 4;
                    }
                    release_array_list(move(tokens));
                    release_array_list(move(errors));
                }
            }
            release_array_list(move(lines));
            return status;
        }
    }
}

fn main(input: own Stdin, output: own Stdout, error: own Stderr) -> u32 effects(allocate, block, foreign, io, nondeterministic, release) {
    let allocator = system_allocator();
    let status = run(borrow(input), borrow(output), borrow(error), borrow(allocator));
    release_allocator(move(allocator));
    release_stdin(move(input));
    release_stdout(move(output));
    release_stderr(move(error));
    return status;
}
