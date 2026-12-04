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
    return max_u8(lower, min_u8(value, upper));
}

pub fn checked_add_u8(left: u8, right: u8) -> CheckedU8 {
    let sum = primitive_add_u8(left, right);
    if primitive_lt_u8(sum, left) {
        return CheckedU8::Overflow;
    } else {
        return CheckedU8::Value(sum);
    }
}

pub fn checked_sub_u8(left: u8, right: u8) -> CheckedU8 {
    if primitive_lt_u8(left, right) {
        return CheckedU8::Overflow;
    } else {
        return CheckedU8::Value(primitive_sub_u8(left, right));
    }
}

pub fn checked_mul_u8(left: u8, right: u8) -> CheckedU8 {
    if primitive_eq_u8(right, 0u8) {
        return CheckedU8::Value(0u8);
    }
    let maximum = primitive_sub_u8(0u8, 1u8);
    if primitive_lt_u8(primitive_div_u8(maximum, right), left) {
        return CheckedU8::Overflow;
    } else {
        return CheckedU8::Value(primitive_mul_u8(left, right));
    }
}

pub fn div_trunc_u8(numerator: u8, denominator: u8) -> DivisionU8 {
    if primitive_eq_u8(denominator, 0u8) {
        return DivisionU8::DivisionByZero;
    } else {
        return DivisionU8::Value(primitive_div_u8(numerator, denominator));
    }
}

pub fn div_ceil_u8(numerator: u8, denominator: u8) -> DivisionU8 {
    if primitive_eq_u8(denominator, 0u8) {
        return DivisionU8::DivisionByZero;
    }
    if primitive_eq_u8(numerator, 0u8) {
        return DivisionU8::Value(0u8);
    }
    // 1 + (numerator - 1) / denominator also fits at the type's maximum.
    let quotient = primitive_div_u8(primitive_sub_u8(numerator, 1u8), denominator);
    return DivisionU8::Value(primitive_add_u8(quotient, 1u8));
}

pub fn div_exact_u8(numerator: u8, denominator: u8) -> DivisionU8 {
    if primitive_eq_u8(denominator, 0u8) {
        return DivisionU8::DivisionByZero;
    }
    let remainder = primitive_rem_u8(numerator, denominator);
    if primitive_eq_u8(remainder, 0u8) {
        return DivisionU8::Value(primitive_div_u8(numerator, denominator));
    } else {
        return DivisionU8::UnexpectedRemainder;
    }
}

pub fn rem_u8(numerator: u8, denominator: u8) -> DivisionU8 {
    if primitive_eq_u8(denominator, 0u8) {
        return DivisionU8::DivisionByZero;
    } else {
        return DivisionU8::Value(primitive_rem_u8(numerator, denominator));
    }
}

pub fn gcd_u8(left: u8, right: u8) -> u8 {
    var a = left;
    var b = right;
    loop {
        if primitive_eq_u8(b, 0u8) {
            return a;
        }
        let remainder = primitive_rem_u8(a, b);
        a = b;
        b = remainder;
    }
}

pub fn lcm_u8(left: u8, right: u8) -> CheckedU8 {
    let divisor = gcd_u8(left, right);
    if primitive_eq_u8(divisor, 0u8) {
        return CheckedU8::Value(0u8);
    }
    return checked_mul_u8(primitive_div_u8(left, divisor), right);
}

pub fn is_power_of_two_u8(value: u8) -> bool {
    if primitive_eq_u8(value, 0u8) {
        return false;
    }
    let previous = primitive_sub_u8(value, 1u8);
    return primitive_eq_u8(primitive_and_u8(value, previous), 0u8);
}

pub fn floor_power_of_two_u8(value: u8) -> u8 {
    if primitive_eq_u8(value, 0u8) {
        return 0u8;
    }
    var power = 1u8;
    var remaining = value;
    loop {
        if primitive_lt_u8(remaining, 2u8) {
            return power;
        }
        power = primitive_add_u8(power, power);
        remaining = primitive_div_u8(remaining, 2u8);
    }
}

pub fn ceil_power_of_two_u8(value: u8) -> CheckedU8 {
    if primitive_eq_u8(value, 0u8) {
        return CheckedU8::Value(1u8);
    }
    let power = floor_power_of_two_u8(value);
    if primitive_eq_u8(power, value) {
        return CheckedU8::Value(power);
    } else {
        return checked_add_u8(power, power);
    }
}

pub fn sqrt_u8(value: u8) -> u8 {
    return primitive_unpack_scalar[u8](sqrt_u64(primitive_pack_scalar[u8](value)));
}

