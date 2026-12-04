pub enum Base64Result { Complete, OutOfBounds, InvalidEncoding, LimitExceeded, AllocationFailed }

extern "c" fn ak_std_base64_encode['d, 'a, 's](destination: &'d mut ByteBuffer, allocator: &'a Allocator, source: &'s ByteBuffer, offset: u32, count: u32) -> u32 effects(allocate, foreign);
extern "c" fn ak_std_base64_decode['d, 'a, 's](destination: &'d mut ByteBuffer, allocator: &'a Allocator, source: &'s ByteBuffer, offset: u32, count: u32) -> u32 effects(allocate, foreign);

fn base64_result(status: u32) -> Base64Result {
    if primitive_eq_u32(status, 0u32) {
        return Base64Result::Complete;
    }
    if primitive_eq_u32(status, 1u32) {
        return Base64Result::OutOfBounds;
    }
    if primitive_eq_u32(status, 2u32) {
        return Base64Result::InvalidEncoding;
    }
    if primitive_eq_u32(status, 3u32) {
        return Base64Result::LimitExceeded;
    } else {
        return Base64Result::AllocationFailed;
    }
}

pub fn encode['d, 'a, 's](destination: &'d mut ByteBuffer, allocator: &'a Allocator, source: &'s ByteBuffer, offset: u32, count: u32) -> Base64Result effects(allocate, foreign) {
    return base64_result(unsafe { ak_std_base64_encode['d, 'a, 's](move(destination), allocator, source, offset, count) });
}

pub fn decode['d, 'a, 's](destination: &'d mut ByteBuffer, allocator: &'a Allocator, source: &'s ByteBuffer, offset: u32, count: u32) -> Base64Result effects(allocate, foreign) {
    return base64_result(unsafe { ak_std_base64_decode['d, 'a, 's](move(destination), allocator, source, offset, count) });
}
