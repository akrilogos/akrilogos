use std::bytes::AppendBytes;
use std::bytes::append_str;
use std::bytes::byte_at;
use std::bytes::byte_len;
use std::bytes::clear_bytes;
use std::bytes::empty_byte_buffer;
use std::bytes::release_allocator;
use std::bytes::release_byte_buffer;
use std::bytes::replace_byte_range;
use std::bytes::system_allocator;
use std::hash::Hash32;
use std::hash::Hash64;
use std::hash::adler32;
use std::hash::crc32;
use std::hash::fnv1a_64;
use std::hex::HexCase;
use std::hex::HexResult;
use std::hex::decode;
use std::hex::encode;
use std::num::eq_u32;
use std::num::eq_u64;
fn hash_checks['b](source: &'b ByteBuffer) -> bool effects(foreign) {
    match crc32(source, 1, 9) {
        .Value(value) {
            if eq_u32(value, 3421780262) {} else {
                return false;
            }
        }
        .OutOfBounds {
            return false;
        }
    }
    match adler32(source, 1, 9) {
        .Value(value) {
            if eq_u32(value, 152961502) {} else {
                return false;
            }
        }
        .OutOfBounds {
            return false;
        }
    }
    match fnv1a_64(source, 1, 9) {
        .Value(value) {
            if eq_u64(value, 492395637191921148u64) {} else {
                return false;
            }
        }
        .OutOfBounds {
            return false;
        }
    }
    match crc32(source, 11, 0) {
        .Value(value) {
            if eq_u32(value, 0) {} else {
                return false;
            }
        }
        .OutOfBounds {
            return false;
        }
    }
    match adler32(source, 11, 0) {
        .Value(value) {
            if eq_u32(value, 1) {} else {
                return false;
            }
        }
        .OutOfBounds {
            return false;
        }
    }
    match fnv1a_64(source, 11, 0) {
        .Value(value) {
            if eq_u64(value, 14695981039346656037u64) {} else {
                return false;
            }
        }
        .OutOfBounds {
            return false;
        }
    }
    match crc32(source, 4294967295, 1) {
        .Value(value) {
            return false;
        }
        .OutOfBounds {
            return true;
        }
    }
}

fn hex_status(result: HexResult) -> u32 {
    match result {
        .Complete {
            return 0;
        }
        .OutOfBounds {
            return 1;
        }
        .InvalidEncoding {
            return 2;
        }
        .LimitExceeded {
            return 3;
        }
        .AllocationFailed {
            return 4;
        }
    }
}

fn byte_status(result: AppendBytes) -> u32 {
    match result {
        .Complete {
            return 0;
        }
        .OutOfBounds {
            return 1;
        }
        .LimitExceeded {
            return 2;
        }
        .AllocationFailed {
            return 3;
        }
    }
}

fn exercise['a](allocator: &'a Allocator, source: own ByteBuffer, destination: own ByteBuffer) -> u32 effects(allocate, foreign, release) {
    var input = move(source);
    var output = move(destination);
    var failure = 0u32;
    region 'b {
        if eq_u32(byte_status(append_str(borrow_mut['b](input), allocator, "x123456789x")), 0) {} else {
            failure = 1;
        }
    }
    region 'b {
        if hash_checks(borrow['b](input)) {} else {
            failure = 2;
        }
    }
    region 'b {
        clear_bytes(borrow_mut['b](input));
    }
    region 'b {
        if eq_u32(byte_status(append_str(borrow_mut['b](input), allocator, "!aF00z1?f")), 0) {} else {
            failure = 3;
        }
    }
    region 'b {
        if eq_u32(hex_status(decode(borrow_mut['b](output), allocator, borrow['b](input), 1, 4)), 0) {} else {
            failure = 4;
        }
    }
    region 'b {
        if eq_u32(hex_status(decode(borrow_mut['b](output), allocator, borrow['b](input), 1, 6)), 2) {} else {
            failure = 5;
        }
    }
    region 'b {
        if eq_u32(hex_status(decode(borrow_mut['b](output), allocator, borrow['b](input), 1, 3)), 2) {} else {
            failure = 6;
        }
    }
    region 'b {
        if eq_u32(hex_status(decode(borrow_mut['b](output), allocator, borrow['b](input), 9, 1)), 1) {} else {
            failure = 7;
        }
    }
    region 'b {
        if eq_u32(hex_status(encode(borrow_mut['b](output), allocator, borrow['b](input), 9, 0, HexCase::Upper)), 0) {} else {
            failure = 8;
        }
    }
    region 'b {
        let bytes = borrow['b](output);
        if eq_u32(byte_len(bytes), 2) and eq_u32(byte_at(bytes, 0), 175) and eq_u32(byte_at(bytes, 1), 0) {} else {
            failure = 9;
        }
    }
    region 'b {
        clear_bytes(borrow_mut['b](input));
    }
    region 'b {
        if eq_u32(hex_status(encode(borrow_mut['b](input), allocator, borrow['b](output), 0, 2, HexCase::Upper)), 0) {} else {
            failure = 10;
        }
    }
    region 'b {
        if eq_u32(hex_status(encode(borrow_mut['b](input), allocator, borrow['b](output), 0, 1, HexCase::Lower)), 0) {} else {
            failure = 11;
        }
    }
    region 'b {
        let bytes = borrow['b](input);
        if eq_u32(byte_len(bytes), 6) and eq_u32(byte_at(bytes, 0), 65) and eq_u32(byte_at(bytes, 1), 70) and eq_u32(byte_at(bytes, 4), 97) and eq_u32(byte_at(bytes, 5), 102) {} else {
            failure = 12;
        }
    }
    region 'b {
        if eq_u32(byte_status(replace_byte_range(borrow_mut['b](output), allocator, 0, 1, borrow['b](input), 0, 2)), 0) {} else {
            failure = 13;
        }
    }
    region 'b {
        let bytes = borrow['b](output);
        if eq_u32(byte_len(bytes), 3) and eq_u32(byte_at(bytes, 0), 65) and eq_u32(byte_at(bytes, 1), 70) and eq_u32(byte_at(bytes, 2), 0) {} else {
            failure = 14;
        }
    }
    region 'b {
        if eq_u32(byte_status(replace_byte_range(borrow_mut['b](output), allocator, 0, 1, borrow['b](input), 6, 1)), 1) {} else {
            failure = 15;
        }
    }
    region 'b {
        if eq_u32(byte_status(replace_byte_range(borrow_mut['b](output), allocator, 1, 1, borrow['b](input), 6, 0)), 0) {} else {
            failure = 16;
        }
    }
    region 'b {
        if eq_u32(byte_status(replace_byte_range(borrow_mut['b](output), allocator, 2, 0, borrow['b](input), 5, 1)), 0) {} else {
            failure = 17;
        }
    }
    region 'b {
        let bytes = borrow['b](output);
        if eq_u32(byte_len(bytes), 3) and eq_u32(byte_at(bytes, 0), 65) and eq_u32(byte_at(bytes, 1), 0) and eq_u32(byte_at(bytes, 2), 102) {} else {
            failure = 18;
        }
    }
    release_byte_buffer(move(input));
    release_byte_buffer(move(output));
    return failure;
}

fn main() -> u32 effects(allocate, foreign, release) {
    let allocator = system_allocator();
    var status = 0u32;
    region 'a {
        status = exercise(borrow['a](allocator), empty_byte_buffer(), empty_byte_buffer());
    }
    release_allocator(move(allocator));
    return status;
}