pub fn powi_u8(base: u8, exponent: u8) -> CheckedU8 {
    match powi_u64(primitive_pack_scalar[u8](base), primitive_pack_scalar[u8](exponent)) {
        .Value(value) {
            let maximum = primitive_sub_u8(0u8, 1u8);
            if primitive_lt_u64(primitive_pack_scalar[u8](maximum), value) {
                return CheckedU8::Overflow;
            } else {
                return CheckedU8::Value(primitive_unpack_scalar[u8](value));
            }
        }
        .Overflow { return CheckedU8::Overflow; }
    }
}

pub fn clamp_u16(value: u16, lower: u16, upper: u16) -> u16 {
    return max_u16(lower, min_u16(value, upper));
}

pub fn checked_add_u16(left: u16, right: u16) -> CheckedU16 {
    let sum = primitive_add_u16(left, right);
    if primitive_lt_u16(sum, left) {
        return CheckedU16::Overflow;
    } else {
        return CheckedU16::Value(sum);
    }
}

pub fn checked_sub_u16(left: u16, right: u16) -> CheckedU16 {
    if primitive_lt_u16(left, right) {
        return CheckedU16::Overflow;
    } else {
        return CheckedU16::Value(primitive_sub_u16(left, right));
    }
}

pub fn checked_mul_u16(left: u16, right: u16) -> CheckedU16 {
    if primitive_eq_u16(right, 0u16) {
        return CheckedU16::Value(0u16);
    }
    let maximum = primitive_sub_u16(0u16, 1u16);
    if primitive_lt_u16(primitive_div_u16(maximum, right), left) {
        return CheckedU16::Overflow;
    } else {
        return CheckedU16::Value(primitive_mul_u16(left, right));
    }
}

pub fn div_trunc_u16(numerator: u16, denominator: u16) -> DivisionU16 {
    if primitive_eq_u16(denominator, 0u16) {
        return DivisionU16::DivisionByZero;
    } else {
        return DivisionU16::Value(primitive_div_u16(numerator, denominator));
    }
}

pub fn div_ceil_u16(numerator: u16, denominator: u16) -> DivisionU16 {
    if primitive_eq_u16(denominator, 0u16) {
        return DivisionU16::DivisionByZero;
    }
    if primitive_eq_u16(numerator, 0u16) {
        return DivisionU16::Value(0u16);
    }
    // 1 + (numerator - 1) / denominator also fits at the type's maximum.
    let quotient = primitive_div_u16(primitive_sub_u16(numerator, 1u16), denominator);
    return DivisionU16::Value(primitive_add_u16(quotient, 1u16));
}

pub fn div_exact_u16(numerator: u16, denominator: u16) -> DivisionU16 {
    if primitive_eq_u16(denominator, 0u16) {
        return DivisionU16::DivisionByZero;
    }
    let remainder = primitive_rem_u16(numerator, denominator);
    if primitive_eq_u16(remainder, 0u16) {
        return DivisionU16::Value(primitive_div_u16(numerator, denominator));
    } else {
        return DivisionU16::UnexpectedRemainder;
    }
}

pub fn rem_u16(numerator: u16, denominator: u16) -> DivisionU16 {
    if primitive_eq_u16(denominator, 0u16) {
        return DivisionU16::DivisionByZero;
    } else {
        return DivisionU16::Value(primitive_rem_u16(numerator, denominator));
    }
}

pub fn gcd_u16(left: u16, right: u16) -> u16 {
    var a = left;
    var b = right;
    loop {
        if primitive_eq_u16(b, 0u16) {
            return a;
        }
        let remainder = primitive_rem_u16(a, b);
        a = b;
        b = remainder;
    }
}

pub fn lcm_u16(left: u16, right: u16) -> CheckedU16 {
    let divisor = gcd_u16(left, right);
    if primitive_eq_u16(divisor, 0u16) {
        return CheckedU16::Value(0u16);
    }
    return checked_mul_u16(primitive_div_u16(left, divisor), right);
}

pub fn is_power_of_two_u16(value: u16) -> bool {
    if primitive_eq_u16(value, 0u16) {
        return false;
    }
    let previous = primitive_sub_u16(value, 1u16);
    return primitive_eq_u16(primitive_and_u16(value, previous), 0u16);
}

pub fn floor_power_of_two_u16(value: u16) -> u16 {
    if primitive_eq_u16(value, 0u16) {
        return 0u16;
    }
    var power = 1u16;
    var remaining = value;
    loop {
        if primitive_lt_u16(remaining, 2u16) {
            return power;
        }
        power = primitive_add_u16(power, power);
        remaining = primitive_div_u16(remaining, 2u16);
    }
}

