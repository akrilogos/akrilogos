use std::ascii::is_ascii_digit;
use std::ascii::to_ascii_lowercase;
use std::num::eq_u32;
use std::num::lt_u32;
use std::_raw::raw_stack;
use std::_raw::at;
use std::_raw::get8;
use std::_raw::get32;
use std::_raw::put8;
use std::_raw::put16;
use std::_raw::put32;
use std::_raw::move_bytes;
use std::_raw::fill_bytes;
use std::_raw::failed;
use std::_os::syscall6;
use std::_os::linux_number;
use std::_os::os_close;

pub fn network16(p: u64, value: u32) -> unit {
    put8(p, primitive_div_u32(value, 256));
    put8(at(p, 1), value);
    return unit;
}

pub fn endpoint(addr: u64, v4: bool, port: u32) -> unit {
    fill_bytes(addr, 0, 32);
    put16(addr, if v4 { 2 } else { 10 });
    return network16(at(addr, 2), port);
}

fn ipv4(p: u64, size: u32, dst: u64) -> bool {
    var i = 0;
    var part = 0;
    while lt_u32(part, 4) {
        let start = i;
        var value = 0;
        while lt_u32(i, size) and is_ascii_digit(get8(at(p, i))) {
            value = primitive_add_u32(primitive_mul_u32(value, 10), primitive_sub_u32(get8(at(p, i)), 48));
            if lt_u32(255, value) { return false; }
            i = primitive_add_u32(i, 1);
        }
        if eq_u32(i, start) or (lt_u32(primitive_add_u32(start, 1), i) and eq_u32(get8(at(p, start)), 48)) { return false; }
        put8(at(dst, part), value);
        part = primitive_add_u32(part, 1);
        if eq_u32(i, size) { return eq_u32(part, 4); }
        if !eq_u32(get8(at(p, i)), 46) { return false; }
        i = primitive_add_u32(i, 1);
    }
    return false;
}

// Fill words left to right, then expand the single optional :: gap.
fn ipv6(p: u64, size: u32, dst: u64) -> bool {
    if lt_u32(size, 2) { return false; }
    var i = 0;
    var used = 0;
    var gap = 17;
    if eq_u32(get8(p), 58) {
        if !eq_u32(get8(at(p, 1)), 58) { return false; }
        gap = 0;
        i = 2;
    }
    while lt_u32(i, size) {
        if eq_u32(used, 16) { return false; }
        let start = i;
        var value = 0;
        while lt_u32(i, size) {
            let b = to_ascii_lowercase(get8(at(p, i)));
            if eq_u32(b, 58) or eq_u32(b, 46) { break; }
            if eq_u32(primitive_sub_u32(i, start), 4) { return false; }
            var digit = 0;
            if is_ascii_digit(b) {
                digit = primitive_sub_u32(b, 48);
            } else if !lt_u32(b, 97) and lt_u32(b, 103) {
                digit = primitive_sub_u32(b, 87);
            } else { return false; }
            value = primitive_add_u32(primitive_mul_u32(value, 16), digit);
            i = primitive_add_u32(i, 1);
        }
        if eq_u32(start, i) { return false; }
        if lt_u32(i, size) and eq_u32(get8(at(p, i)), 46) {
            if lt_u32(12, used) or !ipv4(at(p, start), primitive_sub_u32(size, start), at(dst, used)) { return false; }
            used = primitive_add_u32(used, 4);
            break;
        }
        network16(at(dst, used), value);
        used = primitive_add_u32(used, 2);
        if eq_u32(i, size) { break; }
        i = primitive_add_u32(i, 1);
        if eq_u32(i, size) { return false; }
        if eq_u32(get8(at(p, i)), 58) {
            if !eq_u32(gap, 17) { return false; }
            gap = used;
            i = primitive_add_u32(i, 1);
        }
    }
    if eq_u32(gap, 17) { return eq_u32(used, 16); }
    if eq_u32(used, 16) { return false; }
    let missing = primitive_sub_u32(16, used);
    move_bytes(at(dst, primitive_add_u32(gap, missing)), at(dst, gap), primitive_sub_u32(used, gap));
    fill_bytes(at(dst, gap), 0, missing);
    return true;
}

fn scope(p: u64, size: u32, addr: u64) -> bool effects(block, foreign, io, nondeterministic) {
    if eq_u32(size, 0) { return false; }
    var index = 0;
    var i = 0;
    while lt_u32(i, size) and is_ascii_digit(get8(at(p, i))) {
        let digit = primitive_sub_u32(get8(at(p, i)), 48);
        if lt_u32(primitive_div_u32(primitive_sub_u32(0xffff_ffff, digit), 10), index) { return false; }
        index = primitive_add_u32(primitive_mul_u32(index, 10), digit);
        i = primitive_add_u32(i, 1);
    }
    if !eq_u32(i, size) {
        // SIOCGIFINDEX takes an ifreq with a 16-byte interface name.
        if !lt_u32(size, 16) { return false; }
        let request = unsafe { raw_stack(40) };
        fill_bytes(request, 0, 40);
        move_bytes(request, p, size);
        let fd = unsafe { syscall6(linux_number(41, 198), 2, 0x80002, 0, 0, 0, 0) };
        if failed(fd) { return false; }
        let result = unsafe { syscall6(linux_number(16, 29), fd, 0x8933, request, 0, 0, 0) };
        let ignored = os_close(fd);
        if failed(result) { return false; }
        index = get32(at(request, 16));
    }
    put32(at(addr, 24), index);
    return true;
}

pub fn numeric(p: u64, size: u32, port: u32, addr: u64) -> bool effects(block, foreign, io, nondeterministic) {
    var end = 0;
    var v4 = true;
    while lt_u32(end, size) {
        let b = get8(at(p, end));
        if eq_u32(b, 37) { break; }
        if eq_u32(b, 58) { v4 = false; }
        end = primitive_add_u32(end, 1);
    }
    endpoint(addr, v4, port);
    if v4 { return eq_u32(end, size) and ipv4(p, size, at(addr, 4)); }
    if !ipv6(p, end, at(addr, 8)) { return false; }
    if eq_u32(end, size) { return true; }
    let zone = primitive_add_u32(end, 1);
    return scope(at(p, zone), primitive_sub_u32(size, zone), addr);
}
