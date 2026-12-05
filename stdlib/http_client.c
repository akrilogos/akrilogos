#include "http.h"

#include <curl/curl.h>
#include <pthread.h>
#include <stdlib.h>
#include <string.h>

#if LIBCURL_VERSION_NUM < 0x075800
#error "The multiplexed HTTP client requires libcurl 7.88.0 or newer headers"
#endif

typedef struct Request {
    struct Request *next;
    CURL *easy;
    struct curl_slist *headers;
    HttpHead *response;
    uint32_t id;
    enum Result result;
    uint8_t head[HEAD_LIMIT];
    size_t head_length;
    int head_complete;
    uint8_t *body;
    size_t body_length;
    size_t body_capacity;
    size_t limit;
} Request;

typedef struct {
    CURLM *multi;
    Request *requests;
    char *ca_file;
    long protocol;
    long timeout_ms;
    uint32_t version;
    uint32_t next_id;
} HttpClient;

static pthread_once_t curl_once = PTHREAD_ONCE_INIT;
static CURLcode curl_init_result;

static void init_curl(void) {
    curl_init_result = curl_global_init(CURL_GLOBAL_DEFAULT);
}

static enum Result easy_result(CURLcode code) {
    switch (code) {
        case CURLE_OK: return COMPLETE;
        case CURLE_URL_MALFORMAT: return INVALID_MESSAGE;
        case CURLE_PARTIAL_FILE: return TRUNCATED;
        case CURLE_NOT_BUILT_IN:
        case CURLE_UNSUPPORTED_PROTOCOL: return UNSUPPORTED;
        case CURLE_OUT_OF_MEMORY: return ALLOCATION_FAILED;
        case CURLE_COULDNT_RESOLVE_HOST:
        case CURLE_COULDNT_RESOLVE_PROXY: return RESOLUTION_FAILED;
        default: return IO_ERROR;
    }
}

static enum Result multi_result(CURLMcode code) {
    return code == CURLM_OUT_OF_MEMORY ? ALLOCATION_FAILED : IO_ERROR;
}

static char *copy_text(const StaticStr *text) {
    char *copy = malloc(text->length + 1);
    if (copy != NULL) {
        memcpy(copy, text->bytes, text->length);
        copy[text->length] = '\0';
    }
    return copy;
}

HttpClient *ak_std_http_client_empty(void) {
    return NULL;
}

uint32_t ak_std_http_client_open(HttpClient **slot, uint32_t version, const StaticStr *ca_file,
                                 uint32_t timeout_ms) {
    if (*slot != NULL) {
        return INVALID_STATE;
    }
    if (timeout_ms == 0 || memchr(ca_file->bytes, 0, ca_file->length) != NULL) {
        return INVALID_MESSAGE;
    }
    if (version != 20 && version != 30) {
        return UNSUPPORTED;
    }
    if (pthread_once(&curl_once, init_curl) != 0) {
        return IO_ERROR;
    }
    if (curl_init_result != CURLE_OK) {
        return easy_result(curl_init_result);
    }
    const curl_version_info_data *features = curl_version_info(CURLVERSION_NOW);
    // With CURLOPT_NOSIGNAL, synchronous DNS can exceed the transfer timeout.
    if (!(features->features & CURL_VERSION_ASYNCHDNS)) {
        return UNSUPPORTED;
    }
    // Older libcurl releases may also offer HTTP/1.1 when connecting via TLS.
    if ((version == 20 && (!(features->features & CURL_VERSION_HTTP2) ||
                           features->version_num < 0x080a00)) ||
        (version == 30 && (!(features->features & CURL_VERSION_HTTP3) ||
                           features->version_num < 0x075800))) {
        return UNSUPPORTED;
    }

    HttpClient *client = calloc(1, sizeof(*client));
    if (client == NULL) {
        return ALLOCATION_FAILED;
    }
    client->multi = curl_multi_init();
    if (ca_file->length != 0) {
        client->ca_file = copy_text(ca_file);
    }
    enum Result result = ALLOCATION_FAILED;
    if (client->multi != NULL && (ca_file->length == 0 || client->ca_file != NULL)) {
        CURLMcode code = curl_multi_setopt(client->multi, CURLMOPT_PIPELINING, CURLPIPE_MULTIPLEX);
        if (code == CURLM_OK) {
            code = curl_multi_setopt(client->multi, CURLMOPT_MAX_HOST_CONNECTIONS, 1L);
        }
        if (code == CURLM_OK) {
            client->protocol = version == 20 ? CURL_HTTP_VERSION_2_PRIOR_KNOWLEDGE :
                                               CURL_HTTP_VERSION_3ONLY;
            client->version = version;
            client->timeout_ms = timeout_ms;
            client->next_id = 1;
            *slot = client;
            return COMPLETE;
        }
        result = multi_result(code);
    }
    if (client->multi != NULL) {
        curl_multi_cleanup(client->multi);
    }
    free(client->ca_file);
    free(client);
    return result;
}

