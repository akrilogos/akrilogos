#ifndef _GNU_SOURCE
#define _GNU_SOURCE
#endif

#include <errno.h>
#include <netdb.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>

typedef struct ByteBuffer ByteBuffer;
typedef struct Allocator Allocator;
typedef struct {
    size_t length;
    uint8_t bytes[];
} StaticStr;

uint32_t ak_std_byte_len(ByteBuffer *const *slot);
const uint8_t *ak_std_byte_data(ByteBuffer *const *slot);
void ak_std_truncate_bytes(ByteBuffer **slot, uint32_t length);
uint32_t ak_std_append_raw(ByteBuffer **slot, const Allocator *const *allocator,
                           const uint8_t *bytes, size_t count);

enum Result {
    COMPLETE, INVALID_MESSAGE, TRUNCATED, HEAD_TOO_LARGE, BODY_TOO_LARGE,
    UNSUPPORTED, ALLOCATION_FAILED, NOT_FOUND, INVALID_STATE, IO_ERROR,
    RESOLUTION_FAILED
};

enum { HEAD_LIMIT = 16384, READ_SIZE = 4096 };

typedef struct {
    const uint8_t *bytes;
    size_t length;
} Slice;

#define LITERAL(s) ((Slice){(const uint8_t *)(s), sizeof(s) - 1})

typedef struct {
    uint64_t content_length;
    size_t first_header;
    size_t length;
    Slice method;
    Slice target;
    Slice reason;
    uint32_t version;
    uint32_t status;
    int has_length;
    int chunked;
    int expect;
} Head;

typedef struct {
    Head head;
    uint8_t bytes[];
} HttpHead;

typedef struct {
    int fd;
} HttpListener;

enum ConnectionState { AWAITING_REQUEST, READY_TO_RESPOND, SPENT };

typedef struct {
    int fd;
    enum ConnectionState state;
    int head_only;
} HttpConnection;

typedef struct {
    Slice pending;
    int fd;
    uint8_t buffer[READ_SIZE];
} Reader;

static Slice str(const StaticStr *text) {
    return (Slice){text->bytes, text->length};
}

static Slice buffer(ByteBuffer *const *slot) {
    return (Slice){ak_std_byte_data(slot), ak_std_byte_len(slot)};
}

static Slice leading(Slice slice, size_t count) {
    return (Slice){slice.bytes, count};
}

static void consume(Slice *slice, size_t count) {
    if (count != 0) {
        slice->bytes += count;
        slice->length -= count;
    }
}

static size_t find(Slice slice, uint8_t byte) {
    if (slice.length == 0) {
        return 0;
    }
    const uint8_t *match = memchr(slice.bytes, byte, slice.length);
    return match == NULL ? slice.length : (size_t)(match - slice.bytes);
}

static int equal(Slice a, Slice b) {
    return a.length == b.length && (a.length == 0 || !memcmp(a.bytes, b.bytes, a.length));
}

static uint8_t lower(uint8_t byte) {
    return byte >= 'A' && byte <= 'Z' ? byte + ('a' - 'A') : byte;
}

static int name_equal(Slice a, Slice b) {
    if (a.length != b.length) {
        return 0;
    }
    for (size_t i = 0; i < a.length; ++i) {
        if (lower(a.bytes[i]) != lower(b.bytes[i])) {
            return 0;
        }
    }
    return 1;
}

static int token_byte(uint8_t byte) {
    return (byte >= '0' && byte <= '9') || (lower(byte) >= 'a' && lower(byte) <= 'z') ||
           (byte != 0 && strchr("!#$%&'*+-.^_\x60|~", byte) != NULL);
}

static int token(Slice slice) {
    for (size_t i = 0; i < slice.length; ++i) {
        if (!token_byte(slice.bytes[i])) {
            return 0;
        }
    }
    return slice.length != 0;
}

static int field_text(Slice slice) {
    for (size_t i = 0; i < slice.length; ++i) {
        uint8_t byte = slice.bytes[i];
        if ((byte < ' ' && byte != '\t') || byte == 127) {
            return 0;
        }
    }
    return 1;
}

static int visible_ascii(Slice slice) {
    for (size_t i = 0; i < slice.length; ++i) {
        if (slice.bytes[i] <= ' ' || slice.bytes[i] >= 127) {
            return 0;
        }
    }
    return slice.length != 0;
}

