use std::bytes::ByteRangeComparison;
pub enum CryptoResult {
    Complete, OutOfBounds, LimitExceeded, AllocationFailed, BackendError
}

extern "c" fn ak_std_crypto_sha256['d, 'a, 's](destination: &'d mut ByteBuffer, allocator: &'a Allocator, source: &'s ByteBuffer, offset: u32, count: u32) -> u32 effects(allocate, foreign);
extern "c" fn ak_std_crypto_sha512['d, 'a, 's](destination: &'d mut ByteBuffer, allocator: &'a Allocator, source: &'s ByteBuffer, offset: u32, count: u32) -> u32 effects(allocate, foreign);
extern "c" fn ak_std_crypto_hmac_sha256['d, 'a, 's, 'k](destination: &'d mut ByteBuffer, allocator: &'a Allocator, source: &'s ByteBuffer, offset: u32, count: u32, key: &'k ByteBuffer, key_offset: u32, key_count: u32) -> u32 effects(allocate, foreign);
extern "c" fn ak_std_crypto_append_random['d, 'a](destination: &'d mut ByteBuffer, allocator: &'a Allocator, count: u32) -> u32 effects(allocate, block, foreign, io, nondeterministic);
extern "c" fn ak_std_crypto_timing_safe_equal['l, 'r](left: &'l ByteBuffer, left_offset: u32, right: &'r ByteBuffer, right_offset: u32, count: u32) -> u32 effects(foreign);
fn crypto_result(status: u32) -> CryptoResult {
    if primitive_eq_u32(status, 0u32) {
        return CryptoResult::Complete;
    }
    if primitive_eq_u32(status, 1u32) {
        return CryptoResult::OutOfBounds;
    }
    if primitive_eq_u32(status, 2u32) {
        return CryptoResult::LimitExceeded;
    }
    if primitive_eq_u32(status, 3u32) {
        return CryptoResult::AllocationFailed;
    } else {
        return CryptoResult::BackendError;
    }
}

pub fn sha256['d, 'a, 's](destination: &'d mut ByteBuffer, allocator: &'a Allocator, source: &'s ByteBuffer, offset: u32, count: u32) -> CryptoResult effects(allocate, foreign) {
    return crypto_result(unsafe { ak_std_crypto_sha256['d, 'a, 's](move(destination), allocator, source, offset, count) });
}

pub fn sha512['d, 'a, 's](destination: &'d mut ByteBuffer, allocator: &'a Allocator, source: &'s ByteBuffer, offset: u32, count: u32) -> CryptoResult effects(allocate, foreign) {
    return crypto_result(unsafe { ak_std_crypto_sha512['d, 'a, 's](move(destination), allocator, source, offset, count) });
}

pub fn hmac_sha256['d, 'a, 's, 'k](destination: &'d mut ByteBuffer, allocator: &'a Allocator, source: &'s ByteBuffer, offset: u32, count: u32, key: &'k ByteBuffer, key_offset: u32, key_count: u32) -> CryptoResult effects(allocate, foreign) {
    return crypto_result(unsafe { ak_std_crypto_hmac_sha256['d, 'a, 's, 'k](move(destination), allocator, source, offset, count, key, key_offset, key_count) });
}

pub fn append_random['d, 'a](destination: &'d mut ByteBuffer, allocator: &'a Allocator, count: u32) -> CryptoResult effects(allocate, block, foreign, io, nondeterministic) {
    return crypto_result(unsafe { ak_std_crypto_append_random['d, 'a](move(destination), allocator, count) });
}

pub fn timing_safe_equal['l, 'r](left: &'l ByteBuffer, left_offset: u32, right: &'r ByteBuffer, right_offset: u32, count: u32) -> ByteRangeComparison effects(foreign) {
    let status = unsafe { ak_std_crypto_timing_safe_equal['l, 'r](left, left_offset, right, right_offset, count) };
    if primitive_eq_u32(status, 0u32) {
        return ByteRangeComparison::Equal;
    }
    if primitive_eq_u32(status, 1u32) {
        return ByteRangeComparison::NotEqual;
    } else {
        return ByteRangeComparison::OutOfBounds;
    }
}
