use std::_buffer::valid;
use std::_buffer::resize;
use std::_buffer::release;
use std::_raw::wide;
use std::_raw::low;
use std::_raw::text_address;
use std::_raw::put64;
use std::_raw::fill_bytes;
use std::_raw::move_bytes;
use std::_raw::raw_stack;
use std::_buffer::system;
use std::_buffer::drop_allocator;
use std::_buffer::empty;
use std::_buffer::drop_buffer;
use std::_buffer::length;
use std::_buffer::capacity;
use std::_buffer::address;
use std::_buffer::slot;
use std::_buffer::allocation;
use std::_buffer::reserve;
use std::_buffer::data;
use std::_buffer::set_length;
use std::_raw::at;
use std::_raw::get8;
use std::_raw::get64;
use std::_raw::put8;

pub enum ByteAt { Byte(u32), OutOfBounds }
pub enum ByteLoad { Byte(u8), OutOfBounds }

pub fn system_allocator() -> own Allocator effects(foreign) {
    return system();
}

pub fn release_allocator(allocator: own Allocator) -> unit effects(foreign) {
    return drop_allocator(move(allocator));
}

pub fn empty_byte_buffer() -> own ByteBuffer effects(foreign) {
    return empty();
}

pub fn release_byte_buffer(buffer: own ByteBuffer) -> unit effects(foreign, release) {
    return drop_buffer(move(buffer));
}

pub fn byte_len['r](buffer: &'r ByteBuffer) -> u32 effects(foreign) {
    return length(address(buffer));
}

pub fn byte_at['r](buffer: &'r ByteBuffer, offset: u32) -> u32 effects(foreign) {
    let b = address(buffer);
    return if primitive_lt_u32(offset, length(b)) { get8(at(data(b), offset)) } else { 256 };
}

pub fn append_byte['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, byte: u32) -> bool effects(allocate, foreign) {
    if primitive_lt_u32(255, byte) {
        return false;
    }
    let dest = slot(move(buffer));
    let size = length(get64(dest));
    if primitive_eq_u32(size, 0xffff_ffff) {
        return false;
    }
    let next = primitive_add_u32(size, 1);
    if reserve(dest, allocation(allocator), next, 0xffff_ffff) {
        let b = get64(dest);
        put8(at(data(b), size), byte);
        set_length(b, next);
        return true;
    }
    return false;
}

pub fn reserve_bytes['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, capacity: u32) -> bool effects(allocate, foreign) {
    return reserve(slot(move(buffer)), allocation(allocator), capacity, 0xffff_ffff);
}

pub fn clear_bytes['b](buffer: &'b mut ByteBuffer) -> unit effects(foreign) {
    return set_length(get64(slot(move(buffer))), 0);
}

pub fn get_byte['r](buffer: &'r ByteBuffer, offset: u32) -> ByteAt effects(foreign) {
    let result = byte_at(buffer, offset);
    if primitive_eq_u32(result, 256) {
        return ByteAt::OutOfBounds;
    } else {
        return ByteAt::Byte(result);
    }
}

pub enum ByteRangeComparison { Equal, NotEqual, OutOfBounds }

pub enum FindByte { Found(u32), NotFound, OutOfBounds, InvalidByte }

pub enum FindBytes { Found(u32), NotFound, OutOfBounds }

pub enum AppendBytes { Complete, OutOfBounds, LimitExceeded, AllocationFailed }

fn compare(left: u64, right: u64, count: u32) -> ByteOrdering {
    var i = 0;
    while primitive_lt_u32(i, count) {
        let a = get8(at(left, i));
        let b = get8(at(right, i));
        if primitive_lt_u32(a, b) { return ByteOrdering::Less; }
        if primitive_lt_u32(b, a) { return ByteOrdering::Greater; }
        i = primitive_add_u32(i, 1);
    }
    return ByteOrdering::Equal;
}

