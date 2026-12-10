#include <assert.h>
#include <stddef.h>
#include <stdlib.h>

void *__real_realloc(void *allocation, size_t size);
void __real_free(void *allocation);

static unsigned attempts, releases;
static void *live_buffer;

void *__wrap_realloc(void *allocation, size_t size) {
    assert(allocation == live_buffer && attempts < 3);
    if (++attempts == 2) {
        assert(allocation != NULL);
        return NULL;
    }
    live_buffer = __real_realloc(allocation, size);
    assert(live_buffer != NULL);
    return live_buffer;
}

void __wrap_free(void *allocation) {
    assert(allocation != NULL && allocation == live_buffer && releases == 0);
    ++releases;
    live_buffer = NULL;
    __real_free(allocation);
}

static void verify_cleanup(void) {
    assert(attempts == 3 && releases == 1 && live_buffer == NULL);
}

__attribute__((constructor)) static void install_cleanup_check(void) {
    assert(atexit(verify_cleanup) == 0);
}