static Slice trim(Slice slice) {
    while (slice.length && (slice.bytes[0] == ' ' || slice.bytes[0] == '\t')) {
        consume(&slice, 1);
    }
    while (slice.length && (slice.bytes[slice.length - 1] == ' ' ||
                            slice.bytes[slice.length - 1] == '\t')) {
        --slice.length;
    }
    return slice;
}

static int number(Slice slice, unsigned base, uint64_t *value) {
    *value = 0;
    for (size_t i = 0; i < slice.length; ++i) {
        uint8_t byte = lower(slice.bytes[i]);
        unsigned digit;
        if (byte >= '0' && byte <= '9') {
            digit = byte - '0';
        } else if (byte >= 'a' && byte <= 'f') {
            digit = byte - 'a' + 10;
        } else {
            return 0;
        }
        if (digit >= base || *value > (UINT64_MAX - digit) / base) {
            return 0;
        }
        *value = *value * base + digit;
    }
    return slice.length != 0;
}

static int split_field(Slice line, Slice *name, Slice *value) {
    size_t colon = find(line, ':');
    if (colon == line.length || !token(leading(line, colon))) {
        return 0;
    }
    *name = leading(line, colon);
    consume(&line, colon + 1);
    *value = trim(line);
    return field_text(*value);
}

static enum Result fill(Reader *reader) {
    if (reader->pending.length != 0 || reader->fd < 0) {
        return COMPLETE;
    }
    ssize_t count;
    do {
        count = recv(reader->fd, reader->buffer, sizeof(reader->buffer), 0);
    } while (count < 0 && errno == EINTR);
    if (count < 0) {
        return IO_ERROR;
    }
    reader->pending = (Slice){reader->buffer, (size_t)count};
    return COMPLETE;
}

static enum Result read_line(Reader *reader, uint8_t *destination, size_t capacity, Slice *line) {
    size_t used = 0;
    while (used < capacity) {
        enum Result result = fill(reader);
        if (result != COMPLETE) {
            return result;
        }
        if (reader->pending.length == 0) {
            return TRUNCATED;
        }
        size_t newline = find(reader->pending, '\n');
        size_t count = newline + (newline < reader->pending.length);
        if (count > capacity - used) {
            return HEAD_TOO_LARGE;
        }
        memcpy(destination + used, reader->pending.bytes, count);
        used += count;
        consume(&reader->pending, count);
        if (destination[used - 1] == '\n') {
            if (used < 2 || destination[used - 2] != '\r') {
                return INVALID_MESSAGE;
            }
            *line = (Slice){destination, used - 2};
            return COMPLETE;
        }
    }
    return HEAD_TOO_LARGE;
}

static uint32_t version(Slice text) {
    if (equal(text, LITERAL("HTTP/1.1"))) {
        return 11;
    }
    return equal(text, LITERAL("HTTP/1.0")) ? 10 : 0;
}

static enum Result start_line(Slice line, int response, Head *head) {
    size_t space = find(line, ' ');
    if (space == line.length) {
        return INVALID_MESSAGE;
    }
    Slice first = leading(line, space);
    consume(&line, space + 1);
    space = find(line, ' ');
    if (space == line.length) {
        return INVALID_MESSAGE;
    }
    Slice second = leading(line, space);
    consume(&line, space + 1);
    if (response) {
        uint64_t status;
        if (second.length != 3 || !number(second, 10, &status) ||
            status < 100 || status > 599 || !field_text(line)) {
            return INVALID_MESSAGE;
        }
        head->version = version(first);
        head->status = (uint32_t)status;
        head->reason = line;
    } else {
        if (!token(first) || !visible_ascii(second)) {
            return INVALID_MESSAGE;
        }
        head->version = version(line);
        head->method = first;
        head->target = second;
    }
    return head->version != 0 ? COMPLETE : UNSUPPORTED;
}

