use std::_raw::get64;
use std::_socket::close_handle;
use std::_http_tcp::exchange;
use std::_http_tcp::bind_listener;
use std::_http_tcp::listener_port;
use std::_http_tcp::accept_peer;
use std::_http_tcp::read_request;
use std::_http_tcp::send_response;
use std::_buffer::address;
use std::_buffer::allocation;
use std::_buffer::slot;
use std::_http_fields::head_version;
use std::_http_fields::head_status;
use std::_http_fields::discard_head;
use std::_http_fields::start_field;
use std::_http_fields::header_value;
use std::_http_parser::parse;
use std::_http_format::request;
use std::_http_format::response;

extern "builtin" fn raw_own_head(p: u64) -> own HttpHead;
extern "builtin" fn raw_addr_owned_head(head: own HttpHead) -> u64;
extern "builtin" fn raw_addr_head['h](head: &'h HttpHead) -> u64;
extern "builtin" fn raw_addr_head_slot['h](head: &'h mut HttpHead) -> u64;

fn saved['h](head: &'h HttpHead) -> u64 {
    return get64(unsafe { raw_addr_head(head) });
}

pub enum HttpResult {
    Complete, InvalidMessage, Truncated, HeadTooLarge, BodyTooLarge,
    Unsupported, AllocationFailed, NotFound, InvalidState, IoError, ResolutionFailed
}

pub enum HttpVersion { Unset, Http10, Http11, Http2, Http3 }

pub fn empty_head() -> own HttpHead effects(foreign) {
    return unsafe { raw_own_head(0) };
}

pub fn release_head(head: own HttpHead) -> unit effects(foreign, release) {
    return discard_head(unsafe { raw_addr_owned_head(move(head)) });
}

extern "builtin" fn raw_addr_listener['r](value: &'r HttpListener) -> u64;
extern "builtin" fn raw_own_listener(p: u64) -> own HttpListener;
extern "builtin" fn raw_addr_owned_listener(value: own HttpListener) -> u64;
extern "builtin" fn raw_addr_listener_slot['r](value: &'r mut HttpListener) -> u64;

pub fn empty_listener() -> own HttpListener effects(foreign) {
    return unsafe { raw_own_listener(0) };
}

pub fn close_listener(listener: own HttpListener) -> unit effects(block, foreign, io, nondeterministic, release) {
    let ignored = close_handle(unsafe { raw_addr_owned_listener(move(listener)) });
    return unit;
}

extern "builtin" fn raw_own_connection(p: u64) -> own HttpConnection;
extern "builtin" fn raw_addr_owned_connection(value: own HttpConnection) -> u64;
extern "builtin" fn raw_addr_connection_slot['r](value: &'r mut HttpConnection) -> u64;

pub fn empty_connection() -> own HttpConnection effects(foreign) {
    return unsafe { raw_own_connection(0) };
}

pub fn close_connection(connection: own HttpConnection) -> unit effects(block, foreign, io, nondeterministic, release) {
    let ignored = close_handle(unsafe { raw_addr_owned_connection(move(connection)) });
    return unit;
}

pub fn version['h](head: &'h HttpHead) -> HttpVersion effects(foreign) {
    let code = head_version(saved(head));
    if primitive_eq_u32(code, 30) {
        return HttpVersion::Http3;
    }
    if primitive_eq_u32(code, 20) {
        return HttpVersion::Http2;
    }
    if primitive_eq_u32(code, 11) {
        return HttpVersion::Http11;
    }
    if primitive_eq_u32(code, 10) {
        return HttpVersion::Http10;
    } else {
        return HttpVersion::Unset;
    }
}

pub fn status['h](head: &'h HttpHead) -> u32 effects(foreign) {
    return head_status(saved(head));
}

pub fn append_method['h, 'o, 'a](head: &'h HttpHead, output: &'o mut ByteBuffer, allocator: &'a Allocator) -> HttpResult effects(allocate, foreign) {
    return start_field(saved(head), 0, slot(move(output)), allocation(allocator));
}

pub fn append_target['h, 'o, 'a](head: &'h HttpHead, output: &'o mut ByteBuffer, allocator: &'a Allocator) -> HttpResult effects(allocate, foreign) {
    return start_field(saved(head), 1, slot(move(output)), allocation(allocator));
}

