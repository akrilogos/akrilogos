#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

uint32_t ak_std_read_byte(void) {
    int byte = fgetc(stdin);
    if (byte != EOF) {
        return (uint32_t)byte;
    }
    return ferror(stdin) ? 257u : 256u;
}

uint32_t ak_std_write_byte(uint32_t byte) {
    return byte > UINT8_MAX || fputc((int)byte, stdout) == EOF;
}

uint32_t ak_std_write_u64(uint64_t value) {
    return fprintf(stdout, "%" PRIu64, value) < 0;
}

uint32_t ak_std_flush_stdout(void) {
    return fflush(stdout) == EOF;
}

uint32_t ak_std_write_u32(uint32_t value) {
    return ak_std_write_u64(value);
}

typedef struct {
    void *(*resize)(void *, size_t);
    void (*release)(void *);
} Allocator;

typedef struct {
    Allocator allocator;
    uint32_t length;
    uint32_t capacity;
    uint8_t bytes[];
} ByteBuffer;

const Allocator *ak_std_system_allocator(void) {
    static const Allocator system = {realloc, free};
    return &system;
}

void ak_std_release_allocator(const Allocator *allocator) {
    // The system allocator has static lifetime and no state to release.
    (void)allocator;
}

ByteBuffer *ak_std_empty_byte_buffer(void) {
    return NULL;
}

void ak_std_release_byte_buffer(ByteBuffer *buffer) {
    if (buffer != NULL) {
        buffer->allocator.release(buffer);
    }
}

uint32_t ak_std_byte_len(ByteBuffer *const *slot) {
    const ByteBuffer *buffer = *slot;
    return buffer == NULL ? 0 : buffer->length;
}

uint32_t ak_std_byte_at(ByteBuffer *const *slot, uint32_t offset) {
    const ByteBuffer *buffer = *slot;
    return buffer != NULL && offset < buffer->length ? buffer->bytes[offset] : 256;
}

// Called only when the buffer is full and its length is below limit.
static ByteBuffer *grow(ByteBuffer **slot, const Allocator *allocator, uint32_t limit) {
    ByteBuffer *buffer = *slot;
    uint32_t length = 0;
    uint32_t capacity = 4096;
    if (buffer != NULL) {
        allocator = &buffer->allocator;
        length = buffer->length;
        capacity = length > limit / 2 ? limit : length * 2;
    }
    if (capacity > limit) {
        capacity = limit;
    }
    // Copy the allocator before resize, which may invalidate the old buffer.
    Allocator selected = *allocator;
    ByteBuffer *grown = selected.resize(buffer, sizeof(*grown) + (size_t)capacity);
    if (grown != NULL) {
        grown->allocator = selected;
        grown->length = length;
        grown->capacity = capacity;
        *slot = grown;
    }
    return grown;
}

uint32_t ak_std_append_byte(ByteBuffer **slot, const Allocator *const *allocator, uint32_t byte) {
    ByteBuffer *buffer = *slot;
    if (byte > UINT8_MAX) {
        return 1;
    }
    if (buffer == NULL || buffer->length == buffer->capacity) {
        if (buffer != NULL && buffer->length == UINT32_MAX) {
            return 1;
        }
        buffer = grow(slot, *allocator, UINT32_MAX);
        if (buffer == NULL) {
            return 1;
        }
    }
    buffer->bytes[buffer->length++] = (uint8_t)byte;
    return 0;
}

uint32_t ak_std_read_stdin_to_end(ByteBuffer **slot, const Allocator *const *allocator,
                                 uint32_t limit) {
    const uint32_t io_error = 1;
    const uint32_t limit_exceeded = 2;
    const uint32_t allocation_failed = 3;

    uint32_t length = ak_std_byte_len(slot);
    if (length > limit) {
        return limit_exceeded;
    }
    for (;;) {
        ByteBuffer *buffer = *slot;
        if (length == limit || buffer == NULL || length == buffer->capacity) {
            // Check for EOF before allocating. Leave the next byte unread if
            // the caller's limit or an allocation failure prevents progress.
            int next = fgetc(stdin);
            if (next == EOF) {
                return ferror(stdin) ? io_error : 0;
            }
            if (ungetc(next, stdin) == EOF) {
                return io_error;
            }
            if (length == limit) {
                return limit_exceeded;
            }
            buffer = grow(slot, *allocator, limit);
            if (buffer == NULL) {
                return allocation_failed;
            }
        }

        uint32_t available = buffer->capacity - length;
        if (limit - length < available) {
            available = limit - length;
        }
        size_t read = fread(buffer->bytes + length, 1, available, stdin);
        length += (uint32_t)read;
        buffer->length = length;
        if (read < available) {
            return ferror(stdin) ? io_error : 0;
        }
    }
}
