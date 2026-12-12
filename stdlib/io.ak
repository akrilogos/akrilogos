use std::_raw::at;
use std::_raw::get64;
use std::_raw::put8;
use std::_raw::wide;
use std::_raw::low;
use std::_raw::raw_stack;
use std::_raw::text_address;
use std::_buffer::address;
use std::_buffer::length;
use std::_buffer::slot;
use std::_buffer::allocation;
use std::_stream::lock;
use std::_stream::unlock;
use std::_stream::flush;
use std::_stream::open_stream;
use std::_stream::close_stream;
use std::_stream::next_byte;
use std::_stream::read_into;
use std::_stream::read_status;
use std::_stream::write_range;
use std::_stream::write_data;
use std::_stream::copy_data;

// Entry capabilities refer to process-owned stream storage. Dropping a
// capability consumes the permission without closing the process descriptor.
extern "builtin" fn raw_stdin() -> u64;
extern "builtin" fn raw_stdout() -> u64;
extern "builtin" fn raw_addr_input['s](stream: &'s Stdin) -> u64;
extern "builtin" fn raw_addr_output['s](stream: &'s Stdout) -> u64;
extern "builtin" fn raw_addr_error['s](stream: &'s Stderr) -> u64;
extern "builtin" fn raw_drop_input(stream: own Stdin) -> unit effects(foreign);
extern "builtin" fn raw_drop_output(stream: own Stdout) -> unit effects(foreign);
extern "builtin" fn raw_drop_error(stream: own Stderr) -> unit effects(foreign);
extern "builtin" fn raw_own_reader(address: u64) -> own BufferedReader;
extern "builtin" fn raw_own_writer(address: u64) -> own BufferedWriter;
extern "builtin" fn raw_addr_reader['s](stream: &'s mut BufferedReader) -> u64;
extern "builtin" fn raw_addr_writer['s](stream: &'s mut BufferedWriter) -> u64;
extern "builtin" fn raw_addr_owned_reader(stream: own BufferedReader) -> u64;
extern "builtin" fn raw_addr_owned_writer(stream: own BufferedWriter) -> u64;

fn input_handle['s](stream: &'s Stdin) -> u64 {
    return get64(unsafe { raw_addr_input(stream) });
}

fn output_handle['s](stream: &'s Stdout) -> u64 {
    return get64(unsafe { raw_addr_output(stream) });
}

fn error_stream['s](stream: &'s Stderr) -> u64 {
    return get64(unsafe { raw_addr_error(stream) });
}

fn standard_byte(stream: u64) -> u32 effects(block, foreign, io, nondeterministic) {
    lock(stream, 0);
    let result = next_byte(stream);
    unlock(stream);
    return result;
}

fn standard_read(stream: u64, dest: u64, allocator: u64, delimiter: u32, limit: u32) -> u32 effects(allocate, block, foreign, io, nondeterministic) {
    lock(stream, 0);
    let result = read_into(stream, dest, allocator, delimiter, limit);
    unlock(stream);
    return result;
}

fn standard_flush(stream: u64, number: u32) -> bool effects(block, foreign, io, nondeterministic) {
    lock(stream, number);
    let status = flush(stream);
    unlock(stream);
    return primitive_eq_u32(status, 0);
}

fn send(stream: u64, bytes: u64, size: u32) -> bool effects(block, foreign, io, nondeterministic) {
    var written = 0;
    return primitive_eq_u32(write_data(stream, bytes, size, borrow_mut(written)), 0);
}

fn send_byte(stream: u64, byte: u32) -> bool effects(block, foreign, io, nondeterministic) {
    if primitive_lt_u32(255, byte) { return false; }
    let scratch = unsafe { raw_stack(1) };
    put8(scratch, byte);
    lock(stream, 1);
    let complete = send(stream, scratch, 1);
    unlock(stream);
    return complete;
}

fn decimal(stream: u64, value: u64) -> bool effects(block, foreign, io, nondeterministic) {
    let digits = unsafe { raw_stack(20) };
    var start = 20;
    var rest = value;
    loop {
        start = primitive_sub_u32(start, 1);
        put8(at(digits, start), primitive_add_u32(48, low(primitive_rem_u64(rest, 10))));
        rest = primitive_div_u64(rest, 10);
        if primitive_eq_u64(rest, 0) { break; }
    }
    lock(stream, 1);
    let result = send(stream, at(digits, start), primitive_sub_u32(20, start));
    unlock(stream);
    return result;
}

