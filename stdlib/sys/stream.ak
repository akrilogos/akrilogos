use std::_raw::at;
use std::_raw::get8;
use std::_raw::get32;
use std::_raw::get64;
use std::_raw::put32;
use std::_raw::put64;
use std::_raw::wide;
use std::_raw::low;
use std::_raw::move_bytes;
use std::_raw::failed;
use std::_raw::error_number;
use std::_os::os_map;
use std::_os::os_unmap;
use std::_os::os_open;
use std::_os::os_seek;
use std::_os::os_close;
use std::_os::os_read;
use std::_os::os_write;
use std::_os::os_standard;
use std::_os::os_wait;
use std::_os::os_wake;
use std::_buffer::data;
use std::_buffer::path_name;
use std::_buffer::release_name;
use std::_buffer::length;
use std::_buffer::capacity;
use std::_buffer::reserve;
use std::_buffer::set_length;
use std::_buffer::valid;

// Stream header (32 bytes) followed by storage. Input uses [cursor,end),
// output uses [0,end). Standard streams share a lock, file streams have
// exclusive owners. No OS handles are exposed through the public API.
extern "builtin" fn raw_exchange(p: u64, value: u32) -> u32 effects(foreign);
extern "builtin" fn raw_try_lock(p: u64) -> bool effects(foreign);

pub fn lock(stream: u64, number: u32) -> unit effects(block, foreign, io, nondeterministic) {
    if unsafe { raw_try_lock(stream) } {} else {
        loop {
            if primitive_eq_u32(unsafe { raw_exchange(stream, 2) }, 0) {
                break;
            }
            os_wait(stream);
        }
    }
    put32(at(stream, 12), if primitive_eq_u32(number, 2) { 0 } else { 8192 });
    put64(at(stream, 16), os_standard(number));
    return unit;
}

pub fn unlock(stream: u64) -> unit effects(block, foreign, io, nondeterministic) {
    if primitive_eq_u32(unsafe { raw_exchange(stream, 0) }, 2) {
        os_wake(stream);
    }
    return unit;
}

pub fn descriptor(stream: u64) -> u64 {
    return get64(at(stream, 16));
}

fn storage(stream: u64) -> u64 {
    return at(stream, 32);
}

fn space(stream: u64) -> u32 {
    return get32(at(stream, 12));
}

fn cursor(stream: u64) -> u32 {
    return get32(at(stream, 4));
}

fn end(stream: u64) -> u32 {
    return get32(at(stream, 8));
}

fn advance(stream: u64, count: u32) -> unit {
    return put32(at(stream, 4), primitive_add_u32(cursor(stream), count));
}

// Status values correspond to IoResult in std::io.
pub fn io_error(result: u64) -> u32 {
    let code = error_number(result);
    if primitive_eq_u32(code, 22) { return 7; }
    if primitive_eq_u32(code, 36) { return 7; }
    if primitive_eq_u32(code, 2) { return 8; }
    if primitive_eq_u32(code, 20) { return 8; }
    if primitive_eq_u32(code, 13) { return 9; }
    if primitive_eq_u32(code, 1) { return 9; }
    if primitive_eq_u32(code, 4) { return 10; }
    if primitive_eq_u32(code, 11) { return 11; }
    if primitive_eq_u32(code, 32) { return 12; }
    if primitive_eq_u32(code, 28) { return 13; }
    if primitive_eq_u32(code, 122) { return 13; }
    if primitive_eq_u32(code, 12) { return 4; }
    return 14;
}

// Peeking before growth keeps the next byte available after a failed reserve
// and distinguishes an exact-limit EOF from an over-limit stream.
fn refill(stream: u64) -> u32 effects(block, foreign, io, nondeterministic) {
    if primitive_lt_u32(cursor(stream), end(stream)) { return 0; }
    let count = os_read(descriptor(stream), storage(stream), space(stream));
    if failed(count) { return io_error(count); }
    if primitive_eq_u64(count, 0) { return 1; }
    put32(at(stream, 4), 0);
    put32(at(stream, 8), low(count));
    return 0;
}

pub fn next_byte(stream: u64) -> u32 effects(block, foreign, io, nondeterministic) {
    let status = refill(stream);
    if primitive_eq_u32(status, 1) { return 256; }
    if primitive_eq_u32(status, 0) {
        let byte = get8(at(storage(stream), cursor(stream)));
        advance(stream, 1);
        return byte;
    }
    return 257;
}

fn smaller(a: u32, b: u32) -> u32 {
    return if primitive_lt_u32(a, b) { a } else { b };
}

