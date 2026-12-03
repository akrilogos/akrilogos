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
    return ak_std_system_allocator();
}

pub fn release_allocator(allocator: own Allocator) -> unit effects(foreign) {
    ak_std_release_allocator(move(allocator));
    return unit;
}

pub fn empty_byte_buffer() -> own ByteBuffer effects(foreign) {
    return ak_std_empty_byte_buffer();
}

pub fn release_byte_buffer(buffer: own ByteBuffer) -> unit effects(foreign, release) {
    ak_std_release_byte_buffer(move(buffer));
    return unit;
}

pub fn byte_len['r](buffer: &'r ByteBuffer) -> u32 effects(foreign) {
    return ak_std_byte_len['r](copy(buffer));
}

pub fn byte_at['r](buffer: &'r ByteBuffer, offset: u32) -> u32 effects(foreign) {
    return ak_std_byte_at['r](copy(buffer), copy(offset));
}

pub fn append_byte['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, byte: u32) -> bool effects(allocate, foreign) {
    return primitive_eq_u32(ak_std_append_byte['b, 'a](move(buffer), copy(allocator), copy(byte)), 0u32);
}

pub fn reserve_bytes['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, capacity: u32) -> bool effects(allocate, foreign) {
    return primitive_eq_u32(ak_std_reserve_bytes['b, 'a](move(buffer), copy(allocator), copy(capacity)), 0u32);
}

pub fn clear_bytes['b](buffer: &'b mut ByteBuffer) -> unit effects(foreign) {
    ak_std_clear_bytes['b](move(buffer));
    return unit;
}

pub fn get_byte['r](buffer: &'r ByteBuffer, offset: u32) -> ByteAt effects(foreign) {
    let result: u32 = byte_at['r](copy(buffer), copy(offset));
    if primitive_eq_u32(copy(result), 256u32) {
        return ByteAt::OutOfBounds;
    } else {
        return ByteAt::Byte(copy(result));
    }
}

pub enum ByteRangeComparison { Equal, NotEqual, OutOfBounds }

pub enum FindByte { Found(u32), NotFound, OutOfBounds, InvalidByte }

pub enum FindBytes { Found(u32), NotFound, OutOfBounds }

pub enum AppendBytes { Complete, OutOfBounds, LimitExceeded, AllocationFailed }

extern "c" fn ak_std_equal_byte_ranges['l, 'r](left: &'l ByteBuffer, left_offset: u32, right: &'r ByteBuffer, right_offset: u32, count: u32) -> u32 effects(foreign);
extern "c" fn ak_std_find_byte['b, 'o](buffer: &'b ByteBuffer, offset: u32, count: u32, byte: u32, found_offset: &'o mut u32) -> u32 effects(foreign);
extern "c" fn ak_std_find_bytes['b, 'n, 'o](buffer: &'b ByteBuffer, offset: u32, count: u32, needle: &'n ByteBuffer, needle_offset: u32, needle_count: u32, found_offset: &'o mut u32) -> u32 effects(foreign);
extern "c" fn ak_std_append_bytes['d, 'a, 's](destination: &'d mut ByteBuffer, allocator: &'a Allocator, source: &'s ByteBuffer, offset: u32, count: u32) -> u32 effects(allocate, foreign);
extern "c" fn ak_std_append_str['d, 'a](destination: &'d mut ByteBuffer, allocator: &'a Allocator, text: Str) -> u32 effects(allocate, foreign);

pub fn equal_byte_ranges['l, 'r](left: &'l ByteBuffer, left_offset: u32, right: &'r ByteBuffer, right_offset: u32, count: u32) -> ByteRangeComparison effects(foreign) {
    let status: u32 = ak_std_equal_byte_ranges['l, 'r](copy(left), copy(left_offset), copy(right), copy(right_offset), copy(count));
    if primitive_eq_u32(copy(status), 0u32) {
        return ByteRangeComparison::Equal;
    } else {}
    if primitive_eq_u32(copy(status), 1u32) {
        return ByteRangeComparison::NotEqual;
    } else {
        return ByteRangeComparison::OutOfBounds;
    }
}

pub fn find_byte['b](buffer: &'b ByteBuffer, offset: u32, count: u32, byte: u32) -> FindByte effects(foreign) {
    var found_offset: u32 = 0u32;
    var status: u32 = 0u32;
    region 'out {
        status = ak_std_find_byte['b, 'out](copy(buffer), copy(offset), copy(count), copy(byte), borrow_mut['out](found_offset));
    }
    if primitive_eq_u32(copy(status), 0u32) {
        return FindByte::Found(copy(found_offset));
    } else {}
    if primitive_eq_u32(copy(status), 1u32) {
        return FindByte::NotFound;
    } else {}
    if primitive_eq_u32(copy(status), 2u32) {
        return FindByte::OutOfBounds;
    } else {
        return FindByte::InvalidByte;
    }
}

pub fn find_bytes['b, 'n](buffer: &'b ByteBuffer, offset: u32, count: u32, needle: &'n ByteBuffer, needle_offset: u32, needle_count: u32) -> FindBytes effects(foreign) {
    var found_offset: u32 = 0u32;
    var status: u32 = 0u32;
    region 'out {
        status = ak_std_find_bytes['b, 'n, 'out](copy(buffer), copy(offset), copy(count), copy(needle), copy(needle_offset), copy(needle_count), borrow_mut['out](found_offset));
    }
    if primitive_eq_u32(copy(status), 0u32) {
        return FindBytes::Found(copy(found_offset));
    } else {}
    if primitive_eq_u32(copy(status), 1u32) {
        return FindBytes::NotFound;
    } else {
        return FindBytes::OutOfBounds;
    }
}

fn append_result(status: u32) -> AppendBytes {
    if primitive_eq_u32(copy(status), 0u32) {
        return AppendBytes::Complete;
    } else {}
    if primitive_eq_u32(copy(status), 1u32) {
        return AppendBytes::OutOfBounds;
    } else {}
    if primitive_eq_u32(copy(status), 2u32) {
        return AppendBytes::LimitExceeded;
    } else {
        return AppendBytes::AllocationFailed;
    }
}

pub fn append_bytes['d, 'a, 's](destination: &'d mut ByteBuffer, allocator: &'a Allocator, source: &'s ByteBuffer, offset: u32, count: u32) -> AppendBytes effects(allocate, foreign) {
    return append_result(ak_std_append_bytes['d, 'a, 's](move(destination), copy(allocator), copy(source), copy(offset), copy(count)));
}

pub fn append_str['d, 'a](destination: &'d mut ByteBuffer, allocator: &'a Allocator, text: Str) -> AppendBytes effects(allocate, foreign) {
    return append_result(ak_std_append_str['d, 'a](move(destination), copy(allocator), copy(text)));
}

pub enum ByteOrder { Little, Big }
pub enum ReadUint { Value(u64), InvalidWidth, OutOfBounds }
pub enum AppendUint { Complete, InvalidWidth, LimitExceeded, AllocationFailed, ValueOutOfRange }

extern "c" fn ak_std_read_uint['b, 'o](buffer: &'b ByteBuffer, offset: u32, width: u32, big_endian: u32, value: &'o mut u64) -> u32 effects(foreign);
extern "c" fn ak_std_append_uint['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, value: u64, width: u32, big_endian: u32) -> u32 effects(allocate, foreign);

fn big_endian(order: ByteOrder) -> u32 {
    match copy(order) {
        ByteOrder::Little { return 0u32; }
        ByteOrder::Big { return 1u32; }
    }
}

pub fn read_uint['b](buffer: &'b ByteBuffer, offset: u32, width: u32, order: ByteOrder) -> ReadUint effects(foreign) {
    var value: u64 = 0u64;
    var status: u32 = 0u32;
    region 'out {
        status = ak_std_read_uint['b, 'out](copy(buffer), copy(offset), copy(width), big_endian(copy(order)), borrow_mut['out](value));
    }
    if primitive_eq_u32(copy(status), 0u32) {
        return ReadUint::Value(copy(value));
    } else {}
    if primitive_eq_u32(copy(status), 1u32) {
        return ReadUint::InvalidWidth;
    } else {
        return ReadUint::OutOfBounds;
    }
}

pub fn append_uint['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, value: u64, width: u32, order: ByteOrder) -> AppendUint effects(allocate, foreign) {
    let status: u32 = ak_std_append_uint['b, 'a](move(buffer), copy(allocator), copy(value), copy(width), big_endian(copy(order)));
    if primitive_eq_u32(copy(status), 0u32) {
        return AppendUint::Complete;
    } else {}
    if primitive_eq_u32(copy(status), 1u32) {
        return AppendUint::InvalidWidth;
    } else {}
    if primitive_eq_u32(copy(status), 2u32) {
        return AppendUint::LimitExceeded;
    } else {}
    if primitive_eq_u32(copy(status), 3u32) {
        return AppendUint::AllocationFailed;
    } else {
        return AppendUint::ValueOutOfRange;
    }
}
