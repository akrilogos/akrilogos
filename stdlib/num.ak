pub fn eq_u8(left: u8, right: u8) -> bool {
    return primitive_eq_u8(left, right);
}

pub fn lt_u8(left: u8, right: u8) -> bool {
    return primitive_lt_u8(left, right);
}

pub fn min_u8(left: u8, right: u8) -> u8 {
    return if lt_u8(left, right) { left } else { right };
}

pub fn max_u8(left: u8, right: u8) -> u8 {
    return if lt_u8(left, right) { right } else { left };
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
    return if lt_u8(sum, left) { wrapping_sub_u8(0, 1) } else { sum };
}

pub fn saturating_sub_u8(left: u8, right: u8) -> u8 {
    return if lt_u8(left, right) { 0 } else { wrapping_sub_u8(left, right) };
}

pub fn eq_u16(left: u16, right: u16) -> bool {
    return primitive_eq_u16(left, right);
}

pub fn lt_u16(left: u16, right: u16) -> bool {
    return primitive_lt_u16(left, right);
}

pub fn min_u16(left: u16, right: u16) -> u16 {
    return if lt_u16(left, right) { left } else { right };
}

pub fn max_u16(left: u16, right: u16) -> u16 {
    return if lt_u16(left, right) { right } else { left };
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
    return if lt_u16(sum, left) { wrapping_sub_u16(0, 1) } else { sum };
}

pub fn saturating_sub_u16(left: u16, right: u16) -> u16 {
    return if lt_u16(left, right) { 0 } else { wrapping_sub_u16(left, right) };
}

pub fn eq_u32(left: u32, right: u32) -> bool {
    return primitive_eq_u32(left, right);
}

pub fn lt_u32(left: u32, right: u32) -> bool {
    return primitive_lt_u32(left, right);
}

pub fn min_u32(left: u32, right: u32) -> u32 {
    return if lt_u32(left, right) { left } else { right };
}

pub fn max_u32(left: u32, right: u32) -> u32 {
    return if lt_u32(left, right) { right } else { left };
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
    return if lt_u32(sum, left) { wrapping_sub_u32(0, 1) } else { sum };
}

pub fn saturating_sub_u32(left: u32, right: u32) -> u32 {
    return if lt_u32(left, right) { 0 } else { wrapping_sub_u32(left, right) };
}

pub fn eq_u64(left: u64, right: u64) -> bool {
    return primitive_eq_u64(left, right);
}

pub fn lt_u64(left: u64, right: u64) -> bool {
    return primitive_lt_u64(left, right);
}

pub fn min_u64(left: u64, right: u64) -> u64 {
    return if lt_u64(left, right) { left } else { right };
}

pub fn max_u64(left: u64, right: u64) -> u64 {
    return if lt_u64(left, right) { right } else { left };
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
    return if lt_u64(sum, left) { wrapping_sub_u64(0, 1) } else { sum };
}

pub fn saturating_sub_u64(left: u64, right: u64) -> u64 {
    return if lt_u64(left, right) { 0 } else { wrapping_sub_u64(left, right) };
}

pub fn eq_usize(left: usize, right: usize) -> bool {
    return primitive_eq_usize(left, right);
}

pub fn lt_usize(left: usize, right: usize) -> bool {
    return primitive_lt_usize(left, right);
}

pub fn min_usize(left: usize, right: usize) -> usize {
    return if lt_usize(left, right) { left } else { right };
}

pub fn max_usize(left: usize, right: usize) -> usize {
    return if lt_usize(left, right) { right } else { left };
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
    return if lt_usize(sum, left) { wrapping_sub_usize(0, 1) } else { sum };
}

pub fn saturating_sub_usize(left: usize, right: usize) -> usize {
    return if lt_usize(left, right) { 0 } else { wrapping_sub_usize(left, right) };
}