// 0..255 includes the delimiter, 256 reads an exact count, 257 reads to EOF.
pub fn read_into(stream: u64, dest: u64, allocator: u64, delimiter: u32, count: u32) -> u32 effects(allocate, block, foreign, io, nondeterministic) {
    if primitive_eq_u64(stream, 0) { return 5; }
    var used = length(get64(dest));
    let exact = primitive_eq_u32(delimiter, 256);
    let limit = if exact { primitive_add_u32(used, count) } else { count };
    if primitive_lt_u32(limit, used) { return 3; }
    loop {
        if exact {
            if primitive_eq_u32(used, limit) { return 0; }
        }
        let status = refill(stream);
        if primitive_eq_u32(status, 1) {
            return if primitive_eq_u32(delimiter, 257) { 0 } else { 1 };
        }
        if !primitive_eq_u32(status, 0) { return status; }
        if primitive_eq_u32(used, limit) { return 3; }
        if reserve(dest, allocator, primitive_add_u32(used, 1), limit) {} else { return 4; }
        let b = get64(dest);
        let room = primitive_sub_u32(smaller(capacity(b), limit), used);
        let available = primitive_sub_u32(end(stream), cursor(stream));
        let src = at(storage(stream), cursor(stream));
        var take = smaller(available, room);
        var found = false;
        if primitive_lt_u32(delimiter, 256) {
            var i = 0;
            while primitive_lt_u32(i, take) {
                let byte = get8(at(src, i));
                i = primitive_add_u32(i, 1);
                if primitive_eq_u32(byte, delimiter) {
                    found = true;
                    take = i;
                    break;
                }
            }
        }
        move_bytes(at(data(b), used), src, take);
        used = primitive_add_u32(used, take);
        set_length(b, used);
        advance(stream, take);
        if found { return 0; }
    }
}

pub fn read_status(status: u32) -> u32 {
    if primitive_eq_u32(status, 0) { return 0; }
    if primitive_eq_u32(status, 1) { return 4; }
    if primitive_eq_u32(status, 3) { return 2; }
    if primitive_eq_u32(status, 4) { return 3; }
    return 1;
}

// Consume only the prefix the OS accepted. A failed flush leaves the suffix
// available to an explicit retry or close.
pub fn flush(stream: u64) -> u32 effects(block, foreign, io, nondeterministic) {
    if primitive_eq_u64(stream, 0) { return 5; }
    let size = end(stream);
    var done = 0;
    while primitive_lt_u32(done, size) {
        let left = primitive_sub_u32(size, done);
        let sent = os_write(descriptor(stream), at(storage(stream), done), left);
        if failed(sent) {
            if primitive_eq_u32(error_number(sent), 4) { continue; }
        }
        if !failed(sent) and !primitive_eq_u64(sent, 0) {
            done = primitive_add_u32(done, low(sent));
            continue;
        }
        move_bytes(storage(stream), at(storage(stream), done), left);
        put32(at(stream, 8), left);
        return io_error(sent);
    }
    put32(at(stream, 8), 0);
    return 0;
}

// Count newly accepted bytes separately from pending bytes in the stream.
pub fn write_data['w](stream: u64, source: u64, count: u32, written: &'w mut u32) -> u32 effects(block, foreign, io, nondeterministic) {
    if primitive_eq_u64(stream, 0) { return 5; }
    let cap = space(stream);
    while primitive_lt_u32(*written, count) {
        let left = primitive_sub_u32(count, *written);
        let src = at(source, *written);
        let used = end(stream);
        if primitive_eq_u32(used, 0) {
            if primitive_lt_u32(left, cap) {} else {
                let sent = os_write(descriptor(stream), src, left);
                if failed(sent) {
                    if primitive_eq_u32(error_number(sent), 4) { continue; }
                    return io_error(sent);
                }
                if primitive_eq_u64(sent, 0) { return 14; }
                *written = primitive_add_u32(*written, low(sent));
                continue;
            }
        }
        if primitive_eq_u32(used, cap) {
            let status = flush(stream);
            if primitive_eq_u32(status, 0) { continue; }
            return status;
        }
        let take = smaller(left, primitive_sub_u32(cap, used));
        move_bytes(at(storage(stream), used), src, take);
        put32(at(stream, 8), primitive_add_u32(used, take));
        *written = primitive_add_u32(*written, take);
    }
    return 0;
}

pub fn write_range['w](stream: u64, b: u64, offset: u32, count: u32, written: &'w mut u32) -> u32 effects(block, foreign, io, nondeterministic) {
    if primitive_eq_u64(stream, 0) { return 5; }
    if valid(b, offset, count) {
        return write_data(stream, at(data(b), offset), count, move(written));
    }
    return 2;
}

pub fn copy_data['w](input: u64, output: u64, total: &'w mut u64) -> u32 effects(block, foreign, io, nondeterministic) {
    if primitive_eq_u64(input, 0) { return 5; }
    if primitive_eq_u64(output, 0) { return 5; }
    loop {
        let status = refill(input);
        if primitive_eq_u32(status, 1) { return 0; }
        if primitive_eq_u32(status, 10) { continue; }
        if primitive_eq_u32(status, 0) {} else { return status; }
        let src = at(storage(input), cursor(input));
        let available = primitive_sub_u32(end(input), cursor(input));
        var sent = 0;
        let result = write_data(output, src, available, borrow_mut(sent));
        *total = primitive_add_u64(*total, wide(sent));
        advance(input, sent);
        if primitive_eq_u32(result, 0) {} else { return result; }
    }
}

