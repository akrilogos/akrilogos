use std::bytes::byte_at;
use std::bytes::byte_len;
use std::bytes::empty_byte_buffer;
use std::bytes::release_byte_buffer;
use std::collections::array_list_append;
use std::collections::array_list_get;
use std::collections::array_list_lower_bound;
use std::collections::empty_array_list;
use std::collections::release_array_list;
use std::fs::read_file_to_end;
use std::io::ReadToEnd;
use std::io::read_to_end;
use std::num::eq_u32;
use std::num::wrapping_sub_u32;
use std::unicode::utf8_validate;

// A successful load transfers the file ID, original UTF-8 bytes and line
// starts together. Failure paths consume all partially built storage.
pub enum Source {
    Ready(u32, own ByteBuffer, own ArrayList[u32]),
    IoError,
    LimitExceeded,
    AllocationFailed,
    InvalidUtf8(u32),
}

pub enum Location { Position(u32, u32), OutOfBounds }

// Leave room for lookahead and the one-based column at EOF.
pub fn source_limit() -> u32 { return 0xffff_fffe; }

fn index_lines['b, 'l, 'a](bytes: &'b ByteBuffer, lines: &'l mut ArrayList[u32], allocator: &'a Allocator) -> bool effects(allocate, foreign) {
    if !array_list_append(borrow_mut(lines), allocator, 0) { return false; }
    let length = byte_len(bytes);
    var pos = 0;
    while less_u32(pos, length) {
        let byte = byte_at(bytes, pos);
        pos = add_wrapping_u32(pos, 1);
        if eq_u32(byte, 13) and eq_u32(byte_at(bytes, pos), 10) {
            pos = add_wrapping_u32(pos, 1);
        }
        if eq_u32(byte, 10) or eq_u32(byte, 13) {
            if !array_list_append(borrow_mut(lines), allocator, pos) { return false; }
        }
    }
    return true;
}

pub fn source_from_bytes['a](file: u32, bytes: own ByteBuffer, allocator: &'a Allocator) -> Source effects(allocate, foreign, release) {
    let length = byte_len(borrow(bytes));
    if less_u32(source_limit(), length) {
        release_byte_buffer(move(bytes));
        return Source::LimitExceeded;
    }
    match utf8_validate(borrow(bytes), 0, length) {
        .InvalidUtf8(offset) {
            release_byte_buffer(move(bytes));
            return Source::InvalidUtf8(offset);
        }
        .OutOfBounds {
            release_byte_buffer(move(bytes));
            return Source::LimitExceeded;
        }
        .Valid {}
    }
    var lines = empty_array_list[u32]();
    if !index_lines(borrow(bytes), borrow_mut(lines), allocator) {
        release_array_list(move(lines));
        release_byte_buffer(move(bytes));
        return Source::AllocationFailed;
    }
    return Source::Ready(file, move(bytes), move(lines));
}

fn finish_read['a](file: u32, bytes: own ByteBuffer, allocator: &'a Allocator, result: ReadToEnd) -> Source effects(allocate, foreign, release) {
    if result is .Complete { return source_from_bytes(file, move(bytes), allocator); }
    release_byte_buffer(move(bytes));
    if result is .IoError { return Source::IoError; }
    if result is .LimitExceeded { return Source::LimitExceeded; }
    return Source::AllocationFailed;
}

pub fn read_source['s, 'a](file: u32, input: &'s Stdin, allocator: &'a Allocator) -> Source effects(allocate, block, foreign, io, nondeterministic, release) {
    var bytes = empty_byte_buffer();
    let result = read_to_end(input, borrow_mut(bytes), allocator, source_limit());
    return finish_read(file, move(bytes), allocator, result);
}

pub fn read_source_file['s, 'a](file: u32, input: &'s mut File, allocator: &'a Allocator) -> Source effects(allocate, block, foreign, io, nondeterministic, release) {
    var bytes = empty_byte_buffer();
    let result = read_file_to_end(move(input), borrow_mut(bytes), allocator, source_limit());
    return finish_read(file, move(bytes), allocator, result);
}

// Both line and byte column start at one. The first line starts at byte 0.
// Searching for offset + 1 includes a line starting exactly at offset.
pub fn locate['l](lines: &'l ArrayList[u32], length: u32, offset: u32) -> Location effects(foreign) {
    if less_u32(length, offset) or less_u32(source_limit(), length) { return Location::OutOfBounds; }
    let line = array_list_lower_bound(lines, add_wrapping_u32(offset, 1));
    var start = 0;
    if eq_u32(line, 0) or !array_list_get(lines, wrapping_sub_u32(line, 1), borrow_mut(start)) {
        return Location::OutOfBounds;
    }
    return Location::Position(line, add_wrapping_u32(wrapping_sub_u32(offset, start), 1));
}