// Hold one lock across the complete line, including newline and flush.
fn line(stream: u64, number: u32, text: Str) -> bool effects(block, foreign, io, nondeterministic) {
    let newline = unsafe { raw_stack(1) };
    put8(newline, 10);
    let base = text_address(text);
    let size = get64(base);
    let bytes = at(base, 8);
    lock(stream, number);
    var done = 0u64;
    while primitive_lt_u64(done, size) {
        let left = primitive_sub_u64(size, done);
        let chunk = if primitive_lt_u64(left, 0x1_0000_0000) { low(left) } else { 0xffff_ffff };
        if send(stream, primitive_add_u64(bytes, done), chunk) {} else {
            unlock(stream);
            return false;
        }
        done = primitive_add_u64(done, wide(chunk));
    }
    let result = if send(stream, newline, 1) { primitive_eq_u32(flush(stream), 0) } else { false };
    unlock(stream);
    return result;
}

fn standard_write['w](stream: u64, number: u32, b: u64, offset: u32, count: u32, written: &'w mut u32) -> u32 effects(block, foreign, io, nondeterministic) {
    lock(stream, number);
    let status = write_range(stream, b, offset, count, move(written));
    unlock(stream);
    return status;
}

pub enum ReadByte { Byte(u32), Eof, IoError }

pub enum ReadToEnd { Complete, IoError, LimitExceeded, AllocationFailed }

pub fn read_byte() -> u32 effects(block, foreign, io, nondeterministic) {
    return standard_byte(unsafe { raw_stdin() });
}

pub fn read_is_eof(result: u32) -> bool {
    return primitive_eq_u32(result, 256);
}

pub fn read_is_error(result: u32) -> bool {
    return primitive_eq_u32(result, 257);
}

pub fn write_byte(byte: u32) -> bool effects(block, foreign, io, nondeterministic) {
    return send_byte(unsafe { raw_stdout() }, byte);
}

pub fn write_u64(value: u64) -> bool effects(block, foreign, io, nondeterministic) {
    return decimal(unsafe { raw_stdout() }, value);
}

pub fn flush_stdout() -> bool effects(block, foreign, io, nondeterministic) {
    return standard_flush(unsafe { raw_stdout() }, 1);
}

pub fn println(text: Str) -> bool effects(block, foreign, io, nondeterministic) {
    return line(unsafe { raw_stdout() }, 1, text);
}

pub fn read_stdin_to_end['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, limit: u32) -> u32 effects(allocate, block, foreign, io, nondeterministic) {
    return read_status(standard_read(unsafe { raw_stdin() }, slot(move(buffer)), allocation(allocator), 257, limit));
}

pub fn write_u32(value: u32) -> bool effects(block, foreign, io, nondeterministic) {
    return decimal(unsafe { raw_stdout() }, wide(value));
}

pub fn release_stdin(stream: own Stdin) -> unit effects(foreign) {
    return unsafe { raw_drop_input(move(stream)) };
}

pub fn release_stdout(stream: own Stdout) -> unit effects(foreign) {
    return unsafe { raw_drop_output(move(stream)) };
}

pub fn read_byte_from['s](stream: &'s Stdin) -> u32 effects(block, foreign, io, nondeterministic) {
    return standard_byte(input_handle(stream));
}

pub fn read_to_end_from['s, 'b, 'a](stream: &'s Stdin, buffer: &'b mut ByteBuffer, allocator: &'a Allocator, limit: u32) -> u32 effects(allocate, block, foreign, io, nondeterministic) {
    return read_status(standard_read(input_handle(stream), slot(move(buffer)), allocation(allocator), 257, limit));
}

pub fn write_byte_to['s](stream: &'s Stdout, byte: u32) -> bool effects(block, foreign, io, nondeterministic) {
    return send_byte(output_handle(stream), byte);
}

pub fn write_u32_to['s](stream: &'s Stdout, value: u32) -> bool effects(block, foreign, io, nondeterministic) {
    return decimal(output_handle(stream), wide(value));
}

