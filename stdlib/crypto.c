#include <openssl/crypto.h>
#include <openssl/evp.h>
#include <openssl/rand.h>
#include <limits.h>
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
enum Result {
    COMPLETE, OUT_OF_BOUNDS, LIMIT_EXCEEDED, ALLOCATION_FAILED, BACKEND_ERROR,
    AUTHENTICATION_FAILED
};

enum { AEAD_NONCE_SIZE = 12, AEAD_TAG_SIZE = 16, CURVE_KEY_SIZE = 32, ED25519_SIGNATURE_SIZE = 64 };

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

static const EVP_CIPHER *aead_cipher(uint32_t algorithm) {
    switch (algorithm) {
    case 0: return EVP_aes_128_gcm();
    case 1: return EVP_aes_192_gcm();
    case 2: return EVP_aes_256_gcm();
    case 3: return EVP_chacha20_poly1305();
    default: return NULL;
    }
}

static int aead_update(EVP_CIPHER_CTX *context, uint8_t *output,
                       const uint8_t *input, uint32_t count) {
    // EVP takes signed int lengths. These AEAD ciphers emit one byte per payload byte.
    while (count != 0) {
        int chunk = count > INT_MAX / 2 ? INT_MAX / 2 : (int)count;
        int written;
        if (EVP_CipherUpdate(context, output, &written, input, chunk) != 1) {
            return 0;
        }
        if (output != NULL) {
            if (written != chunk) {
                return 0;
            }
            output += written;
        }
        input += chunk;
        count -= (uint32_t)chunk;
    }
    return 1;
}

uint32_t ak_std_crypto_aead(ByteBuffer **destination, const Allocator *const *allocator,
                          ByteBuffer *const *source, uint32_t offset, uint32_t count,
                          ByteBuffer *const *key, uint32_t key_offset,
                          ByteBuffer *const *nonce, uint32_t nonce_offset,
                          ByteBuffer *const *aad, uint32_t aad_offset, uint32_t aad_count,
                          uint32_t algorithm, uint32_t seal) {
    const EVP_CIPHER *cipher = aead_cipher(algorithm);
    if (cipher == NULL) {
        return BACKEND_ERROR;
    }
    const uint8_t *input = read_range(source, offset, count);
    const uint8_t *key_bytes = read_range(key, key_offset, EVP_CIPHER_get_key_length(cipher));
    const uint8_t *nonce_bytes = read_range(nonce, nonce_offset, AEAD_NONCE_SIZE);
    const uint8_t *aad_bytes = read_range(aad, aad_offset, aad_count);
    if (input == NULL || key_bytes == NULL || nonce_bytes == NULL || aad_bytes == NULL) {
        return OUT_OF_BOUNDS;
    }
    if (!seal && count < AEAD_TAG_SIZE) {
        return AUTHENTICATION_FAILED;
    }
    if (seal && count > UINT32_MAX - AEAD_TAG_SIZE) {
        return LIMIT_EXCEEDED;
    }
    uint32_t payload_length = seal ? count : count - AEAD_TAG_SIZE;
    uint32_t output_length = seal ? count + AEAD_TAG_SIZE : payload_length;
    if (output_length > UINT32_MAX - ak_std_byte_len(destination)) {
        return LIMIT_EXCEEDED;
    }

    // Keep unauthenticated plaintext in scratch space and append only after finalization.
    size_t scratch_size = output_length == 0 ? 1 : output_length;
    void (*release)(void *);
    uint8_t *scratch = ak_std_alloc_native(allocator, scratch_size, &release);
    if (scratch == NULL) {
        return ALLOCATION_FAILED;
    }
    uint32_t result = BACKEND_ERROR;
    EVP_CIPHER_CTX *context = EVP_CIPHER_CTX_new();
    if (context == NULL ||
        EVP_CipherInit_ex2(context, cipher, key_bytes, nonce_bytes, (int)seal, NULL) != 1 ||
        (!seal && EVP_CIPHER_CTX_ctrl(context, EVP_CTRL_AEAD_SET_TAG, AEAD_TAG_SIZE,
                                     (void *)(input + payload_length)) != 1) ||
        !aead_update(context, NULL, aad_bytes, aad_count) ||
        !aead_update(context, scratch, input, payload_length)) {
        goto cleanup;
    }
    uint8_t final_bytes[EVP_MAX_BLOCK_LENGTH];
    int final_length;
    if (EVP_CipherFinal_ex(context, final_bytes, &final_length) != 1) {
        result = seal ? BACKEND_ERROR : AUTHENTICATION_FAILED;
        goto cleanup;
    }
    if (final_length == 0 &&
        (!seal || EVP_CIPHER_CTX_ctrl(context, EVP_CTRL_AEAD_GET_TAG, AEAD_TAG_SIZE,
                                     scratch + payload_length) == 1)) {
        result = ak_std_append_raw(destination, allocator, scratch, output_length);
    }

cleanup:
    EVP_CIPHER_CTX_free(context);
    OPENSSL_cleanse(scratch, scratch_size);
    release(scratch);
    return result;
}

static uint32_t append_public_key(ByteBuffer **destination, const Allocator *const *allocator,
                                  ByteBuffer *const *private_key, uint32_t offset,
                                  const char *algorithm) {
    const uint8_t *private_bytes = read_range(private_key, offset, CURVE_KEY_SIZE);
    if (private_bytes == NULL) {
        return OUT_OF_BOUNDS;
    }
    EVP_PKEY *key = EVP_PKEY_new_raw_private_key_ex(NULL, algorithm, NULL,
                                                   private_bytes, CURVE_KEY_SIZE);
    uint8_t public_bytes[CURVE_KEY_SIZE];
    size_t length = sizeof(public_bytes);
    uint32_t result = BACKEND_ERROR;
    if (key != NULL && EVP_PKEY_get_raw_public_key(key, public_bytes, &length) == 1 &&
        length == sizeof(public_bytes)) {
        result = ak_std_append_raw(destination, allocator, public_bytes, length);
    }
    EVP_PKEY_free(key);
    return result;
}

