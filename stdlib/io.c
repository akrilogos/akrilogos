#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

FILE *ak_std_entry_stdin(void) {
    return stdin;
}

FILE *ak_std_entry_stdout(void) {
    return stdout;
}

static uint32_t read_byte(FILE *stream) {
    int byte = fgetc(stream);
    if (byte != EOF) {
        return (uint32_t)byte;
    }
    return ferror(stream) ? 257u : 256u;
}

static uint32_t write_byte(FILE *stream, uint32_t byte) {
    return byte > UINT8_MAX || fputc((int)byte, stream) == EOF;
}

static uint32_t write_u64(FILE *stream, uint64_t value) {
    return fprintf(stream, "%" PRIu64, value) < 0;
}

uint32_t ak_std_read_byte(void) {
    return read_byte(stdin);
}

uint32_t ak_std_write_byte(uint32_t byte) {
    return write_byte(stdout, byte);
}

uint32_t ak_std_write_u64(uint64_t value) {
    return write_u64(stdout, value);
}

uint32_t ak_std_flush_stdout(void) {
    return fflush(stdout) == EOF;
}

uint32_t ak_std_write_u32(uint32_t value) {
    return write_u64(stdout, value);
}

uint32_t ak_std_read_byte_from(FILE *const *stream) {
    return read_byte(*stream);
}

uint32_t ak_std_write_byte_to(FILE *const *stream, uint32_t byte) {
    return write_byte(*stream, byte);
}

uint32_t ak_std_write_u32_to(FILE *const *stream, uint32_t value) {
    return write_u64(*stream, value);
}

uint32_t ak_std_write_u64_to(FILE *const *stream, uint64_t value) {
    return write_u64(*stream, value);
}

uint32_t ak_std_flush_output(FILE *const *stream) {
    return fflush(*stream) == EOF;
}

void ak_std_release_stdin(FILE *stream) {
    // The C runtime owns the standard streams.
    (void)stream;
}

void ak_std_release_stdout(FILE *stream) {
    (void)stream;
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

void ak_std_clear_bytes(ByteBuffer **slot) {
    if (*slot != NULL) {
        (*slot)->length = 0;
    }
}

uint32_t ak_std_write_bytes_to(FILE *const *stream, ByteBuffer *const *slot,
                              uint32_t offset, uint32_t count) {
    uint32_t length = ak_std_byte_len(slot);
    if (offset > length || count > length - offset || count == 0) {
        return 0;
    }
    return (uint32_t)fwrite((*slot)->bytes + offset, 1, count, *stream);
}

// The requested capacity exceeds the current capacity and is at most limit.
static ByteBuffer *grow(ByteBuffer **slot, const Allocator *allocator,
                        uint32_t minimum, uint32_t limit) {
    ByteBuffer *buffer = *slot;
    uint32_t length = ak_std_byte_len(slot);
    uint32_t capacity = 4096;
    if (buffer != NULL) {
        allocator = &buffer->allocator;
        capacity = buffer->capacity > limit / 2 ? limit : buffer->capacity * 2;
    }
    if (capacity > limit) {
        capacity = limit;
    }
    if (capacity < minimum) {
        capacity = minimum;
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

uint32_t ak_std_reserve_bytes(ByteBuffer **slot, const Allocator *const *allocator,
                             uint32_t capacity) {
    uint32_t current = *slot == NULL ? 0 : (*slot)->capacity;
    if (capacity <= current) {
        return 0;
    }
    return grow(slot, *allocator, capacity, UINT32_MAX) == NULL;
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
        buffer = grow(slot, *allocator, ak_std_byte_len(slot) + 1, UINT32_MAX);
        if (buffer == NULL) {
            return 1;
        }
    }
    buffer->bytes[buffer->length++] = (uint8_t)byte;
    return 0;
}

static uint32_t read_to_end(FILE *stream, ByteBuffer **slot,
                           const Allocator *const *allocator, uint32_t limit) {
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
            int next = fgetc(stream);
            if (next == EOF) {
                return ferror(stream) ? io_error : 0;
            }
            if (ungetc(next, stream) == EOF) {
                return io_error;
            }
            if (length == limit) {
                return limit_exceeded;
            }
            buffer = grow(slot, *allocator, length + 1, limit);
            if (buffer == NULL) {
                return allocation_failed;
            }
        }

        uint32_t available = buffer->capacity - length;
        if (limit - length < available) {
            available = limit - length;
        }
        size_t read = fread(buffer->bytes + length, 1, available, stream);
        length += (uint32_t)read;
        buffer->length = length;
        if (read < available) {
            return ferror(stream) ? io_error : 0;
        }
    }
}

uint32_t ak_std_read_stdin_to_end(ByteBuffer **slot, const Allocator *const *allocator,
                                 uint32_t limit) {
    return read_to_end(stdin, slot, allocator, limit);
}

uint32_t ak_std_read_to_end_from(FILE *const *stream, ByteBuffer **slot,
                                const Allocator *const *allocator, uint32_t limit) {
    return read_to_end(*stream, slot, allocator, limit);
}
