use std::num::wrapping_mul_u32;
use std::num::wrapping_sub_u32;

// The runner exposes this first function through a benchmark-only LLVM wrapper.
fn kernel(case_id: u32, seed: u32, rounds: u32) -> u32 {
    if less_u32(copy(case_id), 1u32) {
        return prng(copy(seed), copy(rounds));
    } else {
        if less_u32(copy(case_id), 2u32) {
            return search(copy(seed), copy(rounds));
        } else {
            if less_u32(copy(case_id), 3u32) {
                return borrow_state(copy(seed), copy(rounds));
            } else {
                return tree_walk(copy(seed), copy(rounds));
            }
        }
    }
}

// One step of a wrapping linear congruential generator.
fn advance(state: u32) -> u32 {
    return add_wrapping_u32(wrapping_mul_u32(copy(state), 5u32), 1013904223u32);
}

fn prng(seed: u32, rounds: u32) -> u32 {
    var state: u32 = copy(seed);
    var remaining: u32 = copy(rounds);
    // Match the other kernels' 1024-step and 16-step affine transforms modulo 2^32.
    loop {
        if less_u32(copy(remaining), 1024u32) {
            break;
        } else {
            state = add_wrapping_u32(wrapping_mul_u32(copy(state), 689565697u32), 2145125376u32);
            remaining = wrapping_sub_u32(copy(remaining), 1024u32);
        }
    }
    loop {
        if less_u32(copy(remaining), 16u32) {
            break;
        } else {
            state = add_wrapping_u32(wrapping_mul_u32(copy(state), 2264035265u32), 237153808u32);
            remaining = wrapping_sub_u32(copy(remaining), 16u32);
        }
    }
    loop {
        if less_u32(0u32, copy(remaining)) {
            state = advance(copy(state));
            remaining = wrapping_sub_u32(copy(remaining), 1u32);
        } else {
            return copy(state);
        }
    }
}

// Unroll the bounded search so each exit has a constant attempt count.
fn search_round['r](state: &'r mut u32) -> u32 {
    var next: u32 = copy(*state);
    next = advance(copy(next));
    if less_u32(copy(next), 536870912u32) {
        *state = copy(next);
        return add_wrapping_u32(copy(next), 1u32);
    } else {
    }
    next = advance(copy(next));
    if less_u32(copy(next), 536870912u32) {
        *state = copy(next);
        return add_wrapping_u32(copy(next), 2u32);
    } else {
    }
    next = advance(copy(next));
    if less_u32(copy(next), 536870912u32) {
        *state = copy(next);
        return add_wrapping_u32(copy(next), 3u32);
    } else {
    }
    next = advance(copy(next));
    if less_u32(copy(next), 536870912u32) {
        *state = copy(next);
        return add_wrapping_u32(copy(next), 4u32);
    } else {
    }
    next = advance(copy(next));
    if less_u32(copy(next), 536870912u32) {
        *state = copy(next);
        return add_wrapping_u32(copy(next), 5u32);
    } else {
    }
    next = advance(copy(next));
    if less_u32(copy(next), 536870912u32) {
        *state = copy(next);
        return add_wrapping_u32(copy(next), 6u32);
    } else {
    }
    next = advance(copy(next));
    if less_u32(copy(next), 536870912u32) {
        *state = copy(next);
        return add_wrapping_u32(copy(next), 7u32);
    } else {
    }
    next = advance(copy(next));
    if less_u32(copy(next), 536870912u32) {
        *state = copy(next);
        return add_wrapping_u32(copy(next), 8u32);
    } else {
    }
    next = advance(copy(next));
    if less_u32(copy(next), 536870912u32) {
        *state = copy(next);
        return add_wrapping_u32(copy(next), 9u32);
    } else {
    }
    next = advance(copy(next));
    if less_u32(copy(next), 536870912u32) {
        *state = copy(next);
        return add_wrapping_u32(copy(next), 10u32);
    } else {
    }
    next = advance(copy(next));
    if less_u32(copy(next), 536870912u32) {
        *state = copy(next);
        return add_wrapping_u32(copy(next), 11u32);
    } else {
    }
    next = advance(copy(next));
    if less_u32(copy(next), 536870912u32) {
        *state = copy(next);
        return add_wrapping_u32(copy(next), 12u32);
    } else {
    }
    next = advance(copy(next));
    if less_u32(copy(next), 536870912u32) {
        *state = copy(next);
        return add_wrapping_u32(copy(next), 13u32);
    } else {
    }
    next = advance(copy(next));
    if less_u32(copy(next), 536870912u32) {
        *state = copy(next);
        return add_wrapping_u32(copy(next), 14u32);
    } else {
    }
    next = advance(copy(next));
    if less_u32(copy(next), 536870912u32) {
        *state = copy(next);
        return add_wrapping_u32(copy(next), 15u32);
    } else {
    }
    next = advance(copy(next));
    *state = copy(next);
    return add_wrapping_u32(copy(next), 16u32);
}

fn search(seed: u32, rounds: u32) -> u32 {
    var state: u32 = copy(seed);
    var checksum: u32 = copy(seed);
    var index: u32 = 0u32;
    loop {
        if less_u32(copy(index), copy(rounds)) {
            region 'step {
                let delta: u32 = search_round['step](borrow_mut['step](state));
                checksum = add_wrapping_u32(copy(checksum), copy(delta));
            }
            index = add_wrapping_u32(copy(index), 1u32);
        } else {
            return copy(checksum);
        }
    }
}

