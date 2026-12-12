use std::_raw::wide;
use std::_raw::failed;

// The register ABI is target-specific. All arguments and results are raw
// machine words. Only these trusted wrappers choose the operation and effects.
pub extern "builtin" fn syscall6(number: u64, a: u64, b: u64, c: u64, d: u64, e: u64, f: u64) -> u64 effects(foreign);
pub extern "builtin" fn linux_number(x86_64: u64, arm64: u64) -> u64;

pub fn os_map(size: u64) -> u64 effects(foreign) {
    // mmap(NULL, size, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0)
    let result = unsafe { syscall6(linux_number(9, 222), 0, size, 3, 0x22, 0xffff_ffff_ffff_ffff, 0) };
    return if failed(result) { 0u64 } else { result };
}

pub fn os_unmap(address: u64, size: u64) -> unit effects(foreign) {
    let ignored = unsafe { syscall6(linux_number(11, 215), address, size, 0, 0, 0, 0) };
    return unit;
}

pub fn os_standard(number: u32) -> u64 effects(block, foreign, io, nondeterministic) {
    return wide(number);
}

pub fn os_read(fd: u64, data: u64, count: u32) -> u64 effects(block, foreign, io, nondeterministic) {
    return unsafe { syscall6(linux_number(0, 63), fd, data, wide(count), 0, 0, 0) };
}

pub fn os_write(fd: u64, data: u64, count: u32) -> u64 effects(block, foreign, io, nondeterministic) {
    return unsafe { syscall6(linux_number(1, 64), fd, data, wide(count), 0, 0, 0) };
}

pub fn os_open_mode(path: u64, flags: u32, mode: u32) -> u64 effects(block, foreign, io, nondeterministic) {
    // openat(AT_FDCWD, path, flags | O_CLOEXEC, 0666)
    return unsafe { syscall6(linux_number(257, 56), 0xffff_ffff_ffff_ff9c, path, wide(primitive_add_u32(flags, 0x80000)), wide(mode), 0, 0) };
}

pub fn os_close(fd: u64) -> u64 effects(block, foreign, io, nondeterministic) {
    return unsafe { syscall6(linux_number(3, 57), fd, 0, 0, 0, 0, 0) };
}

pub fn os_wait(lock: u64) -> unit effects(block, foreign, io, nondeterministic) {
    // FUTEX_WAIT_PRIVATE, expected state 2 (contended).
    let ignored = unsafe { syscall6(linux_number(202, 98), lock, 128, 2, 0, 0, 0) };
    return unit;
}

pub fn os_wake(lock: u64) -> unit effects(block, foreign, io, nondeterministic) {
    let ignored = unsafe { syscall6(linux_number(202, 98), lock, 129, 1, 0, 0, 0) };
    return unit;
}

pub fn os_open(path: u64, flags: u32) -> u64 effects(block, foreign, io, nondeterministic) {
    return os_open_mode(path, flags, 0o666);
}

pub fn os_seek(fd: u64, distance: u64, origin: u32) -> u64 effects(block, foreign, io, nondeterministic) {
    return unsafe { syscall6(linux_number(8, 62), fd, distance, wide(origin), 0, 0, 0) };
}

pub fn os_sync(fd: u64) -> u64 effects(block, foreign, io, nondeterministic) {
    return unsafe { syscall6(linux_number(74, 82), fd, 0, 0, 0, 0, 0) };
}

pub fn os_truncate(fd: u64, size: u64) -> u64 effects(block, foreign, io, nondeterministic) {
    return unsafe { syscall6(linux_number(77, 46), fd, size, 0, 0, 0, 0) };
}
