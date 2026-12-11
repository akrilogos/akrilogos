#ifndef _WIN32
#define _POSIX_C_SOURCE 200809L
#endif

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>
#ifdef _WIN32
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#else
#include <errno.h>
#include <time.h>
#endif

struct ak_task_allocator {
    void *(*allocate)(const struct ak_task_allocator *, size_t);
    void (*release)(const struct ak_task_allocator *, void *);
};

struct ak_task_clock {
    uint64_t (*now)(const struct ak_task_clock *);
    void (*wait)(const struct ak_task_clock *, uint64_t);
};

void *ak_task_runtime_alloc(const struct ak_task_allocator *allocator, size_t size) {
    return allocator->allocate(allocator, size);
}

void ak_task_runtime_free(const struct ak_task_allocator *allocator, void *memory) {
    allocator->release(allocator, memory);
}

uint64_t ak_task_runtime_deadline(const struct ak_task_clock *clock, uint64_t duration) {
    uint64_t now = clock->now(clock);
    if (duration > (UINT64_MAX - 1 - now) / 1000000) {
        return UINT64_MAX - 1;
    }
    return now + duration * 1000000;
}

bool ak_task_runtime_wait_until(const struct ak_task_clock *clock, uint64_t *wake, uint64_t deadline) {
    if (deadline == 0) {
        if (wake != NULL) {
            *wake = 0;
        }
        return true;
    }
    if (clock->now(clock) >= deadline) {
        return true;
    }
    if (wake != NULL && deadline < *wake) {
        *wake = deadline;
    }
    return false;
}

void ak_task_runtime_wait(const struct ak_task_clock *clock, uint64_t deadline) {
    if (deadline == 0) {
        return;
    }
    // A timed wake must have a clock and a registered deadline.
    if (clock == NULL || deadline == UINT64_MAX) {
        abort();
    }
    clock->wait(clock, deadline);
}

#ifndef AK_TASK_CUSTOM_PROVIDERS
static void *system_allocate(const struct ak_task_allocator *allocator, size_t size) {
    (void)allocator;
    return malloc(size);
}

static void system_release(const struct ak_task_allocator *allocator, void *memory) {
    (void)allocator;
    free(memory);
}

const struct ak_task_allocator *ak_task_runtime_entry_allocator(void) {
    static const struct ak_task_allocator allocator = {system_allocate, system_release};
    return &allocator;
}

#ifdef _WIN32
static uint64_t monotonic_nanos(const struct ak_task_clock *clock) {
    LARGE_INTEGER frequency;
    LARGE_INTEGER counter;
    (void)clock;
    if (!QueryPerformanceFrequency(&frequency) || !QueryPerformanceCounter(&counter) ||
        frequency.QuadPart <= 0) {
        abort();
    }
    uint64_t ticks = (uint64_t)counter.QuadPart;
    uint64_t hz = (uint64_t)frequency.QuadPart;
    return (ticks / hz) * 1000000000 + (ticks % hz) * 1000000000 / hz;
}

static void monotonic_wait(const struct ak_task_clock *clock, uint64_t deadline) {
    uint64_t now = clock->now(clock);
    if (now < deadline) {
        uint64_t remaining = deadline - now;
        uint64_t milliseconds = remaining / 1000000;
        if (remaining % 1000000 != 0) {
            milliseconds += 1;
        }
        if (milliseconds == 0) {
            milliseconds = 1;
        }
        if (milliseconds > 0xffffffffull) {
            milliseconds = 0xffffffffull;
        }
        Sleep((DWORD)milliseconds);
    }
}
#else
static uint64_t monotonic_nanos(const struct ak_task_clock *clock) {
    (void)clock;
    struct timespec now;
    if (clock_gettime(CLOCK_MONOTONIC, &now) != 0) {
        abort();
    }
    return (uint64_t)now.tv_sec * 1000000000 + (uint64_t)now.tv_nsec;
}

static void monotonic_wait(const struct ak_task_clock *clock, uint64_t deadline) {
    uint64_t now = clock->now(clock);
    if (now < deadline) {
        uint64_t remaining = deadline - now;
        struct timespec delay = {
            .tv_sec = (time_t)(remaining / 1000000000),
            .tv_nsec = (long)(remaining % 1000000000),
        };
        if (nanosleep(&delay, NULL) != 0 && errno != EINTR) {
            abort();
        }
    }
}
#endif

const struct ak_task_clock *ak_task_runtime_entry_clock(void) {
    static const struct ak_task_clock clock = {monotonic_nanos, monotonic_wait};
    return &clock;
}
#endif
