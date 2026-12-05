#ifndef AK_STD_HTTP_H
#define AK_STD_HTTP_H

#include "net.h"

typedef struct HttpHead HttpHead;

enum Result {
    COMPLETE, INVALID_MESSAGE, TRUNCATED, HEAD_TOO_LARGE, BODY_TOO_LARGE,
    UNSUPPORTED, ALLOCATION_FAILED, NOT_FOUND, INVALID_STATE, IO_ERROR,
    RESOLUTION_FAILED
};

enum { HEAD_LIMIT = 16384 };

uint32_t ak_std_byte_len(ByteBuffer *const *slot);
const uint8_t *ak_std_byte_data(ByteBuffer *const *slot);
uint32_t ak_std_append_raw(ByteBuffer **slot, const Allocator *const *allocator,
                           const uint8_t *bytes, size_t count);

enum Result ak_http_validate_client_request(const StaticStr *url, const StaticStr *method,
                                            const StaticStr *headers);
enum Result ak_http_save_client_head(HttpHead **output, const uint8_t *bytes, size_t length,
                                    uint32_t version, uint32_t status);
void ak_std_http_release_head(HttpHead *head);

#endif
