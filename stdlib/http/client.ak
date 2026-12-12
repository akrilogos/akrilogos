use std::http::HttpResult;
use std::num::eq_u32;
use std::num::lt_u32;
use std::num::min_u32;
use std::num::max_u32;
use std::_raw::at;
use std::_raw::wide;
use std::_raw::low;
use std::_raw::get8;
use std::_raw::get32;
use std::_raw::get64;
use std::_raw::put8;
use std::_raw::put32;
use std::_raw::put64;
use std::_raw::move_bytes;
use std::_raw::raw_stack;
use std::_os::os_map;
use std::_os::os_unmap;
use std::_once::acquire;
use std::_once::initialized;
use std::_once::publish;
use std::_buffer::data;
use std::_buffer::length;
use std::_buffer::set_length;
use std::_http_fields::text_size;
use std::_http_fields::text_bytes;
use std::_http_fields::head_bytes;
use std::_http_fields::append;
use std::_http_fields::save_head;
use std::_http_fields::equal;
use std::_http_fields::find;
use std::_http_fields::skip_space;
use std::_http_fields::token;
use std::_http_fields::visible;
use std::_http_fields::valid_fields;

// libcurl's stable multi/easy ABI. Only this optional backend imports it.
// All supported targets use 64-bit pointers and size_t. Options use the
// public numeric IDs from curl.h and multi.h, including their type bases.
extern "system" fn curl_global_init(flags: u64) -> u32 effects(foreign);
extern "system" fn curl_version_info(age: u32) -> u64 effects(foreign);
extern "system" fn curl_multi_init() -> u64 effects(foreign);
extern "system" fn curl_multi_cleanup(multi: u64) -> u32 effects(foreign);
extern "system-vararg" fn curl_multi_setopt(multi: u64, option: u32, value: u64) -> u32 effects(foreign);
extern "system" fn curl_multi_add_handle(multi: u64, easy: u64) -> u32 effects(foreign);
extern "system" fn curl_multi_remove_handle(multi: u64, easy: u64) -> u32 effects(foreign);
extern "system" fn curl_multi_perform(multi: u64, running: u64) -> u32 effects(allocate, block, foreign, io, nondeterministic);
extern "system" fn curl_multi_info_read(multi: u64, messages: u64) -> u64 effects(foreign);
extern "system" fn curl_multi_poll(multi: u64, fds: u64, count: u32, timeout: u32, ready: u64) -> u32 effects(block, foreign, io, nondeterministic);
extern "system" fn curl_easy_init() -> u64 effects(foreign);
extern "system" fn curl_easy_cleanup(easy: u64) -> unit effects(foreign);
extern "system-vararg" fn curl_easy_setopt(easy: u64, option: u32, value: u64) -> u32 effects(foreign);
extern "system-vararg" fn curl_easy_getinfo(easy: u64, info: u32, dest: u64) -> u32 effects(foreign);
extern "system" fn curl_slist_append(list: u64, text: u64) -> u64 effects(foreign);
extern "system" fn curl_slist_free_all(list: u64) -> unit effects(foreign);
extern "builtin" fn raw_callback_receive_header() -> u64;
extern "builtin" fn raw_callback_receive_body() -> u64;

fn easy_result(code: u32) -> HttpResult {
    if eq_u32(code, 0) { return HttpResult::Complete; }
    if eq_u32(code, 3) { return HttpResult::InvalidMessage; }
    if eq_u32(code, 18) { return HttpResult::Truncated; }
    if eq_u32(code, 1) or eq_u32(code, 4) { return HttpResult::Unsupported; }
    if eq_u32(code, 27) { return HttpResult::AllocationFailed; }
    if eq_u32(code, 5) or eq_u32(code, 6) { return HttpResult::ResolutionFailed; }
    return HttpResult::IoError;
}

fn multi_result(code: u32) -> HttpResult {
    if eq_u32(code, 0) { return HttpResult::Complete; }
    if eq_u32(code, 3) { return HttpResult::AllocationFailed; }
    return HttpResult::IoError;
}