static enum Result read_head(Reader *reader, uint8_t *bytes, int response, Head *head) {
    *head = (Head){0};
    Slice line;
    enum Result result = read_line(reader, bytes, HEAD_LIMIT, &line);
    if (result != COMPLETE) {
        return result;
    }
    result = start_line(line, response, head);
    if (result != COMPLETE) {
        return result;
    }
    head->first_header = line.length + 2;
    head->length = head->first_header;
    int host = 0;
    for (;;) {
        result = read_line(reader, bytes + head->length, HEAD_LIMIT - head->length, &line);
        if (result != COMPLETE) {
            return result;
        }
        head->length += line.length + 2;
        if (line.length == 0) {
            break;
        }
        Slice name, value;
        if (!split_field(line, &name, &value)) {
            return INVALID_MESSAGE;
        }
        if (name_equal(name, LITERAL("Content-Length"))) {
            if (head->has_length || !number(value, 10, &head->content_length)) {
                return INVALID_MESSAGE;
            }
            head->has_length = 1;
        } else if (name_equal(name, LITERAL("Transfer-Encoding"))) {
            if (head->chunked || head->version != 11 ||
                !name_equal(value, LITERAL("chunked"))) {
                return UNSUPPORTED;
            }
            head->chunked = 1;
        } else if (!response && name_equal(name, LITERAL("Host"))) {
            if (host || !visible_ascii(value) || find(value, ',') != value.length) {
                return INVALID_MESSAGE;
            }
            host = 1;
        } else if (!response && name_equal(name, LITERAL("Expect"))) {
            head->expect = 1;
        }
    }
    if ((head->has_length && head->chunked) || (!response && head->version == 11 && !host)) {
        return INVALID_MESSAGE;
    }
    if (response && (head->status < 200 || head->status == 204) &&
        (head->has_length || head->chunked)) {
        return INVALID_MESSAGE;
    }
    return COMPLETE;
}

static enum Result append(ByteBuffer **output, const Allocator *const *allocator, Slice bytes) {
    switch (ak_std_append_raw(output, allocator, bytes.bytes, bytes.length)) {
        case 0: return COMPLETE;
        case 2: return BODY_TOO_LARGE;
        default: return ALLOCATION_FAILED;
    }
}

// A null output validates framing without copying the body.
static enum Result copy_body(Reader *reader, ByteBuffer **output, const Allocator *const *allocator,
                             uint64_t count, int to_eof, uint32_t *remaining) {
    if (!to_eof && count > *remaining) {
        return BODY_TOO_LARGE;
    }
    while (to_eof || count != 0) {
        enum Result result = fill(reader);
        if (result != COMPLETE) {
            return result;
        }
        size_t available = reader->pending.length;
        if (available == 0) {
            return to_eof ? COMPLETE : TRUNCATED;
        }
        size_t take = !to_eof && count < available ? (size_t)count : available;
        if (take > *remaining) {
            return BODY_TOO_LARGE;
        }
        if (output != NULL) {
            result = append(output, allocator, leading(reader->pending, take));
            if (result != COMPLETE) {
                return result;
            }
        }
        consume(&reader->pending, take);
        *remaining -= (uint32_t)take;
        if (!to_eof) {
            count -= take;
        }
    }
    return COMPLETE;
}

static void skip_ows(Slice *slice) {
    while (slice->length && (slice->bytes[0] == ' ' || slice->bytes[0] == '\t')) {
        consume(slice, 1);
    }
}

static int skip_token(Slice *slice) {
    size_t length = 0;
    while (length < slice->length && token_byte(slice->bytes[length])) {
        ++length;
    }
    consume(slice, length);
    return length != 0;
}

static int skip_extension_value(Slice *slice) {
    if (slice->length == 0 || slice->bytes[0] != '"') {
        return skip_token(slice);
    }
    consume(slice, 1);
    while (slice->length) {
        uint8_t byte = slice->bytes[0];
        consume(slice, 1);
        if (byte == '"') {
            return 1;
        }
        if (byte == '\\') {
            if (slice->length == 0) {
                return 0;
            }
            consume(slice, 1);
        }
    }
    return 0;
}

static int chunk_size(Slice line, uint64_t *count) {
    if (!field_text(line)) {
        return 0;
    }
    size_t semicolon = find(line, ';');
    if (!number(trim(leading(line, semicolon)), 16, count)) {
        return 0;
    }
    consume(&line, semicolon);
    while (line.length) {
        if (line.bytes[0] != ';') {
            return 0;
        }
        consume(&line, 1);
        skip_ows(&line);
        if (!skip_token(&line)) {
            return 0;
        }
        skip_ows(&line);
        if (line.length && line.bytes[0] == '=') {
            consume(&line, 1);
            skip_ows(&line);
            if (!skip_extension_value(&line)) {
                return 0;
            }
            skip_ows(&line);
        }
    }
    return 1;
}