static void release_request(Request *request) {
    if (request->easy != NULL) {
        curl_easy_cleanup(request->easy);
    }
    curl_slist_free_all(request->headers);
    ak_std_http_release_head(request->response);
    free(request->body);
    free(request);
}

void ak_std_http_client_close(HttpClient *client) {
    if (client == NULL) {
        return;
    }
    while (client->requests != NULL) {
        Request *request = client->requests;
        client->requests = request->next;
        if (request->easy != NULL) {
            curl_multi_remove_handle(client->multi, request->easy);
        }
        release_request(request);
    }
    curl_multi_cleanup(client->multi);
    free(client->ca_file);
    free(client);
}

static size_t receive_header(char *bytes, size_t size, size_t count, void *context) {
    Request *request = context;
    size_t length = size * count;
    if (length >= 5 && !memcmp(bytes, "HTTP/", 5)) {
        request->head_complete = 0;
        request->head_length = 0;
    }
    if (request->head_complete) {
        return length; // Trailers arrive after the final header block.
    }
    if (length > HEAD_LIMIT - request->head_length) {
        request->result = HEAD_TOO_LARGE;
        return 0;
    }
    memcpy(request->head + request->head_length, bytes, length);
    request->head_length += length;
    request->head_complete = length == 2 && bytes[0] == '\r' && bytes[1] == '\n';
    return length;
}

static size_t receive_body(char *bytes, size_t size, size_t count, void *context) {
    Request *request = context;
    size_t length = size * count;
    if (length == 0) {
        return 0;
    }
    if (length > request->limit - request->body_length) {
        request->result = BODY_TOO_LARGE;
        return 0;
    }
    size_t needed = request->body_length + length;
    if (needed > request->body_capacity) {
        size_t capacity = request->body_capacity * 2;
        if (capacity < needed) {
            capacity = needed;
        }
        if (capacity > request->limit) {
            capacity = request->limit;
        }
        uint8_t *body = realloc(request->body, capacity);
        if (body == NULL) {
            request->result = ALLOCATION_FAILED;
            return 0;
        }
        request->body = body;
        request->body_capacity = capacity;
    }
    memcpy(request->body + request->body_length, bytes, length);
    request->body_length = needed;
    return length;
}

static int add_header(Request *request, const char *line) {
    struct curl_slist *headers = curl_slist_append(request->headers, line);
    if (headers == NULL) {
        return 0;
    }
    request->headers = headers;
    return 1;
}