fn initialize(version: u32) -> HttpResult effects(block, foreign, io, nondeterministic) {
    let guard = acquire(false);
    var result = 0;
    if !initialized(guard) { result = unsafe { curl_global_init(3) }; }
    publish(guard, eq_u32(result, 0));
    if !eq_u32(result, 0) { return easy_result(result); }
    // Only read fields present since CURLVERSION_FIRST.
    let info = unsafe { curl_version_info(0) };
    if primitive_eq_u64(info, 0) { return HttpResult::Unsupported; }
    let release = get32(at(info, 16));
    let features = get32(at(info, 32));
    // AsynchDNS is needed for the transfer timeout to cover resolution.
    if eq_u32(primitive_and_u32(features, 128), 0) { return HttpResult::Unsupported; }
    if eq_u32(version, 20) {
        if lt_u32(release, 0x080a00) or eq_u32(primitive_and_u32(features, 0x10000), 0) { return HttpResult::Unsupported; }
    } else if lt_u32(release, 0x075800) or eq_u32(primitive_and_u32(features, 0x2000000), 0) { return HttpResult::Unsupported; }
    return HttpResult::Complete;
}

fn copy_text(p: u64, text: Str) -> unit {
    let size = low(text_size(text));
    move_bytes(p, text_bytes(text), size);
    return put8(at(p, size), 0);
}

// Client: multi, request list, timeout, protocol, next ID, CA path size
// and an optional NUL-terminated path. Mappings are initially zeroed.
pub fn client_open(dest: u64, version: u32, ca: Str, timeout: u32) -> HttpResult effects(allocate, block, foreign, io, nondeterministic) {
    if !primitive_eq_u64(get64(dest), 0) { return HttpResult::InvalidState; }
    let n = low(text_size(ca));
    if eq_u32(timeout, 0) or primitive_lt_u64(0xffff_ffff, text_size(ca)) or !eq_u32(find(text_bytes(ca), 0, n, 0), n) { return HttpResult::InvalidMessage; }
    if !eq_u32(version, 20) and !eq_u32(version, 30) { return HttpResult::Unsupported; }
    let ready = initialize(version);
    if !(ready is .Complete) { return ready; }
    let client = os_map(at(33, n));
    if primitive_eq_u64(client, 0) { return HttpResult::AllocationFailed; }
    let multi = unsafe { curl_multi_init() };
    if primitive_eq_u64(multi, 0) {
        os_unmap(client, at(33, n));
        return HttpResult::AllocationFailed;
    }
    // CURLMOPT_PIPELINING = CURLPIPE_MULTIPLEX, MAX_HOST_CONNECTIONS = 1.
    var code = unsafe { curl_multi_setopt(multi, 3, 2) };
    if eq_u32(code, 0) { code = unsafe { curl_multi_setopt(multi, 7, 1) }; }
    if !eq_u32(code, 0) {
        let ignored = unsafe { curl_multi_cleanup(multi) };
        os_unmap(client, at(33, n));
        return multi_result(code);
    }
    put64(client, multi);
    put32(at(client, 16), timeout);
    put32(at(client, 20), version);
    put32(at(client, 24), 1);
    put32(at(client, 28), n);
    copy_text(at(client, 32), ca);
    put64(dest, client);
    return HttpResult::Complete;
}

// Request layout: next, easy, header list, body, capacity, length, limit,
// ID, result, head-complete flag, then a head with 16 KiB of wire storage.
// Only this word in the callback context uses a numeric representation.
fn store_result(req: u64, result: HttpResult) -> unit {
    let dest = at(req, 48);
    match result {
        .Complete { return put32(dest, 0); }
        .InvalidMessage { return put32(dest, 1); }
        .Truncated { return put32(dest, 2); }
        .HeadTooLarge { return put32(dest, 3); }
        .BodyTooLarge { return put32(dest, 4); }
        .Unsupported { return put32(dest, 5); }
        .AllocationFailed { return put32(dest, 6); }
        .NotFound { return put32(dest, 7); }
        .InvalidState { return put32(dest, 8); }
        .IoError { return put32(dest, 9); }
        .ResolutionFailed { return put32(dest, 10); }
    }
}

