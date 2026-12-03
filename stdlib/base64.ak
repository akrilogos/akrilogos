pub enum Base64Result { Complete, OutOfBounds, InvalidEncoding, LimitExceeded, AllocationFailed }

extern "c" fn ak_std_base64_encode['d, 'a, 's](destination: &'d mut ByteBuffer, allocator: &'a Allocator, source: &'s ByteBuffer, offset: u32, count: u32) -> u32 effects(allocate, foreign);
extern "c" fn ak_std_base64_decode['d, 'a, 's](destination: &'d mut ByteBuffer, allocator: &'a Allocator, source: &'s ByteBuffer, offset: u32, count: u32) -> u32 effects(allocate, foreign);

fn base64_result(status: u32) -> Base64Result {
    if primitive_eq_u32(copy(status), 0u32) {
        return Base64Result::Complete;
    } else {}
    if primitive_eq_u32(copy(status), 1u32) {
        return Base64Result::OutOfBounds;
    } else {}
    if primitive_eq_u32(copy(status), 2u32) {
        return Base64Result::InvalidEncoding;
    } else {}
    if primitive_eq_u32(copy(status), 3u32) {
        return Base64Result::LimitExceeded;
    } else {
        return Base64Result::AllocationFailed;
    }
}

pub fn encode['d, 'a, 's](destination: &'d mut ByteBuffer, allocator: &'a Allocator, source: &'s ByteBuffer, offset: u32, count: u32) -> Base64Result effects(allocate, foreign) {
    return base64_result(ak_std_base64_encode['d, 'a, 's](move(destination), copy(allocator), copy(source), copy(offset), copy(count)));
}

pub fn decode['d, 'a, 's](destination: &'d mut ByteBuffer, allocator: &'a Allocator, source: &'s ByteBuffer, offset: u32, count: u32) -> Base64Result effects(allocate, foreign) {
    return base64_result(ak_std_base64_decode['d, 'a, 's](move(destination), copy(allocator), copy(source), copy(offset), copy(count)));
}
