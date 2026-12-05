use std::bytes::append_str;
use std::bytes::byte_at;
use std::bytes::byte_len;
use std::bytes::clear_bytes;
use std::bytes::empty_byte_buffer;
use std::bytes::release_allocator;
use std::bytes::release_byte_buffer;
use std::bytes::replace_byte_range;
use std::bytes::resize_bytes;
use std::bytes::system_allocator;
use std::hash::adler32;
use std::hash::crc32;
use std::hash::fnv1a_64;
use std::hex::HexCase;
use std::hex::decode;
use std::hex::encode;
use std::num::eq_u32;
use std::num::eq_u64;
fn hash_checks['b](source: &'b ByteBuffer) -> bool effects(foreign) {
    match crc32(source, 1, 9) {
        .Value(value) {
            if !eq_u32(value, 3421780262) {
                return false;
            }
        }
        .OutOfBounds {
            return false;
        }
    }
    match adler32(source, 1, 9) {
        .Value(value) {
            if !eq_u32(value, 152961502) {
                return false;
            }
        }
        .OutOfBounds {
            return false;
        }
    }
    match fnv1a_64(source, 1, 9) {
        .Value(value) {
            if !eq_u64(value, 492395637191921148u64) {
                return false;
            }
        }
        .OutOfBounds {
            return false;
        }
    }
    match crc32(source, 11, 0) {
        .Value(value) {
            if !eq_u32(value, 0) {
                return false;
            }
        }
        .OutOfBounds {
            return false;
        }
    }
    match adler32(source, 11, 0) {
        .Value(value) {
            if !eq_u32(value, 1) {
                return false;
            }
        }
        .OutOfBounds {
            return false;
        }
    }
    match fnv1a_64(source, 11, 0) {
        .Value(value) {
            if !eq_u64(value, 14695981039346656037u64) {
                return false;
            }
        }
        .OutOfBounds {
            return false;
        }
    }
    return crc32(source, 4294967295, 1) is .OutOfBounds;
}

fn exercise['a](allocator: &'a Allocator, source: own ByteBuffer, destination: own ByteBuffer) -> u32 effects(allocate, foreign, release) {
    var input = move(source);
    var output = move(destination);
    var failure = 0u32;
    if !(append_str(borrow_mut(input), allocator, "x123456789x") is .Complete) {
        failure = 1;
    }
    if !hash_checks(borrow(input)) {
        failure = 2;
    }
    clear_bytes(borrow_mut(input));
    if !(append_str(borrow_mut(input), allocator, "!aF00z1?f") is .Complete) {
        failure = 3;
    }
    if !(decode(borrow_mut(output), allocator, borrow(input), 1, 4) is .Complete) {
        failure = 4;
    }
    if !(decode(borrow_mut(output), allocator, borrow(input), 1, 6) is .InvalidEncoding) {
        failure = 5;
    }
    if !(decode(borrow_mut(output), allocator, borrow(input), 1, 3) is .InvalidEncoding) {
        failure = 6;
    }
    if !(decode(borrow_mut(output), allocator, borrow(input), 9, 1) is .OutOfBounds) {
        failure = 7;
    }
    if !(encode(borrow_mut(output), allocator, borrow(input), 9, 0, HexCase::Upper) is .Complete) {
        failure = 8;
    }
    region 'b {
        let bytes = borrow['b](output);
        if !(eq_u32(byte_len(bytes), 2) and eq_u32(byte_at(bytes, 0), 175) and eq_u32(byte_at(bytes, 1), 0)) {
            failure = 9;
        }
    }
    clear_bytes(borrow_mut(input));
    if !(encode(borrow_mut(input), allocator, borrow(output), 0, 2, HexCase::Upper) is .Complete) {
        failure = 10;
    }
    if !(encode(borrow_mut(input), allocator, borrow(output), 0, 1, HexCase::Lower) is .Complete) {
        failure = 11;
    }
    region 'b {
        let bytes = borrow['b](input);
        if !(eq_u32(byte_len(bytes), 6) and eq_u32(byte_at(bytes, 0), 65) and eq_u32(byte_at(bytes, 1), 70) and eq_u32(byte_at(bytes, 4), 97) and eq_u32(byte_at(bytes, 5), 102)) {
            failure = 12;
        }
    }
    if !(replace_byte_range(borrow_mut(output), allocator, 0, 1, borrow(input), 0, 2) is .Complete) {
        failure = 13;
    }
    region 'b {
        let bytes = borrow['b](output);
        if !(eq_u32(byte_len(bytes), 3) and eq_u32(byte_at(bytes, 0), 65) and eq_u32(byte_at(bytes, 1), 70) and eq_u32(byte_at(bytes, 2), 0)) {
            failure = 14;
        }
    }
    if !(replace_byte_range(borrow_mut(output), allocator, 0, 1, borrow(input), 6, 1) is .OutOfBounds) {
        failure = 15;
    }
    if !(replace_byte_range(borrow_mut(output), allocator, 1, 1, borrow(input), 6, 0) is .Complete) {
        failure = 16;
    }
    if !(replace_byte_range(borrow_mut(output), allocator, 2, 0, borrow(input), 5, 1) is .Complete) {
        failure = 17;
    }
    region 'b {
        let bytes = borrow['b](output);
        if !(eq_u32(byte_len(bytes), 3) and eq_u32(byte_at(bytes, 0), 65) and eq_u32(byte_at(bytes, 1), 0) and eq_u32(byte_at(bytes, 2), 102)) {
            failure = 18;
        }
    }
    clear_bytes(borrow_mut(input));
    if !(resize_bytes(borrow_mut(input), allocator, 11106, 255) is .Complete) {
        failure = 19;
    }
    region 'hash {
        let bytes = borrow['hash](input);
        match adler32(bytes, 1, 11105) {
            .Value(value) {
                if !eq_u32(value, 933443621) {
                    failure = 20;
                }
            }
            .OutOfBounds {
                failure = 21;
            }
        }
        match crc32(bytes, 1, 11105) {
            .Value(value) {
                if !eq_u32(value, 3157514257) {
                    failure = 22;
                }
            }
            .OutOfBounds {
                failure = 23;
            }
        }
    }
    release_byte_buffer(move(input));
    release_byte_buffer(move(output));
    return failure;
}

fn main() -> u32 effects(allocate, foreign, release) {
    let allocator = system_allocator();
    let status = exercise(borrow(allocator), empty_byte_buffer(), empty_byte_buffer());
    release_allocator(move(allocator));
    return status;
}