static enum Result read_chunks(Reader *reader, ByteBuffer **output,
                               const Allocator *const *allocator, uint32_t remaining) {
    uint8_t bytes[HEAD_LIMIT];
    for (;;) {
        Slice line;
        enum Result result = read_line(reader, bytes, sizeof(bytes), &line);
        if (result != COMPLETE) {
            return result;
        }
        uint64_t count;
        if (!chunk_size(line, &count)) {
            return INVALID_MESSAGE;
        }
        if (count == 0) {
            break;
        }
        result = copy_body(reader, output, allocator, count, 0, &remaining);
        if (result != COMPLETE) {
            return result;
        }
        uint8_t separator[2];
        result = read_line(reader, separator, sizeof(separator), &line);
        if (result != COMPLETE) {
            return result == HEAD_TOO_LARGE ? INVALID_MESSAGE : result;
        }
    }
    size_t remaining_trailers = sizeof(bytes);
    for (;;) {
        Slice line, name, value;
        enum Result result = read_line(reader, bytes, remaining_trailers, &line);
        if (result != COMPLETE || line.length == 0) {
            return result;
        }
        if (!split_field(line, &name, &value) ||
            name_equal(name, LITERAL("Content-Length")) ||
            name_equal(name, LITERAL("Transfer-Encoding"))) {
            return INVALID_MESSAGE;
        }
        remaining_trailers -= line.length + 2;
    }
}

static int body_forbidden(uint32_t status) {
    return status != 0 && (status < 200 || status == 204 || status == 304);
}

static enum Result read_body(Reader *reader, const Head *head, int head_only, ByteBuffer **output,
                             const Allocator *const *allocator, uint32_t limit) {
    if (head_only || body_forbidden(head->status)) {
        return COMPLETE;
    }
    if (head->chunked) {
        return read_chunks(reader, output, allocator, limit);
    }
    return copy_body(reader, output, allocator, head->content_length,
                     !head->has_length && head->status != 0, &limit);
}

static Slice relocate(Slice field, const uint8_t *old_bytes, const uint8_t *new_bytes) {
    if (field.bytes != NULL) {
        field.bytes = new_bytes + (field.bytes - old_bytes);
    }
    return field;
}

static enum Result save_head(HttpHead **output, const Head *head, const uint8_t *bytes) {
    HttpHead *saved = malloc(sizeof(*saved) + head->length);
    if (saved == NULL) {
        return ALLOCATION_FAILED;
    }
    saved->head = *head;
    memcpy(saved->bytes, bytes, head->length);
    saved->head.method = relocate(head->method, bytes, saved->bytes);
    saved->head.target = relocate(head->target, bytes, saved->bytes);
    saved->head.reason = relocate(head->reason, bytes, saved->bytes);
    free(*output);
    *output = saved;
    return COMPLETE;
}

static enum Result receive(Reader *reader, int response, int head_only, HttpHead **output_head,
                           ByteBuffer **body, const Allocator *const *allocator, uint32_t limit) {
    uint8_t bytes[HEAD_LIMIT];
    Head head;
    enum Result result;
    do {
        result = read_head(reader, bytes, response, &head);
        if (result != COMPLETE) {
            return result;
        }
        if (head.status == 101 || head.expect ||
            equal(head.method, LITERAL("CONNECT"))) {
            return UNSUPPORTED;
        }
    } while (head.status != 0 && head.status < 200);

    uint32_t original = ak_std_byte_len(body);
    result = read_body(reader, &head, head_only, body, allocator, limit);
    if (result == COMPLETE && reader->fd < 0 && reader->pending.length != 0) {
        result = INVALID_MESSAGE;
    }
    if (result == COMPLETE) {
        result = save_head(output_head, &head, bytes);
    }
    if (result != COMPLETE) {
        ak_std_truncate_bytes(body, original);
    }
    return result;
}

HttpHead *ak_std_http_empty_head(void) {
    return NULL;
}

void ak_std_http_release_head(HttpHead *head) {
    free(head);
}

uint32_t ak_std_http_version(HttpHead *const *head) {
    return *head == NULL ? 0 : (*head)->head.version;
}

uint32_t ak_std_http_status(HttpHead *const *head) {
    return *head == NULL ? 0 : (*head)->head.status;
}