pub fn append_reason['h, 'o, 'a](head: &'h HttpHead, output: &'o mut ByteBuffer, allocator: &'a Allocator) -> HttpResult effects(allocate, foreign) {
    return start_field(saved(head), 2, slot(move(output)), allocation(allocator));
}

pub fn append_head_bytes['h, 'o, 'a](head: &'h HttpHead, output: &'o mut ByteBuffer, allocator: &'a Allocator) -> HttpResult effects(allocate, foreign) {
    return start_field(saved(head), 3, slot(move(output)), allocation(allocator));
}

pub fn append_header['h, 'o, 'a](head: &'h HttpHead, name: Str, occurrence: u32, output: &'o mut ByteBuffer, allocator: &'a Allocator) -> HttpResult effects(allocate, foreign) {
    return header_value(saved(head), name, occurrence, slot(move(output)), allocation(allocator));
}

pub fn parse_request['i, 'h, 'b, 'a](input: &'i ByteBuffer, head: &'h mut HttpHead, body: &'b mut ByteBuffer, allocator: &'a Allocator, limit: u32) -> HttpResult effects(allocate, foreign) {
    return parse(address(input), false, false, unsafe { raw_addr_head_slot(move(head)) }, slot(move(body)), allocation(allocator), limit);
}

pub fn parse_response['i, 'h, 'b, 'a](input: &'i ByteBuffer, head_only: bool, head: &'h mut HttpHead, body: &'b mut ByteBuffer, allocator: &'a Allocator, limit: u32) -> HttpResult effects(allocate, foreign) {
    return parse(address(input), true, head_only, unsafe { raw_addr_head_slot(move(head)) }, slot(move(body)), allocation(allocator), limit);
}

pub fn format_request['o, 'a, 'b](output: &'o mut ByteBuffer, allocator: &'a Allocator, method: Str, target: Str, host: Str, headers: Str, body: &'b ByteBuffer) -> HttpResult effects(allocate, foreign) {
    return request(slot(move(output)), allocation(allocator), method, target, host, headers, address(body));
}

pub fn format_response['o, 'a, 'b](output: &'o mut ByteBuffer, allocator: &'a Allocator, status: u32, reason: Str, headers: Str, body: &'b ByteBuffer, head_only: bool) -> HttpResult effects(allocate, foreign) {
    return response(slot(move(output)), allocation(allocator), status, reason, headers, address(body), head_only);
}

pub fn fetch['r, 'h, 'b, 'a](host: Str, port: u32, request: &'r ByteBuffer, head: &'h mut HttpHead, body: &'b mut ByteBuffer, allocator: &'a Allocator, limit: u32) -> HttpResult effects(allocate, block, foreign, io, nondeterministic) {
    return exchange(host, port, address(request), unsafe { raw_addr_head_slot(move(head)) }, slot(move(body)), allocation(allocator), limit);
}

pub fn listen['l](listener: &'l mut HttpListener, host: Str, port: u32) -> HttpResult effects(allocate, block, foreign, io, nondeterministic) {
    return bind_listener(unsafe { raw_addr_listener_slot(move(listener)) }, host, port);
}

pub fn local_port['l](listener: &'l HttpListener) -> u32 effects(block, foreign, io, nondeterministic) {
    return listener_port(get64(unsafe { raw_addr_listener(listener) }));
}

pub fn accept['l, 'c](listener: &'l HttpListener, connection: &'c mut HttpConnection) -> HttpResult effects(allocate, block, foreign, io, nondeterministic) {
    return accept_peer(get64(unsafe { raw_addr_listener(listener) }), unsafe { raw_addr_connection_slot(move(connection)) });
}

pub fn receive_request['c, 'h, 'b, 'a](connection: &'c mut HttpConnection, head: &'h mut HttpHead, body: &'b mut ByteBuffer, allocator: &'a Allocator, limit: u32) -> HttpResult effects(allocate, block, foreign, io, nondeterministic) {
    return read_request(get64(unsafe { raw_addr_connection_slot(move(connection)) }), unsafe { raw_addr_head_slot(move(head)) }, slot(move(body)), allocation(allocator), limit);
}

pub fn respond['c, 'r](connection: &'c mut HttpConnection, response: &'r ByteBuffer) -> HttpResult effects(block, foreign, io, nondeterministic) {
    return send_response(get64(unsafe { raw_addr_connection_slot(move(connection)) }), address(response));
}
