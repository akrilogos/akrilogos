use std::http::HttpResult;
use std::num::eq_u32;
use std::num::lt_u32;
use std::num::min_u32;
use std::_raw::raw_stack;
use std::_raw::at;
use std::_raw::low;
use std::_raw::wide;
use std::_raw::get8;
use std::_raw::get32;
use std::_raw::get64;
use std::_raw::put8;
use std::_raw::put32;
use std::_raw::move_bytes;
use std::_raw::fill_bytes;
use std::_buffer::data;
use std::_buffer::length;
use std::_buffer::set_length;
use std::_http_fields::find;
use std::_http_fields::equal;
use std::_http_fields::field_colon;
use std::_http_fields::framing_field;
use std::_http_fields::skip_space;
use std::_http_fields::trim_end;
use std::_http_fields::token;
use std::_http_fields::token_end;
use std::_http_fields::number;
use std::_http_fields::visible;
use std::_http_fields::field_text;
use std::_http_fields::head_bytes;
use std::_http_fields::head_status;
use std::_http_fields::head_version;
use std::_http_fields::method_is;
use std::_http_fields::save_head;
use std::_http_fields::append;

// One incremental decoder serves buffers, TCP and outgoing wire validation.
// 0 phase, 4 partial line length, 8 body budget, 12 payload bytes pending,
// 16 content length, 24 response/HEAD/validate flags, 27 field flags,
// 32 head metadata, 56 head bytes, 16440 chunk line or trailer storage.
// Phases 0..3 read lines (head, size, separator, trailers), 4..6 read
// payload (fixed, chunk, until EOF), 7 indicates a complete message.
pub fn begin(s: u64, response: bool, head_only: bool, validate: bool, limit: u32) -> unit {
    fill_bytes(s, 0, 56);
    put32(at(s, 8), limit);
    if response { put8(at(s, 24), 1); }
    if head_only { put8(at(s, 25), 1); }
    if validate { put8(at(s, 26), 1); }
    return unit;
}

pub fn finished(s: u64) -> bool {
    return eq_u32(get32(s), 7);
}

fn flag(s: u64, offset: u32) -> bool {
    return eq_u32(get8(at(s, offset)), 1);
}

fn protocol(p: u64, start: u32, end: u32) -> u32 {
    if equal(p, start, end, "HTTP/1.1", false) { return 11; }
    return if equal(p, start, end, "HTTP/1.0", false) { 10 } else { 0 };
}

fn start_line(head: u64, p: u64, size: u32, response: bool) -> HttpResult {
    let first = find(p, 0, size, 32);
    if eq_u32(first, size) { return HttpResult::InvalidMessage; }
    let start = primitive_add_u32(first, 1);
    let second = find(p, start, size, 32);
    if eq_u32(second, size) { return HttpResult::InvalidMessage; }
    let last = primitive_add_u32(second, 1);
    var version = 0;
    if response {
        let code = unsafe { raw_stack(8) };
        if !eq_u32(primitive_sub_u32(second, start), 3) or !number(p, start, second, 10, code)
            or !field_text(p, last, size) { return HttpResult::InvalidMessage; }
        let status = low(get64(code));
        if lt_u32(status, 100) or lt_u32(599, status) { return HttpResult::InvalidMessage; }
        put32(at(head, 12), status);
        version = protocol(p, 0, first);
    } else {
        if !token(p, first) or !visible(p, start, second) { return HttpResult::InvalidMessage; }
        version = protocol(p, last, size);
    }
    if eq_u32(version, 0) { return HttpResult::Unsupported; }
    put32(at(head, 4), primitive_add_u32(size, 2));
    put32(at(head, 8), version);
    put32(at(head, 16), first);
    put32(at(head, 20), second);
    return HttpResult::Complete;
}

fn header(s: u64, p: u64, size: u32) -> HttpResult {
    let colon = field_colon(p, size);
    if eq_u32(colon, 0) { return HttpResult::InvalidMessage; }
    let start = skip_space(p, primitive_add_u32(colon, 1), size);
    let end = trim_end(p, start, size);
    if equal(p, 0, colon, "Content-Length", true) {
        if flag(s, 28) or !number(p, start, end, 10, at(s, 16)) { return HttpResult::InvalidMessage; }
        put8(at(s, 28), 1);
    } else if equal(p, 0, colon, "Transfer-Encoding", true) {
        if flag(s, 29) or !eq_u32(head_version(at(s, 32)), 11) or !equal(p, start, end, "chunked", true) {
            return HttpResult::Unsupported;
        }
        put8(at(s, 29), 1);
    } else if !flag(s, 24) and equal(p, 0, colon, "Host", true) {
        if flag(s, 27) or !visible(p, start, end) or !eq_u32(find(p, start, end, 44), end) {
            return HttpResult::InvalidMessage;
        }
        put8(at(s, 27), 1);
    } else if !flag(s, 24) and equal(p, 0, colon, "Expect", true) {
        put8(at(s, 30), 1);
    }
    return HttpResult::Complete;
}

