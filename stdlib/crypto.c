#include <openssl/crypto.h>
#include <openssl/evp.h>
#include <openssl/rand.h>
#include <stdint.h>

typedef struct ByteBuffer ByteBuffer;
typedef struct Allocator Allocator;

uint32_t ak_std_byte_len(ByteBuffer *const *slot);
const uint8_t *ak_std_byte_data(ByteBuffer *const *slot);
uint32_t ak_std_append_raw(ByteBuffer **slot, const Allocator *const *allocator,
                           const uint8_t *bytes, size_t count);
void *ak_std_alloc_native(const Allocator *const *allocator, size_t size,
                          void (**release)(void *));

// The append helper returns the same codes for success, overflow and allocation failure.
enum Result { COMPLETE, OUT_OF_BOUNDS, LIMIT_EXCEEDED, ALLOCATION_FAILED, BACKEND_ERROR };

static const uint8_t *read_range(ByteBuffer *const *slot, uint32_t offset, uint32_t count) {
    static const uint8_t empty = 0;
    uint32_t length = ak_std_byte_len(slot);
    if (offset > length || count > length - offset) {
        return NULL;
    }
    return count == 0 ? &empty : ak_std_byte_data(slot) + offset;
}

static uint32_t append_digest(ByteBuffer **destination, const Allocator *const *allocator,
                              ByteBuffer *const *source, uint32_t offset, uint32_t count,
                              const char *algorithm) {
    const uint8_t *input = read_range(source, offset, count);
    if (input == NULL) {
        return OUT_OF_BOUNDS;
    }
    uint8_t digest[EVP_MAX_MD_SIZE];
    size_t length;
    if (EVP_Q_digest(NULL, algorithm, NULL, input, count, digest, &length) != 1) {
        return BACKEND_ERROR;
    }
    return ak_std_append_raw(destination, allocator, digest, length);
}

uint32_t ak_std_crypto_sha256(ByteBuffer **destination, const Allocator *const *allocator,
                              ByteBuffer *const *source, uint32_t offset, uint32_t count) {
    return append_digest(destination, allocator, source, offset, count, "SHA256");
}

uint32_t ak_std_crypto_sha512(ByteBuffer **destination, const Allocator *const *allocator,
                              ByteBuffer *const *source, uint32_t offset, uint32_t count) {
    return append_digest(destination, allocator, source, offset, count, "SHA512");
}

uint32_t ak_std_crypto_hmac_sha256(ByteBuffer **destination, const Allocator *const *allocator,
                                   ByteBuffer *const *source, uint32_t offset, uint32_t count,
                                   ByteBuffer *const *key, uint32_t key_offset, uint32_t key_count) {
    const uint8_t *input = read_range(source, offset, count);
    const uint8_t *key_bytes = read_range(key, key_offset, key_count);
    if (input == NULL || key_bytes == NULL) {
        return OUT_OF_BOUNDS;
    }
    uint8_t mac[32];
    size_t length;
    if (EVP_Q_mac(NULL, "HMAC", NULL, "SHA256", NULL, key_bytes, key_count,
                  input, count, mac, sizeof(mac), &length) == NULL) {
        return BACKEND_ERROR;
    }
    return ak_std_append_raw(destination, allocator, mac, length);
}

uint32_t ak_std_crypto_append_random(ByteBuffer **destination, const Allocator *const *allocator,
                                     uint32_t count) {
    if (count == 0) {
        return COMPLETE;
    }
    if (count > UINT32_MAX - ak_std_byte_len(destination)) {
        return LIMIT_EXCEEDED;
    }
    void (*release)(void *);
    uint8_t *bytes = ak_std_alloc_native(allocator, count, &release);
    if (bytes == NULL) {
        return ALLOCATION_FAILED;
    }
    uint32_t result = BACKEND_ERROR;
    if (RAND_bytes_ex(NULL, bytes, count, 0) == 1) {
        result = ak_std_append_raw(destination, allocator, bytes, count);
    }
    OPENSSL_cleanse(bytes, count);
    release(bytes);
    return result;
}

uint32_t ak_std_crypto_timing_safe_equal(ByteBuffer *const *left, uint32_t left_offset,
                                         ByteBuffer *const *right, uint32_t right_offset,
                                         uint32_t count) {
    const uint8_t *a = read_range(left, left_offset, count);
    const uint8_t *b = read_range(right, right_offset, count);
    if (a == NULL || b == NULL) {
        return 2;
    }
    return CRYPTO_memcmp(a, b, count) != 0;
}
