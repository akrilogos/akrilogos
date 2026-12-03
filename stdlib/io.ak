pub enum ReadByte { Byte(u32), Eof, IoError }

pub enum ReadToEnd { Complete, IoError, LimitExceeded, AllocationFailed }

extern "c" fn ak_std_read_byte() -> u32 effects(block, foreign, io, nondeterministic);
extern "c" fn ak_std_write_byte(byte: u32) -> u32 effects(block, foreign, io, nondeterministic);
extern "c" fn ak_std_write_u64(value: u64) -> u32 effects(block, foreign, io, nondeterministic);
extern "c" fn ak_std_flush_stdout() -> u32 effects(block, foreign, io, nondeterministic);
extern "c" fn ak_std_println(text: Str) -> u32 effects(block, foreign, io, nondeterministic);
pub fn read_byte() -> u32 effects(block, foreign, io, nondeterministic) {
    return ak_std_read_byte();
}

pub fn read_is_eof(result: u32) -> bool {
    return primitive_eq_u32(copy(result), 256u32);
}

pub fn read_is_error(result: u32) -> bool {
    return primitive_eq_u32(copy(result), 257u32);
}

pub fn write_byte(byte: u32) -> bool effects(block, foreign, io, nondeterministic) {
    return primitive_eq_u32(ak_std_write_byte(copy(byte)), 0u32);
}

pub fn write_u64(value: u64) -> bool effects(block, foreign, io, nondeterministic) {
    return primitive_eq_u32(ak_std_write_u64(copy(value)), 0u32);
}

pub fn flush_stdout() -> bool effects(block, foreign, io, nondeterministic) {
    return primitive_eq_u32(ak_std_flush_stdout(), 0u32);
}

pub fn println(text: Str) -> bool effects(block, foreign, io, nondeterministic) {
    return primitive_eq_u32(ak_std_println(copy(text)), 0u32);
}

