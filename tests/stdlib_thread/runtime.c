#define _POSIX_C_SOURCE 200809L
#include <assert.h>
#include <pthread.h>
#include <sched.h>
#include <signal.h>
#include <stdatomic.h>
#include <stdbool.h>
#include <sys/resource.h>
#include <sys/wait.h>
#include <unistd.h>
#include <errno.h>

static int create_error;
static int detach_error;
static int join_error;
static int mutex_init_error;
static int mutex_lock_error;

static int test_create(pthread_t *id, const pthread_attr_t *attr,
                       void *(*entry)(void *), void *arg) {
    return create_error ? create_error : pthread_create(id, attr, entry, arg);
}

static int test_detach(pthread_t id) {
    return detach_error ? detach_error : pthread_detach(id);
}

static int test_join(pthread_t id, void **result) {
    return join_error ? join_error : pthread_join(id, result);
}

static int test_mutex_init(pthread_mutex_t *mutex, const pthread_mutexattr_t *attr) {
    return mutex_init_error ? mutex_init_error : pthread_mutex_init(mutex, attr);
}

static int test_mutex_lock(pthread_mutex_t *mutex) {
    return mutex_lock_error ? mutex_lock_error : pthread_mutex_lock(mutex);
}

// Inject failures at the native boundary while using real threads and locks
// for successful operations.
#define pthread_create test_create
#define pthread_detach test_detach
#define pthread_join test_join
#define pthread_mutex_init test_mutex_init
#define pthread_mutex_lock test_mutex_lock
#include "../../stdlib/thread.c"
#undef pthread_create
#undef pthread_detach
#undef pthread_join
#undef pthread_mutex_init
#undef pthread_mutex_lock

struct ByteBuffer {
    uint32_t value;
};

struct Allocator {
    bool fail;
};

static const Allocator system_allocator = {false};
static const Allocator failing_allocator = {true};
static const Allocator *const system_slot = &system_allocator;
static const Allocator *const failing_slot = &failing_allocator;

static _Thread_local bool caller;
static atomic_uint record_allocations;
static atomic_uint record_releases;
static atomic_uint worker_releases;
static atomic_uint buffer_releases;
static atomic_bool allow_return;
static atomic_bool entered;

static void release_record(void *record) {
    free(record);
    if (!caller) {
        atomic_fetch_add(&worker_releases, 1);
    }
    atomic_fetch_add(&record_releases, 1);
}

void *ak_std_alloc_native(const Allocator *const *slot, size_t size,
                          void (**release)(void *)) {
    if ((*slot)->fail) {
        return NULL;
    }
    void *record = malloc(size);
    assert(record != NULL);
    *release = release_record;
    atomic_fetch_add(&record_allocations, 1);
    return record;
}

void ak_std_release_byte_buffer(ByteBuffer *buffer) {
    if (buffer != NULL) {
        free(buffer);
        atomic_fetch_add(&buffer_releases, 1);
    }
}

static ByteBuffer *new_buffer(uint32_t value) {
    ByteBuffer *buffer = malloc(sizeof(*buffer));
    assert(buffer != NULL);
    buffer->value = value;
    return buffer;
}

static uint32_t increment(uint32_t value) {
    return value + 1;
}

static void wait_for_caller(void) {
    atomic_store(&entered, true);
    while (!atomic_load(&allow_return)) {
        sched_yield();
    }
}

static uint32_t gated_scalar(uint32_t value) {
    wait_for_caller();
    return value + 1;
}

static ByteBuffer *gated_buffer(ByteBuffer *buffer) {
    wait_for_caller();
    buffer->value += 1;
    return buffer;
}

static uint8_t increment_scoped(uint32_t *value) {
    *value += 1;
    return 0;
}

