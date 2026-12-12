use std::bytes::append_str;
use std::bytes::byte_at;
use std::bytes::byte_capacity;
use std::bytes::byte_len;
use std::bytes::clear_bytes;
use std::bytes::copy_byte_range;
use std::bytes::delete_byte_range;
use std::bytes::empty_byte_buffer;
use std::bytes::fill_byte_range;
use std::bytes::insert_byte;
use std::bytes::release_allocator;
use std::bytes::release_byte_buffer;
use std::bytes::resize_bytes;
use std::bytes::shrink_bytes;
use std::bytes::split_bytes_off;
use std::bytes::system_allocator;
use std::num::eq_u32;

fn main() -> u32 effects(allocate, foreign, release) {
    let a = system_allocator();
    var b = empty_byte_buffer();
    var tail = empty_byte_buffer();
    var status = 0;
    if !copy_byte_range(borrow_mut(b), 0, 0, 0) { status = 1; }
    if !fill_byte_range(borrow_mut(b), 0, 0, 0u8) { status = 2; }
    if !(append_str(borrow_mut(b), borrow(a), "abc") is .Complete) { status = 3; }
    if !(resize_bytes(borrow_mut(b), borrow(a), 32768, 90u8) is .Complete) { status = 4; }
    // Force both overlapping directions across several pages.
    if !copy_byte_range(borrow_mut(b), 1, 0, 32767) { status = 5; }
    if !eq_u32(byte_at(borrow(b), 3), 99) or !eq_u32(byte_at(borrow(b), 32767), 90) { status = 6; }
    if !copy_byte_range(borrow_mut(b), 0, 1, 32767) { status = 7; }
    if !eq_u32(byte_at(borrow(b), 1), 98) or !eq_u32(byte_at(borrow(b), 2), 99) { status = 8; }
    if copy_byte_range(borrow_mut(b), 0xffff_ffff, 1, 2) { status = 9; }
    if !delete_byte_range(borrow_mut(b), 1, 1) { status = 10; }
    if !(insert_byte(borrow_mut(b), borrow(a), 1, 0u8) is .Complete) { status = 11; }
    if !(split_bytes_off(borrow_mut(b), borrow(a), 3, borrow_mut(tail)) is .Complete) { status = 12; }
    release_allocator(move(a));
    if !shrink_bytes(borrow_mut(b)) or !eq_u32(byte_capacity(borrow(b)), 3) { status = 13; }
    if !eq_u32(byte_at(borrow(b), 1), 0) or !eq_u32(byte_at(borrow(b), 2), 99) { status = 14; }
    if !eq_u32(byte_len(borrow(tail)), 32765) or !eq_u32(byte_at(borrow(tail), 32764), 90) { status = 15; }
    clear_bytes(borrow_mut(tail));
    if !shrink_bytes(borrow_mut(tail)) or !eq_u32(byte_capacity(borrow(tail)), 0) { status = 16; }
    release_byte_buffer(move(tail));
    release_byte_buffer(move(b));
    return status;
}
