// Unsigned integer math for the scalar types supported by the language.

use std::num::max_u8;
use std::num::min_u8;
use std::num::max_u16;
use std::num::min_u16;
use std::num::max_u32;
use std::num::min_u32;
use std::num::max_u64;
use std::num::min_u64;
use std::num::max_usize;
use std::num::min_usize;

pub enum CheckedU8 { Value(u8), Overflow }
pub enum DivisionU8 { Value(u8), DivisionByZero, UnexpectedRemainder }
pub enum CheckedU16 { Value(u16), Overflow }
pub enum DivisionU16 { Value(u16), DivisionByZero, UnexpectedRemainder }
pub enum CheckedU32 { Value(u32), Overflow }
pub enum DivisionU32 { Value(u32), DivisionByZero, UnexpectedRemainder }
pub enum CheckedU64 { Value(u64), Overflow }
pub enum DivisionU64 { Value(u64), DivisionByZero, UnexpectedRemainder }
pub enum CheckedUsize { Value(usize), Overflow }
pub enum DivisionUsize { Value(usize), DivisionByZero, UnexpectedRemainder }

pub fn clamp_u8(value: u8, lower: u8, upper: u8) -> u8 {
    return max_u8(copy(lower), min_u8(copy(value), copy(upper)));
}

pub fn checked_add_u8(left: u8, right: u8) -> CheckedU8 {
    let sum: u8 = primitive_add_u8(copy(left), copy(right));
    if primitive_lt_u8(copy(sum), copy(left)) {
        return CheckedU8::Overflow;
    } else {
        return CheckedU8::Value(copy(sum));
    }
}

pub fn checked_sub_u8(left: u8, right: u8) -> CheckedU8 {
    if primitive_lt_u8(copy(left), copy(right)) {
        return CheckedU8::Overflow;
    } else {
        return CheckedU8::Value(primitive_sub_u8(copy(left), copy(right)));
    }
}

pub fn checked_mul_u8(left: u8, right: u8) -> CheckedU8 {
    if primitive_eq_u8(copy(right), 0u8) {
        return CheckedU8::Value(0u8);
    } else {}
    let maximum: u8 = primitive_sub_u8(0u8, 1u8);
    if primitive_lt_u8(primitive_div_u8(copy(maximum), copy(right)), copy(left)) {
        return CheckedU8::Overflow;
    } else {
        return CheckedU8::Value(primitive_mul_u8(copy(left), copy(right)));
    }
}

pub fn div_trunc_u8(numerator: u8, denominator: u8) -> DivisionU8 {
    if primitive_eq_u8(copy(denominator), 0u8) {
        return DivisionU8::DivisionByZero;
    } else {
        return DivisionU8::Value(primitive_div_u8(copy(numerator), copy(denominator)));
    }
}

pub fn div_ceil_u8(numerator: u8, denominator: u8) -> DivisionU8 {
    if primitive_eq_u8(copy(denominator), 0u8) {
        return DivisionU8::DivisionByZero;
    } else {}
    if primitive_eq_u8(copy(numerator), 0u8) {
        return DivisionU8::Value(0u8);
    } else {}
    // 1 + (numerator - 1) / denominator also fits at the type's maximum.
    let quotient: u8 = primitive_div_u8(primitive_sub_u8(copy(numerator), 1u8), copy(denominator));
    return DivisionU8::Value(primitive_add_u8(copy(quotient), 1u8));
}

pub fn div_exact_u8(numerator: u8, denominator: u8) -> DivisionU8 {
    if primitive_eq_u8(copy(denominator), 0u8) {
        return DivisionU8::DivisionByZero;
    } else {}
    let remainder: u8 = primitive_rem_u8(copy(numerator), copy(denominator));
    if primitive_eq_u8(copy(remainder), 0u8) {
        return DivisionU8::Value(primitive_div_u8(copy(numerator), copy(denominator)));
    } else {
        return DivisionU8::UnexpectedRemainder;
    }
}

pub fn rem_u8(numerator: u8, denominator: u8) -> DivisionU8 {
    if primitive_eq_u8(copy(denominator), 0u8) {
        return DivisionU8::DivisionByZero;
    } else {
        return DivisionU8::Value(primitive_rem_u8(copy(numerator), copy(denominator)));
    }
}

pub fn gcd_u8(left: u8, right: u8) -> u8 {
    var a: u8 = copy(left);
    var b: u8 = copy(right);
    loop {
        if primitive_eq_u8(copy(b), 0u8) {
            return copy(a);
        } else {}
        let remainder: u8 = primitive_rem_u8(copy(a), copy(b));
        a = copy(b);
        b = copy(remainder);
    }
}

pub fn lcm_u8(left: u8, right: u8) -> CheckedU8 {
    let divisor: u8 = gcd_u8(copy(left), copy(right));
    if primitive_eq_u8(copy(divisor), 0u8) {
        return CheckedU8::Value(0u8);
    } else {}
    return checked_mul_u8(primitive_div_u8(copy(left), copy(divisor)), copy(right));
}

pub fn is_power_of_two_u8(value: u8) -> bool {
    if primitive_eq_u8(copy(value), 0u8) {
        return false;
    } else {}
    let previous: u8 = primitive_sub_u8(copy(value), 1u8);
    return primitive_eq_u8(primitive_and_u8(copy(value), copy(previous)), 0u8);
}

pub fn floor_power_of_two_u8(value: u8) -> u8 {
    if primitive_eq_u8(copy(value), 0u8) {
        return 0u8;
    } else {}
    var power: u8 = 1u8;
    var remaining: u8 = copy(value);
    loop {
        if primitive_lt_u8(copy(remaining), 2u8) {
            return copy(power);
        } else {}
        power = primitive_add_u8(copy(power), copy(power));
        remaining = primitive_div_u8(copy(remaining), 2u8);
    }
}