static void test_start_failures(void) {
    Thread *thread = ak_std_empty_thread();
    Thread *buffer_thread = ak_std_empty_buffer_thread();
    ByteBuffer *input = new_buffer(3);
    ByteBuffer *original = input;
    uint32_t output = 19;
    uint32_t left = 2;
    uint32_t right = 7;
    unsigned released = atomic_load(&record_releases);

    assert(ak_std_join_thread(thread, &output) == 0 && output == 19);
    assert(ak_std_detach_thread(&thread) == UINT32_MAX);
    assert(ak_std_join_buffer_thread(buffer_thread, &input, &output) == 0);
    assert(ak_std_spawn_thread(&thread, &failing_slot, increment, 0, 0) == ENOMEM);
    assert(ak_std_spawn_buffer_thread(&buffer_thread, &failing_slot, gated_buffer, &input, 0) == ENOMEM);
    assert(ak_std_spawn_thread(&thread, &system_slot, increment, 0, 1) == EINVAL);
    assert(ak_std_spawn_buffer_thread(&buffer_thread, &system_slot, gated_buffer, &input, 1) == EINVAL);
    create_error = EAGAIN;
    assert(ak_std_spawn_thread(&thread, &system_slot, increment, 0, 0) == EAGAIN);
    assert(ak_std_spawn_buffer_thread(&buffer_thread, &system_slot, gated_buffer, &input, 0) == EAGAIN);
    assert(ak_std_parallel_u32(increment_scoped, &left, &right) == EAGAIN);
    create_error = 0;

    const Thread *observed = thread;
    assert(ak_std_thread_status(&observed) == 0);
    assert(thread == NULL && buffer_thread == NULL && input == original && input->value == 3);
    assert(left == 2 && right == 7);
    assert(!atomic_load(&entered));
    assert(atomic_load(&record_releases) == released + 4);
    ak_std_release_byte_buffer(input);

    assert(ak_std_parallel_u32(increment_scoped, &left, &right) == 0);
    assert(left == 3 && right == 8);
    assert(ak_std_spawn_thread(&thread, &system_slot, increment, 41, 0) == 0);
    assert(ak_std_join_thread(thread, &output) == 1 && output == 42);
}

static void test_scalar_detach(bool worker_finishes_first) {
    Thread *thread = NULL;
    unsigned freed = atomic_load(&record_releases);
    unsigned freed_by_worker = atomic_load(&worker_releases);
    atomic_store(&allow_return, false);
    atomic_store(&entered, false);

    assert(ak_std_spawn_thread(&thread, &system_slot, gated_scalar, 1, 0) == 0);
    while (!atomic_load(&entered)) {
        sched_yield();
    }
    const Thread *observed = thread;
    assert(ak_std_thread_status(&observed) == 1);
    if (worker_finishes_first) {
        atomic_store(&allow_return, true);
        while (ak_std_thread_status(&observed) != 2) {
            sched_yield();
        }
    }
    assert(ak_std_spawn_thread(&thread, &system_slot, increment, 0, 0) == UINT32_MAX);
    assert(ak_std_detach_thread(&thread) == 0 && thread == NULL);
    if (!worker_finishes_first) {
        assert(atomic_load(&record_releases) == freed);
        atomic_store(&allow_return, true);
    }
    while (atomic_load(&record_releases) == freed) {
        sched_yield();
    }
    assert(atomic_load(&record_releases) == freed + 1);
    assert(atomic_load(&worker_releases) == freed_by_worker + !worker_finishes_first);
}

static void test_buffer_lifetime(bool worker_finishes_first, bool fail_join) {
    Thread *thread = NULL;
    ByteBuffer *input = new_buffer(13);
    unsigned freed_records = atomic_load(&record_releases);
    unsigned freed_buffers = atomic_load(&buffer_releases);
    unsigned freed_by_worker = atomic_load(&worker_releases);

    atomic_store(&allow_return, false);
    atomic_store(&entered, false);
    assert(ak_std_spawn_buffer_thread(&thread, &system_slot, gated_buffer, &input, 0) == 0);
    assert(input == NULL);
    while (!atomic_load(&entered)) {
        sched_yield();
    }
    const Thread *observed = thread;
    assert(ak_std_buffer_thread_status(&observed) == 1);
    if (worker_finishes_first) {
        atomic_store(&allow_return, true);
        while (ak_std_buffer_thread_status(&observed) != 2) {
            sched_yield();
        }
    }

    assert(atomic_load(&record_releases) == freed_records);
    assert(atomic_load(&buffer_releases) == freed_buffers);
    ByteBuffer *second_input = new_buffer(7);
    assert(ak_std_spawn_buffer_thread(&thread, &system_slot, gated_buffer, &second_input, 0) == UINT32_MAX);
    assert(second_input->value == 7);

    if (fail_join) {
        uint32_t error = 0;
        join_error = EINVAL;
        assert(ak_std_join_buffer_thread(thread, &second_input, &error) == 2);
        join_error = 0;
        assert(error == EINVAL && second_input->value == 7);
    } else {
        detach_error = EINVAL;
        assert(ak_std_detach_buffer_thread(&thread) == EINVAL && thread == observed);
        detach_error = 0;
        assert(ak_std_detach_buffer_thread(&thread) == 0 && thread == NULL);
    }

    if (!worker_finishes_first) {
        assert(atomic_load(&record_releases) == freed_records);
        assert(atomic_load(&buffer_releases) == freed_buffers);
        atomic_store(&allow_return, true);
    }
    while (atomic_load(&record_releases) == freed_records) {
        sched_yield();
    }
    assert(atomic_load(&record_releases) == freed_records + 1);
    assert(atomic_load(&buffer_releases) == freed_buffers + 1);
    assert(atomic_load(&worker_releases) == freed_by_worker + !worker_finishes_first);
    ak_std_release_byte_buffer(second_input);
}

