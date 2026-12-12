use std::_raw::at;
use std::_raw::wide;
use std::_raw::low;
use std::_raw::get16;
use std::_raw::get32;
use std::_raw::get64;
use std::_raw::put16;
use std::_raw::put32;
use std::_raw::put64;
use std::_raw::raw_stack;
use std::_raw::failed;
use std::_raw::failure;
use std::_os::status;
use std::_os::wide_path;
use std::_os::os_unmap;
use std::_os::os_close;
use std::_os::open_handle;
use std::_os::win_error;
use std::_os::GetLastError;

extern "system" fn CreateDirectoryW(path: u64, security: u64) -> u32 effects(block, foreign, io, nondeterministic);
extern "system" fn RemoveDirectoryW(path: u64) -> u32 effects(block, foreign, io, nondeterministic);
extern "system" fn DeleteFileW(path: u64) -> u32 effects(block, foreign, io, nondeterministic);
extern "system" fn MoveFileExW(src: u64, dst: u64, flags: u32) -> u32 effects(block, foreign, io, nondeterministic);
extern "system" fn GetFileInformationByHandle(fd: u64, info: u64) -> u32 effects(block, foreign, io, nondeterministic);
extern "system" fn FindFirstFileW(pattern: u64, data: u64) -> u64 effects(block, foreign, io, nondeterministic);
extern "system" fn FindNextFileW(search: u64, data: u64) -> u32 effects(block, foreign, io, nondeterministic);
extern "system" fn FindClose(search: u64) -> u32 effects(block, foreign, io, nondeterministic);
extern "system" fn WideCharToMultiByte(page: u32, flags: u32, text: u64, units: u32, dest: u64, capacity: u32, replacement: u64, used: u64) -> u32 effects(foreign);

pub fn os_windows() -> bool { return true; }

pub fn os_mkdir(path: u64) -> u64 effects(block, foreign, io, nondeterministic) {
    let name = wide_path(path);
    if failed(name) { return name; }
    let result = status(unsafe { CreateDirectoryW(name, 0) });
    os_unmap(name, 0);
    return result;
}

pub fn os_remove(path: u64, directory: bool) -> u64 effects(block, foreign, io, nondeterministic) {
    let name = wide_path(path);
    if failed(name) { return name; }
    let rc = if directory { unsafe { RemoveDirectoryW(name) } } else { unsafe { DeleteFileW(name) } };
    let result = status(rc);
    os_unmap(name, 0);
    return result;
}

pub fn os_rename(src: u64, dst: u64) -> u64 effects(block, foreign, io, nondeterministic) {
    let from_path = wide_path(src);
    if failed(from_path) { return from_path; }
    let to_path = wide_path(dst);
    if failed(to_path) {
        os_unmap(from_path, 0);
        return to_path;
    }
    let result = status(unsafe { MoveFileExW(from_path, to_path, 1) });
    os_unmap(from_path, 0);
    os_unmap(to_path, 0);
    return result;
}

fn pair(bytes: u64) -> u64 {
    return primitive_add_u64(primitive_mul_u64(wide(get32(bytes)), 0x1_0000_0000), wide(get32(at(bytes, 4))));
}

pub fn os_fstat(fd: u64, info: u64) -> u64 effects(block, foreign, io, nondeterministic) {
    // BY_HANDLE_FILE_INFORMATION. FILETIME uses 100ns ticks since 1601.
    let data = unsafe { raw_stack(52) };
    let result = status(unsafe { GetFileInformationByHandle(fd, data) });
    if failed(result) { return result; }
    let flags = get32(data);
    var mode = 0x8000;
    if !primitive_eq_u32(primitive_and_u32(flags, 0x10), 0) { mode = 0x4000; }
    if !primitive_eq_u32(primitive_and_u32(flags, 0x400), 0) { mode = 0xa000; }
    let time = get64(at(data, 20));
    put32(info, mode);
    put64(at(info, 8), pair(at(data, 32)));
    put64(at(info, 16), primitive_sub_u64(primitive_div_u64(time, 10_000_000), 11_644_473_600));
    put64(at(info, 24), primitive_mul_u64(primitive_rem_u64(time, 10_000_000), 100));
    put64(at(info, 32), wide(get32(at(data, 28))));
    put64(at(info, 40), pair(at(data, 44)));
    return 0;
}

pub fn os_stat(path: u64, follow: bool, info: u64) -> u64 effects(block, foreign, io, nondeterministic) {
    let flags = if follow { 0x02000000 } else { 0x02200000 };
    let fd = open_handle(path, 0, 3, flags);
    if failed(fd) { return fd; }
    let result = os_fstat(fd, info);
    let ignored = os_close(fd);
    return result;
}

// FindFirstFileW already returns the first result. Retain it until next().
pub fn os_dir_open(state: u64, path: u64) -> u64 effects(block, foreign, io, nondeterministic) {
    let name = wide_path(path);
    if failed(name) { return name; }
    var end = name;
    while !primitive_eq_u32(get16(end), 0) { end = at(end, 2); }
    let last = get16(primitive_sub_u64(end, 2));
    if !primitive_eq_u32(last, 47) and !primitive_eq_u32(last, 92) {
        put16(end, 92);
        end = at(end, 2);
    }
    put16(end, 42);
    put16(at(end, 2), 0);
    let search = unsafe { FindFirstFileW(name, at(state, 16)) };
    let error = unsafe { GetLastError() };
    os_unmap(name, 0);
    if primitive_eq_u64(search, 0xffff_ffff_ffff_ffff) { return win_error(error); }
    put64(state, search);
    put32(at(state, 8), 1);
    return 0;
}

pub fn os_dir_next(state: u64, name: u64) -> u64 effects(block, foreign, io, nondeterministic) {
    let entry = at(state, 16);
    if primitive_eq_u32(get32(at(state, 8)), 0) {
        if primitive_eq_u32(unsafe { FindNextFileW(get64(state), entry) }, 0) {
            let error = unsafe { GetLastError() };
            if primitive_eq_u32(error, 18) { return 0; }
            return win_error(error);
        }
    }
    put32(at(state, 8), 0);
    let dst = at(state, 1024);
    let n = unsafe { WideCharToMultiByte(65001, 0x80, at(entry, 44), 0xffff_ffff, dst, 1024, 0, 0) };
    if primitive_eq_u32(n, 0) { return failure(22); }
    put64(name, dst);
    return wide(primitive_sub_u32(n, 1));
}

pub fn os_dir_close(state: u64) -> u64 effects(block, foreign, io, nondeterministic) {
    return status(unsafe { FindClose(get64(state)) });
}