pub fn ceil_power_of_two_u8(value: u8) -> CheckedU8 {
    if primitive_eq_u8(copy(value), 0u8) {
        return CheckedU8::Value(1u8);
    } else {}
    let power: u8 = floor_power_of_two_u8(copy(value));
    if primitive_eq_u8(copy(power), copy(value)) {
        return CheckedU8::Value(copy(power));
    } else {
        return checked_add_u8(copy(power), copy(power));
    }
}

pub fn sqrt_u8(value: u8) -> u8 {
    return primitive_unpack_scalar[u8](sqrt_u64(primitive_pack_scalar[u8](copy(value))));
}

pub fn powi_u8(base: u8, exponent: u8) -> CheckedU8 {
    match powi_u64(primitive_pack_scalar[u8](copy(base)), primitive_pack_scalar[u8](copy(exponent))) {
        CheckedU64::Value(value) {
            let maximum: u8 = primitive_sub_u8(0u8, 1u8);
            if primitive_lt_u64(primitive_pack_scalar[u8](copy(maximum)), copy(value)) {
                return CheckedU8::Overflow;
            } else {
                return CheckedU8::Value(primitive_unpack_scalar[u8](copy(value)));
            }
        }
        CheckedU64::Overflow { return CheckedU8::Overflow; }
    }
}

pub fn clamp_u16(value: u16, lower: u16, upper: u16) -> u16 {
    return max_u16(copy(lower), min_u16(copy(value), copy(upper)));
}

pub fn checked_add_u16(left: u16, right: u16) -> CheckedU16 {
    let sum: u16 = primitive_add_u16(copy(left), copy(right));
    if primitive_lt_u16(copy(sum), copy(left)) {
        return CheckedU16::Overflow;
    } else {
        return CheckedU16::Value(copy(sum));
    }
}

pub fn checked_sub_u16(left: u16, right: u16) -> CheckedU16 {
    if primitive_lt_u16(copy(left), copy(right)) {
        return CheckedU16::Overflow;
    } else {
        return CheckedU16::Value(primitive_sub_u16(copy(left), copy(right)));
    }
}

pub fn checked_mul_u16(left: u16, right: u16) -> CheckedU16 {
    if primitive_eq_u16(copy(right), 0u16) {
        return CheckedU16::Value(0u16);
    } else {}
    let maximum: u16 = primitive_sub_u16(0u16, 1u16);
    if primitive_lt_u16(primitive_div_u16(copy(maximum), copy(right)), copy(left)) {
        return CheckedU16::Overflow;
    } else {
        return CheckedU16::Value(primitive_mul_u16(copy(left), copy(right)));
    }
}

pub fn div_trunc_u16(numerator: u16, denominator: u16) -> DivisionU16 {
    if primitive_eq_u16(copy(denominator), 0u16) {
        return DivisionU16::DivisionByZero;
    } else {
        return DivisionU16::Value(primitive_div_u16(copy(numerator), copy(denominator)));
    }
}

pub fn div_ceil_u16(numerator: u16, denominator: u16) -> DivisionU16 {
    if primitive_eq_u16(copy(denominator), 0u16) {
        return DivisionU16::DivisionByZero;
    } else {}
    if primitive_eq_u16(copy(numerator), 0u16) {
        return DivisionU16::Value(0u16);
    } else {}
    // 1 + (numerator - 1) / denominator also fits at the type's maximum.
    let quotient: u16 = primitive_div_u16(primitive_sub_u16(copy(numerator), 1u16), copy(denominator));
    return DivisionU16::Value(primitive_add_u16(copy(quotient), 1u16));
}

pub fn div_exact_u16(numerator: u16, denominator: u16) -> DivisionU16 {
    if primitive_eq_u16(copy(denominator), 0u16) {
        return DivisionU16::DivisionByZero;
    } else {}
    let remainder: u16 = primitive_rem_u16(copy(numerator), copy(denominator));
    if primitive_eq_u16(copy(remainder), 0u16) {
        return DivisionU16::Value(primitive_div_u16(copy(numerator), copy(denominator)));
    } else {
        return DivisionU16::UnexpectedRemainder;
    }
}

pub fn rem_u16(numerator: u16, denominator: u16) -> DivisionU16 {
    if primitive_eq_u16(copy(denominator), 0u16) {
        return DivisionU16::DivisionByZero;
    } else {
        return DivisionU16::Value(primitive_rem_u16(copy(numerator), copy(denominator)));
    }
}

pub fn gcd_u16(left: u16, right: u16) -> u16 {
    var a: u16 = copy(left);
    var b: u16 = copy(right);
    loop {
        if primitive_eq_u16(copy(b), 0u16) {
            return copy(a);
        } else {}
        let remainder: u16 = primitive_rem_u16(copy(a), copy(b));
        a = copy(b);
        b = copy(remainder);
    }
}

pub fn lcm_u16(left: u16, right: u16) -> CheckedU16 {
    let divisor: u16 = gcd_u16(copy(left), copy(right));
    if primitive_eq_u16(copy(divisor), 0u16) {
        return CheckedU16::Value(0u16);
    } else {}
    return checked_mul_u16(primitive_div_u16(copy(left), copy(divisor)), copy(right));
}

pub fn is_power_of_two_u16(value: u16) -> bool {
    if primitive_eq_u16(copy(value), 0u16) {
        return false;
    } else {}
    let previous: u16 = primitive_sub_u16(copy(value), 1u16);
    return primitive_eq_u16(primitive_and_u16(copy(value), copy(previous)), 0u16);
}

pub fn floor_power_of_two_u16(value: u16) -> u16 {
    if primitive_eq_u16(copy(value), 0u16) {
        return 0u16;
    } else {}
    var power: u16 = 1u16;
    var remaining: u16 = copy(value);
    loop {
        if primitive_lt_u16(copy(remaining), 2u16) {
            return copy(power);
        } else {}
        power = primitive_add_u16(copy(power), copy(power));
        remaining = primitive_div_u16(copy(remaining), 2u16);
    }
}

