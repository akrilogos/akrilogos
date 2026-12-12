// Addresses are confined to the bundled implementation modules. Callers
// establish the allocation, initialized range and lifetime of each access.
pub extern "builtin" fn raw_stack(size: u32) -> u64;
extern "builtin" fn raw_addr_text(text: Str) -> u64;
extern "builtin" fn raw_load8(p: u64) -> u8;
extern "builtin" fn raw_load16(p: u64) -> u16;
extern "builtin" fn raw_load32(p: u64) -> u32;
extern "builtin" fn raw_load64(p: u64) -> u64;
extern "builtin" fn raw_store8(p: u64, value: u8) -> unit;
extern "builtin" fn raw_store16(p: u64, value: u16) -> unit;
extern "builtin" fn raw_store32(p: u64, value: u32) -> unit;
extern "builtin" fn raw_store64(p: u64, value: u64) -> unit;
extern "builtin" fn raw_move(dst: u64, src: u64, count: u32) -> unit;
extern "builtin" fn raw_fill(dst: u64, byte: u8, count: u32) -> unit;

pub fn wide(value: u32) -> u64 {
    return primitive_pack_scalar[u32](value);
}

pub fn low(value: u64) -> u32 {
    return primitive_unpack_scalar[u32](value);
}

pub fn at(p: u64, offset: u32) -> u64 {
    return primitive_add_u64(p, wide(offset));
}

pub fn text_address(text: Str) -> u64 {
    return unsafe { raw_addr_text(text) };
}

pub fn get8(p: u64) -> u32 {
    return low(primitive_pack_scalar[u8](unsafe { raw_load8(p) }));
}

pub fn get16(p: u64) -> u32 {
    return low(primitive_pack_scalar[u16](unsafe { raw_load16(p) }));
}

pub fn get32(p: u64) -> u32 {
    return unsafe { raw_load32(p) };
}

pub fn get64(p: u64) -> u64 {
    return unsafe { raw_load64(p) };
}

pub fn put8(p: u64, value: u32) -> unit {
    return unsafe { raw_store8(p, primitive_unpack_scalar[u8](wide(value))) };
}

pub fn put16(p: u64, value: u32) -> unit {
    return unsafe { raw_store16(p, primitive_unpack_scalar[u16](wide(value))) };
}

pub fn put32(p: u64, value: u32) -> unit {
    return unsafe { raw_store32(p, value) };
}

pub fn put64(p: u64, value: u64) -> unit {
    return unsafe { raw_store64(p, value) };
}

pub fn move_bytes(dst: u64, src: u64, count: u32) -> unit {
    return unsafe { raw_move(dst, src, count) };
}

pub fn fill_bytes(dst: u64, byte: u32, count: u32) -> unit {
    return unsafe { raw_fill(dst, primitive_unpack_scalar[u8](wide(byte)), count) };
}

// Native operations return a nonnegative value or a negated Linux errno.
pub fn failure(code: u32) -> u64 {
    return primitive_sub_u64(0u64, wide(code));
}

pub fn failed(result: u64) -> bool {
    return primitive_lt_u64(0xffff_ffff_ffff_f000u64, result);
}

pub fn error_number(result: u64) -> u32 {
    return low(primitive_sub_u64(0u64, result));
}
