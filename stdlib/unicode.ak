pub enum ValidateUtf8 { Valid, InvalidUtf8(u32), OutOfBounds }
pub enum CountUtf8 { Count(u32), InvalidUtf8(u32), OutOfBounds }
pub enum NextUtf8 { Codepoint(u32), End, InvalidUtf8(u32), OutOfBounds }
pub enum AppendUtf8 { Complete, InvalidCodepoint, LimitExceeded, AllocationFailed }

extern "c" fn ak_std_count_utf8['b, 'o](buffer: &'b ByteBuffer, offset: u32, count: u32, output: &'o mut u32) -> u32 effects(foreign);
extern "c" fn ak_std_next_utf8['b, 'c, 'o](buffer: &'b ByteBuffer, cursor: &'c mut u32, end: u32, output: &'o mut u32) -> u32 effects(foreign);
extern "c" fn ak_std_append_utf8['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, codepoint: u32) -> u32 effects(allocate, foreign);

pub fn utf8_count['b](buffer: &'b ByteBuffer, offset: u32, count: u32) -> CountUtf8 effects(foreign) {
    var output: u32 = 0u32;
    var status: u32 = 0u32;
    region 'out {
        status = ak_std_count_utf8['b, 'out](copy(buffer), copy(offset), copy(count), borrow_mut['out](output));
    }
    if primitive_eq_u32(copy(status), 0u32) {
        return CountUtf8::Count(copy(output));
    } else {}
    if primitive_eq_u32(copy(status), 1u32) {
        return CountUtf8::OutOfBounds;
    } else {
        return CountUtf8::InvalidUtf8(copy(output));
    }
}

pub fn utf8_validate['b](buffer: &'b ByteBuffer, offset: u32, count: u32) -> ValidateUtf8 effects(foreign) {
    match utf8_count['b](copy(buffer), copy(offset), copy(count)) {
        CountUtf8::Count(value) { return ValidateUtf8::Valid; }
        CountUtf8::OutOfBounds { return ValidateUtf8::OutOfBounds; }
        CountUtf8::InvalidUtf8(index) { return ValidateUtf8::InvalidUtf8(copy(index)); }
    }
}

pub fn utf8_next['b, 'c](buffer: &'b ByteBuffer, cursor: &'c mut u32, end: u32) -> NextUtf8 effects(foreign) {
    var output: u32 = 0u32;
    var status: u32 = 0u32;
    region 'out {
        status = ak_std_next_utf8['b, 'c, 'out](copy(buffer), move(cursor), copy(end), borrow_mut['out](output));
    }
    if primitive_eq_u32(copy(status), 0u32) {
        return NextUtf8::Codepoint(copy(output));
    } else {}
    if primitive_eq_u32(copy(status), 1u32) {
        return NextUtf8::End;
    } else {}
    if primitive_eq_u32(copy(status), 2u32) {
        return NextUtf8::InvalidUtf8(copy(output));
    } else {
        return NextUtf8::OutOfBounds;
    }
}

pub fn append_utf8['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, codepoint: u32) -> AppendUtf8 effects(allocate, foreign) {
    let status: u32 = ak_std_append_utf8['b, 'a](move(buffer), copy(allocator), copy(codepoint));
    if primitive_eq_u32(copy(status), 0u32) {
        return AppendUtf8::Complete;
    } else {}
    if primitive_eq_u32(copy(status), 1u32) {
        return AppendUtf8::InvalidCodepoint;
    } else {}
    if primitive_eq_u32(copy(status), 2u32) {
        return AppendUtf8::LimitExceeded;
    } else {
        return AppendUtf8::AllocationFailed;
    }
}