pub fn ceil_power_of_two_u16(value: u16) -> CheckedU16 {
    if primitive_eq_u16(copy(value), 0u16) {
        return CheckedU16::Value(1u16);
    } else {}
    let power: u16 = floor_power_of_two_u16(copy(value));
    if primitive_eq_u16(copy(power), copy(value)) {
        return CheckedU16::Value(copy(power));
    } else {
        return checked_add_u16(copy(power), copy(power));
    }
}

pub fn sqrt_u16(value: u16) -> u16 {
    return primitive_unpack_scalar[u16](sqrt_u64(primitive_pack_scalar[u16](copy(value))));
}

pub fn powi_u16(base: u16, exponent: u16) -> CheckedU16 {
    match powi_u64(primitive_pack_scalar[u16](copy(base)), primitive_pack_scalar[u16](copy(exponent))) {
        CheckedU64::Value(value) {
            let maximum: u16 = primitive_sub_u16(0u16, 1u16);
            if primitive_lt_u64(primitive_pack_scalar[u16](copy(maximum)), copy(value)) {
                return CheckedU16::Overflow;
            } else {
                return CheckedU16::Value(primitive_unpack_scalar[u16](copy(value)));
            }
        }
        CheckedU64::Overflow { return CheckedU16::Overflow; }
    }
}

pub fn clamp_u32(value: u32, lower: u32, upper: u32) -> u32 {
    return max_u32(copy(lower), min_u32(copy(value), copy(upper)));
}

pub fn checked_add_u32(left: u32, right: u32) -> CheckedU32 {
    let sum: u32 = primitive_add_u32(copy(left), copy(right));
    if primitive_lt_u32(copy(sum), copy(left)) {
        return CheckedU32::Overflow;
    } else {
        return CheckedU32::Value(copy(sum));
    }
}

pub fn checked_sub_u32(left: u32, right: u32) -> CheckedU32 {
    if primitive_lt_u32(copy(left), copy(right)) {
        return CheckedU32::Overflow;
    } else {
        return CheckedU32::Value(primitive_sub_u32(copy(left), copy(right)));
    }
}

pub fn checked_mul_u32(left: u32, right: u32) -> CheckedU32 {
    if primitive_eq_u32(copy(right), 0u32) {
        return CheckedU32::Value(0u32);
    } else {}
    let maximum: u32 = primitive_sub_u32(0u32, 1u32);
    if primitive_lt_u32(primitive_div_u32(copy(maximum), copy(right)), copy(left)) {
        return CheckedU32::Overflow;
    } else {
        return CheckedU32::Value(primitive_mul_u32(copy(left), copy(right)));
    }
}

pub fn div_trunc_u32(numerator: u32, denominator: u32) -> DivisionU32 {
    if primitive_eq_u32(copy(denominator), 0u32) {
        return DivisionU32::DivisionByZero;
    } else {
        return DivisionU32::Value(primitive_div_u32(copy(numerator), copy(denominator)));
    }
}

pub fn div_ceil_u32(numerator: u32, denominator: u32) -> DivisionU32 {
    if primitive_eq_u32(copy(denominator), 0u32) {
        return DivisionU32::DivisionByZero;
    } else {}
    if primitive_eq_u32(copy(numerator), 0u32) {
        return DivisionU32::Value(0u32);
    } else {}
    // 1 + (numerator - 1) / denominator also fits at the type's maximum.
    let quotient: u32 = primitive_div_u32(primitive_sub_u32(copy(numerator), 1u32), copy(denominator));
    return DivisionU32::Value(primitive_add_u32(copy(quotient), 1u32));
}

pub fn div_exact_u32(numerator: u32, denominator: u32) -> DivisionU32 {
    if primitive_eq_u32(copy(denominator), 0u32) {
        return DivisionU32::DivisionByZero;
    } else {}
    let remainder: u32 = primitive_rem_u32(copy(numerator), copy(denominator));
    if primitive_eq_u32(copy(remainder), 0u32) {
        return DivisionU32::Value(primitive_div_u32(copy(numerator), copy(denominator)));
    } else {
        return DivisionU32::UnexpectedRemainder;
    }
}

pub fn rem_u32(numerator: u32, denominator: u32) -> DivisionU32 {
    if primitive_eq_u32(copy(denominator), 0u32) {
        return DivisionU32::DivisionByZero;
    } else {
        return DivisionU32::Value(primitive_rem_u32(copy(numerator), copy(denominator)));
    }
}

pub fn gcd_u32(left: u32, right: u32) -> u32 {
    var a: u32 = copy(left);
    var b: u32 = copy(right);
    loop {
        if primitive_eq_u32(copy(b), 0u32) {
            return copy(a);
        } else {}
        let remainder: u32 = primitive_rem_u32(copy(a), copy(b));
        a = copy(b);
        b = copy(remainder);
    }
}

pub fn lcm_u32(left: u32, right: u32) -> CheckedU32 {
    let divisor: u32 = gcd_u32(copy(left), copy(right));
    if primitive_eq_u32(copy(divisor), 0u32) {
        return CheckedU32::Value(0u32);
    } else {}
    return checked_mul_u32(primitive_div_u32(copy(left), copy(divisor)), copy(right));
}

pub fn is_power_of_two_u32(value: u32) -> bool {
    if primitive_eq_u32(copy(value), 0u32) {
        return false;
    } else {}
    let previous: u32 = primitive_sub_u32(copy(value), 1u32);
    return primitive_eq_u32(primitive_and_u32(copy(value), copy(previous)), 0u32);
}

pub fn floor_power_of_two_u32(value: u32) -> u32 {
    if primitive_eq_u32(copy(value), 0u32) {
        return 0u32;
    } else {}
    var power: u32 = 1u32;
    var remaining: u32 = copy(value);
    loop {
        if primitive_lt_u32(copy(remaining), 2u32) {
            return copy(power);
        } else {}
        power = primitive_add_u32(copy(power), copy(power));
        remaining = primitive_div_u32(copy(remaining), 2u32);
    }
}

