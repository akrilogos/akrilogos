use crate::source::locate;
use crate::span::Span;
use crate::span::contains;
use crate::span::span;
use crate::span::push_spanned;
use crate::span::span_at;
use crate::span::spanned_count;
use crate::span::tag_at;
use std::bytes::append_str;
use std::fmt::append_u32;
use std::num::eq_u32;

pub enum Diagnostic { InvalidToken(u32, u32, u32), OutOfBounds }

pub fn invalid_token['d, 'a](errors: &'d mut ArrayList[u32], allocator: &'a Allocator, location: Span) -> bool effects(allocate, foreign) {
    return push_spanned(move(errors), allocator, 1, location);
}

pub fn diagnostic_count['d](errors: &'d ArrayList[u32]) -> u32 effects(foreign) {
    return spanned_count(errors);
}

pub fn diagnostic_at['d](errors: &'d ArrayList[u32], index: u32) -> Diagnostic effects(foreign) {
    var tag = 0;
    if !tag_at(errors, index, borrow_mut(tag)) { return Diagnostic::OutOfBounds; }
    match span_at(errors, index) {
        .Range(file, start, end) {
            if eq_u32(tag, 1) { return Diagnostic::InvalidToken(file, start, end); }
        }
        .Invalid {}
    }
    return Diagnostic::OutOfBounds;
}

// A failed UTF-8 validation has a byte offset but no source line index.
pub fn format_invalid_utf8['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, path: Str, offset: u32) -> bool effects(allocate, foreign) {
    return append_str(borrow_mut(buffer), allocator, path) is .Complete
        and append_str(borrow_mut(buffer), allocator, ": invalid UTF-8 at byte ") is .Complete
        and append_u32(borrow_mut(buffer), allocator, offset, 10) is .Complete
        and append_str(borrow_mut(buffer), allocator, "\n") is .Complete;
}

// Keep reporting separate from collection. The byte range and S001 message
// match the Rust lexer, with one-based line and byte column for display.
pub fn format_diagnostic['b, 'a, 'l](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, file: u32, path: Str, lines: &'l ArrayList[u32], length: u32, error: Diagnostic) -> bool effects(allocate, foreign) {
    match error {
        .OutOfBounds { return false; }
        .InvalidToken(id, start, end) {
            if !contains(span(file, 0, length), span(id, start, end)) { return false; }
            match locate(lines, length, start) {
                .OutOfBounds { return false; }
                .Position(line, column) {
                    return append_str(borrow_mut(buffer), allocator, path) is .Complete
                        and append_str(borrow_mut(buffer), allocator, ":") is .Complete
                        and append_u32(borrow_mut(buffer), allocator, line, 10) is .Complete
                        and append_str(borrow_mut(buffer), allocator, ":") is .Complete
                        and append_u32(borrow_mut(buffer), allocator, column, 10) is .Complete
                        and append_str(borrow_mut(buffer), allocator, ": S001:") is .Complete
                        and append_u32(borrow_mut(buffer), allocator, start, 10) is .Complete
                        and append_str(borrow_mut(buffer), allocator, "-") is .Complete
                        and append_u32(borrow_mut(buffer), allocator, end, 10) is .Complete
                        and append_str(borrow_mut(buffer), allocator, ": invalid token\n") is .Complete;
                }
            }
        }
    }
}
