use std::_raw::at;
use std::_raw::get32;
use std::_raw::get8;
use std::_raw::put8;
use std::_raw::failure;
use std::_raw::get64;
use std::_raw::put32;
use std::_raw::put64;
use std::_raw::move_bytes;
use std::_raw::low;
use std::_raw::wide;
use std::_os::os_map;
use std::_os::os_unmap;

// Preserve the allocator ABI used by mixed-language programs. The first two
// words are resize and release callbacks, followed by u32 length and capacity.
// A null buffer represents the empty, unallocated state.
extern "builtin" fn raw_allocator() -> own Allocator effects(foreign);
extern "builtin" fn raw_resize(callback: u64, old: u64, size: u64) -> u64 effects(allocate, foreign);
extern "builtin" fn raw_free(callback: u64, old: u64) -> unit effects(foreign, release);
extern "builtin" fn raw_addr_allocator['a](allocator: &'a Allocator) -> u64;
extern "builtin" fn raw_addr_buffer['b](buffer: &'b ByteBuffer) -> u64;
extern "builtin" fn raw_addr_slot['b](buffer: &'b mut ByteBuffer) -> u64;
extern "builtin" fn raw_addr_owned(buffer: own ByteBuffer) -> u64;
extern "builtin" fn raw_own_buffer(address: u64) -> own ByteBuffer;
extern "builtin" fn raw_drop_allocator(allocator: own Allocator) -> unit;

pub fn system() -> own Allocator effects(foreign) {
    return unsafe { raw_allocator() };
}

pub fn drop_allocator(allocator: own Allocator) -> unit effects(foreign) {
    return unsafe { raw_drop_allocator(move(allocator)) };
}

pub fn empty() -> own ByteBuffer effects(foreign) {
    return unsafe { raw_own_buffer(0) };
}

pub fn drop_buffer(buffer: own ByteBuffer) -> unit effects(foreign, release) {
    return release(unsafe { raw_addr_owned(move(buffer)) });
}

pub fn release(address: u64) -> unit effects(foreign, release) {
    if primitive_eq_u64(address, 0) {
        return unit;
    }
    return unsafe { raw_free(get64(at(address, 8)), address) };
}

pub fn allocation['a](allocator: &'a Allocator) -> u64 {
    return get64(unsafe { raw_addr_allocator(allocator) });
}

pub fn address['b](buffer: &'b ByteBuffer) -> u64 {
    return get64(unsafe { raw_addr_buffer(buffer) });
}

pub fn slot['b](buffer: &'b mut ByteBuffer) -> u64 {
    return unsafe { raw_addr_slot(move(buffer)) };
}

// Resize never invalidates the old allocation on failure. Keep the allocation
// size in a 16-byte prefix so callbacks can release arbitrary native objects.
fn release_mapping(address: u64) -> unit effects(foreign) {
    if primitive_eq_u64(address, 0) {
        return unit;
    }
    let base = primitive_sub_u64(address, 16);
    return os_unmap(base, get64(base));
}

fn resize_mapping(old: u64, size: u64) -> u64 effects(foreign) {
    let total = primitive_add_u64(size, 16);
    if primitive_lt_u64(total, size) {
        return 0;
    }
    let base = os_map(total);
    if primitive_eq_u64(base, 0) {
        return 0;
    }
    put64(base, total);
    let fresh = at(base, 16);
    if primitive_eq_u64(old, 0) {
        return fresh;
    }
    let previous = primitive_sub_u64(get64(primitive_sub_u64(old, 16)), 16);
    let keep = if primitive_lt_u64(previous, size) { previous } else { size };
    var copied = 0u64;
    while primitive_lt_u64(copied, keep) {
        let left = primitive_sub_u64(keep, copied);
        let chunk = if primitive_lt_u64(left, 0x1_0000_0000) { low(left) } else { 0xffff_ffff };
        move_bytes(primitive_add_u64(fresh, copied), primitive_add_u64(old, copied), chunk);
        copied = primitive_add_u64(copied, wide(chunk));
    }
    release_mapping(old);
    return fresh;
}

pub fn length(buffer: u64) -> u32 {
    return if primitive_eq_u64(buffer, 0) { 0 } else { get32(at(buffer, 16)) };
}

pub fn capacity(buffer: u64) -> u32 {
    return if primitive_eq_u64(buffer, 0) { 0 } else { get32(at(buffer, 20)) };
}

pub fn data(buffer: u64) -> u64 {
    return at(buffer, 24);
}

pub fn set_length(buffer: u64, size: u32) -> unit {
    if primitive_eq_u64(buffer, 0) {
        return unit;
    }
    return put32(at(buffer, 16), size);
}

pub fn valid(buffer: u64, offset: u32, count: u32) -> bool {
    let size = length(buffer);
    if primitive_lt_u32(size, offset) {
        return false;
    }
    return if primitive_lt_u32(primitive_sub_u32(size, offset), count) { false } else { true };
}

// Load the allocator before resizing. It may live inside the old allocation.
pub fn resize(dest: u64, allocator: u64, size: u32) -> bool effects(allocate, foreign) {
    let old = get64(dest);
    let selected = if primitive_eq_u64(old, 0) { allocator } else { old };
    let alloc_fn = get64(selected);
    let free_fn = get64(at(selected, 8));
    let used = length(old);
    let buffer = unsafe { raw_resize(alloc_fn, old, at(24, size)) };
    if primitive_eq_u64(buffer, 0) {
        return false;
    }
    put64(buffer, alloc_fn);
    put64(at(buffer, 8), free_fn);
    set_length(buffer, used);
    put32(at(buffer, 20), size);
    put64(dest, buffer);
    return true;
}

pub fn reserve(dest: u64, allocator: u64, minimum: u32, limit: u32) -> bool effects(allocate, foreign) {
    let old = capacity(get64(dest));
    if primitive_lt_u32(old, minimum) {
        var next = 4096;
        if primitive_lt_u32(0, old) {
            next = if primitive_lt_u32(primitive_div_u32(limit, 2), old) { limit } else { primitive_mul_u32(old, 2) };
        }
        if primitive_lt_u32(limit, next) {
            next = limit;
        }
        return resize(dest, allocator, if primitive_lt_u32(next, minimum) { minimum } else { next });
    }
    return true;
}

// Return an owned, NUL-terminated path, or a negative errno.
pub fn path_name(path: u64) -> u64 effects(allocate, foreign) {
    let len = length(path);
    if primitive_eq_u32(len, 0) { return failure(22); }
    var i = 0;
    while primitive_lt_u32(i, len) {
        if primitive_eq_u32(get8(at(data(path), i)), 0) { return failure(22); }
        i = primitive_add_u32(i, 1);
    }
    let name = os_map(at(1, len));
    if primitive_eq_u64(name, 0) { return failure(12); }
    move_bytes(name, data(path), len);
    put8(at(name, len), 0);
    return name;
}

pub fn release_name(path: u64, name: u64) -> unit effects(foreign) {
    return os_unmap(name, at(1, length(path)));
}