fn edge(b: u64, offset: u32, count: u32, pattern: u64, start: u32, size: u32, suffix: bool) -> ByteRangeComparison {
    if valid(b, offset, count) {} else { return ByteRangeComparison::OutOfBounds; }
    if valid(pattern, start, size) {} else { return ByteRangeComparison::OutOfBounds; }
    if primitive_lt_u32(count, size) { return ByteRangeComparison::NotEqual; }
    let index = if suffix { primitive_add_u32(offset, primitive_sub_u32(count, size)) } else { offset };
    if compare(at(data(b), index), at(data(pattern), start), size) is .Equal {
        return ByteRangeComparison::Equal;
    }
    return ByteRangeComparison::NotEqual;
}

fn search_byte(b: u64, offset: u32, count: u32, byte: u32, reverse: bool) -> FindByte {
    if valid(b, offset, count) {} else { return FindByte::OutOfBounds; }
    if primitive_lt_u32(255, byte) { return FindByte::InvalidByte; }
    var i = 0;
    while primitive_lt_u32(i, count) {
        let pos = if reverse { primitive_sub_u32(primitive_sub_u32(count, i), 1) } else { i };
        let index = primitive_add_u32(offset, pos);
        if primitive_eq_u32(get8(at(data(b), index)), byte) { return FindByte::Found(index); }
        i = primitive_add_u32(i, 1);
    }
    return FindByte::NotFound;
}

fn search(b: u64, offset: u32, count: u32, pattern: u64, start: u32, size: u32, reverse: bool) -> FindBytes {
    if valid(b, offset, count) {} else { return FindBytes::OutOfBounds; }
    if valid(pattern, start, size) {} else { return FindBytes::OutOfBounds; }
    if primitive_lt_u32(count, size) { return FindBytes::NotFound; }
    let last = primitive_sub_u32(count, size);
    if primitive_eq_u32(size, 0) {
        return FindBytes::Found(if reverse { primitive_add_u32(offset, count) } else { offset });
    }
    let needle = at(data(pattern), start);
    var i = 0;
    loop {
        let pos = if reverse { primitive_sub_u32(last, i) } else { i };
        let index = primitive_add_u32(offset, pos);
        if compare(at(data(b), index), needle, size) is .Equal {
            return FindBytes::Found(index);
        }
        if primitive_eq_u32(i, last) { return FindBytes::NotFound; }
        i = primitive_add_u32(i, 1);
    }
}

// The source belongs to a different allocation, or to immutable text or
// stack storage. Only fetch the destination address after reserve succeeds.
fn replace_range(dest: u64, allocator: u64, offset: u32, count: u32, src: u64, size: u32) -> AppendBytes effects(allocate, foreign) {
    let b = get64(dest);
    if valid(b, offset, count) {} else { return AppendBytes::OutOfBounds; }
    let kept = primitive_sub_u32(length(b), count);
    let next = primitive_add_u32(kept, size);
    if primitive_lt_u32(next, kept) { return AppendBytes::LimitExceeded; }
    if reserve(dest, allocator, next, 0xffff_ffff) {} else { return AppendBytes::AllocationFailed; }
    let address = at(data(get64(dest)), offset);
    if primitive_eq_u32(count, size) {} else {
        move_bytes(at(address, size), at(address, count), primitive_sub_u32(kept, offset));
    }
    move_bytes(address, src, size);
    set_length(get64(dest), next);
    return AppendBytes::Complete;
}

fn append(dest: u64, allocator: u64, src: u64, size: u32) -> AppendBytes effects(allocate, foreign) {
    return replace_range(dest, allocator, length(get64(dest)), 0, src, size);
}

pub fn equal_byte_ranges['l, 'r](left: &'l ByteBuffer, left_offset: u32, right: &'r ByteBuffer, right_offset: u32, count: u32) -> ByteRangeComparison effects(foreign) {
    return edge(address(left), left_offset, count, address(right), right_offset, count, false);
}

pub fn starts_with_bytes['b, 'n](buffer: &'b ByteBuffer, offset: u32, count: u32, needle: &'n ByteBuffer, needle_offset: u32, needle_count: u32) -> ByteRangeComparison effects(foreign) {
    return edge(address(buffer), offset, count, address(needle), needle_offset, needle_count, false);
}

