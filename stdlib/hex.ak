pub enum HexCase {
    Lower, Upper
}

pub enum HexResult {
    Complete, OutOfBounds, InvalidEncoding, LimitExceeded, AllocationFailed
}

extern "c" fn ak_std_hex_encode['d, 'a, 's](destination: &'d mut ByteBuffer, allocator: &'a Allocator, source: &'s ByteBuffer, offset: u32, count: u32, uppercase: u32) -> u32 effects(allocate, foreign);
extern "c" fn ak_std_hex_decode['d, 'a, 's](destination: &'d mut ByteBuffer, allocator: &'a Allocator, source: &'s ByteBuffer, offset: u32, count: u32) -> u32 effects(allocate, foreign);
fn uppercase(case: HexCase) -> u32 {
    match case {
        .Lower {
            return 0;
        }
        .Upper {
            return 1;
        }
    }
}

fn hex_result(status: u32) -> HexResult {
    if primitive_eq_u32(status, 0) {
        return HexResult::Complete;
    }
    if primitive_eq_u32(status, 1) {
        return HexResult::OutOfBounds;
    }
    if primitive_eq_u32(status, 2) {
        return HexResult::InvalidEncoding;
    }
    if primitive_eq_u32(status, 3) {
        return HexResult::LimitExceeded;
    } else {
        return HexResult::AllocationFailed;
    }
}

pub fn encode['d, 'a, 's](destination: &'d mut ByteBuffer, allocator: &'a Allocator, source: &'s ByteBuffer, offset: u32, count: u32, case: HexCase) -> HexResult effects(allocate, foreign) {
    return hex_result(unsafe { ak_std_hex_encode(move(destination), allocator, source, offset, count, uppercase(case)) });
}

pub fn decode['d, 'a, 's](destination: &'d mut ByteBuffer, allocator: &'a Allocator, source: &'s ByteBuffer, offset: u32, count: u32) -> HexResult effects(allocate, foreign) {
    return hex_result(unsafe { ak_std_hex_decode(move(destination), allocator, source, offset, count) });
}
