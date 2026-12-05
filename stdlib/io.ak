pub enum ReadByte { Byte(u32), Eof, IoError }

pub enum ReadToEnd { Complete, IoError, LimitExceeded, AllocationFailed }

extern "c" fn ak_std_read_byte() -> u32 effects(block, foreign, io, nondeterministic);
extern "c" fn ak_std_write_byte(byte: u32) -> u32 effects(block, foreign, io, nondeterministic);
extern "c" fn ak_std_write_u64(value: u64) -> u32 effects(block, foreign, io, nondeterministic);
extern "c" fn ak_std_flush_stdout() -> u32 effects(block, foreign, io, nondeterministic);
extern "c" fn ak_std_println(text: Str) -> u32 effects(block, foreign, io, nondeterministic);
pub fn read_byte() -> u32 effects(block, foreign, io, nondeterministic) {
    return unsafe { ak_std_read_byte() };
}

pub fn read_is_eof(result: u32) -> bool {
    return primitive_eq_u32(result, 256);
}

pub fn read_is_error(result: u32) -> bool {
    return primitive_eq_u32(result, 257);
}

pub fn write_byte(byte: u32) -> bool effects(block, foreign, io, nondeterministic) {
    return primitive_eq_u32(unsafe { ak_std_write_byte(byte) }, 0);
}

pub fn write_u64(value: u64) -> bool effects(block, foreign, io, nondeterministic) {
    return primitive_eq_u32(unsafe { ak_std_write_u64(value) }, 0);
}

pub fn flush_stdout() -> bool effects(block, foreign, io, nondeterministic) {
    return primitive_eq_u32(unsafe { ak_std_flush_stdout() }, 0);
}

pub fn println(text: Str) -> bool effects(block, foreign, io, nondeterministic) {
    return primitive_eq_u32(unsafe { ak_std_println(text) }, 0);
}

