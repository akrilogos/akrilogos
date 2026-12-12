use std::bytes::system_allocator;
use std::bytes::release_allocator;
use std::bytes::empty_byte_buffer;
use std::bytes::release_byte_buffer;
use std::bytes::resize_bytes;
use std::num::eq_u32;
use std::num::eq_u64;
extern "c" fn start(path: Str, callback: CBufferCallback) -> own Native[Worker] effects(allocate, foreign, sync);
extern "c" fn ready['r](worker: &'r Native[Worker]) -> u32 effects(foreign);
extern "c" fn read_records['w, 'b, 'n](worker: &'w mut Native[Worker], data: &'b mut [u8], records: &'n mut u64) -> u32 effects(block, foreign, sync);
extern "c" fn finish(worker: own Native[Worker]) -> unit effects(block, foreign, release, sync);
fn process['r](data: &'r mut [u8], records: u32, context: u64) -> u32 {
    if eq_u64(context, 4294967297u64) {
        if store_byte(data, view_len(data), 1u8) {
            return 0;
        }
        if store_byte(data, 7, 99u8) {
            return records;
        }
    }
    return 0;
}

fn main() -> u32 effects(allocate, block, foreign, release, sync) {
    let bad = unsafe { start("", &process) };
    let failed = unsafe { ready(borrow(bad)) };
    unsafe { finish(move(bad)) };
    if eq_u32(failed, 1) {
        return 1;
    }
    var worker = unsafe { start("文.bin", &process) };
    let allocator = system_allocator();
    var buffer = empty_byte_buffer();
    var count = 0u64;
    var status = 2u32;
    match resize_bytes(borrow_mut(buffer), borrow(allocator), 9, 0u8) {
        .Complete {
            region 'b {
                status = unsafe { read_records(borrow_mut(worker), view_bytes_mut['b](borrow_mut['b](buffer)), borrow_mut(count)) };
            }
        }
        .AllocationFailed {}
        .OutOfBounds {}
        .LimitExceeded {}
    }
    unsafe { finish(move(worker)) };
    release_byte_buffer(move(buffer));
    release_allocator(move(allocator));
    if eq_u64(count, 2u64) {
        return status;
    }
    return 3;
}
