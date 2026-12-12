use std::bytes::append_byte;
use std::bytes::byte_len;
use std::bytes::clear_bytes;
use std::bytes::empty_byte_buffer;
use std::bytes::release_allocator;
use std::bytes::release_byte_buffer;
use std::bytes::system_allocator;
use std::http::HttpResult;
use std::http::append_header;
use std::http::append_head_bytes;
use std::http::append_method;
use std::http::append_reason;
use std::http::append_target;
use std::http::empty_head;
use std::http::parse_request;
use std::http::parse_response;
use std::http::release_head;
use std::http::status;
use std::http::version;
use std::io::read_byte;
use std::io::read_stdin_to_end;
use std::io::release_stdout;
use std::io::write_bytes_to;
use std::io::write_u32;
use std::io::write_byte;
use std::num::eq_u32;

fn code(result: HttpResult) -> u32 {
    match result {
        .Complete { return 0; }
        .InvalidMessage { return 1; }
        .Truncated { return 2; }
        .HeadTooLarge { return 3; }
        .BodyTooLarge { return 4; }
        .Unsupported { return 5; }
        .AllocationFailed { return 6; }
        .NotFound { return 7; }
        .InvalidState { return 8; }
        .IoError { return 9; }
        .ResolutionFailed { return 10; }
    }
}

fn dump['s, 'b](output: &'s Stdout, buffer: &'b ByteBuffer) -> unit effects(block, foreign, io, nondeterministic) {
    let written = write_bytes_to(output, buffer, 0, byte_len(buffer));
    return unit;
}

// The first two bytes select request/response/HEAD and the body limit.
// Emit the saved fields after clearing the input to check their lifetime.
fn main(output: own Stdout) -> u32 effects(allocate, block, foreign, io, nondeterministic, release) {
    let alloc = system_allocator();
    var wire = empty_byte_buffer();
    var body = empty_byte_buffer();
    var head = empty_head();
    let mode = read_byte();
    let limit = read_byte();
    let read = read_stdin_to_end(borrow_mut(wire), borrow(alloc), 1000000);
    let prefix = append_byte(borrow_mut(body), borrow(alloc), 33);
    var result = 0;
    if eq_u32(mode, 0) {
        result = code(parse_request(borrow(wire), borrow_mut(head), borrow_mut(body), borrow(alloc), limit));
    } else {
        result = code(parse_response(borrow(wire), eq_u32(mode, 2), borrow_mut(head), borrow_mut(body), borrow(alloc), limit));
    }
    clear_bytes(borrow_mut(wire));
    if eq_u32(result, 0) {
        let protocol = version(borrow(head));
        let v = write_byte(if protocol is .Http11 { 11 } else { 10 });
        let s = write_u32(status(borrow(head)));
        let sep = write_byte(0);
        let method = append_method(borrow(head), borrow_mut(wire), borrow(alloc));
        let a = append_byte(borrow_mut(wire), borrow(alloc), 0);
        let target = append_target(borrow(head), borrow_mut(wire), borrow(alloc));
        let b = append_byte(borrow_mut(wire), borrow(alloc), 0);
        let reason = append_reason(borrow(head), borrow_mut(wire), borrow(alloc));
        let c = append_byte(borrow_mut(wire), borrow(alloc), 0);
        let field = append_header(borrow(head), "X-Test", 1, borrow_mut(wire), borrow(alloc));
        let d = append_byte(borrow_mut(wire), borrow(alloc), 0);
        let raw = append_head_bytes(borrow(head), borrow_mut(wire), borrow(alloc));
        if !(raw is .Complete) { result = 20; }
        if eq_u32(mode, 0) {
            if !(method is .Complete and target is .Complete and reason is .NotFound) { result = 21; }
        } else {
            if !(method is .NotFound and target is .NotFound and reason is .Complete) { result = 22; }
        }
        dump(borrow(output), borrow(wire));
    } else {
        if !(version(borrow(head)) is .Unset) { result = 23; }
        if !(append_method(borrow(head), borrow_mut(wire), borrow(alloc)) is .InvalidState) { result = 24; }
    }
    dump(borrow(output), borrow(body));
    release_head(move(head));
    release_byte_buffer(move(wire));
    release_byte_buffer(move(body));
    release_allocator(move(alloc));
    release_stdout(move(output));
    return result;
}
