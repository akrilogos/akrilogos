fn in_range(byte: u32, first: u32, last: u32) -> bool {
    return !less_u32(byte, first) and !less_u32(last, byte);
}

pub fn is_ascii(byte: u32) -> bool {
    return less_u32(byte, 128);
}

pub fn is_ascii_control(byte: u32) -> bool {
    return less_u32(byte, 32) or primitive_eq_u32(byte, 127);
}

pub fn is_ascii_printable(byte: u32) -> bool {
    return in_range(byte, 32, 126);
}

pub fn is_ascii_graphical(byte: u32) -> bool {
    return in_range(byte, 33, 126);
}

pub fn is_ascii_punctuation(byte: u32) -> bool {
    return is_ascii_graphical(byte) and !is_ascii_alphanumeric(byte);
}

pub fn is_ascii_digit(byte: u32) -> bool {
    return in_range(byte, 48, 57);
}

pub fn is_ascii_uppercase(byte: u32) -> bool {
    return in_range(byte, 65, 90);
}

pub fn is_ascii_lowercase(byte: u32) -> bool {
    return in_range(byte, 97, 122);
}

pub fn is_ascii_alphabetic(byte: u32) -> bool {
    return is_ascii_uppercase(byte) or is_ascii_lowercase(byte);
}

pub fn is_ascii_alphanumeric(byte: u32) -> bool {
    return is_ascii_digit(byte) or is_ascii_alphabetic(byte);
}

pub fn is_ascii_hexdigit(byte: u32) -> bool {
    return is_ascii_digit(byte) or in_range(to_ascii_lowercase(byte), 97, 102);
}

pub fn is_ascii_whitespace(byte: u32) -> bool {
    return primitive_eq_u32(byte, 32) or in_range(byte, 9, 13);
}

pub fn to_ascii_uppercase(byte: u32) -> u32 {
    return if is_ascii_lowercase(byte) { primitive_sub_u32(byte, 32) } else { byte };
}

pub fn to_ascii_lowercase(byte: u32) -> u32 {
    return if is_ascii_uppercase(byte) { add_wrapping_u32(byte, 32) } else { byte };
}