fn payload(s: u64, count: u64, phase: u32) -> HttpResult {
    if primitive_lt_u64(wide(get32(at(s, 8))), count) { return HttpResult::BodyTooLarge; }
    put32(at(s, 12), low(count));
    put32(s, phase);
    return HttpResult::Complete;
}

fn end_headers(s: u64) -> HttpResult {
    let head = at(s, 32);
    let status = head_status(head);
    let response = flag(s, 24);
    let fixed = flag(s, 28);
    let chunked = flag(s, 29);
    if (fixed and chunked) or (!response and eq_u32(head_version(head), 11) and !flag(s, 27))
        or (response and (lt_u32(status, 200) or eq_u32(status, 204)) and (fixed or chunked)) {
        return HttpResult::InvalidMessage;
    }
    if eq_u32(status, 101) or flag(s, 30) or method_is(head, "CONNECT") { return HttpResult::Unsupported; }
    if response and lt_u32(status, 200) {
        if flag(s, 26) { return HttpResult::Unsupported; }
        // Each informational response has its own head limit.
        begin(s, true, flag(s, 25), false, get32(at(s, 8)));
    } else if flag(s, 25) or eq_u32(status, 204) or eq_u32(status, 304) {
        put32(s, 7);
    } else if chunked {
        put32(s, 1);
    } else if response and !fixed {
        put32(s, 6);
    } else {
        let count = get64(at(s, 16));
        if !primitive_eq_u64(count, 0) { return payload(s, count, 4); }
        put32(s, 7);
    }
    return HttpResult::Complete;
}

fn extension_end(p: u64, start: u32, size: u32) -> u32 {
    if eq_u32(start, size) or !eq_u32(get8(at(p, start)), 34) { return token_end(p, start, size); }
    var i = primitive_add_u32(start, 1);
    while lt_u32(i, size) {
        let byte = get8(at(p, i));
        i = primitive_add_u32(i, 1);
        if eq_u32(byte, 34) { return i; }
        if eq_u32(byte, 92) {
            if eq_u32(i, size) { return start; }
            i = primitive_add_u32(i, 1);
        }
    }
    return start;
}

fn chunk_size(s: u64, p: u64, size: u32) -> HttpResult {
    let count = unsafe { raw_stack(8) };
    var i = find(p, 0, size, 59);
    let start = skip_space(p, 0, i);
    if !field_text(p, 0, size) or !number(p, start, trim_end(p, start, i), 16, count) { return HttpResult::InvalidMessage; }
    while lt_u32(i, size) {
        if !eq_u32(get8(at(p, i)), 59) { return HttpResult::InvalidMessage; }
        let name = skip_space(p, primitive_add_u32(i, 1), size);
        i = token_end(p, name, size);
        if eq_u32(name, i) { return HttpResult::InvalidMessage; }
        i = skip_space(p, i, size);
        if lt_u32(i, size) and eq_u32(get8(at(p, i)), 61) {
            let value = skip_space(p, primitive_add_u32(i, 1), size);
            i = extension_end(p, value, size);
            if eq_u32(value, i) { return HttpResult::InvalidMessage; }
            i = skip_space(p, i, size);
        }
    }
    if !primitive_eq_u64(get64(count), 0) { return payload(s, get64(count), 5); }
    put32(s, 3);
    put32(at(s, 12), 16384);
    return HttpResult::Complete;
}

fn complete_line(s: u64, line: u64, size: u32) -> HttpResult {
    let phase = get32(s);
    if eq_u32(phase, 0) {
        let head = at(s, 32);
        let old = get32(head);
        put32(head, primitive_add_u32(old, primitive_add_u32(size, 2)));
        if eq_u32(old, 0) { return start_line(head, line, size, flag(s, 24)); }
        if eq_u32(size, 0) { return end_headers(s); }
        return header(s, line, size);
    }
    if eq_u32(phase, 1) { return chunk_size(s, line, size); }
    if eq_u32(phase, 2) {
        put32(s, 1);
        return HttpResult::Complete;
    }
    if eq_u32(size, 0) {
        put32(s, 7);
        return HttpResult::Complete;
    }
    let colon = field_colon(line, size);
    if eq_u32(colon, 0) or framing_field(line, colon) { return HttpResult::InvalidMessage; }
    put32(at(s, 12), primitive_sub_u32(get32(at(s, 12)), primitive_add_u32(size, 2)));
    return HttpResult::Complete;
}

