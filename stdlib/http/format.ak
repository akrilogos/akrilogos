use std::http::HttpResult;
use std::num::eq_u32;
use std::num::lt_u32;
use std::_raw::raw_stack;
use std::_raw::at;
use std::_raw::wide;
use std::_raw::low;
use std::_raw::put8;
use std::_raw::get64;
use std::_raw::move_bytes;
use std::_buffer::data;
use std::_buffer::length;
use std::_buffer::reserve;
use std::_buffer::set_length;
use std::_http_fields::text_size;
use std::_http_fields::text_bytes;
use std::_http_fields::field_text;
use std::_http_fields::visible;
use std::_http_fields::valid_fields;
use std::_http_fields::token;
use std::_http_fields::equal;
use std::_http_fields::find;

// All writes into the temporary head are bounded, including CRLF. Once
// full, keep the overflow marker and leave the destination untouched.
fn write(p: u64, i: u32, text: Str) -> u32 {
    let n = text_size(text);
    if lt_u32(16384, i) or primitive_lt_u64(wide(primitive_sub_u32(16384, i)), n) { return 16385; }
    move_bytes(at(p, i), text_bytes(text), low(n));
    return primitive_add_u32(i, low(n));
}

fn decimal(p: u64, i: u32, value: u32) -> u32 {
    let digits = unsafe { raw_stack(10) };
    var start = 10;
    var rest = value;
    loop {
        start = primitive_sub_u32(start, 1);
        put8(at(digits, start), primitive_add_u32(48, primitive_rem_u32(rest, 10)));
        rest = primitive_div_u32(rest, 10);
        if eq_u32(rest, 0) { break; }
    }
    let end = primitive_add_u32(i, primitive_sub_u32(10, start));
    if lt_u32(16384, end) { return 16385; }
    move_bytes(at(p, i), at(digits, start), primitive_sub_u32(10, start));
    return end;
}

fn finish(dest: u64, alloc: u64, head: u64, start: u32, headers: Str, body: u64, with_length: bool, head_only: bool) -> HttpResult effects(allocate, foreign) {
    var end = write(head, start, "\r\n");
    if with_length {
        end = write(head, end, "Content-Length: ");
        end = decimal(head, end, length(body));
        end = write(head, end, "\r\n");
    }
    end = write(head, end, "Connection: close\r\n");
    end = write(head, end, headers);
    end = write(head, end, "\r\n");
    if lt_u32(16384, end) { return HttpResult::HeadTooLarge; }
    let original = length(get64(dest));
    let count = if head_only { 0 } else { length(body) };
    let total = primitive_add_u64(at(wide(original), end), wide(count));
    if primitive_lt_u64(0xffff_ffff, total) { return HttpResult::BodyTooLarge; }
    if !reserve(dest, alloc, low(total), 0xffff_ffff) { return HttpResult::AllocationFailed; }
    let output = at(data(get64(dest)), original);
    move_bytes(output, head, end);
    if !eq_u32(count, 0) { move_bytes(at(output, end), data(body), count); }
    set_length(get64(dest), low(total));
    return HttpResult::Complete;
}

fn too_long(text: Str) -> bool {
    return primitive_lt_u64(16384, text_size(text));
}

pub fn request(dest: u64, alloc: u64, method: Str, target: Str, host: Str, headers: Str, body: u64) -> HttpResult effects(allocate, foreign) {
    if too_long(method) or too_long(target) or too_long(host) or too_long(headers) { return HttpResult::HeadTooLarge; }
    let m = low(text_size(method));
    let h = low(text_size(host));
    if !token(text_bytes(method), m) or !visible(text_bytes(target), 0, low(text_size(target)))
        or !visible(text_bytes(host), 0, h) or !eq_u32(find(text_bytes(host), 0, h, 44), h)
        or !valid_fields(text_bytes(headers), low(text_size(headers)), true, false) { return HttpResult::InvalidMessage; }
    if equal(text_bytes(method), 0, m, "CONNECT", false) { return HttpResult::Unsupported; }
    let p = unsafe { raw_stack(16384) };
    var end = write(p, 0, method);
    end = write(p, end, " ");
    end = write(p, end, target);
    end = write(p, end, " HTTP/1.1\r\nHost: ");
    end = write(p, end, host);
    return finish(dest, alloc, p, end, headers, body, true, false);
}

pub fn response(dest: u64, alloc: u64, status: u32, reason: Str, headers: Str, body: u64, head_only: bool) -> HttpResult effects(allocate, foreign) {
    if too_long(reason) or too_long(headers) { return HttpResult::HeadTooLarge; }
    let forbidden = eq_u32(status, 204) or eq_u32(status, 304);
    if lt_u32(status, 200) or lt_u32(599, status) or (forbidden and !eq_u32(length(body), 0))
        or !field_text(text_bytes(reason), 0, low(text_size(reason)))
        or !valid_fields(text_bytes(headers), low(text_size(headers)), true, false) { return HttpResult::InvalidMessage; }
    let p = unsafe { raw_stack(16384) };
    var end = write(p, 0, "HTTP/1.1 ");
    end = decimal(p, end, status);
    end = write(p, end, " ");
    end = write(p, end, reason);
    return finish(dest, alloc, p, end, headers, body, !forbidden, head_only);
}