fn request_result(req: u64) -> HttpResult {
    let code = get32(at(req, 48));
    if eq_u32(code, 0) { return HttpResult::Complete; }
    if eq_u32(code, 1) { return HttpResult::InvalidMessage; }
    if eq_u32(code, 2) { return HttpResult::Truncated; }
    if eq_u32(code, 3) { return HttpResult::HeadTooLarge; }
    if eq_u32(code, 4) { return HttpResult::BodyTooLarge; }
    if eq_u32(code, 5) { return HttpResult::Unsupported; }
    if eq_u32(code, 6) { return HttpResult::AllocationFailed; }
    if eq_u32(code, 7) { return HttpResult::NotFound; }
    if eq_u32(code, 8) { return HttpResult::InvalidState; }
    if eq_u32(code, 10) { return HttpResult::ResolutionFailed; }
    return HttpResult::IoError;
}

fn release_easy(req: u64) -> unit effects(foreign) {
    let easy = get64(at(req, 8));
    if !primitive_eq_u64(easy, 0) {
        unsafe { curl_easy_cleanup(easy) };
        put64(at(req, 8), 0);
    }
    unsafe { curl_slist_free_all(get64(at(req, 16))) };
    put64(at(req, 16), 0);
    return unit;
}

fn release_body(req: u64) -> unit effects(foreign) {
    let body = get64(at(req, 24));
    if !primitive_eq_u64(body, 0) {
        os_unmap(body, wide(get32(at(req, 32))));
        put64(at(req, 24), 0);
    }
    return unit;
}

fn release_request(req: u64) -> unit effects(foreign) {
    release_easy(req);
    release_body(req);
    return os_unmap(req, 16464);
}

pub fn client_close(client: u64) -> unit effects(block, foreign, io, nondeterministic, release) {
    if primitive_eq_u64(client, 0) { return unit; }
    let multi = get64(client);
    var req = get64(at(client, 8));
    while !primitive_eq_u64(req, 0) {
        let next = get64(req);
        let easy = get64(at(req, 8));
        if !primitive_eq_u64(easy, 0) {
            let removed = unsafe { curl_multi_remove_handle(multi, easy) };
        }
        release_request(req);
        req = next;
    }
    let ignored = unsafe { curl_multi_cleanup(multi) };
    return os_unmap(client, at(33, get32(at(client, 28))));
}

fn receive_header(bytes: u64, size: u64, count: u64, req: u64) -> u64 {
    let n = primitive_mul_u64(size, count);
    let head = at(req, 56);
    if !primitive_lt_u64(n, 5) and equal(bytes, 0, 5, "HTTP/", false) {
        put32(at(req, 52), 0);
        put32(head, 0);
    }
    // libcurl also sends trailers through this callback.
    if eq_u32(get32(at(req, 52)), 1) { return n; }
    let used = get32(head);
    if primitive_lt_u64(wide(primitive_sub_u32(16384, used)), n) {
        store_result(req, HttpResult::HeadTooLarge);
        return 0;
    }
    move_bytes(at(head_bytes(head), used), bytes, low(n));
    put32(head, primitive_add_u32(used, low(n)));
    if primitive_eq_u64(n, 2) and equal(bytes, 0, 2, "\r\n", false) { put32(at(req, 52), 1); }
    return n;
}

