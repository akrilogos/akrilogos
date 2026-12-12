use std::bytes::append_str;
use std::bytes::byte_at;
use std::bytes::byte_capacity;
use std::bytes::byte_len;
use std::bytes::empty_byte_buffer;
use std::bytes::release_allocator;
use std::bytes::release_byte_buffer;
use std::bytes::system_allocator;
use std::net::NetTransfer;
use std::net::address_port;
use std::net::close_tcp_listener;
use std::net::close_tcp_stream;
use std::net::close_udp_socket;
use std::net::empty_address;
use std::net::empty_tcp_listener;
use std::net::empty_tcp_stream;
use std::net::empty_udp_socket;
use std::net::parse_address;
use std::net::release_address;
use std::net::same_address;
use std::net::tcp_accept;
use std::net::tcp_connect;
use std::net::tcp_listen;
use std::net::tcp_listener_local_address;
use std::net::tcp_read;
use std::net::tcp_write;
use std::net::udp_bind;
use std::net::udp_local_address;
use std::net::udp_recv_from;
use std::net::udp_send_to;
use std::num::eq_u32;
use std::num::lt_u32;
fn transferred(result: NetTransfer, count: u32) -> bool {
    match result {
        .Transferred(actual) {
            return eq_u32(actual, count);
        }
        .Truncated(actual) {
            return false;
        }
        .EndOfStream {
            return false;
        }
        .InvalidAddress {
            return false;
        }
        .InvalidState {
            return false;
        }
        .AllocationFailed {
            return false;
        }
        .OutOfBounds {
            return false;
        }
        .MessageTooLarge {
            return false;
        }
        .IoError {
            return false;
        }
    }
}

fn truncated(result: NetTransfer, count: u32) -> bool {
    match result {
        .Transferred(actual) {
            return false;
        }
        .Truncated(actual) {
            return eq_u32(actual, count);
        }
        .EndOfStream {
            return false;
        }
        .InvalidAddress {
            return false;
        }
        .InvalidState {
            return false;
        }
        .AllocationFailed {
            return false;
        }
        .OutOfBounds {
            return false;
        }
        .MessageTooLarge {
            return false;
        }
        .IoError {
            return false;
        }
    }
}