static int copy_headers(Request *request, const StaticStr *headers) {
    const uint8_t *end = headers->bytes + headers->length;
    for (const uint8_t *start = headers->bytes; start < end;) {
        const uint8_t *newline = memchr(start, '\n', (size_t)(end - start));
        size_t length = (size_t)(newline - start) - 1;
        char line[HEAD_LIMIT + 1];
        memcpy(line, start, length);
        line[length] = '\0';
        char *colon = strchr(line, ':');
        if (colon[1 + strspn(colon + 1, " \t")] == '\0') {
            colon[0] = ';'; // libcurl's syntax for sending an empty field value.
            colon[1] = '\0';
        }
        if (!add_header(request, line)) {
            return 0;
        }
        start = newline + 1;
    }
    return add_header(request, "Expect:");
}

static enum Result configure_request(HttpClient *client, Request *request,
                                     const char *url, const char *method,
                                     ByteBuffer *const *body) {
    CURL *easy = request->easy;
    CURLcode code;
#define SETOPT(option, value) \
    do { \
        code = curl_easy_setopt(easy, option, value); \
        if (code != CURLE_OK) { \
            return easy_result(code); \
        } \
    } while (0)
    SETOPT(CURLOPT_PRIVATE, request);
    SETOPT(CURLOPT_PROTOCOLS_STR, "https");
    SETOPT(CURLOPT_URL, url);
    SETOPT(CURLOPT_DISALLOW_USERNAME_IN_URL, 1L);
    SETOPT(CURLOPT_PATH_AS_IS, 1L);
    SETOPT(CURLOPT_HTTP_VERSION, client->protocol);
    SETOPT(CURLOPT_PIPEWAIT, 1L);
    SETOPT(CURLOPT_NOSIGNAL, 1L);
    SETOPT(CURLOPT_TIMEOUT_MS, client->timeout_ms);
    SETOPT(CURLOPT_SUPPRESS_CONNECT_HEADERS, 1L);
    if (client->ca_file != NULL) {
        SETOPT(CURLOPT_CAINFO, client->ca_file);
    }
    SETOPT(CURLOPT_HTTPHEADER, request->headers);
    SETOPT(CURLOPT_HTTP_CONTENT_DECODING, 0L);
    SETOPT(CURLOPT_HEADERFUNCTION, receive_header);
    SETOPT(CURLOPT_HEADERDATA, request);
    SETOPT(CURLOPT_WRITEFUNCTION, receive_body);
    SETOPT(CURLOPT_WRITEDATA, request);

    uint32_t length = ak_std_byte_len(body);
    if (!strcmp(method, "HEAD")) {
        if (length != 0) {
            return INVALID_MESSAGE;
        }
        SETOPT(CURLOPT_NOBODY, 1L);
    } else if (length != 0 || !strcmp(method, "POST")) {
        const char *bytes = length != 0 ? (const char *)ak_std_byte_data(body) : "";
        SETOPT(CURLOPT_POSTFIELDSIZE_LARGE, (curl_off_t)length);
        SETOPT(CURLOPT_COPYPOSTFIELDS, bytes);
    }
    SETOPT(CURLOPT_CUSTOMREQUEST, method);
#undef SETOPT
    return COMPLETE;
}

uint32_t ak_std_http_client_queue(HttpClient **slot, const StaticStr *url, const StaticStr *method,
                                  const StaticStr *headers, ByteBuffer *const *body,
                                  uint32_t limit, uint32_t *id) {
    HttpClient *client = *slot;
    if (client == NULL || client->next_id == 0) {
        return INVALID_STATE;
    }
    enum Result result = ak_http_validate_client_request(url, method, headers);
    if (result != COMPLETE) {
        return result;
    }
    Request *request = calloc(1, sizeof(*request));
    if (request == NULL) {
        return ALLOCATION_FAILED;
    }
    request->limit = limit;
    request->easy = curl_easy_init();
    char *url_text = copy_text(url);
    char *method_text = copy_text(method);
    result = ALLOCATION_FAILED;
    if (request->easy != NULL && url_text != NULL && method_text != NULL &&
        copy_headers(request, headers)) {
        result = configure_request(client, request, url_text, method_text, body);
    }
    free(method_text);
    free(url_text);
    if (result == COMPLETE) {
        CURLMcode code = curl_multi_add_handle(client->multi, request->easy);
        if (code != CURLM_OK) {
            result = multi_result(code);
        }
    }
    if (result != COMPLETE) {
        release_request(request);
        return result;
    }
    request->id = client->next_id++;
    request->next = client->requests;
    client->requests = request;
    *id = request->id;
    return COMPLETE;
}

