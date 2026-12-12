use std::bytes::byte_at;
use std::bytes::byte_len;
use std::bytes::empty_byte_buffer;
use std::bytes::release_allocator;
use std::bytes::release_byte_buffer;
use std::bytes::system_allocator;
use std::io::IoResult;
use std::io::read_line;
use std::io::read_exact;
use std::io::read_byte;
use std::io::write_all;
use std::io::write_byte;
use std::io::write_u32_to;
use std::io::write_u64;
use std::io::println_error;
use std::io::copy_stream;
use std::io::release_stdin;
use std::io::release_stdout;
use std::io::release_stderr;
use std::num::eq_u32;
use std::num::eq_u64;

fn count(result: IoResult) -> u64 {
    match result {
        .Complete(n) { return n; }
        .Eof(n) { return n; }
        .LimitExceeded(n) { return n; }
        .AllocationFailed(n) { return n; }
        .Interrupted(n) { return n; }
        .WouldBlock(n) { return n; }
        .BrokenPipe(n) { return n; }
        .NoSpace(n) { return n; }
        .IoError(n) { return n; }
        .OutOfBounds { return 0; }
        .NotOpen { return 0; }
        .AlreadyOpen { return 0; }
        .InvalidPath { return 0; }
        .NotFound { return 0; }
        .PermissionDenied { return 0; }
    }
}

fn main(input: own Stdin, output: own Stdout, error: own Stderr) -> u32 effects(allocate, block, foreign, io, nondeterministic, release) {
    let allocator = system_allocator();
    var data = empty_byte_buffer();
    var status = 0;
    let limited = read_line(borrow(input), borrow_mut(data), borrow(allocator), 2);
    if !(limited is .LimitExceeded) or !eq_u64(count(limited), 2) { status = 1; }
    if !eq_u32(read_byte(), 99) { status = 2; }
    let line = read_line(borrow(input), borrow_mut(data), borrow(allocator), 3);
    if !(line is .Complete) or !eq_u64(count(line), 1) { status = 3; }
    if !(read_exact(borrow(input), borrow_mut(data), borrow(allocator), 0xffff_ffff) is .LimitExceeded) { status = 4; }
    if !(read_exact(borrow(input), borrow_mut(data), borrow(allocator), 0) is .Complete) { status = 5; }
    let exact = read_exact(borrow(input), borrow_mut(data), borrow(allocator), 2);
    if !(exact is .Complete) or !eq_u64(count(exact), 2) { status = 6; }
    if !eq_u32(byte_len(borrow(data)), 5) or !eq_u32(byte_at(borrow(data), 4), 255) { status = 7; }
    if !(write_all(borrow(output), borrow(data), 1, 5) is .OutOfBounds) { status = 8; }
    if !eq_u64(count(write_all(borrow(output), borrow(data), 0, 5)), 5) { status = 9; }
    if write_byte(256) or !write_u32_to(borrow(output), 0) or !write_byte(32) { status = 10; }
    if !write_u64(18446744073709551615) { status = 11; }
    if !println_error(borrow(error), "err\0or") { status = 12; }
    let copied = copy_stream(borrow(input), borrow(output));
    if !(copied is .Complete) or !eq_u64(count(copied), 20000) { status = 13; }
    if !(read_exact(borrow(input), borrow_mut(data), borrow(allocator), 1) is .Eof) { status = 14; }
    // Exit must flush the remaining standard output bytes.
    release_byte_buffer(move(data));
    release_allocator(move(allocator));
    release_stderr(move(error));
    release_stdout(move(output));
    release_stdin(move(input));
    return status;
}
