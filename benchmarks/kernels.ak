use std::num::wrapping_mul_u32;
use std::num::wrapping_sub_u32;
// The runner exposes this first function through a benchmark-only LLVM wrapper.
fn kernel(case_id: u32, seed: u32, rounds: u32) -> u32 {
    if less_u32(case_id, 1) {
        return prng(seed, rounds);
    } else if less_u32(case_id, 2) {
        return search(seed, rounds);
    } else if less_u32(case_id, 3) {
        return borrow_state(seed, rounds);
    } else {
        return tree_walk(seed, rounds);
    }
}
// One step of a wrapping linear congruential generator.
fn advance(state: u32) -> u32 {
    return add_wrapping_u32(wrapping_mul_u32(state, 5), 1_013_904_223);
}

fn prng(seed: u32, rounds: u32) -> u32 {
    var state = seed;
    var remaining = rounds;
    // Match the other kernels' 1024-step and 16-step affine transforms modulo 2^32.
    while !less_u32(remaining, 1_024) {
        state = add_wrapping_u32(wrapping_mul_u32(state, 689_565_697), 2_145_125_376);
        remaining = wrapping_sub_u32(remaining, 1_024);
    }
    while !less_u32(remaining, 16) {
        state = add_wrapping_u32(wrapping_mul_u32(state, 2_264_035_265), 237_153_808);
        remaining = wrapping_sub_u32(remaining, 16);
    }
    while less_u32(0, remaining) {
        state = advance(state);
        remaining = wrapping_sub_u32(remaining, 1);
    }
    return state;
}
// Unroll the bounded search so each exit has a constant attempt count.
fn search_round['r](state: &'r mut u32) -> u32 {
    var next = *state;
    comptime for attempt in 1..16 {
        next = advance(next);
        if less_u32(next, 536_870_912) {
            *state = next;
            return add_wrapping_u32(next, attempt);
        }
    }
    next = advance(next);
    *state = next;
    return add_wrapping_u32(next, 16);
}

fn search(seed: u32, rounds: u32) -> u32 {
    var state = seed;
    var checksum = seed;
    var index = 0;
    while less_u32(index, rounds) {
        region 'step {
            let delta = search_round(borrow_mut['step](state));
            checksum = add_wrapping_u32(checksum, delta);
        }
        index = add_wrapping_u32(index, 1);
    }
    return checksum;
}

fn read_state['r, T: Copy](state: &'r T) -> T {
    return *state;
}

fn mix_state['r](left: &'r mut u32, right: &'r mut u32, comptime flip: bool) -> unit {
    let next = advance(add_wrapping_u32(*left, *right));
    if flip {
        *right = add_wrapping_u32(next, *left);
        *left = next;
    } else {
        *left = add_wrapping_u32(next, *right);
        *right = next;
    }
    return unit;
}

fn borrow_state(seed: u32, rounds: u32) -> u32 {
    var left = seed;
    var right = 2_654_435_769;
    var index = 0;
    while less_u32(index, rounds) {
        var previous = 0;
        region 'read {
            previous = read_state(borrow['read](left));
        }
        region 'write {
            if less_u32(previous, 2_147_483_648) {
                mix_state(borrow_mut['write](left), borrow_mut['write](right), false);
            } else {
                mix_state(borrow_mut['write](left), borrow_mut['write](right), true);
            }
        }
        index = add_wrapping_u32(index, 1);
    }
    return add_wrapping_u32(left, right);
}
// Specialize each depth. At depths 4–6 select away the children if pruned.
fn visit(comptime depth: u32, state: u32) -> u32 {
    if less_u32(depth, 4) and less_u32(state, 536_870_912) {
        return state;
    }
    let left = advance(state);
    let right = add_wrapping_u32(left, 387_276_957);
    let children = if less_u32(depth, 6) { add_wrapping_u32(visit(add_wrapping_u32(depth, 1), left), visit(add_wrapping_u32(depth, 1), right)) } else { add_wrapping_u32(left, right) };
    return add_wrapping_u32(state, if less_u32(depth, 4) or !less_u32(state, 536_870_912) { children } else { 0 });
}

fn tree_walk(seed: u32, rounds: u32) -> u32 {
    var state = seed;
    var index = 0;
    while less_u32(index, rounds) {
        state = visit(0, advance(state));
        index = add_wrapping_u32(index, 1);
    }
    return state;
}
