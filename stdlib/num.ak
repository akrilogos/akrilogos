pub fn eq_u8(left: u8, right: u8) -> bool {
    return primitive_eq_u8(left, right);
}

pub fn lt_u8(left: u8, right: u8) -> bool {
    return primitive_lt_u8(left, right);
}

pub fn min_u8(left: u8, right: u8) -> u8 {
    if lt_u8(left, right) {
        return left;
    } else {
        return right;
    }
}

pub fn max_u8(left: u8, right: u8) -> u8 {
    if lt_u8(left, right) {
        return right;
    } else {
        return left;
    }
}

pub fn wrapping_add_u8(left: u8, right: u8) -> u8 {
    return primitive_add_u8(left, right);
}

pub fn wrapping_sub_u8(left: u8, right: u8) -> u8 {
    return primitive_sub_u8(left, right);
}

pub fn wrapping_mul_u8(left: u8, right: u8) -> u8 {
    return primitive_mul_u8(left, right);
}

pub fn saturating_add_u8(left: u8, right: u8) -> u8 {
    let sum = wrapping_add_u8(left, right);
    if lt_u8(sum, left) {
        return wrapping_sub_u8(0u8, 1u8);
    } else {
        return sum;
    }
}

pub fn saturating_sub_u8(left: u8, right: u8) -> u8 {
    if lt_u8(left, right) {
        return 0u8;
    } else {
        return wrapping_sub_u8(left, right);
    }
}

pub fn eq_u16(left: u16, right: u16) -> bool {
    return primitive_eq_u16(left, right);
}

pub fn lt_u16(left: u16, right: u16) -> bool {
    return primitive_lt_u16(left, right);
}

pub fn min_u16(left: u16, right: u16) -> u16 {
    if lt_u16(left, right) {
        return left;
    } else {
        return right;
    }
}

pub fn max_u16(left: u16, right: u16) -> u16 {
    if lt_u16(left, right) {
        return right;
    } else {
        return left;
    }
}

pub fn wrapping_add_u16(left: u16, right: u16) -> u16 {
    return primitive_add_u16(left, right);
}

pub fn wrapping_sub_u16(left: u16, right: u16) -> u16 {
    return primitive_sub_u16(left, right);
}

pub fn wrapping_mul_u16(left: u16, right: u16) -> u16 {
    return primitive_mul_u16(left, right);
}

pub fn saturating_add_u16(left: u16, right: u16) -> u16 {
    let sum = wrapping_add_u16(left, right);
    if lt_u16(sum, left) {
        return wrapping_sub_u16(0u16, 1u16);
    } else {
        return sum;
    }
}

pub fn saturating_sub_u16(left: u16, right: u16) -> u16 {
    if lt_u16(left, right) {
        return 0u16;
    } else {
        return wrapping_sub_u16(left, right);
    }
}

pub fn eq_u32(left: u32, right: u32) -> bool {
    return primitive_eq_u32(left, right);
}

pub fn lt_u32(left: u32, right: u32) -> bool {
    return primitive_lt_u32(left, right);
}

pub fn min_u32(left: u32, right: u32) -> u32 {
    if lt_u32(left, right) {
        return left;
    } else {
        return right;
    }
}

pub fn max_u32(left: u32, right: u32) -> u32 {
    if lt_u32(left, right) {
        return right;
    } else {
        return left;
    }
}

pub fn wrapping_add_u32(left: u32, right: u32) -> u32 {
    return primitive_add_u32(left, right);
}

pub fn wrapping_sub_u32(left: u32, right: u32) -> u32 {
    return primitive_sub_u32(left, right);
}

pub fn wrapping_mul_u32(left: u32, right: u32) -> u32 {
    return primitive_mul_u32(left, right);
}

pub fn saturating_add_u32(left: u32, right: u32) -> u32 {
    let sum = wrapping_add_u32(left, right);
    if lt_u32(sum, left) {
        return wrapping_sub_u32(0u32, 1u32);
    } else {
        return sum;
    }
}

pub fn saturating_sub_u32(left: u32, right: u32) -> u32 {
    if lt_u32(left, right) {
        return 0u32;
    } else {
        return wrapping_sub_u32(left, right);
    }
}

pub fn eq_u64(left: u64, right: u64) -> bool {
    return primitive_eq_u64(left, right);
}

pub fn lt_u64(left: u64, right: u64) -> bool {
    return primitive_lt_u64(left, right);
}

pub fn min_u64(left: u64, right: u64) -> u64 {
    if lt_u64(left, right) {
        return left;
    } else {
        return right;
    }
}

pub fn max_u64(left: u64, right: u64) -> u64 {
    if lt_u64(left, right) {
        return right;
    } else {
        return left;
    }
}

pub fn wrapping_add_u64(left: u64, right: u64) -> u64 {
    return primitive_add_u64(left, right);
}

pub fn wrapping_sub_u64(left: u64, right: u64) -> u64 {
    return primitive_sub_u64(left, right);
}

pub fn wrapping_mul_u64(left: u64, right: u64) -> u64 {
    return primitive_mul_u64(left, right);
}

pub fn saturating_add_u64(left: u64, right: u64) -> u64 {
    let sum = wrapping_add_u64(left, right);
    if lt_u64(sum, left) {
        return wrapping_sub_u64(0u64, 1u64);
    } else {
        return sum;
    }
}

pub fn saturating_sub_u64(left: u64, right: u64) -> u64 {
    if lt_u64(left, right) {
        return 0u64;
    } else {
        return wrapping_sub_u64(left, right);
    }
}

pub fn eq_usize(left: usize, right: usize) -> bool {
    return primitive_eq_usize(left, right);
}

pub fn lt_usize(left: usize, right: usize) -> bool {
    return primitive_lt_usize(left, right);
}

pub fn min_usize(left: usize, right: usize) -> usize {
    if lt_usize(left, right) {
        return left;
    } else {
        return right;
    }
}

pub fn max_usize(left: usize, right: usize) -> usize {
    if lt_usize(left, right) {
        return right;
    } else {
        return left;
    }
}

pub fn wrapping_add_usize(left: usize, right: usize) -> usize {
    return primitive_add_usize(left, right);
}

pub fn wrapping_sub_usize(left: usize, right: usize) -> usize {
    return primitive_sub_usize(left, right);
}

pub fn wrapping_mul_usize(left: usize, right: usize) -> usize {
    return primitive_mul_usize(left, right);
}

pub fn saturating_add_usize(left: usize, right: usize) -> usize {
    let sum = wrapping_add_usize(left, right);
    if lt_usize(sum, left) {
        return wrapping_sub_usize(0usize, 1usize);
    } else {
        return sum;
    }
}

pub fn saturating_sub_usize(left: usize, right: usize) -> usize {
    if lt_usize(left, right) {
        return 0usize;
    } else {
        return wrapping_sub_usize(left, right);
    }
}
