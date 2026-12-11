#ifndef _GNU_SOURCE
#define _GNU_SOURCE
#endif

#include <errno.h>
#include <fcntl.h>
#include <sys/stat.h>
#include <locale.h>
#include <math.h>
#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#ifdef _WIN32
#include <windows.h>
#include <direct.h>
#include <io.h>
#include <process.h>
#include <sys/types.h>
#include <stdarg.h>
#include <wchar.h>
#include <wctype.h>
#define off_t __int64
struct dirent {
    char d_name[1024];
};
typedef struct DIR {
    HANDLE handle;
    WIN32_FIND_DATAW entry;
    struct dirent utf8_entry;
    int first;
} DIR;
static wchar_t *utf8_to_wide(const char *text) {
    int length = MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, text, -1, NULL, 0);
    if (length == 0) {
        return NULL;
    }
    wchar_t *wide = malloc((size_t)length * sizeof(*wide));
    if (wide == NULL ||
        MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, text, -1, wide, length) == 0) {
        free(wide);
        return NULL;
    }
    return wide;
}
static int windows_errno(DWORD error) {
    switch (error) {
    case ERROR_FILE_NOT_FOUND: case ERROR_PATH_NOT_FOUND: return ENOENT;
    case ERROR_ACCESS_DENIED: return EACCES;
    case ERROR_ALREADY_EXISTS: case ERROR_FILE_EXISTS: return EEXIST;
    case ERROR_DIRECTORY: return ENOTDIR;
    case ERROR_DIR_NOT_EMPTY: return ENOTEMPTY;
    case ERROR_DISK_FULL: return ENOSPC;
    case ERROR_NOT_ENOUGH_MEMORY: case ERROR_OUTOFMEMORY: return ENOMEM;
    case ERROR_INVALID_PARAMETER: return EINVAL;
    default: return EIO;
    }
}
static FILE *ak_fopen_utf8(const char *path, const char *mode) {
    wchar_t *wide_path = utf8_to_wide(path);
    wchar_t *wide_mode = utf8_to_wide(mode);
    FILE *file = wide_path != NULL && wide_mode != NULL ? _wfopen(wide_path, wide_mode) : NULL;
    free(wide_path);
    free(wide_mode);
    return file;
}
static int ak_open_utf8(const char *path, int flags, ...) {
    int mode = 0;
    if ((flags & _O_CREAT) != 0) {
        va_list arguments;
        va_start(arguments, flags);
        mode = va_arg(arguments, int);
        va_end(arguments);
    }
    wchar_t *wide_path = utf8_to_wide(path);
    if (wide_path == NULL) {
        errno = EINVAL;
        return -1;
    }
    int result = _wopen(wide_path, flags, mode);
    free(wide_path);
    return result;
}
static int ak_stat_utf8(const char *path, struct stat *metadata) {
    wchar_t *wide_path = utf8_to_wide(path);
    if (wide_path == NULL) {
        errno = EINVAL;
        return -1;
    }
    struct _stat64 wide_metadata;
    int result = _wstat64(wide_path, &wide_metadata);
    int error = errno;
    free(wide_path);
    if (result != 0) {
        errno = error;
        return -1;
    }
    memset(metadata, 0, sizeof(*metadata));
    metadata->st_mode = wide_metadata.st_mode;
    metadata->st_size = wide_metadata.st_size;
    metadata->st_mtime = wide_metadata.st_mtime;
    metadata->st_dev = wide_metadata.st_dev;
    metadata->st_ino = wide_metadata.st_ino;
    return 0;
}
static int ak_unlink_utf8(const char *path) {
    wchar_t *wide = utf8_to_wide(path);
    if (wide == NULL) { errno = EINVAL; return -1; }
    int result = _wunlink(wide);
    free(wide);
    return result;
}
static int ak_rmdir_utf8(const char *path) {
    wchar_t *wide = utf8_to_wide(path);
    if (wide == NULL) { errno = EINVAL; return -1; }
    int result = _wrmdir(wide);
    free(wide);
    return result;
}
static int ak_mkdir_utf8(const char *path, int mode) {
    (void)mode;
    wchar_t *wide = utf8_to_wide(path);
    if (wide == NULL) { errno = EINVAL; return -1; }
    int result = _wmkdir(wide);
    free(wide);
    return result;
}
static int ak_rename_utf8(const char *source, const char *destination) {
    wchar_t *wide_source = utf8_to_wide(source);
    wchar_t *wide_destination = utf8_to_wide(destination);
    if (wide_source == NULL || wide_destination == NULL) {
        free(wide_source);
        free(wide_destination);
        errno = EINVAL;
        return -1;
    }
    int result = _wrename(wide_source, wide_destination);
    free(wide_source);
    free(wide_destination);
    return result;
}
static DIR *ak_opendir_utf8(const char *path) {
    wchar_t *wide_path = utf8_to_wide(path);
    if (wide_path == NULL) {
        errno = EINVAL;
        return NULL;
    }
    size_t length = wcslen(wide_path);
    int needs_separator = length != 0 && wide_path[length - 1] != L'\\' && wide_path[length - 1] != L'/';
    wchar_t *pattern = malloc((length + (size_t)needs_separator + 2) * sizeof(*pattern));
    if (pattern == NULL) {
        free(wide_path);
        errno = ENOMEM;
        return NULL;
    }
    memcpy(pattern, wide_path, length * sizeof(*pattern));
    if (needs_separator) {
        pattern[length++] = L'\\';
    }
    pattern[length++] = L'*';
    pattern[length] = L'\0';
    free(wide_path);
    DIR *directory = calloc(1, sizeof(*directory));
    if (directory == NULL) {
        free(pattern);
        errno = ENOMEM;
        return NULL;
    }
    directory->handle = FindFirstFileW(pattern, &directory->entry);
    DWORD error = GetLastError();
    free(pattern);
    if (directory->handle == INVALID_HANDLE_VALUE) {
        free(directory);
        errno = windows_errno(error);
        return NULL;
    }
    directory->first = 1;
    return directory;
}
static struct dirent *ak_readdir_utf8(DIR *directory) {
    if (!directory->first && !FindNextFileW(directory->handle, &directory->entry)) {
        errno = 0;
        return NULL;
    }
    directory->first = 0;
    int length = WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, directory->entry.cFileName,
                                     -1, directory->utf8_entry.d_name,
                                     sizeof(directory->utf8_entry.d_name), NULL, NULL);
    if (length == 0) {
        errno = EILSEQ;
        return NULL;
    }
    return &directory->utf8_entry;
}
static int ak_closedir_utf8(DIR *directory) {
    BOOL closed = FindClose(directory->handle);
    DWORD error = closed ? ERROR_SUCCESS : GetLastError();
    free(directory);
    if (!closed) {
        errno = windows_errno(error);
        return -1;
    }
    return 0;
}
#define opendir ak_opendir_utf8
#define readdir ak_readdir_utf8
#define closedir ak_closedir_utf8
#define rename ak_rename_utf8
#define fopen ak_fopen_utf8
#define fileno _fileno
#define flockfile _lock_file
#define funlockfile _unlock_file
#define getc_unlocked getc
#define O_CLOEXEC 0
#define O_NONBLOCK 0
#define fsync _commit
#define mkdir ak_mkdir_utf8
#define rmdir ak_rmdir_utf8
#define unlink ak_unlink_utf8
#define open ak_open_utf8
#define close _close
#define read _read
#define write _write
#define stat(path, metadata) ak_stat_utf8((path), (metadata))
#define lstat(path, metadata) ak_stat_utf8((path), (metadata))
#ifndef S_ISLNK
#define S_ISLNK(mode) 0
#endif
typedef intptr_t ssize_t;
static int ak_fseeko(FILE *stream, off_t offset, int origin) {
    return _fseeki64(stream, offset, origin);
}
static off_t ak_ftello(FILE *stream) {
    return (off_t)_ftelli64(stream);
}
static int ak_ftruncate(int file, off_t length) {
    errno_t error = _chsize_s(file, length);
    if (error != 0) {
        errno = error;
        return -1;
    }
    return 0;
}
#define fseeko ak_fseeko
#define ftello ak_ftello
#define ftruncate ak_ftruncate
typedef _locale_t locale_t;
#define LC_NUMERIC_MASK LC_NUMERIC
#define newlocale(mask, name, base) _create_locale((mask), (name))
#define strtof_l(text, end, locale) _strtof_l((text), (end), (locale))
#define strtod_l(text, end, locale) _strtod_l((text), (end), (locale))
#define freelocale(locale) _free_locale(locale)
#define WNOHANG 1
#define SIGKILL 9
#else
#include <dirent.h>
#include <unistd.h>
#include <signal.h>
#include <spawn.h>
#include <sys/wait.h>
#endif

#ifdef _WIN32
static const void *find_bytes(const void *haystack, size_t haystack_length,
                              const void *needle, size_t needle_length) {
    if (needle_length == 0) {
        return haystack;
    }
    if (needle_length > haystack_length) {
        return NULL;
    }
    const uint8_t *bytes = haystack;
    for (size_t offset = 0; offset <= haystack_length - needle_length; ++offset) {
        if (memcmp(bytes + offset, needle, needle_length) == 0) {
            return bytes + offset;
        }
    }
    return NULL;
}
#endif
#ifdef __APPLE__
#include <xlocale.h>
#endif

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
#ifdef _WIN32
    const uint8_t *found = find_bytes(start, count, (*needle)->bytes + needle_offset, needle_count);
#else
    const uint8_t *found = memmem(start, count, (*needle)->bytes + needle_offset, needle_count);
