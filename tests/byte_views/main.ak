mod kernel;
use kernel::write_three;
use kernel::empty;
use kernel::check_bounds;
use std::bytes::append_byte;
use std::bytes::byte_at;
use std::bytes::clear_bytes;
use std::bytes::empty_byte_buffer;
use std::bytes::release_allocator;
use std::bytes::release_byte_buffer;
use std::bytes::system_allocator;
use std::num::eq_u32;
use std::num::wrapping_add_u32;
fn write_split['r](view: &'r mut [u8], at: u32) -> bool {
    match split_bytes_mut(move(view), copy(at)) {
        OutOfBounds {
            return false;
        }
        Split(left, right) {
            match split_bytes_mut(move(left), 1u32) {
                Split(first, second) {
                    return write_three['r](move(first), move(second), move(right));
                }
                OutOfBounds {
                    return false;
                }
            }
        }
    }
}

fn split_edge['r](view: &'r mut [u8], at: u32, empty_left: bool) -> bool {
    match split_bytes_mut(move(view), copy(at)) {
        Split(left, right) {
            if copy(empty_left) {
                return empty['r](move(left));
            } else {
                return empty['r](move(right));
            }
        }
        OutOfBounds {
            return false;
        }
    }
}

fn exercise(buffer_input: own ByteBuffer, at: u32) -> u32 effects(foreign, release) {
    var buffer: own ByteBuffer = move(buffer_input);
    region 'r {
        let reference: &'r mut ByteBuffer = borrow_mut['r](buffer);
        var view: &'r mut [u8] = view_bytes_mut['r](move(reference));
        if write_split['r](move(view), copy(at)) {} else {
            release_byte_buffer(move(buffer));
            return 1u32;
        }
        if check_bounds['r](view_bytes_mut['r](borrow_mut['r](buffer))) {} else {
            release_byte_buffer(move(buffer));
            return 2u32;
        }
        if split_edge['r](view_bytes_mut['r](borrow_mut['r](buffer)), 0u32, true) {} else {
            release_byte_buffer(move(buffer));
            return 3u32;
        }
        if split_edge['r](view_bytes_mut['r](borrow_mut['r](buffer)), 4u32, false) {} else {
            release_byte_buffer(move(buffer));
            return 4u32;
        }
        let bad: &'r mut [u8] = view_bytes_mut['r](borrow_mut['r](buffer));
        match split_bytes_mut(move(bad), 4294967295u32) {
            Split(left, right) {
                release_byte_buffer(move(buffer));
                return 5u32;
            }
            OutOfBounds {
                if eq_u32(byte_at['r](borrow['r](buffer), 0u32), 11u32) {} else {
                    release_byte_buffer(move(buffer));
                    return 6u32;
                }
                if eq_u32(byte_at['r](borrow['r](buffer), 1u32), 22u32) {} else {
                    release_byte_buffer(move(buffer));
                    return 7u32;
                }
                if eq_u32(byte_at['r](borrow['r](buffer), 2u32), 33u32) {} else {
                    release_byte_buffer(move(buffer));
                    return 8u32;
                }
                if eq_u32(byte_at['r](borrow['r](buffer), 3u32), 3u32) {} else {
                    release_byte_buffer(move(buffer));
                    return 9u32;
                }
            }
        }
        clear_bytes['r](borrow_mut['r](buffer));
        if split_edge['r](view_bytes_mut['r](borrow_mut['r](buffer)), 0u32, true) {} else {
            release_byte_buffer(move(buffer));
            return 10u32;
        }
    }
    release_byte_buffer(move(buffer));
    return 0u32;
}

fn main() -> u32 effects(allocate, foreign, release) {
    var buffer: own ByteBuffer = empty_byte_buffer();
    let allocator: own Allocator = system_allocator();
    region 'r {
        let view: &'r mut [u8] = view_bytes_mut['r](borrow_mut['r](buffer));
        match split_bytes_mut(move(view), 0u32) {
            Split(left, right) {
                if empty['r](move(left)) {} else {
                    release_byte_buffer(move(buffer));
                    release_allocator(move(allocator));
                    return 11u32;
                }
                if empty['r](move(right)) {} else {
                    release_byte_buffer(move(buffer));
                    release_allocator(move(allocator));
                    return 12u32;
                }
            }
            OutOfBounds {
                release_byte_buffer(move(buffer));
                release_allocator(move(allocator));
                return 13u32;
            }
        }
        var index: u32 = 0u32;
        loop {
            if eq_u32(copy(index), 4u32) {
                break;
            } else {}
            if append_byte['r, 'r](borrow_mut['r](buffer), borrow['r](allocator), copy(index)) {} else {
                release_byte_buffer(move(buffer));
                release_allocator(move(allocator));
                return 14u32;
            }
            index = wrapping_add_u32(copy(index), 1u32);
        }
    }
    release_allocator(move(allocator));
    return exercise(move(buffer), 2u32);
}
