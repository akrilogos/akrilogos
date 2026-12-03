pub enum HttpResult {
    Complete, InvalidMessage, Truncated, HeadTooLarge, BodyTooLarge,
    Unsupported, AllocationFailed, NotFound, InvalidState, IoError, ResolutionFailed
}

pub enum HttpVersion { Unset, Http10, Http11 }

fn http_result(status: u32) -> HttpResult {
    if primitive_eq_u32(copy(status), 0u32) {
        return HttpResult::Complete;
    } else {}
    if primitive_eq_u32(copy(status), 1u32) {
        return HttpResult::InvalidMessage;
    } else {}
    if primitive_eq_u32(copy(status), 2u32) {
        return HttpResult::Truncated;
    } else {}
    if primitive_eq_u32(copy(status), 3u32) {
        return HttpResult::HeadTooLarge;
    } else {}
    if primitive_eq_u32(copy(status), 4u32) {
        return HttpResult::BodyTooLarge;
    } else {}
    if primitive_eq_u32(copy(status), 5u32) {
        return HttpResult::Unsupported;
    } else {}
    if primitive_eq_u32(copy(status), 6u32) {
        return HttpResult::AllocationFailed;
    } else {}
    if primitive_eq_u32(copy(status), 7u32) {
        return HttpResult::NotFound;
    } else {}
    if primitive_eq_u32(copy(status), 8u32) {
        return HttpResult::InvalidState;
    } else {}
    if primitive_eq_u32(copy(status), 9u32) {
        return HttpResult::IoError;
    } else {}
    return HttpResult::ResolutionFailed;
}

extern "c" fn ak_std_http_empty_head() -> own HttpHead effects(foreign);

pub fn empty_head() -> own HttpHead effects(foreign) {
    return ak_std_http_empty_head();
}

extern "c" fn ak_std_http_release_head(head: own HttpHead) -> unit effects(foreign, release);

pub fn release_head(head: own HttpHead) -> unit effects(foreign, release) {
    ak_std_http_release_head(move(head));
    return unit;
}

extern "c" fn ak_std_http_empty_listener() -> own HttpListener effects(foreign);

pub fn empty_listener() -> own HttpListener effects(foreign) {
    return ak_std_http_empty_listener();
}

extern "c" fn ak_std_http_close_listener(listener: own HttpListener) -> unit effects(block, foreign, io, nondeterministic, release);

pub fn close_listener(listener: own HttpListener) -> unit effects(block, foreign, io, nondeterministic, release) {
    ak_std_http_close_listener(move(listener));
    return unit;
}

extern "c" fn ak_std_http_empty_connection() -> own HttpConnection effects(foreign);

pub fn empty_connection() -> own HttpConnection effects(foreign) {
    return ak_std_http_empty_connection();
}

extern "c" fn ak_std_http_close_connection(connection: own HttpConnection) -> unit effects(block, foreign, io, nondeterministic, release);

pub fn close_connection(connection: own HttpConnection) -> unit effects(block, foreign, io, nondeterministic, release) {
    ak_std_http_close_connection(move(connection));
    return unit;
}

extern "c" fn ak_std_http_version['h](head: &'h HttpHead) -> u32 effects(foreign);