pub fn ends_with_bytes['b, 'n](buffer: &'b ByteBuffer, offset: u32, count: u32, needle: &'n ByteBuffer, needle_offset: u32, needle_count: u32) -> ByteRangeComparison effects(foreign) {
    return edge(address(buffer), offset, count, address(needle), needle_offset, needle_count, true);
}

pub fn find_byte['b](buffer: &'b ByteBuffer, offset: u32, count: u32, byte: u32) -> FindByte effects(foreign) {
    return search_byte(address(buffer), offset, count, byte, false);
}

pub fn find_last_byte['b](buffer: &'b ByteBuffer, offset: u32, count: u32, byte: u32) -> FindByte effects(foreign) {
    return search_byte(address(buffer), offset, count, byte, true);
}

pub fn find_bytes['b, 'n](buffer: &'b ByteBuffer, offset: u32, count: u32, needle: &'n ByteBuffer, needle_offset: u32, needle_count: u32) -> FindBytes effects(foreign) {
    return search(address(buffer), offset, count, address(needle), needle_offset, needle_count, false);
}

pub fn find_last_bytes['b, 'n](buffer: &'b ByteBuffer, offset: u32, count: u32, needle: &'n ByteBuffer, needle_offset: u32, needle_count: u32) -> FindBytes effects(foreign) {
    return search(address(buffer), offset, count, address(needle), needle_offset, needle_count, true);
}

pub fn append_bytes['d, 'a, 's](destination: &'d mut ByteBuffer, allocator: &'a Allocator, source: &'s ByteBuffer, offset: u32, count: u32) -> AppendBytes effects(allocate, foreign) {
    let b = address(source);
    if valid(b, offset, count) {} else { return AppendBytes::OutOfBounds; }
    return append(slot(move(destination)), allocation(allocator), at(data(b), offset), count);
}

pub fn replace_byte_range['d, 'a, 's](destination: &'d mut ByteBuffer, allocator: &'a Allocator, offset: u32, count: u32, source: &'s ByteBuffer, source_offset: u32, source_count: u32) -> AppendBytes effects(allocate, foreign) {
    let b = address(source);
    if valid(b, source_offset, source_count) {} else { return AppendBytes::OutOfBounds; }
    return replace_range(slot(move(destination)), allocation(allocator), offset, count, at(data(b), source_offset), source_count);
}

pub fn append_str['d, 'a](destination: &'d mut ByteBuffer, allocator: &'a Allocator, text: Str) -> AppendBytes effects(allocate, foreign) {
    let p = text_address(text);
    let size = get64(p);
    if primitive_lt_u64(0xffff_ffff, size) { return AppendBytes::LimitExceeded; }
    return append(slot(move(destination)), allocation(allocator), at(p, 8), low(size));
}

pub enum ByteOrder { Little, Big }
pub enum ReadUint { Value(u64), InvalidWidth, OutOfBounds }
pub enum AppendUint { Complete, InvalidWidth, LimitExceeded, AllocationFailed, ValueOutOfRange }

pub fn read_uint['b](buffer: &'b ByteBuffer, offset: u32, width: u32, order: ByteOrder) -> ReadUint effects(foreign) {
    if primitive_eq_u32(width, 0) { return ReadUint::InvalidWidth; }
    if primitive_lt_u32(8, width) { return ReadUint::InvalidWidth; }
    let b = address(buffer);
    if valid(b, offset, width) {} else { return ReadUint::OutOfBounds; }
    let src = at(data(b), offset);
    var value = 0u64;
    var i = 0;
    while primitive_lt_u32(i, width) {
        let index = if order is .Big { i } else { primitive_sub_u32(primitive_sub_u32(width, 1), i) };
        value = primitive_add_u64(primitive_mul_u64(value, 256), wide(get8(at(src, index))));
        i = primitive_add_u32(i, 1);
    }
    return ReadUint::Value(value);
}

