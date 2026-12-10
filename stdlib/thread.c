#include <errno.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>

typedef struct Allocator Allocator;
typedef struct ByteBuffer ByteBuffer;
typedef ByteBuffer *(*BufferThreadEntry)(ByteBuffer *);
void ak_std_release_byte_buffer(ByteBuffer *buffer);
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
    BufferThreadEntry buffer_entry;
    ByteBuffer *buffer;
} Thread;

static void release_thread(Thread *thread) {
    if (atomic_fetch_sub_explicit(&thread->owners, 1, memory_order_acq_rel) == 1) {
        if (thread->buffer_entry != NULL) {
            ak_std_release_byte_buffer(thread->buffer);
        }
        thread->release(thread);
    }
}

static void *run_thread(void *data) {
    Thread *thread = data;
    if (thread->buffer_entry != NULL) {
        thread->buffer = thread->buffer_entry(thread->buffer);
    } else {
        thread->result = thread->entry(thread->input);
    }
    release_thread(thread);
    return NULL;
}

Thread *ak_std_empty_thread(void) {
    return NULL;
}

static int start_thread(Thread *thread, size_t stack_size) {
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
    return error;
}

static Thread *allocate_thread(const Allocator *const *allocator) {
    void (*release)(void *);
    Thread *thread = ak_std_alloc_native(allocator, sizeof(*thread), &release);
    if (thread != NULL) {
        thread->release = release;
    }
    return thread;
}

uint32_t ak_std_spawn_thread(Thread **slot, const Allocator *const *allocator,
                             ThreadEntry entry, uint32_t input, size_t stack_size) {
    if (*slot != NULL) {
        return UINT32_MAX;
    }
    Thread *thread = allocate_thread(allocator);
    if (thread == NULL) {
        return ENOMEM;
    }
    thread->buffer_entry = NULL;
    thread->entry = entry;
    thread->input = input;
    int error = start_thread(thread, stack_size);
    if (error != 0) {
        thread->release(thread);
        return (uint32_t)error;
    }
    *slot = thread;
    return 0;
}

Thread *ak_std_empty_buffer_thread(void) {
    return ak_std_empty_thread();
}

uint32_t ak_std_spawn_buffer_thread(Thread **slot, const Allocator *const *allocator,
                                    BufferThreadEntry entry, ByteBuffer **input,
                                    size_t stack_size) {
    if (*slot != NULL) {
        return UINT32_MAX;
    }
    Thread *thread = allocate_thread(allocator);
    if (thread == NULL) {
        return ENOMEM;
    }
    thread->buffer_entry = entry;
    thread->buffer = *input;
    int error = start_thread(thread, stack_size);
    if (error != 0) {
        thread->release(thread);
        return (uint32_t)error;
    }
    *input = NULL;
    *slot = thread;
    return 0;
}

