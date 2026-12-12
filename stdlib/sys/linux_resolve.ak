use std::_socket::SocketOperation;
use std::num::eq_u32;
use std::num::lt_u32;
use std::num::min_u32;
use std::num::max_u32;
use std::ascii::is_ascii_digit;
use std::ascii::is_ascii_whitespace;
use std::ascii::to_ascii_lowercase;
use std::_raw::at;
use std::_raw::low;
use std::_raw::wide;
use std::_raw::text_address;
use std::_raw::raw_stack;
use std::_raw::get8;
use std::_raw::get32;
use std::_raw::get64;
use std::_raw::put8;
use std::_raw::put32;
use std::_raw::put64;
use std::_raw::failure;
use std::_raw::failed;
use std::_raw::move_bytes;
use std::_raw::fill_bytes;
use std::_os::os_open;
use std::_os::os_read;
use std::_os::os_close;
use std::_ip::numeric;
use std::_ip::endpoint;
use std::_dns::query_dns;
use std::_socket::try_address;

fn word(p: u64, start: u32, end: u32) -> u32 {
    var i = start;
    while lt_u32(i, end) and is_ascii_whitespace(get8(at(p, i))) { i = primitive_add_u32(i, 1); }
    return i;
}

fn stop(p: u64, start: u32, end: u32) -> u32 {
    var i = start;
    while lt_u32(i, end) and !is_ascii_whitespace(get8(at(p, i))) { i = primitive_add_u32(i, 1); }
    return i;
}

fn same(a: u64, b: u64, n: u32) -> bool {
    var i = 0;
    while lt_u32(i, n) {
        if !eq_u32(to_ascii_lowercase(get8(at(a, i))), to_ascii_lowercase(get8(at(b, i)))) { return false; }
        i = primitive_add_u32(i, 1);
    }
    return true;
}

fn matches(p: u64, n: u32, text: Str) -> bool {
    let t = text_address(text);
    return primitive_eq_u64(wide(n), get64(t)) and same(p, at(t, 8), n);
}

// Read complete words across block boundaries. A host name is at most
// 255 bytes, but one address may have an arbitrarily long list of aliases.
fn hosts(name: u64, size: u32, port: u32, op: SocketOperation) -> u64 effects(block, foreign, io, nondeterministic) {
    let fd = os_open(at(text_address("/etc/hosts\0"), 8), 0);
    if failed(fd) { return failure(2); }
    let block = unsafe { raw_stack(4096) };
    let token = unsafe { raw_stack(256) };
    let addr = unsafe { raw_stack(32) };
    var used = 0;
    var overlong = false;
    var have_address = false;
    var skip = false;
    var result = failure(2);
    loop {
        let n = os_read(fd, block, 4096);
        if primitive_eq_u64(n, failure(4)) { continue; }
        if failed(n) { break; }
        // A file may end without a newline. Treat EOF as a final LF.
        let count = if eq_u32(low(n), 0) { 1 } else { low(n) };
        var i = 0;
        while lt_u32(i, count) {
            let b = if eq_u32(low(n), 0) { 10 } else { get8(at(block, i)) };
            if !skip {
                if is_ascii_whitespace(b) or eq_u32(b, 35) {
                    if !eq_u32(used, 0) and !overlong {
                        if !have_address {
                            have_address = numeric(token, used, port, addr);
                            skip = !have_address;
                        } else if eq_u32(used, size) and same(token, name, size) {
                            result = try_address(addr, op);
                            if !failed(result) { break; }
                            skip = true;
                        }
                        used = 0;
                    }
                    overlong = false;
                    if eq_u32(b, 35) { skip = true; }
                } else if !overlong {
                    if lt_u32(used, 255) {
                        put8(at(token, used), b);
                        used = primitive_add_u32(used, 1);
                    } else {
                        overlong = true;
                        used = 0;
                    }
                }
            }
            if eq_u32(b, 10) {
                have_address = false;
                skip = false;
            }
            i = primitive_add_u32(i, 1);
        }
        if !failed(result) or eq_u32(low(n), 0) { break; }
    }
    let ignored = os_close(fd);
    return result;
}

