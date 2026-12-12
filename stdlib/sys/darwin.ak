use std::_raw::failure;
use std::_raw::get32;
use std::_raw::wide;

// Use the stable libSystem entry points on Darwin, including the variadic
// open ABI. The backend selects the target's calling convention.
pub extern "system" fn __error() -> u64 effects(foreign);
extern "system" fn read(fd: u32, data: u64, count: u64) -> u64 effects(block, foreign, io, nondeterministic);
extern "system" fn write(fd: u32, data: u64, count: u64) -> u64 effects(block, foreign, io, nondeterministic);
extern "system-vararg" fn open(path: u64, flags: u32, mode: u32) -> u32 effects(block, foreign, io, nondeterministic);
extern "system" fn close(fd: u32) -> u32 effects(block, foreign, io, nondeterministic);
extern "system" fn lseek(fd: u32, offset: u64, origin: u32) -> u64 effects(block, foreign, io, nondeterministic);
extern "system" fn fsync(fd: u32) -> u32 effects(block, foreign, io, nondeterministic);
extern "system" fn ftruncate(fd: u32, size: u64) -> u32 effects(block, foreign, io, nondeterministic);
extern "system" fn mmap(address: u64, size: u64, prot: u32, flags: u32, fd: u32, offset: u64) -> u64 effects(foreign);
extern "system" fn munmap(address: u64, size: u64) -> u32 effects(foreign);
extern "system" fn usleep(micros: u32) -> u32 effects(block, foreign, io, nondeterministic);

pub fn last_error() -> u64 effects(foreign) {
    let code = get32(unsafe { __error() });
    if primitive_eq_u32(code, 35) { return failure(11); }
    if primitive_eq_u32(code, 62) { return failure(40); }
    if primitive_eq_u32(code, 63) { return failure(36); }
    if primitive_eq_u32(code, 66) { return failure(39); }
    if primitive_eq_u32(code, 69) { return failure(122); }
    if primitive_eq_u32(code, 84) { return failure(75); }
    return failure(code);
}

pub fn status(value: u32) -> u64 effects(foreign) {
    return if primitive_eq_u32(value, 0xffff_ffff) { last_error() } else { wide(value) };
}

fn result(value: u64) -> u64 effects(foreign) {
    return if primitive_eq_u64(value, 0xffff_ffff_ffff_ffff) { last_error() } else { value };
}

pub fn os_map(size: u64) -> u64 effects(foreign) {
    let p = unsafe { mmap(0, size, 3, 0x1002, 0xffff_ffff, 0) };
    return if primitive_eq_u64(p, 0xffff_ffff_ffff_ffff) { 0u64 } else { p };
}

pub fn os_unmap(address: u64, size: u64) -> unit effects(foreign) {
    let ignored = unsafe { munmap(address, size) };
    return unit;
}

pub fn os_standard(number: u32) -> u64 effects(block, foreign, io, nondeterministic) {
    return wide(number);
}

pub fn os_read(fd: u64, data: u64, count: u32) -> u64 effects(block, foreign, io, nondeterministic) {
    return result(unsafe { read(primitive_unpack_scalar[u32](fd), data, wide(count)) });
}

pub fn os_write(fd: u64, data: u64, count: u32) -> u64 effects(block, foreign, io, nondeterministic) {
    return result(unsafe { write(primitive_unpack_scalar[u32](fd), data, wide(count)) });
}

pub fn os_open_mode(path: u64, flags: u32, mode: u32) -> u64 effects(block, foreign, io, nondeterministic) {
    var bits = primitive_add_u32(0x1000000, primitive_and_u32(flags, 3));
    if !primitive_eq_u32(primitive_and_u32(flags, 0x40), 0) { bits = primitive_add_u32(bits, 0x200); }
    if !primitive_eq_u32(primitive_and_u32(flags, 0x200), 0) { bits = primitive_add_u32(bits, 0x400); }
    if !primitive_eq_u32(primitive_and_u32(flags, 0x400), 0) { bits = primitive_add_u32(bits, 8); }
    if !primitive_eq_u32(primitive_and_u32(flags, 0x800), 0) { bits = primitive_add_u32(bits, 4); }
    return status(unsafe { open(path, bits, mode) });
}

pub fn os_open(path: u64, flags: u32) -> u64 effects(block, foreign, io, nondeterministic) {
    return os_open_mode(path, flags, 0o666);
}

pub fn os_close(fd: u64) -> u64 effects(block, foreign, io, nondeterministic) {
    return status(unsafe { close(primitive_unpack_scalar[u32](fd)) });
}

pub fn os_seek(fd: u64, distance: u64, origin: u32) -> u64 effects(block, foreign, io, nondeterministic) {
    return result(unsafe { lseek(primitive_unpack_scalar[u32](fd), distance, origin) });
}

pub fn os_sync(fd: u64) -> u64 effects(block, foreign, io, nondeterministic) {
    return status(unsafe { fsync(primitive_unpack_scalar[u32](fd)) });
}

pub fn os_truncate(fd: u64, size: u64) -> u64 effects(block, foreign, io, nondeterministic) {
    return status(unsafe { ftruncate(primitive_unpack_scalar[u32](fd), size) });
}

pub fn os_wait(lock: u64) -> unit effects(block, foreign, io, nondeterministic) {
    let ignored = unsafe { usleep(1000) };
    return unit;
}

pub fn os_wake(lock: u64) -> unit effects(block, foreign, io, nondeterministic) {
    return unit;
}