pub fn ceil_power_of_two_u32(value: u32) -> CheckedU32 {
    if primitive_eq_u32(copy(value), 0u32) {
        return CheckedU32::Value(1u32);
    } else {}
    let power: u32 = floor_power_of_two_u32(copy(value));
    if primitive_eq_u32(copy(power), copy(value)) {
        return CheckedU32::Value(copy(power));
    } else {
        return checked_add_u32(copy(power), copy(power));
    }
}

pub fn sqrt_u32(value: u32) -> u32 {
    return primitive_unpack_scalar[u32](sqrt_u64(primitive_pack_scalar[u32](copy(value))));
}

pub fn powi_u32(base: u32, exponent: u32) -> CheckedU32 {
    match powi_u64(primitive_pack_scalar[u32](copy(base)), primitive_pack_scalar[u32](copy(exponent))) {
        CheckedU64::Value(value) {
            let maximum: u32 = primitive_sub_u32(0u32, 1u32);
            if primitive_lt_u64(primitive_pack_scalar[u32](copy(maximum)), copy(value)) {
                return CheckedU32::Overflow;
            } else {
                return CheckedU32::Value(primitive_unpack_scalar[u32](copy(value)));
            }
        }
        CheckedU64::Overflow { return CheckedU32::Overflow; }
    }
}

pub fn clamp_u64(value: u64, lower: u64, upper: u64) -> u64 {
    return max_u64(copy(lower), min_u64(copy(value), copy(upper)));
}

pub fn checked_add_u64(left: u64, right: u64) -> CheckedU64 {
    let sum: u64 = primitive_add_u64(copy(left), copy(right));
    if primitive_lt_u64(copy(sum), copy(left)) {
        return CheckedU64::Overflow;
    } else {
        return CheckedU64::Value(copy(sum));
    }
}

pub fn checked_sub_u64(left: u64, right: u64) -> CheckedU64 {
    if primitive_lt_u64(copy(left), copy(right)) {
        return CheckedU64::Overflow;
    } else {
        return CheckedU64::Value(primitive_sub_u64(copy(left), copy(right)));
    }
}

pub fn checked_mul_u64(left: u64, right: u64) -> CheckedU64 {
    if primitive_eq_u64(copy(right), 0u64) {
        return CheckedU64::Value(0u64);
    } else {}
    let maximum: u64 = primitive_sub_u64(0u64, 1u64);
    if primitive_lt_u64(primitive_div_u64(copy(maximum), copy(right)), copy(left)) {
        return CheckedU64::Overflow;
    } else {
        return CheckedU64::Value(primitive_mul_u64(copy(left), copy(right)));
    }
}

pub fn div_trunc_u64(numerator: u64, denominator: u64) -> DivisionU64 {
    if primitive_eq_u64(copy(denominator), 0u64) {
        return DivisionU64::DivisionByZero;
    } else {
        return DivisionU64::Value(primitive_div_u64(copy(numerator), copy(denominator)));
    }
}

pub fn div_ceil_u64(numerator: u64, denominator: u64) -> DivisionU64 {
    if primitive_eq_u64(copy(denominator), 0u64) {
        return DivisionU64::DivisionByZero;
    } else {}
    if primitive_eq_u64(copy(numerator), 0u64) {
        return DivisionU64::Value(0u64);
    } else {}
    // 1 + (numerator - 1) / denominator also fits at the type's maximum.
    let quotient: u64 = primitive_div_u64(primitive_sub_u64(copy(numerator), 1u64), copy(denominator));
    return DivisionU64::Value(primitive_add_u64(copy(quotient), 1u64));
}

pub fn div_exact_u64(numerator: u64, denominator: u64) -> DivisionU64 {
    if primitive_eq_u64(copy(denominator), 0u64) {
        return DivisionU64::DivisionByZero;
    } else {}
    let remainder: u64 = primitive_rem_u64(copy(numerator), copy(denominator));
    if primitive_eq_u64(copy(remainder), 0u64) {
        return DivisionU64::Value(primitive_div_u64(copy(numerator), copy(denominator)));
    } else {
        return DivisionU64::UnexpectedRemainder;
    }
}

pub fn rem_u64(numerator: u64, denominator: u64) -> DivisionU64 {
    if primitive_eq_u64(copy(denominator), 0u64) {
        return DivisionU64::DivisionByZero;
    } else {
        return DivisionU64::Value(primitive_rem_u64(copy(numerator), copy(denominator)));
    }
}

pub fn gcd_u64(left: u64, right: u64) -> u64 {
    var a: u64 = copy(left);
    var b: u64 = copy(right);
    loop {
        if primitive_eq_u64(copy(b), 0u64) {
            return copy(a);
        } else {}
        let remainder: u64 = primitive_rem_u64(copy(a), copy(b));
        a = copy(b);
        b = copy(remainder);
    }
}

pub fn lcm_u64(left: u64, right: u64) -> CheckedU64 {
    let divisor: u64 = gcd_u64(copy(left), copy(right));
    if primitive_eq_u64(copy(divisor), 0u64) {
        return CheckedU64::Value(0u64);
    } else {}
    return checked_mul_u64(primitive_div_u64(copy(left), copy(divisor)), copy(right));
}

pub fn is_power_of_two_u64(value: u64) -> bool {
    if primitive_eq_u64(copy(value), 0u64) {
        return false;
    } else {}
    let previous: u64 = primitive_sub_u64(copy(value), 1u64);
    return primitive_eq_u64(primitive_and_u64(copy(value), copy(previous)), 0u64);
}

