#include <openssl/crypto.h>
#include <openssl/core_names.h>
#include <openssl/evp.h>
#include <openssl/params.h>
#include <openssl/rand.h>
#include <limits.h>
#include <stdint.h>
#include <string.h>

typedef struct ByteBuffer ByteBuffer;
typedef struct Allocator Allocator;

uint32_t ak_std_byte_len(ByteBuffer *const *slot);
const uint8_t *ak_std_byte_data(ByteBuffer *const *slot);
uint32_t ak_std_append_raw(ByteBuffer **slot, const Allocator *const *allocator,
                           const uint8_t *bytes, size_t count);
uint8_t *ak_std_reserve_byte_tail(ByteBuffer **slot, const Allocator *const *allocator,
                                 uint32_t count);
void ak_std_commit_byte_tail(ByteBuffer **slot, uint32_t count);
void *ak_std_alloc_native(const Allocator *const *allocator, size_t size,
                          void (**release)(void *));

// The append helper returns the same codes for success, overflow and allocation failure.
enum Result {
    COMPLETE, OUT_OF_BOUNDS, LIMIT_EXCEEDED, ALLOCATION_FAILED, BACKEND_ERROR,
    AUTHENTICATION_FAILED, UNSUPPORTED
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

enum {
    ML_KEM_SEED_SIZE = 64,
    ML_DSA_SEED_SIZE = 32,
    ML_KEM_SECRET_SIZE = 32,
    ML_KEM_MAX_CIPHERTEXT_SIZE = 1568,
    ML_DSA_MAX_PUBLIC_KEY_SIZE = 2592,
    ML_DSA_MAX_SIGNATURE_SIZE = 4627
};

typedef struct {
    const char *name;
    uint32_t seed_size;
    uint32_t public_key_size;
    uint32_t output_size;
} PqcAlgorithm;

static const PqcAlgorithm ml_kem[] = {
    {"ML-KEM-512", ML_KEM_SEED_SIZE, 800, 768},
    {"ML-KEM-768", ML_KEM_SEED_SIZE, 1184, 1088},
    {"ML-KEM-1024", ML_KEM_SEED_SIZE, 1568, ML_KEM_MAX_CIPHERTEXT_SIZE}
};

static const PqcAlgorithm ml_dsa[] = {
    {"ML-DSA-44", ML_DSA_SEED_SIZE, 1312, 2420},
    {"ML-DSA-65", ML_DSA_SEED_SIZE, 1952, 3309},
    {"ML-DSA-87", ML_DSA_SEED_SIZE, ML_DSA_MAX_PUBLIC_KEY_SIZE, ML_DSA_MAX_SIGNATURE_SIZE}
};

static enum Result pqc_import(const PqcAlgorithm *algorithm, int selection, const char *name,
                              const uint8_t *bytes, uint32_t length, EVP_PKEY **key) {
    EVP_PKEY_CTX *context = EVP_PKEY_CTX_new_from_name(NULL, algorithm->name, NULL);
    if (context == NULL) {
        return UNSUPPORTED;
    }
    OSSL_PARAM params[] = {
        OSSL_PARAM_construct_octet_string(name, (void *)bytes, length),
        OSSL_PARAM_construct_end()
    };
    int imported = EVP_PKEY_fromdata_init(context) == 1 &&
                   EVP_PKEY_fromdata(context, key, selection, params) == 1;
    EVP_PKEY_CTX_free(context);
    return imported ? COMPLETE : BACKEND_ERROR;
}

static enum Result pqc_import_seed(const PqcAlgorithm *algorithm, const uint8_t *seed,
                                   EVP_PKEY **key) {
    // The provider parameter is available with OpenSSL 3.5 even when using older headers.
    return pqc_import(algorithm, EVP_PKEY_KEYPAIR, "seed", seed, algorithm->seed_size, key);
}

static enum Result pqc_derive_public(const PqcAlgorithm *algorithm, const uint8_t *seed,
                                     uint8_t *public_key) {
    EVP_PKEY *key = NULL;
    enum Result result = pqc_import_seed(algorithm, seed, &key);
    if (result == COMPLETE) {
        size_t length;
        if (EVP_PKEY_get_octet_string_param(key, OSSL_PKEY_PARAM_PUB_KEY, public_key,
                                            algorithm->public_key_size, &length) != 1 ||
            length != algorithm->public_key_size) {
            result = BACKEND_ERROR;
        }
    }
    EVP_PKEY_free(key);
    return result;
}

static enum Result append_pair(const Allocator *const *allocator,
                               ByteBuffer **first, const uint8_t *first_bytes, uint32_t first_count,
                               ByteBuffer **second, const uint8_t *second_bytes, uint32_t second_count) {
    if (first_count > UINT32_MAX - ak_std_byte_len(first) ||
        second_count > UINT32_MAX - ak_std_byte_len(second)) {
        return LIMIT_EXCEEDED;
    }
    // Reserve both tails before copying or publishing either output.
    uint8_t *first_tail = ak_std_reserve_byte_tail(first, allocator, first_count);
    if (first_tail == NULL) {
        return ALLOCATION_FAILED;
    }
    uint8_t *second_tail = ak_std_reserve_byte_tail(second, allocator, second_count);
    if (second_tail == NULL) {
        return ALLOCATION_FAILED;
    }
    memcpy(first_tail, first_bytes, first_count);
    memcpy(second_tail, second_bytes, second_count);
    ak_std_commit_byte_tail(first, first_count);
    ak_std_commit_byte_tail(second, second_count);
    return COMPLETE;
}

static enum Result pqc_keygen(ByteBuffer **public_key, ByteBuffer **seed,
                              const Allocator *const *allocator, const PqcAlgorithm *algorithm) {
    // Check availability before requesting entropy, which can also be unavailable.
    EVP_KEYMGMT *keymgmt = EVP_KEYMGMT_fetch(NULL, algorithm->name, NULL);
    if (keymgmt == NULL) {
        return UNSUPPORTED;
    }
    EVP_KEYMGMT_free(keymgmt);

    uint8_t seed_bytes[ML_KEM_SEED_SIZE];
    uint8_t public_bytes[ML_DSA_MAX_PUBLIC_KEY_SIZE];
    enum Result result = BACKEND_ERROR;
    if (RAND_priv_bytes_ex(NULL, seed_bytes, algorithm->seed_size, 0) == 1) {
        result = pqc_derive_public(algorithm, seed_bytes, public_bytes);
        if (result == COMPLETE) {
            result = append_pair(allocator, public_key, public_bytes, algorithm->public_key_size,
                                 seed, seed_bytes, algorithm->seed_size);
        }
    }
    OPENSSL_cleanse(seed_bytes, sizeof(seed_bytes));
    return result;
}

static enum Result pqc_public_key(ByteBuffer **destination, const Allocator *const *allocator,
                                  ByteBuffer *const *seed, uint32_t seed_offset,
                                  const PqcAlgorithm *algorithm) {
    const uint8_t *seed_bytes = read_range(seed, seed_offset, algorithm->seed_size);
    if (seed_bytes == NULL) {
        return OUT_OF_BOUNDS;
    }
    uint8_t public_bytes[ML_DSA_MAX_PUBLIC_KEY_SIZE];
    enum Result result = pqc_derive_public(algorithm, seed_bytes, public_bytes);
    if (result == COMPLETE) {
        result = ak_std_append_raw(destination, allocator, public_bytes, algorithm->public_key_size);
    }
    return result;
}

uint32_t ak_std_crypto_ml_kem_keygen(ByteBuffer **public_key, ByteBuffer **seed,
                                    const Allocator *const *allocator, uint32_t algorithm) {
    return pqc_keygen(public_key, seed, allocator, &ml_kem[algorithm]);
}

uint32_t ak_std_crypto_ml_kem_public_key(ByteBuffer **destination, const Allocator *const *allocator,
                                        ByteBuffer *const *seed, uint32_t seed_offset,
                                        uint32_t algorithm) {
    return pqc_public_key(destination, allocator, seed, seed_offset, &ml_kem[algorithm]);
}

uint32_t ak_std_crypto_ml_kem_encapsulate(ByteBuffer **ciphertext, ByteBuffer **secret,
                                          const Allocator *const *allocator,
                                          ByteBuffer *const *public_key, uint32_t key_offset,
                                          uint32_t index) {
    const PqcAlgorithm *algorithm = &ml_kem[index];
    const uint8_t *public_bytes = read_range(public_key, key_offset, algorithm->public_key_size);
    if (public_bytes == NULL) {
        return OUT_OF_BOUNDS;
    }
    EVP_PKEY *key = NULL;
    enum Result result = pqc_import(algorithm, EVP_PKEY_PUBLIC_KEY, OSSL_PKEY_PARAM_PUB_KEY,
                                    public_bytes, algorithm->public_key_size, &key);
    if (result != COMPLETE) {
        return result;
    }
    EVP_PKEY_CTX *context = EVP_PKEY_CTX_new_from_pkey(NULL, key, NULL);
    uint8_t ciphertext_bytes[ML_KEM_MAX_CIPHERTEXT_SIZE];
    uint8_t secret_bytes[ML_KEM_SECRET_SIZE];
    size_t ciphertext_length = algorithm->output_size;
    size_t secret_length = sizeof(secret_bytes);
    result = BACKEND_ERROR;
    if (context != NULL && EVP_PKEY_encapsulate_init(context, NULL) == 1 &&
        EVP_PKEY_encapsulate(context, ciphertext_bytes, &ciphertext_length,
                             secret_bytes, &secret_length) == 1 &&
        ciphertext_length == algorithm->output_size && secret_length == sizeof(secret_bytes)) {
        result = append_pair(allocator, ciphertext, ciphertext_bytes, algorithm->output_size,
                             secret, secret_bytes, sizeof(secret_bytes));
    }
    OPENSSL_cleanse(secret_bytes, sizeof(secret_bytes));
    EVP_PKEY_CTX_free(context);
    EVP_PKEY_free(key);
    return result;
}

uint32_t ak_std_crypto_ml_kem_decapsulate(ByteBuffer **destination, const Allocator *const *allocator,
                                          ByteBuffer *const *ciphertext, uint32_t ciphertext_offset,
                                          ByteBuffer *const *seed, uint32_t seed_offset,
                                          uint32_t index) {
    const PqcAlgorithm *algorithm = &ml_kem[index];
    const uint8_t *ciphertext_bytes = read_range(ciphertext, ciphertext_offset, algorithm->output_size);
    const uint8_t *seed_bytes = read_range(seed, seed_offset, algorithm->seed_size);
    if (ciphertext_bytes == NULL || seed_bytes == NULL) {
        return OUT_OF_BOUNDS;
    }
    EVP_PKEY *key = NULL;
    enum Result result = pqc_import_seed(algorithm, seed_bytes, &key);
    if (result != COMPLETE) {
        return result;
    }
    EVP_PKEY_CTX *context = EVP_PKEY_CTX_new_from_pkey(NULL, key, NULL);
    uint8_t secret[ML_KEM_SECRET_SIZE];
    size_t length = sizeof(secret);
    result = BACKEND_ERROR;
    if (context != NULL && EVP_PKEY_decapsulate_init(context, NULL) == 1 &&
        EVP_PKEY_decapsulate(context, secret, &length, ciphertext_bytes, algorithm->output_size) == 1 &&
        length == sizeof(secret)) {
        result = ak_std_append_raw(destination, allocator, secret, length);
    }
    OPENSSL_cleanse(secret, sizeof(secret));
    EVP_PKEY_CTX_free(context);
    EVP_PKEY_free(key);
    return result;
}

uint32_t ak_std_crypto_ml_dsa_keygen(ByteBuffer **public_key, ByteBuffer **seed,
                                    const Allocator *const *allocator, uint32_t algorithm) {
    return pqc_keygen(public_key, seed, allocator, &ml_dsa[algorithm]);
}

uint32_t ak_std_crypto_ml_dsa_public_key(ByteBuffer **destination, const Allocator *const *allocator,
                                        ByteBuffer *const *seed, uint32_t seed_offset,
                                        uint32_t algorithm) {
    return pqc_public_key(destination, allocator, seed, seed_offset, &ml_dsa[algorithm]);
}

uint32_t ak_std_crypto_ml_dsa_sign(ByteBuffer **destination, const Allocator *const *allocator,
                                    ByteBuffer *const *source, uint32_t offset, uint32_t count,
                                    ByteBuffer *const *seed, uint32_t seed_offset,
                                    ByteBuffer *const *domain, uint32_t domain_offset,
                                    uint32_t domain_count, uint32_t index) {
    const PqcAlgorithm *algorithm = &ml_dsa[index];
    const uint8_t *input = read_range(source, offset, count);
    const uint8_t *seed_bytes = read_range(seed, seed_offset, algorithm->seed_size);
    const uint8_t *domain_bytes = read_range(domain, domain_offset, domain_count);
    if (input == NULL || seed_bytes == NULL || domain_bytes == NULL || domain_count > UINT8_MAX) {
        return OUT_OF_BOUNDS;
    }
    EVP_PKEY *key = NULL;
    enum Result result = pqc_import_seed(algorithm, seed_bytes, &key);
    if (result != COMPLETE) {
        return result;
    }
    OSSL_PARAM params[] = {
        OSSL_PARAM_construct_octet_string("context-string", (void *)domain_bytes, domain_count),
        OSSL_PARAM_construct_end()
    };
    EVP_MD_CTX *context = EVP_MD_CTX_new();
    uint8_t signature[ML_DSA_MAX_SIGNATURE_SIZE];
    size_t length = algorithm->output_size;
    result = BACKEND_ERROR;
    if (context != NULL &&
        EVP_DigestSignInit_ex(context, NULL, NULL, NULL, NULL, key, params) == 1 &&
        EVP_DigestSign(context, signature, &length, input, count) == 1 &&
        length == algorithm->output_size) {
        result = ak_std_append_raw(destination, allocator, signature, length);
    }
    EVP_MD_CTX_free(context);
    EVP_PKEY_free(key);
    return result;
}

uint32_t ak_std_crypto_ml_dsa_verify(ByteBuffer *const *source, uint32_t offset, uint32_t count,
                                      ByteBuffer *const *public_key, uint32_t key_offset,
                                      ByteBuffer *const *signature, uint32_t signature_offset,
                                      ByteBuffer *const *domain, uint32_t domain_offset,
                                      uint32_t domain_count, uint32_t index) {
    const PqcAlgorithm *algorithm = &ml_dsa[index];
    const uint8_t *input = read_range(source, offset, count);
    const uint8_t *public_bytes = read_range(public_key, key_offset, algorithm->public_key_size);
    const uint8_t *signature_bytes = read_range(signature, signature_offset, algorithm->output_size);
    const uint8_t *domain_bytes = read_range(domain, domain_offset, domain_count);
    if (input == NULL || public_bytes == NULL || signature_bytes == NULL ||
        domain_bytes == NULL || domain_count > UINT8_MAX) {
        return OUT_OF_BOUNDS;
    }
    EVP_PKEY *key = NULL;
    enum Result result = pqc_import(algorithm, EVP_PKEY_PUBLIC_KEY, OSSL_PKEY_PARAM_PUB_KEY,
                                    public_bytes, algorithm->public_key_size, &key);
    if (result != COMPLETE) {
        return result;
    }
    OSSL_PARAM params[] = {
        OSSL_PARAM_construct_octet_string("context-string", (void *)domain_bytes, domain_count),
        OSSL_PARAM_construct_end()
    };
    EVP_MD_CTX *context = EVP_MD_CTX_new();
    result = BACKEND_ERROR;
    if (context != NULL && EVP_DigestVerifyInit_ex(context, NULL, NULL, NULL, NULL, key, params) == 1) {
        int verified = EVP_DigestVerify(context, signature_bytes, algorithm->output_size, input, count);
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
