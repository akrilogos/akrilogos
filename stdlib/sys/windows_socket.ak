use std::num::eq_u32;
use std::_raw::raw_stack;
use std::_raw::wide;
use std::_raw::get16;
use std::_raw::put32;
use std::_raw::failure;
use std::_once::acquire;
use std::_once::initialized;
use std::_once::publish;

extern "system" fn WSAStartup(version: u32, data: u64) -> u32 effects(foreign);
extern "system" fn WSAGetLastError() -> u32 effects(foreign);
extern "system" fn WSASocketA(family: u32, kind: u32, protocol: u32, info: u64, group: u32, flags: u32) -> u64 effects(block, foreign, io, nondeterministic);
extern "system" fn closesocket(fd: u64) -> u32 effects(block, foreign, io, nondeterministic);
extern "system" fn connect(fd: u64, addr: u64, size: u32) -> u32 effects(block, foreign, io, nondeterministic);
extern "system" fn setsockopt(fd: u64, level: u32, key: u32, value: u64, size: u32) -> u32 effects(foreign);
extern "system" fn bind(fd: u64, addr: u64, size: u32) -> u32 effects(block, foreign, io, nondeterministic);
extern "system" fn listen(fd: u64, backlog: u32) -> u32 effects(block, foreign, io, nondeterministic);
extern "system" fn accept(fd: u64, addr: u64, size: u64) -> u64 effects(block, foreign, io, nondeterministic);
extern "system" fn getsockname(fd: u64, addr: u64, size: u64) -> u32 effects(foreign, io, nondeterministic);
extern "system" fn shutdown(fd: u64, how: u32) -> u32 effects(block, foreign, io, nondeterministic);
extern "system" fn sendto(fd: u64, p: u64, n: u32, flags: u32, dest: u64, size: u32) -> u32 effects(block, foreign, io, nondeterministic);
extern "system" fn recvfrom(fd: u64, p: u64, n: u32, flags: u32, sender: u64, size: u64) -> u32 effects(block, foreign, io, nondeterministic);

// getaddrinfo EAI_MEMORY on this platform.
pub fn resolver_oom(code: u32) -> bool {
    return eq_u32(code, 8);
}

pub fn socket_init() -> bool effects(block, foreign, io, nondeterministic) {
    let guard = acquire(true);
    let data = unsafe { raw_stack(408) };
    let ok = initialized(guard) or eq_u32(unsafe { WSAStartup(0x202, data) }, 0);
    publish(guard, ok);
    return ok;
}

fn result(code: u32) -> u64 effects(foreign) {
    if !eq_u32(code, 0xffff_ffff) { return wide(code); }
    if eq_u32(unsafe { WSAGetLastError() }, 10040) { return failure(90); }
    return failure(5);
}

pub fn os_ipv4(addr: u64) -> bool {
    return eq_u32(get16(addr), 2);
}

pub fn socket_open(addr: u64, udp: bool) -> u64 effects(block, foreign, io, nondeterministic) {
    if !socket_init() { return failure(5); }
    // WSA_FLAG_NO_HANDLE_INHERIT | WSA_FLAG_OVERLAPPED
    return unsafe { WSASocketA(get16(addr), if udp { 2 } else { 1 }, 0, 0, 0, 0x81) };
}

pub fn socket_close(fd: u64) -> u64 effects(block, foreign, io, nondeterministic) {
    return result(unsafe { closesocket(fd) });
}

pub fn socket_connect(fd: u64, addr: u64, size: u32) -> u64 effects(block, foreign, io, nondeterministic) {
    return result(unsafe { connect(fd, addr, size) });
}

pub fn socket_bind(fd: u64, addr: u64, size: u32, server: bool) -> u64 effects(block, foreign, io, nondeterministic) {
    if server {
        let one = unsafe { raw_stack(4) };
        put32(one, 1);
        let ignored = unsafe { setsockopt(fd, 0xffff, 4, one, 4) };
    }
    let code = unsafe { bind(fd, addr, size) };
    if !eq_u32(code, 0) or !server { return result(code); }
    return result(unsafe { listen(fd, 0x7fff_ffff) });
}

pub fn socket_accept(fd: u64) -> u64 effects(block, foreign, io, nondeterministic) {
    return unsafe { accept(fd, 0, 0) };
}

pub fn socket_local(fd: u64, addr: u64) -> u64 effects(foreign, io, nondeterministic) {
    let size = unsafe { raw_stack(4) };
    put32(size, 32);
    return result(unsafe { getsockname(fd, addr, size) });
}

pub fn socket_shutdown(fd: u64) -> u64 effects(block, foreign, io, nondeterministic) {
    return result(unsafe { shutdown(fd, 1) });
}

pub fn socket_send(fd: u64, p: u64, n: u32, addr: u64, size: u32) -> u64 effects(block, foreign, io, nondeterministic) {
    let empty = unsafe { raw_stack(1) };
    let buffer = if eq_u32(n, 0) { empty } else { p };
    return result(unsafe { sendto(fd, buffer, n, 0, addr, size) });
}

pub fn socket_recv(fd: u64, p: u64, n: u32, sender: u64) -> u64 effects(block, foreign, io, nondeterministic) {
    let size = unsafe { raw_stack(4) };
    let empty = unsafe { raw_stack(1) };
    put32(size, 32);
    let buffer = if eq_u32(n, 0) { empty } else { p };
    let len = if primitive_eq_u64(sender, 0) { 0u64 } else { size };
    let received = result(unsafe { recvfrom(fd, buffer, n, 0, sender, len) });
    // WSAEMSGSIZE leaves the initial bytes in the buffer. Return a count
    // greater than capacity to signal truncation to the shared UDP code.
    if primitive_eq_u64(received, failure(90)) { return primitive_add_u64(wide(n), 1); }
    return received;
}