// Up to three resolvers, timeout, attempts, ndots, flags and a borrowed
// search list pointing into the configuration buffer.
fn option(config: u64, p: u64, size: u32) -> unit {
    if matches(p, size, "use-vc") { put8(at(config, 16), 1); }
    if matches(p, size, "no-aaaa") { put8(at(config, 17), 1); }
    var i = 0;
    while lt_u32(i, size) and !eq_u32(get8(at(p, i)), 58) { i = primitive_add_u32(i, 1); }
    let key = i;
    i = primitive_add_u32(i, 1);
    if !lt_u32(i, size) { return unit; }
    var value = 0;
    while lt_u32(i, size) {
        let b = get8(at(p, i));
        if !is_ascii_digit(b) { return unit; }
        value = min_u32(100, primitive_add_u32(primitive_mul_u32(value, 10), primitive_sub_u32(b, 48)));
        i = primitive_add_u32(i, 1);
    }
    if matches(p, key, "timeout") { put32(at(config, 4), max_u32(1, min_u32(30, value))); }
    if matches(p, key, "attempts") { put32(at(config, 8), max_u32(1, min_u32(5, value))); }
    if matches(p, key, "ndots") { put32(at(config, 12), min_u32(15, value)); }
    return unit;
}

fn server(config: u64, index: u32) -> u64 {
    return at(at(config, 32), primitive_mul_u32(32, index));
}

fn config_line(config: u64, line: u64, n: u32) -> unit effects(block, foreign, io, nondeterministic) {
    let start = word(line, 0, n);
    let end = stop(line, start, n);
    let key = at(line, start);
    let len = primitive_sub_u32(end, start);
    var i = word(line, end, n);
    if eq_u32(i, n) { return unit; }
    if matches(key, len, "nameserver") {
        let count = get32(config);
        let size = primitive_sub_u32(stop(line, i, n), i);
        if lt_u32(count, 3) and numeric(at(line, i), size, 53, server(config, count)) {
            put32(config, primitive_add_u32(count, 1));
        }
    } else if matches(key, len, "options") {
        while lt_u32(i, n) {
            let last = stop(line, i, n);
            option(config, at(line, i), primitive_sub_u32(last, i));
            i = word(line, last, n);
        }
    } else if matches(key, len, "search") or matches(key, len, "domain") {
        put64(at(config, 24), at(line, i));
        put32(at(config, 20), primitive_sub_u32(n, i));
    }
    return unit;
}

fn settings(config: u64, text: u64) -> unit effects(block, foreign, io, nondeterministic) {
    fill_bytes(config, 0, 128);
    put32(at(config, 4), 5);
    put32(at(config, 8), 2);
    put32(at(config, 12), 1);
    let fd = os_open(at(text_address("/etc/resolv.conf\0"), 8), 0);
    var n = 0;
    if !failed(fd) {
        while lt_u32(n, 8192) {
            let count = os_read(fd, at(text, n), primitive_sub_u32(8192, n));
            if primitive_eq_u64(count, failure(4)) { continue; }
            if failed(count) or primitive_eq_u64(count, 0) { break; }
            n = primitive_add_u32(n, low(count));
        }
        let ignored = os_close(fd);
    }
    var i = 0;
    while lt_u32(i, n) {
        let start = i;
        while lt_u32(i, n) {
            let b = get8(at(text, i));
            if eq_u32(b, 10) or eq_u32(b, 35) or eq_u32(b, 59) { break; }
            i = primitive_add_u32(i, 1);
        }
        config_line(config, at(text, start), primitive_sub_u32(i, start));
        while lt_u32(i, n) and !eq_u32(get8(at(text, i)), 10) { i = primitive_add_u32(i, 1); }
        i = primitive_add_u32(i, 1);
    }
    if eq_u32(get32(config), 0) {
        let addr = server(config, 0);
        endpoint(addr, true, 53);
        put8(at(addr, 4), 127);
        put8(at(addr, 7), 1);
        put32(config, 1);
    }
    return unit;
}

