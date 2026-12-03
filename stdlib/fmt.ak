pub enum ParseU64 { Value(u64), OutOfBounds, InvalidBase, InvalidDigit, Overflow }
pub enum AppendU64 { Complete, InvalidBase, LimitExceeded, AllocationFailed }

extern "c" fn ak_std_parse_u64['b, 'o](buffer: &'b ByteBuffer, offset: u32, count: u32, base: u32, value: &'o mut u64) -> u32 effects(foreign);
extern "c" fn ak_std_append_u64['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, value: u64, base: u32) -> u32 effects(allocate, foreign);

pub fn parse_u64['b](buffer: &'b ByteBuffer, offset: u32, count: u32, base: u32) -> ParseU64 effects(foreign) {
    var value: u64 = 0u64;
    var status: u32 = 0u32;
    region 'out {
        status = ak_std_parse_u64['b, 'out](copy(buffer), copy(offset), copy(count), copy(base), borrow_mut['out](value));
    }
    if primitive_eq_u32(copy(status), 0u32) {
        return ParseU64::Value(copy(value));
    } else {}
    if primitive_eq_u32(copy(status), 1u32) {
        return ParseU64::OutOfBounds;
    } else {}
    if primitive_eq_u32(copy(status), 2u32) {
        return ParseU64::InvalidBase;
    } else {}
    if primitive_eq_u32(copy(status), 3u32) {
        return ParseU64::InvalidDigit;
    } else {
        return ParseU64::Overflow;
    }
}

pub fn append_u64['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, value: u64, base: u32) -> AppendU64 effects(allocate, foreign) {
    let status: u32 = ak_std_append_u64['b, 'a](move(buffer), copy(allocator), copy(value), copy(base));
    if primitive_eq_u32(copy(status), 0u32) {
        return AppendU64::Complete;
    } else {}
    if primitive_eq_u32(copy(status), 1u32) {
        return AppendU64::InvalidBase;
    } else {}
    if primitive_eq_u32(copy(status), 2u32) {
        return AppendU64::LimitExceeded;
    } else {
        return AppendU64::AllocationFailed;
    }
}