pub fn write_u64_to['s](stream: &'s Stdout, value: u64) -> bool effects(block, foreign, io, nondeterministic) {
    return decimal(output_handle(stream), value);
}

pub fn println_to['s](stream: &'s Stdout, text: Str) -> bool effects(block, foreign, io, nondeterministic) {
    return line(output_handle(stream), 1, text);
}

pub fn write_bytes_to['s, 'b](stream: &'s Stdout, buffer: &'b ByteBuffer, offset: u32, count: u32) -> u32 effects(block, foreign, io, nondeterministic) {
    var written = 0;
    let status = standard_write(output_handle(stream), 1, address(buffer), offset, count, borrow_mut(written));
    return written;
}

pub fn flush_output['s](stream: &'s Stdout) -> bool effects(block, foreign, io, nondeterministic) {
    return standard_flush(output_handle(stream), 1);
}

pub fn read_byte_result['s](stream: &'s Stdin) -> ReadByte effects(block, foreign, io, nondeterministic) {
    let result = read_byte_from(stream);
    if read_is_eof(result) {
        return ReadByte::Eof;
    }
    if read_is_error(result) {
        return ReadByte::IoError;
    } else {
        return ReadByte::Byte(result);
    }
}

pub fn read_to_end['s, 'b, 'a](stream: &'s Stdin, buffer: &'b mut ByteBuffer, allocator: &'a Allocator, limit: u32) -> ReadToEnd effects(allocate, block, foreign, io, nondeterministic) {
    let result = read_to_end_from(stream, move(buffer), allocator, limit);
    if primitive_eq_u32(result, 0) {
        return ReadToEnd::Complete;
    }
    if primitive_eq_u32(result, 1) {
        return ReadToEnd::IoError;
    }
    if primitive_eq_u32(result, 2) {
        return ReadToEnd::LimitExceeded;
    } else {
        return ReadToEnd::AllocationFailed;
    }
}

pub enum ReadBytes { Complete, Eof, IoError, LimitExceeded, AllocationFailed }

pub enum WriteBytes { Complete, ShortWrite(u32), OutOfBounds }

pub fn release_stderr(stream: own Stderr) -> unit effects(foreign) {
    return unsafe { raw_drop_error(move(stream)) };
}

pub fn println_error['s](stream: &'s Stderr, text: Str) -> bool effects(block, foreign, io, nondeterministic) {
    return line(error_stream(stream), 2, text);
}

pub fn flush_error['s](stream: &'s Stderr) -> bool effects(block, foreign, io, nondeterministic) {
    return standard_flush(error_stream(stream), 2);
}

pub fn write_output_bytes['s, 'b](stream: &'s Stdout, buffer: &'b ByteBuffer, offset: u32, count: u32) -> WriteBytes effects(block, foreign, io, nondeterministic) {
    var written = 0;
    let status = standard_write(output_handle(stream), 1, address(buffer), offset, count, borrow_mut(written));
    if primitive_eq_u32(status, 2) { return WriteBytes::OutOfBounds; }
    if primitive_eq_u32(status, 0) { return WriteBytes::Complete; }
    return WriteBytes::ShortWrite(written);
}

pub fn write_error_bytes['s, 'b](stream: &'s Stderr, buffer: &'b ByteBuffer, offset: u32, count: u32) -> WriteBytes effects(block, foreign, io, nondeterministic) {
    var written = 0;
    let status = standard_write(error_stream(stream), 2, address(buffer), offset, count, borrow_mut(written));
    if primitive_eq_u32(status, 2) { return WriteBytes::OutOfBounds; }
    if primitive_eq_u32(status, 0) { return WriteBytes::Complete; }
    return WriteBytes::ShortWrite(written);
}

pub fn read_bytes_from['s, 'b, 'a](stream: &'s Stdin, buffer: &'b mut ByteBuffer, allocator: &'a Allocator, count: u32) -> ReadBytes effects(allocate, block, foreign, io, nondeterministic) {
    let status = read_status(standard_read(input_handle(stream), slot(move(buffer)), allocation(allocator), 256, count));
    if primitive_eq_u32(status, 0) {
        return ReadBytes::Complete;
    }
    if primitive_eq_u32(status, 1) {
        return ReadBytes::IoError;
    }
    if primitive_eq_u32(status, 2) {
        return ReadBytes::LimitExceeded;
    }
    if primitive_eq_u32(status, 3) {
        return ReadBytes::AllocationFailed;
    }
    return ReadBytes::Eof;
}

