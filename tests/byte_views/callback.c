#include <assert.h>
#include <stdint.h>
#include <string.h>
#include <pthread.h>

typedef uint32_t (*callback)(uint8_t *, uint32_t, uint32_t, uint64_t);
static struct worker {
    pthread_t thread;
    callback process;
    uint8_t data[9];
} job;
static int failures;

static void *run(void *arg) {
    struct worker *w = arg;
    assert(w->process(NULL, 0, 0, 4294967297ULL) == 0);
    assert(w->process(w->data, 8, 2, 4294967297ULL) == 2);
    return NULL;
}

struct worker *start(const uint8_t *path, size_t n, callback process) {
    if (!n) return NULL;
    assert(n == 7 && !memcmp(path, "文.bin", n));
    job.process = process;
    assert(!pthread_create(&job.thread, NULL, run, &job));
    return &job;
}

uint32_t ready(const struct worker *w) { return w != NULL; }

uint32_t read_records(struct worker *w, uint8_t *out, uint32_t n, uint64_t *records) {
    assert(w == &job && n == 9);
    assert(!pthread_join(w->thread, NULL));
    assert(w->data[7] == 99 && !w->data[8]);
    memcpy(out, w->data, 8);
    *records = 2;
    return 0;
}

void finish(struct worker *w) {
    if (!w) ++failures;
    else assert(w == &job && failures == 1);
}