fn query(config: u64, name: u64, size: u32, kind: u32, port: u32, op: SocketOperation) -> u64 effects(block, foreign, io, nondeterministic) {
    let tcp = eq_u32(get8(at(config, 16)), 1);
    var attempt = 0;
    while lt_u32(attempt, get32(at(config, 8))) {
        var i = 0;
        while lt_u32(i, get32(config)) {
            let result = query_dns(server(config, i), get32(at(config, 4)), name, size, kind, port, op, tcp);
            if !primitive_eq_u64(result, failure(11)) { return result; }
            i = primitive_add_u32(i, 1);
        }
        attempt = primitive_add_u32(attempt, 1);
    }
    return failure(2);
}

fn lookup(config: u64, name: u64, size: u32, port: u32, op: SocketOperation) -> u64 effects(block, foreign, io, nondeterministic) {
    let a = query(config, name, size, 1, port, op);
    if !failed(a) or eq_u32(get8(at(config, 17)), 1) { return a; }
    let aaaa = query(config, name, size, 28, port, op);
    if !failed(aaaa) { return aaaa; }
    return if primitive_eq_u64(a, failure(5)) { a } else { aaaa };
}

fn dns(name: u64, size: u32, port: u32, op: SocketOperation, absolute: bool) -> u64 effects(block, foreign, io, nondeterministic) {
    let config = unsafe { raw_stack(128) };
    let text = unsafe { raw_stack(8192) };
    settings(config, text);
    var dots = 0;
    var i = 0;
    while lt_u32(i, size) {
        if eq_u32(get8(at(name, i)), 46) { dots = primitive_add_u32(dots, 1); }
        i = primitive_add_u32(i, 1);
    }
    let first = absolute or !lt_u32(dots, get32(at(config, 12)));
    if first {
        let result = lookup(config, name, size, port, op);
        if absolute or !primitive_eq_u64(result, failure(2)) { return result; }
    }
    let search = get64(at(config, 24));
    let n = get32(at(config, 20));
    let full = unsafe { raw_stack(256) };
    move_bytes(full, name, size);
    put8(at(full, size), 46);
    i = 0;
    while lt_u32(i, n) {
        let end = stop(search, i, n);
        let len = primitive_sub_u32(end, i);
        let total = primitive_add_u32(primitive_add_u32(size, 1), len);
        if !lt_u32(253, total) {
            move_bytes(at(full, primitive_add_u32(size, 1)), at(search, i), len);
            let result = lookup(config, full, total, port, op);
            if !primitive_eq_u64(result, failure(2)) { return result; }
        }
        i = word(search, end, n);
    }
    if first { return failure(2); }
    return lookup(config, name, size, port, op);
}

pub fn resolve(name: u64, size: u32, port: u32, operation: SocketOperation, out: u64) -> u64 effects(block, foreign, io, nondeterministic) {
    let addr = unsafe { raw_stack(32) };
    if numeric(name, size, port, addr) {
        if operation is .Parse {
            move_bytes(out, addr, 32);
            return 0;
        }
        return try_address(addr, operation);
    }
    if operation is .Parse { return failure(22); }
    let absolute = eq_u32(get8(at(name, primitive_sub_u32(size, 1))), 46);
    let n = if absolute { primitive_sub_u32(size, 1) } else { size };
    if eq_u32(n, 0) { return failure(2); }
    let local = hosts(name, n, port, operation);
    if !primitive_eq_u64(local, failure(2)) { return local; }
    if matches(name, n, "localhost") {
        endpoint(addr, true, port);
        put8(at(addr, 4), 127);
        put8(at(addr, 7), 1);
        return try_address(addr, operation);
    }
    return dns(name, n, port, operation, absolute);
}