pub enum IoResult {
    Complete(u64), Eof(u64), OutOfBounds, LimitExceeded(u64), AllocationFailed(u64), NotOpen, AlreadyOpen, InvalidPath, NotFound, PermissionDenied, Interrupted(u64), WouldBlock(u64), BrokenPipe(u64), NoSpace(u64), IoError(u64)
}

fn io_result(status: u32, transferred: u64) -> IoResult {
    if primitive_eq_u32(status, 0) {
        return IoResult::Complete(transferred);
    }
    if primitive_eq_u32(status, 1) {
        return IoResult::Eof(transferred);
    }
    if primitive_eq_u32(status, 2) {
        return IoResult::OutOfBounds;
    }
    if primitive_eq_u32(status, 3) {
        return IoResult::LimitExceeded(transferred);
    }
    if primitive_eq_u32(status, 4) {
        return IoResult::AllocationFailed(transferred);
    }
    if primitive_eq_u32(status, 5) {
        return IoResult::NotOpen;
    }
    if primitive_eq_u32(status, 6) {
        return IoResult::AlreadyOpen;
    }
    if primitive_eq_u32(status, 7) {
        return IoResult::InvalidPath;
    }
    if primitive_eq_u32(status, 8) {
        return IoResult::NotFound;
    }
    if primitive_eq_u32(status, 9) {
        return IoResult::PermissionDenied;
    }
    if primitive_eq_u32(status, 10) {
        return IoResult::Interrupted(transferred);
    }
    if primitive_eq_u32(status, 11) {
        return IoResult::WouldBlock(transferred);
    }
    if primitive_eq_u32(status, 12) {
        return IoResult::BrokenPipe(transferred);
    }
    if primitive_eq_u32(status, 13) {
        return IoResult::NoSpace(transferred);
    }
    return IoResult::IoError(transferred);
}

pub fn read_until['s, 'b, 'a](stream: &'s Stdin, buffer: &'b mut ByteBuffer, allocator: &'a Allocator, delimiter: u8, limit: u32) -> IoResult effects(allocate, block, foreign, io, nondeterministic) {
    let dest = slot(move(buffer));
    let start = length(get64(dest));
    let status = standard_read(input_handle(stream), dest, allocation(allocator), low(primitive_pack_scalar[u8](delimiter)), limit);
    return io_result(status, wide(primitive_sub_u32(length(get64(dest)), start)));
}

pub fn read_exact['s, 'b, 'a](stream: &'s Stdin, buffer: &'b mut ByteBuffer, allocator: &'a Allocator, count: u32) -> IoResult effects(allocate, block, foreign, io, nondeterministic) {
    let dest = slot(move(buffer));
    let start = length(get64(dest));
    let status = standard_read(input_handle(stream), dest, allocation(allocator), 256, count);
    return io_result(status, wide(primitive_sub_u32(length(get64(dest)), start)));
}

pub fn write_all['s, 'b](stream: &'s Stdout, buffer: &'b ByteBuffer, offset: u32, count: u32) -> IoResult effects(block, foreign, io, nondeterministic) {
    var written = 0;
    let status = standard_write(output_handle(stream), 1, address(buffer), offset, count, borrow_mut(written));
    return io_result(status, wide(written));
}

pub fn read_line['s, 'b, 'a](stream: &'s Stdin, buffer: &'b mut ByteBuffer, allocator: &'a Allocator, limit: u32) -> IoResult effects(allocate, block, foreign, io, nondeterministic) {
    return read_until(stream, move(buffer), allocator, 10u8, limit);
}