static void finish_request(HttpClient *client, Request *request, CURLcode code) {
    if (request->result == COMPLETE) {
        request->result = easy_result(code);
    }
    if (request->result == COMPLETE) {
        long protocol = 0, status = 0;
        curl_easy_getinfo(request->easy, CURLINFO_HTTP_VERSION, &protocol);
        curl_easy_getinfo(request->easy, CURLINFO_RESPONSE_CODE, &status);
        long expected = client->version == 20 ? CURL_HTTP_VERSION_2_0 : CURL_HTTP_VERSION_3;
        if (protocol != expected) {
            request->result = UNSUPPORTED;
        } else if (!request->head_complete) {
            request->result = TRUNCATED;
        } else {
            HttpHead *head = NULL;
            request->result = ak_http_save_client_head(&head, request->head, request->head_length,
                                                       client->version, (uint32_t)status);
            // Keep the validated response until the caller provides its output buffers.
            request->response = head;
        }
    }
    curl_multi_remove_handle(client->multi, request->easy);
    curl_easy_cleanup(request->easy);
    request->easy = NULL;
    curl_slist_free_all(request->headers);
    request->headers = NULL;
    if (request->result != COMPLETE) {
        free(request->body);
        request->body = NULL;
    }
}

uint32_t ak_std_http_client_perform(HttpClient **slot) {
    HttpClient *client = *slot;
    if (client == NULL) {
        return INVALID_STATE;
    }
    int running, messages;
    CURLMcode code;
    do {
        code = curl_multi_perform(client->multi, &running);
        CURLMsg *message;
        while ((message = curl_multi_info_read(client->multi, &messages)) != NULL) {
            if (message->msg == CURLMSG_DONE) {
                char *context = NULL;
                curl_easy_getinfo(message->easy_handle, CURLINFO_PRIVATE, &context);
                finish_request(client, (Request *)context, message->data.result);
            }
        }
        if (code != CURLM_OK || running == 0) {
            break;
        }
        code = curl_multi_poll(client->multi, NULL, 0, 1000, NULL);
    } while (code == CURLM_OK);

    if (code != CURLM_OK) {
        enum Result result = multi_result(code);
        for (Request *request = client->requests; request != NULL; request = request->next) {
            if (request->easy != NULL) {
                request->result = result;
                finish_request(client, request, CURLE_ABORTED_BY_CALLBACK);
            }
        }
        return result;
    }
    return COMPLETE;
}

uint32_t ak_std_http_client_take(HttpClient **slot, uint32_t id, HttpHead **head, ByteBuffer **body,
                                 const Allocator *const *allocator) {
    HttpClient *client = *slot;
    if (client == NULL) {
        return INVALID_STATE;
    }
    Request **entry = &client->requests;
    while (*entry != NULL && (*entry)->id != id) {
        entry = &(*entry)->next;
    }
    Request *request = *entry;
    if (request == NULL) {
        return NOT_FOUND;
    }
    if (request->easy != NULL) {
        return INVALID_STATE;
    }
    enum Result result = request->result;
    if (result == COMPLETE) {
        uint32_t copied = ak_std_append_raw(body, allocator, request->body, request->body_length);
        if (copied != 0) {
            return copied == 2 ? BODY_TOO_LARGE : ALLOCATION_FAILED;
        }
        ak_std_http_release_head(*head);
        *head = request->response;
        request->response = NULL;
    }
    *entry = request->next;
    release_request(request);
    return result;
}