extern "c" fn ak_std_read_stdin_to_end['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, limit: u32) -> u32 effects(allocate, block, foreign, io, nondeterministic);
extern "c" fn ak_std_write_u32(value: u32) -> u32 effects(block, foreign, io, nondeterministic);
pub fn read_stdin_to_end['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, limit: u32) -> u32 effects(allocate, block, foreign, io, nondeterministic) {
    return ak_std_read_stdin_to_end['b, 'a](move(buffer), copy(allocator), copy(limit));
}

pub fn write_u32(value: u32) -> bool effects(block, foreign, io, nondeterministic) {
    return primitive_eq_u32(ak_std_write_u32(copy(value)), 0u32);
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
    ak_std_release_stdin(move(stream));
    return unit;
}

pub fn release_stdout(stream: own Stdout) -> unit effects(foreign) {
    ak_std_release_stdout(move(stream));
    return unit;
}

pub fn read_byte_from['s](stream: &'s Stdin) -> u32 effects(block, foreign, io, nondeterministic) {
    return ak_std_read_byte_from['s](copy(stream));
}

pub fn read_to_end_from['s, 'b, 'a](stream: &'s Stdin, buffer: &'b mut ByteBuffer, allocator: &'a Allocator, limit: u32) -> u32 effects(allocate, block, foreign, io, nondeterministic) {
    return ak_std_read_to_end_from['s, 'b, 'a](copy(stream), move(buffer), copy(allocator), copy(limit));
}

pub fn write_byte_to['s](stream: &'s Stdout, byte: u32) -> bool effects(block, foreign, io, nondeterministic) {
    return primitive_eq_u32(ak_std_write_byte_to['s](copy(stream), copy(byte)), 0u32);
}

pub fn write_u32_to['s](stream: &'s Stdout, value: u32) -> bool effects(block, foreign, io, nondeterministic) {
    return primitive_eq_u32(ak_std_write_u32_to['s](copy(stream), copy(value)), 0u32);
}

pub fn write_u64_to['s](stream: &'s Stdout, value: u64) -> bool effects(block, foreign, io, nondeterministic) {
    return primitive_eq_u32(ak_std_write_u64_to['s](copy(stream), copy(value)), 0u32);
}

pub fn println_to['s](stream: &'s Stdout, text: Str) -> bool effects(block, foreign, io, nondeterministic) {
    return primitive_eq_u32(ak_std_println_to['s](copy(stream), copy(text)), 0u32);
}

pub fn write_bytes_to['s, 'b](stream: &'s Stdout, buffer: &'b ByteBuffer, offset: u32, count: u32) -> u32 effects(block, foreign, io, nondeterministic) {
    return ak_std_write_bytes_to['s, 'b](copy(stream), copy(buffer), copy(offset), copy(count));
}

pub fn flush_output['s](stream: &'s Stdout) -> bool effects(block, foreign, io, nondeterministic) {
    return primitive_eq_u32(ak_std_flush_output['s](copy(stream)), 0u32);
}

pub fn read_byte_result['s](stream: &'s Stdin) -> ReadByte effects(block, foreign, io, nondeterministic) {
    let result: u32 = read_byte_from['s](copy(stream));
    if read_is_eof(copy(result)) {
        return ReadByte::Eof;
    } else {}
    if read_is_error(copy(result)) {
        return ReadByte::IoError;
    } else {
        return ReadByte::Byte(copy(result));
    }
}

pub fn read_to_end['s, 'b, 'a](stream: &'s Stdin, buffer: &'b mut ByteBuffer, allocator: &'a Allocator, limit: u32) -> ReadToEnd effects(allocate, block, foreign, io, nondeterministic) {
    let result: u32 = read_to_end_from['s, 'b, 'a](copy(stream), move(buffer), copy(allocator), copy(limit));
    if primitive_eq_u32(copy(result), 0u32) {
        return ReadToEnd::Complete;
    } else {}
    if primitive_eq_u32(copy(result), 1u32) {
        return ReadToEnd::IoError;
    } else {}
    if primitive_eq_u32(copy(result), 2u32) {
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
    ak_std_release_stderr(move(stream));
    return unit;
}

pub fn println_error['s](stream: &'s Stderr, text: Str) -> bool effects(block, foreign, io, nondeterministic) {
    return primitive_eq_u32(ak_std_println_error['s](copy(stream), copy(text)), 0u32);
}

pub fn flush_error['s](stream: &'s Stderr) -> bool effects(block, foreign, io, nondeterministic) {
    return primitive_eq_u32(ak_std_flush_error['s](copy(stream)), 0u32);
}

fn write_bytes_result(status: u32, written: u32) -> WriteBytes {
    if primitive_eq_u32(copy(status), 0u32) {
        return WriteBytes::Complete;
    } else {}
    if primitive_eq_u32(copy(status), 1u32) {
        return WriteBytes::ShortWrite(copy(written));
    } else {
        return WriteBytes::OutOfBounds;
    }
}

pub fn write_output_bytes['s, 'b](stream: &'s Stdout, buffer: &'b ByteBuffer, offset: u32, count: u32) -> WriteBytes effects(block, foreign, io, nondeterministic) {
    var written: u32 = 0u32;
    var status: u32 = 0u32;
    region 'out {
        status = ak_std_write_output_bytes['s, 'b, 'out](copy(stream), copy(buffer), copy(offset), copy(count), borrow_mut['out](written));
    }
    return write_bytes_result(copy(status), copy(written));
}

pub fn write_error_bytes['s, 'b](stream: &'s Stderr, buffer: &'b ByteBuffer, offset: u32, count: u32) -> WriteBytes effects(block, foreign, io, nondeterministic) {
    var written: u32 = 0u32;
    var status: u32 = 0u32;
    region 'out {
        status = ak_std_write_error_bytes['s, 'b, 'out](copy(stream), copy(buffer), copy(offset), copy(count), borrow_mut['out](written));
    }
    return write_bytes_result(copy(status), copy(written));
}

pub fn read_bytes_from['s, 'b, 'a](stream: &'s Stdin, buffer: &'b mut ByteBuffer, allocator: &'a Allocator, count: u32) -> ReadBytes effects(allocate, block, foreign, io, nondeterministic) {
    let status: u32 = ak_std_read_bytes_from['s, 'b, 'a](copy(stream), move(buffer), copy(allocator), copy(count));
    if primitive_eq_u32(copy(status), 0u32) {
        return ReadBytes::Complete;
    } else {}
    if primitive_eq_u32(copy(status), 1u32) {
        return ReadBytes::IoError;
    } else {}
    if primitive_eq_u32(copy(status), 2u32) {
        return ReadBytes::LimitExceeded;
    } else {}
    if primitive_eq_u32(copy(status), 3u32) {
        return ReadBytes::AllocationFailed;
    } else {}
    return ReadBytes::Eof;
}
