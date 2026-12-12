use std::_raw::at;
use std::_raw::wide;
use std::_raw::low;
use std::_raw::get8;
use std::_raw::get16;
use std::_raw::get32;
use std::_raw::get64;
use std::_raw::put32;
use std::_raw::put64;
use std::_raw::raw_stack;
use std::_raw::failed;
use std::_raw::failure;
use std::_os::syscall6;
use std::_os::linux_number;
use std::_os::os_open;
use std::_os::os_close;

pub fn os_mkdir(path: u64) -> u64 effects(block, foreign, io, nondeterministic) {
    return unsafe { syscall6(linux_number(258, 34), 0xffff_ffff_ffff_ff9c, path, 0o777, 0, 0, 0) };
}

pub fn os_remove(path: u64, directory: bool) -> u64 effects(block, foreign, io, nondeterministic) {
    let flags = if directory { 0x200u64 } else { 0u64 };
    return unsafe { syscall6(linux_number(263, 35), 0xffff_ffff_ffff_ff9c, path, flags, 0, 0, 0) };
}

pub fn os_rename(source: u64, dest: u64) -> u64 effects(block, foreign, io, nondeterministic) {
    let cwd = 0xffff_ffff_ffff_ff9cu64;
    return unsafe { syscall6(linux_number(264, 38), cwd, source, cwd, dest, 0, 0) };
}

// Normalize Linux stat into mode, size, seconds, nanoseconds, device and inode.
// st_mode is at offset 24 on x86-64 and 16 on AArch64.
fn unpack_stat(result: u64, stat: u64, info: u64) -> u64 {
    if failed(result) { return result; }
    let mode_offset = unsafe { linux_number(24, 16) };
    put32(info, get32(at(stat, low(mode_offset))));
    put64(at(info, 8), get64(at(stat, 48)));
    put64(at(info, 16), get64(at(stat, 88)));
    put64(at(info, 24), get64(at(stat, 96)));
    put64(at(info, 32), get64(stat));
    put64(at(info, 40), get64(at(stat, 8)));
    return 0;
}

pub fn os_stat(path: u64, follow: bool, info: u64) -> u64 effects(block, foreign, io, nondeterministic) {
    let stat = unsafe { raw_stack(144) };
    let flags = if follow { 0u64 } else { 0x100u64 };
    let result = unsafe { syscall6(linux_number(262, 79), 0xffff_ffff_ffff_ff9c, path, stat, flags, 0, 0) };
    return unpack_stat(result, stat, info);
}

pub fn os_fstat(fd: u64, info: u64) -> u64 effects(block, foreign, io, nondeterministic) {
    let stat = unsafe { raw_stack(144) };
    let result = unsafe { syscall6(linux_number(5, 80), fd, stat, 0, 0, 0, 0) };
    return unpack_stat(result, stat, info);
}

pub fn os_dir_open(state: u64, path: u64) -> u64 effects(block, foreign, io, nondeterministic) {
    let flags = unsafe { linux_number(0x10000, 0x4000) };
    let fd = os_open(path, low(flags));
    if failed(fd) { return fd; }
    put64(state, fd);
    return 0;
}

// getdents64 records have variable length. Until the next call, the returned
// name borrows one record in the directory's private 16 KiB buffer.
pub fn os_dir_next(state: u64, name: u64) -> u64 effects(block, foreign, io, nondeterministic) {
    let bytes = at(state, 16);
    var cursor = get32(at(state, 8));
    var end = get32(at(state, 12));
    if primitive_eq_u32(cursor, end) {
        let result = unsafe { syscall6(linux_number(217, 61), get64(state), bytes, 16384, 0, 0, 0) };
        if failed(result) or primitive_eq_u64(result, 0) { return result; }
        end = low(result);
        cursor = 0;
        put32(at(state, 12), end);
    }
    let left = primitive_sub_u32(end, cursor);
    if primitive_lt_u32(left, 20) { return failure(5); }
    let entry = at(bytes, cursor);
    let size = get16(at(entry, 16));
    if primitive_lt_u32(size, 20) or primitive_lt_u32(left, size) { return failure(5); }
    var i = 19;
    while primitive_lt_u32(i, size) {
        if primitive_eq_u32(get8(at(entry, i)), 0) {
            put32(at(state, 8), primitive_add_u32(cursor, size));
            put64(name, at(entry, 19));
            return wide(primitive_sub_u32(i, 19));
        }
        i = primitive_add_u32(i, 1);
    }
    return failure(5);
}

pub fn os_dir_close(state: u64) -> u64 effects(block, foreign, io, nondeterministic) {
    return os_close(get64(state));
}

pub fn os_windows() -> bool {
    return false;
}
