use std::_socket::SocketOperation;
use std::num::eq_u32;
use std::_raw::raw_stack;
use std::_raw::at;
use std::_raw::fill_bytes;
use std::_raw::move_bytes;
use std::_raw::get32;
use std::_raw::get64;
use std::_raw::put8;
use std::_raw::put32;
use std::_raw::failed;
use std::_raw::failure;
use std::_socket::try_address;
use std::_socket_os::socket_init;
use std::_socket_os::resolver_oom;

extern "system" fn getaddrinfo(name: u64, service: u64, hints: u64, result: u64) -> u32 effects(block, foreign, io, nondeterministic);
extern "system" fn freeaddrinfo(list: u64) -> unit effects(foreign);

// Win64 and Darwin use the same offsets for the fields we read from
// addrinfo. The service is always numeric and supplied in network order.
pub fn resolve(name: u64, size: u32, port: u32, operation: SocketOperation, out: u64) -> u64 effects(block, foreign, io, nondeterministic) {
    if !socket_init() { return failure(5); }
    let hints = unsafe { raw_stack(48) };
    let list = unsafe { raw_stack(8) };
    let addr = unsafe { raw_stack(32) };
    fill_bytes(hints, 0, 48);
    if operation is .Parse { put32(hints, 4); } // AI_NUMERICHOST
    put32(at(hints, 8), 1); // SOCK_STREAM
    put32(at(hints, 12), 6); // IPPROTO_TCP
    let code = unsafe { getaddrinfo(name, 0, hints, list) };
    if !eq_u32(code, 0) {
        if resolver_oom(code) { return failure(12); }
        return if operation is .Parse { failure(22) } else { failure(2) };
    }
    var entry = get64(list);
    var result = failure(2);
    while !primitive_eq_u64(entry, 0) {
        let n = get32(at(entry, 16));
        if eq_u32(n, 16) or eq_u32(n, 28) {
            fill_bytes(addr, 0, 32);
            move_bytes(addr, get64(at(entry, 32)), n);
            put8(at(addr, 2), primitive_div_u32(port, 256));
            put8(at(addr, 3), port);
            if operation is .Parse {
                move_bytes(out, addr, 32);
                result = 0;
                break;
            }
            result = try_address(addr, operation);
            if !failed(result) { break; }
        }
        entry = get64(at(entry, 40));
    }
    unsafe { freeaddrinfo(get64(list)) };
    return result;
}
