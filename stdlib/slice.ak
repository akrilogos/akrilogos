pub fn slice_is_empty[T](items: &[T]) -> bool {
    return slice_len(items) == 0;
}

fn chunk_count(length: u32, size: u32) -> u32 {
    if size == 0 or length == 0 {
        return 0;
    }
    // Include the final partial chunk without overflowing at u32::MAX.
    return 1 + primitive_div_u32(length - 1, size);
}

pub fn slice_chunk_count[T](items: &[T], size: u32) -> u32 {
    return chunk_count(slice_len(items), size);
}
// Legacy integer descriptors carry metadata only.
pub struct SliceU32 {
    data: u32,
    offset: u32,
    length: u32,
}

pub fn slice_u32(data: u32, offset: u32, length: u32) -> SliceU32 {
    return SliceU32 { data: data, offset: offset, length: length };
}

pub fn slice_u32_len(s: SliceU32) -> u32 {
    return s.length;
}

pub fn slice_u32_is_empty(s: SliceU32) -> bool {
    return s.length == 0;
}

pub fn slice_u32_split_at(s: SliceU32, at: u32) -> SliceU32 {
    if s.length < at {
        return slice_u32(s.data, s.offset, 0);
    }
    return slice_u32(s.data, s.offset, at);
}

pub fn slice_u32_chunks(s: SliceU32, size: u32) -> u32 {
    return chunk_count(s.length, size);
}
