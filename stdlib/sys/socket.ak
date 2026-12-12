use std::num::eq_u32;
use std::num::lt_u32;
use std::_raw::at;
use std::_raw::low;
use std::_raw::raw_stack;
use std::_raw::get8;
use std::_raw::get16;
use std::_raw::get32;
use std::_raw::get64;
use std::_raw::put8;
use std::_raw::put64;
use std::_raw::text_address;
use std::_raw::move_bytes;
use std::_raw::fill_bytes;
use std::_raw::failed;
use std::_raw::failure;
use std::_os::os_map;
use std::_os::os_unmap;
use std::_socket_os::os_ipv4;
use std::_socket_os::socket_open;
use std::_socket_os::socket_close;
use std::_socket_os::socket_connect;
use std::_socket_os::socket_bind;
use std::_socket_os::socket_accept;
use std::_socket_os::socket_local;
use std::_resolve::resolve;

pub enum SocketOperation { Connect, Listen, BindUdp, Parse }
pub enum SocketResult { Complete, InvalidState, AllocationFailed, IoError }

// SocketAddress holds one sockaddr_in or sockaddr_in6, padded to 32 bytes.
// Ports and IP bytes stay in network order. Only IPv6 has a scope ID.
pub fn port_of(addr: u64) -> u32 {
    if primitive_eq_u64(addr, 0) { return 0; }
    return primitive_add_u32(primitive_mul_u32(get8(at(addr, 2)), 256), get8(at(addr, 3)));
}

pub fn endpoint_size(addr: u64) -> u32 {
    return if os_ipv4(addr) { 16 } else { 28 };
}

pub fn equivalent(a: u64, b: u64) -> bool {
    if primitive_eq_u64(a, b) { return true; }
    if primitive_eq_u64(a, 0) or primitive_eq_u64(b, 0) or !eq_u32(get16(a), get16(b)) or !eq_u32(port_of(a), port_of(b)) { return false; }
    if os_ipv4(a) { return eq_u32(get32(at(a, 4)), get32(at(b, 4))); }
    return primitive_eq_u64(get64(at(a, 8)), get64(at(b, 8))) and primitive_eq_u64(get64(at(a, 16)), get64(at(b, 16)))
        and eq_u32(get32(at(a, 24)), get32(at(b, 24)));
}

pub fn store_address(dest: u64, addr: u64) -> bool effects(allocate, foreign) {
    var p = get64(dest);
    if primitive_eq_u64(p, 0) {
        p = os_map(32);
        if primitive_eq_u64(p, 0) { return false; }
        put64(dest, p);
    }
    move_bytes(p, addr, 32);
    return true;
}

pub fn local_address(handle: u64, dest: u64) -> SocketResult effects(allocate, foreign, io, nondeterministic) {
    if primitive_eq_u64(handle, 0) { return SocketResult::InvalidState; }
    let addr = unsafe { raw_stack(32) };
    fill_bytes(addr, 0, 32);
    if failed(socket_local(get64(handle), addr)) { return SocketResult::IoError; }
    if !store_address(dest, addr) { return SocketResult::AllocationFailed; }
    return SocketResult::Complete;
}

// Never retry an interrupted connect on the same descriptor.
pub fn try_address(addr: u64, operation: SocketOperation) -> u64 effects(block, foreign, io, nondeterministic) {
    let fd = socket_open(addr, operation is .BindUdp);
    if failed(fd) { return failure(5); }
    let size = endpoint_size(addr);
    let result = if operation is .Connect {
        socket_connect(fd, addr, size)
    } else {
        socket_bind(fd, addr, size, operation is .Listen)
    };
    if failed(result) {
        let ignored = socket_close(fd);
        return failure(5);
    }
    return fd;
}

pub fn open_host(host: Str, port: u32, operation: SocketOperation, addr: u64) -> u64 effects(block, foreign, io, nondeterministic) {
    let p = text_address(host);
    let n = get64(p);
    if lt_u32(65535, port) or (operation is .Connect and eq_u32(port, 0))
        or primitive_eq_u64(n, 0) or primitive_lt_u64(255, n) { return failure(22); }
    let name = unsafe { raw_stack(256) };
    var i = 0;
    while lt_u32(i, low(n)) {
        let b = get8(at(at(p, 8), i));
        if eq_u32(b, 0) { return failure(22); }
        put8(at(name, i), b);
        i = primitive_add_u32(i, 1);
    }
    put8(at(name, i), 0);
    return resolve(name, i, port, operation, addr);
}

// An owned handle holds the descriptor and two initially zero state words
// for HTTP. A null pointer denotes an empty handle, even if descriptor 0
// itself is a valid socket.
pub fn close_handle(handle: u64) -> SocketResult effects(block, foreign, io, nondeterministic) {
    if primitive_eq_u64(handle, 0) { return SocketResult::Complete; }
    let result = socket_close(get64(handle));
    os_unmap(handle, 16);
    if failed(result) { return SocketResult::IoError; }
    return SocketResult::Complete;
}

pub fn save_socket(dest: u64, fd: u64) -> SocketResult effects(allocate, block, foreign, io, nondeterministic) {
    if failed(fd) { return SocketResult::IoError; }
    let handle = os_map(16);
    if primitive_eq_u64(handle, 0) {
        let ignored = socket_close(fd);
        return SocketResult::AllocationFailed;
    }
    put64(handle, fd);
    put64(dest, handle);
    return SocketResult::Complete;
}

pub fn accept_socket(listener: u64, dest: u64) -> SocketResult effects(allocate, block, foreign, io, nondeterministic) {
    if primitive_eq_u64(listener, 0) or !primitive_eq_u64(get64(dest), 0) { return SocketResult::InvalidState; }
    // Reserve before accepting. A failed allocation leaves the peer queued.
    let handle = os_map(16);
    if primitive_eq_u64(handle, 0) { return SocketResult::AllocationFailed; }
    let fd = socket_accept(get64(listener));
    if failed(fd) {
        os_unmap(handle, 16);
        return SocketResult::IoError;
    }
    put64(handle, fd);
    put64(dest, handle);
    return SocketResult::Complete;
}
