use std::bytes::append_byte;
use std::bytes::byte_capacity;
use std::bytes::byte_len;
use std::bytes::empty_byte_buffer;
use std::bytes::release_allocator;
use std::bytes::release_byte_buffer;
use std::bytes::reserve_bytes;
use std::bytes::system_allocator;
use std::num::eq_u32;
use std::num::eq_u8;

fn exercise(input: own ByteBuffer) -> u32 effects(allocate, foreign, release) {
    var buffer = move(input);
    let allocator = system_allocator();
    var status = 0u32;
    if !append_byte(borrow_mut(buffer), borrow(allocator), 19u32) {
        status = 1;
    } else {
        let capacity = byte_capacity(borrow(buffer));
        if reserve_bytes(borrow_mut(buffer), borrow(allocator), 8192u32)
            or !eq_u32(byte_capacity(borrow(buffer)), capacity)
            or !eq_u32(byte_len(borrow(buffer)), 1u32) {
            status = 2;
        }
        if !reserve_bytes(borrow_mut(buffer), borrow(allocator), 8192u32) {
            status = 3;
        }
        region 'r {
            let view = view_bytes_mut['r](borrow_mut['r](buffer));
            match load_byte(view, 0u32) {
                .Byte(value) { if !eq_u8(value, 19u8) { status = 4; } }
                .OutOfBounds { status = 5; }
            }
            if !(load_byte(view, 1u32) is .OutOfBounds) { status = 6; }
        }
    }
    release_allocator(move(allocator));
    release_byte_buffer(move(buffer));
    return status;
}

fn main() -> u32 effects(allocate, foreign, release) {
    return exercise(empty_byte_buffer());
}