fn tcp['a, 'p](allocator: &'a Allocator, payload: &'p ByteBuffer) -> u32 effects(allocate, block, foreign, io, nondeterministic, release) {
    var listener = empty_tcp_listener();
    var client = empty_tcp_stream();
    var stream = empty_tcp_stream();
    var address = empty_address();
    var buffer = empty_byte_buffer();
    var result = 0;
    region 'r {
        loop {
            if tcp_accept(borrow['r](listener), borrow_mut['r](stream)) is .InvalidState {} else {
                result = 1;
                break;
            }
            if tcp_connect(borrow_mut['r](client), borrow['r](address)) is .InvalidAddress {} else {
                result = 2;
                break;
            }
            if parse_address(borrow_mut['r](address), "LOOPBACK_HOST", 0) is .Complete {} else {
                result = 3;
                break;
            }
            if tcp_listen(borrow_mut['r](listener), borrow['r](address)) is .Complete {} else {
                result = 4;
                break;
            }
            if tcp_listener_local_address(borrow['r](listener), borrow_mut['r](address)) is .Complete {} else {
                result = 5;
                break;
            }
            if eq_u32(address_port(borrow['r](address)), 0) {
                result = 6;
                break;
            }
            if parse_address(borrow_mut['r](address), "LOOPBACK_HOST", 65536) is .InvalidAddress {} else {
                result = 7;
                break;
            }
            if tcp_connect(borrow_mut['r](client), borrow['r](address)) is .Complete {} else {
                result = 8;
                break;
            }
            if tcp_connect(borrow_mut['r](client), borrow['r](address)) is .InvalidState {} else {
                result = 9;
                break;
            }
            if tcp_write(borrow_mut['r](client), payload, 4, 1) is .OutOfBounds {} else {
                result = 10;
                break;
            }
            if transferred(tcp_write(borrow_mut['r](client), payload, 1, 1), 1) {} else {
                result = 11;
            }
            break;
        }
    }
    let closed_client = close_tcp_stream(move(client));
    if eq_u32(result, 0) {
        region 'r {
            loop {
                if tcp_accept(borrow['r](listener), borrow_mut['r](stream)) is .Complete {} else {
                    result = 12;
                    break;
                }
                if transferred(tcp_read(borrow_mut['r](stream), borrow_mut['r](buffer), allocator, 0), 0) {} else {
                    result = 13;
                    break;
                }
                if transferred(tcp_read(borrow_mut['r](stream), borrow_mut['r](buffer), allocator, 268435456), 1) {} else {
                    result = 14;
                    break;
                }
                if lt_u32(65536, byte_capacity(borrow['r](buffer))) {
                    result = 17;
                    break;
                }
                if eq_u32(byte_at(borrow['r](buffer), 0), 98) {} else {
                    result = 15;
                    break;
                }
                if tcp_read(borrow_mut['r](stream), borrow_mut['r](buffer), allocator, 4) is .EndOfStream {} else {
                    result = 16;
                }
                break;
            }
        }
    }
    let closed_stream = close_tcp_stream(move(stream));
    let closed_listener = close_tcp_listener(move(listener));
    release_address(move(address));
    release_byte_buffer(move(buffer));
    return result;
}

fn udp['a, 'p](allocator: &'a Allocator, payload: &'p ByteBuffer) -> u32 effects(allocate, block, foreign, io, nondeterministic, release) {
    var client = empty_udp_socket();
    var server = empty_udp_socket();
    var client_address = empty_address();
    var server_address = empty_address();
    var sender = empty_address();
    var buffer = empty_byte_buffer();
    var result = 0;
    region 'r {
        loop {
            if parse_address(borrow_mut['r](client_address), "LOOPBACK_HOST", 0) is .Complete {} else {
                result = 21;
                break;
            }
            if udp_bind(borrow_mut['r](client), borrow['r](client_address)) is .Complete {} else {
                result = 22;
                break;
            }
            if udp_bind(borrow_mut['r](server), borrow['r](client_address)) is .Complete {} else {
                result = 23;
                break;
            }
            if udp_local_address(borrow['r](client), borrow_mut['r](client_address)) is .Complete {} else {
                result = 24;
                break;
            }
            if udp_local_address(borrow['r](server), borrow_mut['r](server_address)) is .Complete {} else {
                result = 25;
                break;
            }
            if transferred(udp_send_to(borrow_mut['r](client), borrow['r](server_address), payload, 0, 4), 4) {} else {
                result = 26;
                break;
            }
            if transferred(udp_send_to(borrow_mut['r](client), borrow['r](server_address), payload, 0, 1), 1) {} else {
                result = 38;
                break;
            }
            if transferred(udp_send_to(borrow_mut['r](client), borrow['r](server_address), payload, 4, 0), 0) {} else {
                result = 27;
                break;
            }
            if truncated(udp_recv_from(borrow_mut['r](server), borrow_mut['r](sender), borrow_mut['r](buffer), allocator, 2), 2) {} else {
                result = 28;
                break;
            }
            if same_address(borrow['r](sender), borrow['r](client_address)) {} else {
                result = 29;
                break;
            }
            if eq_u32(byte_len(borrow['r](buffer)), 2) {} else {
                result = 30;
                break;
            }
            if eq_u32(byte_at(borrow['r](buffer), 1), 98) {} else {
                result = 31;
                break;
            }
            if truncated(udp_recv_from(borrow_mut['r](server), borrow_mut['r](sender), borrow_mut['r](buffer), allocator, 0), 0) {} else {
                result = 39;
                break;
            }
            if transferred(udp_recv_from(borrow_mut['r](server), borrow_mut['r](sender), borrow_mut['r](buffer), allocator, 0), 0) {} else {
                result = 32;
                break;
            }
            if transferred(udp_send_to(borrow_mut['r](server), borrow['r](sender), payload, 2, 2), 2) {} else {
                result = 33;
                break;
            }
            if transferred(udp_recv_from(borrow_mut['r](client), borrow_mut['r](sender), borrow_mut['r](buffer), allocator, 4), 2) {} else {
                result = 34;
                break;
            }
            if same_address(borrow['r](sender), borrow['r](server_address)) {} else {
                result = 35;
                break;
            }
            if eq_u32(byte_len(borrow['r](buffer)), 4) {} else {
                result = 36;
                break;
            }
            if eq_u32(byte_at(borrow['r](buffer), 3), 100) {} else {
                result = 37;
            }
            break;
        }
    }
    let closed_client = close_udp_socket(move(client));
    let closed_server = close_udp_socket(move(server));
    release_address(move(client_address));
    release_address(move(server_address));
    release_address(move(sender));
    release_byte_buffer(move(buffer));
    return result;
}

fn main() -> u32 effects(allocate, block, foreign, io, nondeterministic, release) {
    let allocator = system_allocator();
    var payload = empty_byte_buffer();
    var result = 40;
    region 'r {
        if append_str(borrow_mut['r](payload), borrow['r](allocator), "abcd") is .Complete {
            result = tcp(borrow['r](allocator), borrow['r](payload));
            if eq_u32(result, 0) {
                result = udp(borrow['r](allocator), borrow['r](payload));
            }
        }
    }
    release_byte_buffer(move(payload));
    release_allocator(move(allocator));
    return result;
}
