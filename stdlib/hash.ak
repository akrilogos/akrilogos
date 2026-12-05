pub enum Hash32 {
    Value(u32), OutOfBounds
}

pub enum Hash64 {
    Value(u64), OutOfBounds
}

extern "c" fn ak_std_hash_crc32['b, 'o](buffer: &'b ByteBuffer, offset: u32, count: u32, output: &'o mut u32) -> u32 effects(foreign);
extern "c" fn ak_std_hash_adler32['b, 'o](buffer: &'b ByteBuffer, offset: u32, count: u32, output: &'o mut u32) -> u32 effects(foreign);
extern "c" fn ak_std_hash_fnv1a_64['b, 'o](buffer: &'b ByteBuffer, offset: u32, count: u32, output: &'o mut u64) -> u32 effects(foreign);
fn hash32_result(status: u32, value: u32) -> Hash32 {
    if primitive_eq_u32(status, 0) {
        return Hash32::Value(value);
    } else {
        return Hash32::OutOfBounds;
    }
}

pub fn crc32['b](buffer: &'b ByteBuffer, offset: u32, count: u32) -> Hash32 effects(foreign) {
    var value = 0u32;
    var status = 0u32;
    region 'out {
        status = unsafe { ak_std_hash_crc32(buffer, offset, count, borrow_mut['out](value)) };
    }
    return hash32_result(status, value);
}

pub fn adler32['b](buffer: &'b ByteBuffer, offset: u32, count: u32) -> Hash32 effects(foreign) {
    var value = 0u32;
    var status = 0u32;
    region 'out {
        status = unsafe { ak_std_hash_adler32(buffer, offset, count, borrow_mut['out](value)) };
    }
    return hash32_result(status, value);
}

pub fn fnv1a_64['b](buffer: &'b ByteBuffer, offset: u32, count: u32) -> Hash64 effects(foreign) {
    var value = 0u64;
    var status = 0u32;
    region 'out {
        status = unsafe { ak_std_hash_fnv1a_64(buffer, offset, count, borrow_mut['out](value)) };
    }
    if primitive_eq_u32(status, 0) {
        return Hash64::Value(value);
    } else {
        return Hash64::OutOfBounds;
    }
}
