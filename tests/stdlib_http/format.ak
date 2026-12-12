use std::bytes::append_str;
use std::bytes::byte_len;
use std::bytes::empty_byte_buffer;
use std::bytes::release_allocator;
use std::bytes::release_byte_buffer;
use std::bytes::system_allocator;
use std::http::format_request;
use std::http::format_response;
use std::io::release_stdout;
use std::io::write_bytes_to;
use std::num::eq_u32;

fn run['a, 'o](a: &'a Allocator, output: &'o Stdout) -> u32 effects(allocate, block, foreign, io, nondeterministic, release) {
    var dest = empty_byte_buffer();
    var payload = empty_byte_buffer();
    let empty = empty_byte_buffer();
    var result = 1;
    loop {
        if !(append_str(borrow_mut(dest), a, "prefix") is .Complete) { break; }
        if !(append_str(borrow_mut(payload), a, "a\0b") is .Complete) { break; }
        if !(format_request(borrow_mut(dest), a, "GET", "/", "a,b", "", borrow(empty)) is .InvalidMessage) { break; }
        if !(format_request(borrow_mut(dest), a, "GET", "/", "a", "hOsT: b\r\n", borrow(empty)) is .InvalidMessage) { break; }
        if !(format_request(borrow_mut(dest), a, "POST", "/", "a", "X-Empty:\n", borrow(empty)) is .InvalidMessage) { break; }
        if !(format_request(borrow_mut(dest), a, "CONNECT", "/", "a", "", borrow(empty)) is .Unsupported) { break; }
        if !(format_response(borrow_mut(dest), a, 204, "", "", borrow(payload), false) is .InvalidMessage) { break; }
        if !(format_response(borrow_mut(dest), a, 304, "", "", borrow(payload), true) is .InvalidMessage) { break; }
        if !(format_response(borrow_mut(dest), a, 103, "", "", borrow(empty), false) is .InvalidMessage) { break; }
        if !(format_response(borrow_mut(dest), a, 200, "a\rb", "", borrow(empty), false) is .InvalidMessage) { break; }
        if !(format_response(borrow_mut(dest), a, 200, "", "Transfer-Encoding: chunked\r\n", borrow(empty), false) is .InvalidMessage) { break; }
        if !(format_request(borrow_mut(dest), a, "POST", "/path?q=1", "local", "X-Empty:\r\n", borrow(payload)) is .Complete) { break; }
        if !(format_response(borrow_mut(dest), a, 201, "Created", "", borrow(payload), false) is .Complete) { break; }
        if !(format_response(borrow_mut(dest), a, 200, "", "", borrow(payload), true) is .Complete) { break; }
        if !(format_response(borrow_mut(dest), a, 304, "Not Modified", "", borrow(empty), false) is .Complete) { break; }
        let n = byte_len(borrow(dest));
        if !eq_u32(write_bytes_to(output, borrow(dest), 0, n), n) { break; }
        result = 0;
        break;
    }
    release_byte_buffer(move(payload));
    release_byte_buffer(move(empty));
    release_byte_buffer(move(dest));
    return result;
}

fn main(output: own Stdout) -> u32 effects(allocate, block, foreign, io, nondeterministic, release) {
    let a = system_allocator();
    let result = run(borrow(a), borrow(output));
    release_allocator(move(a));
    release_stdout(move(output));
    return result;
}
