pub enum ByteAt { Byte(u32), OutOfBounds }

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

pub enum AppendBytes { Complete, OutOfBounds, LimitExceeded, AllocationFailed }

extern "c" fn ak_std_equal_byte_ranges['l, 'r](left: &'l ByteBuffer, left_offset: u32, right: &'r ByteBuffer, right_offset: u32, count: u32) -> u32 effects(foreign);
extern "c" fn ak_std_find_byte['b, 'o](buffer: &'b ByteBuffer, offset: u32, count: u32, byte: u32, found_offset: &'o mut u32) -> u32 effects(foreign);
extern "c" fn ak_std_append_bytes['d, 'a, 's](destination: &'d mut ByteBuffer, allocator: &'a Allocator, source: &'s ByteBuffer, offset: u32, count: u32) -> u32 effects(allocate, foreign);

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

pub fn append_bytes['d, 'a, 's](destination: &'d mut ByteBuffer, allocator: &'a Allocator, source: &'s ByteBuffer, offset: u32, count: u32) -> AppendBytes effects(allocate, foreign) {
    let status: u32 = ak_std_append_bytes['d, 'a, 's](move(destination), copy(allocator), copy(source), copy(offset), copy(count));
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
