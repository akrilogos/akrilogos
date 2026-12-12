use std::net::address_port;
use std::net::empty_address;
use std::net::parse_address;
use std::net::release_address;
use std::net::same_address;
use std::num::eq_u32;

fn main() -> u32 effects(allocate, block, foreign, io, nondeterministic, release) {
    var a = empty_address();
    var b = empty_address();
    var result = 1;
    loop {
        if !same_address(borrow(a), borrow(b)) or !eq_u32(address_port(borrow(a)), 0) { break; }
        if !(parse_address(borrow_mut(a), "255.0.1.2", 65535) is .Complete) { break; }
        if !eq_u32(address_port(borrow(a)), 65535) { break; }
        if !(parse_address(borrow_mut(b), "255.0.1.2", 65535) is .Complete) { break; }
        if !(parse_address(borrow_mut(a), "256.0.1.2", 1) is .InvalidAddress) { break; }
        if !(parse_address(borrow_mut(a), "localhost", 1) is .InvalidAddress) { break; }
        if !(parse_address(borrow_mut(a), "127.0.0.1\0", 1) is .InvalidAddress) { break; }
        if !same_address(borrow(a), borrow(b)) { break; }
        result = 2;
        if !(parse_address(borrow_mut(a), "2001:0DB8:0:0:0:0:0:1", 443) is .Complete) { break; }
        if !(parse_address(borrow_mut(b), "2001:db8::1", 443) is .Complete) { break; }
        if !same_address(borrow(a), borrow(b)) { break; }
        if !(parse_address(borrow_mut(a), "2001::ab::1", 80) is .InvalidAddress) { break; }
        if !(parse_address(borrow_mut(a), "1:2:3:4:5:6:7:8:9", 80) is .InvalidAddress) { break; }
        if !(parse_address(borrow_mut(a), "1:2:3:4:5:6:7:", 80) is .InvalidAddress) { break; }
        if !same_address(borrow(a), borrow(b)) { break; }
        result = 3;
        if !(parse_address(borrow_mut(a), "::ffff:192.0.2.1", 0) is .Complete) { break; }
        if !(parse_address(borrow_mut(b), "::FFFF:c000:201", 0) is .Complete) { break; }
        if !same_address(borrow(a), borrow(b)) { break; }
        if !(parse_address(borrow_mut(a), "fe80::1%3", 1) is .Complete) { break; }
        if !(parse_address(borrow_mut(b), "fe80::1%4", 1) is .Complete) { break; }
        if same_address(borrow(a), borrow(b)) { break; }
        if !(parse_address(borrow_mut(a), "fe80::1%4294967296", 1) is .InvalidAddress) { break; }
        if !(parse_address(borrow_mut(b), "fe80::1%3", 1) is .Complete) { break; }
        if !same_address(borrow(a), borrow(b)) { break; }
        result = 0;
        break;
    }
    release_address(move(a));
    release_address(move(b));
    return result;
}
