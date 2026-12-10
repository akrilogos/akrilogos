use std::num::eq_u32;
use std::thread::ParallelThread;
use std::thread::parallel_u32;

fn increment['r](value: &'r mut u32) -> unit {
    *value = add_wrapping_u32(*value, 1);
    return unit;
}

fn run() -> u32 effects(block, foreign, nondeterministic, spawn, sync) {
    var left = 10u32;
    var right = 20u32;
    match parallel_u32(&increment, borrow_mut(left), borrow_mut(right)) {
        .Completed { return 1; }
        .Failed(error) { if eq_u32(error, 0u32) { return 2; } }
    }
    if !eq_u32(left, 10u32) or !eq_u32(right, 20u32) { return 3; }
    match parallel_u32(&increment, borrow_mut(left), borrow_mut(right)) {
        .Completed {}
        .Failed(error) { return 4; }
    }
    if !eq_u32(left, 11u32) or !eq_u32(right, 21u32) { return 5; }
    return 0;
}

fn main() -> u32 effects(block, foreign, nondeterministic, spawn, sync) {
    return run();
}