fn receive_body(bytes: u64, size: u64, count: u64, req: u64) -> u64 effects(allocate, foreign) {
    let n = primitive_mul_u64(size, count);
    if primitive_eq_u64(n, 0) { return 0; }
    let used = get32(at(req, 36));
    let limit = get32(at(req, 40));
    if primitive_lt_u64(wide(primitive_sub_u32(limit, used)), n) {
        store_result(req, HttpResult::BodyTooLarge);
        return 0;
    }
    let total = primitive_add_u32(used, low(n));
    let capacity = get32(at(req, 32));
    if lt_u32(capacity, total) {
        let doubled = if lt_u32(primitive_div_u32(limit, 2), capacity) { limit } else { primitive_mul_u32(capacity, 2) };
        let next = min_u32(limit, max_u32(4096, max_u32(doubled, total)));
        let fresh = os_map(wide(next));
        if primitive_eq_u64(fresh, 0) {
            store_result(req, HttpResult::AllocationFailed);
            return 0;
        }
        if !eq_u32(used, 0) { move_bytes(fresh, get64(at(req, 24)), used); }
        release_body(req);
        put64(at(req, 24), fresh);
        put32(at(req, 32), next);
    }
    move_bytes(at(get64(at(req, 24)), used), bytes, low(n));
    put32(at(req, 36), total);
    return n;
}

fn add_header(req: u64, line: u64) -> bool effects(foreign) {
    let headers = unsafe { curl_slist_append(get64(at(req, 16)), line) };
    if primitive_eq_u64(headers, 0) { return false; }
    put64(at(req, 16), headers);
    return true;
}

fn copy_headers(req: u64, headers: Str, line: u64) -> bool effects(foreign) {
    let p = text_bytes(headers);
    let n = low(text_size(headers));
    var i = 0;
    while lt_u32(i, n) {
        let lf = find(p, i, n, 10);
        let end = primitive_sub_u32(lf, 1);
        let colon = find(p, i, end, 58);
        if eq_u32(skip_space(p, primitive_add_u32(colon, 1), end), end) {
            // A semicolon is libcurl's syntax for an empty field value.
            let size = primitive_sub_u32(colon, i);
            move_bytes(line, at(p, i), size);
            put8(at(line, size), 59);
            put8(at(line, primitive_add_u32(size, 1)), 0);
        } else {
            let size = primitive_sub_u32(end, i);
            move_bytes(line, at(p, i), size);
            put8(at(line, size), 0);
        }
        if !add_header(req, line) { return false; }
        i = primitive_add_u32(lf, 1);
    }
    return add_header(req, text_bytes("Expect:\0"));
}

fn option(easy: u64, code: u32, key: u32, value: u64) -> u32 effects(foreign) {
    if !eq_u32(code, 0) { return code; }
    return unsafe { curl_easy_setopt(easy, key, value) };
}

fn configure(client: u64, req: u64, url: Str, method: Str, headers: Str, body: u64) -> HttpResult effects(allocate, foreign) {
    let easy = unsafe { curl_easy_init() };
    if primitive_eq_u64(easy, 0) { return HttpResult::AllocationFailed; }
    put64(at(req, 8), easy);
    // curl_slist_append and these string options each copy the input.
    let tmp = unsafe { raw_stack(16385) };
    if !copy_headers(req, headers, tmp) { return HttpResult::AllocationFailed; }
    copy_text(tmp, url);
    let protocol = if eq_u32(get32(at(client, 20)), 20) { 5u64 } else { 31u64 };
    var code = option(easy, 0, 10103, req); // PRIVATE
    code = option(easy, code, 10318, text_bytes("https\0")); // PROTOCOLS_STR
    code = option(easy, code, 10002, tmp); // URL
    code = option(easy, code, 278, 1); // DISALLOW_USERNAME_IN_URL
    code = option(easy, code, 234, 1); // PATH_AS_IS
    code = option(easy, code, 84, protocol); // HTTP_VERSION
    code = option(easy, code, 237, 1); // PIPEWAIT
    code = option(easy, code, 99, 1); // NOSIGNAL
    code = option(easy, code, 155, wide(get32(at(client, 16)))); // TIMEOUT_MS
    code = option(easy, code, 265, 1); // SUPPRESS_CONNECT_HEADERS
    if !eq_u32(get32(at(client, 28)), 0) { code = option(easy, code, 10065, at(client, 32)); } // CAINFO
    code = option(easy, code, 10023, get64(at(req, 16))); // HTTPHEADER
    code = option(easy, code, 158, 0); // HTTP_CONTENT_DECODING
    code = option(easy, code, 20079, unsafe { raw_callback_receive_header() });
    code = option(easy, code, 10029, req); // HEADERDATA
    code = option(easy, code, 20011, unsafe { raw_callback_receive_body() });
    code = option(easy, code, 10001, req); // WRITEDATA
    let n = length(body);
    let m = low(text_size(method));
    if equal(text_bytes(method), 0, m, "HEAD", false) {
        if !eq_u32(n, 0) { return HttpResult::InvalidMessage; }
        code = option(easy, code, 44, 1); // NOBODY
    } else if !eq_u32(n, 0) or equal(text_bytes(method), 0, m, "POST", false) {
        code = option(easy, code, 30120, wide(n)); // POSTFIELDSIZE_LARGE
        code = option(easy, code, 10165, if eq_u32(n, 0) { text_bytes("\0") } else { data(body) }); // COPYPOSTFIELDS
    }
    copy_text(tmp, method);
    return easy_result(option(easy, code, 10036, tmp)); // CUSTOMREQUEST
}

