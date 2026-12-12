use std::bytes::empty_byte_buffer;
use std::bytes::resize_bytes;
use std::bytes::system_allocator;
use std::bytes::release_allocator;
use std::bytes::release_byte_buffer;
use std::io::IoResult;
use std::io::read_byte;
use std::io::write_byte;
use std::io::write_all;
use std::io::flush_output;
use std::io::println_error;
use std::io::release_stdout;
use std::io::release_stderr;
use std::num::eq_u32;
use std::num::eq_u64;

fn partial(result: IoResult) -> bool {
    match result {
        .Complete(n) { return false; }
        .Eof(n) { return false; }
        .OutOfBounds { return false; }
        .LimitExceeded(n) { return false; }
        .AllocationFailed(n) { return false; }
        .NotOpen { return false; }
        .AlreadyOpen { return false; }
        .InvalidPath { return false; }
        .NotFound { return false; }
        .PermissionDenied { return false; }
        .Interrupted(n) { return false; }
        .WouldBlock(n) { return eq_u64(n, 8191); }
        .BrokenPipe(n) { return false; }
        .NoSpace(n) { return false; }
        .IoError(n) { return false; }
    }
}

fn main(output: own Stdout, error: own Stderr) -> u32 effects(allocate, block, foreign, io, nondeterministic, release) {
    let allocator = system_allocator();
    var bytes = empty_byte_buffer();
    var status = 23;
    if !(resize_bytes(borrow_mut(bytes), borrow(allocator), 8192, 66u8) is .Complete) { status = 1; }
    if !write_byte(65) { status = 2; }
    // A occupies the first byte. The full socket prevents flushing the
    // remaining 8191 bytes and the last B has not been accepted yet.
    let result = write_all(borrow(output), borrow(bytes), 0, 8192);
    if !partial(result) { status = 3; }
    if flush_output(borrow(output)) { status = 5; }
    if !println_error(borrow(error), "blocked") { status = 6; }
    if !eq_u32(read_byte(), 1) { status = 7; }
    if !flush_output(borrow(output)) { status = 8; }
    if !(write_all(borrow(output), borrow(bytes), 8191, 1) is .Complete) { status = 9; }
    release_byte_buffer(move(bytes));
    release_allocator(move(allocator));
    release_stdout(move(output));
    release_stderr(move(error));
    return status;
}