#endif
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

// Reserve writable storage without changing the logical byte length.
uint8_t *ak_std_reserve_byte_tail(ByteBuffer **slot, const Allocator *const *allocator,
                                  uint32_t count) {
    uint32_t length = ak_std_byte_len(slot);
    if (count == 0 || count > UINT32_MAX - length ||
        ak_std_reserve_bytes(slot, allocator, length + count)) {
        return NULL;
    }
    return (*slot)->bytes + length;
}

// Call after writing at most the number of bytes reserved above.
void ak_std_commit_byte_tail(ByteBuffer **slot, uint32_t count) {
    if (count != 0) {
        (*slot)->length += count;
    }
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

// CRC-32/ISO-HDLC, one reflected polynomial update per input byte.
static const uint32_t crc32_table[256] = {
    0x00000000u, 0x77073096u, 0xee0e612cu, 0x990951bau, 0x076dc419u, 0x706af48fu,
    0xe963a535u, 0x9e6495a3u, 0x0edb8832u, 0x79dcb8a4u, 0xe0d5e91eu, 0x97d2d988u,
    0x09b64c2bu, 0x7eb17cbdu, 0xe7b82d07u, 0x90bf1d91u, 0x1db71064u, 0x6ab020f2u,
    0xf3b97148u, 0x84be41deu, 0x1adad47du, 0x6ddde4ebu, 0xf4d4b551u, 0x83d385c7u,
    0x136c9856u, 0x646ba8c0u, 0xfd62f97au, 0x8a65c9ecu, 0x14015c4fu, 0x63066cd9u,
    0xfa0f3d63u, 0x8d080df5u, 0x3b6e20c8u, 0x4c69105eu, 0xd56041e4u, 0xa2677172u,
    0x3c03e4d1u, 0x4b04d447u, 0xd20d85fdu, 0xa50ab56bu, 0x35b5a8fau, 0x42b2986cu,
    0xdbbbc9d6u, 0xacbcf940u, 0x32d86ce3u, 0x45df5c75u, 0xdcd60dcfu, 0xabd13d59u,
    0x26d930acu, 0x51de003au, 0xc8d75180u, 0xbfd06116u, 0x21b4f4b5u, 0x56b3c423u,
    0xcfba9599u, 0xb8bda50fu, 0x2802b89eu, 0x5f058808u, 0xc60cd9b2u, 0xb10be924u,
    0x2f6f7c87u, 0x58684c11u, 0xc1611dabu, 0xb6662d3du, 0x76dc4190u, 0x01db7106u,
    0x98d220bcu, 0xefd5102au, 0x71b18589u, 0x06b6b51fu, 0x9fbfe4a5u, 0xe8b8d433u,
    0x7807c9a2u, 0x0f00f934u, 0x9609a88eu, 0xe10e9818u, 0x7f6a0dbbu, 0x086d3d2du,
    0x91646c97u, 0xe6635c01u, 0x6b6b51f4u, 0x1c6c6162u, 0x856530d8u, 0xf262004eu,
    0x6c0695edu, 0x1b01a57bu, 0x8208f4c1u, 0xf50fc457u, 0x65b0d9c6u, 0x12b7e950u,
    0x8bbeb8eau, 0xfcb9887cu, 0x62dd1ddfu, 0x15da2d49u, 0x8cd37cf3u, 0xfbd44c65u,
    0x4db26158u, 0x3ab551ceu, 0xa3bc0074u, 0xd4bb30e2u, 0x4adfa541u, 0x3dd895d7u,
    0xa4d1c46du, 0xd3d6f4fbu, 0x4369e96au, 0x346ed9fcu, 0xad678846u, 0xda60b8d0u,
    0x44042d73u, 0x33031de5u, 0xaa0a4c5fu, 0xdd0d7cc9u, 0x5005713cu, 0x270241aau,
    0xbe0b1010u, 0xc90c2086u, 0x5768b525u, 0x206f85b3u, 0xb966d409u, 0xce61e49fu,
    0x5edef90eu, 0x29d9c998u, 0xb0d09822u, 0xc7d7a8b4u, 0x59b33d17u, 0x2eb40d81u,
    0xb7bd5c3bu, 0xc0ba6cadu, 0xedb88320u, 0x9abfb3b6u, 0x03b6e20cu, 0x74b1d29au,
    0xead54739u, 0x9dd277afu, 0x04db2615u, 0x73dc1683u, 0xe3630b12u, 0x94643b84u,
    0x0d6d6a3eu, 0x7a6a5aa8u, 0xe40ecf0bu, 0x9309ff9du, 0x0a00ae27u, 0x7d079eb1u,
    0xf00f9344u, 0x8708a3d2u, 0x1e01f268u, 0x6906c2feu, 0xf762575du, 0x806567cbu,
    0x196c3671u, 0x6e6b06e7u, 0xfed41b76u, 0x89d32be0u, 0x10da7a5au, 0x67dd4accu,
    0xf9b9df6fu, 0x8ebeeff9u, 0x17b7be43u, 0x60b08ed5u, 0xd6d6a3e8u, 0xa1d1937eu,
    0x38d8c2c4u, 0x4fdff252u, 0xd1bb67f1u, 0xa6bc5767u, 0x3fb506ddu, 0x48b2364bu,
    0xd80d2bdau, 0xaf0a1b4cu, 0x36034af6u, 0x41047a60u, 0xdf60efc3u, 0xa867df55u,
    0x316e8eefu, 0x4669be79u, 0xcb61b38cu, 0xbc66831au, 0x256fd2a0u, 0x5268e236u,
    0xcc0c7795u, 0xbb0b4703u, 0x220216b9u, 0x5505262fu, 0xc5ba3bbeu, 0xb2bd0b28u,
    0x2bb45a92u, 0x5cb36a04u, 0xc2d7ffa7u, 0xb5d0cf31u, 0x2cd99e8bu, 0x5bdeae1du,
    0x9b64c2b0u, 0xec63f226u, 0x756aa39cu, 0x026d930au, 0x9c0906a9u, 0xeb0e363fu,
    0x72076785u, 0x05005713u, 0x95bf4a82u, 0xe2b87a14u, 0x7bb12baeu, 0x0cb61b38u,
    0x92d28e9bu, 0xe5d5be0du, 0x7cdcefb7u, 0x0bdbdf21u, 0x86d3d2d4u, 0xf1d4e242u,
    0x68ddb3f8u, 0x1fda836eu, 0x81be16cdu, 0xf6b9265bu, 0x6fb077e1u, 0x18b74777u,
    0x88085ae6u, 0xff0f6a70u, 0x66063bcau, 0x11010b5cu, 0x8f659effu, 0xf862ae69u,
    0x616bffd3u, 0x166ccf45u, 0xa00ae278u, 0xd70dd2eeu, 0x4e048354u, 0x3903b3c2u,
    0xa7672661u, 0xd06016f7u, 0x4969474du, 0x3e6e77dbu, 0xaed16a4au, 0xd9d65adcu,
    0x40df0b66u, 0x37d83bf0u, 0xa9bcae53u, 0xdebb9ec5u, 0x47b2cf7fu, 0x30b5ffe9u,
    0xbdbdf21cu, 0xcabac28au, 0x53b39330u, 0x24b4a3a6u, 0xbad03605u, 0xcdd70693u,
    0x54de5729u, 0x23d967bfu, 0xb3667a2eu, 0xc4614ab8u, 0x5d681b02u, 0x2a6f2b94u,
    0xb40bbe37u, 0xc30c8ea1u, 0x5a05df1bu, 0x2d02ef8du,
};

uint32_t ak_std_hash_crc32(ByteBuffer *const *slot, uint32_t offset, uint32_t count,
                            uint32_t *result) {
    if (!valid_range(slot, offset, count)) {
        return 1;
    }
    uint32_t crc = UINT32_MAX;
    if (count != 0) {
        const uint8_t *bytes = (*slot)->bytes + offset;
        for (uint32_t i = 0; i < count; ++i) {
            crc = (crc >> 8) ^ crc32_table[(crc ^ bytes[i]) & 0xffu];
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
    if (count != 0) {
        const uint8_t *bytes = (*slot)->bytes + offset;
        // With a and b at most 65520, 5552 bytes of 255 keep both sums in u32.
        const uint32_t block_limit = 5552;
        while (count != 0) {
            uint32_t block = count < block_limit ? count : block_limit;
            for (uint32_t i = 0; i < block; ++i) {
                a += bytes[i];
                b += a;
            }
            a %= 65521;
            b %= 65521;
            bytes += block;
            count -= block;
        }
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
    int readable;
    enum { FILE_IDLE, FILE_READING, FILE_WRITING } direction;
} File;

File *ak_std_empty_file(void) {
    return NULL;
}

enum OpenStatus {
    OPEN_COMPLETE, OPEN_ALREADY_OPEN, OPEN_INVALID_PATH, OPEN_NOT_FOUND,
    OPEN_PERMISSION_DENIED, OPEN_ALLOCATION_FAILED, OPEN_IO_ERROR
};

static int path_name(ByteBuffer *const *path, char **name) {
    uint32_t length = ak_std_byte_len(path);
    if (length == 0 || memchr((*path)->bytes, 0, length) != NULL) {
        return EINVAL;
    }
    *name = malloc((size_t)length + 1);
    if (*name == NULL) {
        return ENOMEM;
    }
    memcpy(*name, (*path)->bytes, length);
    (*name)[length] = '\0';
    return 0;
}

static uint32_t open_error(int error) {
    switch (error) {
    case ENOENT:
    case ENOTDIR:
        return OPEN_NOT_FOUND;
    case EACCES:
    case EPERM:
        return OPEN_PERMISSION_DENIED;
    case EINVAL:
    case ENAMETOOLONG:
        return OPEN_INVALID_PATH;
    case ENOMEM:
        return OPEN_ALLOCATION_FAILED;
    default:
        return OPEN_IO_ERROR;
    }
}

static uint32_t open_file(File **file, ByteBuffer *const *path, const char *mode,
                          int readable, int writable) {
    if (*file != NULL) {
        return OPEN_ALREADY_OPEN;
    }
    char *name;
    int path_error = path_name(path, &name);
    if (path_error != 0) {
        return open_error(path_error);
    }
    File *opened = malloc(sizeof(*opened));
    if (opened == NULL) {
        free(name);
        return OPEN_ALLOCATION_FAILED;
    }
    opened->stream = fopen(name, mode);
    int error = errno;
    free(name);
    if (opened->stream != NULL) {
        opened->writable = writable;
        opened->readable = readable;
        opened->direction = FILE_IDLE;
        *file = opened;
        return OPEN_COMPLETE;
    }
    free(opened);
    return open_error(error);
}

uint32_t ak_std_open_read(File **file, ByteBuffer *const *path) {
    return open_file(file, path, "rbe", 1, 0);
}

uint32_t ak_std_open_write(File **file, ByteBuffer *const *path) {
    return open_file(file, path, "wbe", 0, 1);
}

uint32_t ak_std_open_append(File **file, ByteBuffer *const *path) {
    return open_file(file, path, "abe", 0, 1);
}

uint32_t ak_std_open_read_write(File **file, ByteBuffer *const *path) {
    return open_file(file, path, "r+be", 1, 1);
}

uint32_t ak_std_open_append_read(File **file, ByteBuffer *const *path) {
    return open_file(file, path, "a+be", 1, 1);
}

static int prepare_file_read(File *file) {
    if (file == NULL || !file->readable || (file->direction == FILE_WRITING && fflush(file->stream) == EOF)) {
        return 0;
    }
    file->direction = FILE_READING;
    return 1;
}

static int prepare_file_write(File *file) {
    if (file == NULL || !file->writable ||
        (file->direction == FILE_READING && fseeko(file->stream, 0, SEEK_CUR) != 0)) {
        return 0;
    }
    file->direction = FILE_WRITING;
    return 1;
}

uint32_t ak_std_read_file_to_end(File **file, ByteBuffer **slot,
                                const Allocator *const *allocator, uint32_t limit) {
    return !prepare_file_read(*file)
        ? READ_IO_ERROR : read_to_end((*file)->stream, slot, allocator, limit);
}

uint32_t ak_std_read_file_bytes(File **file, ByteBuffer **slot,
                               const Allocator *const *allocator, uint32_t count) {
    return !prepare_file_read(*file)
        ? READ_IO_ERROR : read_bytes((*file)->stream, slot, allocator, count);
}

uint32_t ak_std_write_file_bytes(File **file, ByteBuffer *const *slot,
                                 uint32_t offset, uint32_t count, uint32_t *written) {
    if (*file == NULL || !(*file)->writable) {
        return 3;
    }
    if (!valid_range(slot, offset, count)) {
        *written = 0;
        return 2;
    }
    if (count == 0) {
        *written = 0;
        return 0;
    }
    if (!prepare_file_write(*file)) {
        *written = 0;
        return 1;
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
    (*file)->direction = FILE_IDLE;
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
#ifdef _WIN32
    HANDLE process;
#else
    pid_t pid;
#endif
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

#ifdef _WIN32
static char *quoted_command_line(char *const *arguments, size_t length) {
    size_t capacity = 1;
    for (size_t i = 0; i < length; ++i) {
        size_t argument = strlen(arguments[i]);
        if (argument > (SIZE_MAX - capacity - 3) / 2) {
            return NULL;
        }
        capacity += argument * 2 + 3;
    }
    char *line = malloc(capacity);
    if (line == NULL) {
        return NULL;
    }
    char *cursor = line;
    for (size_t i = 0; i < length; ++i) {
        if (i != 0) {
            *cursor++ = ' ';
        }
        *cursor++ = '"';
        size_t slashes = 0;
        for (const char *character = arguments[i];; ++character) {
            if (*character == '\\') {
                ++slashes;
                continue;
            }
            if (*character == '"') {
                for (size_t count = 0; count < slashes * 2 + 1; ++count) {
                    *cursor++ = '\\';
                }
                *cursor++ = '"';
            } else if (*character == '\0') {
                for (size_t count = 0; count < slashes * 2; ++count) {
                    *cursor++ = '\\';
                }
                break;
            } else {
                for (size_t count = 0; count < slashes; ++count) {
                    *cursor++ = '\\';
                }
                *cursor++ = *character;
            }
            slashes = 0;
        }
        *cursor++ = '"';
    }
    *cursor = '\0';
    return line;
}

static uint32_t spawn_child(const Command *command, Child **child_slot,
                            const ByteBuffer *directory, int change_directory) {
    if (*child_slot != NULL) {
        return UINT32_MAX;
    }
    if (command == NULL || command->length == 0 || command->argv[0][0] == '\0') {
        return UINT32_MAX - 1;
    }
    if (change_directory &&
        (directory == NULL || directory->length == 0 ||
         memchr(directory->bytes, 0, directory->length) != NULL)) {
        return ERROR_INVALID_PARAMETER;
    }
    Child *child = command->allocator.resize(NULL, sizeof(*child));
    if (child == NULL) {
        return ERROR_NOT_ENOUGH_MEMORY;
    }
    char *line = quoted_command_line(command->argv, command->length);
    char *working_directory = NULL;
    if (change_directory) {
        working_directory = malloc((size_t)directory->length + 1);
        if (working_directory != NULL) {
            memcpy(working_directory, directory->bytes, directory->length);
            working_directory[directory->length] = '\0';
        }
    }
    wchar_t *application_wide = line == NULL ? NULL : utf8_to_wide(command->argv[0]);
    wchar_t *line_wide = line == NULL ? NULL : utf8_to_wide(line);
    wchar_t *directory_wide = working_directory == NULL ? NULL : utf8_to_wide(working_directory);
    if (line == NULL || application_wide == NULL || line_wide == NULL ||
        (change_directory && (working_directory == NULL || directory_wide == NULL))) {
        free(line);
        free(working_directory);
        free(application_wide);
        free(line_wide);
        free(directory_wide);
        command->allocator.release(child);
        return ERROR_NOT_ENOUGH_MEMORY;
    }
    STARTUPINFOW startup_wide = {.cb = sizeof(startup_wide)};
    PROCESS_INFORMATION process;
    BOOL started = CreateProcessW(application_wide, line_wide, NULL, NULL, TRUE,
                                  0, NULL, directory_wide, &startup_wide, &process);
    DWORD error = started ? ERROR_SUCCESS : GetLastError();
    free(line);
    free(working_directory);
    free(application_wide);
    free(line_wide);
    free(directory_wide);
    if (!started) {
        command->allocator.release(child);
        return error;
    }
    CloseHandle(process.hThread);
    child->release = command->allocator.release;
    child->process = process.hProcess;
    *child_slot = child;
    return 0;
}
#else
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
#endif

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
#ifdef _WIN32
    CloseHandle(child->process);
#endif
    child->release(child);
}

static uint32_t wait_child(Child **slot, uint32_t *output, int options) {
    Child *child = *slot;
    if (child == NULL) {
        return CHILD_EMPTY;
    }
#ifdef _WIN32
    DWORD state = WaitForSingleObject(child->process, options ? 0 : INFINITE);
    if (state == WAIT_TIMEOUT) {
        return CHILD_RUNNING;
    }
    DWORD exit_code;
    if (state != WAIT_OBJECT_0 || !GetExitCodeProcess(child->process, &exit_code)) {
        *output = GetLastError();
        return CHILD_FAILED;
    }
    *output = exit_code;
    release_child(slot);
    return CHILD_EXITED;
#else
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
#endif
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
#ifdef _WIN32
    if (!TerminateProcess((*child)->process, SIGKILL)) {
        DWORD error = GetLastError();
        if (error == ERROR_ACCESS_DENIED) {
            return wait_child(child, output, 0);
        }
        *output = error;
        return CHILD_FAILED;
    }
#else
    if (kill((*child)->pid, SIGKILL) == -1 && errno != ESRCH) {
        *output = (uint32_t)errno;
        return CHILD_FAILED;
    }
#endif
    return wait_child(child, output, 0);
}

// Collection extensions.
uint32_t ak_std_array_list_set(ArrayList **slot, uint32_t index, uint64_t value) {
    if (index >= ak_std_array_list_len(slot)) {
        return 1;
    }
    (*slot)->items[index] = value;
    return 0;
}

void ak_std_array_list_truncate(ArrayList **slot, uint32_t length) {
    if (length < ak_std_array_list_len(slot)) {
        (*slot)->length = length;
    }
}

void ak_std_array_list_reverse(ArrayList **slot) {
    uint32_t length = ak_std_array_list_len(slot);
    for (uint32_t i = 0; i < length / 2; ++i) {
        uint64_t *items = (*slot)->items;
        uint64_t value = items[i];
        items[i] = items[length - 1 - i];
        items[length - 1 - i] = value;
    }
}

uint32_t ak_std_array_list_swap_remove(ArrayList **slot, uint32_t index, uint64_t *value) {
    if (ak_std_array_list_get(slot, index, value)) {
        return 1;
    }
    ArrayList *list = *slot;
    list->items[index] = list->items[--list->length];
    return 0;
}

uint32_t ak_std_array_list_extend(ArrayList **slot, const Allocator *const *allocator,
                                 ArrayList *const *source) {
    uint32_t count = ak_std_array_list_len(source);
    uint32_t length = ak_std_array_list_len(slot);
    if (count == 0) {
        return 0;
    }
    if (count > UINT32_MAX - length || ak_std_array_list_reserve(slot, allocator, length + count)) {
        return 1;
    }
    ArrayList *list = *slot;
    memcpy(list->items + length, (*source)->items, count * sizeof(uint64_t));
    list->length = length + count;
    return 0;
}

uint32_t ak_std_hash_map_capacity(HashMap *const *slot) {
    return *slot == NULL ? 0 : map_capacity_limit((*slot)->capacity);
}

uint32_t ak_std_string_hash_map_capacity(HashMap *const *slot) {
    return ak_std_hash_map_capacity(slot);
}

static void map_clear(HashMap *map, int strings) {
    if (map == NULL) {
        return;
    }
    if (strings) {
        for (uint32_t i = 0; i < map->capacity; ++i) {
            MapEntry *entry = &map->entries[i];
            if (entry->hash != 0 && entry->key.length != 0) {
                map->allocator.release((void *)entry->key.data.bytes);
            }
        }
    }
    memset(map->entries, 0, map->capacity * sizeof(MapEntry));
    map->length = 0;
}

void ak_std_hash_map_clear(HashMap **slot) {
    map_clear(*slot, 0);
}

void ak_std_string_hash_map_clear(HashMap **slot) {
    map_clear(*slot, 1);
}

uint32_t ak_std_hash_map_contains(HashMap *const *slot, uint64_t key) {
    uint64_t ignored;
    return ak_std_hash_map_get(slot, key, &ignored);
}

uint32_t ak_std_string_hash_map_contains(HashMap *const *slot, ByteBuffer *const *key) {
    uint64_t ignored;
    return ak_std_string_hash_map_get(slot, key, &ignored);
}

HashMap *ak_std_empty_hash_set(void) {
    return ak_std_empty_hash_map();
}

void ak_std_release_hash_set(HashMap *set) {
    ak_std_release_hash_map(set);
}

uint32_t ak_std_hash_set_len(HashMap *const *set) {
    return ak_std_hash_map_len(set);
}

uint32_t ak_std_hash_set_insert(HashMap **set, const Allocator *const *allocator, uint64_t value) {
    return ak_std_hash_map_put(set, allocator, value, 0);
}

uint32_t ak_std_hash_set_remove(HashMap **set, uint64_t value) {
    return ak_std_hash_map_remove(set, value);
}

uint32_t ak_std_hash_set_contains(HashMap *const *set, uint64_t value) {
    return ak_std_hash_map_contains(set, value);
}

enum SetOperation { SET_UNION, SET_INTERSECTION, SET_DIFFERENCE };

static uint32_t set_add_entries(HashMap **result, const Allocator *const *allocator,
                                HashMap *const *left, HashMap *const *right,
                                enum SetOperation operation) {
    uint32_t cursor = 0;
    uint64_t key, ignored;
    while (ak_std_hash_map_next(left, &cursor, &key, &ignored) == 0) {
        if (operation != SET_UNION) {
            int present = ak_std_hash_set_contains(right, key) == 0;
            if (present != (operation == SET_INTERSECTION)) {
                continue;
            }
        }
        if (ak_std_hash_set_insert(result, allocator, key)) {
            return 1;
        }
    }
    return 0;
}

static uint32_t set_operation(HashMap **result, const Allocator *const *allocator,
                              HashMap *const *left, HashMap *const *right,
                              enum SetOperation operation) {
    HashMap *replacement = NULL;
    if (set_add_entries(&replacement, allocator, left, right, operation) ||
        (operation == SET_UNION && set_add_entries(&replacement, allocator, right, left, operation))) {
        ak_std_release_hash_map(replacement);
        return 1;
    }
    ak_std_release_hash_map(*result);
    *result = replacement;
    return 0;
}

uint32_t ak_std_hash_set_union(HashMap **result, const Allocator *const *allocator,
                              HashMap *const *left, HashMap *const *right) {
    return set_operation(result, allocator, left, right, SET_UNION);
}

uint32_t ak_std_hash_set_intersection(HashMap **result, const Allocator *const *allocator,
                                     HashMap *const *left, HashMap *const *right) {
    return set_operation(result, allocator, left, right, SET_INTERSECTION);
}

uint32_t ak_std_hash_set_difference(HashMap **result, const Allocator *const *allocator,
                                   HashMap *const *left, HashMap *const *right) {
    return set_operation(result, allocator, left, right, SET_DIFFERENCE);
}

typedef struct {
    Allocator allocator;
    uint32_t length;
    uint32_t capacity;
    uint32_t head;
    uint64_t items[];
} Deque;

Deque *ak_std_empty_deque(void) {
    return NULL;
}

void ak_std_release_deque(Deque *deque) {
    if (deque != NULL) {
        deque->allocator.release(deque);
    }
}

uint32_t ak_std_deque_len(Deque *const *slot) {
    return *slot == NULL ? 0 : (*slot)->length;
}

static uint32_t deque_index(const Deque *deque, uint32_t offset) {
    return (deque->head + offset) & (deque->capacity - 1);
}

static Deque *deque_grow(Deque **slot, const Allocator *allocator) {
    Deque *old = *slot;
    if (old != NULL && old->capacity == (UINT32_C(1) << 31)) {
        return NULL;
    }
    uint32_t capacity = old == NULL ? 8 : old->capacity * 2;
    Allocator selected = old == NULL ? *allocator : old->allocator;
    Deque *deque = selected.resize(NULL, sizeof(*deque) + sizeof(uint64_t) * capacity);
    if (deque == NULL) {
        return NULL;
    }
    deque->allocator = selected;
    deque->length = ak_std_deque_len(slot);
    deque->capacity = capacity;
    deque->head = 0;
    for (uint32_t i = 0; i < deque->length; ++i) {
        deque->items[i] = old->items[deque_index(old, i)];
    }
    ak_std_release_deque(old);
    return *slot = deque;
}

static uint32_t deque_push(Deque **slot, const Allocator *allocator, uint64_t value, int front) {
    Deque *deque = *slot;
    if (deque == NULL || deque->length == deque->capacity) {
        deque = deque_grow(slot, allocator);
        if (deque == NULL) {
            return 1;
        }
    }
    if (front) {
        deque->head = deque_index(deque, deque->capacity - 1);
    }
    deque->items[deque_index(deque, front ? 0 : deque->length)] = value;
    ++deque->length;
    return 0;
}

uint32_t ak_std_deque_push_front(Deque **slot, const Allocator *const *allocator, uint64_t value) {
    return deque_push(slot, *allocator, value, 1);
}

uint32_t ak_std_deque_push_back(Deque **slot, const Allocator *const *allocator, uint64_t value) {
    return deque_push(slot, *allocator, value, 0);
}

static uint32_t deque_pop(Deque **slot, uint64_t *value, int front) {
    Deque *deque = *slot;
    if (deque == NULL || deque->length == 0) {
        return 1;
    }
    --deque->length;
    *value = deque->items[deque_index(deque, front ? 0 : deque->length)];
    if (front) {
        deque->head = deque_index(deque, 1);
    }
    return 0;
}

uint32_t ak_std_deque_pop_front(Deque **slot, uint64_t *value) {
    return deque_pop(slot, value, 1);
}

uint32_t ak_std_deque_pop_back(Deque **slot, uint64_t *value) {
    return deque_pop(slot, value, 0);
}

ArrayList *ak_std_empty_binary_heap(void) {
    return ak_std_empty_array_list();
}

void ak_std_release_binary_heap(ArrayList *heap) {
    ak_std_release_array_list(heap);
}

uint32_t ak_std_binary_heap_len(ArrayList *const *slot) {
    return ak_std_array_list_len(slot) / 2;
}

// Each heap node occupies two list entries: priority followed by value.
uint32_t ak_std_binary_heap_push(ArrayList **slot, const Allocator *const *allocator,
                                 uint64_t priority, uint64_t value) {
    uint32_t length = ak_std_array_list_len(slot);
    if (length > UINT32_MAX - 2 || ak_std_array_list_reserve(slot, allocator, length + 2)) {
        return 1;
    }
    ArrayList *heap = *slot;
    uint32_t node = length / 2;
    while (node != 0) {
        uint32_t parent = (node - 1) / 2;
        if (heap->items[2 * parent] >= priority) {
            break;
        }
        heap->items[2 * node] = heap->items[2 * parent];
        heap->items[2 * node + 1] = heap->items[2 * parent + 1];
        node = parent;
    }
    heap->items[2 * node] = priority;
    heap->items[2 * node + 1] = value;
    heap->length += 2;
    return 0;
}

uint32_t ak_std_binary_heap_peek(ArrayList *const *slot, uint64_t *priority, uint64_t *value) {
    if (ak_std_array_list_len(slot) == 0) {
        return 1;
    }
    *priority = (*slot)->items[0];
    *value = (*slot)->items[1];
    return 0;
}

uint32_t ak_std_binary_heap_pop(ArrayList **slot, uint64_t *priority, uint64_t *value) {
    if (ak_std_binary_heap_peek(slot, priority, value)) {
        return 1;
    }
    ArrayList *heap = *slot;
    heap->length -= 2;
    uint32_t length = heap->length / 2;
    uint64_t last_priority = heap->items[heap->length];
    uint64_t last_value = heap->items[heap->length + 1];
    uint32_t node = 0;
    while (node < length / 2) {
        uint32_t child = 2 * node + 1;
        if (child + 1 < length && heap->items[2 * child] < heap->items[2 * child + 2]) {
            ++child;
        }
        if (last_priority >= heap->items[2 * child]) {
            break;
        }
        heap->items[2 * node] = heap->items[2 * child];
        heap->items[2 * node + 1] = heap->items[2 * child + 1];
        node = child;
    }
    heap->items[2 * node] = last_priority;
    heap->items[2 * node + 1] = last_value;
    return 0;
}

// Byte buffer extensions.
uint32_t ak_std_byte_capacity(ByteBuffer *const *slot) {
    return *slot == NULL ? 0 : (*slot)->capacity;
}

uint32_t ak_std_shrink_bytes(ByteBuffer **slot) {
    ByteBuffer *buffer = *slot;
    if (buffer == NULL) {
        return 0;
    }
    uint32_t length = buffer->length;
    if (length == 0) {
        ak_std_release_byte_buffer(buffer);
        *slot = NULL;
    } else if (length < buffer->capacity) {
        ByteBuffer *shrunk = buffer->allocator.resize(buffer, sizeof(*buffer) + (size_t)length);
        if (shrunk == NULL) {
            return 1;
        }
        shrunk->capacity = length;
        *slot = shrunk;
    }
    return 0;
}

uint32_t ak_std_resize_bytes(ByteBuffer **slot, const Allocator *const *allocator,
                              uint32_t length, uint32_t fill) {
    uint32_t current = ak_std_byte_len(slot);
    if (length <= current) {
        ak_std_truncate_bytes(slot, length);
        return 0;
    }
    if (ak_std_reserve_bytes(slot, allocator, length)) {
        return 3;
    }
    memset((*slot)->bytes + current, fill, length - current);
    (*slot)->length = length;
    return 0;
}

uint32_t ak_std_insert_byte(ByteBuffer **slot, const Allocator *const *allocator,
                             uint32_t offset, uint32_t value) {
    uint32_t length = ak_std_byte_len(slot);
    if (offset > length) {
        return 1;
    }
    if (length == UINT32_MAX) {
        return 2;
    }
    if (ak_std_reserve_bytes(slot, allocator, length + 1)) {
        return 3;
    }
    ByteBuffer *buffer = *slot;
    memmove(buffer->bytes + offset + 1, buffer->bytes + offset, length - offset);
    buffer->bytes[offset] = value;
    buffer->length = length + 1;
    return 0;
}

uint32_t ak_std_delete_byte_range(ByteBuffer **slot, uint32_t offset, uint32_t count) {
    if (!valid_range(slot, offset, count)) {
        return 1;
    }
    if (count != 0) {
        ByteBuffer *buffer = *slot;
        memmove(buffer->bytes + offset, buffer->bytes + offset + count,
                buffer->length - offset - count);
        buffer->length -= count;
    }
    return 0;
}

uint32_t ak_std_reverse_byte_range(ByteBuffer **slot, uint32_t offset, uint32_t count) {
    if (!valid_range(slot, offset, count)) {
        return 1;
    }
    for (uint32_t i = 0; i < count / 2; ++i) {
        uint8_t *start = (*slot)->bytes + offset;
        uint8_t byte = start[i];
        start[i] = start[count - 1 - i];
        start[count - 1 - i] = byte;
    }
    return 0;
}

uint32_t ak_std_fill_byte_range(ByteBuffer **slot, uint32_t offset, uint32_t count, uint32_t value) {
    if (!valid_range(slot, offset, count)) {
        return 1;
    }
    if (count != 0) {
        memset((*slot)->bytes + offset, value, count);
    }
    return 0;
}

uint32_t ak_std_copy_byte_range(ByteBuffer **slot, uint32_t destination, uint32_t source,
                                 uint32_t count) {
    if (!valid_range(slot, destination, count) || !valid_range(slot, source, count)) {
        return 1;
    }
    if (count != 0) {
        memmove((*slot)->bytes + destination, (*slot)->bytes + source, count);
    }
    return 0;
}

uint32_t ak_std_split_bytes_off(ByteBuffer **slot, const Allocator *const *allocator,
                                uint32_t offset, ByteBuffer **tail) {
    uint32_t length = ak_std_byte_len(slot);
    if (offset > length) {
        return 1;
    }
    uint32_t result = ak_std_append_bytes(tail, allocator, slot, offset, length - offset);
    if (result == 0) {
        ak_std_truncate_bytes(slot, offset);
    }
    return result;
}

uint32_t ak_std_trim_bytes(ByteBuffer **slot, uint32_t offset, uint32_t count) {
    if (!valid_range(slot, offset, count)) {
        return 1;
    }
    if (count != 0) {
        memmove((*slot)->bytes, (*slot)->bytes + offset, count);
    }
    ak_std_truncate_bytes(slot, count);
    return 0;
}

uint32_t ak_std_compare_bytes(ByteBuffer *const *left, ByteBuffer *const *right) {
    uint32_t left_length = ak_std_byte_len(left);
    uint32_t right_length = ak_std_byte_len(right);
    uint32_t common = left_length < right_length ? left_length : right_length;
    int order = common == 0 ? 0 : memcmp((*left)->bytes, (*right)->bytes, common);
    if (order == 0) {
        return left_length < right_length ? 0 : 1 + (left_length > right_length);
    }
    return order < 0 ? 0 : 2;
}

void ak_std_fill_byte_view(uint8_t *data, uint32_t length, uint32_t value) {
    if (length != 0) {
        memset(data, value, length);
    }
}

uint32_t ak_std_copy_byte_view(uint8_t *destination, uint32_t capacity,
                                const uint8_t *source, uint32_t length) {
    if (length > capacity) {
        return 1;
    }
    if (length != 0) {
        memcpy(destination, source, length);
    }
    return 0;
}

// Formatting extensions.
static uint32_t append_field(ByteBuffer **slot, const Allocator *const *allocator,
                             const uint8_t *bytes, uint32_t count, uint32_t width,
                             uint32_t alignment, uint32_t fill) {
    uint32_t length = ak_std_byte_len(slot);
    if (width < count) {
        width = count;
    }
    if (width > UINT32_MAX - length) {
        return 2;
    }
    if (width == 0) {
        return 0;
    }
    if (ak_std_reserve_bytes(slot, allocator, length + width)) {
        return 3;
    }
    uint32_t padding = width - count;
    uint32_t left = alignment == 0 ? 0 : alignment == 1 ? padding : padding / 2;
    uint8_t *output = (*slot)->bytes + length;
    memset(output, fill, left);
    if (count != 0) {
        memcpy(output + left, bytes, count);
    }
    memset(output + left + count, fill, padding - left);
    (*slot)->length = length + width;
    return 0;
}

uint32_t ak_std_append_field(ByteBuffer **slot, const Allocator *const *allocator,
                             ByteBuffer *const *source, uint32_t offset, uint32_t count,
                             uint32_t width, uint32_t alignment, uint32_t fill) {
    if (!valid_range(source, offset, count)) {
        return 1;
    }
    const uint8_t *bytes = count == 0 ? NULL : (*source)->bytes + offset;
    return append_field(slot, allocator, bytes, count, width, alignment, fill);
}

uint32_t ak_std_append_u64_field(ByteBuffer **slot, const Allocator *const *allocator,
                                 uint64_t value, uint32_t base, uint32_t prefix,
                                 uint32_t width, uint32_t alignment, uint32_t fill) {
    static const char digits[] = "0123456789abcdefghijklmnopqrstuvwxyz";
    if (base < 2 || base > 36 || (prefix && base != 2 && base != 8 && base != 16)) {
        return 1;
    }
    uint8_t bytes[66];
    uint32_t start = sizeof(bytes);
    do {
        bytes[--start] = (uint8_t)digits[value % base];
        value /= base;
    } while (value != 0);
    if (prefix) {
        bytes[--start] = base == 2 ? 'b' : base == 8 ? 'o' : 'x';
        bytes[--start] = '0';
    }
    return append_field(slot, allocator, bytes + start, sizeof(bytes) - start,
                        width, alignment, fill);
}

uint32_t ak_std_parse_bool(ByteBuffer *const *slot, uint32_t offset, uint32_t count,
                           uint32_t *value) {
    if (!valid_range(slot, offset, count)) {
        return 1;
    }
    if (count == 4 && memcmp((*slot)->bytes + offset, "true", 4) == 0) {
        *value = 1;
        return 0;
    }
    if (count == 5 && memcmp((*slot)->bytes + offset, "false", 5) == 0) {
        *value = 0;
        return 0;
    }
    return 2;
}

uint32_t ak_std_append_bool(ByteBuffer **slot, const Allocator *const *allocator, uint32_t value) {
    return ak_std_append_raw(slot, allocator, (const uint8_t *)(value ? "true" : "false"),
                             value ? 4 : 5);
}

static uint32_t parse_float(ByteBuffer *const *slot, uint32_t offset, uint32_t count,
                            float *single, double *wide) {
    if (!valid_range(slot, offset, count)) {
        return 1;
    }
    if (count == 0) {
        return 2;
    }
    const uint8_t *bytes = (*slot)->bytes + offset;
    if (bytes[0] == ' ' || (bytes[0] >= '\t' && bytes[0] <= '\r')) {
        return 2;
    }
    char *text = malloc((size_t)count + 1);
    if (text == NULL) {
        return 4;
    }
    memcpy(text, bytes, count);
    text[count] = '\0';
    locale_t locale = newlocale(LC_NUMERIC_MASK, "C", (locale_t)0);
    if (locale == (locale_t)0) {
        free(text);
        return 4;
    }
    char *end;
    errno = 0;
    double value = single != NULL ? strtof_l(text, &end, locale) : strtod_l(text, &end, locale);
    uint32_t status = end != text + count ? 2 :
        errno == ERANGE && (isinf(value) || value == 0.0) ? 3 : 0;
    freelocale(locale);
    free(text);
    if (status == 0) {
        if (single != NULL) {
            *single = (float)value;
        } else {
            *wide = value;
        }
    }
    return status;
}

uint32_t ak_std_parse_f32(ByteBuffer *const *slot, uint32_t offset, uint32_t count, uint64_t *value) {
    float parsed;
    uint32_t status = parse_float(slot, offset, count, &parsed, NULL);
    if (status == 0) {
        uint32_t bits;
        memcpy(&bits, &parsed, sizeof(bits));
        *value = bits;
    }
    return status;
}

uint32_t ak_std_parse_f64(ByteBuffer *const *slot, uint32_t offset, uint32_t count, uint64_t *value) {
    double parsed;
    uint32_t status = parse_float(slot, offset, count, NULL, &parsed);
    if (status == 0) {
        memcpy(value, &parsed, sizeof(*value));
    }
    return status;
}

static uint32_t append_float(ByteBuffer **slot, const Allocator *const *allocator,
                             double value, uint32_t mode, uint32_t precision,
                             uint32_t default_precision) {
    if (mode == 0 && precision == 0) {
        precision = default_precision;
    }
    uint32_t length = ak_std_byte_len(slot);
    if (precision > INT32_MAX || (mode != 0 && isfinite(value) && precision >= UINT32_MAX - length)) {
        return 2;
    }
    const char *format = mode == 0 ? "%.*g" : mode == 1 ? "%.*f" : "%.*e";
    locale_t locale = newlocale(LC_NUMERIC_MASK, "C", (locale_t)0);
    if (locale == (locale_t)0) {
        return 3;
    }
#ifndef _WIN32
    locale_t previous = uselocale(locale);
    int count = snprintf(NULL, 0, format, (int)precision, value);
#else
    int count = _scprintf_l(format, locale, (int)precision, value);
#endif
    uint32_t status = 0;
    if (count < 0 || (uint32_t)count > UINT32_MAX - length) {
        status = 2;
    } else {
        char *text = malloc((size_t)count + 1);
        if (text == NULL) {
            status = 3;
        } else {
#ifdef _WIN32
            _snprintf_l(text, (size_t)count + 1, format, locale, (int)precision, value);
#else
            snprintf(text, (size_t)count + 1, format, (int)precision, value);
#endif
            status = ak_std_append_raw(slot, allocator, (const uint8_t *)text, (uint32_t)count);
            free(text);
        }
    }
#ifndef _WIN32
    uselocale(previous);
#endif
    freelocale(locale);
    return status;
}

uint32_t ak_std_append_f32(ByteBuffer **slot, const Allocator *const *allocator, float value,
                          uint32_t mode, uint32_t precision) {
    return append_float(slot, allocator, value, mode, precision, 9);
}

uint32_t ak_std_append_f64(ByteBuffer **slot, const Allocator *const *allocator, double value,
                          uint32_t mode, uint32_t precision) {
    return append_float(slot, allocator, value, mode, precision, 17);
}

static const char escape_values[] = "\n\r\t\\\"";
static const char escape_names[] = "nrt\\\"";

uint32_t ak_std_append_escaped(ByteBuffer **slot, const Allocator *const *allocator,
                               ByteBuffer *const *source, uint32_t offset, uint32_t count) {
    if (!valid_range(source, offset, count)) {
        return 1;
    }
    if (count == 0) {
        return 0;
    }
    static const char hex[] = "0123456789abcdef";
    const uint8_t *bytes = (*source)->bytes + offset;
    uint32_t length = ak_std_byte_len(slot);
    uint64_t required = length;
    for (uint32_t i = 0; i < count; ++i) {
        uint8_t byte = bytes[i];
        required += memchr(escape_values, byte, sizeof(escape_values) - 1) != NULL ? 2 :
            byte < 32 || byte > 126 ? 4 : 1;
    }
    if (required > UINT32_MAX) {
        return 2;
    }
    if (ak_std_reserve_bytes(slot, allocator, (uint32_t)required)) {
        return 3;
    }
    uint8_t *output = (*slot)->bytes + length;
    for (uint32_t i = 0; i < count; ++i) {
        uint8_t byte = bytes[i];
        const char *special = memchr(escape_values, byte, sizeof(escape_values) - 1);
        if (special != NULL) {
            *output++ = '\\';
            *output++ = (uint8_t)escape_names[special - escape_values];
        } else if (byte < 32 || byte > 126) {
            *output++ = '\\';
            *output++ = 'x';
            *output++ = (uint8_t)hex[byte >> 4];
            *output++ = (uint8_t)hex[byte & 15];
        } else {
            *output++ = byte;
        }
    }
    (*slot)->length = (uint32_t)required;
    return 0;
}

static uint32_t unescape(const uint8_t *bytes, uint32_t count, uint8_t *output,
                         uint32_t *written) {
    *written = 0;
    for (uint32_t i = 0; i < count; ++i) {
        uint8_t byte = bytes[i];
        if (byte == '\\') {
            if (++i == count) {
                return 4;
            }
            byte = bytes[i];
            const char *special = memchr(escape_names, byte, sizeof(escape_names) - 1);
            if (special != NULL) {
                byte = (uint8_t)escape_values[special - escape_names];
            } else if (byte == 'x' && count - i >= 3) {
                uint32_t high = ascii_digit_value(bytes[++i]);
                uint32_t low = ascii_digit_value(bytes[++i]);
                if (high >= 16 || low >= 16) {
                    return 4;
                }
                byte = (uint8_t)(high * 16 + low);
            } else {
                return 4;
            }
        }
        if (output != NULL) {
            output[*written] = byte;
        }
        ++*written;
    }
    return 0;
}

uint32_t ak_std_append_unescaped(ByteBuffer **slot, const Allocator *const *allocator,
                                 ByteBuffer *const *source, uint32_t offset, uint32_t count) {
    if (!valid_range(source, offset, count)) {
        return 1;
    }
    if (count == 0) {
        return 0;
    }
    const uint8_t *bytes = (*source)->bytes + offset;
    uint32_t length = ak_std_byte_len(slot), written;
    uint32_t status = unescape(bytes, count, NULL, &written);
    if (status != 0) {
        return status;
    }
    if (written > UINT32_MAX - length) {
        return 2;
    }
    if (ak_std_reserve_bytes(slot, allocator, length + written)) {
        return 3;
    }
    unescape(bytes, count, (*slot)->bytes + length, &written);
    (*slot)->length = length + written;
    return 0;
}

// Filesystem extensions.
enum FsStatus {
    FS_COMPLETE, FS_NOT_FOUND, FS_PERMISSION_DENIED, FS_ALREADY_EXISTS,
    FS_NOT_DIRECTORY, FS_IS_DIRECTORY, FS_DIRECTORY_NOT_EMPTY, FS_INVALID_PATH,
    FS_NO_SPACE, FS_READ_ONLY, FS_CROSS_DEVICE, FS_NOT_OPEN, FS_NOT_WRITABLE,
    FS_OUT_OF_RANGE, FS_ALLOCATION_FAILED, FS_IO_ERROR, FS_END,
    FS_ALREADY_OPEN, FS_SAME_FILE
};

static uint32_t fs_error(int error) {
    switch (error) {
    case 0: return FS_COMPLETE;
    case ENOENT: return FS_NOT_FOUND;
    case EACCES: case EPERM: return FS_PERMISSION_DENIED;
    case EEXIST: return FS_ALREADY_EXISTS;
    case ENOTDIR: return FS_NOT_DIRECTORY;
    case EISDIR: return FS_IS_DIRECTORY;
    case ENOTEMPTY: return FS_DIRECTORY_NOT_EMPTY;
    case EINVAL: case ENAMETOOLONG: case ELOOP: return FS_INVALID_PATH;
    case ENOSPC: return FS_NO_SPACE;
#if defined(EDQUOT) && EDQUOT != ENOSPC
    case EDQUOT: return FS_NO_SPACE;
#endif
    case EROFS: return FS_READ_ONLY;
    case EXDEV: return FS_CROSS_DEVICE;
    case EOVERFLOW: case EFBIG: return FS_OUT_OF_RANGE;
    case ENOMEM: return FS_ALLOCATION_FAILED;
    default: return FS_IO_ERROR;
    }
}

static int mkdir_if_missing(const char *name) {
    if (mkdir(name, 0777) == 0) {
        return 0;
    }
    if (errno != EEXIST) {
        return errno;
    }
    struct stat metadata;
    if (stat(name, &metadata) != 0) {
        return errno;
    }
    return S_ISDIR(metadata.st_mode) ? 0 : ENOTDIR;
}

static int mkdir_parents(char *name) {
    char *start = name + 1;
#ifdef _WIN32
    if (((name[0] >= 'A' && name[0] <= 'Z') || (name[0] >= 'a' && name[0] <= 'z')) &&
        name[1] == ':') {
        start = name + 2;
        if (*start == '/' || *start == '\\') {
            ++start;
        }
    } else if ((name[0] == '/' || name[0] == '\\') &&
               (name[1] == '/' || name[1] == '\\')) {
        start = name + 2;
        while (*start != '\0' && *start != '/' && *start != '\\') {
            ++start;
        }
        if (*start != '\0') {
            ++start;
        }
        while (*start != '\0' && *start != '/' && *start != '\\') {
            ++start;
        }
        if (*start != '\0') {
            ++start;
        }
    }
#endif
    for (char *separator = start; *separator != '\0'; ++separator) {
#ifdef _WIN32
        int path_separator = *separator == '/' || *separator == '\\';
        int previous_separator = separator[-1] == '/' || separator[-1] == '\\';
#else
        int path_separator = *separator == '/';
        int previous_separator = separator[-1] == '/';
#endif
        if (path_separator && !previous_separator) {
            *separator = '\0';
            int error = mkdir_if_missing(name);
            *separator = '/';
            if (error != 0) {
                return error;
            }
        }
    }
    return mkdir_if_missing(name);
}

uint32_t ak_std_create_dir_all(ByteBuffer *const *path) {
    char *name;
    int error = path_name(path, &name);
    if (error == 0) {
        error = mkdir_parents(name);
        free(name);
    }
    return fs_error(error);
}

static uint32_t path_operation(ByteBuffer *const *path, int (*operation)(const char *)) {
    char *name;
    int error = path_name(path, &name);
    if (error == 0) {
        error = operation(name) == 0 ? 0 : errno;
        free(name);
    }
    return fs_error(error);
}

static int create_directory(const char *name) {
    return mkdir(name, 0777);
}

uint32_t ak_std_create_dir(ByteBuffer *const *path) {
    return path_operation(path, create_directory);
}

uint32_t ak_std_remove_dir(ByteBuffer *const *path) {
    return path_operation(path, rmdir);
}

uint32_t ak_std_remove_file(ByteBuffer *const *path) {
    return path_operation(path, unlink);
}

static uint32_t copy_files(const char *source, const char *destination) {
    int input = open(source, O_RDONLY | O_CLOEXEC | O_NONBLOCK);
    if (input < 0) {
        return fs_error(errno);
    }
    struct stat original, target;
    uint32_t status = FS_COMPLETE;
    int output = -1;
    if (fstat(input, &original) != 0) {
        status = fs_error(errno);
    } else if (!S_ISREG(original.st_mode)) {
        status = S_ISDIR(original.st_mode) ? FS_IS_DIRECTORY : FS_IO_ERROR;
    } else {
        output = open(destination, O_WRONLY | O_CLOEXEC | O_CREAT | O_NONBLOCK,
                      original.st_mode & 0777);
        if (output < 0 || fstat(output, &target) != 0) {
            status = fs_error(errno);
        } else if (original.st_dev == target.st_dev && original.st_ino == target.st_ino) {
            status = FS_SAME_FILE;
        } else if (!S_ISREG(target.st_mode)) {
            status = FS_IO_ERROR;
        } else if (ftruncate(output, 0) != 0) {
            status = fs_error(errno);
        }
    }
    uint8_t buffer[16384];
    while (status == FS_COMPLETE) {
        ssize_t count = read(input, buffer, sizeof(buffer));
        if (count == 0) {
            break;
        }
        if (count < 0) {
            if (errno == EINTR) {
                continue;
            }
            status = fs_error(errno);
            break;
        }
        for (ssize_t offset = 0; offset < count;) {
            ssize_t written = write(output, buffer + offset, (size_t)(count - offset));
            if (written > 0) {
                offset += written;
            } else if (written == 0 || errno != EINTR) {
                status = written == 0 ? FS_IO_ERROR : fs_error(errno);
                break;
            }
        }
    }
    if (output >= 0 && close(output) != 0 && status == FS_COMPLETE) {
        status = fs_error(errno);
    }
    close(input);
    return status;
}

static uint32_t two_paths(ByteBuffer *const *source, ByteBuffer *const *destination, int copy) {
    char *from = NULL, *to = NULL;
    int error = path_name(source, &from);
    if (error == 0) {
        error = path_name(destination, &to);
    }
    uint32_t status = fs_error(error);
    if (error == 0) {
        status = copy ? copy_files(from, to) : fs_error(rename(from, to) == 0 ? 0 : errno);
    }
    free(from);
    free(to);
    return status;
}

uint32_t ak_std_copy_file(ByteBuffer *const *source, ByteBuffer *const *destination) {
    return two_paths(source, destination, 1);
}

uint32_t ak_std_rename_path(ByteBuffer *const *source, ByteBuffer *const *destination) {
    return two_paths(source, destination, 0);
}

uint32_t ak_std_path_metadata(ByteBuffer *const *path, uint32_t *kind,
                              uint64_t *size, uint64_t *modified) {
    char *name;
    int error = path_name(path, &name);
    if (error != 0) {
        return fs_error(error);
    }
    struct stat metadata;
    error = lstat(name, &metadata) == 0 ? 0 : errno;
#ifdef _WIN32
    wchar_t *wide_name = utf8_to_wide(name);
    DWORD attributes = wide_name == NULL ? INVALID_FILE_ATTRIBUTES : GetFileAttributesW(wide_name);
    free(wide_name);
#endif
    free(name);
    if (error != 0) {
        return fs_error(error);
    }
    mode_t mode = metadata.st_mode;
#ifdef _WIN32
    *kind = attributes != INVALID_FILE_ATTRIBUTES &&
                    (attributes & FILE_ATTRIBUTE_REPARSE_POINT) != 0
                ? 2
                : S_ISREG(mode) ? 0 : S_ISDIR(mode) ? 1 : 3;
#else
    *kind = S_ISREG(mode) ? 0 : S_ISDIR(mode) ? 1 : S_ISLNK(mode) ? 2 : 3;
#endif
    *size = (uint64_t)metadata.st_size;
#ifdef _WIN32
    double seconds = (double)metadata.st_mtime;
#elif defined(__APPLE__)
    struct timespec timestamp = metadata.st_mtimespec;
    double seconds = (double)timestamp.tv_sec + (double)timestamp.tv_nsec / 1e9;
#else
    struct timespec timestamp = metadata.st_mtim;
    double seconds = (double)timestamp.tv_sec + (double)timestamp.tv_nsec / 1e9;
#endif
    memcpy(modified, &seconds, sizeof(seconds));
    return FS_COMPLETE;
}

uint32_t ak_std_sync_file(File **slot) {
    if (*slot == NULL) {
        return FS_NOT_OPEN;
    }
    File *file = *slot;
    if (file->direction == FILE_WRITING && fflush(file->stream) == EOF) {
        return fs_error(errno);
    }
    return fs_error(fsync(fileno(file->stream)) == 0 ? 0 : errno);
}

uint32_t ak_std_truncate_file(File **slot, uint64_t length) {
    if (*slot == NULL) {
        return FS_NOT_OPEN;
    }
    if (!(*slot)->writable) {
        return FS_NOT_WRITABLE;
    }
    if (length > INT64_MAX) {
        return FS_OUT_OF_RANGE;
    }
    File *file = *slot;
    if (fflush(file->stream) == EOF) {
        return fs_error(errno);
    }
    if (ftruncate(fileno(file->stream), (off_t)length) != 0) {
        return fs_error(errno);
    }
    file->direction = FILE_IDLE;
    clearerr(file->stream);
    return FS_COMPLETE;
}

typedef struct {
    DIR *stream;
    struct dirent *pending;
} Directory;

Directory *ak_std_empty_directory(void) {
    return NULL;
}

uint32_t ak_std_open_directory(Directory **slot, ByteBuffer *const *path) {
    if (*slot != NULL) {
        return FS_ALREADY_OPEN;
    }
    char *name;
    int error = path_name(path, &name);
    if (error != 0) {
        return fs_error(error);
    }
    DIR *stream = opendir(name);
    error = errno;
    free(name);
    if (stream == NULL) {
        return fs_error(error);
    }
    Directory *directory = malloc(sizeof(*directory));
    if (directory == NULL) {
        closedir(stream);
        return FS_ALLOCATION_FAILED;
    }
    *directory = (Directory){stream, NULL};
    *slot = directory;
    return FS_COMPLETE;
}

uint32_t ak_std_next_directory(Directory **slot, ByteBuffer **name,
                               const Allocator *const *allocator) {
    Directory *directory = *slot;
    if (directory == NULL) {
        return FS_NOT_OPEN;
    }
    while (directory->pending == NULL) {
        errno = 0;
        struct dirent *entry = readdir(directory->stream);
        if (entry == NULL) {
            return errno == 0 ? FS_END : fs_error(errno);
        }
        if (strcmp(entry->d_name, ".") != 0 && strcmp(entry->d_name, "..") != 0) {
            directory->pending = entry;
        }
    }
    size_t length = strlen(directory->pending->d_name);
    if (ak_std_reserve_bytes(name, allocator, (uint32_t)length)) {
        return FS_ALLOCATION_FAILED;
    }
    memcpy((*name)->bytes, directory->pending->d_name, length);
    (*name)->length = (uint32_t)length;
    directory->pending = NULL;
    return FS_COMPLETE;
}

uint32_t ak_std_close_directory(Directory *directory) {
    if (directory == NULL) {
        return FS_COMPLETE;
    }
    int error = closedir(directory->stream) == 0 ? 0 : errno;
    free(directory);
    return fs_error(error);
}

// Stream extensions.
enum IoStatus {
    IO_COMPLETE, IO_END, IO_OUT_OF_BOUNDS, IO_LIMIT, IO_ALLOCATION,
    IO_NOT_OPEN, IO_ALREADY_OPEN, IO_INVALID_PATH, IO_NOT_FOUND,
    IO_PERMISSION, IO_INTERRUPTED, IO_WOULD_BLOCK, IO_BROKEN_PIPE,
    IO_NO_SPACE, IO_FAILED
};

static uint32_t io_error(int error) {
    switch (error) {
    case EINVAL: case ENAMETOOLONG: return IO_INVALID_PATH;
    case ENOENT: case ENOTDIR: return IO_NOT_FOUND;
    case EACCES: case EPERM: return IO_PERMISSION;
    case EINTR: return IO_INTERRUPTED;
    case EAGAIN: return IO_WOULD_BLOCK;
    case EPIPE: return IO_BROKEN_PIPE;
    case ENOSPC: return IO_NO_SPACE;
#if defined(EDQUOT) && EDQUOT != ENOSPC
    case EDQUOT: return IO_NO_SPACE;
#endif
    case ENOMEM: return IO_ALLOCATION;
    default: return IO_FAILED;
    }
}

static uint32_t input_status(FILE *stream) {
    if (ferror(stream)) {
        int error = errno;
        clearerr(stream);
        return io_error(error);
    }
    return IO_END;
}

// Reserve before consuming input so a failed allocation can be retried.
static uint32_t read_delimited(FILE *stream, ByteBuffer **slot, const Allocator *const *allocator,
                               uint32_t delimiter, uint32_t limit) {
    uint32_t length = ak_std_byte_len(slot);
    if (length > limit) {
        return IO_LIMIT;
    }
    for (;;) {
        int byte = getc_unlocked(stream);
        if (byte == EOF) {
            return input_status(stream);
        }
        if (length == limit || length == ak_std_byte_capacity(slot)) {
            uint32_t status = length == limit ? IO_LIMIT : IO_ALLOCATION;
            if (length == limit || grow(slot, *allocator, length + 1, limit) == NULL) {
                return ungetc(byte, stream) == EOF ? IO_FAILED : status;
            }
        }
        (*slot)->bytes[length++] = (uint8_t)byte;
        (*slot)->length = length;
        if ((uint32_t)byte == delimiter) {
            return IO_COMPLETE;
        }
    }
}

static uint32_t io_read(FILE *stream, ByteBuffer **slot, const Allocator *const *allocator,
                        uint32_t delimiter, uint32_t count, uint64_t *transferred) {
    if (stream == NULL) {
        return IO_NOT_OPEN;
    }
    uint32_t start = ak_std_byte_len(slot);
    flockfile(stream);
    errno = 0;
    uint32_t status;
    if (delimiter <= UINT8_MAX) {
        status = read_delimited(stream, slot, allocator, delimiter, count);
    } else {
        switch (read_bytes(stream, slot, allocator, count)) {
        case READ_COMPLETE: status = IO_COMPLETE; break;
        case READ_EOF: status = IO_END; break;
        case READ_LIMIT_EXCEEDED: status = IO_LIMIT; break;
        case READ_ALLOCATION_FAILED: status = IO_ALLOCATION; break;
        default: status = ferror(stream) ? input_status(stream) : IO_FAILED; break;
        }
    }
    funlockfile(stream);
    *transferred = ak_std_byte_len(slot) - start;
    return status;
}

static uint32_t write_all_raw(FILE *stream, const uint8_t *bytes, size_t count,
                              uint64_t *transferred) {
    while (count != 0) {
        errno = 0;
        size_t written = fwrite(bytes, 1, count, stream);
        *transferred += written;
        if (written < count && ferror(stream)) {
            int error = errno;
            clearerr(stream);
            if (error != EINTR) {
                return io_error(error);
            }
        } else if (written == 0) {
            return IO_FAILED;
        }
        bytes += written;
        count -= written;
    }
    return IO_COMPLETE;
}

static uint32_t io_write(FILE *stream, ByteBuffer *const *slot, uint32_t offset,
                         uint32_t count, uint64_t *transferred) {
    if (stream == NULL) {
        return IO_NOT_OPEN;
    }
    if (!valid_range(slot, offset, count)) {
        return IO_OUT_OF_BOUNDS;
    }
    if (count == 0) {
        return IO_COMPLETE;
    }
    flockfile(stream);
    uint32_t status = write_all_raw(stream, (*slot)->bytes + offset, count, transferred);
    funlockfile(stream);
    return status;
}

static uint32_t io_copy(FILE *input, FILE *output, uint64_t *transferred) {
    if (input == NULL || output == NULL) {
        return IO_NOT_OPEN;
    }
    uint8_t bytes[16384];
    for (;;) {
        flockfile(input);
        errno = 0;
        size_t count = fread(bytes, 1, sizeof(bytes), input);
        uint32_t status = count < sizeof(bytes) ? input_status(input) : IO_COMPLETE;
        funlockfile(input);
        flockfile(output);
        uint32_t written = write_all_raw(output, bytes, count, transferred);
        funlockfile(output);
        if (written != IO_COMPLETE) {
            return written;
        }
        if (status == IO_END) {
            return IO_COMPLETE;
        }
        if (status != IO_COMPLETE && status != IO_INTERRUPTED) {
            return status;
        }
    }
}

uint32_t ak_std_read_until(FILE *const *stream, ByteBuffer **slot,
                           const Allocator *const *allocator, uint32_t delimiter, uint32_t limit,
                           uint64_t *transferred) {
    return io_read(*stream, slot, allocator, delimiter, limit, transferred);
}

uint32_t ak_std_read_exact(FILE *const *stream, ByteBuffer **slot,
                           const Allocator *const *allocator, uint32_t count, uint64_t *transferred) {
    return io_read(*stream, slot, allocator, 256, count, transferred);
}

uint32_t ak_std_write_all(FILE *const *stream, ByteBuffer *const *slot, uint32_t offset,
                          uint32_t count, uint64_t *transferred) {
    return io_write(*stream, slot, offset, count, transferred);
}

uint32_t ak_std_copy_stream(FILE *const *input, FILE *const *output, uint64_t *transferred) {
    return io_copy(*input, *output, transferred);
}

typedef struct {
    FILE *stream;
    char bytes[];
} BufferedStream;

BufferedStream *ak_std_empty_buffered_reader(void) {
    return NULL;
}

BufferedStream *ak_std_empty_buffered_writer(void) {
    return NULL;
}

static uint32_t open_buffered(BufferedStream **slot, ByteBuffer *const *path, const char *mode,
                              uint32_t capacity) {
    if (*slot != NULL) {
        return IO_ALREADY_OPEN;
    }
    char *name;
    int error = path_name(path, &name);
    if (error != 0) {
        return io_error(error);
    }
    size_t size = capacity == 0 ? BUFSIZ : capacity;
    BufferedStream *buffered = malloc(sizeof(*buffered) + size);
    if (buffered == NULL) {
        free(name);
        return IO_ALLOCATION;
    }
    FILE *stream = fopen(name, mode);
    error = errno;
    free(name);
    if (stream == NULL) {
        free(buffered);
        return io_error(error);
    }
    if (setvbuf(stream, buffered->bytes, _IOFBF, size) != 0) {
        fclose(stream);
        free(buffered);
        return IO_ALLOCATION;
    }
    buffered->stream = stream;
    *slot = buffered;
    return IO_COMPLETE;
}

static FILE *buffered_file(BufferedStream **slot) {
    return *slot == NULL ? NULL : (*slot)->stream;
}

uint32_t ak_std_open_buffered_reader(BufferedStream **slot, ByteBuffer *const *path,
                                    uint32_t capacity) {
    return open_buffered(slot, path, "rbe", capacity);
}

uint32_t ak_std_open_buffered_writer(BufferedStream **slot, ByteBuffer *const *path,
                                    uint32_t capacity) {
    return open_buffered(slot, path, "wbe", capacity);
}

uint32_t ak_std_buffered_read_until(BufferedStream **stream, ByteBuffer **slot,
                                    const Allocator *const *allocator, uint32_t delimiter,
                                    uint32_t limit, uint64_t *transferred) {
    return io_read(buffered_file(stream), slot, allocator, delimiter, limit, transferred);
}

uint32_t ak_std_buffered_read_exact(BufferedStream **stream, ByteBuffer **slot,
                                    const Allocator *const *allocator, uint32_t count,
                                    uint64_t *transferred) {
    return io_read(buffered_file(stream), slot, allocator, 256, count, transferred);
}

uint32_t ak_std_buffered_write_all(BufferedStream **stream, ByteBuffer *const *slot,
                                   uint32_t offset, uint32_t count, uint64_t *transferred) {
    return io_write(buffered_file(stream), slot, offset, count, transferred);
}

uint32_t ak_std_flush_buffered_writer(BufferedStream **slot) {
    FILE *stream = buffered_file(slot);
    if (stream == NULL) {
        return IO_NOT_OPEN;
    }
    return fflush(stream) == 0 ? IO_COMPLETE : io_error(errno);
}

static uint32_t close_buffered(BufferedStream *buffered) {
    if (buffered == NULL) {
        return IO_COMPLETE;
    }
    uint32_t status = fclose(buffered->stream) == 0 ? IO_COMPLETE : io_error(errno);
    free(buffered);
    return status;
}

uint32_t ak_std_close_buffered_reader(BufferedStream *stream) {
    return close_buffered(stream);
}

uint32_t ak_std_close_buffered_writer(BufferedStream *stream) {
    return close_buffered(stream);
}

uint32_t ak_std_copy_buffered(BufferedStream **input, BufferedStream **output,
                              uint64_t *transferred) {
    return io_copy(buffered_file(input), buffered_file(output), transferred);
}
