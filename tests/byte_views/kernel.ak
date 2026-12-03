use std::bytes::ByteLoad;
use std::num::eq_u8;
use std::num::eq_u32;
pub fn write_three['r](first: &'r mut [u8], second: &'r mut [u8], third: &'r mut [u8]) -> bool {
    if eq_u32(view_len(first), 1u32) {} else {
        return false;
    }
    if eq_u32(view_len(second), 1u32) {} else {
        return false;
    }
    if eq_u32(view_len(third), 2u32) {} else {
        return false;
    }
    if store_byte(first, 0u32, 11u8) {} else {
        return false;
    }
    if store_byte(second, 0u32, 22u8) {} else {
        return false;
    }
    if store_byte(third, 0u32, 33u8) {} else {
        return false;
    }
    match load_byte(third, 0u32) {
        ByteLoad::Byte(value) {
            return eq_u8(copy(value), 33u8);
        }
        ByteLoad::OutOfBounds {
            return false;
        }
    }
}

pub fn empty['r](view: &'r mut [u8]) -> bool {
    if eq_u32(view_len(view), 0u32) {} else {
        return false;
    }
    if store_byte(view, 0u32, 7u8) {
        return false;
    } else {}
    match load_byte(view, 0u32) {
        ByteLoad::Byte(value) {
            return false;
        }
        ByteLoad::OutOfBounds {
            return true;
        }
    }
}

fn index['r](flag: &'r mut u32) -> u32 {
    *flag = 1u32;
    return 4u32;
}

fn value['r](flag: &'r mut u32) -> u8 {
    if eq_u32(copy(*flag), 1u32) {
        *flag = 2u32;
    } else {
        *flag = 3u32;
    }
    return 99u8;
}

pub fn check_bounds['r](view: &'r mut [u8]) -> bool {
    var flag: u32 = 0u32;
    region 'eval {
        if store_byte(view, index['eval](borrow_mut['eval](flag)), value['eval](borrow_mut['eval](flag))) {
            return false;
        } else {}
    }
    if eq_u32(copy(flag), 2u32) {} else {
        return false;
    }
    match load_byte(view, view_len(view)) {
        ByteLoad::Byte(byte) {
            return false;
        }
        ByteLoad::OutOfBounds {
            return true;
        }
    }
}
