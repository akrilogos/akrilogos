use std::_socket::SocketResult;
use std::_socket::SocketOperation;
use std::num::eq_u32;
use std::num::lt_u32;
use std::num::min_u32;
use std::_raw::at;
use std::_raw::raw_stack;
use std::_raw::get64;
use std::_raw::put64;
use std::_raw::fill_bytes;
use std::_raw::move_bytes;
use std::_raw::low;
use std::_raw::failed;
use std::_raw::error_number;
use std::_os::os_map;
use std::_os::os_unmap;
use std::_buffer::address;
use std::_buffer::slot;
use std::_buffer::allocation;
use std::_buffer::length;
use std::_buffer::data;
use std::_buffer::valid;
use std::_buffer::reserve;
use std::_buffer::set_length;
use std::_socket::port_of;
use std::_socket::endpoint_size;
use std::_socket::equivalent;
use std::_socket::store_address;
use std::_socket::open_host;
use std::_socket::try_address;
use std::_socket::local_address;
use std::_socket::accept_socket;
use std::_socket::close_handle;
use std::_socket::save_socket;
use std::_socket_os::socket_recv;
use std::_socket_os::socket_send;

pub enum NetResult {
    Complete, InvalidAddress, InvalidState, ResolutionFailed, AllocationFailed, IoError
}

pub enum NetTransfer {
    Transferred(u32), Truncated(u32), EndOfStream, InvalidAddress, InvalidState, AllocationFailed, OutOfBounds, MessageTooLarge, IoError
}

fn net_result(status: SocketResult) -> NetResult {
    match status {
        .Complete { return NetResult::Complete; }
        .InvalidState { return NetResult::InvalidState; }
        .AllocationFailed { return NetResult::AllocationFailed; }
        .IoError { return NetResult::IoError; }
    }
}

extern "builtin" fn raw_own_address(p: u64) -> own SocketAddress;
extern "builtin" fn raw_addr_owned_address(value: own SocketAddress) -> u64;
extern "builtin" fn raw_addr_address_slot['r](value: &'r mut SocketAddress) -> u64;
extern "builtin" fn raw_addr_address['r](value: &'r SocketAddress) -> u64;

extern "builtin" fn raw_own_stream(p: u64) -> own TcpStream;
extern "builtin" fn raw_addr_owned_stream(value: own TcpStream) -> u64;
extern "builtin" fn raw_addr_stream_slot['r](value: &'r mut TcpStream) -> u64;

extern "builtin" fn raw_own_listener(p: u64) -> own TcpListener;
extern "builtin" fn raw_addr_owned_listener(value: own TcpListener) -> u64;
extern "builtin" fn raw_addr_listener_slot['r](value: &'r mut TcpListener) -> u64;
extern "builtin" fn raw_addr_listener['r](value: &'r TcpListener) -> u64;

extern "builtin" fn raw_own_udp(p: u64) -> own UdpSocket;
extern "builtin" fn raw_addr_owned_udp(value: own UdpSocket) -> u64;
extern "builtin" fn raw_addr_udp_slot['r](value: &'r mut UdpSocket) -> u64;
extern "builtin" fn raw_addr_udp['r](value: &'r UdpSocket) -> u64;

fn endpoint['a](value: &'a SocketAddress) -> u64 {
    return get64(unsafe { raw_addr_address(value) });
}

fn open_error(result: u64) -> NetResult {
    let code = error_number(result);
    if eq_u32(code, 22) { return NetResult::InvalidAddress; }
    if eq_u32(code, 12) { return NetResult::AllocationFailed; }
    if eq_u32(code, 2) { return NetResult::ResolutionFailed; }
    return NetResult::IoError;
}

fn open_address(dest: u64, addr: u64, operation: SocketOperation) -> NetResult effects(allocate, block, foreign, io, nondeterministic) {
    if !primitive_eq_u64(get64(dest), 0) { return NetResult::InvalidState; }
    if primitive_eq_u64(addr, 0) or (operation is .Connect and eq_u32(port_of(addr), 0)) { return NetResult::InvalidAddress; }
    return net_result(save_socket(dest, try_address(addr, operation)));
}

pub fn empty_address() -> own SocketAddress effects(foreign) {
    return unsafe { raw_own_address(0) };
}

pub fn release_address(address: own SocketAddress) -> unit effects(foreign, release) {
    let ptr = unsafe { raw_addr_owned_address(move(address)) };
    if !primitive_eq_u64(ptr, 0) { os_unmap(ptr, 32); }
    return unit;
}

pub fn parse_address['a](address: &'a mut SocketAddress, host: Str, port: u32) -> NetResult effects(allocate, block, foreign, io, nondeterministic) {
    let addr = unsafe { raw_stack(32) };
    let result = open_host(host, port, SocketOperation::Parse, addr);
    if failed(result) { return open_error(result); }
    if !store_address(unsafe { raw_addr_address_slot(move(address)) }, addr) { return NetResult::AllocationFailed; }
    return NetResult::Complete;
}

