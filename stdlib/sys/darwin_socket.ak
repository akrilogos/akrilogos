use std::num::eq_u32;
use std::_raw::raw_stack;
use std::_raw::at;
use std::_raw::low;
use std::_raw::wide;
use std::_raw::get8;
use std::_raw::get32;
use std::_raw::put32;
use std::_raw::put64;
use std::_raw::fill_bytes;
use std::_raw::failure;
use std::_raw::failed;
use std::_os::os_close;
use std::_os::status;
use std::_os::last_error;

extern "system" fn socket(family: u32, kind: u32, protocol: u32) -> u32 effects(block, foreign, io, nondeterministic);
extern "system-vararg" fn fcntl(fd: u32, cmd: u32, flags: u32) -> u32 effects(foreign);
extern "system" fn setsockopt(fd: u32, level: u32, key: u32, value: u64, size: u32) -> u32 effects(foreign);
extern "system" fn connect(fd: u32, addr: u64, size: u32) -> u32 effects(block, foreign, io, nondeterministic);
extern "system" fn bind(fd: u32, addr: u64, size: u32) -> u32 effects(block, foreign, io, nondeterministic);
extern "system" fn listen(fd: u32, backlog: u32) -> u32 effects(block, foreign, io, nondeterministic);
extern "system" fn accept(fd: u32, addr: u64, size: u64) -> u32 effects(block, foreign, io, nondeterministic);
extern "system" fn getsockname(fd: u32, addr: u64, size: u64) -> u32 effects(foreign, io, nondeterministic);
extern "system" fn shutdown(fd: u32, how: u32) -> u32 effects(block, foreign, io, nondeterministic);
extern "system" fn sendto(fd: u32, p: u64, n: u64, flags: u32, dest: u64, size: u32) -> u64 effects(block, foreign, io, nondeterministic);
extern "system" fn recvmsg(fd: u32, msg: u64, flags: u32) -> u64 effects(block, foreign, io, nondeterministic);

// getaddrinfo EAI_MEMORY on this platform.
pub fn resolver_oom(code: u32) -> bool {
    return eq_u32(code, 6);
}

pub fn socket_init() -> bool effects(block, foreign, io, nondeterministic) {
    return true;
}

pub fn os_ipv4(addr: u64) -> bool {
    // Darwin's sockaddr starts with a length and a one-byte family.
    return eq_u32(get8(at(addr, 1)), 2);
}

fn enable(fd: u64, key: u32) -> bool effects(foreign) {
    let one = unsafe { raw_stack(4) };
    put32(one, 1);
    return eq_u32(unsafe { setsockopt(low(fd), 0xffff, key, one, 4) }, 0);
}

fn configure(fd: u64) -> u64 effects(block, foreign, io, nondeterministic) {
    if failed(fd) { return fd; }
    // F_SETFD/FD_CLOEXEC and SO_NOSIGPIPE.
    if !eq_u32(unsafe { fcntl(low(fd), 2, 1) }, 0) or !enable(fd, 0x1022) {
        let ignored = os_close(fd);
        return failure(5);
    }
    return fd;
}

pub fn socket_open(addr: u64, udp: bool) -> u64 effects(block, foreign, io, nondeterministic) {
    return configure(status(unsafe { socket(get8(at(addr, 1)), if udp { 2 } else { 1 }, 0) }));
}

pub fn socket_close(fd: u64) -> u64 effects(block, foreign, io, nondeterministic) {
    return os_close(fd);
}

pub fn socket_connect(fd: u64, addr: u64, size: u32) -> u64 effects(block, foreign, io, nondeterministic) {
    return status(unsafe { connect(low(fd), addr, size) });
}

pub fn socket_bind(fd: u64, addr: u64, size: u32, server: bool) -> u64 effects(block, foreign, io, nondeterministic) {
    if server { let ignored = enable(fd, 4); }
    let result = status(unsafe { bind(low(fd), addr, size) });
    if failed(result) or !server { return result; }
    return status(unsafe { listen(low(fd), 128) });
}

pub fn socket_accept(fd: u64) -> u64 effects(block, foreign, io, nondeterministic) {
    loop {
        let result = status(unsafe { accept(low(fd), 0, 0) });
        if !primitive_eq_u64(result, failure(4)) { return configure(result); }
    }
}

pub fn socket_local(fd: u64, addr: u64) -> u64 effects(foreign, io, nondeterministic) {
    let size = unsafe { raw_stack(4) };
    put32(size, 32);
    return status(unsafe { getsockname(low(fd), addr, size) });
}

pub fn socket_shutdown(fd: u64) -> u64 effects(block, foreign, io, nondeterministic) {
    return status(unsafe { shutdown(low(fd), 1) });
}

pub fn socket_send(fd: u64, p: u64, n: u32, addr: u64, size: u32) -> u64 effects(block, foreign, io, nondeterministic) {
    loop {
        let result = unsafe { sendto(low(fd), p, wide(n), 0, addr, size) };
        if !failed(result) { return result; }
        let code = last_error();
        if primitive_eq_u64(code, failure(40)) { return failure(90); }
        if !primitive_eq_u64(code, failure(4)) { return code; }
    }
}

pub fn socket_recv(fd: u64, p: u64, n: u32, sender: u64) -> u64 effects(block, foreign, io, nondeterministic) {
    // Darwin msghdr has a 32-bit iov count at 24 and msg_flags at 44.
    let msg = unsafe { raw_stack(48) };
    let iov = unsafe { raw_stack(16) };
    // A zero-length iovec on Darwin can report even an empty datagram as
    // truncated. Consume one byte privately so only nonempty packets exceed n.
    if eq_u32(n, 0) and !primitive_eq_u64(sender, 0) {
        let scratch = unsafe { raw_stack(1) };
        put64(iov, scratch);
        put64(at(iov, 8), 1);
    } else {
        put64(iov, p);
        put64(at(iov, 8), wide(n));
    }
    fill_bytes(msg, 0, 48);
    put64(msg, sender);
    put64(at(msg, 16), iov);
    put32(at(msg, 24), 1);
    loop {
        if !primitive_eq_u64(sender, 0) { put32(at(msg, 8), 32); }
        let result = unsafe { recvmsg(low(fd), msg, 0) };
        if !failed(result) {
            if !eq_u32(primitive_and_u32(get32(at(msg, 44)), 16), 0) { return primitive_add_u64(wide(n), 1); }
            return result;
        }
        let code = last_error();
        if !primitive_eq_u64(code, failure(4)) { return code; }
    }
}