uint32_t ak_std_crypto_ed25519_public_key(ByteBuffer **destination,
                                         const Allocator *const *allocator,
                                         ByteBuffer *const *seed, uint32_t seed_offset) {
    return append_public_key(destination, allocator, seed, seed_offset, "ED25519");
}

uint32_t ak_std_crypto_ed25519_sign(ByteBuffer **destination, const Allocator *const *allocator,
                                   ByteBuffer *const *source, uint32_t offset, uint32_t count,
                                   ByteBuffer *const *seed, uint32_t seed_offset) {
    const uint8_t *input = read_range(source, offset, count);
    const uint8_t *seed_bytes = read_range(seed, seed_offset, CURVE_KEY_SIZE);
    if (input == NULL || seed_bytes == NULL) {
        return OUT_OF_BOUNDS;
    }
    EVP_PKEY *key = EVP_PKEY_new_raw_private_key_ex(NULL, "ED25519", NULL,
                                                   seed_bytes, CURVE_KEY_SIZE);
    EVP_MD_CTX *context = EVP_MD_CTX_new();
    uint8_t signature[ED25519_SIGNATURE_SIZE];
    size_t length = sizeof(signature);
    uint32_t result = BACKEND_ERROR;
    if (key != NULL && context != NULL &&
        EVP_DigestSignInit(context, NULL, NULL, NULL, key) == 1 &&
        EVP_DigestSign(context, signature, &length, input, count) == 1 &&
        length == sizeof(signature)) {
        result = ak_std_append_raw(destination, allocator, signature, length);
    }
    EVP_MD_CTX_free(context);
    EVP_PKEY_free(key);
    return result;
}

uint32_t ak_std_crypto_ed25519_verify(ByteBuffer *const *source, uint32_t offset, uint32_t count,
                                     ByteBuffer *const *public_key, uint32_t key_offset,
                                     ByteBuffer *const *signature, uint32_t signature_offset) {
    const uint8_t *input = read_range(source, offset, count);
    const uint8_t *public_bytes = read_range(public_key, key_offset, CURVE_KEY_SIZE);
    const uint8_t *signature_bytes = read_range(signature, signature_offset, ED25519_SIGNATURE_SIZE);
    if (input == NULL || public_bytes == NULL || signature_bytes == NULL) {
        return OUT_OF_BOUNDS;
    }
    EVP_PKEY *key = EVP_PKEY_new_raw_public_key_ex(NULL, "ED25519", NULL,
                                                  public_bytes, CURVE_KEY_SIZE);
    EVP_MD_CTX *context = EVP_MD_CTX_new();
    uint32_t result = BACKEND_ERROR;
    if (key != NULL && context != NULL &&
        EVP_DigestVerifyInit(context, NULL, NULL, NULL, key) == 1) {
        int verified = EVP_DigestVerify(context, signature_bytes, ED25519_SIGNATURE_SIZE,
                                        input, count);
        if (verified == 1) {
            result = COMPLETE;
        } else if (verified == 0) {
            result = AUTHENTICATION_FAILED;
        }
    }
    EVP_MD_CTX_free(context);
    EVP_PKEY_free(key);
    return result;
}

uint32_t ak_std_crypto_x25519_public_key(ByteBuffer **destination,
                                        const Allocator *const *allocator,
                                        ByteBuffer *const *private_key, uint32_t key_offset) {
    return append_public_key(destination, allocator, private_key, key_offset, "X25519");
}

uint32_t ak_std_crypto_x25519_derive(ByteBuffer **destination, const Allocator *const *allocator,
                                    ByteBuffer *const *private_key, uint32_t key_offset,
                                    ByteBuffer *const *peer_public_key, uint32_t peer_offset) {
    const uint8_t *private_bytes = read_range(private_key, key_offset, CURVE_KEY_SIZE);
    const uint8_t *peer_bytes = read_range(peer_public_key, peer_offset, CURVE_KEY_SIZE);
    if (private_bytes == NULL || peer_bytes == NULL) {
        return OUT_OF_BOUNDS;
    }
    EVP_PKEY *key = EVP_PKEY_new_raw_private_key_ex(NULL, "X25519", NULL,
                                                   private_bytes, CURVE_KEY_SIZE);
    EVP_PKEY *peer = EVP_PKEY_new_raw_public_key_ex(NULL, "X25519", NULL,
                                                   peer_bytes, CURVE_KEY_SIZE);
    EVP_PKEY_CTX *context = key == NULL ? NULL : EVP_PKEY_CTX_new_from_pkey(NULL, key, NULL);
    uint8_t secret[CURVE_KEY_SIZE];
    size_t length = sizeof(secret);
    uint32_t result = BACKEND_ERROR;
    if (context != NULL && peer != NULL &&
        EVP_PKEY_derive_init(context) == 1 && EVP_PKEY_derive_set_peer(context, peer) == 1 &&
        EVP_PKEY_derive(context, secret, &length) == 1 && length == sizeof(secret)) {
        result = ak_std_append_raw(destination, allocator, secret, length);
    }
    OPENSSL_cleanse(secret, sizeof(secret));
    EVP_PKEY_CTX_free(context);
    EVP_PKEY_free(peer);
    EVP_PKEY_free(key);
    return result;
}