pub fn floor_power_of_two_u64(value: u64) -> u64 {
    if primitive_eq_u64(copy(value), 0u64) {
        return 0u64;
    } else {}
    var power: u64 = 1u64;
    var remaining: u64 = copy(value);
    loop {
        if primitive_lt_u64(copy(remaining), 2u64) {
            return copy(power);
        } else {}
        power = primitive_add_u64(copy(power), copy(power));
        remaining = primitive_div_u64(copy(remaining), 2u64);
    }
}

pub fn ceil_power_of_two_u64(value: u64) -> CheckedU64 {
    if primitive_eq_u64(copy(value), 0u64) {
        return CheckedU64::Value(1u64);
    } else {}
    let power: u64 = floor_power_of_two_u64(copy(value));
    if primitive_eq_u64(copy(power), copy(value)) {
        return CheckedU64::Value(copy(power));
    } else {
        return checked_add_u64(copy(power), copy(power));
    }
}

pub fn sqrt_u64(value: u64) -> u64 {
    var lower: u64 = 0u64;
    // The maximum u64 square root is 2^32 - 1, so midpoint squared always fits.
    var upper: u64 = min_u64(copy(value), 4294967295u64);
    loop {
        if primitive_eq_u64(copy(lower), copy(upper)) {
            return copy(lower);
        } else {}
        let span: u64 = primitive_sub_u64(copy(upper), copy(lower));
        let half: u64 = primitive_div_u64(primitive_add_u64(copy(span), 1u64), 2u64);
        let midpoint: u64 = primitive_add_u64(copy(lower), copy(half));
        let square: u64 = primitive_mul_u64(copy(midpoint), copy(midpoint));
        if primitive_lt_u64(copy(value), copy(square)) {
            upper = primitive_sub_u64(copy(midpoint), 1u64);
        } else {
            lower = copy(midpoint);
        }
    }
}

pub fn powi_u64(base: u64, exponent: u64) -> CheckedU64 {
    var result: u64 = 1u64;
    var factor: u64 = copy(base);
    var remaining: u64 = copy(exponent);
    loop {
        if primitive_eq_u64(copy(remaining), 0u64) {
            return CheckedU64::Value(copy(result));
        } else {}
        if primitive_eq_u64(primitive_and_u64(copy(remaining), 1u64), 1u64) {
            match checked_mul_u64(copy(result), copy(factor)) {
                CheckedU64::Value(product) { result = copy(product); }
                CheckedU64::Overflow { return CheckedU64::Overflow; }
            }
        } else {}
        remaining = primitive_div_u64(copy(remaining), 2u64);
        if primitive_eq_u64(copy(remaining), 0u64) {
            return CheckedU64::Value(copy(result));
        } else {}
        match checked_mul_u64(copy(factor), copy(factor)) {
            CheckedU64::Value(square) { factor = copy(square); }
            CheckedU64::Overflow { return CheckedU64::Overflow; }
        }
    }
}

pub fn clamp_usize(value: usize, lower: usize, upper: usize) -> usize {
    return max_usize(copy(lower), min_usize(copy(value), copy(upper)));
}

pub fn checked_add_usize(left: usize, right: usize) -> CheckedUsize {
    let sum: usize = primitive_add_usize(copy(left), copy(right));
    if primitive_lt_usize(copy(sum), copy(left)) {
        return CheckedUsize::Overflow;
    } else {
        return CheckedUsize::Value(copy(sum));
    }
}

pub fn checked_sub_usize(left: usize, right: usize) -> CheckedUsize {
    if primitive_lt_usize(copy(left), copy(right)) {
        return CheckedUsize::Overflow;
    } else {
        return CheckedUsize::Value(primitive_sub_usize(copy(left), copy(right)));
    }
}

pub fn checked_mul_usize(left: usize, right: usize) -> CheckedUsize {
    if primitive_eq_usize(copy(right), 0usize) {
        return CheckedUsize::Value(0usize);
    } else {}
    let maximum: usize = primitive_sub_usize(0usize, 1usize);
    if primitive_lt_usize(primitive_div_usize(copy(maximum), copy(right)), copy(left)) {
        return CheckedUsize::Overflow;
    } else {
        return CheckedUsize::Value(primitive_mul_usize(copy(left), copy(right)));
    }
}

pub fn div_trunc_usize(numerator: usize, denominator: usize) -> DivisionUsize {
    if primitive_eq_usize(copy(denominator), 0usize) {
        return DivisionUsize::DivisionByZero;
    } else {
        return DivisionUsize::Value(primitive_div_usize(copy(numerator), copy(denominator)));
    }
}

pub fn div_ceil_usize(numerator: usize, denominator: usize) -> DivisionUsize {
    if primitive_eq_usize(copy(denominator), 0usize) {
        return DivisionUsize::DivisionByZero;
    } else {}
    if primitive_eq_usize(copy(numerator), 0usize) {
        return DivisionUsize::Value(0usize);
    } else {}
    // 1 + (numerator - 1) / denominator also fits at the type's maximum.
    let quotient: usize = primitive_div_usize(primitive_sub_usize(copy(numerator), 1usize), copy(denominator));
    return DivisionUsize::Value(primitive_add_usize(copy(quotient), 1usize));
}

pub fn div_exact_usize(numerator: usize, denominator: usize) -> DivisionUsize {
    if primitive_eq_usize(copy(denominator), 0usize) {
        return DivisionUsize::DivisionByZero;
    } else {}
    let remainder: usize = primitive_rem_usize(copy(numerator), copy(denominator));
    if primitive_eq_usize(copy(remainder), 0usize) {
        return DivisionUsize::Value(primitive_div_usize(copy(numerator), copy(denominator)));
    } else {
        return DivisionUsize::UnexpectedRemainder;
    }
}

pub fn rem_usize(numerator: usize, denominator: usize) -> DivisionUsize {
    if primitive_eq_usize(copy(denominator), 0usize) {
        return DivisionUsize::DivisionByZero;
    } else {
        return DivisionUsize::Value(primitive_rem_usize(copy(numerator), copy(denominator)));
    }
}

