#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

struct ak_task_allocator;
struct ak_task_clock;
const struct ak_task_allocator *ak_task_runtime_entry_allocator(void);
void *ak_task_runtime_alloc(const struct ak_task_allocator *, size_t);
void ak_task_runtime_free(const struct ak_task_allocator *, void *);
bool ak_task_runtime_wait_until(const struct ak_task_clock *, uint64_t *, uint64_t);
void ak_task_runtime_wait(const struct ak_task_clock *, uint64_t);

struct frame {
    uint32_t state;
    const struct ak_task_allocator *allocator;
    const struct ak_task_allocator *child_allocator;
    uint32_t depth;
    struct frame *child;
};

struct step {
    uint32_t ready;
    uint8_t item;
    uint32_t result;
};

static struct frame *start(const struct ak_task_allocator *allocator, uint32_t depth) {
    struct frame *frame = ak_task_runtime_alloc(allocator, sizeof(*frame));
    if (frame != NULL) {
        *frame = (struct frame){.allocator = allocator, .child_allocator = allocator, .depth = depth};
    }
    return frame;
}

static void drop(struct frame *frame) {
    if (frame != NULL) {
        drop(frame->child);
        ak_task_runtime_free(frame->allocator, frame);
    }
}

static struct step poll(struct frame *frame, uint64_t *wake) {
    if (frame->depth == 0) {
        if (frame->state == 0) {
            ak_task_runtime_wait_until(NULL, wake, 0);
            frame->state = 1;
            return (struct step){0, 0, 0};
        }
        return (struct step){1, 0, 0};
    }
    if (frame->state == 0) {
        frame->child = start(frame->child_allocator, frame->depth - 1);
        if (frame->child == NULL) {
            return (struct step){1, 0, 1};
        }
        frame->state = 1;
    }
    struct step result = poll(frame->child, wake);
    if (result.ready) {
        drop(frame->child);
        frame->child = NULL;
    }
    return result;
}

int main(void) {
    const struct ak_task_allocator *allocator = ak_task_runtime_entry_allocator();
    for (uint32_t remaining = 100000; remaining != 0; --remaining) {
        struct frame *task = start(allocator, 8);
        if (task == NULL) {
            return 1;
        }
        struct step result;
        for (;;) {
            uint64_t wake = UINT64_MAX;
            result = poll(task, &wake);
            if (result.ready) {
                break;
            }
            ak_task_runtime_wait(NULL, wake);
        }
        drop(task);
        if (result.result != 0) {
            return (int)result.result;
        }
    }
    return 0;
}
