use std::http::HttpResult;
use std::ascii::is_ascii_alphanumeric;
use std::ascii::is_ascii_digit;
use std::ascii::is_ascii_graphical;
use std::ascii::to_ascii_lowercase;
use std::num::eq_u32;
use std::num::lt_u32;
use std::_raw::at;
use std::_raw::wide;
use std::_raw::low;
use std::_raw::get8;
use std::_raw::get32;
use std::_raw::get64;
use std::_raw::put64;
use std::_raw::text_address;
use std::_raw::move_bytes;
use std::_buffer::length;
use std::_buffer::data;
use std::_buffer::reserve;
use std::_buffer::set_length;
use std::_os::os_map;
use std::_os::os_unmap;

// All offsets in a head are relative to its first wire byte. No pointer
// into a caller's buffer or a TCP read buffer survives a successful parse.
// Six u32 words precede the wire bytes. They store the total byte count,
// first header offset, version, status and the two start-line spaces.
pub fn head_bytes(head: u64) -> u64 {
    return at(head, 24);
}

pub fn head_version(head: u64) -> u32 {
    return if primitive_eq_u64(head, 0) { 0 } else { get32(at(head, 8)) };
}

pub fn head_status(head: u64) -> u32 {
    return if primitive_eq_u64(head, 0) { 0 } else { get32(at(head, 12)) };
}

pub fn discard_head(head: u64) -> unit effects(foreign) {
    if !primitive_eq_u64(head, 0) { os_unmap(head, at(24, get32(head))); }
    return unit;
}

pub fn save_head(dest: u64, head: u64) -> HttpResult effects(allocate, foreign) {
    let size = primitive_add_u32(24, get32(head));
    let copy = os_map(wide(size));
    if primitive_eq_u64(copy, 0) { return HttpResult::AllocationFailed; }
    move_bytes(copy, head, size);
    discard_head(get64(dest));
    put64(dest, copy);
    return HttpResult::Complete;
}

pub fn append(dest: u64, allocator: u64, src: u64, size: u32) -> HttpResult effects(allocate, foreign) {
    if eq_u32(size, 0) { return HttpResult::Complete; }
    let old = length(get64(dest));
    let next = primitive_add_u32(old, size);
    if lt_u32(next, old) { return HttpResult::BodyTooLarge; }
    if !reserve(dest, allocator, next, 0xffff_ffff) { return HttpResult::AllocationFailed; }
    let buffer = get64(dest);
    move_bytes(at(data(buffer), old), src, size);
    set_length(buffer, next);
    return HttpResult::Complete;
}

pub fn text_bytes(text: Str) -> u64 {
    return at(text_address(text), 8);
}

pub fn text_size(text: Str) -> u64 {
    return get64(text_address(text));
}

// Search and validation use half-open ranges [start, end).
pub fn find(p: u64, start: u32, end: u32, byte: u32) -> u32 {
    var i = start;
    while lt_u32(i, end) {
        if eq_u32(get8(at(p, i)), byte) { break; }
        i = primitive_add_u32(i, 1);
    }
    return i;
}

pub fn equal(p: u64, start: u32, end: u32, text: Str, fold: bool) -> bool {
    let size = primitive_sub_u32(end, start);
    if !primitive_eq_u64(wide(size), text_size(text)) { return false; }
    let left = at(p, start);
    let right = text_bytes(text);
    var i = 0;
    while lt_u32(i, size) {
        let a = get8(at(left, i));
        let b = get8(at(right, i));
        if !eq_u32(a, b) and (!fold or !eq_u32(to_ascii_lowercase(a), to_ascii_lowercase(b))) { return false; }
        i = primitive_add_u32(i, 1);
    }
    return true;
}

pub fn token_end(p: u64, start: u32, end: u32) -> u32 {
    let symbols = "!#$%&'*+-.^_`|~";
    let punctuation = text_bytes(symbols);
    let count = low(text_size(symbols));
    var i = start;
    while lt_u32(i, end) {
        let b = get8(at(p, i));
        if !is_ascii_alphanumeric(b) and eq_u32(find(punctuation, 0, count, b), count) { break; }
        i = primitive_add_u32(i, 1);
    }
    return i;
}

pub fn token(p: u64, size: u32) -> bool {
    return !eq_u32(size, 0) and eq_u32(token_end(p, 0, size), size);
}

pub fn field_text(p: u64, start: u32, end: u32) -> bool {
    var i = start;
    while lt_u32(i, end) {
        let b = get8(at(p, i));
        if (lt_u32(b, 32) and !eq_u32(b, 9)) or eq_u32(b, 127) { return false; }
        i = primitive_add_u32(i, 1);
    }
    return true;
}

pub fn visible(p: u64, start: u32, end: u32) -> bool {
    var i = start;
    while lt_u32(i, end) {
        if !is_ascii_graphical(get8(at(p, i))) { return false; }
        i = primitive_add_u32(i, 1);
    }
    return lt_u32(start, end);
}

fn space(b: u32) -> bool {
    return eq_u32(b, 32) or eq_u32(b, 9);
}

pub fn skip_space(p: u64, start: u32, end: u32) -> u32 {
    var i = start;
    while lt_u32(i, end) and space(get8(at(p, i))) {
        i = primitive_add_u32(i, 1);
    }
    return i;
}

pub fn trim_end(p: u64, start: u32, end: u32) -> u32 {
    var i = end;
    while lt_u32(start, i) and space(get8(at(p, primitive_sub_u32(i, 1)))) {
        i = primitive_sub_u32(i, 1);
    }
    return i;
}

