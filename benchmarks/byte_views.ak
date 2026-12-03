use std::bytes::ByteLoad;
use std::num::eq_u32;
use std::num::lt_u32;
use std::num::wrapping_add_u8;
use std::num::wrapping_add_u32;
// The benchmark adapter calls the first emitted function as @ak.0.
fn add_halves['r](view: &'r mut [u8], at: u32) -> bool {
    match split_bytes_mut(move(view), copy(at)) {
        OutOfBounds {
            return false;
        }
        Split(left, right) {
            let length: u32 = view_len(left);
            if eq_u32(copy(length), view_len(right)) {} else {
                return false;
            }
            var index: u32 = 0u32;
            loop {
                if lt_u32(copy(index), copy(length)) {} else {
                    return true;
                }
                match load_byte(left, copy(index)) {
                    ByteLoad::Byte(a) {
                        match load_byte(right, copy(index)) {
                            ByteLoad::Byte(b) {
                                if store_byte(left, copy(index), wrapping_add_u8(copy(a), copy(b))) {} else {
                                    return false;
                                }
                            }
                            ByteLoad::OutOfBounds {
                                return false;
                            }
                        }
                    }
                    ByteLoad::OutOfBounds {
                        return false;
                    }
                }
                index = wrapping_add_u32(copy(index), 1u32);
            }
        }
    }
}