pub fn gcd_usize(left: usize, right: usize) -> usize {
    var a: usize = copy(left);
    var b: usize = copy(right);
    loop {
        if primitive_eq_usize(copy(b), 0usize) {
            return copy(a);
        } else {}
        let remainder: usize = primitive_rem_usize(copy(a), copy(b));
        a = copy(b);
        b = copy(remainder);
    }
}

pub fn lcm_usize(left: usize, right: usize) -> CheckedUsize {
    let divisor: usize = gcd_usize(copy(left), copy(right));
    if primitive_eq_usize(copy(divisor), 0usize) {
        return CheckedUsize::Value(0usize);
    } else {}
    return checked_mul_usize(primitive_div_usize(copy(left), copy(divisor)), copy(right));
}

pub fn is_power_of_two_usize(value: usize) -> bool {
    if primitive_eq_usize(copy(value), 0usize) {
        return false;
    } else {}
    let previous: usize = primitive_sub_usize(copy(value), 1usize);
    return primitive_eq_usize(primitive_and_usize(copy(value), copy(previous)), 0usize);
}

pub fn floor_power_of_two_usize(value: usize) -> usize {
    if primitive_eq_usize(copy(value), 0usize) {
        return 0usize;
    } else {}
    var power: usize = 1usize;
    var remaining: usize = copy(value);
    loop {
        if primitive_lt_usize(copy(remaining), 2usize) {
            return copy(power);
        } else {}
        power = primitive_add_usize(copy(power), copy(power));
        remaining = primitive_div_usize(copy(remaining), 2usize);
    }
}

pub fn ceil_power_of_two_usize(value: usize) -> CheckedUsize {
    if primitive_eq_usize(copy(value), 0usize) {
        return CheckedUsize::Value(1usize);
    } else {}
    let power: usize = floor_power_of_two_usize(copy(value));
    if primitive_eq_usize(copy(power), copy(value)) {
        return CheckedUsize::Value(copy(power));
    } else {
        return checked_add_usize(copy(power), copy(power));
    }
}

pub fn sqrt_usize(value: usize) -> usize {
    return primitive_unpack_scalar[usize](sqrt_u64(primitive_pack_scalar[usize](copy(value))));
}

pub fn powi_usize(base: usize, exponent: usize) -> CheckedUsize {
    match powi_u64(primitive_pack_scalar[usize](copy(base)), primitive_pack_scalar[usize](copy(exponent))) {
        CheckedU64::Value(value) {
            let maximum: usize = primitive_sub_usize(0usize, 1usize);
            if primitive_lt_u64(primitive_pack_scalar[usize](copy(maximum)), copy(value)) {
                return CheckedUsize::Overflow;
            } else {
                return CheckedUsize::Value(primitive_unpack_scalar[usize](copy(value)));
            }
        }
        CheckedU64::Overflow { return CheckedUsize::Overflow; }
    }
}

// Floating-point operations.
extern "c" fn ak_std_math_abs_f32(value: f32) -> f32 effects(foreign);
extern "c" fn ak_std_math_round_f32(value: f32) -> f32 effects(foreign);
extern "c" fn ak_std_math_ceil_f32(value: f32) -> f32 effects(foreign);
extern "c" fn ak_std_math_floor_f32(value: f32) -> f32 effects(foreign);
extern "c" fn ak_std_math_trunc_f32(value: f32) -> f32 effects(foreign);
extern "c" fn ak_std_math_sqrt_f32(value: f32) -> f32 effects(foreign);
extern "c" fn ak_std_math_sin_f32(value: f32) -> f32 effects(foreign);
extern "c" fn ak_std_math_cos_f32(value: f32) -> f32 effects(foreign);
extern "c" fn ak_std_math_tan_f32(value: f32) -> f32 effects(foreign);
extern "c" fn ak_std_math_asin_f32(value: f32) -> f32 effects(foreign);
extern "c" fn ak_std_math_acos_f32(value: f32) -> f32 effects(foreign);
extern "c" fn ak_std_math_atan_f32(value: f32) -> f32 effects(foreign);
extern "c" fn ak_std_math_sinh_f32(value: f32) -> f32 effects(foreign);
extern "c" fn ak_std_math_cosh_f32(value: f32) -> f32 effects(foreign);
extern "c" fn ak_std_math_tanh_f32(value: f32) -> f32 effects(foreign);
extern "c" fn ak_std_math_exp_f32(value: f32) -> f32 effects(foreign);
extern "c" fn ak_std_math_exp2_f32(value: f32) -> f32 effects(foreign);
extern "c" fn ak_std_math_expm1_f32(value: f32) -> f32 effects(foreign);
extern "c" fn ak_std_math_ln_f32(value: f32) -> f32 effects(foreign);
extern "c" fn ak_std_math_log2_f32(value: f32) -> f32 effects(foreign);
extern "c" fn ak_std_math_log10_f32(value: f32) -> f32 effects(foreign);
extern "c" fn ak_std_math_log1p_f32(value: f32) -> f32 effects(foreign);
extern "c" fn ak_std_math_atan2_f32(y: f32, x: f32) -> f32 effects(foreign);
extern "c" fn ak_std_math_pow_f32(base: f32, exponent: f32) -> f32 effects(foreign);
extern "c" fn ak_std_math_log_f32(base: f32, value: f32) -> f32 effects(foreign);
extern "c" fn ak_std_math_is_inf_f32(value: f32) -> u32 effects(foreign);
extern "c" fn ak_std_math_signbit_f32(value: f32) -> u32 effects(foreign);

pub fn eq_f32(left: f32, right: f32) -> bool {
    return primitive_eq_f32(copy(left), copy(right));
}

pub fn lt_f32(left: f32, right: f32) -> bool {
    return primitive_lt_f32(copy(left), copy(right));
}