static void test_buffer_join(void) {
    Thread *thread = NULL;
    ByteBuffer *input = new_buffer(41);
    ByteBuffer *output = new_buffer(13);
    uint32_t error = 0;
    unsigned released = atomic_load(&buffer_releases);
    atomic_store(&allow_return, true);
    assert(ak_std_spawn_buffer_thread(&thread, &system_slot, gated_buffer, &input, 0) == 0);
    assert(ak_std_join_buffer_thread(thread, &output, &error) == 1);
    assert(input == NULL && output->value == 42 && error == 0);
    assert(atomic_load(&buffer_releases) == released + 1);
    ak_std_release_byte_buffer(output);
}

enum { iterations = 10000 };
static atomic_uint ready;
static atomic_uint sent;
static atomic_uint received;

static void meet_other_callback(void) {
    atomic_fetch_add(&ready, 1);
    while (atomic_load(&ready) < 2) {
        sched_yield();
    }
}

static atomic_bool lock_held;
static atomic_bool saw_busy;

static uint8_t hold_mutex(uint32_t *value) {
    atomic_store(&lock_held, true);
    while (!atomic_load(&saw_busy)) {
        sched_yield();
    }
    return increment_scoped(value);
}

static void check_mutex_contention(MutexU32 *const *mutex) {
    if (!caller) {
        assert(ak_std_mutex_u32_with(mutex, hold_mutex) == 0);
        return;
    }
    while (!atomic_load(&lock_held)) {
        sched_yield();
    }
    assert(pthread_mutex_trylock(&(*mutex)->mutex) == EBUSY);
    atomic_store(&saw_busy, true);
}

static uint8_t update_mutex(MutexU32 *const *mutex) {
    check_mutex_contention(mutex);
    meet_other_callback();
    for (unsigned i = 0; i < iterations; i++) {
        assert(ak_std_mutex_u32_with(mutex, increment_scoped) == 0);
    }
    return 0;
}

static uint8_t update_atomic(AtomicU32 *const *counter) {
    meet_other_callback();
    for (unsigned i = 0; i < iterations; i++) {
        uint32_t previous;
        assert(ak_std_atomic_u32_fetch_add(counter, 1, &previous) == 1);
    }
    return 0;
}

static atomic_uint mailbox_attempts;

static uint8_t race_for_one_slot(ChannelU32 *const *channel) {
    meet_other_callback();
    uint32_t result = ak_std_channel_u32_try_send(channel, caller ? 0 : UINT32_MAX);
    assert(result == 1 || result == 2);
    atomic_fetch_add(&mailbox_attempts, 1);
    while (atomic_load(&mailbox_attempts) < 2) {
        sched_yield();
    }
    uint32_t value;
    if (result == 1) {
        assert(ak_std_channel_u32_try_receive(channel, &value) == 1);
        assert(value == (caller ? 0 : UINT32_MAX));
        atomic_fetch_add(&received, 1);
    }
    return 0;
}

static uint8_t compete_for_mailbox(ChannelU32 *const *channel) {
    meet_other_callback();
    for (unsigned i = 0; i < iterations; i++) {
        uint32_t value;
        if (ak_std_channel_u32_try_send(channel, UINT32_MAX) == 1) {
            atomic_fetch_add(&sent, 1);
        }
        if (ak_std_channel_u32_try_receive(channel, &value) == 1) {
            assert(value == UINT32_MAX);
            atomic_fetch_add(&received, 1);
        }
    }
    return 0;
}