pub fn client_queue['i](client: u64, url: Str, method: Str, headers: Str, body: u64, limit: u32, id: &'i mut u32) -> HttpResult effects(allocate, foreign) {
    if primitive_eq_u64(client, 0) or eq_u32(get32(at(client, 24)), 0) { return HttpResult::InvalidState; }
    let u = text_size(url);
    let m = text_size(method);
    let h = text_size(headers);
    if primitive_lt_u64(16384, u) or primitive_lt_u64(16384, m) or primitive_lt_u64(16384, h)
        or primitive_lt_u64(16384, primitive_add_u64(primitive_add_u64(u, m), h)) { return HttpResult::HeadTooLarge; }
    if !visible(text_bytes(url), 0, low(u)) or !token(text_bytes(method), low(m))
        or !valid_fields(text_bytes(headers), low(h), true, true) { return HttpResult::InvalidMessage; }
    if equal(text_bytes(method), 0, low(m), "CONNECT", false) { return HttpResult::Unsupported; }
    let req = os_map(16464);
    if primitive_eq_u64(req, 0) { return HttpResult::AllocationFailed; }
    put32(at(req, 40), limit);
    var result = configure(client, req, url, method, headers, body);
    if result is .Complete {
        result = multi_result(unsafe { curl_multi_add_handle(get64(client), get64(at(req, 8))) });
    }
    if !(result is .Complete) {
        release_request(req);
        return result;
    }
    let next = get32(at(client, 24));
    put32(at(req, 44), next);
    put32(at(client, 24), primitive_add_u32(next, 1));
    put64(req, get64(at(client, 8)));
    put64(at(client, 8), req);
    *id = next;
    return HttpResult::Complete;
}

fn response_head(req: u64, version: u32) -> HttpResult effects(foreign) {
    let easy = get64(at(req, 8));
    let out = unsafe { raw_stack(8) };
    // CURLINFO_HTTP_VERSION and CURLINFO_RESPONSE_CODE return C longs.
    // Both values fit the low 32 bits on all supported targets.
    if !eq_u32(unsafe { curl_easy_getinfo(easy, 0x20002e, out) }, 0) { return HttpResult::IoError; }
    if !eq_u32(get32(out), if eq_u32(version, 20) { 3 } else { 30 }) { return HttpResult::Unsupported; }
    if eq_u32(get32(at(req, 52)), 0) { return HttpResult::Truncated; }
    if !eq_u32(unsafe { curl_easy_getinfo(easy, 0x200002, out) }, 0) { return HttpResult::IoError; }
    let status = get32(out);
    let head = at(req, 56);
    let p = head_bytes(head);
    let n = get32(head);
    let lf = find(p, 0, n, 10);
    if lt_u32(status, 200) or lt_u32(599, status) or eq_u32(lf, 0)
        or lt_u32(primitive_sub_u32(n, lf), 3) or !eq_u32(get8(at(p, primitive_sub_u32(lf, 1))), 13) { return HttpResult::InvalidMessage; }
    let start = primitive_add_u32(lf, 1);
    if !valid_fields(at(p, start), primitive_sub_u32(primitive_sub_u32(n, start), 2), false, true) { return HttpResult::InvalidMessage; }
    put32(at(head, 4), start);
    put32(at(head, 8), version);
    put32(at(head, 12), status);
    return HttpResult::Complete;
}

