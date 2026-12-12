use std::_raw::at;
use std::_raw::low;
use std::_raw::wide;
use std::_raw::get16;
use std::_raw::get32;
use std::_raw::get64;
use std::_raw::put32;
use std::_raw::put64;
use std::_raw::raw_stack;
use std::_os::status;
use std::_os::last_error;
use std::_os::__error;

extern "system" fn mkdir(path: u64, mode: u32) -> u32 effects(block, foreign, io, nondeterministic);
extern "system" fn unlink(path: u64) -> u32 effects(block, foreign, io, nondeterministic);
extern "system" fn rmdir(path: u64) -> u32 effects(block, foreign, io, nondeterministic);
extern "system" fn rename(src: u64, dst: u64) -> u32 effects(block, foreign, io, nondeterministic);
extern "system" fn stat(path: u64, info: u64) -> u32 effects(block, foreign, io, nondeterministic);
extern "system" fn lstat(path: u64, info: u64) -> u32 effects(block, foreign, io, nondeterministic);
extern "system" fn fstat(fd: u32, info: u64) -> u32 effects(block, foreign, io, nondeterministic);
extern "system" fn opendir(path: u64) -> u64 effects(block, foreign, io, nondeterministic);
extern "system" fn readdir(dir: u64) -> u64 effects(block, foreign, io, nondeterministic);
extern "system" fn closedir(dir: u64) -> u32 effects(block, foreign, io, nondeterministic);

pub fn os_windows() -> bool { return false; }

pub fn os_mkdir(path: u64) -> u64 effects(block, foreign, io, nondeterministic) {
    return status(unsafe { mkdir(path, 0o777) });
}

pub fn os_remove(path: u64, directory: bool) -> u64 effects(block, foreign, io, nondeterministic) {
    if directory { return status(unsafe { rmdir(path) }); }
    return status(unsafe { unlink(path) });
}

pub fn os_rename(src: u64, dst: u64) -> u64 effects(block, foreign, io, nondeterministic) {
    return status(unsafe { rename(src, dst) });
}

// Darwin 64-bit inode variant of struct stat.
fn unpack(rc: u32, buf: u64, info: u64) -> u64 effects(foreign) {
    if !primitive_eq_u32(rc, 0) { return last_error(); }
    put32(info, get16(at(buf, 4)));
    put64(at(info, 8), get64(at(buf, 96)));
    put64(at(info, 16), get64(at(buf, 48)));
    put64(at(info, 24), get64(at(buf, 56)));
    put64(at(info, 32), wide(get32(buf)));
    put64(at(info, 40), get64(at(buf, 8)));
    return 0;
}

pub fn os_stat(path: u64, follow: bool, info: u64) -> u64 effects(block, foreign, io, nondeterministic) {
    let buf = unsafe { raw_stack(144) };
    let rc = if follow { unsafe { stat(path, buf) } } else { unsafe { lstat(path, buf) } };
    return unpack(rc, buf, info);
}

pub fn os_fstat(fd: u64, info: u64) -> u64 effects(block, foreign, io, nondeterministic) {
    let buf = unsafe { raw_stack(144) };
    return unpack(unsafe { fstat(low(fd), buf) }, buf, info);
}

pub fn os_dir_open(state: u64, path: u64) -> u64 effects(block, foreign, io, nondeterministic) {
    let dir = unsafe { opendir(path) };
    if primitive_eq_u64(dir, 0) { return last_error(); }
    put64(state, dir);
    return 0;
}

pub fn os_dir_next(state: u64, name: u64) -> u64 effects(block, foreign, io, nondeterministic) {
    put32(unsafe { __error() }, 0);
    let entry = unsafe { readdir(get64(state)) };
    if primitive_eq_u64(entry, 0) { return last_error(); }
    put64(name, at(entry, 21));
    return wide(get16(at(entry, 18)));
}

pub fn os_dir_close(state: u64) -> u64 effects(block, foreign, io, nondeterministic) {
    return status(unsafe { closedir(get64(state)) });
}