static void test_synchronization_resources(void) {
    uint32_t output = 0;
    AtomicU32 *counter = ak_std_new_atomic_u32(&failing_slot, 0);
    MutexU32 *mutex = ak_std_new_mutex_u32(&failing_slot, 0);
    ChannelU32 *channel = ak_std_new_channel_u32(&failing_slot);
    assert(ak_std_atomic_u32_load(&counter, &output) == 0);
    assert(ak_std_mutex_u32_load(&mutex, &output) == ENOMEM);
    assert(ak_std_channel_u32_try_receive(&channel, &output) == 0);
    ak_std_release_atomic_u32(counter);
    ak_std_release_mutex_u32(mutex);
    ak_std_release_channel_u32(channel);

    unsigned released = atomic_load(&record_releases);
    mutex_init_error = EAGAIN;
    assert(ak_std_new_mutex_u32(&system_slot, 0) == NULL);
    mutex_init_error = 0;
    assert(atomic_load(&record_releases) == released + 1);

    counter = ak_std_new_atomic_u32(&system_slot, UINT32_MAX);
    assert(ak_std_parallel_atomic_u32(update_atomic, &counter) == 0);
    assert(ak_std_atomic_u32_load(&counter, &output) == 1 && output == 2 * iterations - 1);
    ak_std_release_atomic_u32(counter);

    mutex = ak_std_new_mutex_u32(&system_slot, 0);
    mutex_lock_error = EINVAL;
    assert(ak_std_mutex_u32_with(&mutex, increment_scoped) == EINVAL);
    mutex_lock_error = 0;
    atomic_store(&ready, 0);
    assert(ak_std_parallel_mutex_u32(update_mutex, &mutex) == 0);
    assert(ak_std_mutex_u32_load(&mutex, &output) == 0 && output == 2 * iterations + 1);
    ak_std_release_mutex_u32(mutex);

    channel = ak_std_new_channel_u32(&system_slot);
    assert(ak_std_channel_u32_try_receive(&channel, &output) == 2);
    assert(ak_std_channel_u32_try_send(&channel, 0) == 1);
    assert(ak_std_channel_u32_try_send(&channel, UINT32_MAX) == 2);
    assert(ak_std_channel_u32_try_receive(&channel, &output) == 1 && output == 0);
    atomic_store(&ready, 0);
    assert(ak_std_parallel_channel_u32(race_for_one_slot, race_for_one_slot, &channel) == 0);
    assert(atomic_load(&received) == 1);
    assert(ak_std_channel_u32_try_receive(&channel, &output) == 2);

    atomic_store(&ready, 0);
    atomic_store(&received, 0);
    assert(ak_std_parallel_channel_u32(compete_for_mailbox, compete_for_mailbox, &channel) == 0);
    assert(ak_std_channel_u32_try_receive(&channel, &output) == 2);
    assert(atomic_load(&sent) > 0 && atomic_load(&sent) == atomic_load(&received));
    ak_std_release_channel_u32(channel);
}

static void failed_join_and_detach(void) {
    Thread *thread = NULL;
    uint32_t output;
    if (ak_std_spawn_thread(&thread, &system_slot, increment, 0, 0) != 0) {
        _exit(1);
    }
    join_error = EINVAL;
    detach_error = EINVAL;
    ak_std_join_thread(thread, &output);
}

static void failed_scoped_join(void) {
    uint32_t left = 1;
    uint32_t right = 2;
    join_error = EINVAL;
    ak_std_parallel_u32(increment_scoped, &left, &right);
}

static void expect_abort(void (*operation)(void)) {
    pid_t child = fork();
    assert(child >= 0);
    if (child == 0) {
        const struct rlimit no_core_dump = {0, 0};
        if (setrlimit(RLIMIT_CORE, &no_core_dump) != 0) {
            _exit(1);
        }
        alarm(10);
        operation();
        _exit(0);
    }

    int status;
    assert(waitpid(child, &status, 0) == child);
    assert(WIFSIGNALED(status) && WTERMSIG(status) == SIGABRT);
}

int main(void) {
    alarm(30);
    caller = true;
    expect_abort(failed_join_and_detach);
    expect_abort(failed_scoped_join);
    test_start_failures();
    test_scalar_detach(false);
    test_scalar_detach(true);
    test_buffer_lifetime(false, false);
    test_buffer_lifetime(true, false);
    test_buffer_lifetime(false, true);
    test_buffer_lifetime(true, true);
    test_buffer_join();
    test_synchronization_resources();
    assert(atomic_load(&record_allocations) == atomic_load(&record_releases));
    return 0;
}
