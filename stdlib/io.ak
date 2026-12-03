extern "c" fn ak_std_read_byte() -> u32 effects(block, foreign, io, nondeterministic);
extern "c" fn ak_std_write_byte(byte: u32) -> u32 effects(block, foreign, io, nondeterministic);
extern "c" fn ak_std_write_u64(value: u64) -> u32 effects(block, foreign, io, nondeterministic);
extern "c" fn ak_std_flush_stdout() -> u32 effects(block, foreign, io, nondeterministic);
pub fn read_byte() -> u32 effects(block, foreign, io, nondeterministic) {
    return ak_std_read_byte();
}

pub fn read_is_eof(result: u32) -> bool {
    return primitive_eq_u32(copy(result), 256u32);
}

pub fn read_is_error(result: u32) -> bool {
    return primitive_eq_u32(copy(result), 257u32);
}

pub fn write_byte(byte: u32) -> bool effects(block, foreign, io, nondeterministic) {
    return primitive_eq_u32(ak_std_write_byte(copy(byte)), 0u32);
}

pub fn write_u64(value: u64) -> bool effects(block, foreign, io, nondeterministic) {
    return primitive_eq_u32(ak_std_write_u64(copy(value)), 0u32);
}

pub fn flush_stdout() -> bool effects(block, foreign, io, nondeterministic) {
    return primitive_eq_u32(ak_std_flush_stdout(), 0u32);
}

extern "c" fn ak_std_read_stdin_to_end['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, limit: u32) -> u32 effects(allocate, block, foreign, io, nondeterministic);
extern "c" fn ak_std_write_u32(value: u32) -> u32 effects(block, foreign, io, nondeterministic);
pub fn read_stdin_to_end['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, limit: u32) -> u32 effects(allocate, block, foreign, io, nondeterministic) {
    return ak_std_read_stdin_to_end['b, 'a](move(buffer), copy(allocator), copy(limit));
}

pub fn write_u32(value: u32) -> bool effects(block, foreign, io, nondeterministic) {
    return primitive_eq_u32(ak_std_write_u32(copy(value)), 0u32);
}
