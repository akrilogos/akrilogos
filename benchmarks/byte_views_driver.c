#define _POSIX_C_SOURCE 200809L
#include <stdint.h>
#include <stdlib.h>
#include <time.h>

typedef struct ByteBuffer ByteBuffer;
struct ByteView {
    uint8_t *data;
    uint32_t length;
};

extern struct ByteView ak_std_view_bytes_mut(ByteBuffer *const *slot);

typedef uint32_t (*Kernel)(uint8_t *, uint32_t, uint32_t);

static uint64_t now_ns(void) {
    struct timespec time;
    if (clock_gettime(CLOCK_MONOTONIC_RAW, &time) != 0) {
        abort();
    }
    return (uint64_t)time.tv_sec * UINT64_C(1000000000) + (uint64_t)time.tv_nsec;
}

uint64_t time_add_halves(Kernel kernel, ByteBuffer *buffer, uint32_t at, uint32_t *result) {
    struct ByteView view = ak_std_view_bytes_mut(&buffer);
    uint64_t begin = now_ns();
    uint32_t status = kernel(view.data, view.length, at);
    uint64_t end = now_ns();
    *result = status;
    return end - begin;
}