extern "c" fn ak_std_read_stdin_to_end['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, limit: u32) -> u32 effects(allocate, block, foreign, io, nondeterministic);
extern "c" fn ak_std_write_u32(value: u32) -> u32 effects(block, foreign, io, nondeterministic);
pub fn read_stdin_to_end['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, limit: u32) -> u32 effects(allocate, block, foreign, io, nondeterministic) {
    return unsafe { ak_std_read_stdin_to_end(move(buffer), allocator, limit) };
}

pub fn write_u32(value: u32) -> bool effects(block, foreign, io, nondeterministic) {
    return primitive_eq_u32(unsafe { ak_std_write_u32(value) }, 0);
}

// The native entry wrapper calls these factories to grant stream capabilities.
extern "c" fn ak_std_entry_stdin() -> own Stdin effects(foreign);
extern "c" fn ak_std_entry_stdout() -> own Stdout effects(foreign);
extern "c" fn ak_std_entry_stderr() -> own Stderr effects(foreign);

extern "c" fn ak_std_release_stdin(stream: own Stdin) -> unit effects(foreign);
extern "c" fn ak_std_release_stdout(stream: own Stdout) -> unit effects(foreign);
extern "c" fn ak_std_read_byte_from['s](stream: &'s Stdin) -> u32 effects(block, foreign, io, nondeterministic);
extern "c" fn ak_std_read_to_end_from['s, 'b, 'a](stream: &'s Stdin, buffer: &'b mut ByteBuffer, allocator: &'a Allocator, limit: u32) -> u32 effects(allocate, block, foreign, io, nondeterministic);
extern "c" fn ak_std_write_byte_to['s](stream: &'s Stdout, byte: u32) -> u32 effects(block, foreign, io, nondeterministic);
extern "c" fn ak_std_write_u32_to['s](stream: &'s Stdout, value: u32) -> u32 effects(block, foreign, io, nondeterministic);
extern "c" fn ak_std_write_u64_to['s](stream: &'s Stdout, value: u64) -> u32 effects(block, foreign, io, nondeterministic);
extern "c" fn ak_std_println_to['s](stream: &'s Stdout, text: Str) -> u32 effects(block, foreign, io, nondeterministic);
extern "c" fn ak_std_write_bytes_to['s, 'b](stream: &'s Stdout, buffer: &'b ByteBuffer, offset: u32, count: u32) -> u32 effects(block, foreign, io, nondeterministic);
extern "c" fn ak_std_flush_output['s](stream: &'s Stdout) -> u32 effects(block, foreign, io, nondeterministic);

pub fn release_stdin(stream: own Stdin) -> unit effects(foreign) {
    unsafe { ak_std_release_stdin(move(stream)) };
    return unit;
}

pub fn release_stdout(stream: own Stdout) -> unit effects(foreign) {
    unsafe { ak_std_release_stdout(move(stream)) };
    return unit;
}

pub fn read_byte_from['s](stream: &'s Stdin) -> u32 effects(block, foreign, io, nondeterministic) {
    return unsafe { ak_std_read_byte_from(stream) };
}

pub fn read_to_end_from['s, 'b, 'a](stream: &'s Stdin, buffer: &'b mut ByteBuffer, allocator: &'a Allocator, limit: u32) -> u32 effects(allocate, block, foreign, io, nondeterministic) {
    return unsafe { ak_std_read_to_end_from(stream, move(buffer), allocator, limit) };
}

pub fn write_byte_to['s](stream: &'s Stdout, byte: u32) -> bool effects(block, foreign, io, nondeterministic) {
    return primitive_eq_u32(unsafe { ak_std_write_byte_to(stream, byte) }, 0);
}

pub fn write_u32_to['s](stream: &'s Stdout, value: u32) -> bool effects(block, foreign, io, nondeterministic) {
    return primitive_eq_u32(unsafe { ak_std_write_u32_to(stream, value) }, 0);
}

pub fn write_u64_to['s](stream: &'s Stdout, value: u64) -> bool effects(block, foreign, io, nondeterministic) {
    return primitive_eq_u32(unsafe { ak_std_write_u64_to(stream, value) }, 0);
}

pub fn println_to['s](stream: &'s Stdout, text: Str) -> bool effects(block, foreign, io, nondeterministic) {
    return primitive_eq_u32(unsafe { ak_std_println_to(stream, text) }, 0);
}

pub fn write_bytes_to['s, 'b](stream: &'s Stdout, buffer: &'b ByteBuffer, offset: u32, count: u32) -> u32 effects(block, foreign, io, nondeterministic) {
    return unsafe { ak_std_write_bytes_to(stream, buffer, offset, count) };
}

pub fn flush_output['s](stream: &'s Stdout) -> bool effects(block, foreign, io, nondeterministic) {
    return primitive_eq_u32(unsafe { ak_std_flush_output(stream) }, 0);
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

extern "c" fn ak_std_release_stderr(stream: own Stderr) -> unit effects(foreign);
extern "c" fn ak_std_println_error['s](stream: &'s Stderr, text: Str) -> u32 effects(block, foreign, io, nondeterministic);
extern "c" fn ak_std_flush_error['s](stream: &'s Stderr) -> u32 effects(block, foreign, io, nondeterministic);
extern "c" fn ak_std_read_bytes_from['s, 'b, 'a](stream: &'s Stdin, buffer: &'b mut ByteBuffer, allocator: &'a Allocator, count: u32) -> u32 effects(allocate, block, foreign, io, nondeterministic);
extern "c" fn ak_std_write_output_bytes['s, 'b, 'w](stream: &'s Stdout, buffer: &'b ByteBuffer, offset: u32, count: u32, written: &'w mut u32) -> u32 effects(block, foreign, io, nondeterministic);
extern "c" fn ak_std_write_error_bytes['s, 'b, 'w](stream: &'s Stderr, buffer: &'b ByteBuffer, offset: u32, count: u32, written: &'w mut u32) -> u32 effects(block, foreign, io, nondeterministic);

pub fn release_stderr(stream: own Stderr) -> unit effects(foreign) {
    unsafe { ak_std_release_stderr(move(stream)) };
    return unit;
}

pub fn println_error['s](stream: &'s Stderr, text: Str) -> bool effects(block, foreign, io, nondeterministic) {
    return primitive_eq_u32(unsafe { ak_std_println_error(stream, text) }, 0);
}

pub fn flush_error['s](stream: &'s Stderr) -> bool effects(block, foreign, io, nondeterministic) {
    return primitive_eq_u32(unsafe { ak_std_flush_error(stream) }, 0);
}

fn write_bytes_result(status: u32, written: u32) -> WriteBytes {
    if primitive_eq_u32(status, 0) {
        return WriteBytes::Complete;
    }
    if primitive_eq_u32(status, 1) {
        return WriteBytes::ShortWrite(written);
    } else {
        return WriteBytes::OutOfBounds;
    }
}

pub fn write_output_bytes['s, 'b](stream: &'s Stdout, buffer: &'b ByteBuffer, offset: u32, count: u32) -> WriteBytes effects(block, foreign, io, nondeterministic) {
    var written = 0;
    let status = unsafe { ak_std_write_output_bytes(stream, buffer, offset, count, borrow_mut(written)) };
    return write_bytes_result(status, written);
}

pub fn write_error_bytes['s, 'b](stream: &'s Stderr, buffer: &'b ByteBuffer, offset: u32, count: u32) -> WriteBytes effects(block, foreign, io, nondeterministic) {
    var written = 0;
    let status = unsafe { ak_std_write_error_bytes(stream, buffer, offset, count, borrow_mut(written)) };
    return write_bytes_result(status, written);
}

pub fn read_bytes_from['s, 'b, 'a](stream: &'s Stdin, buffer: &'b mut ByteBuffer, allocator: &'a Allocator, count: u32) -> ReadBytes effects(allocate, block, foreign, io, nondeterministic) {
    let status = unsafe { ak_std_read_bytes_from(stream, move(buffer), allocator, count) };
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

extern "c" fn ak_std_read_until['s, 'b, 'a, 't](stream: &'s Stdin, buffer: &'b mut ByteBuffer, allocator: &'a Allocator, delimiter: u32, limit: u32, transferred: &'t mut u64) -> u32 effects(allocate, block, foreign, io, nondeterministic);
pub fn read_until['s, 'b, 'a](stream: &'s Stdin, buffer: &'b mut ByteBuffer, allocator: &'a Allocator, delimiter: u8, limit: u32) -> IoResult effects(allocate, block, foreign, io, nondeterministic) {
    var transferred = 0u64;
    let status = unsafe { ak_std_read_until(stream, move(buffer), allocator, primitive_unpack_scalar[u32](primitive_pack_scalar[u8](delimiter)), limit, borrow_mut(transferred)) };
    return io_result(status, transferred);
}

extern "c" fn ak_std_read_exact['s, 'b, 'a, 't](stream: &'s Stdin, buffer: &'b mut ByteBuffer, allocator: &'a Allocator, count: u32, transferred: &'t mut u64) -> u32 effects(allocate, block, foreign, io, nondeterministic);
pub fn read_exact['s, 'b, 'a](stream: &'s Stdin, buffer: &'b mut ByteBuffer, allocator: &'a Allocator, count: u32) -> IoResult effects(allocate, block, foreign, io, nondeterministic) {
    var transferred = 0u64;
    let status = unsafe { ak_std_read_exact(stream, move(buffer), allocator, count, borrow_mut(transferred)) };
    return io_result(status, transferred);
}

extern "c" fn ak_std_write_all['s, 'b, 't](stream: &'s Stdout, buffer: &'b ByteBuffer, offset: u32, count: u32, transferred: &'t mut u64) -> u32 effects(block, foreign, io, nondeterministic);
pub fn write_all['s, 'b](stream: &'s Stdout, buffer: &'b ByteBuffer, offset: u32, count: u32) -> IoResult effects(block, foreign, io, nondeterministic) {
    var transferred = 0u64;
    let status = unsafe { ak_std_write_all(stream, buffer, offset, count, borrow_mut(transferred)) };
    return io_result(status, transferred);
}

pub fn read_line['s, 'b, 'a](stream: &'s Stdin, buffer: &'b mut ByteBuffer, allocator: &'a Allocator, limit: u32) -> IoResult effects(allocate, block, foreign, io, nondeterministic) {
    return read_until(stream, move(buffer), allocator, 10u8, limit);
}

extern "c" fn ak_std_buffered_read_until['s, 'b, 'a, 't](stream: &'s mut BufferedReader, buffer: &'b mut ByteBuffer, allocator: &'a Allocator, delimiter: u32, limit: u32, transferred: &'t mut u64) -> u32 effects(allocate, block, foreign, io, nondeterministic);
pub fn buffered_read_until['s, 'b, 'a](stream: &'s mut BufferedReader, buffer: &'b mut ByteBuffer, allocator: &'a Allocator, delimiter: u8, limit: u32) -> IoResult effects(allocate, block, foreign, io, nondeterministic) {
    var transferred = 0u64;
    let status = unsafe { ak_std_buffered_read_until(move(stream), move(buffer), allocator, primitive_unpack_scalar[u32](primitive_pack_scalar[u8](delimiter)), limit, borrow_mut(transferred)) };
    return io_result(status, transferred);
}

extern "c" fn ak_std_buffered_read_exact['s, 'b, 'a, 't](stream: &'s mut BufferedReader, buffer: &'b mut ByteBuffer, allocator: &'a Allocator, count: u32, transferred: &'t mut u64) -> u32 effects(allocate, block, foreign, io, nondeterministic);
pub fn buffered_read_exact['s, 'b, 'a](stream: &'s mut BufferedReader, buffer: &'b mut ByteBuffer, allocator: &'a Allocator, count: u32) -> IoResult effects(allocate, block, foreign, io, nondeterministic) {
    var transferred = 0u64;
    let status = unsafe { ak_std_buffered_read_exact(move(stream), move(buffer), allocator, count, borrow_mut(transferred)) };
    return io_result(status, transferred);
}

extern "c" fn ak_std_buffered_write_all['s, 'b, 't](stream: &'s mut BufferedWriter, buffer: &'b ByteBuffer, offset: u32, count: u32, transferred: &'t mut u64) -> u32 effects(block, foreign, io, nondeterministic);
pub fn buffered_write_all['s, 'b](stream: &'s mut BufferedWriter, buffer: &'b ByteBuffer, offset: u32, count: u32) -> IoResult effects(block, foreign, io, nondeterministic) {
    var transferred = 0u64;
    let status = unsafe { ak_std_buffered_write_all(move(stream), buffer, offset, count, borrow_mut(transferred)) };
    return io_result(status, transferred);
}

pub fn buffered_read_line['s, 'b, 'a](stream: &'s mut BufferedReader, buffer: &'b mut ByteBuffer, allocator: &'a Allocator, limit: u32) -> IoResult effects(allocate, block, foreign, io, nondeterministic) {
    return buffered_read_until(move(stream), move(buffer), allocator, 10u8, limit);
}

extern "c" fn ak_std_copy_stream['i, 'o, 't](input: &'i Stdin, output: &'o Stdout, transferred: &'t mut u64) -> u32 effects(block, foreign, io, nondeterministic);
pub fn copy_stream['i, 'o](input: &'i Stdin, output: &'o Stdout) -> IoResult effects(block, foreign, io, nondeterministic) {
    var transferred = 0u64;
    let status = unsafe { ak_std_copy_stream(input, output, borrow_mut(transferred)) };
    return io_result(status, transferred);
}

extern "c" fn ak_std_copy_buffered['i, 'o, 't](input: &'i mut BufferedReader, output: &'o mut BufferedWriter, transferred: &'t mut u64) -> u32 effects(block, foreign, io, nondeterministic);
pub fn copy_buffered['i, 'o](input: &'i mut BufferedReader, output: &'o mut BufferedWriter) -> IoResult effects(block, foreign, io, nondeterministic) {
    var transferred = 0u64;
    let status = unsafe { ak_std_copy_buffered(move(input), move(output), borrow_mut(transferred)) };
    return io_result(status, transferred);
}

extern "c" fn ak_std_empty_buffered_reader() -> own BufferedReader effects(foreign);
pub fn empty_buffered_reader() -> own BufferedReader effects(foreign) {
    return unsafe { ak_std_empty_buffered_reader() };
}

extern "c" fn ak_std_open_buffered_reader['s, 'p](stream: &'s mut BufferedReader, path: &'p ByteBuffer, capacity: u32) -> u32 effects(allocate, block, foreign, io, nondeterministic);
pub fn open_buffered_reader['s, 'p](stream: &'s mut BufferedReader, path: &'p ByteBuffer, capacity: u32) -> IoResult effects(allocate, block, foreign, io, nondeterministic) {
    return io_result(unsafe { ak_std_open_buffered_reader(move(stream), path, capacity) }, 0u64);
}

extern "c" fn ak_std_close_buffered_reader(stream: own BufferedReader) -> u32 effects(block, foreign, io, nondeterministic, release);
pub fn close_buffered_reader(stream: own BufferedReader) -> IoResult effects(block, foreign, io, nondeterministic, release) {
    return io_result(unsafe { ak_std_close_buffered_reader(move(stream)) }, 0u64);
}

extern "c" fn ak_std_empty_buffered_writer() -> own BufferedWriter effects(foreign);
pub fn empty_buffered_writer() -> own BufferedWriter effects(foreign) {
    return unsafe { ak_std_empty_buffered_writer() };
}

extern "c" fn ak_std_open_buffered_writer['s, 'p](stream: &'s mut BufferedWriter, path: &'p ByteBuffer, capacity: u32) -> u32 effects(allocate, block, foreign, io, nondeterministic);
pub fn open_buffered_writer['s, 'p](stream: &'s mut BufferedWriter, path: &'p ByteBuffer, capacity: u32) -> IoResult effects(allocate, block, foreign, io, nondeterministic) {
    return io_result(unsafe { ak_std_open_buffered_writer(move(stream), path, capacity) }, 0u64);
}

extern "c" fn ak_std_close_buffered_writer(stream: own BufferedWriter) -> u32 effects(block, foreign, io, nondeterministic, release);
pub fn close_buffered_writer(stream: own BufferedWriter) -> IoResult effects(block, foreign, io, nondeterministic, release) {
    return io_result(unsafe { ak_std_close_buffered_writer(move(stream)) }, 0u64);
}

extern "c" fn ak_std_flush_buffered_writer['s](stream: &'s mut BufferedWriter) -> u32 effects(block, foreign, io, nondeterministic);
pub fn flush_buffered_writer['s](stream: &'s mut BufferedWriter) -> IoResult effects(block, foreign, io, nondeterministic) {
    return io_result(unsafe { ak_std_flush_buffered_writer(move(stream)) }, 0u64);
}