uint32_t ak_std_http_append_start_field(HttpHead *const *head, uint32_t field, ByteBuffer **output,
                                        const Allocator *const *allocator) {
    if (*head == NULL) {
        return INVALID_STATE;
    }
    const Head *parsed = &(*head)->head;
    Slice value;
    switch (field) {
        case 0: value = parsed->method; break;
        case 1: value = parsed->target; break;
        case 2: value = parsed->reason; break;
        default: value = (Slice){(*head)->bytes, parsed->length}; break;
    }
    return value.bytes == NULL ? NOT_FOUND : append(output, allocator, value);
}

uint32_t ak_std_http_append_header(HttpHead *const *head, const StaticStr *key, uint32_t occurrence,
                                   ByteBuffer **output, const Allocator *const *allocator) {
    if (*head == NULL) {
        return INVALID_STATE;
    }
    const HttpHead *saved = *head;
    size_t start = saved->head.first_header;
    Slice lines = {saved->bytes + start, saved->head.length - start - 2};
    while (lines.length) {
        size_t newline = find(lines, '\n');
        Slice name, value;
        if (split_field(leading(lines, newline - 1), &name, &value) &&
            name_equal(name, str(key))) {
            if (occurrence == 0) {
                return append(output, allocator, value);
            }
            --occurrence;
        }
        consume(&lines, newline + 1);
    }
    return NOT_FOUND;
}

uint32_t ak_std_http_parse(ByteBuffer *const *input, uint32_t response, uint32_t head_only,
                          HttpHead **head, ByteBuffer **body, const Allocator *const *allocator,
                          uint32_t limit) {
    Reader reader = {.pending = buffer(input), .fd = -1};
    return receive(&reader, response, head_only, head, body, allocator, limit);
}

static enum Result append_message(ByteBuffer **output, const Allocator *const *allocator,
                                  const Slice *parts, size_t part_count, Slice body, int response) {
    uint8_t bytes[HEAD_LIMIT];
    size_t length = 0;
    for (size_t i = 0; i < part_count; ++i) {
        if (parts[i].length > sizeof(bytes) - length) {
            return HEAD_TOO_LARGE;
        }
        memcpy(bytes + length, parts[i].bytes, parts[i].length);
        length += parts[i].length;
    }
    Reader reader = {.pending = {bytes, length}, .fd = -1};
    uint8_t parsed_bytes[HEAD_LIMIT];
    Head head;
    enum Result result = read_head(&reader, parsed_bytes, response, &head);
    if (result != COMPLETE || reader.pending.length != 0) {
        return INVALID_MESSAGE;
    }
    uint32_t original = ak_std_byte_len(output);
    result = append(output, allocator, (Slice){bytes, length});
    if (result == COMPLETE) {
        result = append(output, allocator, body);
        if (result != COMPLETE) {
            ak_std_truncate_bytes(output, original);
        }
    }
    return result;
}

// Extra fields must be complete CRLF-terminated lines.
static int valid_extra(Slice lines) {
    while (lines.length) {
        size_t newline = find(lines, '\n');
        Slice name, value;
        if (newline < 2 || newline == lines.length || lines.bytes[newline - 1] != '\r' ||
            !split_field(leading(lines, newline - 1), &name, &value) ||
            name_equal(name, LITERAL("Content-Length")) ||
            name_equal(name, LITERAL("Transfer-Encoding")) ||
            name_equal(name, LITERAL("Host")) || name_equal(name, LITERAL("Connection")) ||
            name_equal(name, LITERAL("Expect")) || name_equal(name, LITERAL("Upgrade"))) {
            return 0;
        }
        consume(&lines, newline + 1);
    }
    return 1;
}

uint32_t ak_std_http_format_request(ByteBuffer **output, const Allocator *const *allocator,
                                     const StaticStr *method, const StaticStr *target,
                                     const StaticStr *host, const StaticStr *headers,
                                     ByteBuffer *const *body) {
    if (!token(str(method)) || !visible_ascii(str(target)) || !visible_ascii(str(host)) ||
        !valid_extra(str(headers))) {
        return INVALID_MESSAGE;
    }
    if (equal(str(method), LITERAL("CONNECT"))) {
        return UNSUPPORTED;
    }
    Slice payload = buffer(body);
    char length[48];
    int used = snprintf(length, sizeof(length), "\r\nContent-Length: %zu\r\n", payload.length);
    const Slice parts[] = {str(method), LITERAL(" "), str(target), LITERAL(" HTTP/1.1\r\nHost: "),
                           str(host), {(const uint8_t *)length, (size_t)used},
                           LITERAL("Connection: close\r\n"), str(headers), LITERAL("\r\n")};
    return append_message(output, allocator, parts, sizeof(parts) / sizeof(parts[0]), payload, 0);
}

