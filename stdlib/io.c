#ifndef _GNU_SOURCE
#define _GNU_SOURCE
#endif

#include <errno.h>
#include <inttypes.h>
#include <signal.h>
#include <spawn.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>

FILE *ak_std_entry_stdin(void) {
    return stdin;
}

FILE *ak_std_entry_stdout(void) {
    return stdout;
}

FILE *ak_std_entry_stderr(void) {
    return stderr;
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

typedef struct {
    size_t length;
    unsigned char bytes[];
} StaticStr;

static uint32_t print_line(FILE *stream, const StaticStr *text) {
    flockfile(stream);
    int wrote_text = text->length == 0 ||
                     fwrite(text->bytes, 1, text->length, stream) == text->length;
    int complete = wrote_text && fputc('\n', stream) != EOF && fflush(stream) == 0;
    funlockfile(stream);
    return !complete;
}

uint32_t ak_std_println(const StaticStr *text) {
    return print_line(stdout, text);
}

uint32_t ak_std_println_to(FILE *const *stream, const StaticStr *text) {
    return print_line(*stream, text);
}

uint32_t ak_std_println_error(FILE *const *stream, const StaticStr *text) {
    return print_line(*stream, text);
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

void ak_std_release_stderr(FILE *stream) {
    (void)stream;
}

uint32_t ak_std_flush_error(FILE *const *stream) {
    return fflush(*stream) == EOF;
}

typedef struct Allocator {
    void *(*resize)(void *, size_t);
    void (*release)(void *);
} Allocator;

void *ak_std_alloc_native(const Allocator *const *allocator, size_t size,
                          void (**release)(void *)) {
    *release = (*allocator)->release;
    return (*allocator)->resize(NULL, size);
}

typedef struct ByteBuffer {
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

struct ByteView {
    uint8_t *data;
    uint32_t length;
};

// The caller holds an exclusive loan for the lifetime of the returned range.
// A nonempty view stays within the initialized prefix of one buffer allocation.
// Empty views may use NULL. Their callers must skip pointer arithmetic and access.
struct ByteView ak_std_view_bytes_mut(ByteBuffer *const *slot) {
    ByteBuffer *buffer = *slot;
    if (buffer == NULL || buffer->length == 0) {
        return (struct ByteView){NULL, 0};
    }
    return (struct ByteView){buffer->bytes, buffer->length};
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

static int valid_range(ByteBuffer *const *slot, uint32_t offset, uint32_t count) {
    uint32_t length = ak_std_byte_len(slot);
    return offset <= length && count <= length - offset;
}

static uint32_t compare_byte_ranges(ByteBuffer *const *left, uint32_t left_offset,
                                    ByteBuffer *const *right, uint32_t right_offset,
                                    uint32_t count) {
    return count != 0
        && memcmp((*left)->bytes + left_offset, (*right)->bytes + right_offset, count) != 0;
}

uint32_t ak_std_equal_byte_ranges(ByteBuffer *const *left, uint32_t left_offset,
                                 ByteBuffer *const *right, uint32_t right_offset,
                                 uint32_t count) {
    if (!valid_range(left, left_offset, count) || !valid_range(right, right_offset, count)) {
        return 2;
    }
    return compare_byte_ranges(left, left_offset, right, right_offset, count);
}

uint32_t ak_std_match_byte_edge(ByteBuffer *const *slot, uint32_t offset, uint32_t count,
                               ByteBuffer *const *needle, uint32_t needle_offset,
                               uint32_t needle_count, uint32_t suffix) {
    if (!valid_range(slot, offset, count) || !valid_range(needle, needle_offset, needle_count)) {
        return 2;
    }
    if (needle_count > count) {
        return 1;
    }
    uint32_t start = suffix ? offset + (count - needle_count) : offset;
    return compare_byte_ranges(slot, start, needle, needle_offset, needle_count);
}

uint32_t ak_std_find_byte(ByteBuffer *const *slot, uint32_t offset, uint32_t count,
                          uint32_t byte, uint32_t *found_offset) {
    if (!valid_range(slot, offset, count)) {
        return 2;
    }
    if (byte > UINT8_MAX) {
        return 3;
    }
    if (count == 0) {
        return 1;
    }
    const uint8_t *start = (*slot)->bytes + offset;
    const uint8_t *found = memchr(start, (int)byte, count);
    if (found == NULL) {
        return 1;
    }
    *found_offset = offset + (uint32_t)(found - start);
    return 0;
}

uint32_t ak_std_find_bytes(ByteBuffer *const *slot, uint32_t offset, uint32_t count,
                           ByteBuffer *const *needle, uint32_t needle_offset,
                           uint32_t needle_count, uint32_t *found_offset) {
    if (!valid_range(slot, offset, count) || !valid_range(needle, needle_offset, needle_count)) {
        return 2;
    }
    if (needle_count == 0) {
        *found_offset = offset;
        return 0;
    }
    if (needle_count > count) {
        return 1;
    }
    const uint8_t *start = (*slot)->bytes + offset;
    const uint8_t *found = memmem(start, count, (*needle)->bytes + needle_offset, needle_count);
    if (found == NULL) {
        return 1;
    }
    *found_offset = offset + (uint32_t)(found - start);
    return 0;
}

uint32_t ak_std_find_last_byte(ByteBuffer *const *slot, uint32_t offset, uint32_t count,
                              uint32_t byte, uint32_t *found_offset) {
    if (!valid_range(slot, offset, count)) {
        return 2;
    }
    if (byte > UINT8_MAX) {
        return 3;
    }
    for (uint32_t end = offset + count; end > offset; --end) {
        if ((*slot)->bytes[end - 1] == byte) {
            *found_offset = end - 1;
            return 0;
        }
    }
    return 1;
}

uint32_t ak_std_find_last_bytes(ByteBuffer *const *slot, uint32_t offset, uint32_t count,
                               ByteBuffer *const *needle, uint32_t needle_offset,
                               uint32_t needle_count, uint32_t *found_offset) {
    if (!valid_range(slot, offset, count) || !valid_range(needle, needle_offset, needle_count)) {
        return 2;
    }
    if (needle_count > count) {
        return 1;
    }
    if (needle_count == 0) {
        *found_offset = offset + count;
        return 0;
    }
    const uint8_t *haystack = (*slot)->bytes;
    const uint8_t *pattern = (*needle)->bytes + needle_offset;
    uint32_t last = needle_count - 1;
    for (uint32_t end = offset + count; end - offset >= needle_count; --end) {
        uint32_t start = end - needle_count;
        if (haystack[end - 1] == pattern[last] && memcmp(haystack + start, pattern, last) == 0) {
            *found_offset = start;
            return 0;
        }
    }
    return 1;
}

static uint32_t write_bytes(FILE *stream, ByteBuffer *const *slot,
                            uint32_t offset, uint32_t count, uint32_t *written) {
    *written = 0;
    if (!valid_range(slot, offset, count)) {
        return 2;
    }
    if (count != 0) {
        *written = (uint32_t)fwrite((*slot)->bytes + offset, 1, count, stream);
    }
    return *written != count;
}

uint32_t ak_std_write_bytes_to(FILE *const *stream, ByteBuffer *const *slot,
                              uint32_t offset, uint32_t count) {
    uint32_t written;
    write_bytes(*stream, slot, offset, count, &written);
    return written;
}

uint32_t ak_std_write_output_bytes(FILE *const *stream, ByteBuffer *const *slot,
                                  uint32_t offset, uint32_t count, uint32_t *written) {
    return write_bytes(*stream, slot, offset, count, written);
}

uint32_t ak_std_write_error_bytes(FILE *const *stream, ByteBuffer *const *slot,
                                 uint32_t offset, uint32_t count, uint32_t *written) {
    return write_bytes(*stream, slot, offset, count, written);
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

// Shared with native standard modules that produce bytes directly.
uint32_t ak_std_append_raw(ByteBuffer **destination, const Allocator *const *allocator,
                           const uint8_t *bytes, size_t count) {
    uint32_t length = ak_std_byte_len(destination);
    if (count > UINT32_MAX - length) {
        return 2;
    }
    if (count == 0) {
        return 0;
    }
    uint32_t new_length = length + (uint32_t)count;
    if (ak_std_reserve_bytes(destination, allocator, new_length)) {
        return 3;
    }
    ByteBuffer *buffer = *destination;
    memcpy(buffer->bytes + length, bytes, count);
    buffer->length = new_length;
    return 0;
}

const uint8_t *ak_std_byte_data(ByteBuffer *const *slot) {
    return *slot == NULL ? NULL : (*slot)->bytes;
}

void ak_std_truncate_bytes(ByteBuffer **slot, uint32_t length) {
    if (*slot != NULL && length <= (*slot)->length) {
        (*slot)->length = length;
    }
}

uint32_t ak_std_append_bytes(ByteBuffer **destination, const Allocator *const *allocator,
                             ByteBuffer *const *source, uint32_t offset, uint32_t count) {
    if (!valid_range(source, offset, count)) {
        return 1;
    }
    const uint8_t *bytes = count == 0 ? NULL : (*source)->bytes + offset;
    return ak_std_append_raw(destination, allocator, bytes, count);
}

uint32_t ak_std_replace_byte_range(ByteBuffer **destination, const Allocator *const *allocator,
                                    uint32_t offset, uint32_t count, ByteBuffer *const *source,
                                    uint32_t source_offset, uint32_t source_count) {
    if (!valid_range(destination, offset, count) || !valid_range(source, source_offset, source_count)) {
        return 1;
    }
    uint32_t length = ak_std_byte_len(destination);
    if (source_count > UINT32_MAX - (length - count)) {
        return 2;
    }
    if (count == 0 && source_count == 0) {
        return 0;
    }
    uint32_t new_length = length - count + source_count;
    if (ak_std_reserve_bytes(destination, allocator, new_length)) {
        return 3;
    }
    ByteBuffer *buffer = *destination;
    uint32_t tail = offset + count;
    if (source_count != count && tail < length) {
        memmove(buffer->bytes + offset + source_count, buffer->bytes + tail, length - tail);
    }
    if (source_count != 0) {
        memcpy(buffer->bytes + offset, (*source)->bytes + source_offset, source_count);
    }
    buffer->length = new_length;
    return 0;
}

uint32_t ak_std_append_str(ByteBuffer **destination, const Allocator *const *allocator,
                           const StaticStr *text) {
    return ak_std_append_raw(destination, allocator, text->bytes, text->length);
}

uint32_t ak_std_read_uint(ByteBuffer *const *slot, uint32_t offset, uint32_t width,
                          uint32_t big_endian, uint64_t *result) {
    if (width == 0 || width > 8) {
        return 1;
    }
    if (!valid_range(slot, offset, width)) {
        return 2;
    }
    const uint8_t *bytes = (*slot)->bytes + offset;
    uint64_t value = 0;
    for (uint32_t i = 0; i < width; ++i) {
        uint32_t index = big_endian ? i : width - 1 - i;
        value = (value << 8) | bytes[index];
    }
    *result = value;
    return 0;
}

uint32_t ak_std_append_uint(ByteBuffer **slot, const Allocator *const *allocator,
                            uint64_t value, uint32_t width, uint32_t big_endian) {
    if (width == 0 || width > 8) {
        return 1;
    }
    if (width < 8 && (value >> (width * 8)) != 0) {
        return 4;
    }
    uint8_t bytes[8];
    for (uint32_t i = 0; i < width; ++i) {
        uint32_t index = big_endian ? width - 1 - i : i;
        bytes[index] = (uint8_t)value;
        value >>= 8;
    }
    return ak_std_append_raw(slot, allocator, bytes, width);
}

enum Base64Status {
    BASE64_COMPLETE, BASE64_OUT_OF_BOUNDS, BASE64_INVALID_ENCODING,
    BASE64_LIMIT_EXCEEDED, BASE64_ALLOCATION_FAILED
};

static const char base64_alphabet[] =
    "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

uint32_t ak_std_base64_encode(ByteBuffer **destination, const Allocator *const *allocator,
                              ByteBuffer *const *source, uint32_t offset, uint32_t count) {
    if (!valid_range(source, offset, count)) {
        return BASE64_OUT_OF_BOUNDS;
    }
    if (count == 0) {
        return BASE64_COMPLETE;
    }
    uint32_t length = ak_std_byte_len(destination);
    uint64_t encoded_size = ((uint64_t)count + 2) / 3 * 4;
    if (encoded_size > UINT32_MAX - length) {
        return BASE64_LIMIT_EXCEEDED;
    }
    uint32_t new_length = length + (uint32_t)encoded_size;
    if (ak_std_reserve_bytes(destination, allocator, new_length)) {
        return BASE64_ALLOCATION_FAILED;
    }

    const uint8_t *input = (*source)->bytes + offset;
    uint8_t *output = (*destination)->bytes + length;
    while (count >= 3) {
        output[0] = base64_alphabet[input[0] >> 2];
        output[1] = base64_alphabet[((input[0] & 3) << 4) | (input[1] >> 4)];
        output[2] = base64_alphabet[((input[1] & 15) << 2) | (input[2] >> 6)];
        output[3] = base64_alphabet[input[2] & 63];
        input += 3;
        output += 4;
        count -= 3;
    }
    if (count != 0) {
        output[0] = base64_alphabet[input[0] >> 2];
        output[1] = base64_alphabet[(input[0] & 3) << 4];
        output[2] = '=';
        output[3] = '=';
        if (count == 2) {
            output[1] = base64_alphabet[((input[0] & 3) << 4) | (input[1] >> 4)];
            output[2] = base64_alphabet[(input[1] & 15) << 2];
        }
    }
    (*destination)->length = new_length;
    return BASE64_COMPLETE;
}

static int base64_digit(uint8_t byte) {
    if (byte >= 'A' && byte <= 'Z') {
        return byte - 'A';
    }
    if (byte >= 'a' && byte <= 'z') {
        return byte - 'a' + 26;
    }
    if (byte >= '0' && byte <= '9') {
        return byte - '0' + 52;
    }
    if (byte == '+') {
        return 62;
    }
    return byte == '/' ? 63 : -1;
}

uint32_t ak_std_base64_decode(ByteBuffer **destination, const Allocator *const *allocator,
                              ByteBuffer *const *source, uint32_t offset, uint32_t count) {
    if (!valid_range(source, offset, count)) {
        return BASE64_OUT_OF_BOUNDS;
    }
    if (count == 0) {
        return BASE64_COMPLETE;
    }
    if (count % 4 != 0) {
        return BASE64_INVALID_ENCODING;
    }
    const uint8_t *input = (*source)->bytes + offset;
    uint32_t digits = count;
    if (input[digits - 1] == '=') {
        --digits;
        if (input[digits - 1] == '=') {
            --digits;
        }
    }
    // Validate before reserving so invalid input preserves the destination.
    int last_digit = 0;
    for (uint32_t i = 0; i < digits; ++i) {
        last_digit = base64_digit(input[i]);
        if (last_digit < 0) {
            return BASE64_INVALID_ENCODING;
        }
    }
    uint32_t padding = count - digits;
    if ((padding == 2 && (last_digit & 15) != 0) ||
        (padding == 1 && (last_digit & 3) != 0)) {
        return BASE64_INVALID_ENCODING;
    }
    uint32_t length = ak_std_byte_len(destination);
    uint32_t decoded_size = count / 4 * 3 - padding;
    if (decoded_size > UINT32_MAX - length) {
        return BASE64_LIMIT_EXCEEDED;
    }
    uint32_t new_length = length + decoded_size;
    if (ak_std_reserve_bytes(destination, allocator, new_length)) {
        return BASE64_ALLOCATION_FAILED;
    }

    uint8_t *output = (*destination)->bytes + length;
    uint32_t bits = 0;
    uint32_t pending = 0;
    for (uint32_t i = 0; i < digits; ++i) {
        bits = (bits << 6) | (uint32_t)base64_digit(input[i]);
        pending += 6;
        if (pending >= 8) {
            pending -= 8;
            *output++ = (uint8_t)(bits >> pending);
        }
    }
    (*destination)->length = new_length;
    return BASE64_COMPLETE;
}

static uint32_t ascii_digit_value(uint8_t byte) {
    if (byte >= '0' && byte <= '9') {
        return byte - '0';
    }
    if (byte >= 'A' && byte <= 'Z') {
        return byte - 'A' + 10;
    }
    if (byte >= 'a' && byte <= 'z') {
        return byte - 'a' + 10;
    }
    return UINT32_MAX;
}

enum HexStatus {
    HEX_COMPLETE, HEX_OUT_OF_BOUNDS, HEX_INVALID_ENCODING,
    HEX_LIMIT_EXCEEDED, HEX_ALLOCATION_FAILED
};

uint32_t ak_std_hex_encode(ByteBuffer **destination, const Allocator *const *allocator,
                           ByteBuffer *const *source, uint32_t offset, uint32_t count,
                           uint32_t uppercase) {
    if (!valid_range(source, offset, count)) {
        return HEX_OUT_OF_BOUNDS;
    }
    if (count == 0) {
        return HEX_COMPLETE;
    }
    uint32_t length = ak_std_byte_len(destination);
    if (count > (UINT32_MAX - length) / 2) {
        return HEX_LIMIT_EXCEEDED;
    }
    uint32_t new_length = length + count * 2;
    if (ak_std_reserve_bytes(destination, allocator, new_length)) {
        return HEX_ALLOCATION_FAILED;
    }

    const char *digits = uppercase ? "0123456789ABCDEF" : "0123456789abcdef";
    const uint8_t *input = (*source)->bytes + offset;
    uint8_t *output = (*destination)->bytes + length;
    for (uint32_t i = 0; i < count; ++i) {
        output[2 * i] = digits[input[i] >> 4];
        output[2 * i + 1] = digits[input[i] & 15];
    }
    (*destination)->length = new_length;
    return HEX_COMPLETE;
}

uint32_t ak_std_hex_decode(ByteBuffer **destination, const Allocator *const *allocator,
                           ByteBuffer *const *source, uint32_t offset, uint32_t count) {
    if (!valid_range(source, offset, count)) {
        return HEX_OUT_OF_BOUNDS;
    }
    if (count == 0) {
        return HEX_COMPLETE;
    }
    if (count % 2 != 0) {
        return HEX_INVALID_ENCODING;
    }
    const uint8_t *input = (*source)->bytes + offset;
    for (uint32_t i = 0; i < count; ++i) {
        if (ascii_digit_value(input[i]) >= 16) {
            return HEX_INVALID_ENCODING;
        }
    }

    uint32_t length = ak_std_byte_len(destination);
    if (count / 2 > UINT32_MAX - length) {
        return HEX_LIMIT_EXCEEDED;
    }
    uint32_t new_length = length + count / 2;
    if (ak_std_reserve_bytes(destination, allocator, new_length)) {
        return HEX_ALLOCATION_FAILED;
    }
    uint8_t *output = (*destination)->bytes + length;
    for (uint32_t i = 0; i < count; i += 2) {
        output[i / 2] = (uint8_t)((ascii_digit_value(input[i]) << 4) |
                                  ascii_digit_value(input[i + 1]));
    }
    (*destination)->length = new_length;
    return HEX_COMPLETE;
}

uint32_t ak_std_hash_crc32(ByteBuffer *const *slot, uint32_t offset, uint32_t count,
                            uint32_t *result) {
    if (!valid_range(slot, offset, count)) {
        return 1;
    }
    uint32_t crc = UINT32_MAX;
    for (uint32_t i = 0; i < count; ++i) {
        crc ^= (*slot)->bytes[offset + i];
        for (unsigned bit = 0; bit < 8; ++bit) {
            crc = (crc >> 1) ^ (UINT32_C(0xedb88320) & (0u - (crc & 1)));
        }
    }
    *result = ~crc;
    return 0;
}

uint32_t ak_std_hash_adler32(ByteBuffer *const *slot, uint32_t offset, uint32_t count,
                              uint32_t *result) {
    if (!valid_range(slot, offset, count)) {
        return 1;
    }
    uint32_t a = 1;
    uint32_t b = 0;
    for (uint32_t i = 0; i < count; ++i) {
        a = (a + (*slot)->bytes[offset + i]) % 65521;
        b = (b + a) % 65521;
    }
    *result = (b << 16) | a;
    return 0;
}

uint32_t ak_std_hash_fnv1a_64(ByteBuffer *const *slot, uint32_t offset, uint32_t count,
                               uint64_t *result) {
    if (!valid_range(slot, offset, count)) {
        return 1;
    }
    uint64_t hash = UINT64_C(0xcbf29ce484222325);
    for (uint32_t i = 0; i < count; ++i) {
        hash = (hash ^ (*slot)->bytes[offset + i]) * UINT64_C(0x100000001b3);
    }
    *result = hash;
    return 0;
}

uint32_t ak_std_parse_u64(ByteBuffer *const *slot, uint32_t offset, uint32_t count,
                          uint32_t base, uint64_t *result) {
    if (!valid_range(slot, offset, count)) {
        return 1;
    }
    if (base < 2 || base > 36) {
        return 2;
    }
    if (count == 0) {
        return 3;
    }

    uint64_t value = 0;
    const uint8_t *bytes = (*slot)->bytes + offset;
    for (uint32_t i = 0; i < count; ++i) {
        uint32_t digit = ascii_digit_value(bytes[i]);
        if (digit >= base) {
            return 3;
        }
        if (value > (UINT64_MAX - digit) / base) {
            return 4;
        }
        value = value * base + digit;
    }
    *result = value;
    return 0;
}

uint32_t ak_std_append_u64(ByteBuffer **slot, const Allocator *const *allocator,
                           uint64_t value, uint32_t base) {
    static const char digits[] = "0123456789abcdefghijklmnopqrstuvwxyz";
    if (base < 2 || base > sizeof(digits) - 1) {
        return 1;
    }
    uint8_t bytes[64]; // Base 2 needs at most 64 digits.
    size_t start = sizeof(bytes);
    do {
        bytes[--start] = (uint8_t)digits[value % base];
        value /= base;
    } while (value != 0);
    return ak_std_append_raw(slot, allocator, bytes + start, sizeof(bytes) - start);
}

static int valid_codepoint(uint32_t codepoint) {
    return codepoint <= 0x10ffff && (codepoint < 0xd800 || codepoint > 0xdfff);
}

// Return the sequence length, or zero for a malformed or incomplete sequence.
static uint32_t decode_utf8(const uint8_t *bytes, uint32_t remaining, uint32_t *output) {
    uint32_t length;
    uint32_t minimum;
    uint32_t codepoint;
    uint8_t first = bytes[0];
    if (first <= 0x7f) {
        *output = first;
        return 1;
    } else if (first >= 0xc2 && first <= 0xdf) {
        length = 2;
        minimum = 0x80;
        codepoint = first & 0x1f;
    } else if (first >= 0xe0 && first <= 0xef) {
        length = 3;
        minimum = 0x800;
        codepoint = first & 0x0f;
    } else if (first >= 0xf0 && first <= 0xf4) {
        length = 4;
        minimum = 0x10000;
        codepoint = first & 0x07;
    } else {
        return 0;
    }
    if (remaining < length) {
        return 0;
    }
    for (uint32_t i = 1; i < length; ++i) {
        if ((bytes[i] & 0xc0) != 0x80) {
            return 0;
        }
        codepoint = (codepoint << 6) | (bytes[i] & 0x3f);
    }
    if (codepoint < minimum || !valid_codepoint(codepoint)) {
        return 0;
    }
    *output = codepoint;
    return length;
}

uint32_t ak_std_count_utf8(ByteBuffer *const *slot, uint32_t offset, uint32_t count,
                            uint32_t *output) {
    if (!valid_range(slot, offset, count)) {
        return 1;
    }
    uint32_t codepoints = 0;
    for (uint32_t index = 0; index < count;) {
        uint32_t codepoint;
        uint32_t length = decode_utf8((*slot)->bytes + offset + index, count - index, &codepoint);
        if (length == 0) {
            *output = offset + index;
            return 2;
        }
        index += length;
        ++codepoints;
    }
    *output = codepoints;
    return 0;
}

uint32_t ak_std_next_utf8(ByteBuffer *const *slot, uint32_t *cursor, uint32_t end,
                          uint32_t *output) {
    uint32_t offset = *cursor;
    if (offset > end || end > ak_std_byte_len(slot)) {
        return 3;
    }
    if (offset == end) {
        return 1;
    }
    uint32_t length = decode_utf8((*slot)->bytes + offset, end - offset, output);
    if (length == 0) {
        *output = offset;
        return 2;
    }
    *cursor += length;
    return 0;
}

uint32_t ak_std_append_utf8(ByteBuffer **slot, const Allocator *const *allocator,
                             uint32_t codepoint) {
    if (!valid_codepoint(codepoint)) {
        return 1;
    }
    uint8_t bytes[4];
    size_t length;
    if (codepoint <= 0x7f) {
        length = 1;
        bytes[0] = (uint8_t)codepoint;
    } else if (codepoint <= 0x7ff) {
        length = 2;
        bytes[0] = (uint8_t)(0xc0 | (codepoint >> 6));
    } else if (codepoint <= 0xffff) {
        length = 3;
        bytes[0] = (uint8_t)(0xe0 | (codepoint >> 12));
    } else {
        length = 4;
        bytes[0] = (uint8_t)(0xf0 | (codepoint >> 18));
    }
    for (size_t i = length; i > 1; --i) {
        bytes[i - 1] = (uint8_t)(0x80 | (codepoint & 0x3f));
        codepoint >>= 6;
    }
    return ak_std_append_raw(slot, allocator, bytes, length);
}

enum ReadStatus {
    READ_COMPLETE, READ_IO_ERROR, READ_LIMIT_EXCEEDED, READ_ALLOCATION_FAILED, READ_EOF
};

static uint32_t read_up_to(FILE *stream, ByteBuffer **slot,
                           const Allocator *const *allocator, uint32_t limit,
                           int require_eof) {
    uint32_t length = ak_std_byte_len(slot);
    if (length > limit) {
        return READ_LIMIT_EXCEEDED;
    }
    for (;;) {
        if (length == limit && !require_eof) {
            return READ_COMPLETE;
        }
        ByteBuffer *buffer = *slot;
        if (length == limit || buffer == NULL || length == buffer->capacity) {
            // Leave the next byte unread when the limit or a failed allocation stops the read.
            int next = fgetc(stream);
            if (next == EOF) {
                return ferror(stream) ? READ_IO_ERROR : READ_EOF;
            }
            if (ungetc(next, stream) == EOF) {
                return READ_IO_ERROR;
            }
            if (length == limit) {
                return READ_LIMIT_EXCEEDED;
            }
            buffer = grow(slot, *allocator, length + 1, limit);
            if (buffer == NULL) {
                return READ_ALLOCATION_FAILED;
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
            return ferror(stream) ? READ_IO_ERROR : READ_EOF;
        }
    }
}

static uint32_t read_to_end(FILE *stream, ByteBuffer **slot,
                            const Allocator *const *allocator, uint32_t limit) {
    uint32_t result = read_up_to(stream, slot, allocator, limit, 1);
    return result == READ_EOF ? READ_COMPLETE : result;
}

static uint32_t read_bytes(FILE *stream, ByteBuffer **slot,
                           const Allocator *const *allocator, uint32_t count) {
    uint32_t length = ak_std_byte_len(slot);
    if (count > UINT32_MAX - length) {
        return READ_LIMIT_EXCEEDED;
    }
    return read_up_to(stream, slot, allocator, length + count, 0);
}

uint32_t ak_std_read_stdin_to_end(ByteBuffer **slot, const Allocator *const *allocator,
                                 uint32_t limit) {
    return read_to_end(stdin, slot, allocator, limit);
}

uint32_t ak_std_read_to_end_from(FILE *const *stream, ByteBuffer **slot,
                                const Allocator *const *allocator, uint32_t limit) {
    return read_to_end(*stream, slot, allocator, limit);
}

uint32_t ak_std_read_bytes_from(FILE *const *stream, ByteBuffer **slot,
                               const Allocator *const *allocator, uint32_t count) {
    return read_bytes(*stream, slot, allocator, count);
}

typedef struct {
    FILE *stream;
    int writable;
} File;

File *ak_std_empty_file(void) {
    return NULL;
}

enum OpenStatus {
    OPEN_COMPLETE, OPEN_ALREADY_OPEN, OPEN_INVALID_PATH, OPEN_NOT_FOUND,
    OPEN_PERMISSION_DENIED, OPEN_ALLOCATION_FAILED, OPEN_IO_ERROR
};

static uint32_t open_file(File **file, ByteBuffer *const *path, int writable) {
    if (*file != NULL) {
        return OPEN_ALREADY_OPEN;
    }
    uint32_t length = ak_std_byte_len(path);
    if (length == 0 || memchr((*path)->bytes, 0, length) != NULL) {
        return OPEN_INVALID_PATH;
    }
    File *opened = malloc(sizeof(*opened));
    if (opened == NULL) {
        return OPEN_ALLOCATION_FAILED;
    }
    char *name = malloc((size_t)length + 1);
    if (name == NULL) {
        free(opened);
        return OPEN_ALLOCATION_FAILED;
    }
    memcpy(name, (*path)->bytes, length);
    name[length] = '\0';
    opened->stream = fopen(name, writable ? "wbe" : "rbe");
    int error = errno;
    free(name);
    if (opened->stream != NULL) {
        opened->writable = writable;
        *file = opened;
        return OPEN_COMPLETE;
    }
    free(opened);
    switch (error) {
    case ENOENT:
    case ENOTDIR:
        return OPEN_NOT_FOUND;
    case EACCES:
    case EPERM:
        return OPEN_PERMISSION_DENIED;
    case ENAMETOOLONG:
        return OPEN_INVALID_PATH;
    case ENOMEM:
        return OPEN_ALLOCATION_FAILED;
    default:
        return OPEN_IO_ERROR;
    }
}

uint32_t ak_std_open_read(File **file, ByteBuffer *const *path) {
    return open_file(file, path, 0);
}

uint32_t ak_std_open_write(File **file, ByteBuffer *const *path) {
    return open_file(file, path, 1);
}

uint32_t ak_std_read_file_to_end(File **file, ByteBuffer **slot,
                                const Allocator *const *allocator, uint32_t limit) {
    return *file == NULL || (*file)->writable
        ? READ_IO_ERROR : read_to_end((*file)->stream, slot, allocator, limit);
}

uint32_t ak_std_read_file_bytes(File **file, ByteBuffer **slot,
                               const Allocator *const *allocator, uint32_t count) {
    return *file == NULL || (*file)->writable
        ? READ_IO_ERROR : read_bytes((*file)->stream, slot, allocator, count);
}

uint32_t ak_std_write_file_bytes(File **file, ByteBuffer *const *slot,
                                 uint32_t offset, uint32_t count, uint32_t *written) {
    if (*file == NULL || !(*file)->writable) {
        return 3;
    }
    return write_bytes((*file)->stream, slot, offset, count, written);
}

uint32_t ak_std_flush_file(File **file) {
    return *file == NULL || !(*file)->writable || fflush((*file)->stream) == EOF;
}

enum SeekStatus {
    SEEK_COMPLETE, SEEK_NOT_OPEN, SEEK_NOT_SEEKABLE, SEEK_OUT_OF_RANGE, SEEK_IO_ERROR
};

static uint32_t seek_error(int error) {
    switch (error) {
    case ESPIPE:
        return SEEK_NOT_SEEKABLE;
    case EINVAL:
    case EOVERFLOW:
        return SEEK_OUT_OF_RANGE;
    default:
        return SEEK_IO_ERROR;
    }
}

uint32_t ak_std_seek_file(File **file, uint64_t offset, uint32_t from_end) {
    if (*file == NULL) {
        return SEEK_NOT_OPEN;
    }
    if (offset > INT64_MAX) {
        return SEEK_OUT_OF_RANGE;
    }
    off_t distance = (off_t)offset;
    if (fseeko((*file)->stream, from_end ? -distance : distance,
               from_end ? SEEK_END : SEEK_SET) != 0) {
        return seek_error(errno);
    }
    return SEEK_COMPLETE;
}

uint32_t ak_std_file_position(File **file, uint64_t *offset) {
    if (*file == NULL) {
        return SEEK_NOT_OPEN;
    }
    off_t position = ftello((*file)->stream);
    if (position == (off_t)-1) {
        return seek_error(errno);
    }
    *offset = (uint64_t)position;
    return SEEK_COMPLETE;
}

uint32_t ak_std_close_file(File *file) {
    if (file == NULL) {
        return 0;
    }
    int failed = fclose(file->stream) == EOF;
    free(file);
    return failed;
}

typedef struct {
    Allocator allocator;
    uint32_t length;
    uint32_t capacity;
    uint64_t items[];
} ArrayList;

ArrayList *ak_std_empty_array_list(void) {
    return NULL;
}

void ak_std_release_array_list(ArrayList *list) {
    if (list != NULL) {
        list->allocator.release(list);
    }
}

uint32_t ak_std_array_list_len(ArrayList *const *slot) {
    return *slot == NULL ? 0 : (*slot)->length;
}

uint32_t ak_std_array_list_capacity(ArrayList *const *slot) {
    return *slot == NULL ? 0 : (*slot)->capacity;
}

void ak_std_array_list_clear(ArrayList **slot) {
    if (*slot != NULL) {
        (*slot)->length = 0;
    }
}

uint32_t ak_std_array_list_reserve(ArrayList **slot, const Allocator *const *allocator,
                                   uint32_t minimum) {
    ArrayList *list = *slot;
    uint32_t current = ak_std_array_list_capacity(slot);
    if (minimum <= current) {
        return 0;
    }
    uint32_t capacity = current == 0 ? 8 : current > UINT32_MAX / 2 ? UINT32_MAX : current * 2;
    if (capacity < minimum) {
        capacity = minimum;
    }
    Allocator selected = list == NULL ? **allocator : list->allocator;
    uint32_t length = ak_std_array_list_len(slot);
    ArrayList *grown = selected.resize(list, sizeof(*grown) + sizeof(uint64_t) * capacity);
    if (grown == NULL) {
        return 1;
    }
    grown->allocator = selected;
    grown->length = length;
    grown->capacity = capacity;
    *slot = grown;
    return 0;
}

uint32_t ak_std_array_list_insert(ArrayList **slot, const Allocator *const *allocator,
                                  uint32_t index, uint64_t value) {
    uint32_t length = ak_std_array_list_len(slot);
    if (index > length || length == UINT32_MAX ||
        ak_std_array_list_reserve(slot, allocator, length + 1)) {
        return 1;
    }
    ArrayList *list = *slot;
    if (index < length) {
        memmove(list->items + index + 1, list->items + index,
                sizeof(uint64_t) * (length - index));
    }
    list->items[index] = value;
    list->length = length + 1;
    return 0;
}

uint32_t ak_std_array_list_append(ArrayList **slot, const Allocator *const *allocator,
                                  uint64_t value) {
    return ak_std_array_list_insert(slot, allocator, ak_std_array_list_len(slot), value);
}

uint32_t ak_std_array_list_get(ArrayList *const *slot, uint32_t index, uint64_t *output) {
    if (index >= ak_std_array_list_len(slot)) {
        return 1;
    }
    *output = (*slot)->items[index];
    return 0;
}

uint32_t ak_std_array_list_pop(ArrayList **slot, uint64_t *output) {
    if (ak_std_array_list_len(slot) == 0) {
        return 1;
    }
    ArrayList *list = *slot;
    *output = list->items[--list->length];
    return 0;
}

uint32_t ak_std_array_list_ordered_remove(ArrayList **slot, uint32_t index, uint64_t *output) {
    if (index >= ak_std_array_list_len(slot)) {
        return 1;
    }
    ArrayList *list = *slot;
    *output = list->items[index];
    --list->length;
    if (index < list->length) {
        memmove(list->items + index, list->items + index + 1,
                sizeof(uint64_t) * (list->length - index));
    }
    return 0;
}

static void sift_down(uint64_t *items, uint32_t root, uint32_t length) {
    uint64_t value = items[root];
    while (root < length / 2) {
        uint32_t child = 2 * root + 1;
        if (child + 1 < length && items[child] < items[child + 1]) {
            ++child;
        }
        if (value >= items[child]) {
            break;
        }
        items[root] = items[child];
        root = child;
    }
    items[root] = value;
}

void ak_std_array_list_sort(ArrayList **slot) {
    uint32_t length = ak_std_array_list_len(slot);
    if (length < 2) {
        return;
    }
    uint64_t *items = (*slot)->items;
    for (uint32_t parent = length / 2; parent != 0; --parent) {
        sift_down(items, parent - 1, length);
    }
    for (uint32_t end = length - 1; end != 0; --end) {
        uint64_t maximum = items[0];
        items[0] = items[end];
        items[end] = maximum;
        sift_down(items, 0, end);
    }
}

uint32_t ak_std_array_list_lower_bound(ArrayList *const *slot, uint64_t value) {
    uint32_t first = 0;
    uint32_t end = ak_std_array_list_len(slot);
    while (first < end) {
        uint32_t middle = first + (end - first) / 2;
        if ((*slot)->items[middle] < value) {
            first = middle + 1;
        } else {
            end = middle;
        }
    }
    return first;
}

typedef struct {
    union {
        uint64_t number;
        const uint8_t *bytes;
    } data;
    uint32_t length;
} MapKey;

typedef struct {
    uint64_t hash; // Zero marks an empty bucket.
    MapKey key;
    uint64_t value;
} MapEntry;

typedef struct {
    Allocator allocator;
    uint32_t length;
    uint32_t capacity;
    MapEntry entries[];
} HashMap;

static uint64_t map_hash(MapKey key, int strings) {
    uint64_t hash;
    if (strings) {
        hash = UINT64_C(14695981039346656037);
        for (uint32_t i = 0; i < key.length; ++i) {
            hash = (hash ^ key.data.bytes[i]) * UINT64_C(1099511628211);
        }
    } else {
        hash = key.data.number;
    }
    hash = (hash ^ (hash >> 30)) * UINT64_C(0xbf58476d1ce4e5b9);
    hash = (hash ^ (hash >> 27)) * UINT64_C(0x94d049bb133111eb);
    hash ^= hash >> 31;
    return hash == 0 ? 1 : hash;
}

static int map_keys_equal(MapKey left, MapKey right, int strings) {
    if (!strings) {
        return left.data.number == right.data.number;
    }
    return left.length == right.length &&
           (left.length == 0 || memcmp(left.data.bytes, right.data.bytes, left.length) == 0);
}

static uint32_t map_bucket(const HashMap *map, MapKey key, uint64_t hash, int strings) {
    uint32_t mask = map->capacity - 1;
    uint32_t index = (uint32_t)hash & mask;
    while (map->entries[index].hash != 0 &&
           !(map->entries[index].hash == hash && map_keys_equal(map->entries[index].key, key, strings))) {
        index = (index + 1) & mask;
    }
    return index;
}

static uint32_t map_capacity_limit(uint32_t capacity) {
    return capacity - capacity / 4;
}

static uint32_t map_reserve(HashMap **slot, const Allocator *allocator,
                            uint32_t minimum, int strings) {
    HashMap *map = *slot;
    uint32_t capacity = map == NULL ? 0 : map->capacity;
    if (minimum <= map_capacity_limit(capacity)) {
        return 0;
    }
    const uint32_t maximum = UINT32_C(1) << 31;
    if (minimum > map_capacity_limit(maximum)) {
        return 1;
    }
    if (capacity == 0) {
        capacity = 8;
    }
    while (minimum > map_capacity_limit(capacity)) {
        capacity *= 2;
    }
    Allocator selected = map == NULL ? *allocator : map->allocator;
    size_t entries_size = sizeof(MapEntry) * capacity;
    HashMap *grown = selected.resize(NULL, sizeof(*grown) + entries_size);
    if (grown == NULL) {
        return 1;
    }
    grown->allocator = selected;
    grown->length = map == NULL ? 0 : map->length;
    grown->capacity = capacity;
    memset(grown->entries, 0, entries_size);
    if (map != NULL) {
        for (uint32_t i = 0; i < map->capacity; ++i) {
            MapEntry entry = map->entries[i];
            if (entry.hash != 0) {
                grown->entries[map_bucket(grown, entry.key, entry.hash, strings)] = entry;
            }
        }
        selected.release(map);
    }
    *slot = grown;
    return 0;
}

static uint32_t map_put(HashMap **slot, const Allocator *allocator,
                        MapKey key, uint64_t value, int strings) {
    HashMap *map = *slot;
    uint64_t hash = map_hash(key, strings);
    uint32_t index = 0;
    if (map != NULL) {
        index = map_bucket(map, key, hash, strings);
        if (map->entries[index].hash != 0) {
            map->entries[index].value = value;
            return 0;
        }
        allocator = &map->allocator;
    }

    uint8_t *owned_key = NULL;
    if (strings && key.length != 0) {
        owned_key = allocator->resize(NULL, key.length);
        if (owned_key == NULL) {
            return 1;
        }
        memcpy(owned_key, key.data.bytes, key.length);
        key.data.bytes = owned_key;
    }
    if (map == NULL || map->length == map_capacity_limit(map->capacity)) {
        uint32_t minimum = map == NULL ? 1 : map->length + 1;
        if (map_reserve(slot, allocator, minimum, strings)) {
            if (owned_key != NULL) {
                allocator->release(owned_key);
            }
            return 1;
        }
        map = *slot;
        index = map_bucket(map, key, hash, strings);
    }
    map->entries[index] = (MapEntry){hash, key, value};
    ++map->length;
    return 0;
}

static uint32_t map_get(const HashMap *map, MapKey key, uint64_t *value, int strings) {
    if (map == NULL) {
        return 1;
    }
    MapEntry entry = map->entries[map_bucket(map, key, map_hash(key, strings), strings)];
    if (entry.hash == 0) {
        return 1;
    }
    *value = entry.value;
    return 0;
}

static uint32_t map_remove(HashMap *map, MapKey key, int strings) {
    if (map == NULL) {
        return 1;
    }
    uint32_t hole = map_bucket(map, key, map_hash(key, strings), strings);
    MapEntry removed = map->entries[hole];
    if (removed.hash == 0) {
        return 1;
    }
    if (strings && removed.key.length != 0) {
        map->allocator.release((void *)removed.key.data.bytes);
    }

    // Move entries whose probe sequence crossed the hole so they remain findable.
    uint32_t mask = map->capacity - 1;
    for (uint32_t i = (hole + 1) & mask; map->entries[i].hash != 0; i = (i + 1) & mask) {
        uint32_t home = (uint32_t)map->entries[i].hash & mask;
        if (((hole - home) & mask) < ((i - home) & mask)) {
            map->entries[hole] = map->entries[i];
            hole = i;
        }
    }
    map->entries[hole] = (MapEntry){0};
    --map->length;
    return 0;
}

static uint32_t map_next_bucket(const HashMap *map, uint32_t index) {
    while (index < map->capacity && map->entries[index].hash == 0) {
        ++index;
    }
    return index;
}

HashMap *ak_std_empty_hash_map(void) {
    return NULL;
}

void ak_std_release_hash_map(HashMap *map) {
    if (map != NULL) {
        map->allocator.release(map);
    }
}

uint32_t ak_std_hash_map_len(HashMap *const *slot) {
    return *slot == NULL ? 0 : (*slot)->length;
}

uint32_t ak_std_hash_map_reserve(HashMap **slot, const Allocator *const *allocator,
                                 uint32_t minimum) {
    return map_reserve(slot, *allocator, minimum, 0);
}

uint32_t ak_std_hash_map_put(HashMap **slot, const Allocator *const *allocator,
                             uint64_t key, uint64_t value) {
    return map_put(slot, *allocator, (MapKey){.data.number = key}, value, 0);
}

uint32_t ak_std_hash_map_get(HashMap *const *slot, uint64_t key, uint64_t *value) {
    return map_get(*slot, (MapKey){.data.number = key}, value, 0);
}

uint32_t ak_std_hash_map_remove(HashMap **slot, uint64_t key) {
    return map_remove(*slot, (MapKey){.data.number = key}, 0);
}

uint32_t ak_std_hash_map_next(HashMap *const *slot, uint32_t *cursor,
                              uint64_t *key, uint64_t *value) {
    const HashMap *map = *slot;
    if (map == NULL) {
        return 1;
    }
    uint32_t index = map_next_bucket(map, *cursor);
    if (index >= map->capacity) {
        return 1;
    }
    MapEntry entry = map->entries[index];
    *cursor = index + 1;
    *key = entry.key.data.number;
    *value = entry.value;
    return 0;
}

static MapKey map_byte_key(ByteBuffer *const *slot) {
    const ByteBuffer *buffer = *slot;
    return buffer == NULL || buffer->length == 0 ? (MapKey){.data.bytes = NULL}
        : (MapKey){.data.bytes = buffer->bytes, .length = buffer->length};
}

HashMap *ak_std_empty_string_hash_map(void) {
    return NULL;
}

void ak_std_release_string_hash_map(HashMap *map) {
    if (map == NULL) {
        return;
    }
    for (uint32_t i = 0; i < map->capacity; ++i) {
        MapEntry entry = map->entries[i];
        if (entry.hash != 0 && entry.key.length != 0) {
            map->allocator.release((void *)entry.key.data.bytes);
        }
    }
    ak_std_release_hash_map(map);
}

uint32_t ak_std_string_hash_map_len(HashMap *const *slot) {
    return ak_std_hash_map_len(slot);
}

uint32_t ak_std_string_hash_map_reserve(HashMap **slot, const Allocator *const *allocator,
                                        uint32_t minimum) {
    return map_reserve(slot, *allocator, minimum, 1);
}

uint32_t ak_std_string_hash_map_put(HashMap **slot, const Allocator *const *allocator,
                                    ByteBuffer *const *key, uint64_t value) {
    return map_put(slot, *allocator, map_byte_key(key), value, 1);
}

uint32_t ak_std_string_hash_map_get(HashMap *const *slot, ByteBuffer *const *key, uint64_t *value) {
    return map_get(*slot, map_byte_key(key), value, 1);
}

uint32_t ak_std_string_hash_map_remove(HashMap **slot, ByteBuffer *const *key) {
    return map_remove(*slot, map_byte_key(key), 1);
}

uint32_t ak_std_string_hash_map_next(HashMap *const *slot, uint32_t *cursor,
                                     ByteBuffer **key, const Allocator *const *allocator,
                                     uint64_t *value) {
    const HashMap *map = *slot;
    if (map == NULL) {
        return 1;
    }
    uint32_t index = map_next_bucket(map, *cursor);
    if (index >= map->capacity) {
        return 1;
    }
    MapEntry entry = map->entries[index];
    if (ak_std_reserve_bytes(key, allocator, entry.key.length)) {
        return 2;
    }
    if (entry.key.length != 0) {
        memcpy((*key)->bytes, entry.key.data.bytes, entry.key.length);
    }
    if (*key != NULL) {
        (*key)->length = entry.key.length;
    }
    *cursor = index + 1;
    *value = entry.value;
    return 0;
}

typedef struct {
    Allocator allocator;
    char **argv;
    size_t length;
    size_t capacity;
} Command;

typedef struct {
    void (*release)(void *);
    pid_t pid;
} Child;

Command *ak_std_empty_command(void) {
    return NULL;
}

Child *ak_std_empty_child(void) {
    return NULL;
}

uint32_t ak_std_push_command_arg(Command **slot, const Allocator *const *allocator,
                                ByteBuffer *const *arg) {
    size_t length = ak_std_byte_len(arg);
    if (length != 0 && memchr((*arg)->bytes, 0, length) != NULL) {
        return 1;
    }

    Command *command = *slot;
    Allocator memory = command == NULL ? **allocator : command->allocator;
    char *value = memory.resize(NULL, length + 1);
    if (value == NULL) {
        return 2;
    }
    if (length != 0) {
        memcpy(value, (*arg)->bytes, length);
    }
    value[length] = '\0';

    if (command == NULL) {
        command = memory.resize(NULL, sizeof(*command));
        if (command == NULL) {
            memory.release(value);
            return 2;
        }
        *command = (Command){.allocator = memory};
    }
    // Leave one extra slot for the argv terminator.
    if (command->length + 1 == command->capacity || command->capacity == 0) {
        size_t limit = SIZE_MAX / sizeof(*command->argv);
        size_t capacity = command->capacity == 0 ? 4 : command->capacity * 2;
        char **argv = capacity <= limit
            ? memory.resize(command->argv, capacity * sizeof(*argv))
            : NULL;
        if (argv == NULL) {
            if (*slot == NULL) {
                memory.release(command);
            }
            memory.release(value);
            return 2;
        }
        command->argv = argv;
        command->capacity = capacity;
    }
    command->argv[command->length++] = value;
    command->argv[command->length] = NULL;
    *slot = command;
    return 0;
}

void ak_std_release_command(Command *command) {
    if (command != NULL) {
        for (size_t i = 0; i < command->length; ++i) {
            command->allocator.release(command->argv[i]);
        }
        command->allocator.release(command->argv);
        command->allocator.release(command);
    }
}

extern char **environ;

// Keep the runtime linkable with libcs that predate the spawn chdir action.
extern int posix_spawn_file_actions_addchdir_np(posix_spawn_file_actions_t *,
                                               const char *) __attribute__((weak));

static uint32_t spawn_child(const Command *command, Child **child_slot,
                            const ByteBuffer *directory, int change_directory) {
    if (*child_slot != NULL) {
        return UINT32_MAX;
    }
    if (command == NULL || command->argv[0][0] == '\0') {
        return UINT32_MAX - 1;
    }
    if (change_directory &&
        (directory == NULL || directory->length == 0 ||
         memchr(directory->bytes, 0, directory->length) != NULL)) {
        return EINVAL;
    }
    if (change_directory && posix_spawn_file_actions_addchdir_np == NULL) {
        return ENOSYS;
    }
    Child *child = command->allocator.resize(NULL, sizeof(*child));
    if (child == NULL) {
        return ENOMEM;
    }
    int error;
    if (change_directory) {
        size_t length = directory->length;
        char *path = command->allocator.resize(NULL, length + 1);
        if (path == NULL) {
            command->allocator.release(child);
            return ENOMEM;
        }
        memcpy(path, directory->bytes, length);
        path[length] = '\0';

        posix_spawn_file_actions_t actions;
        error = posix_spawn_file_actions_init(&actions);
        if (error == 0) {
            error = posix_spawn_file_actions_addchdir_np(&actions, path);
            if (error == 0) {
                error = posix_spawn(&child->pid, command->argv[0], &actions, NULL,
                                    command->argv, environ);
            }
            posix_spawn_file_actions_destroy(&actions);
        }
        command->allocator.release(path);
    } else {
        error = posix_spawn(&child->pid, command->argv[0], NULL, NULL, command->argv, environ);
    }
    if (error != 0) {
        command->allocator.release(child);
        return (uint32_t)error;
    }
    child->release = command->allocator.release;
    *child_slot = child;
    return 0;
}

uint32_t ak_std_spawn_child(Command *const *command, Child **child) {
    return spawn_child(*command, child, NULL, 0);
}

uint32_t ak_std_spawn_child_in(Command *const *command, Child **child,
                               ByteBuffer *const *directory) {
    return spawn_child(*command, child, *directory, 1);
}

enum ChildStatus {
    CHILD_EMPTY,
    CHILD_EXITED,
    CHILD_SIGNALED,
    CHILD_FAILED,
    CHILD_RUNNING,
};

static void release_child(Child **slot) {
    Child *child = *slot;
    *slot = NULL;
    child->release(child);
}

static uint32_t wait_child(Child **slot, uint32_t *output, int options) {
    Child *child = *slot;
    if (child == NULL) {
        return CHILD_EMPTY;
    }
    for (;;) {
        int status;
        pid_t waited = waitpid(child->pid, &status, options);
        if (waited == 0) {
            return CHILD_RUNNING;
        }
        if (waited == -1) {
            if (errno == EINTR) {
                continue;
            }
            *output = (uint32_t)errno;
            if (errno == ECHILD) {
                release_child(slot);
            }
            return CHILD_FAILED;
        }
        if (WIFEXITED(status)) {
            *output = (uint32_t)WEXITSTATUS(status);
            release_child(slot);
            return CHILD_EXITED;
        }
        if (WIFSIGNALED(status)) {
            *output = (uint32_t)WTERMSIG(status);
            release_child(slot);
            return CHILD_SIGNALED;
        }
    }
}

uint32_t ak_std_wait_child(Child *child, uint32_t *output) {
    uint32_t result = wait_child(&child, output, 0);
    if (child != NULL) {
        release_child(&child);
    }
    return result;
}

uint32_t ak_std_try_wait_child(Child **child, uint32_t *output) {
    return wait_child(child, output, WNOHANG);
}

uint32_t ak_std_kill_child(Child **child, uint32_t *output) {
    uint32_t result = wait_child(child, output, WNOHANG);
    if (result != CHILD_RUNNING) {
        return result;
    }
    if (kill((*child)->pid, SIGKILL) == -1 && errno != ESRCH) {
        *output = (uint32_t)errno;
        return CHILD_FAILED;
    }
    return wait_child(child, output, 0);
}
