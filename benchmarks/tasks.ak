use std::num::wrapping_sub_u32;

async fn nested(allocator: TaskAllocator, depth: u32) -> u32 effects(allocate, release) {
    if less_u32(0, depth) {
        return start_task(allocator, nested(allocator, wrapping_sub_u32(depth, 1)), return 1).await;
    }
    yield;
    return depth;
}

async fn main(allocator: TaskAllocator) -> u32 effects(allocate, release) {
    var remaining = 100000;
    var status = 0;
    while less_u32(0, remaining) {
        status = start_task(allocator, nested(allocator, 8), return 1).await;
        if less_u32(0, status) { return status; }
        remaining = wrapping_sub_u32(remaining, 1);
    }
    return status;
}
