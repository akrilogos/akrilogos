pub enum ParseU64 { Value(u64), OutOfBounds, InvalidBase, InvalidDigit, Overflow }
pub enum AppendU64 { Complete, InvalidBase, LimitExceeded, AllocationFailed }

extern "c" fn ak_std_parse_u64['b, 'o](buffer: &'b ByteBuffer, offset: u32, count: u32, base: u32, value: &'o mut u64) -> u32 effects(foreign);
extern "c" fn ak_std_append_u64['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, value: u64, base: u32) -> u32 effects(allocate, foreign);

pub fn parse_u64['b](buffer: &'b ByteBuffer, offset: u32, count: u32, base: u32) -> ParseU64 effects(foreign) {
    var value = 0u64;
    let status = unsafe { ak_std_parse_u64(buffer, offset, count, base, borrow_mut(value)) };
    if primitive_eq_u32(status, 0) {
        return ParseU64::Value(value);
    }
    if primitive_eq_u32(status, 1) {
        return ParseU64::OutOfBounds;
    }
    if primitive_eq_u32(status, 2) {
        return ParseU64::InvalidBase;
    }
    if primitive_eq_u32(status, 3) {
        return ParseU64::InvalidDigit;
    } else {
        return ParseU64::Overflow;
    }
}

pub fn append_u64['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, value: u64, base: u32) -> AppendU64 effects(allocate, foreign) {
    let status = unsafe { ak_std_append_u64(move(buffer), allocator, value, base) };
    if primitive_eq_u32(status, 0) {
        return AppendU64::Complete;
    }
    if primitive_eq_u32(status, 1) {
        return AppendU64::InvalidBase;
    }
    if primitive_eq_u32(status, 2) {
        return AppendU64::LimitExceeded;
    } else {
        return AppendU64::AllocationFailed;
    }
}

pub enum ParseU8 {
    Value(u8), OutOfBounds, InvalidBase, InvalidDigit, Overflow
}

pub fn parse_u8['b](buffer: &'b ByteBuffer, offset: u32, count: u32, base: u32) -> ParseU8 effects(foreign) {
    match parse_u64(buffer, offset, count, base) {
        .Value(value) {
            if primitive_lt_u64(255u64, value) {
                return ParseU8::Overflow;
            }
            return ParseU8::Value(primitive_unpack_scalar[u8](value));
        }
        .OutOfBounds {
            return ParseU8::OutOfBounds;
        }
        .InvalidBase {
            return ParseU8::InvalidBase;
        }
        .InvalidDigit {
            return ParseU8::InvalidDigit;
        }
        .Overflow {
            return ParseU8::Overflow;
        }
    }
}

pub fn append_u8['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, value: u8, base: u32) -> AppendU64 effects(allocate, foreign) {
    return append_u64(move(buffer), allocator, primitive_pack_scalar[u8](value), base);
}

pub enum ParseU16 {
    Value(u16), OutOfBounds, InvalidBase, InvalidDigit, Overflow
}

pub fn parse_u16['b](buffer: &'b ByteBuffer, offset: u32, count: u32, base: u32) -> ParseU16 effects(foreign) {
    match parse_u64(buffer, offset, count, base) {
        .Value(value) {
            if primitive_lt_u64(65535u64, value) {
                return ParseU16::Overflow;
            }
            return ParseU16::Value(primitive_unpack_scalar[u16](value));
        }
        .OutOfBounds {
            return ParseU16::OutOfBounds;
        }
        .InvalidBase {
            return ParseU16::InvalidBase;
        }
        .InvalidDigit {
            return ParseU16::InvalidDigit;
        }
        .Overflow {
            return ParseU16::Overflow;
        }
    }
}

pub fn append_u16['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, value: u16, base: u32) -> AppendU64 effects(allocate, foreign) {
    return append_u64(move(buffer), allocator, primitive_pack_scalar[u16](value), base);
}

pub enum ParseU32 {
    Value(u32), OutOfBounds, InvalidBase, InvalidDigit, Overflow
}

pub fn parse_u32['b](buffer: &'b ByteBuffer, offset: u32, count: u32, base: u32) -> ParseU32 effects(foreign) {
    match parse_u64(buffer, offset, count, base) {
        .Value(value) {
            if primitive_lt_u64(4294967295u64, value) {
                return ParseU32::Overflow;
            }
            return ParseU32::Value(primitive_unpack_scalar[u32](value));
        }
        .OutOfBounds {
            return ParseU32::OutOfBounds;
        }
        .InvalidBase {
            return ParseU32::InvalidBase;
        }
        .InvalidDigit {
            return ParseU32::InvalidDigit;
        }
        .Overflow {
            return ParseU32::Overflow;
        }
    }
}

pub fn append_u32['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, value: u32, base: u32) -> AppendU64 effects(allocate, foreign) {
    return append_u64(move(buffer), allocator, primitive_pack_scalar[u32](value), base);
}

pub enum ParseUsize {
    Value(usize), OutOfBounds, InvalidBase, InvalidDigit, Overflow
}

pub fn parse_usize['b](buffer: &'b ByteBuffer, offset: u32, count: u32, base: u32) -> ParseUsize effects(foreign) {
    match parse_u64(buffer, offset, count, base) {
        .Value(value) {
            return ParseUsize::Value(primitive_unpack_scalar[usize](value));
        }
        .OutOfBounds {
            return ParseUsize::OutOfBounds;
        }
        .InvalidBase {
            return ParseUsize::InvalidBase;
        }
        .InvalidDigit {
            return ParseUsize::InvalidDigit;
        }
        .Overflow {
            return ParseUsize::Overflow;
        }
    }
}

pub fn append_usize['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, value: usize, base: u32) -> AppendU64 effects(allocate, foreign) {
    return append_u64(move(buffer), allocator, primitive_pack_scalar[usize](value), base);
}

pub enum FormatResult {
    Complete, InvalidOption, LimitExceeded, AllocationFailed, InvalidEscape
}

fn format_result(status: u32) -> FormatResult {
    if primitive_eq_u32(status, 0) {
        return FormatResult::Complete;
    }
    if primitive_eq_u32(status, 1) {
        return FormatResult::InvalidOption;
    }
    if primitive_eq_u32(status, 2) {
        return FormatResult::LimitExceeded;
    }
    if primitive_eq_u32(status, 3) {
        return FormatResult::AllocationFailed;
    }
    return FormatResult::InvalidEscape;
}

pub enum FloatMode {
    General, Fixed, Scientific
}

pub enum Alignment {
    Left, Right, Center
}

fn alignment_code(alignment: Alignment) -> u32 {
    match alignment {
        .Left {
            return 0;
        }
        .Right {
            return 1;
        }
        .Center {
            return 2;
        }
    }
}

fn float_mode_code(mode: FloatMode) -> u32 {
    match mode {
        .General {
            return 0;
        }
        .Fixed {
            return 1;
        }
        .Scientific {
            return 2;
        }
    }
}

pub enum ParseF32 {
    Value(f32), OutOfBounds, InvalidValue, OutOfRange, AllocationFailed
}

extern "c" fn ak_std_parse_f32['b, 'o](buffer: &'b ByteBuffer, offset: u32, count: u32, value: &'o mut u64) -> u32 effects(allocate, foreign);
pub fn parse_f32['b](buffer: &'b ByteBuffer, offset: u32, count: u32) -> ParseF32 effects(allocate, foreign) {
    var value = 0u64;
    let status = unsafe { ak_std_parse_f32(buffer, offset, count, borrow_mut(value)) };
    if primitive_eq_u32(status, 0) {
        return ParseF32::Value(primitive_unpack_scalar[f32](value));
    }
    if primitive_eq_u32(status, 1) {
        return ParseF32::OutOfBounds;
    }
    if primitive_eq_u32(status, 2) {
        return ParseF32::InvalidValue;
    }
    if primitive_eq_u32(status, 3) {
        return ParseF32::OutOfRange;
    }
    return ParseF32::AllocationFailed;
}

extern "c" fn ak_std_append_f32['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, value: f32, mode: u32, precision: u32) -> u32 effects(allocate, foreign);
pub fn append_f32['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, value: f32, mode: FloatMode, precision: u32) -> FormatResult effects(allocate, foreign) {
    return format_result(unsafe { ak_std_append_f32(move(buffer), allocator, value, float_mode_code(mode), precision) });
}

pub enum ParseF64 {
    Value(f64), OutOfBounds, InvalidValue, OutOfRange, AllocationFailed
}

extern "c" fn ak_std_parse_f64['b, 'o](buffer: &'b ByteBuffer, offset: u32, count: u32, value: &'o mut u64) -> u32 effects(allocate, foreign);
pub fn parse_f64['b](buffer: &'b ByteBuffer, offset: u32, count: u32) -> ParseF64 effects(allocate, foreign) {
    var value = 0u64;
    let status = unsafe { ak_std_parse_f64(buffer, offset, count, borrow_mut(value)) };
    if primitive_eq_u32(status, 0) {
        return ParseF64::Value(primitive_unpack_scalar[f64](value));
    }
    if primitive_eq_u32(status, 1) {
        return ParseF64::OutOfBounds;
    }
    if primitive_eq_u32(status, 2) {
        return ParseF64::InvalidValue;
    }
    if primitive_eq_u32(status, 3) {
        return ParseF64::OutOfRange;
    }
    return ParseF64::AllocationFailed;
}

extern "c" fn ak_std_append_f64['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, value: f64, mode: u32, precision: u32) -> u32 effects(allocate, foreign);
pub fn append_f64['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, value: f64, mode: FloatMode, precision: u32) -> FormatResult effects(allocate, foreign) {
    return format_result(unsafe { ak_std_append_f64(move(buffer), allocator, value, float_mode_code(mode), precision) });
}

pub enum ParseBool {
    Value(bool), OutOfBounds, InvalidValue
}

extern "c" fn ak_std_parse_bool['b, 'o](buffer: &'b ByteBuffer, offset: u32, count: u32, value: &'o mut u32) -> u32 effects(foreign);
pub fn parse_bool['b](buffer: &'b ByteBuffer, offset: u32, count: u32) -> ParseBool effects(foreign) {
    var value = 0u32;
    let status = unsafe { ak_std_parse_bool(buffer, offset, count, borrow_mut(value)) };
    if primitive_eq_u32(status, 0) {
        return ParseBool::Value(primitive_eq_u32(value, 1));
    }
    if primitive_eq_u32(status, 1) {
        return ParseBool::OutOfBounds;
    }
    return ParseBool::InvalidValue;
}

extern "c" fn ak_std_append_bool['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, value: u32) -> u32 effects(allocate, foreign);
pub fn append_bool['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, value: bool) -> FormatResult effects(allocate, foreign) {
    return format_result(unsafe { ak_std_append_bool(move(buffer), allocator, if value { 1u32 } else { 0u32 }) });
}

extern "c" fn ak_std_append_u64_field['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, value: u64, base: u32, prefix: u32, width: u32, alignment: u32, fill: u32) -> u32 effects(allocate, foreign);
pub fn append_u64_field['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, value: u64, base: u32, prefix: bool, width: u32, alignment: Alignment, fill: u8) -> FormatResult effects(allocate, foreign) {
    return format_result(unsafe { ak_std_append_u64_field(move(buffer), allocator, value, base, if prefix { 1u32 } else { 0u32 }, width, alignment_code(alignment), primitive_unpack_scalar[u32](primitive_pack_scalar[u8](fill))) });
}

extern "c" fn ak_std_append_field['b, 'a, 's](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, source: &'s ByteBuffer, offset: u32, count: u32, width: u32, alignment: u32, fill: u32) -> u32 effects(allocate, foreign);
pub fn append_field['b, 'a, 's](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, source: &'s ByteBuffer, offset: u32, count: u32, width: u32, alignment: Alignment, fill: u8) -> FormatResult effects(allocate, foreign) {
    return format_result(unsafe { ak_std_append_field(move(buffer), allocator, source, offset, count, width, alignment_code(alignment), primitive_unpack_scalar[u32](primitive_pack_scalar[u8](fill))) });
}

extern "c" fn ak_std_append_escaped['b, 'a, 's](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, source: &'s ByteBuffer, offset: u32, count: u32) -> u32 effects(allocate, foreign);
pub fn append_escaped['b, 'a, 's](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, source: &'s ByteBuffer, offset: u32, count: u32) -> FormatResult effects(allocate, foreign) {
    return format_result(unsafe { ak_std_append_escaped(move(buffer), allocator, source, offset, count) });
}

extern "c" fn ak_std_append_unescaped['b, 'a, 's](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, source: &'s ByteBuffer, offset: u32, count: u32) -> u32 effects(allocate, foreign);
pub fn append_unescaped['b, 'a, 's](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, source: &'s ByteBuffer, offset: u32, count: u32) -> FormatResult effects(allocate, foreign) {
    return format_result(unsafe { ak_std_append_unescaped(move(buffer), allocator, source, offset, count) });
}
