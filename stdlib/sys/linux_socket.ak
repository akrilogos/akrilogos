use std::_raw::raw_stack;
use std::_raw::get16;
use std::_raw::put32;
use std::_raw::wide;
use std::_raw::failed;
use std::_raw::failure;
use std::_os::os_close;
use std::_os::syscall6;
use std::_os::linux_number;

// Socket syscalls return a file descriptor, byte count or negative errno.
// Set close-on-exec atomically on new and accepted descriptors.
pub fn os_ipv4(addr: u64) -> bool {
    return primitive_eq_u32(get16(addr), 2);
}

pub fn socket_open(addr: u64, udp: bool) -> u64 effects(block, foreign, io, nondeterministic) {
    let kind = if udp { 0x80002u64 } else { 0x80001u64 };
    return unsafe { syscall6(linux_number(41, 198), wide(get16(addr)), kind, 0, 0, 0, 0) };
}

pub fn socket_close(fd: u64) -> u64 effects(block, foreign, io, nondeterministic) {
    return os_close(fd);
}

pub fn socket_connect(fd: u64, addr: u64, size: u32) -> u64 effects(block, foreign, io, nondeterministic) {
    return unsafe { syscall6(linux_number(42, 203), fd, addr, wide(size), 0, 0, 0) };
}

pub fn socket_bind(fd: u64, addr: u64, size: u32, listen: bool) -> u64 effects(block, foreign, io, nondeterministic) {
    if listen {
        let one = unsafe { raw_stack(4) };
        put32(one, 1);
        let ignored = unsafe { syscall6(linux_number(54, 208), fd, 1, 2, one, 4, 0) };
    }
    let bound = unsafe { syscall6(linux_number(49, 200), fd, addr, wide(size), 0, 0, 0) };
    if failed(bound) or !listen { return bound; }
    return unsafe { syscall6(linux_number(50, 201), fd, 4096, 0, 0, 0, 0) };
}

pub fn socket_accept(fd: u64) -> u64 effects(block, foreign, io, nondeterministic) {
    loop {
        let result = unsafe { syscall6(linux_number(288, 242), fd, 0, 0, 0x80000, 0, 0) };
        if !primitive_eq_u64(result, failure(4)) { return result; }
    }
}

pub fn socket_local(fd: u64, addr: u64) -> u64 effects(foreign, io, nondeterministic) {
    let size = unsafe { raw_stack(4) };
    put32(size, 32);
    return unsafe { syscall6(linux_number(51, 204), fd, addr, size, 0, 0, 0) };
}

pub fn socket_shutdown(fd: u64) -> u64 effects(block, foreign, io, nondeterministic) {
    return unsafe { syscall6(linux_number(48, 210), fd, 1, 0, 0, 0, 0) };
}

pub fn socket_send(fd: u64, p: u64, n: u32, addr: u64, size: u32) -> u64 effects(block, foreign, io, nondeterministic) {
    // MSG_NOSIGNAL reports closed peers as an error to the caller.
    loop {
        let result = unsafe { syscall6(linux_number(44, 206), fd, p, wide(n), 0x4000, addr, wide(size)) };
        if !primitive_eq_u64(result, failure(4)) { return result; }
    }
}

pub fn socket_recv(fd: u64, p: u64, n: u32, sender: u64) -> u64 effects(block, foreign, io, nondeterministic) {
    // With MSG_TRUNC, UDP returns the original datagram length even if
    // the destination was shorter. TCP always uses flags 0.
    let size = unsafe { raw_stack(4) };
    let flags = if primitive_eq_u64(sender, 0) { 0u64 } else { 32u64 };
    loop {
        put32(size, 32);
        let result = unsafe { syscall6(linux_number(45, 207), fd, p, wide(n), flags, sender, size) };
        if !primitive_eq_u64(result, failure(4)) { return result; }
    }
}
