use std::bytes::ByteLoad;
use std::num::eq_u8;
use std::num::eq_u32;
pub fn write_three['r](first: &'r mut [u8], second: &'r mut [u8], third: &'r mut [u8]) -> bool {
    if !eq_u32(view_len(first), 1) {
        return false;
    }
    if !eq_u32(view_len(second), 1) {
        return false;
    }
    if !eq_u32(view_len(third), 2) {
        return false;
    }
    if !store_byte(first, 0, 11) {
        return false;
    }
    if !store_byte(second, 0, 22) {
        return false;
    }
    if !store_byte(third, 0, 33) {
        return false;
    }
    match load_byte(third, 0) {
        .Byte(value) {
            return eq_u8(value, 33);
        }
        .OutOfBounds {
            return false;
        }
    }
}

pub fn empty['r](view: &'r mut [u8]) -> bool {
    if !eq_u32(view_len(view), 0) {
        return false;
    }
    if store_byte(view, 0, 7) {
        return false;
    } else {}
    match load_byte(view, 0) {
        .Byte(value) {
            return false;
        }
        .OutOfBounds {
            return true;
        }
    }
}

fn index['r](flag: &'r mut u32) -> u32 {
    *flag = 1;
    return 4;
}

fn value['r](flag: &'r mut u32) -> u8 {
    if eq_u32(*flag, 1) {
        *flag = 2;
    } else {
        *flag = 3;
    }
    return 99;
}

pub fn check_bounds['r](view: &'r mut [u8]) -> bool {
    var flag: u32 = 0;
    region 'eval {
        if store_byte(view, index(borrow_mut['eval](flag)), value(borrow_mut['eval](flag))) {
            return false;
        } else {}
    }
    if !eq_u32(flag, 2) {
        return false;
    }
    match load_byte(view, view_len(view)) {
        .Byte(byte) {
            return false;
        }
        .OutOfBounds {
            return true;
        }
    }
}