pub fn open_stream(dest: u64, path: u64, requested: u32, flags: u32) -> u32 effects(allocate, block, foreign, io, nondeterministic) {
    if primitive_eq_u64(get64(dest), 0) {} else { return 6; }
    let name = path_name(path);
    if failed(name) { return io_error(name); }
    let cap = if primitive_eq_u32(requested, 0) { 8192 } else { requested };
    let stream = os_map(at(32, cap));
    if primitive_eq_u64(stream, 0) {
        release_name(path, name);
        return 4;
    }
    let fd = os_open(name, flags);
    release_name(path, name);
    if failed(fd) {
        os_unmap(stream, at(32, cap));
        return io_error(fd);
    }
    put32(at(stream, 12), cap);
    put64(at(stream, 16), fd);
    put32(at(stream, 24), flags);
    put64(dest, stream);
    return 0;
}

pub fn close_stream(stream: u64, writer: bool) -> u32 effects(block, foreign, io, nondeterministic, release) {
    if primitive_eq_u64(stream, 0) { return 0; }
    let status = if writer { flush(stream) } else { 0 };
    let result = os_close(descriptor(stream));
    os_unmap(stream, at(32, space(stream)));
    if primitive_eq_u32(status, 0) {
        return if failed(result) { io_error(result) } else { 0 };
    }
    return status;
}

// File streams record the active direction at offset 28. A successful seek
// invalidates read-ahead. Switching to writing first restores the logical offset.
pub fn writable(stream: u64) -> bool {
    if primitive_eq_u64(stream, 0) { return false; }
    return !primitive_eq_u32(primitive_and_u32(get32(at(stream, 24)), 3), 0);
}

pub fn writing(stream: u64) -> bool {
    if primitive_eq_u64(stream, 0) { return false; }
    return primitive_eq_u32(get32(at(stream, 28)), 2);
}

fn reset_stream(stream: u64) -> unit {
    put32(at(stream, 4), 0);
    put32(at(stream, 8), 0);
    put32(at(stream, 28), 0);
    return unit;
}

pub fn file_flush(stream: u64) -> u32 effects(block, foreign, io, nondeterministic) {
    if writing(stream) { return flush(stream); }
    return 0;
}

pub fn position(stream: u64) -> u64 effects(block, foreign, io, nondeterministic) {
    let current = os_seek(descriptor(stream), 0, 1);
    if failed(current) { return current; }
    if writing(stream) {
        if !primitive_eq_u32(primitive_and_u32(get32(at(stream, 24)), 0x400), 0) and !primitive_eq_u32(end(stream), 0) {
            let last = os_seek(descriptor(stream), 0, 2);
            return if failed(last) { last } else { primitive_add_u64(last, wide(end(stream))) };
        }
        return primitive_add_u64(current, wide(end(stream)));
    }
    return primitive_sub_u64(current, wide(primitive_sub_u32(end(stream), cursor(stream))));
}

pub fn seek(stream: u64, distance: u64, origin: u32) -> u64 effects(block, foreign, io, nondeterministic) {
    if !primitive_eq_u32(file_flush(stream), 0) { return primitive_sub_u64(0, 5); }
    let result = os_seek(descriptor(stream), distance, origin);
    if !failed(result) { reset_stream(stream); }
    return result;
}

pub fn align_file(stream: u64) -> u32 effects(block, foreign, io, nondeterministic) {
    if writing(stream) { return flush(stream); }
    let pending = primitive_sub_u32(end(stream), cursor(stream));
    if !primitive_eq_u32(pending, 0) {
        let result = os_seek(descriptor(stream), primitive_sub_u64(0, wide(pending)), 1);
        if failed(result) { return io_error(result); }
    }
    reset_stream(stream);
    return 0;
}

pub fn file_read(stream: u64, dest: u64, allocator: u64, delimiter: u32, count: u32) -> u32 effects(allocate, block, foreign, io, nondeterministic) {
    if primitive_eq_u64(stream, 0) { return 1; }
    if primitive_eq_u32(primitive_and_u32(get32(at(stream, 24)), 3), 1) { return 1; }
    if !primitive_eq_u32(file_flush(stream), 0) { return 1; }
    put32(at(stream, 28), 1);
    return read_status(read_into(stream, dest, allocator, delimiter, count));
}

pub fn file_write['w](stream: u64, b: u64, offset: u32, count: u32, written: &'w mut u32) -> u32 effects(block, foreign, io, nondeterministic) {
    if !writable(stream) { return 3; }
    if !valid(b, offset, count) { return 2; }
    if primitive_eq_u32(count, 0) { return 0; }
    if !writing(stream) {
        if !primitive_eq_u32(align_file(stream), 0) { return 1; }
        put32(at(stream, 28), 2);
    }
    let result = write_data(stream, at(data(b), offset), count, move(written));
    return if primitive_eq_u32(result, 0) { 0 } else { 1 };
}
