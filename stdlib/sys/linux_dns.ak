use std::_socket::SocketOperation;
use std::num::eq_u32;
use std::num::lt_u32;
use std::ascii::to_ascii_lowercase;
use std::_raw::at;
use std::_raw::wide;
use std::_raw::low;
use std::_raw::raw_stack;
use std::_raw::get8;
use std::_raw::get16;
use std::_raw::put8;
use std::_raw::put64;
use std::_raw::move_bytes;
use std::_raw::fill_bytes;
use std::_raw::failed;
use std::_raw::failure;
use std::_os::syscall6;
use std::_os::linux_number;
use std::_ip::endpoint;
use std::_ip::network16;
use std::_socket::endpoint_size;
use std::_socket::try_address;
use std::_socket_os::socket_open;
use std::_socket_os::socket_connect;
use std::_socket_os::socket_recv;
use std::_socket_os::socket_send;
use std::_socket_os::socket_close;

fn read16(p: u64) -> u32 {
    return primitive_add_u32(primitive_mul_u32(get8(p), 256), get8(at(p, 1)));
}

// DNS names are compared in uncompressed wire form, including label
// lengths. The terminal root label also counts toward the 255-byte limit.
fn encode(name: u64, n: u32, dst: u64) -> u32 {
    if eq_u32(n, 0) or lt_u32(253, n) { return 0; }
    var i = 0;
    var label = 0;
    while lt_u32(i, n) {
        let b = get8(at(name, i));
        if eq_u32(b, 46) {
            if eq_u32(label, i) { return 0; }
            put8(at(dst, label), primitive_sub_u32(i, label));
            label = primitive_add_u32(i, 1);
        } else {
            if eq_u32(primitive_sub_u32(i, label), 63) or lt_u32(b, 33) or eq_u32(b, 58) or eq_u32(b, 47) { return 0; }
            put8(at(dst, primitive_add_u32(i, 1)), to_ascii_lowercase(b));
        }
        i = primitive_add_u32(i, 1);
    }
    if eq_u32(i, label) { return 0; }
    put8(at(dst, label), primitive_sub_u32(n, label));
    put8(at(dst, primitive_add_u32(n, 1)), 0);
    return primitive_add_u32(n, 2);
}

// Return the first byte after the encoded name, or zero for a malformed
// packet. Follow only backward compression pointers with a bounded depth.
fn decode(msg: u64, n: u32, start: u32, dst: u64) -> u32 {
    var i = start;
    var resume = 0;
    var used = 0;
    var jumps = 0;
    var ceiling = start;
    while lt_u32(i, n) {
        let size = get8(at(msg, i));
        i = primitive_add_u32(i, 1);
        if eq_u32(size, 0) {
            put8(at(dst, used), 0);
            return if eq_u32(resume, 0) { i } else { resume };
        }
        if !lt_u32(size, 192) {
            if eq_u32(i, n) or eq_u32(jumps, 128) { return 0; }
            let offset = primitive_add_u32(primitive_mul_u32(primitive_sub_u32(size, 192), 256), get8(at(msg, i)));
            if lt_u32(offset, 12) or !lt_u32(offset, ceiling) { return 0; }
            if eq_u32(resume, 0) { resume = primitive_add_u32(i, 1); }
            jumps = primitive_add_u32(jumps, 1);
            ceiling = offset;
            i = offset;
        } else {
            if lt_u32(63, size) or !lt_u32(primitive_add_u32(used, size), 254) or lt_u32(n, primitive_add_u32(i, size)) { return 0; }
            put8(at(dst, used), size);
            used = primitive_add_u32(used, 1);
            let end = primitive_add_u32(i, size);
            while lt_u32(i, end) {
                let byte = get8(at(msg, i));
                if eq_u32(byte, 0) { return 0; }
                put8(at(dst, used), to_ascii_lowercase(byte));
                used = primitive_add_u32(used, 1);
                i = primitive_add_u32(i, 1);
            }
        }
    }
    return 0;
}

fn same_name(a: u64, b: u64) -> bool {
    var i = 0;
    loop {
        let byte = get8(at(a, i));
        if !eq_u32(byte, get8(at(b, i))) { return false; }
        if eq_u32(byte, 0) { return true; }
        i = primitive_add_u32(i, 1);
    }
}

fn deadline(fd: u64, seconds: u32) -> bool effects(block, foreign, io, nondeterministic) {
    // SO_RCVTIMEO and SO_SNDTIMEO bound the blocking resolver operations.
    let tv = unsafe { raw_stack(16) };
    put64(tv, wide(seconds));
    put64(at(tv, 8), 0);
    return !failed(unsafe { syscall6(linux_number(54, 208), fd, 1, 20, tv, 16, 0) })
        and !failed(unsafe { syscall6(linux_number(54, 208), fd, 1, 21, tv, 16, 0) });
}

fn transfer(fd: u64, p: u64, n: u32, write: bool) -> bool effects(block, foreign, io, nondeterministic) {
    var done = 0;
    while lt_u32(done, n) {
        let pos = at(p, done);
        let left = primitive_sub_u32(n, done);
        let count = if write { socket_send(fd, pos, left, 0, 0) } else { socket_recv(fd, pos, left, 0) };
        if failed(count) or primitive_eq_u64(count, 0) { return false; }
        done = primitive_add_u32(done, low(count));
    }
    return true;
}