pub fn append_uint['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, value: u64, width: u32, order: ByteOrder) -> AppendUint effects(allocate, foreign) {
    if primitive_eq_u32(width, 0) { return AppendUint::InvalidWidth; }
    if primitive_lt_u32(8, width) { return AppendUint::InvalidWidth; }
    let bytes = unsafe { raw_stack(8) };
    var rest = value;
    var i = 0;
    while primitive_lt_u32(i, width) {
        let index = if order is .Big { primitive_sub_u32(primitive_sub_u32(width, 1), i) } else { i };
        put8(at(bytes, index), low(rest));
        rest = primitive_div_u64(rest, 256);
        i = primitive_add_u32(i, 1);
    }
    if primitive_eq_u64(rest, 0) {} else { return AppendUint::ValueOutOfRange; }
    let result = append(slot(move(buffer)), allocation(allocator), bytes, width);
    if result is .Complete { return AppendUint::Complete; }
    if result is .LimitExceeded { return AppendUint::LimitExceeded; }
    return AppendUint::AllocationFailed;
}

pub fn byte_capacity['b](buffer: &'b ByteBuffer) -> u32 effects(foreign) {
    return capacity(address(buffer));
}

pub fn truncate_bytes['b](buffer: &'b mut ByteBuffer, length: u32) -> unit effects(foreign) {
    let b = get64(slot(move(buffer)));
    if primitive_lt_u32(length, length(b)) { set_length(b, length); }
    return unit;
}

pub fn shrink_bytes['b](buffer: &'b mut ByteBuffer) -> bool effects(allocate, foreign, release) {
    let dest = slot(move(buffer));
    let b = get64(dest);
    let size = length(b);
    if primitive_eq_u32(size, 0) {
        release(b);
        put64(dest, 0);
        return true;
    }
    if primitive_eq_u32(size, capacity(b)) { return true; }
    return resize(dest, b, size);
}

pub fn resize_bytes['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, length: u32, fill: u8) -> AppendBytes effects(allocate, foreign) {
    let dest = slot(move(buffer));
    let old = length(get64(dest));
    if primitive_lt_u32(old, length) {
        if reserve(dest, allocation(allocator), length, 0xffff_ffff) {} else { return AppendBytes::AllocationFailed; }
        fill_bytes(at(data(get64(dest)), old), low(primitive_pack_scalar[u8](fill)), primitive_sub_u32(length, old));
    }
    set_length(get64(dest), length);
    return AppendBytes::Complete;
}

pub fn insert_byte['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, offset: u32, value: u8) -> AppendBytes effects(allocate, foreign) {
    let byte = unsafe { raw_stack(1) };
    put8(byte, low(primitive_pack_scalar[u8](value)));
    return replace_range(slot(move(buffer)), allocation(allocator), offset, 0, byte, 1);
}

pub fn delete_byte_range['b](buffer: &'b mut ByteBuffer, offset: u32, count: u32) -> bool effects(foreign) {
    let b = get64(slot(move(buffer)));
    if valid(b, offset, count) {} else { return false; }
    let dest = at(data(b), offset);
    let size = primitive_sub_u32(length(b), count);
    move_bytes(dest, at(dest, count), primitive_sub_u32(size, offset));
    set_length(b, size);
    return true;
}

pub fn reverse_byte_range['b](buffer: &'b mut ByteBuffer, offset: u32, count: u32) -> bool effects(foreign) {
    let b = get64(slot(move(buffer)));
    if valid(b, offset, count) {} else { return false; }
    let start = at(data(b), offset);
    var i = 0;
    while primitive_lt_u32(i, primitive_div_u32(count, 2)) {
        let l = at(start, i);
        let r = at(start, primitive_sub_u32(primitive_sub_u32(count, 1), i));
        let tmp = get8(l);
        put8(l, get8(r));
        put8(r, tmp);
        i = primitive_add_u32(i, 1);
    }
    return true;
}

pub fn fill_byte_range['b](buffer: &'b mut ByteBuffer, offset: u32, count: u32, value: u8) -> bool effects(foreign) {
    let b = get64(slot(move(buffer)));
    if valid(b, offset, count) {} else { return false; }
    fill_bytes(at(data(b), offset), low(primitive_pack_scalar[u8](value)), count);
    return true;
}