pub fn version['h](head: &'h HttpHead) -> HttpVersion effects(foreign) {
    let code: u32 = ak_std_http_version['h](copy(head));
    if primitive_eq_u32(copy(code), 11u32) {
        return HttpVersion::Http11;
    } else {}
    if primitive_eq_u32(copy(code), 10u32) {
        return HttpVersion::Http10;
    } else {
        return HttpVersion::Unset;
    }
}

extern "c" fn ak_std_http_status['h](head: &'h HttpHead) -> u32 effects(foreign);

pub fn status['h](head: &'h HttpHead) -> u32 effects(foreign) {
    return ak_std_http_status['h](copy(head));
}

extern "c" fn ak_std_http_append_start_field['h, 'o, 'a](head: &'h HttpHead, field: u32, output: &'o mut ByteBuffer, allocator: &'a Allocator) -> u32 effects(allocate, foreign);

pub fn append_method['h, 'o, 'a](head: &'h HttpHead, output: &'o mut ByteBuffer, allocator: &'a Allocator) -> HttpResult effects(allocate, foreign) {
    return http_result(ak_std_http_append_start_field['h, 'o, 'a](copy(head), 0u32, move(output), copy(allocator)));
}

pub fn append_target['h, 'o, 'a](head: &'h HttpHead, output: &'o mut ByteBuffer, allocator: &'a Allocator) -> HttpResult effects(allocate, foreign) {
    return http_result(ak_std_http_append_start_field['h, 'o, 'a](copy(head), 1u32, move(output), copy(allocator)));
}

pub fn append_reason['h, 'o, 'a](head: &'h HttpHead, output: &'o mut ByteBuffer, allocator: &'a Allocator) -> HttpResult effects(allocate, foreign) {
    return http_result(ak_std_http_append_start_field['h, 'o, 'a](copy(head), 2u32, move(output), copy(allocator)));
}

pub fn append_head_bytes['h, 'o, 'a](head: &'h HttpHead, output: &'o mut ByteBuffer, allocator: &'a Allocator) -> HttpResult effects(allocate, foreign) {
    return http_result(ak_std_http_append_start_field['h, 'o, 'a](copy(head), 3u32, move(output), copy(allocator)));
}

extern "c" fn ak_std_http_append_header['h, 'o, 'a](head: &'h HttpHead, name: Str, occurrence: u32, output: &'o mut ByteBuffer, allocator: &'a Allocator) -> u32 effects(allocate, foreign);

pub fn append_header['h, 'o, 'a](head: &'h HttpHead, name: Str, occurrence: u32, output: &'o mut ByteBuffer, allocator: &'a Allocator) -> HttpResult effects(allocate, foreign) {
    return http_result(ak_std_http_append_header['h, 'o, 'a](copy(head), copy(name), copy(occurrence), move(output), copy(allocator)));
}

fn flag(value: bool) -> u32 {
    if copy(value) {
        return 1u32;
    } else {
        return 0u32;
    }
}

extern "c" fn ak_std_http_parse['i, 'h, 'b, 'a](input: &'i ByteBuffer, response: u32, head_only: u32, head: &'h mut HttpHead, body: &'b mut ByteBuffer, allocator: &'a Allocator, limit: u32) -> u32 effects(allocate, foreign);

pub fn parse_request['i, 'h, 'b, 'a](input: &'i ByteBuffer, head: &'h mut HttpHead, body: &'b mut ByteBuffer, allocator: &'a Allocator, limit: u32) -> HttpResult effects(allocate, foreign) {
    return http_result(ak_std_http_parse['i, 'h, 'b, 'a](copy(input), 0u32, 0u32, move(head), move(body), copy(allocator), copy(limit)));
}

pub fn parse_response['i, 'h, 'b, 'a](input: &'i ByteBuffer, head_only: bool, head: &'h mut HttpHead, body: &'b mut ByteBuffer, allocator: &'a Allocator, limit: u32) -> HttpResult effects(allocate, foreign) {
    return http_result(ak_std_http_parse['i, 'h, 'b, 'a](copy(input), 1u32, flag(copy(head_only)), move(head), move(body), copy(allocator), copy(limit)));
}

extern "c" fn ak_std_http_format_request['o, 'a, 'b](output: &'o mut ByteBuffer, allocator: &'a Allocator, method: Str, target: Str, host: Str, headers: Str, body: &'b ByteBuffer) -> u32 effects(allocate, foreign);

pub fn format_request['o, 'a, 'b](output: &'o mut ByteBuffer, allocator: &'a Allocator, method: Str, target: Str, host: Str, headers: Str, body: &'b ByteBuffer) -> HttpResult effects(allocate, foreign) {
    return http_result(ak_std_http_format_request['o, 'a, 'b](move(output), copy(allocator), copy(method), copy(target), copy(host), copy(headers), copy(body)));
}

extern "c" fn ak_std_http_format_response['o, 'a, 'b](output: &'o mut ByteBuffer, allocator: &'a Allocator, status: u32, reason: Str, headers: Str, body: &'b ByteBuffer, head_only: u32) -> u32 effects(allocate, foreign);

pub fn format_response['o, 'a, 'b](output: &'o mut ByteBuffer, allocator: &'a Allocator, status: u32, reason: Str, headers: Str, body: &'b ByteBuffer, head_only: bool) -> HttpResult effects(allocate, foreign) {
    return http_result(ak_std_http_format_response['o, 'a, 'b](move(output), copy(allocator), copy(status), copy(reason), copy(headers), copy(body), flag(copy(head_only))));
}

extern "c" fn ak_std_http_fetch['r, 'h, 'b, 'a](host: Str, port: u32, request: &'r ByteBuffer, head: &'h mut HttpHead, body: &'b mut ByteBuffer, allocator: &'a Allocator, limit: u32) -> u32 effects(allocate, block, foreign, io, nondeterministic);

pub fn fetch['r, 'h, 'b, 'a](host: Str, port: u32, request: &'r ByteBuffer, head: &'h mut HttpHead, body: &'b mut ByteBuffer, allocator: &'a Allocator, limit: u32) -> HttpResult effects(allocate, block, foreign, io, nondeterministic) {
    return http_result(ak_std_http_fetch['r, 'h, 'b, 'a](copy(host), copy(port), copy(request), move(head), move(body), copy(allocator), copy(limit)));
}

extern "c" fn ak_std_http_listen['l](listener: &'l mut HttpListener, host: Str, port: u32) -> u32 effects(allocate, block, foreign, io, nondeterministic);

pub fn listen['l](listener: &'l mut HttpListener, host: Str, port: u32) -> HttpResult effects(allocate, block, foreign, io, nondeterministic) {
    return http_result(ak_std_http_listen['l](move(listener), copy(host), copy(port)));
}

extern "c" fn ak_std_http_local_port['l](listener: &'l HttpListener) -> u32 effects(block, foreign, io, nondeterministic);

pub fn local_port['l](listener: &'l HttpListener) -> u32 effects(block, foreign, io, nondeterministic) {
    return ak_std_http_local_port['l](copy(listener));
}

extern "c" fn ak_std_http_accept['l, 'c](listener: &'l HttpListener, connection: &'c mut HttpConnection) -> u32 effects(allocate, block, foreign, io, nondeterministic);

pub fn accept['l, 'c](listener: &'l HttpListener, connection: &'c mut HttpConnection) -> HttpResult effects(allocate, block, foreign, io, nondeterministic) {
    return http_result(ak_std_http_accept['l, 'c](copy(listener), move(connection)));
}

extern "c" fn ak_std_http_receive_request['c, 'h, 'b, 'a](connection: &'c mut HttpConnection, head: &'h mut HttpHead, body: &'b mut ByteBuffer, allocator: &'a Allocator, limit: u32) -> u32 effects(allocate, block, foreign, io, nondeterministic);

pub fn receive_request['c, 'h, 'b, 'a](connection: &'c mut HttpConnection, head: &'h mut HttpHead, body: &'b mut ByteBuffer, allocator: &'a Allocator, limit: u32) -> HttpResult effects(allocate, block, foreign, io, nondeterministic) {
    return http_result(ak_std_http_receive_request['c, 'h, 'b, 'a](move(connection), move(head), move(body), copy(allocator), copy(limit)));
}

extern "c" fn ak_std_http_respond['c, 'r](connection: &'c mut HttpConnection, response: &'r ByteBuffer) -> u32 effects(block, foreign, io, nondeterministic);

pub fn respond['c, 'r](connection: &'c mut HttpConnection, response: &'r ByteBuffer) -> HttpResult effects(block, foreign, io, nondeterministic) {
    return http_result(ak_std_http_respond['c, 'r](move(connection), copy(response)));
}