fn exchange(server: u64, seconds: u32, packet: u64, size: u32, reply: u64, tcp: bool) -> u32 effects(block, foreign, io, nondeterministic) {
    let fd = socket_open(server, !tcp);
    if failed(fd) { return 0; }
    var n = 0;
    // Connecting the UDP socket restricts replies to this resolver.
    if deadline(fd, seconds) and !failed(socket_connect(fd, server, endpoint_size(server))) {
        if tcp {
            network16(packet, size);
            if transfer(fd, packet, primitive_add_u32(size, 2), true) and transfer(fd, reply, 2, false) {
                let expected = read16(reply);
                if transfer(fd, reply, expected, false) { n = expected; }
            }
        } else {
            let sent = socket_send(fd, at(packet, 2), size, 0, 0);
            if primitive_eq_u64(sent, wide(size)) {
                let received = socket_recv(fd, reply, 65535, 0);
                if !failed(received) { n = low(received); }
            }
        }
    }
    let ignored = socket_close(fd);
    return n;
}

// Validate the question before considering answers. Follow CNAMEs within
// the answer section regardless of record order. Ignore unrelated records.
fn answers(msg: u64, n: u32, query: u64, kind: u32, port: u32, operation: SocketOperation) -> u64 effects(block, foreign, io, nondeterministic) {
    let owner = unsafe { raw_stack(255) };
    let alias = unsafe { raw_stack(255) };
    let addr = unsafe { raw_stack(32) };
    let question = decode(msg, n, 12, owner);
    if eq_u32(question, 0) or lt_u32(n, primitive_add_u32(question, 4)) or !same_name(query, owner)
        or !eq_u32(read16(at(msg, question)), kind) or !eq_u32(read16(at(msg, primitive_add_u32(question, 2))), 1) { return failure(11); }
    let flags = read16(at(msg, 2));
    let rcode = primitive_and_u32(flags, 15);
    if eq_u32(rcode, 3) { return failure(2); }
    if !eq_u32(rcode, 0) { return failure(11); }
    let total = read16(at(msg, 6));
    var target = query;
    var depth = 0;
    while lt_u32(depth, 16) {
        var i = primitive_add_u32(question, 4);
        var records = 0;
        var follow = false;
        var matched = false;
        while lt_u32(records, total) {
            let rr = decode(msg, n, i, owner);
            if eq_u32(rr, 0) or lt_u32(n, primitive_add_u32(rr, 10)) { return failure(11); }
            let header = at(msg, rr);
            let rtype = read16(header);
            let size = read16(at(header, 8));
            let start = primitive_add_u32(rr, 10);
            i = primitive_add_u32(start, size);
            if lt_u32(n, i) { return failure(11); }
            if eq_u32(read16(at(header, 2)), 1) and same_name(target, owner) {
                if eq_u32(rtype, 5) {
                    if !eq_u32(decode(msg, n, start, alias), i) { return failure(11); }
                    // Restart at the first answer with the decoded name.
                    // owner and alias never point into the reply packet.
                    target = alias;
                    follow = true;
                    break;
                } else if eq_u32(rtype, kind) and eq_u32(size, if eq_u32(kind, 1) { 4 } else { 16 }) {
                    let v4 = eq_u32(kind, 1);
                    endpoint(addr, v4, port);
                    move_bytes(at(addr, if v4 { 4 } else { 8 }), at(msg, start), size);
                    let fd = try_address(addr, operation);
                    if !failed(fd) { return fd; }
                    matched = true;
                }
            }
            records = primitive_add_u32(records, 1);
        }
        if matched { return failure(5); }
        if !follow { return failure(2); }
        depth = primitive_add_u32(depth, 1);
    }
    return failure(2);
}

// The query includes a two-byte prefix reserved for DNS over TCP.
// A retryable DNS error is distinct from an answer with no usable address.
pub fn query_dns(server: u64, seconds: u32, name: u64, size: u32, kind: u32, port: u32, operation: SocketOperation, tcp: bool) -> u64 effects(block, foreign, io, nondeterministic) {
    let packet = unsafe { raw_stack(273) };
    let msg = at(packet, 2);
    let question = at(msg, 12);
    let len = encode(name, size, question);
    if eq_u32(len, 0) { return failure(2); }
    fill_bytes(msg, 0, 12);
    let random = unsafe { syscall6(linux_number(318, 278), msg, 2, 0, 0, 0, 0) };
    if !primitive_eq_u64(random, 2) { return failure(11); }
    put8(at(msg, 2), 1);
    put8(at(msg, 5), 1);
    network16(at(question, len), kind);
    network16(at(at(question, len), 2), 1);
    let request = primitive_add_u32(16, len);
    let reply = unsafe { raw_stack(65535) };
    var stream = tcp;
    loop {
        let n = exchange(server, seconds, packet, request, reply, stream);
        if lt_u32(n, 12) or !eq_u32(get16(reply), get16(msg)) or !eq_u32(primitive_and_u32(get8(at(reply, 2)), 248), 128)
            or !eq_u32(read16(at(reply, 4)), 1) { return failure(11); }
        if eq_u32(primitive_and_u32(get8(at(reply, 2)), 2), 0) {
            return answers(reply, n, question, kind, port, operation);
        }
        if stream { return failure(11); }
        stream = true;
    }
}
