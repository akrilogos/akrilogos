#include <errno.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stddef.h>
#include <stdint.h>

typedef struct Allocator Allocator;
typedef uint32_t (*ThreadEntry)(uint32_t);

void *ak_std_alloc_native(const Allocator *const *allocator, size_t size,
                          void (**release)(void *));

typedef struct {
    pthread_t id;
    void (*release)(void *);
    atomic_uint owners;
    ThreadEntry entry;
    uint32_t input;
    uint32_t result;
} Thread;

static void release_thread(Thread *thread) {
    if (atomic_fetch_sub_explicit(&thread->owners, 1, memory_order_acq_rel) == 1) {
        thread->release(thread);
    }
}

static void *run_thread(void *data) {
    Thread *thread = data;
    thread->result = thread->entry(thread->input);
    release_thread(thread);
    return NULL;
}

Thread *ak_std_empty_thread(void) {
    return NULL;
}

uint32_t ak_std_spawn_thread(Thread **slot, const Allocator *const *allocator,
                             ThreadEntry entry, uint32_t input, size_t stack_size) {
    if (*slot != NULL) {
        return UINT32_MAX;
    }
    void (*release)(void *);
    Thread *thread = ak_std_alloc_native(allocator, sizeof(*thread), &release);
    if (thread == NULL) {
        return ENOMEM;
    }
    thread->release = release;
    thread->entry = entry;
    thread->input = input;
    atomic_init(&thread->owners, 2);
    int error;
    if (stack_size == 0) {
        error = pthread_create(&thread->id, NULL, run_thread, thread);
    } else {
        pthread_attr_t attributes;
        error = pthread_attr_init(&attributes);
        if (error == 0) {
            error = pthread_attr_setstacksize(&attributes, stack_size);
            if (error == 0) {
                error = pthread_create(&thread->id, &attributes, run_thread, thread);
            }
            pthread_attr_destroy(&attributes);
        }
    }
    if (error != 0) {
        release(thread);
        return (uint32_t)error;
    }
    *slot = thread;
    return 0;
}

uint32_t ak_std_detach_thread(Thread **slot) {
    Thread *thread = *slot;
    if (thread == NULL) {
        return UINT32_MAX;
    }
    int error = pthread_detach(thread->id);
    if (error == 0) {
        *slot = NULL;
        release_thread(thread);
    }
    return (uint32_t)error;
}

uint32_t ak_std_join_thread(Thread *thread, uint32_t *output) {
    if (thread == NULL) {
        return 0;
    }
    int error = pthread_join(thread->id, NULL);
    if (error != 0) {
        // The worker still owns its reference if it has not finished.
        pthread_detach(thread->id);
        *output = (uint32_t)error;
        release_thread(thread);
        return 2;
    }
    *output = thread->result;
    release_thread(thread);
    return 1;
}
