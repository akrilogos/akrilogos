pub enum ValidateUtf8 { Valid, InvalidUtf8(u32), OutOfBounds }
pub enum CountUtf8 { Count(u32), InvalidUtf8(u32), OutOfBounds }
pub enum NextUtf8 { Codepoint(u32), End, InvalidUtf8(u32), OutOfBounds }
pub enum AppendUtf8 { Complete, InvalidCodepoint, LimitExceeded, AllocationFailed }

extern "c" fn ak_std_count_utf8['b, 'o](buffer: &'b ByteBuffer, offset: u32, count: u32, output: &'o mut u32) -> u32 effects(foreign);
extern "c" fn ak_std_next_utf8['b, 'c, 'o](buffer: &'b ByteBuffer, cursor: &'c mut u32, end: u32, output: &'o mut u32) -> u32 effects(foreign);
extern "c" fn ak_std_append_utf8['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, codepoint: u32) -> u32 effects(allocate, foreign);

pub fn utf8_count['b](buffer: &'b ByteBuffer, offset: u32, count: u32) -> CountUtf8 effects(foreign) {
    var output = 0u32;
    var status = 0u32;
    region 'out {
        status = unsafe { ak_std_count_utf8['b, 'out](buffer, offset, count, borrow_mut['out](output)) };
    }
    if primitive_eq_u32(status, 0u32) {
        return CountUtf8::Count(output);
    }
    if primitive_eq_u32(status, 1u32) {
        return CountUtf8::OutOfBounds;
    } else {
        return CountUtf8::InvalidUtf8(output);
    }
}

pub fn utf8_validate['b](buffer: &'b ByteBuffer, offset: u32, count: u32) -> ValidateUtf8 effects(foreign) {
    match utf8_count['b](buffer, offset, count) {
        .Count(value) { return ValidateUtf8::Valid; }
        .OutOfBounds { return ValidateUtf8::OutOfBounds; }
        .InvalidUtf8(index) { return ValidateUtf8::InvalidUtf8(index); }
    }
}

pub fn utf8_next['b, 'c](buffer: &'b ByteBuffer, cursor: &'c mut u32, end: u32) -> NextUtf8 effects(foreign) {
    var output = 0u32;
    var status = 0u32;
    region 'out {
        status = unsafe { ak_std_next_utf8['b, 'c, 'out](buffer, move(cursor), end, borrow_mut['out](output)) };
    }
    if primitive_eq_u32(status, 0u32) {
        return NextUtf8::Codepoint(output);
    }
    if primitive_eq_u32(status, 1u32) {
        return NextUtf8::End;
    }
    if primitive_eq_u32(status, 2u32) {
        return NextUtf8::InvalidUtf8(output);
    } else {
        return NextUtf8::OutOfBounds;
    }
}

pub fn append_utf8['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, codepoint: u32) -> AppendUtf8 effects(allocate, foreign) {
    let status = unsafe { ak_std_append_utf8['b, 'a](move(buffer), allocator, codepoint) };
    if primitive_eq_u32(status, 0u32) {
        return AppendUtf8::Complete;
    }
    if primitive_eq_u32(status, 1u32) {
        return AppendUtf8::InvalidCodepoint;
    }
    if primitive_eq_u32(status, 2u32) {
        return AppendUtf8::LimitExceeded;
    } else {
        return AppendUtf8::AllocationFailed;
    }
}
