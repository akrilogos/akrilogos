use std::bytes::byte_at;
use std::bytes::byte_len;
use std::bytes::empty_byte_buffer;
use std::bytes::release_allocator;
use std::bytes::release_byte_buffer;
use std::bytes::system_allocator;
use std::bytes::append_str;
use std::bytes::clear_bytes;
use std::io::empty_buffered_reader;
use std::io::empty_buffered_writer;
use std::io::open_buffered_reader;
use std::io::open_buffered_writer;
use std::io::buffered_read_exact;
use std::io::buffered_read_line;
use std::io::buffered_read_until;
use std::io::buffered_write_all;
use std::io::flush_buffered_writer;
use std::io::close_buffered_reader;
use std::io::close_buffered_writer;
use std::io::copy_buffered;
use std::num::eq_u32;

fn main() -> u32 effects(allocate, block, foreign, io, nondeterministic, release) {
    let a = system_allocator();
    var path = empty_byte_buffer();
    var data = empty_byte_buffer();
    var reader = empty_buffered_reader();
    var writer = empty_buffered_writer();
    var status = 0;
    if !(flush_buffered_writer(borrow_mut(writer)) is .NotOpen) { status = 1; }
    if !(open_buffered_reader(borrow_mut(reader), borrow(path), 0) is .InvalidPath) { status = 2; }
    if !(append_str(borrow_mut(path), borrow(a), "bad\0name") is .Complete) { status = 3; }
    if !(open_buffered_writer(borrow_mut(writer), borrow(path), 3) is .InvalidPath) { status = 4; }
    clear_bytes(borrow_mut(path));
    if !(append_str(borrow_mut(path), borrow(a), "input.bin") is .Complete) { status = 5; }
    if !(open_buffered_reader(borrow_mut(reader), borrow(path), 3) is .Complete) { status = 6; }
    if !(open_buffered_reader(borrow_mut(reader), borrow(path), 2) is .AlreadyOpen) { status = 7; }
    clear_bytes(borrow_mut(path));
    if !(append_str(borrow_mut(path), borrow(a), "output.bin") is .Complete) { status = 8; }
    if !(open_buffered_writer(borrow_mut(writer), borrow(path), 5) is .Complete) { status = 9; }
    if !(buffered_read_line(borrow_mut(reader), borrow_mut(data), borrow(a), 4) is .LimitExceeded) { status = 10; }
    if !(buffered_read_line(borrow_mut(reader), borrow_mut(data), borrow(a), 6) is .Complete) { status = 11; }
    if !(buffered_read_until(borrow_mut(reader), borrow_mut(data), borrow(a), 0u8, 8) is .Complete) { status = 12; }
    if !eq_u32(byte_len(borrow(data)), 8) or !eq_u32(byte_at(borrow(data), 7), 0) { status = 13; }
    if !(buffered_write_all(borrow_mut(writer), borrow(data), 3, 8) is .OutOfBounds) { status = 14; }
    if !(buffered_write_all(borrow_mut(writer), borrow(data), 0, 4) is .Complete) { status = 15; }
    if !(flush_buffered_writer(borrow_mut(writer)) is .Complete) { status = 16; }
    if !(buffered_write_all(borrow_mut(writer), borrow(data), 4, 4) is .Complete) { status = 17; }
    if !(copy_buffered(borrow_mut(reader), borrow_mut(writer)) is .Complete) { status = 18; }
    if !(buffered_read_exact(borrow_mut(reader), borrow_mut(data), borrow(a), 1) is .Eof) { status = 19; }
    if !(close_buffered_writer(move(writer)) is .Complete) { status = 20; }
    if !(close_buffered_reader(move(reader)) is .Complete) { status = 21; }
    release_byte_buffer(move(data));
    release_byte_buffer(move(path));
    release_allocator(move(a));
    return status;
}
