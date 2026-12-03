#include <stdint.h>

static inline uint32_t advance(uint32_t state) {
    return state * 5u + 1013904223u;
}

static uint32_t prng(uint32_t state, uint32_t rounds) {
    while (rounds >= 1024) {
        state = state * 689565697u + 2145125376u;
        rounds -= 1024;
    }
    while (rounds >= 16) {
        state = state * 2264035265u + 237153808u;
        rounds -= 16;
    }
    for (uint32_t i = 0; i < rounds; ++i) {
        state = advance(state);
    }
    return state;
}

static inline uint32_t search_round(uint32_t *state) {
    uint32_t next = *state;
#define TRY_STEP(attempt)                       \
    do {                                        \
        next = advance(next);                   \
        if (next < 536870912u) {                 \
            *state = next;                      \
            return next + (attempt);            \
        }                                       \
    } while (0)
    TRY_STEP(1);
    TRY_STEP(2);
    TRY_STEP(3);
    TRY_STEP(4);
    TRY_STEP(5);
    TRY_STEP(6);
    TRY_STEP(7);
    TRY_STEP(8);
    TRY_STEP(9);
    TRY_STEP(10);
    TRY_STEP(11);
    TRY_STEP(12);
    TRY_STEP(13);
    TRY_STEP(14);
    TRY_STEP(15);
#undef TRY_STEP
    next = advance(next);
    *state = next;
    return next + 16;
}

static uint32_t search(uint32_t seed, uint32_t rounds) {
    uint32_t state = seed;
    uint32_t checksum = seed;
    for (uint32_t i = 0; i < rounds; ++i) {
        checksum += search_round(&state);
    }
    return checksum;
}

static inline void mix_state(uint32_t *left, uint32_t *right, int flip) {
    uint32_t next = advance(*left + *right);
    if (flip) {
        *right = next + *left;
        *left = next;
    } else {
        *left = next + *right;
        *right = next;
    }
}

static uint32_t borrow_state(uint32_t seed, uint32_t rounds) {
    uint32_t left = seed;
    uint32_t right = 2654435769u;
    for (uint32_t i = 0; i < rounds; ++i) {
        if (left < 2147483648u) {
            mix_state(&left, &right, 0);
        } else {
            mix_state(&left, &right, 1);
        }
    }
    return left + right;
}

// Specialize each depth. At depths 4–6 select away the children if pruned.
static inline uint32_t visit_depth_6(uint32_t state) {
    uint32_t left = advance(state);
    uint32_t right = left + 387276957u;
    return state + (state < 536870912u ? 0 : left + right);
}

#define VISIT_DEPTH(depth, child, early_prune)                          \
    static inline uint32_t visit_depth_##depth(uint32_t state) {         \
        if ((early_prune) && state < 536870912u) {                       \
            return state;                                               \
        }                                                               \
        uint32_t left = advance(state);                                  \
        uint32_t right = left + 387276957u;                              \
        uint32_t children = visit_depth_##child(left) +                  \
                            visit_depth_##child(right);                  \
        return state + ((early_prune) || state >= 536870912u              \
                            ? children : 0);                            \
    }
VISIT_DEPTH(5, 6, 0)
VISIT_DEPTH(4, 5, 0)
VISIT_DEPTH(3, 4, 1)
VISIT_DEPTH(2, 3, 1)
VISIT_DEPTH(1, 2, 1)
VISIT_DEPTH(0, 1, 1)
#undef VISIT_DEPTH

static uint32_t tree_walk(uint32_t state, uint32_t rounds) {
    for (uint32_t i = 0; i < rounds; ++i) {
        state = visit_depth_0(advance(state));
    }
    return state;
}

uint32_t akrilogos_benchmark(uint32_t case_id, uint32_t seed, uint32_t rounds) {
    switch (case_id) {
    case 0:
        return prng(seed, rounds);
    case 1:
        return search(seed, rounds);
    case 2:
        return borrow_state(seed, rounds);
    default:
        return tree_walk(seed, rounds);
    }
}