pub fn address_port['a](address: &'a SocketAddress) -> u32 effects(foreign) {
    return port_of(endpoint(address));
}

pub fn same_address['a, 'b](left: &'a SocketAddress, right: &'b SocketAddress) -> bool effects(foreign) {
    return equivalent(endpoint(left), endpoint(right));
}

pub fn empty_tcp_stream() -> own TcpStream effects(foreign) {
    return unsafe { raw_own_stream(0) };
}

pub fn empty_tcp_listener() -> own TcpListener effects(foreign) {
    return unsafe { raw_own_listener(0) };
}

pub fn tcp_connect['s, 'a](stream: &'s mut TcpStream, address: &'a SocketAddress) -> NetResult effects(allocate, block, foreign, io, nondeterministic) {
    return open_address(unsafe { raw_addr_stream_slot(move(stream)) }, endpoint(address), SocketOperation::Connect);
}

pub fn tcp_connect_host['s](stream: &'s mut TcpStream, host: Str, port: u32) -> NetResult effects(allocate, block, foreign, io, nondeterministic) {
    let dest = unsafe { raw_addr_stream_slot(move(stream)) };
    if !primitive_eq_u64(get64(dest), 0) { return NetResult::InvalidState; }
    let fd = open_host(host, port, SocketOperation::Connect, 0);
    if failed(fd) { return open_error(fd); }
    return net_result(save_socket(dest, fd));
}

pub fn tcp_listen['s, 'a](listener: &'s mut TcpListener, address: &'a SocketAddress) -> NetResult effects(allocate, block, foreign, io, nondeterministic) {
    return open_address(unsafe { raw_addr_listener_slot(move(listener)) }, endpoint(address), SocketOperation::Listen);
}

pub fn tcp_accept['l, 's](listener: &'l TcpListener, stream: &'s mut TcpStream) -> NetResult effects(allocate, block, foreign, io, nondeterministic) {
    let handle = get64(unsafe { raw_addr_listener(listener) });
    return net_result(accept_socket(handle, unsafe { raw_addr_stream_slot(move(stream)) }));
}

pub fn tcp_listener_local_address['l, 'a](listener: &'l TcpListener, address: &'a mut SocketAddress) -> NetResult effects(allocate, foreign, io, nondeterministic) {
    let handle = get64(unsafe { raw_addr_listener(listener) });
    return net_result(local_address(handle, unsafe { raw_addr_address_slot(move(address)) }));
}

pub fn tcp_read['s, 'b, 'a](stream: &'s mut TcpStream, buffer: &'b mut ByteBuffer, allocator: &'a Allocator, limit: u32) -> NetTransfer effects(allocate, block, foreign, io, nondeterministic) {
    let handle = get64(unsafe { raw_addr_stream_slot(move(stream)) });
    if primitive_eq_u64(handle, 0) { return NetTransfer::InvalidState; }
    if eq_u32(limit, 0) { return NetTransfer::Transferred(0); }
    let dest = slot(move(buffer));
    let old = length(get64(dest));
    if lt_u32(primitive_sub_u32(0xffff_ffff, old), limit) { return NetTransfer::OutOfBounds; }
    let chunk = min_u32(limit, 65536);
    if !reserve(dest, allocation(allocator), primitive_add_u32(old, chunk), 0xffff_ffff) { return NetTransfer::AllocationFailed; }
    let n = socket_recv(get64(handle), at(data(get64(dest)), old), chunk, 0);
    if failed(n) { return NetTransfer::IoError; }
    if primitive_eq_u64(n, 0) { return NetTransfer::EndOfStream; }
    set_length(get64(dest), primitive_add_u32(old, low(n)));
    return NetTransfer::Transferred(low(n));
}

pub fn tcp_write['s, 'b](stream: &'s mut TcpStream, buffer: &'b ByteBuffer, offset: u32, length: u32) -> NetTransfer effects(block, foreign, io, nondeterministic) {
    let handle = get64(unsafe { raw_addr_stream_slot(move(stream)) });
    if primitive_eq_u64(handle, 0) { return NetTransfer::InvalidState; }
    let b = address(buffer);
    if !valid(b, offset, length) { return NetTransfer::OutOfBounds; }
    if eq_u32(length, 0) { return NetTransfer::Transferred(0); }
    let n = socket_send(get64(handle), at(data(b), offset), min_u32(length, 0x7fff_ffff), 0, 0);
    if failed(n) or primitive_eq_u64(n, 0) { return NetTransfer::IoError; }
    return NetTransfer::Transferred(low(n));
}

