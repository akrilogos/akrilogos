pub enum ByteAt { Byte(u32), OutOfBounds }
pub enum ByteLoad { Byte(u8), OutOfBounds }

extern "c" fn ak_std_system_allocator() -> own Allocator effects(foreign);
extern "c" fn ak_std_release_allocator(allocator: own Allocator) -> unit effects(foreign);
extern "c" fn ak_std_empty_byte_buffer() -> own ByteBuffer effects(foreign);
extern "c" fn ak_std_release_byte_buffer(buffer: own ByteBuffer) -> unit effects(foreign, release);
extern "c" fn ak_std_byte_len['r](buffer: &'r ByteBuffer) -> u32 effects(foreign);
extern "c" fn ak_std_byte_at['r](buffer: &'r ByteBuffer, offset: u32) -> u32 effects(foreign);
extern "c" fn ak_std_append_byte['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, byte: u32) -> u32 effects(allocate, foreign);
extern "c" fn ak_std_reserve_bytes['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, capacity: u32) -> u32 effects(allocate, foreign);
extern "c" fn ak_std_clear_bytes['b](buffer: &'b mut ByteBuffer) -> unit effects(foreign);
pub fn system_allocator() -> own Allocator effects(foreign) {
    return unsafe { ak_std_system_allocator() };
}

pub fn release_allocator(allocator: own Allocator) -> unit effects(foreign) {
    unsafe { ak_std_release_allocator(move(allocator)) };
    return unit;
}

pub fn empty_byte_buffer() -> own ByteBuffer effects(foreign) {
    return unsafe { ak_std_empty_byte_buffer() };
}

pub fn release_byte_buffer(buffer: own ByteBuffer) -> unit effects(foreign, release) {
    unsafe { ak_std_release_byte_buffer(move(buffer)) };
    return unit;
}

pub fn byte_len['r](buffer: &'r ByteBuffer) -> u32 effects(foreign) {
    return unsafe { ak_std_byte_len(buffer) };
}

pub fn byte_at['r](buffer: &'r ByteBuffer, offset: u32) -> u32 effects(foreign) {
    return unsafe { ak_std_byte_at(buffer, offset) };
}

pub fn append_byte['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, byte: u32) -> bool effects(allocate, foreign) {
    return primitive_eq_u32(unsafe { ak_std_append_byte(move(buffer), allocator, byte) }, 0);
}

pub fn reserve_bytes['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, capacity: u32) -> bool effects(allocate, foreign) {
    return primitive_eq_u32(unsafe { ak_std_reserve_bytes(move(buffer), allocator, capacity) }, 0);
}

pub fn clear_bytes['b](buffer: &'b mut ByteBuffer) -> unit effects(foreign) {
    unsafe { ak_std_clear_bytes(move(buffer)) };
    return unit;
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

extern "c" fn ak_std_equal_byte_ranges['l, 'r](left: &'l ByteBuffer, left_offset: u32, right: &'r ByteBuffer, right_offset: u32, count: u32) -> u32 effects(foreign);
extern "c" fn ak_std_match_byte_edge['b, 'n](buffer: &'b ByteBuffer, offset: u32, count: u32, needle: &'n ByteBuffer, needle_offset: u32, needle_count: u32, suffix: u32) -> u32 effects(foreign);
extern "c" fn ak_std_find_byte['b, 'o](buffer: &'b ByteBuffer, offset: u32, count: u32, byte: u32, found_offset: &'o mut u32) -> u32 effects(foreign);
extern "c" fn ak_std_find_bytes['b, 'n, 'o](buffer: &'b ByteBuffer, offset: u32, count: u32, needle: &'n ByteBuffer, needle_offset: u32, needle_count: u32, found_offset: &'o mut u32) -> u32 effects(foreign);
extern "c" fn ak_std_find_last_byte['b, 'o](buffer: &'b ByteBuffer, offset: u32, count: u32, byte: u32, found_offset: &'o mut u32) -> u32 effects(foreign);
extern "c" fn ak_std_find_last_bytes['b, 'n, 'o](buffer: &'b ByteBuffer, offset: u32, count: u32, needle: &'n ByteBuffer, needle_offset: u32, needle_count: u32, found_offset: &'o mut u32) -> u32 effects(foreign);
extern "c" fn ak_std_append_bytes['d, 'a, 's](destination: &'d mut ByteBuffer, allocator: &'a Allocator, source: &'s ByteBuffer, offset: u32, count: u32) -> u32 effects(allocate, foreign);
extern "c" fn ak_std_replace_byte_range['d, 'a, 's](destination: &'d mut ByteBuffer, allocator: &'a Allocator, offset: u32, count: u32, source: &'s ByteBuffer, source_offset: u32, source_count: u32) -> u32 effects(allocate, foreign);
extern "c" fn ak_std_append_str['d, 'a](destination: &'d mut ByteBuffer, allocator: &'a Allocator, text: Str) -> u32 effects(allocate, foreign);

fn byte_range_comparison(status: u32) -> ByteRangeComparison {
    if primitive_eq_u32(status, 0) {
        return ByteRangeComparison::Equal;
    }
    if primitive_eq_u32(status, 1) {
        return ByteRangeComparison::NotEqual;
    } else {
        return ByteRangeComparison::OutOfBounds;
    }
}

pub fn equal_byte_ranges['l, 'r](left: &'l ByteBuffer, left_offset: u32, right: &'r ByteBuffer, right_offset: u32, count: u32) -> ByteRangeComparison effects(foreign) {
    return byte_range_comparison(unsafe { ak_std_equal_byte_ranges(left, left_offset, right, right_offset, count) });
}

pub fn starts_with_bytes['b, 'n](buffer: &'b ByteBuffer, offset: u32, count: u32, needle: &'n ByteBuffer, needle_offset: u32, needle_count: u32) -> ByteRangeComparison effects(foreign) {
    return byte_range_comparison(unsafe { ak_std_match_byte_edge(buffer, offset, count, needle, needle_offset, needle_count, 0) });
}

pub fn ends_with_bytes['b, 'n](buffer: &'b ByteBuffer, offset: u32, count: u32, needle: &'n ByteBuffer, needle_offset: u32, needle_count: u32) -> ByteRangeComparison effects(foreign) {
    return byte_range_comparison(unsafe { ak_std_match_byte_edge(buffer, offset, count, needle, needle_offset, needle_count, 1) });
}

pub fn find_byte['b](buffer: &'b ByteBuffer, offset: u32, count: u32, byte: u32) -> FindByte effects(foreign) {
    var found_offset = 0;
    let status = unsafe { ak_std_find_byte(buffer, offset, count, byte, borrow_mut(found_offset)) };
    return find_byte_result(status, found_offset);
}

pub fn find_last_byte['b](buffer: &'b ByteBuffer, offset: u32, count: u32, byte: u32) -> FindByte effects(foreign) {
    var found_offset = 0;
    let status = unsafe { ak_std_find_last_byte(buffer, offset, count, byte, borrow_mut(found_offset)) };
    return find_byte_result(status, found_offset);
}

fn find_byte_result(status: u32, found_offset: u32) -> FindByte {
    if primitive_eq_u32(status, 0) {
        return FindByte::Found(found_offset);
    }
    if primitive_eq_u32(status, 1) {
        return FindByte::NotFound;
    }
    if primitive_eq_u32(status, 2) {
        return FindByte::OutOfBounds;
    } else {
        return FindByte::InvalidByte;
    }
}

pub fn find_bytes['b, 'n](buffer: &'b ByteBuffer, offset: u32, count: u32, needle: &'n ByteBuffer, needle_offset: u32, needle_count: u32) -> FindBytes effects(foreign) {
    var found_offset = 0;
    let status = unsafe { ak_std_find_bytes(buffer, offset, count, needle, needle_offset, needle_count, borrow_mut(found_offset)) };
    return find_bytes_result(status, found_offset);
}

pub fn find_last_bytes['b, 'n](buffer: &'b ByteBuffer, offset: u32, count: u32, needle: &'n ByteBuffer, needle_offset: u32, needle_count: u32) -> FindBytes effects(foreign) {
    var found_offset = 0;
    let status = unsafe { ak_std_find_last_bytes(buffer, offset, count, needle, needle_offset, needle_count, borrow_mut(found_offset)) };
    return find_bytes_result(status, found_offset);
}

fn find_bytes_result(status: u32, found_offset: u32) -> FindBytes {
    if primitive_eq_u32(status, 0) {
        return FindBytes::Found(found_offset);
    }
    if primitive_eq_u32(status, 1) {
        return FindBytes::NotFound;
    } else {
        return FindBytes::OutOfBounds;
    }
}

fn append_result(status: u32) -> AppendBytes {
    if primitive_eq_u32(status, 0) {
        return AppendBytes::Complete;
    }
    if primitive_eq_u32(status, 1) {
        return AppendBytes::OutOfBounds;
    }
    if primitive_eq_u32(status, 2) {
        return AppendBytes::LimitExceeded;
    } else {
        return AppendBytes::AllocationFailed;
    }
}

pub fn append_bytes['d, 'a, 's](destination: &'d mut ByteBuffer, allocator: &'a Allocator, source: &'s ByteBuffer, offset: u32, count: u32) -> AppendBytes effects(allocate, foreign) {
    return append_result(unsafe { ak_std_append_bytes(move(destination), allocator, source, offset, count) });
}

pub fn replace_byte_range['d, 'a, 's](destination: &'d mut ByteBuffer, allocator: &'a Allocator, offset: u32, count: u32, source: &'s ByteBuffer, source_offset: u32, source_count: u32) -> AppendBytes effects(allocate, foreign) {
    return append_result(unsafe { ak_std_replace_byte_range(move(destination), allocator, offset, count, source, source_offset, source_count) });
}

pub fn append_str['d, 'a](destination: &'d mut ByteBuffer, allocator: &'a Allocator, text: Str) -> AppendBytes effects(allocate, foreign) {
    return append_result(unsafe { ak_std_append_str(move(destination), allocator, text) });
}

pub enum ByteOrder { Little, Big }
pub enum ReadUint { Value(u64), InvalidWidth, OutOfBounds }
pub enum AppendUint { Complete, InvalidWidth, LimitExceeded, AllocationFailed, ValueOutOfRange }

extern "c" fn ak_std_read_uint['b, 'o](buffer: &'b ByteBuffer, offset: u32, width: u32, big_endian: u32, value: &'o mut u64) -> u32 effects(foreign);
extern "c" fn ak_std_append_uint['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, value: u64, width: u32, big_endian: u32) -> u32 effects(allocate, foreign);

fn big_endian(order: ByteOrder) -> u32 {
    return if order is .Big { 1 } else { 0 };
}

pub fn read_uint['b](buffer: &'b ByteBuffer, offset: u32, width: u32, order: ByteOrder) -> ReadUint effects(foreign) {
    var value = 0u64;
    let status = unsafe { ak_std_read_uint(buffer, offset, width, big_endian(order), borrow_mut(value)) };
    if primitive_eq_u32(status, 0) {
        return ReadUint::Value(value);
    }
    if primitive_eq_u32(status, 1) {
        return ReadUint::InvalidWidth;
    } else {
        return ReadUint::OutOfBounds;
    }
}

pub fn append_uint['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, value: u64, width: u32, order: ByteOrder) -> AppendUint effects(allocate, foreign) {
    let status = unsafe { ak_std_append_uint(move(buffer), allocator, value, width, big_endian(order)) };
    if primitive_eq_u32(status, 0) {
        return AppendUint::Complete;
    }
    if primitive_eq_u32(status, 1) {
        return AppendUint::InvalidWidth;
    }
    if primitive_eq_u32(status, 2) {
        return AppendUint::LimitExceeded;
    }
    if primitive_eq_u32(status, 3) {
        return AppendUint::AllocationFailed;
    } else {
        return AppendUint::ValueOutOfRange;
    }
}

extern "c" fn ak_std_byte_capacity['b](buffer: &'b ByteBuffer) -> u32 effects(foreign);
pub fn byte_capacity['b](buffer: &'b ByteBuffer) -> u32 effects(foreign) {
    return unsafe { ak_std_byte_capacity(buffer) };
}

extern "c" fn ak_std_truncate_bytes['b](buffer: &'b mut ByteBuffer, length: u32) -> unit effects(foreign);
pub fn truncate_bytes['b](buffer: &'b mut ByteBuffer, length: u32) -> unit effects(foreign) {
    unsafe { ak_std_truncate_bytes(move(buffer), length) };
    return unit;
}

extern "c" fn ak_std_shrink_bytes['b](buffer: &'b mut ByteBuffer) -> u32 effects(allocate, foreign, release);
pub fn shrink_bytes['b](buffer: &'b mut ByteBuffer) -> bool effects(allocate, foreign, release) {
    return primitive_eq_u32(unsafe { ak_std_shrink_bytes(move(buffer)) }, 0);
}

extern "c" fn ak_std_resize_bytes['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, length: u32, fill: u32) -> u32 effects(allocate, foreign);
pub fn resize_bytes['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, length: u32, fill: u8) -> AppendBytes effects(allocate, foreign) {
    return append_result(unsafe { ak_std_resize_bytes(move(buffer), allocator, length, primitive_unpack_scalar[u32](primitive_pack_scalar[u8](fill))) });
}

extern "c" fn ak_std_insert_byte['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, offset: u32, value: u32) -> u32 effects(allocate, foreign);
pub fn insert_byte['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, offset: u32, value: u8) -> AppendBytes effects(allocate, foreign) {
    return append_result(unsafe { ak_std_insert_byte(move(buffer), allocator, offset, primitive_unpack_scalar[u32](primitive_pack_scalar[u8](value))) });
}

extern "c" fn ak_std_delete_byte_range['b](buffer: &'b mut ByteBuffer, offset: u32, count: u32) -> u32 effects(foreign);
pub fn delete_byte_range['b](buffer: &'b mut ByteBuffer, offset: u32, count: u32) -> bool effects(foreign) {
    return primitive_eq_u32(unsafe { ak_std_delete_byte_range(move(buffer), offset, count) }, 0);
}

extern "c" fn ak_std_reverse_byte_range['b](buffer: &'b mut ByteBuffer, offset: u32, count: u32) -> u32 effects(foreign);
pub fn reverse_byte_range['b](buffer: &'b mut ByteBuffer, offset: u32, count: u32) -> bool effects(foreign) {
    return primitive_eq_u32(unsafe { ak_std_reverse_byte_range(move(buffer), offset, count) }, 0);
}

extern "c" fn ak_std_fill_byte_range['b](buffer: &'b mut ByteBuffer, offset: u32, count: u32, value: u32) -> u32 effects(foreign);
pub fn fill_byte_range['b](buffer: &'b mut ByteBuffer, offset: u32, count: u32, value: u8) -> bool effects(foreign) {
    return primitive_eq_u32(unsafe { ak_std_fill_byte_range(move(buffer), offset, count, primitive_unpack_scalar[u32](primitive_pack_scalar[u8](value))) }, 0);
}

extern "c" fn ak_std_copy_byte_range['b](buffer: &'b mut ByteBuffer, destination: u32, source: u32, count: u32) -> u32 effects(foreign);
pub fn copy_byte_range['b](buffer: &'b mut ByteBuffer, destination: u32, source: u32, count: u32) -> bool effects(foreign) {
    return primitive_eq_u32(unsafe { ak_std_copy_byte_range(move(buffer), destination, source, count) }, 0);
}

extern "c" fn ak_std_split_bytes_off['b, 'a, 't](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, offset: u32, tail: &'t mut ByteBuffer) -> u32 effects(allocate, foreign);
pub fn split_bytes_off['b, 'a, 't](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, offset: u32, tail: &'t mut ByteBuffer) -> AppendBytes effects(allocate, foreign) {
    return append_result(unsafe { ak_std_split_bytes_off(move(buffer), allocator, offset, move(tail)) });
}

extern "c" fn ak_std_trim_bytes['b](buffer: &'b mut ByteBuffer, offset: u32, count: u32) -> u32 effects(foreign);
pub fn trim_bytes['b](buffer: &'b mut ByteBuffer, offset: u32, count: u32) -> bool effects(foreign) {
    return primitive_eq_u32(unsafe { ak_std_trim_bytes(move(buffer), offset, count) }, 0);
}

pub enum ByteOrdering {
    Less, Equal, Greater
}

extern "c" fn ak_std_compare_bytes['l, 'r](left: &'l ByteBuffer, right: &'r ByteBuffer) -> u32 effects(foreign);
pub fn compare_bytes['l, 'r](left: &'l ByteBuffer, right: &'r ByteBuffer) -> ByteOrdering effects(foreign) {
    let status = unsafe { ak_std_compare_bytes(left, right) };
    if primitive_eq_u32(status, 0) {
        return ByteOrdering::Less;
    }
    if primitive_eq_u32(status, 1) {
        return ByteOrdering::Equal;
    }
    return ByteOrdering::Greater;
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

extern "c" fn ak_std_fill_byte_view['r](view: &'r mut [u8], value: u32) -> unit effects(foreign);
pub fn fill_byte_view['r](view: &'r mut [u8], value: u8) -> unit effects(foreign) {
    let byte = primitive_unpack_scalar[u32](primitive_pack_scalar[u8](value));
    unsafe { ak_std_fill_byte_view(move(view), byte) };
    return unit;
}

extern "c" fn ak_std_copy_byte_view['d, 's](destination: &'d mut [u8], source: &'s mut [u8]) -> u32 effects(foreign);
pub fn copy_byte_view['d, 's](destination: &'d mut [u8], source: &'s mut [u8]) -> bool effects(foreign) {
    return primitive_eq_u32(unsafe { ak_std_copy_byte_view(move(destination), move(source)) }, 0);
}