pub fn ceil_power_of_two_u16(value: u16) -> CheckedU16 {
    if primitive_eq_u16(value, 0u16) {
        return CheckedU16::Value(1u16);
    }
    let power = floor_power_of_two_u16(value);
    if primitive_eq_u16(power, value) {
        return CheckedU16::Value(power);
    } else {
        return checked_add_u16(power, power);
    }
}

pub fn sqrt_u16(value: u16) -> u16 {
    return primitive_unpack_scalar[u16](sqrt_u64(primitive_pack_scalar[u16](value)));
}

pub fn powi_u16(base: u16, exponent: u16) -> CheckedU16 {
    match powi_u64(primitive_pack_scalar[u16](base), primitive_pack_scalar[u16](exponent)) {
        .Value(value) {
            let maximum = primitive_sub_u16(0u16, 1u16);
            if primitive_lt_u64(primitive_pack_scalar[u16](maximum), value) {
                return CheckedU16::Overflow;
            } else {
                return CheckedU16::Value(primitive_unpack_scalar[u16](value));
            }
        }
        .Overflow { return CheckedU16::Overflow; }
    }
}

pub fn clamp_u32(value: u32, lower: u32, upper: u32) -> u32 {
    return max_u32(lower, min_u32(value, upper));
}

pub fn checked_add_u32(left: u32, right: u32) -> CheckedU32 {
    let sum = primitive_add_u32(left, right);
    if primitive_lt_u32(sum, left) {
        return CheckedU32::Overflow;
    } else {
        return CheckedU32::Value(sum);
    }
}

pub fn checked_sub_u32(left: u32, right: u32) -> CheckedU32 {
    if primitive_lt_u32(left, right) {
        return CheckedU32::Overflow;
    } else {
        return CheckedU32::Value(primitive_sub_u32(left, right));
    }
}

pub fn checked_mul_u32(left: u32, right: u32) -> CheckedU32 {
    if primitive_eq_u32(right, 0u32) {
        return CheckedU32::Value(0u32);
    }
    let maximum = primitive_sub_u32(0u32, 1u32);
    if primitive_lt_u32(primitive_div_u32(maximum, right), left) {
        return CheckedU32::Overflow;
    } else {
        return CheckedU32::Value(primitive_mul_u32(left, right));
    }
}

pub fn div_trunc_u32(numerator: u32, denominator: u32) -> DivisionU32 {
    if primitive_eq_u32(denominator, 0u32) {
        return DivisionU32::DivisionByZero;
    } else {
        return DivisionU32::Value(primitive_div_u32(numerator, denominator));
    }
}

pub fn div_ceil_u32(numerator: u32, denominator: u32) -> DivisionU32 {
    if primitive_eq_u32(denominator, 0u32) {
        return DivisionU32::DivisionByZero;
    }
    if primitive_eq_u32(numerator, 0u32) {
        return DivisionU32::Value(0u32);
    }
    // 1 + (numerator - 1) / denominator also fits at the type's maximum.
    let quotient = primitive_div_u32(primitive_sub_u32(numerator, 1u32), denominator);
    return DivisionU32::Value(primitive_add_u32(quotient, 1u32));
}

pub fn div_exact_u32(numerator: u32, denominator: u32) -> DivisionU32 {
    if primitive_eq_u32(denominator, 0u32) {
        return DivisionU32::DivisionByZero;
    }
    let remainder = primitive_rem_u32(numerator, denominator);
    if primitive_eq_u32(remainder, 0u32) {
        return DivisionU32::Value(primitive_div_u32(numerator, denominator));
    } else {
        return DivisionU32::UnexpectedRemainder;
    }
}

pub fn rem_u32(numerator: u32, denominator: u32) -> DivisionU32 {
    if primitive_eq_u32(denominator, 0u32) {
        return DivisionU32::DivisionByZero;
    } else {
        return DivisionU32::Value(primitive_rem_u32(numerator, denominator));
    }
}

pub fn gcd_u32(left: u32, right: u32) -> u32 {
    var a = left;
    var b = right;
    loop {
        if primitive_eq_u32(b, 0u32) {
            return a;
        }
        let remainder = primitive_rem_u32(a, b);
        a = b;
        b = remainder;
    }
}