uint32_t ak_std_http_format_response(ByteBuffer **output, const Allocator *const *allocator,
                                      uint32_t status, const StaticStr *reason,
                                      const StaticStr *headers, ByteBuffer *const *body,
                                      uint32_t head_only) {
    Slice payload = buffer(body);
    if (status < 200 || status > 599 || !field_text(str(reason)) || !valid_extra(str(headers)) ||
        (body_forbidden(status) && payload.length != 0)) {
        return INVALID_MESSAGE;
    }
    char start[16], length[48];
    int start_used = snprintf(start, sizeof(start), "HTTP/1.1 %u ", status);
    int length_used = body_forbidden(status) ? 0 :
        snprintf(length, sizeof(length), "Content-Length: %zu\r\n", payload.length);
    if (head_only) {
        payload.length = 0;
    }
    const Slice parts[] = {{(const uint8_t *)start, (size_t)start_used}, str(reason), LITERAL("\r\n"),
                           {(const uint8_t *)length, (size_t)length_used},
                           LITERAL("Connection: close\r\n"), str(headers), LITERAL("\r\n")};
    return append_message(output, allocator, parts, sizeof(parts) / sizeof(parts[0]), payload, 1);
}

static enum Result open_socket(const StaticStr *host, uint32_t port, int server, int *output) {
    char hostname[256];
    if (host->length == 0 || host->length >= sizeof(hostname) ||
        memchr(host->bytes, 0, host->length) || port > UINT16_MAX || (!server && port == 0)) {
        return INVALID_MESSAGE;
    }
    memcpy(hostname, host->bytes, host->length);
    hostname[host->length] = 0;
    char service[6];
    snprintf(service, sizeof(service), "%u", port);
    struct addrinfo hints = {.ai_family = AF_UNSPEC, .ai_socktype = SOCK_STREAM,
                             .ai_protocol = IPPROTO_TCP, .ai_flags = AI_NUMERICSERV};
    struct addrinfo *addresses;
    int lookup = getaddrinfo(hostname, service, &hints, &addresses);
    if (lookup != 0) {
        return lookup == EAI_MEMORY ? ALLOCATION_FAILED : RESOLUTION_FAILED;
    }
    enum Result result = IO_ERROR;
    for (const struct addrinfo *address = addresses; address != NULL; address = address->ai_next) {
        int fd = socket(address->ai_family, address->ai_socktype | SOCK_CLOEXEC, address->ai_protocol);
        if (fd < 0) {
            continue;
        }
        int opened;
        if (server) {
            int reuse = 1;
            setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, &reuse, sizeof(reuse));
            opened = bind(fd, address->ai_addr, address->ai_addrlen) == 0 && listen(fd, SOMAXCONN) == 0;
        } else {
            opened = connect(fd, address->ai_addr, address->ai_addrlen) == 0;
        }
        if (opened) {
            *output = fd;
            result = COMPLETE;
            break;
        }
        close(fd);
    }
    freeaddrinfo(addresses);
    return result;
}

static enum Result send_all(int fd, Slice bytes) {
    while (bytes.length) {
        size_t count = bytes.length < 65536 ? bytes.length : 65536;
        ssize_t sent = send(fd, bytes.bytes, count, MSG_NOSIGNAL);
        if (sent < 0 && errno == EINTR) {
            continue;
        }
        if (sent <= 0) {
            return IO_ERROR;
        }
        consume(&bytes, (size_t)sent);
    }
    return COMPLETE;
}

static enum Result validate_wire(Slice wire, int response, int head_only, int *request_head_only) {
    Reader reader = {.pending = wire, .fd = -1};
    uint8_t bytes[HEAD_LIMIT];
    Head head;
    enum Result result = read_head(&reader, bytes, response, &head);
    if (result != COMPLETE) {
        return result;
    }
    if (head.expect || equal(head.method, LITERAL("CONNECT")) ||
        (head.status != 0 && head.status < 200)) {
        return UNSUPPORTED;
    }
    result = read_body(&reader, &head, head_only, NULL, NULL, UINT32_MAX);
    if (result == COMPLETE && reader.pending.length != 0) {
        return INVALID_MESSAGE;
    }
    if (result == COMPLETE && request_head_only != NULL) {
        *request_head_only = equal(head.method, LITERAL("HEAD"));
    }
    return result;
}

