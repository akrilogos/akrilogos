// Optional public API appended to std::http when a session function
// is imported. Keep libcurl declarations out of HTTP/1.x LLVM modules.
use std::_http_client::client_open;
use std::_http_client::client_close;
use std::_http_client::client_queue;
use std::_http_client::client_perform;
use std::_http_client::client_take;

extern "builtin" fn raw_own_client(p: u64) -> own HttpClient;
extern "builtin" fn raw_addr_owned_client(client: own HttpClient) -> u64;
extern "builtin" fn raw_addr_client_slot['c](client: &'c mut HttpClient) -> u64;

pub fn empty_client() -> own HttpClient effects(foreign) {
    return unsafe { raw_own_client(0) };
}

pub fn close_client(client: own HttpClient) -> unit effects(block, foreign, io, nondeterministic, release) {
    return client_close(unsafe { raw_addr_owned_client(move(client)) });
}

fn client_protocol(protocol: HttpVersion) -> u32 {
    match protocol {
        .Http2 { return 20u32; }
        .Http3 { return 30u32; }
        .Unset { return 0u32; }
        .Http10 { return 10u32; }
        .Http11 { return 11u32; }
    }
}

pub fn open_client['c](client: &'c mut HttpClient, protocol: HttpVersion, ca_file: Str, timeout_ms: u32) -> HttpResult effects(allocate, block, foreign, io, nondeterministic) {
    return client_open(unsafe { raw_addr_client_slot(move(client)) }, client_protocol(protocol), ca_file, timeout_ms);
}

pub fn queue_request['c, 'b, 'i](client: &'c mut HttpClient, url: Str, method: Str, headers: Str, body: &'b ByteBuffer, limit: u32, id: &'i mut u32) -> HttpResult effects(allocate, foreign) {
    return client_queue(get64(unsafe { raw_addr_client_slot(move(client)) }), url, method, headers, address(body), limit, move(id));
}

pub fn perform_requests['c](client: &'c mut HttpClient) -> HttpResult effects(allocate, block, foreign, io, nondeterministic) {
    return client_perform(get64(unsafe { raw_addr_client_slot(move(client)) }));
}

pub fn take_response['c, 'h, 'b, 'a](client: &'c mut HttpClient, id: u32, head: &'h mut HttpHead, body: &'b mut ByteBuffer, allocator: &'a Allocator) -> HttpResult effects(allocate, foreign) {
    return client_take(get64(unsafe { raw_addr_client_slot(move(client)) }), id, unsafe { raw_addr_head_slot(move(head)) }, slot(move(body)), allocation(allocator));
}
