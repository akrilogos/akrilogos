#include <errno.h>
#include <inttypes.h>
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

static int valid_range(ByteBuffer *const *slot, uint32_t offset, uint32_t count) {
    uint32_t length = ak_std_byte_len(slot);
    return offset <= length && count <= length - offset;
}

uint32_t ak_std_equal_byte_ranges(ByteBuffer *const *left, uint32_t left_offset,
                                 ByteBuffer *const *right, uint32_t right_offset,
                                 uint32_t count) {
    if (!valid_range(left, left_offset, count) || !valid_range(right, right_offset, count)) {
        return 2;
    }
    return count != 0
        && memcmp((*left)->bytes + left_offset, (*right)->bytes + right_offset, count) != 0;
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

uint32_t ak_std_append_bytes(ByteBuffer **destination, const Allocator *const *allocator,
                             ByteBuffer *const *source, uint32_t offset, uint32_t count) {
    if (!valid_range(source, offset, count)) {
        return 1;
    }
    uint32_t length = ak_std_byte_len(destination);
    if (count > UINT32_MAX - length) {
        return 2;
    }
    if (count == 0) {
        return 0;
    }
    if (ak_std_reserve_bytes(destination, allocator, length + count)) {
        return 3;
    }
    ByteBuffer *buffer = *destination;
    memcpy(buffer->bytes + length, (*source)->bytes + offset, count);
    buffer->length = length + count;
    return 0;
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

FILE *ak_std_empty_file(void) {
    return NULL;
}

enum OpenStatus {
    OPEN_COMPLETE, OPEN_ALREADY_OPEN, OPEN_INVALID_PATH, OPEN_NOT_FOUND,
    OPEN_PERMISSION_DENIED, OPEN_ALLOCATION_FAILED, OPEN_IO_ERROR
};

uint32_t ak_std_open_read(FILE **file, ByteBuffer *const *path) {
    if (*file != NULL) {
        return OPEN_ALREADY_OPEN;
    }
    uint32_t length = ak_std_byte_len(path);
    if (length == 0 || memchr((*path)->bytes, 0, length) != NULL) {
        return OPEN_INVALID_PATH;
    }
    char *name = malloc((size_t)length + 1);
    if (name == NULL) {
        return OPEN_ALLOCATION_FAILED;
    }
    memcpy(name, (*path)->bytes, length);
    name[length] = '\0';
    *file = fopen(name, "rbe");
    int error = errno;
    free(name);
    if (*file != NULL) {
        return OPEN_COMPLETE;
    }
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

uint32_t ak_std_read_file_to_end(FILE **file, ByteBuffer **slot,
                                const Allocator *const *allocator, uint32_t limit) {
    return *file == NULL ? READ_IO_ERROR : read_to_end(*file, slot, allocator, limit);
}

uint32_t ak_std_read_file_bytes(FILE **file, ByteBuffer **slot,
                               const Allocator *const *allocator, uint32_t count) {
    return *file == NULL ? READ_IO_ERROR : read_bytes(*file, slot, allocator, count);
}

uint32_t ak_std_close_file(FILE *file) {
    return file != NULL && fclose(file) == EOF;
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

uint32_t ak_std_array_list_reserve(ArrayList **slot, const Allocator *const *allocator,
                                   uint32_t minimum) {
    ArrayList *list = *slot;
    uint32_t current = list == NULL ? 0 : list->capacity;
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

uint32_t ak_std_array_list_append(ArrayList **slot, const Allocator *const *allocator,
                                  uint64_t value) {
    uint32_t length = ak_std_array_list_len(slot);
    if (length == UINT32_MAX || ak_std_array_list_reserve(slot, allocator, length + 1)) {
        return 1;
    }
    (*slot)->items[length] = value;
    (*slot)->length = length + 1;
    return 0;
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

static HashMap *map_grow(HashMap *map, Allocator allocator, int strings) {
    if (map != NULL && map->capacity == (UINT32_C(1) << 31)) {
        return NULL;
    }
    uint32_t capacity = map == NULL ? 8 : map->capacity * 2;
    size_t entries_size = sizeof(MapEntry) * capacity;
    HashMap *grown = allocator.resize(NULL, sizeof(*grown) + entries_size);
    if (grown == NULL) {
        return NULL;
    }
    grown->allocator = allocator;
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
        allocator.release(map);
    }
    return grown;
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
    if (map == NULL || map->length == map->capacity - map->capacity / 4) {
        HashMap *grown = map_grow(map, *allocator, strings);
        if (grown == NULL) {
            if (owned_key != NULL) {
                allocator->release(owned_key);
            }
            return 1;
        }
        *slot = map = grown;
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

uint32_t ak_std_spawn_child(Command *const *command_slot, Child **child_slot) {
    if (*child_slot != NULL) {
        return UINT32_MAX;
    }
    const Command *command = *command_slot;
    if (command == NULL || command->argv[0][0] == '\0') {
        return UINT32_MAX - 1;
    }
    Child *child = command->allocator.resize(NULL, sizeof(*child));
    if (child == NULL) {
        return ENOMEM;
    }
    int error = posix_spawn(&child->pid, command->argv[0], NULL, NULL, command->argv, environ);
    if (error != 0) {
        command->allocator.release(child);
        return (uint32_t)error;
    }
    child->release = command->allocator.release;
    *child_slot = child;
    return 0;
}

uint32_t ak_std_wait_child(Child *child, uint32_t *output) {
    if (child == NULL) {
        return 0;
    }
    int status;
    for (;;) {
        if (waitpid(child->pid, &status, 0) == -1) {
            if (errno == EINTR) {
                continue;
            }
            *output = (uint32_t)errno;
            child->release(child);
            return 3;
        }
        if (WIFEXITED(status)) {
            *output = (uint32_t)WEXITSTATUS(status);
            child->release(child);
            return 1;
        }
        if (WIFSIGNALED(status)) {
            *output = (uint32_t)WTERMSIG(status);
            child->release(child);
            return 2;
        }
    }
}
