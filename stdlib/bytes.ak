extern "c" fn ak_std_system_allocator() -> own Allocator effects(foreign);
extern "c" fn ak_std_release_allocator(allocator: own Allocator) -> unit effects(foreign);
extern "c" fn ak_std_empty_byte_buffer() -> own ByteBuffer effects(foreign);
extern "c" fn ak_std_release_byte_buffer(buffer: own ByteBuffer) -> unit effects(foreign, release);
extern "c" fn ak_std_byte_len['r](buffer: &'r ByteBuffer) -> u32 effects(foreign);
extern "c" fn ak_std_byte_at['r](buffer: &'r ByteBuffer, offset: u32) -> u32 effects(foreign);
extern "c" fn ak_std_append_byte['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, byte: u32) -> u32 effects(allocate, foreign);
pub fn system_allocator() -> own Allocator effects(foreign) {
    return ak_std_system_allocator();
}

pub fn release_allocator(allocator: own Allocator) -> unit effects(foreign) {
    ak_std_release_allocator(move(allocator));
    return unit;
}

pub fn empty_byte_buffer() -> own ByteBuffer effects(foreign) {
    return ak_std_empty_byte_buffer();
}

pub fn release_byte_buffer(buffer: own ByteBuffer) -> unit effects(foreign, release) {
    ak_std_release_byte_buffer(move(buffer));
    return unit;
}

pub fn byte_len['r](buffer: &'r ByteBuffer) -> u32 effects(foreign) {
    return ak_std_byte_len['r](copy(buffer));
}

pub fn byte_at['r](buffer: &'r ByteBuffer, offset: u32) -> u32 effects(foreign) {
    return ak_std_byte_at['r](copy(buffer), copy(offset));
}

pub fn append_byte['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, byte: u32) -> bool effects(allocate, foreign) {
    return primitive_eq_u32(ak_std_append_byte['b, 'a](move(buffer), copy(allocator), copy(byte)), 0u32);
}
