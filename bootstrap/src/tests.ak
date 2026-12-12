// Alternate entry point for the bootstrap_frontend_storage test.
mod source;
mod span;
mod token;
mod diagnostics;
mod lexer;
mod ast;

use ast::NodeId;
use ast::NodeKind;
use ast::append_child;
use ast::first_child;
use ast::next_sibling;
use ast::node_count;
use ast::node_kind;
use ast::node_span;
use ast::parent;
use ast::push_node;
use diagnostics::diagnostic_at;
use diagnostics::diagnostic_count;
use lexer::lex;
use source::Location;
use source::locate;
use source::read_source_file;
use span::Span;
use span::cover;
use span::span;
use std::bytes::append_str;
use std::bytes::byte_len;
use std::bytes::empty_byte_buffer;
use std::bytes::release_allocator;
use std::bytes::release_byte_buffer;
use std::bytes::system_allocator;
use std::collections::empty_array_list;
use std::collections::release_array_list;
use std::fs::close_file;
use std::fs::empty_file;
use std::fs::open_read;
use std::num::eq_u32;
use token::token_count;
use token::token_kind;
use token::token_span;

fn range_is(value: Span, start: u32, end: u32) -> bool {
    match value {
        .Invalid { return false; }
        .Range(file, a, b) { return eq_u32(file, 42) and eq_u32(a, start) and eq_u32(b, end); }
    }
}

fn position_is(value: Location, line: u32, column: u32) -> bool {
    match value {
        .OutOfBounds { return false; }
        .Position(row, col) { return eq_u32(row, line) and eq_u32(col, column); }
    }
}

fn check_tree['n, 't, 'a](nodes: &'n mut ArrayList[u32], tokens: &'t ArrayList[u32], allocator: &'a Allocator) -> u32 effects(allocate, foreign) {
    if !(span(42, 3, 2) is .Invalid) or !(cover(span(1, 0, 1), span(2, 0, 1)) is .Invalid) { return 10; }
    let name = push_node(borrow_mut(nodes), allocator, NodeKind::Name, token_span(tokens, 1));
    let literal = push_node(borrow_mut(nodes), allocator, NodeKind::Literal, token_span(tokens, 8));
    let statement = push_node(borrow_mut(nodes), allocator, NodeKind::Return, cover(token_span(tokens, 7), token_span(tokens, 9)));
    let block = push_node(borrow_mut(nodes), allocator, NodeKind::Block, cover(token_span(tokens, 6), token_span(tokens, 10)));
    let extent = cover(token_span(tokens, 0), node_span(borrow(nodes), block));
    let function = push_node(borrow_mut(nodes), allocator, NodeKind::Function, extent);
    if !append_child(borrow_mut(nodes), statement, literal)
        or !append_child(borrow_mut(nodes), block, statement)
        or !append_child(borrow_mut(nodes), function, name)
        or !append_child(borrow_mut(nodes), function, block) { return 11; }
    if !eq_u32(node_count(borrow(nodes)), 5)
        or !range_is(node_span(borrow(nodes), function), 0, 27)
        or !range_is(node_span(borrow(nodes), literal), 23, 24)
        or !(node_kind(borrow(nodes), first_child(borrow(nodes), function)) is .Name)
        or !(node_kind(borrow(nodes), next_sibling(borrow(nodes), name)) is .Block)
        or !(node_kind(borrow(nodes), parent(borrow(nodes), literal)) is .Return)
        or !(next_sibling(borrow(nodes), block) is .None)
        or !(parent(borrow(nodes), function) is .None) { return 12; }
    let other = push_node(borrow_mut(nodes), allocator, NodeKind::Program, span(43, 0, 36));
    let small = push_node(borrow_mut(nodes), allocator, NodeKind::Program, span(42, 0, 3));
    let missing = NodeId::Id(0xffff_ffff);
    if append_child(borrow_mut(nodes), function, literal)
        or append_child(borrow_mut(nodes), literal, function)
        or append_child(borrow_mut(nodes), other, function)
        or append_child(borrow_mut(nodes), small, function)
        or append_child(borrow_mut(nodes), missing, function)
        or !(node_span(borrow(nodes), missing) is .Invalid)
        or !(node_kind(borrow(nodes), NodeId::None) is .Invalid)
        or !(push_node(borrow_mut(nodes), allocator, NodeKind::Name, Span::Invalid) is .None)
        or !eq_u32(node_count(borrow(nodes)), 7) { return 13; }
    return 0;
}

fn check_source['b, 'l, 'a](file: u32, bytes: &'b ByteBuffer, lines: &'l ArrayList[u32], allocator: &'a Allocator) -> u32 effects(allocate, foreign, release) {
    let size = byte_len(bytes);
    if !eq_u32(file, 42) or !eq_u32(size, 36)
        or !position_is(locate(lines, size, 0), 1, 1)
        or !position_is(locate(lines, size, 28), 1, 29)
        or !position_is(locate(lines, size, 29), 2, 1)
        or !position_is(locate(lines, size, 35), 2, 7)
        or !position_is(locate(lines, size, 36), 3, 1)
        or !(locate(lines, size, 37) is .OutOfBounds) { return 4; }
    match lex(file, bytes, allocator) {
        .LimitExceeded { return 5; }
        .AllocationFailed { return 6; }
        .Complete(tokens, errors) {
            var nodes = empty_array_list[u32]();
            var status = 7;
            if eq_u32(token_count(borrow(tokens)), 13)
                and token_kind(borrow(tokens), 11) is .Comment
                and token_kind(borrow(tokens), 12) is .Eof
                and range_is(token_span(borrow(tokens), 12), 36, 36)
                and token_kind(borrow(tokens), 13) is .OutOfBounds
                and token_span(borrow(tokens), 0xffff_ffff) is .Invalid
                and eq_u32(diagnostic_count(borrow(errors)), 0)
                and diagnostic_at(borrow(errors), 0) is .OutOfBounds {
                status = check_tree(borrow_mut(nodes), borrow(tokens), allocator);
            }
            release_array_list(move(nodes));
            release_array_list(move(tokens));
            release_array_list(move(errors));
            return status;
        }
    }
}

fn main() -> u32 effects(allocate, block, foreign, io, nondeterministic, release) {
    let allocator = system_allocator();
    var path = empty_byte_buffer();
    var input = empty_file();
    var status = 1;
    if append_str(borrow_mut(path), borrow(allocator), "case.ak") is .Complete
        and open_read(borrow_mut(input), borrow(path)) is .Opened {
        match read_source_file(42, borrow_mut(input), borrow(allocator)) {
            .Ready(file, bytes, lines) {
                status = check_source(file, borrow(bytes), borrow(lines), borrow(allocator));
                release_array_list(move(lines));
                release_byte_buffer(move(bytes));
            }
            .IoError { status = 2; }
            .LimitExceeded { status = 2; }
            .AllocationFailed { status = 2; }
            .InvalidUtf8(offset) { status = 2; }
        }
    }
    if !close_file(move(input)) { status = 3; }
    release_byte_buffer(move(path));
    release_allocator(move(allocator));
    return status;
}