fn read_state['r, T: Copy](state: &'r T) -> T {
    return copy(*state);
}

fn choose(test: bool, yes: u32, no: u32) -> u32 {
    if copy(test) {
        return copy(yes);
    } else {
        return copy(no);
    }
}

fn mix_state['r](left: &'r mut u32, right: &'r mut u32, comptime flip: bool) -> unit {
    let next: u32 = advance(add_wrapping_u32(copy(*left), copy(*right)));
    if copy(flip) {
        *right = add_wrapping_u32(copy(next), copy(*left));
        *left = copy(next);
    } else {
        *left = add_wrapping_u32(copy(next), copy(*right));
        *right = copy(next);
    }
    return unit;
}

fn borrow_state(seed: u32, rounds: u32) -> u32 {
    var left: u32 = copy(seed);
    var right: u32 = 2654435769u32;
    var index: u32 = 0u32;
    loop {
        if less_u32(copy(index), copy(rounds)) {
            var previous: u32 = 0u32;
            region 'read {
                previous = read_state['read, u32](borrow['read](left));
            }
            region 'write {
                if less_u32(copy(previous), 2147483648u32) {
                    mix_state['write](borrow_mut['write](left), borrow_mut['write](right), comptime false);
                } else {
                    mix_state['write](borrow_mut['write](left), borrow_mut['write](right), comptime true);
                }
            }
            index = add_wrapping_u32(copy(index), 1u32);
        } else {
            return add_wrapping_u32(copy(left), copy(right));
        }
    }
}

// Right children add the seed offset before advance, equivalent to adding
// 5 * 2654435769 modulo 2^32 to the left child state. Depth 7 is all leaves.
// At depths 4–6, select away the child sum when the node is pruned.
fn visit_depth_6(state: u32) -> u32 {
    let left_leaf: u32 = advance(copy(state));
    let right_leaf: u32 = add_wrapping_u32(copy(left_leaf), 387276957u32);
    let leaves: u32 = add_wrapping_u32(copy(left_leaf), copy(right_leaf));
    let children: u32 = choose(less_u32(copy(state), 536870912u32), 0u32, copy(leaves));
    return add_wrapping_u32(copy(state), copy(children));
}

fn visit_depth_5(state: u32) -> u32 {
    let left: u32 = advance(copy(state));
    let right: u32 = add_wrapping_u32(copy(left), 387276957u32);
    let children: u32 = add_wrapping_u32(visit_depth_6(copy(left)), visit_depth_6(copy(right)));
    return add_wrapping_u32(copy(state), choose(less_u32(copy(state), 536870912u32), 0u32, copy(children)));
}

fn visit_depth_0(state: u32) -> u32 {
    if less_u32(copy(state), 536870912u32) {
        return copy(state);
    } else {
        let left_state: u32 = advance(copy(state));
        let right_state: u32 = add_wrapping_u32(copy(left_state), 387276957u32);
        let left: u32 = visit_depth_1(copy(left_state));
        let right: u32 = visit_depth_1(copy(right_state));
        return add_wrapping_u32(add_wrapping_u32(copy(state), copy(left)), copy(right));
    }
}

fn visit_depth_1(state: u32) -> u32 {
    if less_u32(copy(state), 536870912u32) {
        return copy(state);
    } else {
        let left_state: u32 = advance(copy(state));
        let right_state: u32 = add_wrapping_u32(copy(left_state), 387276957u32);
        let left: u32 = visit_depth_2(copy(left_state));
        let right: u32 = visit_depth_2(copy(right_state));
        return add_wrapping_u32(add_wrapping_u32(copy(state), copy(left)), copy(right));
    }
}

fn visit_depth_2(state: u32) -> u32 {
    if less_u32(copy(state), 536870912u32) {
        return copy(state);
    } else {
        let left_state: u32 = advance(copy(state));
        let right_state: u32 = add_wrapping_u32(copy(left_state), 387276957u32);
        let left: u32 = visit_depth_3(copy(left_state));
        let right: u32 = visit_depth_3(copy(right_state));
        return add_wrapping_u32(add_wrapping_u32(copy(state), copy(left)), copy(right));
    }
}

fn visit_depth_3(state: u32) -> u32 {
    if less_u32(copy(state), 536870912u32) {
        return copy(state);
    } else {
        let left_state: u32 = advance(copy(state));
        let right_state: u32 = add_wrapping_u32(copy(left_state), 387276957u32);
        let left: u32 = visit_depth_4(copy(left_state));
        let right: u32 = visit_depth_4(copy(right_state));
        return add_wrapping_u32(add_wrapping_u32(copy(state), copy(left)), copy(right));
    }
}

fn visit_depth_4(state: u32) -> u32 {
    let left_state: u32 = advance(copy(state));
    let right_state: u32 = add_wrapping_u32(copy(left_state), 387276957u32);
    let left: u32 = visit_depth_5(copy(left_state));
    let right: u32 = visit_depth_5(copy(right_state));
    let children: u32 = add_wrapping_u32(copy(left), copy(right));
    return add_wrapping_u32(copy(state), choose(less_u32(copy(state), 536870912u32), 0u32, copy(children)));
}

fn tree_walk(seed: u32, rounds: u32) -> u32 {
    var state: u32 = copy(seed);
    var index: u32 = 0u32;
    loop {
        if less_u32(copy(index), copy(rounds)) {
            state = visit_depth_0(advance(copy(state)));
            index = add_wrapping_u32(copy(index), 1u32);
        } else {
            return copy(state);
        }
    }
}
