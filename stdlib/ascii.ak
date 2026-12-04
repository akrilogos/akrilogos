fn in_range(byte: u32, first: u32, last: u32) -> bool {
    if less_u32(byte, first) {
        return false;
    } else if less_u32(last, byte) {
        return false;
    } else {
        return true;
    }
}

pub fn is_ascii(byte: u32) -> bool {
    return less_u32(byte, 128u32);
}

pub fn is_ascii_control(byte: u32) -> bool {
    if less_u32(byte, 32u32) {
        return true;
    } else {
        return primitive_eq_u32(byte, 127u32);
    }
}

pub fn is_ascii_printable(byte: u32) -> bool {
    return in_range(byte, 32u32, 126u32);
}

pub fn is_ascii_graphical(byte: u32) -> bool {
    return in_range(byte, 33u32, 126u32);
}

pub fn is_ascii_punctuation(byte: u32) -> bool {
    if is_ascii_graphical(byte) {
        if is_ascii_alphanumeric(byte) {
            return false;
        } else {
            return true;
        }
    } else {
        return false;
    }
}

pub fn is_ascii_digit(byte: u32) -> bool {
    return in_range(byte, 48u32, 57u32);
}

pub fn is_ascii_uppercase(byte: u32) -> bool {
    return in_range(byte, 65u32, 90u32);
}

pub fn is_ascii_lowercase(byte: u32) -> bool {
    return in_range(byte, 97u32, 122u32);
}

pub fn is_ascii_alphabetic(byte: u32) -> bool {
    if is_ascii_uppercase(byte) {
        return true;
    } else {
        return is_ascii_lowercase(byte);
    }
}

pub fn is_ascii_alphanumeric(byte: u32) -> bool {
    if is_ascii_digit(byte) {
        return true;
    } else {
        return is_ascii_alphabetic(byte);
    }
}

pub fn is_ascii_hexdigit(byte: u32) -> bool {
    if is_ascii_digit(byte) {
        return true;
    }
    return in_range(to_ascii_lowercase(byte), 97u32, 102u32);
}

pub fn is_ascii_whitespace(byte: u32) -> bool {
    if primitive_eq_u32(byte, 32u32) {
        return true;
    } else {
        return in_range(byte, 9u32, 13u32);
    }
}

pub fn to_ascii_uppercase(byte: u32) -> u32 {
    if is_ascii_lowercase(byte) {
        return primitive_sub_u32(byte, 32u32);
    } else {
        return byte;
    }
}

pub fn to_ascii_lowercase(byte: u32) -> u32 {
    if is_ascii_uppercase(byte) {
        return add_wrapping_u32(byte, 32u32);
    } else {
        return byte;
    }
}
