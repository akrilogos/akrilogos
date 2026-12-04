pub enum HttpResult {
    Complete, InvalidMessage, Truncated, HeadTooLarge, BodyTooLarge,
    Unsupported, AllocationFailed, NotFound, InvalidState, IoError, ResolutionFailed
}

pub enum HttpVersion { Unset, Http10, Http11 }

fn http_result(status: u32) -> HttpResult {
    if primitive_eq_u32(status, 0u32) {
        return HttpResult::Complete;
    }
    if primitive_eq_u32(status, 1u32) {
        return HttpResult::InvalidMessage;
    }
    if primitive_eq_u32(status, 2u32) {
        return HttpResult::Truncated;
    }
    if primitive_eq_u32(status, 3u32) {
        return HttpResult::HeadTooLarge;
    }
    if primitive_eq_u32(status, 4u32) {
        return HttpResult::BodyTooLarge;
    }
    if primitive_eq_u32(status, 5u32) {
        return HttpResult::Unsupported;
    }
    if primitive_eq_u32(status, 6u32) {
        return HttpResult::AllocationFailed;
    }
    if primitive_eq_u32(status, 7u32) {
        return HttpResult::NotFound;
    }
    if primitive_eq_u32(status, 8u32) {
        return HttpResult::InvalidState;
    }
    if primitive_eq_u32(status, 9u32) {
        return HttpResult::IoError;
    }
    return HttpResult::ResolutionFailed;
}

extern "c" fn ak_std_http_empty_head() -> own HttpHead effects(foreign);

pub fn empty_head() -> own HttpHead effects(foreign) {
    return unsafe { ak_std_http_empty_head() };
}

extern "c" fn ak_std_http_release_head(head: own HttpHead) -> unit effects(foreign, release);

pub fn release_head(head: own HttpHead) -> unit effects(foreign, release) {
    unsafe { ak_std_http_release_head(move(head)) };
    return unit;
}

extern "c" fn ak_std_http_empty_listener() -> own HttpListener effects(foreign);

pub fn empty_listener() -> own HttpListener effects(foreign) {
    return unsafe { ak_std_http_empty_listener() };
}

extern "c" fn ak_std_http_close_listener(listener: own HttpListener) -> unit effects(block, foreign, io, nondeterministic, release);

pub fn close_listener(listener: own HttpListener) -> unit effects(block, foreign, io, nondeterministic, release) {
    unsafe { ak_std_http_close_listener(move(listener)) };
    return unit;
}

extern "c" fn ak_std_http_empty_connection() -> own HttpConnection effects(foreign);

pub fn empty_connection() -> own HttpConnection effects(foreign) {
    return unsafe { ak_std_http_empty_connection() };
}

extern "c" fn ak_std_http_close_connection(connection: own HttpConnection) -> unit effects(block, foreign, io, nondeterministic, release);

pub fn close_connection(connection: own HttpConnection) -> unit effects(block, foreign, io, nondeterministic, release) {
    unsafe { ak_std_http_close_connection(move(connection)) };
    return unit;
}

extern "c" fn ak_std_http_version['h](head: &'h HttpHead) -> u32 effects(foreign);