pub fn close_tcp_stream(stream: own TcpStream) -> NetResult effects(block, foreign, io, nondeterministic, release) {
    return net_result(close_handle(unsafe { raw_addr_owned_stream(move(stream)) }));
}

pub fn close_tcp_listener(listener: own TcpListener) -> NetResult effects(block, foreign, io, nondeterministic, release) {
    return net_result(close_handle(unsafe { raw_addr_owned_listener(move(listener)) }));
}

pub fn empty_udp_socket() -> own UdpSocket effects(foreign) {
    return unsafe { raw_own_udp(0) };
}

pub fn udp_bind['s, 'a](socket: &'s mut UdpSocket, address: &'a SocketAddress) -> NetResult effects(allocate, block, foreign, io, nondeterministic) {
    return open_address(unsafe { raw_addr_udp_slot(move(socket)) }, endpoint(address), SocketOperation::BindUdp);
}

pub fn udp_local_address['s, 'a](socket: &'s UdpSocket, address: &'a mut SocketAddress) -> NetResult effects(allocate, foreign, io, nondeterministic) {
    let handle = get64(unsafe { raw_addr_udp(socket) });
    return net_result(local_address(handle, unsafe { raw_addr_address_slot(move(address)) }));
}

fn send_datagram['b](fd: u64, addr: u64, buffer: &'b ByteBuffer, offset: u32, size: u32) -> NetTransfer effects(block, foreign, io, nondeterministic) {
    let b = address(buffer);
    if !valid(b, offset, size) { return NetTransfer::OutOfBounds; }
    if lt_u32(65535, size) { return NetTransfer::MessageTooLarge; }
    let p = if eq_u32(size, 0) { 0u64 } else { at(data(b), offset) };
    let n = socket_send(fd, p, size, addr, endpoint_size(addr));
    if failed(n) {
        if eq_u32(error_number(n), 90) { return NetTransfer::MessageTooLarge; }
        return NetTransfer::IoError;
    }
    return NetTransfer::Transferred(low(n));
}

pub fn udp_send_to['s, 'a, 'b](socket: &'s mut UdpSocket, address: &'a SocketAddress, buffer: &'b ByteBuffer, offset: u32, length: u32) -> NetTransfer effects(block, foreign, io, nondeterministic) {
    let handle = get64(unsafe { raw_addr_udp_slot(move(socket)) });
    if primitive_eq_u64(handle, 0) { return NetTransfer::InvalidState; }
    let addr = endpoint(address);
    if eq_u32(port_of(addr), 0) { return NetTransfer::InvalidAddress; }
    return send_datagram(get64(handle), addr, buffer, offset, length);
}

pub fn udp_recv_from['s, 'p, 'b, 'a](socket: &'s mut UdpSocket, sender: &'p mut SocketAddress, buffer: &'b mut ByteBuffer, allocator: &'a Allocator, limit: u32) -> NetTransfer effects(allocate, block, foreign, io, nondeterministic) {
    let handle = get64(unsafe { raw_addr_udp_slot(move(socket)) });
    if primitive_eq_u64(handle, 0) { return NetTransfer::InvalidState; }
    let dest = slot(move(buffer));
    let old = length(get64(dest));
    let size = min_u32(limit, 65535);
    let total = primitive_add_u32(old, size);
    if lt_u32(total, old) { return NetTransfer::OutOfBounds; }
    if !reserve(dest, allocation(allocator), total, 0xffff_ffff) { return NetTransfer::AllocationFailed; }
    // Allocate before consuming a datagram. Only commit the sender after
    // recv succeeds, including the zero-length and truncated cases.
    let output = unsafe { raw_addr_address_slot(move(sender)) };
    var addr = get64(output);
    if primitive_eq_u64(addr, 0) {
        addr = os_map(32);
        if primitive_eq_u64(addr, 0) { return NetTransfer::AllocationFailed; }
    }
    let peer = unsafe { raw_stack(32) };
    fill_bytes(peer, 0, 32);
    let tail = if eq_u32(size, 0) { 0u64 } else { at(data(get64(dest)), old) };
    let n = socket_recv(get64(handle), tail, size, peer);
    if failed(n) {
        if primitive_eq_u64(get64(output), 0) { os_unmap(addr, 32); }
        return NetTransfer::IoError;
    }
    move_bytes(addr, peer, 32);
    put64(output, addr);
    let copied = min_u32(low(n), size);
    set_length(get64(dest), primitive_add_u32(old, copied));
    if lt_u32(size, low(n)) { return NetTransfer::Truncated(copied); }
    return NetTransfer::Transferred(copied);
}

pub fn close_udp_socket(socket: own UdpSocket) -> NetResult effects(block, foreign, io, nondeterministic, release) {
    return net_result(close_handle(unsafe { raw_addr_owned_udp(move(socket)) }));
}
