use std::_raw::put64;
use std::_raw::wide;
use std::_raw::get32;
use std::_raw::get64;
use std::_raw::raw_stack;
use std::_raw::failure;
use std::_raw::failed;

// The Win64 system ABI passes handles and addresses as machine words.
extern "system" fn GetStdHandle(id: u32) -> u64 effects(block, foreign, io, nondeterministic);
pub extern "system" fn GetLastError() -> u32 effects(foreign);
extern "system" fn ReadFile(file: u64, data: u64, size: u32, count: u64, overlapped: u64) -> u32 effects(block, foreign, io, nondeterministic);
extern "system" fn WriteFile(file: u64, data: u64, size: u32, count: u64, overlapped: u64) -> u32 effects(block, foreign, io, nondeterministic);
pub extern "system" fn CreateFileW(path: u64, access: u32, share: u32, security: u64, disposition: u32, flags: u32, template: u64) -> u64 effects(block, foreign, io, nondeterministic);
extern "system" fn CloseHandle(handle: u64) -> u32 effects(block, foreign, io, nondeterministic);
extern "system" fn SetFilePointerEx(handle: u64, distance: u64, result: u64, origin: u32) -> u32 effects(block, foreign, io, nondeterministic);
extern "system" fn SetFileInformationByHandle(handle: u64, kind: u32, data: u64, size: u32) -> u32 effects(block, foreign, io, nondeterministic);
extern "system" fn FlushFileBuffers(file: u64) -> u32 effects(block, foreign, io, nondeterministic);
extern "system" fn VirtualAlloc(base: u64, len: u64, kind: u32, prot: u32) -> u64 effects(foreign);
extern "system" fn VirtualFree(base: u64, len: u64, kind: u32) -> u32 effects(foreign);
extern "system" fn MultiByteToWideChar(page: u32, flags: u32, src: u64, length: u32, dest: u64, capacity: u32) -> u32 effects(foreign);
extern "system" fn Sleep(ms: u32) -> unit effects(block, foreign, io, nondeterministic);

pub fn win_error(code: u32) -> u64 {
    if primitive_eq_u32(code, 2) or primitive_eq_u32(code, 3) { return failure(2); }
    if primitive_eq_u32(code, 5) or primitive_eq_u32(code, 32) { return failure(13); }
    if primitive_eq_u32(code, 80) or primitive_eq_u32(code, 183) { return failure(17); }
    if primitive_eq_u32(code, 267) { return failure(20); }
    if primitive_eq_u32(code, 145) { return failure(39); }
    if primitive_eq_u32(code, 8) or primitive_eq_u32(code, 14) { return failure(12); }
    if primitive_eq_u32(code, 39) or primitive_eq_u32(code, 112) { return failure(28); }
    if primitive_eq_u32(code, 87) or primitive_eq_u32(code, 123) or primitive_eq_u32(code, 131) or primitive_eq_u32(code, 206) { return failure(22); }
    if primitive_eq_u32(code, 109) or primitive_eq_u32(code, 232) { return failure(32); }
    if primitive_eq_u32(code, 17) { return failure(18); }
    if primitive_eq_u32(code, 19) { return failure(30); }
    if primitive_eq_u32(code, 1) { return failure(29); }
    if primitive_eq_u32(code, 995) { return failure(4); }
    return failure(5);
}

pub fn status(ok: u32) -> u64 effects(foreign) {
    if primitive_eq_u32(ok, 0) { return win_error(unsafe { GetLastError() }); }
    return 0;
}

pub fn os_map(size: u64) -> u64 effects(foreign) {
    return unsafe { VirtualAlloc(0, size, 0x3000, 4) };
}

pub fn os_unmap(address: u64, size: u64) -> unit effects(foreign) {
    let ignored = unsafe { VirtualFree(address, 0, 0x8000) };
    return unit;
}