pub fn version['h](head: &'h HttpHead) -> HttpVersion effects(foreign) {
    let code = unsafe { ak_std_http_version['h](head) };
    if primitive_eq_u32(code, 11u32) {
        return HttpVersion::Http11;
    }
    if primitive_eq_u32(code, 10u32) {
        return HttpVersion::Http10;
    } else {
        return HttpVersion::Unset;
    }
}

extern "c" fn ak_std_http_status['h](head: &'h HttpHead) -> u32 effects(foreign);

pub fn status['h](head: &'h HttpHead) -> u32 effects(foreign) {
    return unsafe { ak_std_http_status['h](head) };
}

extern "c" fn ak_std_http_append_start_field['h, 'o, 'a](head: &'h HttpHead, field: u32, output: &'o mut ByteBuffer, allocator: &'a Allocator) -> u32 effects(allocate, foreign);

pub fn append_method['h, 'o, 'a](head: &'h HttpHead, output: &'o mut ByteBuffer, allocator: &'a Allocator) -> HttpResult effects(allocate, foreign) {
    return http_result(unsafe { ak_std_http_append_start_field['h, 'o, 'a](head, 0u32, move(output), allocator) });
}

pub fn append_target['h, 'o, 'a](head: &'h HttpHead, output: &'o mut ByteBuffer, allocator: &'a Allocator) -> HttpResult effects(allocate, foreign) {
    return http_result(unsafe { ak_std_http_append_start_field['h, 'o, 'a](head, 1u32, move(output), allocator) });
}

pub fn append_reason['h, 'o, 'a](head: &'h HttpHead, output: &'o mut ByteBuffer, allocator: &'a Allocator) -> HttpResult effects(allocate, foreign) {
    return http_result(unsafe { ak_std_http_append_start_field['h, 'o, 'a](head, 2u32, move(output), allocator) });
}

pub fn append_head_bytes['h, 'o, 'a](head: &'h HttpHead, output: &'o mut ByteBuffer, allocator: &'a Allocator) -> HttpResult effects(allocate, foreign) {
    return http_result(unsafe { ak_std_http_append_start_field['h, 'o, 'a](head, 3u32, move(output), allocator) });
}

extern "c" fn ak_std_http_append_header['h, 'o, 'a](head: &'h HttpHead, name: Str, occurrence: u32, output: &'o mut ByteBuffer, allocator: &'a Allocator) -> u32 effects(allocate, foreign);

pub fn append_header['h, 'o, 'a](head: &'h HttpHead, name: Str, occurrence: u32, output: &'o mut ByteBuffer, allocator: &'a Allocator) -> HttpResult effects(allocate, foreign) {
    return http_result(unsafe { ak_std_http_append_header['h, 'o, 'a](head, name, occurrence, move(output), allocator) });
}

fn flag(value: bool) -> u32 {
    if value {
        return 1u32;
    } else {
        return 0u32;
    }
}

extern "c" fn ak_std_http_parse['i, 'h, 'b, 'a](input: &'i ByteBuffer, response: u32, head_only: u32, head: &'h mut HttpHead, body: &'b mut ByteBuffer, allocator: &'a Allocator, limit: u32) -> u32 effects(allocate, foreign);

pub fn parse_request['i, 'h, 'b, 'a](input: &'i ByteBuffer, head: &'h mut HttpHead, body: &'b mut ByteBuffer, allocator: &'a Allocator, limit: u32) -> HttpResult effects(allocate, foreign) {
    return http_result(unsafe { ak_std_http_parse['i, 'h, 'b, 'a](input, 0u32, 0u32, move(head), move(body), allocator, limit) });
}

pub fn parse_response['i, 'h, 'b, 'a](input: &'i ByteBuffer, head_only: bool, head: &'h mut HttpHead, body: &'b mut ByteBuffer, allocator: &'a Allocator, limit: u32) -> HttpResult effects(allocate, foreign) {
    return http_result(unsafe { ak_std_http_parse['i, 'h, 'b, 'a](input, 1u32, flag(head_only), move(head), move(body), allocator, limit) });
}

extern "c" fn ak_std_http_format_request['o, 'a, 'b](output: &'o mut ByteBuffer, allocator: &'a Allocator, method: Str, target: Str, host: Str, headers: Str, body: &'b ByteBuffer) -> u32 effects(allocate, foreign);

pub fn format_request['o, 'a, 'b](output: &'o mut ByteBuffer, allocator: &'a Allocator, method: Str, target: Str, host: Str, headers: Str, body: &'b ByteBuffer) -> HttpResult effects(allocate, foreign) {
    return http_result(unsafe { ak_std_http_format_request['o, 'a, 'b](move(output), allocator, method, target, host, headers, body) });
}

extern "c" fn ak_std_http_format_response['o, 'a, 'b](output: &'o mut ByteBuffer, allocator: &'a Allocator, status: u32, reason: Str, headers: Str, body: &'b ByteBuffer, head_only: u32) -> u32 effects(allocate, foreign);

pub fn format_response['o, 'a, 'b](output: &'o mut ByteBuffer, allocator: &'a Allocator, status: u32, reason: Str, headers: Str, body: &'b ByteBuffer, head_only: bool) -> HttpResult effects(allocate, foreign) {
    return http_result(unsafe { ak_std_http_format_response['o, 'a, 'b](move(output), allocator, status, reason, headers, body, flag(head_only)) });
}

extern "c" fn ak_std_http_fetch['r, 'h, 'b, 'a](host: Str, port: u32, request: &'r ByteBuffer, head: &'h mut HttpHead, body: &'b mut ByteBuffer, allocator: &'a Allocator, limit: u32) -> u32 effects(allocate, block, foreign, io, nondeterministic);

pub fn fetch['r, 'h, 'b, 'a](host: Str, port: u32, request: &'r ByteBuffer, head: &'h mut HttpHead, body: &'b mut ByteBuffer, allocator: &'a Allocator, limit: u32) -> HttpResult effects(allocate, block, foreign, io, nondeterministic) {
    return http_result(unsafe { ak_std_http_fetch['r, 'h, 'b, 'a](host, port, request, move(head), move(body), allocator, limit) });
}

extern "c" fn ak_std_http_listen['l](listener: &'l mut HttpListener, host: Str, port: u32) -> u32 effects(allocate, block, foreign, io, nondeterministic);

pub fn listen['l](listener: &'l mut HttpListener, host: Str, port: u32) -> HttpResult effects(allocate, block, foreign, io, nondeterministic) {
    return http_result(unsafe { ak_std_http_listen['l](move(listener), host, port) });
}

extern "c" fn ak_std_http_local_port['l](listener: &'l HttpListener) -> u32 effects(block, foreign, io, nondeterministic);

pub fn local_port['l](listener: &'l HttpListener) -> u32 effects(block, foreign, io, nondeterministic) {
    return unsafe { ak_std_http_local_port['l](listener) };
}

extern "c" fn ak_std_http_accept['l, 'c](listener: &'l HttpListener, connection: &'c mut HttpConnection) -> u32 effects(allocate, block, foreign, io, nondeterministic);

pub fn accept['l, 'c](listener: &'l HttpListener, connection: &'c mut HttpConnection) -> HttpResult effects(allocate, block, foreign, io, nondeterministic) {
    return http_result(unsafe { ak_std_http_accept['l, 'c](listener, move(connection)) });
}

extern "c" fn ak_std_http_receive_request['c, 'h, 'b, 'a](connection: &'c mut HttpConnection, head: &'h mut HttpHead, body: &'b mut ByteBuffer, allocator: &'a Allocator, limit: u32) -> u32 effects(allocate, block, foreign, io, nondeterministic);

pub fn receive_request['c, 'h, 'b, 'a](connection: &'c mut HttpConnection, head: &'h mut HttpHead, body: &'b mut ByteBuffer, allocator: &'a Allocator, limit: u32) -> HttpResult effects(allocate, block, foreign, io, nondeterministic) {
    return http_result(unsafe { ak_std_http_receive_request['c, 'h, 'b, 'a](move(connection), move(head), move(body), allocator, limit) });
}

extern "c" fn ak_std_http_respond['c, 'r](connection: &'c mut HttpConnection, response: &'r ByteBuffer) -> u32 effects(block, foreign, io, nondeterministic);

pub fn respond['c, 'r](connection: &'c mut HttpConnection, response: &'r ByteBuffer) -> HttpResult effects(block, foreign, io, nondeterministic) {
    return http_result(unsafe { ak_std_http_respond['c, 'r](move(connection), response) });
}
