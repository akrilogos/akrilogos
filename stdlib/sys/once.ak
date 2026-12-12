use std::_raw::at;
use std::_raw::get32;
use std::_raw::put32;
use std::_os::os_wait;
use std::_os::os_wake;

// Two process-lifetime initialization records, for the HTTPS backend
// and Winsock. Each consists of a lock word and the published result.
extern "builtin" fn raw_once() -> u64;
extern "builtin" fn raw_try_lock(p: u64) -> bool effects(foreign);
extern "builtin" fn raw_exchange(p: u64, value: u32) -> u32 effects(foreign);

pub fn acquire(winsock: bool) -> u64 effects(block, foreign, io, nondeterministic) {
    let record = at(unsafe { raw_once() }, if winsock { 8 } else { 0 });
    if !unsafe { raw_try_lock(record) } {
        while !primitive_eq_u32(unsafe { raw_exchange(record, 2) }, 0) {
            os_wait(record);
        }
    }
    return record;
}

pub fn initialized(record: u64) -> bool {
    return primitive_eq_u32(get32(at(record, 4)), 1);
}

pub fn publish(record: u64, success: bool) -> unit effects(block, foreign, io, nondeterministic) {
    if success { put32(at(record, 4), 1); }
    if primitive_eq_u32(unsafe { raw_exchange(record, 0) }, 2) { os_wake(record); }
    return unit;
}
