use std::num::eq_u32;
use std::num::lt_u32;
use std::num::wrapping_add_u8;
use std::num::wrapping_add_u32;
// The benchmark adapter calls the first emitted function as @ak.0.
fn add_halves['r](view: &'r mut [u8], at: u32) -> bool {
    match split_bytes_mut(move(view), at) {
        .OutOfBounds {
            return false;
        }
        .Split(left, right) {
            let length = view_len(left);
            if eq_u32(length, view_len(right)) {} else {
                return false;
            }
            var index = 0u32;
            while lt_u32(index, length) {
                match load_byte(left, index) {
                    .Byte(a) {
                        match load_byte(right, index) {
                            .Byte(b) {
                                if store_byte(left, index, wrapping_add_u8(a, b)) {} else {
                                    return false;
                                }
                            }
                            .OutOfBounds {
                                return false;
                            }
                        }
                    }
                    .OutOfBounds {
                        return false;
                    }
                }
                index = wrapping_add_u32(index, 1u32);
            }
            return true;
        }
    }
}