// The input is already checked and NUL-terminated. Reserve two extra code
// units for the wildcard used by directory enumeration.
pub fn wide_path(path: u64) -> u64 effects(foreign) {
    let count = unsafe { MultiByteToWideChar(65001, 8, path, 0xffff_ffff, 0, 0) };
    if primitive_eq_u32(count, 0) { return failure(22); }
    let result = os_map(primitive_add_u64(4, primitive_mul_u64(wide(count), 2)));
    if primitive_eq_u64(result, 0) { return failure(12); }
    let n = unsafe { MultiByteToWideChar(65001, 8, path, 0xffff_ffff, result, count) };
    if !primitive_eq_u32(n, count) {
        os_unmap(result, 0);
        return failure(22);
    }
    return result;
}

pub fn os_standard(number: u32) -> u64 effects(block, foreign, io, nondeterministic) {
    return unsafe { GetStdHandle(primitive_sub_u32(0xffff_fff6, number)) };
}

pub fn os_read(fd: u64, data: u64, count: u32) -> u64 effects(block, foreign, io, nondeterministic) {
    let n = unsafe { raw_stack(4) };
    let ok = unsafe { ReadFile(fd, data, count, n, 0) };
    if primitive_eq_u32(ok, 0) {
        let error = unsafe { GetLastError() };
        if primitive_eq_u32(error, 109) or primitive_eq_u32(error, 38) { return 0; }
        return win_error(error);
    }
    return wide(get32(n));
}

pub fn os_write(fd: u64, data: u64, count: u32) -> u64 effects(block, foreign, io, nondeterministic) {
    let n = unsafe { raw_stack(4) };
    let result = status(unsafe { WriteFile(fd, data, count, n, 0) });
    if failed(result) { return result; }
    return wide(get32(n));
}

pub fn open_handle(path: u64, access: u32, disposition: u32, flags: u32) -> u64 effects(block, foreign, io, nondeterministic) {
    let name = wide_path(path);
    if failed(name) { return name; }
    let fd = unsafe { CreateFileW(name, access, 7, 0, disposition, flags, 0) };
    let result = if primitive_eq_u64(fd, 0xffff_ffff_ffff_ffff) { win_error(unsafe { GetLastError() }) } else { fd };
    os_unmap(name, 0);
    return result;
}

pub fn os_open_mode(path: u64, flags: u32, mode: u32) -> u64 effects(block, foreign, io, nondeterministic) {
    let rw = primitive_and_u32(flags, 3);
    var access = 0;
    if !primitive_eq_u32(rw, 1) { access = 0x8000_0000; }
    if !primitive_eq_u32(rw, 0) {
        let write = if primitive_eq_u32(primitive_and_u32(flags, 0x400), 0) { 0x4000_0000 } else { 4 };
        access = primitive_add_u32(access, write);
    }
    var disposition = 3;
    if !primitive_eq_u32(primitive_and_u32(flags, 0x40), 0) { disposition = 4; }
    if !primitive_eq_u32(primitive_and_u32(flags, 0x200), 0) { disposition = 2; }
    return open_handle(path, access, disposition, 0x80);
}

pub fn os_open(path: u64, flags: u32) -> u64 effects(block, foreign, io, nondeterministic) {
    return os_open_mode(path, flags, 0);
}

pub fn os_close(fd: u64) -> u64 effects(block, foreign, io, nondeterministic) {
    return status(unsafe { CloseHandle(fd) });
}

pub fn os_seek(fd: u64, distance: u64, origin: u32) -> u64 effects(block, foreign, io, nondeterministic) {
    let pos = unsafe { raw_stack(8) };
    let rc = status(unsafe { SetFilePointerEx(fd, distance, pos, origin) });
    return if failed(rc) { rc } else { get64(pos) };
}

pub fn os_sync(fd: u64) -> u64 effects(block, foreign, io, nondeterministic) {
    return status(unsafe { FlushFileBuffers(fd) });
}

pub fn os_truncate(fd: u64, size: u64) -> u64 effects(block, foreign, io, nondeterministic) {
    let value = unsafe { raw_stack(8) };
    put64(value, size);
    return status(unsafe { SetFileInformationByHandle(fd, 6, value, 8) });
}

pub fn os_wait(lock: u64) -> unit effects(block, foreign, io, nondeterministic) {
    return unsafe { Sleep(1) };
}

pub fn os_wake(lock: u64) -> unit effects(block, foreign, io, nondeterministic) {
    return unit;
}