pub fn lcm_u32(left: u32, right: u32) -> CheckedU32 {
    let divisor = gcd_u32(left, right);
    if primitive_eq_u32(divisor, 0u32) {
        return CheckedU32::Value(0u32);
    }
    return checked_mul_u32(primitive_div_u32(left, divisor), right);
}

pub fn is_power_of_two_u32(value: u32) -> bool {
    if primitive_eq_u32(value, 0u32) {
        return false;
    }
    let previous = primitive_sub_u32(value, 1u32);
    return primitive_eq_u32(primitive_and_u32(value, previous), 0u32);
}

pub fn floor_power_of_two_u32(value: u32) -> u32 {
    if primitive_eq_u32(value, 0u32) {
        return 0u32;
    }
    var power = 1u32;
    var remaining = value;
    loop {
        if primitive_lt_u32(remaining, 2u32) {
            return power;
        }
        power = primitive_add_u32(power, power);
        remaining = primitive_div_u32(remaining, 2u32);
    }
}

pub fn ceil_power_of_two_u32(value: u32) -> CheckedU32 {
    if primitive_eq_u32(value, 0u32) {
        return CheckedU32::Value(1u32);
    }
    let power = floor_power_of_two_u32(value);
    if primitive_eq_u32(power, value) {
        return CheckedU32::Value(power);
    } else {
        return checked_add_u32(power, power);
    }
}

pub fn sqrt_u32(value: u32) -> u32 {
    return primitive_unpack_scalar[u32](sqrt_u64(primitive_pack_scalar[u32](value)));
}

pub fn powi_u32(base: u32, exponent: u32) -> CheckedU32 {
    match powi_u64(primitive_pack_scalar[u32](base), primitive_pack_scalar[u32](exponent)) {
        .Value(value) {
            let maximum = primitive_sub_u32(0u32, 1u32);
            if primitive_lt_u64(primitive_pack_scalar[u32](maximum), value) {
                return CheckedU32::Overflow;
            } else {
                return CheckedU32::Value(primitive_unpack_scalar[u32](value));
            }
        }
        .Overflow { return CheckedU32::Overflow; }
    }
}

pub fn clamp_u64(value: u64, lower: u64, upper: u64) -> u64 {
    return max_u64(lower, min_u64(value, upper));
}

pub fn checked_add_u64(left: u64, right: u64) -> CheckedU64 {
    let sum = primitive_add_u64(left, right);
    if primitive_lt_u64(sum, left) {
        return CheckedU64::Overflow;
    } else {
        return CheckedU64::Value(sum);
    }
}

pub fn checked_sub_u64(left: u64, right: u64) -> CheckedU64 {
    if primitive_lt_u64(left, right) {
        return CheckedU64::Overflow;
    } else {
        return CheckedU64::Value(primitive_sub_u64(left, right));
    }
}

pub fn checked_mul_u64(left: u64, right: u64) -> CheckedU64 {
    if primitive_eq_u64(right, 0u64) {
        return CheckedU64::Value(0u64);
    }
    let maximum = primitive_sub_u64(0u64, 1u64);
    if primitive_lt_u64(primitive_div_u64(maximum, right), left) {
        return CheckedU64::Overflow;
    } else {
        return CheckedU64::Value(primitive_mul_u64(left, right));
    }
}

pub fn div_trunc_u64(numerator: u64, denominator: u64) -> DivisionU64 {
    if primitive_eq_u64(denominator, 0u64) {
        return DivisionU64::DivisionByZero;
    } else {
        return DivisionU64::Value(primitive_div_u64(numerator, denominator));
    }
}

pub fn div_ceil_u64(numerator: u64, denominator: u64) -> DivisionU64 {
    if primitive_eq_u64(denominator, 0u64) {
        return DivisionU64::DivisionByZero;
    }
    if primitive_eq_u64(numerator, 0u64) {
        return DivisionU64::Value(0u64);
    }
    // 1 + (numerator - 1) / denominator also fits at the type's maximum.
    let quotient = primitive_div_u64(primitive_sub_u64(numerator, 1u64), denominator);
    return DivisionU64::Value(primitive_add_u64(quotient, 1u64));
}

pub fn div_exact_u64(numerator: u64, denominator: u64) -> DivisionU64 {
    if primitive_eq_u64(denominator, 0u64) {
        return DivisionU64::DivisionByZero;
    }
    let remainder = primitive_rem_u64(numerator, denominator);
    if primitive_eq_u64(remainder, 0u64) {
        return DivisionU64::Value(primitive_div_u64(numerator, denominator));
    } else {
        return DivisionU64::UnexpectedRemainder;
    }
}

