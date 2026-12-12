use std::io::println;
use std::io::read_byte;
use std::net::empty_address;
use std::net::empty_tcp_listener;
use std::net::empty_tcp_stream;
use std::net::parse_address;
use std::net::tcp_listen;
use std::net::tcp_listener_local_address;
use std::net::tcp_connect;
use std::net::tcp_accept;
use std::net::close_tcp_stream;
use std::net::close_tcp_listener;
use std::net::release_address;
use std::num::eq_u32;

fn main() -> u32 effects(allocate, block, foreign, io, nondeterministic, release) {
    var address = empty_address();
    var listener = empty_tcp_listener();
    var client = empty_tcp_stream();
    var accepted = empty_tcp_stream();
    var result = 1;
    loop {
        if !(parse_address(borrow_mut(address), "127.0.0.1", 0) is .Complete) { break; }
        if !(tcp_listen(borrow_mut(listener), borrow(address)) is .Complete) { break; }
        if !(tcp_listener_local_address(borrow(listener), borrow_mut(address)) is .Complete) { break; }
        if !(tcp_connect(borrow_mut(client), borrow(address)) is .Complete) { break; }
        if !println("queued") or !eq_u32(read_byte(), 1) { break; }
        if !(tcp_accept(borrow(listener), borrow_mut(accepted)) is .AllocationFailed) { break; }
        if !println("retry") or !eq_u32(read_byte(), 2) { break; }
        if tcp_accept(borrow(listener), borrow_mut(accepted)) is .Complete { result = 0; }
        break;
    }
    let a = close_tcp_stream(move(accepted));
    let b = close_tcp_stream(move(client));
    let c = close_tcp_listener(move(listener));
    release_address(move(address));
    return result;
}
