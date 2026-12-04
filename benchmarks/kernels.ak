use std::num::wrapping_mul_u32;
use std::num::wrapping_sub_u32;

// The runner exposes this first function through a benchmark-only LLVM wrapper.
fn kernel(case_id: u32, seed: u32, rounds: u32) -> u32 {
    if less_u32(case_id, 1u32) {
        return prng(seed, rounds);
    } else if less_u32(case_id, 2u32) {
        return search(seed, rounds);
    } else if less_u32(case_id, 3u32) {
        return borrow_state(seed, rounds);
    } else {
        return tree_walk(seed, rounds);
    }
}

// One step of a wrapping linear congruential generator.
fn advance(state: u32) -> u32 {
    return add_wrapping_u32(wrapping_mul_u32(state, 5u32), 1013904223u32);
}

fn prng(seed: u32, rounds: u32) -> u32 {
    var state = seed;
    var remaining = rounds;
    // Match the other kernels' 1024-step and 16-step affine transforms modulo 2^32.
    loop {
        if less_u32(remaining, 1024u32) {
            break;
        } else {
            state = add_wrapping_u32(wrapping_mul_u32(state, 689565697u32), 2145125376u32);
            remaining = wrapping_sub_u32(remaining, 1024u32);
        }
    }
    loop {
        if less_u32(remaining, 16u32) {
            break;
        } else {
            state = add_wrapping_u32(wrapping_mul_u32(state, 2264035265u32), 237153808u32);
            remaining = wrapping_sub_u32(remaining, 16u32);
        }
    }
    while less_u32(0u32, remaining) {
        state = advance(state);
        remaining = wrapping_sub_u32(remaining, 1u32);
    }
    return state;
}

// Unroll the bounded search so each exit has a constant attempt count.
fn search_round['r](state: &'r mut u32) -> u32 {
    var next = copy(*state);
    next = advance(next);
    if less_u32(next, 536870912u32) {
        *state = next;
        return add_wrapping_u32(next, 1u32);
    }
    next = advance(next);
    if less_u32(next, 536870912u32) {
        *state = next;
        return add_wrapping_u32(next, 2u32);
    }
    next = advance(next);
    if less_u32(next, 536870912u32) {
        *state = next;
        return add_wrapping_u32(next, 3u32);
    }
    next = advance(next);
    if less_u32(next, 536870912u32) {
        *state = next;
        return add_wrapping_u32(next, 4u32);
    }
    next = advance(next);
    if less_u32(next, 536870912u32) {
        *state = next;
        return add_wrapping_u32(next, 5u32);
    }
    next = advance(next);
    if less_u32(next, 536870912u32) {
        *state = next;
        return add_wrapping_u32(next, 6u32);
    }
    next = advance(next);
    if less_u32(next, 536870912u32) {
        *state = next;
        return add_wrapping_u32(next, 7u32);
    }
    next = advance(next);
    if less_u32(next, 536870912u32) {
        *state = next;
        return add_wrapping_u32(next, 8u32);
    }
    next = advance(next);
    if less_u32(next, 536870912u32) {
        *state = next;
        return add_wrapping_u32(next, 9u32);
    }
    next = advance(next);
    if less_u32(next, 536870912u32) {
        *state = next;
        return add_wrapping_u32(next, 10u32);
    }
    next = advance(next);
    if less_u32(next, 536870912u32) {
        *state = next;
        return add_wrapping_u32(next, 11u32);
    }
    next = advance(next);
    if less_u32(next, 536870912u32) {
        *state = next;
        return add_wrapping_u32(next, 12u32);
    }
    next = advance(next);
    if less_u32(next, 536870912u32) {
        *state = next;
        return add_wrapping_u32(next, 13u32);
    }
    next = advance(next);
    if less_u32(next, 536870912u32) {
        *state = next;
        return add_wrapping_u32(next, 14u32);
    }
    next = advance(next);
    if less_u32(next, 536870912u32) {
        *state = next;
        return add_wrapping_u32(next, 15u32);
    }
    next = advance(next);
    *state = next;
    return add_wrapping_u32(next, 16u32);
}

fn search(seed: u32, rounds: u32) -> u32 {
    var state = seed;
    var checksum = seed;
    var index = 0u32;
    while less_u32(index, rounds) {
        region 'step {
            let delta = search_round['step](borrow_mut['step](state));
            checksum = add_wrapping_u32(checksum, delta);
        }
        index = add_wrapping_u32(index, 1u32);
    }
    return checksum;
}