pub fn rem_u64(numerator: u64, denominator: u64) -> DivisionU64 {
    if primitive_eq_u64(denominator, 0u64) {
        return DivisionU64::DivisionByZero;
    } else {
        return DivisionU64::Value(primitive_rem_u64(numerator, denominator));
    }
}

pub fn gcd_u64(left: u64, right: u64) -> u64 {
    var a = left;
    var b = right;
    loop {
        if primitive_eq_u64(b, 0u64) {
            return a;
        }
        let remainder = primitive_rem_u64(a, b);
        a = b;
        b = remainder;
    }
}

pub fn lcm_u64(left: u64, right: u64) -> CheckedU64 {
    let divisor = gcd_u64(left, right);
    if primitive_eq_u64(divisor, 0u64) {
        return CheckedU64::Value(0u64);
    }
    return checked_mul_u64(primitive_div_u64(left, divisor), right);
}

pub fn is_power_of_two_u64(value: u64) -> bool {
    if primitive_eq_u64(value, 0u64) {
        return false;
    }
    let previous = primitive_sub_u64(value, 1u64);
    return primitive_eq_u64(primitive_and_u64(value, previous), 0u64);
}

pub fn floor_power_of_two_u64(value: u64) -> u64 {
    if primitive_eq_u64(value, 0u64) {
        return 0u64;
    }
    var power = 1u64;
    var remaining = value;
    loop {
        if primitive_lt_u64(remaining, 2u64) {
            return power;
        }
        power = primitive_add_u64(power, power);
        remaining = primitive_div_u64(remaining, 2u64);
    }
}

pub fn ceil_power_of_two_u64(value: u64) -> CheckedU64 {
    if primitive_eq_u64(value, 0u64) {
        return CheckedU64::Value(1u64);
    }
    let power = floor_power_of_two_u64(value);
    if primitive_eq_u64(power, value) {
        return CheckedU64::Value(power);
    } else {
        return checked_add_u64(power, power);
    }
}

pub fn sqrt_u64(value: u64) -> u64 {
    var lower = 0u64;
    // The maximum u64 square root is 2^32 - 1, so midpoint squared always fits.
    var upper = min_u64(value, 4294967295u64);
    loop {
        if primitive_eq_u64(lower, upper) {
            return lower;
        }
        let span = primitive_sub_u64(upper, lower);
        let half = primitive_div_u64(primitive_add_u64(span, 1u64), 2u64);
        let midpoint = primitive_add_u64(lower, half);
        let square = primitive_mul_u64(midpoint, midpoint);
        if primitive_lt_u64(value, square) {
            upper = primitive_sub_u64(midpoint, 1u64);
        } else {
            lower = midpoint;
        }
    }
}

pub fn powi_u64(base: u64, exponent: u64) -> CheckedU64 {
    var result = 1u64;
    var factor = base;
    var remaining = exponent;
    loop {
        if primitive_eq_u64(remaining, 0u64) {
            return CheckedU64::Value(result);
        }
        if primitive_eq_u64(primitive_and_u64(remaining, 1u64), 1u64) {
            match checked_mul_u64(result, factor) {
                .Value(product) { result = product; }
                .Overflow { return CheckedU64::Overflow; }
            }
        }
        remaining = primitive_div_u64(remaining, 2u64);
        if primitive_eq_u64(remaining, 0u64) {
            return CheckedU64::Value(result);
        }
        match checked_mul_u64(factor, factor) {
            .Value(square) { factor = square; }
            .Overflow { return CheckedU64::Overflow; }
        }
    }
}

pub fn clamp_usize(value: usize, lower: usize, upper: usize) -> usize {
    return max_usize(lower, min_usize(value, upper));
}

pub fn checked_add_usize(left: usize, right: usize) -> CheckedUsize {
    let sum = primitive_add_usize(left, right);
    if primitive_lt_usize(sum, left) {
        return CheckedUsize::Overflow;
    } else {
        return CheckedUsize::Value(sum);
    }
}

pub fn checked_sub_usize(left: usize, right: usize) -> CheckedUsize {
    if primitive_lt_usize(left, right) {
        return CheckedUsize::Overflow;
    } else {
        return CheckedUsize::Value(primitive_sub_usize(left, right));
    }
}

pub fn checked_mul_usize(left: usize, right: usize) -> CheckedUsize {
    if primitive_eq_usize(right, 0usize) {
        return CheckedUsize::Value(0usize);
    }
    let maximum = primitive_sub_usize(0usize, 1usize);
    if primitive_lt_usize(primitive_div_usize(maximum, right), left) {
        return CheckedUsize::Overflow;
    } else {
        return CheckedUsize::Value(primitive_mul_usize(left, right));
    }
}

