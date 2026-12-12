use std::collections::array_list_append;
use std::collections::array_list_get;
use std::collections::array_list_len;
use std::collections::array_list_reserve;
use std::math::div_exact_u32;
use std::num::eq_u32;
use std::num::max_u32;
use std::num::min_u32;
use std::num::wrapping_mul_u32;

// File ID and half-open byte offsets. An empty range is valid, including at EOF.
pub enum Span { Range(u32, u32, u32), Invalid }

pub fn span(file: u32, start: u32, end: u32) -> Span {
    if less_u32(end, start) { return Span::Invalid; }
    return Span::Range(file, start, end);
}

pub fn cover(left: Span, right: Span) -> Span {
    match left {
        .Invalid { return Span::Invalid; }
        .Range(file, start, end) {
            match right {
                .Invalid { return Span::Invalid; }
                .Range(other, first, last) {
                    if !eq_u32(file, other) or less_u32(end, start) or less_u32(last, first) {
                        return Span::Invalid;
                    }
                    return Span::Range(file, min_u32(start, first), max_u32(end, last));
                }
            }
        }
    }
}

pub fn contains(outer: Span, inner: Span) -> bool {
    match outer {
        .Invalid { return false; }
        .Range(file, start, end) {
            match inner {
                .Invalid { return false; }
                .Range(other, first, last) {
                    return eq_u32(file, other) and !less_u32(first, start)
                        and !less_u32(last, first) and !less_u32(end, last);
                }
            }
        }
    }
}

// Tokens, diagnostics and AST nodes use the same four-word header.
// Reserve the entire (tag, file, start, end) record before writing it.
pub fn push_spanned['t, 'a](table: &'t mut ArrayList[u32], allocator: &'a Allocator, tag: u32, location: Span) -> bool effects(allocate, foreign) {
    match location {
        .Invalid { return false; }
        .Range(file, start, end) {
            let size = array_list_len(borrow(table));
            let capacity = add_wrapping_u32(size, 4);
            if less_u32(end, start) or less_u32(capacity, size) { return false; }
            return array_list_reserve(borrow_mut(table), allocator, capacity)
                and array_list_append(borrow_mut(table), allocator, tag)
                and array_list_append(borrow_mut(table), allocator, file)
                and array_list_append(borrow_mut(table), allocator, start)
                and array_list_append(borrow_mut(table), allocator, end);
        }
    }
}

pub fn spanned_count['t](table: &'t ArrayList[u32]) -> u32 effects(foreign) {
    match div_exact_u32(array_list_len(table), 4) {
        .Value(count) { return count; }
        .DivisionByZero { return 0; }
        .UnexpectedRemainder { return 0; }
    }
}

pub fn tag_at['t, 'o](table: &'t ArrayList[u32], index: u32, tag: &'o mut u32) -> bool effects(foreign) {
    return less_u32(index, spanned_count(table))
        and array_list_get(table, wrapping_mul_u32(index, 4), move(tag));
}

pub fn span_at['t](table: &'t ArrayList[u32], index: u32) -> Span effects(foreign) {
    if !less_u32(index, spanned_count(table)) { return Span::Invalid; }
    let base = wrapping_mul_u32(index, 4);
    var file = 0;
    var start = 0;
    var end = 0;
    if array_list_get(table, add_wrapping_u32(base, 1), borrow_mut(file))
        and array_list_get(table, add_wrapping_u32(base, 2), borrow_mut(start))
        and array_list_get(table, add_wrapping_u32(base, 3), borrow_mut(end)) {
        return span(file, start, end);
    }
    return Span::Invalid;
}