fn finish_request(client: u64, req: u64, result: HttpResult) -> unit effects(foreign) {
    // Preserve callback errors that are more specific than CURLE_WRITE_ERROR.
    var outcome = request_result(req);
    if outcome is .Complete { outcome = result; }
    if outcome is .Complete { outcome = response_head(req, get32(at(client, 20))); }
    store_result(req, outcome);
    let removed = unsafe { curl_multi_remove_handle(get64(client), get64(at(req, 8))) };
    release_easy(req);
    if !(outcome is .Complete) { release_body(req); }
    return unit;
}

pub fn client_perform(client: u64) -> HttpResult effects(allocate, block, foreign, io, nondeterministic) {
    if primitive_eq_u64(client, 0) { return HttpResult::InvalidState; }
    let multi = get64(client);
    let running = unsafe { raw_stack(4) };
    let messages = unsafe { raw_stack(4) };
    let context = unsafe { raw_stack(8) };
    var code = 0;
    loop {
        code = unsafe { curl_multi_perform(multi, running) };
        loop {
            let msg = unsafe { curl_multi_info_read(multi, messages) };
            if primitive_eq_u64(msg, 0) { break; }
            // CURLMsg: message tag, easy handle, result union.
            if eq_u32(get32(msg), 1) {
                let easy = get64(at(msg, 8));
                if !eq_u32(unsafe { curl_easy_getinfo(easy, 0x100015, context) }, 0) {
                    code = 4;
                    break;
                }
                finish_request(client, get64(context), easy_result(get32(at(msg, 16))));
            }
        }
        if !eq_u32(code, 0) or eq_u32(get32(running), 0) { break; }
        code = unsafe { curl_multi_poll(multi, 0, 0, 1000, 0) };
        if !eq_u32(code, 0) { break; }
    }
    if !eq_u32(code, 0) {
        var req = get64(at(client, 8));
        while !primitive_eq_u64(req, 0) {
            if !primitive_eq_u64(get64(at(req, 8)), 0) { finish_request(client, req, multi_result(code)); }
            req = get64(req);
        }
    }
    return multi_result(code);
}

pub fn client_take(client: u64, id: u32, head: u64, dest: u64, alloc: u64) -> HttpResult effects(allocate, foreign) {
    if primitive_eq_u64(client, 0) { return HttpResult::InvalidState; }
    var link = at(client, 8);
    while !primitive_eq_u64(get64(link), 0) and !eq_u32(get32(at(get64(link), 44)), id) {
        link = get64(link);
    }
    let req = get64(link);
    if primitive_eq_u64(req, 0) { return HttpResult::NotFound; }
    if !primitive_eq_u64(get64(at(req, 8)), 0) { return HttpResult::InvalidState; }
    let result = request_result(req);
    if result is .Complete {
        // Preserve both outputs and the queued result if either copy fails.
        let old = length(get64(dest));
        let copied = append(dest, alloc, get64(at(req, 24)), get32(at(req, 36)));
        if !(copied is .Complete) { return copied; }
        if !(save_head(head, at(req, 56)) is .Complete) {
            set_length(get64(dest), old);
            return HttpResult::AllocationFailed;
        }
    }
    put64(link, get64(req));
    release_request(req);
    return result;
}
