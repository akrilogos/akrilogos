use std::_socket::SocketResult;
use std::_socket::SocketOperation;
use std::http::HttpResult;
use std::num::eq_u32;
use std::num::lt_u32;
use std::num::min_u32;
use std::_raw::raw_stack;
use std::_raw::at;
use std::_raw::get8;
use std::_raw::get32;
use std::_raw::get64;
use std::_raw::put32;
use std::_raw::low;
use std::_raw::failed;
use std::_raw::error_number;
use std::_buffer::data;
use std::_buffer::length;
use std::_socket::open_host;
use std::_socket::save_socket;
use std::_socket::accept_socket;
use std::_socket::port_of;
use std::_socket_os::socket_local;
use std::_socket_os::socket_send;
use std::_socket_os::socket_recv;
use std::_socket_os::socket_close;
use std::_socket_os::socket_shutdown;
use std::_http_parser::begin;
use std::_http_parser::finished;
use std::_http_parser::validate;
use std::_http_parser::feed;
use std::_http_parser::commit;
use std::_http_fields::method_is;

fn open_failure(result: u64) -> HttpResult {
    let code = error_number(result);
    if eq_u32(code, 22) { return HttpResult::InvalidMessage; }
    if eq_u32(code, 12) { return HttpResult::AllocationFailed; }
    if eq_u32(code, 2) { return HttpResult::ResolutionFailed; }
    return HttpResult::IoError;
}

fn socket_result(status: SocketResult) -> HttpResult {
    match status {
        .Complete { return HttpResult::Complete; }
        .InvalidState { return HttpResult::InvalidState; }
        .AllocationFailed { return HttpResult::AllocationFailed; }
        .IoError { return HttpResult::IoError; }
    }
}

fn send_all(fd: u64, buffer: u64) -> HttpResult effects(block, foreign, io, nondeterministic) {
    let size = length(buffer);
    var i = 0;
    while lt_u32(i, size) {
        let count = min_u32(65536, primitive_sub_u32(size, i));
        let n = socket_send(fd, at(data(buffer), i), count, 0, 0);
        if failed(n) or primitive_eq_u64(n, 0) { return HttpResult::IoError; }
        i = primitive_add_u32(i, low(n));
    }
    return HttpResult::Complete;
}

fn receive(fd: u64, response: bool, head_only: bool, head: u64, dest: u64, alloc: u64, limit: u32) -> HttpResult effects(allocate, block, foreign, io, nondeterministic) {
    // Decoder layout is defined in parser.ak.
    let s = unsafe { raw_stack(32824) };
    let block = unsafe { raw_stack(4096) };
    let old = length(get64(dest));
    begin(s, response, head_only, false, limit);
    var result = HttpResult::Complete;
    while !finished(s) {
        let n = socket_recv(fd, block, 4096, 0);
        if failed(n) {
            result = HttpResult::IoError;
            break;
        }
        if primitive_eq_u64(n, 0) { break; }
        result = feed(s, block, low(n), true, dest, alloc);
        if !(result is .Complete) { break; }
    }
    return commit(s, head, dest, old, result);
}

pub fn exchange(host: Str, port: u32, wire: u64, head: u64, dest: u64, alloc: u64, limit: u32) -> HttpResult effects(allocate, block, foreign, io, nondeterministic) {
    let head_only = unsafe { raw_stack(1) };
    let valid = validate(wire, false, false, head_only);
    if !(valid is .Complete) { return valid; }
    let fd = open_host(host, port, SocketOperation::Connect, 0);
    if failed(fd) { return open_failure(fd); }
    var result = send_all(fd, wire);
    if result is .Complete { result = receive(fd, true, eq_u32(get8(head_only), 1), head, dest, alloc, limit); }
    let ignored = socket_close(fd);
    return result;
}

pub fn bind_listener(dest: u64, host: Str, port: u32) -> HttpResult effects(allocate, block, foreign, io, nondeterministic) {
    if !primitive_eq_u64(get64(dest), 0) { return HttpResult::InvalidState; }
    let fd = open_host(host, port, SocketOperation::Listen, 0);
    if failed(fd) { return open_failure(fd); }
    return socket_result(save_socket(dest, fd));
}

pub fn listener_port(listener: u64) -> u32 effects(block, foreign, io, nondeterministic) {
    if primitive_eq_u64(listener, 0) { return 0; }
    let addr = unsafe { raw_stack(32) };
    return if failed(socket_local(get64(listener), addr)) { 0 } else { port_of(addr) };
}

pub fn accept_peer(listener: u64, dest: u64) -> HttpResult effects(allocate, block, foreign, io, nondeterministic) {
    return socket_result(accept_socket(listener, dest));
}

// Connections move from waiting (0) to ready (1) to spent (2).
// Only a validation failure before sending leaves a response retryable.
pub fn read_request(peer: u64, head: u64, dest: u64, alloc: u64, limit: u32) -> HttpResult effects(allocate, block, foreign, io, nondeterministic) {
    if primitive_eq_u64(peer, 0) or !eq_u32(get32(at(peer, 8)), 0) { return HttpResult::InvalidState; }
    let result = receive(get64(peer), false, false, head, dest, alloc, limit);
    if result is .Complete {
        put32(at(peer, 12), if method_is(get64(head), "HEAD") { 1 } else { 0 });
        put32(at(peer, 8), 1);
    } else {
        put32(at(peer, 8), 2);
    }
    return result;
}

pub fn send_response(peer: u64, wire: u64) -> HttpResult effects(block, foreign, io, nondeterministic) {
    if primitive_eq_u64(peer, 0) or !eq_u32(get32(at(peer, 8)), 1) { return HttpResult::InvalidState; }
    let valid = validate(wire, true, eq_u32(get32(at(peer, 12)), 1), 0);
    if !(valid is .Complete) { return valid; }
    put32(at(peer, 8), 2);
    let sent = send_all(get64(peer), wire);
    if !(sent is .Complete) or failed(socket_shutdown(get64(peer))) { return HttpResult::IoError; }
    return HttpResult::Complete;
}