// Parse the full u64 domain so an oversized valid length can be
// distinguished from an invalid decimal or hexadecimal representation.
pub fn number(p: u64, start: u32, end: u32, base: u64, out: u64) -> bool {
    var i = start;
    var value = 0u64;
    while lt_u32(i, end) {
        let b = to_ascii_lowercase(get8(at(p, i)));
        var digit = 0;
        if is_ascii_digit(b) {
            digit = primitive_sub_u32(b, 48);
        } else if !lt_u32(b, 97) and lt_u32(b, 103) {
            digit = primitive_sub_u32(b, 87);
        } else { return false; }
        let d = wide(digit);
        if !primitive_lt_u64(d, base) or primitive_lt_u64(primitive_div_u64(primitive_sub_u64(0xffff_ffff_ffff_ffff, d), base), value) { return false; }
        value = primitive_add_u64(primitive_mul_u64(value, base), d);
        i = primitive_add_u32(i, 1);
    }
    put64(out, value);
    return lt_u32(start, end);
}

// Zero means invalid. A valid name always occupies at least one byte.
pub fn field_colon(p: u64, size: u32) -> u32 {
    let colon = token_end(p, 0, size);
    if eq_u32(colon, 0) or eq_u32(colon, size) or !eq_u32(get8(at(p, colon)), 58) { return 0; }
    return if field_text(p, primitive_add_u32(colon, 1), size) { colon } else { 0 };
}

pub fn framing_field(p: u64, colon: u32) -> bool {
    return equal(p, 0, colon, "Content-Length", true) or equal(p, 0, colon, "Transfer-Encoding", true);
}

fn reserved(p: u64, colon: u32, size: u32, multiplexed: bool) -> bool {
    if framing_field(p, colon) or equal(p, 0, colon, "Host", true) or equal(p, 0, colon, "Connection", true)
        or equal(p, 0, colon, "Expect", true) or equal(p, 0, colon, "Upgrade", true) { return true; }
    if !multiplexed { return false; }
    if equal(p, 0, colon, "TE", true) {
        let start = skip_space(p, primitive_add_u32(colon, 1), size);
        return !equal(p, start, trim_end(p, start, size), "trailers", true);
    }
    return equal(p, 0, colon, "Keep-Alive", true) or equal(p, 0, colon, "Proxy-Connection", true)
        or equal(p, 0, colon, "HTTP2-Settings", true);
}

// A block excludes its terminating empty line. Only caller-supplied extra
// fields have restrictions on names controlled by the protocol.
pub fn valid_fields(p: u64, size: u32, extra: bool, multiplexed: bool) -> bool {
    var i = 0;
    while lt_u32(i, size) {
        let end = find(p, i, size, 10);
        if eq_u32(end, size) or eq_u32(end, i) or !eq_u32(get8(at(p, primitive_sub_u32(end, 1))), 13) { return false; }
        let line = at(p, i);
        let n = primitive_sub_u32(primitive_sub_u32(end, i), 1);
        let colon = field_colon(line, n);
        if eq_u32(colon, 0) or (extra and reserved(line, colon, n, multiplexed)) { return false; }
        i = primitive_add_u32(end, 1);
    }
    return true;
}

pub fn method_is(head: u64, method: Str) -> bool {
    return eq_u32(head_status(head), 0) and equal(head_bytes(head), 0, get32(at(head, 16)), method, false);
}

pub fn start_field(head: u64, field: u32, dest: u64, allocator: u64) -> HttpResult effects(allocate, foreign) {
    if primitive_eq_u64(head, 0) { return HttpResult::InvalidState; }
    let p = head_bytes(head);
    if eq_u32(field, 3) { return append(dest, allocator, p, get32(head)); }
    let first = get32(at(head, 16));
    let second = get32(at(head, 20));
    if eq_u32(head_status(head), 0) {
        if eq_u32(field, 0) { return append(dest, allocator, p, first); }
        if eq_u32(field, 1) {
            let start = primitive_add_u32(first, 1);
            return append(dest, allocator, at(p, start), primitive_sub_u32(second, start));
        }
    } else if eq_u32(field, 2) and lt_u32(head_version(head), 20) {
        let start = primitive_add_u32(second, 1);
        let end = primitive_sub_u32(get32(at(head, 4)), 2);
        return append(dest, allocator, at(p, start), primitive_sub_u32(end, start));
    }
    return HttpResult::NotFound;
}

pub fn header_value(head: u64, name: Str, occurrence: u32, dest: u64, allocator: u64) -> HttpResult effects(allocate, foreign) {
    if primitive_eq_u64(head, 0) { return HttpResult::InvalidState; }
    let p = head_bytes(head);
    let end = primitive_sub_u32(get32(head), 2);
    var i = get32(at(head, 4));
    var index = occurrence;
    while lt_u32(i, end) {
        // Each line in a saved head has already passed field_colon.
        let next = find(p, i, end, 10);
        let colon = find(p, i, next, 58);
        if equal(p, i, colon, name, true) {
            if eq_u32(index, 0) {
                let stop = primitive_sub_u32(next, 1);
                let start = skip_space(p, primitive_add_u32(colon, 1), stop);
                return append(dest, allocator, at(p, start), primitive_sub_u32(trim_end(p, start, stop), start));
            }
            index = primitive_sub_u32(index, 1);
        }
        i = primitive_add_u32(next, 1);
    }
    return HttpResult::NotFound;
}