pub fn buffered_read_until['s, 'b, 'a](stream: &'s mut BufferedReader, buffer: &'b mut ByteBuffer, allocator: &'a Allocator, delimiter: u8, limit: u32) -> IoResult effects(allocate, block, foreign, io, nondeterministic) {
    let dest = slot(move(buffer));
    let start = length(get64(dest));
    let status = read_into(get64(unsafe { raw_addr_reader(move(stream)) }), dest, allocation(allocator), low(primitive_pack_scalar[u8](delimiter)), limit);
    return io_result(status, wide(primitive_sub_u32(length(get64(dest)), start)));
}

pub fn buffered_read_exact['s, 'b, 'a](stream: &'s mut BufferedReader, buffer: &'b mut ByteBuffer, allocator: &'a Allocator, count: u32) -> IoResult effects(allocate, block, foreign, io, nondeterministic) {
    let dest = slot(move(buffer));
    let start = length(get64(dest));
    let status = read_into(get64(unsafe { raw_addr_reader(move(stream)) }), dest, allocation(allocator), 256, count);
    return io_result(status, wide(primitive_sub_u32(length(get64(dest)), start)));
}

pub fn buffered_write_all['s, 'b](stream: &'s mut BufferedWriter, buffer: &'b ByteBuffer, offset: u32, count: u32) -> IoResult effects(block, foreign, io, nondeterministic) {
    var written = 0;
    let status = write_range(get64(unsafe { raw_addr_writer(move(stream)) }), address(buffer), offset, count, borrow_mut(written));
    return io_result(status, wide(written));
}

pub fn buffered_read_line['s, 'b, 'a](stream: &'s mut BufferedReader, buffer: &'b mut ByteBuffer, allocator: &'a Allocator, limit: u32) -> IoResult effects(allocate, block, foreign, io, nondeterministic) {
    return buffered_read_until(move(stream), move(buffer), allocator, 10u8, limit);
}

pub fn copy_stream['i, 'o](input: &'i Stdin, output: &'o Stdout) -> IoResult effects(block, foreign, io, nondeterministic) {
    let source = input_handle(input);
    let target = output_handle(output);
    var transferred = 0u64;
    lock(source, 0);
    lock(target, 1);
    let status = copy_data(source, target, borrow_mut(transferred));
    unlock(target);
    unlock(source);
    return io_result(status, transferred);
}

pub fn copy_buffered['i, 'o](input: &'i mut BufferedReader, output: &'o mut BufferedWriter) -> IoResult effects(block, foreign, io, nondeterministic) {
    var transferred = 0u64;
    let status = copy_data(get64(unsafe { raw_addr_reader(move(input)) }), get64(unsafe { raw_addr_writer(move(output)) }), borrow_mut(transferred));
    return io_result(status, transferred);
}

pub fn empty_buffered_reader() -> own BufferedReader effects(foreign) {
    return unsafe { raw_own_reader(0) };
}

pub fn open_buffered_reader['s, 'p](stream: &'s mut BufferedReader, path: &'p ByteBuffer, capacity: u32) -> IoResult effects(allocate, block, foreign, io, nondeterministic) {
    return io_result(open_stream(unsafe { raw_addr_reader(move(stream)) }, address(path), capacity, 0), 0u64);
}

pub fn close_buffered_reader(stream: own BufferedReader) -> IoResult effects(block, foreign, io, nondeterministic, release) {
    return io_result(close_stream(unsafe { raw_addr_owned_reader(move(stream)) }, false), 0u64);
}

pub fn empty_buffered_writer() -> own BufferedWriter effects(foreign) {
    return unsafe { raw_own_writer(0) };
}

pub fn open_buffered_writer['s, 'p](stream: &'s mut BufferedWriter, path: &'p ByteBuffer, capacity: u32) -> IoResult effects(allocate, block, foreign, io, nondeterministic) {
    return io_result(open_stream(unsafe { raw_addr_writer(move(stream)) }, address(path), capacity, 0x241), 0u64);
}

pub fn close_buffered_writer(stream: own BufferedWriter) -> IoResult effects(block, foreign, io, nondeterministic, release) {
    return io_result(close_stream(unsafe { raw_addr_owned_writer(move(stream)) }, true), 0u64);
}

pub fn flush_buffered_writer['s](stream: &'s mut BufferedWriter) -> IoResult effects(block, foreign, io, nondeterministic) {
    return io_result(flush(get64(unsafe { raw_addr_writer(move(stream)) })), 0u64);
}