pub fn div_trunc_usize(numerator: usize, denominator: usize) -> DivisionUsize {
    if primitive_eq_usize(denominator, 0usize) {
        return DivisionUsize::DivisionByZero;
    } else {
        return DivisionUsize::Value(primitive_div_usize(numerator, denominator));
    }
}

pub fn div_ceil_usize(numerator: usize, denominator: usize) -> DivisionUsize {
    if primitive_eq_usize(denominator, 0usize) {
        return DivisionUsize::DivisionByZero;
    }
    if primitive_eq_usize(numerator, 0usize) {
        return DivisionUsize::Value(0usize);
    }
    // 1 + (numerator - 1) / denominator also fits at the type's maximum.
    let quotient = primitive_div_usize(primitive_sub_usize(numerator, 1usize), denominator);
    return DivisionUsize::Value(primitive_add_usize(quotient, 1usize));
}

pub fn div_exact_usize(numerator: usize, denominator: usize) -> DivisionUsize {
    if primitive_eq_usize(denominator, 0usize) {
        return DivisionUsize::DivisionByZero;
    }
    let remainder = primitive_rem_usize(numerator, denominator);
    if primitive_eq_usize(remainder, 0usize) {
        return DivisionUsize::Value(primitive_div_usize(numerator, denominator));
    } else {
        return DivisionUsize::UnexpectedRemainder;
    }
}

pub fn rem_usize(numerator: usize, denominator: usize) -> DivisionUsize {
    if primitive_eq_usize(denominator, 0usize) {
        return DivisionUsize::DivisionByZero;
    } else {
        return DivisionUsize::Value(primitive_rem_usize(numerator, denominator));
    }
}

pub fn gcd_usize(left: usize, right: usize) -> usize {
    var a = left;
    var b = right;
    loop {
        if primitive_eq_usize(b, 0usize) {
            return a;
        }
        let remainder = primitive_rem_usize(a, b);
        a = b;
        b = remainder;
    }
}

pub fn lcm_usize(left: usize, right: usize) -> CheckedUsize {
    let divisor = gcd_usize(left, right);
    if primitive_eq_usize(divisor, 0usize) {
        return CheckedUsize::Value(0usize);
    }
    return checked_mul_usize(primitive_div_usize(left, divisor), right);
}

pub fn is_power_of_two_usize(value: usize) -> bool {
    if primitive_eq_usize(value, 0usize) {
        return false;
    }
    let previous = primitive_sub_usize(value, 1usize);
    return primitive_eq_usize(primitive_and_usize(value, previous), 0usize);
}

pub fn floor_power_of_two_usize(value: usize) -> usize {
    if primitive_eq_usize(value, 0usize) {
        return 0usize;
    }
    var power = 1usize;
    var remaining = value;
    loop {
        if primitive_lt_usize(remaining, 2usize) {
            return power;
        }
        power = primitive_add_usize(power, power);
        remaining = primitive_div_usize(remaining, 2usize);
    }
}

pub fn ceil_power_of_two_usize(value: usize) -> CheckedUsize {
    if primitive_eq_usize(value, 0usize) {
        return CheckedUsize::Value(1usize);
    }
    let power = floor_power_of_two_usize(value);
    if primitive_eq_usize(power, value) {
        return CheckedUsize::Value(power);
    } else {
        return checked_add_usize(power, power);
    }
}

pub fn sqrt_usize(value: usize) -> usize {
    return primitive_unpack_scalar[usize](sqrt_u64(primitive_pack_scalar[usize](value)));
}