pub fn copy_byte_range['b](buffer: &'b mut ByteBuffer, destination: u32, source: u32, count: u32) -> bool effects(foreign) {
    let b = get64(slot(move(buffer)));
    if valid(b, source, count) {} else { return false; }
    if valid(b, destination, count) {} else { return false; }
    move_bytes(at(data(b), destination), at(data(b), source), count);
    return true;
}

pub fn split_bytes_off['b, 'a, 't](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, offset: u32, tail: &'t mut ByteBuffer) -> AppendBytes effects(allocate, foreign) {
    let b = get64(slot(move(buffer)));
    if primitive_lt_u32(length(b), offset) { return AppendBytes::OutOfBounds; }
    let result = append(slot(move(tail)), allocation(allocator), at(data(b), offset), primitive_sub_u32(length(b), offset));
    if result is .Complete { set_length(b, offset); }
    return result;
}

pub fn trim_bytes['b](buffer: &'b mut ByteBuffer, offset: u32, count: u32) -> bool effects(foreign) {
    let b = get64(slot(move(buffer)));
    if valid(b, offset, count) {} else { return false; }
    move_bytes(data(b), at(data(b), offset), count);
    set_length(b, count);
    return true;
}

pub enum ByteOrdering {
    Less, Equal, Greater
}

pub fn compare_bytes['l, 'r](left: &'l ByteBuffer, right: &'r ByteBuffer) -> ByteOrdering effects(foreign) {
    let a = address(left);
    let b = address(right);
    let size = if primitive_lt_u32(length(a), length(b)) { length(a) } else { length(b) };
    let order = compare(data(a), data(b), size);
    if order is .Equal {
        if primitive_lt_u32(length(a), length(b)) { return ByteOrdering::Less; }
        if primitive_lt_u32(length(b), length(a)) { return ByteOrdering::Greater; }
    }
    return order;
}

pub enum ReadF32 {
    Value(f32), OutOfBounds
}

pub fn read_f32['b](buffer: &'b ByteBuffer, offset: u32, order: ByteOrder) -> ReadF32 effects(foreign) {
    match read_uint(buffer, offset, 4, order) {
        .Value(bits) {
            return ReadF32::Value(primitive_unpack_scalar[f32](bits));
        }
        .InvalidWidth {
            return ReadF32::OutOfBounds;
        }
        .OutOfBounds {
            return ReadF32::OutOfBounds;
        }
    }
}

pub fn append_f32['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, value: f32, order: ByteOrder) -> AppendUint effects(allocate, foreign) {
    return append_uint(move(buffer), allocator, primitive_pack_scalar[f32](value), 4, order);
}

pub enum ReadF64 {
    Value(f64), OutOfBounds
}

pub fn read_f64['b](buffer: &'b ByteBuffer, offset: u32, order: ByteOrder) -> ReadF64 effects(foreign) {
    match read_uint(buffer, offset, 8, order) {
        .Value(bits) {
            return ReadF64::Value(primitive_unpack_scalar[f64](bits));
        }
        .InvalidWidth {
            return ReadF64::OutOfBounds;
        }
        .OutOfBounds {
            return ReadF64::OutOfBounds;
        }
    }
}

pub fn append_f64['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, value: f64, order: ByteOrder) -> AppendUint effects(allocate, foreign) {
    return append_uint(move(buffer), allocator, primitive_pack_scalar[f64](value), 8, order);
}

extern "builtin" fn raw_fill_view['r](view: &'r mut [u8], value: u8) -> unit effects(foreign);
extern "builtin" fn raw_copy_view['d, 's](destination: &'d mut [u8], source: &'s mut [u8]) -> bool effects(foreign);

pub fn fill_byte_view['r](view: &'r mut [u8], value: u8) -> unit effects(foreign) {
    return unsafe { raw_fill_view(move(view), value) };
}

pub fn copy_byte_view['d, 's](destination: &'d mut [u8], source: &'s mut [u8]) -> bool effects(foreign) {
    return unsafe { raw_copy_view(move(destination), move(source)) };
}
