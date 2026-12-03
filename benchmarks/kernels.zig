export fn akrilogos_benchmark(case_id: u32, seed: u32, rounds: u32) u32 {
    return switch (case_id) {
        0 => prng(seed, rounds),
        1 => search(seed, rounds),
        2 => borrowState(seed, rounds),
        else => treeWalk(seed, rounds),
    };
}

fn advance(state: u32) u32 {
    return state *% 5 +% 1_013_904_223;
}

fn prng(seed: u32, rounds: u32) u32 {
    var state = seed;
    var remaining = rounds;
    while (remaining >= 1024) : (remaining -= 1024) {
        state = state *% 689_565_697 +% 2_145_125_376;
    }
    while (remaining >= 16) : (remaining -= 16) {
        state = state *% 2_264_035_265 +% 237_153_808;
    }
    for (0..remaining) |_| {
        state = advance(state);
    }
    return state;
}

inline fn searchRound(state: *u32) u32 {
    var next = state.*;
    inline for (1..16) |attempt| {
        next = advance(next);
        if (next < 536_870_912) {
            state.* = next;
            return next +% @as(u32, @intCast(attempt));
        }
    }
    next = advance(next);
    state.* = next;
    return next +% 16;
}

fn search(seed: u32, rounds: u32) u32 {
    var state = seed;
    var checksum = seed;
    for (0..rounds) |_| {
        checksum +%= searchRound(&state);
    }
    return checksum;
}

fn mixState(left: *u32, right: *u32, comptime flip: bool) void {
    const next = advance(left.* +% right.*);
    if (flip) {
        right.* = next +% left.*;
        left.* = next;
    } else {
        left.* = next +% right.*;
        right.* = next;
    }
}

fn borrowState(seed: u32, rounds: u32) u32 {
    var left = seed;
    var right: u32 = 2_654_435_769;
    for (0..rounds) |_| {
        if (left < 2_147_483_648) {
            mixState(&left, &right, false);
        } else {
            mixState(&left, &right, true);
        }
    }
    return left +% right;
}

// Specialize each depth. At depths 4–6 select away the children if pruned.
fn visit(comptime depth: u32, state: u32) u32 {
    if (depth < 4 and state < 536_870_912) return state;

    const left = advance(state);
    const right = left +% 387_276_957;
    const children = if (depth == 6) left +% right else visit(depth + 1, left) +% visit(depth + 1, right);
    return state +% if (depth < 4 or state >= 536_870_912) children else 0;
}

fn treeWalk(seed: u32, rounds: u32) u32 {
    var state = seed;
    for (0..rounds) |_| {
        state = visit(0, advance(state));
    }
    return state;
}