uint32_t ak_std_thread_status(const Thread *const *slot) {
    const Thread *thread = *slot;
    if (thread == NULL) {
        return 0;
    }
    // A borrowed handle retains one owner. Only the worker can release the other.
    return atomic_load_explicit(&thread->owners, memory_order_acquire) == 1 ? 2 : 1;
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

static void abandon_failed_join(Thread *thread) {
    // A consumed handle cannot retry. A successful detach gives the native
    // thread responsibility for reclaiming its execution resources.
    if (pthread_detach(thread->id) != 0) {
        abort();
    }
    release_thread(thread);
}

uint32_t ak_std_join_thread(Thread *thread, uint32_t *output) {
    if (thread == NULL) {
        return 0;
    }
    int error = pthread_join(thread->id, NULL);
    if (error != 0) {
        *output = (uint32_t)error;
        abandon_failed_join(thread);
        return 2;
    }
    *output = thread->result;
    release_thread(thread);
    return 1;
}

uint32_t ak_std_buffer_thread_status(const Thread *const *slot) {
    return ak_std_thread_status(slot);
}

uint32_t ak_std_detach_buffer_thread(Thread **slot) {
    return ak_std_detach_thread(slot);
}

uint32_t ak_std_join_buffer_thread(Thread *thread, ByteBuffer **output, uint32_t *error) {
    if (thread == NULL) {
        return 0;
    }
    int join_error = pthread_join(thread->id, NULL);
    if (join_error != 0) {
        *error = (uint32_t)join_error;
        abandon_failed_join(thread);
        return 2;
    }
    ak_std_release_byte_buffer(*output);
    *output = thread->buffer;
    thread->buffer = NULL;
    release_thread(thread);
    return 1;
}

typedef uint8_t (*ScopedThreadEntry)(uint32_t *);

typedef struct {
    ScopedThreadEntry entry;
    uint32_t *input;
} ScopedThread;

static void *run_scoped_thread(void *data) {
    const ScopedThread *thread = data;
    thread->entry(thread->input);
    return NULL;
}

static uint32_t run_parallel(void *(*run)(void *), void *left, void *right) {
    pthread_t worker;
    int error = pthread_create(&worker, NULL, run, left);
    if (error != 0) {
        return (uint32_t)error;
    }

    run(right);
    if (pthread_join(worker, NULL) != 0) {
        // Returning could let the worker retain access to the caller's stack.
        abort();
    }
    return 0;
}

uint32_t ak_std_parallel_u32(ScopedThreadEntry entry, uint32_t *left, uint32_t *right) {
    ScopedThread first = {entry, left};
    ScopedThread second = {entry, right};
    return run_parallel(run_scoped_thread, &first, &second);
}

typedef struct {
    void (*release)(void *);
    _Atomic(uint32_t) value;
} AtomicU32;

AtomicU32 *ak_std_new_atomic_u32(const Allocator *const *allocator, uint32_t initial) {
    void (*release)(void *);
    AtomicU32 *atomic = ak_std_alloc_native(allocator, sizeof(*atomic), &release);
    if (atomic != NULL) {
        atomic->release = release;
        atomic_init(&atomic->value, initial);
    }
    return atomic;
}

void ak_std_release_atomic_u32(AtomicU32 *atomic) {
    if (atomic != NULL) {
        atomic->release(atomic);
    }
}

uint32_t ak_std_atomic_u32_load(AtomicU32 *const *slot, uint32_t *output) {
    AtomicU32 *atomic = *slot;
    if (atomic == NULL) {
        return 0;
    }
    *output = atomic_load_explicit(&atomic->value, memory_order_seq_cst);
    return 1;
}

uint32_t ak_std_atomic_u32_fetch_add(AtomicU32 *const *slot, uint32_t value,
                                     uint32_t *output) {
    AtomicU32 *atomic = *slot;
    if (atomic == NULL) {
        return 0;
    }
    *output = atomic_fetch_add_explicit(&atomic->value, value, memory_order_seq_cst);
    return 1;
}

typedef uint8_t (*AtomicThreadEntry)(AtomicU32 *const *);

typedef struct {
    AtomicThreadEntry entry;
    AtomicU32 *const *input;
} SharedAtomicThread;

static void *run_shared_atomic(void *data) {
    const SharedAtomicThread *thread = data;
    thread->entry(thread->input);
    return NULL;
}

uint32_t ak_std_parallel_atomic_u32(AtomicThreadEntry entry, AtomicU32 *const *input) {
    SharedAtomicThread task = {entry, input};
    return run_parallel(run_shared_atomic, &task, &task);
}

typedef struct {
    void (*release)(void *);
    pthread_mutex_t mutex;
    uint32_t value;
} MutexU32;

MutexU32 *ak_std_new_mutex_u32(const Allocator *const *allocator, uint32_t value) {
    void (*release)(void *);
    MutexU32 *mutex = ak_std_alloc_native(allocator, sizeof(*mutex), &release);
    if (mutex == NULL) {
        return NULL;
    }
    if (pthread_mutex_init(&mutex->mutex, NULL) != 0) {
        release(mutex);
        return NULL;
    }
    mutex->release = release;
    mutex->value = value;
    return mutex;
}

void ak_std_release_mutex_u32(MutexU32 *mutex) {
    if (mutex != NULL) {
        if (pthread_mutex_destroy(&mutex->mutex) != 0) {
            abort();
        }
        mutex->release(mutex);
    }
}

uint32_t ak_std_mutex_u32_with(MutexU32 *const *slot, ScopedThreadEntry entry) {
    MutexU32 *mutex = *slot;
    if (mutex == NULL) {
        return ENOMEM;
    }
    int error = pthread_mutex_lock(&mutex->mutex);
    if (error != 0) {
        return (uint32_t)error;
    }
    entry(&mutex->value);
    if (pthread_mutex_unlock(&mutex->mutex) != 0) {
        abort();
    }
    return 0;
}

uint32_t ak_std_mutex_u32_load(MutexU32 *const *slot, uint32_t *output) {
    MutexU32 *mutex = *slot;
    if (mutex == NULL) {
        return ENOMEM;
    }
    int error = pthread_mutex_lock(&mutex->mutex);
    if (error != 0) {
        return (uint32_t)error;
    }
    *output = mutex->value;
    if (pthread_mutex_unlock(&mutex->mutex) != 0) {
        abort();
    }
    return 0;
}

typedef uint8_t (*MutexThreadEntry)(MutexU32 *const *);

typedef struct {
    MutexThreadEntry entry;
    MutexU32 *const *input;
} SharedMutexThread;

static void *run_shared_mutex(void *data) {
    const SharedMutexThread *thread = data;
    thread->entry(thread->input);
    return NULL;
}

uint32_t ak_std_parallel_mutex_u32(MutexThreadEntry entry, MutexU32 *const *input) {
    SharedMutexThread task = {entry, input};
    return run_parallel(run_shared_mutex, &task, &task);
}

typedef struct {
    void (*release)(void *);
    _Atomic(uint64_t) message;
} ChannelU32;

ChannelU32 *ak_std_new_channel_u32(const Allocator *const *allocator) {
    void (*release)(void *);
    ChannelU32 *channel = ak_std_alloc_native(allocator, sizeof(*channel), &release);
    if (channel != NULL) {
        channel->release = release;
        atomic_init(&channel->message, 0);
    }
    return channel;
}

void ak_std_release_channel_u32(ChannelU32 *channel) {
    if (channel != NULL) {
        channel->release(channel);
    }
}

uint32_t ak_std_channel_u32_try_send(ChannelU32 *const *slot, uint32_t value) {
    ChannelU32 *channel = *slot;
    if (channel == NULL) {
        return 0;
    }
    // Widen before adding one so every u32 has a nonzero representation.
    uint64_t expected = 0;
    return atomic_compare_exchange_strong_explicit(
        &channel->message, &expected, (uint64_t)value + 1,
        memory_order_seq_cst, memory_order_seq_cst) ? 1 : 2;
}

uint32_t ak_std_channel_u32_try_receive(ChannelU32 *const *slot, uint32_t *output) {
    ChannelU32 *channel = *slot;
    if (channel == NULL) {
        return 0;
    }
    uint64_t message = atomic_exchange_explicit(&channel->message, 0, memory_order_seq_cst);
    if (message == 0) {
        return 2;
    }
    *output = (uint32_t)(message - 1);
    return 1;
}

typedef uint8_t (*ChannelThreadEntry)(ChannelU32 *const *);

typedef struct {
    ChannelThreadEntry entry;
    ChannelU32 *const *input;
} SharedChannelThread;

static void *run_shared_channel(void *data) {
    const SharedChannelThread *thread = data;
    thread->entry(thread->input);
    return NULL;
}

uint32_t ak_std_parallel_channel_u32(ChannelThreadEntry sender, ChannelThreadEntry receiver,
                                      ChannelU32 *const *input) {
    SharedChannelThread first = {sender, input};
    SharedChannelThread second = {receiver, input};
    return run_parallel(run_shared_channel, &first, &second);
}