pub fn powi_usize(base: usize, exponent: usize) -> CheckedUsize {
    match powi_u64(primitive_pack_scalar[usize](base), primitive_pack_scalar[usize](exponent)) {
        .Value(value) {
            let maximum = primitive_sub_usize(0usize, 1usize);
            if primitive_lt_u64(primitive_pack_scalar[usize](maximum), value) {
                return CheckedUsize::Overflow;
            } else {
                return CheckedUsize::Value(primitive_unpack_scalar[usize](value));
            }
        }
        .Overflow { return CheckedUsize::Overflow; }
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
    return primitive_eq_f32(left, right);
}

pub fn lt_f32(left: f32, right: f32) -> bool {
    return primitive_lt_f32(left, right);
}

pub fn is_nan_f32(value: f32) -> bool {
    if eq_f32(value, value) {
        return false;
    } else {
        return true;
    }
}

pub fn clamp_f32(value: f32, lower: f32, upper: f32) -> f32 {
    if is_nan_f32(value) { return value; }
    if is_nan_f32(lower) { return lower; }
    if is_nan_f32(upper) { return upper; }
    if lt_f32(upper, lower) { return lower; }
    if lt_f32(value, lower) { return lower; }
    if lt_f32(upper, value) { return upper; }
    return value;
}

pub fn abs_f32(value: f32) -> f32 effects(foreign) {
    return unsafe { ak_std_math_abs_f32(value) };
}

pub fn round_f32(value: f32) -> f32 effects(foreign) {
    return unsafe { ak_std_math_round_f32(value) };
}

pub fn ceil_f32(value: f32) -> f32 effects(foreign) {
    return unsafe { ak_std_math_ceil_f32(value) };
}

pub fn floor_f32(value: f32) -> f32 effects(foreign) {
    return unsafe { ak_std_math_floor_f32(value) };
}

pub fn trunc_f32(value: f32) -> f32 effects(foreign) {
    return unsafe { ak_std_math_trunc_f32(value) };
}

pub fn sqrt_f32(value: f32) -> f32 effects(foreign) {
    return unsafe { ak_std_math_sqrt_f32(value) };
}

pub fn sin_f32(value: f32) -> f32 effects(foreign) {
    return unsafe { ak_std_math_sin_f32(value) };
}

pub fn cos_f32(value: f32) -> f32 effects(foreign) {
    return unsafe { ak_std_math_cos_f32(value) };
}

pub fn tan_f32(value: f32) -> f32 effects(foreign) {
    return unsafe { ak_std_math_tan_f32(value) };
}

pub fn asin_f32(value: f32) -> f32 effects(foreign) {
    return unsafe { ak_std_math_asin_f32(value) };
}

pub fn acos_f32(value: f32) -> f32 effects(foreign) {
    return unsafe { ak_std_math_acos_f32(value) };
}

pub fn atan_f32(value: f32) -> f32 effects(foreign) {
    return unsafe { ak_std_math_atan_f32(value) };
}

pub fn sinh_f32(value: f32) -> f32 effects(foreign) {
    return unsafe { ak_std_math_sinh_f32(value) };
}

pub fn cosh_f32(value: f32) -> f32 effects(foreign) {
    return unsafe { ak_std_math_cosh_f32(value) };
}

pub fn tanh_f32(value: f32) -> f32 effects(foreign) {
    return unsafe { ak_std_math_tanh_f32(value) };
}

pub fn exp_f32(value: f32) -> f32 effects(foreign) {
    return unsafe { ak_std_math_exp_f32(value) };
}

pub fn exp2_f32(value: f32) -> f32 effects(foreign) {
    return unsafe { ak_std_math_exp2_f32(value) };
}

pub fn expm1_f32(value: f32) -> f32 effects(foreign) {
    return unsafe { ak_std_math_expm1_f32(value) };
}

pub fn ln_f32(value: f32) -> f32 effects(foreign) {
    return unsafe { ak_std_math_ln_f32(value) };
}

pub fn log2_f32(value: f32) -> f32 effects(foreign) {
    return unsafe { ak_std_math_log2_f32(value) };
}

pub fn log10_f32(value: f32) -> f32 effects(foreign) {
    return unsafe { ak_std_math_log10_f32(value) };
}

pub fn log1p_f32(value: f32) -> f32 effects(foreign) {
    return unsafe { ak_std_math_log1p_f32(value) };
}

pub fn atan2_f32(y: f32, x: f32) -> f32 effects(foreign) {
    return unsafe { ak_std_math_atan2_f32(y, x) };
}

pub fn pow_f32(base: f32, exponent: f32) -> f32 effects(foreign) {
    return unsafe { ak_std_math_pow_f32(base, exponent) };
}

pub fn log_f32(base: f32, value: f32) -> f32 effects(foreign) {
    return unsafe { ak_std_math_log_f32(base, value) };
}

pub fn is_inf_f32(value: f32) -> bool effects(foreign) {
    return primitive_eq_u32(unsafe { ak_std_math_is_inf_f32(value) }, 1u32);
}

pub fn signbit_f32(value: f32) -> bool effects(foreign) {
    return primitive_eq_u32(unsafe { ak_std_math_signbit_f32(value) }, 1u32);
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
    return primitive_eq_f64(left, right);
}

pub fn lt_f64(left: f64, right: f64) -> bool {
    return primitive_lt_f64(left, right);
}

pub fn is_nan_f64(value: f64) -> bool {
    if eq_f64(value, value) {
        return false;
    } else {
        return true;
    }
}

pub fn clamp_f64(value: f64, lower: f64, upper: f64) -> f64 {
    if is_nan_f64(value) { return value; }
    if is_nan_f64(lower) { return lower; }
    if is_nan_f64(upper) { return upper; }
    if lt_f64(upper, lower) { return lower; }
    if lt_f64(value, lower) { return lower; }
    if lt_f64(upper, value) { return upper; }
    return value;
}

pub fn abs_f64(value: f64) -> f64 effects(foreign) {
    return unsafe { ak_std_math_abs_f64(value) };
}

pub fn round_f64(value: f64) -> f64 effects(foreign) {
    return unsafe { ak_std_math_round_f64(value) };
}

pub fn ceil_f64(value: f64) -> f64 effects(foreign) {
    return unsafe { ak_std_math_ceil_f64(value) };
}

pub fn floor_f64(value: f64) -> f64 effects(foreign) {
    return unsafe { ak_std_math_floor_f64(value) };
}

pub fn trunc_f64(value: f64) -> f64 effects(foreign) {
    return unsafe { ak_std_math_trunc_f64(value) };
}

pub fn sqrt_f64(value: f64) -> f64 effects(foreign) {
    return unsafe { ak_std_math_sqrt_f64(value) };
}

pub fn sin_f64(value: f64) -> f64 effects(foreign) {
    return unsafe { ak_std_math_sin_f64(value) };
}

pub fn cos_f64(value: f64) -> f64 effects(foreign) {
    return unsafe { ak_std_math_cos_f64(value) };
}

pub fn tan_f64(value: f64) -> f64 effects(foreign) {
    return unsafe { ak_std_math_tan_f64(value) };
}

pub fn asin_f64(value: f64) -> f64 effects(foreign) {
    return unsafe { ak_std_math_asin_f64(value) };
}

pub fn acos_f64(value: f64) -> f64 effects(foreign) {
    return unsafe { ak_std_math_acos_f64(value) };
}

pub fn atan_f64(value: f64) -> f64 effects(foreign) {
    return unsafe { ak_std_math_atan_f64(value) };
}

pub fn sinh_f64(value: f64) -> f64 effects(foreign) {
    return unsafe { ak_std_math_sinh_f64(value) };
}

pub fn cosh_f64(value: f64) -> f64 effects(foreign) {
    return unsafe { ak_std_math_cosh_f64(value) };
}

pub fn tanh_f64(value: f64) -> f64 effects(foreign) {
    return unsafe { ak_std_math_tanh_f64(value) };
}

pub fn exp_f64(value: f64) -> f64 effects(foreign) {
    return unsafe { ak_std_math_exp_f64(value) };
}

pub fn exp2_f64(value: f64) -> f64 effects(foreign) {
    return unsafe { ak_std_math_exp2_f64(value) };
}

pub fn expm1_f64(value: f64) -> f64 effects(foreign) {
    return unsafe { ak_std_math_expm1_f64(value) };
}

pub fn ln_f64(value: f64) -> f64 effects(foreign) {
    return unsafe { ak_std_math_ln_f64(value) };
}

pub fn log2_f64(value: f64) -> f64 effects(foreign) {
    return unsafe { ak_std_math_log2_f64(value) };
}

pub fn log10_f64(value: f64) -> f64 effects(foreign) {
    return unsafe { ak_std_math_log10_f64(value) };
}

pub fn log1p_f64(value: f64) -> f64 effects(foreign) {
    return unsafe { ak_std_math_log1p_f64(value) };
}

pub fn atan2_f64(y: f64, x: f64) -> f64 effects(foreign) {
    return unsafe { ak_std_math_atan2_f64(y, x) };
}

pub fn pow_f64(base: f64, exponent: f64) -> f64 effects(foreign) {
    return unsafe { ak_std_math_pow_f64(base, exponent) };
}

pub fn log_f64(base: f64, value: f64) -> f64 effects(foreign) {
    return unsafe { ak_std_math_log_f64(base, value) };
}

pub fn is_inf_f64(value: f64) -> bool effects(foreign) {
    return primitive_eq_u32(unsafe { ak_std_math_is_inf_f64(value) }, 1u32);
}

pub fn signbit_f64(value: f64) -> bool effects(foreign) {
    return primitive_eq_u32(unsafe { ak_std_math_signbit_f64(value) }, 1u32);
}