// Consume at most one line or one contiguous run of body bytes. The next
// call resumes at the exact split, even when CR and LF arrive separately.
fn step['n](s: u64, p: u64, size: u32, consumed: &'n mut u32) -> HttpResult {
    let phase = get32(s);
    if !lt_u32(phase, 4) {
        let pending = get32(at(s, 12));
        let n = if eq_u32(phase, 6) { size } else { min_u32(pending, size) };
        let budget = get32(at(s, 8));
        if lt_u32(budget, n) { return HttpResult::BodyTooLarge; }
        put32(at(s, 8), primitive_sub_u32(budget, n));
        if !eq_u32(phase, 6) {
            put32(at(s, 12), primitive_sub_u32(pending, n));
            if eq_u32(n, pending) { put32(s, if eq_u32(phase, 4) { 7 } else { 2 }); }
        }
        *consumed = n;
        return HttpResult::Complete;
    }
    let head = at(s, 32);
    var line = at(s, 16440);
    var capacity = 16384;
    if eq_u32(phase, 0) {
        line = at(head_bytes(head), get32(head));
        capacity = primitive_sub_u32(16384, get32(head));
    } else if eq_u32(phase, 2) {
        capacity = 2;
    } else if eq_u32(phase, 3) {
        capacity = get32(at(s, 12));
    }
    let old = get32(at(s, 4));
    let space = min_u32(size, primitive_sub_u32(capacity, old));
    let lf = find(p, 0, space, 10);
    let n = if eq_u32(lf, space) { space } else { primitive_add_u32(lf, 1) };
    move_bytes(at(line, old), p, n);
    *consumed = n;
    let end = primitive_add_u32(old, n);
    if eq_u32(lf, space) {
        if eq_u32(end, capacity) {
            if eq_u32(phase, 2) { return HttpResult::InvalidMessage; }
            return HttpResult::HeadTooLarge;
        }
        put32(at(s, 4), end);
        return HttpResult::Complete;
    }
    if lt_u32(end, 2) or !eq_u32(get8(at(line, primitive_sub_u32(end, 2))), 13) { return HttpResult::InvalidMessage; }
    put32(at(s, 4), 0);
    let result = complete_line(s, line, primitive_sub_u32(end, 2));
    // A nonempty header/trailer line that fills the block leaves no
    // space for the mandatory empty line. Do not wait for another read.
    if result is .Complete and eq_u32(end, capacity) and !eq_u32(end, 2)
        and (eq_u32(phase, 0) or eq_u32(phase, 3)) { return HttpResult::HeadTooLarge; }
    return result;
}

fn eof(s: u64) -> HttpResult {
    if finished(s) or eq_u32(get32(s), 6) { return HttpResult::Complete; }
    return HttpResult::Truncated;
}

// Validation is allocation-free and never copies the payload. It rejects
// extra bytes, including a second message on the same connection.
pub fn validate(buffer: u64, response: bool, head_only: bool, method: u64) -> HttpResult {
    let s = unsafe { raw_stack(32824) };
    begin(s, response, head_only, true, 0xffff_ffff);
    let size = length(buffer);
    var i = 0;
    while lt_u32(i, size) {
        if finished(s) { return HttpResult::InvalidMessage; }
        var n = 0;
        let result = step(s, at(data(buffer), i), primitive_sub_u32(size, i), borrow_mut(n));
        if !(result is .Complete) { return result; }
        i = primitive_add_u32(i, n);
    }
    if !primitive_eq_u64(method, 0) and eof(s) is .Complete {
        put8(method, if method_is(at(s, 32), "HEAD") { 1 } else { 0 });
    }
    return eof(s);
}

pub fn feed(s: u64, p: u64, size: u32, network: bool, dest: u64, alloc: u64) -> HttpResult effects(allocate, foreign) {
    var i = 0;
    while lt_u32(i, size) {
        if finished(s) {
            if network { break; }
            return HttpResult::InvalidMessage;
        }
        let body = !lt_u32(get32(s), 4);
        var n = 0;
        let result = step(s, at(p, i), primitive_sub_u32(size, i), borrow_mut(n));
        if !(result is .Complete) { return result; }
        if body {
            let copied = append(dest, alloc, at(p, i), n);
            if !(copied is .Complete) { return copied; }
        }
        i = primitive_add_u32(i, n);
    }
    return HttpResult::Complete;
}

// Publish the new head only after the entire body succeeds. The old
// prefix stays valid across reallocations, including a failed last chunk.
pub fn commit(s: u64, head: u64, dest: u64, old: u32, result: HttpResult) -> HttpResult effects(allocate, foreign) {
    var outcome = result;
    if outcome is .Complete { outcome = eof(s); }
    if outcome is .Complete { outcome = save_head(head, at(s, 32)); }
    if !(outcome is .Complete) { set_length(get64(dest), old); }
    return outcome;
}

pub fn parse(buffer: u64, response: bool, head_only: bool, head: u64, dest: u64, alloc: u64, limit: u32) -> HttpResult effects(allocate, foreign) {
    let s = unsafe { raw_stack(32824) };
    begin(s, response, head_only, false, limit);
    let old = length(get64(dest));
    let result = feed(s, data(buffer), length(buffer), false, dest, alloc);
    return commit(s, head, dest, old, result);
}
