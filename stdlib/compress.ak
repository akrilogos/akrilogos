pub enum Format { Zlib, Deflate, Gzip }
pub enum Result { Complete, InvalidRange, InvalidData, LimitExceeded, AllocationFailed }

extern "c" fn ak_std_compress['d, 'a, 's](destination: &'d mut ByteBuffer, allocator: &'a Allocator, source: &'s ByteBuffer, offset: u32, count: u32, format: u32) -> u32 effects(allocate, foreign);
extern "c" fn ak_std_decompress['d, 'a, 's](destination: &'d mut ByteBuffer, allocator: &'a Allocator, source: &'s ByteBuffer, offset: u32, count: u32, format: u32, limit: u32) -> u32 effects(allocate, foreign);

fn result(status: u32) -> Result {
    if primitive_eq_u32(status, 0u32) { return Result::Complete; }
    if primitive_eq_u32(status, 1u32) { return Result::InvalidRange; }
    if primitive_eq_u32(status, 2u32) { return Result::InvalidData; }
    if primitive_eq_u32(status, 3u32) { return Result::LimitExceeded; } else { return Result::AllocationFailed; }
}

fn format_code(format: Format) -> u32 {
    match format {
        .Zlib { return 0u32; }
        .Deflate { return 1u32; }
        .Gzip { return 2u32; }
    }
}

pub fn compress['d, 'a, 's](destination: &'d mut ByteBuffer, allocator: &'a Allocator, source: &'s ByteBuffer, offset: u32, count: u32, format: Format) -> Result effects(allocate, foreign) {
    return result(unsafe { ak_std_compress['d, 'a, 's](move(destination), allocator, source, offset, count, format_code(format)) });
}

pub fn decompress['d, 'a, 's](destination: &'d mut ByteBuffer, allocator: &'a Allocator, source: &'s ByteBuffer, offset: u32, count: u32, format: Format, limit: u32) -> Result effects(allocate, foreign) {
    return result(unsafe { ak_std_decompress['d, 'a, 's](move(destination), allocator, source, offset, count, format_code(format), limit) });
}