fn read_state['r, T: Copy](state: &'r T) -> T {
    return copy(*state);
}

fn choose(test: bool, yes: u32, no: u32) -> u32 {
    if test {
        return yes;
    } else {
        return no;
    }
}

fn mix_state['r](left: &'r mut u32, right: &'r mut u32, comptime flip: bool) -> unit {
    let next = advance(add_wrapping_u32(copy(*left), copy(*right)));
    if flip {
        *right = add_wrapping_u32(next, copy(*left));
        *left = next;
    } else {
        *left = add_wrapping_u32(next, copy(*right));
        *right = next;
    }
    return unit;
}

fn borrow_state(seed: u32, rounds: u32) -> u32 {
    var left = seed;
    var right = 2654435769u32;
    var index = 0u32;
    while less_u32(index, rounds) {
        var previous = 0u32;
        region 'read {
            previous = read_state['read, u32](borrow['read](left));
        }
        region 'write {
            if less_u32(previous, 2147483648u32) {
                mix_state['write](borrow_mut['write](left), borrow_mut['write](right), comptime false);
            } else {
                mix_state['write](borrow_mut['write](left), borrow_mut['write](right), comptime true);
            }
        }
        index = add_wrapping_u32(index, 1u32);
    }
    return add_wrapping_u32(left, right);
}

// Right children add the seed offset before advance, equivalent to adding
// 5 * 2654435769 modulo 2^32 to the left child state. Depth 7 is all leaves.
// At depths 4–6, select away the child sum when the node is pruned.
fn visit_depth_6(state: u32) -> u32 {
    let left_leaf = advance(state);
    let right_leaf = add_wrapping_u32(left_leaf, 387276957u32);
    let leaves = add_wrapping_u32(left_leaf, right_leaf);
    let children = choose(less_u32(state, 536870912u32), 0u32, leaves);
    return add_wrapping_u32(state, children);
}

fn visit_depth_5(state: u32) -> u32 {
    let left = advance(state);
    let right = add_wrapping_u32(left, 387276957u32);
    let children = add_wrapping_u32(visit_depth_6(left), visit_depth_6(right));
    return add_wrapping_u32(state, choose(less_u32(state, 536870912u32), 0u32, children));
}

fn visit_depth_0(state: u32) -> u32 {
    if less_u32(state, 536870912u32) {
        return state;
    } else {
        let left_state = advance(state);
        let right_state = add_wrapping_u32(left_state, 387276957u32);
        let left = visit_depth_1(left_state);
        let right = visit_depth_1(right_state);
        return add_wrapping_u32(add_wrapping_u32(state, left), right);
    }
}

fn visit_depth_1(state: u32) -> u32 {
    if less_u32(state, 536870912u32) {
        return state;
    } else {
        let left_state = advance(state);
        let right_state = add_wrapping_u32(left_state, 387276957u32);
        let left = visit_depth_2(left_state);
        let right = visit_depth_2(right_state);
        return add_wrapping_u32(add_wrapping_u32(state, left), right);
    }
}

fn visit_depth_2(state: u32) -> u32 {
    if less_u32(state, 536870912u32) {
        return state;
    } else {
        let left_state = advance(state);
        let right_state = add_wrapping_u32(left_state, 387276957u32);
        let left = visit_depth_3(left_state);
        let right = visit_depth_3(right_state);
        return add_wrapping_u32(add_wrapping_u32(state, left), right);
    }
}

fn visit_depth_3(state: u32) -> u32 {
    if less_u32(state, 536870912u32) {
        return state;
    } else {
        let left_state = advance(state);
        let right_state = add_wrapping_u32(left_state, 387276957u32);
        let left = visit_depth_4(left_state);
        let right = visit_depth_4(right_state);
        return add_wrapping_u32(add_wrapping_u32(state, left), right);
    }
}

fn visit_depth_4(state: u32) -> u32 {
    let left_state = advance(state);
    let right_state = add_wrapping_u32(left_state, 387276957u32);
    let left = visit_depth_5(left_state);
    let right = visit_depth_5(right_state);
    let children = add_wrapping_u32(left, right);
    return add_wrapping_u32(state, choose(less_u32(state, 536870912u32), 0u32, children));
}

fn tree_walk(seed: u32, rounds: u32) -> u32 {
    var state = seed;
    var index = 0u32;
    while less_u32(index, rounds) {
        state = visit_depth_0(advance(state));
        index = add_wrapping_u32(index, 1u32);
    }
    return state;
}