pub fn is_nan_f32(value: f32) -> bool {
    if eq_f32(copy(value), copy(value)) {
        return false;
    } else {
        return true;
    }
}

pub fn clamp_f32(value: f32, lower: f32, upper: f32) -> f32 {
    if is_nan_f32(copy(value)) { return copy(value); } else {}
    if is_nan_f32(copy(lower)) { return copy(lower); } else {}
    if is_nan_f32(copy(upper)) { return copy(upper); } else {}
    if lt_f32(copy(upper), copy(lower)) { return copy(lower); } else {}
    if lt_f32(copy(value), copy(lower)) { return copy(lower); } else {}
    if lt_f32(copy(upper), copy(value)) { return copy(upper); } else {}
    return copy(value);
}

pub fn abs_f32(value: f32) -> f32 effects(foreign) {
    return ak_std_math_abs_f32(copy(value));
}

pub fn round_f32(value: f32) -> f32 effects(foreign) {
    return ak_std_math_round_f32(copy(value));
}

pub fn ceil_f32(value: f32) -> f32 effects(foreign) {
    return ak_std_math_ceil_f32(copy(value));
}

pub fn floor_f32(value: f32) -> f32 effects(foreign) {
    return ak_std_math_floor_f32(copy(value));
}

pub fn trunc_f32(value: f32) -> f32 effects(foreign) {
    return ak_std_math_trunc_f32(copy(value));
}

pub fn sqrt_f32(value: f32) -> f32 effects(foreign) {
    return ak_std_math_sqrt_f32(copy(value));
}

pub fn sin_f32(value: f32) -> f32 effects(foreign) {
    return ak_std_math_sin_f32(copy(value));
}

pub fn cos_f32(value: f32) -> f32 effects(foreign) {
    return ak_std_math_cos_f32(copy(value));
}

pub fn tan_f32(value: f32) -> f32 effects(foreign) {
    return ak_std_math_tan_f32(copy(value));
}

pub fn asin_f32(value: f32) -> f32 effects(foreign) {
    return ak_std_math_asin_f32(copy(value));
}

pub fn acos_f32(value: f32) -> f32 effects(foreign) {
    return ak_std_math_acos_f32(copy(value));
}

pub fn atan_f32(value: f32) -> f32 effects(foreign) {
    return ak_std_math_atan_f32(copy(value));
}

pub fn sinh_f32(value: f32) -> f32 effects(foreign) {
    return ak_std_math_sinh_f32(copy(value));
}

pub fn cosh_f32(value: f32) -> f32 effects(foreign) {
    return ak_std_math_cosh_f32(copy(value));
}

pub fn tanh_f32(value: f32) -> f32 effects(foreign) {
    return ak_std_math_tanh_f32(copy(value));
}

pub fn exp_f32(value: f32) -> f32 effects(foreign) {
    return ak_std_math_exp_f32(copy(value));
}

pub fn exp2_f32(value: f32) -> f32 effects(foreign) {
    return ak_std_math_exp2_f32(copy(value));
}

pub fn expm1_f32(value: f32) -> f32 effects(foreign) {
    return ak_std_math_expm1_f32(copy(value));
}

pub fn ln_f32(value: f32) -> f32 effects(foreign) {
    return ak_std_math_ln_f32(copy(value));
}

pub fn log2_f32(value: f32) -> f32 effects(foreign) {
    return ak_std_math_log2_f32(copy(value));
}

pub fn log10_f32(value: f32) -> f32 effects(foreign) {
    return ak_std_math_log10_f32(copy(value));
}

pub fn log1p_f32(value: f32) -> f32 effects(foreign) {
    return ak_std_math_log1p_f32(copy(value));
}

pub fn atan2_f32(y: f32, x: f32) -> f32 effects(foreign) {
    return ak_std_math_atan2_f32(copy(y), copy(x));
}

pub fn pow_f32(base: f32, exponent: f32) -> f32 effects(foreign) {
    return ak_std_math_pow_f32(copy(base), copy(exponent));
}

pub fn log_f32(base: f32, value: f32) -> f32 effects(foreign) {
    return ak_std_math_log_f32(copy(base), copy(value));
}

pub fn is_inf_f32(value: f32) -> bool effects(foreign) {
    return primitive_eq_u32(ak_std_math_is_inf_f32(copy(value)), 1u32);
}

pub fn signbit_f32(value: f32) -> bool effects(foreign) {
    return primitive_eq_u32(ak_std_math_signbit_f32(copy(value)), 1u32);
}

extern "c" fn ak_std_math_abs_f64(value: f64) -> f64 effects(foreign);
extern "c" fn ak_std_math_round_f64(value: f64) -> f64 effects(foreign);
extern "c" fn ak_std_math_ceil_f64(value: f64) -> f64 effects(foreign);
extern "c" fn ak_std_math_floor_f64(value: f64) -> f64 effects(foreign);
extern "c" fn ak_std_math_trunc_f64(value: f64) -> f64 effects(foreign);
extern "c" fn ak_std_math_sqrt_f64(value: f64) -> f64 effects(foreign);
extern "c" fn ak_std_math_sin_f64(value: f64) -> f64 effects(foreign);
extern "c" fn ak_std_math_cos_f64(value: f64) -> f64 effects(foreign);
extern "c" fn ak_std_math_tan_f64(value: f64) -> f64 effects(foreign);
extern "c" fn ak_std_math_asin_f64(value: f64) -> f64 effects(foreign);
extern "c" fn ak_std_math_acos_f64(value: f64) -> f64 effects(foreign);
extern "c" fn ak_std_math_atan_f64(value: f64) -> f64 effects(foreign);
extern "c" fn ak_std_math_sinh_f64(value: f64) -> f64 effects(foreign);
extern "c" fn ak_std_math_cosh_f64(value: f64) -> f64 effects(foreign);
extern "c" fn ak_std_math_tanh_f64(value: f64) -> f64 effects(foreign);
extern "c" fn ak_std_math_exp_f64(value: f64) -> f64 effects(foreign);
extern "c" fn ak_std_math_exp2_f64(value: f64) -> f64 effects(foreign);
extern "c" fn ak_std_math_expm1_f64(value: f64) -> f64 effects(foreign);
extern "c" fn ak_std_math_ln_f64(value: f64) -> f64 effects(foreign);
extern "c" fn ak_std_math_log2_f64(value: f64) -> f64 effects(foreign);
extern "c" fn ak_std_math_log10_f64(value: f64) -> f64 effects(foreign);
extern "c" fn ak_std_math_log1p_f64(value: f64) -> f64 effects(foreign);
extern "c" fn ak_std_math_atan2_f64(y: f64, x: f64) -> f64 effects(foreign);
extern "c" fn ak_std_math_pow_f64(base: f64, exponent: f64) -> f64 effects(foreign);
extern "c" fn ak_std_math_log_f64(base: f64, value: f64) -> f64 effects(foreign);
extern "c" fn ak_std_math_is_inf_f64(value: f64) -> u32 effects(foreign);
extern "c" fn ak_std_math_signbit_f64(value: f64) -> u32 effects(foreign);

