#[no_mangle]
pub extern "C" fn akrilogos_benchmark(case_id: u32, seed: u32, rounds: u32) -> u32 {
    match case_id {
        0 => prng(seed, rounds),
        1 => search(seed, rounds),
        2 => borrow_state(seed, rounds),
        _ => tree_walk(seed, rounds),
    }
}

fn advance(state: u32) -> u32 {
    state.wrapping_mul(5).wrapping_add(1_013_904_223)
}

fn prng(seed: u32, mut rounds: u32) -> u32 {
    let mut state = seed;
    // Compose fixed blocks of the affine recurrence modulo 2^32.
    while rounds >= 1024 {
        state = state.wrapping_mul(689_565_697).wrapping_add(2_145_125_376);
        rounds -= 1024;
    }
    while rounds >= 16 {
        state = state.wrapping_mul(2_264_035_265).wrapping_add(237_153_808);
        rounds -= 16;
    }
    for _ in 0..rounds {
        state = advance(state);
    }
    state
}

#[inline(always)]
fn search_round(state: &mut u32) -> u32 {
    let mut next = *state;
    // Each unrolled exit has a constant attempt count.
    macro_rules! try_step {
        ($attempt:literal) => {
            next = advance(next);
            if next < 536_870_912 {
                *state = next;
                return next.wrapping_add($attempt);
            }
        };
    }
    try_step!(1);
    try_step!(2);
    try_step!(3);
    try_step!(4);
    try_step!(5);
    try_step!(6);
    try_step!(7);
    try_step!(8);
    try_step!(9);
    try_step!(10);
    try_step!(11);
    try_step!(12);
    try_step!(13);
    try_step!(14);
    try_step!(15);
    next = advance(next);
    *state = next;
    next.wrapping_add(16)
}

fn search(seed: u32, rounds: u32) -> u32 {
    let mut state = seed;
    let mut checksum = seed;
    for _ in 0..rounds {
        checksum = checksum.wrapping_add(search_round(&mut state));
    }
    checksum
}

fn read_state<T: Copy>(state: &T) -> T {
    *state
}

fn mix_state<const FLIP: bool>(left: &mut u32, right: &mut u32) {
    let next = advance(left.wrapping_add(*right));
    if FLIP {
        *right = next.wrapping_add(*left);
        *left = next;
    } else {
        *left = next.wrapping_add(*right);
        *right = next;
    }
}

fn borrow_state(seed: u32, rounds: u32) -> u32 {
    let mut left = seed;
    let mut right = 2_654_435_769;
    for _ in 0..rounds {
        if read_state(&left) < 2_147_483_648 {
            mix_state::<false>(&mut left, &mut right);
        } else {
            mix_state::<true>(&mut left, &mut right);
        }
    }
    left.wrapping_add(right)
}

// Right children add the seed offset before advance, equivalent to adding
// 5 * 2_654_435_769 modulo 2^32 to the left child state. Depth 7 is all leaves.
// At depths 4–6, select away the child sum when the node is pruned.
fn visit_depth_6(state: u32) -> u32 {
    let left_leaf = advance(state);
    let right_leaf = left_leaf.wrapping_add(387_276_957);
    let children = left_leaf.wrapping_add(right_leaf);
    state.wrapping_add(if state < 536_870_912 { 0 } else { children })
}

fn visit_depth_5(state: u32) -> u32 {
    let left = advance(state);
    let right = left.wrapping_add(387_276_957);
    let children = visit_depth_6(left).wrapping_add(visit_depth_6(right));
    state.wrapping_add(if state < 536_870_912 { 0 } else { children })
}

fn visit_depth_0(state: u32) -> u32 {
    if state < 536_870_912 {
        return state;
    }
    let left = advance(state);
    let right = left.wrapping_add(387_276_957);
    state
        .wrapping_add(visit_depth_1(left))
        .wrapping_add(visit_depth_1(right))
}

fn visit_depth_1(state: u32) -> u32 {
    if state < 536_870_912 {
        return state;
    }
    let left = advance(state);
    let right = left.wrapping_add(387_276_957);
    state
        .wrapping_add(visit_depth_2(left))
        .wrapping_add(visit_depth_2(right))
}

fn visit_depth_2(state: u32) -> u32 {
    if state < 536_870_912 {
        return state;
    }
    let left = advance(state);
    let right = left.wrapping_add(387_276_957);
    state
        .wrapping_add(visit_depth_3(left))
        .wrapping_add(visit_depth_3(right))
}

fn visit_depth_3(state: u32) -> u32 {
    if state < 536_870_912 {
        return state;
    }
    let left = advance(state);
    let right = left.wrapping_add(387_276_957);
    state
        .wrapping_add(visit_depth_4(left))
        .wrapping_add(visit_depth_4(right))
}

fn visit_depth_4(state: u32) -> u32 {
    let left = advance(state);
    let right = left.wrapping_add(387_276_957);
    let children = visit_depth_5(left).wrapping_add(visit_depth_5(right));
    state.wrapping_add(if state < 536_870_912 { 0 } else { children })
}

fn tree_walk(seed: u32, rounds: u32) -> u32 {
    let mut state = seed;
    for _ in 0..rounds {
        state = visit_depth_0(advance(state));
    }
    state
}

#[cfg(benchmark_footprint)]
fn main() {
    extern "C" {
        fn benchmark_process() -> std::ffi::c_int;
    }

    // The linked C driver handles the same I/O for both executables.
    let status = unsafe { benchmark_process() };
    if status != 0 {
        std::process::exit(status);
    }
}