uint32_t ak_std_http_fetch(const StaticStr *host, uint32_t port, ByteBuffer *const *request,
                           HttpHead **head, ByteBuffer **body, const Allocator *const *allocator,
                           uint32_t limit) {
    Slice wire = buffer(request);
    int head_only, fd;
    enum Result result = validate_wire(wire, 0, 0, &head_only);
    if (result != COMPLETE) {
        return result;
    }
    result = open_socket(host, port, 0, &fd);
    if (result != COMPLETE) {
        return result;
    }
    result = send_all(fd, wire);
    if (result == COMPLETE) {
        Reader reader = {.fd = fd};
        result = receive(&reader, 1, head_only, head, body, allocator, limit);
    }
    close(fd);
    return result;
}

HttpListener *ak_std_http_empty_listener(void) {
    return NULL;
}

HttpConnection *ak_std_http_empty_connection(void) {
    return NULL;
}

uint32_t ak_std_http_listen(HttpListener **listener, const StaticStr *host, uint32_t port) {
    if (*listener != NULL) {
        return INVALID_STATE;
    }
    int fd;
    enum Result result = open_socket(host, port, 1, &fd);
    if (result != COMPLETE) {
        return result;
    }
    HttpListener *opened = malloc(sizeof(*opened));
    if (opened == NULL) {
        close(fd);
        return ALLOCATION_FAILED;
    }
    *opened = (HttpListener){fd};
    *listener = opened;
    return COMPLETE;
}

uint32_t ak_std_http_local_port(HttpListener *const *listener) {
    if (*listener == NULL) {
        return 0;
    }
    struct sockaddr_storage address;
    socklen_t length = sizeof(address);
    if (getsockname((*listener)->fd, (struct sockaddr *)&address, &length) != 0) {
        return 0;
    }
    if (address.ss_family == AF_INET) {
        return ntohs(((const struct sockaddr_in *)&address)->sin_port);
    }
    return ntohs(((const struct sockaddr_in6 *)&address)->sin6_port);
}

void ak_std_http_close_listener(HttpListener *listener) {
    if (listener != NULL) {
        close(listener->fd);
        free(listener);
    }
}

uint32_t ak_std_http_accept(HttpListener *const *listener, HttpConnection **connection) {
    if (*listener == NULL || *connection != NULL) {
        return INVALID_STATE;
    }
    int fd;
    do {
        fd = accept4((*listener)->fd, NULL, NULL, SOCK_CLOEXEC);
    } while (fd < 0 && errno == EINTR);
    if (fd < 0) {
        return IO_ERROR;
    }
    HttpConnection *opened = malloc(sizeof(*opened));
    if (opened == NULL) {
        close(fd);
        return ALLOCATION_FAILED;
    }
    *opened = (HttpConnection){.fd = fd, .state = AWAITING_REQUEST};
    *connection = opened;
    return COMPLETE;
}

void ak_std_http_close_connection(HttpConnection *connection) {
    if (connection != NULL) {
        close(connection->fd);
        free(connection);
    }
}

uint32_t ak_std_http_receive_request(HttpConnection **connection, HttpHead **head,
                                     ByteBuffer **body, const Allocator *const *allocator,
                                     uint32_t limit) {
    HttpConnection *opened = *connection;
    if (opened == NULL || opened->state != AWAITING_REQUEST) {
        return INVALID_STATE;
    }
    Reader reader = {.fd = opened->fd};
    enum Result result = receive(&reader, 0, 0, head, body, allocator, limit);
    opened->state = SPENT;
    if (result == COMPLETE) {
        opened->head_only = equal((*head)->head.method, LITERAL("HEAD"));
        opened->state = READY_TO_RESPOND;
    }
    return result;
}

uint32_t ak_std_http_respond(HttpConnection **connection, ByteBuffer *const *response) {
    HttpConnection *opened = *connection;
    if (opened == NULL || opened->state != READY_TO_RESPOND) {
        return INVALID_STATE;
    }
    Slice wire = buffer(response);
    enum Result result = validate_wire(wire, 1, opened->head_only, NULL);
    if (result != COMPLETE) {
        return result;
    }
    opened->state = SPENT;
    result = send_all(opened->fd, wire);
    if (result == COMPLETE && shutdown(opened->fd, SHUT_WR) != 0) {
        return IO_ERROR;
    }
    return result;
}
