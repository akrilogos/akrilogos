mod kernel;
use kernel::write_three;
use kernel::forward_buffer;
use kernel::empty;
use kernel::check_bounds;
use std::bytes::append_byte;
use std::bytes::byte_at;
use std::bytes::clear_bytes;
use std::bytes::copy_byte_view;
use std::bytes::fill_byte_view;
use std::bytes::empty_byte_buffer;
use std::bytes::release_allocator;
use std::bytes::reserve_bytes;
use std::bytes::release_byte_buffer;
use std::bytes::system_allocator;
use std::num::eq_u32;
use std::num::wrapping_add_u32;
fn write_split['r](view: &'r mut [u8], at: u32) -> bool {
    match split_bytes_mut(move(view), at) {
        .OutOfBounds {
            return false;
        }
        .Split(left, right) {
            match split_bytes_mut(move(left), 1) {
                .Split(first, second) {
                    return write_three(move(first), move(second), move(right));
                }
                .OutOfBounds {
                    return false;
                }
            }
        }
    }
}

fn split_edge['r](view: &'r mut [u8], at: u32, empty_left: bool) -> bool {
    match split_bytes_mut(move(view), at) {
        .Split(left, right) {
            return if empty_left { empty(move(left)) } else { empty(move(right)) };
        }
        .OutOfBounds {
            return false;
        }
    }
}

fn exercise(buffer_input: own ByteBuffer, at: u32) -> u32 effects(foreign, release) {
    var buffer: own ByteBuffer = move(buffer_input);
    region 'r {
        let reference: &'r mut ByteBuffer = borrow_mut['r](buffer);
        var view = view_bytes_mut['r](move(reference));
        if !write_split(move(view), at) {
            release_byte_buffer(move(buffer));
            return 1;
        }
        if !check_bounds(view_bytes_mut['r](borrow_mut['r](buffer))) {
            release_byte_buffer(move(buffer));
            return 2;
        }
        if !split_edge(view_bytes_mut['r](borrow_mut['r](buffer)), 0, true) {
            release_byte_buffer(move(buffer));
            return 3;
        }
        if !split_edge(view_bytes_mut['r](borrow_mut['r](buffer)), 4, false) {
            release_byte_buffer(move(buffer));
            return 4;
        }
        let bad = view_bytes_mut['r](borrow_mut['r](buffer));
        match split_bytes_mut(move(bad), 4294967295) {
            .Split(left, right) {
                release_byte_buffer(move(buffer));
                return 5;
            }
            .OutOfBounds {
                if !eq_u32(byte_at(borrow['r](buffer), 0), 11) {
                    release_byte_buffer(move(buffer));
                    return 6;
                }
                if !eq_u32(byte_at(borrow['r](buffer), 1), 22) {
                    release_byte_buffer(move(buffer));
                    return 7;
                }
                if !eq_u32(byte_at(borrow['r](buffer), 2), 33) {
                    release_byte_buffer(move(buffer));
                    return 8;
                }
                if !eq_u32(byte_at(borrow['r](buffer), 3), 3) {
                    release_byte_buffer(move(buffer));
                    return 9;
                }
            }
        }
        let bulk = view_bytes_mut['r](borrow_mut['r](buffer));
        match split_bytes_mut(move(bulk), 2) {
            .Split(left, right) {
                if !copy_byte_view(move(right), move(left)) {
                    release_byte_buffer(move(buffer));
                    return 15;
                }
            }
            .OutOfBounds {
                release_byte_buffer(move(buffer));
                return 16;
            }
        }
        if !eq_u32(byte_at(borrow['r](buffer), 2), 11) {
            release_byte_buffer(move(buffer));
            return 17;
        }
        if !eq_u32(byte_at(borrow['r](buffer), 3), 22) {
            release_byte_buffer(move(buffer));
            return 18;
        }
        fill_byte_view(view_bytes_mut['r](borrow_mut['r](buffer)), 42);
        if !eq_u32(byte_at(borrow['r](buffer), 0), 42) {
            release_byte_buffer(move(buffer));
            return 19;
        }
        if !eq_u32(byte_at(borrow['r](buffer), 3), 42) {
            release_byte_buffer(move(buffer));
            return 20;
        }
        let forwarded = view_bytes_mut['r](forward_buffer(borrow_mut['r](buffer)));
        match split_bytes_mut(move(forwarded), 2) {
            .Split(left, right) {
                loop {
                    match split_bytes_mut(move(left), 3) {
                        .Split(first, second) {
                            release_byte_buffer(move(buffer));
                            return 21;
                        }
                        .OutOfBounds {
                            if !store_byte(right, 0, 77) {
                                release_byte_buffer(move(buffer));
                                return 22;
                            }
                            break;
                        }
                    }
                }
            }
            .OutOfBounds {
                release_byte_buffer(move(buffer));
                return 23;
            }
        }
        if !eq_u32(byte_at(borrow(buffer), 2), 77) {
            release_byte_buffer(move(buffer));
            return 24;
        }
        clear_bytes(borrow_mut['r](buffer));
        if !split_edge(view_bytes_mut['r](borrow_mut['r](buffer)), 0, true) {
            release_byte_buffer(move(buffer));
            return 10;
        }
    }
    release_byte_buffer(move(buffer));
    return 0;
}

fn main() -> u32 effects(allocate, foreign, release) {
    var buffer: own ByteBuffer = empty_byte_buffer();
    let allocator: own Allocator = system_allocator();
    region 'r {
        let view = view_bytes_mut['r](borrow_mut['r](buffer));
        match split_bytes_mut(move(view), 0) {
            .Split(left, right) {
                if !empty(move(left)) {
                    release_byte_buffer(move(buffer));
                    release_allocator(move(allocator));
                    return 11;
                }
                if !empty(move(right)) {
                    release_byte_buffer(move(buffer));
                    release_allocator(move(allocator));
                    return 12;
                }
            }
            .OutOfBounds {
                release_byte_buffer(move(buffer));
                release_allocator(move(allocator));
                return 13;
            }
        }
        var index: u32 = 0;
        loop {
            if eq_u32(index, 4) {
                break;
            } else {}
            if !append_byte(borrow_mut['r](buffer), borrow['r](allocator), index) {
                release_byte_buffer(move(buffer));
                release_allocator(move(allocator));
                return 14;
            }
            index = wrapping_add_u32(index, 1);
        }
    }
    if !reserve_bytes(borrow_mut(buffer), borrow(allocator), 8192) {
        release_byte_buffer(move(buffer));
        release_allocator(move(allocator));
        return 25;
    }
    release_allocator(move(allocator));
    return exercise(move(buffer), 2);
}
