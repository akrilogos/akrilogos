pub enum ParseU64 { Value(u64), OutOfBounds, InvalidBase, InvalidDigit, Overflow }
pub enum AppendU64 { Complete, InvalidBase, LimitExceeded, AllocationFailed }

extern "c" fn ak_std_parse_u64['b, 'o](buffer: &'b ByteBuffer, offset: u32, count: u32, base: u32, value: &'o mut u64) -> u32 effects(foreign);
extern "c" fn ak_std_append_u64['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, value: u64, base: u32) -> u32 effects(allocate, foreign);

pub fn parse_u64['b](buffer: &'b ByteBuffer, offset: u32, count: u32, base: u32) -> ParseU64 effects(foreign) {
    var value = 0u64;
    var status = 0u32;
    region 'out {
        status = unsafe { ak_std_parse_u64['b, 'out](buffer, offset, count, base, borrow_mut['out](value)) };
    }
    if primitive_eq_u32(status, 0u32) {
        return ParseU64::Value(value);
    }
    if primitive_eq_u32(status, 1u32) {
        return ParseU64::OutOfBounds;
    }
    if primitive_eq_u32(status, 2u32) {
        return ParseU64::InvalidBase;
    }
    if primitive_eq_u32(status, 3u32) {
        return ParseU64::InvalidDigit;
    } else {
        return ParseU64::Overflow;
    }
}

pub fn append_u64['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, value: u64, base: u32) -> AppendU64 effects(allocate, foreign) {
    let status = unsafe { ak_std_append_u64['b, 'a](move(buffer), allocator, value, base) };
    if primitive_eq_u32(status, 0u32) {
        return AppendU64::Complete;
    }
    if primitive_eq_u32(status, 1u32) {
        return AppendU64::InvalidBase;
    }
    if primitive_eq_u32(status, 2u32) {
        return AppendU64::LimitExceeded;
    } else {
        return AppendU64::AllocationFailed;
    }
}
