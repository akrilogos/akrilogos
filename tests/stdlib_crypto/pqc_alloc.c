#include "runtime.c"
#include "crypto.c"

#include <assert.h>

static int allocations_before_failure = -1;

static void *resize(void *memory, size_t count) {
    if (allocations_before_failure == 0) {
        return NULL;
    }
    if (allocations_before_failure > 0) {
        --allocations_before_failure;
    }
    return realloc(memory, count);
}

static ByteBuffer *filled_buffer(const Allocator *const *allocator) {
    ByteBuffer *buffer = NULL;
    assert(ak_std_reserve_bytes(&buffer, allocator, 1) == 0);
    memset(buffer->bytes, 42, buffer->capacity);
    buffer->length = buffer->capacity;
    return buffer;
}

static void assert_original(ByteBuffer *buffer, uint32_t length) {
    assert(buffer->length == length);
    for (uint32_t i = 0; i < length; ++i) {
        assert(buffer->bytes[i] == 42);
    }
}

int main(void) {
    const Allocator *allocator = &(Allocator){resize, free};
    ByteBuffer *public_key = filled_buffer(&allocator);
    ByteBuffer *seed = filled_buffer(&allocator);
    uint32_t prefix = seed->length;

    allocations_before_failure = 1;
    uint32_t status = ak_std_crypto_ml_kem_keygen(&public_key, &seed, &allocator, 1);
    assert_original(public_key, prefix);
    assert_original(seed, prefix);
    if (status == UNSUPPORTED) {
        ak_std_release_byte_buffer(seed);
        ak_std_release_byte_buffer(public_key);
        return 77;
    }
    assert(status == ALLOCATION_FAILED && allocations_before_failure == 0);

    allocations_before_failure = -1;
    assert(ak_std_crypto_ml_kem_keygen(&public_key, &seed, &allocator, 1) == COMPLETE);
    assert(public_key->length == prefix + 1184 && seed->length == prefix + 64);

    ByteBuffer *ciphertext = filled_buffer(&allocator);
    ByteBuffer *secret = filled_buffer(&allocator);
    allocations_before_failure = 1;
    assert(ak_std_crypto_ml_kem_encapsulate(&ciphertext, &secret, &allocator, &public_key,
                                            prefix, 1) == ALLOCATION_FAILED);
    assert(allocations_before_failure == 0);
    assert_original(ciphertext, prefix);
    assert_original(secret, prefix);

    allocations_before_failure = -1;
    assert(ak_std_crypto_ml_kem_encapsulate(&ciphertext, &secret, &allocator, &public_key,
                                            prefix, 1) == COMPLETE);
    assert(ciphertext->length == prefix + 1088 && secret->length == prefix + 32);
    ak_std_release_byte_buffer(secret);
    ak_std_release_byte_buffer(ciphertext);
    ak_std_release_byte_buffer(seed);
    ak_std_release_byte_buffer(public_key);
}