pub fn eq_f64(left: f64, right: f64) -> bool {
    return primitive_eq_f64(copy(left), copy(right));
}

pub fn lt_f64(left: f64, right: f64) -> bool {
    return primitive_lt_f64(copy(left), copy(right));
}

pub fn is_nan_f64(value: f64) -> bool {
    if eq_f64(copy(value), copy(value)) {
        return false;
    } else {
        return true;
    }
}

pub fn clamp_f64(value: f64, lower: f64, upper: f64) -> f64 {
    if is_nan_f64(copy(value)) { return copy(value); } else {}
    if is_nan_f64(copy(lower)) { return copy(lower); } else {}
    if is_nan_f64(copy(upper)) { return copy(upper); } else {}
    if lt_f64(copy(upper), copy(lower)) { return copy(lower); } else {}
    if lt_f64(copy(value), copy(lower)) { return copy(lower); } else {}
    if lt_f64(copy(upper), copy(value)) { return copy(upper); } else {}
    return copy(value);
}

pub fn abs_f64(value: f64) -> f64 effects(foreign) {
    return ak_std_math_abs_f64(copy(value));
}

pub fn round_f64(value: f64) -> f64 effects(foreign) {
    return ak_std_math_round_f64(copy(value));
}

pub fn ceil_f64(value: f64) -> f64 effects(foreign) {
    return ak_std_math_ceil_f64(copy(value));
}

pub fn floor_f64(value: f64) -> f64 effects(foreign) {
    return ak_std_math_floor_f64(copy(value));
}

pub fn trunc_f64(value: f64) -> f64 effects(foreign) {
    return ak_std_math_trunc_f64(copy(value));
}

pub fn sqrt_f64(value: f64) -> f64 effects(foreign) {
    return ak_std_math_sqrt_f64(copy(value));
}

pub fn sin_f64(value: f64) -> f64 effects(foreign) {
    return ak_std_math_sin_f64(copy(value));
}

pub fn cos_f64(value: f64) -> f64 effects(foreign) {
    return ak_std_math_cos_f64(copy(value));
}

pub fn tan_f64(value: f64) -> f64 effects(foreign) {
    return ak_std_math_tan_f64(copy(value));
}

pub fn asin_f64(value: f64) -> f64 effects(foreign) {
    return ak_std_math_asin_f64(copy(value));
}

pub fn acos_f64(value: f64) -> f64 effects(foreign) {
    return ak_std_math_acos_f64(copy(value));
}

pub fn atan_f64(value: f64) -> f64 effects(foreign) {
    return ak_std_math_atan_f64(copy(value));
}

pub fn sinh_f64(value: f64) -> f64 effects(foreign) {
    return ak_std_math_sinh_f64(copy(value));
}

pub fn cosh_f64(value: f64) -> f64 effects(foreign) {
    return ak_std_math_cosh_f64(copy(value));
}

pub fn tanh_f64(value: f64) -> f64 effects(foreign) {
    return ak_std_math_tanh_f64(copy(value));
}

pub fn exp_f64(value: f64) -> f64 effects(foreign) {
    return ak_std_math_exp_f64(copy(value));
}

pub fn exp2_f64(value: f64) -> f64 effects(foreign) {
    return ak_std_math_exp2_f64(copy(value));
}

pub fn expm1_f64(value: f64) -> f64 effects(foreign) {
    return ak_std_math_expm1_f64(copy(value));
}

pub fn ln_f64(value: f64) -> f64 effects(foreign) {
    return ak_std_math_ln_f64(copy(value));
}

pub fn log2_f64(value: f64) -> f64 effects(foreign) {
    return ak_std_math_log2_f64(copy(value));
}

pub fn log10_f64(value: f64) -> f64 effects(foreign) {
    return ak_std_math_log10_f64(copy(value));
}

pub fn log1p_f64(value: f64) -> f64 effects(foreign) {
    return ak_std_math_log1p_f64(copy(value));
}

pub fn atan2_f64(y: f64, x: f64) -> f64 effects(foreign) {
    return ak_std_math_atan2_f64(copy(y), copy(x));
}

pub fn pow_f64(base: f64, exponent: f64) -> f64 effects(foreign) {
    return ak_std_math_pow_f64(copy(base), copy(exponent));
}

pub fn log_f64(base: f64, value: f64) -> f64 effects(foreign) {
    return ak_std_math_log_f64(copy(base), copy(value));
}

pub fn is_inf_f64(value: f64) -> bool effects(foreign) {
    return primitive_eq_u32(ak_std_math_is_inf_f64(copy(value)), 1u32);
}

pub fn signbit_f64(value: f64) -> bool effects(foreign) {
    return primitive_eq_u32(ak_std_math_signbit_f64(copy(value)), 1u32);
}
